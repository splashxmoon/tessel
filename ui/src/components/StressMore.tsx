import { figure, heldBack, safetyText, safetyWords } from "@/lib/sim";
import { Section } from "./Section";
import { Chart, Notice, Withheld } from "./SimParts";

/** What the stress module will add beside the stress itself, as agreed with it. */
export type Modes = { hz: number[]; notes: string[]; withheld: string[]; seconds: number };
export type Campbell = { rpm: number[]; /** [speed][mode] */ hz: number[][]; crossings: { mode: number; order: number; rpm: number; hz: number }[]; notes: string[]; withheld: string[]; seconds: number };
export type Buckling = { factor: number; notes: string[]; withheld: string[]; seconds: number };
export type HeatReport = { max_c: number; min_c: number; in_w: number; out_w: number; history: [number, number, number, number][]; settled: boolean; seconds: number; notes: string[]; withheld: string[] };

const Notes = ({ of }: { of: string[] }) => <>{of.map((n) => <p key={n} className="note small">{n}</p>)}</>;

/** The speeds at which a part rings, and which turning speeds set it off. */
export function Vibration({ modes, spin }: { modes: Modes; spin?: Campbell | null }) {
  const no = heldBack(modes.withheld, "hz"), noSpin = heldBack(spin?.withheld, "hz", "crossings");
  return (
    <Section id="stress-modes" title="Vibration">
      <p className="note small">A part rings at speeds of its own, like a bell. A motor or a wind that shakes it at one of them makes it swing far more than its load alone would.</p>
      {no ? <Withheld what="Ringing speeds" why={no} /> : <dl className="facts">{modes.hz.map((h, i) => <div key={i}><dt>{i ? `Number ${i + 1}` : "Lowest"}</dt><dd>{figure(h)} Hz<small>, {Math.round(h * 60).toLocaleString("en")} a minute</small></dd></div>)}</dl>}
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
export function HeatResult({ heat: h }: { heat: HeatReport }) {
  const row = (name: string, key: "max_c" | "min_c" | "in_w" | "out_w", unit: string) => { const no = heldBack(h.withheld, key); return <div><dt>{name}</dt>{no ? <dd data-warn title={no}>Withheld</dd> : <dd>{figure(h[key])} {unit}</dd>}</div>; };
  const why = [...new Set(h.withheld.map((w) => w.slice(w.indexOf(": ") + 2)))];
  return (
    <Section id="heat-result" title="Heat">
      <dl className="facts">{row("Hottest", "max_c", "°C")}{row("Coolest", "min_c", "°C")}{row("Heat put in", "in_w", "W")}{row("Heat given off", "out_w", "W")}</dl>
      {why.map((w) => <p key={w} className="note small">Withheld: {w}</p>)}
      {!h.settled && <Notice level="warn">It was still warming or cooling at the end, so these are not its last temperatures.</Notice>}
      {!heldBack(h.withheld, "max_c") && <Chart lines={[{ name: "Hottest", points: h.history.map((p) => [p[0], p[3]]) }]} x="Seconds" y="Hottest spot, °C" />}
      <Notes of={h.notes} />
    </Section>
  );
}
