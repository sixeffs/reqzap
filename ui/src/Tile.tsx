import {
  CodeXml,
  FolderInput,
  Globe,
  Plug,
  Radio,
  SquareFunction,
  Terminal,
  Waypoints,
  type LucideIcon,
} from "lucide-react";

/**
 * Symbols for HTTP and the official modules. These are plain Lucide icons on purpose: the official
 * GraphQL, gRPC and Postman logos are trademarks, and an open-source license doesn't cover those.
 */
const symbols: Record<string, { icon: LucideIcon; back: string; front: string }> = {
  http: { icon: Globe, back: "var(--ember)", front: "var(--wine)" },
  events: { icon: Radio, back: "var(--citron)", front: "var(--wine)" },
  websocket: { icon: Plug, back: "var(--berry)", front: "#fff" },
  graphql: { icon: Waypoints, back: "var(--blush)", front: "var(--wine)" },
  grpc: { icon: SquareFunction, back: "var(--citron)", front: "var(--wine)" },
  soap: { icon: CodeXml, back: "var(--blush)", front: "var(--wine)" },
  "import-curl": { icon: Terminal, back: "var(--berry)", front: "#fff" },
  "import-postman": { icon: FolderInput, back: "var(--ember)", front: "var(--wine)" },
};

const colours = ["var(--ember)", "var(--citron)", "var(--blush)", "var(--berry)"];
const shapes = [
  "M0 0H10V10A10 10 0 0 1 0 0Z",
  "M10 0V10H0A10 10 0 0 1 10 0Z",
  "M0 10V0L10 10Z",
  "M0 0H10V10H5A5 5 0 0 1 0 5Z",
  "M5 0A5 5 0 1 1 5 10A5 5 0 1 1 5 0Z",
  "M0 0H10A10 10 0 0 1 0 10Z",
];

function hash(text: string) {
  let h = 2166136261;
  for (const c of text) h = Math.imul(h ^ c.charCodeAt(0), 16777619);
  return h >>> 0;
}

/** A module's symbol. Modules from elsewhere get a small mosaic drawn from their id. */
export function Tile({ id }: { id: string }) {
  if (Object.hasOwn(symbols, id)) {
    const { icon: Icon, back, front } = symbols[id];
    return (
      <span className="tile symbol" style={{ background: back, color: front }} aria-hidden="true">
        <Icon />
      </span>
    );
  }
  const seed = hash(id);
  return (
    <svg className="tile" viewBox="0 0 21 21" aria-hidden="true">
      {[0, 1, 2, 3].map((cell) => (
        <path
          key={cell}
          d={shapes[(seed >>> (cell * 5)) % shapes.length]}
          fill={colours[(cell + (seed >>> 22)) % colours.length]}
          transform={`translate(${(cell % 2) * 11} ${cell > 1 ? 11 : 0})`}
        />
      ))}
    </svg>
  );
}
