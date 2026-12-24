import { Button } from "@/components/ui/button";
import { SegmentedControl } from "@/components/ui/segmented-control";
import { Select } from "@/components/ui/select";
import { Switch } from "@/components/ui/switch";
import type { Vec3 } from "@/lib/api";
import { FILMS, figure, heldBack, safetyText, safetyWords, type HeatSetup, type Turns } from "@/lib/sim";
import { stressStore } from "@/lib/stressview";
import { Icons } from "./icons";
import { Section } from "./Section";
import { Chart, Field, Notice, Withheld } from "./SimParts";
import { Slider } from "./Slider";

/** The other things the Stress tab works out for a part, as the core reports them. */
export type Modes = { hz: number[]; notes: string[]; withheld: string[]; seconds: number };
export type Campbell = { rpm: number[]; /** [speed][mode] */ hz: number[][]; crossings: { mode: number; order: number; rpm: number; hz: number }[]; notes: string[]; withheld: string[]; seconds: number };
export type Buckling = { factor: number; notes: string[]; withheld: string[]; seconds: number };
export type HeatReport = { max_c: number; max_at: Vec3; min_c: number; in_w: number; out_w: number; history: [number, number, number, number][]; settled: boolean; seconds: number; notes: string[]; withheld: string[]; parts: number[]; what: string; material: string; /** Followed for so long, or until nothing changes. */ after_s: number | null };
type About = { parts: number[]; what: string; material: string; careful: string[]; /** How far the furthest spot of each shape is drawn. */ most: number[] };
export type Shaken = About & { modes: Modes; spin: Campbell | null };
export type Folded = About & { buckling: Buckling };

/** What warms the part and what cools it. */
export function HeatInputs({ heat: h, picking, off }: { heat: HeatSetup; picking: string | null; off: boolean }) {
  const set = stressStore.warm, spot = (x: HeatSetup["spots"][number], v: number) => set({ spots: h.spots.map((y) => (y === x ? { ...x, value: v } : y)) });
  const pick = (k: "warm" | "kept", name: string) => <Button variant="secondary" size="sm" icon={Icons.face} aria-pressed={picking === k} disabled={off} onClick={() => stressStore.pick(picking === k ? null : k)}>{picking === k ? "Never mind" : name}</Button>;
  return <>
    <Field label="Warmed by">
      <Slider label="Heat made all through it" unit="W" value={h.watts} min={0} max={h.watts > 100 ? 2000 : 100} step={0.5} onCommit={(v) => set({ watts: v })} />
      {h.spots.map((x, i) => (
        <div className="push" key={x.id}>
          <div className="pick"><i data-kind={x.kind === "watts" ? "push" : "hold"} /><span>{x.kind === "watts" ? "Heat into" : "Kept at a temperature:"} face {i + 1}<small>{figure(x.area)} mm²</small></span><button type="button" className="link quiet" aria-label={`Remove face ${i + 1}`} onClick={() => set({ spots: h.spots.filter((y) => y !== x) })}>Remove</button></div>
          {x.kind === "watts" ? <Slider label="Heat" unit="W" value={x.value} min={0.5} max={x.value > 100 ? 2000 : 100} step={0.5} onCommit={(v) => spot(x, v)} /> : <Slider label="Temperature" unit="°C" value={x.value} min={-40} max={x.value > 200 ? 1200 : 200} step={1} onCommit={(v) => spot(x, v)} />}
        </div>
      ))}
      {pick("warm", "Put heat into a face")}{pick("kept", "Keep a face at a temperature")}
      {(picking === "warm" || picking === "kept") && <p className="note small" role="status">Click the face on the part.</p>}
    </Field>
    <Field label="Cooled by" hint={h.air === "none" ? undefined : `Taken as ${FILMS[h.air].toLocaleString("en")} W for each square metre and degree. The real figure is easily a third more or less, so allow for that.`}>
      <SegmentedControl aria-label="Cooled by" size="sm" fullWidth value={h.air} onChange={(air) => set({ air })} options={[{ value: "still", label: "Still air" }, { value: "fan", label: "A fan" }, { value: "water", label: "Water" }, { value: "none", label: "Nothing" }]} />
      <Slider label="Everything round it is at" unit="°C" value={h.around} min={-40} max={200} step={1} onCommit={(v) => set({ around: v })} />
      <Switch size="sm" placement="end" label="It glows its heat away too" description="Painted, plastic or rusty. Shiny metal hardly does" checked={h.dull} onChange={(e) => set({ dull: e.target.checked })} />
    </Field>
    <Field label="How long">
      <Switch size="sm" placement="end" label="Stop after some time" description={h.minutes === null ? "Off: how warm it ends up when nothing changes any more" : "It starts as warm as what is round it"} checked={h.minutes !== null} onChange={(e) => set({ minutes: e.target.checked ? 10 : null })} />
      {h.minutes !== null && <Slider label="After" unit="min" value={h.minutes} min={0.5} max={h.minutes > 60 ? 600 : 60} step={0.5} onCommit={(v) => set({ minutes: v })} />}
    </Field>
  </>;
}

/** Whether the part turns as it runs, for the speeds that set it ringing. */
export function TurnInputs({ turns: t }: { turns: Turns | null }) {
  const to = (v: Partial<Turns>) => stressStore.turn({ ...t!, ...v });
  return (
    <Field label="As it runs">
      <Switch size="sm" placement="end" label="It turns" description="Also find which turning speeds set it ringing. Takes longer" checked={!!t} onChange={(e) => stressStore.turn(e.target.checked ? { axis: "z", rpm: 3000, nudges: 0 } : null)} />
      {t && <>
        <Select label="Its shaft runs" size="sm" value={t.axis} onChange={(v) => to({ axis: v as Turns["axis"] })} options={[{ value: "x", label: "Left to right (x)" }, { value: "y", label: "Front to back (y)" }, { value: "z", label: "Up and down (z)" }]} />
        <Slider label="Fastest it runs" unit="rpm" value={t.rpm} min={100} max={t.rpm > 20000 ? 120000 : 20000} step={100} onCommit={(v) => to({ rpm: v })} />
        <Slider label="Vanes or teeth it passes in a turn" value={t.nudges} min={0} max={60} step={1} onCommit={(v) => to({ nudges: v })} />
        <p className="note small">It turns about its middle. Once and twice a turn are always looked at.</p>
      </>}
    </Field>
  );
}

const Notes = ({ of }: { of: string[] }) => <>{of.map((n) => <p key={n} className="note small">{n}</p>)}</>;

/** The speeds at which a part rings, and which turning speeds set it off. */
export function Vibration({ modes, spin, at = 0, onAt }: { modes: Modes; spin?: Campbell | null; /** Which one the view shows. */ at?: number; onAt?: (i: number) => void }) {
  const no = heldBack(modes.withheld, "hz"), noSpin = heldBack(spin?.withheld, "hz", "crossings");
  return (
    <Section id="stress-modes" title="Vibration">
      <p className="note small">A part rings at speeds of its own, like a bell. A motor or a wind that shakes it at one of them makes it swing far more than its load alone would.</p>
      {no ? <Withheld what="Ringing speeds" why={no} /> : <dl className="facts">{modes.hz.map((h, i) => <div key={i}><dt>{i ? `Number ${i + 1}` : "Lowest"}</dt><dd>{figure(h)} Hz<small>, {Math.round(h * 60).toLocaleString("en")} a minute</small></dd></div>)}</dl>}
      {!no && onAt && modes.hz.length > 1 && <Field label="Shown in the view"><SegmentedControl aria-label="Shown in the view" size="sm" fullWidth value={String(at)} onChange={(v) => onAt(+v)} options={modes.hz.map((_, i) => ({ value: String(i), label: String(i + 1) }))} /></Field>}
      <p className="note small">It says where the part rings, not how far it swings.</p>
      {spin && (noSpin ? <Withheld what="Speeds to avoid" why={noSpin} /> : <>
        <Chart lines={(spin.hz[0] ?? []).slice(0, 3).map((_, m) => ({ name: String(m + 1), points: spin.rpm.map((r, i) => [r, spin.hz[i][m]] as [number, number]) }))} x="Turns a minute" y="Rings at, Hz" zero />
        {spin.crossings.length ? <Notice level="warn">Avoid running for long near {[...new Set(spin.crossings.map((c) => Math.round(c.rpm)))].sort((a, b) => a - b).map((r) => r.toLocaleString("en")).join(", ")} rpm, where its own turning sets it ringing.</Notice> : <p className="note small">Its own turning does not set it ringing at any speed looked at.</p>}
      </>)}
      <Notes of={[...modes.notes, ...(spin?.notes ?? [])]} />
    </Section>
  );
}

/** Whether a thin part folds sideways before the material gives way. */
export function Folding({ buckling: b }: { buckling: Buckling }) {
  const no = heldBack(b.withheld, "factor"), words = safetyWords(b.factor);
  return (
    <Section id="stress-fold" title="Folding sideways">
      {no ? <Withheld what="Folding load" why={no} /> : <div className="pull"><b data-level={words.level}>{b.factor >= 1 ? "It stays straight" : "It folds"}</b><p>{b.factor >= 1 ? `It would take ${safetyText(b.factor)} times this load to fold it.` : `It folds at ${Math.round(b.factor * 100)}% of this load.`} A thin part can fold, like a ruler pressed on its ends, long before the material itself gives way. Real parts are never quite straight and fold sooner.</p></div>}
      <Notes of={b.notes} />
    </Section>
  );
}

/** How hot the part gets, and the heat that goes through it. */
export function HeatResult({ heat: h, asked }: { heat: HeatReport; /** The heat that was to go in, W. */ asked?: number }) {
  const row = (name: string, key: "max_c" | "min_c" | "in_w" | "out_w", unit: string) => { const no = heldBack(h.withheld, key); return <div><dt>{name}</dt>{no ? <dd data-warn title={no}>Withheld</dd> : <dd>{figure(h[key])} {unit}</dd>}</div>; };
  const why = [...new Set(h.withheld.map((w) => w.slice(w.indexOf(": ") + 2)))];
  return (
    <Section id="heat-result" title="Heat">
      <dl className="facts">{row("Hottest", "max_c", "°C")}{row("Coolest", "min_c", "°C")}{row("Heat put in", "in_w", "W")}{row("Heat given off", "out_w", "W")}</dl>
      {why.map((w) => <p key={w} className="note small">Withheld: {w}</p>)}
      <p className="note small">{h.after_s ? `After ${figure(h.after_s / 60)} minutes.` : "Once nothing changes any more."} The white dot marks the hottest spot.</p>
      {!!asked && !heldBack(h.withheld, "in_w") && Math.abs(h.in_w / asked - 1) > 0.1 && <Notice level="warn">{figure(h.in_w)} W went in, where {figure(asked)} W was asked for: the box round a chosen face takes in other faces too, or misses some of it.</Notice>}
      {!h.settled && <Notice level="warn">It was still warming or cooling at the end, so these are not its last temperatures.</Notice>}
      {!heldBack(h.withheld, "max_c") && h.history.length > 1 && <Chart lines={[{ name: "Hottest", points: h.history.map((p) => [p[0], p[3]]) }]} x="Seconds" y="Hottest spot, °C" />}
      <Notes of={h.notes} />
    </Section>
  );
}
