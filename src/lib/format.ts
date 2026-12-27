export function bytes(n: number): string {
  if (n < 1024) return `${n} B`;
  const units = ["KB", "MB", "GB", "TB"];
  let v = n / 1024;
  let i = 0;
  while (v >= 1024 && i < units.length - 1) {
    v /= 1024;
    i++;
  }
  return `${v >= 100 ? Math.round(v) : v.toFixed(1)} ${units[i]}`;
}

const dateTime = new Intl.DateTimeFormat("en-GB", { dateStyle: "medium", timeStyle: "short" });
export const when = (ms: number | null): string => (ms === null ? "Unknown" : dateTime.format(ms));
export const count = (n: number): string => n.toLocaleString("en-US");
export const plural = (n: number, one: string, many = `${one}s`): string => `${count(n)} ${n === 1 ? one : many}`;

const DAY = 86_400_000;

/** Short relative age, falling back to a date after a month. */
export function ago(ms: number | null, now = Date.now()): string {
  if (ms === null) return "Unknown";
  const d = now - ms;
  if (d < 0) return when(ms);
  if (d < 60_000) return "just now";
  if (d < 3_600_000) return `${Math.floor(d / 60_000)} min ago`;
  if (d < DAY) return `${Math.floor(d / 3_600_000)} h ago`;
  if (d < 30 * DAY) return `${Math.floor(d / DAY)} d ago`;
  const year = new Date(ms).getFullYear() === new Date(now).getFullYear() ? undefined : "numeric";
  return new Intl.DateTimeFormat("en-GB", { day: "numeric", month: "short", year }).format(ms);
}

/** Local calendar day as YYYY-MM-DD, matching the days the core returns. */
export function dayKey(d: Date): string {
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
}

export const addDays = (d: Date, n: number): Date => new Date(d.getFullYear(), d.getMonth(), d.getDate() + n);
export const startOfDay = (d: Date): Date => addDays(d, 0);

export const CONNECTION: Record<string, { out: string; in: string; label: string }> = {
  belongs_to: { out: "Belongs to", in: "Contains", label: "Belongs to" },
  references: { out: "References", in: "Referenced by", label: "References" },
  similar_to: { out: "Similar to", in: "Similar to", label: "Similar to" },
  duplicate_of: { out: "Copy of", in: "Copied as", label: "Copy of" },
  derived_from: { out: "Version of", in: "Has version", label: "Version of" },
  contains: { out: "Contains", in: "Contained in", label: "Contains" },
  created_with: { out: "Created with", in: "Created with", label: "Created with" },
  modified_near: { out: "Modified near", in: "Modified near", label: "Modified near" },
  related_to: { out: "Related to", in: "Related to", label: "Related to" },
};

export const connectionLabel = (type: string, outgoing = true): string => CONNECTION[type]?.[outgoing ? "out" : "in"] ?? type;

export const EXTRACTION: Record<string, string> = {
  extracted: "Text read",
  metadata: "Details only",
  empty: "No text inside",
  unsupported: "Format not readable",
  too_large: "Too large to read",
  cloud_only: "Only in the cloud",
  failed: "Could not be read",
  pending: "Waiting",
};
