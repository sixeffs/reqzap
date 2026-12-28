import { CircleAlert, ShieldAlert, X } from "lucide-react";
import { useEffect, useRef } from "react";

/** Something the person has to know about. It stays until they have dealt with it. */
export type Important = {
  title: string;
  text: string;
  /** What it is about, such as the headers whose value wasn't saved. */
  items?: string[];
  action?: { label: string; run: () => void };
};
/** Plain text is a passing remark, and shows in the corner. */
export type Notice = string | Important;

export function NoticeView({ notice, onClose }: { notice: Notice; onClose: () => void }) {
  const box = useRef<HTMLElement>(null);
  // The same notice can come back, for example at the next save, and has to be noticed again.
  useEffect(() => {
    box.current?.getAnimations().forEach((a) => {
      a.cancel();
      a.play();
    });
  }, [notice]);

  if (!notice) return null;
  if (typeof notice === "string") {
    return (
      <p className="toast" role="alert">
        <CircleAlert />
        {notice}
        <button className="icon" aria-label="Dismiss" onClick={onClose}>
          <X />
        </button>
      </p>
    );
  }
  const { title, text, items, action } = notice;
  return (
    <section ref={box} className="important" role="alert">
      <span className="symbol" aria-hidden="true">
        <ShieldAlert />
      </span>
      <div>
        <h2>{title}</h2>
        {items && (
          <ul>
            {items.map((item, i) => (
              <li key={i}>{item}</li>
            ))}
          </ul>
        )}
        <p>{text}</p>
      </div>
      <footer>
        {action && (
          <button className="primary" onClick={action.run}>
            {action.label}
          </button>
        )}
        <button onClick={onClose}>Got it</button>
      </footer>
    </section>
  );
}
