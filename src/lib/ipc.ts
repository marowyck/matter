// Typed access to the native core. The only file that talks to Tauri.
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

export type Kind = "file" | "directory" | "repository" | "project";

export interface MatterObject {
  id: number;
  rootId: number;
  kind: Kind;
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

export interface Item extends MatterObject {
  snippet: string | null;
  connections: number;
}

export interface Status {
  state: "idle" | "scanning" | "processing" | "connecting" | "paused";
  current: string | null;
  scanned: number;
  queued: number;
  unconnected: number;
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
  objectId: number | null;
  path: string;
  stage: string;
  message: string;
  occurredAt: number;
}

export interface Count {
  key: string;
  files: number;
  bytes: number;
}

export interface Place {
  id: number;
  name: string;
  kind: Kind;
  path: string;
  files: number;
  bytes: number;
  modifiedAt: number | null;
  mix: [string, number][];
  /** Best connected files: id, name and category. */
  top: [number, string, string][];
}

export interface Overview {
  files: number;
  bytes: number;
  connections: number;
  places: number;
  duplicateBytes: number;
  categories: Count[];
  types: [string, number][];
  containers: Place[];
}

export interface Rule {
  field: string;
  operator: string;
  value: string;
}

export interface Scope {
  spaceId?: number;
  collectionId?: number;
  rootId?: number;
}

export type SortKey = "relevance" | "name" | "size" | "created" | "modified" | "indexed";

export interface ListQuery extends Scope {
  text?: string;
  rules?: Rule[];
  anyRule?: boolean;
  includeFolders?: boolean;
  sort?: SortKey;
  ascending?: boolean;
  snippets?: boolean;
  limit: number;
  offset?: number;
}

export interface Page {
  items: Item[];
  total: number;
  words: string[];
}

export interface Named {
  id: number;
  name: string;
  color: string | null;
}

export interface Link {
  id: number;
  outgoing: boolean;
  type: string;
  confidence: number;
  method: string;
  origin: "inferred" | "user";
  accepted: boolean;
  createdAt: number;
  other: MatterObject;
  evidence: { strategy: string; detail: string; weight: number }[];
}

export interface Detail {
  object: MatterObject;
  metadata: [string, string][];
  preview: string | null;
  truncated: boolean;
  keywords: [string, number][];
  tags: Named[];
  spaces: Named[];
  collections: Named[];
  connections: Link[];
  totalConnections: number;
  contents: number;
  events: { kind: string; detail: string | null; at: number }[];
}

export interface GraphNode {
  id: number;
  name: string;
  kind: Kind;
  category: string;
  ext: string;
  size: number;
  modifiedAt: number | null;
  container: number | null;
  degree: number;
}

export interface GraphEdge {
  id: number;
  source: number;
  target: number;
  type: string;
  confidence: number;
  origin: string;
}

export interface Graph {
  nodes: GraphNode[];
  edges: GraphEdge[];
  total: number;
}

export interface Space {
  id: number;
  name: string;
  description: string;
  icon: string;
  color: string;
  createdAt: number;
  lastAccessedAt: number | null;
  objects: number;
  bytes: number;
  mix: [string, number][];
}

export type SpaceInput = Pick<Space, "name" | "description" | "icon" | "color">;

export interface Collection {
  id: number;
  spaceId: number | null;
  name: string;
  kind: "manual" | "smart";
  matchAll: boolean;
  createdAt: number;
  rules: Rule[];
  objects: number;
  bytes: number;
}

export type CollectionInput = Pick<Collection, "name" | "kind" | "matchAll" | "rules"> & { spaceId?: number | null };

export interface Tag extends Named {
  objects: number;
}

export interface TimelineQuery extends Scope {
  from: number;
  to: number;
  objectId?: number;
  kinds?: string[];
  limit?: number;
  offset?: number;
}

export interface Bucket {
  day: string;
  kind: string;
  count: number;
}

export interface TimelineEntry {
  at: number;
  kind: string;
  objectId: number;
  name: string;
  category: string;
  ext: string;
  detail: string | null;
}

export type Weights = Record<
  "duplicate" | "import" | "repository" | "link" | "project" | "mention" | "version" | "content" | "entity" | "title" | "folder" | "temporal",
  number
>;

export interface Settings {
  paused: boolean;
  pace: "gentle" | "balanced" | "full";
  excludedDirs: string[];
  excludedExts: string[];
  maxContentMb: number;
  weights: Weights;
}

export interface Backup {
  name: string;
  at: number;
  bytes: number;
}

export interface Environment {
  sample: boolean;
  notice: string | null;
  version: string;
}

export const api = {
  status: () => invoke<Status>("status"),
  environment: () => invoke<Environment>("environment"),
  useSample: (on: boolean) => invoke<void>("use_sample", { on }),
  overview: () => invoke<Overview>("overview"),
  list: (query: ListQuery) => invoke<Page>("list_objects", { query }),
  detail: (id: number) => invoke<Detail>("object_detail", { id }),
  roots: () => invoke<Root[]>("list_roots"),
  addRoot: () => invoke<number | null>("add_root"),
  removeRoot: (id: number) => invoke<void>("remove_root", { id }),
  rescan: (id?: number) => invoke<void>("rescan", { id: id ?? null }),
  setPaused: (paused: boolean) => invoke<void>("set_paused", { paused }),
  failures: () => invoke<Failure[]>("failures"),
  retryFailures: () => invoke<void>("retry_failures"),
  extraction: () => invoke<Count[]>("extraction_stats"),
  settings: () => invoke<Settings>("get_settings"),
  updateSettings: (settings: Settings) => invoke<void>("update_settings", { settings }),
  graph: (query: Scope & { text?: string; categories?: string[]; limit: number }) => invoke<Graph>("graph_overview", { query }),
  neighbours: (id: number, limit = 24) => invoke<Graph>("graph_neighbours", { id, limit }),
  among: (ids: number[]) => invoke<Graph>("graph_among", { ids }),
  decide: (id: number, decision: "accepted" | "rejected") => invoke<void>("decide_connection", { id, decision }),
  connect: (source: number, target: number, kind: string) => invoke<number>("connect_objects", { source, target, kind }),
  changeType: (id: number, kind: string) => invoke<number>("change_connection", { id, kind }),
  spaces: () => invoke<Space[]>("list_spaces"),
  relatedSpaces: (id: number) => invoke<{ id: number; name: string; color: string; shared: number; links: number }[]>("related_spaces", { id }),
  saveSpace: (id: number | null, space: SpaceInput) => invoke<number>("save_space", { id, space }),
  deleteSpace: (id: number) => invoke<void>("delete_space", { id }),
  touchSpace: (id: number) => invoke<void>("touch_space", { id }),
  addToSpace: (id: number, objects: number[]) => invoke<void>("add_to_space", { id, objects }),
  removeFromSpace: (id: number, objects: number[]) => invoke<void>("remove_from_space", { id, objects }),
  collections: (space?: number) => invoke<Collection[]>("list_collections", { space: space ?? null }),
  suggestions: () => invoke<{ name: string; rules: Rule[]; objects: number }[]>("collection_suggestions"),
  saveCollection: (id: number | null, collection: CollectionInput) => invoke<number>("save_collection", { id, collection }),
  deleteCollection: (id: number) => invoke<void>("delete_collection", { id }),
  addToCollection: (id: number, objects: number[]) => invoke<void>("add_to_collection", { id, objects }),
  removeFromCollection: (id: number, objects: number[]) => invoke<void>("remove_from_collection", { id, objects }),
  tags: () => invoke<Tag[]>("list_tags"),
  addTag: (object: number, name: string) => invoke<void>("add_tag", { object, name }),
  removeTag: (object: number, tag: number) => invoke<void>("remove_tag", { object, tag }),
  renameTag: (id: number, name: string) => invoke<void>("rename_tag", { id, name }),
  deleteTag: (id: number) => invoke<void>("delete_tag", { id }),
  buckets: (query: TimelineQuery) => invoke<Bucket[]>("timeline_buckets", { query }),
  entries: (query: TimelineQuery) => invoke<TimelineEntry[]>("timeline_entries", { query }),
  backups: () => invoke<Backup[]>("list_backups"),
  createBackup: () => invoke<Backup>("create_backup"),
  restoreBackup: (name: string) => invoke<void>("restore_backup", { name }),
  open: (id: number, confirmed = false) => invoke<"done" | "needsConfirmation">("open_object", { id, confirmed }),
  reveal: (id: number) => invoke<void>("reveal_object", { id }),
  image: (id: number) => invoke<ArrayBuffer>("image_preview", { id }),
  onStatus: (f: (s: Status) => void) => listen<Status>("engine:status", (e) => f(e.payload)),
  onNotice: (f: () => void) => listen("engine:notice", () => f()),
  onChanged: (f: () => void) => listen("engine:changed", () => f()),
};
