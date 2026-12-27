import { FolderPlus, Pause, Play, RefreshCw, RotateCcw, X } from "lucide-react";
import { useState } from "react";
import { useData, useStore } from "../app/store";
import { ago, bytes, count, EXTRACTION, plural, when } from "../lib/format";
import { api } from "../lib/ipc";
import { Pulse } from "../micrographics";
import { Empty, Failed, IconButton } from "../ui";
import { shorten } from "../ui/ObjectList";

export const STATE = { idle: "Up to date", scanning: "Looking through folders", processing: "Reading files", connecting: "Finding connections", paused: "Paused" };

export function Indexing() {
  const { run, ask, status, env, select } = useStore();
  const { data: roots, error } = useData(api.roots, []);
  const { data: stats } = useData(api.extraction, []);
  const { data: failures } = useData(api.failures, []);
  if (error) return <Failed message={error} />;
  const paused = status?.state === "paused";
  const left = (status?.queued ?? 0) + (status?.unconnected ?? 0);
  const total = stats?.reduce((s, x) => s + x.files, 0) ?? 0;
  const max = Math.max(1, ...(stats?.map((s) => s.files) ?? []));
  return (
    <div className="page">
      <header className="page-head">
        <h1>Indexing</h1>
        <span className="grow" />
        <button onClick={() => run(api.setPaused(!paused))}>{paused ? <><Play size={14} /> Resume</> : <><Pause size={14} /> Pause</>}</button>
        <button disabled={!roots?.length} onClick={() => run(api.rescan(), "Looking through every folder again")}><RefreshCw size={14} /> Rescan all</button>
        <button className="primary" disabled={env?.sample} title={env?.sample ? "Leave the sample to add your own folders" : undefined} onClick={() => run(api.addRoot())}><FolderPlus size={14} /> Add folder</button>
      </header>
      {roots && !roots.length ? (
        <Empty title="No folders yet"><p>Matter only reads the folders you add here.</p></Empty>
      ) : (
        <div className="indexing">
          <section className="now">
            <h2><Pulse state={status?.state ?? "idle"} /> {status && STATE[status.state]}</h2>
            {status?.state === "scanning" && <p>{plural(status.scanned, "file")} seen in this scan</p>}
            {left > 0 && status?.state !== "scanning" && (
              <>
                <progress value={Math.max(0, total - Math.min(total, left))} max={total || 1} />
                <p>{count(status!.queued)} to read, {count(status!.unconnected)} to connect</p>
              </>
            )}
            {status?.current && <p className="mono muted" title={status.current}>{shorten(status.current, 90)}</p>}
          </section>
          <section>
            <h2>Folders</h2>
            {roots?.map((r) => (
              <div className="root" key={r.id} data-off={!r.available}>
                <span className="mono" title={r.path}>{r.path}</span>
                <span>{r.available ? plural(r.files, "file") : "Not available"}</span>
                <span className="muted">{bytes(r.bytes)}</span>
                <span className="muted" title={when(r.lastScanAt)}>{r.lastScanAt ? `scanned ${ago(r.lastScanAt)}` : "first scan"}</span>
                <IconButton label={`Rescan ${r.path}`} disabled={!r.available} onClick={() => run(api.rescan(r.id))}><RefreshCw size={14} /></IconButton>
                <IconButton label={`Remove ${r.path}`} onClick={() => ask({ title: "Stop indexing this folder?", body: `Matter forgets what it knows about ${r.path}, including tags and connections. Your files stay where they are.`, action: "Remove folder", run: () => api.removeRoot(r.id) })}><X size={15} /></IconButton>
              </div>
            ))}
          </section>
          <section>
            <h2>What could be read</h2>
            {stats?.map((s) => (
              <div className="line static" key={s.key}><span className="stat-name">{EXTRACTION[s.key] ?? s.key}</span><i className="meter"><u style={{ width: `${Math.max(0.5, (s.files / max) * 100)}%` }} /></i><span className="mono">{count(s.files)}</span><span className="mono muted">{bytes(s.bytes)}</span></div>
            ))}
          </section>
          <Exclusions />
          <section className="wide">
            <h2>Problems <span className="mono">{failures?.length ?? 0}</span>{!!failures?.length && <button onClick={() => run(api.retryFailures(), "Trying again")}><RotateCcw size={13} /> Retry all</button>}</h2>
            {failures?.map((f) => (
              <button className="failure" key={f.path + f.stage} disabled={f.objectId === null} onClick={() => f.objectId !== null && select(f.objectId)}>
                <span className="mono" title={f.path}>{shorten(f.path, 80)}</span><span>{f.message}</span><time className="muted">{ago(f.occurredAt)}</time>
              </button>
            ))}
            {failures && !failures.length && <p className="muted">Every file could be processed.</p>}
          </section>
        </div>
      )}
    </div>
  );
}

function Exclusions() {
  const { run } = useStore();
  const { data } = useData(api.settings, []);
  if (!data) return null;
  return (
    <section>
      <h2>Never read</h2>
      <List label="folder" hint="Folder name or full path" items={data.excludedDirs} onChange={(excludedDirs) => run(api.updateSettings({ ...data, excludedDirs }))} />
      <List label="file type" hint="Extension, such as iso" items={data.excludedExts} onChange={(excludedExts) => run(api.updateSettings({ ...data, excludedExts }))} />
    </section>
  );
}

function List({ label, hint, items, onChange }: { label: string; hint: string; items: string[]; onChange: (v: string[]) => void }) {
  const [text, setText] = useState("");
  return (
    <form className="chips" onSubmit={(e) => (e.preventDefault(), text.trim() && onChange([...items, text]), setText(""))}>
      {items.map((x) => <span className="chip" key={x}><span className="mono">{x}</span><button type="button" aria-label={`Read ${x} again`} onClick={() => onChange(items.filter((y) => y !== x))}><X size={12} /></button></span>)}
      <input aria-label={`Exclude a ${label}`} placeholder={hint} value={text} onChange={(e) => setText(e.target.value)} />
    </form>
  );
}
