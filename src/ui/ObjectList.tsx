import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { useData, useStore } from "../app/store";
import { ago, bytes, plural, when } from "../lib/format";
import { api, type Item, type ListQuery, type SortKey } from "../lib/ipc";
import { categoryColor, Glyph, Recency } from "../micrographics";
import { Failed, Highlight, Segmented, Snippet } from "./index";

const PAGE = 100;
export const DRAG_TYPE = "application/x-matter-objects";

const COLUMNS: [SortKey, string][] = [["name", "Name"], ["modified", "Modified"], ["size", "Size"]];

/** Files as rows or tiles. Used by every section that shows a set of objects. */
export function ObjectList({ query, empty, onRemove, removeLabel, tools }: { query: Omit<ListQuery, "limit" | "offset">; empty: ReactNode; onRemove?: (ids: number[]) => void; removeLabel?: string; tools?: ReactNode }) {
  const { selected, select, openFile, setDragging } = useStore();
  const [sort, setSort] = useState<{ key: SortKey; ascending: boolean }>({ key: query.sort ?? "relevance", ascending: false });
  const [limit, setLimit] = useState(PAGE);
  const [view, setView] = useState<"list" | "grid">("list");
  const [marked, setMarked] = useState<Set<number>>(new Set());
  const key = JSON.stringify(query);
  useEffect(() => {
    setLimit(PAGE);
    setMarked(new Set());
  }, [key]);
  const { data, error, loading } = useData(() => api.list({ ...query, sort: sort.key, ascending: sort.ascending, limit }), [key, sort, limit], query.text ? 120 : 0);

  const end = useRef<HTMLDivElement>(null);
  const more = !!data && data.items.length < data.total && limit < 500;
  useEffect(() => {
    if (!more || !end.current || !("IntersectionObserver" in window)) return;
    const o = new IntersectionObserver(([e]) => e!.isIntersecting && setLimit((l) => Math.min(500, l + PAGE)));
    o.observe(end.current);
    return () => o.disconnect();
  }, [more, data?.items.length]);

  const items = data?.items ?? [];
  const words = data?.words ?? [];
  const total = useMemo(() => items.reduce((s, i) => s + i.size, 0), [items]);
  const maxSize = useMemo(() => Math.max(1, ...items.map((i) => i.size)), [items]);

  const pick = (o: Item, e: { ctrlKey: boolean; metaKey: boolean }) => {
    if (e.ctrlKey || e.metaKey) {
      const m = new Set(marked.size ? marked : selected !== undefined ? [selected] : []);
      if (!m.delete(o.id)) m.add(o.id);
      setMarked(m);
    } else setMarked(new Set());
    select(o.id);
  };
  const move = (e: React.KeyboardEvent, i: number) => {
    const d = e.key === "ArrowDown" ? 1 : e.key === "ArrowUp" ? -1 : 0;
    if (e.key === "Enter") openFile(items[i]!);
    if (!d || !items[i + d]) return;
    e.preventDefault();
    select(items[i + d]!.id);
    (e.currentTarget.parentElement?.querySelectorAll<HTMLElement>("[role=option]")[i + d])?.focus();
  };
  const row = (o: Item, i: number) => ({
    role: "option" as const,
    tabIndex: o.id === selected || (i === 0 && !items.some((x) => x.id === selected)) ? 0 : -1,
    "aria-selected": o.id === selected || marked.has(o.id),
    draggable: true,
    onClick: (e: React.MouseEvent) => pick(o, e),
    onDoubleClick: () => openFile(o),
    onKeyDown: (e: React.KeyboardEvent) => move(e, i),
    onDragStart: (e: React.DragEvent) => {
      const ids = marked.has(o.id) ? [...marked] : [o.id];
      e.dataTransfer.setData(DRAG_TYPE, JSON.stringify(ids));
      e.dataTransfer.effectAllowed = "copy";
      setDragging(ids);
    },
    onDragEnd: () => setDragging(undefined),
  });

  return (
    <section className="objects" aria-busy={loading}>
      <div className="objects-bar">
        <span className="muted">{data ? plural(data.total, "file") : ""}</span>
        {marked.size > 1 && <span className="muted">{marked.size} selected</span>}
        {onRemove && (marked.size > 0 || items.some((i) => i.id === selected)) && (
          <button onClick={() => onRemove(marked.size ? [...marked] : [selected!])}>{removeLabel}</button>
        )}
        <span className="grow" />
        {tools}
        <Segmented label="View" value={view} options={[["list", "List"], ["grid", "Grid"]]} onChange={setView} />
      </div>
      {error && <Failed message={error} />}
      {data && !items.length && !error && empty}
      {!!items.length && view === "list" && (
        <>
          <div className="row head">
            {COLUMNS.map(([k, name]) => (
              <button key={k} aria-label={`Sort by ${name.toLowerCase()}`} aria-pressed={sort.key === k} onClick={() => setSort({ key: k, ascending: sort.key === k ? !sort.ascending : k === "name" })}>
                {name}
                {sort.key === k && (sort.ascending ? " ↑" : " ↓")}
              </button>
            ))}
            <span title="Connections to other files">Links</span>
          </div>
          <div className="rows" role="listbox" aria-label="Files" aria-multiselectable>
            {items.map((o, i) => (
              <div key={o.id} className="row" {...row(o, i)}>
                <span className="name">
                  <Glyph of={o} />
                  <span>
                    <b><Highlight text={o.name} words={words} /></b>
                    {o.snippet && /\u0002/.test(o.snippet) ? <Snippet text={o.snippet} /> : <small className="mono" title={o.path}>{shorten(o.parent, 46)}</small>}
                  </span>
                </span>
                <span className="muted" title={when(o.modifiedAt)}><Recency at={o.modifiedAt} /> {ago(o.modifiedAt)}</span>
                <span className="size"><i style={{ width: `${Math.max(2, Math.sqrt(o.size / maxSize) * 100)}%`, background: categoryColor(o.category) }} />{bytes(o.size)}</span>
                <span className="mono muted">{o.connections || ""}</span>
              </div>
            ))}
          </div>
        </>
      )}
      {!!items.length && view === "grid" && (
        <div className="tiles" role="listbox" aria-label="Files" aria-multiselectable>
          {items.map((o, i) => (
            <div key={o.id} className="tile" {...row(o, i)}>
              <Glyph of={o} size={30} />
              <b title={o.name}>{o.name}</b>
              <small className="muted">{bytes(o.size)}, {ago(o.modifiedAt)}</small>
            </div>
          ))}
        </div>
      )}
      {more && <div ref={end} className="more"><button onClick={() => setLimit(Math.min(500, limit + PAGE))}>Show more</button></div>}
      {data && data.total > 500 && limit >= 500 && <p className="muted more">Showing the first 500, {bytes(total)}. Narrow the search to see others.</p>}
    </section>
  );
}

export function shorten(path: string, max = 64): string {
  if (path.length <= max) return path;
  const parts = path.split("\\");
  let tail = parts.pop() ?? "";
  while (parts.length > 1 && tail.length + parts.at(-1)!.length + parts[0]!.length + 6 < max) tail = `${parts.pop()}\\${tail}`;
  return `${parts[0]}\\…\\${tail}`;
}
