/** Lays out the parts that have no place on the diagram: supplies up, ground down, signals from left to right.
    The largest part of each group stands in the middle, what feeds it on its left and what it drives on its right.
    Parts that lead a signal to a supply or to ground stand upright. Groups that belong to different large parts are
    joined by labels, as people draw it. */
import type { Design, Label, Net, P, Part } from "../types";
import { type Book, type Box, boxOf, drawn, ends, type End, GRID, grow, key, labelBox, labelTurn, meets, same, shownValue, signOf, type Spot, way, whole, wordBox, words } from "./symbols.ts";
import { connect, Field } from "./route.ts";
import { agree, netOf, pinKey, type Wire } from "./wiring.ts";

const u = (n: number) => Math.round(n * GRID * 1e4) / 1e4 + 0, r4 = (n: number) => Math.round(n * 1e4) / 1e4 + 0;
const add = (a: P, b: P): P => [r4(a[0] + b[0]), r4(a[1] + b[1])], move = (b: Box, p: P): Box => [b[0] + p[0], b[1] + p[1], b[2] + p[0], b[3] + p[1]];
const over = (l: Box[]): Box => boxOf(l.flatMap((b): P[] => [[b[0], b[1]], [b[2], b[3]]]));
const up = (b: number) => Math.ceil(b / GRID - 1e-6) * GRID;

/** Parts that stand together as one, about their own origin, with the pins others are joined to. */
type Unit = { parts: Part[]; wires: Wire[]; labels: Label[]; box: Box; out: { net: string; at: P; turn: number }[]; leg?: "up" | "down"; at: P; col: number; dx: number };
type Job = { d: Design; book: Book; of: Map<string, string>; nets: Map<string, Net>; /** Nets that are told by labels, not by wires. */ told: Set<string> };

const stand = (p: Part, turn: number, mirror: boolean, at: P = [0, 0]): Part => ({ ...p, symbol: { sheet: 0, at, turn, mirror } });

/** A part with the signs at its supply pins and the labels at the pins that have one. */
function dress(j: Job, p: Part): Pick<Unit, "wires" | "labels" | "box" | "out"> {
  const l = ends(j.book, p), w = words(j.book, p), boxes: Box[] = [whole(j.book, p), wordBox(w.name.at, w.name.align, p.name), wordBox(w.value.at, w.value.align, shownValue(p))], wires: Wire[] = [], labels: Label[] = [], out: Unit["out"] = [], done = new Set<string>();
  const at = new Map(l.map((e) => [`${key(e.at)}`, e])), next = (e: End, dy: number) => at.get(key([e.at[0], r4(e.at[1] + dy * GRID)])), net = (e: End) => j.of.get(pinKey(e));
  const sign = (x: Label) => { labels.push(x); boxes.push(labelBox(x)); };
  for (const e of l) {
    const n = net(e); if (n === undefined || done.has(key(e.at))) continue; done.add(key(e.at)); const kind = signOf(n);
    if (kind === "flag") { if (j.told.has(n)) sign({ text: n, at: e.at, turn: e.turn }); else out.push({ net: n, at: e.at, turn: e.turn }); continue; }
    const want = kind === "ground" ? 270 : 90; if (e.turn === want || (e.turn + 180) % 360 === want) { sign({ text: n, at: e.at, turn: labelTurn(n, e.turn) }); continue; }
    // Neighbouring pins of the same supply share one sign.
    const dy = kind === "ground" ? -1 : 1, run = [e]; for (const s of [1, -1]) for (let k = s; ; k += s) { const x = next(e, k); if (!x || x.turn !== e.turn || net(x) !== n) break; run.push(x); done.add(key(x.at)); }
    run.sort((a, b) => (b.at[1] - a.at[1]) * dy); const tip = run[0], clear = [1, 2].every((k) => !next(tip, dy * k)), x = r4(e.at[0] + way(e.turn)[0] * GRID);
    if (clear) { for (const r of run) wires.push({ net: n, path: [r.at, [x, r.at[1]]] }); if (run.length > 1) wires.push({ net: n, path: [[x, run.at(-1)!.at[1]], [x, tip.at[1]]] }); sign({ text: n, at: [x, tip.at[1]], turn: 0 }); }
    else for (const r of run) sign({ text: n, at: r.at, turn: labelTurn(n, r.turn) });
  }
  return { wires, labels, out, box: over(boxes) };
}
const single = (j: Job, p: Part): Unit => ({ parts: [p], ...dress(j, p), at: [0, 0], col: 0, dx: 0 });
const POSES: [number, boolean][] = [[0, false], [0, true], [90, false], [270, false], [180, false], [90, true], [270, true], [180, true]];
/** Large parts and connectors stay readable: they are only mirrored. */
const poses = (book: Book, p: Part) => { const s = book.of(p); return s.pins.length > 3 || (s.pins.length > 1 && s.pins.every((q) => q.turn === s.pins[0].turn)) ? POSES.slice(0, 2) : POSES; };
/** The pose whose pins face where they should. `want` gives a direction and how much it matters. */
function pose(book: Book, p: Part, want: (e: End) => [P, number] | null): Part {
  let best = p, top = -Infinity; poses(book, p).forEach(([turn, mirror], i) => { const q = stand(p, turn, mirror); let s = -i * 0.05; for (const e of ends(book, q)) { const w = want(e); if (w) { const v = way(e.turn); s += (v[0] * w[0][0] + v[1] * w[0][1]) * w[1]; } } if (s > top + 1e-9) { top = s; best = q; } }); return best;
}
const upright = (n: string | undefined): [P, number] | null => (n === undefined ? null : signOf(n) === "ground" ? [[0, -1], 3] : signOf(n) === "supply" ? [[0, 1], 3] : null);

/** Two-pin parts one after the other from a signal to a supply or to ground, as one upright unit. */
function legs(j: Job, parts: Part[]): { units: Unit[]; rest: Part[] } {
  const two = new Map<number, [string, string]>(), users = new Map<string, number[]>(); const net = (id: number, pin: string) => j.of.get(`${id}/${pin}`);
  for (const p of parts) { const s = j.book.of(p); for (const q of s.pins) { const n = net(p.id, q.pin); if (n && signOf(n) === "flag") { const l = users.get(n); if (l) l.push(p.id); else users.set(n, [p.id]); } } if (s.pins.length === 2 && s.pins[0].turn !== s.pins[1].turn) { const a = net(p.id, s.pins[0].pin), b = net(p.id, s.pins[1].pin); if (a && b && a !== b) two.set(p.id, [a, b]); } }
  const by = new Map(parts.map((p) => [p.id, p])), used = new Set<number>(), units: Unit[] = [];
  for (const p of parts) {
    const t = two.get(p.id); if (!t || used.has(p.id)) continue; const i = t.findIndex((n) => signOf(n) !== "flag"); if (i < 0 || signOf(t[1 - i]) !== "flag") continue;
    const chain = [p], power = t[i]; let n = t[1 - i]; used.add(p.id);
    while (!j.told.has(n) && users.get(n)?.length === 2 && j.nets.get(n)?.pins.length === 2) { const id = users.get(n)!.find((x) => x !== chain.at(-1)!.id), q = id === undefined ? undefined : two.get(id); if (!q || used.has(id!) || q.some((x) => signOf(x) !== "flag") || chain.length > 4) break; used.add(id!); chain.push(by.get(id!)!); n = q[0] === n ? q[1] : q[0]; }
    const down = signOf(power) === "ground", v = down ? 1 : -1; let from: P = [0, 0], prev = power; const placed: Part[] = [], wires: Wire[] = [], labels: Label[] = [], boxes: Box[] = [];
    for (const x of chain) {
      const q = pose(j.book, x, (e) => (j.of.get(pinKey(e)) === prev ? [[0, -v], 3] : [[0, v], 3])), l = ends(j.book, q), a = l.find((e) => j.of.get(pinKey(e)) === prev)!, b = l.find((e) => e !== a)!, at: P = placed.length ? [r4(from[0] - a.at[0]), r4(from[1] + v * GRID - a.at[1])] : [0, 0];
      const s: Part = { ...q, symbol: { ...q.symbol!, at } }; if (placed.length) wires.push({ net: prev, path: [from, add(a.at, at)] }); else { labels.push({ text: power, at: a.at, turn: labelTurn(power, a.turn) }); boxes.push(labelBox(labels[0])); }
      placed.push(s); const w = words(j.book, s); boxes.push(whole(j.book, s), wordBox(w.name.at, w.name.align, s.name), wordBox(w.value.at, w.value.align, shownValue(s))); from = add(b.at, at); prev = j.of.get(pinKey(b))!;
    }
    const out: Unit["out"] = []; if (j.told.has(prev)) { const x = { text: prev, at: from, turn: v > 0 ? 90 : 270 }; labels.push(x); boxes.push(labelBox(x)); } else out.push({ net: prev, at: from, turn: v > 0 ? 90 : 270 });
    units.push({ parts: placed, wires, labels, box: over(boxes), out, leg: down ? "down" : "up", at: [0, 0], col: 0, dx: 0 });
  }
  return { units, rest: parts.filter((p) => !used.has(p.id)) };
}

/** Splits the parts into groups that are drawn with wires. A group with several large parts and many small ones is one for each. */
function groups(j: Job, parts: Part[]): Part[][] {
  const near = new Map<string, number[]>(), mine = new Map<number, string[]>(), by = new Map(parts.map((p) => [p.id, p]));
  for (const p of parts) for (const q of j.book.of(p).pins) { const n = j.of.get(`${p.id}/${q.pin}`); if (!n || j.told.has(n) || signOf(n) !== "flag") continue; const l = near.get(n); if (l) { if (!l.includes(p.id)) l.push(p.id); } else near.set(n, [p.id]); const m = mine.get(p.id); if (m) m.push(n); else mine.set(p.id, [n]); }
  const spread = (from: number[], allowed: Set<number>) => { const own = new Map(from.map((x) => [x, x])), list = [...from]; for (let i = 0; i < list.length; i++) for (const n of mine.get(list[i]) ?? []) for (const x of near.get(n)!) if (allowed.has(x) && !own.has(x)) { own.set(x, own.get(list[i])!); list.push(x); } return own; };
  const left = new Set(parts.map((p) => p.id)), out: Part[][] = [];
  for (const p of parts) {
    if (!left.has(p.id)) continue; const l = [...spread([p.id], left).keys()]; for (const x of l) left.delete(x);
    const big = l.filter((x) => j.book.of(by.get(x)!).pins.length > 5); if (big.length < 2 || (big.length < 4 && l.length < 26)) { out.push(parts.filter((x) => l.includes(x.id))); continue; }
    const own = spread(big, new Set(l)); for (const b of big) out.push(parts.filter((x) => own.get(x.id) === b));
    for (const [n, x] of near) if (new Set(x.filter((q) => own.has(q)).map((q) => own.get(q))).size > 1) j.told.add(n);
  }
  return out;
}

type Block = { parts: Part[]; wires: Wire[]; labels: Label[]; box: Box };
/** One group: columns by how far each part is from the middle one, rows so that wires run straight. */
function block(j: Job, parts: Part[]): Block {
  const { units, rest } = legs(j, parts), all: Unit[] = [...rest.map((p) => single(j, stand(p, 0, false))), ...units], on = new Map<string, Unit[]>(); for (const x of all) for (const o of x.out) { const l = on.get(o.net); if (l) { if (!l.includes(x)) l.push(x); } else on.set(o.net, [x]); }
  const value = (x: Unit) => (x.leg ? -1 : new Set(x.out.map((o) => o.net)).size + (/^(connector|header|usb|jack|terminal)/.test(x.parts[0].kind) ? 1.5 : 0)), order: Unit[] = [], seen = new Set<Unit>(), loops = new Map<Unit, Unit>(), first = new Map<Unit, { by: Unit; net: string }>();
  // A part between two pins of the same large part, such as feedback, stands above it.
  for (const x of all) if (!x.leg && x.parts.length === 1 && x.out.length === 2 && x.out[0].net !== x.out[1].net) { const b = (on.get(x.out[0].net) ?? []).find((y) => y !== x && value(y) > 2 && y.out.length > 2 && on.get(x.out[1].net)?.includes(y)); if (b) loops.set(x, b); }
  for (const root of [...all].sort((a, b) => value(b) - value(a))) {
    if (seen.has(root) || loops.has(root)) continue; seen.add(root); root.col = 0; const list: { x: Unit; dir: number }[] = [{ x: root, dir: 1 }];
    for (let i = 0; i < list.length; i++) {
      const { x, dir } = list[i]; order.push(x);
      for (const o of x.out) for (const y of on.get(o.net) ?? []) {
        if (seen.has(y) || loops.has(y)) continue; seen.add(y); first.set(y, { by: x, net: o.net }); const large = x.out.length > 2 || i === 0, side = o.turn === 180 ? -1 : o.turn === 0 ? 1 : dir, d = large ? side : dir;
        if (y.leg) { const tall = o.turn === (y.leg === "up" ? 90 : 270); y.col = tall ? x.col : x.col + d; if (tall) y.dx = NaN; } else y.col = x.col + 2 * d; list.push({ x: y, dir: d });
      }
    }
  }
  for (const [x, b] of loops) { x.col = b.col; order.push(x); first.set(x, { by: b, net: x.out[0].net }); }
  // Turn each part so that its pins face what they lead to.
  for (const x of all) {
    if (x.leg) continue; const b = loops.get(x), p = pose(j.book, x.parts[0], (e) => {
      const n = j.of.get(pinKey(e)), v = upright(n); if (v || n === undefined || j.told.has(n)) return v; if (b) return [way(b.out.find((o) => o.net === n)?.turn ?? 0), 1];
      const l = (on.get(n) ?? []).filter((y) => y !== x && !loops.has(y)); if (!l.length) return null; const s = Math.sign(l.reduce((a, y) => a + y.col - x.col, 0)); return s ? [[s, 0], 1] : null; });
    Object.assign(x, single(j, p), { col: x.col, dx: 0 });
  }
  const columns = new Map<number, Unit[]>(); const gap = GRID * 0.9;
  for (const x of order) {
    const f = first.get(x), from = f?.by.out.filter((o) => o.net === f.net) ?? [], mine = x.out.find((o) => o.net === f?.net), c = columns.get(x.col) ?? []; columns.set(x.col, c); let y = 0;
    if (loops.has(x)) y = up(f!.by.at[1] + f!.by.box[3] - x.box[1] + gap); else if (f && mine) { const o = from.find((q) => Math.sign(x.col - f.by.col) === way(q.turn)[0]) ?? from[0]; y = f.by.at[1] + o.at[1] - mine.at[1]; if (Number.isNaN(x.dx)) { x.dx = r4(f.by.dx + o.at[0] - mine.at[0]); y += x.leg === "up" ? GRID : -GRID; } } else if (c.length) y = up(Math.min(...c.map((q) => q.at[1] + q.box[1])) - x.box[3] - gap);
    if (Number.isNaN(x.dx)) x.dx = 0; const down = x.leg !== "up" && !loops.has(x);
    for (let k = 0; k < 4000; k++) { const s = x.leg || loops.has(x) ? k : Math.ceil(k / 2) * (k % 2 ? 1 : -1), at = r4(Math.round((y + (x.leg || loops.has(x) ? (down ? -s : s) : -s) * GRID) / GRID) * GRID), b = move(x.box, [x.dx, at]); if (c.every((q) => !meets(b, move(q.box, [q.dx, q.at[1]]), gap))) { x.at = [0, at]; break; } }
    c.push(x);
  }
  // Give each column the room it needs, and wires room between them.
  let x = 0; const cols = [...columns.keys()].sort((a, b) => a - b);
  cols.forEach((c, i) => {
    const l = columns.get(c)!, b = over(l.map((q) => move(q.box, [q.dx, 0]))); if (i) { const crossing = [...on.values()].filter((q) => Math.min(...q.map((z) => z.col)) < c && Math.max(...q.map((z) => z.col)) >= c).length; x += u(Math.min(7, 1 + Math.ceil(crossing / 2))); }
    const at = up(x - b[0]); for (const q of l) q.at = [r4(at + q.dx), q.at[1]]; x = at + b[2];
  });
  const placed = all.flatMap((q) => q.parts.map((p): Part => ({ ...p, symbol: { ...p.symbol!, at: add(p.symbol!.at, q.at) } }))), wires = all.flatMap((q) => q.wires.map((w) => ({ ...w, path: w.path.map((p) => add(p, q.at)) }))), labels = all.flatMap((q) => q.labels.map((l) => ({ ...l, at: add(l.at, q.at) })));
  // Then the wires, the short ones first.
  const f = new Field(); for (const p of placed) { for (const e of ends(j.book, p)) f.pin(e, j.of.get(pinKey(e))); f.part(j.book, p); const w = words(j.book, p); f.box(wordBox(w.name.at, w.name.align, p.name)); if (p.value) f.box(wordBox(w.value.at, w.value.align, p.value)); }
  for (const w of wires) f.wire(w.path, w.net); for (const l of labels) { f.point(l.at, l.text); f.box(grow(labelBox(l), -0.2)); }
  const todo = [...on].map(([net, l]) => { const pins = l.flatMap((q) => q.out.filter((o) => o.net === net).map((o) => ({ at: add(o.at, q.at), turn: o.turn }))), b = boxOf(pins.map((p) => p.at)); return { net, pins, size: b[2] - b[0] + b[3] - b[1] }; }).filter((t) => t.pins.length > 1).sort((a, b) => a.size - b.size);
  for (const t of todo) {
    const tree: P[] = [t.pins[0].at], wait = t.pins.slice(1), mine: Wire[] = [];
    while (wait.length) {
      let k = 0, low = Infinity; wait.forEach((p, i) => { for (const q of tree) { const c = Math.abs(p.at[0] - q[0]) + Math.abs(p.at[1] - q[1]); if (c < low) { low = c; k = i; } } }); const [p] = wait.splice(k, 1); if (tree.some((q) => same(p.at, q))) continue;
      const path = tree.length === 1 ? connect(f, p.at, tree[0], t.net, p.turn, t.pins[0].turn) : f.search(p.at, tree, t.net, p.turn, undefined, 14); if (!path || f.cost(path, t.net) > low * 3 + 150) continue; // It stays told by name.
      mine.push({ net: t.net, path }); f.wire(path, t.net); for (let i = 1; i < path.length; i++) { const a = path[i - 1], b = path[i], n = Math.round(Math.hypot(b[0] - a[0], b[1] - a[1]) / GRID); for (let s = 0; s <= n; s++) tree.push([r4(a[0] + ((b[0] - a[0]) * s) / (n || 1)), r4(a[1] + ((b[1] - a[1]) * s) / (n || 1))]); }
    }
    wires.push(...mine);
  }
  return { parts: placed, wires, labels, box: over([...all.map((q) => move(q.box, q.at)), ...wires.map((w) => boxOf(w.path))]) };
}

/** Parts that only touch supplies: each regulator with what is at its input before it and what is at its output after it. */
function power(j: Job, parts: Part[]): Block | null {
  if (!parts.length) return null; const { units, rest } = legs(j, []), left = new Set(parts), row: Unit[] = []; void units; void rest;
  const net = (p: Part, k: "supply" | "ground") => j.book.of(p).pins.map((q) => j.of.get(`${p.id}/${q.pin}`)).filter((n): n is string => !!n && signOf(n) === k), one = (p: Part) => single(j, pose(j.book, p, (e) => upright(j.of.get(pinKey(e)))));
  const small = (p: Part) => j.book.of(p).pins.length === 2 && !/^(connector|header|usb|jack|terminal|battery)/.test(p.kind);
  for (const p of parts) { if (small(p)) continue; left.delete(p); const e = ends(j.book, stand(p, 0, false)), side = (t: number) => new Set(e.filter((x) => x.turn === t).map((x) => j.of.get(pinKey(x)))), a = side(180), b = side(0), take = (s: Set<string | undefined>) => [...left].filter((q) => small(q) && net(q, "supply").some((n) => s.has(n))).slice(0, 4).map((q) => { left.delete(q); return one(q); }); if (e.length > 2) row.push(...take(a), one(p), ...take(b)); else row.push(one(p)); }
  for (const p of [...left].sort((a, b) => (net(a, "supply")[0] ?? "").localeCompare(net(b, "supply")[0] ?? ""))) row.push(one(p));
  let x = 0, y = 0, low = 0; const wide_ = Math.max(180, Math.sqrt(row.length) * 60);
  for (const q of row) { if (x > wide_) { x = 0; y = low - u(2); } const at: P = [up(x - q.box[0]), r4(-up(-y + q.box[3]))]; q.at = at; x = at[0] + q.box[2] + GRID * 0.8; low = Math.min(low, at[1] + q.box[1]); }
  return { parts: row.flatMap((q) => q.parts.map((p): Part => ({ ...p, symbol: { ...p.symbol!, at: add(p.symbol!.at, q.at) } }))), wires: row.flatMap((q) => q.wires.map((w) => ({ ...w, path: w.path.map((p) => add(p, q.at)) }))), labels: row.flatMap((q) => q.labels.map((l) => ({ ...l, at: add(l.at, q.at) }))), box: over(row.map((q) => move(q.box, q.at))) };
}

/** Gives a place to every part that has none, on the sheet named. The same design comes back when none is missing. */
export function arrange(d0: Design, book: Book, sheet = 0): Design {
  const lost = d0.parts.filter((p) => !p.symbol && drawn(p)); if (!lost.length) return d0;
  const d: Design = d0.sheets.length ? d0 : { ...d0, sheets: [{ name: "Main", wires: [], labels: [], notes: [] }] }, ids = new Set(lost.map((p) => p.id)), j: Job = { d, book, of: netOf(d), nets: new Map(d.nets.map((n) => [n.name, n])), told: new Set() };
  // Nets that many share, or that also lead to parts already drawn, are told by name.
  for (const n of d.nets) if (signOf(n.name) === "flag") { const here = n.pins.filter((p) => ids.has(p.part)).length; if (here && (here > 9 || here < n.pins.length)) j.told.add(n.name); }
  const signal = (p: Part) => book.of(p).pins.some((q) => { const n = j.of.get(`${p.id}/${q.pin}`); return n && signOf(n) === "flag"; }), list = groups(j, lost.filter(signal)), blocks = [power(j, lost.filter((p) => !signal(p))), ...list.map((g) => block(j, g))].filter((b): b is Block => !!b);
  const area = blocks.reduce((a, b) => a + (b.box[2] - b.box[0] + 12) * (b.box[3] - b.box[1] + 12), 0), row = Math.max(Math.sqrt(area * 1.7), ...blocks.map((b) => b.box[2] - b.box[0])), s = d.sheets[sheet];
  const old = [...d.parts.filter((p) => p.symbol?.sheet === sheet).map((p) => whole(book, p)), ...s.wires.map((w) => boxOf(w.path)), ...s.labels.map(labelBox), ...s.notes.map((n) => wordBox(n.at, "left", n.text))], start = old.length ? over(old) : null;
  let x = start ? start[0] : 0, y = start ? start[1] - u(4) : 0, low = y; const x0 = x, parts = new Map<number, Part>(), wires: Wire[] = [], labels: Label[] = [];
  for (const b of blocks) { if (x > x0 && x - x0 + b.box[2] - b.box[0] > row + 1) { x = x0; y = low - u(4); } const at: P = [r4(up(x - b.box[0])), r4(-up(-(y - b.box[3])))]; for (const p of b.parts) parts.set(p.id, { ...p, symbol: { ...p.symbol!, sheet, at: add(p.symbol!.at, at) } as Spot }); wires.push(...b.wires.map((w) => ({ ...w, path: w.path.map((p) => add(p, at)) }))); labels.push(...b.labels.map((l) => ({ ...l, at: add(l.at, at) }))); x = at[0] + b.box[2] + u(4); low = Math.min(low, at[1] + b.box[1]); }
  return agree({ ...d, parts: d.parts.map((p) => parts.get(p.id) ?? p), sheets: d.sheets.map((h, i) => (i === sheet ? { ...h, wires: [...h.wires, ...wires], labels: [...h.labels, ...labels] } : h)) }, book);
}
/** Lays a whole sheet out again. The nets stay as they are; notes stay where they stand. */
export function relay(d: Design, book: Book, sheet: number): Design { return arrange({ ...d, parts: d.parts.map((p) => (p.symbol?.sheet === sheet ? { ...p, symbol: null } : p)), sheets: d.sheets.map((s, i) => (i === sheet ? { ...s, wires: [], labels: [] } : s)) }, book, sheet); }
