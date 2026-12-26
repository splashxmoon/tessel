import { type CSSProperties, useEffect, useLayoutEffect, useMemo, useReducer, useRef, useState } from "react";
import { Button } from "@/components/ui/button";
import { DropdownMenu } from "@/components/ui/dropdown-menu";
import { IconButton } from "@/components/ui/icon-button";
import { Tooltip } from "@/components/ui/tooltip";
import { ART, svg } from "./art";
import { COMMANDS, resolve, SNAPS, suggest, UNIT_MM, type Engine, type Modes } from "./commands.ts";
import { PrintDialog, StyleDialog, type Print } from "./Dialogs";
import * as G from "./geom.ts";
import type { Ent, P, Shape } from "./geom.ts";
import { setSheet } from "./more.ts";
import { MakeDialog, store, TitleDialog } from "./MakeDialogs";
import { mark, paper, put, scene, toScreen, toWorld, type Eye } from "./paint.ts";
import { RIBBON } from "./ribbon.ts";
import { RibbonBar } from "@/components/RibbonBar";
import { Side } from "./Side";
import { portBox, size, type Port } from "./sheet.ts";
import { ease, glideFlat } from "@/lib/camera";
import "./draft.css";

const STATUS: [keyof Modes, string, string, string][] = [["grid", "Grid", "F7", "Show the grid"], ["snap", "Snap", "F9", "Jump to grid points"], ["ortho", "Ortho", "F8", "Right angles only"], ["polar", "Polar", "F10", "Hold to set angles"], ["osnap", "Osnap", "F3", "Catch ends, middles, centres and crossings"], ["track", "Track", "F11", "Line up with points you passed over"], ["dyn", "Input", "F12", "Show sizes at the pointer"]];

type View = { x: number; y: number; k: number };
/** What a press on the board has begun. Selecting, fencing and holding a grip work by dragging or by two clicks. */
type Drag = { x: number; y: number; moved: boolean } & ({ kind: "pan" } | { kind: "window" | "area"; a: P; /** A hatch under the press: a click takes it, a drag passes over it. */ on?: Ent } | { kind: "fence"; line: P[]; shift: boolean } | { kind: "port"; how: "move" | "pan" | number; from: Port; a: P });
export type DraftProps = {
  engine: Engine; dark: boolean;
  /** A drawing an agent is in the middle of, shown in place of the real one. */
  ghost: { engine: Engine; name: string; line: string } | null; inset: { left: number; right: number }; /** Whether the side panel is shown. */ side: boolean;
  onSave: () => void; onOpen: () => void; onNew: () => void;
  onPdf: (pdf: string) => void; onSolid: (kind: "extrude" | "revolve", ents: Ent[], value: number, axis?: [P, P]) => string; onViews: () => void; say: (t: string, bad?: boolean) => void;
};

/** The least one can type for a command. */
const shortest = (n: string) => [n, ...COMMANDS[n].slice(2)].reduce((a, b) => (b.length < a.length ? b : a));
/** A choice as a word, with the letters that pick it underlined: "cuTting edges" reads as Cutting edges. */
function Choice({ of: o, plain }: { of: string; plain: boolean }) {
  const w = /^[a-z]|^[A-Z]{2,}[a-z]/.test(o) ? o[0].toUpperCase() + o.slice(1).toLowerCase() : o.replace("enter", "entre"), key = [...o].map((l) => /[A-Z0-9]/.test(l)), from = key.indexOf(true); let to = from; while (key[to + 1]) to++;
  return from < 0 || plain ? <>{w}</> : <>{w.slice(0, from)}<u>{w.slice(from, to + 1)}</u>{w.slice(to + 1)}</>;
}

export function DraftView({ engine, ghost, dark, inset, side, onSave, onOpen, onNew, onPdf, onSolid, onViews, say }: DraftProps) {
  const [, redraw] = useReducer((n: number) => n + 1, 0);
  const canvas = useRef<HTMLCanvasElement>(null), tip = useRef<HTMLDivElement>(null), coords = useRef<HTMLSpanElement>(null), input = useRef<HTMLInputElement & HTMLTextAreaElement>(null), logBox = useRef<HTMLDivElement>(null);
  const [text, setText] = useState(""), [picked, setPicked] = useState(0), [print, setPrint] = useState<Print | null>(null), [styles, setStyles] = useState(false), [making, setMaking] = useState(false), [titling, setTitling] = useState(false), [tall, setTall] = useState(false), [snaps, setSnaps] = useState<P | null>(null);
  const s = useRef({ view: { x: 0, y: 0, k: 4 } as View, back: [] as View[], views: new Map<number, View>(), tab: -1, raw: [0, 0] as P, px: [0, 0] as P, on: false, drag: null as Drag | null, grip: null as { x: number; y: number; moved: boolean } | null, hot: [] as { id: number; i: number }[], held: null as Port | null, area: false, hover: undefined as Ent | undefined, aim: null as ReturnType<Engine["aim"]> | null, frame: 0, fitted: false, history: [] as string[], past: -1, dark, inset, ghost, W: 0, H: 0,
    /** The board without anything that follows the pointer, and how long it took to draw. */
    base: null as HTMLCanvasElement | null, key: "", at: { x: 0, y: 0, k: 1 } as View, rest: "", cost: 0, stirred: 0, later: 0, /** On the way to another view, until a hand takes it. */ glide: null as { from: View; to: View; at: number } | null, wheel: { at: 0, mouse: false }, middle: 0, pinch: 0 });
  const c = s.current; c.dark = dark; c.inset = inset; c.ghost = ghost;
  /** The drawing on show. */
  const E = () => c.ghost?.engine ?? engine;
  const [wide, setWide] = useState(0), consoleBox = useRef<HTMLDivElement>(null);
  const hand = useRef<HTMLDivElement>(null);

  const eye = (): Eye => ({ ...c.view, ox: c.W / 2, oy: c.H / 2 });
  const world = (x: number, y: number): P => toWorld(eye(), [x, y]), screen = (p: P): P => toScreen(eye(), p), onSheet = () => !c.ghost && engine.tab >= 0;
  /** A grid step that stays readable: 1, 2 or 5 of something. */
  const step = () => { const w = 14 / c.view.k, t = 10 ** Math.floor(Math.log10(w)); return [1, 2, 5, 10].map((n) => n * t).find((n) => n >= w)!; };
  const look = (v: View) => { c.glide = null; c.view = { ...v, k: Math.min(5e4, Math.max(1e-5, v.k)) }; c.stirred = performance.now(); paint(); };
  /** The board follows the engine to another sheet, and finds its old view again. */
  const sync = () => { const t = engine.tab; if (t === c.tab) return; c.views.set(c.tab, c.view); c.tab = t; const v = c.views.get(t); c.glide = null; if (v) c.view = v; else fit(undefined, true); };
  const go = (v: View) => { if (matchMedia("(prefers-reduced-motion: reduce)").matches) return look(v); c.glide = { from: c.view, to: v, at: performance.now() }; paint(); };
  const fit = (box?: G.Box, now = false) => {
    if (c.tab !== engine.tab) { c.views.set(c.tab, c.view); c.tab = engine.tab; }
    const sheet = onSheet() ? engine.doc.sheets[engine.tab] : null, b = box ?? (sheet ? ([0, 0, ...size(sheet)] as G.Box) : (E().span(E().shown) ?? [-60, -40, 60, 40]));
    const top = 164, bottom = engine.doc.sheets.length || engine.doc.edit ? 190 : 150, w = Math.max(100, c.W - c.inset.left - c.inset.right - 60), h = Math.max(100, c.H - top - bottom), k = Math.min(w / Math.max(1e-3, b[2] - b[0]), h / Math.max(1e-3, b[3] - b[1])) * 0.94;
    c.back = [...c.back.slice(-20), c.view];
    (now ? look : go)({ k, x: (b[0] + b[2]) / 2 - (c.inset.left - c.inset.right) / 2 / k, y: (b[1] + b[3]) / 2 + (top - bottom) / 2 / k });
  };
  const zoom = (f: number, x = (c.W + c.inset.left - c.inset.right) / 2, y = c.H / 2) => { const p = world(x, y), k = Math.min(5e4, Math.max(1e-5, c.view.k * f)); look({ k, x: p[0] - (x - c.W / 2) / k, y: p[1] + (y - c.H / 2) / k }); };
  const turn = (tab: number) => { engine.cancel(); engine.sel.clear(); engine.tab = tab; engine.port = -1; engine.changed(); };

  // ---- Painting ----

  const paint = () => { if (!c.frame) c.frame = requestAnimationFrame(() => { c.frame = 0; draw(); }); };
  const clear = (el: HTMLCanvasElement) => { const g = el.getContext("2d")!, r = devicePixelRatio || 1; g.setTransform(r, 0, 0, r, 0, 0); g.clearRect(0, 0, c.W, c.H); return g; };
  const seen = (): G.Box => { const a = world(0, c.H), b = world(c.W, 0); return [a[0], a[1], b[0], b[1]]; };
  const grid = (g: CanvasRenderingContext2D) => {
    const [x0, y0, x1, y1] = seen(), { W, H } = c, q = step();
    for (const [m, a] of [[1, c.dark ? 0.045 : 0.05], [5, c.dark ? 0.075 : 0.09]] as const) { g.strokeStyle = c.dark ? `rgba(255,255,255,${a})` : `rgba(20,25,45,${a})`; g.lineWidth = 1; g.beginPath(); const w = q * m; for (let x = Math.ceil(x0 / w) * w; x < x1; x += w) { const p = Math.round(screen([x, 0])[0]) + 0.5; g.moveTo(p, 0); g.lineTo(p, H); } for (let y = Math.ceil(y0 / w) * w; y < y1; y += w) { const p = Math.round(screen([0, y])[1]) + 0.5; g.moveTo(0, p); g.lineTo(W, p); } g.stroke(); }
    const o = screen([0, 0]); g.strokeStyle = "rgba(226,92,82,.55)"; g.beginPath(); g.moveTo(0, o[1]); g.lineTo(W, o[1]); g.stroke(); g.strokeStyle = "rgba(76,175,110,.55)"; g.beginPath(); g.moveTo(o[0], 0); g.lineTo(o[0], H); g.stroke();
  };
  /** Redraw the still part when it changed. While a big drawing is panned or zoomed, its last picture stands in until the hand rests. */
  const still = (g: CanvasRenderingContext2D) => {
    const r = devicePixelRatio || 1, v = c.view, rest = `${engine.version}|${c.W}|${c.H}|${r}|${c.dark}|${c.held ? JSON.stringify(c.held) : ""}`, key = `${rest}|${v.x}|${v.y}|${v.k}`, el = (c.base ??= document.createElement("canvas"));
    if (key !== c.key) {
      const wait = 110 - (performance.now() - c.stirred);
      if (rest === c.rest && c.cost > 14 && wait > 0) { clearTimeout(c.later); c.later = window.setTimeout(paint, wait + 5); const b = c.at, f = v.k / b.k; g.drawImage(el, c.W / 2 - (c.W / 2) * f + (b.x - v.x) * v.k, c.H / 2 - (c.H / 2) * f - (b.y - v.y) * v.k, c.W * f, c.H * f); return; }
      const t = performance.now(); if (el.width !== canvas.current!.width || el.height !== canvas.current!.height) { el.width = canvas.current!.width; el.height = canvas.current!.height; } const b = clear(el);
      if (onSheet()) paper(b, engine, eye(), c.held); else { if (engine.modes.grid) grid(b); scene(b, engine, eye(), seen(), { dark: c.dark, chosen: c.dark ? "#7ab0ff" : "#2468d8" }); }
      c.key = key; c.rest = rest; c.at = v; c.cost = performance.now() - t;
    }
    g.drawImage(el, 0, 0, c.W, c.H);
  };
  const draw = () => {
    const el = canvas.current; if (!el || !c.W) return;
    if (c.glide) { const k = (performance.now() - c.glide.at) / 220; c.view = glideFlat(c.glide.from, c.glide.to, ease(k)); c.stirred = performance.now(); if (k >= 1) c.glide = null; else paint(); if (c.on) { c.raw = world(...c.px); track(); } }
    const g = clear(el), { view } = c, accent = c.dark ? "#ff855f" : "#e4572e", blue = c.dark ? "#7ab0ff" : "#2468d8", v = eye();
    if (c.ghost) {
      if (engine.modes.grid) grid(g);
      const list = E().shown, known = new Set(engine.doc.ents), fresh = list.filter((e) => !known.has(e)), newest = fresh.at(-1);
      for (const e of list) if (e !== newest) put(g, E(), e, v, { dark: c.dark });
      if (newest) put(g, E(), newest, v, { dark: c.dark, color: accent, wide: 1.4 });
      const spot = newest && screen(newest.t === "text" ? newest.at : (G.grips(newest).at(-1) ?? [view.x, view.y])), h = hand.current;
      if (h) { h.hidden = !spot; if (spot) h.style.transform = `translate(${spot[0].toFixed(1)}px, ${spot[1].toFixed(1)}px)`; }
      return;
    }
    still(g);
    const a = engine.ask, now = c.aim?.p ?? c.raw, line = (p: P, q: P) => { g.beginPath(); g.moveTo(...p); g.lineTo(...q); g.stroke(); }, square = (q: P, hot: boolean) => { const x = Math.round(q[0]) - 3.5, y = Math.round(q[1]) - 3.5, near = c.on && !c.drag && G.dist(q, c.px) < 7; g.fillStyle = hot ? accent : near ? (c.dark ? "#ffc7b3" : "#ff9d7c") : c.dark ? "#1f62dc" : blue; g.fillRect(x, y, 7, 7); g.strokeStyle = c.dark ? "#dce8ff" : "#fff"; g.lineWidth = 1; g.strokeRect(x, y, 7, 7); };
    if (onSheet()) engine.doc.sheets[engine.tab]?.ports.forEach((p, i) => { const on = i === engine.port, b = portBox(on && c.held ? c.held : p), q = screen([b[0], b[3]]), z = screen([b[2], b[1]]); g.strokeStyle = on ? "#2468d8" : "rgba(60,70,95,.4)"; g.lineWidth = on ? 1.5 : 1; g.setLineDash(on ? [] : [4, 4]); g.strokeRect(q[0], q[1], z[0] - q[0], z[1] - q[1]); g.setLineDash([]); if (on) for (const x of [q, z, [q[0], z[1]], [z[0], q[1]]] as P[]) square(x, false); });
    let gone: Shape[] = []; if (a?.gone && c.on && !c.drag) try { gone = a.gone(now); } catch { /* nothing to cut */ }
    if (c.hover && !onSheet() && !gone.length && !engine.sel.has(c.hover.id) && engine.get(c.hover.id)) put(g, engine, c.hover, v, { dark: c.dark, color: blue, ...(c.hover.t === "hatch" ? { alpha: 0.6 } : { wide: 1.6, alpha: 0.75 }) });
    if (a && c.on) {
      const like = { id: -1, layer: engine.doc.layer, color: null, ltype: null, lw: null };
      for (const x of gone) put(g, engine, { ...like, ...x } as Ent, v, { dark: c.dark, color: c.dark ? "#ff6b61" : "#d8342a", wide: 1.8 });
      if (a.show) try { for (const x of a.show(now)) try { put(g, engine, { ...like, ...x } as Ent, v, { dark: c.dark, color: accent, wide: 0.5 }); } catch { /* not a shape yet */ } } catch { /* not possible here */ }
      if (a.base && (a.k === "point" || a.k === "num") && engine.name !== "LINE" && engine.name !== "PLINE") { g.strokeStyle = accent; g.globalAlpha = 0.45; g.setLineDash([4, 4]); g.lineWidth = 1; line(screen(a.base), screen(now)); g.setLineDash([]); g.globalAlpha = 1; }
    }
    if (!onSheet() && (!a || a.k === "select" || engine.name === "GRIP") && engine.sel.size) { let left = 300; for (const e of engine.doc.ents) if (engine.sel.has(e.id)) { G.grips(e).forEach((p, i) => { const q = screen(p), hot = c.hot.some((h) => h.id === e.id && h.i === i); /* The one on a dimension's number shows when the pointer is near, so the number can be read. */ if (e.t === "dim" && i === 4 && !hot && (!c.on || G.dist(q, c.px) > 22)) return; if (e.t !== "pline" || i < 400) square(q, hot); }); if (!--left) break; } }
    const d = c.drag, at = c.px;
    if ((d?.kind === "window" || d?.kind === "area") && c.on) { const p = screen(d.a), cross = d.kind === "window" && at[0] < p[0]; g.fillStyle = cross ? "rgba(76,175,110,.13)" : "rgba(80,140,245,.13)"; g.strokeStyle = cross ? "#4caf6e" : "#508cf5"; g.lineWidth = 1; g.setLineDash(cross ? [5, 4] : []); g.fillRect(p[0], p[1], at[0] - p[0], at[1] - p[1]); g.strokeRect(p[0] + 0.5, p[1] + 0.5, at[0] - p[0], at[1] - p[1]); g.setLineDash([]); }
    if (d?.kind === "fence") { g.strokeStyle = accent; g.lineWidth = 1.5; g.setLineDash([5, 4]); g.beginPath(); [...d.line, c.raw].forEach((p, i) => { const q = screen(p); if (i) g.lineTo(...q); else g.moveTo(...q); }); g.stroke(); g.setLineDash([]); }
    if (!c.on || d?.kind === "pan") return;
    for (const [p0, p1] of c.aim?.guide ?? []) { const p = screen(p0), q = screen(p1), u = G.unit(G.sub(q, p)); g.strokeStyle = "#4caf6e"; g.setLineDash([2, 4]); g.lineWidth = 1; line(a?.base && G.same(p0, a.base) ? q : p, [q[0] + u[0] * 2000, q[1] + u[1] * 2000]); g.setLineDash([]); }
    const q = screen(now), pick = !onSheet() && !c.area && (!a || a.k === "pick" || a.k === "select"), long = 26, hole = pick ? 5 : 0, dim = c.dark && !onSheet();
    g.strokeStyle = dim ? "rgba(255,255,255,.8)" : "rgba(20,22,35,.75)"; if (onSheet() && c.dark) g.strokeStyle = "#8b93a7"; g.lineWidth = 1; g.beginPath(); const X = Math.round(q[0]) + 0.5, Y = Math.round(q[1]) + 0.5; g.moveTo(X - long, Y); g.lineTo(X - hole, Y); g.moveTo(X + hole, Y); g.lineTo(X + long, Y); g.moveTo(X, Y - long); g.lineTo(X, Y - hole); g.moveTo(X, Y + hole); g.lineTo(X, Y + long); g.stroke(); if (pick) g.strokeRect(X - 5, Y - 5, 10, 10);
    if (c.aim?.mark) mark(g, c.aim.mark, X, Y);
  };

  // ---- The pointer ----

  const reach = () => 7 / c.view.k;
  /** What a click means: the object there, or the next one behind it when that is chosen already. ⇧ lets go of a chosen one. */
  const under = () => { const e = engine.at(c.raw, reach()), a = engine.ask; return e && engine.sel.has(e.id) && !engine.shifted && (!a || a.k === "select") ? engine.at(c.raw, reach(), engine.sel) ?? e : e; };
  const track = () => {
    const a = engine.ask, base = a?.base;
    c.aim = a && !onSheet() ? engine.aim(c.raw, 11 / c.view.k, step()) : null; if (onSheet()) engine.cursor = c.raw;
    c.hover = !onSheet() && !c.area && !c.drag && (!a || a.k === "pick" || a.k === "select") ? under() : undefined;
    const p = c.aim?.p ?? c.raw;
    if (coords.current) coords.current.textContent = `${engine.len(p[0], 2)}, ${engine.len(p[1], 2)}`;
    const t = tip.current; if (!t) return;
    const typed = a && a.k !== "text" ? (input.current?.value ?? "") : "", lines = [typed, c.aim?.mark?.replace("enter", "entre"), c.drag?.kind === "window" ? (c.px[0] < screen(c.drag.a)[0] ? "Takes what it touches" : "Takes what is inside") : "", c.area && !c.drag ? "Drag over what to print" : engine.modes.dyn && base && a?.k !== "select" ? `${engine.len(G.dist(base, p), 2)} ${engine.doc.units.kind === "decimal" ? engine.doc.units.unit : ""}  ${engine.ang(G.norm(G.angle(base, p)))}` : engine.modes.dyn && a?.k === "point" && !a.show && !c.aim?.mark ? a.msg : ""].filter(Boolean);
    t.hidden = !c.on || !lines.length || c.drag?.kind === "pan"; t.textContent = lines.join("  ·  ");
    if (t.hidden) return;
    // Beside the pointer, on the side that no panel covers.
    const q = screen(p), w = t.offsetWidth, h = t.offsetHeight, right = c.W - c.inset.right - 8, low = consoleBox.current?.offsetTop ?? c.H;
    t.style.transform = `translate(${Math.round(q[0] + 18 + w > right ? q[0] - 18 - w : q[0] + 18)}px, ${Math.round(q[1] + 18 + h > low - 8 ? q[1] - 18 - h : q[1] + 18)}px)`;
  };
  const move = (e: PointerEvent) => {
    const b = canvas.current!.getBoundingClientRect(), d = c.drag; c.px = [e.clientX - b.left, e.clientY - b.top]; c.on = true; engine.shifted = e.shiftKey;
    if (d?.kind === "pan") { look({ ...c.view, x: c.view.x - (c.px[0] - d.x) / c.view.k, y: c.view.y + (c.px[1] - d.y) / c.view.k }); d.x = c.px[0]; d.y = c.px[1]; }
    c.raw = world(...c.px);
    for (const x of [d, c.grip]) if (x && d?.kind !== "pan" && Math.hypot(c.px[0] - x.x, c.px[1] - x.y) > 4) x.moved = true;
    if (d?.kind === "fence" && e.buttons && G.dist(screen(d.line.at(-1)!), c.px) > 6) d.line.push(c.raw);
    if (d?.kind === "port" && d.moved) {
      const f = d.from, by = G.sub(c.raw, d.a);
      if (d.how === "move") c.held = { ...f, x: f.x + by[0], y: f.y + by[1] }; else if (d.how === "pan") c.held = { ...f, at: G.sub(f.at, G.mul(by, 1 / f.k)) };
      else { const l = d.how % 2 === 0, low = d.how < 2, x = l ? Math.min(f.x + by[0], f.x + f.w - 10) : f.x, y = low ? Math.min(f.y + by[1], f.y + f.h - 10) : f.y, w = l ? f.x + f.w - x : Math.max(10, f.w + by[0]), h = low ? f.y + f.h - y : Math.max(10, f.h + by[1]); c.held = { ...f, x, y, w, h, at: G.add(f.at, [(x + w / 2 - f.x - f.w / 2) / f.k, (y + h / 2 - f.y - f.h / 2) / f.k]) }; }
    }
    track(); paint();
  };
  const capture = (e: PointerEvent, d: Drag) => { c.drag = d; try { canvas.current!.setPointerCapture(e.pointerId); } catch { /* the pointer is gone */ } paint(); };
  const down = (e: PointerEvent) => {
    setSnaps(null); move(e); const at = { x: c.px[0], y: c.px[1], moved: false };
    // The wheel button pans; pressed twice it shows everything.
    if (e.button === 1) { const t = performance.now(), twice = t - c.middle < 350; c.middle = twice ? 0 : t; if (twice) { e.preventDefault(); fit(); return; } }
    if (e.button === 1 || (e.button === 0 && e.altKey)) { e.preventDefault(); capture(e, { ...at, kind: "pan" }); canvas.current!.style.cursor = "grabbing"; return; }
    if (e.button !== 0) return;
    const a = engine.ask, d = c.drag;
    if (d && d.kind !== "pan") { release(e.shiftKey); return; }
    if (c.area) { capture(e, { ...at, kind: "area", a: c.raw }); return; }
    if (a?.k === "point" || a?.k === "num") { setText(""); engine.click(c.aim?.p ?? c.raw); after(); return; }
    if (onSheet()) { hitPort(e, at); return; }
    const hit = under();
    if (a?.k === "pick") { if (!hit && a.fence) capture(e, { ...at, kind: "fence", line: [c.raw], shift: e.shiftKey }); else { engine.click(c.raw, hit, e.shiftKey); track(); } return; }
    if (a && a.k !== "select") return;
    if (!a && grab(e.shiftKey)) { c.grip = c.hot.length && engine.ask ? at : null; track(); paint(); return; }
    if (hit?.t === "hatch" && !engine.layerOf(hit).locked) capture(e, { ...at, kind: "window", a: c.raw, on: hit });
    else if (hit && !engine.layerOf(hit).locked) { if (a) engine.click(c.raw, hit, e.shiftKey); else { engine.choose(hit, e.shiftKey); engine.changed(); } } else capture(e, { ...at, kind: "window", a: c.raw });
    paint();
  };
  /** Take hold of the grips under the pointer. With Shift they are only marked, to be moved together. */
  const grab = (more: boolean): boolean => {
    const here: { id: number; i: number }[] = []; let spot: P | null = null, n = 300;
    for (const x of engine.chosen) { if (!n--) break; if (!engine.layerOf(x).locked) G.grips(x).forEach((p, i) => { if (spot ? G.same(spot, p) : G.dist(screen(p), c.px) < 7) { spot ??= p; here.push({ id: x.id, i }); } }); }
    if (!spot) { c.hot = []; return false; }
    const marked = here.some((h) => c.hot.some((q) => q.id === h.id && q.i === h.i));
    if (more) { c.hot = marked ? c.hot.filter((q) => !here.some((h) => q.id === h.id && q.i === h.i)) : [...c.hot, ...here]; return true; }
    if (!marked) c.hot = here; engine.hold1(c.hot, spot); return true;
  };
  const hitPort = (e: PointerEvent, at: { x: number; y: number; moved: boolean }) => {
    const l = engine.doc.sheets[engine.tab]?.ports ?? [], order = [engine.port, ...l.map((_, i) => l.length - 1 - i)].filter((i) => l[i]);
    for (const i of order) {
      const b = portBox(l[i]), q = screen([b[0], b[3]]), z = screen([b[2], b[1]]), [x, y] = c.px, corner = i === engine.port ? ([[q[0], z[1]], [z[0], z[1]], [q[0], q[1]], [z[0], q[1]]] as P[]).findIndex((p) => G.dist(p, c.px) < 8) : -1; if (corner < 0 && (x < q[0] - 6 || x > z[0] + 6 || y < q[1] - 6 || y > z[1] + 6)) continue;
      const edge = Math.min(Math.abs(x - q[0]), Math.abs(x - z[0]), Math.abs(y - q[1]), Math.abs(y - z[1])) < 6, was = engine.port; engine.port = i; engine.changed(); capture(e, { ...at, kind: "port", how: corner >= 0 ? corner : edge || was !== i ? "move" : "pan", from: l[i], a: c.raw }); return;
    }
    engine.port = -1; engine.changed();
  };
  /** The drag, or the second click, ends here. */
  const release = (shift: boolean) => {
    const d = c.drag; c.drag = null; if (!d) return;
    if (d.kind === "window" && d.moved) engine.window(d.a, c.raw, shift);
    if (d.kind === "fence" && d.moved) engine.fence([...d.line, c.raw], d.shift || shift);
    if (d.kind === "area" && d.moved) { c.area = false; const b = G.boxOf([d.a, c.raw]); setPrint({ what: "area", area: b }); }
    if (d.kind === "port") { const p = c.held; c.held = null; if (p) engine.change(() => setSheet(engine, { ports: engine.doc.sheets[engine.tab].ports.map((x, i) => (i === engine.port ? p : x)) })); }
    track(); paint();
  };
  const after = () => { if (engine.name !== "GRIP") { c.hot = []; c.grip = null; } track(); paint(); };
  // Press and drag, or click twice: both work, as in AutoCAD.
  const up = (e: PointerEvent) => { const d = c.drag; if (d?.kind === "pan") { c.drag = null; canvas.current!.style.cursor = ""; } else if (d?.kind === "window" && d.on && !d.moved) { c.drag = null; if (engine.ask) engine.click(c.raw, d.on, e.shiftKey); else { engine.choose(d.on, e.shiftKey); engine.changed(); } track(); } else if (d && (d.moved || d.kind === "port")) release(e.shiftKey); else if (c.grip?.moved && engine.name === "GRIP") { c.grip = null; engine.click(c.aim?.p ?? c.raw); after(); } else c.grip = null; paint(); };
  const wheel = (e: WheelEvent) => {
    e.preventDefault(); const b = canvas.current!.getBoundingClientRect(), x = e.clientX - b.left, y = e.clientY - b.top, now = performance.now(), n = Math.abs(e.deltaY);
    // A wheel starts with a whole notch or an uneven number, fingers with a few whole pixels. One gesture stays what it began as.
    if (now - c.wheel.at > 180) c.wheel.mouse = e.deltaX === 0 && (e.deltaMode === 1 || n >= 40 || !Number.isInteger(e.deltaY)); else if (e.deltaX) c.wheel.mouse = false; c.wheel.at = now;
    if (c.pinch) return;
    if (e.ctrlKey) zoom(Math.exp(-e.deltaY * 0.012), x, y); else if (c.wheel.mouse || e.metaKey) zoom(Math.exp(-Math.sign(e.deltaY) * Math.min(0.5, Math.max(0.1, n * (e.deltaMode === 1 ? 0.06 : 0.0018)))), x, y); else look({ ...c.view, x: c.view.x + e.deltaX / c.view.k, y: c.view.y - e.deltaY / c.view.k });
    c.raw = world(...c.px); track();
  };
  /** Safari's engine, which the Mac app runs in, tells of a pinch this way and not as a wheel. */
  const pinch = (e: Event) => { e.preventDefault(); const g = e as Event & { scale: number; clientX: number; clientY: number }, b = canvas.current!.getBoundingClientRect(); if (e.type === "gesturestart") c.pinch = 1; else if (e.type === "gestureend") c.pinch = 0; else if (g.scale > 0 && c.pinch) { zoom(g.scale / c.pinch, g.clientX - b.left, g.clientY - b.top); c.pinch = g.scale; c.raw = world(...c.px); track(); } };
  /** Double-click opens what is most often wanted for that kind of object. */
  const twice = () => {
    if (onSheet() || (engine.ask && engine.name !== "GRIP")) return; const e = engine.at(c.raw, reach()); if (!e) return; if (engine.ask) engine.cancel();
    const n = e.t === "text" || e.t === "leader" || e.t === "dim" || e.t === "sym" ? "TEXTEDIT" : e.t === "pline" ? "PEDIT" : e.t === "hatch" ? "HATCHEDIT" : e.t === "insert" ? (engine.doc.blocks[e.name]?.view ? "VIEWEDIT" : e.attrs ? "ATTEDIT" : "BEDIT") : ""; if (!n) return;
    engine.sel.clear(); engine.start(n); const a = engine.ask as Engine["ask"]; if (a?.k === "pick") engine.click(c.raw, e); else if (a?.k === "select") { engine.click(c.raw, e); engine.enter(); }
  };

  // ---- Wiring ----

  const live = useRef({ onSave, onOpen, onNew, onSolid, onViews }); live.current = { onSave, onOpen, onNew, onSolid, onViews };
  const send = (raw: string) => { const t = raw.trim(); if (t) { c.history = [...c.history.filter((h) => h !== t), t].slice(-50); } c.past = -1; setText(""); setPicked(0); engine.type(raw); after(); };
  const run = (name: string) => { if (name === "MAKEDRAWING" && !engine.ask) { setText(""); setMaking(true); return; } setText(""); c.area = false; engine.start(name); input.current?.focus({ preventScroll: true }); };
  useLayoutEffect(() => {
    const el = canvas.current!, resize = () => { const w = el.clientWidth, h = el.clientHeight, r = devicePixelRatio || 1; if (!w || !h) return; c.W = w; c.H = h; setWide(w); el.width = w * r; el.height = h * r; if (!c.fitted) { c.fitted = true; c.tab = engine.tab; fit(undefined, true); c.back = []; } draw(); };
    const seen = new ResizeObserver(resize); seen.observe(el); resize();
    engine.shell = {
      store,
      zoom: (how) => { if (how === "extents") fit(); else if (how === "previous") { const v = c.back.pop(); if (v) go(v); } else if (how === "in" || how === "out") zoom(how === "in" ? 1.6 : 1 / 1.6); else if (typeof how === "number") zoom(how); else if ("by" in how) look({ ...c.view, x: c.view.x - how.by[0], y: c.view.y - how.by[1] }); else fit(G.boxOf([how.a, how.b])); },
      action: (n) => { if (n === "PLOT") setPrint({ what: engine.tab >= 0 ? "sheet" : "all" }); if (n === "DIMSTYLE") setStyles(true); if (n === "DXFOUT") live.current.onSave(); if (n === "DXFIN") live.current.onOpen(); if (n === "NEW") live.current.onNew(); if (n === "FLATSHOT") live.current.onViews(); },
      // The 3D side works in millimetres.
      solid: (kind, ents, value, axis) => { const f = UNIT_MM[engine.doc.units.unit], m = G.spin([0, 0], 0, f); return f === 1 ? live.current.onSolid(kind, ents, value, axis) : live.current.onSolid(kind, ents.map((e) => ({ ...e, ...G.move(e, m) }) as Ent), kind === "extrude" ? value * f : value, axis && [G.mul(axis[0], f), G.mul(axis[1], f)]); },
    };
    const off = engine.listen(() => { sync(); redraw(); paint(); });
    const leave = () => { c.on = false; c.hover = undefined; if (tip.current) tip.current.hidden = true; paint(); };
    const menu = (e: MouseEvent) => { e.preventDefault(); if (c.drag) { c.drag = null; paint(); return; } if (e.shiftKey && engine.ask?.k === "point") { setSnaps([e.clientX, e.clientY]); return; } const typed = input.current?.value ?? ""; if (typed.trim() && engine.ask?.k !== "text") send(typed); else { engine.enter(); after(); } };
    for (const n of ["gesturestart", "gesturechange", "gestureend"]) el.addEventListener(n, pinch);
    el.addEventListener("pointermove", move); el.addEventListener("pointerdown", down); el.addEventListener("pointerup", up); el.addEventListener("wheel", wheel, { passive: false });
    el.addEventListener("pointerleave", leave); el.addEventListener("contextmenu", menu); el.addEventListener("dblclick", twice); input.current?.focus({ preventScroll: true });
    return () => { seen.disconnect(); off(); cancelAnimationFrame(c.frame); clearTimeout(c.later); c.frame = 0; engine.cancel(); engine.shell = {}; for (const n of ["gesturestart", "gesturechange", "gestureend"]) el.removeEventListener(n, pinch); el.removeEventListener("pointermove", move); el.removeEventListener("pointerdown", down); el.removeEventListener("pointerup", up); el.removeEventListener("wheel", wheel); el.removeEventListener("pointerleave", leave); el.removeEventListener("contextmenu", menu); el.removeEventListener("dblclick", twice); };
  }, [engine]); // eslint-disable-line
  useEffect(paint, [dark]); // eslint-disable-line
  // Keep the whole of a growing drawing in sight.
  useEffect(() => {
    if (!ghost) return paint();
    const b = E().span(E().shown);
    if (b && !c.glide) { const p = screen([b[0], b[3]]), q = screen([b[2], b[1]]); if (p[0] < c.inset.left || p[1] < 120 || q[0] > c.W - c.inset.right || q[1] > c.H - 130 || q[0] - p[0] < 160) fit(b); }
    paint();
  }, [ghost]); // eslint-disable-line
  useEffect(() => {
    const keys = (e: KeyboardEvent) => {
      const el = e.target as HTMLElement, mine = el === input.current, other = !mine && /TEXTAREA|INPUT|SELECT/.test(el.tagName); if (other || document.querySelector("dialog[open],[role=dialog]")) return;
      const k = e.key.toLowerCase(), f = STATUS.find((x) => x[2].toLowerCase() === k);
      if (f) { e.preventDefault(); engine.toggle(f[0]); track(); return; }
      if (e.key === "Shift") { engine.shifted = true; track(); paint(); return; }
      if (e.metaKey || e.ctrlKey) {
        const typed = mine && !!input.current!.value, cmd = ({ c: e.shiftKey ? "COPYBASE" : "COPYCLIP", x: "CUTCLIP", v: "PASTECLIP", a: "SELECTALL", p: "PLOT" } as Record<string, string>)[k];
        if (k === "z") { e.preventDefault(); setText(""); if (e.shiftKey) engine.redo(); else engine.undo(); after(); } else if (k === "s") { e.preventDefault(); live.current.onSave(); } else if (k === "o") { e.preventDefault(); live.current.onOpen(); } else if (k === "0") { e.preventDefault(); fit(); } else if (cmd && !typed && !getSelection()?.toString()) { e.preventDefault(); engine.start(cmd); }
        return;
      }
      if (e.key === "Escape") { e.preventDefault(); const typing = mine && !engine.ask && !c.drag && !!input.current!.value; setText(""); if (typing) { setSnaps(null); return; } setSnaps(null); c.hot = []; c.grip = null; c.held = null; if (c.drag) c.drag = null; else if (c.area) c.area = false; else engine.cancel(); canvas.current!.style.cursor = ""; track(); paint(); return; }
      if ((e.key === "Delete" || e.key === "Backspace") && !input.current?.value) {
        if (engine.ask) return; if (engine.sel.size) { e.preventDefault(); engine.start("ERASE"); } else if (onSheet() && engine.port >= 0) { e.preventDefault(); engine.change(() => { const i = engine.port; setSheet(engine, { ports: engine.doc.sheets[engine.tab].ports.filter((_, j) => j !== i) }); engine.port = -1; }); } return;
      }
      if (!mine && !el.closest("button,[role=menu],[role=listbox]") && (e.key.length === 1 || e.key === "Enter")) input.current?.focus({ preventScroll: true });
      if (!mine && e.key === "Enter" && !el.closest("button,[role=menu],[role=listbox]")) { e.preventDefault(); engine.enter(); after(); }
    }, freed = (e: KeyboardEvent) => { if (e.key === "Shift") { engine.shifted = false; track(); paint(); } };
    addEventListener("keydown", keys); addEventListener("keyup", freed); return () => { removeEventListener("keydown", keys); removeEventListener("keyup", freed); };
  }, [engine]); // eslint-disable-line
  const ask = engine.ask, lines = ask?.k === "text" && !!ask.lines;
  useEffect(() => { if (ask?.k === "text") { if (ask.def !== undefined) setText(String(ask.def)); requestAnimationFrame(() => { input.current?.focus({ preventScroll: true }); if (ask.def !== undefined) input.current?.select(); }); } }, [ask]);
  useEffect(track, [text]); // eslint-disable-line
  useEffect(() => { if (logBox.current) logBox.current.scrollTop = 1e6; }, [engine.version, tall]);

  const found = useMemo(() => (ask ? [] : suggest(text)), [text, ask]);
  const doc = engine.doc, options = ask?.k === "key" || ask?.opts?.length ? ask.opts! : [], field = { id: "command", ref: input, value: text, autoComplete: "off", autoCorrect: "off", autoCapitalize: "off", spellCheck: false };

  // Where all the groups do not fit, the last ones fold into menus, so no tool is out of sight.
  const room = wide - inset.left - inset.right - 16, tight = !wide || room > 780 ? 0 : room > 600 ? 1 : 2, packed = [[], ["Block", "Tools", "Sheet", "3D"], ["Layers", "Block", "Tools", "Sheet", "3D"]][tight];
  const chevron = <svg width="8" height="8" viewBox="0 0 8 8" aria-hidden="true"><path d="M1 2.500 4 5.500 7 2.500" fill="none" stroke="currentColor" strokeWidth="1.4" /></svg>;

  return (
    <>
      <canvas ref={canvas} className="draft-canvas" aria-label="Drawing" />
      <div className="draft-tip" ref={tip} hidden />
      {ghost && <div className="agent-hand" ref={hand} hidden><svg width="18" height="20" viewBox="0 0 18 20"><path d="M2 2l5.2 14.5 2.5-5.7 5.8-2.3z" fill="currentColor" stroke="#fff" strokeWidth="1.5" strokeLinejoin="round" /></svg><p><b>{ghost.name}</b><span>{ghost.line}</span></p></div>}
      <RibbonBar label="Drawing commands" counts={[...RIBBON.filter((x) => !packed.includes(x.title)).map((r) => r.buttons.length), ...(packed.length ? [10] : [])]}>
        {RIBBON.filter((x) => !packed.includes(x.title)).map(({ title, buttons, more }) => <div key={title} role="group" aria-label={title}><div>{buttons.map((n) => <Tooltip key={n} content={COMMANDS[n][0]} shortcut={COMMANDS[n][2] ?? n}><IconButton icon={ART[n]} label={COMMANDS[n][0]} size="sm" pressed={engine.name === n} onClick={() => run(n)} /></Tooltip>)}</div>
          {more.length ? <DropdownMenu aria-label={`More in ${title}`} width={360} trigger={({ toggle, triggerProps }) => <button className="draft-more" aria-label={`More in ${title}`} {...triggerProps} onClick={toggle}>{title}{chevron}</button>}
            items={more.flatMap(([, names], i) => names.map((n, j) => ({ label: COMMANDS[n][0], shortcut: shortest(n), divider: i > 0 && j === 0, onSelect: () => run(n) })))} /> : <span>{title}</span>}</div>)}
        {packed.length > 0 && <div role="group" aria-label="More commands"><div className="draft-packed" data-rows={tight + 1}>{RIBBON.filter((x) => packed.includes(x.title)).map(({ title, buttons, more }) => <DropdownMenu key={title} aria-label={title} width={360} trigger={({ toggle, triggerProps }) => <button className="draft-more" {...triggerProps} onClick={toggle}>{title}{chevron}</button>}
          items={[["", buttons] as [string, string[]], ...more].flatMap(([, names], i) => names.map((n, j) => ({ label: COMMANDS[n][0], icon: ART[n], shortcut: shortest(n), divider: i > 0 && j === 0, onSelect: () => run(n) })))} />)}</div></div>}
      </RibbonBar>

      {!doc.ents.length && !doc.sheets.length && !doc.edit && !ask && !ghost && <div className="draft-empty" style={{ "--from": `${inset.left}px`, "--to": `${inset.right}px` } as CSSProperties} role="group" aria-label="Start a drawing"><h3>Draw this model for the workshop</h3><p>Views, sizes, sections and a title block, joined to the 3D model.</p><div><Button icon={ART.MAKEDRAWING} onClick={() => { engine.start("MAKEDRAWING"); engine.type("Make"); after(); }}>Make a drawing</Button><Button variant="secondary" onClick={() => setMaking(true)}>Choose how</Button></div><p>Or draw by hand with the tools above.</p></div>}

      {side && <aside className="panel side draft-panel" aria-label="Layers and properties"><div className="panel-body"><Side engine={engine} run={run} onStyles={() => setStyles(true)} onTitle={() => setTitling(true)} /></div></aside>}

      <div className="console" ref={consoleBox}>
        {found.length > 0 && <ul className="suggest" role="listbox" aria-label="Commands">{found.map((f, i) => <li key={f.name} role="option" aria-selected={i === picked} onPointerDown={(e) => { e.preventDefault(); run(f.name); }}><b>{f.name}</b><span>{f.about}</span>{f.short && <kbd>{f.short}</kbd>}</li>)}</ul>}
        {doc.edit ? <div className="draft-tabs" role="status"><span>Editing the symbol {doc.edit.name}</span>{["Save", "Discard"].map((k) => <button key={k} onClick={() => { run("BCLOSE"); engine.type(k); }}>{k}</button>)}</div>
          : doc.sheets.length > 0 && <div className="draft-tabs" role="tablist" aria-label="Drawing and sheets">{["Drawing", ...doc.sheets.map((x) => x.name)].map((n, i) => <button key={i} role="tab" aria-selected={engine.tab === i - 1} onClick={() => turn(i - 1)}>{n}</button>)}<Tooltip content="Add a sheet"><button aria-label="Add a sheet" onClick={() => { run("LAYOUT"); engine.type("New"); }}>+</button></Tooltip></div>}
        <div className="console-box">
          <div className="console-log" ref={logBox} data-tall={tall || undefined} role="log" onClick={() => setTall(!tall)}>{engine.log.slice(tall ? -120 : -2).map((l, i) => <p key={i} data-kind={l.kind}>{l.text}</p>)}</div>
          <form data-many={options.length > 6 || undefined} data-lines={lines || undefined} onSubmit={(e) => { e.preventDefault(); if (found.length && picked > 0) run(found[picked].name); else if (found.length && !resolve(text) && !text.trim().includes(" ")) run(found[0].name); else send(text); }}>
            <label htmlFor="command">{ask ? <><small>{engine.name}</small> {ask.msg}</> : engine.sel.size ? `${engine.sel.size} selected` : "Command"}{ask?.k !== "text" && ask?.def !== undefined && ` <${typeof ask.def === "number" ? G.fmt(ask.def, 4) : ask.def}>`}</label>
            {options.length > 0 && <span className="opts">{options.map((o) => <button key={o} type="button" aria-pressed={engine.name === "DSETTINGS" && o in engine.snaps ? engine.snaps[o] : undefined} onClick={() => { engine.type(o); after(); input.current?.focus(); }}><Choice of={o} plain={engine.name === "DSETTINGS"} /></button>)}</span>}
            {ask?.k === "select" && <span className="opts"><button type="button" onClick={() => engine.enter()} disabled={!engine.sel.size}>Done ({engine.sel.size})</button></span>}
            {lines ? <><textarea {...field} rows={Math.min(6, Math.max(2, text.split("\n").length))} placeholder="Enter starts a new line" onChange={(e) => setText(e.target.value)} onKeyDown={(e) => { if (e.key === "Enter" && (e.metaKey || e.ctrlKey)) { e.preventDefault(); e.currentTarget.form!.requestSubmit(); } }} /><span className="opts"><button>Done</button></span></>
              : <input {...field} placeholder={ask ? "" : "Type a command"} onChange={(e) => { setText(e.target.value); setPicked(0); }}
                onKeyDown={(e) => {
                  if (e.key === " " && ask?.k !== "text") { e.preventDefault(); e.currentTarget.form!.requestSubmit(); }
                  else if (e.key === "Tab" && found.length) { e.preventDefault(); setText(found[picked].name); }
                  else if (e.key === "ArrowUp" || e.key === "ArrowDown") { e.preventDefault(); const d = e.key === "ArrowUp" ? -1 : 1; if (found.length) return setPicked((picked + d + found.length) % found.length); const n = c.past < 0 ? c.history.length : c.past; c.past = Math.max(0, Math.min(c.history.length, n + d)); setText(c.history[c.past] ?? ""); }
                }} />}
          </form>
          <div className="status"><span ref={coords} className="coords">0.00, 0.00</span><i />{STATUS.map(([k, l, key, about]) => <Tooltip key={k} content={k === "polar" ? `Hold to every ${engine.polarStep}°` : about} shortcut={key}><button aria-pressed={engine.modes[k]} onClick={() => engine.toggle(k)}>{l}</button></Tooltip>)}<i /><Tooltip content="Zoom to everything" shortcut="⌘0"><IconButton icon={svg("M4 9V4h5M15 4h5v5M20 15v5h-5M9 20H4v-5")} label="Zoom to everything" size="sm" onClick={() => fit()} /></Tooltip></div>
        </div>
      </div>

      {snaps && <div className="draft-snaps" role="menu" aria-label="Snap to" style={{ left: Math.min(snaps[0], innerWidth - 180), top: Math.min(snaps[1], innerHeight - 400) }}>{SNAPS.map(([n, w]) => <button key={n} role="menuitem" onClick={() => { setSnaps(null); engine.type(w); track(); input.current?.focus(); }}>{n}<kbd>{w}</kbd></button>)}</div>}
      <PrintDialog engine={engine} print={print} setPrint={setPrint} onPdf={onPdf} say={say} onArea={() => { setPrint(null); if (engine.tab >= 0) turn(-1); c.area = true; }} />
      {making && <MakeDialog engine={engine} open onClose={() => setMaking(false)} onGo={() => { c.area = false; }} />}
      {titling && <TitleDialog engine={engine} open onClose={() => setTitling(false)} say={say} />}
      <StyleDialog engine={engine} open={styles} onClose={() => setStyles(false)} say={say} />
    </>
  );
}
