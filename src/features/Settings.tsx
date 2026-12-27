import { DatabaseBackup, Trash2 } from "lucide-react";
import { useEffect, useState } from "react";
import { useData, useStore } from "../app/store";
import { bytes, plural, when } from "../lib/format";
import { api, type Settings as Data, type Weights } from "../lib/ipc";
import { Failed, IconButton, Segmented } from "../ui";

const WEIGHTS: [keyof Weights, string][] = [
  ["duplicate", "Identical contents"], ["import", "Imported by code"], ["repository", "Same repository"], ["link", "Linked in a document"],
  ["project", "Same project"], ["mention", "Mentioned by file name"], ["version", "Named like a version"], ["content", "Shared vocabulary"],
  ["entity", "Same address, link or code"], ["title", "Similar names"], ["folder", "Same folder"], ["temporal", "Modified together"],
];

export function Settings() {
  const { run, ask, env, reloadEnv, refresh } = useStore();
  const { data, error } = useData(api.settings, []);
  const { data: backups } = useData(api.backups, []);
  const { data: tags } = useData(api.tags, []);
  if (error) return <Failed message={error} />;
  if (!data) return null;
  const save = (s: Partial<Data>) => run(api.updateSettings({ ...data, ...s }));
  return (
    <div className="page">
      <header className="page-head"><h1>Settings</h1><span className="grow" /><span className="muted">Matter {env?.version}</span></header>
      <div className="settings">
        <section>
          <h2>Pace of indexing</h2>
          <Segmented label="Pace" value={data.pace} options={[["gentle", "Gentle"], ["balanced", "Balanced"], ["full", "Full speed"]]} onChange={(pace) => save({ pace })} />
          <p className="muted">{{ gentle: "Works about a quarter of the time.", balanced: "Works about two thirds of the time.", full: "Works without pausing." }[data.pace]}</p>
          <label className="inline">Read files up to <Amount value={data.maxContentMb} onSave={(maxContentMb) => save({ maxContentMb })} /> MB</label>
          <h2>Backups</h2>
          <p className="muted">One is made each day, and the last seven are kept.</p>
          <button onClick={() => run(api.createBackup(), "Backup created")}><DatabaseBackup size={14} /> Back up now</button>
          {backups?.map((b) => (
            <div className="line static" key={b.name}><span>{when(b.at)}</span><span className="mono muted">{bytes(b.bytes)}</span>
              <button onClick={() => ask({ title: "Restore this backup?", body: `Tags, spaces and connections go back to ${when(b.at)}. The current database is kept beside it. Your files are not touched.`, action: "Restore", run: () => api.restoreBackup(b.name) })}>Restore</button>
            </div>
          ))}
          <h2>Sample</h2>
          <p className="muted">Invented files in their own database, apart from yours.</p>
          <button onClick={() => run(api.useSample(!env?.sample).then(reloadEnv).then(refresh))}>{env?.sample ? "Leave the sample" : "Open the sample"}</button>
        </section>
        <section>
          <h2>How much each kind of evidence counts</h2>
          <WeightList value={data.weights} onSave={(weights) => save({ weights })} />
        </section>
        <section>
          <h2>Tags</h2>
          {tags?.map((t) => (
            <div className="line static" key={t.id}>
              <Rename name={t.name} onSave={(n) => run(api.renameTag(t.id, n))} />
              <span className="mono muted">{plural(t.objects, "file")}</span>
              <IconButton label={`Delete tag ${t.name}`} onClick={() => ask({ title: `Delete the tag ${t.name}?`, body: `It leaves ${plural(t.objects, "file")}. The files stay as they are.`, action: "Delete tag", run: () => api.deleteTag(t.id) })}><Trash2 size={14} /></IconButton>
            </div>
          ))}
          {tags && !tags.length && <p className="muted">Add tags from the inspector.</p>}
        </section>
      </div>
    </div>
  );
}

function Amount({ value, onSave }: { value: number; onSave: (n: number) => void }) {
  const [v, set] = useState(String(value));
  useEffect(() => set(String(value)), [value]);
  const done = () => (Number(v) >= 1 ? Number(v) !== value && onSave(Math.round(Number(v))) : set(String(value)));
  return <input type="number" min={1} max={16384} value={v} onChange={(e) => set(e.target.value)} onBlur={done} onKeyDown={(e) => e.key === "Enter" && done()} />;
}

function Rename({ name, onSave }: { name: string; onSave: (n: string) => void }) {
  const [v, set] = useState(name);
  useEffect(() => set(name), [name]);
  const done = () => (v.trim() && v !== name ? onSave(v) : set(name));
  return <input className="quiet" aria-label={`Tag ${name}`} value={v} onChange={(e) => set(e.target.value)} onBlur={done} onKeyDown={(e) => e.key === "Enter" && e.currentTarget.blur()} />;
}

/** Saved on release: every change makes Matter weigh all connections again. */
function WeightList({ value, onSave }: { value: Weights; onSave: (w: Weights) => void }) {
  const [w, set] = useState(value);
  useEffect(() => set(value), [JSON.stringify(value)]);
  const done = () => JSON.stringify(w) !== JSON.stringify(value) && onSave(w);
  return (
    <div className="weights">
      {WEIGHTS.map(([k, name]) => (
        <label key={k}><span>{name}</span><input type="range" min={0} max={1} step={0.05} value={w[k]} onChange={(e) => set({ ...w, [k]: Number(e.target.value) })} onPointerUp={done} onKeyUp={done} onBlur={done} /><span className="mono">{Math.round(w[k] * 100)}</span></label>
      ))}
    </div>
  );
}
