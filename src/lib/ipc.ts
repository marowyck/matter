// Typed access to the native core. The only file that talks to Tauri.
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

export interface MatterObject {
  id: number;
  rootId: number;
  kind: "file" | "directory" | "repository" | "project";
  path: string;
  parent: string;
  name: string;
  ext: string;
  mime: string | null;
  category: string;
  size: number;
  createdAt: number | null;
  modifiedAt: number | null;
  indexedAt: number;
  hash: string | null;
  extractionStatus: string;
  description: string | null;
}

export interface Status {
  state: "idle" | "scanning" | "processing" | "paused";
  current: string | null;
  scanned: number;
  queued: number;
  failed: number;
  processed: number;
}

export interface Root {
  id: number;
  path: string;
  addedAt: number;
  lastScanAt: number | null;
  available: boolean;
  files: number;
  bytes: number;
}

export interface Failure {
  path: string;
  stage: string;
  message: string;
  occurredAt: number;
}

export interface CategoryCount {
  category: string;
  files: number;
  bytes: number;
}

export interface ListQuery {
  text?: string;
  rootId?: number;
  category?: string;
  includeFolders?: boolean;
  sort?: "name" | "size" | "created" | "modified" | "indexed";
  ascending?: boolean;
  limit: number;
  offset?: number;
}

export const api = {
  status: () => invoke<Status>("status"),
  list: (query: ListQuery) => invoke<{ items: MatterObject[]; total: number }>("list_objects", { query }),
  get: (id: number) => invoke<MatterObject>("get_object", { id }),
  categories: () => invoke<CategoryCount[]>("categories"),
  roots: () => invoke<Root[]>("list_roots"),
  addRoot: () => invoke<number | null>("add_root"),
  removeRoot: (id: number) => invoke<void>("remove_root", { id }),
  rescan: (id?: number) => invoke<void>("rescan", { id: id ?? null }),
  setPaused: (paused: boolean) => invoke<void>("set_paused", { paused }),
  failures: () => invoke<Failure[]>("failures"),
  retryFailures: () => invoke<void>("retry_failures"),
  open: (id: number, confirmed = false) => invoke<"done" | "needsConfirmation">("open_object", { id, confirmed }),
  reveal: (id: number) => invoke<void>("reveal_object", { id }),
  onStatus: (f: (s: Status) => void) => listen<Status>("engine:status", (e) => f(e.payload)),
  onChanged: (f: () => void) => listen("engine:changed", () => f()),
};
