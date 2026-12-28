import { Search } from "lucide-react";
import { useEffect, useRef, useState, type ReactNode } from "react";

export type Command = { id: string; label: string; detail?: string; mark: ReactNode; run: () => void };

/** Finds a saved request or an action by typing part of its name. */
export function Palette({ commands, onClose }: { commands: Command[]; onClose: () => void }) {
  const box = useRef<HTMLDialogElement>(null);
  const [text, setText] = useState("");
  const [at, setAt] = useState(0);
  useEffect(() => box.current?.showModal(), []);

  const words = text.toLowerCase().split(/\s+/).filter(Boolean);
  const found = commands
    .filter((c) => {
      const all = `${c.label} ${c.detail ?? ""}`.toLowerCase();
      return words.every((w) => all.includes(w));
    })
    .slice(0, 50);
  const chosen = Math.min(at, found.length - 1);
  useEffect(() => {
    box.current?.querySelector('[aria-selected="true"]')?.scrollIntoView({ block: "nearest" });
  }, [chosen]);

  function run(command?: Command) {
    if (!command) return;
    onClose();
    command.run();
  }

  return (
    <dialog
      ref={box}
      className="palette"
      aria-label="Find"
      onCancel={(e) => {
        e.preventDefault();
        onClose();
      }}
      onClick={(e) => e.target === box.current && onClose()}
    >
      <label className="find">
        <Search />
        <input
          id="find"
          role="combobox"
          aria-label="Find a request or action"
          aria-expanded="true"
          aria-controls="found"
          aria-activedescendant={found[chosen] && `found-${chosen}`}
          placeholder="Find a request or action"
          autoComplete="off"
          spellCheck={false}
          value={text}
          onChange={(e) => {
            setText(e.target.value);
            setAt(0);
          }}
          onKeyDown={(e) => {
            if (e.key === "Enter") {
              e.preventDefault();
              run(found[chosen]);
            }
            const step = e.key === "ArrowDown" ? 1 : e.key === "ArrowUp" ? -1 : 0;
            if (step && found.length) {
              e.preventDefault();
              setAt((chosen + step + found.length) % found.length);
            }
          }}
        />
      </label>
      <ul id="found" role="listbox" aria-label="Results">
        {found.map((c, i) => (
          <li
            key={c.id}
            id={`found-${i}`}
            role="option"
            aria-selected={i === chosen}
            onPointerMove={() => setAt(i)}
            onClick={() => run(c)}
          >
            <span className="mark">{c.mark}</span>
            <span>{c.label}</span>
            {c.detail && <small>{c.detail}</small>}
          </li>
        ))}
      </ul>
      {found.length === 0 && <p className="notice">Nothing matches “{text.trim()}”.</p>}
    </dialog>
  );
}
