/** A small mosaic drawn from a module's id, so every module gets its own mark. */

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

export function Tile({ id }: { id: string }) {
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
