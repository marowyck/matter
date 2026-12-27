import { Focus, Maximize, Minus, Plus, Search, Shrink, Waypoints } from "lucide-react";
import { useEffect, useMemo, useRef, useState } from "react";
import { scopeOf, useData, useStore } from "../app/store";
import { GraphView, type GraphHandle } from "../graph/GraphView";
import type { LayoutName } from "../graph/layout";
import { around, collapse, expand, fromGraph, MAX_NODES, type Model } from "../graph/model";
import { connectionLabel, count, plural } from "../lib/format";
import { api, type Scope } from "../lib/ipc";
import { categoryColor, Glyph, LinkMark } from "../micrographics";
import { Empty, Failed, IconButton, Segmented } from "../ui";

const START = 110;

/** Remembers the search text while it is typed, and applies it to the graph on demand. */
export function Explore({ scope }: { scope?: Scope }) {
  const { view, selected, select, refresh, run, version, go } = useStore();
  const s = scope ?? scopeOf(view);
  const [layout, setLayout] = useState<LayoutName>("terrain");
  const [text, setText] = useState("");
  const [query, setQuery] = useState("");
  const [hiddenTypes, setHiddenTypes] = useState<Set<string>>(new Set());
  const [hiddenKinds, setHiddenKinds] = useState<Set<string>>(new Set());
  const [min, setMin] = useState(0);
  const [focused, setFocused] = useState<number>();
  const [model, setModel] = useState<Model>();
  const handle = useRef<GraphHandle>(null);
  const start = view.focus;

  const { data, error } = useData(() => (start !== undefined && !query ? api.neighbours(start, 40) : api.graph({ ...s, text: query, limit: START })), [s, query, start]);

  // While indexing, keep what the user expanded and only refresh facts about it.
  const base = useRef("");
  useEffect(() => {
    if (!data) return;
    const key = JSON.stringify([s, query, start]);
    if (base.current !== key || !model?.expanded.size) {
      base.current = key;
      setModel(fromGraph(data));
      return;
    }
    let live = true;
    api.among([...model.nodes.keys()]).then(
      (g) => live && setModel((m) => m && { ...m, nodes: new Map(g.nodes.filter((n) => m.nodes.has(n.id)).map((n) => [n.id, n])), edges: new Map(g.edges.map((e) => [e.id, e])) }),
      () => {},
    );
    return () => {
      live = false;
    };
    // The model is read only to decide how to merge; depending on it would loop.
  }, [data, version]);

  useEffect(() => {
    if (start !== undefined) select(start);
  }, [start]);

  const seen = useMemo(() => {
    if (!model) return { nodes: [], edges: [], types: [] as [string, number][], kinds: [] as [string, number][] };
    const near = focused !== undefined && model.nodes.has(focused) ? around(model, focused, 2) : undefined;
    const nodes = [...model.nodes.values()].filter((n) => !hiddenKinds.has(n.kind === "file" ? n.category : n.kind) && (!near || near.has(n.id)));
    const ids = new Set(nodes.map((n) => n.id));
    const edges = [...model.edges.values()].filter((e) => !hiddenTypes.has(e.type) && ids.has(e.source) && ids.has(e.target) && (e.type === "belongs_to" || e.confidence >= min));
    const tally = (v: string[]) => [...v.reduce((m, x) => m.set(x, (m.get(x) ?? 0) + 1), new Map<string, number>())].sort((a, b) => b[1] - a[1]);
    return { nodes, edges, types: tally([...model.edges.values()].map((e) => e.type)), kinds: tally([...model.nodes.values()].map((n) => (n.kind === "file" ? n.category : n.kind))) };
  }, [model, hiddenKinds, hiddenTypes, min, focused]);

  const matches = useMemo(() => {
    const t = text.trim().toLowerCase();
    return t && t !== query.toLowerCase() ? new Set(seen.nodes.filter((n) => n.name.toLowerCase().includes(t)).map((n) => n.id)) : undefined;
  }, [text, query, seen]);

  const grow = (id: number) => {
    if (model?.expanded.has(id)) return setModel(collapse(model, id));
    run(api.neighbours(id, 24).then((g) => setModel((m) => m && expand(m, id, g))));
  };
  const flip = (set: Set<string>, put: (s: Set<string>) => void, k: string) => {
    const n = new Set(set);
    if (!n.delete(k)) n.add(k);
    put(n);
  };
  const chosen = selected !== undefined ? model?.nodes.get(selected) : undefined;

  if (error) return <Failed message={error} />;
  if (model && !model.nodes.size && !query)
    return (
      <Empty title="Nothing to map yet">
        <p>The terrain appears once files are indexed.</p>
        <button onClick={() => go({ section: "indexing" })}>Go to indexing</button>
      </Empty>
    );
  return (
    <div className="explore">
      <GraphView ref={handle} nodes={seen.nodes} edges={seen.edges} layout={layout} centre={focused ?? selected} selected={selected} matches={matches} onSelect={select} onExpand={grow} />
      <div className="explore-top">
        <form className="find" onSubmit={(e) => (e.preventDefault(), setQuery(text.trim()))}>
          <Search size={14} aria-hidden />
          <input aria-label="Find in the graph" placeholder="Find here, Enter to map" value={text} onChange={(e) => (setText(e.target.value), !e.target.value && setQuery(""))} />
        </form>
        <Segmented label="Layout" value={layout} options={[["terrain", "Terrain"], ["hierarchy", "Hierarchy"], ["radial", "Radial"]]} onChange={setLayout} />
        <span className="grow" />
        {start !== undefined && <button onClick={() => go({ ...view, focus: undefined })}>Show everything</button>}
        <IconButton label="Zoom out" onClick={() => handle.current?.zoom(1 / 1.35)}><Minus size={16} /></IconButton>
        <IconButton label="Zoom in" onClick={() => handle.current?.zoom(1.35)}><Plus size={16} /></IconButton>
        <IconButton label="Fit to window" onClick={() => handle.current?.fit()}><Maximize size={15} /></IconButton>
      </div>
      {chosen && (
        <div className="explore-node" role="toolbar" aria-label={`Actions for ${chosen.name}`}>
          <Glyph of={chosen} /><b>{chosen.name}</b>
          <button onClick={() => grow(chosen.id)}>{model?.expanded.has(chosen.id) ? <><Shrink size={14} /> Collapse</> : <><Waypoints size={14} /> Expand</>}</button>
          <button aria-pressed={focused === chosen.id} onClick={() => setFocused(focused === chosen.id ? undefined : chosen.id)}><Focus size={14} /> Focus</button>
        </div>
      )}
      {focused !== undefined && focused !== selected && <button className="explore-unfocus" onClick={() => setFocused(undefined)}>Leave focus</button>}
      <div className="explore-legend">
        <div>
          {seen.kinds.map(([k, n]) => (
            <button key={k} aria-pressed={!hiddenKinds.has(k)} onClick={() => flip(hiddenKinds, setHiddenKinds, k)}><i style={{ background: categoryColor(k) }} />{k} <span className="mono">{n}</span></button>
          ))}
        </div>
        <div>
          {seen.types.map(([t, n]) => (
            <button key={t} aria-pressed={!hiddenTypes.has(t)} onClick={() => flip(hiddenTypes, setHiddenTypes, t)}><LinkMark type={t} />{connectionLabel(t)} <span className="mono">{n}</span></button>
          ))}
          <label>Strength over <input type="range" min={0} max={0.95} step={0.05} value={min} onChange={(e) => setMin(Number(e.target.value))} /> <span className="mono">{Math.round(min * 100)}</span></label>
        </div>
        <p className="muted">
          {plural(seen.nodes.filter((n) => n.kind === "file").length, "file")} of {count(data?.total ?? 0)}
          {(model?.nodes.size ?? 0) >= MAX_NODES && ". The map is full; collapse something to expand more"}
        </p>
      </div>
      {model && !model.nodes.size && query && <div className="explore-none"><p>Nothing matches “{query}”.</p><button onClick={() => (setText(""), setQuery(""), refresh())}>Clear</button></div>}
    </div>
  );
}
