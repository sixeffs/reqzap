import { ChevronRight, Download, Folder, Plus, Search, X } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { api, type Collection, type SavedEntry, type Variable } from "./api";
import { Dialog } from "./Dialog";
import { looksSecret, type Offer } from "./drafts";
import { freeName, sameName } from "./names";
import { shortcut } from "./prefs";

type ShelfProps = {
  collections: Collection[];
  folder: string;
  openPath?: string;
  onOpen: (entry: SavedEntry, collection: string) => void;
  onFind: () => void;
  onNew: () => void;
  onImport: () => void;
  onVariables: (collection: Collection) => void;
  onDelete: (entry: SavedEntry) => void;
};

/** The saved requests, beside the request screen. */
export function LibraryPanel(props: ShelfProps) {
  const { collections, folder, openPath, onOpen, onFind, onNew, onImport, onVariables, onDelete } = props;
  return (
    <aside className="library" aria-label="Saved requests">
      <header>
        <h2>Requests</h2>
        <button className="icon" aria-label="Import requests" title="Import requests" onClick={onImport}>
          <Download />
        </button>
        <button className="icon" aria-label="New request" title="New request" onClick={onNew}>
          <Plus />
        </button>
      </header>
      <button className="search" onClick={onFind}>
        <Search />
        Find
        <kbd>{shortcut("K")}</kbd>
      </button>
      {collections.length === 0 && (
        <div className="hint">
          <p>Requests you save or import appear here.</p>
          <button onClick={onImport}>
            <Download />
            Import requests
          </button>
        </div>
      )}
      {collections.map((collection) => (
        <details key={collection.id} open>
          <summary>
            <ChevronRight />
            {collection.name}
          </summary>
          <button
            className="variables-of"
            aria-label={`Variables for ${collection.name}`}
            title={`Values you can reuse in every request of ${collection.name}`}
            onClick={() => onVariables(collection)}
          >
            Variables
          </button>
          <ul>
            {collection.requests.map((entry, i) => (
              <li key={entry.path}>
                {entry.folder !== (collection.requests[i - 1]?.folder ?? "") && (
                  <h3>
                    <Folder />
                    {entry.folder}
                  </h3>
                )}
                <button
                  className="open"
                  aria-current={entry.path === openPath}
                  onClick={() => onOpen(entry, collection.id)}
                >
                  <b data-method={entry.method}>{entry.method || entry.kind}</b>
                  <span>{entry.name}</span>
                </button>
                <button className="icon remove" aria-label={`Delete ${entry.name}`} onClick={() => onDelete(entry)}>
                  <X />
                </button>
              </li>
            ))}
          </ul>
        </details>
      ))}
      {collections.length > 0 && <footer>Saved in {folder}</footer>}
    </aside>
  );
}

type SaveProps = {
  collections: Collection[];
  suggestion: string;
  onClose: () => void;
  onSave: (name: string, collection: string, replace: boolean) => Promise<void>;
};

/** A name that is already used: a collection's, or a request's in that collection. */
type Taken = { collection: Collection; request?: SavedEntry };

export function SaveDialog({ collections, suggestion, onClose, onSave }: SaveProps) {
  const [name, setName] = useState(suggestion);
  const [collection, setCollection] = useState(collections[0]?.id ?? "");
  const [fresh, setFresh] = useState(() => {
    const names = collections.map((c) => c.name);
    return names.some((n) => sameName(n, "My requests")) ? freeName("My requests", names) : "My requests";
  });
  const [taken, setTaken] = useState<Taken | null>(null);
  /** The field to correct after choosing another name. */
  const [retry, setRetry] = useState<"name" | "collection" | null>(null);
  const [error, setError] = useState("");

  async function save(into: string, replace = false) {
    setError("");
    const home = collections.find((c) => (into ? c.id === into : sameName(c.name, fresh)));
    if (home && !into) return setTaken({ collection: home });
    const request = home?.requests.find((r) => !r.folder && sameName(r.name, name));
    if (home && request && !replace) return setTaken({ collection: home, request });
    try {
      await onSave(name.trim(), into || (await api.createCollection(fresh)), replace);
    } catch (e) {
      setTaken(null);
      setError(String(e));
    }
  }

  if (taken) {
    const { collection: home, request } = taken;
    const rename = () => {
      if (request) {
        setCollection(home.id);
        setName(freeName(name, home.requests.filter((r) => !r.folder).map((r) => r.name)));
      } else {
        setFresh(freeName(fresh, collections.map((c) => c.name)));
      }
      setRetry(request ? "name" : "collection");
      setTaken(null);
    };
    return (
      <Dialog title={`“${request?.name ?? home.name}” already exists`} onClose={onClose}>
        {request ? (
          <p>
            {home.name} already has a request with this name. You can give yours another name, or replace the saved one.
            Replacing can't be undone here.
          </p>
        ) : (
          <p>You already have a collection with this name. You can save into it, or give the new one another name.</p>
        )}
        <footer>
          <button onClick={onClose}>Cancel</button>
          {request ? (
            <>
              <button className="danger" onClick={() => save(home.id, true)}>
                Replace
              </button>
              <button className="primary" autoFocus onClick={rename}>
                Use another name
              </button>
            </>
          ) : (
            <>
              <button onClick={rename}>Use another name</button>
              <button className="primary" autoFocus onClick={() => save(home.id)}>
                Save into it
              </button>
            </>
          )}
        </footer>
      </Dialog>
    );
  }

  return (
    <Dialog title="Save request" onClose={onClose}>
      <form
        onSubmit={(e) => {
          e.preventDefault();
          void save(collection);
        }}
      >
        <label className="field">
          Name
          <input
            id="save-name"
            autoFocus={retry === "name"}
            onFocus={(e) => e.target.select()}
            value={name}
            onChange={(e) => setName(e.target.value)}
          />
        </label>
        <label className="field">
          Collection
          <select id="save-collection" value={collection} onChange={(e) => setCollection(e.target.value)}>
            {collections.map((c) => (
              <option key={c.id} value={c.id}>
                {/* Older versions could make two collections with one name. Their folders differ. */}
                {collections.some((o) => o !== c && sameName(o.name, c.name)) ? `${c.name} (folder ${c.id})` : c.name}
              </option>
            ))}
            <option value="">New collection</option>
          </select>
        </label>
        {collection === "" && (
          <label className="field">
            New collection's name
            <input
              id="save-new-collection"
              autoFocus={retry === "collection"}
              onFocus={(e) => e.target.select()}
              value={fresh}
              onChange={(e) => setFresh(e.target.value)}
            />
          </label>
        )}
        {error && <p className="warning">{error}</p>}
        <footer>
          <button type="button" onClick={onClose}>
            Cancel
          </button>
          <button className="primary" disabled={!name.trim() || (!collection && !fresh.trim())}>
            Save
          </button>
        </footer>
      </form>
    </Dialog>
  );
}

type DeleteProps = {
  entry: SavedEntry;
  /** The collection, when this is the last request in it. */
  last?: Collection;
  onClose: () => void;
  onDelete: (withCollection: boolean) => void;
};

export function DeleteDialog({ entry, last, onClose, onDelete }: DeleteProps) {
  return (
    <Dialog title={`Delete ${entry.name}?`} onClose={onClose}>
      <p>This removes its file from your computer. It can't be undone here.</p>
      {last && (
        <p className="warning">
          It is the last request in {last.name}, so the collection will be empty. You can keep the empty collection, or
          delete it too, with its variables.
        </p>
      )}
      <footer>
        <button onClick={onClose}>Cancel</button>
        {last && <button onClick={() => onDelete(false)}>Keep collection</button>}
        <button className="danger" onClick={() => onDelete(last !== undefined)}>
          {last ? "Delete both" : "Delete"}
        </button>
      </footer>
    </Dialog>
  );
}

type EmptyProps = {
  collections: Collection[];
  /** Closing the window decides nothing, so the app asks again at its next start. */
  onClose: () => void;
  onDecide: (remove: Collection[]) => void;
};

/** Asks about collections that turned out to have no requests. */
export function EmptyDialog({ collections, onClose, onDecide }: EmptyProps) {
  const [chosen, setChosen] = useState<string[]>([]);
  const only = collections.length === 1 ? collections[0] : undefined;
  const remove = only ? [only] : collections.filter((c) => chosen.includes(c.id));
  return (
    <Dialog title={only ? `${only.name} is empty` : `${collections.length} collections are empty`} onClose={onClose}>
      <p>
        {only
          ? "This collection has no requests in it anymore. Do you want to keep it, or delete it with its variables?"
          : "These collections have no requests in them anymore. Choose any you want to delete, with their variables."}
      </p>
      {!only && (
        <div className="choices">
          {collections.map((c) => (
            <label key={c.id}>
              <input
                type="checkbox"
                checked={chosen.includes(c.id)}
                onChange={(e) => setChosen(e.target.checked ? [...chosen, c.id] : chosen.filter((id) => id !== c.id))}
              />
              {c.name}
            </label>
          ))}
        </div>
      )}
      <footer>
        <button onClick={() => onDecide([])}>{only ? "Keep it" : "Keep all"}</button>
        <button className="danger" disabled={remove.length === 0} onClick={() => onDecide(remove)}>
          {only ? "Delete it" : "Delete chosen"}
        </button>
      </footer>
    </Dialog>
  );
}

type VariablesProps = {
  title: string;
  start: Variable[];
  /** Whether secret values are kept, encrypted, after the app closes. */
  secretsSaved: boolean;
  /** The variable to begin with. It is added when it isn't there yet. */
  focus?: string;
  /** Variables to add for headers whose values were left out of the saved file. */
  offers?: Offer[];
  onClose: () => void;
  /** `used` has the offers that were kept, with the names they got. */
  onSave: (variables: Variable[], used: Offer[]) => Promise<void>;
};

export function VariablesDialog({ title, start, secretsSaved, focus, offers = [], onClose, onSave }: VariablesProps) {
  const [rows, setRows] = useState<(Variable & Partial<Offer>)[]>(() =>
    offers.length
      ? [...start.filter((v) => !offers.some((o) => o.name === v.name)), ...offers]
      : focus && !start.some((v) => v.name === focus)
      ? [...start, { name: focus, value: "", secret: looksSecret(focus) }]
      : start,
  );
  const list = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const index = rows.findIndex((row) => row.header || (focus && row.name === focus));
    // An offer has its value already, so its name comes first.
    if (index >= 0) list.current?.children[index].querySelectorAll("input")[offers.length ? 0 : 1].focus();
    // Only when the window opens.
  }, []);
  const [error, setError] = useState("");
  const save = () =>
    onSave(
      rows.map(({ header: _, ...variable }) => variable),
      rows.filter((row): row is Offer => Boolean(row.header && row.name.trim() && row.value)),
    ).catch((e) => setError(String(e)));
  const shown = [...rows, { name: "", value: "", secret: false }];
  const kept = secretsSaved
    ? "Secrets are saved encrypted, outside the collection's folder."
    : "Secrets are forgotten when you close the app, unless you choose to save them encrypted in Settings.";
  const edit = (index: number, change: Partial<Variable>) =>
    setRows(
      shown
        .map((row, i) => (i === index ? { ...row, ...change } : row))
        .filter((r, i) => i < rows.length || r.name || r.value),
    );
  return (
    <Dialog title={`Variables for ${title}`} onClose={onClose}>
      {offers.length > 0 ? (
        <p>
          The value from your {offers.length === 1 ? `${offers[0].header.name} header` : "headers"} is filled in below as a
          secret. When you save, the {offers.length === 1 ? "header uses the variable" : "headers use the variables"} instead.{" "}
          {kept}
        </p>
      ) : (
        <p>
          Write <code>{"{{name}}"}</code> in an address, header or body to use a value. Values are saved as readable text in
          the collection's folder, except the ones you mark as secret. {kept}
        </p>
      )}
      <div className="variables" ref={list}>
        {shown.map((row, i) => (
          <div className="row" key={i}>
            <input
              aria-label={`Variable ${i + 1} name`}
              placeholder="Name"
              value={row.name}
              spellCheck={false}
              onChange={(e) => edit(i, { name: e.target.value })}
            />
            <input
              aria-label={`Variable ${i + 1} value`}
              placeholder="Value"
              type={row.secret ? "password" : "text"}
              value={row.value}
              spellCheck={false}
              onChange={(e) => edit(i, { value: e.target.value })}
            />
            <label>
              <input
                type="checkbox"
                aria-label={`Variable ${i + 1} is secret`}
                checked={row.secret ?? false}
                disabled={i === rows.length}
                onChange={(e) => edit(i, { secret: e.target.checked })}
              />
              Secret
            </label>
            <button
              className="icon"
              aria-label={`Remove variable ${i + 1}`}
              disabled={i === rows.length}
              onClick={() => setRows(rows.filter((_, r) => r !== i))}
            >
              <X />
            </button>
          </div>
        ))}
      </div>
      {error && <p className="warning">{error}</p>}
      <footer>
        <button onClick={onClose}>Cancel</button>
        <button className="primary" onClick={save}>
          Save
        </button>
      </footer>
    </Dialog>
  );
}
