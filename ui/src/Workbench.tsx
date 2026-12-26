import { useEffect, useRef, useState } from "react";
import { api, type Answer, type Entry, type Field, type Installed } from "./api";
import { AnswerPanel } from "./Answer";
import { Editor } from "./Editor";

const METHODS = ["GET", "POST", "PUT", "PATCH", "DELETE", "HEAD", "OPTIONS"];

/** One request screen: plain HTTP without a module, or whatever the module describes. */
export function Workbench({ module }: { module?: Installed }) {
  const type = module?.manifest.requestType;
  const live = type?.live ?? false;
  const parts = type?.fields ?? [];

  const [method, setMethod] = useState("GET");
  const [url, setUrl] = useState("");
  const [headers, setHeaders] = useState<Field[]>([]);
  const [body, setBody] = useState("");
  const [values, setValues] = useState<Record<string, string>>({});
  const [tab, setTab] = useState(module ? (parts[0]?.id ?? "headers") : "headers");
  const [answer, setAnswer] = useState<Answer | null>(null);
  const [log, setLog] = useState<(Entry & { at: string })[]>([]);
  const [error, setError] = useState("");
  const [runId, setRunId] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  // Leaving the module for good closes its connection.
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
    try {
      if (!module) {
        const sendsBody = method !== "GET" && method !== "HEAD";
        setAnswer(await api.sendHttp({ method, url, headers, body: sendsBody ? body : null }));
        return;
      }
      const id = crypto.randomUUID();
      active.current = id;
      setRunId(id);
      setLog([]);
      const input = parts.map((p) => ({ name: p.id, value: values[p.id] ?? "" }));
      const done = await api.run({ runId: id, module: module.manifest.id, url, input, headers }, (entry) =>
        setLog((old) => [...old.slice(-999), { ...entry, at: new Date().toLocaleTimeString() }]),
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
    ...parts.map((p) => ({ id: p.id, label: p.label })),
    { id: "headers", label: "Headers" },
    ...(module ? [] : [{ id: "body", label: "Body" }]),
  ];
  const field = parts.find((p) => p.id === tab);

  return (
    <main className="bench">
      <form
        className="address"
        onSubmit={(e) => {
          e.preventDefault();
          if (runId) void api.stop(runId);
          else if (!busy) void send();
        }}
      >
        {!module && (
          <select id="method" aria-label="Method" value={method} onChange={(e) => setMethod(e.target.value)}>
            {METHODS.map((m) => (
              <option key={m}>{m}</option>
            ))}
          </select>
        )}
        <input
          id="address"
          aria-label="Address"
          value={url}
          onChange={(e) => setUrl(e.target.value)}
          placeholder={type?.urlPlaceholder || "https://api.example.com/things"}
          spellCheck={false}
          autoCapitalize="off"
          autoCorrect="off"
        />
        <button className="primary" disabled={!url.trim() || (busy && !runId)}>
          {runId ? (live ? "Disconnect" : "Stop") : busy ? "Sending…" : live ? "Connect" : "Send"}
        </button>
      </form>

      <section className="compose" aria-label="Request">
        <nav className="tabs">
          {tabs.map((t) => (
            <button key={t.id} aria-pressed={tab === t.id} onClick={() => setTab(t.id)}>
              {t.label}
            </button>
          ))}
        </nav>
        {tab === "headers" ? (
          <HeaderRows rows={headers} onChange={setHeaders} />
        ) : tab === "body" ? (
          <Editor label="Request body" value={body} onChange={setBody} json />
        ) : field?.kind === "text" ? (
          <input
            className="single"
            aria-label={field.label}
            value={values[field.id] ?? ""}
            onChange={(e) => setValues({ ...values, [field.id]: e.target.value })}
          />
        ) : field ? (
          <Editor
            key={field.id}
            label={field.label}
            value={values[field.id] ?? ""}
            onChange={(v) => setValues((old) => ({ ...old, [field.id]: v }))}
            json={field.kind === "json"}
          />
        ) : null}
        {!module && tab === "body" && (method === "GET" || method === "HEAD") && (
          <p className="notice">{method} requests are sent without a body.</p>
        )}
      </section>

      <div className="result" aria-live="polite">
        {error ? (
          <p className="error" role="alert">
            {error}
          </p>
        ) : live && (runId || log.length > 0) ? (
          <Log entries={log} onSay={runId ? (text) => api.say(runId, text) : undefined} />
        ) : answer ? (
          <AnswerPanel answer={answer} />
        ) : (
          <div className="empty">
            <p>{busy ? "Waiting for the server…" : live ? "Connect to see messages here." : "Send a request to see the answer here."}</p>
          </div>
        )}
      </div>
    </main>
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
            aria-label={`Remove header ${i + 1}`}
            disabled={i === rows.length}
            onClick={() => onChange(rows.filter((_, r) => r !== i))}
          >
            ×
          </button>
        </div>
      ))}
    </div>
  );
}

function Log({ entries, onSay }: { entries: (Entry & { at: string })[]; onSay?: (text: string) => Promise<void> }) {
  const [text, setText] = useState("");
  const end = useRef<HTMLLIElement>(null);
  useEffect(() => end.current?.scrollIntoView({ block: "nearest" }), [entries]);
  return (
    <section className="log" aria-label="Messages">
      <ol>
        {entries.map((entry, i) => (
          <li key={i} className={entry.kind}>
            <pre>{entry.text}</pre>
            <time>{entry.at}</time>
          </li>
        ))}
        <li ref={end} aria-hidden="true" />
      </ol>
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
    </section>
  );
}
