import { Check, Copy } from "lucide-react";
import { useEffect, useMemo, useState } from "react";
import type { Answer } from "./api";
import { Editor } from "./Editor";

const size = (bytes: number) =>
  bytes < 1000 ? `${bytes} B` : bytes < 1e6 ? `${(bytes / 1000).toFixed(1)} KB` : `${(bytes / 1e6).toFixed(1)} MB`;
const time = (ms: number) => (ms < 1000 ? `${Math.round(ms)} ms` : `${(ms / 1000).toFixed(2)} s`);

function tidy(body: string): { text: string; json: boolean } {
  // Reformatting very large answers would freeze the window.
  if (body.length > 2_000_000 || !/^\s*[[{]/.test(body)) return { text: body, json: false };
  try {
    const value: unknown = JSON.parse(body);
    // Numbers too long for JavaScript would be silently rounded, so leave those as sent.
    if (/\d{16,}/.test(body)) return { text: body, json: true };
    return { text: JSON.stringify(value, null, 2), json: true };
  } catch {
    return { text: body, json: false };
  }
}

export function AnswerPanel({ answer }: { answer: Answer }) {
  const [tab, setTab] = useState<"body" | "headers" | "timing">("body");
  const body = useMemo(() => tidy(answer.body), [answer.body]);
  const mood = answer.status >= 400 ? "bad" : answer.status >= 300 ? "moved" : "good";
  const wait = answer.waitMs ?? 0;
  const total = wait + (answer.downloadMs ?? 0);

  return (
    <section className="answer" aria-label="Answer">
      <header className="verdict">
        <strong className={mood}>
          {answer.status} <span>{answer.statusText}</span>
        </strong>
        {answer.size !== undefined && (
          <dl>
            <div>
              <dt>Time</dt>
              <dd>{time(total)}</dd>
            </div>
            <div>
              <dt>Size</dt>
              <dd>{size(answer.size)}</dd>
            </div>
          </dl>
        )}
      </header>
      <nav className="tabs">
        <button aria-pressed={tab === "body"} onClick={() => setTab("body")}>
          Body
        </button>
        <button aria-pressed={tab === "headers"} onClick={() => setTab("headers")}>
          Headers <small>{answer.headers.length}</small>
        </button>
        {total > 0 && (
          <button aria-pressed={tab === "timing"} onClick={() => setTab("timing")}>
            Timing
          </button>
        )}
        {tab === "body" && answer.body !== "" && answer.encoding !== "base64" && <CopyButton text={body.text} />}
      </nav>
      {tab === "body" && answer.truncated && <p className="notice">Only the first 20 MB is shown.</p>}
      {tab === "headers" ? (
        <table className="pairs">
          <tbody>
            {answer.headers.map((h, i) => (
              <tr key={i}>
                <th scope="row">{h.name}</th>
                <td>{h.value}</td>
              </tr>
            ))}
          </tbody>
        </table>
      ) : tab === "timing" ? (
        <dl className="timing">
          {[
            { label: "Waiting", ms: wait, before: 0 },
            { label: "Downloading", ms: total - wait, before: wait },
          ].map((part) => (
            <div key={part.label}>
              <dt>{part.label}</dt>
              <dd>{time(part.ms)}</dd>
              <span aria-hidden="true">
                <i style={{ marginLeft: `${(part.before / total) * 100}%`, width: `${(part.ms / total) * 100}%` }} />
              </span>
            </div>
          ))}
        </dl>
      ) : answer.encoding === "base64" ? (
        <p className="notice">This answer is binary data, so there is no text to show.</p>
      ) : answer.body === "" ? (
        <p className="notice">The answer has no body.</p>
      ) : (
        <Editor label="Answer body" value={body.text} json={body.json} />
      )}
    </section>
  );
}

function CopyButton({ text }: { text: string }) {
  const [state, setState] = useState<"" | "Copied" | "Couldn't copy">("");
  useEffect(() => {
    if (!state) return;
    const timer = setTimeout(() => setState(""), 1500);
    return () => clearTimeout(timer);
  }, [state]);
  return (
    <button
      className="copy"
      onClick={() =>
        navigator.clipboard.writeText(text).then(
          () => setState("Copied"),
          () => setState("Couldn't copy"),
        )
      }
    >
      {state === "Copied" ? <Check /> : <Copy />}
      <span aria-live="polite">{state || "Copy"}</span>
    </button>
  );
}
