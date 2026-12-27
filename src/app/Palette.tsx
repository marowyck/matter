import { Search } from "lucide-react";
import { useEffect, useMemo, useState, type ReactNode } from "react";
import { api } from "../lib/ipc";
import { count } from "../lib/format";
import { Glyph } from "../micrographics";
import { Highlight, Modal, Snippet } from "../ui";
import { shorten } from "../ui/ObjectList";
import { SECTIONS } from "./sections";
import { useData, useStore } from "./store";

interface Entry {
  key: string;
  group: string;
  run: () => void;
  body: ReactNode;
}

/** Search everything and go anywhere. Opened with Ctrl+K. */
export function Palette({ onClose }: { onClose: () => void }) {
  const { go, select, openFile, run, env, status } = useStore();
  const [text, setText] = useState("");
  const [at, setAt] = useState(0);
  const { data, error } = useData(() => api.list({ text, snippets: true, limit: 12 }), [text], 90);
  const { data: spaces } = useData(api.spaces, []);
  const { data: collections } = useData(() => api.collections(), []);
  const { data: tags } = useData(api.tags, []);
  const word = text.trim().toLowerCase();
  const has = (n: string) => word.length > 0 && n.toLowerCase().includes(word);

  const entries = useMemo<Entry[]>(() => {
    const out: Entry[] = [];
    const add = (group: string, key: string, body: ReactNode, f: () => void) => out.push({ group, key, body, run: f });
    for (const s of spaces ?? []) if (has(s.name)) add("Spaces", `s${s.id}`, <b>{s.name}</b>, () => go({ section: "spaces", spaceId: s.id }));
    for (const k of collections ?? []) if (has(k.name)) add("Collections", `k${k.id}`, <b>{k.name}</b>, () => go({ section: "collections", collectionId: k.id }));
    for (const t of tags ?? []) if (has(t.name)) add("Tags", `t${t.id}`, <><b>{t.name}</b><small>{count(t.objects)}</small></>, () => go({ section: "search", query: `tag:"${t.name}"` }));
    const words = data?.words ?? [];
    const named = (n: string) => words.length === 0 || words.some((w) => n.toLowerCase().includes(w.toLowerCase()));
    for (const inName of [true, false])
      for (const o of data?.items ?? []) {
        if (named(o.name) !== inName) continue;
        add(
          word ? (inName ? "Files" : "Inside files") : "Recently modified",
          `o${o.id}`,
          <>
            <Glyph of={o} />
            <span className="palette-text"><b><Highlight text={o.name} words={words} /></b>{o.snippet && !inName ? <Snippet text={o.snippet} /> : <small className="mono">{shorten(o.parent, 70)}</small>}</span>
            {o.connections > 0 && <span className="palette-links" title="Connections"><i style={{ width: Math.min(40, 4 + o.connections * 3) }} />{o.connections}</span>}
          </>,
          () => select(o.id),
        );
      }
    if (word && data && data.total > data.items.length) add("Files", "all", <b>See all {count(data.total)}</b>, () => go({ section: "search", query: text }));
    for (const s of SECTIONS) if (!word || has(s.name)) add("Go to", s.id, <><s.icon size={16} /><b>{s.name}</b></>, () => go({ section: s.id }));
    const paused = status?.state === "paused";
    for (const [name, f] of [
      ...(env?.sample ? [] : [["Add folder", () => run(api.addRoot())] as const]),
      [paused ? "Resume indexing" : "Pause indexing", () => run(api.setPaused(!paused))] as const,
      ["Back up now", () => run(api.createBackup(), "Backup created")] as const,
    ])
      if (has(name)) add("Actions", name, <b>{name}</b>, f);
    return out;
  }, [data, spaces, collections, tags, word, env, status?.state]);

  useEffect(() => setAt(0), [text]);
  useEffect(() => {
    // Newer engines return a promise here, which must not become the effect's cleanup.
    void document.querySelector(".palette [aria-selected=true]")?.scrollIntoView?.({ block: "nearest" });
  }, [at]);
  const choose = (e?: Entry) => {
    if (!e) return;
    onClose();
    e.run();
  };
  return (
    <Modal label="Search everything" className="palette" onClose={onClose}>
      <div className="palette-input">
        <Search size={17} aria-hidden />
        <input
          autoFocus
          role="combobox"
          aria-expanded
          aria-controls="palette-list"
          aria-activedescendant={entries[at] && `p-${entries[at].key}`}
          aria-label="Search everything"
          placeholder="Search files, contents, tags, spaces"
          spellCheck={false}
          value={text}
          onChange={(e) => setText(e.target.value)}
          onKeyDown={(e) => {
            const d = e.key === "ArrowDown" ? 1 : e.key === "ArrowUp" ? -1 : 0;
            if (d) setAt((at + d + entries.length) % Math.max(1, entries.length));
            else if (e.key === "Enter") {
              const o = data?.items.find((i) => `o${i.id}` === entries[at]?.key);
              choose(entries[at]);
              if (e.ctrlKey && o) openFile(o);
            } else return;
            e.preventDefault();
          }}
        />
      </div>
      <div id="palette-list" role="listbox" aria-label="Results">
        {error && <p className="failed">{error}</p>}
        {entries.map((e, i) => (
          <div key={e.key}>
            {entries[i - 1]?.group !== e.group && <h3>{e.group}</h3>}
            <button id={`p-${e.key}`} role="option" tabIndex={-1} aria-selected={i === at} onMouseMove={() => at !== i && setAt(i)} onClick={() => choose(e)}>{e.body}</button>
          </div>
        ))}
        {data && !entries.length && !error && <p className="hint">Nothing matches “{text}”.</p>}
      </div>
      <footer><kbd>↑↓</kbd> move <kbd>Enter</kbd> show <kbd>Ctrl Enter</kbd> open file <kbd>Esc</kbd> close</footer>
    </Modal>
  );
}
