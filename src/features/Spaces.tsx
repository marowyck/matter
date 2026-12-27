import { Archive, BookOpen, Briefcase, Code, FlaskConical, GraduationCap, Home, Landmark, Layers, Music, Palette, Pencil, Plus, Trash2, Users } from "lucide-react";
import { useEffect, useState } from "react";
import { useData, useStore } from "../app/store";
import { ago, bytes, plural, when } from "../lib/format";
import { api, type Space, type SpaceInput } from "../lib/ipc";
import { Mix } from "../micrographics";
import { accent, Empty, Failed, IconButton, Panel, Segmented } from "../ui";
import { ObjectList } from "../ui/ObjectList";
import { CollectionPanel } from "./CollectionPanel";
import { Explore } from "./Explore";

const ICONS = { layers: Layers, study: GraduationCap, code: Code, work: Briefcase, research: FlaskConical, money: Landmark, book: BookOpen, art: Palette, music: Music, home: Home, people: Users, archive: Archive };
const COLORS = ["#6fe0b0", "#8cc7e8", "#d9c67a", "#e09a86", "#b7a5e6", "#9ed67c", "#e58fb5", "#aebdb8"];

export function spaceIcon(name: string, size = 18) {
  const I = ICONS[name as keyof typeof ICONS] ?? Layers;
  return <I size={size} aria-hidden />;
}

export function Spaces() {
  const { view, openPanel } = useStore();
  const { data, error } = useData(api.spaces, []);
  if (error) return <Failed message={error} />;
  if (!data) return null;
  const space = data.find((s) => s.id === view.spaceId);
  if (space) return <Room key={space.id} s={space} all={data} />;
  if (!data.length)
    return (
      <Empty title="A space gathers files from anywhere">
        <p>Files stay where they are. The same file can be in several spaces.</p>
        <button className="primary" onClick={() => openPanel(<SpacePanel />)}><Plus size={15} /> New space</button>
      </Empty>
    );
  return <Shelf spaces={data} />;
}

function Shelf({ spaces }: { spaces: Space[] }) {
  const { go, openPanel } = useStore();
  return (
    <div className="page">
      <header className="page-head"><h1>Spaces</h1><span className="grow" /><button className="primary" onClick={() => openPanel(<SpacePanel />)}><Plus size={15} /> New space</button></header>
      <div className="shelf">
        {spaces.map((s) => (
          <button key={s.id} style={accent(s.color)} onClick={() => go({ section: "spaces", spaceId: s.id })}>
            <span className="space-mark">{spaceIcon(s.icon, 20)}</span>
            <span className="shelf-name"><b>{s.name}</b>{s.description && <small>{s.description}</small>}</span>
            <Mix parts={s.mix} />
            <span>{plural(s.objects, "file")}</span>
            <span className="muted">{bytes(s.bytes)}</span>
            <time className="muted">{s.lastAccessedAt ? `opened ${ago(s.lastAccessedAt)}` : `created ${ago(s.createdAt)}`}</time>
          </button>
        ))}
      </div>
    </div>
  );
}

function Room({ s, all }: { s: Space; all: Space[] }) {
  const { go, openPanel, ask, run, view } = useStore();
  const [tab, setTab] = useState<"files" | "graph">("files");
  const [text, setText] = useState("");
  const { data: collections } = useData(() => api.collections(s.id), [s.id]);
  const { data: related } = useData(() => api.relatedSpaces(s.id), [s.id]);
  useEffect(() => void api.touchSpace(s.id), [s.id]);
  const open = collections?.find((k) => k.id === view.collectionId);
  return (
    <div className="page room" style={accent(s.color)}>
      <header className="page-head">
        <span className="space-mark">{spaceIcon(s.icon, 20)}</span>
        <select className="title-select" aria-label="Space" value={s.id} onChange={(e) => go({ section: "spaces", spaceId: Number(e.target.value) })}>
          {all.map((x) => <option key={x.id} value={x.id}>{x.name}</option>)}
        </select>
        <button onClick={() => go({ section: "spaces" })}>All spaces</button>
        <span className="muted">{s.description}</span>
        <span className="grow" />
        <input aria-label={`Search in ${s.name}`} placeholder={`Search in ${s.name}`} value={text} onChange={(e) => (setText(e.target.value), setTab("files"))} />
        <Segmented label="Show" value={tab} options={[["files", "Files"], ["graph", "Graph"]]} onChange={setTab} />
        <IconButton label="Edit space" onClick={() => openPanel(<SpacePanel space={s} />)}><Pencil size={15} /></IconButton>
        <IconButton
          label="Delete space"
          onClick={() => ask({ title: `Delete ${s.name}?`, body: "The space and its collections go away. The files stay exactly where they are.", action: "Delete space", run: () => api.deleteSpace(s.id).then(() => go({ section: "spaces" })) })}
        ><Trash2 size={15} /></IconButton>
      </header>
      <div className="room-strip">
        <button aria-pressed={!open} onClick={() => go({ section: "spaces", spaceId: s.id })}>Everything</button>
        {collections?.map((k) => <button key={k.id} aria-pressed={k.id === open?.id} onClick={() => go({ section: "spaces", spaceId: s.id, collectionId: k.id })}>{k.name} <span className="mono">{k.objects}</span></button>)}
        <button onClick={() => openPanel(<CollectionPanel spaceId={s.id} />)}><Plus size={13} /> Collection</button>
        <span className="grow" />
        {related?.map((r) => (
          <button key={r.id} style={{ color: r.color }} title={`${plural(r.shared, "shared file")}, ${plural(r.links, "connected file")}`} onClick={() => go({ section: "spaces", spaceId: r.id })}>{r.name}</button>
        ))}
        <span className="muted" title={when(s.createdAt)}>Created {ago(s.createdAt)}</span>
      </div>
      {tab === "graph" ? (
        <Explore scope={{ spaceId: s.id, collectionId: open?.id }} />
      ) : (
        <ObjectList
          query={{ spaceId: s.id, collectionId: open?.id, text, snippets: true }}
          onRemove={(ids) => run(open?.kind === "manual" ? api.removeFromCollection(open.id, ids) : api.removeFromSpace(s.id, ids))}
          removeLabel={open?.kind === "manual" ? "Remove from collection" : "Remove from space"}
          empty={
            text ? <p className="hint">Nothing here matches “{text}”.</p> : (
              <Empty title={open ? "This collection is empty" : "This space is empty"}>
                <p>Drag files onto it from Search, or use “Add to a space” in the inspector.</p>
                <button onClick={() => go({ section: "search" })}>Find files</button>
              </Empty>
            )
          }
        />
      )}
    </div>
  );
}

function SpacePanel({ space }: { space?: Space }) {
  const { openPanel, run, go } = useStore();
  const [f, set] = useState<SpaceInput>(space ?? { name: "", description: "", icon: "layers", color: COLORS[0]! });
  const close = () => openPanel(undefined);
  const save = () =>
    run(
      api.saveSpace(space?.id ?? null, { name: f.name, description: f.description, icon: f.icon, color: f.color }).then((id) => {
        close();
        if (!space) go({ section: "spaces", spaceId: id });
      }),
    );
  return (
    <Panel title={space ? "Edit space" : "New space"} onClose={close} onSubmit={save} submit={space ? "Save" : "Create"} disabled={!f.name.trim()}>
      <label>Name<input autoFocus value={f.name} maxLength={80} onChange={(e) => set({ ...f, name: e.target.value })} /></label>
      <label>Description<textarea rows={3} value={f.description} onChange={(e) => set({ ...f, description: e.target.value })} /></label>
      <fieldset><legend>Icon</legend><div className="picks">{Object.keys(ICONS).map((k) => <IconButton key={k} label={k} pressed={f.icon === k} onClick={() => set({ ...f, icon: k })}>{spaceIcon(k)}</IconButton>)}</div></fieldset>
      <fieldset><legend>Colour</legend><div className="picks">{COLORS.map((c) => <IconButton key={c} label={`Colour ${c}`} pressed={f.color === c} onClick={() => set({ ...f, color: c })}><i className="swatch" style={{ background: c }} /></IconButton>)}</div></fieldset>
    </Panel>
  );
}
