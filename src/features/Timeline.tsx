import { ChevronLeft, ChevronRight } from "lucide-react";
import { useEffect, useMemo, useState } from "react";
import { useData, useStore } from "../app/store";
import { addDays, count, dayKey, startOfDay } from "../lib/format";
import { api, type TimelineEntry } from "../lib/ipc";
import { Glyph } from "../micrographics";
import { Failed, IconButton, Segmented } from "../ui";

type Span = "day" | "week" | "month";

const KINDS: [string, string, string][] = [
  ["created", "Created", "var(--c-code)"],
  ["modified", "Modified", "var(--accent)"],
  ["indexed", "Found by Matter", "var(--text-3)"],
  ["moved", "Moved", "var(--c-data)"],
  ["restored", "Came back", "var(--c-audio)"],
  ["connected", "Connection found", "var(--t-references)"],
  ["linked", "Connected by you", "var(--c-image)"],
  ["organized", "Added to a space", "var(--c-video)"],
];
const KIND = new Map(KINDS.map((k) => [k[0], k]));

const weekday = (d: Date) => (d.getDay() + 6) % 7;

export function rangeOf(span: Span, at: Date): [Date, Date] {
  if (span === "day") return [startOfDay(at), addDays(at, 1)];
  if (span === "week") {
    const a = addDays(at, -weekday(at));
    return [a, addDays(a, 7)];
  }
  return [new Date(at.getFullYear(), at.getMonth(), 1), new Date(at.getFullYear(), at.getMonth() + 1, 1)];
}

export function Timeline() {
  const { selected, select, openFile } = useStore();
  const [span, setSpan] = useState<Span>("month");
  const [at, setAt] = useState(() => startOfDay(new Date()));
  const [day, setDay] = useState<string>();
  // Found and connected events of a first scan would bury everything else.
  const [kinds, setKinds] = useState<string[]>(["created", "modified", "moved", "linked", "organized"]);
  const [only, setOnly] = useState(false);
  const [limit, setLimit] = useState(200);
  const [from, to] = rangeOf(span, at);
  const objectId = only ? selected : undefined;
  const base = { objectId, kinds };
  const range = { from: from.getTime(), to: to.getTime() };
  useEffect(() => {
    setDay(undefined);
    setLimit(200);
  }, [span, at]);

  const { data: buckets, error } = useData(() => (kinds.length ? api.buckets({ ...base, ...range }) : Promise.resolve([])), [range, base]);
  const chosen = day ? { from: new Date(`${day}T00:00`).getTime(), to: addDays(new Date(`${day}T00:00`), 1).getTime() } : range;
  const { data: entries } = useData(() => (kinds.length ? api.entries({ ...base, ...chosen, limit }) : Promise.resolve([])), [chosen, base, limit]);

  const byDay = useMemo(() => {
    const m = new Map<string, [string, number][]>();
    for (const b of buckets ?? []) m.set(b.day, [...(m.get(b.day) ?? []), [b.kind, b.count]]);
    return m;
  }, [buckets]);
  const max = Math.max(1, ...[...byDay.values()].map((v) => v.reduce((s, x) => s + x[1], 0)));
  const days: Date[] = [];
  for (let d = from; d < to; d = addDays(d, 1)) days.push(d);
  const move = (n: number) => setAt(span === "month" ? new Date(at.getFullYear(), at.getMonth() + n, 1) : addDays(at, n * (span === "week" ? 7 : 1)));
  const title = span === "month" ? from.toLocaleDateString("en-GB", { month: "long", year: "numeric" }) : span === "day" ? from.toLocaleDateString("en-GB", { weekday: "long", day: "numeric", month: "long", year: "numeric" }) : `${from.toLocaleDateString("en-GB", { day: "numeric", month: "short" })} to ${addDays(to, -1).toLocaleDateString("en-GB", { day: "numeric", month: "short", year: "numeric" })}`;

  const groups = useMemo(() => {
    const g: [string, TimelineEntry[]][] = [];
    for (const e of entries ?? []) {
      const k = dayKey(new Date(e.at));
      if (g.at(-1)?.[0] !== k) g.push([k, []]);
      const last = g.at(-1)![1].at(-1);
      // A new file is created and modified in the same moment; one line says both.
      const kinds = [last?.kind, e.kind].sort().join();
      if (last?.objectId === e.objectId && kinds === "created,modified" && Math.abs(last.at - e.at) < 60_000) last.kind = "created";
      else g.at(-1)![1].push({ ...e });
    }
    return g;
  }, [entries]);

  return (
    <div className="page">
      <header className="page-head">
        <h1>{title}</h1>
        <IconButton label="Earlier" onClick={() => move(-1)}><ChevronLeft size={16} /></IconButton>
        <IconButton label="Later" onClick={() => move(1)}><ChevronRight size={16} /></IconButton>
        <button onClick={() => setAt(startOfDay(new Date()))}>Today</button>
        <input type="date" aria-label="Go to date" value={dayKey(at)} onChange={(e) => e.target.value && setAt(new Date(`${e.target.value}T00:00`))} />
        <span className="grow" />
        <label className="check"><input type="checkbox" checked={only} disabled={selected === undefined} onChange={(e) => setOnly(e.target.checked)} /> Only the selected file</label>
        <Segmented label="Range" value={span} options={[["day", "Day"], ["week", "Week"], ["month", "Month"]]} onChange={setSpan} />
      </header>
      <div className="kinds">
        {KINDS.map(([k, name, color]) => (
          <button key={k} aria-pressed={kinds.includes(k)} onClick={() => setKinds(kinds.includes(k) ? kinds.filter((x) => x !== k) : [...kinds, k])}><i style={{ background: color }} />{name}</button>
        ))}
      </div>
      {error && <Failed message={error} />}
      {span !== "day" && (
        <div className={`calendar ${span}`}>
          {span === "month" && Array.from({ length: weekday(from) }, (_, i) => <span key={`gap${i}`} />)}
          {days.map((d) => {
            const k = dayKey(d);
            const parts = byDay.get(k) ?? [];
            const n = parts.reduce((s, x) => s + x[1], 0);
            return (
              <button key={k} aria-pressed={k === day} data-today={k === dayKey(new Date())} disabled={!n} onClick={() => setDay(day === k ? undefined : k)} aria-label={`${d.toLocaleDateString("en-GB", { day: "numeric", month: "long" })}, ${count(n)} events`}>
                <span><b>{d.getDate()}</b> {d.toLocaleDateString("en-GB", { weekday: "short" })}{n > 0 && <em className="mono">{count(n)}</em>}</span>
                <span className="cal-bar" style={{ width: `${Math.sqrt(n / max) * 100}%` }}>{parts.map(([x, c]) => <i key={x} style={{ flexGrow: c, background: KIND.get(x)?.[2] }} />)}</span>
              </button>
            );
          })}
        </div>
      )}
      <div className="entries">
        {groups.map(([k, list]) => (
          <section key={k}>
            <h2>{new Date(`${k}T00:00`).toLocaleDateString("en-GB", { weekday: "short", day: "numeric", month: "short" })}</h2>
            <div>
              {list.map((e, i) => (
                <button className="line" key={i} aria-pressed={e.objectId === selected} onClick={() => select(e.objectId)} onDoubleClick={() => openFile({ id: e.objectId, name: e.name })}>
                  <time className="mono">{new Date(e.at).toLocaleTimeString("en-GB", { hour: "2-digit", minute: "2-digit" })}</time>
                  <i className="kind-dot" style={{ background: KIND.get(e.kind)?.[2] }} />
                  <Glyph of={{ category: e.category }} size={16} /><span>{e.name}</span>
                  <small className="muted">{KIND.get(e.kind)?.[1]}{e.detail && `: ${e.detail}`}</small>
                </button>
              ))}
            </div>
          </section>
        ))}
        {entries && !entries.length && <p className="hint">{kinds.length ? "Nothing happened in this period." : "Choose at least one kind of event."}</p>}
        {entries && entries.length === limit && limit < 500 && <button onClick={() => setLimit(500)}>Show more</button>}
      </div>
    </div>
  );
}
