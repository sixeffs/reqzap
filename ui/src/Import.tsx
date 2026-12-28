import { useState } from "react";
import { api, type Collection, type Imported, type ImportDone, type Installed, type Saved, type Variable } from "./api";
import { Dialog } from "./Dialog";
import { looksSecret } from "./drafts";
import { freeName, mergeVariables, sameName } from "./names";

type Props = {
  importers: Installed[];
  collections: Collection[];
  variablesOf: (collection: string) => Promise<Variable[]>;
  onClose: () => void;
  onFindModules: () => void;
  /** Opens one request without saving it. */
  onOpen: (request: Saved) => void;
  /** `into` is the name of the collection when it existed already. */
  onImported: (done: ImportDone, variables: Variable[], into?: string) => void;
};

/** A collection that already has the chosen name, and what the import has in common with it. */
type Twin = { collection: Collection; saved: Variable[]; requests: string[]; variables: string[] };

export function ImportDialog(props: Props) {
  const { importers, collections, variablesOf, onClose, onFindModules, onOpen, onImported } = props;
  const [chosen, setChosen] = useState(importers[0]?.manifest.id ?? "");
  const [text, setText] = useState("");
  const [file, setFile] = useState<File | null>(null);
  const [found, setFound] = useState<Imported | null>(null);
  const [name, setName] = useState("");
  const [twin, setTwin] = useState<Twin | null>(null);
  const [replace, setReplace] = useState(false);
  const [retry, setRetry] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");

  async function attempt(work: () => Promise<void>) {
    setBusy(true);
    setError("");
    try {
      await work();
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  }

  if (importers.length === 0) {
    return (
      <Dialog title="Add an importer first" onClose={onClose}>
        <p>Importers are modules. There is one for Postman and one for cURL.</p>
        <footer>
          <button onClick={onClose}>Cancel</button>
          <button className="primary" onClick={onFindModules}>
            See modules
          </button>
        </footer>
      </Dialog>
    );
  }

  if (found) {
    const variables = found.variables.map((v) => ({ ...v, secret: looksSecret(v.name) }));
    const secrets = variables.filter((v) => v.secret && v.value).map((v) => v.name);
    const only = found.requests.length === 1 ? found.requests[0] : undefined;

    if (twin) {
      const { collection, saved } = twin;
      const both = [
        ...twin.requests.slice(0, 5),
        ...(twin.requests.length > 5 ? [`${twin.requests.length - 5} more requests`] : []),
        ...twin.variables.map((v) => `the variable ${v}`),
      ];
      return (
        <Dialog title={`“${collection.name}” already exists`} onClose={onClose}>
          <p>
            You already have a collection with this name. You can save into it, or give the imported one another name.
          </p>
          {both.length > 0 && (
            <fieldset className="choices">
              <legend>It already has {new Intl.ListFormat("en").format(both)}. When you save into it:</legend>
              <label>
                <input type="radio" name="same" checked={!replace} onChange={() => setReplace(false)} />
                Keep what is saved, and add only what is new
              </label>
              <label>
                <input type="radio" name="same" checked={replace} onChange={() => setReplace(true)} />
                Replace what is saved with the imported version
              </label>
            </fieldset>
          )}
          {error && <p className="warning">{error}</p>}
          <footer>
            <button onClick={onClose}>Cancel</button>
            <button
              onClick={() => {
                setName(freeName(name, collections.map((c) => c.name)));
                setError("");
                setRetry(true);
                setTwin(null);
              }}
            >
              Use another name
            </button>
            <button
              className="primary"
              autoFocus
              disabled={busy}
              onClick={() =>
                attempt(async () => {
                  const merged = mergeVariables(saved, variables, replace);
                  const target = { name, into: collection.id, replace };
                  onImported(await api.importCollection(target, found.requests, merged), merged, collection.name);
                })
              }
            >
              Save into it
            </button>
          </footer>
        </Dialog>
      );
    }

    return (
      <Dialog title={`Found ${found.requests.length} ${only ? "request" : "requests"}`} onClose={onClose}>
        <ul className="found">
          {found.requests.slice(0, 50).map((r, i) => (
            <li key={i}>
              <b data-method={r.method}>{r.method}</b> {[...r.folder, r.name].join(" / ")}
            </li>
          ))}
          {found.requests.length > 50 && <li>and {found.requests.length - 50} more</li>}
        </ul>
        {found.notes.map((note) => (
          <p className="warning" key={note}>
            {note}
          </p>
        ))}
        {secrets.length > 0 && (
          <p className="warning">
            These look like secrets, so their values stay in memory and aren't saved: {secrets.join(", ")}
          </p>
        )}
        <label className="field">
          Save as collection
          <input
            id="import-name"
            autoFocus={retry}
            onFocus={(e) => e.target.select()}
            value={name}
            onChange={(e) => setName(e.target.value)}
          />
        </label>
        {error && <p className="warning">{error}</p>}
        <footer>
          <button onClick={onClose}>Cancel</button>
          {only && <button onClick={() => onOpen({ ...only, kind: "http", fields: {} })}>Open without saving</button>}
          <button
            className="primary"
            disabled={busy || !name.trim() || found.requests.length === 0}
            onClick={() =>
              attempt(async () => {
                const collection = collections.find((c) => sameName(c.name, name));
                if (!collection) {
                  const done = await api.importCollection({ name, replace: false }, found.requests, variables);
                  onImported(done, variables);
                  return;
                }
                const saved = await variablesOf(collection.id);
                const differs = saved.filter((s) =>
                  variables.some((v) => v.name === s.name && v.value && s.value && v.value !== s.value),
                );
                setReplace(false);
                setTwin({
                  collection,
                  saved,
                  requests: await api.alreadySaved(collection.id, found.requests),
                  variables: differs.map((v) => v.name),
                });
              })
            }
          >
            Save
          </button>
        </footer>
      </Dialog>
    );
  }

  const importer = importers.find((m) => m.manifest.id === chosen)?.manifest.importer;
  return (
    <Dialog title="Import requests" onClose={onClose}>
      <nav className="tabs">
        {importers.map((m) => (
          <button key={m.manifest.id} aria-pressed={m.manifest.id === chosen} onClick={() => setChosen(m.manifest.id)}>
            {m.manifest.importer!.label}
          </button>
        ))}
      </nav>
      <label className="field">
        {importer?.hint}
        <textarea
          id="import-text"
          rows={7}
          spellCheck={false}
          value={file ? "" : text}
          placeholder={file ? `Using ${file.name}` : ""}
          onChange={(e) => {
            setFile(null);
            setText(e.target.value);
          }}
        />
      </label>
      {error && <p className="warning">{error}</p>}
      <footer>
        <label className="file">
          Import from file
          <input id="import-file" type="file" onChange={(e) => setFile(e.target.files?.[0] ?? null)} />
        </label>
        <button onClick={onClose}>Cancel</button>
        <button
          className="primary"
          disabled={busy || (!file && !text.trim())}
          onClick={() =>
            attempt(async () => {
              const result = await api.convert(chosen, file ? await file.text() : text);
              setName(result.name);
              setFound(result);
            })
          }
        >
          {busy ? "Reading…" : "Continue"}
        </button>
      </footer>
    </Dialog>
  );
}
