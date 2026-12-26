/** What a part looks like on the diagram, where its pins end, and which nets are supplies. */
import type { Design, Label, P, Part, PinKind, Symbol } from "../types";

/** Half the space between two pins: everything that joins stands on GRID. */
export const GRID = 2.54;
export const snap = (n: number, q = GRID) => Math.round(Math.round(n / q) * q * 1e4) / 1e4;
export const snapP = (p: P, q = GRID): P => [snap(p[0], q), snap(p[1], q)];
/** Two points with the same key are the same point. */
export const key = (p: P) => `${Math.round(p[0] * 100)},${Math.round(p[1] * 100)}`;
export const same = (a: P, b: P) => Math.abs(a[0] - b[0]) < 0.006 && Math.abs(a[1] - b[1]) < 0.006;
const tidy = (n: number) => Math.round(n * 1e4) / 1e4 + 0;

export type Spot = NonNullable<Part["symbol"]>;
/** Mirror first, then turn left, then move. */
export function put(s: Spot, p: P): P {
  const x = s.mirror ? -p[0] : p[0], y = p[1], t = (((Math.round(s.turn / 90) % 4) + 4) % 4) as 0 | 1 | 2 | 3;
  const [a, b] = t === 0 ? [x, y] : t === 1 ? [-y, x] : t === 2 ? [-x, -y] : [y, -x];
  return [tidy(a + s.at[0]), tidy(b + s.at[1])];
}
/** Which way something that points along `turn` on the symbol points on the diagram, in degrees. */
export const facing = (s: Spot, turn: number) => ((((s.mirror ? 180 - turn : turn) + s.turn) % 360) + 360) % 360;
export const way = (turn: number): P => ([[1, 0], [0, 1], [-1, 0], [0, -1]] as P[])[(((Math.round(turn / 90) % 4) + 4) % 4)];

export type Box = [number, number, number, number];
export const boxOf = (l: P[]): Box => l.reduce<Box>((b, p) => [Math.min(b[0], p[0]), Math.min(b[1], p[1]), Math.max(b[2], p[0]), Math.max(b[3], p[1])], [Infinity, Infinity, -Infinity, -Infinity]);
export const grow = (b: Box, n: number): Box => [b[0] - n, b[1] - n, b[2] + n, b[3] + n];
export const meets = (a: Box, b: Box, gap = 0) => a[0] < b[2] + gap && b[0] < a[2] + gap && a[1] < b[3] + gap && b[1] < a[3] + gap;
export const holds = (b: Box, p: P) => p[0] >= b[0] && p[0] <= b[2] && p[1] >= b[1] && p[1] <= b[3];

export type End = { part: number; pin: string; name: string; at: P; /** Which way the wire leaves, in degrees. */ turn: number; does: PinKind };

/** A kind of part that only exists for the simulator has no place on the diagram. */
export const drawn = (p: Part) => p.kind !== "sim_source";

/** The symbols by kind. A kind nobody knows gets a plain box with the pins its nets mention. */
export class Book {
  private known = new Map<string, Symbol>();
  private made = new Map<number, { pins: Set<string>; kind: string; symbol: Symbol }>();
  private bodies = new WeakMap<Symbol, Box>();
  constructor(list: Symbol[] = []) { for (const s of list) this.known.set(s.kind, s); }
  /** What a design brings with it comes before the library. */
  with(design: Design): Book {
    const own = design.symbols;
    if (own?.length) { let new_ = false; for (const s of own) if (this.known.get(s.kind) !== s) { this.known.set(s.kind, s); new_ = true; } if (new_) this.made.clear(); }
    const odd = design.parts.filter((p) => !this.known.has(p.kind)); if (!odd.length) return this;
    const pins = new Map<number, string[]>(); for (const p of odd) pins.set(p.id, []);
    for (const n of design.nets) for (const q of n.pins) pins.get(q.part)?.push(q.pin);
    for (const p of odd) {
      const was = this.made.get(p.id), old = was?.kind === p.kind ? was : undefined, l = pins.get(p.id)!;
      if (old && l.every((x) => old.pins.has(x))) continue;
      const all = new Set([...(old?.pins ?? []), ...l]), top = Math.max(0, ...[...all].map(Number).filter(Number.isInteger)); for (let i = 1; i <= Math.min(top, 400); i++) all.add(String(i));
      this.made.set(p.id, { pins: all, kind: p.kind, symbol: plainBox(p.kind, [...all]) });
    }
    return this;
  }
  has(kind: string) { return this.known.has(kind); }
  get kinds() { return [...this.known.values()]; }
  of(p: { id: number; kind: string }): Symbol { return this.known.get(p.kind) ?? this.made.get(p.id)?.symbol ?? plainBox(p.kind, ["1", "2"]); }
  /** The drawing itself, without its pins' wires, as the symbol has it. */
  body(s: Symbol): Box {
    let b = this.bodies.get(s); if (b) return b;
    // The legs that lead to the pins are not part of it.
    const legs = new Set(s.pins.map((p) => key(p.at))), l: P[] = [...s.lines.flat().filter((p) => !legs.has(key(p))), ...s.circles.flatMap(([c, r]): P[] => [[c[0] - r, c[1] - r], [c[0] + r, c[1] + r]])];
    b = l.length ? boxOf(l) : s.pins.length ? boxOf(s.pins.map((p) => p.at)) : [-GRID, -GRID, GRID, GRID]; this.bodies.set(s, b); return b;
  }
}
const order = (a: string, b: string) => a.localeCompare(b, "en", { numeric: true });
export function plainBox(kind: string, pins: string[], names: Record<string, string> = {}): Symbol {
  const l = [...pins].sort(order), left = Math.ceil(l.length / 2), g = GRID, h = Math.max(1, left), top = Math.floor((h - 1) / 2) * g, w = 3 * g;
  const at = (i: number): P => (i < left ? [-w - g, top - i * g] : [w + g, top - (i - left) * g]);
  const y0 = top + g, y1 = top - h * g;
  return { kind, label: kind, prefix: "U", footprints: [], circles: [], lines: [[[-w, y0], [w, y0], [w, y1], [-w, y1], [-w, y0]], ...l.map((_, i): P[] => [at(i), [i < left ? -w : w, at(i)[1]]])], pins: l.map((pin, i) => ({ pin, name: names[pin] ?? "", at: at(i).map(tidy) as P, turn: i < left ? 180 : 0, does: "passive" })) };
}

/** Where a part's pins end on the diagram. */
export function ends(book: Book, p: Part): End[] {
  const s = p.symbol; if (!s) return [];
  return book.of(p).pins.map((q) => ({ part: p.id, pin: q.pin, name: q.name, at: put(s, q.at), turn: facing(s, q.turn), does: q.does }));
}
/** The drawing's box on the diagram, without the text beside it. */
export function body(book: Book, p: Part): Box { const s = p.symbol!, b = book.body(book.of(p)); return boxOf([put(s, [b[0], b[1]]), put(s, [b[2], b[3]])]); }
/** With its pins. */
export function whole(book: Book, p: Part): Box { const b = body(book, p); return boxOf([[b[0], b[1]], [b[2], b[3]], ...ends(book, p).map((e) => e.at)]); }

/** How high the letters are, and about how wide a line of them is. */
export const TEXT = 1.5;
export const wide = (t: string, h = TEXT) => t.length * h * 0.62;

/** Where its name and value are written: beside a standing part, above and below a lying one. */
export function words(book: Book, p: Part): { name: { at: P; align: "left" | "center" }; value: { at: P; align: "left" | "center" } } {
  const b = body(book, p), l = ends(book, p), used = (t: number) => l.some((e) => e.turn === t);
  const cx = (b[0] + b[2]) / 2, cy = (b[1] + b[3]) / 2;
  if ((used(90) || used(270)) && !used(0)) return { name: { at: [b[2] + 0.9, cy + 1.1], align: "left" }, value: { at: [b[2] + 0.9, cy - 1.1], align: "left" } };
  if (used(90) || used(270)) return { name: { at: [b[2] + 0.7, b[3] + 0.9], align: "left" }, value: { at: [b[2] + 0.7, b[1] - 0.9], align: "left" } };
  return { name: { at: [cx, b[3] + 1.3], align: "center" }, value: { at: [cx, b[1] - 1.3], align: "center" } };
}
export function wordBox(at: P, align: "left" | "center", text: string, h = TEXT): Box { const w = wide(text, h); const x = align === "left" ? at[0] : at[0] - w / 2; return [x, at[1] - h * 0.6, x + w, at[1] + h * 0.6]; }
/** Everything the part covers, its words too. */
export function room(book: Book, p: Part): Box {
  const b = whole(book, p), w = words(book, p), v = shownValue(p);
  return [b, wordBox(w.name.at, w.name.align, p.name), ...(v ? [wordBox(w.value.at, w.value.align, v)] : [])].reduce((a, c) => [Math.min(a[0], c[0]), Math.min(a[1], c[1]), Math.max(a[2], c[2]), Math.max(a[3], c[3])]);
}
export const shownValue = (p: Part) => p.value;

// ---- Supplies ----

export const isGround = (n: string) => /^([adps]?gnd([ads]|\d+|[_-]\w+)?|vss[ad]?|0v|earth|chassis)$/i.test(n);
export const isSupply = (n: string) => !isGround(n) && /^([+-]\d+(\.\d+)?v?|[+-]?\d+(\.\d+)?v|[+-]?\d+v\d+|(v(cc|dd|ee|pp|aa|bat|batt|bus|in|sys|io|usb|motor|mot|m|core)|avcc|avdd|dvdd|v\+|v-|\+?batt?\+?)[ad]?\d*)([_-]\w+)?$/i.test(n);
/** Drawn as a ground sign, a supply bar or a named flag. */
export const signOf = (text: string): "ground" | "supply" | "flag" => (isGround(text) ? "ground" : isSupply(text) ? "supply" : "flag");
/** The box a label covers. `turn` is the way it points away from the wire: a flag to the right is 0, a supply stands up at 0 and a ground hangs down at 0. */
export function labelBox(l: Label): Box {
  const k = signOf(l.text), w = wide(l.text), s: Spot = { sheet: 0, at: l.at, turn: l.turn, mirror: false };
  if (k === "flag") return boxOf([put(s, [0, -1.1]), put(s, [w + 2.4, 1.1])]);
  const half = Math.max(1.27, w / 2), g = GRID, sideways = Math.round(l.turn / 90) % 2 !== 0;
  if (sideways) return boxOf([put(s, [-1.27, 0]), put(s, k === "ground" ? [1.27, -g - w - 0.6] : [1.27, g + w + 0.6])]);
  return boxOf([put(s, [-half, 0]), put(s, [half, k === "ground" ? -g - TEXT - 0.4 : g + TEXT + 0.2])]);
}
/** A label at the end of a pin or wire that leaves along `dir` degrees. */
export function labelTurn(text: string, dir: number): number { const k = signOf(text), d = ((dir % 360) + 360) % 360; return k === "flag" ? d : k === "supply" ? (d + 270) % 360 : (d + 90) % 360; }
