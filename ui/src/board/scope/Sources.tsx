import { useState } from "react";
import { Button } from "@/components/ui/button";
import { Dialog } from "@/components/ui/dialog";
import { IconButton } from "@/components/ui/icon-button";
import { SegmentedControl } from "@/components/ui/segmented-control";
import { Select } from "@/components/ui/select";
import { TextField } from "@/components/ui/text-field";
import { Icons } from "@/components/icons";
import type { Design } from "../types";
import { dropSource, FIELDS, isGround, netsOf, putSource, saySource, sourcesOf, type Shape, type Source } from "./circuit";

type Draft = Omit<Source, "part"> & { part: number | null; a: string; b: string };

/** What drives the circuit, and what it drives: sources and loads that are not parts of the board. */
export function Sources({ design, locked, change }: { design: Design; locked: boolean; change: (d: Design, label: string) => void }) {
  const [draft, setDraft] = useState<Draft | null>(null);
  const list = sourcesOf(design), name = (s: Source) => design.parts.find((p) => p.id === s.part)?.name ?? "";
  const nets = design.nets.filter((n) => n.pins.length).map((n) => n.name), ground = nets.find(isGround) ?? nets[0] ?? "";
  const start = () => setDraft({ part: null, index: 0, kind: "V", plus: "1", minus: "2", shape: "steady", v: ["5"], ac: "", a: nets.find((n) => /^(vcc|vdd|vin|v\+|\+|vbat|vbus)/i.test(n)) ?? nets.find((n) => !isGround(n)) ?? "", b: ground });
  const save = () => { const { a, b, ...s } = draft!; change(putSource(design, s, a, b), s.part === null ? "Added a source" : "Changed a source"); setDraft(null); };
  return (
    <>
      {list.map((s) => { const [a, b] = netsOf(design, s); return (
        <div className="scope-row" key={`${s.part}.${s.index}`}>
          <button className="scope-go" disabled={locked} onClick={() => setDraft({ ...s, a, b })}><b>{name(s)}</b><span>{saySource(s)}</span><small>{a || "nothing"} to {b || "nothing"}</small></button>
          <IconButton icon={Icons.trash} label={`Remove ${name(s)}`} size="sm" disabled={locked} onClick={() => change(dropSource(design, s), `Removed ${name(s)}`)} />
        </div>
      ); })}
      {!list.length && <p className="note small">A source is what you would clip on at the bench: a supply, a signal, or a load that draws from it. It is never on the board.</p>}
      <Button size="sm" variant="secondary" icon={Icons.plus} disabled={locked || nets.length < 2} onClick={start}>Add a source</Button>
      {draft && <Edit d={draft} set={setDraft} nets={nets} fixed={draft.part !== null && design.parts.find((p) => p.id === draft.part)?.kind !== "sim_source"} onSave={save} />}
    </>
  );
}

const SHAPES: { value: Shape; label: string }[] = [{ value: "steady", label: "Steady" }, { value: "sine", label: "Sine" }, { value: "pulse", label: "Pulse" }, { value: "points", label: "Points" }];
function Edit({ d, set, nets, fixed, onSave }: { d: Draft; set: (d: Draft | null) => void; nets: string[]; fixed: boolean; onSave: () => void }) {
  const fields = d.shape === "text" ? [["Written as", "", ""] as const] : FIELDS[d.shape], unit = { V: "V", I: "A", R: "Ω" }[d.kind];
  const shape = (s: Shape) => set({ ...d, shape: s, v: s === "text" ? d.v : FIELDS[s].map((f) => f[2]) });
  const wrong = (i: number) => (d.shape === "points" || d.shape === "text" ? !d.v[i]?.trim() : !/^\s*[-+]?(\d+\.?\d*|\.\d+)(e[-+]?\d+)?\s*[a-zµΩ]*\d*[a-z]*\s*$/i.test(d.v[i] ?? fields[i][2])), bad = fields.some((_, i) => wrong(i)) || d.a === d.b;
  const options = nets.map((n) => ({ value: n, label: n }));
  return (
    <Dialog open onOpenChange={(o) => !o && set(null)} size="sm" title={d.part === null ? "Add a source" : "Change the source"} footer={<><Button variant="secondary" onClick={() => set(null)}>Cancel</Button><Button disabled={bad} onClick={onSave}>{d.part === null ? "Add" : "Save"}</Button></>}>
      <form className="form scope-form" onSubmit={(e) => { e.preventDefault(); if (!bad) onSave(); }}>
        <SegmentedControl aria-label="Kind of source" size="sm" fullWidth value={d.kind} onChange={(kind) => set({ ...d, kind, ...(kind === "R" ? { shape: "steady" as const, v: ["1k"] } : d.kind === "R" ? { v: ["5"] } : {}) })} options={[{ value: "V", label: "Volts" }, { value: "I", label: "Amps" }, { value: "R", label: "Load" }]} />
        {!fixed && <div className="scope-two"><Select label={d.kind === "I" ? "Flows out into" : "From"} size="sm" value={d.a} onChange={(a) => set({ ...d, a })} options={options} /><Select label={d.kind === "I" ? "Comes back from" : "To"} size="sm" value={d.b} onChange={(b) => set({ ...d, b })} options={options} /></div>}
        {d.a === d.b && <p className="note small">Choose two different nets.</p>}
        {d.kind !== "R" && d.shape !== "text" && <SegmentedControl aria-label="Shape" size="sm" fullWidth value={d.shape} onChange={shape} options={SHAPES} />}
        <div className="scope-two" data-one={fields.length < 2 || undefined}>
          {fields.map(([label, u, or], i) => <TextField key={`${d.shape}${label}`} size="sm" label={d.kind === "R" ? "Resistance" : label} suffix={u || (d.shape === "points" || d.shape === "text" ? undefined : unit)} value={d.v[i] ?? or} error={wrong(i) ? "Write it like 4.7k or 10u" : undefined} onChange={(e) => { const v = fields.map((f, k) => d.v[k] ?? f[2]); v[i] = e.target.value; set({ ...d, v }); }} />)}
        </div>
        {d.shape === "points" && <p className="note small">A time, then a value, then the next time: 0 0 1m 5 climbs to 5 in a millisecond.</p>}
        <button type="submit" hidden />
      </form>
    </Dialog>
  );
}
