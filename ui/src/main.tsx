import "@fontsource-variable/martian-mono/wdth.css";
import "@fontsource-variable/schibsted-grotesk";
import "./styles.css";

import { Download, GraduationCap, Plus, Settings } from "lucide-react";
import { StrictMode, useCallback, useEffect, useState } from "react";
import { createRoot } from "react-dom/client";
import { api, type Collection, type ImportDone, type Installed, type Library, type Saved, type SavedEntry, type Variable } from "./api";
import { Dialog } from "./Dialog";
import { blankDraft, isDirty, offersFor, openDraft, withVariable, type Draft, type Offer } from "./drafts";
import { FolderDialog } from "./Folder";
import { ImportDialog } from "./Import";
import { DeleteDialog, EmptyDialog, LibraryPanel, SaveDialog, VariablesDialog } from "./Library";
import { ModulesScreen } from "./Modules";
import { NoticeView, type Notice } from "./Notice";
import { Palette, type Command } from "./Palette";
import {
  applyTheme,
  keptEmpty,
  remember,
  rememberKeptEmpty,
  savedSidebar,
  savedSplit,
  savedTheme,
  themes,
  tourDone,
} from "./prefs";
import { SettingsDialog, themeIcons } from "./Settings";
import { Tile } from "./Tile";
import { Tour } from "./Tour";
import { Workbench } from "./Workbench";

type Asking =
  | { about: "save" | "import" | "find" | "settings" | "folder" | "tour" }
  | { about: "variables"; collection: Collection; focus?: string; offers?: Offer[]; path?: string }
  | { about: "delete"; entry: SavedEntry }
  | { about: "discard"; name: string; go: () => void };

const secretsNotSaved = (reason: string): Notice => ({
  title: "Your secrets were not saved",
  text: `They work until you close the app. Everything else is saved. ${reason}`,
});

/** Says what an import did, when that isn't plain to see. Secrets that were left out are told separately. */
function importNotice(done: ImportDone, into?: string) {
  const count = (n: number, what: string) => (n ? [`${n} ${what}`] : []);
  const parts = [
    ...count(done.added, "added"),
    ...count(done.replaced.length, "replaced"),
    ...count(done.kept, "already there and kept"),
  ];
  return [
    into && `Saved into ${into}: ${parts.join(", ")}.`,
    done.numbered > 0 && "Requests with the same name got a number.",
  ]
    .filter(Boolean)
    .join(" ");
}

function App() {
  const [installed, setInstalled] = useState<Installed[]>([]);
  const [library, setLibrary] = useState<Library>({
    folder: "",
    standard: "",
    missing: false,
    collections: [],
  });
  const [screen, setScreen] = useState("http");
  const [drafts, setDrafts] = useState<Record<string, Draft>>({ http: blankDraft() });
  /** Variables of each opened collection. Secret values live only here, unless the person saves them. */
  const [variables, setVariables] = useState<Record<string, Variable[]>>({});
  const [asking, setAsking] = useState<Asking | null>(() => (tourDone() ? null : { about: "tour" }));
  const [secretsSaved, setSecretsSaved] = useState(false);
  /** Collections found without requests, to ask about. */
  const [empty, setEmpty] = useState<Collection[]>([]);
  const [notice, setNotice] = useState<Notice>("");
  const [theme, setTheme] = useState(savedTheme);
  const [split, setSplit] = useState(savedSplit);
  const [sidebar, setSidebar] = useState(savedSidebar);
  useEffect(() => {
    applyTheme(theme);
    remember("theme", theme);
  }, [theme]);
  useEffect(() => remember("split", String(split)), [split]);
  useEffect(() => remember("sidebar", sidebar ? "open" : "closed"), [sidebar]);

  const guard = useCallback(async (work: () => Promise<void>) => {
    try {
      await work();
    } catch (e) {
      setNotice(String(e));
    }
  }, []);
  const loadModules = useCallback(
    () =>
      guard(async () => {
        const found = await api.installed();
        setInstalled(found);
        // A removed module leaves nothing on screen that would be back after installing it again.
        setDrafts((old) =>
          Object.fromEntries(
            Object.entries(old).filter(([kind]) => kind === "http" || found.some((m) => m.manifest.id === kind)),
          ),
        );
      }),
    [guard],
  );
  const loadLibrary = useCallback(() => guard(async () => setLibrary(await api.library())), [guard]);
  /** Requests can be deleted in the folder while the app doesn't look at it, so this asks about empty collections. */
  const openLibrary = useCallback(async () => {
    const found = await api.library();
    setLibrary(found);
    if (found.missing) {
      setNotice({
        title: "The folder for your requests can't be found",
        text: `Reqzap saves requests in ${found.folder}. If that is on another drive, connect it and start Reqzap again. Or choose another folder.`,
        action: { label: "Change folder", run: () => setAsking({ about: "folder" }) },
      });
      return;
    }
    const none = found.collections.filter((c) => c.empty);
    const kept = keptEmpty().filter((id) => none.some((c) => c.id === id));
    rememberKeptEmpty(kept);
    setEmpty(none.filter((c) => !kept.includes(c.id)));
  }, []);
  useEffect(() => {
    void loadModules();
    void guard(async () => setSecretsSaved(await api.secretsSaved()));
    void guard(openLibrary);
  }, [loadModules, guard, openLibrary]);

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

  function placeOf({ path, collection }: Draft) {
    const home = library.collections.find((c) => c.id === collection);
    const folder = home?.requests.find((r) => r.path === path)?.folder;
    return [home?.name, folder].filter((step) => step !== undefined && step !== "") as string[];
  }

  /** Runs `go` now, or after asking when unsaved changes would be lost. */
  function replacing(kind: string, go: () => void, name = drafts[kind]?.request.name || "this request") {
    const old = drafts[kind];
    if (old && isDirty(old)) setAsking({ about: "discard", name, go });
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
    const { variables: read, secretsProblem } = await api.readVariables(collection);
    setVariables((old) => ({ ...old, [collection]: read }));
    if (secretsProblem) {
      setNotice({
        title: "Your saved secrets can't be opened",
        text: `Their values are blank for now. Start the app again to retry, or choose "Forget them" in Settings to start over. ${secretsProblem}`,
        action: { label: "Open Settings", run: () => setAsking({ about: "settings" }) },
      });
    }
    return read;
  }

  async function saveSecrets(on: boolean) {
    await api.saveSecrets(on, variables);
    setSecretsSaved(on);
  }

  async function changeFolder(folder: string, bring: boolean) {
    const { left, secretsProblem } = await api.changeFolder(folder, bring);
    setAsking(null);
    if (!bring) {
      // These are safe in the old folder. Only what isn't saved there stays on screen.
      setDrafts((old) =>
        Object.fromEntries(
          Object.entries(old).map(([kind, d]) => [
            kind,
            d.collection !== undefined && !isDirty(d) ? blankDraft(types.find((t) => t.id === kind)?.module) : d,
          ]),
        ),
      );
      detach((d) => d.collection !== undefined);
      setVariables({});
    }
    setNotice(
      secretsProblem
        ? {
            title: "Your saved secrets didn't move along",
            text: `Everything else is in the new folder. Type the secret values again in Variables. ${secretsProblem}`,
          }
        : left
          ? "Your requests are in the new folder. Some copies are still in the old one, because they couldn't be deleted."
          : "Requests are now saved in the new folder.",
    );
    await openLibrary();
  }

  function startTour() {
    // The tour points at these parts.
    setScreen("http");
    setSidebar(true);
    setAsking({ about: "tour" });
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
        show(openDraft(request, { path: entry.path, collection }));
        // Last, because it can wait for the system's password prompt, and can leave a notice.
        await variablesOf(collection);
      }),
    );
  }

  /** Open requests that match stay on screen, as unsaved ones. */
  const detach = (matches: (draft: Draft) => boolean) =>
    setDrafts((old) =>
      Object.fromEntries(
        Object.entries(old).map(([kind, d]) => [
          kind,
          matches(d) ? { ...d, path: undefined, collection: undefined, clean: "" } : d,
        ]),
      ),
    );

  const homeOf = (entry: SavedEntry) =>
    library.collections.find((c) => c.requests.some((r) => r.path === entry.path));

  async function removeCollection({ id, name }: Collection) {
    const filesLeft = await api.deleteCollection(id);
    detach((d) => d.collection === id);
    // A later collection may get the same id, and must not see these values.
    setVariables((old) => Object.fromEntries(Object.entries(old).filter(([key]) => key !== id)));
    rememberKeptEmpty(keptEmpty().filter((kept) => kept !== id));
    if (filesLeft) setNotice(`Deleted ${name}. Its folder is still there, because it has other files of yours in it.`);
  }

  async function remove(entry: SavedEntry, withCollection: boolean) {
    const home = homeOf(entry);
    const last = home?.requests.length === 1;
    await api.deleteRequest(entry.path);
    detach((d) => d.path === entry.path);
    try {
      if (home && withCollection) await removeCollection(home);
      else if (home && last) rememberKeptEmpty([...keptEmpty(), home.id]);
    } finally {
      const now = await api.library();
      setLibrary(now);
      // The others may have been deleted in the folder since the list was read.
      if (!last) setEmpty(now.collections.filter((c) => c.id === home?.id && c.empty));
    }
  }

  async function store(target: Draft, name: string, collection: string, replace = false) {
    const request = { ...target.request, name };
    const stored = target.path ? await api.update(target.path, request) : await api.saveNew(collection, request, replace);
    // Another screen may have the request open that this one replaced.
    detach((d) => d.path === stored.path && d.request.kind !== request.kind);
    setDrafts((old) => ({
      ...old,
      [request.kind]: { ...target, request, clean: JSON.stringify(request), path: stored.path, collection },
    }));
    setAsking(null);
    setNotice(
      stored.withheld.length
        ? {
            title:
              stored.withheld.length === 1
                ? `The value of ${stored.withheld[0]} was not saved`
                : `The values of ${stored.withheld.length} headers were not saved`,
            items: stored.withheld.length > 1 ? stored.withheld : undefined,
            ...withheldHelp(collection, () => void offerVariables(collection, stored, request)),
          }
        : "",
    );
    await loadLibrary();
    await variablesOf(collection);
  }

  /** What to do about header values that were kept out of the files. */
  const withheldHelp = (collection: string, offer?: () => void) => ({
    text:
      "Passwords and tokens are kept out of your files, so the value will be missing when you open the request again. " +
      (offer
        ? "Turn it into a secret variable, and the header will use that."
        : "Add it as a secret variable, then write the variable's name in the header, such as {{token}}."),
    action: { label: "Add a variable", run: offer ?? (() => void openVariables(collection)) },
  });

  const offerVariables = (id: string, stored: { path: string; withheld: string[] }, request: Saved) =>
    guard(async () => {
      const offers = offersFor(request.headers, stored.withheld, await variablesOf(id));
      const { collections } = await api.library();
      const collection = collections.find((c) => c.id === id);
      if (collection) setAsking({ about: "variables", collection, offers, path: stored.path });
    });

  /** Puts variables in place of header values, in the request they came from if it is still open. */
  async function applyOffers(path: string, used: Offer[]) {
    const draft = Object.values(drafts).find((d) => d.path === path);
    if (!draft) return;
    const headers = draft.request.headers.map((h) => {
      const offer = used.find((o) => o.header.name === h.name && o.header.value === h.value);
      return offer ? withVariable(h, offer.name.trim()) : h;
    });
    const next = { ...draft, request: { ...draft.request, headers } };
    // Other changes that aren't saved yet stay the person's to save.
    if (!isDirty(draft)) {
      await api.update(path, next.request);
      next.clean = JSON.stringify(next.request);
      setNotice("");
    }
    setDrafts((old) => ({ ...old, [next.request.kind]: next }));
  }

  const openVariables = (id: string, focus?: string) =>
    guard(async () => {
      await variablesOf(id);
      // Read again, because a new collection may not be on the screen's list yet.
      const { collections } = await api.library();
      const collection = collections.find((c) => c.id === id);
      if (collection) setAsking({ about: "variables", collection, focus });
    });

  function save() {
    if (!draft) return;
    const { path, collection } = draft;
    if (path && collection) void guard(() => store(draft, draft.request.name, collection));
    else setAsking({ about: "save" });
  }

  const startNew = () => current && replacing(current.id, () => show(blankDraft(current.module)));

  /** Everything the find window can reach. */
  const commands = (): Command[] => [
    ...library.collections.flatMap((collection) =>
      collection.requests.map((entry) => ({
        id: entry.path,
        label: entry.name,
        detail: [collection.name, entry.folder].filter(Boolean).join(" / "),
        mark: <b data-method={entry.method}>{entry.method || entry.kind}</b>,
        run: () => open(entry, collection.id),
      })),
    ),
    ...(current ? [{ id: ":new", label: `New ${current.label} request`, mark: <Plus />, run: startNew }] : []),
    { id: ":import", label: "Import requests", mark: <Download />, run: () => setAsking({ about: "import" }) },
    ...types
      .filter((t) => t.id !== screen)
      .map((t) => ({
        id: `:${t.id}`,
        label: `Go to ${t.label}`,
        mark: <Tile id={t.id} />,
        run: () => setScreen(t.id),
      })),
    { id: ":modules", label: "Go to Modules", mark: <Plus />, run: () => setScreen("modules") },
    { id: ":settings", label: "Settings", mark: <Settings />, run: () => setAsking({ about: "settings" }) },
    { id: ":folder", label: "Change the folder for requests", mark: <Settings />, run: () => setAsking({ about: "folder" }) },
    { id: ":tour", label: "Show the welcome tour", mark: <GraduationCap />, run: startTour },
    ...themes
      .filter((t) => t !== theme)
      .map((t) => {
        const Icon = themeIcons[t];
        return { id: `:theme-${t}`, label: `Use ${t} colors`, mark: <Icon />, run: () => setTheme(t) };
      }),
  ];

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "k") {
        e.preventDefault();
        if (!asking && !document.querySelector("dialog[open]")) setAsking({ about: "find" });
      }
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "s") {
        e.preventDefault();
        if (!asking && !empty.length && draft?.request.url.trim()) save();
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
          <Plus />
          Modules
        </button>
        <button
          className="settings-button"
          onClick={() => setAsking({ about: "settings" })}
        >
          <Settings />
          Settings
        </button>
      </nav>

      <div className="desk">
        <NoticeView notice={notice} onClose={() => setNotice("")} />
        {screen === "modules" ? (
          <div className="screen">
            <ModulesScreen
              installed={installed}
              onChange={loadModules}
              onRemove={(manifest, go) =>
                replacing(manifest.id, go, `your open ${manifest.requestType?.label} request`)
              }
            />
          </div>
        ) : (
          (sidebar || asking?.about === "tour") && (
            <LibraryPanel
              {...library}
              openPath={draft?.path}
              onOpen={open}
              onFind={() => setAsking({ about: "find" })}
              onNew={startNew}
              onImport={() => setAsking({ about: "import" })}
              onVariables={(collection) => void openVariables(collection.id)}
              onDelete={(entry) => setAsking({ about: "delete", entry })}
            />
          )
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
                  place={placeOf(own)}
                  shown={screen === t.id}
                  split={split}
                  onSplit={setSplit}
                  onSidebar={() => setSidebar(!sidebar)}
                  variables={(own.collection && variables[own.collection]) || []}
                  onChange={(request: Saved) => setDrafts((old) => ({ ...old, [t.id]: { ...old[t.id], request } }))}
                  onSave={save}
                  onVariable={(name) => own.collection && void openVariables(own.collection, name)}
                />
              </div>
            )
          );
        })}
      </div>

      {asking?.about === "find" && <Palette commands={commands()} onClose={() => setAsking(null)} />}
      {asking?.about === "save" && draft && (
        <SaveDialog
          collections={library.collections}
          suggestion={draft.request.name || draft.request.url.replace(/^\w+:\/\//, "").split(/[?#]/)[0]}
          onClose={() => setAsking(null)}
          onSave={(name, collection, replace) => store(draft, name, collection, replace)}
        />
      )}
      {asking?.about === "variables" && (
        <VariablesDialog
          title={asking.collection.name}
          start={variables[asking.collection.id] ?? []}
          secretsSaved={secretsSaved}
          focus={asking.focus}
          offers={asking.offers}
          onClose={() => setAsking(null)}
          onSave={async (rows, used) => {
            const problem = await api.saveVariables(asking.collection.id, rows);
            setVariables((old) => ({ ...old, [asking.collection.id]: rows }));
            setAsking(null);
            if (asking.path && used.length) await guard(() => applyOffers(asking.path!, used));
            if (problem) setNotice(secretsNotSaved(problem));
          }}
        />
      )}
      {asking?.about === "settings" && (
        <SettingsDialog
          theme={theme}
          onTheme={setTheme}
          secretsSaved={secretsSaved}
          onSaveSecrets={saveSecrets}
          folder={library.folder}
          onFolder={() => setAsking({ about: "folder" })}
          onTour={startTour}
          onClose={() => setAsking(null)}
        />
      )}
      {asking?.about === "folder" && (
        <FolderDialog library={library} onClose={() => setAsking(null)} onChange={changeFolder} />
      )}
      {asking?.about === "tour" && (
        <Tour
          folder={library.folder}
          secretsSaved={secretsSaved}
          onSaveSecrets={saveSecrets}
          onDone={() => {
            remember("tour", "done");
            setAsking(null);
          }}
          onLater={() => setAsking(null)}
        />
      )}
      {asking?.about === "delete" && (
        <DeleteDialog
          entry={asking.entry}
          last={homeOf(asking.entry)?.requests.length === 1 ? homeOf(asking.entry) : undefined}
          onClose={() => setAsking(null)}
          onDelete={(withCollection) => {
            const { entry } = asking;
            setAsking(null);
            void guard(() => remove(entry, withCollection));
          }}
        />
      )}
      {!asking && empty.length > 0 && (
        <EmptyDialog
          collections={empty}
          onClose={() => setEmpty([])}
          onDecide={(chosen) => {
            rememberKeptEmpty([...keptEmpty(), ...empty.filter((c) => !chosen.includes(c)).map((c) => c.id)]);
            setEmpty([]);
            void guard(async () => {
              try {
                for (const collection of chosen) await removeCollection(collection);
              } finally {
                await loadLibrary();
              }
            });
          }}
        />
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
          collections={library.collections}
          variablesOf={variablesOf}
          onClose={() => setAsking(null)}
          onFindModules={() => {
            setAsking(null);
            setScreen("modules");
          }}
          onOpen={(request) => replacing("http", () => show(openDraft(request)))}
          onImported={(done, found, into) => {
            setVariables((old) => ({ ...old, [done.collection]: found }));
            setAsking(null);
            const said = importNotice(done, into);
            const help = withheldHelp(done.collection);
            setNotice(
              done.withheld.length
                ? {
                    title: done.withheld.length === 1 ? "One secret was not saved" : `${done.withheld.length} secrets were not saved`,
                    items: done.withheld,
                    ...help,
                    text: [said, help.text].filter(Boolean).join(" "),
                  }
                : done.secretsProblem
                  ? secretsNotSaved(done.secretsProblem)
                  : said,
            );
            // An open request that was replaced would otherwise write the old version back.
            detach((d) => d.path !== undefined && done.replaced.includes(d.path) && (isDirty(d) || d.request.kind !== "http"));
            void guard(async () => {
              const shown = drafts.http;
              if (shown?.path && done.replaced.includes(shown.path) && !isDirty(shown)) {
                const { path, collection } = shown;
                const request = await api.readRequest(path);
                setDrafts((old) => (old.http === shown ? { ...old, http: openDraft(request, { path, collection }) } : old));
              }
              await loadLibrary();
            });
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
