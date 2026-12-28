import type { Field, Installed, Saved, Variable } from "./api";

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

/** A secret variable to make from a header's value. */
export type Offer = Variable & { header: Field };

/** Suggests variables for the headers whose values were left out of the saved file. */
export function offersFor(headers: Field[], withheld: string[], known: Variable[]): Offer[] {
  const offers: Offer[] = [];
  for (const header of headers.filter((h) => withheld.includes(h.name) && h.value.trim())) {
    const { value } = splitHeader(header.value);
    // It already has a variable in it, and those aren't filled in inside another one.
    if (value.includes("{{")) continue;
    const base = /^(proxy-)?authorization$/i.test(header.name.trim())
      ? "token"
      : header.name.trim().toLowerCase().replace(/[^a-z0-9]+/g, "_");
    const taken = [...known, ...offers];
    let name = base;
    // A variable that waits for a value, or already has this one, is the right place for it.
    for (let n = 2; taken.some((v) => v.name === name && v.value && v.value !== value); n++) name = `${base}_${n}`;
    offers.push({ name, value, secret: true, header });
  }
  return offers;
}

/** The same header with the variable in place of the value. The kind, such as "Bearer", stays. */
export function withVariable(header: Field, name: string): Field {
  return { ...header, value: `${splitHeader(header.value).kind}{{${name}}}` };
}

/** The engine knows the same kinds, and saves them in front of a variable. */
function splitHeader(text: string) {
  const [, kind = "", value] = text.trim().match(/^((?:Bearer|Basic|Token) )?([\s\S]*)$/)!;
  return { kind, value };
}

export const isDirty = (draft: Draft) => JSON.stringify(draft.request) !== draft.clean;

export const looksSecret = (name: string) => /token|secret|passw|api.?key|credential|auth/i.test(name);
