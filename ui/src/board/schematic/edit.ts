/** Every edit of the diagram, as a plain step from one design to the next. The nets are right after each. */
import type { Design, Footprint, Label, Net, P, Part, Symbol } from "../types";
import { type Book, type Box, body, boxOf, ends, type End, GRID, key, labelTurn, put, same, signOf, snap, snapP, type Spot } from "./symbols.ts";
import { connect, Field, stretched } from "./route.ts";
import { cut, freshName, isAuto, islands, movePins, names, netOf, on, patchSheet, pinKey, pinsOn, prune, renameNets, settle, type Settled, stopsOf, straighten, tidy, type Wire } from "./wiring.ts";

/** What is chosen on a sheet: parts by id, the rest by place in the sheet's lists. */
export type Chosen = { parts: Set<number>; wires: Set<number>; labels: Set<number>; notes: Set<number> };
export const none = (p: Partial<Chosen> = {}): Chosen => ({ parts: new Set(), wires: new Set(), labels: new Set(), notes: new Set(), ...p });
export const count = (c: Chosen) => c.parts.size + c.wires.size + c.labels.size + c.notes.size;

/** A move, a quarter turn or a mirror, for points and for things that stand somewhere. */
export type Act = { p: (p: P) => P; spot: (s: Spot) => Spot; turn: (t: number) => number };
const full = (t: number) => ((t % 360) + 360) % 360, r4 = (n: number) => Math.round(n * 1e4) / 1e4 + 0;
export const shift = (by: P): Act => { const p = (q: P): P => [r4(q[0] + by[0]), r4(q[1] + by[1])]; return { p, spot: (s) => ({ ...s, at: p(s.at) }), turn: (t) => t }; };
export const quarter = (c: P): Act => { const p = (q: P): P => [r4(c[0] - (q[1] - c[1])), r4(c[1] + (q[0] - c[0]))]; return { p, spot: (s) => ({ ...s, at: p(s.at), turn: full(s.turn + 90) }), turn: (t) => full(t + 90) }; };
export const mirrored = (c: P): Act => { const p = (q: P): P => [r4(2 * c[0] - q[0]), q[1]]; return { p, spot: (s) => ({ ...s, at: p(s.at), turn: full(-s.turn), mirror: !s.mirror }), turn: (t) => full(-t) }; };
export const then = (a: Act, b: Act): Act => ({ p: (p) => b.p(a.p(p)), spot: (s) => b.spot(a.spot(s)), turn: (t) => b.turn(a.turn(t)) });
const label = (l: Label, a: Act): Label => { const at = a.p(l.at); if (signOf(l.text) !== "flag") return { ...l, at, turn: a.turn(l.turn) }; const w = a.p([l.at[0] + Math.cos((l.turn * Math.PI) / 180), l.at[1] + Math.sin((l.turn * Math.PI) / 180)]); return { ...l, at, turn: full(Math.round((Math.atan2(w[1] - at[1], w[0] - at[0]) * 180) / Math.PI)) }; };

/** The middle of what is chosen, on the grid: a part alone turns about itself. */
export function middle(d: Design, book: Book, sheet: number, c: Chosen): P {
  if (c.parts.size === 1 && count(c) === 1) return d.parts.find((p) => c.parts.has(p.id))!.symbol!.at;
  const s = d.sheets[sheet], l: P[] = [...d.parts.filter((p) => c.parts.has(p.id) && p.symbol).flatMap((p) => { const b = body(book, p); return [[b[0], b[1]], [b[2], b[3]]] as P[]; }), ...[...c.wires].flatMap((i) => s.wires[i].path), ...[...c.labels].map((i) => s.labels[i].at), ...[...c.notes].map((i) => s.notes[i].at)];
  if (!l.length) return [0, 0]; const b = boxOf(l); return snapP([(b[0] + b[2]) / 2, (b[1] + b[3]) / 2]);
}

/** Moves, turns or mirrors what is chosen. Wires from it to the rest follow at right angles; none is ever lost from its net. */
export function transform(d: Design, book: Book, sheet: number, c: Chosen, act: Act): Design {
  const s = d.sheets[sheet], pins = pinsOn(d, book, sheet), of = netOf(d);
  const moving = new Map<string, End[]>(), still = new Set<string>(); for (const e of pins) { const k = key(e.at); if (c.parts.has(e.part)) { const l = moving.get(k); if (l) l.push(e); else moving.set(k, [e]); } else still.add(k); }
  const wiresAt = new Map<string, number[]>(); s.wires.forEach((w, i) => { if (!c.wires.has(i)) for (const p of [w.path[0], w.path.at(-1)!]) { const k = key(p), l = wiresAt.get(k); if (l) l.push(i); else wiresAt.set(k, [i]); } });
  const labels = new Set(c.labels), pulled = new Set<string>(), links = new Map<string, { p: P; net: string }>();
  for (const [k, l] of moving) { const net = of.get(pinKey(l[0])); if (still.has(k)) { if (net !== undefined) links.set(k, { p: l[0].at, net }); } else pulled.add(k); }
  s.labels.forEach((l, i) => { if (!labels.has(i) && pulled.has(key(l.at))) labels.add(i); });
  const stillLabels = new Set(s.labels.filter((_, i) => !labels.has(i)).map((l) => key(l.at)));
  const leave = (p: P, net: string, one: boolean) => { const k = key(p); if (moving.has(k)) return; const w = wiresAt.get(k)?.length ?? 0; if (one && w === 1 && !still.has(k)) pulled.add(k); else if (w || still.has(k) || stillLabels.has(k)) links.set(k, { p, net }); };
  for (const i of c.wires) for (const p of [s.wires[i].path[0], s.wires[i].path.at(-1)!]) leave(p, s.wires[i].net, false);
  for (const i of c.labels) leave(s.labels[i].at, s.labels[i].text, true);

  const parts = c.parts.size ? d.parts.map((p) => (c.parts.has(p.id) && p.symbol ? { ...p, symbol: act.spot(p.symbol) } : p)) : d.parts;
  const kept: Wire[] = [], pull: Wire[] = []; s.wires.forEach((w, i) => { if (c.wires.has(i)) kept.push({ ...w, path: w.path.map(act.p) }); else if (pulled.has(key(w.path[0])) || pulled.has(key(w.path.at(-1)!))) pull.push(w); else kept.push(w); });
  let next: Design = { ...patchSheet(d, sheet, { wires: kept, labels: labels.size ? s.labels.map((l, i) => (labels.has(i) ? label(l, act) : l)) : s.labels, notes: c.notes.size ? s.notes.map((l, i) => (c.notes.has(i) ? { ...l, at: act.p(l.at), turn: act.turn(l.turn) % 180 } : l)) : s.notes }), parts };
  if (!pull.length && !links.size) return next;
  const f = Field.of(next, book, sheet), dir = new Map<string, number>(); for (const e of pinsOn(next, book, sheet)) if (!dir.has(key(e.at)) || c.parts.has(e.part)) dir.set(key(e.at), e.turn);
  const add = (path: P[] | null, net: string) => { if (path && path.length > 1) { f.wire(path, net); kept.push({ net, path }); } };
  // Those that only slide along keep the way they had; the rest look for one round them.
  for (const w of pull) { const a = w.path[0], b = w.path.at(-1)!, a2 = pulled.has(key(a)) ? act.p(a) : a, b2 = pulled.has(key(b)) ? act.p(b) : b; if (same(a2, b2)) continue; const whole = pulled.has(key(a)) && pulled.has(key(b)); add(connect(f, a2, b2, w.net, dir.get(key(a2)), dir.get(key(b2)), [whole ? w.path.map(act.p) : stretched(w.path, a2, b2)]), w.net); }
  for (const { p, net } of links.values()) { const q = act.p(p); if (same(p, q) || kept.some((w) => w.net === net && w.path.some((_, i) => i > 0 && on(q, w.path[i - 1], w.path[i])))) continue; add(connect(f, p, q, net, dir.get(key(p)), dir.get(key(q))), net); }
  next = patchSheet(next, sheet, { wires: kept }); return next;
}

/** After parts were put down: one that stands across a wire with two pins is put in it, and what touches is joined. */
export function land(d: Design, book: Book, sheet: number, parts: Iterable<number>, keep: string[] = []): Settled {
  const of = netOf(d);
  for (const id of parts) {
    const p = d.parts.find((x) => x.id === id); if (!p?.symbol) continue; const l = ends(book, p).filter((e) => !of.has(pinKey(e))); if (l.length < 2) continue;
    const s = d.sheets[sheet]; let hit: { i: number; k: number; a: P; b: P } | null = null;
    for (let i = 0; i < s.wires.length && !hit; i++) for (let k = 1; k < s.wires[i].path.length && !hit; k++) { const [u, v] = [s.wires[i].path[k - 1], s.wires[i].path[k]], m = l.filter((e) => on(e.at, u, v)); if (m.length > 1) { const t = (q: P) => Math.hypot(q[0] - u[0], q[1] - u[1]); m.sort((x, y) => t(x.at) - t(y.at)); hit = { i, k, a: m[0].at, b: m.at(-1)!.at }; } }
    if (!hit) continue; const { i, k, a, b } = hit, w = s.wires[i], pieces = [[...w.path.slice(0, k), a], [a, b], [b, ...w.path.slice(k)]].map((q) => straighten(q as P[])), wires = s.wires.filter((_, j) => j !== i), n = wires.length;
    const good = pieces.map((path, j) => ({ path, j })).filter((x) => x.path.length > 1); wires.push(...good.map((x) => ({ net: w.net, path: x.path })));
    d = cut(patchSheet(d, sheet, { wires }), book, sheet, { wires: new Set([n + good.findIndex((x) => x.j === 1)]) });
  }
  return settle(d, book, keep, [sheet]);
}

/** Moves what is chosen and joins what it lands on. */
export function carry(d: Design, book: Book, sheet: number, c: Chosen, act: Act, keep: string[] = []): Settled { return land(transform(d, book, sheet, c, act), book, sheet, c.parts, keep); }

/** Takes away what is chosen, and the wires and signs that then lead from nothing to nothing. */
export function remove(d: Design, book: Book, sheet: number, c: Chosen): Design {
  const s = d.sheets[sheet], pins = pinsOn(d, book, sheet), dead = new Set<string>(), alive = new Set<string>(); for (const e of pins) (c.parts.has(e.part) ? dead : alive).add(key(e.at));
  const wires = new Set(c.wires), labels = new Set(c.labels), n = new Map<string, number>(), bump = (p: P, by: number) => n.set(key(p), (n.get(key(p)) ?? 0) + by);
  if (dead.size) {
    s.wires.forEach((w, i) => { if (!wires.has(i)) { bump(w.path[0], 1); bump(w.path.at(-1)!, 1); } }); s.labels.forEach((l, i) => { if (!labels.has(i)) { if (dead.has(key(l.at)) && !alive.has(key(l.at)) && !n.get(key(l.at))) labels.add(i); else bump(l.at, 1); } });
    s.wires.forEach((w, i) => { if (wires.has(i)) return; const l = [w.path[0], w.path.at(-1)!], holds = l.some((p) => alive.has(key(p)) || (n.get(key(p)) ?? 0) > 1); if (!holds && l.some((p) => dead.has(key(p)))) { wires.add(i); for (const p of l) bump(p, -1); } });
  }
  // What only the parts that go held together goes with them.
  if (dead.size) for (const g of islands(d, book, sheet, pins)) if (g.pins.length && g.pins.every((e) => c.parts.has(e.part)) && g.labels.every((i) => labels.has(i))) for (const i of g.wires) wires.add(i);
  let next = cut(d, book, sheet, { wires, labels });
  if (c.parts.size) { next = { ...next, parts: next.parts.filter((p) => !c.parts.has(p.id)), nets: next.nets.map((x) => (x.pins.some((p) => c.parts.has(p.part)) ? { ...x, pins: x.pins.filter((p) => !c.parts.has(p.part)) } : x)) }; const h = next.sheets[sheet]; next = patchSheet(next, sheet, { wires: tidy(h.wires, stopsOf(h, pinsOn(next, book, sheet))) }); }
  if (c.notes.size) next = patchSheet(next, sheet, { notes: next.sheets[sheet].notes.filter((_, i) => !c.notes.has(i)) });
  return prune(next);
}

// ---- New things ----

let high = 0;
/** Never one that was used before, not even by a part that is gone. */
export function newId(d: Design): number { for (const p of d.parts) high = Math.max(high, p.id); for (const n of d.nets) for (const p of n.pins) high = Math.max(high, p.part); return ++high; }
export const prefixOf = (name: string) => /^\D*/.exec(name)![0] || "U";
export function nextName(prefix: string, taken: Set<string>): string { let i = 1; while (taken.has(`${prefix}${i}`)) i++; taken.add(`${prefix}${i}`); return `${prefix}${i}`; }
export function newPart(d: Design, book: Book, kind: string, value: string, footprint: string, symbol: Spot): Part {
  return { id: newId(d), name: nextName(book.of({ id: -1, kind }).prefix || "U", new Set(d.parts.map((p) => p.name))), kind, value, footprint, fields: {}, skip: false, symbol, place: null };
}
/** A symbol or footprint of the person's own goes into the design with the part, so that the file opens on another computer. */
export function bring(d: Design, kind: string, footprint: string, own: { symbols: Symbol[]; footprints: Footprint[] }): Design {
  const s = own.symbols.find((x) => x.kind === kind), f = own.footprints.find((x) => x.name === footprint), needS = s && !d.symbols?.some((x) => x.kind === kind), needF = f && !d.footprints?.some((x) => x.name === footprint);
  return needS || needF ? { ...d, ...(needS ? { symbols: [...(d.symbols ?? []), s] } : {}), ...(needF ? { footprints: [...(d.footprints ?? []), f] } : {}) } : d;
}
export const addParts = (d: Design, book: Book, sheet: number, parts: Part[], keep: string[] = []): Settled => land({ ...d, parts: [...d.parts, ...parts] }, book, sheet, parts.map((p) => p.id), keep);
export function addWire(d: Design, book: Book, sheet: number, path: P[], keep: string[] = []): Settled {
  const p = straighten(path); return p.length < 2 ? { design: d, ask: null } : settle(patchSheet(d, sheet, { wires: [...d.sheets[sheet].wires, { net: "", path: p }] }), book, keep, [sheet]);
}
/** The way a label at this point should face: on from the pin or the wire's end. */
export function facingAt(d: Design, book: Book, sheet: number, at: P, text: string): number {
  const e = pinsOn(d, book, sheet).find((x) => same(x.at, at)); if (e) return labelTurn(text, e.turn);
  for (const w of d.sheets[sheet].wires) for (const [a, b] of [[w.path[0], w.path[1]], [w.path.at(-1)!, w.path.at(-2)!]]) if (same(a, at)) return labelTurn(text, Math.round((Math.atan2(a[1] - b[1], a[0] - b[0]) * 180) / Math.PI));
  return 0;
}
export function addLabel(d: Design, book: Book, sheet: number, text: string, at: P, turn?: number, keep: string[] = []): Settled {
  const l = d.sheets[sheet].labels; if (l.some((x) => x.text === text && same(x.at, at))) return { design: d, ask: null };
  return settle(patchSheet(d, sheet, { labels: [...l, { text, at, turn: turn ?? facingAt(d, book, sheet, at, text) }] }), book, keep, [sheet]);
}
/** Makes one label say something else, and leaves the others of its net alone. */
export function relabel(d: Design, book: Book, sheet: number, i: number, text: string, keep: string[] = []): Settled {
  const l = d.sheets[sheet].labels[i]; if (l.text === text) return { design: d, ask: null }; const next = cut(d, book, sheet, { labels: new Set([i]) }), dir = signOf(l.text) === signOf(text) ? l.turn : undefined; return addLabel(next, book, sheet, text, l.at, dir, keep);
}
/** Gives a net another name. When the name is taken the two become one, and someone must say which name stays. */
export function renameNet(d: Design, from: string, to: string, keep: string[] = []): Settled {
  const t = to.trim(); if (!t || t === from) return { design: d, ask: null };
  if (!names(d).has(t)) return { design: renameNets(d, new Map([[from, t]])), ask: null };
  const pick = isAuto(from) ? t : isAuto(t) ? from : keep.includes(t) ? t : keep.includes(from) ? from : null; if (!pick) return { design: d, ask: [from, t] };
  return { design: renameNets(d, new Map([[from, pick], [t, pick]])), ask: null };
}
export const setPart = (d: Design, id: number, p: Partial<Part>): Design => ({ ...d, parts: d.parts.map((x) => (x.id === id ? { ...x, ...p } : x)) });
/** Why a part cannot have this name, or nothing. */
export const badName = (d: Design, id: number, name: string) => (!name.trim() ? "A part needs a name." : d.parts.some((p) => p.id !== id && p.name.toLowerCase() === name.trim().toLowerCase()) ? `There already is a part called ${name.trim()}.` : "");
/** Numbers every part again as one reads: sheet by sheet, from left to right and down. */
export function renumber(d: Design): Design {
  const col = (p: Part) => Math.round((p.symbol?.at[0] ?? 0) / (GRID * 6)), order = d.parts.filter((p) => /\d+$/.test(p.name)).sort((a, b) => (a.symbol?.sheet ?? 1e6) - (b.symbol?.sheet ?? 1e6) || col(a) - col(b) || (b.symbol?.at[1] ?? 0) - (a.symbol?.at[1] ?? 0) || a.id - b.id);
  const taken = new Set(d.parts.filter((p) => !order.includes(p)).map((p) => p.name)), name = new Map<number, string>(); for (const p of order) name.set(p.id, nextName(prefixOf(p.name), taken));
  return order.every((p) => name.get(p.id) === p.name) ? d : { ...d, parts: d.parts.map((p) => (name.has(p.id) ? { ...p, name: name.get(p.id)! } : p)) };
}

/** Slides one straight piece of a wire sideways. Its ends stay joined where they were. Null when it would touch another net. */
export function slide(d: Design, book: Book, sheet: number, wire: number, piece: number, to: P): Design | null {
  const s = d.sheets[sheet], w = s.wires[wire], l = w.path, a = l[piece], b = l[piece + 1], flat = Math.abs(a[1] - b[1]) < 0.006; if (!flat && Math.abs(a[0] - b[0]) >= 0.006) return null;
  const v = flat ? snap(to[1]) : snap(to[0]), at = (p: P): P => (flat ? [p[0], v] : [v, p[1]]), path = straighten([...l.slice(0, piece + (piece === 0 ? 1 : 0)), at(a), at(b), ...l.slice(piece + 1 + (piece + 2 === l.length ? 0 : 1))]);
  if (path.length < 2 || Field.of(d, book, sheet, { wires: new Set([wire]) }).cost(path, w.net) === Infinity) return null;
  const wires = s.wires.map((x, i) => (i === wire ? { ...x, path } : x)); return patchSheet(d, sheet, { wires: tidy(wires, stopsOf(s, pinsOn(d, book, sheet))) });
}

// ---- Copies ----

export type Clip = { parts: Part[]; wires: Wire[]; labels: Label[]; notes: Label[]; nets: Net[]; box: Box };
/** A copy of what is chosen, with the wires that run between its parts. */
export function copy(d: Design, book: Book, sheet: number, c: Chosen): Clip {
  const s = d.sheets[sheet], parts = d.parts.filter((p) => c.parts.has(p.id) && p.symbol), at = new Set(parts.flatMap((p) => ends(book, p).map((e) => key(e.at)))), wires = new Set(c.wires); for (const i of c.wires) for (const p of s.wires[i].path) at.add(key(p));
  for (let more = true; more; ) { more = false; s.wires.forEach((w, i) => { if (wires.has(i)) return; const a = key(w.path[0]), b = key(w.path.at(-1)!); if (at.has(a) && at.has(b)) { wires.add(i); more = true; } }); }
  const labels = s.labels.filter((l, i) => c.labels.has(i) || (at.has(key(l.at)) && c.parts.size > 0)), notes = s.notes.filter((_, i) => c.notes.has(i));
  const nets = d.nets.map((n) => ({ ...n, pins: n.pins.filter((p) => c.parts.has(p.part)) })).filter((n) => n.pins.length), l = [...wires].map((i) => s.wires[i]);
  const pts: P[] = [...parts.flatMap((p) => { const b = body(book, p); return [[b[0], b[1]], [b[2], b[3]]] as P[]; }), ...l.flatMap((w) => w.path), ...labels.map((x) => x.at), ...notes.map((x) => x.at)];
  return { parts, wires: l, labels, notes, nets, box: pts.length ? boxOf(pts) : [0, 0, 0, 0] };
}
/** Puts a copy down. Parts get the next free names, and so do the nets inside it, unless a label or a supply names them. */
export function paste(d: Design, book: Book, sheet: number, clip: Clip, act: Act, keep: string[] = []): Settled & { fresh: Chosen } {
  const id = new Map<number, number>(), have = new Set(d.parts.map((p) => p.name)), taken = names(d), kept = new Set(clip.labels.map((l) => l.text)); for (const n of clip.nets) if (signOf(n.name) !== "flag") kept.add(n.name);
  const parts = clip.parts.map((p): Part => { const n = newId(d); id.set(p.id, n); return { ...p, id: n, name: nextName(prefixOf(p.name), have), symbol: act.spot({ ...p.symbol!, sheet }), place: null }; });
  const to = new Map<string, string>(), net = (n: string) => { if (kept.has(n)) return n; let x = to.get(n); if (!x) to.set(n, (x = freshName(taken))); return x; }, wired = new Set(clip.wires.map((w) => w.net));
  let next: Design = { ...d, parts: [...d.parts, ...parts] }; const s = d.sheets[sheet];
  next = patchSheet(next, sheet, { wires: [...s.wires, ...clip.wires.map((w) => ({ net: net(w.net), path: w.path.map(act.p) }))], labels: [...s.labels, ...clip.labels.map((l) => label(l, act))], notes: [...s.notes, ...clip.notes.map((l) => ({ ...l, at: act.p(l.at) }))] });
  const moves = new Map<string, { pin: { part: number; pin: string }; net: string }>(); for (const n of clip.nets) if (kept.has(n.name) || n.pins.length > 1 || wired.has(n.name)) for (const p of n.pins) { const q = { part: id.get(p.part)!, pin: p.pin }; moves.set(pinKey(q), { pin: q, net: net(n.name) }); }
  next = movePins(next, moves);
  return { ...land(next, book, sheet, parts.map((p) => p.id), keep), fresh: none({ parts: new Set(parts.map((p) => p.id)) }) };
}

// ---- Sheets ----

export function addSheet(d: Design): Design { const have = new Set(d.sheets.map((s) => s.name)); let i = d.sheets.length + 1; while (have.has(`Sheet ${i}`)) i++; return { ...d, sheets: [...d.sheets, { name: `Sheet ${i}`, wires: [], labels: [], notes: [] }] }; }
/** Takes a sheet away with everything on it. */
export function removeSheet(d: Design, book: Book, i: number): Design {
  if (d.sheets.length < 2) return d; const s = d.sheets[i], all = none({ parts: new Set(d.parts.filter((p) => p.symbol?.sheet === i).map((p) => p.id)), wires: new Set(s.wires.keys()), labels: new Set(s.labels.keys()) }), n = remove(d, book, i, all);
  return { ...n, sheets: n.sheets.filter((_, k) => k !== i), parts: n.parts.map((p) => (p.symbol && p.symbol.sheet > i ? { ...p, symbol: { ...p.symbol, sheet: p.symbol.sheet - 1 } } : p)) };
}
/** Takes what is chosen to another sheet. The nets stay as they are: where a wire is left behind, the net's name shows. */
export function toSheet(d: Design, book: Book, from: number, c: Chosen, to: number): Settled {
  const s = d.sheets[from], clip = copy(d, book, from, c), wires = new Set(clip.wires), labels = new Set(clip.labels), at = new Set(clip.parts.flatMap((p) => ends(book, p).map((e) => key(e.at)))), box = (i: number): Box | null => { const l = d.parts.filter((p) => p.symbol?.sheet === i).flatMap((p) => { const b = body(book, p); return [[b[0], b[1]], [b[2], b[3]]] as P[]; }); return l.length ? boxOf(l) : null; };
  const there = box(to), a = shift(there ? snapP([there[0] - clip.box[0], there[1] - clip.box[3] - GRID * 6]) : [0, 0]);
  let next: Design = { ...d, parts: d.parts.map((p) => (c.parts.has(p.id) && p.symbol ? { ...p, symbol: a.spot({ ...p.symbol, sheet: to }) } : p)) };
  // A wire that went to a part now gone from here says nothing any more.
  let left = s.wires.filter((w) => !wires.has(w)); const rest = s.labels.filter((l) => !labels.has(l)), pins = new Set(pinsOn(next, book, from).map((e) => key(e.at)));
  for (let more = true; more; ) { const n = new Map<string, number>(); for (const l of rest) n.set(key(l.at), 2); for (const w of left) for (const p of [w.path[0], w.path.at(-1)!]) n.set(key(p), (n.get(key(p)) ?? 0) + 1); const keep = left.filter((w) => [w.path[0], w.path.at(-1)!].every((p) => !at.has(key(p)) || pins.has(key(p)) || n.get(key(p))! > 1)); more = keep.length < left.length; for (const w of left) if (!keep.includes(w)) for (const p of [w.path[0], w.path.at(-1)!]) at.add(key(p)); left = keep; }
  next = patchSheet(next, from, { wires: tidy(left, stopsOf({ ...s, labels: rest }, pinsOn(next, book, from))), labels: rest, notes: s.notes.filter((_, i) => !c.notes.has(i)) });
  const t = next.sheets[to]; next = patchSheet(next, to, { wires: [...t.wires, ...clip.wires.map((w) => ({ ...w, path: w.path.map(a.p) }))], labels: [...t.labels, ...clip.labels.map((l) => label(l, a))], notes: [...t.notes, ...clip.notes.map((l) => ({ ...l, at: a.p(l.at) }))] });
  return settle(next, book, [], [from, to]);
}
