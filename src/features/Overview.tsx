import { FolderPlus } from "lucide-react";
import { useEffect, useMemo, useRef, useState } from "react";
import { useData, useStore } from "../app/store";
import { addDays, ago, bytes, connectionLabel, count, dayKey, plural, startOfDay } from "../lib/format";
import { api, type Item, type Overview as Data, type Place } from "../lib/ipc";
import { categoryColor, DayColumns, Glyph, LinkMark, Mix, treemap } from "../micrographics";
import { Empty, Failed } from "../ui";
import { spaceIcon } from "./Spaces";

const DAYS = 90;

export function Overview() {
  const { run, go, env, reloadEnv, refresh } = useStore();
  const { data, error } = useData(api.overview, []);
  if (error) return <Failed message={error} />;
  if (!data) return null;
  if (!data.places)
    return (
      <Empty title="Choose a folder to explore">
        <p>Matter reads it, finds how its files are connected and never changes them. Nothing leaves this computer.</p>
        <div className="buttons">
          <button className="primary" onClick={() => run(api.addRoot())}><FolderPlus size={15} /> Add folder</button>
          {!env?.sample && <button onClick={() => run(api.useSample(true).then(reloadEnv).then(refresh))}>Try the sample</button>}
        </div>
      </Empty>
    );
  return (
    <div className="overview">
      <div className="figures">
        <Figure n={count(data.files)} label="files" />
        <Figure n={bytes(data.bytes)} label="indexed" />
        <Figure n={count(data.connections)} label="connections" />
        <Figure n={count(data.places)} label={data.places === 1 ? "folder" : "folders"} />
        {data.duplicateBytes > 0 && <Figure n={bytes(data.duplicateBytes)} label="in exact copies" />}
        <div className="figures-mix">
          <Mix parts={data.categories.map((c) => [c.key, c.files])} height={8} />
          <div className="legend">{data.categories.slice(0, 7).map((c) => <button key={c.key} onClick={() => go({ section: "search", query: `category:${c.key}` })}><i style={{ background: categoryColor(c.key) }} />{c.key} <span className="mono">{count(c.files)}</span></button>)}</div>
        </div>
      </div>
      <PlaceMap places={data.containers} />
      <aside className="overview-side">
        <Recent title="Recently modified" sort="modified" />
        <Recent title="Recently found" sort="indexed" />
        <Connections data={data} />
        <SpacesAndIdeas />
      </aside>
      <Activity />
    </div>
  );
}

const Figure = ({ n, label }: { n: string; label: string }) => <p className="figure"><b>{n}</b> {label}</p>;

/** Projects and folders by number of files, each showing what it is made of. */
function PlaceMap({ places }: { places: Place[] }) {
  const { select, go, selected } = useStore();
  const ref = useRef<HTMLDivElement>(null);
  const [size, setSize] = useState({ w: 800, h: 480 });
  useEffect(() => {
    const o = new ResizeObserver(([e]) => setSize({ w: e!.contentRect.width, h: e!.contentRect.height }));
    o.observe(ref.current!);
    return () => o.disconnect();
  }, []);
  // Square root, so one huge project does not hide the others; the exact count is written on each.
  // Fewer places when there is little room, so names stay readable.
  const shown = places.slice(0, Math.max(4, Math.floor((size.w * size.h) / 27_000)));
  const tiles = useMemo(() => treemap(shown.map((p) => ({ id: p.id, value: Math.sqrt(p.files) })), size.w, size.h), [places, size]);
  return (
    <div className="places" ref={ref}>
      {shown.map((p) => {
        const t = tiles.get(p.id);
        if (!t) return null;
        const [x, y, w, h] = t;
        return (
          <div key={p.id} className="place" data-on={p.id === selected} style={{ left: x, top: y, width: w - 4, height: h - 4 }}>
            <button className="place-name" aria-pressed={p.id === selected} title={`${p.path}. Double-click to see it in the graph.`} onClick={() => select(p.id)} onDoubleClick={() => go({ section: "explore", focus: p.id })}><Glyph of={{ kind: p.kind, category: p.kind }} /><b>{p.name}</b></button>
            {h > 74 && <small>{plural(p.files, "file")}{w > 190 && `, ${bytes(p.bytes)}, ${ago(p.modifiedAt)}`}</small>}
            {w > 100 && h > 100 && <TopFiles top={p.top} rest={p.files} rows={Math.floor((h - 96) / 25)} columns={Math.max(1, Math.floor((w - 24) / 190))} />}
            <Mix parts={p.mix} />
          </div>
        );
      })}
    </div>
  );
}

/** The best connected files, as many as fit. */
function TopFiles({ top, rest, rows, columns }: { top: Place["top"]; rest: number; rows: number; columns: number }) {
  const { select, selected, openFile } = useStore();
  const shown = top.slice(0, Math.max(0, rows * columns));
  if (!shown.length) return null;
  return (
    <div className="top-files" style={{ gridTemplateColumns: `repeat(${columns}, minmax(0, 1fr))` }}>
      {shown.map(([id, name, category]) => (
        <button key={id} aria-pressed={id === selected} title={name} onClick={() => select(id)} onDoubleClick={() => openFile({ id, name })}><Glyph of={{ category }} size={14} /><span>{name}</span></button>
      ))}
      {rest > shown.length && rows * columns > shown.length && <span className="muted">and {count(rest - shown.length)} more</span>}
    </div>
  );
}

function Recent({ title, sort }: { title: string; sort: "modified" | "indexed" }) {
  const { select, selected, openFile } = useStore();
  const { data } = useData(() => api.list({ sort, limit: 6 }), [sort]);
  return (
    <section>
      <h2>{title}</h2>
      {data?.items.map((o: Item) => (
        <button className="line" key={o.id} aria-pressed={o.id === selected} onClick={() => select(o.id)} onDoubleClick={() => openFile(o)} title={o.path}>
          <Glyph of={o} size={16} /><span>{o.name}</span><time>{ago(sort === "modified" ? o.modifiedAt : o.indexedAt)}</time>
        </button>
      ))}
    </section>
  );
}

function Connections({ data }: { data: Data }) {
  const max = Math.max(1, ...data.types.map((t) => t[1]));
  return (
    <section>
      <h2>Connections</h2>
      {data.types.map(([t, n]) => (
        <div className="line static" key={t}><LinkMark type={t} /><span>{connectionLabel(t)}</span><i className="meter"><u style={{ width: `${Math.sqrt(n / max) * 100}%` }} /></i><span className="mono">{count(n)}</span></div>
      ))}
    </section>
  );
}

function SpacesAndIdeas() {
  const { go, run } = useStore();
  const { data: spaces } = useData(api.spaces, []);
  const { data: ideas } = useData(api.suggestions, []);
  return (
    <>
      {!!spaces?.length && (
        <section>
          <h2>Spaces</h2>
          {spaces.slice(0, 4).map((s) => (
            <button className="line" key={s.id} onClick={() => go({ section: "spaces", spaceId: s.id })}>
              <span className="space-dot" style={{ color: s.color }}>{spaceIcon(s.icon, 15)}</span><span>{s.name}</span><time>{ago(s.lastAccessedAt ?? s.createdAt)}</time>
            </button>
          ))}
        </section>
      )}
      {!!ideas?.length && (
        <section>
          <h2>Suggested collections</h2>
          {ideas.slice(0, 4).map((s) => (
            <div className="line static" key={s.name}>
              <span>{s.name}</span><span className="mono">{count(s.objects)}</span>
              <button onClick={() => run(api.saveCollection(null, { name: s.name, kind: "smart", matchAll: true, rules: s.rules }), "Collection created")}>Create</button>
            </div>
          ))}
        </section>
      )}
    </>
  );
}

function Activity() {
  const { go } = useStore();
  const [today] = useState(() => startOfDay(new Date()));
  const from = addDays(today, 1 - DAYS);
  const { data } = useData(() => api.buckets({ from: from.getTime(), to: addDays(today, 1).getTime(), kinds: ["created", "modified"] }), [from.getTime()]);
  const days = useMemo(() => {
    const n = new Map<string, number>();
    for (const b of data ?? []) n.set(b.day, (n.get(b.day) ?? 0) + b.count);
    return Array.from({ length: DAYS }, (_, i) => {
      const d = addDays(from, i);
      return { key: dayKey(d), label: d.toLocaleDateString("en-GB", { day: "numeric", month: "short" }), n: n.get(dayKey(d)) ?? 0 };
    });
  }, [data, from.getTime()]);
  return (
    <div className="activity">
      <h2>Created and modified, last {DAYS} days</h2>
      <DayColumns days={days} height={46} onPick={() => go({ section: "timeline" })} />
      <div className="axis">{[0, 30, 60, DAYS - 1].map((i) => <span key={i} style={{ left: `${(i / (DAYS - 1)) * 100}%` }}>{days[i]!.label}</span>)}</div>
    </div>
  );
}
