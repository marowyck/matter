import { useState } from "react";
import { useData, useStore } from "../app/store";
import { CONNECTION } from "../lib/format";
import { api, type Item, type MatterObject } from "../lib/ipc";
import { Glyph } from "../micrographics";
import { Panel } from "../ui";
import { shorten } from "../ui/ObjectList";

export function ConnectPanel({ from }: { from: MatterObject }) {
  const { openPanel, run } = useStore();
  const [text, setText] = useState("");
  const [to, setTo] = useState<Item>();
  const [type, setType] = useState("related_to");
  const { data } = useData(() => api.list({ text, includeFolders: true, limit: 30 }), [text], 120);
  const close = () => openPanel(undefined);
  return (
    <Panel title={`Connect ${from.name}`} onClose={close} submit="Connect" disabled={!to} onSubmit={() => to && (run(api.connect(from.id, to.id, type), "Connected"), close())}>
      <label>Type<select value={type} onChange={(e) => setType(e.target.value)}>{Object.entries(CONNECTION).map(([k, v]) => <option key={k} value={k}>{v.label}</option>)}</select></label>
      <label>With<input autoFocus placeholder="Find an object" value={text} onChange={(e) => setText(e.target.value)} /></label>
      <div className="choices" role="listbox" aria-label="Objects">
        {data?.items.filter((o) => o.id !== from.id).map((o) => (
          <button type="button" role="option" aria-selected={o.id === to?.id} key={o.id} onClick={() => setTo(o)}>
            <Glyph of={o} /><span><b>{o.name}</b><small className="mono">{shorten(o.parent, 40)}</small></span>
          </button>
        ))}
      </div>
    </Panel>
  );
}
