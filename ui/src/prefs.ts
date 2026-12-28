/** Choices about the window that are remembered on this computer. */

const read = (key: string) => {
  try {
    return localStorage.getItem(key);
  } catch {
    return null;
  }
};
export const remember = (key: string, value: string) => {
  try {
    localStorage.setItem(key, value);
  } catch {
    // Without storage the choice lasts until the app closes.
  }
};

export const themes = ["system", "light", "dark"] as const;
export type Theme = (typeof themes)[number];

export const savedTheme = (): Theme => themes.find((t) => t === read("theme")) ?? "system";
/** styles.css sets color-scheme from this. The build needs to see it there to support older web views. */
export function applyTheme(theme: Theme) {
  document.documentElement.dataset.theme = theme;
}

/** False until the person finishes or skips the welcome tour. */
export const tourDone = () => read("tour") === "done";

export const clampSplit = (share: number) => Math.min(0.75, Math.max(0.25, share));
/** The request side's share of the space it splits with the answer. */
export const savedSplit = () => clampSplit(Number(read("split")) || 0.44);
export const savedSidebar = () => read("sidebar") !== "closed";

/** Empty collections the person chose to keep, so the app doesn't ask about them at every start. */
export function keptEmpty(): string[] {
  try {
    const kept: unknown = JSON.parse(read("kept-empty") ?? "[]");
    return Array.isArray(kept) ? kept.map(String) : [];
  } catch {
    return [];
  }
}
export const rememberKeptEmpty = (ids: string[]) => remember("kept-empty", JSON.stringify([...new Set(ids)]));

export const mac = /Mac/.test(navigator.userAgent);
export const shortcut = (key: string) => (mac ? `⌘ ${key}` : `Ctrl ${key}`);
