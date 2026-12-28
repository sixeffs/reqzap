import { ChevronRight, FileText, Lock } from "lucide-react";
import { useEffect, useId, useLayoutEffect, useRef, useState, type CSSProperties, type ReactNode } from "react";
import { SecretsChoice } from "./Secrets";

type Props = {
  folder: string;
  secretsSaved: boolean;
  onSaveSecrets: (on: boolean) => Promise<void>;
  /** The person finished or skipped it, so it doesn't come back by itself. */
  onDone: () => void;
  /** Closed with Escape. It shows again at the next start. */
  onLater: () => void;
};

/** `at` finds the part of the window a step is about. The first one on screen is used. */
type Step = { title: string; at?: string[]; body: ReactNode };

export function Tour({ folder, secretsSaved, onSaveSecrets, onDone, onLater }: Props) {
  const steps: Step[] = [
    {
      title: "Welcome to Reqzap",
      body: (
        <p>
          Here you send requests to an API and read its answers. What you save stays on this computer. This short tour
          shows where things are, and how your secrets are protected.
        </p>
      ),
    },
    {
      title: "Pick a kind of request",
      at: [".rail"],
      body: (
        <p>
          HTTP is ready to use. Open <b>Modules</b> to add others, such as GraphQL or WebSocket, or to import from
          Postman or cURL.
        </p>
      ),
    },
    {
      title: "Send a request",
      at: [".address"],
      body: <p>Type an address here and send it. The answer appears beside your request, or below it in a narrow window.</p>,
    },
    {
      title: "Keep your requests",
      at: [".library"],
      body: (
        <>
          <p>
            <b>Save</b> puts a request into a collection, and your collections are listed here. Each request is a text
            file in this folder:
          </p>
          <code className="path">{folder}</code>
          <p>
            You can choose another folder in <b>Settings</b>.
          </p>
        </>
      ),
    },
    {
      title: "Reuse values with variables",
      at: [".variables-of", ".library"],
      body: (
        <>
          <p>
            Every collection has a <b>Variables</b> button beside its name. Save a value there once, then write its name
            in braces in any address, header or body.
          </p>
          <div className="picture" aria-hidden="true">
            <p>
              <ChevronRight />
              <b>My requests</b>
              <span className="spotted">
                Variables
              </span>
            </p>
            <p>
              <code>
                <mark>{"{{host}}"}</mark>/users
              </code>
              becomes
              <code>https://api.example.com/users</code>
            </p>
          </div>
        </>
      ),
    },
    {
      title: "Where variables are saved",
      body: (
        <dl className="places">
          <div>
            <FileText />
            <dt>Normal variables</dt>
            <dd>
              Saved as readable text in the collection's folder, so you can share them. Anyone who gets the folder can
              read them.
            </dd>
          </div>
          <div>
            <Lock />
            <dt>Secret variables</dt>
            <dd>
              Tick <b>Secret</b> for a password or token. Only its name goes into the folder, never its value.
            </dd>
          </div>
        </dl>
      ),
    },
    {
      title: "Your secrets, when you close Reqzap",
      at: [".rail .settings-button"],
      body: (
        <>
          <SecretsChoice saved={secretsSaved} onChange={onSaveSecrets} />
          <p>
            You can change this in <b>Settings</b> at any time, and see this tour again there.
          </p>
        </>
      ),
    },
  ];

  const [index, setIndex] = useState(0);
  const step = steps[index];
  const last = index === steps.length - 1;
  const box = useRef<HTMLDialogElement>(null);
  const card = useRef<HTMLDivElement>(null);
  const heading = useRef<HTMLHeadingElement>(null);
  const id = useId();
  const [spot, setSpot] = useState<CSSProperties>();
  const [place, setPlace] = useState<CSSProperties>();

  useEffect(() => box.current?.showModal(), []);
  // Screen readers read the new step, and Enter doesn't press a button by accident.
  useEffect(() => heading.current?.focus(), [index]);

  useLayoutEffect(() => {
    const target = step.at?.map((s) => document.querySelector(s)).find((e) => e?.getClientRects().length);
    if (target && !target.closest(".rail")) target.scrollIntoView({ block: "nearest" });
    const arrange = () => {
      const { offsetWidth: width, offsetHeight: height } = card.current!;
      const area = target?.getBoundingClientRect();
      const keep = (at: number, size: number, room: number) => Math.max(12, Math.min(at, room - size - 12));
      if (!area) {
        setSpot(undefined);
        setPlace({ left: (innerWidth - width) / 2, top: keep((innerHeight - height) / 2, height, innerHeight) });
        return;
      }
      setSpot({ left: area.left - 4, top: area.top - 4, width: area.width + 8, height: area.height + 8 });
      const beside = area.right + 20 + width < innerWidth;
      setPlace({
        left: keep(beside ? area.right + 20 : area.left, width, innerWidth),
        top: keep(beside ? area.top : area.bottom + 20, height, innerHeight),
      });
    };
    arrange();
    // The card grows when a warning appears in it.
    const sizes = new ResizeObserver(arrange);
    sizes.observe(card.current!);
    sizes.observe(document.documentElement);
    return () => sizes.disconnect();
  }, [index]);

  return (
    <dialog ref={box} className="tour" aria-labelledby={id} onClose={onLater}>
      <div className={spot ? "spot" : "spot nowhere"} style={spot} />
      <div className="card" ref={card} style={place}>
        <h2 id={id} ref={heading} tabIndex={-1}>
          {step.title}
        </h2>
        {step.body}
        <footer>
          <span aria-label={`Step ${index + 1} of ${steps.length}`}>
            {index + 1} / {steps.length}
          </span>
          {!last && <button onClick={onDone}>Skip tour</button>}
          {index > 0 && <button onClick={() => setIndex(index - 1)}>Back</button>}
          <button className="primary" onClick={() => (last ? onDone() : setIndex(index + 1))}>
            {last ? "Done" : index ? "Next" : "Show me around"}
          </button>
        </footer>
      </div>
    </dialog>
  );
}
