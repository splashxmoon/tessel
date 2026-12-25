import { useEffect, useState } from "react";
import { Button } from "@/components/ui/button";
import { Dialog } from "@/components/ui/dialog";
import { call, pickSave, type ModelInfo } from "@/lib/api";
import * as A from "@/lib/assemble";
import { cap } from "./DesignPanel";

/** Everything the model is made of, counted, to order from and to build by. */
export function Bill({ open, onClose, model, script, rev, name, locked, onChange, onPick, say }: { open: boolean; onClose: () => void; model: ModelInfo | null; script: string; rev: number; name: string; locked: boolean; onChange: (src: string, label: string) => void; onPick: (l: number[]) => void; say: (t: string, bad?: boolean, path?: string) => void }) {
  const [rows, setRows] = useState<A.Row[] | null>(null), [why, setWhy] = useState("");
  useEffect(() => {
    if (!open) return;
    let on = true;
    call<A.Row[]>("assembly", { do: "bill" }).then((r) => { if (on) { setRows(r); setWhy(""); } }).catch((e: Error) => on && setWhy(e.message));
    return () => { on = false; };
  }, [open, rev]);
  const names = model?.parts.map((p) => p.name) ?? [], w = A.weight(rows ?? []), own = (r: A.Row) => [...new Set(r.parts.map((i) => names[i]))];
  const note = (r: A.Row, text: string) => onChange(own(r).reduce((s, n, i) => (i === 0 ? A.remark(s, n, text) : A.remark(s, n, "")), script), text.trim() ? `Noted on ${r.name}` : `Took the note off ${r.name}`);
  const buy = (r: A.Row, code: string) => onChange(own(r).reduce((s, n) => A.bought(s, n, code), script), code.trim() ? `${cap(r.name)} is bought` : `${cap(r.name)} is made`);
  const stocked = (r: A.Row) => model?.extra.kept?.stock.some(([i]) => i === r.parts[0]) ?? false;
  const save = async () => {
    try { const to = await pickSave(`${name} parts.csv`); if (!to) return; await call("save", { path: to, kind: "text", text: `\ufeff${A.csv(rows!)}` }); say(`Saved ${to.split("/").pop()}`, false, to); } catch (e) { say((e as Error).message, true); }
  };
  return (
    <Dialog open={open} onOpenChange={(o) => !o && onClose()} title="Bill of materials" width={860}
      description="Kept up to date with the model. Type what to order beside a part you buy, and a note where one is needed."
      footer={<><span className="note bill-sum">{rows ? `${rows.reduce((n, r) => n + r.count, 0)} parts, ${rows.length} different${w.grams > 0 ? `. ${w.whole ? "" : "Known weight "}${A.mass(w.grams)}${w.whole ? "" : ", without the rows marked unknown"}` : ""}` : ""}</span><Button variant="secondary" onClick={onClose}>Close</Button><Button disabled={!rows?.length} onClick={() => void save()}>Save as CSV</Button></>}>
      {why ? <p className="note bad">{why}</p> : !rows ? <p className="note">Counting</p> : <div className="bill"><table>
        <thead><tr><th scope="col">Item</th><th scope="col">Count</th><th scope="col">Part</th><th scope="col">Order as</th><th scope="col">Material</th><th scope="col">Weight</th><th scope="col">Note</th></tr></thead>
        <tbody>{rows.map((r, i) => (
          <tr key={`${r.kind}${r.name}${r.code}${r.parts[0]}`}>
            <td>{i + 1}</td><td>{r.count}</td>
            <th scope="row"><button className="link quiet" title="Show it in the view" onClick={() => { onPick(r.parts); onClose(); }}>{cap(r.name)}</button>{r.rough && <small title={r.rough}>approximate</small>}{r.kind === "stand-in" && <small>not printed</small>}</th>
            <td>{stocked(r) ? r.code : <Text label={`What to order for ${r.name}`} value={r.code} hint="Made here" off={locked} onSet={(v) => buy(r, v)} />}</td>
            <td>{r.material ? cap(r.material) : <span className="note">Not set</span>}</td>
            <td>{r.grams === null ? <span className="note" title={r.material ? "Its shape does not tell its weight" : "No material is set for it"}>Unknown</span> : <span title={r.count > 1 ? `${A.mass(r.grams)} each` : undefined}>{A.mass(r.grams * r.count)}</span>}</td>
            <td><Text label={`Note on ${r.name}`} value={r.note} hint="" off={locked} onSet={(v) => note(r, v)} /></td>
          </tr>))}</tbody>
      </table></div>}
    </Dialog>
  );
}
function Text({ value, label, hint, off, onSet }: { value: string; label: string; hint: string; off: boolean; onSet: (v: string) => void }) {
  const [text, setText] = useState<string | null>(null), done = () => { if (text !== null && text.trim() !== value) onSet(text); setText(null); };
  return <input aria-label={label} placeholder={hint} disabled={off} value={text ?? value} onChange={(e) => setText(e.target.value)} onBlur={done} onKeyDown={(e) => { if (e.key === "Enter") e.currentTarget.blur(); if (e.key === "Escape" && text !== null) { e.preventDefault(); e.stopPropagation(); setText(null); } }} />;
}
