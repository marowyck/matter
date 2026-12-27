import { useEffect, useRef, useState } from "react";
import { useData, useStore } from "../app/store";
import { count } from "../lib/format";
import { api } from "../lib/ipc";
import { Glyph, Mix } from "../micrographics";
import { ObjectList } from "../ui/ObjectList";

const HELP: [string, string][] = [
  ["type:pdf", "File type"],
  ["modified:last-30-days", "Date"],
  ["content:", "Only inside files"],
  ["name:", "Only in names"],
  ["size:>5mb", "Size"],
  ["category:code", "Category"],
  ["tag:", "Tag"],
  ["space:", "Space"],
  ["related:", "Connected to a file"],
  ["-draft", "Leave out a word"],
];

export function Search() {
  const { view, go } = useStore();
  const [text, setText] = useState(view.query ?? "");
  const input = useRef<HTMLInputElement>(null);
  useEffect(() => setText(view.query ?? ""), [view.query]);
  useEffect(() => void input.current?.focus(), []);
  const word = text.trim().toLowerCase();
  const { data: spaces } = useData(api.spaces, []);
  const { data: collections } = useData(() => api.collections(), []);
  const { data: tags } = useData(api.tags, []);
  const { data: facets } = useData(api.overview, []);
  const hit = <T extends { name: string }>(v?: T[]) => (word.length > 1 ? v?.filter((x) => x.name.toLowerCase().includes(word)) ?? [] : []);
  const add = (t: string) => {
    setText((x) => `${x.trim()} ${t}`.trimStart());
    input.current?.focus();
  };
  return (
    <div className="page">
      <header className="page-head search-head">
        <input ref={input} className="big" aria-label="Search" placeholder="Search names, contents and tags" value={text} onChange={(e) => setText(e.target.value)} spellCheck={false} />
      </header>
      <div className="syntax">{HELP.map(([t, what]) => <button key={t} title={what} onClick={() => add(t)}><code>{t}</code></button>)}</div>
      {!word && facets && (
        <div className="facets">
          <Mix parts={facets.categories.map((c) => [c.key, c.files])} />
          {facets.categories.map((c) => <button key={c.key} onClick={() => add(`category:${c.key}`)}><Glyph of={{ category: c.key }} size={16} />{c.key} <span className="mono">{count(c.files)}</span></button>)}
        </div>
      )}
      {(hit(spaces).length > 0 || hit(collections).length > 0 || hit(tags).length > 0) && (
        <div className="groups">
          {hit(spaces).map((s) => <button key={`s${s.id}`} style={{ borderColor: s.color }} onClick={() => go({ section: "spaces", spaceId: s.id })}><small>Space</small> {s.name}</button>)}
          {hit(collections).map((k) => <button key={`k${k.id}`} onClick={() => go({ section: "collections", collectionId: k.id })}><small>Collection</small> {k.name}</button>)}
          {hit(tags).map((t) => <button key={`t${t.id}`} onClick={() => setText(`tag:"${t.name}"`)}><small>Tag</small> {t.name}</button>)}
        </div>
      )}
      <ObjectList query={{ text, snippets: true }} empty={<p className="hint">Nothing matches. Try fewer words, or remove a filter.</p>} />
    </div>
  );
}
