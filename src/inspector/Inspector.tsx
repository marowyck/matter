import { Check, ChevronDown, Copy, ExternalLink, FolderOpen, Link2, Orbit, Plus, Trash2, X } from "lucide-react";
import { useEffect, useRef, useState, type ReactNode } from "react";
import { useData, useStore } from "../app/store";
import { ago, bytes, CONNECTION, connectionLabel, count, EXTRACTION, when } from "../lib/format";
import { api, type Detail, type Link, type MatterObject } from "../lib/ipc";
import { Coverage, Glyph, History, LinkMark, MiniGraph, PathMap, Strength, Terms } from "../micrographics";
import { Failed, IconButton } from "../ui";
import { ConnectPanel } from "./ConnectPanel";

export function Inspector() {
  const { selected } = useStore();
  if (selected === undefined) return <p className="hint">Select a file to see what it is and what it is connected to.</p>;
  return <Loaded key={selected} id={selected} />;
}

function Loaded({ id }: { id: number }) {
  const { data, error } = useData(() => api.detail(id), [id]);
  if (error) return <Failed message={error} />;
  return data ? <Body d={data} /> : null;
}

function Body({ d }: { d: Detail }) {
  const { go, view, select, openFile, openPanel, run, link } = useStore();
  const o = d.object;
  const isFile = o.kind === "file";
  const links = d.connections.filter((l) => l.type !== "belongs_to" || l.outgoing);
  return (
    <article className="inspector" aria-label={o.name}>
      <header>
        <Glyph of={o} size={28} />
        <h1>{o.name}</h1>
      </header>
      <PathMap path={o.parent} />

      <div className="actions">
        <button className="primary" onClick={() => openFile(o)}><ExternalLink size={14} /> Open</button>
        <IconButton label="Show in Explorer" onClick={() => run(api.reveal(o.id))}><FolderOpen size={16} /></IconButton>
        <IconButton label="Copy path" onClick={() => run(navigator.clipboard.writeText(o.path), "Path copied")}><Copy size={16} /></IconButton>
        <IconButton label="Connect to another object" onClick={() => openPanel(<ConnectPanel from={o} />)}><Link2 size={16} /></IconButton>
        <IconButton label="Show in the graph" onClick={() => go({ section: "explore", focus: o.id, spaceId: view.section === "spaces" ? view.spaceId : undefined })}><Orbit size={16} /></IconButton>
      </div>

      {o.category === "image" && <ImagePreview o={o} />}

      <dl className="facts">
        {isFile && <Fact name="Size">{bytes(o.size)}</Fact>}
        {!isFile && <Fact name="Holds">{count(d.contents)}</Fact>}
        <Fact name="Modified" title={when(o.modifiedAt)}>{ago(o.modifiedAt)}</Fact>
        <Fact name="Created" title={when(o.createdAt)}>{ago(o.createdAt)}</Fact>
        {isFile && <Fact name="Type" title={o.mime ?? undefined}>{o.ext ? o.ext.toUpperCase() : o.category}</Fact>}
        {d.metadata.map(([k, v]) => <Fact key={k} name={k[0]!.toUpperCase() + k.slice(1)} title={v}>{v}</Fact>)}
      </dl>
      {isFile && (
        <Coverage facts={[["Hash", !!o.hash], ["Text", o.extractionStatus === "extracted"], ["Terms", d.keywords.length > 0], ["Links", d.totalConnections > 0]]} />
      )}
      {isFile && o.extractionStatus !== "extracted" && <p className="note">{EXTRACTION[o.extractionStatus] ?? o.extractionStatus}</p>}

      <Section title="Connections" count={d.totalConnections}>
        {links.length > 1 && <MiniGraph links={links} onPick={(i) => select(i)} />}
        {links.map((l) => <Connection key={l.id} l={l} open={l.id === link} />)}
        {!links.length && <p className="muted">None found yet.</p>}
        {d.totalConnections > d.connections.length && <p className="muted">Showing the strongest {d.connections.length}.</p>}
      </Section>

      <Section title="Tags"><Tags d={d} /></Section>
      <Section title="Spaces"><Spaces d={d} /></Section>

      {d.keywords.length > 0 && (
        <Section title="Main terms"><Terms terms={d.keywords} onPick={(t) => go({ section: "search", query: `content:${t}` })} /></Section>
      )}
      <Section title="History">
        <History events={d.events} created={o.createdAt} />
        <ul className="events">
          {d.events.slice(0, 5).map((e, i) => (
            <li key={i}><span>{EVENT[e.kind] ?? e.kind}</span><time title={when(e.at)}>{ago(e.at)}</time>{e.detail && <small className="mono">from {e.detail}</small>}</li>
          ))}
        </ul>
      </Section>
      {d.preview && (
        <Section title="Text">
          <pre className="preview" tabIndex={0}>{d.preview}{d.truncated && "\n…"}</pre>
        </Section>
      )}
      {o.hash && <Section title="BLAKE3"><code className="hash">{o.hash}</code></Section>}
    </article>
  );
}

export const EVENT: Record<string, string> = { indexed: "Found by Matter", modified: "Modified", moved: "Moved or renamed", restored: "Came back", deleted: "Deleted" };

function Fact({ name, title, children }: { name: string; title?: string; children: ReactNode }) {
  return <div title={title}><dt>{name}</dt><dd>{children}</dd></div>;
}

function Section({ title, count: n, children }: { title: string; count?: number; children: ReactNode }) {
  return (
    <section>
      <h2>{title}{n !== undefined && <span className="mono">{count(n)}</span>}</h2>
      {children}
    </section>
  );
}

function ImagePreview({ o }: { o: MatterObject }) {
  const [url, setUrl] = useState<string>();
  useEffect(() => {
    let made: string | undefined;
    let live = true;
    api.image(o.id).then(
      (b) => {
        if (!live) return;
        made = URL.createObjectURL(new Blob([b], { type: o.mime ?? "image/png" }));
        setUrl(made);
      },
      // Without a preview the rest of the inspector is still complete.
      () => {},
    );
    return () => {
      live = false;
      if (made) URL.revokeObjectURL(made);
    };
  }, [o.id, o.mime, o.hash]);
  return url ? <img className="image" src={url} alt={o.name} onError={() => setUrl(undefined)} /> : null;
}

function Connection({ l, open: initial }: { l: Link; open: boolean }) {
  const { select, run } = useStore();
  const [open, setOpen] = useState(initial);
  const ref = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!initial) return;
    setOpen(true);
    ref.current?.scrollIntoView?.({ block: "center" });
  }, [initial]);
  const settled = l.origin === "user" || l.accepted;
  return (
    <div className="connection" ref={ref} data-open={open}>
      <div className="connection-row">
        <button className="connection-main" onClick={() => select(l.other.id)} title={l.other.path}>
          <Glyph of={l.other} />
          <span><b>{l.other.name}</b><small>{l.evidence[0]?.detail}</small></span>
        </button>
        <button className="connection-more" aria-expanded={open} aria-label={`Why ${l.other.name} is connected`} onClick={() => setOpen(!open)}>
          <Strength value={l.confidence} type={l.type} />
          <ChevronDown size={14} />
        </button>
      </div>
      {open && (
        <div className="evidence">
          <p><LinkMark type={l.type} outgoing={l.outgoing} /> {connectionLabel(l.type, l.outgoing)}{settled ? (l.origin === "user" ? ", added by you" : ", confirmed by you") : ", found by Matter"}</p>
          <ul>{l.evidence.map((e, i) => <li key={i}><span>{e.detail}</span><i title={`Weight ${e.weight.toFixed(2)}`}><u style={{ width: `${e.weight * 100}%` }} /></i></li>)}</ul>
          <div className="evidence-actions">
            {!settled && <button onClick={() => run(api.decide(l.id, "accepted"), "Connection confirmed")}><Check size={13} /> Confirm</button>}
            <button onClick={() => run(api.decide(l.id, "rejected"), "Connection removed")}><Trash2 size={13} /> {settled ? "Remove" : "Reject"}</button>
            <select aria-label="Type of connection" value={l.type} onChange={(e) => run(api.changeType(l.id, e.target.value), "Connection changed")}>
              {Object.entries(CONNECTION).map(([k, v]) => <option key={k} value={k}>{v.label}</option>)}
            </select>
          </div>
        </div>
      )}
    </div>
  );
}

function Tags({ d }: { d: Detail }) {
  const { run, go } = useStore();
  const [text, setText] = useState("");
  const { data: known } = useData(api.tags, []);
  return (
    <form
      className="chips"
      onSubmit={(e) => {
        e.preventDefault();
        if (text.trim()) run(api.addTag(d.object.id, text));
        setText("");
      }}
    >
      {d.tags.map((t) => (
        <span className="chip" key={t.id}>
          <button type="button" onClick={() => go({ section: "search", query: `tag:"${t.name}"` })}>{t.name}</button>
          <button type="button" aria-label={`Remove tag ${t.name}`} onClick={() => run(api.removeTag(d.object.id, t.id))}><X size={12} /></button>
        </span>
      ))}
      <input aria-label="Add a tag" placeholder="Add a tag" list="known-tags" value={text} onChange={(e) => setText(e.target.value)} />
      <datalist id="known-tags">{known?.filter((k) => !d.tags.some((t) => t.id === k.id)).map((t) => <option key={t.id} value={t.name} />)}</datalist>
    </form>
  );
}

function Spaces({ d }: { d: Detail }) {
  const { run, go } = useStore();
  const { data: all } = useData(api.spaces, []);
  const rest = all?.filter((s) => !d.spaces.some((x) => x.id === s.id)) ?? [];
  return (
    <div className="chips">
      {d.spaces.map((s) => (
        <span className="chip" key={s.id} style={{ borderColor: s.color ?? undefined }}>
          <button onClick={() => go({ section: "spaces", spaceId: s.id })}>{s.name}</button>
          <button aria-label={`Remove from ${s.name}`} onClick={() => run(api.removeFromSpace(s.id, [d.object.id]))}><X size={12} /></button>
        </span>
      ))}
      {rest.length > 0 && (
        <select aria-label="Add to a space" value="" onChange={(e) => run(api.addToSpace(Number(e.target.value), [d.object.id]))}>
          <option value="" disabled>Add to a space</option>
          {rest.map((s) => <option key={s.id} value={s.id}>{s.name}</option>)}
        </select>
      )}
      {all?.length === 0 && <button onClick={() => go({ section: "spaces" })}><Plus size={13} /> Create a space</button>}
    </div>
  );
}

