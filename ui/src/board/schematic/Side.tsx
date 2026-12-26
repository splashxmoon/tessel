/** The panel beside the diagram: what is chosen, and what the checks found. */
import { useState } from "react";
import { IconButton } from "@/components/ui/icon-button";
import { Select } from "@/components/ui/select";
import { Switch } from "@/components/ui/switch";
import { Tooltip } from "@/components/ui/tooltip";
import type { Design, Finding, Part } from "../types";
import { ART } from "./art";
import { badName, type Chosen, count, setPart } from "./edit.ts";
import type { Scene } from "./paint.ts";
import { type Book, drawn } from "./symbols.ts";
import { patchSheet } from "./wiring.ts";

type Props = {
  design: Design; book: Book; sheet: number; scene: Scene; chosen: Chosen; nets: string[]; found: Finding[] | null; locked: boolean;
  acts: { turn: () => void; mirror: () => void; copy: () => void; erase: () => void };
  set: (label: string, d: Design) => void; say: (t: string, bad?: boolean) => void; rename: (from: string, to: string) => void; relabel: (i: number, text: string) => void; choose: (parts: number[], nets: string[]) => void; go: (sheet: number) => void; toSheet: (i: number) => void;
};
function Txt({ value, onDone, label, placeholder, disabled }: { value: string; onDone: (s: string) => void; label: string; placeholder?: string; disabled?: boolean }) {
  const [t, setT] = useState<string | null>(null), done = () => { if (t !== null && t.trim() !== value) onDone(t.trim()); setT(null); };
  return <input className="num" aria-label={label} placeholder={placeholder} disabled={disabled} spellCheck={false} value={t ?? value} onChange={(e) => setT(e.target.value)} onBlur={done} onKeyDown={(e) => { if (e.key === "Enter") e.currentTarget.blur(); if (e.key === "Escape") { e.stopPropagation(); setT(null); } }} />;
}
const own = (k: string) => !k.startsWith("sim.");

export function Side(p: Props) {
  const { design: d, chosen: c, nets, found, locked } = p, parts = d.parts.filter((x) => c.parts.has(x.id)), one = parts.length === 1 && count(c) === 1 ? parts[0] : null, net = !parts.length && nets.length === 1 ? d.nets.find((n) => n.name === nets[0]) : undefined;
  const label = count(c) === 1 && c.labels.size ? [...c.labels][0] : -1, note = count(c) === 1 && c.notes.size ? [...c.notes][0] : -1, mine = found?.filter((f) => (one ? f.parts.includes(one.id) : net ? f.nets.includes(net.name) : true)) ?? [];
  const move = d.sheets.length > 1 && c.parts.size > 0 && !locked ? <div><dt>Sheet</dt><dd><Select size="sm" value={String(p.sheet)} options={d.sheets.map((s, i) => ({ value: String(i), label: s.name || `Sheet ${i + 1}` }))} onChange={(v) => +v !== p.sheet && p.toSheet(+v)} /></dd></div> : null;
  const bar = !locked && count(c) > 0 && <div className="circuit-acts">{([["Turn", "R", ART.turn, p.acts.turn], ["Mirror", "X", ART.mirror, p.acts.mirror], ["Duplicate", "⌘D", ART.copy, p.acts.copy], ["Delete", "⌫", ART.trash, p.acts.erase]] as const).map(([n, k, i, f]) => <Tooltip key={n} content={n} shortcut={k}><IconButton size="sm" icon={i} label={n} onClick={f} /></Tooltip>)}</div>;
  const checks = found && (mine.length > 0 || (!one && !net)) && <><div className="card-head"><h3>Checks</h3></div>
        {mine.length ? <div className="circuit-found">{mine.slice(0, 60).map((f, i) => <button key={i} className="notice" data-level={f.bad ? "bad" : "warn"} onClick={() => p.choose(f.parts, f.nets)}>{ART.warn}<span>{f.says}</span></button>)}{mine.length > 60 && <p className="note">And {mine.length - 60} more.</p>}</div> : <p className="note">Nothing found that would stop this circuit.</p>}</>;
  return (
    <>
      {one ? <One {...p} part={one} move={move} bar={bar} /> : parts.length || count(c) > 1 ? <Many {...p} parts={parts} move={move} bar={bar} /> : note >= 0 ? <>
        <div className="card-head"><h3>Note</h3></div>{bar}
        <textarea key={d.sheets[p.sheet].notes[note].text} className="num" aria-label="Note" rows={4} disabled={locked} defaultValue={d.sheets[p.sheet].notes[note].text} onBlur={(e) => { const t = e.target.value.trimEnd(); if (t && t !== d.sheets[p.sheet].notes[note].text) p.set("Changed a note", patchSheet(d, p.sheet, { notes: d.sheets[p.sheet].notes.map((n, i) => (i === note ? { ...n, text: t } : n)) })); }} />
      </> : net ? <>
        <div className="card-head"><h3>Net {net.name}</h3></div>{bar}
        <dl className="facts">
          <div><dt>Name</dt><dd><Txt label="Net name" value={net.name} disabled={locked} onDone={(t) => t && p.rename(net.name, t)} /></dd></div>
          {label >= 0 && <div><dt>This label only</dt><dd><Txt label="Text of this label only" value={d.sheets[p.sheet].labels[label].text} disabled={locked} onDone={(t) => t && p.relabel(label, t)} /></dd></div>}
          {Object.keys(d.rules.classes).length > 0 && <div><dt>Kind</dt><dd><Select size="sm" disabled={locked} value={net.class} options={[{ value: "", label: "As the rules say" }, ...Object.keys(d.rules.classes).map((k) => ({ value: k, label: k }))]} onChange={(v) => p.set(`Set the kind of ${net.name}`, { ...d, nets: d.nets.map((n) => (n === net ? { ...n, class: v } : n)) })} /></dd></div>}
        </dl>
        <h3>{net.pins.length === 1 ? "1 pin" : `${net.pins.length} pins`}</h3>
        <div className="circuit-pins">{net.pins.slice(0, 200).map((q) => { const x = d.parts.find((y) => y.id === q.part); return x && <button key={`${q.part}/${q.pin}`} onClick={() => p.choose([x.id], [net.name])}><span>{q.pin}</span><span>{x.name}{x.value && ` ${x.value}`}</span><span data-none="">{d.sheets.length > 1 && x.symbol ? d.sheets[x.symbol.sheet].name : ""}</span></button>; })}</div>
      </> : <All {...p} checks={checks} />}
      {(one || net || note >= 0 || count(c) > 0) && checks}
    </>
  );
}

type More = { move: React.ReactNode; bar: React.ReactNode };
function One({ design: d, book, scene, part: x, nets, locked, set, say, choose, move, bar }: Props & More & { part: Part }) {
  const s = book.of(x), put = (label: string, v: Partial<Part>) => set(label, setPart(d, x.id, v)), sizes = [...new Set([x.footprint, ...s.footprints])].filter(Boolean), [adding, setAdding] = useState("");
  return (
    <>
      <div className="card-head"><h3>{x.name}</h3><span className="note">{s.label || x.kind}</span></div>{bar}
      <dl className="facts">
        <div><dt>Name</dt><dd><Txt label="Name" value={x.name} disabled={locked} onDone={(t) => { const bad = badName(d, x.id, t); if (bad) say(bad, true); else put(`Renamed ${x.name} to ${t}`, { name: t }); }} /></dd></div>
        <div><dt>Value</dt><dd><Txt label="Value" placeholder="Such as 4.7k" value={x.value} disabled={locked} onDone={(t) => put(`Set ${x.name} to ${t || "no value"}`, { value: t })} /></dd></div>
        <div><dt>Footprint</dt><dd>{sizes.length > 1 ? <Select size="sm" disabled={locked} value={x.footprint} placeholder="Not chosen" options={sizes.map((f) => ({ value: f, label: f }))} onChange={(v) => put(`Gave ${x.name} the footprint ${v}`, { footprint: v })} /> : <Txt label="Footprint" placeholder="Not chosen" value={x.footprint} disabled={locked} onDone={(t) => put(`Gave ${x.name} the footprint ${t}`, { footprint: t })} />}</dd></div>
        {move}
        {Object.entries(x.fields).filter(([k]) => own(k)).map(([k, v]) => <div key={k}><dt>{k}</dt><dd><Txt label={k} value={v} disabled={locked} onDone={(t) => { const f = { ...x.fields }; if (t) f[k] = t; else delete f[k]; put(`Changed ${k} of ${x.name}`, { fields: f }); }} /></dd></div>)}
        {!locked && <div><dt><input className="num" style={{ width: 96 }} aria-label="Name of a new detail" placeholder="Add a detail" value={adding} onChange={(e) => setAdding(e.target.value)} /></dt><dd>{adding.trim() && <Txt label={`Text for ${adding}`} placeholder="Then its text" value="" onDone={(t) => { if (t) put(`Added ${adding.trim()} to ${x.name}`, { fields: { ...x.fields, [adding.trim()]: t } }); setAdding(""); }} />}</dd></div>}
        <div><dt>Left out when made</dt><dd><Switch aria-label="Left out when made" checked={x.skip} disabled={locked} onChange={() => put(x.skip ? `${x.name} is fitted` : `${x.name} is left out`, { skip: !x.skip })} /></dd></div>
      </dl>
      <h3>Pins</h3>
      <div className="circuit-pins">{s.pins.map((q, i) => { const n = scene.netOf.get(`${x.id}/${q.pin}`); return <button key={i} disabled={!n} aria-pressed={!!n && nets.includes(n)} onClick={() => n && choose([x.id], [n])}><span>{q.pin}</span><span>{q.name !== q.pin ? q.name : ""}</span><span data-none={n ? undefined : ""}>{n ?? "Not joined"}</span></button>; })}</div>
    </>
  );
}
function Many({ design: d, parts, chosen: c, locked, set, move, bar }: Props & More & { parts: Part[] }) {
  const alike = parts.length > 1 && parts.every((x) => x.kind === parts[0].kind), value = parts.every((x) => x.value === parts[0]?.value) ? (parts[0]?.value ?? "") : "", all = (v: Partial<Part>): Design => ({ ...d, parts: d.parts.map((x) => (c.parts.has(x.id) ? { ...x, ...v } : x)) }), names = parts.map((x) => x.name), rest = c.wires.size + c.labels.size + c.notes.size;
  return (
    <>
      <div className="card-head"><h3>{parts.length ? `${parts.length} ${parts.length === 1 ? "part" : "parts"}` : `${count(c)} things`}</h3></div>{bar}
      {parts.length > 0 && <p className="note">{names.slice(0, 24).join(", ")}{names.length > 24 && ` and ${names.length - 24} more`}{rest > 0 && `, with ${rest} ${rest === 1 ? "wire or label" : "wires and labels"}`}</p>}
      {(alike || move) && <dl className="facts">{alike && <div><dt>Value of all</dt><dd><Txt label="Value of all" placeholder="Different" value={value} disabled={locked} onDone={(t) => set(`Set ${parts.length} parts to ${t}`, all({ value: t }))} /></dd></div>}{move}</dl>}
    </>
  );
}
function All({ design: d, scene, choose, checks }: Props & { checks: React.ReactNode }) {
  const on = d.parts.filter(drawn), free = scene.free.length, named = d.nets.filter((n) => n.pins.length || n.class);
  return (
    <>
      <div className="card-head"><h3>{d.sheets[scene.sheet].name || "Circuit"}</h3></div>
      {on.length ? <><dl className="facts"><div><dt>Parts</dt><dd>{on.length}</dd></div><div><dt>Nets</dt><dd>{named.length}</dd></div>{free > 0 && <div><dt>Pins not joined on this sheet</dt><dd>{free}</dd></div>}</dl>
        {checks}
        <h3>Nets</h3><div className="circuit-pins" data-nets="">{named.slice(0, 300).map((n) => <button key={n.name} onClick={() => choose([], [n.name])}><span>{n.name}</span><span data-none="">{n.pins.length === 1 ? "1 pin" : `${n.pins.length} pins`}</span></button>)}</div></>
        : <p className="note">P places a part, W draws a wire, G places ground. Pull from a pin to start a wire there.</p>}
    </>
  );
}
