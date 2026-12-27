// Small graphics that carry information. Each one is drawn from real data passed
// by the caller and has a text alternative.
import { useId } from "react";
import { bytes, connectionLabel, count, plural } from "../lib/format";

/** Outlines on an 18 by 18 grid centred on zero, shared with the canvas graph. */
export const GLYPHS: Record<string, string> = {
  document: "M-5-7H2L6-3V7H-6V-7ZM2-7V-3H6M-3 0H3M-3 3H1",
  code: "M-7-7H7V7H-7ZM-1-3L-4 0L-1 3M2 3H5",
  data: "M-6-5C-6-8 6-8 6-5V5C6 8-6 8-6 5ZM-6-5C-6-2 6-2 6-5M-6 0C-6 3 6 3 6 0",
  image: "M-7-6H7V6H-7ZM-7 4L-2-1L2 3L4 1L7 4",
  spreadsheet: "M-7-6H7V6H-7ZM-7-2H7M-7 2H7M-2-6V6",
  presentation: "M-7-6H7V4H-7ZM0 4V8M-3 8H3M-4 1V-1M0 1V-3M4 1V-2",
  archive: "M-6-7H6V7H-6ZM0-7V-4M0-2V1M-2 1H2V4H-2Z",
  audio: "M-6-2V2M-3-5V5M0-7V7M3-4V4M6-2V2",
  video: "M-7-6H7V6H-7ZM-2-3L3 0L-2 3Z",
  other: "M-5-7H2L6-3V7H-6V-7ZM2-7V-3H6",
  directory: "M-7-5H-2L0-3H7V6H-7Z",
  repository: "M0-8L7-4V4L0 8L-7 4V-4ZM0 0V8M-7-4L0 0L7-4",
  project: "M0-8L8 0L0 8L-8 0ZM0-3L3 0L0 3L-3 0Z",
};

export const glyphFor = (o: { kind?: string; category: string }): string =>
  o.kind && o.kind !== "file" ? o.kind : o.category in GLYPHS ? o.category : "other";

export const categoryColor = (c: string): string => `var(--c-${c in GLYPHS ? c : "other"})`;
export const typeColor = (t: string): string => `var(--t-${t.replace(/_/g, "-")}, var(--text-2))`;

export const DASH: Record<string, string> = { similar_to: "2 4", duplicate_of: "8 3", derived_from: "6 3 1 3", belongs_to: "1 3", related_to: "4 4" };

const names: Record<string, string> = { directory: "folder", repository: "Git repository", other: "file" };

/** 1. File-type glyph. */
export function Glyph({ of, size = 18 }: { of: { kind?: string; category: string }; size?: number }) {
  const g = glyphFor(of);
  return (
    <svg className="glyph" width={size} height={size} viewBox="-9 -9 18 18" role="img" aria-label={names[g] ?? g}>
      <path d={GLYPHS[g]} fill="none" stroke={categoryColor(g)} strokeWidth={1.3} strokeLinejoin="round" strokeLinecap="round" />
    </svg>
  );
}

/** 2. Relationship indicator: line style gives the type, arrow gives the direction. */
export function LinkMark({ type, outgoing = true, both = false }: { type: string; outgoing?: boolean; both?: boolean }) {
  const c = typeColor(type);
  const arrow = !both && type !== "similar_to" && type !== "related_to";
  return (
    <svg width={26} height={10} viewBox="0 0 26 10" role="img" aria-label={connectionLabel(type, outgoing)}>
      <path d="M1 5H25" stroke={c} strokeWidth={1.6} strokeDasharray={DASH[type]} />
      {arrow && <path d={outgoing ? "M20 1.5L25 5L20 8.5" : "M6 1.5L1 5L6 8.5"} fill="none" stroke={c} strokeWidth={1.4} />}
    </svg>
  );
}

/** 3. Activity indicator: how recently something changed, on a log scale. */
export function Recency({ at, now = Date.now() }: { at: number | null; now?: number }) {
  const days = at === null ? Infinity : Math.max(0, (now - at) / 86_400_000);
  const level = days < 1 ? 4 : days < 7 ? 3 : days < 30 ? 2 : days < 365 ? 1 : 0;
  const label = ["Not changed for over a year", "Changed this year", "Changed this month", "Changed this week", "Changed today"][level];
  return (
    <svg className="recency" width={14} height={12} viewBox="0 0 14 12" role="img" aria-label={label}>
      <title>{label}</title>
      {[0, 1, 2, 3].map((i) => (
        <rect key={i} x={i * 3.6} y={9 - i * 2.4} width={2.4} height={3 + i * 2.4} fill={i < level ? "var(--accent)" : "var(--line)"} />
      ))}
    </svg>
  );
}

/** 4. Miniature timeline: one column per day. */
export function DayColumns({ days, height = 40, onPick, picked }: { days: { key: string; label: string; n: number }[]; height?: number; onPick?: (key: string) => void; picked?: string }) {
  const max = Math.max(1, ...days.map((d) => d.n));
  // Square root keeps quiet days visible beside a first scan.
  return (
    <div className="days" style={{ height }} role={onPick ? "group" : "img"} aria-label={`Activity over ${days.length} days`}>
      {days.map((d) => {
        const bar = <i data-quiet={!d.n} style={{ height: d.n ? `${Math.max(8, Math.sqrt(d.n / max) * 100)}%` : 1 }} />;
        const title = `${d.label}: ${plural(d.n, "event")}`;
        return onPick ? (
          <button key={d.key} title={title} aria-label={title} aria-pressed={d.key === picked} onClick={() => onPick(d.key)}>
            {bar}
          </button>
        ) : (
          <span key={d.key} title={title}>{bar}</span>
        );
      })}
    </div>
  );
}

/** 5. Strength of a connection in five steps. */
export function Strength({ value, type }: { value: number; type: string }) {
  const steps = Math.max(1, Math.round(value * 5));
  return (
    <span className="strength" role="img" aria-label={`Strength ${Math.round(value * 100)} of 100`} title={`${Math.round(value * 100)} of 100`}>
      {[1, 2, 3, 4, 5].map((i) => (
        <i key={i} style={i <= steps ? { background: typeColor(type) } : undefined} />
      ))}
    </span>
  );
}

/** 6. Storage density: share of each category. */
export function Mix({ parts, height = 6, unit = "file" }: { parts: [string, number][]; height?: number; unit?: "file" | "bytes" }) {
  const total = parts.reduce((s, p) => s + p[1], 0);
  if (!total) return <span className="mix" style={{ height }} />;
  const say = (n: number) => (unit === "bytes" ? bytes(n) : plural(n, "file"));
  return (
    <span className="mix" style={{ height }} role="img" aria-label={parts.map((p) => `${p[0]} ${say(p[1])}`).join(", ")}>
      {parts.map(([c, n]) => (
        <i key={c} title={`${c}: ${say(n)}`} style={{ flexGrow: n, background: categoryColor(c) }} />
      ))}
    </span>
  );
}

/** 7. Indexing activity: moves only while work is being done. */
export function Pulse({ state }: { state: string }) {
  const busy = state === "scanning" || state === "processing" || state === "connecting";
  return (
    <svg className={busy ? "pulse busy" : "pulse"} width={22} height={12} viewBox="0 0 22 12" aria-hidden>
      {[0, 1, 2, 3, 4].map((i) => (
        <rect key={i} x={i * 4.6} y={busy ? 1 : 5} width={2.6} height={busy ? 10 : 2} fill={state === "paused" ? "var(--warn)" : "var(--accent)"} style={{ animationDelay: `${i * 0.12}s` }} />
      ))}
    </svg>
  );
}

/** 8. What Matter knows about an object: filled marks are known facts. */
export function Coverage({ facts }: { facts: [string, boolean][] }) {
  return (
    <ul className="coverage" aria-label="What is known about this object">
      {facts.map(([name, known]) => (
        <li key={name} data-known={known} title={known ? `${name}: known` : `${name}: not available`}>
          <svg width={10} height={10} viewBox="0 0 10 10" aria-hidden>
            <rect x={1} y={1} width={8} height={8} fill={known ? "var(--accent)" : "none"} stroke={known ? "var(--accent)" : "var(--text-3)"} />
          </svg>
          {name}
        </li>
      ))}
    </ul>
  );
}

/** 9. Immediate connections. Distance is weakness, line style is type. */
export function MiniGraph({ links, onPick }: { links: { id: number; type: string; confidence: number; other: { id: number; name: string; kind: string; category: string } }[]; onPick: (id: number) => void }) {
  const shown = links.slice(0, 14);
  const w = 300;
  const h = 150;
  return (
    <svg className="minigraph" viewBox={`0 0 ${w} ${h}`} role="group" aria-label={plural(links.length, "connection")}>
      {[0.42, 0.7, 0.98].map((r) => (
        <ellipse key={r} cx={w / 2} cy={h / 2} rx={r * 138} ry={r * 64} fill="none" stroke="var(--line)" />
      ))}
      {shown.map((l, i) => {
        const a = (i / shown.length) * Math.PI * 2 - Math.PI / 2;
        const r = 0.36 + (1 - l.confidence) * 0.6;
        const x = w / 2 + Math.cos(a) * r * 138;
        const y = h / 2 + Math.sin(a) * r * 64;
        return (
          <g key={l.id} className="pick" onClick={() => onPick(l.other.id)}>
            <title>{`${connectionLabel(l.type)}: ${l.other.name}`}</title>
            <path d={`M${w / 2} ${h / 2}L${x} ${y}`} stroke={typeColor(l.type)} strokeWidth={0.8 + l.confidence * 1.2} strokeDasharray={DASH[l.type]} />
            <circle cx={x} cy={y} r={10} fill="var(--bg-2)" stroke="var(--line)" />
            <path d={GLYPHS[glyphFor(l.other)]} transform={`translate(${x} ${y}) scale(.62)`} fill="none" stroke={categoryColor(glyphFor(l.other))} strokeWidth={1.8} strokeLinejoin="round" />
          </g>
        );
      })}
      <circle cx={w / 2} cy={h / 2} r={6} fill="var(--accent)" />
    </svg>
  );
}

/** 10. File history: one tick per recorded event, by time. */
export function History({ events, created, now = Date.now() }: { events: { kind: string; at: number }[]; created: number | null; now?: number }) {
  const from = Math.min(created ?? now, ...events.map((e) => e.at));
  const span = Math.max(1, now - from);
  const x = (t: number) => 4 + ((t - from) / span) * 292;
  return (
    <svg className="history" viewBox="0 0 300 26" role="img" aria-label={`${plural(events.length, "recorded event")}`}>
      <path d="M4 20H296" stroke="var(--line)" />
      {created !== null && <circle cx={x(created)} cy={20} r={3} fill="var(--bg-2)" stroke="var(--text-2)" />}
      {events.map((e, i) => (
        <path key={i} d={`M${x(e.at)} 20V${e.kind === "modified" ? 5 : 11}`} stroke={e.kind === "modified" ? "var(--accent)" : "var(--text-2)"} strokeWidth={1.6}>
          <title>{e.kind}</title>
        </path>
      ))}
    </svg>
  );
}

export interface Tile {
  id: number;
  value: number;
}

/** Squarified treemap: areas are proportional and shapes stay close to square. */
export function treemap(items: Tile[], w: number, h: number): Map<number, [number, number, number, number]> {
  const out = new Map<number, [number, number, number, number]>();
  const list = items.filter((i) => i.value > 0).sort((a, b) => b.value - a.value);
  const total = list.reduce((s, i) => s + i.value, 0);
  if (!total || w <= 0 || h <= 0) return out;
  const scale = (w * h) / total;
  let [x, y] = [0, 0];
  let start = 0;
  while (start < list.length) {
    const side = Math.min(w - x, h - y);
    let end = start;
    let sum = 0;
    let best = Infinity;
    while (end < list.length) {
      const next = sum + list[end]!.value * scale;
      const thick = next / side;
      const first = (list[start]!.value * scale) / thick;
      const last = (list[end]!.value * scale) / thick;
      const worst = Math.max(first / thick, thick / first, last / thick, thick / last);
      if (worst > best) break;
      best = worst;
      sum = next;
      end++;
    }
    const thick = sum / side;
    let at = 0;
    const wide = w - x >= h - y;
    for (let i = start; i < end; i++) {
      const len = (list[i]!.value * scale) / thick;
      out.set(list[i]!.id, wide ? [x, y + at, thick, len] : [x + at, y, len, thick]);
      at += len;
    }
    if (wide) x += thick;
    else y += thick;
    start = end;
  }
  return out;
}

/** 11. Compact directory map: depth of a path, one step per folder. */
export function PathMap({ path }: { path: string }) {
  const parts = path.split(/[\\/]/).filter(Boolean);
  const shown = parts.length > 5 ? [parts[0]!, "…", ...parts.slice(-4)] : parts;
  return (
    <ol className="pathmap" aria-label={path} title={path}>
      {shown.map((p, i) => (
        <li key={i} style={{ paddingLeft: i * 12 }}>
          {i > 0 && <svg width={9} height={10} viewBox="0 0 9 10" aria-hidden style={{ left: i * 12 - 9 }}><path d="M1 0V6H8" fill="none" stroke="var(--text-3)" /></svg>}
          {p}
        </li>
      ))}
    </ol>
  );
}

/** 12. Terms of a document, by how often they appear. */
export function Terms({ terms, onPick }: { terms: [string, number][]; onPick: (t: string) => void }) {
  const max = Math.max(1, ...terms.map((t) => t[1]));
  return (
    <div className="terms">
      {terms.map(([t, n]) => (
        <button key={t} onClick={() => onPick(t)} title={`Search for ${t}`}>
          <span>{t}</span>
          <i style={{ width: `${(n / max) * 100}%` }} />
          <span className="mono">{count(n)}</span>
        </button>
      ))}
    </div>
  );
}

/** Closed contour lines, used where there is nothing to show yet. */
export function EmptyTerrain() {
  const id = useId();
  return (
    <svg className="empty-terrain" viewBox="0 0 320 160" aria-hidden key={id}>
      {[1, 0.82, 0.65, 0.49, 0.34, 0.2].map((s, i) => (
        <path key={s} d="M20 90C10 40 70 10 130 26C180 40 210 6 262 24C318 44 316 116 262 134C206 152 170 118 120 138C70 158 28 134 20 90Z" transform={`translate(${160 - 160 * s + i * 5} ${82 - 82 * s}) scale(${s})`} fill="none" stroke="var(--accent)" strokeOpacity={0.12 + i * 0.07} strokeWidth={1 / s} />
      ))}
    </svg>
  );
}
