/** The circuit diagram: parts, wires and names on sheets. What is joined is kept in `wiring.ts`, the edits in `edit.ts`. */
import { type CSSProperties, type ComponentType, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { RibbonBar } from "@/components/RibbonBar";
import { Button } from "@/components/ui/button";
import { Dialog } from "@/components/ui/dialog";
import { DropdownMenu } from "@/components/ui/dropdown-menu";
import { IconButton } from "@/components/ui/icon-button";
import { Tooltip } from "@/components/ui/tooltip";
import { ask, type Design, type Finding, type Footprint, type Label, type P, type PageProps, type Symbol } from "../types";
import { ART } from "./art";
import { arrange, relay } from "./auto.ts";
import { type Act, addLabel, addParts, addSheet, addWire, badName, bring, carry, type Chosen, type Clip, copy, count, facingAt, middle, mirrored, newPart, none, paste, quarter, relabel, remove, removeSheet, renameNet, renumber, setPart, shift, slide, then, toSheet, transform } from "./edit.ts";
import { drawLabel, drawPart, drawScene, dots, type Eye, grid, lines, noteBox, type Scene, sceneOf, span, toScreen, toWorld, tones } from "./paint.ts";
import { Side } from "./Side";
import { body, Book, type Box, boxOf, drawn, GRID, grow, holds, isGround, isSupply, key, labelBox, meets, same, signOf, snapP, wordBox, words } from "./symbols.ts";
import { agree, isAuto, on, patchSheet, type Settled } from "./wiring.ts";
import "./schematic.css";

type Hit = { t: "part" | "label" | "note" | "wire"; i: number; /** Which straight piece of the wire, or which text of the part. */ k?: number; on?: "name" | "value" } | { t: "pin"; at: P };
type Tool = "pick" | "wire" | "label" | "note";
/** What hangs on the pointer until it is put down. */
type Held = { t: "part"; kind: string; value: string; footprint: string; fields: Record<string, string>; own: { symbols: Symbol[]; footprints: Footprint[] }; act: Act } | { t: "sign"; text: string; turn: number | null } | { t: "clip"; clip: Clip; act: Act; c: P };
type Drag = { x: number; y: number; moved: boolean } & ({ t: "pan" } | { t: "box"; a: P } | { t: "move"; a: P; act: Act; click: Hit | null; lifted?: boolean } | { t: "slide"; w: number; k: number; click: Hit } | { t: "wire" });
type Editing = { t: "name" | "value"; id: number } | { t: "label" | "note"; i: number } | { t: "net"; net: string } | { t: "new"; what: "label" | "note"; at: P };
type Own = { sheet: number; wires: string[]; labels: string[]; notes: string[] };
type Library = ComponentType<{ open: boolean; onClose: () => void; onPick: (kind: string, value: string, footprint: string, fields?: Record<string, string>) => void }>;

// The picker of the component library, as soon as it is there.
const shelf = import.meta.glob<{ Library?: Library }>("../library/Library.tsx");
const wireKey = (w: { path: P[] }) => w.path.map(key).join(" "), labelKey = (l: Label) => `${l.text}@${key(l.at)}`;
const nothing: Act = shift([0, 0]);
/** Kept over closing and opening the page, so that a copy goes from one circuit to another. */
let clipboard: Clip | null = null;
const typing = (e: Event) => { const t = e.target as HTMLElement; return !!t.closest?.("input, textarea, select, [contenteditable], [role=dialog], dialog, [role=menu], [role=listbox]"); };
const listed = (l: string[]) => (l.length < 4 ? l.join(", ").replace(/, ([^,]*)$/, " and $1") : `${l.length} parts`);

export function Schematic({ design, change, pick, setPick, inset, side, dark, locked, say }: PageProps) {
  // ---- What there is ----
  const [symbols, setSymbols] = useState<Symbol[] | null>(null), [extra, setExtra] = useState<Symbol[]>([]), asked = useRef("");
  const kinds = useMemo(() => [...new Set(design.parts.map((p) => p.kind))].sort().join("|"), [design.parts]);
  useEffect(() => { let on = true; if (asked.current === kinds && symbols) return; asked.current = kinds; ask<{ symbols: Symbol[] }>("library", "symbols", design).then((r) => on && setSymbols(r.symbols), () => on && setSymbols((s) => s ?? [])); return () => { on = false; }; }, [kinds]); // eslint-disable-line
  const book = useMemo(() => new Book([...(symbols ?? []), ...extra]), [symbols, extra]);
  /** The design with a place for every part. Nothing is written until the person changes something. */
  const shown = useMemo(() => { book.with(design); return symbols ? arrange(agree(design, book), book) : agree(design, book); }, [design, book, symbols]);
  const [at, setSheet] = useState(0), sheet = Math.min(at, shown.sheets.length - 1), S = shown.sheets[sheet], scene = useMemo(() => sceneOf(shown, book, sheet), [shown, book, sheet]);

  // ---- What is chosen ----
  const [own, setOwn] = useState<Own>({ sheet: 0, wires: [], labels: [], notes: [] }), mine = useRef<PageProps["pick"] | null>(null);
  const chosen: Chosen = useMemo(() => {
    const here = new Set(shown.parts.filter((p) => p.symbol?.sheet === sheet).map((p) => p.id)), find = <T,>(l: T[], k: (t: T) => string, keys: string[]) => { const s = new Set(keys); return new Set(keys.length ? l.flatMap((x, i) => (s.has(k(x)) ? [i] : [])) : []); }, mineHere = own.sheet === sheet;
    return { parts: new Set(pick.parts.filter((i) => here.has(i))), wires: find(S.wires, wireKey, mineHere ? own.wires : []), labels: find(S.labels, labelKey, mineHere ? own.labels : []), notes: find(S.notes, labelKey, mineHere ? own.notes : []) };
  }, [pick.parts, own, shown, sheet]); // eslint-disable-line
  const choose = (c: Partial<Chosen>, nets: string[] = [], d: Design = shown, i = sheet) => {
    const f = none(c), s = d.sheets[i]; setOwn({ sheet: i, wires: [...f.wires].map((k) => wireKey(s.wires[k])), labels: [...f.labels].map((k) => labelKey(s.labels[k])), notes: [...f.notes].map((k) => labelKey(s.notes[k])) });
    const p = { parts: [...f.parts], nets: [...new Set([...nets, ...[...f.wires].map((k) => s.wires[k].net), ...[...f.labels].map((k) => s.labels[k].text)])] }; mine.current = p; setPick(p);
  };

  // ---- Changing it ----
  const [ask_, setAsk] = useState<{ names: string[]; go: (keep: string) => void } | null>(null);
  /** One step: `f` gets the names chosen to stay so far, and is asked again when two more must become one. */
  const step = (label: string, f: (keep: string[]) => Settled, after?: (d: Design) => void, keep: string[] = []) => {
    if (locked) return say("The circuit cannot be changed right now.", true);
    const r = f(keep); if (r.ask) return setAsk({ names: r.ask, go: (k) => { setAsk(null); step(label, f, after, [...keep, k]); } });
    if (r.design !== shown) { c.byHand = true; change(r.design, label); } after?.(r.design);
  };
  const plain = (label: string, next: Design, after?: (d: Design) => void) => step(label, () => ({ design: next, ask: null }), after);
  const nameOf = (id: number) => shown.parts.find((p) => p.id === id)?.name ?? "";
  const what = (c: Chosen) => (c.parts.size ? listed([...c.parts].map(nameOf)) : c.labels.size === 1 && count(c) === 1 ? S.labels[[...c.labels][0]].text : c.notes.size === count(c) ? "a note" : c.wires.size === count(c) ? (c.wires.size > 1 ? "wires" : "a wire") : "a few things");

  // ---- The view ----
  const base = useRef<HTMLCanvasElement>(null), top = useRef<HTMLCanvasElement>(null), tip = useRef<HTMLDivElement>(null), coords = useRef<HTMLSpanElement>(null), zoomed = useRef<HTMLSpanElement>(null);
  const [tool, setTool] = useState<Tool>("pick"), [held, setHeld_] = useState<Held | null>(null), [editing, setEditing] = useState<Editing | null>(null), [picker, setPicker] = useState(false), [menu, setMenu] = useState<P | null>(null), [naming, setNaming] = useState(-1), [found, setFound] = useState<Finding[] | null>(null), [Shelf, setShelf] = useState<{ it: Library } | null>(null), [, setLines] = useState(0);
  const c = useRef({ eye: { x: 0, y: 0, k: 4, W: 0, H: 0 } as Eye, eyes: new Map<number, Eye>(), sheet: 0, fitted: "", px: [0, 0] as P, on: false, drag: null as Drag | null, hover: null as Hit | null, path: null as P[] | null, flip: false, frame: 0, wheel: { at: 0, mouse: false }, pinch: 0, byHand: false, space: false, last: "", preview: null as { d: Design; sc: Scene; ask: string[] | null } | null, still: "", done: 0 }).current;
  const setHeld = (h: Held | null) => { c.path = null; setHeld_(h); if (h) setTool("pick"); };
  const live = useRef({} as { shown: Design; book: Book; scene: Scene; chosen: Chosen; pick: PageProps["pick"]; sheet: number; tool: Tool; held: Held | null; dark: boolean; inset: PageProps["inset"]; editing: Editing | null; found: Finding[] | null; side: boolean });
  live.current = { shown, book, scene, chosen, pick, sheet, tool, held, dark, inset, editing, found, side };
  const world = (p: P) => toWorld(c.eye, p), spot = () => snapP(world(c.px));

  const paint = (all = true) => { if (all) c.still = ""; if (!c.frame) c.frame = requestAnimationFrame(() => { c.frame = 0; draw(); }); };
  const look = (e: Partial<Eye>) => { c.eye = { ...c.eye, ...e, k: Math.min(60, Math.max(0.25, e.k ?? c.eye.k)) }; if (zoomed.current) zoomed.current.textContent = `${Math.round((c.eye.k / 4) * 100)}%`; setEditing((x) => (x ? { ...x } : x)); paint(); };
  const fit = (b = span(live.current.scene)) => {
    const { inset: n } = live.current, box = b ?? ([-60, -40, 60, 40] as Box), T = 206, B = 104, w = Math.max(120, c.eye.W - n.left - n.right - 60), h = Math.max(120, c.eye.H - T - B), k = Math.min(b ? 9 : 5, w / Math.max(1, box[2] - box[0] + 6), h / Math.max(1, box[3] - box[1] + 6));
    look({ k, x: (box[0] + box[2]) / 2 - (n.left - n.right) / 2 / k, y: (box[1] + box[3]) / 2 + (T - B) / 2 / k });
  };
  const zoom = (f: number, p: P = [(c.eye.W + inset.left - inset.right) / 2, c.eye.H / 2]) => { const w = world(p), k = Math.min(60, Math.max(0.25, c.eye.k * f)); look({ k, x: w[0] - (p[0] - c.eye.W / 2) / k, y: w[1] + (p[1] - c.eye.H / 2) / k }); };
  /** Brings a place into view, and leaves the view alone when it is there already. */
  const show = (b: Box) => { const n = live.current.inset, a = toScreen(c.eye, [b[0], b[3]]), z = toScreen(c.eye, [b[2], b[1]]); if (a[0] > n.left + 10 && a[1] > 200 && z[0] < c.eye.W - n.right - 10 && z[1] < c.eye.H - 90 && c.eye.k > 1.2) return; look({ k: Math.max(4, Math.min(9, c.eye.k)), x: (b[0] + b[2]) / 2 - (n.left - n.right) / 2 / Math.max(4, Math.min(9, c.eye.k)), y: (b[1] + b[3]) / 2 }); };
  const go = (i: number) => { if (i !== live.current.sheet) { stop(); setSheet(i); } };

  /** How a wire goes from the last corner to the pointer. It leaves a pin the way the pin points. */
  const leg = (a: P, b: P): P[] => {
    if (Math.abs(a[0] - b[0]) < 0.01 || Math.abs(a[1] - b[1]) < 0.01) return [a, b]; const e = live.current.scene.pins.find((x) => same(x.at, a)), goal = live.current.scene.pins.find((x) => same(x.at, b)), first = c.path && c.path.length > 1 ? null : e;
    let flat = first ? first.turn % 180 === 0 : goal ? goal.turn % 180 !== 0 : Math.abs(a[0] - b[0]) >= Math.abs(a[1] - b[1]); if (c.flip) flat = !flat; return [a, flat ? [b[0], a[1]] : [a[0], b[1]], b];
  };
  const drawing = (): P[] | null => (c.path ? [...c.path.slice(0, -1), ...leg(c.path.at(-1)!, spot())] : null);

  const clear = (el: HTMLCanvasElement) => { const g = el.getContext("2d")!, r = devicePixelRatio || 1; g.setTransform(r, 0, 0, r, 0, 0); g.clearRect(0, 0, c.eye.W, c.eye.H); return g; };
  const draw = () => {
    const v = live.current, e = c.eye; if (!base.current || !top.current || !e.W) return; const t0 = performance.now(), t = tones(v.dark), sc = c.preview?.sc ?? v.scene, nets = new Set(v.pick.nets);
    const stamp = `${v.dark}|${v.sheet}`; if (c.still !== stamp) {
      c.still = stamp; const g = clear(base.current), h = v.editing, moved = c.preview ? none({ parts: v.chosen.parts }) : v.chosen; grid(g, e, v.dark);
      drawScene(g, e, v.book, sc, { t, parts: moved.parts, wires: moved.wires, labels: moved.labels, notes: moved.notes, nets, hide: h && "id" in h ? h.t + h.id : h && "i" in h ? h.t + h.i : undefined }); marks(g, t);
    }
    const g = clear(top.current), w = Math.max(1.2, e.k * 0.2), d = c.drag, path = drawing();
    if (d?.t === "box" && d.moved) { const a = toScreen(e, d.a), cross = c.px[0] < a[0], col = cross ? "76,175,110" : "80,140,245"; g.fillStyle = `rgba(${col},.13)`; g.strokeStyle = `rgb(${col})`; g.lineWidth = 1; g.setLineDash(cross ? [5, 4] : []); g.fillRect(a[0], a[1], c.px[0] - a[0], c.px[1] - a[1]); g.strokeRect(a[0] + 0.5, a[1] + 0.5, c.px[0] - a[0], c.px[1] - a[1]); g.setLineDash([]); }
    if (path) { lines(g, e, [path], t.accent, w * 1.2); dots(g, e, [path[0]], t.accent, Math.max(2.5, e.k * 0.4)); }
    const at = spot();
    if (v.held && c.on && !d) {
      const h = v.held;
      if (h.t === "part") drawPart(g, e, v.book, { id: -1, name: v.book.of({ id: -1, kind: h.kind }).prefix, kind: h.kind, value: h.value, footprint: "", fields: {}, skip: false, place: null, symbol: then(h.act, shift(at)).spot({ sheet: v.sheet, at: [0, 0], turn: 0, mirror: false }) }, { t, parts: new Set(), nets, ghost: true });
      if (h.t === "sign") drawLabel(g, e, { text: h.text, at, turn: h.turn ?? facingAt(v.shown, v.book, v.sheet, at, h.text) }, t, t.accent);
      if (h.t === "clip") { const a = then(h.act, shift([at[0] - h.c[0], at[1] - h.c[1]])); lines(g, e, h.clip.wires.map((x) => x.path.map(a.p)), t.accent, w); for (const p of h.clip.parts) drawPart(g, e, v.book, { ...p, symbol: a.spot(p.symbol!) }, { t, parts: new Set(), nets, ghost: true }); for (const l of h.clip.labels) drawLabel(g, e, { ...l, at: a.p(l.at) }, t, t.accent); }
    }
    // The spot a wire would start or end at.
    if (c.on && !d && (path || v.tool === "wire" || v.tool === "label" || c.hover?.t === "pin" || v.held?.t === "sign")) { const p = c.hover?.t === "pin" && !path ? c.hover.at : at, q = toScreen(e, p), hot = v.scene.pins.some((x) => same(x.at, p)) || v.shown.sheets[v.sheet].wires.some((x) => x.path.some((_, i) => i > 0 && on(p, x.path[i - 1], x.path[i]))); g.strokeStyle = t.accent; g.lineWidth = 1.6; g.beginPath(); g.arc(q[0], q[1], hot ? Math.max(5, e.k * 0.8) : 2.5, 0, Math.PI * 2); g.stroke(); }
    c.done = performance.now() - t0;
  };
  /** Where the findings stand on this sheet. */
  const places = () => { const v = live.current; return (v.found ?? []).flatMap((f): { f: Finding; at: P }[] => { const p = v.shown.parts.find((x) => f.parts.includes(x.id) && x.symbol?.sheet === v.sheet); if (f.at && (p || !f.parts.length)) return [{ f, at: f.at }]; if (!p) return []; const b = body(v.book, p); return [{ f, at: [b[0], b[3]] }]; }); };
  const marks = (g: CanvasRenderingContext2D, t: ReturnType<typeof tones>) => { if (c.preview) return; for (const { f, at } of places()) { const q = toScreen(c.eye, at); g.fillStyle = f.bad ? t.bad : t.warn; g.beginPath(); g.arc(q[0], q[1], 7, 0, Math.PI * 2); g.fill(); g.fillStyle = live.current.dark && !f.bad ? "#1a1a1d" : "#fff"; g.font = "700 10px Inter, system-ui, sans-serif"; g.textAlign = "center"; g.textBaseline = "middle"; g.fillText("!", q[0], q[1] + 0.5); } };

  // ---- What is under the pointer ----
  const under = (): Hit | null => {
    const v = live.current, p = world(c.px), r = Math.max(5 / c.eye.k, 0.5), s = v.shown.sheets[v.sheet], near = Math.min(GRID * 0.45, 8 / c.eye.k); if (!v.held && v.tool === "pick") for (const e of v.scene.pins) if (Math.hypot(e.at[0] - p[0], e.at[1] - p[1]) < near) return { t: "pin", at: e.at };
    if (v.tool === "pick") for (const q of v.scene.loose) if (Math.hypot(q[0] - p[0], q[1] - p[1]) < near) return { t: "pin", at: q };
    for (const { p: x } of v.scene.parts) { const w = words(v.book, x); if (holds(wordBox(w.name.at, w.name.align, x.name), p)) return { t: "part", i: x.id, on: "name" }; if (x.value && holds(wordBox(w.value.at, w.value.align, x.value), p)) return { t: "part", i: x.id, on: "value" }; }
    for (let i = 0; i < s.labels.length; i++) if (holds(grow(labelBox(s.labels[i]), 0.1), p)) return { t: "label", i };
    let best: Hit | null = null, size = Infinity; for (const { p: x } of v.scene.parts) { const b = grow(body(v.book, x), 0.6), a = (b[2] - b[0]) * (b[3] - b[1]); if (holds(b, p) && a < size) { size = a; best = { t: "part", i: x.id }; } } if (best) return best;
    for (let i = 0; i < s.wires.length; i++) { const l = s.wires[i].path; for (let k = 1; k < l.length; k++) { const a = l[k - 1], b = l[k], n = Math.hypot(b[0] - a[0], b[1] - a[1]), u = Math.max(0, Math.min(1, ((p[0] - a[0]) * (b[0] - a[0]) + (p[1] - a[1]) * (b[1] - a[1])) / (n * n || 1))); if (Math.hypot(a[0] + u * (b[0] - a[0]) - p[0], a[1] + u * (b[1] - a[1]) - p[1]) < r) return { t: "wire", i, k: k - 1 }; } }
    for (let i = s.notes.length - 1; i >= 0; i--) if (holds(grow(noteBox(s.notes[i]), 0.3), p)) return { t: "note", i }; return null;
  };
  const has = (h: Hit, x: Chosen) => h.t !== "pin" && (h.t === "part" ? x.parts : h.t === "label" ? x.labels : h.t === "note" ? x.notes : x.wires).has(h.i);
  const only = (h: Hit): Chosen => none(h.t === "part" ? { parts: new Set([h.i]) } : h.t === "label" ? { labels: new Set([h.i]) } : h.t === "note" ? { notes: new Set([h.i]) } : h.t === "wire" ? { wires: new Set([h.i]) } : {});
  const toggled = (h: Hit): Chosen => { const x = live.current.chosen, y = only(h), f = (a: Set<number>, b: Set<number>) => { const n = new Set(a); for (const i of b) if (!n.delete(i)) n.add(i); return n; }; return { parts: f(x.parts, y.parts), wires: f(x.wires, y.wires), labels: f(x.labels, y.labels), notes: f(x.notes, y.notes) }; };

  // ---- Moving ----
  const act = (): Act => { const d = c.drag; if (d?.t !== "move") return nothing; const a = snapP(d.a), b = spot(); return then(d.act, shift([b[0] - a[0], b[1] - a[1]])); };
  const preview = () => {
    const v = live.current, d = c.drag; let k = ""; if (d?.t === "move" && d.moved) k = JSON.stringify([act().p([0, 0]), act().p([1, 0]), act().p([0, 1])]); if (d?.t === "slide" && d.moved) k = `s${key(spot())}`; if (k === c.last) return; c.last = k;
    if (!k) c.preview = null; else if (d?.t === "slide") { const n = slide(v.shown, v.book, v.sheet, d.w, d.k, spot()); if (n) c.preview = { d: n, sc: sceneOf(n, v.book, v.sheet), ask: null }; }
    else { const r = carry(v.shown, v.book, v.sheet, v.chosen, act()), n = r.ask ? transform(v.shown, v.book, v.sheet, v.chosen, act()) : r.design; c.preview = { d: n, sc: sceneOf(n, v.book, v.sheet), ask: r.ask }; }
    paint();
  };
  /** Finds what was moved again, by where it went. */
  const follow = (x: Chosen, a: Act) => { const s = live.current.shown.sheets[live.current.sheet], keep = { parts: x.parts, wires: new Set([...x.wires].map((i) => wireKey({ path: s.wires[i].path.map(a.p) }))), labels: new Set([...x.labels].map((i) => key(a.p(s.labels[i].at)))), notes: new Set([...x.notes].map((i) => key(a.p(s.notes[i].at)))) }; return (d: Design) => { const h = d.sheets[live.current.sheet]; choose({ parts: keep.parts, wires: new Set(h.wires.flatMap((w, i) => (keep.wires.has(wireKey(w)) ? [i] : []))), labels: new Set(h.labels.flatMap((l, i) => (keep.labels.has(key(l.at)) ? [i] : []))), notes: new Set(h.notes.flatMap((l, i) => (keep.notes.has(key(l.at)) ? [i] : []))) }, [], d); }; };
  const apply = (label: string, a: Act, x = chosen) => { const { shown: d, book: b, sheet: i } = live.current; step(label, (keep) => carry(d, b, i, x, a, keep), follow(x, a)); };
  const spin = (how: "turn" | "back" | "mirror") => {
    const f = (o: P): Act => (how === "mirror" ? mirrored(o) : how === "turn" ? quarter(o) : then(quarter(o), then(quarter(o), quarter(o)))), h = live.current.held;
    if (h) { if (h.t === "sign") setHeld_({ ...h, turn: ((h.turn ?? 0) + (how === "back" ? 270 : how === "mirror" ? 180 : 90)) % 360 }); else setHeld_({ ...h, act: then(h.act, f(h.t === "clip" ? h.c : [0, 0])) }); paint(false); return; }
    if (c.drag?.t === "move") { c.drag.act = then(c.drag.act, f(middle(shown, book, sheet, chosen))); c.drag.moved = true; preview(); return; }
    if (count(chosen)) apply(`${how === "mirror" ? "Mirrored" : "Turned"} ${what(chosen)}`, f(middle(shown, book, sheet, chosen)));
  };

  // ---- The pointer ----
  const capture = (e: PointerEvent, d: Drag) => { c.drag = d; try { top.current!.setPointerCapture(e.pointerId); } catch { /* the pointer is gone */ } };
  const hand = () => { const el = top.current; if (!el) return; const v = live.current, h = c.drag?.t === "pan" || c.space ? "pan" : c.path || v.tool !== "pick" || c.hover?.t === "pin" ? "wire" : c.drag?.t === "move" || c.drag?.t === "slide" || (c.hover && has(c.hover, v.chosen)) ? "move" : ""; if (el.dataset.hand !== h) el.dataset.hand = h; };
  const tips = () => {
    const t = tip.current, p = spot(); if (coords.current) coords.current.textContent = `${p[0].toFixed(2)}, ${p[1].toFixed(2)}`; if (!t) return;
    const near = !c.drag && !c.path ? places().find((x) => Math.hypot(...toScreen(c.eye, x.at).map((n, i) => n - c.px[i]) as P) < 9) : undefined, pin = c.hover?.t === "pin" && !c.path && !c.drag ? live.current.scene.pins.find((x) => same(x.at, (c.hover as { at: P }).at)) : undefined, net = pin && live.current.scene.netOf.get(`${pin.part}/${pin.pin}`);
    const s = near?.f.says ?? (c.preview?.ask ? `Joins ${c.preview.ask.join(" and ")}` : pin ? `${nameOf(pin.part)} pin ${pin.pin}${pin.name && pin.name !== pin.pin ? ` ${pin.name}` : ""}${net ? `, net ${net}` : ""}` : ""); t.hidden = !s || !c.on; if (t.hidden) return; t.textContent = s;
    const w = t.offsetWidth; t.style.transform = `translate(${Math.round(c.px[0] + 16 + w > c.eye.W - live.current.inset.right - 8 ? c.px[0] - 16 - w : c.px[0] + 16)}px, ${Math.round(c.px[1] + 18)}px)`;
  };
  const move = (e: PointerEvent) => {
    const b = top.current!.getBoundingClientRect(), d = c.drag, was = c.px; c.px = [e.clientX - b.left, e.clientY - b.top]; c.on = true; if (d && Math.hypot(c.px[0] - d.x, c.px[1] - d.y) > 4) d.moved = true;
    if (d?.t === "pan") look({ x: c.eye.x - (c.px[0] - was[0]) / c.eye.k, y: c.eye.y + (c.px[1] - was[1]) / c.eye.k }); else if (d?.t === "move" || d?.t === "slide") preview(); else if (!d) c.hover = under();
    hand(); tips(); paint(false);
  };
  const finish = (path: P[]) => { c.path = null; c.flip = false; const { shown: d, book: b, sheet: i } = live.current; step("Drew a wire", (keep) => addWire(d, b, i, path, keep)); setLines((n) => n + 1); };
  /** A wire ends on its own where there is something to join. */
  const lands = (p: P) => { const v = live.current; return v.scene.pins.some((x) => same(x.at, p)) || v.shown.sheets[v.sheet].wires.some((w) => w.path.some((_, i) => i > 0 && on(p, w.path[i - 1], w.path[i]))) || v.shown.sheets[v.sheet].labels.some((l) => same(l.at, p)); };
  const corner = () => { const path = drawing()!, p = path.at(-1)!; if (same(p, c.path!.at(-1)!) && c.path!.length > 1) return finish(c.path!); if (lands(p) && !same(p, c.path![0])) return finish(path); if (!same(p, c.path!.at(-1)!)) { c.path = path; c.flip = false; } };
  const begin = (p: P) => { c.path = [p]; c.flip = false; setLines((n) => n + 1); };
  const putDown = () => {
    const v = live.current, h = v.held!, p = spot(), d = v.shown, b = v.book, i = v.sheet;
    if (h.t === "sign") step(`Placed ${h.text}`, (keep) => addLabel(d, b, i, h.text, p, h.turn ?? undefined, keep));
    if (h.t === "part") { const x = { ...newPart(d, b, h.kind, h.value, h.footprint, then(h.act, shift(p)).spot({ sheet: i, at: [0, 0], turn: 0, mirror: false })), fields: { ...h.fields } }; step(`Placed ${x.name}`, (keep) => addParts(bring(d, h.kind, h.footprint, h.own), b, i, [x], keep), (n) => choose({ parts: new Set([x.id]) }, [], n)); }
    if (h.t === "clip") { let fresh = none(); step("Pasted", (keep) => { const r = paste(d, b, i, h.clip, then(h.act, shift([p[0] - h.c[0], p[1] - h.c[1]])), keep); fresh = r.fresh; return r; }, (n) => choose(fresh, [], n)); setHeld(null); }
  };
  const down = (e: PointerEvent) => {
    top.current!.focus({ preventScroll: true }); setMenu(null); c.drag ??= null; if (c.drag?.t === "move" && c.drag.lifted) { if (e.button === 0) drop(); return; } move(e); const o = { x: c.px[0], y: c.px[1], moved: false }, v = live.current;
    if (e.button === 1 || (e.button === 0 && (c.space || e.altKey))) { e.preventDefault(); capture(e, { ...o, t: "pan" }); hand(); return; } if (e.button !== 0) return;
    if (v.held) return putDown(); if (c.path) { corner(); paint(false); return; }
    if (v.tool === "label" || v.tool === "note") { setEditing({ t: "new", what: v.tool, at: v.tool === "label" ? spot() : snapP(world(c.px), GRID / 2) }); setTool("pick"); return; }
    if (v.tool === "wire") { begin(spot()); capture(e, { ...o, t: "wire" }); return paint(false); }
    const h = under();
    if (h?.t === "pin" && !e.shiftKey && !locked) { begin(h.at); capture(e, { ...o, t: "wire" }); return paint(false); }
    if (!h || h.t === "pin") { capture(e, { ...o, t: "box", a: world(c.px) }); return; }
    if (e.shiftKey) { choose(toggled(h)); return; }
    const was = has(h, v.chosen); if (!was) choose(only(h)); if (locked) return; if (h.t === "wire" && (!was || count(v.chosen) === 1)) capture(e, { ...o, t: "slide", w: h.i, k: h.k!, click: h }); else capture(e, { ...o, t: "move", a: world(c.px), act: nothing, click: was ? h : null });
  };
  const drop = () => {
    const d = c.drag, v = live.current; c.drag = null; c.last = ""; const p = c.preview; c.preview = null; if (d?.t === "move" && d.moved) { c.drag = d; const a = act(); c.drag = null; const o = a.p([0, 0]), q = a.p([1, 0]), z = a.p([0, 1]); if (o[0] || o[1] || q[0] !== 1 || z[1] !== 1) apply(`Moved ${what(v.chosen)}`, a, v.chosen); } else if (d?.t === "slide" && d.moved && p && p.d !== v.shown) { const s = p.d.sheets[v.sheet], n = v.shown.sheets[v.sheet].wires[d.w].net, q = spot(), i = s.wires.findIndex((w) => w.net === n && w.path.some((_, k) => k > 0 && on(q, w.path[k - 1], w.path[k]))); plain("Moved a wire", p.d, (x) => choose(i < 0 ? {} : { wires: new Set([i]) }, [n], x)); }
    hand(); paint();
  };
  const up = (e: PointerEvent) => {
    const d = c.drag, v = live.current; if (!d || (d.t === "move" && d.lifted)) return; if (d.t === "pan") { c.drag = null; hand(); return; }
    if (d.t === "wire") { c.drag = null; if (d.moved) { const path = drawing(); if (path && !same(path[0], path.at(-1)!)) { if (lands(path.at(-1)!)) finish(path); else c.path = path; } } paint(false); return; }
    if (d.t === "box") {
      c.drag = null; const b = world(c.px), box = boxOf([d.a, b]), s = v.shown.sheets[v.sheet], cross = b[0] < d.a[0], take = (x: Box) => (cross ? meets(x, box) : holds(box, [x[0], x[1]]) && holds(box, [x[2], x[3]])), all = (l: Box[]) => new Set(l.flatMap((x, i) => (take(x) ? [i] : [])));
      if (!d.moved) { if (!e.shiftKey) choose({}); } else { const x = none({ parts: new Set(v.scene.parts.filter((y) => take(body(v.book, y.p))).map((y) => y.p.id)), wires: new Set(s.wires.flatMap((w, i) => ((cross ? w.path.some((p, k) => k > 0 && meets(boxOf([w.path[k - 1], p]), box)) : w.path.every((p) => holds(box, p))) ? [i] : []))), labels: all(s.labels.map(labelBox)), notes: all(s.notes.map(noteBox)) }); if (e.shiftKey) { for (const i of v.chosen.parts) x.parts.add(i); for (const i of v.chosen.wires) x.wires.add(i); for (const i of v.chosen.labels) x.labels.add(i); for (const i of v.chosen.notes) x.notes.add(i); } choose(x, []); }
      paint(false); return;
    }
    if (!d.moved) { c.drag = null; if (d.t === "move" && d.click && count(v.chosen) > 1) choose(only(d.click)); hand(); return; } drop();
  };
  const twice = () => { if (locked) return; if (c.path) { if (c.path.length > 1) finish(c.path); return; } const h = under(); if (!h || h.t === "pin") return; if (h.t === "part") setEditing({ t: h.on ?? "value", id: h.i }); else if (h.t === "wire") setEditing({ t: "net", net: S.wires[h.i].net }); else setEditing({ t: h.t, i: h.i }); };
  const wheel = (e: WheelEvent) => {
    e.preventDefault(); const b = top.current!.getBoundingClientRect(), p: P = [e.clientX - b.left, e.clientY - b.top], now = performance.now(), n = Math.abs(e.deltaY);
    // A wheel starts with a whole notch or an uneven number, fingers with a few whole pixels. One gesture stays what it began as.
    if (now - c.wheel.at > 180) c.wheel.mouse = e.deltaX === 0 && (e.deltaMode === 1 || n >= 40 || !Number.isInteger(e.deltaY)); else if (e.deltaX) c.wheel.mouse = false; c.wheel.at = now; if (c.pinch) return;
    if (e.ctrlKey) zoom(Math.exp(-e.deltaY * 0.012), p); else if (c.wheel.mouse || e.metaKey) zoom(Math.exp(-Math.sign(e.deltaY) * Math.min(0.5, Math.max(0.1, n * (e.deltaMode === 1 ? 0.06 : 0.0018)))), p); else look({ x: c.eye.x + e.deltaX / c.eye.k, y: c.eye.y - e.deltaY / c.eye.k }); preview(); tips();
  };
  /** Safari's engine, which the Mac app runs in, tells of a pinch this way and not as a wheel. */
  const pinch = (e: Event) => { e.preventDefault(); const g = e as Event & { scale: number; clientX: number; clientY: number }, b = top.current!.getBoundingClientRect(); if (e.type === "gesturestart") c.pinch = 1; else if (e.type === "gestureend") c.pinch = 0; else if (g.scale > 0 && c.pinch) { zoom(g.scale / c.pinch, [g.clientX - b.left, g.clientY - b.top]); c.pinch = g.scale; } };

  // ---- The tools ----
  const stop = () => { c.drag = null; c.preview = null; c.last = ""; c.path = null; setHeld(null); setTool("pick"); setMenu(null); setEditing(null); paint(); };
  const take = async (kind: string, value: string, footprint: string, fields: Record<string, string> = {}) => {
    setPicker(false); if (!book.has(kind)) try { const r = await ask<{ symbols: Symbol[] }>("library", "symbols", null, { kinds: [kind] }); if (r.symbols.length) setExtra((l) => [...l, ...r.symbols]); } catch { /* it gets a plain box */ }
    let mine_: { symbols: Symbol[]; footprints: Footprint[] } = { symbols: [], footprints: [] }; try { const o = await ask<typeof mine_>("library", "own", null); mine_ = { symbols: o.symbols ?? [], footprints: o.footprints ?? [] }; } catch { /* nothing of one's own */ }
    setHeld({ t: "part", kind, value, footprint, fields, own: mine_, act: nothing }); top.current?.focus({ preventScroll: true });
  };
  const grab = (cut_: boolean) => { if (!count(chosen)) return; clipboard = copy(shown, book, sheet, chosen); if (cut_) erase("Cut"); };
  const putBack = (clip = clipboard) => { if (clip) setHeld({ t: "clip", clip, act: nothing, c: snapP([(clip.box[0] + clip.box[2]) / 2, (clip.box[1] + clip.box[3]) / 2]) }); };
  const erase = (word = "Deleted") => { if (!count(chosen)) return; const n = remove(shown, book, sheet, chosen); plain(`${word} ${what(chosen)}`, n, (d) => choose({}, [], d)); c.hover = null; };
  const lift = () => { if (!count(chosen) || locked) return; c.drag = { x: c.px[0], y: c.px[1], moved: true, t: "move", a: c.on ? world(c.px) : middle(shown, book, sheet, chosen), act: nothing, click: null, lifted: true }; preview(); hand(); };
  const rename = () => { if (chosen.parts.size === 1) setEditing({ t: "name", id: [...chosen.parts][0] }); else if (pick.nets.length === 1) setEditing({ t: "net", net: pick.nets[0] }); };
  const value = () => { if (chosen.parts.size === 1) setEditing({ t: "value", id: [...chosen.parts][0] }); else if (chosen.labels.size === 1) setEditing({ t: "label", i: [...chosen.labels][0] }); else if (chosen.notes.size === 1) setEditing({ t: "note", i: [...chosen.notes][0] }); else rename(); };
  const pen = (t: Tool) => { setHeld(null); c.path = null; setTool((x) => (x === t ? "pick" : t)); };
  const wireTool = () => { if (c.path) { stop(); return; } setHeld(null); setTool((x) => (x === "wire" ? "pick" : "wire")); if (tool !== "wire" && c.on && lands(spot())) begin(spot()); paint(false); };
  const sign = (text: string) => { setHeld({ t: "sign", text, turn: null }); };
  const all = () => choose({ parts: new Set(scene.parts.map((x) => x.p.id)), wires: new Set(S.wires.keys()), labels: new Set(S.labels.keys()), notes: new Set(S.notes.keys()) }, []);
  const supplies = [...new Set([...shown.nets.map((n) => n.name).filter(isSupply), "+5V", "+3V3", "VCC", "+12V"])], ground = shown.nets.map((n) => n.name).filter(isGround).sort((a, b) => a.length - b.length)[0] ?? "GND";
  const nudge = (x: number, y: number) => { if (count(chosen)) apply(`Moved ${what(chosen)}`, shift([x * GRID, y * GRID])); };
  const keys = (e: KeyboardEvent) => {
    if (typing(e) || ask_ || picker) return; const m = e.metaKey || e.ctrlKey, on_ = (e.target as HTMLElement).closest?.("button, a"); if (on_ && (e.key === " " || e.key === "Enter")) return; const k = e.key.length === 1 ? e.key.toLowerCase() : e.key; let done = true;
    if (k === "Escape") { if (c.path || held || c.drag || tool !== "pick" || menu) stop(); else if (count(chosen) || pick.nets.length) choose({}); else done = false; } else if (m && k === "a") all(); else if (m && k === "c") { if (count(chosen) && !getSelection()?.toString()) grab(false); else done = false; } else if (m && k === "0") fit(); else if (m && (k === "=" || k === "+")) zoom(1.3); else if (m && k === "-") zoom(1 / 1.3);
    else if (k === " ") { c.space = true; hand(); } else if (!m && k === "f") fit();
    else if (locked) done = false;
    else if (m && k === "x") grab(true); else if (m && k === "v") putBack(); else if (m && k === "d") { if (count(chosen)) putBack(copy(shown, book, sheet, chosen)); } else if (m) done = false;
    else if (k === "Enter" && c.path) { if (c.path.length > 1) finish(c.path); } else if ((k === "Backspace" || k === "Delete") && c.path) { if (c.path.length > 1) c.path = c.path.slice(0, -1); else stop(); } else if (k === "Backspace" || k === "Delete") erase(); else if (k === "/") c.flip = !c.flip;
    else if (k === "r") spin(e.shiftKey ? "back" : "turn"); else if (k === "x") spin("mirror"); else if (k === "w") wireTool(); else if (k === "p" || k === "a") { stop(); setPicker(true); } else if (k === "l") pen("label"); else if (k === "t") pen("note"); else if (k === "g") sign(ground); else if (k === "v") sign(supplies[0]); else if (k === "m") lift(); else if (k === "n") rename(); else if (k === "e" || k === "Enter") value();
    else if (k === "ArrowLeft") nudge(-1, 0); else if (k === "ArrowRight") nudge(1, 0); else if (k === "ArrowUp") nudge(0, 1); else if (k === "ArrowDown") nudge(0, -1); else done = false;
    if (done) { e.preventDefault(); e.stopImmediatePropagation(); paint(false); }
  };

  // ---- Wiring it up ----
  const act_ = useRef({ move, down, up, twice, wheel, pinch, keys }); act_.current = { move, down, up, twice, wheel, pinch, keys };
  useLayoutEffect(() => {
    const el = top.current!, size = () => { const w = el.clientWidth, h = el.clientHeight, r = devicePixelRatio || 1; if (!w || !h) return; for (const x of [base.current!, el]) { x.width = w * r; x.height = h * r; } c.eye = { ...c.eye, W: w, H: h }; if (!c.fitted) fit(); c.still = ""; draw(); }, o = new ResizeObserver(size); o.observe(el); size();
    const on_: [EventTarget, string, (e: never) => void][] = [[el, "pointermove", (e: PointerEvent) => act_.current.move(e)], [el, "pointerdown", (e: PointerEvent) => act_.current.down(e)], [el, "pointerup", (e: PointerEvent) => act_.current.up(e)], [el, "pointercancel", () => { c.drag = null; c.preview = null; c.last = ""; paint(); }], [el, "pointerleave", () => { c.on = !!c.drag; c.hover = null; tips(); paint(false); }], [el, "dblclick", () => act_.current.twice()], [el, "wheel", (e: WheelEvent) => act_.current.wheel(e)], [el, "contextmenu", (e: MouseEvent) => { e.preventDefault(); if (c.path || live.current.held) { stop(); return; } const h = under(); if (h && h.t !== "pin" && !has(h, live.current.chosen)) choose(only(h)); setMenu([e.clientX, e.clientY]); }],
      ...["gesturestart", "gesturechange", "gestureend"].map((n): [EventTarget, string, (e: never) => void] => [el, n, (e: Event) => act_.current.pinch(e)]), [window, "keydown", (e: KeyboardEvent) => act_.current.keys(e)], [window, "keyup", (e: KeyboardEvent) => { if (e.key === " ") { c.space = false; hand(); } }], [window, "blur", () => { c.space = false; }]];
    for (const [t, n, f] of on_) t.addEventListener(n, f as EventListener, { passive: false, capture: n === "keydown" }); return () => { o.disconnect(); for (const [t, n, f] of on_) t.removeEventListener(n, f as EventListener, { capture: n === "keydown" }); cancelAnimationFrame(c.frame); c.frame = 0; };
  }, []); // eslint-disable-line
  // Another sheet, or another circuit: the view it had before, or all of it.
  const circuit = `${design.name}|${symbols ? 1 : 0}|${shown.parts.length ? 1 : 0}`;
  useLayoutEffect(() => { if (c.sheet !== sheet) { c.eyes.set(c.sheet, c.eye); c.sheet = sheet; const e = c.eyes.get(sheet); if (e) look({ x: e.x, y: e.y, k: e.k }); else fit(); } if (c.fitted !== circuit && c.eye.W) { const first = !c.fitted.endsWith("|1|1") || c.fitted.split("|")[0] !== design.name; c.fitted = circuit; if (first && !c.byHand) fit(); c.byHand = false; } }, [sheet, circuit]); // eslint-disable-line
  useEffect(() => { c.preview = null; c.last = ""; paint(); }, [scene, chosen, pick.nets, dark, found, editing, inset.left, inset.right]); // eslint-disable-line
  useEffect(() => { paint(false); hand(); }, [tool, held]); // eslint-disable-line
  // Something chosen on another page is brought into view here.
  useEffect(() => { if (pick === mine.current || !pick.parts.length) return; const p = shown.parts.find((x) => x.id === pick.parts[0]); if (!p?.symbol) return; go(p.symbol.sheet); const b = body(book, p); if (p.symbol.sheet === sheet) show(b); else c.eyes.set(p.symbol.sheet, { ...c.eye, k: Math.max(4, c.eye.k), x: (b[0] + b[2]) / 2, y: (b[1] + b[3]) / 2 }); }, [pick]); // eslint-disable-line
  // The checks look at it a moment after the last change.
  useEffect(() => { if (!symbols || !shown.parts.length) { setFound(null); return; } let on = true; const t = setTimeout(() => { ask<{ findings: Finding[] }>("check", "circuit", shown).then((r) => on && setFound(r.findings), () => on && setFound(null)); }, 500); return () => { on = false; clearTimeout(t); }; }, [shown.parts, shown.nets, shown.sheets, symbols]); // eslint-disable-line
  useEffect(() => { const f = Object.values(shelf)[0]; if (picker && !Shelf) void f?.().then((m) => { if (m.Library) setShelf({ it: m.Library }); }); }, [picker]); // eslint-disable-line

  // ---- Typing in place ----
  const place = (x: Editing): { at: P; text: string; hint: string; list?: string[] } | null => {
    if (x.t === "name" || x.t === "value") { const p = shown.parts.find((q) => q.id === x.id); if (!p?.symbol) return null; const w = words(book, p)[x.t]; return { at: w.align === "left" ? w.at : [w.at[0] - 45 / c.eye.k, w.at[1]], text: p[x.t], hint: x.t === "name" ? "Name" : "Value, such as 4.7k" }; }
    const nets = shown.nets.map((n) => n.name).filter((n) => !isAuto(n)).sort(); if (x.t === "new") return { at: x.at, text: "", hint: x.what === "label" ? "Net name" : "Note", list: x.what === "label" ? nets : undefined };
    if (x.t === "net") { const w = S.wires.find((q) => q.net === x.net), l = S.labels.find((q) => q.text === x.net), p = w ? w.path : l ? [l.at] : null, on_ = p && p.length > 1 ? ([(p[0][0] + p[1][0]) / 2, (p[0][1] + p[1][1]) / 2] as P) : p?.[0]; return { at: on_ ?? world([c.eye.W / 2, c.eye.H / 2]), text: isAuto(x.net) ? "" : x.net, hint: `Name for ${x.net}`, list: nets }; }
    if (x.t !== "label" && x.t !== "note") return null; const l = x.t === "label" ? S.labels[x.i] : S.notes[x.i]; return l ? { at: l.at, text: l.text, hint: x.t === "label" ? "Net name" : "Note", list: x.t === "label" ? nets : undefined } : null;
  };
  const written = (x: Editing, raw: string) => {
    setEditing(null); top.current?.focus({ preventScroll: true }); const t = raw.trim(), d = shown, i = sheet;
    if (x.t === "name") { if (!t || t === nameOf(x.id)) return; const bad = badName(d, x.id, t); return bad ? say(bad, true) : plain(`Renamed ${nameOf(x.id)} to ${t}`, setPart(d, x.id, { name: t })); }
    if (x.t === "value") { if (t !== d.parts.find((p) => p.id === x.id)?.value) plain(`Set ${nameOf(x.id)} to ${t || "no value"}`, setPart(d, x.id, { value: t })); return; }
    if (x.t === "net") return netName(x.net, t); if (x.t === "label") { if (t && t !== S.labels[x.i].text) step(`Changed a label to ${t}`, (keep) => relabel(d, book, i, x.i, t, keep)); return; }
    if (x.t === "note") { if (raw.trimEnd() !== S.notes[x.i].text) plain(t ? "Changed a note" : "Deleted a note", patchSheet(d, i, { notes: t ? S.notes.map((n, k) => (k === x.i ? { ...n, text: raw.trimEnd() } : n)) : S.notes.filter((_, k) => k !== x.i) })); return; }
    if (x.t === "new" && t) { if (x.what === "note") plain("Added a note", patchSheet(d, i, { notes: [...S.notes, { text: raw.trimEnd(), at: x.at, turn: 0 }] })); else step(`Placed ${t}`, (keep) => addLabel(d, book, i, t, x.at, undefined, keep)); }
  };
  const netName = (from: string, to: string) => { if (to.trim() && to.trim() !== from) step(`Named the net ${to.trim()}`, (keep) => renameNet(shown, from, to, keep), (d) => { if (d.nets.some((n) => n.name === to.trim())) { const p = { parts: [], nets: [to.trim()] }; mine.current = p; setPick(p); } }); };

  /** What is pressed in the side panel is chosen, and shown wherever it stands. */
  const seek = (parts: number[], nets: string[]) => {
    const p = shown.parts.find((x) => parts.includes(x.id) && x.symbol); if (p?.symbol) { if (p.symbol.sheet !== sheet) return setPick({ parts, nets }); choose({ parts: new Set(parts) }, nets); return show(body(book, p)); }
    const on_ = shown.sheets.map((s, i) => [s.wires.some((w) => nets.includes(w.net)) || s.labels.some((l) => nets.includes(l.text)) || shown.parts.some((x) => x.symbol?.sheet === i && shown.nets.some((n) => nets.includes(n.name) && n.pins.some((q) => q.part === x.id)))][0]), i = on_[sheet] ? sheet : on_.indexOf(true); if (i >= 0) go(i); choose({}, nets, shown, i >= 0 ? i : sheet);
  };

  const box = editing && place(editing), q = box && toScreen(c.eye, box.at), hint = c.path ? "Click for a corner, or end on a pin. / bends the other way, Esc stops" : held ? `Click to place. R turns, X mirrors, Esc stops` : tool === "wire" ? "Click where the wire starts" : tool === "label" ? "Click on a wire or a pin to name its net" : tool === "note" ? "Click where the note goes" : count(chosen) ? `${count(chosen) === 1 ? what(chosen)[0].toUpperCase() + what(chosen).slice(1) : `${count(chosen)} things`} chosen` : pick.nets.length === 1 ? `Net ${pick.nets[0]}` : "";
  const tools: { title: string; l: { label: string; key?: string; art: keyof typeof ART; go: () => void; on?: boolean; off?: boolean }[] }[] = [
    { title: "Place", l: [{ label: "Place a part", key: "P", art: "part", go: () => { stop(); setPicker(true); } }, { label: "Draw a wire", key: "W", art: "wire", go: wireTool, on: tool === "wire" }, { label: "Name a net with a label", key: "L", art: "label", go: () => pen("label"), on: tool === "label" }, { label: "Place ground", key: "G", art: "ground", go: () => sign(ground), on: held?.t === "sign" && isGround(held.text) }, { label: "Place a supply", key: "V", art: "supply", go: () => sign(supplies[0]), on: held?.t === "sign" && signOf(held.text) === "supply" }, { label: "Write a note", key: "T", art: "note", go: () => pen("note"), on: tool === "note" }] },
    { title: "Change", l: [{ label: "Turn", key: "R", art: "turn", go: () => spin("turn"), off: !count(chosen) && !held }, { label: "Mirror", key: "X", art: "mirror", go: () => spin("mirror"), off: !count(chosen) && !held }, { label: "Move", key: "M", art: "move", go: lift, off: !count(chosen) }, { label: "Duplicate", key: "⌘D", art: "copy", go: () => putBack(copy(shown, book, sheet, chosen)), off: !count(chosen) }, { label: "Delete", key: "⌫", art: "trash", go: () => erase(), off: !count(chosen) }] },
    { title: "Tidy", l: [{ label: "Lay out this sheet again", art: "layout", go: () => { plain(`Laid out ${S.name}`, relay(shown, book, sheet)); requestAnimationFrame(() => requestAnimationFrame(() => fit())); }, off: !scene.parts.length }, { label: "Number the parts again, left to right", art: "number", go: () => { const n = renumber(shown); if (n === shown) say("The parts are numbered in order already."); else plain("Numbered the parts again", n); }, off: !shown.parts.length }] },
  ];
  const sheets = shown.sheets, crossSupply = !!ask_ && ask_.names.some(isGround) && ask_.names.some(isSupply);
  return (
    <div className="circuit">
      <canvas ref={base} aria-hidden="true" />
      <canvas ref={top} tabIndex={0} aria-label={`Circuit diagram, ${S.name}: ${scene.parts.length} parts, ${shown.nets.length} nets`} />
      <div className="circuit-tip" ref={tip} hidden />
      {editing && box && q && (editing.t === "note" || (editing.t === "new" && editing.what === "note") ? <textarea key="note" className="circuit-edit" autoFocus rows={3} aria-label={box.hint} placeholder={box.hint} defaultValue={box.text} style={{ left: q[0] - 4, top: q[1] - 14 }} onBlur={(e) => written(editing, e.target.value)} onKeyDown={(e) => { if (e.key === "Escape") { e.stopPropagation(); setEditing(null); } if (e.key === "Enter" && (e.metaKey || e.ctrlKey)) e.currentTarget.blur(); }} />
        : <><input key={JSON.stringify(editing)} className="circuit-edit" autoFocus aria-label={box.hint} placeholder={box.hint} defaultValue={box.text} list={box.list ? "circuit-nets" : undefined} spellCheck={false} autoComplete="off" style={{ left: q[0] - 8, top: q[1] }} onFocus={(e) => e.currentTarget.select()} onBlur={(e) => written(editing, e.target.value)} onKeyDown={(e) => { if (e.key === "Escape") { e.stopPropagation(); setEditing(null); } if (e.key === "Enter") { e.preventDefault(); e.currentTarget.blur(); } }} />{box.list && <datalist id="circuit-nets">{box.list.map((n) => <option key={n} value={n} />)}</datalist>}</>)}

      <RibbonBar label="Diagram tools" counts={tools.map((g) => g.l.length)}>
        {tools.map((g) => <div key={g.title} role="group" aria-label={g.title}><div>{g.l.map((b) => b.art === "supply" ? <DropdownMenu key={b.label} aria-label="Supplies" width={150} items={supplies.map((n) => ({ label: n, onSelect: () => sign(n) }))} trigger={({ toggle, triggerProps }) => <Tooltip content={b.label} shortcut={b.key}><IconButton size="sm" icon={ART[b.art]} label={b.label} pressed={b.on} disabled={locked} {...triggerProps} onClick={toggle} /></Tooltip>} /> : <Tooltip key={b.label} content={b.label} shortcut={b.key}><IconButton size="sm" icon={ART[b.art]} label={b.label} pressed={b.on} disabled={locked || b.off} onClick={b.go} /></Tooltip>)}</div><span>{g.title}</span></div>)}
      </RibbonBar>

      {!shown.parts.some(drawn) && !held && !S.wires.length && !S.labels.length && <div className="circuit-empty" style={{ "--from": `${inset.left}px`, "--to": `${inset.right}px` } as CSSProperties} role="group" aria-label="Start a circuit"><h3>Draw a circuit</h3><p>Place parts, then pull wires from pin to pin. Or tell the agent what the circuit should do.</p><div><Button disabled={locked} onClick={() => setPicker(true)}>Place a part</Button></div></div>}

      {side && <aside className="panel side circuit-side" aria-label="What is chosen"><div className="panel-body"><Side design={shown} book={book} sheet={sheet} scene={scene} chosen={chosen} nets={pick.nets} found={found} locked={locked}
        acts={{ turn: () => spin("turn"), mirror: () => spin("mirror"), copy: () => putBack(copy(shown, book, sheet, chosen)), erase: () => erase() }} set={(label, d) => plain(label, d)} say={say} rename={netName} relabel={(i, t) => step(`Changed a label to ${t}`, (keep) => relabel(shown, book, sheet, i, t, keep), (d) => choose({}, [t], d))}
        choose={seek} go={go}
        toSheet={(i) => step(`Moved ${what(chosen)} to ${sheets[i].name}`, () => toSheet(shown, book, sheet, chosen, i))} /></div></aside>}

      <div className="console">
        <div className="circuit-tabs" role="tablist" aria-label="Sheets">
          {sheets.map((s, i) => naming === i ? <input key={i} autoFocus aria-label="Sheet name" defaultValue={s.name} onFocus={(e) => e.currentTarget.select()} onKeyDown={(e) => { if (e.key === "Enter") e.currentTarget.blur(); if (e.key === "Escape") { e.currentTarget.value = s.name; e.currentTarget.blur(); } }} onBlur={(e) => { const t = e.target.value.trim(); setNaming(-1); if (t && t !== s.name) plain(`Renamed the sheet to ${t}`, patchSheet(shown, i, { name: t })); }} />
            : <button key={i} role="tab" aria-selected={i === sheet} title="Double-click to rename" onClick={() => go(i)} onDoubleClick={() => !locked && setNaming(i)}>{s.name || `Sheet ${i + 1}`}</button>)}
          <Tooltip content="Add a sheet"><IconButton size="sm" icon={ART.plus} label="Add a sheet" disabled={locked} onClick={() => plain("Added a sheet", addSheet(shown), () => { stop(); setSheet(sheets.length); })} /></Tooltip>
          {sheets.length > 1 && <DropdownMenu aria-label="This sheet" side="top" width={200} items={[{ label: "Rename", disabled: locked, onSelect: () => setNaming(sheet) }, { label: "Delete with everything on it", danger: true, disabled: locked, onSelect: () => { const n = scene.parts.length; plain(`Deleted ${S.name}`, removeSheet(shown, book, sheet), () => { setSheet(Math.max(0, sheet - 1)); if (n) say(`Deleted ${S.name} and its ${n} ${n === 1 ? "part" : "parts"}. Undo brings it back.`); }); } }]} trigger={({ toggle, triggerProps }) => <IconButton size="sm" icon={ART.more} label="This sheet" {...triggerProps} onClick={toggle} />} />}
        </div>
        <div className="console-box circuit-bar"><div className="status"><span className="coords" ref={coords}>0.00, 0.00</span><span className="circuit-hint" role="status">{hint}</span><i /><Tooltip content="Zoom out" shortcut="⌘-"><IconButton icon={ART.minus} label="Zoom out" size="sm" onClick={() => zoom(1 / 1.3)} /></Tooltip><span className="circuit-hint" ref={zoomed} style={{ minWidth: 38, textAlign: "center" }}>100%</span><Tooltip content="Zoom in" shortcut="⌘+"><IconButton icon={ART.plus} label="Zoom in" size="sm" onClick={() => zoom(1.3)} /></Tooltip><Tooltip content="Show everything" shortcut="F"><IconButton icon={ART.fit} label="Show everything" size="sm" onClick={() => fit()} /></Tooltip></div></div>
      </div>

      {menu && <Menu at={menu} close={() => setMenu(null)} items={[
        ...(count(chosen) && !locked ? [["Turn", "R", () => spin("turn")], ["Mirror", "X", () => spin("mirror")], ["Duplicate", "⌘D", () => putBack(copy(shown, book, sheet, chosen))], ["Copy", "⌘C", () => grab(false)], ...(count(chosen) === 1 ? [[chosen.wires.size ? "Name this net" : chosen.parts.size ? "Change the value" : "Change the text", "E", value] as Item] : []), ...(chosen.parts.size === 1 ? [["Rename", "N", rename] as Item] : []), ["Delete", "⌫", () => erase()]] as Item[] : locked ? [] : [["Place a part", "P", () => setPicker(true)], ["Draw a wire", "W", wireTool], ...(clipboard ? [["Paste", "⌘V", () => putBack()] as Item] : []), ["Choose everything", "⌘A", all]] as Item[]), ["Show everything", "F", () => fit()]]} />}

      {Shelf ? <Shelf.it open={picker} onClose={() => setPicker(false)} onPick={(k, v, f, more) => void take(k, v, f, more)} /> : <Plain open={picker} list={book.kinds} onClose={() => setPicker(false)} onPick={(k, v, f) => void take(k, v, f)} />}
      <Dialog open={!!ask_} onOpenChange={(o) => { if (!o) { setAsk(null); paint(); } }} title="Which name stays?" size="sm" description={ask_ ? `${ask_.names.join(" and ")} become one net.` : ""} footer={<><Button variant="secondary" onClick={() => setAsk(null)}>Do not join</Button>{ask_?.names.map((n) => <Button key={n} variant={crossSupply ? "destructive" : "primary"} onClick={() => ask_.go(n)}>Keep {n}</Button>)}</>}>
        {crossSupply && <p className="notice" data-level="bad">{ART.warn}<span>This joins a supply to ground, a short circuit.</span></p>}
      </Dialog>
    </div>
  );
}

type Item = [string, string, () => void];
function Menu({ at, items, close }: { at: P; items: Item[]; close: () => void }) {
  const box = useRef<HTMLDivElement>(null);
  useEffect(() => { box.current?.querySelector("button")?.focus({ preventScroll: true }); const f = (e: Event) => { if (!(e.target instanceof Node && box.current?.contains(e.target))) close(); }; window.addEventListener("pointerdown", f, true); return () => window.removeEventListener("pointerdown", f, true); }, []); // eslint-disable-line
  return <div className="circuit-menu" role="menu" aria-label="What can be done here" ref={box} style={{ left: Math.min(at[0], innerWidth - 220), top: Math.min(at[1], innerHeight - items.length * 30 - 20) }} onKeyDown={(e) => { if (e.key === "Escape") { e.stopPropagation(); close(); } if (e.key === "ArrowDown" || e.key === "ArrowUp") { e.preventDefault(); const l = [...box.current!.querySelectorAll("button")], i = l.indexOf(document.activeElement as HTMLButtonElement); l[(i + (e.key === "ArrowDown" ? 1 : -1) + l.length) % l.length].focus(); } }}>{items.map(([n, k, f]) => <button key={n} role="menuitem" onClick={() => { close(); f(); }}>{n}<kbd>{k}</kbd></button>)}</div>;
}
/** The kinds as a plain list, for when the component library's own picker is not there. */
function Plain({ open, list, onClose, onPick }: { open: boolean; list: Symbol[]; onClose: () => void; onPick: (kind: string, value: string, footprint: string) => void }) {
  const [t, setT] = useState(""), l = list.filter((s) => `${s.label} ${s.kind}`.toLowerCase().includes(t.toLowerCase()));
  return <Dialog open={open} onOpenChange={(o) => !o && onClose()} title="Place a part" size="sm"><div className="circuit-pick"><input className="find" autoFocus placeholder="Find a part" aria-label="Find a part" value={t} onChange={(e) => setT(e.target.value)} onKeyDown={(e) => { if (e.key === "Enter" && l[0]) onPick(l[0].kind, "", l[0].footprints[0] ?? ""); }} /><ul>{l.map((s) => <li key={s.kind}><button onClick={() => onPick(s.kind, "", s.footprints[0] ?? "")}>{s.label || s.kind}</button></li>)}</ul>{!l.length && <p className="note">{list.length ? "No part is called that." : "The component library is not here yet."}</p>}</div></Dialog>;
}
