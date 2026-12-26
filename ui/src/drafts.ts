import type { Installed, Saved } from "./api";

/** The request being edited on one screen, and where it is saved, if anywhere. */
export type Draft = {
  /** Changes when another request is opened, which resets the screen. */
  key: string;
  request: Saved;
  /** The request as it was opened or last saved. */
  clean: string;
  path?: string;
  collection?: string;
};

export function openDraft(request: Saved, place: { path?: string; collection?: string } = {}): Draft {
  return { key: crypto.randomUUID(), request, clean: JSON.stringify(request), ...place };
}

export function blankDraft(module?: Installed): Draft {
  const fields = module?.manifest.requestType?.fields ?? [];
  return openDraft({
    name: "",
    kind: module?.manifest.id ?? "http",
    method: module ? "" : "GET",
    url: "",
    headers: [],
    body: "",
    fields: Object.fromEntries(fields.map((f) => [f.id, f.initial])),
  });
}

export const isDirty = (draft: Draft) => JSON.stringify(draft.request) !== draft.clean;

export const looksSecret = (name: string) => /token|secret|passw|api.?key|credential|auth/i.test(name);
