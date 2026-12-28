import type { Variable } from "./api";

/** Names that differ only in capitals or outer spaces count as the same. The engine agrees. */
export const sameName = (a: string, b: string) => a.trim().toLowerCase() === b.trim().toLowerCase();

/** The name with the first number that makes it free. */
export function freeName(name: string, taken: string[]) {
  for (let n = 2; ; n++) {
    const next = `${name.trim()} ${n}`;
    if (!taken.some((t) => sameName(t, next))) return next;
  }
}

/** Adds imported variables to saved ones. A saved value stays unless `replace` is set or it is blank. */
export function mergeVariables(saved: Variable[], found: Variable[], replace: boolean): Variable[] {
  const merged = saved.map((old) => {
    const next = found.find((v) => v.name === old.name);
    if (!next?.value || (old.value && !replace)) return old;
    return { ...old, value: next.value, secret: old.secret || next.secret };
  });
  return [...merged, ...found.filter((v) => !saved.some((old) => old.name === v.name))];
}
