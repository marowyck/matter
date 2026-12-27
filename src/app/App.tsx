import { PanelLeft, PanelRight, Search as SearchIcon, X } from "lucide-react";
import { useEffect, useState, type ComponentType } from "react";
import { Collections } from "../features/Collections";
import { Explore } from "../features/Explore";
import { Indexing, STATE } from "../features/Indexing";
import { Overview } from "../features/Overview";
import { Search } from "../features/Search";
import { Settings } from "../features/Settings";
import { Spaces, spaceIcon } from "../features/Spaces";
import { Timeline } from "../features/Timeline";
import { Inspector } from "../inspector/Inspector";
import { count, plural } from "../lib/format";
import { api } from "../lib/ipc";
import { Pulse } from "../micrographics";
import { Confirm, IconButton } from "../ui";
import { Boundary } from "../ui/Boundary";
import { DRAG_TYPE, shorten } from "../ui/ObjectList";
import { Palette } from "./Palette";
import { SECTIONS } from "./sections";
import { StoreProvider, useData, useStore, type Section } from "./store";

const VIEWS: Record<Section, ComponentType> = { overview: Overview, explore: Explore, spaces: Spaces, collections: Collections, timeline: Timeline, search: Search, indexing: Indexing, settings: Settings };

export const App = () => (
  <StoreProvider>
    <Shell />
  </StoreProvider>
);

function saved<T>(key: string, fallback: T): T {
  try {
    return (JSON.parse(localStorage.getItem(key) ?? "null") as T | null) ?? fallback;
  } catch {
    return fallback;
  }
}

function useSaved<T>(key: string, fallback: T): [T, (v: T) => void] {
  const [v, set] = useState(() => saved(key, fallback));
  return [v, (x) => (localStorage.setItem(key, JSON.stringify(x)), set(x))];
}

function Shell() {
  const s = useStore();
  const { view, go, env, panel, question, answer, message, dismiss, run, reloadEnv, refresh } = s;
  const [palette, setPalette] = useState(false);
  const [names, setNames] = useSaved("nav-names", true);
  const [inspector, setInspector] = useSaved("inspector", true);
  const [width, setWidth] = useSaved("inspector-width", 340);
  const [narrow, setNarrow] = useState(() => innerWidth < 1100);
  useEffect(() => {
    const f = () => setNarrow(innerWidth < 1100);
    addEventListener("resize", f);
    return () => removeEventListener("resize", f);
  }, []);
  const labels = names && !narrow;
  const Current = VIEWS[view.section];

  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      if (!e.ctrlKey || e.altKey) return;
      const n = Number(e.key);
      if (e.key.toLowerCase() === "k") setPalette(true);
      else if (e.key.toLowerCase() === "b") setNames(!names);
      else if (e.key.toLowerCase() === "i") setInspector(!inspector);
      else if (n >= 1 && n <= SECTIONS.length) go({ section: SECTIONS[n - 1]!.id });
      else return;
      e.preventDefault();
    };
    addEventListener("keydown", key);
    return () => removeEventListener("keydown", key);
  });

  const aside = inspector || !!panel;
  return (
    <div className="shell" style={{ gridTemplateColumns: `${labels ? 176 : 52}px minmax(0,1fr) ${aside ? `${narrow ? 290 : width}px` : "0"}` }}>
      <header className="top">
        <b className="brand">Matter</b>
        <button className="top-search" onClick={() => setPalette(true)}><SearchIcon size={14} /><span>Search files, contents, tags</span><kbd>Ctrl K</kbd></button>
        {env?.sample && (
          <div className="sample" role="status">Sample environment <button onClick={() => run(api.useSample(false).then(reloadEnv).then(() => (s.select(undefined), go({ section: "overview" }), refresh())))}>Leave</button></div>
        )}
        <span className="grow" />
        <IconButton label="Section names (Ctrl+B)" pressed={labels} disabled={narrow} onClick={() => setNames(!names)}><PanelLeft size={16} /></IconButton>
        <IconButton label="Inspector (Ctrl+I)" pressed={inspector} onClick={() => setInspector(!inspector)}><PanelRight size={16} /></IconButton>
      </header>
      <nav className="rail" aria-label="Sections">
        {SECTIONS.map(({ id, name, icon: I }, i) => (
          <button key={id} aria-current={view.section === id ? "page" : undefined} aria-label={name} title={`${name} (Ctrl+${i + 1})`} onClick={() => go({ section: id })}>
            <I size={18} strokeWidth={1.6} />{labels && <span>{name}</span>}
            {id === "indexing" && !!s.status?.failed && <em>{count(s.status.failed)}</em>}
          </button>
        ))}
      </nav>
      <main className="work" key={env?.sample ? "sample" : "own"}><Boundary key={view.section}><Current /></Boundary></main>
      {aside && (
        <aside className="side" aria-label="Inspector">
          <Resizer width={width} onChange={setWidth} />
          <div className="side-scroll"><Boundary key={panel ? "panel" : s.selected}>{panel ?? <Inspector />}</Boundary></div>
        </aside>
      )}
      <StatusBar />
      <DropDock />
      {message && (
        <div className="toast" role={message.error ? "alert" : "status"} data-error={message.error}>
          <span>{message.text}</span><IconButton label="Dismiss" onClick={dismiss}><X size={14} /></IconButton>
        </div>
      )}
      {question && <Confirm title={question.title} body={question.body} action={question.action} onAnswer={answer} />}
      {palette && <Palette onClose={() => setPalette(false)} />}
    </div>
  );
}

function Resizer({ width, onChange }: { width: number; onChange: (w: number) => void }) {
  const clamp = (w: number) => Math.round(Math.max(280, Math.min(620, w)));
  return (
    <div
      className="resizer"
      role="separator"
      aria-label="Inspector width"
      aria-orientation="vertical"
      aria-valuenow={width}
      aria-valuemin={280}
      aria-valuemax={620}
      tabIndex={0}
      onPointerDown={(e) => e.currentTarget.setPointerCapture(e.pointerId)}
      onPointerMove={(e) => e.buttons === 1 && onChange(clamp(innerWidth - e.clientX))}
      onKeyDown={(e) => {
        if (e.key === "ArrowLeft") onChange(clamp(width + 20));
        if (e.key === "ArrowRight") onChange(clamp(width - 20));
      }}
    />
  );
}

function StatusBar() {
  const { status, go } = useStore();
  const { data } = useData(api.roots, []);
  if (!status) return <footer className="foot" />;
  const files = data?.reduce((s, r) => s + r.files, 0) ?? 0;
  const left = status.queued + status.unconnected;
  return (
    <footer className="foot">
      <button onClick={() => go({ section: "indexing" })}><Pulse state={status.state} /> {STATE[status.state]}</button>
      <span>{plural(files, "file")}</span>
      {left > 0 && <span>{count(left)} left</span>}
      {status.failed > 0 && <button className="bad" onClick={() => go({ section: "indexing" })}>{plural(status.failed, "problem")}</button>}
      <span className="grow" />
      {status.current && <span className="mono">{shorten(status.current, 80)}</span>}
    </footer>
  );
}

/** Appears while files are being dragged, offering every place that can take them. */
function DropDock() {
  const { dragging, setDragging, run } = useStore();
  return dragging ? <Dock count={dragging.length} onDone={() => setDragging(undefined)} run={run} /> : null;
}

function Dock({ count: n, onDone, run }: { count: number; onDone: () => void; run: (p: Promise<unknown>, done?: string) => void }) {
  const { data: spaces } = useData(api.spaces, []);
  const { data: collections } = useData(() => api.collections(), []);
  const [over, setOver] = useState<string>();
  const target = (key: string, name: string, add: (ids: number[]) => Promise<void>) => ({
    "data-over": over === key,
    onDragOver: (e: React.DragEvent) => (e.preventDefault(), setOver(key)),
    onDragLeave: () => setOver(undefined),
    onDrop: (e: React.DragEvent) => {
      e.preventDefault();
      const ids = JSON.parse(e.dataTransfer.getData(DRAG_TYPE) || "[]") as number[];
      onDone();
      if (ids.length) run(add(ids), `Added to ${name}`);
    },
  });
  const manual = collections?.filter((k) => k.kind === "manual") ?? [];
  return (
    <div className="dock" aria-label="Drop files here">
      <span>Add {plural(n, "file")} to</span>
      {spaces?.map((s) => <div key={s.id} style={{ color: s.color }} {...target(`s${s.id}`, s.name, (ids) => api.addToSpace(s.id, ids))}>{spaceIcon(s.icon, 16)} {s.name}</div>)}
      {manual.map((k) => <div key={`k${k.id}`} {...target(`k${k.id}`, k.name, (ids) => api.addToCollection(k.id, ids))}>{k.name}</div>)}
      {!spaces?.length && !manual.length && <span className="muted">Create a space first, then drag files here.</span>}
    </div>
  );
}
