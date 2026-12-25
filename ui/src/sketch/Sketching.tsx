/** A sketch from start to finish: choose where it lies, draw it, and put it in the script. */
import { useEffect, useRef, useState } from "react";
import { Button } from "@/components/ui/button";
import { Dialog } from "@/components/ui/dialog";
import { bin, call } from "@/lib/api";
import type { Spot } from "@/lib/spots";
import { num } from "@/lib/edits";
import { crossing, edges, pieces } from "./edges.ts";
import { said, Sketcher } from "./engine.ts";
import type { Doc, G3, Plane, Solver } from "./model.ts";
import type { Shape } from "./Panel";
import { fresh, put, spot, type Make, type Where } from "./place.ts";
import { SketchView } from "./SketchView";

/** An open sketch. Kept by the app, so going to another workspace and back loses nothing. */
export type Session = { engine: Sketcher; where: Where; title: string; plane: Plane };
type Found = { name: string; line: number; stmt: number; start: number; end: number; why: string | null };
type Props = {
  session: Session | null; setSession: (s: Session) => void;
  script: string; names: string[]; /** How far the model reaches, for a cut right through it. */ reach: number;
  /** The flat face that is chosen, if one is. */
  face: Spot | null; locked: boolean; dark: boolean; inset: { left: number; right: number };
  onChange: (src: string, label: string, pick?: string[]) => void; onClose: () => void; onDraw: (n: number) => void; say: (t: string, bad?: boolean) => void;
};
const ask = <T,>(what: string, more: object = {}) => call<T>("sketch", { do: what, ...more });
const solver = (before: () => string): Solver => ({
  solve: (d) => ask("solve", { geos: d.geos, rules: d.rules }),
  drag: (d, pulls) => ask("drag", { geos: d.geos, rules: d.rules, pulls }),
  value: (text, params) => ask("value", { before: `${before()}\n${params.join("\n")}`, text }),
});
const PLANES = [["top", "Top", "Looking down: x to the right, y away"], ["front", "Front", "Upright, facing you: x to the right, z up"], ["right", "Right", "Upright, facing right: y to the right, z up"]] as const;
const r6 = (n: number) => { const v = Math.round(n * 1e6) / 1e6; return Math.abs(v - Math.round(v)) < 2e-5 ? Math.round(v) : v; };

export function Sketching(p: Props) {
  const [found, setFound] = useState<Found[]>([]), [busy, setBusy] = useState(false), [error, setError] = useState<string | null>(null);
  const [shape, setShape] = useState<Shape>("extrude"), [amount, setAmount] = useState("10"), [as, setAs] = useState("new"), [through, setThrough] = useState(true);
  const script = useRef(p.script), started = useRef(false), on = useRef(true); script.current = p.script;
  useEffect(() => { on.current = true; return () => { on.current = false; }; }, []);
  const fail = (e: unknown) => p.say(said(e), true);

  const begin = async (where: Where, title: string, plane: Plane, doc?: Doc) => {
    const at = spot(p.script, p.names, where), stmt = where.call === null ? at : (found.find((f) => f.start === at)?.stmt ?? at), before = p.script.slice(0, stmt);
    const engine = new Sketcher(solver(() => before), doc);
    p.setSession({ engine, where, title, plane });
    if (where.part !== null && where.call === null) { setAs(`cut ${where.part}`); setAmount("5"); }
    try { const mesh = await bin("mesh"); engine.edges = edges(pieces(mesh), plane); engine.cuts = edges(crossing(mesh, plane), plane); engine.changed(); } catch { /* nothing is built yet */ }
  };
  const onPlane = (name: string, label: string) => void ask<Plane>("plane", { name }).then((plane) => begin({ name: fresh(p.script), call: null, plane: `"${name}"`, part: null }, `Sketch on ${label.toLowerCase()}`, plane)).catch(fail);
  const onFace = (s: Spot) => {
    const n = s.n.map(r6) as G3, d = s.p[0] * n[0] + s.p[1] * n[1] + s.p[2] * n[2], at = n.map((v) => r6(v * d)) as G3;
    void ask<Plane>("plane", { at, n }).then((plane) => begin({ name: fresh(p.script), call: null, plane: `[${at.map((v) => +num(v)).join(", ")}], [${n.join(", ")}]`, part: s.part }, `Sketch on ${p.names[s.part] ?? "a face"}`, plane)).catch(fail);
  };
  const change = (f: Found) => void ask<Doc & { plane: Plane }>("open", { before: p.script.slice(0, f.stmt), call: p.script.slice(f.start, f.end) })
    .then((d) => begin({ name: f.name, call: p.script.slice(f.start, f.end), plane: "", part: null }, f.name || "Sketch", d.plane, { geos: d.geos, rules: d.rules, params: [] })).catch(fail);

  useEffect(() => {
    if (p.session || started.current) return;
    started.current = true;
    if (p.face) onFace(p.face); else void ask<Found[]>("list", { script: p.script }).then(setFound).catch(fail);
  }, []); // eslint-disable-line

  const s = p.session;
  const done = async () => {
    if (!s || busy) return;
    if (p.locked) return setError("The agent is working on the model. Finish the sketch when it is done.");
    setBusy(true); setError(null);
    try {
      await s.engine.ready;
      const { doc, solved, areas } = s.engine;
      if (solved && !solved.ok) throw new Error("Some rules clash. Change or delete one of them first.");
      if (!areas.area && (shape !== "none" || s.where.call !== null)) throw new Error(areas.open.length ? "The outline is open. Close it where it is circled." : "Nothing closes off an area yet.");
      const make: Make = shape === "none" ? { shape } : { shape, amount, as: as.split(" ")[0] as "new" | "join" | "cut", part: +(as.split(" ")[1] ?? 0), ...(shape === "extrude" && as.startsWith("cut") && through ? { through: Math.ceil(p.reach) + 1 } : {}) };
      if (make.shape !== "none" && !make.through) { const v = (await s.engine.amount(amount)).size.v; if (!v) throw new Error("Give it a size that is not zero."); }
      const text = await ask<string>("write", { old: s.where.call, plane: s.where.plane, geos: doc.geos, rules: doc.rules });
      const r = put(script.current, p.names, s.where, text, doc.params, make);
      if ("why" in r) throw new Error(r.why);
      // Built once to be sure, so a sketch is never lost to a mistake.
      try { await call("try", { script: r.src }); } catch (e) { if (said(e) !== "Superseded") throw new Error(`That cannot be built: ${said(e)}`); }
      if (on.current) p.onChange(r.src, r.label, r.pick);
    } catch (e) { if (on.current) setError(said(e)); } finally { if (on.current) setBusy(false); }
  };
  const [sure, setSure] = useState(false);
  const close = () => { if (s?.engine.canUndo) setSure(true); else p.onClose(); };

  if (!s) return p.face ? null : (
    <Dialog open onOpenChange={(o) => { if (!o) p.onClose(); }} title="Sketch" size="md" description="Choose where to draw. To draw on the part itself, choose one of its flat faces first and then start a sketch.">
      <ul className="sketch-start">
        {PLANES.map(([n, label, about]) => <li key={n}><button onClick={() => onPlane(n, label)}><PlaneArt which={n} /><span>{label}<small>{about}</small></span></button></li>)}
      </ul>
      {found.length > 0 && <><h3>Change a sketch</h3><ul className="sketch-start" data-old>{found.map((f) => <li key={f.start}><button disabled={!!f.why} onClick={() => change(f)}><span>{f.name || `The sketch on line ${f.line}`}<small>{f.why ?? `Line ${f.line} of the script`}</small></span></button></li>)}</ul></>}
    </Dialog>
  );
  return <>
    <SketchView engine={s.engine} dark={p.dark} inset={p.inset} title={s.title} onClose={close} onDraw={p.onDraw}
      finish={{ old: s.where.call !== null, shape, setShape: (x) => { setShape(x); setAmount(x === "revolve" ? "360" : "10"); }, amount, setAmount, as, setAs, parts: p.names, through, setThrough, busy, error, done: () => void done() }} />
    <Dialog open={sure} onOpenChange={setSure} title="Leave without saving?" size="sm" description="What you drew since you opened this sketch goes away." footer={<><Button variant="ghost" onClick={() => setSure(false)}>Keep drawing</Button><Button onClick={() => { setSure(false); p.onClose(); }}>Leave</Button></>} />
  </>;
}
function PlaneArt({ which }: { which: "top" | "front" | "right" }) {
  const face = { top: "m16 5 11 6-11 6-11-6z", front: "M5 11l11 6v11L5 22z", right: "M27 11l-11 6v11l11-6z" }[which];
  return <svg width="32" height="32" viewBox="0 0 32 32" fill="none" stroke="currentColor" strokeWidth="1.3" strokeLinejoin="round" aria-hidden="true"><path d={face} className="sketch-face" /><path d="m16 5 11 6v11l-11 6-11-6V11zM5 11l11 6 11-6M16 17v11" /></svg>;
}
