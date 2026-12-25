/** The panel beside the board: layers, what is selected, what comes next, and the sheet on show. */
import { useMemo, useRef, useState, type ReactNode } from "react";
import { Button } from "@/components/ui/button";
import { DropdownMenu } from "@/components/ui/dropdown-menu";
import { IconButton } from "@/components/ui/icon-button";
import { SegmentedControl } from "@/components/ui/segmented-control";
import { Select } from "@/components/ui/select";
import { Switch } from "@/components/ui/switch";
import { Tooltip } from "@/components/ui/tooltip";
import { ART, dot, svg } from "./art";
import { amount, layer as fresh, LTYPES, NAMED, NAMES_OF, UNIT_MM, WEIGHTS, type Engine, type Layer } from "./commands.ts";
import * as G from "./geom.ts";
import type { Ent } from "./geom.ts";
import { mergeLayer, rename, resize, setSheet } from "./more.ts";
import { allProps, setProp, type Prop } from "./props.ts";
import { FIELDS, PAPERS, SCALES, sayScale, valueOf } from "./sheet.ts";

/** Friendly names for the hatch patterns. */
const HATCHES: Record<string, string> = { SOLID: "Solid", ANSI31: "Diagonal", ANSI32: "Steel", ANSI37: "Crosshatch", LINE: "Lines", NET: "Squares", HONEY: "Honeycomb", DASH: "Dashes", DOTS: "Dots" };
const LAYERS = "By layer", MIXED = "\u0000";
const types = Object.keys(LTYPES).map((t) => ({ value: t, label: t })), weights = WEIGHTS.map((w) => ({ value: String(w), label: `${w} mm` }));
const both = (l: { value: string; label: string }[]) => [{ value: "", label: LAYERS }, ...l];

export function Side({ engine, run, onStyles, onTitle }: { engine: Engine; run: (name: string) => void; onStyles: () => void; onTitle: () => void }) {
  const [naming, setNaming] = useState(""), [kind, setKind] = useState(""), color = useRef<HTMLInputElement>(null), took = useRef<(v: string) => void>(() => {});
  const doc = engine.doc, all = engine.chosen, kinds = new Map<Ent["t"], number>(); for (const e of all) kinds.set(e.t, (kinds.get(e.t) ?? 0) + 1);
  const chosen = kind && kinds.has(kind as Ent["t"]) ? all.filter((e) => e.t === kind) : all, now = engine.now, sheet = doc.sheets[engine.tab];
  /** What all of them have, with the value they share or MIXED. */
  const props = useMemo(() => {
    const m = new Map<string, Prop & { n: string; count: number }>();
    for (const e of chosen) for (const p of allProps(e, engine.doc)) { const x = m.get(p.n); if (!x) m.set(p.n, { ...p, count: 1 }); else { x.count++; if (x.v !== p.v && !(typeof x.v === "number" && typeof p.v === "number" && Math.abs(x.v - p.v) < 1e-9)) x.v = MIXED; } }
    return [...m.values()].filter((p) => p.count === chosen.length);
  }, [engine, engine.version, kind]); // eslint-disable-line
  const set = (n: string, v: string | number) => { if (n === "Pattern") engine.vars.pattern = String(v); const i = new Set(chosen.map((e) => e.id)); engine.change(() => setProp(engine, i, n, v)); };
  const layer = (name: string, p: Partial<Layer>) => engine.change(() => engine.setLayer(name, p)), prop = (n: string) => props.find((p) => p.n === n), val = (n: string) => { const v = prop(n)?.v; return v === MIXED ? null : v === LAYERS ? "" : String(v ?? ""); };
  const later = (f: () => void) => { f(); engine.changed(); };

  const swatch = (value: string | null | undefined, on: (v: string | null) => void, own: boolean, label: string) => (
    <DropdownMenu aria-label={label} width={170} trigger={({ toggle, triggerProps }) => <button className="chip" aria-label={label} {...triggerProps} onClick={toggle}><i style={{ background: value ?? "conic-gradient(#e8635a,#f2c94c,#7bc96f,#5b9cf5,#a48af0,#e8635a)" }} /></button>}
      items={[...(own ? [{ label: LAYERS, type: "radio" as const, checked: value === null, onSelect: () => on(null) }] : []), ...Object.entries(NAMED).map(([n, h]) => ({ label: n === "White" ? "White or black" : n, icon: <i className="swatch" style={{ background: h }} />, onSelect: () => on(h) })),
        { label: "Other colour", divider: true, onSelect: () => { took.current = on; if (color.current) { color.current.value = value ?? "#808080"; color.current.click(); } } }]} />
  );
  const field = (p: Prop): ReactNode => {
    const mixed = p.v === MIXED, put = (v: string | number) => set(p.n, v);
    if (!p.set) return mixed ? "Varies" : typeof p.v !== "number" ? p.v : p.kind === "deg" ? `${G.fmt(p.v, doc.units.aprec)}°` : p.kind === "area" ? `${G.fmt(p.v, 2)} ${doc.units.unit}²` : p.kind === "mm" ? `${engine.len(p.v, 3)}${doc.units.kind === "decimal" ? ` ${doc.units.unit}` : ""}` : G.fmt(p.v, 3);
    if (p.list) return <Select aria-label={p.n} size="sm" className="draft-pick" value={mixed ? null : String(p.v)} placeholder="Varies" options={p.list.map((v) => ({ value: v, label: p.n === "Pattern" ? (HATCHES[v] ?? v) : v }))} onChange={put} />;
    if (p.kind === "lines") return <Words value={mixed ? "" : String(p.v)} placeholder={mixed ? "Varies" : ""} label={p.n} onDone={put} />;
    if (typeof p.v === "number" || (mixed && p.kind !== "text")) return <Num label={p.n} value={mixed ? null : (p.v as number)} parse={(s) => amount(s, doc.units.unit)} onDone={put} />;
    return <Txt label={p.n} value={mixed ? "" : String(p.v)} placeholder={mixed ? "Varies" : ""} onDone={put} />;
  };

  if (sheet) {
    const mm = UNIT_MM[doc.units.unit], port = sheet.ports[engine.port], change = (f: () => void) => engine.change(f), scale = port ? port.k / mm : 0, known = SCALES.find((s) => Math.abs(s - scale) < s * 1e-6);
    return (
      <>
        <div className="card-head"><h3>{sheet.name}</h3><button className="link quiet" onClick={() => run("PLOT")}>Print</button></div>
        <Select label="Paper" size="sm" value={sheet.paper} options={Object.keys(PAPERS).map((p) => ({ value: p, label: p }))} onChange={(v) => change(() => resize(engine, { paper: v }))} />
        <SegmentedControl aria-label="Direction" size="sm" fullWidth value={sheet.portrait ? "p" : "l"} onChange={(v) => change(() => resize(engine, { portrait: v === "p" }))} options={[{ value: "l", label: "Landscape" }, { value: "p", label: "Portrait" }]} />
        <div className="card-head"><h3>Views</h3><Tooltip content="Add a view" shortcut="MV"><button className="link quiet" onClick={() => run("MVIEW")}>Add</button></Tooltip></div>
        {port ? <>
          <Select label="Scale" size="sm" value={known ? String(known) : "own"} options={[...(known ? [] : [{ value: "own", label: sayScale(scale) }]), ...SCALES.map((s) => ({ value: String(s), label: sayScale(s) }))]} onChange={(v) => v !== "own" && change(() => setSheet(engine, { ports: sheet.ports.map((p, i) => (i === engine.port ? { ...p, k: +v * mm } : p)) }))} />
          <p className="note">Drag inside the view to choose what it shows. Drag its edge to move it, or a corner to resize it.</p>
          <Button size="sm" variant="secondary" onClick={() => change(() => { setSheet(engine, { ports: sheet.ports.filter((_, i) => i !== engine.port) }); engine.port = -1; })}>Remove view</Button>
        </> : <p className="note">{sheet.ports.length ? "Click a view to set its scale." : "This sheet has no views yet."}</p>}
        <Switch label="Title block" size="sm" checked={sheet.block} onChange={(e) => { const on = e.target.checked; change(() => resize(engine, { block: on })); }} />
        {sheet.block && <><dl className="facts">{FIELDS.map((f) => <div key={f}><dt>{f}</dt><dd><Txt label={f} value={sheet.title[f] ?? ""} placeholder={valueOf(sheet, doc, f) || undefined} onDone={(v) => change(() => setSheet(engine, { title: { ...sheet.title, [f]: v } }))} /></dd></div>)}</dl>
          <Button size="sm" variant="secondary" onClick={onTitle}>Logo, layout and templates</Button></>}
      </>
    );
  }
  const single = kinds.size === 1 ? [...kinds][0][0] : null, HEAD = ["Layer", "Colour", "Line type", "Line weight"], shared = prop("Colour")?.v === MIXED ? undefined : (chosen[0]?.color ?? null);
  return (
    <>
      <input ref={color} type="color" className="draft-color" tabIndex={-1} aria-hidden="true" onChange={(e) => took.current(e.target.value)} />
      <div className="card-head"><h3>Layers</h3>{engine.hidden && <button className="link quiet" onClick={() => run("LAYUNISO")}>Show the rest</button>}<button className="link quiet" onClick={() => { let i = 1; while (doc.layers.some((l) => l.name.toLowerCase() === `layer ${i}`)) i++; const n = `Layer ${i}`; engine.change(() => { engine.doc = { ...engine.doc, layers: [...engine.doc.layers, fresh(n)], layer: n }; }); setNaming(n); }}>Add</button></div>
      <ul className="layers">
        {doc.layers.map((l) => (
          <li key={l.name} data-on={l.name === doc.layer || undefined} data-off={!l.on || l.frozen || undefined}>
            {naming === l.name ? <Txt label="Layer name" focus value={l.name} onDone={(v) => { const n = v.trim(); if (n && n !== l.name && !doc.layers.some((x) => x.name.toLowerCase() === n.toLowerCase() && x !== l)) engine.change(() => rename(engine, "Layer", l.name, n)); }} onEnd={() => setNaming("")} />
              : <button className="layer-name" title={l.name === "0" ? undefined : "Double-click to rename"} onClick={() => engine.change(() => { engine.doc = { ...engine.doc, layer: l.name }; })} onDoubleClick={() => l.name !== "0" && setNaming(l.name)} aria-pressed={l.name === doc.layer}>{l.name}</button>}
            <button className="draft-eye" data-set={!l.on || l.frozen || undefined} aria-pressed={!l.on || l.frozen} aria-label={`Hide ${l.name}`} title={l.frozen ? "Frozen. Click to thaw" : l.on ? "Hide" : "Show"} onClick={() => layer(l.name, l.frozen ? { frozen: false } : { on: !l.on })}>{svg(l.on && !l.frozen ? "M3 12s3.500-6 9-6 9 6 9 6-3.500 6-9 6-9-6-9-6zM12 14.500a2.500 2.500 0 1 0 0-5 2.500 2.500 0 0 0 0 5z" : "M4 5l16 14M9.500 6.400A9 9 0 0 1 12 6c5.500 0 9 6 9 6a16 16 0 0 1-2.600 3.200M6 8.200A15 15 0 0 0 3 12s3.500 6 9 6a9 9 0 0 0 3.600-.8")}</button>
            <button className="draft-eye draft-lock" data-set={l.locked || undefined} aria-pressed={l.locked} aria-label={`Lock ${l.name}`} title={l.locked ? "Unlock" : "Lock"} onClick={() => layer(l.name, { locked: !l.locked })}>{svg(l.locked ? "M7 11V8a5 5 0 0 1 10 0v3M6 11h12v8H6z" : "M7 11V8a5 5 0 0 1 9.600-2M6 11h12v8H6z")}</button>
            {swatch(l.color, (v) => v && layer(l.name, { color: v }), false, `Colour of ${l.name}`)}
            <DropdownMenu aria-label={`Settings of ${l.name}`} width={210} trigger={({ toggle, triggerProps }) => <IconButton icon={svg("", dot(6, 12, 1.4) + dot(12, 12, 1.4) + dot(18, 12, 1.4))} label={`Settings of ${l.name}`} size="sm" {...triggerProps} onClick={toggle} />}
              items={[{ label: "On", type: "checkbox", checked: l.on, onSelect: () => layer(l.name, { on: !l.on }) }, { label: "Frozen", type: "checkbox", checked: l.frozen, onSelect: () => layer(l.name, { frozen: !l.frozen }) }, { label: "Locked", type: "checkbox", checked: l.locked, onSelect: () => layer(l.name, { locked: !l.locked }) }, { label: "Prints", type: "checkbox", checked: !l.noplot, onSelect: () => layer(l.name, { noplot: !l.noplot }) },
                { label: "Line type", divider: true, submenu: types.map((t) => ({ label: t.label, type: "radio" as const, checked: l.ltype === t.value, onSelect: () => layer(l.name, { ltype: t.value }) })) }, { label: "Line weight", submenu: weights.map((w) => ({ label: w.label, type: "radio" as const, checked: l.lw === +w.value, onSelect: () => layer(l.name, { lw: +w.value }) })) },
                { label: "Select its objects", divider: true, onSelect: () => later(() => engine.free.forEach((e) => e.layer === l.name && engine.sel.add(e.id))) }, { label: "Rename", disabled: l.name === "0", onSelect: () => setNaming(l.name) },
                { label: "Merge into", disabled: l.name === "0", submenu: doc.layers.filter((x) => x !== l).map((x) => ({ label: x.name, onSelect: () => engine.change(() => mergeLayer(engine, l.name, x.name)) })) },
                { label: "Delete", disabled: l.name === "0" || l.name === doc.layer || [doc.ents, doc.edit?.ents ?? [], ...Object.values(doc.blocks).map((b) => b.ents)].some((x) => x.some((e) => e.layer === l.name)), onSelect: () => engine.change(() => { engine.doc = { ...engine.doc, layers: engine.doc.layers.filter((x) => x.name !== l.name) }; }) }]} />
          </li>))}
      </ul>
      {all.length > 0 ? <>
        <div className="card-head"><h3>{all.length === 1 ? NAMES_OF[all[0].t] : single ? `${all.length} × ${NAMES_OF[single].toLowerCase()}` : `${all.length} objects`}</h3><button className="link quiet" onClick={() => later(() => engine.sel.clear())}>Clear</button></div>
        {kinds.size > 1 && <Select label="Change" size="sm" value={kinds.has(kind as Ent["t"]) ? kind : ""} options={[{ value: "", label: `All ${all.length}` }, ...[...kinds].map(([t, n]) => ({ value: t, label: `${NAMES_OF[t]} (${n})` }))]} onChange={setKind} />}
        <Select label="Layer" size="sm" value={val("Layer")} placeholder="Varies" options={doc.layers.map((l) => ({ value: l.name, label: l.name }))} onChange={(v) => set("Layer", v)} />
        <div className="pair"><Select label="Line type" size="sm" value={val("Line type")} placeholder="Varies" options={both(types)} onChange={(v) => set("Line type", v || LAYERS)} /><Select label="Weight" size="sm" value={val("Line weight")} placeholder="Varies" options={both(weights)} onChange={(v) => set("Line weight", v || LAYERS)} /></div>
        <dl className="facts">
          <div><dt>Colour</dt><dd>{swatch(shared, (v) => set("Colour", v ?? LAYERS), true, "Colour")}</dd></div>
          {props.filter((p) => !HEAD.includes(p.n)).map((p) => <div key={p.n} data-tall={p.kind === "lines" || undefined}><dt>{p.n}</dt><dd>{field(p)}</dd></div>)}
        </dl>
        {chosen.some((e) => G.isClosed(e)) && <Button size="sm" variant="secondary" icon={ART.EXTRUDE} onClick={() => run("EXTRUDE")}>Extrude into 3D</Button>}
      </> : <>
        {!doc.ents.length && <p className="note">Pick a tool, or type its short name: L for line, C for circle, REC for rectangle. Type sizes as you draw. Right-click is Enter.</p>}
        <div className="card-head"><h3>New objects</h3><button className="link quiet" onClick={() => run("UNITS")}>Units: {doc.units.unit}</button></div>
        <div className="pair"><Select label="Line type" size="sm" value={now.ltype ?? ""} options={both(types)} onChange={(v) => later(() => { engine.now = { ...now, ltype: v || null }; })} /><Select label="Weight" size="sm" value={now.lw === null ? "" : String(now.lw)} options={both(weights)} onChange={(v) => later(() => { engine.now = { ...now, lw: v ? +v : null }; })} /></div>
        <dl className="facts">
          <div><dt>Colour</dt><dd>{swatch(now.color, (v) => later(() => { engine.now = { ...now, color: v }; }), true, "Colour of new objects")}</dd></div>
          <div><dt>Dimension style</dt><dd><button className="link quiet" onClick={onStyles}>{doc.dim}</button></dd></div>
        </dl>
      </>}
    </>
  );
}

type Own = { label: string; placeholder?: string };
export function Num({ value, onDone, parse, label }: Own & { value: number | null; onDone: (n: number) => void; parse: (s: string) => number }) {
  const [t, setT] = useState<string | null>(null);
  const done = () => { if (t !== null) { const n = parse(t.replace(",", ".")); if (Number.isFinite(n) && t.trim()) onDone(n); setT(null); } };
  return <input className="num" aria-label={label} placeholder={value === null ? "Varies" : ""} value={t ?? (value === null ? "" : G.fmt(value, 3))} onFocus={(e) => e.currentTarget.select()} onChange={(e) => setT(e.target.value)} onBlur={done} onKeyDown={(e) => { if (e.key === "Enter") { e.stopPropagation(); e.currentTarget.blur(); } if (e.key === "Escape") setT(null); }} />;
}
export function Txt({ value, onDone, onEnd, placeholder, label, focus }: Own & { value: string; onDone: (s: string) => void; onEnd?: () => void; focus?: boolean }) {
  const [t, setT] = useState<string | null>(null), left = useRef(false);
  const done = () => { if (t !== null && !left.current) onDone(t); left.current = false; setT(null); onEnd?.(); };
  return <input className="num draft-txt" aria-label={label} placeholder={placeholder} autoFocus={focus} value={t ?? value} onFocus={(e) => e.currentTarget.select()} onChange={(e) => setT(e.target.value)} onBlur={done} onKeyDown={(e) => { if (e.key === "Enter") { e.stopPropagation(); e.currentTarget.blur(); } if (e.key === "Escape") { left.current = true; e.currentTarget.blur(); } }} />;
}
function Words({ value, onDone, placeholder, label }: Own & { value: string; onDone: (s: string) => void }) {
  const [t, setT] = useState<string | null>(null);
  return <textarea className="num draft-words" aria-label={label} placeholder={placeholder} rows={Math.min(6, (t ?? value).split("\n").length)} value={t ?? value} onChange={(e) => setT(e.target.value)} onBlur={() => { if (t !== null) onDone(t); setT(null); }} onKeyDown={(e) => { if (e.key === "Enter" && (e.metaKey || e.ctrlKey)) e.currentTarget.blur(); }} />;
}
