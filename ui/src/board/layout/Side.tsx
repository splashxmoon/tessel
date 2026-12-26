import { useState } from "react";
import { Num, Txt } from "@/draft/Side";
import { Button } from "@/components/ui/button";
import { DropdownMenu } from "@/components/ui/dropdown-menu";
import { IconButton } from "@/components/ui/icon-button";
import { SegmentedControl } from "@/components/ui/segmented-control";
import { Select } from "@/components/ui/select";
import { Switch } from "@/components/ui/switch";
import { Tooltip } from "@/components/ui/tooltip";
import type { Class, Design, Finding, P, Part, Pick, Rules, Track, Via, Zone } from "../types";
import { ART } from "./art";
import type { Checked } from "./ask";
import * as E from "./edits";
import { boxOf, circle, clean, length, MIL, mid, read, round, show, tidy, type Unit } from "./geom";
import { colorOf, layerName } from "./paint";
import type { Shapes, Text } from "./world";

export type Prefs = { unit: Unit; grid: number; visible: number; parts: boolean; names: boolean; rats: boolean; fill: boolean; way: "round" | "stop"; trail: boolean };
export type SideProps = {
  design: Design; shapes: Shapes; missing: string[]; dark: boolean; locked: boolean;
  prefs: Prefs; setPrefs: (p: Partial<Prefs>) => void; active: number; setActive: (l: number) => void;
  pick: Pick; setPick: (p: Pick) => void; chosen: Set<object>; setChosen: (s: Set<object>) => void;
  /** Change one chosen thing into another and keep it chosen. */
  change: (next: Design, label: string, chosen?: Set<object>) => void;
  /** How many joins are still to be drawn, and how many there are. */
  left: number; total: number; check: Checked; onCheck: () => void; found: Finding | null; onFound: (f: Finding) => void;
  onSize: () => void; onLay: () => void; onPlace: (id: number) => void; onAlign: (how: E.Side | "across" | "down") => void; onTurn: () => void; onFlip: () => void; onHold: () => void; onWhole: (t: Track) => void; wrong: string;
};
/** A length in the unit people chose; any unit can be typed. */
function Len({ value, onDone, label, unit, least = -Infinity }: { value: number | null; onDone: (mm: number) => void; label: string; unit: Unit; least?: number }) {
  const u = unit === "mm" ? 1 : MIL;
  return <Num label={label} value={value === null ? null : +(value / u).toFixed(unit === "mm" ? 3 : 1)} parse={(s) => read(s, unit) / u} onDone={(n) => { const mm = tidy(n * u); if (mm >= least && (value === null || Math.abs(mm - value) > 1e-6)) onDone(mm); }} />;
}
const deg = (s: string) => parseFloat(s);
const one = <T,>(l: T[]): T | null => (l.length && l.every((x) => x === l[0]) ? l[0] : null);

export function Side(k: SideProps) {
  const { design: d, prefs, unit } = { ...k, unit: k.prefs.unit }, b = d.board, [rules, setRules] = useState(false), [all, setAll] = useState(false), off = k.locked;
  const waiting = E.waiting(d), bare = d.parts.filter((p) => !p.place && !p.footprint).length, parts = d.parts.filter((p) => k.pick.parts.includes(p.id));
  const tracks = b.tracks.filter((t) => k.chosen.has(t)), vias = b.vias.filter((v) => k.chosen.has(v)), zones = b.zones.filter((z) => k.chosen.has(z)), texts = b.texts.filter((t) => k.chosen.has(t)), rings = b.outline.filter((r) => k.chosen.has(r));
  const things = tracks.length + vias.length + zones.length + texts.length + rings.length, some = parts.length + things > 0, findings = k.check.findings, seen = all ? findings : findings.slice(0, 8);
  /** The same change to every chosen thing of a kind. */
  const each = <T extends object>(list: T[], with_: Partial<T>, label: string) => { const m = new Map<object, object>(list.map((x) => [x, { ...x, ...with_ }])); k.change(E.swap(d, m), label, new Set([...k.chosen].map((x) => m.get(x) ?? x))); };
  const layers = Array.from({ length: b.layers }, (_, l) => ({ value: String(l), label: layerName(l, b.layers) }));
  return (
    <>
      <div className="card-head"><h3>Layers</h3>
        <DropdownMenu aria-label="What is shown" width={220} trigger={({ toggle, triggerProps }) => <button className="link quiet" {...triggerProps} onClick={toggle}>Show</button>}
          items={([["parts", "Parts"], ["names", "Names and pad numbers"], ["rats", "What is not joined"], ["fill", "Filled areas"]] as const).map(([n, label]) => ({ label, type: "checkbox" as const, checked: prefs[n], keepOpen: true, onSelect: () => k.setPrefs({ [n]: !prefs[n] }) }))} /></div>
      <ul className="layers">{layers.map(({ label }, l) => { const on = !!(prefs.visible & (1 << l)); return (
        <li key={l} data-on={l === k.active || undefined} data-off={!on || undefined}>
          <i className="swatch" style={{ background: colorOf(l, b.layers, k.dark), marginLeft: 4 }} />
          <button className="layer-name" aria-pressed={l === k.active} onClick={() => k.setActive(l)}>{label}</button>
          {l < 9 && <kbd className="board-key">{l + 1}</kbd>}
          <button className="draft-eye" data-set={!on || undefined} aria-pressed={!on} aria-label={`Hide ${label.toLowerCase()}`} title={on ? "Hide" : "Show"} onClick={() => k.setPrefs({ visible: prefs.visible ^ (1 << l) })}>{on ? ART.eye : ART.shut}</button>
        </li>); })}</ul>

      {waiting.length > 0 && <div className="section"><div className="card-head"><h3>Not on the board yet</h3><button className="link quiet" disabled={off} onClick={k.onLay}>Put all beside it</button></div>
        <ul className="layers board-list">{waiting.slice(0, all ? undefined : 6).map((p) => <li key={p.id}><button className="layer-name" disabled={off} onClick={() => k.onPlace(p.id)}>{p.name}<small>{[p.value, p.footprint].filter(Boolean).join(" · ")}</small></button></li>)}</ul>
        {waiting.length > 6 && <button className="link quiet" onClick={() => setAll(!all)}>{all ? "Show fewer" : `Show all ${waiting.length}`}</button>}</div>}
      {bare > 0 && <p className="note small">{bare === 1 ? "1 part has" : `${bare} parts have`} no footprint yet. Choose one on the diagram.</p>}
      {k.missing.length > 0 && <p className="note small">The library has no shape called {k.missing.slice(0, 3).join(", ")}{k.missing.length > 3 ? ` and ${k.missing.length - 3} more` : ""}. Those parts show as a square without pads.</p>}

      {some && <div className="section"><Head title={titleOf()} onClear={() => { k.setChosen(new Set()); k.setPick({ parts: [], nets: [] }); }} />
        {parts.length > 0 && !things && <Parts k={k} list={parts} />}
        {tracks.length > 0 && tracks.length === things && !parts.length && <>
          <dl className="facts"><Row n="Net">{one(tracks.map((t) => t.net)) ?? "Several"}</Row><Row n="Width"><Len unit={unit} label="Width" least={0.01} value={one(tracks.map((t) => t.width))} onDone={(width) => each<Track>(tracks, { width }, "Changed the width")} /></Row><Row n="Length">{show(tracks.reduce((s, t) => s + length(t.path), 0), unit, unit === "mm" ? 2 : 0)} {unit}</Row></dl>
          <Select label="Layer" size="sm" disabled={off} value={one(tracks.map((t) => String(t.layer)))} placeholder="Several" options={layers} onChange={(v) => each<Track>(tracks, { layer: +v }, `Moved to ${layerName(+v, b.layers).toLowerCase()}`)} />
          <Switch size="sm" label="Hold in place" disabled={off} checked={tracks.every((t) => t.fixed)} onChange={k.onHold} />
          {tracks.length === 1 && <Button size="sm" variant="secondary" onClick={() => k.onWhole(tracks[0])}>Choose all of it up to the pads</Button>}</>}
        {vias.length > 0 && vias.length === things && !parts.length && <><dl className="facts"><Row n="Net">{one(vias.map((v) => v.net)) || "None"}</Row><Row n="Across"><Len unit={unit} label="Across" least={0.05} value={one(vias.map((v) => v.size))} onDone={(size) => each<Via>(vias, { size }, "Changed the via")} /></Row><Row n="Hole"><Len unit={unit} label="Hole" least={0.05} value={one(vias.map((v) => v.drill))} onDone={(drill) => each<Via>(vias, { drill }, "Changed the via")} /></Row></dl><Switch size="sm" label="Hold in place" disabled={off} checked={vias.every((v) => v.fixed)} onChange={k.onHold} /></>}
        {zones.length > 0 && zones.length === things && !parts.length && <><Select label="Net" size="sm" disabled={off} value={one(zones.map((z) => z.net))} placeholder="Several" options={d.nets.map((n) => ({ value: n.name, label: n.name }))} onChange={(net) => each<Zone>(zones, { net }, `Filled with ${net}`)} /><Select label="Layer" size="sm" disabled={off} value={one(zones.map((z) => String(z.layer)))} placeholder="Several" options={layers} onChange={(v) => each<Zone>(zones, { layer: +v }, "Moved the area")} />{k.wrong && <p className="note small">The fill could not be worked out: {k.wrong}</p>}</>}
        {texts.length === 1 && things === 1 && !parts.length && <><dl className="facts"><Row n="Text"><Txt label="Text" value={texts[0].text} onDone={(text) => text.trim() && each<Text>(texts, { text }, "Changed the text")} /></Row><Row n="Height"><Len unit={unit} label="Height" least={0.1} value={texts[0].height} onDone={(height) => each<Text>(texts, { height }, "Changed the text")} /></Row><Row n="Turn"><Num label="Turn" value={texts[0].turn} parse={deg} onDone={(turn) => each<Text>(texts, { turn }, "Turned the text")} /></Row></dl><Sides back={texts[0].back} off={off} onChange={(back) => each<Text>(texts, { back }, "Changed the text")} /></>}
        {rings.length === 1 && things === 1 && !parts.length && <Ring ring={rings[0]} />}
        {!things || parts.length ? null : things !== tracks.length && things !== vias.length && things !== zones.length && things > 1 && <p className="note">{[[tracks.length, "track"], [vias.length, "via"], [zones.length, "area"], [texts.length, "text"], [rings.length, "outline"]].filter(([n]) => n).map(([n, w]) => `${n} ${w}${n === 1 ? "" : "s"}`).join(", ")}</p>}
      </div>}
      {k.pick.nets.length > 0 && <Nets k={k} />}

      {!some && !k.pick.nets.length && <div className="section"><div className="card-head"><h3>Board</h3><button className="link quiet" disabled={off} onClick={k.onSize}>{b.outline.length ? "Change size" : "Set the size"}</button></div>
        <dl className="facts">{b.outline[0] && <Row n="Size">{sizeOf(b.outline[0])}</Row>}<Row n="Joined">{k.total - k.left} of {k.total}</Row><Row n="Parts">{d.parts.filter((p) => p.place).length} of {d.parts.length}</Row></dl>
        <Select label="Copper layers" size="sm" disabled={off} value={String(b.layers)} options={[1, 2, 4, 6, 8].map((n) => ({ value: String(n), label: n === 1 ? "1, one side only" : String(n) }))} onChange={(v) => { const r = E.layers(d, +v); k.change(r.design, r.lost ? `Changed to ${v} layers, ${r.lost} pieces of copper left out` : `Changed to ${v} layer${v === "1" ? "" : "s"}`); }} />
        <Switch size="sm" label="Tracks come along with parts" checked={prefs.trail} onChange={(e) => k.setPrefs({ trail: e.target.checked })} />
      </div>}

      <div className="section"><div className="card-head"><h3>Check</h3><button className="link quiet" disabled={k.check.busy} onClick={k.onCheck}>{k.check.busy ? "Checking…" : k.check.on ? "Check again" : "Check the board"}</button></div>
        {k.check.wrong ? <p className="note small">The check did not finish: {k.check.wrong}</p> : k.check.on && !findings.length && !k.check.busy ? <p className="note">Nothing found. The copper keeps to the rules.</p> : null}
        {findings.length > 0 && <><ul className="board-findings">{seen.map((f, i) => <li key={i}><button data-bad={f.bad || undefined} aria-pressed={f === k.found} onClick={() => k.onFound(f)}><i />{f.says}</button></li>)}</ul>{findings.length > 8 && <button className="link quiet" onClick={() => setAll(!all)}>{all ? "Show fewer" : `Show all ${findings.length}`}</button>}</>}</div>

      <div className="section" data-open={rules || undefined}><header><button aria-expanded={rules} onClick={() => setRules(!rules)}><h3>Rules</h3></button><button className="link quiet" onClick={() => setRules(!rules)}>{rules ? "Close" : "Open"}</button></header>
        {rules ? <Rulebook k={k} /> : <p className="section-sum" style={{ paddingLeft: 0 }}>Room {show(d.rules.clearance, unit)}, tracks {show(d.rules.track, unit)}, vias {show(d.rules.via, unit)} {unit}</p>}</div>
    </>
  );
  function titleOf() {
    if (parts.length && !things) return parts.length === 1 ? parts[0].name : `${parts.length} parts`;
    if (parts.length) return `${parts.length + things} things`;
    const n = (l: unknown[], w: string, ws = `${w}s`) => (l.length === things ? (l.length === 1 ? w[0].toUpperCase() + w.slice(1) : `${l.length} ${ws}`) : "");
    return n(tracks, "track") || n(vias, "via") || n(zones, "filled area") || n(texts, "text") || (rings.length === things ? (rings.length > 1 ? `${rings.length} outlines` : rings[0] === b.outline[0] ? "Edge of the board" : round(rings[0]) ? "Hole" : "Cut-out") : "") || `${things} things`;
  }
  function sizeOf(ring: P[]) { const x = boxOf(ring); return `${show(x[2] - x[0], unit, 2)} × ${show(x[3] - x[1], unit, 2)} ${unit}`; }
  function Ring({ ring }: { ring: P[] }) {
    const r = round(ring), edge = ring === b.outline[0], put = (next: P[], label: string) => k.change(E.swap(d, new Map([[ring, next]])), label, new Set([next]));
    if (r && !edge) return <dl className="facts"><Row n="Across"><Len unit={unit} label="Across" least={0.1} value={r.across} onDone={(n) => put(circle(r.at, n), "Changed the hole")} /></Row><Row n="X"><Len unit={unit} label="X" value={r.at[0]} onDone={(n) => put(circle([n, r.at[1]], r.across), "Moved the hole")} /></Row><Row n="Y"><Len unit={unit} label="Y" value={r.at[1]} onDone={(n) => put(circle([r.at[0], n], r.across), "Moved the hole")} /></Row></dl>;
    return <><dl className="facts"><Row n="Size">{sizeOf(ring)}</Row></dl>{edge ? <Button size="sm" variant="secondary" disabled={off} onClick={k.onSize}>Change size</Button> : <p className="note small">Drag a corner to change it, or a side to move that side.</p>}</>;
  }
}
const Row = ({ n, children }: { n: string; children: React.ReactNode }) => <div><dt>{n}</dt><dd>{children}</dd></div>;
const Head = ({ title, onClear }: { title: string; onClear: () => void }) => <div className="card-head"><h3>{title}</h3><button className="link quiet" onClick={onClear}>Clear</button></div>;
const Sides = ({ back, onChange, off }: { back: boolean | null; onChange: (back: boolean) => void; off: boolean }) => <SegmentedControl aria-label="Side" size="sm" fullWidth disabled={off} value={back === null ? "both" : back ? "back" : "front"} onChange={(v) => onChange(v === "back")} options={[{ value: "front", label: "Front" }, { value: "back", label: "Back" }]} />;

function Parts({ k, list }: { k: SideProps; list: Part[] }) {
  const d = k.design, on = list.filter((p) => p.place), ids = new Set(list.map((p) => p.id)), p = list.length === 1 ? list[0] : null, unit = k.prefs.unit;
  const go = (by: P, label: string) => k.change(E.carry(d, k.shapes, ids, new Set(), by, k.prefs.trail).design, label);
  if (p && !p.place) return <><p className="note">{p.footprint ? "Not on the board yet." : "It has no footprint yet. Choose one on the diagram."}</p>{p.footprint && <Button size="sm" variant="secondary" disabled={k.locked} onClick={() => k.onPlace(p.id)}>Place it</Button>}</>;
  return (
    <>
      {p && <dl className="facts">{p.value && <Row n="Value">{p.value}</Row>}<Row n="Footprint">{p.footprint || "None"}</Row>
        <Row n="X"><Len unit={unit} label="X" value={p.place!.at[0]} onDone={(x) => go([x - p.place!.at[0], 0], `Moved ${p.name}`)} /></Row><Row n="Y"><Len unit={unit} label="Y" value={p.place!.at[1]} onDone={(y) => go([0, y - p.place!.at[1]], `Moved ${p.name}`)} /></Row>
        <Row n="Turn"><Num label="Turn" value={p.place!.turn} parse={deg} onDone={(t) => k.change(E.turn(d, k.shapes, ids, t - p.place!.turn, k.prefs.trail), `Turned ${p.name}`)} /></Row></dl>}
      {on.length > 0 && <><Sides off={k.locked} back={one(on.map((x) => x.place!.back))} onChange={(back) => on.some((x) => x.place!.back !== back) && k.change(E.flip(d, k.shapes, new Set(on.filter((x) => x.place!.back !== back).map((x) => x.id))), `Turned over ${E.names(d, ids)}`)} />
        <Switch size="sm" label="Hold in place" description="Nothing automatic moves it" disabled={k.locked} checked={on.every((x) => x.place!.fixed)} onChange={k.onHold} /></>}
      {on.length > 1 && <><span className="field-name">Line up</span><div className="tools board-align">{([["left", "Left sides"], ["centre", "Middles, one above another"], ["right", "Right sides"], ["top", "Tops"], ["middle", "Middles, side by side"], ["bottom", "Bottoms"], ["across", "Same room between, sideways"], ["down", "Same room between, up and down"]] as const).map(([how, label]) => <Tooltip key={how} content={label}><IconButton size="sm" icon={ART[how]} label={label} disabled={k.locked || ((how === "across" || how === "down") && on.length < 3)} onClick={() => k.onAlign(how)} /></Tooltip>)}</div></>}
    </>
  );
}
function Nets({ k }: { k: SideProps }) {
  const d = k.design, nets = d.nets.filter((n) => k.pick.nets.includes(n.name)), name = nets.length === 1 ? nets[0].name : `${nets.length} nets`; if (!nets.length) return null;
  const classes = Object.keys(d.rules.classes);
  return (
    <div className="section"><Head title={name} onClear={() => k.setPick({ ...k.pick, nets: [] })} />
      <dl className="facts"><Row n="Pads">{nets.reduce((s, n) => s + n.pins.length, 0)}</Row><Row n="Copper">{show(d.board.tracks.filter((t) => k.pick.nets.includes(t.net)).reduce((s, t) => s + length(t.path), 0), k.prefs.unit, k.prefs.unit === "mm" ? 1 : 0)} {k.prefs.unit}</Row></dl>
      {classes.length > 0 && <Select label="Rules" size="sm" disabled={k.locked} value={one(nets.map((n) => n.class))} placeholder="Several" options={[{ value: "", label: "As the board" }, ...classes.map((c) => ({ value: c, label: c }))]} onChange={(c) => k.change(E.ofClass(d, k.pick.nets, c), `Changed the rules of ${name}`, k.chosen)} />}
    </div>
  );
}
function Rulebook({ k }: { k: SideProps }) {
  const d = k.design, r = d.rules, unit = k.prefs.unit, set = (x: Partial<Rules>, label: string) => k.change(E.rule(d, x), label, k.chosen);
  const [open, setOpen] = useState(""), num = (c: Class, name: string, f: "clearance" | "track", label: string) => <Row n={label}><Len unit={unit} label={`${label} for ${name}`} least={0} value={c[f] ?? r[f]} onDone={(v) => k.change(E.classed(d, name, { [f]: v }), `Changed the rules of ${name}`, k.chosen)} /></Row>;
  const add = () => { let i = 1; const n = () => (i === 1 ? "Power" : `Group ${i}`); while (n() in r.classes) i++; const name = n(), nets = k.pick.nets; k.change(nets.length ? E.ofClass(E.classed(d, name, { track: Math.max(0.5, r.track) }), nets, name) : E.classed(d, name, { track: Math.max(0.5, r.track) }), `Added rules called ${name}`, k.chosen); setOpen(name); };
  return (
    <div className="section-body">
      <dl className="facts">{([["clearance", "Room between nets"], ["track", "Thinnest track"], ["via", "Smallest via"], ["drill", "Smallest hole"], ["edge", "Room to the edge"]] as const).map(([f, label]) => <Row key={f} n={label}><Len unit={unit} label={label} least={0} value={r[f]} onDone={(v) => set({ [f]: v }, `Changed ${label.toLowerCase()}`)} /></Row>)}</dl>
      <div className="card-head"><h3>For some nets</h3><button className="link quiet" disabled={k.locked} onClick={add}>Add</button></div>
      {!Object.keys(r.classes).length && <p className="note small">Give power or fast signals wider tracks or more room. Choose nets first and they join at once.</p>}
      {Object.entries(r.classes).map(([name, c]) => { const has = d.nets.filter((n) => n.class === name); return (
        <div key={name} className="board-class"><div className="card-head"><button className="layer-name" aria-expanded={open === name} onClick={() => setOpen(open === name ? "" : name)}>{name}</button><small className="note small">{has.length} net{has.length === 1 ? "" : "s"}</small></div>
          {open === name && <><dl className="facts">{num(c, name, "clearance", "Room")}{num(c, name, "track", "Track")}<Row n="Most amps"><Num label={`Most amps for ${name}`} value={c.amps ?? 0} parse={parseFloat} onDone={(v) => k.change(E.classed(d, name, { amps: v > 0 ? v : null }), `Changed the rules of ${name}`, k.chosen)} /></Row></dl>
            <div className="pair"><Button size="sm" variant="secondary" disabled={!has.length} onClick={() => k.setPick({ parts: [], nets: has.map((n) => n.name) })}>Show its nets</Button><Button size="sm" variant="secondary" disabled={k.locked} onClick={() => k.change(E.unclass(d, name), `Removed the rules of ${name}`, k.chosen)}>Remove</Button></div>
            {k.pick.nets.length > 0 && k.pick.nets.some((n) => !has.some((h) => h.name === n)) && <Button size="sm" variant="secondary" disabled={k.locked} onClick={() => k.change(E.ofClass(d, k.pick.nets, name), `Added nets to ${name}`, k.chosen)}>Add the chosen {k.pick.nets.length === 1 ? "net" : "nets"}</Button>}</>}</div>); })}
    </div>
  );
}
export const middleOf = (ring: P[]) => clean(mid(boxOf(ring)));
