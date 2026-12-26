import { useState } from "react";
import { api, type Imported, type Installed, type Saved, type Variable } from "./api";
import { Dialog } from "./Dialog";
import { looksSecret } from "./drafts";

type Props = {
  importers: Installed[];
  onClose: () => void;
  onFindModules: () => void;
  /** Opens one request without saving it. */
  onOpen: (request: Saved) => void;
  onImported: (collection: string, variables: Variable[], withheld: string[]) => void;
};

export function ImportDialog({ importers, onClose, onFindModules, onOpen, onImported }: Props) {
  const [chosen, setChosen] = useState(importers[0]?.manifest.id ?? "");
  const [text, setText] = useState("");
  const [file, setFile] = useState<File | null>(null);
  const [found, setFound] = useState<Imported | null>(null);
  const [name, setName] = useState("");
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
    return (
      <Dialog title={`Found ${found.requests.length} ${only ? "request" : "requests"}`} onClose={onClose}>
        <ul className="found">
          {found.requests.slice(0, 50).map((r, i) => (
            <li key={i}>
              <b>{r.method}</b> {[...r.folder, r.name].join(" / ")}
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
          <input id="import-name" value={name} onChange={(e) => setName(e.target.value)} />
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
                const done = await api.importCollection(name, found.requests, variables);
                onImported(done.collection, variables, done.withheld);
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
          Open a file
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
