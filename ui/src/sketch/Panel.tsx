/** The panel beside the sketch: how settled it is, what is chosen, its sizes and rules, and what to make of it. */
import { useEffect, useState, type ReactNode } from "react";
import { Button } from "@/components/ui/button";
import { IconButton } from "@/components/ui/icon-button";
import { SegmentedControl } from "@/components/ui/segmented-control";
import { Select } from "@/components/ui/select";
import { Switch } from "@/components/ui/switch";
import { Icons } from "@/components/icons";
import * as G from "../draft/geom.ts";
import { sign } from "./art";
import type { Sketcher } from "./engine.ts";
import { flat, isSize, label, measures, owner, says } from "./model.ts";

export type Shape = "extrude" | "revolve" | "none";
export type Finish = {
  /** The sketch is in the script already, and what is made of it follows. */
  old: boolean;
  shape: Shape; setShape: (s: Shape) => void;
  amount: string; setAmount: (s: string) => void;
  as: string; setAs: (s: string) => void;
  parts: string[]; through: boolean; setThrough: (on: boolean) => void;
  busy: boolean; error: string | null; done: () => void;
};
const KIND = { point: "Point", line: "Line", circle: "Circle", arc: "Arc", ellipse: "Ellipse", spline: "Smooth curve" };

export function Panel({ engine: E, title, finish: f, onClose, onEdit, run }: { engine: Sketcher; title: string; finish: Finish; onClose: () => void; onEdit: (i: number) => void; run: (name: string) => void }) {
  const s = E.solved, d = E.doc, clash = new Set(s?.clashes.flat() ?? []), rules = d.rules.map((r, i) => ({ r, i })), sizes = rules.filter((x) => isSize(x.r)), rest = rules.filter((x) => !isSize(x.r) && !clash.has(x.i)), open = E.areas.open;
  const ids = [...new Set([...E.sel].filter((n) => n[0] !== "#").map(owner))], chosen = d.geos.filter((g) => ids.includes(g.id)), one = chosen.length === 1 ? chosen[0] : null;
  const [more, setMore] = useState(false), about = one ? rest.filter((x) => x.r.on.some((n) => owner(n) === one.id)) : null, list = about ?? rest, shown = more || about ? list : list.slice(0, 8);
  const row = (r: (typeof rules)[number], end: ReactNode) => (
    <li key={r.i} data-on={E.sel.has(`#${r.i}`) || undefined} data-bad={clash.has(r.i) || undefined}>
      <button className="sketch-row" onClick={(e) => E.choose(`#${r.i}`, e.shiftKey)} aria-label={`${label(r.r)}: ${r.r.on.map(says).join(", ")}${clash.has(r.i) ? ", clashes" : ""}`}><i>{clash.has(r.i) ? Icons.warn : sign(r.r.ask)}</i><span>{label(r.r)}<small>{r.r.on.map(says).join(", ")}</small></span></button>{end}
      <IconButton icon={Icons.trash} label={`Delete ${label(r.r).toLowerCase()} of ${r.r.on.map(says).join(", ")}`} size="sm" onClick={() => E.erase([`#${r.i}`])} />
    </li>
  );
  const length = one && one.kind !== "point" ? flat(one).reduce((n, p, i, l) => (i ? n + G.dist(p, l[i - 1]) : 0), 0) : 0;
  const state = !d.geos.length ? null : s && !s.ok ? ["bad", `${s.clashes.length === 1 ? "Some rules cannot" : `${s.clashes.length} sets of rules cannot`} all hold`, "What is dashed and red clashes. Change or delete one of the rules marked below."] : s?.free === 0 ? ["good", "Fully defined", "Nothing can move by itself."] : ["free", `${s?.free ?? "?"} ${s?.free === 1 ? "way" : "ways"} left to move`, "Blue with open ends can still move. Drag it to see how."];
  return (
    <aside className="panel side sketch-side" aria-label="Sketch">
      <div className="panel-head"><h3>{title}</h3></div>
      <div className="panel-body">
        {state ? <div className="sketch-state" data-state={state[0]} role="status"><i>{state[0] === "bad" ? Icons.warn : state[0] === "good" ? Icons.check : <b />}</i><p><strong>{state[1]}</strong>{state[2]}</p></div>
          : <p className="note">Draw with the tools above, or type a letter: L for a line, REC for a rectangle, C for a circle. Rules are suggested as you go.</p>}
        {s && s.clashes.length > 0 && <ul className="sketch-list">{s.clashes.flatMap((c) => c.map((i) => rules[i]).filter(Boolean)).map((r) => row(r, isSize(r.r) ? <Amount E={E} i={r.i} /> : null))}</ul>}
        {chosen.length > 0 && <>
          <div className="card-head"><h3>{one ? KIND[one.kind] : `${chosen.length} chosen`}</h3><button className="link quiet" onClick={() => E.erase(ids)}>Delete</button></div>
          <div className="facts">
            {one && <div><dt>Name</dt><dd><Name key={one.id} E={E} id={one.id} /></dd></div>}
            {length > 0 && <div><dt>Length</dt><dd>{G.fmt(length)} mm</dd></div>}
            <div><dt>Guide line</dt><dd><Switch aria-label="Guide line" size="sm" checked={chosen.every((g) => g.guide)} onChange={() => E.guide()} /></dd></div>
          </div>
        </>}
        {sizes.length > 0 && <><div className="card-head"><h3>Sizes</h3><button className="link quiet" onClick={() => run("DIMENSION")}>Add</button></div><ul className="sketch-list">{sizes.filter((x) => !clash.has(x.i)).map((r) => row(r, <Amount E={E} i={r.i} onEdit={onEdit} />))}</ul></>}
        {list.length > 0 && <><div className="card-head"><h3>{one ? "Its rules" : "Rules"}</h3><span className="note">{list.length}</span></div><ul className="sketch-list">{shown.map((r) => row(r, null))}</ul>
          {list.length > shown.length && <button className="link quiet" onClick={() => setMore(true)}>Show all {list.length}</button>}</>}
      </div>
      <div className="panel-foot">
        {open.length > 0 && !E.ask && <div className="notice" data-level="warn">{Icons.warn}<p>{E.areas.area > 0 ? "Part of it is open and is left out: " : "The outline is open: "}{says(open[0].what)}{open[0].near ? ` ends ${G.fmt(open[0].near[1], 3)} mm from ${says(open[0].near[0])}` : " joins nothing"}{open.length > 2 ? `, and ${open.length - 2} more ends` : ""}.</p></div>}
        {f.error && <div className="notice" data-level="bad" role="alert">{Icons.warn}<p>{f.error}</p></div>}
        {!f.old && <>
          <SegmentedControl aria-label="What to make" size="sm" fullWidth value={f.shape} onChange={f.setShape} options={[{ value: "extrude", label: "Extrude" }, { value: "revolve", label: "Revolve" }, { value: "none", label: "Only draw" }]} />
          {f.shape !== "none" && <div className="facts sketch-make">
            <div><dt>As</dt><dd><Select aria-label="As" size="sm" value={f.as} onChange={f.setAs} options={[{ value: "new", label: "New part" }, ...f.parts.flatMap((p, i) => [{ value: `join ${i}`, label: `Join to ${p}` }, { value: `cut ${i}`, label: `Cut from ${p}` }])]} /></dd></div>
            {f.shape === "extrude" && f.as.startsWith("cut") && <div><dt>All the way through</dt><dd><Switch aria-label="All the way through" size="sm" checked={f.through} onChange={(e) => f.setThrough(e.target.checked)} /></dd></div>}
            {!(f.shape === "extrude" && f.as.startsWith("cut") && f.through) && <div><dt>{f.shape === "revolve" ? "Degrees" : f.as.startsWith("cut") ? "Depth" : "Height"}</dt><dd><input className="num" aria-label={f.shape === "revolve" ? "Degrees" : f.as.startsWith("cut") ? "Depth" : "Height"} value={f.amount} onChange={(e) => f.setAmount(e.target.value)} onKeyDown={(e) => { if (e.key === "Enter") f.done(); }} /></dd></div>}
          </div>}
          {f.shape === "revolve" && <p className="note">It turns about the green line, so keep the outline on one side of it.</p>}
        </>}
        <div className="sketch-ends"><Button variant="ghost" size="sm" onClick={onClose}>Cancel</Button><Button size="sm" disabled={f.busy || !d.geos.length} title="⌘↵" onClick={f.done}>{f.busy ? "Building" : f.old ? "Save the sketch" : "Finish"}</Button></div>
      </div>
    </aside>
  );
}

/** A size in the list: type a number or a formula. */
function Amount({ E, i }: { E: Sketcher; i: number; onEdit?: (i: number) => void }) {
  const r = E.doc.rules[i], now = r.sizes[0]?.text || G.fmt(r.sizes[0]?.v ?? E.solved?.sizes[i] ?? 0, 3), [text, setText] = useState(now);
  useEffect(() => setText(now), [now]);
  const put = () => { if (text.trim() && text !== now) void E.setSize(i, text).then((ok) => { if (!ok) setText(now); }); else setText(now); };
  return <input className="num" data-measures={measures(r) || undefined} aria-label={`${label(r)} of ${r.on.map(says).join(", ")}`} title={measures(r) ? "It only measures. Type a size to make it hold." : undefined} value={text} spellCheck={false} onChange={(e) => setText(e.target.value)} onFocus={(e) => e.currentTarget.select()} onBlur={put} onKeyDown={(e) => { if (e.key === "Enter") e.currentTarget.blur(); if (e.key === "Escape") { setText(now); e.stopPropagation(); } }} />;
}
function Name({ E, id }: { E: Sketcher; id: string }) {
  const [text, setText] = useState(id);
  return <input className="num" aria-label="Name" value={text} spellCheck={false} onChange={(e) => setText(e.target.value)} onBlur={() => E.rename(id, text)} onKeyDown={(e) => { if (e.key === "Enter") e.currentTarget.blur(); }} />;
}
