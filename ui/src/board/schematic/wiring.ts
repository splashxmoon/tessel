/** What is joined. `Design.nets` is the truth: the wires and labels of the diagram show it, and every edit here
    keeps the two the same. Nothing in this file draws or knows about the screen. */
import type { Design, Label, Net, P, Pin, Sheet } from "../types";
import { type Book, drawn, ends, type End, key, same } from "./symbols.ts";

export type Wire = Sheet["wires"][number];
export const pinKey = (p: Pin) => `${p.part}/${p.pin}`;
/** Names made up here. They give way to a name a person chose, without asking. */
export const isAuto = (n: string) => /^N\d+$/.test(n);
const number = (n: string) => +n.slice(1);
export function freshName(taken: Set<string>): string { let i = 1; while (taken.has(`N${i}`)) i++; taken.add(`N${i}`); return `N${i}`; }
export const names = (d: Design) => { const s = new Set(d.nets.map((n) => n.name)); for (const h of d.sheets) { for (const w of h.wires) if (w.net) s.add(w.net); for (const l of h.labels) s.add(l.text); } return s; };
export function netOf(d: Design): Map<string, string> { const m = new Map<string, string>(); for (const n of d.nets) for (const p of n.pins) m.set(pinKey(p), n.name); return m; }
export const patchSheet = (d: Design, i: number, p: Partial<Sheet>): Design => ({ ...d, sheets: d.sheets.map((s, k) => (k === i ? { ...s, ...p } : s)) });

/** Whether a point lies on the line from a to b, its ends included. */
export function on(p: P, a: P, b: P): boolean {
  const e = 0.006;
  if (p[0] < Math.min(a[0], b[0]) - e || p[0] > Math.max(a[0], b[0]) + e || p[1] < Math.min(a[1], b[1]) - e || p[1] > Math.max(a[1], b[1]) + e) return false;
  const l = Math.hypot(b[0] - a[0], b[1] - a[1]); return l < e || Math.abs((b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0])) / l < e;
}

/** Things that touch on one sheet: their places in `sheet.wires` and `sheet.labels`, and the pins. */
export type Island = { wires: number[]; labels: number[]; pins: End[] };
export function pinsOn(d: Design, book: Book, sheet: number): End[] { const l: End[] = []; for (const p of d.parts) if (p.symbol?.sheet === sheet && drawn(p)) for (const e of ends(book, p)) l.push(e); return l; }

/** Finds which segments pass through a point without looking at all of them. */
export class Segments<T> {
  private rows = new Map<number, [number, number, T][]>(); private cols = new Map<number, [number, number, T][]>(); private odd: [P, P, T][] = [];
  add(a: P, b: P, t: T) {
    const put = (m: Map<number, [number, number, T][]>, k: number, u: number, v: number) => { const l = m.get(k), x: [number, number, T] = [Math.min(u, v), Math.max(u, v), t]; if (l) l.push(x); else m.set(k, [x]); };
    if (Math.abs(a[1] - b[1]) < 0.006) put(this.rows, Math.round(a[1] * 100), a[0], b[0]); else if (Math.abs(a[0] - b[0]) < 0.006) put(this.cols, Math.round(a[0] * 100), a[1], b[1]); else this.odd.push([a, b, t]);
  }
  at(p: P, f: (t: T, /** Whether it lies along x. */ flat: boolean) => void) {
    for (const [u, v, t] of this.rows.get(Math.round(p[1] * 100)) ?? []) if (p[0] >= u - 0.006 && p[0] <= v + 0.006) f(t, true);
    for (const [u, v, t] of this.cols.get(Math.round(p[0] * 100)) ?? []) if (p[1] >= u - 0.006 && p[1] <= v + 0.006) f(t, false);
    for (const [a, b, t] of this.odd) if (on(p, a, b)) f(t, false);
  }
}

/** Two wires that only cross are not joined; an end, a corner, a pin or a label on a wire is. */
export function islands(d: Design, book: Book, sheet: number, pins = pinsOn(d, book, sheet)): Island[] {
  const s = d.sheets[sheet], W = s.wires.length, L = s.labels.length, up = Array.from({ length: W + L + pins.length }, (_, i) => i);
  const root = (i: number) => { while (up[i] !== i) i = up[i] = up[up[i]]; return i; }, join = (a: number, b: number) => { const x = root(a), y = root(b); if (x !== y) up[Math.max(x, y)] = Math.min(x, y); };
  const at = new Map<string, { p: P; i: number }>(), segs = new Segments<number>();
  const touch = (p: P, i: number) => { const k = key(p), was = at.get(k); if (was) join(was.i, i); else at.set(k, { p, i }); };
  s.wires.forEach((w, i) => { for (const p of w.path) touch(p, i); for (let k = 1; k < w.path.length; k++) segs.add(w.path[k - 1], w.path[k], i); });
  s.labels.forEach((l, i) => touch(l.at, W + i)); pins.forEach((e, i) => touch(e.at, W + L + i));
  for (const { p, i } of at.values()) segs.at(p, (t) => join(t, i));
  const out = new Map<number, Island>();
  for (let i = 0; i < up.length; i++) { const r = root(i); let g = out.get(r); if (!g) out.set(r, (g = { wires: [], labels: [], pins: [] })); if (i < W) g.wires.push(i); else if (i < W + L) g.labels.push(i - W); else g.pins.push(pins[i - W - L]); }
  return [...out.values()];
}

/** Gives nets other names everywhere, on the board too. Two that end up with one name become one net. */
export function renameNets(d: Design, to: Map<string, string>): Design {
  if (![...to].some(([a, b]) => a !== b)) return d;
  const n = (x: string) => to.get(x) ?? x, nets: Net[] = [], at = new Map<string, number>();
  const all = <T extends { net: string }>(l: T[]) => (l.some((x) => n(x.net) !== x.net) ? l.map((x) => (n(x.net) === x.net ? x : { ...x, net: n(x.net) })) : l);
  for (const x of d.nets) {
    const name = n(x.name), i = at.get(name); if (i === undefined) { at.set(name, nets.length); nets.push(name === x.name ? x : { ...x, name }); continue; }
    const was = nets[i], have = new Set(was.pins.map(pinKey)); nets[i] = { ...was, class: was.class || x.class, pins: [...was.pins, ...x.pins.filter((p) => !have.has(pinKey(p)))] };
  }
  return { ...d, nets, sheets: d.sheets.map((s) => ({ ...s, wires: all(s.wires), labels: s.labels.some((l) => n(l.text) !== l.text) ? s.labels.map((l) => (n(l.text) === l.text ? l : { ...l, text: n(l.text) })) : s.labels })), board: { ...d.board, tracks: all(d.board.tracks), vias: all(d.board.vias), zones: all(d.board.zones) } };
}

/** Takes pins out of the nets they are in and puts them in others. Null leaves a pin alone. */
export function movePins(d: Design, to: Map<string, { pin: Pin; net: string | null }>): Design {
  if (!to.size) return d;
  const add = new Map<string, Pin[]>(); for (const { pin, net } of to.values()) if (net !== null) { const l = add.get(net); if (l) l.push({ part: pin.part, pin: pin.pin }); else add.set(net, [{ part: pin.part, pin: pin.pin }]); }
  const nets = d.nets.map((n) => { const left = n.pins.filter((p) => { const t = to.get(pinKey(p)); return !t || t.net === n.name; }), have = new Set(left.map(pinKey)), more = (add.get(n.name) ?? []).filter((p) => !have.has(pinKey(p))); add.delete(n.name); return left.length === n.pins.length && !more.length ? n : { ...n, pins: [...left, ...more] }; });
  for (const [name, pins] of add) nets.push({ name, class: "", pins });
  return { ...d, nets };
}

/** Drops nets that nothing uses any more, and names every net that something does use. */
export function prune(d: Design): Design {
  const used = new Set<string>(); for (const s of d.sheets) { for (const w of s.wires) used.add(w.net); for (const l of s.labels) used.add(l.text); }
  const have = new Set(d.nets.map((n) => n.name)), missing = [...used].filter((n) => n && !have.has(n));
  for (const x of [...d.board.tracks, ...d.board.vias, ...d.board.zones]) used.add(x.net);
  const keep = d.nets.filter((n) => n.pins.length || n.class || used.has(n.name));
  return keep.length === d.nets.length && !missing.length ? d : { ...d, nets: [...keep, ...missing.map((name) => ({ name, class: "", pins: [] }))] };
}

/** The same wires in their plainest form: cut where three meet, at pins and at labels; one line where two simply go on; nothing twice. */
export function tidy(wires: Wire[], stops: P[]): Wire[] {
  const nets = new Map<string, P[][]>(); for (const w of wires) { const l = nets.get(w.net); if (l) l.push(w.path); else nets.set(w.net, [w.path]); }
  const stop = new Set(stops.map(key)), rows = new Map<number, P[]>(), cols = new Map<number, P[]>(), file = (p: P) => { for (const [m, k] of [[rows, Math.round(p[1] * 100)], [cols, Math.round(p[0] * 100)]] as const) { const l = m.get(k); if (l) l.push(p); else m.set(k, [p]); } };
  const once = new Map<string, P>(); for (const p of stops) once.set(key(p), p); for (const p of once.values()) file(p);
  const out: Wire[] = [];
  for (const [net, paths] of nets) {
    const own = new Map<string, P>(); for (const path of paths) for (const p of path) if (!once.has(key(p))) own.set(key(p), p);
    const mine = [...own.values()], my = mine.length > 60 ? new Map<string, P[]>() : null; if (my) for (const p of mine) for (const k of [`r${Math.round(p[1] * 100)}`, `c${Math.round(p[0] * 100)}`]) { const l = my.get(k); if (l) l.push(p); else my.set(k, [p]); }
    /** The pieces between neighbouring points, each once. */
    const next = new Map<string, { p: P; to: string[] }>(), node = (p: P) => { const k = key(p); let n = next.get(k); if (!n) next.set(k, (n = { p, to: [] })); return n; };
    for (const path of paths) for (let i = 1; i < path.length; i++) {
      const a = path[i - 1], b = path[i]; if (same(a, b)) continue;
      const flat = Math.abs(a[1] - b[1]) < 0.006, up = Math.abs(a[0] - b[0]) < 0.006, near = flat ? rows.get(Math.round(a[1] * 100)) : up ? cols.get(Math.round(a[0] * 100)) : [...once.values()], close = my && (flat || up) ? (my.get(flat ? `r${Math.round(a[1] * 100)}` : `c${Math.round(a[0] * 100)}`) ?? []) : mine;
      const t = (p: P) => (p[0] - a[0]) * (b[0] - a[0]) + (p[1] - a[1]) * (b[1] - a[1]), l = [a, b, ...[...(near ?? []), ...close].filter((p) => on(p, a, b) && !same(p, a) && !same(p, b))].sort((p, q) => t(p) - t(q));
      for (let k = 1; k < l.length; k++) { const p = l[k - 1], q = l[k]; if (same(p, q)) continue; const x = node(p), y = node(q), kq = key(q); if (!x.to.includes(kq)) { x.to.push(kq); y.to.push(key(p)); } }
    }
    const done = new Set<string>(), edge = (a: string, b: string) => (a < b ? `${a}|${b}` : `${b}|${a}`), end = (k: string) => stop.has(k) || next.get(k)!.to.length !== 2;
    const walk = (from: string, to: string) => {
      if (done.has(edge(from, to))) return; done.add(edge(from, to)); const path = [next.get(from)!.p, next.get(to)!.p]; let a = from, b = to;
      while (!end(b)) { const c = next.get(b)!.to.find((k) => k !== a)!; if (done.has(edge(b, c))) break; done.add(edge(b, c)); path.push(next.get(c)!.p); a = b; b = c; }
      out.push({ net, path: straighten(path) });
    };
    for (const [k, n] of next) if (end(k)) for (const t of n.to) walk(k, t);
    for (const [k, n] of next) for (const t of n.to) walk(k, t);
  }
  return out;
}
/** Without the points a straight line does not need, and without going back on itself. */
export function straighten(path: P[]): P[] {
  const out: P[] = [];
  for (const p of path) { if (out.length && same(out.at(-1)!, p)) continue; while (out.length > 1) { const a = out.at(-2)!, b = out.at(-1)!; if (Math.abs((b[0] - a[0]) * (p[1] - b[1]) - (b[1] - a[1]) * (p[0] - b[0])) > 1e-6) break; out.pop(); } if (out.length && same(out.at(-1)!, p)) continue; out.push(p); }
  return out;
}
export const stopsOf = (s: Sheet, pins: End[]): P[] => [...s.labels.map((l) => l.at), ...pins.map((e) => e.at)];

export type Settled = { design: Design; /** Nets that an edit joins and that each have a name someone chose: one must be kept. */ ask: string[] | null };
/** After something was added or moved: what touches is one net. `keep` holds the names already chosen to stay. */
export function settle(d0: Design, book: Book, keep: string[] = [], sheets = d0.sheets.map((_, i) => i)): Settled {
  let d = d0; const of = netOf(d), up = new Map<string, string>(), root = (n: string): string => { let r = n; while (up.has(r) && up.get(r) !== r) r = up.get(r)!; return r; };
  const taken = names(d), found: { i: number; g: Island; name: string; pins: End[] }[] = [];
  for (const i of sheets) {
    const s = d.sheets[i], pins = pinsOn(d, book, i);
    for (const g of islands(d, book, i, pins)) {
      const l = new Set<string>(); for (const k of g.labels) l.add(s.labels[k].text); for (const k of g.wires) if (s.wires[k].net) l.add(s.wires[k].net); for (const e of g.pins) { const n = of.get(pinKey(e)); if (n !== undefined) l.add(n); }
      if (!l.size) { if (!g.wires.length && g.pins.length < 2) continue; l.add(freshName(taken)); }
      const [first, ...rest] = l; for (const n of [first, ...rest]) if (!up.has(n)) up.set(n, n); for (const n of rest) up.set(root(n), root(first)); found.push({ i, g, name: first, pins });
    }
  }
  const sets = new Map<string, string[]>(); for (const n of up.keys()) { const r = root(n), l = sets.get(r); if (l) l.push(n); else sets.set(r, [n]); }
  const to = new Map<string, string>();
  for (const l of sets.values()) if (l.length > 1) {
    const own = l.filter((n) => !isAuto(n)), pick = own.length > 1 ? own.find((n) => keep.includes(n)) : (own[0] ?? l.reduce((a, b) => (number(b) < number(a) ? b : a)));
    if (pick === undefined) return { design: d0, ask: own }; for (const n of l) to.set(n, pick);
  }
  d = renameNets(d, to);
  const moves = new Map<string, { pin: Pin; net: string }>(), wires = new Map<number, Map<number, string>>();
  for (const { i, g, name } of found) { const n = to.get(name) ?? name; for (const e of g.pins) if ((to.get(of.get(pinKey(e)) ?? "") ?? of.get(pinKey(e))) !== n) moves.set(pinKey(e), { pin: e, net: n }); for (const k of g.wires) if (d.sheets[i].wires[k].net !== n) { let m = wires.get(i); if (!m) wires.set(i, (m = new Map())); m.set(k, n); } }
  d = movePins(d, moves);
  for (const i of sheets) { const m = wires.get(i), s = d.sheets[i]; d = patchSheet(d, i, { wires: tidy(m ? s.wires.map((w, k) => (m.has(k) ? { ...w, net: m.get(k)! } : w)) : s.wires, stopsOf(s, pinsOn(d, book, i))) }); }
  return { design: prune(d), ask: null };
}

/** Takes wires and labels away. What they alone held together falls apart: the part with the label keeps the name, or else the largest. */
export function cut(d: Design, book: Book, sheet: number, gone: { wires?: Set<number>; labels?: Set<number> }): Design {
  const W = gone.wires ?? new Set<number>(), L = gone.labels ?? new Set<number>(); if (!W.size && !L.size) return d;
  const s = d.sheets[sheet], pins = pinsOn(d, book, sheet), before = islands(d, book, sheet, pins), of = netOf(d), taken = names(d);
  const w: number[] = [], l: number[] = []; s.wires.forEach((_, i) => W.has(i) || w.push(i)); s.labels.forEach((_, i) => L.has(i) || l.push(i));
  let next = patchSheet(d, sheet, { wires: w.map((i) => s.wires[i]), labels: l.map((i) => s.labels[i]) }); const after = islands(next, book, sheet, pins);
  const oldW = new Map<number, number>(), oldL = new Map<number, number>(), oldP = new Map<string, number>(); before.forEach((g, i) => { for (const k of g.wires) oldW.set(k, i); for (const k of g.labels) oldL.set(k, i); for (const e of g.pins) oldP.set(pinKey(e), i); });
  const pieces = new Map<number, Island[]>(); for (const g of after) { const i = g.wires.length ? oldW.get(w[g.wires[0]])! : g.labels.length ? oldL.get(l[g.labels[0]])! : oldP.get(pinKey(g.pins[0]))!; const x = pieces.get(i); if (x) x.push(g); else pieces.set(i, [g]); }
  const moves = new Map<string, { pin: Pin; net: string | null }>(), named = new Map<number, string>(), classes = new Map<string, string>();
  before.forEach((g, i) => {
    if (!g.wires.some((k) => W.has(k)) && !g.labels.some((k) => L.has(k))) return;
    const name = g.wires.length ? s.wires[g.wires[0]].net : s.labels[g.labels[0]].text, l2 = pieces.get(i) ?? [], bare = (x: Island) => !x.wires.length && !x.labels.length && x.pins.length < 2;
    const inside = new Set(g.pins.map(pinKey)), elsewhere = d.nets.find((n) => n.name === name)?.pins.some((p) => !inside.has(pinKey(p))) || d.sheets.some((h, j) => h.labels.some((x, k) => x.text === name && !(j === sheet && g.labels.includes(k))) || h.wires.some((x, k) => x.net === name && !(j === sheet && g.wires.includes(k))));
    const labelled = l2.filter((x) => x.labels.length), size = (x: Island) => x.pins.length * 1000 + x.wires.length, full = l2.filter((x) => !bare(x));
    const keep = labelled.length ? labelled : g.labels.some((k) => L.has(k)) && elsewhere ? [] : full.length ? [full.reduce((a, b) => (size(b) > size(a) ? b : a))] : [];
    for (const x of l2) {
      if (keep.includes(x)) continue;
      const net = bare(x) ? null : freshName(taken); if (net) classes.set(net, d.nets.find((n) => n.name === name)?.class ?? "");
      for (const e of x.pins) if (of.has(pinKey(e))) moves.set(pinKey(e), { pin: e, net }); if (net) for (const k of x.wires) named.set(k, net);
    }
  });
  next = movePins(next, moves); if (classes.size) next = { ...next, nets: next.nets.map((n) => (classes.get(n.name) ? { ...n, class: classes.get(n.name)! } : n)) };
  const h = next.sheets[sheet]; next = patchSheet(next, sheet, { wires: tidy(h.wires.map((x, k) => (named.has(k) ? { ...x, net: named.get(k)! } : x)), stopsOf(h, pins)) });
  return prune(next);
}

/** The wires without the order they are kept in. */
const outline = (l: Wire[]) => l.map((w) => `${w.net}:${w.path.map(key).sort().join(" ")}`).sort().join("|");
/** Makes a design that something else wrote fit to draw. The nets win: wires and labels that say otherwise go. The same design comes back when all is well. */
export function agree(d0: Design, book: Book): Design {
  let d = d0; if (!d.sheets.length) d = { ...d, sheets: [{ name: "Main", wires: [], labels: [], notes: [] }] };
  if (d.parts.some((p) => p.symbol && !d.sheets[p.symbol.sheet])) d = { ...d, parts: d.parts.map((p) => (p.symbol && !d.sheets[p.symbol.sheet] ? { ...p, symbol: null } : p)) };
  const of = netOf(d);
  for (let i = 0; i < d.sheets.length; i++) {
    // Two pins of different nets on one spot cannot be drawn: the later part is placed again.
    const spots = new Map<string, End>(), off = new Set<number>(); for (const e of pinsOn(d, book, i)) { const was = spots.get(key(e.at)); if (was && !off.has(was.part) && (of.get(pinKey(was)) ?? was) !== (of.get(pinKey(e)) ?? e)) off.add(e.part); else if (!was) spots.set(key(e.at), e); }
    if (off.size) d = { ...d, parts: d.parts.map((p) => (off.has(p.id) ? { ...p, symbol: null } : p)) };
    const s = d.sheets[i], dropW = new Set<number>(), dropL = new Set<number>(), name = new Map<number, string>();
    for (const g of islands(d, book, i)) {
      if (!g.wires.length && !g.labels.length) continue;
      const pins = new Set(g.pins.map((e) => of.get(pinKey(e)))), said = new Set([...g.labels.map((k) => s.labels[k].text), ...g.wires.map((k) => s.wires[k].net).filter(Boolean)]), n = pins.size === 1 ? [...pins][0] : pins.size === 0 && said.size === 1 ? [...said][0] : undefined;
      if (n === undefined) { for (const k of g.wires) dropW.add(k); for (const k of g.labels) { const here = g.pins.find((e) => same(e.at, s.labels[k].at)); if (!here || of.get(pinKey(here)) !== s.labels[k].text) dropL.add(k); } continue; }
      for (const k of g.wires) if (s.wires[k].net !== n) name.set(k, n); for (const k of g.labels) if (s.labels[k].text !== n) dropL.add(k);
    }
    if (s.wires.some((w) => w.path.length < 2)) s.wires.forEach((w, k) => w.path.length < 2 && dropW.add(k));
    if (dropW.size || dropL.size || name.size) d = patchSheet(d, i, { wires: s.wires.map((w, k) => (name.has(k) ? { ...w, net: name.get(k)! } : w)).filter((_, k) => !dropW.has(k)), labels: s.labels.filter((_, k) => !dropL.has(k)) });
    const h = d.sheets[i], t = tidy(h.wires, stopsOf(h, pinsOn(d, book, i))); if (outline(t) !== outline(h.wires)) d = patchSheet(d, i, { wires: t });
  }
  return d === d0 ? d0 : prune(d);
}

/** Everything the diagram says that the nets do not, in words. Empty is what every edit must leave. */
export function faults(d: Design, book: Book): string[] {
  const of = netOf(d), out: string[] = [], seen = new Set<string>(), have = new Set<string>(), parts = new Set(d.parts.map((p) => p.id));
  for (const n of d.nets) { if (have.has(n.name)) out.push(`two nets are called ${n.name}`); have.add(n.name); for (const p of n.pins) { if (seen.has(pinKey(p))) out.push(`${pinKey(p)} is in two nets`); seen.add(pinKey(p)); if (!parts.has(p.part)) out.push(`${n.name} holds a part that is gone`); } }
  d.sheets.forEach((s, i) => { for (const g of islands(d, book, i)) { const l = new Set([...g.wires.map((k) => s.wires[k].net), ...g.labels.map((k) => s.labels[k].text), ...g.pins.map((e) => of.get(pinKey(e)) ?? (g.wires.length || g.labels.length || g.pins.length > 1 ? "nothing" : ""))]); if (l.size > 1) out.push(`${[...l].join(" and ")} touch on ${s.name}`); for (const n of l) if (n && !have.has(n)) out.push(`${n} is drawn but is no net`); } });
  return out;
}

/** The names shown where the drawing alone does not tell what is joined: pins and wires whose net goes on somewhere else without a label. */
export type Tag = Label & { /** Written beside a wire, not a sign at a pin's end. */ along: boolean };
export function tags(d: Design, book: Book, sheet: number, groups = islands(d, book, sheet)): Tag[] {
  const of = netOf(d), nets = new Map(d.nets.map((n) => [n.name, n])), s = d.sheets[sheet], out: Tag[] = [], count = new Map<string, number>();
  d.sheets.forEach((h, i) => { if (i !== sheet) { for (const w of h.wires) count.set(w.net, 1); for (const l of h.labels) count.set(l.text, 1); } });
  for (const g of groups) { const n = g.wires.length ? s.wires[g.wires[0]].net : g.labels.length ? s.labels[g.labels[0]].text : (of.get(pinKey(g.pins[0])) ?? ""); if (n) count.set(n, (count.get(n) ?? 0) + 1); }
  for (const g of groups) {
    if (g.labels.length) continue; const name = g.wires.length ? s.wires[g.wires[0]].net : of.get(pinKey(g.pins[0])); if (!name) continue;
    if (!g.wires.length) { if (g.pins.length < (nets.get(name)?.pins.length ?? 0) || g.pins.length === 1) out.push({ text: name, at: g.pins[0].at, turn: g.pins[0].turn, along: false }); continue; }
    const alone = g.pins.length === (nets.get(name)?.pins.length ?? 0) && count.get(name) === 1; if (alone && isAuto(name)) continue;
    let best = 0, at: P = s.wires[g.wires[0]].path[0], turn = 0; for (const k of g.wires) { const p = s.wires[k].path; for (let i = 1; i < p.length; i++) { const a = p[i - 1], b = p[i], flat = Math.abs(a[1] - b[1]) < 0.006, l = Math.hypot(a[0] - b[0], a[1] - b[1]) * (flat ? 2 : 1); if (l > best) { best = l; at = [(a[0] + b[0]) / 2, (a[1] + b[1]) / 2]; turn = flat ? 0 : 90; } } }
    out.push({ text: name, at, turn, along: true });
  }
  return out;
}

/** Where three or more meet. */
export function joints(s: Sheet, pins: End[]): P[] {
  const n = new Map<string, { p: P; n: number }>(), add = (p: P) => { const k = key(p), x = n.get(k); if (x) x.n++; else n.set(k, { p, n: 1 }); };
  for (const w of s.wires) { add(w.path[0]); add(w.path.at(-1)!); } for (const e of pins) add(e.at);
  return [...n.values()].filter((x) => x.n > 2).map((x) => x.p);
}
/** Ends of wires that lead nowhere. */
export function loose(s: Sheet, pins: End[]): P[] {
  const n = new Map<string, { p: P; n: number }>(); for (const w of s.wires) for (const p of [w.path[0], w.path.at(-1)!]) { const k = key(p), x = n.get(k); if (x) x.n++; else n.set(k, { p, n: 1 }); }
  for (const l of s.labels) n.delete(key(l.at)); for (const e of pins) n.delete(key(e.at)); return [...n.values()].filter((x) => x.n === 1).map((x) => x.p);
}
