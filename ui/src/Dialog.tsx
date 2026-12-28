import { X } from "lucide-react";
import { useEffect, useId, useRef, type ReactNode } from "react";
import { Tile } from "./Tile";

type Props = { title: string; mark?: string; onClose: () => void; children: ReactNode };

/** A window over the app. Escape closes it. */
export function Dialog({ title, mark, onClose, children }: Props) {
  const box = useRef<HTMLDialogElement>(null);
  const id = useId();
  useEffect(() => box.current?.showModal(), []);
  return (
    <dialog
      ref={box}
      aria-labelledby={id}
      onCancel={(e) => {
        e.preventDefault();
        onClose();
      }}
    >
      <header>
        {mark && <Tile id={mark} />}
        <h2 id={id}>{title}</h2>
      </header>
      {children}
      {/* Last, so that a window with fields starts with the first of them focused. */}
      <button type="button" className="icon close" aria-label="Close" onClick={onClose}>
        <X />
      </button>
    </dialog>
  );
}
