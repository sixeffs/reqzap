import { Channel, invoke } from "@tauri-apps/api/core";

export type Field = { name: string; value: string };
export type InputField = { id: string; label: string; kind: "text" | "code" | "json"; initial: string };
export type Permission = "network:entered-address";

export type Manifest = {
  id: string;
  name: string;
  version: string;
  publisher: string;
  description: string;
  permissions: Permission[];
  /** A module has one of these two. */
  requestType?: RequestType;
  importer?: { label: string; hint: string };
};
export type RequestType = {
  label: string;
  live: boolean;
  listenOnly: boolean;
  urlPlaceholder: string;
  fields: InputField[];
};
export type Installed = { manifest: Manifest; sha256: string; source: string; reviewed: boolean };
export type Proposal = Installed & { replaces: string | null; newPermissions: Permission[] };
export type Listing = {
  id: string;
  name: string;
  version: string;
  publisher: string;
  description: string;
  repository: string;
  download: string;
  sha256: string;
};
export type Entry = { kind: "info" | "sent" | "received"; text: string };

/** What the answer panel shows. Modules report fewer details than plain HTTP. */
export type Answer = {
  status: number;
  statusText?: string;
  headers: Field[];
  body: string;
  encoding?: "text" | "base64";
  size?: number;
  truncated?: boolean;
  waitMs?: number;
  downloadMs?: number;
};

/** A request as it is saved. `kind` is "http" or a module's id. */
export type Saved = {
  name: string;
  kind: string;
  method: string;
  url: string;
  headers: Field[];
  body: string;
  fields: Record<string, string>;
};
export type SavedEntry = { path: string; folder: string; name: string; kind: string; method: string };
export type Collection = { id: string; name: string; requests: SavedEntry[]; empty: boolean };
export type Library = {
  folder: string;
  /** Where requests go until another folder is chosen. */
  standard: string;
  /** The chosen folder isn't there now. */
  missing: boolean;
  collections: Collection[];
};
export type Variable = { name: string; value: string; secret?: boolean };
export type ImportedRequest = {
  name: string;
  folder: string[];
  method: string;
  url: string;
  headers: Field[];
  body: string;
};
export type Imported = { name: string; requests: ImportedRequest[]; variables: Field[]; notes: string[] };
/** Set when secrets should have been saved or filled in, but the system's password store didn't allow it. */
type SecretsProblem = string | null;
export type ImportDone = {
  collection: string;
  withheld: string[];
  added: number;
  kept: number;
  /** Where the requests are that the import wrote over. */
  replaced: string[];
  numbered: number;
  secretsProblem: SecretsProblem;
};
type Stored = { path: string; withheld: string[] };

export const permissionText: Record<Permission, string> = {
  "network:entered-address": "Connect to the server whose address you type, and no other",
};

export const api = {
  sendHttp: (request: { method: string; url: string; headers: Field[]; body: string | null }, variables: Field[]) =>
    invoke<Answer>("send_http", { request, variables }),
  defaultSource: () => invoke<string>("default_source"),
  listModules: (source: string) => invoke<Listing[]>("list_modules", { source }),
  installed: () => invoke<Installed[]>("list_installed"),
  proposeListed: (listing: Listing) => invoke<Proposal>("propose_listed", { listing }),
  proposeFile: async (file: File) =>
    invoke<Proposal>("propose_file", { name: file.name, bytes: [...new Uint8Array(await file.arrayBuffer())] }),
  confirm: (sha256: string) => invoke<Installed>("confirm_install", { sha256 }),
  discard: (sha256: string) => invoke<void>("discard_install", { sha256 }),
  remove: (id: string) => invoke<void>("remove_module", { id }),
  run: (
    run: { runId: string; module: string; url: string; input: Field[]; headers: Field[]; variables: Field[] },
    onEntry: (entry: Entry) => void,
  ) => {
    const log = new Channel<Entry>();
    log.onmessage = onEntry;
    return invoke<{ response: Answer | null; stopped: boolean }>("run_module", { ...run, log });
  },
  say: (runId: string, text: string) => invoke<void>("send_message", { runId, text }),
  convert: (module: string, source: string) => invoke<Imported>("convert", { module, source }),
  library: () => invoke<Library>("list_library"),
  /** Shows the system's window for choosing one. Nothing when it was cancelled. */
  pickFolder: () => invoke<string | null>("pick_folder"),
  /** `bring` moves the collections there. */
  changeFolder: (folder: string, bring: boolean) =>
    invoke<{ left: boolean; secretsProblem: SecretsProblem }>("change_folder", { folder, bring }),
  createCollection: (name: string) => invoke<string>("create_collection", { name }),
  /** Only works on an empty one. Tells whether files from elsewhere were left in its folder. */
  deleteCollection: (collection: string) => invoke<boolean>("delete_collection", { collection }),
  /** The names of imported requests that a collection already has. */
  alreadySaved: (collection: string, requests: ImportedRequest[]) =>
    invoke<string[]>("already_saved", { collection, requests }),
  /** Saves into a new collection called `name`, or into an existing one. */
  importCollection: (
    target: { name: string; into?: string; replace: boolean },
    requests: ImportedRequest[],
    variables: Variable[],
  ) => invoke<ImportDone>("import_collection", { ...target, requests, variables }),
  readRequest: (path: string) => invoke<Saved>("read_request", { path }),
  saveNew: (collection: string, request: Saved, replace: boolean) =>
    invoke<Stored>("save_new_request", { collection, request, replace }),
  update: (path: string, request: Saved) => invoke<Stored>("update_request", { path, request }),
  deleteRequest: (path: string) => invoke<void>("delete_request", { path }),
  readVariables: (collection: string) =>
    invoke<{ variables: Variable[]; secretsProblem: SecretsProblem }>("read_variables", { collection }),
  saveVariables: (collection: string, variables: Variable[]) =>
    invoke<SecretsProblem>("save_variables", { collection, variables }),
  secretsSaved: () => invoke<boolean>("secrets_saved"),
  /** `known` holds the variables the window has, by collection. */
  saveSecrets: (on: boolean, known: Record<string, Variable[]>) => invoke<void>("save_secrets", { on, known }),
  stop: (runId: string) => invoke<void>("stop_run", { runId }),
};
