import { ArrowDown, ArrowUp, ChevronDown, PanelLeft, X } from "lucide-react";
import { useEffect, useRef, useState, type CSSProperties } from "react";
import { api, type Answer, type Entry, type Field, type Installed, type Saved, type Variable } from "./api";
import { AnswerPanel } from "./Answer";
import { isDirty, type Draft } from "./drafts";
import { Editor } from "./Editor";
import { clampSplit, shortcut } from "./prefs";
import { ProblemCard } from "./Problem";
import { Tile } from "./Tile";

const METHODS = ["GET", "POST", "PUT", "PATCH", "DELETE", "HEAD", "OPTIONS"];

type Props = {
  module?: Installed;
  draft: Draft;
  /** Where the request is saved: its collection, then its folder. */
  place: string[];
  variables: Variable[];
  shown: boolean;
  split: number;
  onSplit: (share: number) => void;
  onSidebar: () => void;
  onChange: (request: Saved) => void;
  onSave: () => void;
  /** Opens the variables of the request's collection at this name. */
  onVariable: (name: string) => void;
};

/** One request screen: plain HTTP without a module, or whatever the module describes. */
export function Workbench(props: Props) {
  const { module, draft, place, variables, shown, split, onSplit, onSidebar, onChange, onSave, onVariable } = props;
  const type = module?.manifest.requestType;
  const live = type?.live ?? false;
  const lines = type?.fields.filter((f) => f.kind === "text") ?? [];
  const boxes = type?.fields.filter((f) => f.kind !== "text") ?? [];
  const { method, url, headers, body, fields } = draft.request;
  const set = (change: Partial<Saved>) => onChange({ ...draft.request, ...change });

  const [tab, setTab] = useState(boxes[0]?.id ?? "headers");
  const [answer, setAnswer] = useState<Answer | null>(null);
  const [log, setLog] = useState<(Entry & { at: string })[]>([]);
  const [error, setError] = useState("");
  const [runId, setRunId] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  // Opening another request closes its connection.
  const active = useRef<string | null>(null);
  useEffect(
    () => () => {
      if (active.current) void api.stop(active.current);
    },
    [],
  );

  async function send() {
    setBusy(true);
    setError("");
    setAnswer(null);
    // A secret is empty after a restart. Sending it like that would only look like a wrong password.
    const known = variables.filter((v) => !v.secret || v.value).map(({ name, value }) => ({ name, value }));
    try {
      if (!module) {
        const sendsBody = method !== "GET" && method !== "HEAD";
        setAnswer(await api.sendHttp({ method, url, headers, body: sendsBody ? body : null }, known));
        return;
      }
      const id = crypto.randomUUID();
      active.current = id;
      setRunId(id);
      setLog([]);
      const input = [...lines, ...boxes].map((f) => ({ name: f.id, value: fields[f.id] ?? "" }));
      const done = await api.run(
        { runId: id, module: module.manifest.id, url, input, headers, variables: known },
        (entry) => setLog((old) => [...old.slice(-999), { ...entry, at: new Date().toLocaleTimeString() }]),
      );
      setAnswer(done.response);
      if (done.stopped && live) {
        setLog((old) => [...old, { kind: "info", text: "Disconnected", at: new Date().toLocaleTimeString() }]);
      }
    } catch (e) {
      setError(String(e));
    } finally {
      active.current = null;
      setRunId(null);
      setBusy(false);
    }
  }

  const tabs = [
    ...boxes.map((p) => ({ id: p.id, label: p.label })),
    { id: "headers", label: "Headers" },
    ...(module ? [] : [{ id: "body", label: "Body" }]),
  ];
  const field = boxes.find((p) => p.id === tab);

  const form = useRef<HTMLFormElement>(null);
  useEffect(() => {
    if (!shown) return;
    const onKey = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key === "Enter" && !document.querySelector("dialog[open]")) {
        // Before the editor sees it, which would add a line.
        e.preventDefault();
        e.stopPropagation();
        if (!e.repeat) form.current?.requestSubmit(form.current.querySelector<HTMLButtonElement>(".primary"));
      }
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, [shown]);

  const unsaved = isDirty(draft);

  return (
    <main className="bench">
      <header className="crumbs">
        <button className="icon" aria-label="Show or hide saved requests" title="Saved requests" onClick={onSidebar}>
          <PanelLeft />
        </button>
        <p>
          {place.map((step, i) => (
            <span key={i}>{step}</span>
          ))}
          <b>{draft.request.name || "Untitled request"}</b>
        </p>
        {unsaved && <small>Not saved</small>}
        <button disabled={!url.trim()} title={shortcut("S")} onClick={onSave}>
          Save
        </button>
      </header>
      <form
        ref={form}
        className="address"
        onSubmit={(e) => {
          e.preventDefault();
          if (runId) void api.stop(runId);
          else if (!busy) void send();
        }}
      >
        {!module && (
          <span className="pick" data-method={method}>
            <select id="method" aria-label="Method" value={method} onChange={(e) => set({ method: e.target.value })}>
              {/* An imported request can use a method that isn't on the usual list. */}
              {[...new Set([...METHODS, method])].map((m) => (
                <option key={m}>{m}</option>
              ))}
            </select>
            <ChevronDown />
          </span>
        )}
        <input
          id="address"
          aria-label="Address"
          value={url}
          onChange={(e) => set({ url: e.target.value })}
          placeholder={type?.urlPlaceholder || "https://api.example.com/things"}
          spellCheck={false}
          autoCapitalize="off"
          autoCorrect="off"
        />
        <button className="primary" title={shortcut("Enter")} disabled={!url.trim() || (busy && !runId)}>
          {runId ? (live ? "Disconnect" : "Stop") : busy ? "Sending…" : live ? "Connect" : "Send"}
        </button>
      </form>

      <div className="panes" style={{ "--split": split } as CSSProperties}>
        <section className="compose" aria-label="Request">
          {lines.map((f) => (
            <label className="field" key={f.id}>
              {f.label}
              <input
                value={fields[f.id] ?? ""}
                onChange={(e) => set({ fields: { ...fields, [f.id]: e.target.value } })}
                spellCheck={false}
              />
            </label>
          ))}
          <nav className="tabs">
            {tabs.map((t) => (
              <button key={t.id} aria-pressed={tab === t.id} onClick={() => setTab(t.id)}>
                {t.label}
                {t.id === "headers" && headers.length > 0 && <small>{headers.length}</small>}
              </button>
            ))}
          </nav>
          {tab === "headers" ? (
            <HeaderRows rows={headers} onChange={(rows) => set({ headers: rows })} />
          ) : tab === "body" ? (
            <Editor label="Request body" value={body} onChange={(text) => set({ body: text })} json />
          ) : field ? (
            <Editor
              key={field.id}
              label={field.label}
              value={fields[field.id] ?? ""}
              onChange={(text) => set({ fields: { ...fields, [field.id]: text } })}
              json={field.kind === "json"}
            />
          ) : null}
          {!module && tab === "body" && (method === "GET" || method === "HEAD") && (
            <p className="notice">{method} requests are sent without a body.</p>
          )}
        </section>

        <Divider split={split} onSplit={onSplit} />

        <div className="result" aria-live="polite">
          {error ? (
            <ProblemCard
              error={error}
              address={url}
              onVariable={(name) =>
                draft.collection ? (
                  <button className="primary" onClick={() => onVariable(name)}>
                    Add its value
                  </button>
                ) : (
                  <>
                    <p>Variables belong to a collection, so save this request in one first.</p>
                    <button className="primary" onClick={onSave}>
                      Save request
                    </button>
                  </>
                )
              }
            />
          ) : live && (runId || log.length > 0) ? (
            <Log entries={log} canTalk={!type?.listenOnly} onSay={runId ? (text) => api.say(runId, text) : undefined} />
          ) : answer ? (
            <AnswerPanel answer={answer} />
          ) : (
            <div className={busy ? "empty busy" : "empty"}>
              <Tile id={module?.manifest.id ?? "http"} />
              <p>
                {busy
                  ? "Waiting for the server…"
                  : live
                    ? "Connect to see messages here."
                    : "Send a request to see the answer here."}
              </p>
              {!busy && (
                <dl>
                  <dt>{live ? "Connect" : "Send"}</dt>
                  <dd>
                    <kbd>{shortcut("Enter")}</kbd>
                  </dd>
                  <dt>Save</dt>
                  <dd>
                    <kbd>{shortcut("S")}</kbd>
                  </dd>
                  <dt>Find a request</dt>
                  <dd>
                    <kbd>{shortcut("K")}</kbd>
                  </dd>
                </dl>
              )}
            </div>
          )}
        </div>
      </div>
    </main>
  );
}

/** Drag it, or focus it and use the arrow keys, to share the space differently. */
function Divider({ split, onSplit }: { split: number; onSplit: (share: number) => void }) {
  return (
    <div
      className="divider"
      role="separator"
      tabIndex={0}
      aria-label="Resize request and answer"
      aria-valuemin={25}
      aria-valuemax={75}
      aria-valuenow={Math.round(split * 100)}
      onPointerDown={(e) => {
        e.preventDefault();
        e.currentTarget.setPointerCapture(e.pointerId);
      }}
      onPointerMove={(e) => {
        if (!e.currentTarget.hasPointerCapture(e.pointerId)) return;
        const panes = e.currentTarget.parentElement!;
        const area = panes.getBoundingClientRect();
        // In a narrow window the two sit above each other.
        const stacked = getComputedStyle(panes).flexDirection === "column";
        onSplit(clampSplit(stacked ? (e.clientY - area.top) / area.height : (e.clientX - area.left) / area.width));
      }}
      onDoubleClick={() => onSplit(0.44)}
      onKeyDown={(e) => {
        const step = { ArrowLeft: -0.03, ArrowUp: -0.03, ArrowRight: 0.03, ArrowDown: 0.03 }[e.key];
        if (!step) return;
        e.preventDefault();
        onSplit(clampSplit(split + step));
      }}
    />
  );
}

function HeaderRows({ rows, onChange }: { rows: Field[]; onChange: (rows: Field[]) => void }) {
  // The last, blank row is where typing adds a new header.
  const shown = [...rows, { name: "", value: "" }];
  const edit = (index: number, change: Partial<Field>) =>
    onChange(
      shown
        .map((row, i) => (i === index ? { ...row, ...change } : row))
        .filter((row, i) => i < rows.length || row.name || row.value),
    );
  return (
    <div className="headers">
      {shown.map((row, i) => (
        <div className="row" key={i}>
          <input
            aria-label={`Header ${i + 1} name`}
            placeholder="Name"
            value={row.name}
            onChange={(e) => edit(i, { name: e.target.value })}
            spellCheck={false}
          />
          <input
            aria-label={`Header ${i + 1} value`}
            placeholder="Value"
            value={row.value}
            onChange={(e) => edit(i, { value: e.target.value })}
            spellCheck={false}
          />
          <button
            className="icon"
            aria-label={`Remove header ${i + 1}`}
            disabled={i === rows.length}
            onClick={() => onChange(rows.filter((_, r) => r !== i))}
          >
            <X />
          </button>
        </div>
      ))}
    </div>
  );
}

type LogProps = {
  entries: (Entry & { at: string })[];
  canTalk: boolean;
  onSay?: (text: string) => Promise<void>;
};

function Log({ entries, canTalk, onSay }: LogProps) {
  const [text, setText] = useState("");
  const end = useRef<HTMLLIElement>(null);
  useEffect(() => {
    // Newer browsers return a promise here, which React would mistake for a clean-up function.
    end.current?.scrollIntoView({ block: "nearest" });
  }, [entries]);
  return (
    <section className="log" aria-label="Messages">
      <ol>
        {entries.map((entry, i) => (
          <li key={i} className={entry.kind}>
            {entry.kind === "sent" && <ArrowUp aria-label="Sent" />}
            {entry.kind === "received" && <ArrowDown aria-label="Received" />}
            <pre>{entry.text}</pre>
            <time>{entry.at}</time>
          </li>
        ))}
        <li ref={end} aria-hidden="true" />
      </ol>
      {canTalk && (
        <form
          onSubmit={(e) => {
            e.preventDefault();
            if (text && onSay) void onSay(text).then(() => setText(""));
          }}
        >
          <input
            id="message"
            aria-label="Message"
            placeholder={onSay ? "Type a message" : "Connect again to send messages"}
            disabled={!onSay}
            value={text}
            onChange={(e) => setText(e.target.value)}
          />
          <button className="primary" disabled={!onSay || !text}>
            Send
          </button>
        </form>
      )}
    </section>
  );
}
