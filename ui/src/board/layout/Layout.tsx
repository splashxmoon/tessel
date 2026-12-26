import { useEffect, useLayoutEffect, useMemo, useReducer, useRef, useState, type CSSProperties } from "react";
import { RibbonBar } from "@/components/RibbonBar";
import { Button } from "@/components/ui/button";
import { DropdownMenu } from "@/components/ui/dropdown-menu";
import { IconButton } from "@/components/ui/icon-button";
import { Select } from "@/components/ui/select";
import { Tooltip } from "@/components/ui/tooltip";
import type { Design, Finding, P, PageProps, Track, Via, Zone } from "../types";
import { ART } from "./art";
import { useAuto, useCheck, usePour, useShapes, type Offer } from "./ask";
import * as E from "./edits";
import * as G from "./geom";
import * as Paint from "./paint";
import * as R from "./route";
import { Side, type Prefs } from "./Side";
import { SizeDialog } from "./SizeDialog";
import { catches, apart, clashes, courtOf, crowded, every, links, under, World, type Found, type Item, type Link, type Pad, type Place, type Text } from "./world";
import "@/draft/draft.css";
import "./layout.css";

type Tool = "select" | "measure" | "route" | "via" | "zone" | "edge" | "cut" | "hole" | "text" | "part";
type View = { x: number; y: number; k: number };
/** What a press has begun. */
type Drag = { from: P; at: P; moved: boolean } & (
  | { kind: "pan"; view: View; click: "keep" | "" }
  | { kind: "box"; add: boolean; on: Found | null }
  | { kind: "move"; anchor: P; ids: Set<number>; chosen: Set<object>; turn: number; flip: boolean; again: Found | null }
  | { kind: "slide"; track: Track; path: P[]; seg: number; hold: P[]; last: P[] }
  | { kind: "bend"; track: Track; path: P[]; i: number; last: P[] }
  | { kind: "point"; of: Zone | P[]; i: number; ring: P[] }
  | { kind: "side"; of: Zone | P[]; i: number }
  | { kind: "rect" });
/** The board as it would be if the drag ended now. */
type Preview = { design: Design; parts: Set<number>; without: Set<object>; things: Set<object>; picked: Set<object>; rats: Link[]; bad: Item[]; crowd: number[] };
type Memo = { key: unknown[]; scene: Paint.Scene };

const KEEP = "board-layout", FIRST: Prefs = { unit: "mm", grid: 0.5, visible: 255, parts: true, names: true, rats: true, fill: true, way: "round", trail: true };
const recall = (): Prefs => { try { return { ...FIRST, ...JSON.parse(localStorage.getItem(KEEP) ?? "{}"), visible: 255 }; } catch { return FIRST; } };
const GRIDS = { mm: [5, 2.54, 1.27, 1, 0.5, 0.25, 0.1, 0.05], mil: [100, 50, 25, 20, 10, 5, 2, 1].map((n) => n * G.MIL) }, WIDTHS = [0.1, 0.15, 0.2, 0.25, 0.3, 0.4, 0.5, 0.8, 1, 1.5, 2, 3];
const sameSet = (a: ReadonlySet<unknown>, b: ReadonlySet<unknown>) => a.size === b.size && [...a].every((x) => b.has(x));
const sameKey = (a: unknown[], b: unknown[]) => a.length === b.length && a.every((x, i) => x === b[i] || (x instanceof Set && b[i] instanceof Set && sameSet(x, b[i] as Set<unknown>)));
const NOBODY: ReadonlySet<never> = new Set();
const TEXTS = { text: "", height: 1.5, across: 3.2 };

export function Layout({ design, change, pick, setPick, inset, side, dark, locked, say }: PageProps) {
  const [, redraw] = useReducer((n: number) => n + 1, 0);
  const canvas = useRef<HTMLCanvasElement>(null), coords = useRef<HTMLSpanElement>(null), hint = useRef<HTMLParagraphElement>(null);
  const [prefs, keepPrefs] = useState(recall), [active, setActiveNow] = useState(0), [tool, setToolNow] = useState<Tool>("select"), [chosen, setChosen] = useState<Set<object>>(new Set()), [width, setWidth] = useState<number | null>(null), [net, setNet] = useState(""), [text, setText] = useState(TEXTS), [sizing, setSizing] = useState(false), [found, setFound] = useState<Finding | null>(null);
  const { shapes, missing } = useShapes(design), check = useCheck(design), auto = useAuto(say), { offer, job } = auto, busy = !!job || !!offer;
  const shown = offer?.design ?? design, { pour, wrong } = usePour(shown, shapes), layers = design.board.layers, layer = Math.min(active, layers - 1);
  const world = useMemo(() => new World(shown, shapes), [shown, shapes]), [rats, open] = useMemo(() => { const count = { open: 0 }; return [links(world, pour, undefined, count), count.open] as const; }, [world, pour]);
  const total = useMemo(() => { const on = new Set(shown.parts.filter((p) => p.place && shapes.has(p.footprint)).map((p) => p.id)); return shown.nets.reduce((s, n) => s + Math.max(0, n.pins.filter((q) => on.has(q.part)).length - 1), 0); }, [shown, shapes]);
  const setPrefs = (p: Partial<Prefs>) => keepPrefs((o) => { const n = { ...o, ...p }; try { localStorage.setItem(KEEP, JSON.stringify(n)); } catch { /* not kept, still used */ } return n; });
  const s = useRef({ view: { x: 0, y: 0, k: 8 } as View, W: 0, H: 0, frame: 0, fitted: false, on: false, px: [0, 0] as P, raw: [0, 0] as P, free: false, space: false, drag: null as Drag | null, preview: null as Preview | null, route: null as R.Route | null, lead: [] as P[], catch: null as P | null, points: [] as P[], hover: null as Found | null, holding: null as { ids: number[]; turn: number; back: boolean } | null,
    base: null as HTMLCanvasElement | null, key: [] as unknown[], at: { x: 0, y: 0, k: 1 } as View, rest: [] as unknown[], stirred: 0, later: 0, last: 0, slow: 0, wheel: { at: 0, mouse: false }, pinch: 0,
    still: null as Memo | null, glow: null as Memo | null, nets: null as Memo | null, hot: null as Memo | null, goal: null as { key: unknown[]; at: P | null } | null });
  const c = s.current;
  /** Everything the canvas needs from the last render; its listeners are set once. */
  const now = { design, shown, shapes, world, rats, open, pour, pick, chosen, prefs, layer, layers, tool, width, net, text, dark, inset, locked, busy, found, findings: check.on ? check.findings : [], offer };
  const n = useRef(now); n.current = now;

  // ---- The view ----

  const eye = (): Paint.Eye => ({ ...c.view, W: c.W, H: c.H }), board = (p: P) => Paint.toBoard(eye(), p), screen = (p: P) => Paint.toScreen(eye(), p), reach = (px = 6) => px / c.view.k;
  const paint = () => { if (!c.frame) c.frame = requestAnimationFrame((t) => { c.frame = 0; draw(t); }); };
  const look = (v: View) => { c.view = { ...v, k: Math.min(2000, Math.max(0.2, v.k)) }; c.stirred = performance.now(); c.raw = board(c.px); paint(); };
  const zoom = (f: number, x = (c.W + inset.left - inset.right) / 2, y = c.H / 2) => { const p = board([x, y]), k = Math.min(2000, Math.max(0.2, c.view.k * f)); look({ k, x: p[0] - (x - c.W / 2) / k, y: p[1] + (y - c.H / 2) / k }); };
  const fit = (box?: G.Box) => {
    const { shown: d, shapes: f, inset: i } = n.current, b = box ?? G.join([...d.board.outline.map((r) => G.boxOf(r)), ...d.parts.filter((p) => p.place).map((p) => G.boxOf(courtOf(p, f)))]) ?? [-40, -25, 40, 25];
    const top = 204, bottom = 140, w = Math.max(100, c.W - i.left - i.right - 60), h = Math.max(100, c.H - top - bottom), k = Math.min(400, Math.min(w / Math.max(0.5, b[2] - b[0]), h / Math.max(0.5, b[3] - b[1])) * 0.95), m = G.mid(b);
    look({ k, x: m[0] - (i.left - i.right) / 2 / k, y: m[1] + (top - bottom) / 2 / k });
  };
  const show = (f: Finding) => {
    setFound(f === found ? null : f); if (f === found) return; setPick({ parts: f.parts, nets: f.nets }); setChosen(new Set());
    if (f.layer !== null && f.layer < layers) setActive(f.layer);
    const at = f.at ?? (() => { const l = design.parts.filter((p) => f.parts.includes(p.id) && p.place).map((p) => G.boxOf(courtOf(p, shapes))), b = G.join(l); return b && G.mid(b); })(); if (!at) return;
    const k = Math.max(c.view.k, 32); look({ k, x: at[0] - (inset.left - inset.right) / 2 / k, y: at[1] });
  };

  // ---- Painting ----

  const memo = (slot: "still" | "glow" | "nets" | "hot", key: unknown[], make: () => Paint.Scene) => { const was = c[slot]; if (was && sameKey(was.key, key)) return was.scene; const scene = make(); c[slot] = { key, scene }; return scene; };
  const ink = (el: HTMLCanvasElement) => { const g = el.getContext("2d")!, r = devicePixelRatio || 1; g.setTransform(r, 0, 0, r, 0, 0); g.clearRect(0, 0, c.W, c.H); return g; };
  const style = (): Paint.Look => { const { prefs: p, dark: d, layer: a } = n.current; return { dark: d, active: a, visible: p.visible, parts: p.parts, names: p.names, rats: p.rats, fill: p.fill, grid: p.grid }; };
  /** The still part, drawn again only when it changed. If that is too slow to follow a pan, its last picture stands in until the hand rests. */
  const still = (g: CanvasRenderingContext2D, time: number) => {
    const m = n.current, r = devicePixelRatio || 1, v = c.view, p = c.preview, L = style(), sc = memo("still", [m.shown, m.shapes, m.pour, p?.parts ?? NOBODY, p?.without ?? NOBODY], () => Paint.scene(m.shown, m.shapes, m.pour, p ? { parts: p.parts, things: p.without } : undefined));
    const rest = [sc, c.W, c.H, r, L.dark, L.active, L.visible, L.parts, L.names, L.fill, L.grid], key = [...rest, v.x, v.y, v.k], el = (c.base ??= document.createElement("canvas")), stirring = time - c.stirred < 120;
    const step = time - c.last; c.last = time; if (stirring && step < 200) c.slow = c.slow * 0.8 + step * 0.2; else if (step > 1000) c.slow = Math.min(c.slow, 20);
    if (!sameKey(key, c.key)) {
      if (stirring && c.slow > 28 && sameKey(rest, c.rest)) { clearTimeout(c.later); c.later = window.setTimeout(paint, 130); const b = c.at, f = v.k / b.k; g.drawImage(el, c.W / 2 - (c.W / 2) * f + (b.x - v.x) * v.k, c.H / 2 - (c.H / 2) * f - (b.y - v.y) * v.k, c.W * f, c.H * f); return; }
      const q = canvas.current!; if (el.width !== q.width || el.height !== q.height) { el.width = q.width; el.height = q.height; }
      const b = ink(el); Paint.board(b, sc, eye(), L, m.layers, r); Paint.grid(b, eye(), L.grid, L.dark); c.key = key; c.rest = rest; c.at = v;
    }
    g.drawImage(el, 0, 0, c.W, c.H);
  };
  const draw = (time: number) => {
    const el = canvas.current; if (!el || !c.W) return;
    if (c.drag?.moved) c.preview = foresee(c.drag);
    const g = ink(el), m = n.current, e = eye(), r = devicePixelRatio || 1, t = Paint.tones(m.dark), L = style(), p = c.preview, d = p?.design ?? m.shown;
    still(g, time);
    const nets = new Set(c.route ? [c.route.net] : m.pick.nets);
    if (nets.size) Paint.lit(g, memo("nets", [d, m.shapes, nets, "nets"], () => Paint.scene(d, m.shapes, null, undefined, { parts: NOBODY, things: NOBODY, nets })), e, L, m.layers, r, false);
    if (p) { const only = { parts: p.parts, things: p.things }; Paint.board(g, Paint.scene(d, m.shapes, null, undefined, only), e, L, m.layers, r, true); }
    const parts = new Set(m.pick.parts), things = p ? p.picked : m.chosen;
    if ((parts.size || things.size) && !c.route) Paint.lit(g, memo("glow", [d, m.shapes, parts, things], () => Paint.scene(d, m.shapes, null, undefined, { parts, things })), e, L, m.layers, r, true);
    if (L.names && c.view.k > 9) for (const x of [nets.size ? c.nets : null, (parts.size || things.size) && !c.route ? c.glow : null]) if (x) Paint.numbers(g, x.scene, e, L);
    if (c.hover && !c.drag && m.tool === "select") { const h = c.hover, thing = "part" in h ? null : (h as { track?: object }).track ?? (h as { via?: object }).via ?? (h as { text?: object }).text ?? (h as { ring?: object }).ring ?? null, zone = h.kind === "zone" && h.edge ? h.zone : null; const ids = "part" in h ? new Set([h.part.id]) : NOBODY; if (ids.size || thing || zone) Paint.outlineOf(g, memo("hot", [d, m.shapes, ids, thing ?? zone], () => Paint.scene(d, m.shapes, null, undefined, { parts: ids, things: new Set([(thing ?? zone)!]) })), e, r, t.blue); }
    if (m.prefs.rats) Paint.rats(g, p ? p.rats : m.rats, e, r, m.dark, (x) => nets.has(x));
    if (p) { Paint.fill(g, e, r, p.bad.map((i) => i.shape), t.bad, 0.75); for (const id of p.crowd) { const x = d.parts.find((q) => q.id === id); if (x) Paint.outline(g, e, r, courtOf(x, m.shapes), { color: t.bad, closed: true, width: 2 }); } }
    const one = shapely(); if (one && !p) { const ring = Array.isArray(one) ? one : one.outline; Paint.handles(g, e, ring, m.dark, ring.map((q, i) => G.mid(G.boxOf([q, ring[(i + 1) % ring.length]])))); }
    const only = m.chosen.size === 1 && !p && m.shown.board.tracks.find((x) => m.chosen.has(x)); if (only) Paint.handles(g, e, only.path, m.dark);
    route(g, e, r, t); hand(g, e, r, t);
    Paint.marks(g, e, m.findings, m.found, m.dark);
    if (c.drag?.kind === "box" && c.drag.moved) { const a = screen(c.drag.at), b = c.px, touch = b[0] < a[0], x = touch ? "76,175,110" : "80,140,245"; g.fillStyle = `rgba(${x},.13)`; g.strokeStyle = `rgb(${x})`; g.lineWidth = 1; g.setLineDash(touch ? [5, 4] : []); g.fillRect(a[0], a[1], b[0] - a[0], b[1] - a[1]); g.strokeRect(a[0], a[1], b[0] - a[0], b[1] - a[1]); g.setLineDash([]); }
  };
  const route = (g: CanvasRenderingContext2D, e: Paint.Eye, r: number, t: ReturnType<typeof Paint.tones>) => {
    const m = n.current, o = c.route; if (!o) return; const color = (l: number) => Paint.colorOf(l, m.layers, m.dark);
    for (const x of o.runs) Paint.outline(g, e, r, x.path, { color: color(x.layer), mm: x.width });
    if (c.lead.length > 1) { Paint.outline(g, e, r, c.lead, { color: `${color(o.layer)}33`, mm: o.width + 2 * m.design.rules.clearance }); Paint.outline(g, e, r, c.lead, { color: color(o.layer), mm: o.width }); }
    Paint.fill(g, e, r, o.vias.map((v) => ({ pts: [v.at], r: v.size / 2 })), t.ring); Paint.fill(g, e, r, o.vias.map((v) => ({ pts: [v.at], r: v.drill / 2 })), t.hole);
    const end = c.lead[c.lead.length - 1] ?? o.at, goal = target(o, end, every(m.layers)); if (goal && !G.same(goal, end)) Paint.outline(g, e, r, [end, goal], { color: t.accent, width: 1.25, dash: true });
  };
  /** What the pointer carries for the tool in use. */
  const hand = (g: CanvasRenderingContext2D, e: Paint.Eye, r: number, t: ReturnType<typeof Paint.tones>) => {
    const m = n.current, p = aim(); if (!c.on && !c.points.length) return;
    const ring = (q: P, px: number) => { const [x, y] = screen(q); g.strokeStyle = t.accent; g.lineWidth = 1.5; g.beginPath(); g.arc(x, y, px, 0, 7); g.stroke(); };
    if (c.catch) ring(c.catch, 7);
    const shut = m.tool === "zone" || m.tool === "edge" || m.tool === "cut";
    if (shut && c.drag?.kind === "rect" && c.drag.moved) Paint.outline(g, e, r, G.rectangle(G.boxOf([c.drag.at, p])), { color: t.accent, closed: true, fill: `${t.accent}22` });
    else if (shut && c.points.length) Paint.outline(g, e, r, [...c.points, bent(p)], { color: t.accent, closed: true, fill: `${t.accent}22` });
    if (shut && c.points.length > 2 && G.dist(screen(c.points[0]), c.px) < 10) ring(c.points[0], 7);
    if (m.tool === "via" || m.tool === "hole") { const a = m.tool === "via" ? m.design.rules.via : m.text.across, bad = m.tool === "via" && !m.world.clear({ pts: [p], r: a / 2 }, every(m.layers), viaNet(p)); Paint.outline(g, e, r, G.circle(p, a), { color: bad ? t.bad : t.accent, closed: true, fill: `${bad ? t.bad : t.accent}33` }); }
    if (m.tool === "text" && m.text.text) Paint.outline(g, e, r, worldText(p), { color: t.accent, closed: true, dash: true });
    if (m.tool === "measure" && c.points.length) { const a = c.points[0], b = c.points[1] ?? p, [x, y] = screen(G.mid(G.boxOf([a, b]))), u = m.prefs.unit, says = `${G.show(G.dist(a, b), u)} ${u}${G.straight(a, b) && (Math.abs(a[0] - b[0]) < 1e-4 || Math.abs(a[1] - b[1]) < 1e-4) ? "" : `  (${G.show(Math.abs(a[0] - b[0]), u)} across, ${G.show(Math.abs(a[1] - b[1]), u)} up)`}`; Paint.outline(g, e, r, [a, b], { color: t.accent }); Paint.outline(g, e, r, [a, [b[0], a[1]], b], { color: t.accent, dash: true, width: 1 }); ring(a, 4); ring(b, 4); g.font = "600 13px Inter, system-ui, sans-serif"; g.textAlign = "center"; g.textBaseline = "middle"; const w = g.measureText(says).width + 14; g.fillStyle = t.ink; g.beginPath(); g.roundRect(x - w / 2, y - 11, w, 22, 6); g.fill(); g.fillStyle = t.board; g.fillText(says, x, y + 1); }
    if (m.tool === "part" && c.holding) { const id = c.holding.ids[0], x = m.design.parts.find((q) => q.id === id); if (x) { const place = carried(p), ghost = E.put(m.design, id, place), w = new World(ghost, m.shapes), one = { parts: new Set([id]), things: NOBODY }; Paint.board(g, Paint.scene(ghost, m.shapes, null, undefined, one), e, style(), m.layers, r, true); const mine = new Set(m.design.nets.filter((q) => q.pins.some((i) => i.part === id)).map((q) => q.name)); Paint.rats(g, links(w, m.pour, mine), e, r, m.dark, () => true); Paint.fill(g, e, r, clashes(w, (i) => i.kind === "pad" && (i.of as Pad).part === id).map((i) => i.shape), t.bad, 0.75); } }
  };
  const worldText = (at: P): P[] => { const { text: x } = n.current, w = x.text.length * x.height * 0.42, h = x.height * 0.75; return G.rectangle([at[0] - w, at[1] - h, at[0] + w, at[1] + h]); };
  const carried = (at: P): Place => ({ at, turn: c.holding!.turn, back: c.holding!.back, fixed: false });

  // ---- Where the pointer means ----

  const snap = (p: P): P => { const g = n.current.prefs.grid; return c.free ? G.clean(p) : G.clean([Math.round(p[0] / g) * g, Math.round(p[1] / g) * g]); };
  const visibleLayers = () => n.current.prefs.visible & every(n.current.layers);
  /** The spot a click takes: the middle of a pad or the end of a track first, the grid otherwise. */
  const aim = (): P => {
    const m = n.current, o = c.route; c.catch = null;
    if (m.tool === "route" || m.tool === "measure" || m.tool === "via") { const hit = catches(m.world, c.raw, reach(o ? 9 : 7), o ? o.net : null, m.tool === "route" ? (o ? 1 << o.layer : visibleLayers()) : visibleLayers()); if (hit && !c.free) { c.catch = hit.at; return hit.at; }
      const edge = m.tool === "measure" && !c.free && m.shown.board.outline.flat().find((q) => G.dist(q, c.raw) < reach(7)); if (edge) { c.catch = edge; return edge; } }
    return snap(c.raw);
  };
  const bent = (p: P) => { const l = c.points[c.points.length - 1]; return l && !c.free ? snapOn(l, p) : p; };
  const snapOn = (a: P, p: P): P => { const h = G.held(a, p); return G.dist(h, p) < reach(10) ? h : p; };
  /** The nearest copper of the same net that the route does not hang on yet. */
  const target = (o: R.Route, from: P, on: number): P | null => { const m = n.current, held = [o.runs[0]?.path[0] ?? o.at, ...o.vias.map((v) => v.at)], key = [m.world, m.pour, o.net, on, ...held.flat(), ...from], was = c.goal; if (was && sameKey(was.key, key)) return was.at; const at = apart(m.world, m.pour, o.net, held, from, on); c.goal = { key, at }; return at; };
  const viaNet = (p: P) => { const m = n.current, hit = catches(m.world, p, 0.01, null, every(m.layers)); return hit?.item.net || m.net || m.pick.nets[0] || m.design.nets.find((x) => /^gnd$/i.test(x.name))?.name || m.design.nets[0]?.name || ""; };
  /** The one area or outline whose corners can be taken. */
  const shapely = (): Zone | P[] | null => { const m = n.current; if (m.chosen.size !== 1 || m.pick.parts.length || m.tool !== "select" || m.locked || m.busy) return null; const [x] = m.chosen, z = m.design.board.zones.find((q) => q === x) ?? m.design.board.outline.find((q) => q === x) ?? null; return z && (Array.isArray(z) ? z : z.outline).length <= 24 ? z : null; };
  const setActive = (l: number) => { setActiveNow(l); const v = n.current.prefs.visible; if (!(v & (1 << l))) setPrefs({ visible: v | (1 << l) }); };
  /** To another layer; a route goes there through a via. */
  const toLayer = (l: number) => { if (l < 0 || l >= layers) return; if (c.route && l !== c.route.layer) { settle(); const o = R.hop(world, c.route!, l); if (typeof o === "string") { say(o, true); return; } c.route = o; } setActive(l); follow(); paint(); redraw(); };

  // ---- Changing the board ----

  const stopped = () => { const m = n.current; if (m.locked) { say("The board cannot be changed just now."); return true; } if (m.busy) { say(m.offer ? "Keep or discard the result first." : "Wait for it to finish, or stop it."); return true; } return false; };
  const apply = (next: Design, label: string, keep: Set<object> = new Set()) => { if (stopped()) return false; if (next !== n.current.design) { change(next, label); setChosen(keep); setFound(null); } return true; };
  const ids = () => new Set(pick.parts), live = () => { const b = design.board, all = new Set<object>([...b.tracks, ...b.vias, ...b.zones, ...b.texts, ...b.outline]); return new Set([...chosen].filter((x) => all.has(x))); };
  const heldBack = (list: Set<number>, things: Set<object>) => { const p = design.parts.find((x) => list.has(x.id) && x.place?.fixed), t = [...design.board.tracks, ...design.board.vias].find((x) => things.has(x) && x.fixed); if (p) say(`${p.name} is held in place. Press L to let it go.`); else if (t) say("This copper is held in place. Press L to let it go."); return !!(p || t); };
  /** The design as the drag would leave it. */
  const foresee = (d: Drag): Preview | null => {
    const m = n.current, base = m.design; let next: Design, parts = new Set<number>(), picked = new Set<object>();
    const p = snap(c.raw), swapped = (a: object, b: object) => { picked = new Set([b]); return E.swap(base, new Map([[a, b]])); };
    if (d.kind === "move") { const by = G.sub(snap(G.add(d.anchor, G.sub(c.raw, d.at))), d.anchor), r = E.carry(base, m.shapes, d.ids, d.chosen, by, m.prefs.trail); next = r.design; if (d.flip) next = E.flip(next, m.shapes, d.ids); if (d.turn) next = E.turn(next, m.shapes, d.ids, d.turn, m.prefs.trail); parts = d.ids; picked = r.chosen; }
    else if (d.kind === "slide" || d.kind === "bend") { const from = d.kind === "slide" ? d.at : d.path[d.i], goal = d.kind === "slide" ? p : aimFor(d.track.net);
      // As far towards the pointer as there is room.
      for (const f of [1, 0.9, 0.8, 0.7, 0.6, 0.5, 0.4, 0.3, 0.2, 0.1]) { const q: P = f === 1 ? goal : [from[0] + (goal[0] - from[0]) * f, from[1] + (goal[1] - from[1]) * f], path = d.kind === "slide" ? R.slide(d.path, d.seg, q, d.hold) : R.corner(d.path, d.i, q); if (path.length > 1 && R.free(m.world, path, d.track.width, d.track.layer, d.track.net, (i) => i.of === d.track)) { d.last = path; break; } }
      next = swapped(d.track, { ...d.track, path: d.last }); }
    else if (d.kind === "point" || d.kind === "side") {
      const ring = Array.isArray(d.of) ? d.of : d.of.outline; let r: P[];
      if (d.kind === "point") r = d.ring.map((q, i) => (i === d.i ? p : q));
      else { const a = ring[d.i], j = (d.i + 1) % ring.length, b = ring[j], l = G.dist(a, b) || 1, u: P = [-(b[1] - a[1]) / l, (b[0] - a[0]) / l], off = (p[0] - a[0]) * u[0] + (p[1] - a[1]) * u[1]; r = ring.map((q, i) => (i === d.i || i === j ? G.clean([q[0] + u[0] * off, q[1] + u[1] * off]) : q)); }
      next = swapped(d.of, Array.isArray(d.of) ? r : { ...d.of, outline: r });
    } else return null;
    const nb = next.board, bb = base.board, was = new Set<object>([...bb.tracks, ...bb.vias, ...bb.zones, ...bb.texts, ...bb.outline]), is = [...nb.tracks, ...nb.vias, ...nb.zones, ...nb.texts, ...nb.outline], things = new Set<object>(is.filter((x) => !was.has(x))), kept = new Set<object>(is), without = new Set([...was].filter((x) => !kept.has(x)));
    const w = new World(next, m.shapes), nets = new Set<string>(); for (const i of w.items) if (i.net && (things.has(i.of) || (i.kind === "pad" && parts.has((i.of as Pad).part)))) nets.add(i.net);
    const bad = clashes(w, (i) => things.has(i.of) || (i.kind === "pad" && parts.has((i.of as Pad).part)));
    return { design: next, parts, without, things, picked, bad, rats: [...m.rats.filter((l) => !nets.has(l.net)), ...links(w, m.pour, nets)], crowd: parts.size ? crowded(next, m.shapes, parts) : [] };
  };
  const aimFor = (of: string): P => { const m = n.current, hit = catches(m.world, c.raw, reach(6), of, 1 << m.layer); return hit && hit.item.kind !== "track" && !c.free ? hit.at : snap(c.raw); };
  const setTool = (t: Tool) => { c.route = null; c.lead = []; c.points = []; c.holding = null; c.drag = null; c.preview = null; setToolNow(t); paint(); };
  const start = (t: Tool) => { if (t !== "select" && t !== "measure" && stopped()) return; setTool(t === tool ? "select" : t); };

  const select = (f: Found | null, add: boolean) => {
    const m = n.current; setFound(null);
    if (!f) { if (!add) { setChosen(new Set()); if (m.pick.parts.length || m.pick.nets.length) setPick({ parts: [], nets: [] }); } return; }
    if (f.kind === "pad" || f.kind === "part") { const id = f.part.id, had = m.pick.parts.includes(id); setPick(add ? { parts: had ? m.pick.parts.filter((x) => x !== id) : [...m.pick.parts, id], nets: [] } : { parts: [id], nets: [] }); if (!add) setChosen(new Set()); return; }
    const x: object = f.kind === "track" ? f.track : f.kind === "via" ? f.via : f.kind === "zone" ? f.zone : f.kind === "text" ? f.text : f.ring, net = "net" in x ? (x as { net: string }).net : "";
    const next = new Set(add ? m.chosen : []); if (add && next.has(x)) next.delete(x); else next.add(x); setChosen(next); setPick({ parts: add ? m.pick.parts : [], nets: net && !add ? [net] : [] });
  };
  const all = (t: Track) => { const m = n.current; setChosen(E.whole(m.shown, t, m.world.pads.filter((i) => i.net === t.net).map((i) => (i.of as Pad).at))); };
  const has = (f: Found) => { const m = n.current; return f.kind === "pad" || f.kind === "part" ? m.pick.parts.includes(f.part.id) : m.chosen.has(f.kind === "track" ? f.track : f.kind === "via" ? f.via : f.kind === "zone" ? f.zone : f.kind === "text" ? f.text : f.ring); };

  /** Fix the piece in hand. */
  const settle = () => { if (c.route && c.lead.length > 1) { c.route = R.fix(c.route, c.lead); c.lead = [c.route.at]; } };
  /** The piece in hand goes to the pointer. While the hand moves there is little time to look for a way; a click takes what it needs. */
  const follow = (ms = 30) => { const o = c.route; if (o) c.lead = R.lead(n.current.world, o, aim(), n.current.prefs.way, ms); };
  /** End the route here and keep it. */
  const keep = () => {
    const o = c.route; c.route = null; c.lead = []; if (!o || (!o.runs.length && !o.vias.length)) { paint(); redraw(); return; }
    const m = n.current, r = R.finish(m.design, o), stops = m.world.items.filter((i) => i.kind === "pad" && i.net === o.net).map((i) => (i.of as Pad).at).concat(r.design.board.vias.map((v) => v.at));
    apply(E.withBoard(r.design, { tracks: E.mend(r.design.board.tracks, new Set(r.tracks), stops) }), `Drew a track for ${o.net}`); redraw();
  };
  const routeAt = () => {
    const m = n.current; if (stopped()) return;
    if (!c.route) {
      const hit = catches(m.world, c.raw, reach(7), null, visibleLayers() & (1 << m.layer)) ?? catches(m.world, c.raw, reach(7), null, visibleLayers()), o = R.begin(m.design, hit, m.layer, m.width);
      if (typeof o === "string") { say(o); return; } c.route = o; c.lead = [o.at]; if (o.layer !== m.layer) setActive(o.layer); if (!m.world.clear({ pts: [o.at], r: o.width / 2 }, 1 << o.layer, o.net)) { say("A track this wide does not fit here. Choose a thinner one.", true); c.route = null; } redraw(); return;
    }
    follow(Infinity); const goal = c.catch, end = c.lead[c.lead.length - 1]; if (c.lead.length < 2) return; settle();
    if (goal && end && G.same(goal, end, 1e-3)) keep(); else redraw();
  };
  const closeRing = (ring: P[]) => {
    const t = n.current.tool, d = n.current.design; c.points = []; if (ring.length < 3 || Math.abs(G.area(ring)) < 0.05) { paint(); return; } const r = ring.map(G.clean);
    if (t === "zone") { const z: Zone = { net: areaNet(), layer: n.current.layer, outline: r }; apply(E.withBoard(d, { zones: [...d.board.zones, z] }), `Filled an area with ${z.net}`, new Set([z])); }
    else if (t === "edge") apply(E.edge(d, r), "Drew the edge of the board", new Set([r]));
    else if (!d.board.outline.length) say("Draw the edge of the board first."); else apply(E.cut(d, r), "Cut a hole in the board", new Set([r]));
    setTool("select");
  };
  const areaNet = () => { const m = n.current; return m.net || m.pick.nets[0] || m.design.nets.find((x) => /^gnd$/i.test(x.name))?.name || [...m.design.nets].sort((a, b) => b.pins.length - a.pins.length)[0]?.name || ""; };
  const place = () => {
    const h = c.holding; if (!h || stopped()) return; const id = h.ids[0], p = n.current.design.parts.find((x) => x.id === id); if (!p) { setTool("select"); return; }
    apply(E.put(n.current.design, id, carried(snap(c.raw))), `Placed ${p.name}`); const rest = h.ids.slice(1); if (rest.length) { c.holding = { ...h, ids: rest }; redraw(); } else setTool("select");
  };
  const pickUp = (id: number) => { if (stopped()) return; const rest = E.waiting(design).map((p) => p.id), i = rest.indexOf(id); if (!shapes.has(design.parts.find((p) => p.id === id)?.footprint ?? "")) { say("Its shape is not in the library, so it cannot be placed yet.", true); return; } setTool("part"); c.holding = { ids: i < 0 ? [id] : [...rest.slice(i), ...rest.slice(0, i)].filter((x) => shapes.has(design.parts.find((p) => p.id === x)!.footprint)), turn: 0, back: false }; redraw(); };
  const layOut = () => { const next = E.lay(design, shapes); if (next === design) { say("There is nothing left to put beside the board."); return; } if (apply(next, "Put the parts beside the board")) requestAnimationFrame(() => fit()); };

  const act = {
    turn: (by = 90) => { if (c.holding) { c.holding = { ...c.holding, turn: G.angle(c.holding.turn + by) }; paint(); return; } if (c.drag?.kind === "move") { c.drag.turn += by; c.drag.moved = true; paint(); return; } const t = live(), l = design.board.texts.filter((x) => t.has(x)); if (pick.parts.length) { if (!heldBack(ids(), new Set())) apply(E.turn(design, shapes, ids(), by, prefs.trail), `Turned ${E.names(design, ids())}`, t); } else if (l.length) { const m = new Map<object, object>(l.map((x) => [x, { ...x, turn: G.angle(x.turn + by) }])); apply(E.swap(design, m), "Turned the text", new Set(m.values())); } else say("Choose a part to turn first."); },
    flip: () => { if (c.holding) { c.holding = { ...c.holding, back: !c.holding.back }; paint(); return; } if (c.drag?.kind === "move") { c.drag.flip = !c.drag.flip; c.drag.moved = true; paint(); return; } if (!pick.parts.length) { say("Choose a part to turn over first."); return; } if (!heldBack(ids(), new Set())) apply(E.flip(design, shapes, ids()), `Turned over ${E.names(design, ids())}`); },
    hold: () => { const t = live(), all = [...design.parts.filter((p) => pick.parts.includes(p.id) && p.place).map((p) => p.place!.fixed), ...[...design.board.tracks, ...design.board.vias].filter((x) => t.has(x)).map((x) => x.fixed)]; if (!all.length) { say("Choose parts or tracks to hold first."); return; } const on = !all.every(Boolean), next = E.hold(design, ids(), t, on), b = design.board, nb = next.board, seen = new Set<object>([...nb.tracks.filter((_, i) => t.has(b.tracks[i])), ...nb.vias.filter((_, i) => t.has(b.vias[i]))]); apply(next, on ? "Held in place" : "Let go", seen); },
    remove: () => { const t = live(), l = ids(); if (!t.size && !l.size) return; if (heldBack(l, t)) return; const edge = t.size === 1 && !l.size && t.has(design.board.outline[0]); if (edge && design.board.outline.length > 1) { say("Remove the holes before the edge."); return; } apply(E.remove(design, l, t), l.size ? (t.size ? "Removed what was chosen" : `Took ${E.names(design, l)} off the board`) : t.size === 1 && design.board.tracks.some((x) => t.has(x)) ? "Removed a track" : "Removed what was chosen"); setPick({ parts: [], nets: [] }); },
    align: (how: E.Side | "across" | "down") => apply(how === "across" || how === "down" ? E.spread(design, shapes, ids(), how === "across" ? 0 : 1) : E.align(design, shapes, ids(), how), how === "across" || how === "down" ? "Spread the parts" : "Lined up the parts"),
    nudge: (by: P) => { const t = live(); if ((!t.size && !pick.parts.length) || heldBack(ids(), t)) return; const r = E.carry(design, shapes, ids(), t, by, prefs.trail); apply(r.design, pick.parts.length ? `Moved ${E.names(design, ids())}` : "Moved what was chosen", r.chosen); },
    width: (back: boolean) => { const least = c.route ? R.sizes(design, c.route.net).track : design.rules.track, l = [...new Set([least, ...WIDTHS.filter((w) => w > least)])], t = live(), chosenTracks = design.board.tracks.filter((x) => t.has(x)), was = c.route?.width ?? chosenTracks[0]?.width ?? width ?? least, i = l.findIndex((w) => w >= was - 1e-6), w = l[(i + (back ? l.length - 1 : 1)) % l.length]; setAs(w); },
    via: () => { if (!c.route) return start("via"); if (layers < 2) { say("This board has copper on one side only."); return; } toLayer(c.route.layer === 0 ? (active === 0 ? layers - 1 : active) : 0); },
    end: () => { const o = c.route; if (!o) return; settle(); const from = c.route!.at, goal = target(c.route!, from, 1 << o.layer), w = n.current.world; if (!goal) { say("There is nothing left to join on this layer. Try a via (V)."); redraw(); paint(); return; } const r = R.walk(w, from, goal, o.width, o.layer, o.net, 30000); if (!r.whole) { say("There is no way through on this layer. Try a via (V)."); redraw(); paint(); return; } c.route = R.fix(c.route!, r.path); keep(); },
  };
  /** One width for the route in hand, the chosen tracks, and the next route. */
  const setAs = (w: number) => {
    const t = live(), l = design.board.tracks.filter((x) => t.has(x)); if (c.route || !l.length || tool !== "select") setWidth(w); if (c.route) { c.route = { ...c.route, width: w }; follow(); paint(); redraw(); return; }
    if (l.length && tool === "select") { const m = new Map<object, object>(l.map((x) => [x, { ...x, width: w }])); apply(E.swap(design, m), "Changed the width", new Set([...t].map((x) => m.get(x) ?? x))); }
  };

  // ---- The pointer ----

  const capture = (e: PointerEvent, d: Drag) => { c.drag = d; try { canvas.current!.setPointerCapture(e.pointerId); } catch { /* the pointer is already gone */ } };
  const place0 = (e: { clientX: number; clientY: number; altKey?: boolean }) => { const b = canvas.current!.getBoundingClientRect(); c.px = [e.clientX - b.left, e.clientY - b.top]; c.raw = board(c.px); if (e.altKey !== undefined) c.free = e.altKey; };
  const says = (f: Found | null) => {
    const m = n.current, el = hint.current; if (!el || m.tool !== "select") return;
    el.textContent = !f ? rested() : f.kind === "pad" ? `${f.part.name} pad ${f.pad.pin}${f.pad.net ? `, ${f.pad.net}` : ", not joined to anything"}` : f.kind === "part" ? [f.part.name, f.part.value, f.part.footprint].filter(Boolean).join(", ") : f.kind === "track" ? `Track of ${f.track.net}, ${G.show(f.track.width, m.prefs.unit)} ${m.prefs.unit} wide` : f.kind === "via" ? `Via of ${f.via.net || "no net"}` : f.kind === "zone" ? `Area filled with ${f.zone.net}` : f.kind === "text" ? "Text" : f.ring === m.shown.board.outline[0] ? "Edge of the board" : G.round(f.ring) ? "Hole" : "Cut-out";
  };
  const rested = () => { const m = n.current, k = m.pick.parts.length + m.chosen.size; return k > 1 ? `${k} chosen` : k ? "Drag to move it" : m.open ? `${m.open} still to join. Press X on a pad to draw a track.` : m.rats.length ? "All pads are joined. Some copper hangs loose: follow its thin line." : m.shown.board.tracks.length ? "Everything is joined" : "Click a part, a track or a pad"; };
  const move = (e: PointerEvent) => {
    place0(e); c.on = true; const d = c.drag, m = n.current;
    if (d && !d.moved && Math.hypot(c.px[0] - d.from[0], c.px[1] - d.from[1]) > 3) { d.moved = true; if (d.kind === "pan") canvas.current!.dataset.hand = "pan"; }
    if (d?.kind === "pan") { if (d.moved) { const k = d.view.k; c.view = { ...d.view, x: d.view.x - (c.px[0] - d.from[0]) / k, y: d.view.y + (c.px[1] - d.from[1]) / k }; c.stirred = performance.now(); } }
    else if (!d) { const f = m.tool === "select" ? under(m.world, c.raw, reach(4), m.layer, visibleLayers()) : null; c.hover = f; says(f); const over = f && !(f.kind === "zone" && !f.edge); canvas.current!.dataset.hand = over ? (has(f) ? "move" : "over") : ""; follow(); }
    if (coords.current) { const p = m.tool === "select" && !d ? c.raw : aim(), u = m.prefs.unit; coords.current.textContent = `${G.show(p[0], u, u === "mm" ? 2 : 0)}, ${G.show(p[1], u, u === "mm" ? 2 : 0)} ${u}`; }
    paint();
  };
  const down = (e: PointerEvent) => {
    place0(e); canvas.current!.focus({ preventScroll: true }); if (c.drag) return; const m = n.current, base = { from: c.px, at: c.raw, moved: false };
    if (e.button === 1 || e.button === 2 || c.space) { capture(e, { ...base, kind: "pan", view: c.view, click: e.button === 2 ? "keep" : "" }); return; } if (e.button) return;
    if (m.tool === "route") { routeAt(); paint(); return; }
    if (m.tool === "part") { place(); paint(); return; }
    if (m.tool === "measure") { const p = aim(); c.points = c.points.length === 1 ? [c.points[0], p] : [p]; paint(); return; }
    if (m.tool === "zone" || m.tool === "edge" || m.tool === "cut") {
      const p = bent(snap(c.raw)); if (!c.points.length) { c.points = [p]; capture(e, { ...base, at: p, kind: "rect" }); } else if (c.points.length > 2 && G.dist(screen(c.points[0]), c.px) < 10) closeRing(c.points); else if (!G.same(c.points[c.points.length - 1], p)) c.points = [...c.points, p]; paint(); return;
    }
    if (m.tool === "via") { const p = aim(); if (m.world.near(G.boxOf([p])).some((i) => (i.kind === "via" || (i.kind === "pad" && (i.of as Pad).drill > 0)) && G.same((i.of as Via | Pad).at, p, 0.01))) return; const net = viaNet(p), r = m.design.rules, v: Via = { net, at: p, drill: r.drill, size: r.via, fixed: false }; if (!m.world.clear({ pts: [p], r: r.via / 2 }, every(m.layers), net)) say(`There is no room for a via of ${net || "no net"} here.`, true); else apply(E.withBoard(m.design, { vias: [...m.design.board.vias, v] }), "Placed a via"); return; }
    if (m.tool === "hole") { const ring = G.circle(snap(c.raw), m.text.across); if (!m.design.board.outline.length) say("Set the size of the board first."); else if (!m.design.board.outline.some((x) => G.same(G.round(x)?.at ?? [NaN, NaN], snap(c.raw)))) apply(E.cut(m.design, ring), "Made a hole"); return; }
    if (m.tool === "text") { if (!m.text.text.trim()) { say("Type the text below first."); return; } const t: Text = { text: m.text.text.trim(), at: snap(c.raw), turn: 0, height: m.text.height, back: m.layer === m.layers - 1 && m.layers > 1 }; if (apply(E.withBoard(m.design, { texts: [...m.design.board.texts, t] }), "Placed a text", new Set([t]))) setTool("select"); return; }
    // Corners and sides of the one chosen outline come before what lies under them.
    const one = shapely(); if (one) { const ring = Array.isArray(one) ? one : one.outline, i = ring.findIndex((p) => G.dist(screen(p), c.px) < 8); if (i >= 0) { capture(e, { ...base, kind: "point", of: one, i, ring }); return; } const j = ring.findIndex((p, k) => G.dist(screen(G.mid(G.boxOf([p, ring[(k + 1) % ring.length]]))), c.px) < 7); if (j >= 0) { capture(e, { ...base, kind: "point", of: one, i: j + 1, ring: [...ring.slice(0, j + 1), c.raw, ...ring.slice(j + 1)] }); return; } const l = ring.findIndex((p, k) => G.toLine(c.raw, p, ring[(k + 1) % ring.length]) < reach(5)); if (l >= 0) { capture(e, { ...base, kind: "side", of: one, i: l }); return; } }
    const f = under(m.world, c.raw, reach(4), m.layer, visibleLayers());
    if (!f || (f.kind === "zone" && !has(f)) || (f.kind === "ring" && !G.round(f.ring) && !has(f)) || e.shiftKey || e.metaKey) { capture(e, { ...base, kind: "box", add: e.shiftKey || e.metaKey, on: f }); return; }
    const had = has(f); if (!had) select(f, false);
    if (m.locked || m.busy) return;
    const list = f.kind === "pad" || f.kind === "part" ? (had ? new Set(m.pick.parts) : new Set([f.part.id])) : had ? new Set(m.pick.parts) : new Set<number>(), things = f.kind === "pad" || f.kind === "part" ? (had ? new Set(m.chosen) : new Set<object>()) : had ? new Set(m.chosen) : new Set<object>([f.kind === "track" ? f.track : f.kind === "via" ? f.via : f.kind === "zone" ? f.zone : f.kind === "text" ? f.text : f.ring]);
    if (f.kind === "ring" && f.ring === m.design.board.outline[0] && !(had && things.size + list.size > 1)) return;
    if (f.kind === "track" && things.size + list.size === 1) {
      const t = f.track; if (t.fixed) { capture(e, { ...base, kind: "box", add: false, on: f }); return; } const hold = R.anchors(m.world, t), path = R.pinned(t.path, hold), i = path.findIndex((p) => G.dist(screen(p), c.px) < 7);
      if (i > 0 && i < path.length - 1 && !hold.some((q) => G.same(q, path[i], 1e-3))) capture(e, { ...base, kind: "bend", track: t, path, i, last: path });
      else { let seg = 0, d = Infinity; path.slice(1).forEach((q, j) => { const x = G.toLine(c.raw, path[j], q); if (x < d) { d = x; seg = j; } }); capture(e, { ...base, kind: "slide", track: t, path, seg, hold, last: path }); }
      return;
    }
    const first = f.kind === "pad" || f.kind === "part" ? f.part.place!.at : f.kind === "via" ? f.via.at : f.kind === "text" ? f.text.at : f.kind === "ring" ? G.round(f.ring)?.at ?? f.ring[0] : f.kind === "track" ? f.track.path[0] : f.zone.outline[0];
    capture(e, { ...base, kind: "move", anchor: first, ids: list, chosen: things, turn: 0, flip: false, again: had ? f : null });
  };
  const up = (e: PointerEvent) => {
    place0(e); const d = c.drag, m = n.current; if (!d) return; c.drag = null; const p = d.moved && d.kind !== "pan" ? foresee(d) : null; c.preview = null; canvas.current!.dataset.hand = "";
    if (d.kind === "pan") { if (!d.moved && d.click) { if (c.route) { settle(); keep(); } else if (c.points.length > 2 && m.tool !== "measure") closeRing(c.points); else if (m.tool !== "select") setTool("select"); } }
    else if (d.kind === "box") { if (!d.moved) select(d.on, d.add); else { const b = G.boxOf([d.at, c.raw]), r = E.within(m.shown, m.shapes, b, c.px[0] < d.from[0], visibleLayers()); setChosen(new Set([...(d.add ? m.chosen : []), ...r.chosen])); setPick({ parts: [...new Set([...(d.add ? m.pick.parts : []), ...r.parts])], nets: [] }); } }
    else if (d.kind === "rect") { if (d.moved) closeRing(G.rectangle(G.boxOf([d.at, snap(c.raw)]))); }
    else if (d.kind === "move" && !d.moved) { if (d.again && m.pick.parts.length + m.chosen.size > 1) select(d.again, false); else if (d.again?.kind === "pad" && d.again.pad.net) setPick({ parts: [d.again.part.id], nets: [d.again.pad.net] }); }
    else if (p) {
      if (d.kind === "move" && heldBack(d.ids, d.chosen)) { paint(); return; }
      if ((d.kind === "slide" || d.kind === "bend") && JSON.stringify(G.simple(d.last)) === JSON.stringify(G.simple(d.track.path))) { say("There is no room to move it that way."); paint(); return; }
      const tidy = p.design.board.tracks.some((t) => p.things.has(t) && t.path.length > 2) ? E.swap(p.design, new Map(p.design.board.tracks.filter((t) => p.things.has(t)).map((t) => { const x = { ...t, path: G.simple(t.path) }; if (p.picked.delete(t)) p.picked.add(x); return [t, x]; }))) : p.design;
      apply(tidy, d.kind === "move" ? (d.ids.size ? `Moved ${E.names(m.design, d.ids)}` : "Moved what was chosen") : d.kind === "slide" || d.kind === "bend" ? "Moved a track" : Array.isArray(d.of) ? "Changed the outline" : "Changed an area", p.picked);
    }
    paint();
  };
  const twice = () => { const m = n.current; if (m.tool === "route" && c.route) { settle(); keep(); } else if (m.tool === "zone" || m.tool === "edge" || m.tool === "cut") closeRing(c.points); else if (m.tool === "select") { const f = under(m.world, c.raw, reach(4), m.layer, visibleLayers()); if (f?.kind === "track") all(f.track); } };
  const wheel = (e: WheelEvent) => {
    e.preventDefault(); const b = canvas.current!.getBoundingClientRect(), x = e.clientX - b.left, y = e.clientY - b.top, t = performance.now(), a = Math.abs(e.deltaY);
    // A wheel starts with a whole notch or an uneven number, fingers with a few whole pixels. One gesture stays what it began as.
    if (t - c.wheel.at > 180) c.wheel.mouse = e.deltaX === 0 && (e.deltaMode === 1 || a >= 40 || !Number.isInteger(e.deltaY)); else if (e.deltaX) c.wheel.mouse = false; c.wheel.at = t; if (c.pinch) return;
    if (e.ctrlKey) zoom(Math.exp(-e.deltaY * 0.012), x, y); else if (c.wheel.mouse || e.metaKey) zoom(Math.exp(-Math.sign(e.deltaY) * Math.min(0.5, Math.max(0.1, a * (e.deltaMode === 1 ? 0.06 : 0.0018)))), x, y); else look({ ...c.view, x: c.view.x + e.deltaX / c.view.k, y: c.view.y - e.deltaY / c.view.k });
    follow();
  };
  /** Safari's engine, which the Mac app runs in, tells of a pinch this way and not as a wheel. */
  const pinch = (e: Event) => { e.preventDefault(); const g = e as Event & { scale: number; clientX: number; clientY: number }, b = canvas.current!.getBoundingClientRect(); if (e.type === "gesturestart") c.pinch = 1; else if (e.type === "gestureend") c.pinch = 0; else if (g.scale > 0 && c.pinch) { zoom(g.scale / c.pinch, g.clientX - b.left, g.clientY - b.top); c.pinch = g.scale; follow(); } };
  const key = (e: KeyboardEvent) => {
    if (!canvas.current?.clientWidth) return; const el = e.target as HTMLElement; if (/TEXTAREA|INPUT|SELECT/.test(el.tagName) || el.isContentEditable || document.querySelector("dialog[open],[role=dialog]")) return;
    const k = e.key.toLowerCase(), did = () => { e.preventDefault(); e.stopPropagation(); };
    if (e.metaKey || e.ctrlKey) { if (k === "0") { did(); fit(); } else if (k === "a") { did(); setChosen(new Set([...design.board.tracks, ...design.board.vias, ...design.board.texts])); setPick({ parts: design.parts.filter((p) => p.place).map((p) => p.id), nets: [] }); } else if (k === "z" && !e.shiftKey && (c.route || c.points.length)) { did(); stepBack(); } return; }
    const onButton = !!el.closest("button,[role=menu],[role=listbox],[role=radio]"); if (onButton && (k === " " || k === "enter" || k.startsWith("arrow"))) return;
    if (k === " ") { did(); c.space = true; return; }
    if (k === "escape") { did(); if (c.drag) { c.drag = null; c.preview = null; } else if (c.route || c.points.length) { c.route = null; c.lead = []; c.points = []; redraw(); } else if (tool !== "select") setTool("select"); else { select(null, false); } paint(); return; }
    if (k === "enter") { if (c.route) { did(); settle(); keep(); } else if (c.points.length > 2) { did(); closeRing(c.points); } return; }
    if (k === "backspace" || k === "delete") { did(); if (c.route || c.points.length) stepBack(); else act.remove(); return; }
    if (k.startsWith("arrow")) { did(); const g = prefs.grid * (e.shiftKey ? 10 : 1); act.nudge(k === "arrowleft" ? [-g, 0] : k === "arrowright" ? [g, 0] : k === "arrowup" ? [0, g] : [0, -g]); return; }
    if (/^[1-8]$/.test(k)) { did(); toLayer(+k - 1); return; }
    if (e.altKey) return;
    const f = ({ x: () => { if (c.route) return; if (tool !== "route") { if (stopped()) return; setTool("route"); n.current = { ...n.current, tool: "route" }; } if (c.on && catches(world, c.raw, reach(7), null, visibleLayers())) routeAt(); }, v: act.via, z: () => start("zone"), t: () => start("text"), m: () => start("measure"), r: () => act.turn(e.shiftKey ? -90 : 90), f: () => (c.route ? act.end() : act.flip()), l: act.hold, w: () => act.width(e.shiftKey), "/": () => { if (c.route) { c.route = { ...c.route, slant: !c.route.slant }; follow(); } }, u: () => { const t = design.board.tracks.find((x) => chosen.has(x)); if (t) all(t); }, "+": () => zoom(1.4), "=": () => zoom(1.4), "-": () => zoom(1 / 1.4) } as Record<string, () => void>)[k];
    if (f) { did(); f(); paint(); }
  };
  const stepBack = () => { if (c.route) { const b = R.back(c.route); c.route = b; if (b) { if (b.layer !== layer) setActive(b.layer); follow(); } else c.lead = []; } else c.points = c.points.slice(0, -1); redraw(); paint(); };

  // ---- Wiring ----

  const hands = useRef({ move, down, up, twice, wheel, pinch, key }); hands.current = { move, down, up, twice, wheel, pinch, key };
  useLayoutEffect(() => {
    const el = canvas.current!, resize = () => { const w = el.clientWidth, h = el.clientHeight, r = devicePixelRatio || 1; if (!w || !h) return; c.W = w; c.H = h; el.width = w * r; el.height = h * r; if (!c.fitted) { c.fitted = true; fit(); } draw(performance.now()); };
    const seen = new ResizeObserver(resize); seen.observe(el); resize();
    const on: [EventTarget, string, (e: never) => void][] = [
      [el, "pointermove", (e: PointerEvent) => hands.current.move(e)], [el, "pointerdown", (e: PointerEvent) => hands.current.down(e)], [el, "pointerup", (e: PointerEvent) => hands.current.up(e)], [el, "pointercancel", () => { c.drag = null; c.preview = null; paint(); }], [el, "dblclick", () => hands.current.twice()],
      [el, "wheel", (e: WheelEvent) => hands.current.wheel(e)], [el, "contextmenu", (e: Event) => e.preventDefault()], [el, "pointerleave", () => { if (!c.drag) { c.on = false; c.hover = null; paint(); } }],
      ...["gesturestart", "gesturechange", "gestureend"].map((t): [EventTarget, string, (e: never) => void] => [el, t, (e: Event) => hands.current.pinch(e)]),
      [window, "keyup", (e: KeyboardEvent) => { if (e.key === " ") c.space = false; }], [window, "blur", () => { c.space = false; }],
    ];
    for (const [t, name, f] of on) t.addEventListener(name, f as (e: Event) => void, { passive: false });
    const keys = (e: KeyboardEvent) => hands.current.key(e); addEventListener("keydown", keys, true);
    return () => { seen.disconnect(); cancelAnimationFrame(c.frame); clearTimeout(c.later); c.frame = 0; for (const [t, name, f] of on) t.removeEventListener(name, f as (e: Event) => void); removeEventListener("keydown", keys, true); };
  }, []); // eslint-disable-line
  // A route belongs to the board it was begun on: when that changes under it, it goes.
  useEffect(() => { if (c.route) { c.route = null; c.lead = []; } if (c.drag && c.drag.kind !== "pan") { c.drag = null; c.preview = null; } c.hover = null; redraw(); }, [design]); // eslint-disable-line
  const had = useRef(false), some = design.board.outline.length > 0 || design.parts.some((p) => p.place);
  useEffect(() => { if (some && !had.current && c.W) fit(); had.current = some; }, [some]); // eslint-disable-line
  useEffect(() => { if (offer?.kind === "place") fit(); }, [offer]); // eslint-disable-line
  useEffect(() => { paint(); says(null); });

  // ---- The page ----

  const setWay = (v: string) => { setPrefs({ way: v as Prefs["way"] }); }, unit = prefs.unit, off = locked || busy, o = c.route, count = pick.parts.length;
  const keepOffer = (x: Offer) => { if (locked) { say("The board cannot be changed just now."); return; } if (x.from !== design) { say("The board changed while this was worked out. Run it again.", true); auto.drop(); return; } auto.drop(); change(x.design, x.kind === "place" ? "Placed the parts" : "Routed the tracks"); setChosen(new Set()); };
  const run = (kind: "place" | "route") => { if (stopped()) return; if (!design.board.outline.length) { say("Set the size of the board first."); setSizing(true); return; } if (kind === "route" && !design.parts.some((p) => p.place)) { say("Put the parts on the board first."); return; } setTool("select"); void auto.start(kind, design); };
  const Btn = ({ id, label, keys, onClick, on, no }: { id: string; label: string; keys?: string; onClick: () => void; on?: boolean; no?: boolean }) => <Tooltip content={label} shortcut={keys}><IconButton icon={ART[id]} label={label} size="sm" pressed={on} disabled={no} onClick={onClick} /></Tooltip>;
  const tools = (t: Tool, id: string, label: string, keys?: string, free = false) => Btn({ id, label, keys, on: tool === t, no: !free && off, onClick: () => start(t) });
  const lengthBox = (label: string, value: number, done: (mm: number) => void) => <label>{label}<input className="num" key={`${label}${value}${unit}`} defaultValue={G.show(value, unit)} aria-label={label} onFocus={(e) => e.currentTarget.select()} onBlur={(e) => { const v = G.read(e.currentTarget.value, unit); if (v > 0) done(v); else e.currentTarget.value = G.show(value, unit); }} onKeyDown={(e) => { if (e.key === "Enter") { e.currentTarget.blur(); canvas.current?.focus(); } }} />{unit}</label>;
  const widthNow = o?.width ?? width ?? design.rules.track, widths = [...new Set([...(width === null || width < design.rules.track ? [] : [width]), design.rules.track, ...WIDTHS.filter((w) => w >= design.rules.track), widthNow])].sort((a, b) => a - b);
  const netBox = (value: string) => <Select size="sm" aria-label="Net" value={value} options={design.nets.map((x) => ({ value: x.name, label: x.name }))} onChange={setNet} />;
  const report = offer?.report;
  return (
    <>
      <canvas ref={canvas} className="board-canvas" tabIndex={0} data-tool={tool === "select" ? undefined : "draw"} aria-label={`Board with ${shown.parts.filter((p) => p.place).length} parts and ${shown.board.tracks.length} tracks, ${open} joins left to draw`} />
      <RibbonBar label="Board tools" counts={[2, 4, 3, 6, 3]}>
        <div role="group" aria-label="Point"><div>{tools("select", "select", "Choose and move", "Esc", true)}{tools("measure", "measure", "Measure", "M", true)}</div><span>Point</span></div>
        <div role="group" aria-label="Board"><div>{Btn({ id: "size", label: "Size and screw holes", onClick: () => { if (!stopped()) setSizing(true); }, no: off })}{tools("edge", "edge", "Draw the edge")}{tools("cut", "cut", "Cut a hole of any form")}{tools("hole", "hole", "Round hole")}{tools("text", "text", "Text", "T")}</div><span>Board</span></div>
        <div role="group" aria-label="Copper"><div>{tools("route", "route", "Draw a track", "X")}{tools("via", "via", "Via", "V")}{tools("zone", "zone", "Filled area", "Z")}</div><span>Copper</span></div>
        <div role="group" aria-label="Parts"><div>{Btn({ id: "turn", label: "Turn", keys: "R", onClick: () => act.turn(), no: off })}{Btn({ id: "flip", label: "Turn over to the other side", keys: "F", onClick: act.flip, no: off })}{Btn({ id: "hold", label: "Hold in place", keys: "L", onClick: act.hold, no: off })}{Btn({ id: "lay", label: "Put the rest beside the board", onClick: layOut, no: off || !E.waiting(design).length })}
          <DropdownMenu aria-label="Line up" width={230} trigger={({ toggle, triggerProps }) => <IconButton icon={ART.align} label="Line up the chosen parts" size="sm" disabled={off || count < 2} {...triggerProps} onClick={toggle} />} items={([["left", "Left sides"], ["centre", "Middles, one above another"], ["right", "Right sides"], ["top", "Tops"], ["middle", "Middles, side by side"], ["bottom", "Bottoms"], ["across", "Same room between, sideways"], ["down", "Same room between, up and down"]] as const).map(([how, label]) => ({ label, icon: ART[how], divider: how === "top" || how === "across", disabled: (how === "across" || how === "down") && count < 3, onSelect: () => act.align(how) }))} /></div><span>Parts</span></div>
        <div role="group" aria-label="Automatic"><div>{Btn({ id: "place", label: "Place the parts for me", onClick: () => run("place"), no: off })}{Btn({ id: "auto", label: "Draw the tracks for me", onClick: () => run("route"), no: off || !rats.length })}{Btn({ id: "check", label: "Check the board", onClick: check.start, on: check.on && check.busy })}</div><span>Automatic</span></div>
      </RibbonBar>

      {!design.board.outline.length && !design.parts.some((p) => p.place) && tool === "select" && !busy && <div className="draft-empty" style={{ "--from": `${inset.left}px`, "--to": `${inset.right}px` } as CSSProperties} role="group" aria-label="Start the board"><h3>Give the board a size</h3><p>{design.parts.length ? "Then put the parts on it and join them with tracks." : "Then add parts on the diagram. They show up here to be placed."}</p><div><Button icon={ART.size} disabled={off} onClick={() => setSizing(true)}>Set the size</Button><Button variant="secondary" disabled={off} onClick={() => start("edge")}>Draw the edge</Button></div></div>}

      {side && <aside className="panel side board-side" aria-label="Layers, what is chosen and rules"><div className="panel-body"><Side design={shown} shapes={shapes} missing={missing} dark={dark} locked={off} prefs={prefs} setPrefs={setPrefs} active={layer} setActive={toLayer} pick={pick} setPick={setPick} chosen={chosen} setChosen={setChosen} change={(d, label, keepThese) => apply(d, label, keepThese)}
        left={open} total={total} check={check} onCheck={check.start} found={found} onFound={show} onSize={() => { if (!stopped()) setSizing(true); }} onLay={layOut} onPlace={pickUp} onAlign={act.align} onTurn={() => act.turn()} onFlip={act.flip} onHold={act.hold} onWhole={all} wrong={wrong} /></div></aside>}

      <div className="console"><div className="console-box">
        {job ? <div className="board-line" role="status"><p><b>{job.kind === "place" ? "Placing the parts" : "Drawing the tracks"}</b> {job.says}</p><Button size="sm" variant="secondary" disabled={job.stopping} onClick={auto.stop}>{job.stopping ? "Stopping…" : "Stop"}</Button><div className="bar" role="progressbar" aria-label="Progress" aria-valuemin={0} aria-valuemax={100} aria-valuenow={Math.round(job.done * 100)}><i style={{ width: `${Math.max(2, job.done * 100)}%` }} /></div></div>
          : offer && report ? <div className="board-line" role="status"><p><b>{report.stopped ? "Stopped early. " : ""}{offer.kind === "route" ? `${report.joined} of ${report.total} joined` : "This is how the parts could stand"}</b>{offer.kind === "route" && report.missing.length > 0 && <> Not joined: {report.missing.slice(0, 2).map((x) => `${x.net} (${x.why})`).join(", ")}{report.missing.length > 2 ? ` and ${report.missing.length - 2} more` : ""}</>}{offer.kind === "route" && !report.missing.length && ` ${G.show(report.length, unit, 0)} ${unit} of track, ${report.vias} via${report.vias === 1 ? "" : "s"}`}</p><Button size="sm" variant="secondary" onClick={auto.drop}>Discard</Button><Button size="sm" onClick={() => keepOffer(offer)}>Keep</Button></div>
          : tool === "route" ? <div className="board-line"><p>{o ? <><b>{o.net}</b> Click to turn, V for the other side, F to finish, Enter to stop here</> : "Click a pad to start a track"}</p>
              <Select size="sm" aria-label="Width" value={String(widthNow)} options={widths.map((w) => ({ value: String(w), label: `${G.show(w, unit)} ${unit}` }))} onChange={(v) => setAs(+v)} />
              <Select size="sm" aria-label="When something is in the way" value={prefs.way} options={[{ value: "round", label: "Go round", description: "Finds a way past what is there" }, { value: "stop", label: "Stop there", description: "Goes as far as there is room" }]} onChange={setWay} /></div>
          : tool === "zone" ? <div className="board-line"><p>{c.points.length ? "Click the corners. Click the first one again to close it." : "Drag a rectangle, or click corner by corner"}</p>{netBox(areaNet())}</div>
          : tool === "via" ? <div className="board-line"><p>Click where the via goes. On copper it takes that net.</p>{netBox(viaNet([1e6, 1e6]))}</div>
          : tool === "text" ? <div className="board-line"><p>Click where the middle of it goes{layer === layers - 1 && layers > 1 ? ", on the back" : ""}</p><label>Text<input className="num board-words" autoFocus value={text.text} onChange={(e) => setText({ ...text, text: e.target.value })} onKeyDown={(e) => { if (e.key === "Escape") setTool("select"); if (e.key === "Enter") canvas.current?.focus(); }} /></label>{lengthBox("Height", text.height, (height) => setText({ ...text, height }))}</div>
          : tool === "hole" ? <div className="board-line"><p>Click where the hole goes</p>{lengthBox("Across", text.across, (across) => setText({ ...text, across }))}</div>
          : tool === "edge" || tool === "cut" ? <div className="board-line"><p>{c.points.length ? "Click the corners. Click the first one again to close it." : tool === "edge" ? "Drag a rectangle for the edge, or click corner by corner" : "Drag a rectangle to cut out, or click corner by corner"}</p></div>
          : tool === "measure" ? <div className="board-line"><p>Click two spots. It catches pads, ends of tracks and corners of the board.</p></div>
          : tool === "part" && c.holding ? <div className="board-line"><p><b>{design.parts.find((p) => p.id === c.holding!.ids[0])?.name}</b> Click to place it. R turns it, F puts it on the back.</p><Button size="sm" variant="secondary" onClick={() => setTool("select")}>Done</Button></div>
          : <div className="board-line" key="hint"><p ref={hint} aria-live="off" /></div>}
        <div className="status"><span ref={coords} className="coords">0, 0 {unit}</span><i />
          <Tooltip content="Show and type lengths in the other unit"><button aria-pressed={false} onClick={() => setPrefs({ unit: unit === "mm" ? "mil" : "mm", grid: unit === "mm" ? 20 * G.MIL : 0.5 })}>{unit}</button></Tooltip>
          <DropdownMenu aria-label="Grid" side="top" align="end" width={160} trigger={({ toggle, triggerProps }) => <button {...triggerProps} onClick={toggle}>Grid {G.show(prefs.grid, unit)}</button>} items={GRIDS[unit].map((g) => ({ label: `${G.show(g, unit)} ${unit}`, checked: Math.abs(g - prefs.grid) < 1e-6, onSelect: () => setPrefs({ grid: g }) }))} />
          <button aria-pressed={prefs.rats} onClick={() => setPrefs({ rats: !prefs.rats })}>Not joined</button>
          <Tooltip content="See the whole board" shortcut="⌘0"><IconButton icon={ART.fit} label="See the whole board" size="sm" onClick={() => fit()} /></Tooltip></div>
      </div></div>
      <SizeDialog open={sizing} onClose={() => setSizing(false)} design={design} shapes={shapes} unit={unit} onDone={(d, label) => { setSizing(false); if (apply(d, label)) requestAnimationFrame(() => fit()); }} />
    </>
  );
}
