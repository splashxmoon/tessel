/** Where the sizes and the signs of the rules stand, and how the sketch is painted. */
import * as G from "../draft/geom.ts";
import type { P } from "../draft/geom.ts";
import { toScreen, type Eye } from "../draft/paint.ts";
import type { Sketcher } from "./engine.ts";
import { find, flat, FRAME, isSize, measures, middle, names, shape, SIZED, tips, where, type Geo, type Rule } from "./model.ts";

/** A size or a sign on the screen. */
export type Mark = { i: number; size: boolean; at: P; w: number; h: number; text: string; lines: P[][]; heads: [P, P][] };
export type Tones = { ink: string; muted: string; free: string; bad: string; hot: string; panel: string; warn: string; guide: string };

/** What a size reads on the sketch. */
export function reads(E: Sketcher, i: number): string {
  const r = E.doc.rules[i], v = r.sizes[0]?.v ?? E.solved?.sizes[i], n = v === null || v === undefined ? "?" : G.fmt(v, 3);
  const t = `${r.ask === "radius" ? "R" : r.ask === "diameter" ? "⌀" : ""}${n}${r.ask === "angle" ? "°" : ""}`;
  return measures(r) ? `(${t})` : r.sizes[0].text && !Number.isFinite(Number(r.sizes[0].text)) ? `ƒ ${t}` : t;
}

/** The lines of one dimension on the screen, and where its number goes. */
function lay(E: Sketcher, r: Rule, v: Eye, heart: P): { at: P; lines: P[][]; heads: [P, P][] } | null {
  const d = E.doc, scr = (p: P) => toScreen(v, p), g = r.on.map((n) => (n.includes(".") ? undefined : find(d, n))), put = r.at && scr(r.at);
  const span = (a: P, b: P, u: P): { at: P; lines: P[][]; heads: [P, P][] } => {
    const n = G.left(u), m = G.mid(a, b), out = G.dot(G.sub(m, heart), n) < 0 ? -1 : 1, at = put ?? G.add(m, G.mul(n, out * (24 + Math.abs(G.dot(G.sub(b, a), n)) / 2)));
    const onto = (p: P) => G.add(p, G.mul(n, G.dot(G.sub(at, p), n))), p = onto(a), q = onto(b), ext = (from: P, to: P): P[][] => { const l = G.dist(from, to), w = G.unit(G.sub(to, from)); return l < 5 ? [] : [[G.add(from, G.mul(w, 4)), G.add(to, G.mul(w, 5))]]; };
    const along = (x: P) => G.dot(G.sub(x, p), G.unit(G.sub(q, p))), l = G.dist(p, q), t = l > 1e-6 ? along(at) : 0, tight = l < 26, w = l > 1e-6 ? G.unit(G.sub(q, p)) : u;
    const ends: P[] = [t < 0 ? G.add(p, G.mul(w, t)) : tight ? G.sub(p, G.mul(w, 12)) : p, t > l ? G.add(p, G.mul(w, t)) : tight ? G.add(q, G.mul(w, 12)) : q];
    return { at, lines: [...ext(a, p), ...ext(b, q), ends], heads: tight ? [[p, w], [q, G.mul(w, -1)]] : [[p, G.mul(w, -1)], [q, w]] };
  };
  const place = (n: string, x?: Geo) => (x && x.kind !== "line" ? where(d, n) : x ? null : where(d, n));
  if (r.ask === "radius" || r.ask === "diameter") {
    const c = g[0]; if (!c) return null;
    const o = scr(c.pts[0]), s = shape(c), k = (c.kind === "arc" && s.t === "arc" ? s.r : c.r) * v.k, turn = c.kind === "arc" && s.t === "arc" ? -(s.s + G.turn(s.s, s.e) / 2) : -0.7;
    const at = put ?? G.polar(o, turn, k + 26), u = G.same(at, o) ? ([1, 0] as P) : G.unit(G.sub(at, o)), rim = G.add(o, G.mul(u, k)), back = G.sub(o, G.mul(u, k)), inner = G.dist(at, o) < k;
    return r.ask === "radius" ? { at, lines: [[o, inner ? rim : at]], heads: [[rim, inner ? u : G.mul(u, -1)]] } : { at, lines: [[back, inner ? rim : at]], heads: [[rim, u], [back, G.mul(u, -1)]] };
  }
  if (r.ask === "angle") {
    const arc = (o: P, a: number, turn: number, k: number, at: P, legs: P[][]) => { const l = Array.from({ length: 33 }, (_, i) => G.polar(o, a + (turn * i) / 32, k)), way = Math.sign(turn); return { at, lines: [...legs, l], heads: [[l[0], G.mul(G.left(G.unit(G.sub(l[0], o))), -way)], [l[32], G.mul(G.left(G.unit(G.sub(l[32], o))), way)]] as [P, P][] }; };
    if (r.on.length === 1 && g[0]?.kind === "arc") { const [c, a, b] = g[0].pts.map(scr), s = G.angle(c, a), t = -G.turn(G.angle(c, b), s), k = put ? G.dist(put, c) : G.dist(a, c) * 0.6; return arc(c, s, t, k, put ?? G.polar(c, s + t / 2, k), []); }
    const [a, b] = g; if (a?.kind !== "line" || b?.kind !== "line") return null;
    let [p, q] = [a.pts, b.pts];
    for (const i of [0, 1]) for (const j of [0, 1]) if (G.same(a.pts[i], b.pts[j], 1e-6)) { p = i ? [a.pts[1], a.pts[0]] : a.pts; q = j ? [b.pts[1], b.pts[0]] : b.pts; }
    const x = G.meet({ k: "l", a: p[0], b: p[1] }, { k: "l", a: q[0], b: q[1] }, true, true)[0]; if (!x) return null;
    const o = scr(x), s = G.angle(scr(p[0]), scr(p[1])), e = G.angle(scr(q[0]), scr(q[1])), turn = ((e - s + 3 * Math.PI) % G.TAU + G.TAU) % G.TAU - Math.PI, k = put ? Math.max(12, G.dist(put, o)) : 38, legs = [[p, s], [q, e]].flatMap(([l, w]) => { const far = Math.max(...(l as P[]).map((m) => G.dot(G.sub(scr(m), o), G.polar([0, 0], w as number, 1)))); return far < k ? [[G.polar(o, w as number, Math.max(4, far + 4)), G.polar(o, w as number, k + 5)]] : []; });
    return arc(o, s, turn, k, put ?? G.polar(o, s + turn / 2, k + 12), legs);
  }
  if (r.on.length === 1) { const l = g[0]; if (l?.kind !== "line") return null; const [a, b] = l.pts.map(scr); return span(a, b, G.same(a, b) ? [1, 0] : G.unit(G.sub(b, a))); }
  let a = place(r.on[0], g[0]), b = place(r.on[1], g[1]);
  const foot = (p: P, l: Geo): P => { const u = G.unit(G.sub(l.pts[1], l.pts[0])); return G.add(l.pts[0], G.mul(u, G.dot(G.sub(p, l.pts[0]), u))); }, axis = (n: string): P[] | null => (n === "x_axis" ? [[0, 0], [1, 0]] : n === "y_axis" ? [[0, 0], [0, 1]] : null);
  const line = (k: number) => g[k] ?? (axis(r.on[k]) ? ({ pts: axis(r.on[k])! } as Geo) : undefined);
  if (!a && !b && line(0)) a = G.mid(line(0)!.pts[0], line(0)!.pts[1]);
  if (a && !b && line(1)) b = foot(a, line(1)!); else if (b && !a && line(0)) a = foot(b, line(0)!);
  if (!a || !b) return null;
  const [p, q] = [scr(a), scr(b)];
  return span(p, q, r.ask === "distance_x" ? [1, 0] : r.ask === "distance_y" ? [0, 1] : G.same(p, q) ? [1, 0] : G.unit(G.sub(q, p)));
}

/** Everything written on the sketch, where it is now. */
export function layout(E: Sketcher, v: Eye, wide: (t: string) => number): Mark[] {
  const all = E.doc.geos.flatMap((g) => g.pts), heart = toScreen(v, all.length ? G.mul(all.reduce(G.add, [0, 0]), 1 / all.length) : [0, 0]), out: Mark[] = [], stack = new Map<string, number>();
  E.doc.rules.forEach((r, i) => {
    if (isSize(r)) { const l = lay(E, r, v, heart); if (l) { const text = reads(E, i); out.push({ i, size: true, ...l, text, w: wide(text) + 10, h: 18 }); } return; }
    if (!E.modes.marks || r.ask === "coincident" || r.ask === "on") return;
    for (const n of r.ask === "symmetric" || r.ask === "shifted" || r.ask === "turned" || r.ask === "offset" ? r.on.slice(0, 1) : r.on) {
      const g = E.geo(n), p = E.at(n); if (!g) continue;
      const whole = n === g.id && g.kind !== "point", k = stack.get(whole ? g.id : n) ?? 0; stack.set(whole ? g.id : n, k + 1);
      const m = middle(g), o = toScreen(v, whole ? m.p : p!), u: P = [m.n[0], -m.n[1]], side = whole ? (G.dot(G.sub(heart, o), u) < 0 ? -1 : 1) : 1, along = G.left(u);
      // Out of the way of the dimensions, which stand outside; a line too short for its signs has them further off.
      const at: P = whole ? G.add(G.add(o, G.mul(u, side * 13)), G.mul(along, (k % 2 ? -1 : 1) * Math.ceil(k / 2) * 17)) : [o[0] + 12 + k * 17, o[1] - 12];
      out.push({ i, size: false, at, w: 16, h: 16, text: r.ask, lines: [], heads: [] });
    }
  });
  return out;
}

const SIGN = new Map<string, Path2D>();
export function paint(g: CanvasRenderingContext2D, E: Sketcher, v: Eye, marks: Mark[], t: Tones, hover: string | null, signs: Record<string, string>) {
  const scr = (p: P) => toScreen(v, p), path = (l: P[], shut = false) => { g.beginPath(); l.forEach((p, i) => (i ? g.lineTo(...scr(p)) : g.moveTo(...scr(p)))); if (shut) g.closePath(); };
  if (E.areas.shape.length) { g.beginPath(); for (const l of E.areas.shape) { l.forEach((p, i) => (i ? g.lineTo(...scr(p)) : g.moveTo(...scr(p)))); g.closePath(); } g.fillStyle = t.hot; g.globalAlpha = 0.09; g.fill("evenodd"); g.globalAlpha = 1; }
  g.lineCap = "butt"; g.lineJoin = "round";
  const s = E.solved;
  for (const x of FRAME) {
    const on = E.sel.has(x.id), hot = on || hover === x.id;
    if (x.kind === "line") { if (hot) { path(x.pts); g.strokeStyle = t.hot; g.globalAlpha = on ? 0.42 : 0.22; g.lineWidth = 7; g.stroke(); g.globalAlpha = 1; } continue; }
    const q = scr(x.pts[0]); g.beginPath(); g.arc(q[0], q[1], hot ? 5 : 2.6, 0, 7); g.fillStyle = hot ? t.hot : t.muted; g.fill();
  }
  E.doc.geos.forEach((x, i) => {
    const k = s?.states[i] ?? "free", col = k === "clash" ? t.bad : k === "settled" ? t.ink : t.free, on = E.sel.has(x.id), warm = hover === x.id;
    if (x.kind !== "point") {
      const l = flat(x), shut = x.kind === "circle" || x.kind === "ellipse" || x.closed;
      if (on || warm) { path(l, shut); g.strokeStyle = t.hot; g.globalAlpha = on ? 0.42 : 0.22; g.lineWidth = 7; g.stroke(); g.globalAlpha = 1; }
      path(l, shut); g.strokeStyle = col; g.lineWidth = x.guide ? 1.1 : k === "settled" ? 2 : k === "clash" ? 2.2 : 1.4; g.setLineDash(k === "clash" ? [6, 4] : x.guide ? [10, 4, 2, 4] : []); g.stroke(); g.setLineDash([]);
      if (k === "clash") { const m = scr(middle(x).p); g.beginPath(); g.arc(m[0], m[1], 7.5, 0, 7); g.fillStyle = t.bad; g.fill(); g.fillStyle = t.panel; g.font = "700 11px Inter, -apple-system, sans-serif"; g.textAlign = "center"; g.textBaseline = "middle"; g.fillText("!", m[0], m[1] + 0.5); }
    }
    // Ends: filled when they cannot move, hollow while they can.
    names(x).forEach((n, j) => {
      const q = scr(x.pts[j]), fast = s?.points[i]?.[j], end = tips(x).includes(n), hot = E.sel.has(n) || hover === n, r = hot ? 5 : x.kind === "point" ? 4 : end ? 3.2 : 2.6;
      if (!end && !hot && x.kind !== "point" && x.kind !== "spline" && x.kind !== "ellipse") { g.strokeStyle = fast ? t.ink : t.free; g.lineWidth = 1.2; g.globalAlpha = 0.8; g.beginPath(); g.moveTo(q[0] - 4, q[1]); g.lineTo(q[0] + 4, q[1]); g.moveTo(q[0], q[1] - 4); g.lineTo(q[0], q[1] + 4); g.stroke(); g.globalAlpha = 1; return; }
      g.beginPath(); g.arc(q[0], q[1], r, 0, 7); g.fillStyle = hot ? t.hot : fast ? (k === "clash" ? t.bad : t.ink) : t.panel; g.fill(); g.strokeStyle = hot ? t.hot : k === "clash" ? t.bad : fast ? t.ink : t.free; g.lineWidth = 1.4; g.stroke();
    });
  });
  // Where the outline is open.
  if (!E.ask && !E.dragging) for (const o of E.areas.open) { const q = scr(o.at); g.beginPath(); g.arc(q[0], q[1], 8, 0, 7); g.strokeStyle = t.warn; g.lineWidth = 1.8; g.setLineDash([3, 2.5]); g.stroke(); g.setLineDash([]); }
  const clash = new Set(s?.clashes.flat() ?? []);
  g.textBaseline = "middle"; g.textAlign = "center";
  for (const m of marks) {
    const r = E.doc.rules[m.i]; if (!r) continue;
    const id = `#${m.i}`, on = E.sel.has(id), warm = hover === id, bad = clash.has(m.i), col = bad ? t.bad : on || warm ? t.hot : SIZED.has(r.ask) && !measures(r) ? t.ink : t.muted;
    if (m.size) {
      g.strokeStyle = col; g.fillStyle = col; g.lineWidth = 1; g.globalAlpha = bad || on || warm ? 1 : 0.62; if (bad) g.setLineDash([5, 3]);
      for (const l of m.lines) { g.beginPath(); l.forEach((p, i) => (i ? g.lineTo(...p) : g.moveTo(...p))); g.stroke(); }
      g.setLineDash([]); for (const [p, u] of m.heads) { const n = G.left(u); g.beginPath(); g.moveTo(...p); g.lineTo(p[0] - u[0] * 8 + n[0] * 2.6, p[1] - u[1] * 8 + n[1] * 2.6); g.lineTo(p[0] - u[0] * 8 - n[0] * 2.6, p[1] - u[1] * 8 - n[1] * 2.6); g.fill(); }
      g.globalAlpha = 1; g.fillStyle = t.panel; round(g, m.at[0] - m.w / 2, m.at[1] - m.h / 2, m.w, m.h, 5); g.fill(); if (on || bad) { g.lineWidth = 1.2; g.stroke(); }
      g.fillStyle = col; g.font = `${bad ? 700 : 500} 12px Inter, -apple-system, sans-serif`; if (E.editing !== m.i) g.fillText(m.text, m.at[0], m.at[1] + 0.5);
      continue;
    }
    round(g, m.at[0] - 8, m.at[1] - 8, 16, 16, 4.5); g.fillStyle = t.panel; g.globalAlpha = 0.92; g.fill(); g.globalAlpha = 1; if (on || warm || bad) { g.strokeStyle = col; g.lineWidth = 1.2; g.stroke(); }
    let p = SIGN.get(m.text); if (!p) SIGN.set(m.text, (p = new Path2D(signs[m.text] ?? "")));
    g.save(); g.translate(m.at[0] - 6, m.at[1] - 6); g.scale(0.5, 0.5); g.strokeStyle = col; g.lineWidth = 2.8; g.lineCap = "round"; g.stroke(p); g.restore();
  }
}
const round = (g: CanvasRenderingContext2D, x: number, y: number, w: number, h: number, r: number) => { g.beginPath(); g.roundRect(x, y, w, h, r); };
/** The mark under the pointer; the last painted is on top. */
export const markAt = (l: Mark[], p: P) => l.findLast((m) => Math.abs(p[0] - m.at[0]) <= m.w / 2 + 2 && Math.abs(p[1] - m.at[1]) <= m.h / 2 + 2);
