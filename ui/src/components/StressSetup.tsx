import { useEffect, useState, useSyncExternalStore, type ReactNode } from "react";
import { Button } from "@/components/ui/button";
import { SegmentedControl } from "@/components/ui/segmented-control";
import { Select } from "@/components/ui/select";
import { Switch } from "@/components/ui/switch";
import type { ModelInfo, Vec3 } from "@/lib/api";
import { figure, type HoldPick, type PushPick, type Way } from "@/lib/sim";
import { GRADES, HOLDS, PRINT, PUSHES, REPEAT, SIZES, torque, usual, type Fit, type HoldKind, type PushKind, type ScrewPick } from "@/lib/strength";
import { place } from "@/lib/strengthsays";
import { stressStore } from "@/lib/stressview";
import "../stress.css";
import { Icons } from "./icons";
import { Section } from "./Section";
import { Field, weight } from "./SimParts";
import { Slider } from "./Slider";

/** What is asked of the stress check: how each face is held, what pushes on
 *  it, how the parts meet, and what else to look at. */

export type Unit = "mm" | "in";
const IN = 25.4;

/** One number, typed. Empty or odd text goes back to what it was. */
export function Num({ label, name, value, min = -Infinity, max = Infinity, digits = 3, disabled, onCommit }: { label: string; name: string; value: number; min?: number; max?: number; digits?: number; disabled?: boolean; onCommit: (v: number) => void }) {
  const said = `${+value.toFixed(digits)}`, [text, setText] = useState(said);
  useEffect(() => setText(said), [said]);
  const done = () => { const v = parseFloat(text.replace(",", ".").replace("−", "-")); if (!Number.isFinite(v)) return setText(said); const c = Math.min(max, Math.max(min, v)); setText(`${+c.toFixed(digits)}`); if (c !== value) onCommit(c); };
  return <label><input aria-label={name} value={text} inputMode="decimal" disabled={disabled} onChange={(e) => setText(e.target.value)} onBlur={done} onKeyDown={(e) => { if (e.key === "Enter") done(); if (e.key === "Escape") { e.stopPropagation(); setText(said); } }} />{label}</label>;
}
/** A number on a row of its own, with what it is before it. */
export function One({ name, unit, ...rest }: { name: string; unit: string; value: number; min?: number; max?: number; digits?: number; disabled?: boolean; onCommit: (v: number) => void }) {
  return <div className="one"><span>{name}</span><div className="trio"><Num label={unit} name={name} {...rest} /></div></div>;
}
/** x, y and z. Lengths follow the unit of the window. */
export function Trio({ name, value, unit, length, onCommit }: { name: string; value: Vec3; unit: Unit; length?: boolean; onCommit: (v: Vec3) => void }) {
  const k = length && unit === "in" ? IN : 1;
  return (
    <div className="trio" role="group" aria-label={name}>
      {(["x", "y", "z"] as const).map((a, i) => <Num key={a} label={a} name={`${name}, ${a}`} value={value[i] / k} onCommit={(v) => onCommit(value.map((o, j) => (j === i ? v * k : o)) as Vec3)} />)}
    </div>
  );
}
export function Step({ n, done, children }: { n: number; done: boolean; children: ReactNode }) {
  return <p className="stress-step" data-done={done || undefined}><b aria-label={done ? `Step ${n}, done` : `Step ${n}`}>{done ? Icons.check : n}</b>{children}</p>;
}

const WAYS: [Way, string][] = [["in", "Straight into the face"], ["out", "Straight out of the face"], ["-z", "Down (−z)"], ["+z", "Up (+z)"], ["-x", "Left (−x)"], ["+x", "Right (+x)"], ["-y", "To the front (−y)"], ["+y", "To the back (+y)"], ["own", "Another way"]];
const TURNS: [Way, string][] = [["out", "About the face's own middle"], ["+x", "About x"], ["+y", "About y"], ["+z", "About z"], ["own", "About another line"]];

type Of = { unit: Unit; off: boolean };
const middle = (h: { lo: Vec3; hi: Vec3 }) => h.lo.map((v, k) => (v + h.hi[k]) / 2);

function HeldFace({ h, i, unit, rich }: { h: HoldPick; i: number; unit: Unit; rich: boolean }) {
  const { setup: s } = stressStore.get(), kind = h.kind ?? "fixed", k = unit === "in" ? IN : 1;
  const to = (v: Partial<HoldPick>) => stressStore.set({ holds: s.holds.map((x) => (x.id === h.id ? { ...h, ...v } : x)) });
  return (
    <div className="push">
      <div className="pick"><i data-kind="hold" /><span>Face {i + 1}<small>round {place(middle(h), unit === "in")}</small></span>
        <button className="link quiet" aria-label={`Let go of face ${i + 1}`} onClick={() => stressStore.set({ holds: s.holds.filter((x) => x.id !== h.id) })}>Remove</button></div>
      {rich && <Select aria-label={`How face ${i + 1} is held`} size="sm" value={kind} onChange={(v) => to({ kind: v as HoldKind })} options={HOLDS} />}
      {rich && kind === "moved" && <><Trio name="Moved by" value={h.mm ?? [0, 0, 0]} unit={unit} length onCommit={(mm) => to({ mm })} /><p className="note small">How far this face is moved along x, y and z, in {unit === "in" ? "inches" : "mm"}. It is kept there.</p></>}
      {rich && kind === "spring" && <><One name="Gives way at" unit={unit === "in" ? "N/in" : "N/mm"} value={(h.stiff ?? 100) * k} min={1e-6} onCommit={(v) => to({ stiff: v / k })} /><p className="note small">The push that moves the whole face by one {unit === "in" ? "inch" : "millimetre"}.</p></>}
    </div>
  );
}

/** Step 1: where it is held, and how. `rich` for the stress check, which takes more than a firm hold. */
export function Holds({ unit, off, rich }: Of & { rich: boolean }) {
  const { setup: s, picking } = useSyncExternalStore(stressStore.subscribe, stressStore.get);
  return (
    <>
      <Switch size="sm" placement="end" label="The bottom" description="It stands on something, or is glued down" checked={s.floor} onChange={(e) => stressStore.set({ floor: e.target.checked })} />
      {s.holds.map((h, i) => <HeldFace key={h.id} h={h} i={i} unit={unit} rich={rich} />)}
      {!rich && s.holds.some((h) => (h.kind ?? "fixed") !== "fixed") && <p className="note small">Vibration and folding take firm holds only. Set the others back to that under Load, or remove them.</p>}
      <Button variant="secondary" size="sm" icon={Icons.face} aria-pressed={picking === "hold"} disabled={off} onClick={() => stressStore.pick(picking === "hold" ? null : "hold")}>{picking === "hold" ? "Done choosing" : "Choose a held face"}</Button>
      {picking === "hold" && <p className="note small" role="status">Click each face that is held, such as the insides of the screw holes.{rich && " Then say how each is held."}</p>}
    </>
  );
}

function Push({ p, i, unit, size, rich }: { p: PushPick; i: number; unit: Unit; size: number; rich: boolean }) {
  const { setup: s } = stressStore.get(), kind = p.kind ?? "force", k = unit === "in" ? IN : 1;
  const to = (v: Partial<PushPick>) => stressStore.set({ pushes: s.pushes.map((x) => (x.id === p.id ? { ...p, ...v } : x)) });
  const round = !p.flat && !!p.axis, kinds = PUSHES.map((o) => ({ ...o, disabled: o.value === "bearing" && !round }));
  /** What a new kind needs to begin with: a turn goes about a line, a pin across its hole. */
  const turnTo = (v: PushKind) => to({ kind: v, ...(v === "torque" ? { way: "out" as Way, ...(round ? { way: "own" as Way, own: p.axis! } : {}) } : v === "bearing" ? { way: Math.abs(p.axis?.[2] ?? 0) < 0.7 ? "-z" as Way : "-y" as Way } : v === "remote" ? { from: p.from ?? p.at, way: p.way } : kind === "torque" ? { way: "in" as Way } : {}) });
  return (
    <div className="push">
      <div className="pick"><i data-kind="push" /><span>Push {i + 1}<small>at {place(p.at, unit === "in")}</small></span><button className="link quiet" aria-label={`Remove push ${i + 1}`} onClick={() => stressStore.set({ pushes: s.pushes.filter((x) => x.id !== p.id) })}>Remove</button></div>
      {rich && p.lo && <Select aria-label={`What push ${i + 1} is`} size="sm" value={kind} onChange={(v) => turnTo(v as PushKind)} options={kinds} />}
      {kind === "pressure" ? <>
        <One name="Pressure" unit="bar" value={p.bar ?? 1} onCommit={(bar) => to({ bar })} />
        <p className="note small">{figure((p.bar ?? 1) * 0.1)} MPa, or {figure((p.bar ?? 1) * 14.504)} psi, straight into the whole face. Below zero it sucks.</p>
      </> : kind === "torque" ? <>
        <One name="Turns with" unit="N m" value={p.nm ?? 1} onCommit={(nm) => to({ nm })} />
        <Select label="About" size="sm" value={p.way} onChange={(v) => to({ way: v as Way, ...(v === "own" ? { own: p.own ?? p.axis ?? p.n } : {}) })} options={TURNS.map(([value, label]) => ({ value, label: value === "own" && round && p.own === p.axis ? "About the hole or peg itself" : label }))} />
        <p className="note small">As strong as {weight(Math.abs(p.nm ?? 1) * 10, unit)} hung on an arm of 10 cm. The arrow in the view shows which way; below zero it turns back.</p>
      </> : <>
        <Slider label="Force" unit="N" value={p.newtons} min={0.5} max={p.newtons > 5000 ? 100000 : p.newtons > 200 ? 5000 : 500} step={0.5} onCommit={(newtons) => to({ newtons })} />
        <p className="note small">Like the weight of {weight(p.newtons, unit)}.</p>
        <Select label="Which way" size="sm" value={p.way} onChange={(v) => to({ way: v as Way, ...(v === "own" ? { own: p.own ?? [0, 0, -1] } : {}) })} options={WAYS.filter(([v]) => kind !== "bearing" || (v !== "in" && v !== "out")).map(([value, label]) => ({ value, label }))} />
      </>}
      {p.way === "own" && kind !== "pressure" && <Trio name="Direction" value={p.own ?? [0, 0, -1]} unit={unit} onCommit={(own) => to({ own })} />}
      {kind === "remote" && <><Trio name="Acts at" value={p.from ?? p.at} unit={unit} length onCommit={(from) => to({ from })} /><p className="note small">Where the push is, in {unit === "in" ? "inches" : "mm"} from the middle of the model's axes. It may be far off the part.</p></>}
      {kind === "force" && <Slider label="Spread to each side" unit={unit} value={p.spread / k} min={0.5 / k} max={Math.max(5, Math.round(size / 4)) / k} step={unit === "in" ? 0.01 : 0.5} onCommit={(v) => to({ spread: v * k })} />}
    </div>
  );
}

/** Step 2: the pushes picked in the view. */
export function Pushes({ unit, off, size, rich }: Of & { size: number; rich: boolean }) {
  const { setup: s, picking } = useSyncExternalStore(stressStore.subscribe, stressStore.get);
  return (
    <>
      {s.pushes.map((p, i) => <Push key={p.id} p={p} i={i} unit={unit} size={size} rich={rich} />)}
      <Button variant="secondary" size="sm" icon={Icons.pull} aria-pressed={picking === "push"} disabled={off} onClick={() => stressStore.pick(picking === "push" ? null : "push")}>{picking === "push" ? "Never mind" : "Add a push"}</Button>
      {picking === "push" && <p className="note small" role="status">Click the spot on the part where it is pushed.{rich && " Pressure, a turning push and a pin in a hole begin the same way."}</p>}
    </>
  );
}

/** It turns: the part pulls outwards on itself. */
export function Spin({ model, unit }: { model: ModelInfo | null; unit: Unit }) {
  const { setup: s } = useSyncExternalStore(stressStore.subscribe, stressStore.get), spin = s.extra.spin, to = (v: Partial<NonNullable<typeof spin>>) => stressStore.more({ spin: { ...spin!, ...v } });
  const mid = (model ? model.min.map((v, k) => +((v + model.max[k]) / 2).toFixed(3)) : [0, 0, 0]) as Vec3;
  return (
    <>
      <Switch size="sm" placement="end" label="It spins" description="The part pulls outwards on itself as it turns" checked={!!spin} onChange={(e) => stressStore.more({ spin: e.target.checked ? { axis: "z", centre: mid, rpm: 1000 } : null })} />
      {spin && <div className="push">
        <One name="Speed" unit="rpm" value={spin.rpm} onCommit={(rpm) => to({ rpm })} />
        <SegmentedControl aria-label="Turns about" size="sm" fullWidth value={spin.axis} onChange={(axis) => to({ axis: axis as "x" })} options={["x", "y", "z"].map((value) => ({ value, label: `About ${value}` }))} />
        <Trio name="Through" value={spin.centre} unit={unit} length onCommit={(centre) => to({ centre })} />
        <p className="note small">The line it turns about goes through this point. It begins in the middle of the model.</p>
      </div>}
    </>
  );
}

const FITS: { value: Fit; label: string; description: string }[] = [
  { value: "bonded", label: "Glued or welded", description: "They never part" },
  { value: "touch", label: "Only touch", description: "They press, and may part and slide" },
  { value: "apart", label: "Nothing between them", description: "They pass through each other" },
];

function ScrewRow({ w, i, unit }: { w: ScrewPick; i: number; unit: Unit }) {
  const { setup: s } = stressStore.get(), to = (v: Partial<ScrewPick>) => stressStore.more({ screws: s.extra.screws.map((x) => (x.id === w.id ? { ...w, ...v } : x)) });
  return (
    <div className="push">
      <div className="pick"><i data-kind="hold" /><span>Screw {i + 1}<small>head at {place(w.from, unit === "in")}</small></span><button className="link quiet" aria-label={`Remove screw ${i + 1}`} onClick={() => stressStore.more({ screws: s.extra.screws.filter((x) => x.id !== w.id) })}>Remove</button></div>
      <div className="pair">
        <Select label="Size" size="sm" value={w.size} onChange={(size) => to({ size, preload: usual(size, w.grade) })} options={SIZES.map(([value]) => ({ value, label: value }))} />
      <Select label="Class" size="sm" value={w.grade} onChange={(grade) => to({ grade, preload: usual(w.size, grade) })} options={GRADES.map(([value]) => ({ value, label: value.startsWith("A") ? `${value}, stainless` : value }))} />
      </div>
      <One name="Tightened to" unit="N" value={w.preload} min={0} digits={0} onCommit={(preload) => to({ preload })} />
      <p className="note small">{w.preload > 0 ? `About ${figure(torque(w.size, w.preload))} N m on a dry screw. An oiled one needs less for the same pull.` : "Not tightened at all: it only keeps the parts from going far."}</p>
    </div>
  );
}

/** How the parts of the model meet: one piece, glued, or touching with screws. */
export function Meeting({ model, unit, off }: Of & { model: ModelInfo }) {
  const { setup: s, picking, half, hint } = useSyncExternalStore(stressStore.subscribe, stressStore.get), e = s.extra, names = model.parts.filter((p) => !p.aid).map((p) => p.name);
  const pair = (i: number, v: Partial<(typeof e.joints)[number]>) => stressStore.more({ joints: e.joints.map((j, k) => (k === i ? { ...j, ...v } : j)) });
  const free = names.flatMap((a, i) => names.slice(i + 1).map((b) => [a, b])).find(([a, b]) => !e.joints.some((j) => (j.a === a && j.b === b) || (j.a === b && j.b === a)));
  return (
    <Field label="Where the parts meet" hint={e.between === "" ? "Joined firmly wherever they touch, and all of one material." : e.between === "bonded" ? "Glued wherever they touch. Each part keeps its own material." : "They press on each other, and may come apart and slide. Each part keeps its own material."}>
      <SegmentedControl aria-label="Where the parts meet" size="sm" fullWidth value={e.between || "one"} onChange={(v) => stressStore.more({ between: v === "one" ? "" : (v as "touch") })} options={[{ value: "one", label: "One piece" }, { value: "bonded", label: "Glued" }, { value: "touch", label: "Touching" }]} />
      {e.between !== "" && <>
        {e.between === "touch" && <Slider label="Friction" value={e.friction} min={0} max={1} step={0.05} onCommit={(friction) => stressStore.more({ friction })} />}
        {e.screws.map((w, i) => <ScrewRow key={w.id} w={w} i={i} unit={unit} />)}
        <Button variant="secondary" size="sm" icon={Icons.plus} aria-pressed={picking === "screw"} disabled={off} onClick={() => stressStore.pick(picking === "screw" ? null : "screw")}>{picking === "screw" ? "Never mind" : "Add a screw"}</Button>
        {picking === "screw" && <p className="note small" role="status">{hint && <strong>{hint} </strong>}{half ? "Now click the inside of the hole it is screwed into." : "Click the inside of the hole on the side of its head."}</p>}
        {names.length > 2 && <>
          {e.joints.map((j, i) => (
            <div className="push" key={i}>
              <div className="pick"><span>One pair on its own</span><button className="link quiet" aria-label={`Remove the pair ${j.a} and ${j.b}`} onClick={() => stressStore.more({ joints: e.joints.filter((_, k) => k !== i) })}>Remove</button></div>
              <Select aria-label="First part" size="sm" value={j.a} onChange={(a) => pair(i, { a })} options={names.map((n) => ({ value: n, label: n, disabled: n === j.b }))} />
              <Select aria-label="Second part" size="sm" value={j.b} onChange={(b) => pair(i, { b })} options={names.map((n) => ({ value: n, label: n, disabled: n === j.a }))} />
              <Select aria-label="How they meet" size="sm" value={j.fit} onChange={(fit) => pair(i, { fit: fit as Fit })} options={FITS} />
              {j.fit === "touch" && <Slider label="Friction" value={j.friction} min={0} max={1} step={0.05} onCommit={(friction) => pair(i, { friction })} />}
            </div>
          ))}
          {free && <Button variant="ghost" size="sm" onClick={() => stressStore.more({ joints: [...e.joints, { a: free[0], b: free[1], fit: e.between === "touch" ? "bonded" : "touch", friction: 0.2 }] })}>One pair meets in another way</Button>}
        </>}
      </>}
    </Field>
  );
}

const TIMES: [number, string][] = [[1e3, "A thousand times"], [1e4, "Ten thousand times"], [1e5, "A hundred thousand times"], [1e6, "A million times"], [1e7, "Ten million times"]];
const FINISH = [["polished", "Polished"], ["ground", "Ground"], ["machined", "Machined"], ["rolled", "Hot rolled"], ["cast", "Cast or forged"]];

/** What most people never need: how it is printed, and loads that come and go. */
export function AlsoAsk() {
  const { setup: s } = useSyncExternalStore(stressStore.subscribe, stressStore.get), { print, repeat } = s.extra;
  const p = (v: Partial<typeof PRINT>) => stressStore.more({ print: { ...print!, ...v } }), r = (v: Partial<typeof REPEAT>) => stressStore.more({ repeat: { ...repeat!, ...v } });
  return (
    <Section id="stress-also" title="Also look at" closed summary={[print && `printed with ${print.up} up`, repeat && "a load that comes and goes"].filter(Boolean).join(", ").replace(/^./, (c) => c.toUpperCase()) || "How it is printed, and loads that come and go."}>
      <Switch size="sm" placement="end" label="How it is printed" description="Walls, infill and layers, and which way up is strongest" checked={!!print} onChange={(e) => stressStore.more({ print: e.target.checked ? PRINT : null })} />
      {print && <div className="push">
        <Field label="Points up on the bed"><SegmentedControl aria-label="Points up on the bed" size="sm" fullWidth value={print.up} onChange={(up) => p({ up: up as "z" })} options={["x", "y", "z"].map((value) => ({ value, label: value }))} /></Field>
        <Slider label="Walls" value={print.walls} min={1} max={20} step={1} onCommit={(walls) => p({ walls })} />
        <Slider label="Infill" unit="%" value={Math.round(print.infill * 100)} min={0} max={100} step={5} onCommit={(v) => p({ infill: v / 100 })} />
        <Slider label="Line width" unit="mm" value={print.line} min={0.2} max={1.2} step={0.01} onCommit={(line) => p({ line })} />
      </div>}
      <Switch size="sm" placement="end" label="The load comes and goes" description="How often it takes it before it cracks" checked={!!repeat} onChange={(e) => stressStore.more({ repeat: e.target.checked ? REPEAT : null })} />
      {repeat && <div className="push">
        <Select label="It must last" size="sm" value={`${repeat.times}`} onChange={(v) => r({ times: +v })} options={TIMES.map(([v, label]) => ({ value: `${v}`, label }))} />
        <Select label="In between" size="sm" value={`${repeat.low}`} onChange={(v) => r({ low: +v })} options={[{ value: "0", label: "The load comes off" }, { value: "-1", label: "It turns round", description: "Pushed as hard the other way" }, { value: "0.5", label: "Half of it stays on" }]} />
        <Select label="Surface" size="sm" value={repeat.finish} onChange={(finish) => r({ finish })} options={FINISH.map(([value, label]) => ({ value, label }))} hint="For metal. A rough surface cracks sooner. A print has its own figures." />
      </div>}
    </Section>
  );
}
