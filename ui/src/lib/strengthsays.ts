/** What came out of a stress check, in words: what to change, how long it
 *  lasts, what is read at a point or along a line, and load cases side by
 *  side. No drawing here, so all of it runs under the tests. */
import type { Vec3 } from "./api";
import type { Grid } from "./flowmath";
import { figure, heldBack, safetyText, safetyWords, type StressSetup, type StressState } from "./sim.ts";
import { len, sub, along } from "./strength.ts";

export const wayUp = (v: Vec3) => (["x", "y", "z"] as const)[v.findIndex((k) => Math.abs(k) > 0.5)] ?? "z";
/** A length where the person reads it. */
export const long = (mm: number, inches: boolean) => (inches ? `${(mm / 25.4).toFixed(Math.abs(mm) < 2.54 ? 4 : 3)} in` : `${+mm.toFixed(Math.abs(mm) < 1 ? 2 : 1)} mm`).replace("-", "−");
export const place = (p: readonly number[], inches = false) => `${p.map((v) => (inches ? +(v / 25.4).toFixed(2) : +v.toFixed(1)) + 0).join(", ").replaceAll("-", "−")} ${inches ? "in" : "mm"}`;
/** How many times, in words a person uses. */
export function often(n: number | null): string {
  if (n === null) return "without end";
  if (n >= 1e9) return "over a billion times";
  const [k, word] = n >= 1e6 ? [1e6, " million"] : n >= 1e4 ? [1e3, ",000"] : [1, ""], v = n / k, two = v >= 100 ? Math.round(v / 10) * 10 : v >= 10 ? Math.round(v) : +v.toPrecision(2);
  return `${word === ",000" ? Math.round(v) : k === 1 ? Math.round(n).toLocaleString("en") : two}${word} times`;
}
/** From the low end of a band to the high one, as one phrase. */
export const band = ([a, b]: [number | null, number | null]) => (a === null ? "far more often than there are figures for" : b === null ? `at least ${often(a)}, and maybe without end` : often(a) === often(b) ? `about ${often(a)}` : `between ${often(a).replace(/ times$/, "")} and ${often(b)}`);

export type Tip = { level: "bad" | "warn" | "good"; text: string; /** Something the panel can do about it. */ act?: { up: "x" | "y" | "z" } | { detail: "fine" } };
/** What to change, the most pressing first. It only says what the answer supports. */
export function tips(st: Pick<StressState, "report" | "withheld" | "settings">, inches = false): Tip[] {
  const r = st.report, out: Tip[] = [];
  if (!r || heldBack(st.withheld, "all") || !r.settled) return out;
  const m = r.more, held = heldBack(st.withheld, "safety"), safety = held ? m?.clear?.safety ?? null : r.safety, at = held ? m?.clear?.at : r.max_stress_at;
  if (heldBack(st.withheld, "max_move_mm") && !m?.clear) return out;
  if (m?.corner && held) out.push({ level: "warn", text: `Round off the sharp inside corner at ${place(m.corner.at, inches)}. A larger rounding lowers the stress there, and then it can be told.` });
  if (safety !== null && at && safety < 1.5) out.push({ level: safety < 1 ? "bad" : "warn", text: `Add material round ${place(at, inches)}, where it is worked hardest. Where it bends, twice the thickness brings the stress down to a quarter.` });
  m?.screws.forEach((w, i) => { if (w.safety < 1.2) out.push({ level: w.safety < 1 ? "bad" : "warn", text: `Screw ${i + 1} (${w.size}) is worked to ${Math.round(100 / w.safety)}% of what it is tested to. Take a larger one, a stronger class, or more of them.` }); });
  m?.joints.forEach((j) => {
    if (j.fit !== "touch") return;
    if (j.closed < 0.5) out.push({ level: "warn", text: `${j.a} and ${j.b} come apart over ${Math.round((1 - j.closed) * 100)}% of the face where they meet. Tighten the screws, or put one nearer to where it opens.` });
    if (j.sliding > 0.5 && j.along_n > 0.8 * j.friction * Math.max(0, j.press_n)) out.push({ level: "warn", text: `${j.a} and ${j.b} slide on each other. Tighten the screws, or add a pin.` });
  });
  if (m?.print) {
    const now = m.print, best = now.ways[0], up = best && wayUp(best.up), asked = (st.settings as { print?: { up?: Vec3 } } | null)?.print?.up;
    if (best && (!asked || wayUp(asked) !== up) && best.safety[0] > 1.1 * now.safety[0]) out.push({ level: "warn", text: `Print it with ${up} pointing up: its safety factor, at worst, goes from ${safetyText(now.safety[0])} to ${safetyText(best.safety[0])}.`, act: { up } });
  }
  if (m?.life && m.life.enough !== "yes") out.push({ level: m.life.enough === "no" ? "bad" : "warn", text: `${m.life.enough === "no" ? "It cracks before" : "It may crack before"} the load has come ${often(m.life.wanted)}. Halving the stress at ${place(m.life.at, inches)} makes it last many times longer.` });
  const rough = r.stress_error ?? 0;
  if (rough > 8 && (st.settings?.detail ?? "") !== "fine") out.push({ level: "warn", text: `The stress still changes by up to ${Math.round(rough)}% with finer cells. Check it once more in fine detail.`, act: { detail: "fine" } });
  if (!out.length && safety !== null && safety >= 3) out.push({ level: "good", text: "Nothing needs to change. It could be thinner or lighter and still hold." });
  if (!out.length && safety !== null) out.push({ level: "good", text: "Nothing has to change for a steady load that you know well. For shocks, or where someone could be hurt, aim for a safety factor of 3 or more." });
  return out.slice(0, 5);
}

/** The one line on top. A part that takes the load once but cracks when it comes
 *  back, or whose screw gives first, must not read as holding. */
export function verdict(st: Pick<StressState, "report" | "withheld">, safety: number, off: boolean): { level: "bad" | "warn" | "good"; title: string } {
  const w = safetyWords(safety), m = st.report?.more, screw = m?.screws.findIndex((s) => s.safety < 1) ?? -1;
  if (w.level === "bad") return w;
  if (screw >= 0) return { level: "bad", title: `The parts hold, screw ${screw + 1} does not` };
  if (m?.life?.enough === "no") return { level: "bad", title: `It holds once, not ${often(m.life.wanted)}` };
  if (m?.life?.enough === "maybe") return { level: "warn", title: `It holds once, maybe not ${often(m.life.wanted)}` };
  return { level: w.level, title: off ? `${w.title}, away from sharp spots` : w.title };
}

/** Percent, with a floor: three grids that agree by luck prove no more than that. */
export const within = (e: number | null | undefined) => (e === null || e === undefined ? null : e < 1 ? "1%" : `${e < 10 ? +e.toFixed(1) : Math.round(e)}%`);

// ---- Values in between ----

export type Read = { stress: number; move: number };
/** What the answer says at a point: in between the cells round it that have material. Null in the open. */
export function readAt(g: Grid, p: Vec3): Read | null {
  const at = p.map((v, k) => (v - g.origin[k]) / g.cell), lo = at.map(Math.floor);
  let all = 0, stress = 0;
  const move = [0, 0, 0];
  for (let i = 0; i < 8; i++) {
    const c = [lo[0] + (i & 1), lo[1] + ((i >> 1) & 1), lo[2] + (i >> 2)];
    if (c.some((v, k) => v < 0 || v >= g.dims[k])) continue;
    const n = ((c[2] * g.dims[1] + c[1]) * g.dims[0] + c[0]) * 4, w = c.reduce((a, v, k) => a * (1 - Math.abs(at[k] - v)), 1);
    if (w < 1e-9 || !(g.data[n] || g.data[n + 1] || g.data[n + 2] || g.data[n + 3])) continue;
    all += w; stress += w * g.data[n + 3];
    for (let k = 0; k < 3; k++) move[k] += w * g.data[n + k];
  }
  return all > 0.05 ? { stress: stress / all, move: Math.hypot(...move) / all } : null;
}
/** Along a straight line, evenly: how far along, mm, and what is read there. */
export function readLine(g: Grid, a: Vec3, b: Vec3, n = 80): { mm: number; at: Read | null }[] {
  const d = sub(b, a), l = len(d);
  return Array.from({ length: n + 1 }, (_, i) => ({ mm: (l * i) / n, at: readAt(g, along(a, d, i / n)) }));
}

/** Which places the stress may be told at when the highest is withheld: those off
 *  every hold, push and sharp corner, as far as the clear figure was read, and no
 *  higher than it. Without that figure, nowhere. */
export function trusted(st: Pick<StressState, "report" | "withheld" | "settings">, g: Grid): (p: Vec3, v: Read) => boolean {
  if (!heldBack(st.withheld, "max_stress_mpa")) return () => true;
  const m = st.report?.more, c = m?.clear;
  if (!c || heldBack(st.withheld, "all")) return () => false;
  type Spot = { lo?: Vec3; hi?: Vec3; at?: Vec3; spread_mm?: number };
  const all = [...(st.settings?.holds ?? []), ...(st.settings?.loads ?? [])] as (string | Record<string, Spot>)[];
  const spots = all.flatMap((h) => (typeof h === "string" ? [] : Object.values(h))), bottom = all.includes("Floor") ? lowest(g) : -Infinity;
  return (p, v) => v.stress <= c.stress_mpa * 1.001 && p[2] - bottom > c.off_mm && !(m.corner && len(sub(p, m.corner.at)) < c.off_mm) && !spots.some((s) =>
    s.lo && s.hi ? Math.hypot(...p.map((x, k) => Math.max(s.lo![k] - x, 0, x - s.hi![k]))) < c.off_mm : !!s.at && len(sub(p, s.at)) < c.off_mm + (s.spread_mm ?? 0));
}
/** The height of the lowest material, mm. */
function lowest(g: Grid): number {
  const i = g.data.findIndex((v) => v !== 0);
  return i < 0 ? -Infinity : g.origin[2] + (Math.floor(i / 4 / (g.dims[0] * g.dims[1])) - 0.5) * g.cell;
}

// ---- Load cases side by side ----

export type Case = { id: number; name: string; setup: StressSetup; state: StressState; data: ArrayBuffer | null };
/** Its safety factor as it may be told: the figure itself, or the one a little way off when that was withheld. */
export function caseSafety(s: Pick<StressState, "report" | "withheld">): { value: number; off: boolean } | null {
  const r = s.report;
  if (!r) return null;
  if (!heldBack(s.withheld, "safety")) return { value: r.safety, off: false };
  return !heldBack(s.withheld, "all") && !heldBack(s.withheld, "max_move_mm") && r.more?.clear ? { value: r.more.clear.safety, off: true } : null;
}
/** The one that comes nearest to giving way, or null when one of them has no figure. */
export function hardest(cases: Pick<Case, "id" | "state">[]): number | null {
  const l = cases.map((c) => ({ id: c.id, s: caseSafety(c.state) }));
  if (l.length < 2 || l.some((c) => !c.s)) return null;
  return l.reduce((a, b) => (b.s!.value < a.s!.value ? b : a)).id;
}
/** What a case is called until the person says otherwise. */
export function caseName(s: StressSetup): string {
  const p = s.pushes[0], much = !p ? "" : p.kind === "pressure" ? `${figure(p.bar ?? 1)} bar` : p.kind === "torque" ? `${figure(p.nm ?? 1)} N m` : `${figure(p.newtons)} N`;
  const how = s.extra.print ? `, printed ${s.extra.print.up} up` : "";
  return (s.moment !== null ? `At ${s.moment.toFixed(2)} s` : p ? `${much}${s.pushes.length > 1 ? ` and ${s.pushes.length - 1} more` : ""}` : s.extra.spin ? `${figure(s.extra.spin.rpm)} rpm` : s.weight ? "Its own weight" : s.wind ? "The wind" : "Load") + how;
}
