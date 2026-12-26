import { useMemo, useState } from "react";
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
  const [tab, setTab] = useState<"body" | "headers">("body");
  const body = useMemo(() => tidy(answer.body), [answer.body]);
  const mood = answer.status >= 400 ? "bad" : answer.status >= 300 ? "moved" : "good";
  const wait = answer.waitMs ?? 0;
  const total = wait + (answer.downloadMs ?? 0);

  return (
    <section className="answer" aria-label="Answer">
      <header className={`verdict ${mood}`}>
        <strong>{answer.status}</strong>
        <span className="reason">{answer.statusText}</span>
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
      {total > 0 && (
        <div className="timing">
          <span style={{ flexGrow: wait }} />
          <span style={{ flexGrow: total - wait }} />
          <p>
            Waited {time(wait)}, downloaded in {time(total - wait)}
          </p>
        </div>
      )}
      <nav className="tabs">
        <button aria-pressed={tab === "body"} onClick={() => setTab("body")}>
          Body
        </button>
        <button aria-pressed={tab === "headers"} onClick={() => setTab("headers")}>
          Headers <small>{answer.headers.length}</small>
        </button>
      </nav>
      {answer.truncated && <p className="notice">Only the first 20 MB is shown.</p>}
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
