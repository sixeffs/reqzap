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
export type Collection = { id: string; name: string; requests: SavedEntry[] };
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
type Stored = { path: string; withheld: string[] };

export const permissionText: Record<Permission, string> = {
  "network:entered-address": "Connect to the server whose address you type, and no other",
};

export const api = {
  sendHttp: (request: { method: string; url: string; headers: Field[]; body: string | null }, variables: Field[]) =>
    invoke<Answer>("send_http", { request, variables }),
  defaultRegistry: () => invoke<string | null>("default_registry"),
  listRegistry: (address: string) => invoke<{ modules: Listing[] }>("list_registry", { address }),
  installed: () => invoke<Installed[]>("list_installed"),
  proposeListed: (listing: Listing) => invoke<Proposal>("propose_listed", { listing }),
  proposeGithub: (link: string) => invoke<Proposal>("propose_github", { link }),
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
  library: () => invoke<{ folder: string; collections: Collection[] }>("list_library"),
  createCollection: (name: string) => invoke<string>("create_collection", { name }),
  importCollection: (name: string, requests: ImportedRequest[], variables: Variable[]) =>
    invoke<{ collection: string; withheld: string[] }>("import_collection", { name, requests, variables }),
  readRequest: (path: string) => invoke<Saved>("read_request", { path }),
  saveNew: (collection: string, request: Saved) => invoke<Stored>("save_new_request", { collection, request }),
  update: (path: string, request: Saved) => invoke<Stored>("update_request", { path, request }),
  deleteRequest: (path: string) => invoke<void>("delete_request", { path }),
  readVariables: (collection: string) => invoke<Variable[]>("read_variables", { collection }),
  saveVariables: (collection: string, variables: Variable[]) =>
    invoke<void>("save_variables", { collection, variables }),
  stop: (runId: string) => invoke<void>("stop_run", { runId }),
};
