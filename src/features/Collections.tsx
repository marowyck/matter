import { Hand, ListFilter, Pencil, Plus, Trash2 } from "lucide-react";
import { useData, useStore } from "../app/store";
import { bytes, count } from "../lib/format";
import { api } from "../lib/ipc";
import { Empty, Failed, IconButton } from "../ui";
import { ObjectList } from "../ui/ObjectList";
import { CollectionPanel, describe } from "./CollectionPanel";

export function Collections() {
  const { view, go, openPanel, run, ask } = useStore();
  const { data, error } = useData(() => api.collections(), []);
  const { data: ideas } = useData(api.suggestions, []);
  if (error) return <Failed message={error} />;
  if (!data) return null;
  const open = data.find((k) => k.id === view.collectionId) ?? data[0];
  const create = () => openPanel(<CollectionPanel />);
  return (
    <div className="split">
      <nav className="split-list" aria-label="Collections">
        <header className="page-head"><h1>Collections</h1><span className="grow" /><IconButton label="New collection" onClick={create}><Plus size={16} /></IconButton></header>
        {data.map((k) => (
          <button className="line" key={k.id} aria-pressed={k.id === open?.id} onClick={() => go({ section: "collections", collectionId: k.id })}>
            {k.kind === "smart" ? <ListFilter size={15} aria-label="Filled by rules" /> : <Hand size={15} aria-label="Filled by hand" />}
            <span>{k.name}</span><span className="mono">{count(k.objects)}</span>
          </button>
        ))}
        {!!ideas?.length && <h2>Suggested</h2>}
        {ideas?.map((s) => (
          <button className="line" key={s.name} title="Create this collection" onClick={() => run(api.saveCollection(null, { name: s.name, kind: "smart", matchAll: true, rules: s.rules }).then((id) => go({ section: "collections", collectionId: id })))}>
            <Plus size={15} aria-hidden /><span>{s.name}</span><span className="mono">{count(s.objects)}</span>
          </button>
        ))}
      </nav>
      {open ? (
        <div className="page">
          <header className="page-head">
            <h1>{open.name}</h1>
            <span className="muted nowrap">{bytes(open.bytes)}</span>
            <div className="rules">{open.rules.map((r, i) => <span key={i}>{i > 0 && <em>{open.matchAll ? "and" : "or"}</em>}{describe(r)}</span>)}</div>
            <span className="grow" />
            <IconButton label="Edit collection" onClick={() => openPanel(<CollectionPanel key={open.id} collection={open} spaceId={open.spaceId ?? undefined} />)}><Pencil size={15} /></IconButton>
            <IconButton label="Delete collection" onClick={() => ask({ title: `Delete ${open.name}?`, body: "Only the collection goes away. The files stay exactly where they are.", action: "Delete collection", run: () => api.deleteCollection(open.id) })}><Trash2 size={15} /></IconButton>
          </header>
          <ObjectList
            key={open.id}
            query={{ collectionId: open.id }}
            onRemove={open.kind === "manual" ? (ids) => run(api.removeFromCollection(open.id, ids)) : undefined}
            removeLabel="Remove from collection"
            empty={<p className="hint">{open.kind === "smart" ? "No file matches these rules right now." : "Drag files here from Search or a space."}</p>}
          />
        </div>
      ) : (
        <Empty title="Collections group files by rule or by hand">
          <p>A rule such as “PDFs modified this month” keeps itself up to date.</p>
          <button className="primary" onClick={create}><Plus size={15} /> New collection</button>
        </Empty>
      )}
    </div>
  );
}
