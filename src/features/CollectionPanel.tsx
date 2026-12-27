import { Plus, X } from "lucide-react";
import { useState } from "react";
import { useData, useStore } from "../app/store";
import { count } from "../lib/format";
import { api, type Collection, type Rule } from "../lib/ipc";
import { IconButton, Panel, Segmented } from "../ui";

interface Field {
  name: string;
  operators: [string, string][];
  options?: [string, string][];
  hint?: string;
}

const IS: [string, string][] = [["is", "is"], ["not", "is not"]];
const HAS: [string, string][] = [["contains", "contains"], ["not", "does not contain"]];
const DATE: [string, string][] = [["is", "in"], ["gt", "after"], ["lt", "before"]];

export const FIELDS: Record<string, Field> = {
  type: { name: "File type", operators: IS, hint: "pdf, docx" },
  category: { name: "Category", operators: IS, options: ["document", "spreadsheet", "presentation", "code", "data", "image", "audio", "video", "archive", "other"].map((c) => [c, c]) },
  name: { name: "Name", operators: HAS, hint: "report" },
  content: { name: "Contents", operators: HAS, hint: "PostgreSQL" },
  modified: { name: "Modified", operators: DATE, hint: "last-7-days, this-month, 2026-12" },
  created: { name: "Created", operators: DATE, hint: "last-7-days, 2026" },
  size: { name: "Size", operators: [["gt", "larger than"], ["lt", "smaller than"]], hint: "5mb" },
  tag: { name: "Tag", operators: IS, hint: "draft" },
  path: { name: "Location", operators: HAS, hint: "Documents" },
  container: { name: "Project or repository", operators: IS, hint: "name, or * for any" },
};

export function describe(r: Rule): string {
  const f = FIELDS[r.field];
  return `${f?.name ?? r.field} ${f?.operators.find((o) => o[0] === r.operator)?.[1] ?? r.operator} ${r.value}`;
}

export function CollectionPanel({ collection, spaceId }: { collection?: Collection; spaceId?: number }) {
  const { openPanel, run, go } = useStore();
  const [name, setName] = useState(collection?.name ?? "");
  const [kind, setKind] = useState<"smart" | "manual">(collection?.kind ?? "smart");
  const [all, setAll] = useState(collection?.matchAll ?? true);
  const [rules, setRules] = useState<Rule[]>(collection?.rules.length ? collection.rules : [{ field: "type", operator: "is", value: "" }]);
  const ready = rules.filter((r) => r.value.trim());
  const { data, error } = useData(() => (kind === "smart" && ready.length ? api.list({ rules: ready, anyRule: !all, spaceId, limit: 1 }) : Promise.resolve(undefined)), [ready, all, kind], 200);
  const close = () => openPanel(undefined);
  const put = (i: number, r: Partial<Rule>) => setRules(rules.map((x, j) => (j === i ? { ...x, ...r } : x)));
  const save = () =>
    run(
      api.saveCollection(collection?.id ?? null, { name, kind, matchAll: all, rules: kind === "smart" ? ready : [], spaceId: spaceId ?? null }).then((id) => {
        close();
        go(spaceId ? { section: "spaces", spaceId, collectionId: id } : { section: "collections", collectionId: id });
      }),
    );
  return (
    <Panel title={collection ? "Edit collection" : "New collection"} onClose={close} onSubmit={save} submit={collection ? "Save" : "Create"} disabled={!name.trim() || (kind === "smart" && (!ready.length || !!error))}>
      <label>Name<input autoFocus value={name} maxLength={80} onChange={(e) => setName(e.target.value)} /></label>
      {!collection && <Segmented label="Kind" value={kind} options={[["smart", "Filled by rules"], ["manual", "Filled by hand"]]} onChange={setKind} />}
      {kind === "smart" && (
        <fieldset>
          <legend>Files matching <select aria-label="How rules combine" value={all ? "all" : "any"} onChange={(e) => setAll(e.target.value === "all")}><option value="all">every rule</option><option value="any">any rule</option></select></legend>
          {rules.map((r, i) => {
            const f = FIELDS[r.field]!;
            return (
              <div className="rule" key={i}>
                <select aria-label="Field" value={r.field} onChange={(e) => put(i, { field: e.target.value, operator: FIELDS[e.target.value]!.operators[0]![0], value: FIELDS[e.target.value]!.options?.[0]![0] ?? "" })}>
                  {Object.entries(FIELDS).map(([k, v]) => <option key={k} value={k}>{v.name}</option>)}
                </select>
                <select aria-label="Condition" value={r.operator} onChange={(e) => put(i, { operator: e.target.value })}>{f.operators.map(([k, v]) => <option key={k} value={k}>{v}</option>)}</select>
                <IconButton label="Remove rule" disabled={rules.length === 1} onClick={() => setRules(rules.filter((_, j) => j !== i))}><X size={14} /></IconButton>
                {f.options ? (
                  <select aria-label="Value" value={r.value} onChange={(e) => put(i, { value: e.target.value })}>{f.options.map(([k, v]) => <option key={k} value={k}>{v}</option>)}</select>
                ) : (
                  <input aria-label="Value" placeholder={f.hint} value={r.value} onChange={(e) => put(i, { value: e.target.value })} />
                )}
              </div>
            );
          })}
          <button type="button" onClick={() => setRules([...rules, { field: "modified", operator: "is", value: "" }])}><Plus size={13} /> Rule</button>
        </fieldset>
      )}
      {kind === "smart" && (error ? <p className="failed">{error}</p> : data && <p className="result">{count(data.total)} {data.total === 1 ? "file matches" : "files match"} now</p>)}
    </Panel>
  );
}
