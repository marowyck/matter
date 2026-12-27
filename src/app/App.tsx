import { useCallback, useEffect, useRef, useState, type ReactNode } from "react";
import { bytes, count, when } from "../lib/format";
import { api, type MatterObject, type Root, type Status } from "../lib/ipc";

const PAGE = 100;

interface Question {
  title: string;
  body: string;
  action: string;
  run: () => Promise<unknown>;
}

export function App() {
  const [text, setText] = useState("");
  const [items, setItems] = useState<MatterObject[]>([]);
  const [total, setTotal] = useState(0);
  const [limit, setLimit] = useState(PAGE);
  const [roots, setRoots] = useState<Root[]>();
  const [status, setStatus] = useState<Status>();
  const [selected, setSelected] = useState<MatterObject>();
  const [error, setError] = useState<string>();
  const [question, setQuestion] = useState<Question>();
  const [version, setVersion] = useState(0);

  const run = useCallback((p: Promise<unknown>) => {
    setError(undefined);
    p.catch((e: unknown) => setError(String(e)));
  }, []);

  useEffect(() => {
    const subs = [api.onStatus(setStatus), api.onChanged(() => setVersion((v) => v + 1))];
    run(api.status().then(setStatus));
    return () => subs.forEach((s) => void s.then((off) => off()));
  }, [run]);

  useEffect(() => run(api.roots().then(setRoots)), [version, run]);

  // Debounced; a slow reply to an older query never replaces a newer one.
  useEffect(() => {
    let live = true;
    const t = setTimeout(() => {
      run(
        api.list({ text, limit }).then((p) => {
          if (!live) return;
          setItems(p.items);
          setTotal(p.total);
        }),
      );
    }, 120);
    return () => {
      live = false;
      clearTimeout(t);
    };
  }, [text, limit, version, run]);

  const selectedId = selected?.id;
  useEffect(() => {
    if (selectedId === undefined) return;
    let live = true;
    api.get(selectedId).then(
      (o) => live && setSelected(o),
      () => live && setSelected(undefined),
    );
    return () => {
      live = false;
    };
  }, [selectedId, version]);

  const open = (o: MatterObject) =>
    run(
      api.open(o.id).then((r) => {
        if (r === "needsConfirmation")
          setQuestion({
            title: `Run ${o.name}?`,
            body: "Windows runs this type of file as a program. Continue only if you trust it.",
            action: "Run file",
            run: () => api.open(o.id, true),
          });
      }),
    );

  return (
    <div className="shell">
      <header className="bar">
        <strong>Matter</strong>
        <input aria-label="Search files" placeholder="Search by name" value={text} onChange={(e) => { setText(e.target.value); setLimit(PAGE); }} />
        <button onClick={() => run(api.addRoot())}>Add folder</button>
        <button onClick={() => run(api.setPaused(status?.state !== "paused").then(api.status).then(setStatus))}>
          {status?.state === "paused" ? "Resume" : "Pause"}
        </button>
      </header>
      <aside className="pane" aria-label="Folders">
        <h2>Folders</h2>
        {roots?.map((r) => (
          <div className="root" key={r.id}>
            <span className="mono">{r.path}</span>
            <br />
            {r.available ? `${count(r.files)} files, ${bytes(r.bytes)}` : "Not available"}
            <div>
              <button onClick={() => run(api.rescan(r.id))}>Rescan</button>
              <button
                onClick={() =>
                  setQuestion({
                    title: "Stop indexing this folder?",
                    body: `Matter forgets what it knows about ${r.path}, including tags and connections. Your files stay where they are.`,
                    action: "Remove folder",
                    run: () => api.removeRoot(r.id),
                  })
                }
              >
                Remove
              </button>
            </div>
          </div>
        ))}
      </aside>
      <main className="rows" role="listbox" aria-label="Files">
        {items.map((o) => (
          <button className="row" role="option" key={o.id} aria-selected={o.id === selected?.id} onClick={() => setSelected(o)} onDoubleClick={() => open(o)}>
            <span>{o.name}</span>
            <span>{o.category}</span>
            <span className="mono">{bytes(o.size)}</span>
            <span className="mono">{when(o.modifiedAt)}</span>
          </button>
        ))}
        {items.length < total && limit < 500 && <button onClick={() => setLimit(limit + PAGE)}>Show more</button>}
        {roots?.length === 0 && <p className="empty">Add a folder to begin. Matter reads it and never changes your files.</p>}
        {!!roots?.length && items.length === 0 && <p className="empty">{text ? `Nothing named "${text}".` : "No files here yet."}</p>}
      </main>
      <aside className="pane" aria-label="Inspector">
        {selected && (
          <>
            <h2>{selected.name}</h2>
            <dl>
              <dt>Type</dt><dd>{selected.mime ?? "Unknown"}</dd>
              <dt>Location</dt><dd className="mono">{selected.path}</dd>
              <dt>Size</dt><dd>{bytes(selected.size)}</dd>
              <dt>Created</dt><dd>{when(selected.createdAt)}</dd>
              <dt>Modified</dt><dd>{when(selected.modifiedAt)}</dd>
              <dt>Indexed</dt><dd>{when(selected.indexedAt)}</dd>
              <dt>BLAKE3</dt><dd className="mono">{selected.hash ?? "Not computed"}</dd>
            </dl>
            <button onClick={() => open(selected)}>Open</button>{" "}
            <button onClick={() => run(api.reveal(selected.id))}>Show in Explorer</button>
          </>
        )}
      </aside>
      <footer className="foot" role="status">
        <span>{status?.state}</span>
        <span>{count(total)} files</span>
        {!!status?.queued && <span>{count(status.queued)} waiting</span>}
        {!!status?.failed && <span className="error">{count(status.failed)} failed</span>}
        {status?.current && <span className="mono">{status.current}</span>}
        {error && <span className="error" role="alert">{error}</span>}
      </footer>
      {question && (
        <Confirm
          title={question.title}
          action={question.action}
          onClose={(yes) => {
            if (yes) run(question.run());
            setQuestion(undefined);
          }}
        >
          {question.body}
        </Confirm>
      )}
    </div>
  );
}

function Confirm({ title, action, onClose, children }: { title: string; action: string; onClose: (yes: boolean) => void; children: ReactNode }) {
  const ref = useRef<HTMLDialogElement>(null);
  useEffect(() => ref.current?.showModal(), []);
  return (
    <dialog ref={ref} aria-label={title} onCancel={() => onClose(false)}>
      <strong>{title}</strong>
      <p>{children}</p>
      <menu>
        <button onClick={() => onClose(false)}>Cancel</button>
        <button onClick={() => onClose(true)}>{action}</button>
      </menu>
    </dialog>
  );
}
