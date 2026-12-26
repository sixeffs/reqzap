import { Channel, invoke } from "@tauri-apps/api/core";

export type Field = { name: string; value: string };
export type InputField = { id: string; label: string; kind: "text" | "code" | "json" };
export type Permission = "network:entered-address";

export type Manifest = {
  id: string;
  name: string;
  version: string;
  publisher: string;
  description: string;
  permissions: Permission[];
  requestType: { label: string; live: boolean; urlPlaceholder: string; fields: InputField[] };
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

export const permissionText: Record<Permission, string> = {
  "network:entered-address": "Connect to the server whose address you type, and no other",
};

export const api = {
  sendHttp: (request: { method: string; url: string; headers: Field[]; body: string | null }) =>
    invoke<Answer>("send_http", { request }),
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
    run: { runId: string; module: string; url: string; input: Field[]; headers: Field[] },
    onEntry: (entry: Entry) => void,
  ) => {
    const log = new Channel<Entry>();
    log.onmessage = onEntry;
    return invoke<{ response: Answer | null; stopped: boolean }>("run_module", { ...run, log });
  },
  say: (runId: string, text: string) => invoke<void>("send_message", { runId, text }),
  stop: (runId: string) => invoke<void>("stop_run", { runId }),
};
