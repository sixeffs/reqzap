import "@fontsource-variable/martian-mono";
import "@fontsource-variable/schibsted-grotesk";
import "./styles.css";

import { StrictMode, useCallback, useEffect, useState } from "react";
import { createRoot } from "react-dom/client";
import { api, type Collection, type Installed, type Saved, type SavedEntry, type Variable } from "./api";
import { Dialog } from "./Dialog";
import { blankDraft, isDirty, openDraft, type Draft } from "./drafts";
import { ImportDialog } from "./Import";
import { LibraryPanel, SaveDialog, VariablesDialog } from "./Library";
import { ModulesScreen } from "./Modules";
import { Tile } from "./Tile";
import { Workbench } from "./Workbench";

type Asking =
  | { about: "save" | "import" }
  | { about: "variables"; collection: Collection }
  | { about: "delete"; entry: SavedEntry }
  | { about: "discard"; name: string; go: () => void };

function App() {
  const [installed, setInstalled] = useState<Installed[]>([]);
  const [library, setLibrary] = useState<{ folder: string; collections: Collection[] }>({
    folder: "",
    collections: [],
  });
  const [screen, setScreen] = useState("http");
  const [drafts, setDrafts] = useState<Record<string, Draft>>({ http: blankDraft() });
  /** Variables of each opened collection. Secret values live only here. */
  const [variables, setVariables] = useState<Record<string, Variable[]>>({});
  const [asking, setAsking] = useState<Asking | null>(null);
  const [notice, setNotice] = useState("");

  const guard = useCallback(async (work: () => Promise<void>) => {
    try {
      await work();
    } catch (e) {
      setNotice(String(e));
    }
  }, []);
  const loadModules = useCallback(() => guard(async () => setInstalled(await api.installed())), [guard]);
  const loadLibrary = useCallback(() => guard(async () => setLibrary(await api.library())), [guard]);
  useEffect(() => {
    void loadModules();
    void loadLibrary();
  }, [loadModules, loadLibrary]);

  const types = [
    { id: "http", label: "HTTP", module: undefined as Installed | undefined },
    ...installed.flatMap((m) => {
      const type = m.manifest.requestType;
      return type ? [{ id: m.manifest.id, label: type.label, module: m }] : [];
    }),
  ];
  const importers = installed.filter((m) => m.manifest.importer);
  const draftOf = (type: { id: string; module?: Installed }) => drafts[type.id];
  const current = types.find((t) => t.id === screen);
  const draft = current && draftOf(current);

  // Each request type needs a draft as soon as its module is there.
  useEffect(() => {
    setDrafts((old) => {
      const missing = installed.filter((m) => m.manifest.requestType && !old[m.manifest.id]);
      return missing.length
        ? { ...old, ...Object.fromEntries(missing.map((m) => [m.manifest.id, blankDraft(m)])) }
        : old;
    });
  }, [installed]);

  /** Runs `go` now, or after asking when unsaved changes would be lost. */
  function replacing(kind: string, go: () => void) {
    const old = drafts[kind];
    if (old && isDirty(old)) setAsking({ about: "discard", name: old.request.name || "this request", go });
    else go();
  }

  function show(next: Draft) {
    setDrafts((old) => ({ ...old, [next.request.kind]: next }));
    setScreen(next.request.kind);
    setAsking(null);
    setNotice("");
  }

  async function variablesOf(collection: string) {
    if (variables[collection]) return variables[collection];
    const read = await api.readVariables(collection);
    setVariables((old) => ({ ...old, [collection]: read }));
    return read;
  }

  function open(entry: SavedEntry, collection: string) {
    if (!types.some((t) => t.id === entry.kind)) {
      setNotice(`Install the "${entry.kind}" module to open ${entry.name}. The saved request is safe.`);
      return;
    }
    if (drafts[entry.kind]?.path === entry.path) {
      setScreen(entry.kind);
      return;
    }
    replacing(entry.kind, () =>
      guard(async () => {
        const request = await api.readRequest(entry.path);
        await variablesOf(collection);
        show(openDraft(request, { path: entry.path, collection }));
      }),
    );
  }

  async function store(target: Draft, name: string, collection: string) {
    const request = { ...target.request, name };
    const stored = target.path ? await api.update(target.path, request) : await api.saveNew(collection, request);
    setDrafts((old) => ({
      ...old,
      [request.kind]: { ...target, request, clean: JSON.stringify(request), path: stored.path, collection },
    }));
    await variablesOf(collection);
    setAsking(null);
    setNotice(
      stored.withheld.length
        ? `Saved without the value of ${stored.withheld.join(", ")}, to keep it out of your files. Use a secret variable for it instead.`
        : "",
    );
    await loadLibrary();
  }

  function save() {
    if (!draft) return;
    const { path, collection } = draft;
    if (path && collection) void guard(() => store(draft, draft.request.name, collection));
    else setAsking({ about: "save" });
  }

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "s") {
        e.preventDefault();
        if (!asking && draft?.request.url.trim()) save();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  });

  return (
    <>
      <nav className="rail" aria-label="Request types">
        {types.map((t) => (
          <button key={t.id} aria-pressed={screen === t.id} onClick={() => setScreen(t.id)}>
            <Tile id={t.id} />
            {t.label}
          </button>
        ))}
        <button className="add" aria-pressed={screen === "modules"} onClick={() => setScreen("modules")}>
          <svg className="tile" viewBox="0 0 21 21" aria-hidden="true">
            <path d="M10.5 5v11M5 10.5h11" />
          </svg>
          Modules
        </button>
      </nav>

      <div className="desk">
        {notice && (
          <p className="banner" role="alert">
            {notice}
            <button aria-label="Dismiss" onClick={() => setNotice("")}>
              ×
            </button>
          </p>
        )}
        {screen === "modules" ? (
          <div className="screen">
            <ModulesScreen installed={installed} onChange={loadModules} />
          </div>
        ) : (
          <LibraryPanel
            {...library}
            openPath={draft?.path}
            onOpen={open}
            onNew={() => current && replacing(current.id, () => show(blankDraft(current.module)))}
            onImport={() => setAsking({ about: "import" })}
            onVariables={(collection) =>
              guard(async () => {
                await variablesOf(collection.id);
                setAsking({ about: "variables", collection });
              })
            }
            onDelete={(entry) => setAsking({ about: "delete", entry })}
          />
        )}
        {/* Every request screen stays alive, so switching never loses typing or drops a connection. */}
        {types.map((t) => {
          const own = draftOf(t);
          return (
            own && (
              <div key={`${t.id} ${t.module?.sha256}`} className="screen" hidden={screen !== t.id}>
                <Workbench
                  key={own.key}
                  module={t.module}
                  draft={own}
                  variables={(own.collection && variables[own.collection]) || []}
                  onChange={(request: Saved) => setDrafts((old) => ({ ...old, [t.id]: { ...old[t.id], request } }))}
                  onSave={save}
                />
              </div>
            )
          );
        })}
      </div>

      {asking?.about === "save" && draft && (
        <SaveDialog
          collections={library.collections}
          suggestion={draft.request.name || draft.request.url.replace(/^\w+:\/\//, "").split(/[?#]/)[0]}
          onClose={() => setAsking(null)}
          onSave={(name, collection) => store(draft, name, collection)}
        />
      )}
      {asking?.about === "variables" && (
        <VariablesDialog
          title={asking.collection.name}
          start={variables[asking.collection.id] ?? []}
          onClose={() => setAsking(null)}
          onSave={async (rows) => {
            await api.saveVariables(asking.collection.id, rows);
            setVariables((old) => ({ ...old, [asking.collection.id]: rows }));
            setAsking(null);
          }}
        />
      )}
      {asking?.about === "delete" && (
        <Dialog title={`Delete ${asking.entry.name}?`} onClose={() => setAsking(null)}>
          <p>This removes its file from your computer. It can't be undone here.</p>
          <footer>
            <button onClick={() => setAsking(null)}>Cancel</button>
            <button
              className="primary"
              onClick={() =>
                guard(async () => {
                  const { entry } = asking;
                  setAsking(null);
                  await api.deleteRequest(entry.path);
                  // An open copy stays on screen, as an unsaved request.
                  setDrafts((old) => {
                    const shown = old[entry.kind];
                    return shown?.path === entry.path
                      ? { ...old, [entry.kind]: { ...shown, path: undefined, collection: undefined, clean: "" } }
                      : old;
                  });
                  await loadLibrary();
                })
              }
            >
              Delete
            </button>
          </footer>
        </Dialog>
      )}
      {asking?.about === "discard" && (
        <Dialog title="Discard your changes?" onClose={() => setAsking(null)}>
          <p>The changes to {asking.name} aren't saved.</p>
          <footer>
            <button onClick={() => setAsking(null)}>Keep editing</button>
            <button
              className="primary"
              onClick={() => {
                const { go } = asking;
                setAsking(null);
                go();
              }}
            >
              Discard
            </button>
          </footer>
        </Dialog>
      )}
      {asking?.about === "import" && (
        <ImportDialog
          importers={importers}
          onClose={() => setAsking(null)}
          onFindModules={() => {
            setAsking(null);
            setScreen("modules");
          }}
          onOpen={(request) => replacing("http", () => show(openDraft(request)))}
          onImported={(collection, found, withheld) => {
            setVariables((old) => ({ ...old, [collection]: found }));
            setAsking(null);
            setNotice(
              withheld.length
                ? `Imported. These secret values were left out of your files: ${withheld.join(", ")}`
                : "",
            );
            void loadLibrary();
          }}
        />
      )}
    </>
  );
}

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <App />
  </StrictMode>,
);
