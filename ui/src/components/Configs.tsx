import { useEffect, useState } from "react";
import { Button } from "@/components/ui/button";
import { Dialog } from "@/components/ui/dialog";
import { IconButton } from "@/components/ui/icon-button";
import { Select } from "@/components/ui/select";
import type { ModelInfo } from "@/lib/api";
import * as C from "@/lib/configs";
import { cap } from "./DesignPanel";
import { Icons } from "./icons";

/** Sets of sizes for one model, side by side. Written into the script when it is kept. */
export function Configs({ open, onClose, model, script, onChange, say }: { open: boolean; onClose: () => void; model: ModelInfo | null; script: string; onChange: (src: string, label: string) => void; say: (t: string, bad?: boolean) => void }) {
  const params = model?.params ?? [];
  const [t, setT] = useState<C.Sets>({ active: "", sets: [] }), [rows, setRows] = useState<string[]>([]);
  useEffect(() => {
    if (!open) return;
    const r = C.read(script);
    if (!r.ok) { say(r.why, true); return onClose(); }
    // To begin with: the model as it is, and one more to change.
    const now = params.slice(0, 4).map((p) => [p.name, p.value] as [string, C.Cell]);
    const first = r.table ?? { active: "Standard", sets: [{ name: "Standard", values: now }, { name: "Large", values: now }] };
    setT(first);
    setRows([...new Set(first.sets.flatMap((s) => s.values.map(([k]) => k)))]);
  }, [open]); // eslint-disable-line
  const has = !!model?.extra.table, others = params.filter((p) => !rows.includes(p.name));
  const names = t.sets.map((s) => s.name.trim()), why = names.some((n) => !n) ? "Give every set a name." : new Set(names.map((n) => n.toLowerCase())).size < names.length ? "Two sets have the same name." : null;
  const rename = (i: number, name: string) => setT((o) => ({ active: o.active === o.sets[i].name ? name : o.active, sets: o.sets.map((s, k) => (k === i ? { ...s, name } : s)) }));
  const keep = () => {
    const clean: C.Sets = { active: t.active, sets: t.sets.map((s) => ({ ...s, values: s.values.filter(([k]) => rows.includes(k)) })) };
    onChange(C.write(script, clean.sets.length ? clean : null), "Changed the configurations");
    onClose();
  };
  return (
    <Dialog open={open} onOpenChange={(o) => !o && onClose()} title="Configurations" size="lg"
      description="Sets of sizes for one model. A value can be a number, or a sum of other sizes such as width / 2. Empty means as the script has it."
      footer={<>{has && <Button variant="ghost" onClick={() => { onChange(C.write(script, null), "Took the configurations out"); onClose(); }}>Take them out</Button>}<Button variant="secondary" onClick={onClose}>Cancel</Button><Button disabled={!!why || !rows.length} onClick={keep}>Done</Button></>}>
      {params.length ? <div className="config">
        <div className="config-scroll"><table>
          <thead><tr><th scope="col">Size</th>{t.sets.map((s, i) => (
            <th key={i} scope="col"><span><input aria-label={`Name of set ${i + 1}`} value={s.name} spellCheck={false} onChange={(e) => rename(i, e.target.value)} />{t.sets.length > 1 && <IconButton icon={Icons.close} label={`Delete ${s.name}`} size="sm" onClick={() => setT((o) => { const sets = o.sets.filter((_, k) => k !== i); return { active: o.active === s.name ? sets[0].name : o.active, sets }; })} />}</span></th>
          ))}<th><IconButton icon={Icons.plus} label="Add a set" size="sm" onClick={() => setT((o) => { let n = o.sets.length + 1; while (o.sets.some((s) => s.name === `Set ${n}`)) n++; return { ...o, sets: [...o.sets, { name: `Set ${n}`, values: [...(o.sets.at(-1)?.values ?? [])] }] }; })} /></th></tr></thead>
          <tbody>
            <tr className="config-use"><th scope="row">In use</th>{t.sets.map((s, i) => <td key={i}><input type="radio" name="config-use" aria-label={`Use ${s.name}`} checked={t.active === s.name} onChange={() => setT((o) => ({ ...o, active: s.name }))} /></td>)}<td /></tr>
            {rows.map((r) => <tr key={r}><th scope="row">{cap(r)}</th>{t.sets.map((s, i) => <td key={i}><Cell value={C.valueOf(t, s.name, r)} usual={params.find((p) => p.name === r)?.value} label={`${cap(r)} in ${s.name}`} onSet={(v) => setT((o) => C.set(o, s.name, r, v))} /></td>)}
              <td><IconButton icon={Icons.trash} label={`Take ${r} out of the table`} size="sm" onClick={() => setRows((l) => l.filter((x) => x !== r))} /></td></tr>)}
          </tbody>
        </table></div>
        {others.length > 0 && <Select aria-label="Add a size to the table" size="sm" value="" placeholder="Add a size" options={others.map((p) => ({ value: p.name, label: cap(p.name) }))} onChange={(v) => v && setRows((l) => [...l, v])} />}
        {why && <p className="note" data-bad role="status">{why}</p>}
      </div> : <p className="note">This model has no sizes to put in a table yet. Ask the agent to add some, or make a number a slider under History.</p>}
    </Dialog>
  );
}

function Cell({ value, usual, label, onSet }: { value: C.Cell | null; usual?: number; label: string; onSet: (v: C.Cell | null) => void }) {
  const [text, setText] = useState<string | null>(null);
  const done = () => { if (text !== null) onSet(C.typed(text)); setText(null); };
  return <input aria-label={label} spellCheck={false} placeholder={usual === undefined ? "" : String(+usual.toFixed(3))} value={text ?? (value === null ? "" : String(value))} onFocus={(e) => e.target.select()} onChange={(e) => setText(e.target.value)} onBlur={done} onKeyDown={(e) => { if (e.key === "Enter") { e.preventDefault(); done(); } }} />;
}
