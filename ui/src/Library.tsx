import { useState } from "react";
import { api, type Collection, type SavedEntry, type Variable } from "./api";
import { Dialog } from "./Dialog";

type ShelfProps = {
  collections: Collection[];
  folder: string;
  openPath?: string;
  onOpen: (entry: SavedEntry, collection: string) => void;
  onNew: () => void;
  onImport: () => void;
  onVariables: (collection: Collection) => void;
  onDelete: (entry: SavedEntry) => void;
};

/** The saved requests, beside the request screen. */
export function LibraryPanel(props: ShelfProps) {
  const { collections, folder, openPath, onOpen, onNew, onImport, onVariables, onDelete } = props;
  return (
    <aside className="library" aria-label="Saved requests">
      <header>
        <button onClick={onNew}>New</button>
        <button onClick={onImport}>Import</button>
      </header>
      {collections.length === 0 && <p className="hint">Requests you save or import appear here.</p>}
      {collections.map((collection) => (
        <details key={collection.id} open>
          <summary>{collection.name}</summary>
          <button className="quiet" onClick={() => onVariables(collection)}>
            Variables
          </button>
          <ul>
            {collection.requests.map((entry, i) => (
              <li key={entry.path}>
                {entry.folder !== (collection.requests[i - 1]?.folder ?? "") && <h3>{entry.folder}</h3>}
                <button
                  className="open"
                  aria-current={entry.path === openPath}
                  onClick={() => onOpen(entry, collection.id)}
                >
                  <b>{entry.method || entry.kind}</b>
                  <span>{entry.name}</span>
                </button>
                <button className="remove" aria-label={`Delete ${entry.name}`} onClick={() => onDelete(entry)}>
                  ×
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
  onSave: (name: string, collection: string) => Promise<void>;
};

export function SaveDialog({ collections, suggestion, onClose, onSave }: SaveProps) {
  const [name, setName] = useState(suggestion);
  const [collection, setCollection] = useState(collections[0]?.id ?? "");
  const [fresh, setFresh] = useState("My requests");
  const [error, setError] = useState("");
  return (
    <Dialog title="Save request" onClose={onClose}>
      <form
        onSubmit={async (e) => {
          e.preventDefault();
          try {
            await onSave(name.trim(), collection || (await api.createCollection(fresh)));
          } catch (e) {
            setError(String(e));
          }
        }}
      >
        <label className="field">
          Name
          <input id="save-name" value={name} onChange={(e) => setName(e.target.value)} />
        </label>
        <label className="field">
          Collection
          <select id="save-collection" value={collection} onChange={(e) => setCollection(e.target.value)}>
            {collections.map((c) => (
              <option key={c.id} value={c.id}>
                {c.name}
              </option>
            ))}
            <option value="">New collection</option>
          </select>
        </label>
        {collection === "" && (
          <label className="field">
            New collection's name
            <input id="save-new-collection" value={fresh} onChange={(e) => setFresh(e.target.value)} />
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

type VariablesProps = {
  title: string;
  start: Variable[];
  onClose: () => void;
  onSave: (variables: Variable[]) => Promise<void>;
};

export function VariablesDialog({ title, start, onClose, onSave }: VariablesProps) {
  const [rows, setRows] = useState<Variable[]>(start);
  const [error, setError] = useState("");
  const shown = [...rows, { name: "", value: "", secret: false }];
  const edit = (index: number, change: Partial<Variable>) =>
    setRows(
      shown
        .map((row, i) => (i === index ? { ...row, ...change } : row))
        .filter((r, i) => i < rows.length || r.name || r.value),
    );
  return (
    <Dialog title={`Variables for ${title}`} onClose={onClose}>
      <p>
        Write <code>{"{{name}}"}</code> in an address, header or body to use a value. Secret values stay in memory until
        you close the app and are never saved.
      </p>
      <div className="variables">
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
              aria-label={`Remove variable ${i + 1}`}
              disabled={i === rows.length}
              onClick={() => setRows(rows.filter((_, r) => r !== i))}
            >
              ×
            </button>
          </div>
        ))}
      </div>
      {error && <p className="warning">{error}</p>}
      <footer>
        <button onClick={onClose}>Cancel</button>
        <button className="primary" onClick={() => onSave(rows).catch((e) => setError(String(e)))}>
          Save
        </button>
      </footer>
    </Dialog>
  );
}
