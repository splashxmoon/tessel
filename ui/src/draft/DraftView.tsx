import { useEffect, useLayoutEffect, useMemo, useReducer, useRef, useState, type ReactNode } from "react";
import { Button } from "@/components/ui/button";
import { Dialog } from "@/components/ui/dialog";
import { DropdownMenu } from "@/components/ui/dropdown-menu";
import { IconButton } from "@/components/ui/icon-button";
import { SegmentedControl } from "@/components/ui/segmented-control";
import { Select } from "@/components/ui/select";
import { Switch } from "@/components/ui/switch";
import { Tooltip } from "@/components/ui/tooltip";
import { Icons } from "@/components/icons";
import { COMMANDS, LTYPES, NAMES_OF, suggest, type Engine, type Layer, type Modes } from "./commands.ts";
import { PAPERS, writePdf } from "./files.ts";
import * as G from "./geom.ts";
import type { Ent, P, Shape } from "./geom.ts";

const svg = (d: string, fill = "") => <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true"><path d={d} />{fill && <path d={fill} fill="currentColor" stroke="none" />}</svg>;
const dot = (x: number, y: number, r = 1.9) => `M${x - r} ${y}a${r} ${r} 0 1 0 ${2 * r} 0a${r} ${r} 0 1 0 ${-2 * r} 0`;
const ART: Record<string, ReactNode> = {
  LINE: svg("M5 19 19 5", dot(5, 19) + dot(19, 5)), PLINE: svg("M4 18h6V9h4a4 4 0 0 1 4 4v6", dot(4, 18) + dot(18, 19)), CIRCLE: svg("M4 12a8 8 0 1 0 16 0a8 8 0 1 0-16 0", dot(12, 12, 1.5)), ARC: svg("M4 18A14 14 0 0 1 18 5", dot(4, 18) + dot(18, 5)),
  RECTANG: svg("M4 6h16v12H4z"), POLYGON: svg("m12 4 7.600 5.500-2.900 9H7.300l-2.900-9z"), ELLIPSE: svg("M3 12a9 5.500 0 1 0 18 0a9 5.500 0 1 0-18 0"), SPLINE: svg("M4 17c4-14 8 6 16-10", dot(4, 17) + dot(20, 7)),
  XLINE: svg("M3 21 21 3M8 12h8", ""), HATCH: svg("M5 5h14v14H5zM5 12l7-7M5 19 19 5M12 19l7-7"), POINT: svg("M12 6v12M6 12h12"), BOUNDARY: svg("M5 8l5-3 9 4-2 9-10 1z", dot(12, 12, 1.5)),
  MOVE: svg("M12 3v18M3 12h18M9.500 5.500 12 3l2.500 2.500M9.500 18.500 12 21l2.500-2.500M5.500 9.500 3 12l2.500 2.500M18.500 9.500 21 12l-2.500 2.500"), COPY: svg("M9 9h11v11H9zM15 9V4H4v11h5"), ROTATE: svg("M19 12a7 7 0 1 1-2.500-5.400M17 3v4h-4", dot(12, 12, 1.5)), SCALE: svg("M4 20V9h11v11zM11 4h9v9M20 4l-5 5"),
  MIRROR: svg("M12 3v18M9 7 3 18h6zM15 7l6 11h-6z"), OFFSET: svg("M4 20V9a5 5 0 0 1 5-5h11M10 20v-7a3 3 0 0 1 3-3h7"), TRIM: svg("M7 3v18M7 12h4M15 12h1.500M19.500 12H21M12.500 9l3 6"), EXTEND: svg("M20 3v18M4 12h15M15 8l4 4-4 4"), FILLET: svg("M4 20v-6A10 10 0 0 1 14 4h6"), CHAMFER: svg("M4 20v-8l8-8h8"),
  STRETCH: svg("M4 7h8v10H4zM12 12h8M17 9l3 3-3 3"), ARRAYRECT: svg("M4 4h4v4H4zM10 4h4v4h-4zM16 4h4v4h-4zM4 11h4v4H4zM10 11h4v4h-4zM16 11h4v4h-4z"), ARRAYPOLAR: svg("M10 3h4v4h-4zM17 10h4v4h-4zM10 17h4v4h-4zM3 10h4v4H3z", dot(12, 12, 1.4)), BREAK: svg("M3 12h6M15 12h6M9 8v8M15 8v8"), JOIN: svg("M3 17 11 9M13 9l8 8", dot(12, 8, 2.200)), EXPLODE: svg("M9 9 4 4M15 9l5-5M9 15l-5 5M15 15l5 5M10 10h4v4h-4z"), ERASE: svg("m9 19-5-5L14 4l6 6-9 9zM9 9l6 6M11 19h9"), MATCHPROP: svg("M5 5h9v5H5zM14 7h5v5h-8v3M9.500 15h3v5h-3z"),
  TEXT: svg("M5 7V5h14v2M12 5v14M9 19h6"), LEADER: svg("M5 19 13 8h7", "M4 20l1-5 3.500 2.500z"), DIMLINEAR: svg("M4 6v12M20 6v12M4 12h16M7 9.500 4 12l3 2.500M17 9.500l3 2.500-3 2.500"), DIMALIGNED: svg("m3 13 5 5M13 3l5 5M6 16 16 6M6 12.500V16h3.500M12.500 6H16v3.500"), DIMRADIUS: svg("M4 12a8 8 0 1 0 16 0a8 8 0 1 0-16 0M12 12l5.500-5.500", dot(12, 12, 1.5)), DIMDIAMETER: svg("M4 12a8 8 0 1 0 16 0a8 8 0 1 0-16 0M6.500 17.500l11-11"), DIMANGULAR: svg("M4 19h16M4 19 15 5M13 19a9 9 0 0 0-3.500-7"), DIMCONTINUE: svg("M3 7v10M12 7v10M21 7v10M3 12h18"),
  BLOCK: svg("M5 5h6v6H5zM13 13h6v6h-6zM15 5v6M12 8h6"), INSERT: svg("M4 13v7h16v-7M12 3v11M8 10l4 4 4-4"), EXTRUDE: svg("M4 15l8 4 8-4-8-4zM4 15V9M12 19v-6M20 15V9M12 8V2M9.500 4.500 12 2l2.500 2.500"), REVOLVE: svg("M12 3v18M5 9c0-2 3-3.500 7-3.500S19 7 19 9s-3 3.500-5 3.700M16 10l-2.500 2.700L16 15.500"), FLATSHOT: svg("M4 4h7v7H4zM4 14h7v6H4zM14 14h6v6h-6z"), DIST: svg("m3 16 13-13 5 5L8 21zM7 12l2 2M10 9l3 3M13 6l2 2"), AREA: svg("M4 19 7 6l11-2 2 12z", dot(12, 12, 1.5)),
};
const RIBBON: [string, string[]][] = [
  ["Draw", ["LINE", "PLINE", "CIRCLE", "ARC", "RECTANG", "POLYGON", "ELLIPSE", "SPLINE", "XLINE", "HATCH"]],
  ["Modify", ["MOVE", "COPY", "ROTATE", "SCALE", "MIRROR", "STRETCH", "TRIM", "EXTEND", "OFFSET", "FILLET", "CHAMFER", "ARRAYRECT", "ARRAYPOLAR", "JOIN", "BREAK", "EXPLODE"]],
  ["Annotate", ["TEXT", "LEADER", "DIMLINEAR", "DIMALIGNED", "DIMRADIUS", "DIMANGULAR"]],
  ["Block", ["BLOCK", "INSERT"]],
  ["3D", ["EXTRUDE", "REVOLVE", "FLATSHOT", "DIST"]],
];
const STATUS: [keyof Modes, string, string, string][] = [["grid", "Grid", "F7", "Show the grid"], ["snap", "Snap", "F9", "Jump to grid points"], ["ortho", "Ortho", "F8", "Right angles only"], ["polar", "Polar", "F10", "Hold to every 15°"], ["osnap", "Osnap", "F3", "Catch ends, middles, centres and crossings"], ["track", "Track", "F11", "Line up with points you passed over"], ["dyn", "Input", "F12", "Show sizes at the pointer"]];
const COLORS = ["#ffffff", "#e8635a", "#f0a26b", "#f2c94c", "#7bc96f", "#59c3b0", "#5b9cf5", "#a48af0", "#e67fc1", "#8b93a7"];
const WEIGHTS = ["0.13", "0.18", "0.25", "0.35", "0.5", "0.7", "1"];
/** Friendly names for the hatch patterns. */
const HATCHES: Record<string, string> = { SOLID: "Solid", ANSI31: "Diagonal", ANSI32: "Steel", ANSI37: "Crosshatch", LINE: "Lines", NET: "Squares", HONEY: "Honeycomb", DASH: "Dashes", DOTS: "Dots" };

type View = { x: number; y: number; k: number };
type Drag = { kind: "pan"; x: number; y: number } | { kind: "window"; a: P; x: number; y: number; moved: boolean } | { kind: "grip"; e: Ent; i: number; at: P; moved: boolean; x: number; y: number };
export type DraftProps = {
  engine: Engine; dark: boolean;
  /** A drawing an agent is in the middle of, shown in place of the real one. */
  ghost: { engine: Engine; name: string; line: string } | null; inset: { left: number; right: number };
  onSave: () => void; onOpen: () => void; onNew: () => void;
  onPdf: (pdf: string) => void; onSolid: (kind: "extrude" | "revolve", ents: Ent[], value: number, axis?: [P, P]) => string; onViews: () => void; say: (t: string, bad?: boolean) => void;
};

export function DraftView({ engine, ghost, dark, inset, onSave, onOpen, onNew, onPdf, onSolid, onViews, say }: DraftProps) {
  const [, redraw] = useReducer((n: number) => n + 1, 0);
  const canvas = useRef<HTMLCanvasElement>(null), tip = useRef<HTMLDivElement>(null), coords = useRef<HTMLSpanElement>(null), input = useRef<HTMLInputElement>(null), logBox = useRef<HTMLDivElement>(null);
  const [text, setText] = useState(""), [picked, setPicked] = useState(0), [plot, setPlot] = useState(false), [tall, setTall] = useState(false);
  const [paper, setPaper] = useState({ paper: "A4", portrait: false, scale: "0", mono: true });
  const s = useRef({ view: { x: 0, y: 0, k: 4 } as View, back: [] as View[], raw: [0, 0] as P, px: [0, 0] as P, on: false, drag: null as Drag | null, grip: null as Drag | null, hover: undefined as Ent | undefined, aim: null as ReturnType<Engine["aim"]> | null, frame: 0, fitted: false, history: [] as string[], past: -1, dark, inset, ghost, W: 0, H: 0, ink: new WeakMap<Ent, { k: number; blocks: G.Blocks; parts: { e: Ent; line: Path2D | null; fill: Path2D | null; text?: G.Drawn["text"] }[] }>() });
  const c = s.current; c.dark = dark; c.inset = inset; c.ghost = ghost;
  /** The drawing on show. */
  const E = () => c.ghost?.engine ?? engine;
  const hand = useRef<HTMLDivElement>(null);

  const world = (x: number, y: number): P => [(x - c.W / 2) / c.view.k + c.view.x, -(y - c.H / 2) / c.view.k + c.view.y];
  const screen = (p: P): P => [(p[0] - c.view.x) * c.view.k + c.W / 2, -(p[1] - c.view.y) * c.view.k + c.H / 2];
  /** A grid step that stays readable: 1, 2 or 5 of something. */
  const step = () => { const w = 14 / c.view.k, t = 10 ** Math.floor(Math.log10(w)); return [1, 2, 5, 10].map((n) => n * t).find((n) => n >= w)!; };
  const look = (v: View) => { c.view = { ...v, k: Math.min(5e4, Math.max(1e-4, v.k)) }; paint(); };
  const fit = (box?: G.Box) => {
    const l = E().shown.filter((e) => e.t !== "xline"), b = box ?? (l.length ? G.boxOf(l.flatMap((e) => { const x = E().box(e); return [[x[0], x[1]], [x[2], x[3]]] as P[]; })) : [-60, -40, 60, 40]);
    const top = 164, bottom = 150, w = Math.max(100, c.W - c.inset.left - c.inset.right - 60), h = Math.max(100, c.H - top - bottom), k = Math.min(w / Math.max(1e-3, b[2] - b[0]), h / Math.max(1e-3, b[3] - b[1])) * 0.94;
    c.back = [...c.back.slice(-20), c.view];
    look({ k, x: (b[0] + b[2]) / 2 - (c.inset.left - c.inset.right) / 2 / k, y: (b[1] + b[3]) / 2 + (top - bottom) / 2 / k });
  };
  const zoom = (f: number, x = (c.W + c.inset.left - c.inset.right) / 2, y = c.H / 2) => { const p = world(x, y), k = Math.min(5e4, Math.max(1e-4, c.view.k * f)); look({ k, x: p[0] - (x - c.W / 2) / k, y: p[1] + (y - c.H / 2) / k }); };

  // ---- Painting ----

  const paint = () => { if (!c.frame) c.frame = requestAnimationFrame(() => { c.frame = 0; draw(); }); };
  const ink = (e: Ent) => {
    const k = 2 ** Math.round(Math.log2(c.view.k)), old = c.ink.get(e); if (old && old.k === k && old.blocks === E().doc.blocks) return old.parts;
    const trace = (list: P[][], close: boolean) => { if (!list.length) return null; const p = new Path2D(); for (const l of list) { l.forEach((q, i) => (i ? p.lineTo(q[0], q[1]) : p.moveTo(q[0], q[1]))); if (close) p.closePath(); } return p; };
    const parts = G.draw(e, E().doc.blocks, 0.2 / k).map((d) => ({ e: d.ent, line: trace(d.lines, false), fill: trace(d.fills, true), text: d.text }));
    c.ink.set(e, { k, blocks: E().doc.blocks, parts }); return parts;
  };
  const tone = (e: Ent) => { const h = e.color ?? E().layerOf(e).color, v = [1, 3, 5].map((i) => parseInt(h.slice(i, i + 2), 16)); return Math.min(...v) > 215 ? (c.dark ? "#eceef2" : "#1d1f26") : Math.max(...v) < 45 ? (c.dark ? "#eceef2" : h) : c.dark ? h : `color-mix(in srgb, ${h} 78%, #101218)`; };
  const draw = () => {
    const el = canvas.current; if (!el) return;
    const g = el.getContext("2d")!, r = devicePixelRatio || 1, { view, W, H } = c, accent = c.dark ? "#ff855f" : "#e4572e", blue = c.dark ? "#7ab0ff" : "#2468d8", D = E().doc;
    g.setTransform(r, 0, 0, r, 0, 0); g.clearRect(0, 0, W, H);
    const [x0, y1] = world(0, 0), [x1, y0] = world(W, H), box: G.Box = [x0, y0, x1, y1];
    if (engine.modes.grid) {
      const q = step();
      for (const [m, a] of [[1, c.dark ? 0.045 : 0.05], [5, c.dark ? 0.075 : 0.09]] as const) { g.strokeStyle = c.dark ? `rgba(255,255,255,${a})` : `rgba(20,25,45,${a})`; g.lineWidth = 1; g.beginPath(); const w = q * m; for (let x = Math.ceil(x0 / w) * w; x < x1; x += w) { const p = Math.round(screen([x, 0])[0]) + 0.5; g.moveTo(p, 0); g.lineTo(p, H); } for (let y = Math.ceil(y0 / w) * w; y < y1; y += w) { const p = Math.round(screen([0, y])[1]) + 0.5; g.moveTo(0, p); g.lineTo(W, p); } g.stroke(); }
      const o = screen([0, 0]); g.lineWidth = 1; g.strokeStyle = "rgba(226,92,82,.55)"; g.beginPath(); g.moveTo(0, o[1]); g.lineTo(W, o[1]); g.stroke(); g.strokeStyle = "rgba(76,175,110,.55)"; g.beginPath(); g.moveTo(o[0], 0); g.lineTo(o[0], H); g.stroke();
    }
    const put = (e: Ent, o: { color?: string; wide?: number; alpha?: number } = {}) => {
      if (e.t === "xline") { const u = G.unit(G.sub(e.b, e.a)), t = G.dot(G.sub([view.x, view.y], e.a), u), m = G.add(e.a, G.mul(u, t)), z = (W + H) / view.k, a = screen(G.sub(m, G.mul(u, z))), b = screen(G.add(m, G.mul(u, z))); g.globalAlpha = (o.alpha ?? 1) * 0.6; g.strokeStyle = o.color ?? tone(e); g.lineWidth = o.wide ?? 1; g.setLineDash([]); g.beginPath(); g.moveTo(...a); g.lineTo(...b); g.stroke(); g.globalAlpha = 1; return; }
      g.globalAlpha = o.alpha ?? 1;
      for (const p of ink(e)) {
        const col = o.color ?? tone(p.e), l = E().layerOf(p.e), dash = LTYPES[p.e.ltype ?? l.ltype] ?? [], fine = dash.length && Math.max(...dash) * D.ltscale * view.k > 2.5;
        g.save(); g.transform(view.k, 0, 0, -view.k, W / 2 - view.x * view.k, H / 2 + view.y * view.k);
        if (p.fill) { g.fillStyle = col; if (p.e.t === "hatch") g.globalAlpha *= 0.35; g.fill(p.fill, "evenodd"); g.globalAlpha = o.alpha ?? 1; }
        if (p.line) { g.strokeStyle = col; g.lineJoin = g.lineCap = "round"; if (fine && !(e.t === "hatch")) g.lineCap = "butt"; g.lineWidth = ((p.e.t === "hatch" ? 0.8 : Math.max(1, (p.e.lw ?? l.lw) * 5)) + (o.wide ?? 0)) / view.k; g.setLineDash(fine ? dash.map((n) => n * D.ltscale) : []); g.stroke(p.line); }
        g.restore();
        if (p.text && p.text.h * view.k > 1.5) { const t = p.text, q = screen(t.at); g.save(); g.translate(q[0], q[1]); g.rotate(-t.rot); const z = (t.h * view.k) / 0.72; g.font = `${z}px "Inter", -apple-system, sans-serif`; g.fillStyle = col; const dim = p.e.t === "dim"; g.textAlign = dim ? "center" : "left"; t.text.split("\n").forEach((row, i) => g.fillText(row, 0, (dim ? 0.36 * z : 0) + i * t.h * 1.5 * view.k)); g.restore(); }
      }
      g.globalAlpha = 1;
    };
    const moving = c.grip?.kind === "grip" ? c.grip.e.id : -1;
    if (c.ghost) {
      const list = E().shown, known = new Set(engine.doc.ents), fresh = list.filter((e) => !known.has(e)), newest = fresh.at(-1);
      for (const e of list) if (e !== newest) put(e);
      if (newest) put(newest, { color: accent, wide: 1.4 });
      const spot = newest && screen(newest.t === "text" ? newest.at : (G.grips(newest).at(-1) ?? [view.x, view.y])), h = hand.current;
      if (h) { h.hidden = !spot; if (spot) h.style.transform = `translate(${spot[0].toFixed(1)}px, ${spot[1].toFixed(1)}px)`; }
      return;
    }
    for (const e of engine.shown) if (e.id !== moving && (e.t === "xline" || G.boxHit(engine.box(e), box))) { const on = engine.sel.has(e.id); if (on) put(e, { color: blue, wide: 1.2 }); else put(e); }
    if (c.hover && !engine.sel.has(c.hover.id) && engine.get(c.hover.id)) put(c.hover, { color: blue, wide: 1.6, alpha: 0.75 });
    const now = c.aim?.p ?? c.raw, ghost = (l: Shape[]) => l.forEach((x) => { try { put({ id: -1, layer: D.layer, color: null, ltype: null, lw: null, ...x } as Ent, { color: accent }); } catch { /* not a shape yet */ } });
    if (c.grip?.kind === "grip") ghost([G.dragGrip(c.grip.e as Shape, c.grip.i, now)]);
    if (engine.ask && c.on) { const a = engine.ask; if (a.show) try { ghost(a.show(now)); } catch { /* not possible here */ } if (a.base && (a.k === "point" || a.k === "num")) { const p = screen(a.base), q = screen(now); g.strokeStyle = accent; g.globalAlpha = 0.45; g.setLineDash([4, 4]); g.lineWidth = 1; g.beginPath(); g.moveTo(...p); g.lineTo(...q); g.stroke(); g.setLineDash([]); g.globalAlpha = 1; } }
    if (!engine.ask || engine.ask.k === "select") for (const e of engine.chosen.slice(0, 200)) for (const p of G.grips(e)) { const q = screen(p), hot = c.grip?.kind === "grip" && G.same(c.grip.at, p); g.fillStyle = hot ? accent : blue; g.fillRect(q[0] - 4, q[1] - 4, 8, 8); g.strokeStyle = c.dark ? "#16171b" : "#fff"; g.lineWidth = 1; g.strokeRect(q[0] - 4, q[1] - 4, 8, 8); }
    if (c.drag?.kind === "window") { const a = screen(c.drag.a), b = c.px, cross = b[0] < a[0]; g.fillStyle = cross ? "rgba(76,175,110,.13)" : "rgba(80,140,245,.13)"; g.strokeStyle = cross ? "#4caf6e" : "#508cf5"; g.lineWidth = 1; g.setLineDash(cross ? [5, 4] : []); g.fillRect(a[0], a[1], b[0] - a[0], b[1] - a[1]); g.strokeRect(a[0] + 0.5, a[1] + 0.5, b[0] - a[0], b[1] - a[1]); g.setLineDash([]); }
    if (!c.on || c.drag?.kind === "pan") return;
    for (const [a, b] of c.aim?.guide ?? []) { const p = screen(a), q = screen(b), u = G.unit(G.sub(q, p)); g.strokeStyle = "#4caf6e"; g.setLineDash([2, 4]); g.lineWidth = 1; g.beginPath(); g.moveTo(...p); g.lineTo(q[0] + u[0] * 2000, q[1] + u[1] * 2000); g.stroke(); g.setLineDash([]); }
    const q = screen(now), pick = engine.ask?.k === "pick" || engine.ask?.k === "select" || !engine.ask, long = 26, hole = pick ? 5 : 0;
    g.strokeStyle = c.dark ? "rgba(255,255,255,.8)" : "rgba(20,22,35,.75)"; g.lineWidth = 1; g.beginPath(); const X = Math.round(q[0]) + 0.5, Y = Math.round(q[1]) + 0.5; g.moveTo(X - long, Y); g.lineTo(X - hole, Y); g.moveTo(X + hole, Y); g.lineTo(X + long, Y); g.moveTo(X, Y - long); g.lineTo(X, Y - hole); g.moveTo(X, Y + hole); g.lineTo(X, Y + long); g.stroke(); if (pick) g.strokeRect(X - 5, Y - 5, 10, 10);
    const m = c.aim?.mark;
    if (m) { g.strokeStyle = "#35b56a"; g.lineWidth = 2; g.beginPath(); const z = 6.5; if (m === "Endpoint" || m === "Insert") g.rect(X - z, Y - z, 2 * z, 2 * z); else if (m === "Midpoint") { g.moveTo(X, Y - z); g.lineTo(X + z, Y + z); g.lineTo(X - z, Y + z); g.closePath(); } else if (m === "Center" || m === "Node" || m === "Tangent") g.arc(X, Y, z, 0, 7); else if (m === "Quadrant") { g.moveTo(X, Y - z); g.lineTo(X + z, Y); g.lineTo(X, Y + z); g.lineTo(X - z, Y); g.closePath(); } else if (m === "Perpendicular") { g.moveTo(X - z, Y - z); g.lineTo(X - z, Y + z); g.lineTo(X + z, Y + z); } else { g.moveTo(X - z, Y - z); g.lineTo(X + z, Y + z); g.moveTo(X + z, Y - z); g.lineTo(X - z, Y + z); } g.stroke(); }
  };

  // ---- The pointer ----

  const track = () => {
    const a = engine.ask, grip = c.grip?.kind === "grip" ? c.grip.at : undefined, reach = 11 / c.view.k;
    c.aim = a || grip ? engine.aim(c.raw, reach, step(), grip) : null;
    c.hover = !grip && !c.drag && (!a || a.k === "pick" || a.k === "select") ? engine.at(c.raw, 7 / c.view.k) : undefined;
    const p = c.aim?.p ?? c.raw, base = grip ?? a?.base;
    if (coords.current) coords.current.textContent = `${p[0].toFixed(2)}, ${p[1].toFixed(2)}`;
    const t = tip.current; if (!t) return;
    const lines = [c.aim?.mark, engine.modes.dyn && base && (a?.k !== "select") ? `${G.fmt(G.dist(base, p))} mm  ${G.fmt((G.norm(G.angle(base, p)) * 180) / Math.PI, 1)}°` : engine.modes.dyn && a?.k === "point" && !c.aim?.mark ? a.msg : ""].filter(Boolean);
    t.hidden = !c.on || !lines.length || c.drag?.kind === "pan"; t.textContent = lines.join("  ·  ");
    const q = screen(p); t.style.transform = `translate(${Math.round(q[0] + 18)}px, ${Math.round(q[1] + 18)}px)`;
  };
  const move = (e: PointerEvent) => {
    const b = canvas.current!.getBoundingClientRect(); c.px = [e.clientX - b.left, e.clientY - b.top]; c.on = true;
    if (c.drag?.kind === "pan") { const d = c.drag; c.view = { ...c.view, x: c.view.x - (c.px[0] - d.x) / c.view.k, y: c.view.y + (c.px[1] - d.y) / c.view.k }; d.x = c.px[0]; d.y = c.px[1]; }
    const d = c.drag ?? c.grip; if (d && d.kind !== "pan" && Math.hypot(c.px[0] - d.x, c.px[1] - d.y) > 4) d.moved = true;
    c.raw = world(...c.px); track(); paint();
  };
  const down = (e: PointerEvent) => {
    move(e); if (e.button === 1 || (e.button === 0 && e.altKey)) { e.preventDefault(); c.drag = { kind: "pan", x: c.px[0], y: c.px[1] }; canvas.current!.setPointerCapture(e.pointerId); return; }
    if (e.button !== 0) return;
    const a = engine.ask;
    if (c.grip?.kind === "grip") { dropGrip(); return; }
    if (c.drag?.kind === "window") { endWindow(e.shiftKey); return; }
    if (a?.k === "point" || a?.k === "num") { engine.click(c.aim?.p ?? c.raw); track(); return; }
    if (a?.k === "pick") { engine.click(c.raw, engine.at(c.raw, 7 / c.view.k)); track(); return; }
    if (a && a.k !== "select") return;
    if (!a) for (const x of engine.chosen) { const i = G.grips(x).findIndex((p) => G.dist(screen(p), c.px) < 7); if (i >= 0 && !engine.layerOf(x).locked) { c.grip = { kind: "grip", e: x, i, at: G.grips(x)[i], moved: false, x: c.px[0], y: c.px[1] }; paint(); return; } }
    const hit = engine.at(c.raw, 7 / c.view.k);
    if (hit && !engine.layerOf(hit).locked) { if (e.shiftKey) engine.sel.delete(hit.id); else engine.sel.add(hit.id); engine.changed(); } else { c.drag = { kind: "window", a: c.raw, x: c.px[0], y: c.px[1], moved: false }; canvas.current!.setPointerCapture(e.pointerId); }
    paint();
  };
  const endWindow = (remove: boolean) => { const d = c.drag; c.drag = null; if (d?.kind === "window" && d.moved) engine.window(d.a, c.raw, remove); paint(); };
  const dropGrip = () => { const d = c.grip; if (d?.kind !== "grip") return; const p = c.aim?.p ?? c.raw; c.grip = null; if (d.moved) engine.change(() => engine.put(d.e.id, G.dragGrip(d.e as Shape, d.i, p))); track(); paint(); };
  // Press and drag, or click twice: both work, as in AutoCAD.
  const up = (e: PointerEvent) => { if (e.button === 1 || c.drag?.kind === "pan") c.drag = null; else if (c.drag?.kind === "window" && c.drag.moved) endWindow(e.shiftKey); else if (c.grip?.kind === "grip" && c.grip.moved) dropGrip(); paint(); };
  const wheel = (e: WheelEvent) => {
    e.preventDefault(); const b = canvas.current!.getBoundingClientRect(), x = e.clientX - b.left, y = e.clientY - b.top, mouse = !e.ctrlKey && e.deltaX === 0 && Math.abs(e.deltaY) >= 40 && Math.abs((e as unknown as { wheelDeltaY: number }).wheelDeltaY) % 120 === 0;
    if (e.ctrlKey || e.metaKey || mouse || e.deltaMode === 1) zoom(Math.exp(-e.deltaY * (e.ctrlKey ? 0.012 : mouse ? 0.0022 : 0.05)), x, y); else look({ ...c.view, x: c.view.x + e.deltaX / c.view.k, y: c.view.y - e.deltaY / c.view.k });
    c.raw = world(...c.px); track();
  };

  // ---- Wiring ----

  const live = useRef({ onSave, onOpen, onNew, onSolid, onViews }); live.current = { onSave, onOpen, onNew, onSolid, onViews };
  const send = (raw: string) => { const t = raw.trim(); if (t) { c.history = [...c.history.filter((h) => h !== t), t].slice(-50); } c.past = -1; setText(""); setPicked(0); engine.type(raw); track(); };
  const run = (name: string) => { setText(""); engine.start(name); input.current?.focus({ preventScroll: true }); };
  useLayoutEffect(() => {
    const el = canvas.current!, size = () => { const w = el.clientWidth, h = el.clientHeight, r = devicePixelRatio || 1; if (!w || !h) return; c.W = w; c.H = h; el.width = w * r; el.height = h * r; if (!c.fitted) { c.fitted = true; fit(); c.back = []; } draw(); };
    const seen = new ResizeObserver(size); seen.observe(el); size();
    engine.shell = {
      zoom: (how) => { if (typeof how === "object") fit(G.boxOf([how.a, how.b])); else if (how === "extents") fit(); else if (how === "previous") { const v = c.back.pop(); if (v) look(v); } else zoom(how === "in" ? 1.6 : 1 / 1.6); },
      action: (n) => { if (n === "PLOT") setPlot(true); if (n === "DXFOUT") live.current.onSave(); if (n === "DXFIN") live.current.onOpen(); if (n === "NEW") live.current.onNew(); if (n === "FLATSHOT") live.current.onViews(); },
      solid: (...a) => live.current.onSolid(...a),
    };
    const off = engine.listen(() => { redraw(); paint(); });
    el.addEventListener("pointermove", move); el.addEventListener("pointerdown", down); el.addEventListener("pointerup", up); el.addEventListener("wheel", wheel, { passive: false });
    const leave = () => { c.on = false; c.hover = undefined; if (tip.current) tip.current.hidden = true; paint(); }, menu = (e: Event) => { e.preventDefault(); if (c.grip) c.grip = null; engine.enter(); track(); paint(); }, twice = () => { const e = engine.at(c.raw, 7 / c.view.k); if (!engine.ask && e && (e.t === "text" || e.t === "leader" || e.t === "dim")) { engine.start("TEXTEDIT"); engine.click(c.raw, e); } };
    el.addEventListener("pointerleave", leave); el.addEventListener("contextmenu", menu); el.addEventListener("dblclick", twice); input.current?.focus({ preventScroll: true });
    return () => { seen.disconnect(); off(); cancelAnimationFrame(c.frame); c.frame = 0; engine.cancel(); engine.shell = {}; el.removeEventListener("pointermove", move); el.removeEventListener("pointerdown", down); el.removeEventListener("pointerup", up); el.removeEventListener("wheel", wheel); el.removeEventListener("pointerleave", leave); el.removeEventListener("contextmenu", menu); el.removeEventListener("dblclick", twice); };
  }, [engine]); // eslint-disable-line
  useEffect(paint, [dark]); // eslint-disable-line
  // Keep the whole of a growing drawing in sight.
  useEffect(() => {
    if (!ghost) return paint();
    const l = E().shown.filter((e) => e.t !== "xline"), b = l.length && G.boxOf(l.flatMap((e) => { const x = E().box(e); return [[x[0], x[1]], [x[2], x[3]]] as P[]; }));
    if (b) { const p = screen([b[0], b[3]]), q = screen([b[2], b[1]]); if (p[0] < c.inset.left || p[1] < 120 || q[0] > c.W - c.inset.right || q[1] > c.H - 130 || q[0] - p[0] < 160) fit(b); }
    paint();
  }, [ghost]); // eslint-disable-line
  useEffect(() => {
    const keys = (e: KeyboardEvent) => {
      const el = e.target as HTMLElement, mine = el === input.current, other = !mine && /TEXTAREA|INPUT|SELECT/.test(el.tagName); if (other || document.querySelector("dialog[open],[role=dialog]")) return;
      const k = e.key.toLowerCase(), f = STATUS.find((x) => x[2].toLowerCase() === k);
      if (f) { e.preventDefault(); engine.toggle(f[0]); track(); return; }
      if (e.metaKey || e.ctrlKey) {
        const typed = mine && !!input.current!.value, cmd = ({ c: "COPYCLIP", x: "CUTCLIP", v: "PASTECLIP", a: "SELECTALL", p: "PLOT" } as Record<string, string>)[k];
        if (k === "z") { e.preventDefault(); engine.cancel(); if (e.shiftKey) engine.redo(); else engine.undo(); } else if (k === "s") { e.preventDefault(); live.current.onSave(); } else if (k === "o") { e.preventDefault(); live.current.onOpen(); } else if (k === "0") { e.preventDefault(); fit(); } else if (cmd && !typed && !getSelection()?.toString()) { e.preventDefault(); engine.start(cmd); }
        return;
      }
      if (e.key === "Escape") { e.preventDefault(); setText(""); if (c.drag || c.grip) { c.drag = c.grip = null; paint(); } else engine.cancel(); track(); return; }
      if ((e.key === "Delete" || e.key === "Backspace") && !input.current?.value) { if (!engine.ask && engine.sel.size) { e.preventDefault(); engine.start("ERASE"); } return; }
      if (!mine && !el.closest("button,[role=menu],[role=listbox]") && (e.key.length === 1 || e.key === "Enter")) input.current?.focus({ preventScroll: true });
      if (!mine && e.key === "Enter" && !el.closest("button,[role=menu],[role=listbox]")) { e.preventDefault(); engine.enter(); }
    };
    addEventListener("keydown", keys); return () => removeEventListener("keydown", keys);
  }, [engine]); // eslint-disable-line
  const ask = engine.ask;
  useEffect(() => { if (ask?.k === "text" && ask.def !== undefined) { setText(String(ask.def)); requestAnimationFrame(() => input.current?.select()); } }, [ask]);
  useEffect(() => { if (logBox.current) logBox.current.scrollTop = 1e6; }, [engine.version, tall]);

  const found = useMemo(() => (ask ? [] : suggest(text)), [text, ask]);
  const chosen = engine.chosen, layerNames = engine.doc.layers;
  const set = (p: Partial<Ent>) => engine.change(() => { const i = engine.sel; engine.doc = { ...engine.doc, ents: engine.doc.ents.map((e) => (i.has(e.id) ? ({ ...e, ...p } as Ent) : e)) }; });
  const layer = (name: string, p: Partial<Layer>) => engine.change(() => engine.setLayer(name, p));
  const shared = <T,>(f: (e: Ent) => T): T | undefined => (chosen.length && chosen.every((e) => f(e) === f(chosen[0])) ? f(chosen[0]) : undefined);
  const one = chosen.length === 1 ? chosen[0] : null;
  const ribbon = useRef<HTMLDivElement>(null);
  const edges = () => { const r = ribbon.current; if (!r) return; r.dataset.left = String(r.scrollLeft > 2); r.dataset.right = String(r.scrollLeft + r.clientWidth < r.scrollWidth - 2); };
  useEffect(() => { edges(); const o = new ResizeObserver(edges); if (ribbon.current) o.observe(ribbon.current); return () => o.disconnect(); }, []);
  const swatch = (value: string | null | undefined, on: (v: string | null) => void, own: boolean, label: string) => (
    <DropdownMenu aria-label={label} width={170} trigger={({ toggle, triggerProps }) => <button className="chip" aria-label={label} {...triggerProps} onClick={toggle}><i style={{ background: value ?? "conic-gradient(#e8635a,#f2c94c,#7bc96f,#5b9cf5,#a48af0,#e8635a)" }} /></button>}
      items={[...(own ? [{ label: "Same as layer", type: "radio" as const, checked: value === null, onSelect: () => on(null) }] : []), ...COLORS.map((h) => ({ label: ({ "#ffffff": "White or black", "#e8635a": "Red", "#f0a26b": "Orange", "#f2c94c": "Yellow", "#7bc96f": "Green", "#59c3b0": "Teal", "#5b9cf5": "Blue", "#a48af0": "Violet", "#e67fc1": "Pink", "#8b93a7": "Grey" } as Record<string, string>)[h], icon: <i className="swatch" style={{ background: h }} />, onSelect: () => on(h) }))]} />
  );

  return (
    <>
      <canvas ref={canvas} className="draft-canvas" aria-label="Drawing" />
      <div className="draft-tip" ref={tip} hidden />
      {ghost && <div className="agent-hand" ref={hand} hidden><svg width="18" height="20" viewBox="0 0 18 20"><path d="M2 2l5.2 14.5 2.5-5.7 5.8-2.3z" fill="currentColor" stroke="#fff" strokeWidth="1.5" strokeLinejoin="round" /></svg><p><b>{ghost.name}</b><span>{ghost.line}</span></p></div>}
      <div className="ribbon" role="toolbar" aria-label="Drawing commands" ref={ribbon} onScroll={edges}
        // In a narrow window the ribbon scrolls; the wheel scrolls it sideways, and its cut edge fades.
        onWheel={(e) => { const r = e.currentTarget; if (r.scrollWidth > r.clientWidth && Math.abs(e.deltaY) > Math.abs(e.deltaX)) r.scrollLeft += e.deltaY; }}>
        {RIBBON.map(([title, list]) => <div key={title} role="group" aria-label={title}><div>{list.map((n) => <Tooltip key={n} content={COMMANDS[n][0]} shortcut={COMMANDS[n][2] ?? n}><IconButton icon={ART[n]} label={COMMANDS[n][0]} size="sm" pressed={engine.name === n} onClick={() => run(n)} /></Tooltip>)}</div><span>{title}</span></div>)}
      </div>

      <aside className="panel side" aria-label="Layers and properties">
        <div className="panel-body">
          <div className="card-head"><h3>Layers</h3><Tooltip content="New layer" shortcut="LA"><button className="link quiet" onClick={() => run("LAYER")}>Add</button></Tooltip></div>
          <ul className="layers">
            {layerNames.map((l) => (
              <li key={l.name} data-on={l.name === engine.doc.layer || undefined} data-off={!l.on || l.frozen || undefined}>
                <button className="layer-name" onClick={() => engine.change(() => { engine.doc = { ...engine.doc, layer: l.name }; })} aria-pressed={l.name === engine.doc.layer}>{l.name}</button>
                {swatch(l.color, (v) => v && layer(l.name, { color: v }), false, `Colour of ${l.name}`)}
                <DropdownMenu aria-label={`Settings of ${l.name}`} width={210} trigger={({ toggle, triggerProps }) => <IconButton icon={svg("", dot(6, 12, 1.4) + dot(12, 12, 1.4) + dot(18, 12, 1.4))} label={`Settings of ${l.name}`} size="sm" {...triggerProps} onClick={toggle} />}
                  items={[{ label: "Visible", type: "checkbox", checked: l.on && !l.frozen, onSelect: () => layer(l.name, { on: !(l.on && !l.frozen), frozen: false }) }, { label: "Locked", type: "checkbox", checked: l.locked, onSelect: () => layer(l.name, { locked: !l.locked }) },
                    { label: "Line type", divider: true, submenu: Object.keys(LTYPES).map((t) => ({ label: t, type: "radio" as const, checked: l.ltype === t, onSelect: () => layer(l.name, { ltype: t }) })) }, { label: "Line weight", submenu: WEIGHTS.map((w) => ({ label: `${w} mm`, type: "radio" as const, checked: l.lw === +w, onSelect: () => layer(l.name, { lw: +w }) })) },
                    { label: "Select its objects", divider: true, onSelect: () => { engine.free.filter((e) => e.layer === l.name).forEach((e) => engine.sel.add(e.id)); engine.changed(); } }, { label: "Delete", disabled: l.name === "0" || l.name === engine.doc.layer || engine.doc.ents.some((e) => e.layer === l.name), onSelect: () => engine.change(() => { engine.doc = { ...engine.doc, layers: engine.doc.layers.filter((x) => x.name !== l.name) }; }) }]} />
              </li>))}
          </ul>
          {chosen.length > 0 && <>
            <div className="card-head"><h3>{one ? NAMES_OF[one.t] : `${chosen.length} objects`}</h3><button className="link quiet" onClick={() => { engine.sel.clear(); engine.changed(); }}>Clear</button></div>
            <Select label="Layer" size="sm" value={shared((e) => e.layer) ?? null} placeholder="Mixed" options={layerNames.map((l) => ({ value: l.name, label: l.name }))} onChange={(v) => set({ layer: v })} />
            <div className="pair"><Select label="Line type" size="sm" value={shared((e) => e.ltype ?? "") ?? null} placeholder="Mixed" options={[{ value: "", label: "Layer's" }, ...Object.keys(LTYPES).map((t) => ({ value: t, label: t }))]} onChange={(v) => set({ ltype: v || null })} /><Select label="Weight" size="sm" value={shared((e) => (e.lw === null ? "" : String(e.lw))) ?? null} placeholder="Mixed" options={[{ value: "", label: "Layer's" }, ...WEIGHTS.map((w) => ({ value: w, label: `${w} mm` }))]} onChange={(v) => set({ lw: v ? +v : null })} /></div>
            <dl className="facts">
              <div><dt>Colour</dt><dd>{swatch(shared((e) => e.color) ?? null, (v) => set({ color: v }), true, "Colour")}</dd></div>
              {one && fields(one).map(([label, value, put]) => <div key={label}><dt>{label}</dt><dd>{put ? <Num value={value as number} onDone={(n) => { const x = put(n); if (x) engine.change(() => engine.put(one.id, x)); }} /> : value}</dd></div>)}
            </dl>
            {one?.t === "hatch" && <Select label="Pattern" size="sm" value={one.pattern} options={Object.keys(G.PATTERNS).map((p) => ({ value: p, label: HATCHES[p] ?? p }))} onChange={(v) => { engine.vars.pattern = v; engine.change(() => engine.put(one.id, { ...one, pattern: v })); }} />}
            {chosen.some((e) => G.isClosed(e)) && <Button size="sm" variant="secondary" icon={ART.EXTRUDE} onClick={() => run("EXTRUDE")}>Extrude into 3D</Button>}
          </>}
          {!chosen.length && !engine.doc.ents.length && <p className="note">Pick a tool, or type its short name: L for line, C for circle, REC for rectangle. Type sizes as you draw. Right-click is Enter.</p>}
        </div>
      </aside>

      <div className="console">
        {found.length > 0 && <ul className="suggest" role="listbox" aria-label="Commands">{found.map((f, i) => <li key={f.name} role="option" aria-selected={i === picked} onPointerDown={(e) => { e.preventDefault(); run(f.name); }}><b>{f.name}</b><span>{f.about}</span>{f.short && <kbd>{f.short}</kbd>}</li>)}</ul>}
        <div className="console-box">
          <div className="console-log" ref={logBox} data-tall={tall || undefined} role="log" onClick={() => setTall(!tall)}>{engine.log.slice(tall ? -120 : -2).map((l, i) => <p key={i} data-kind={l.kind}>{l.text}</p>)}</div>
          <form onSubmit={(e) => { e.preventDefault(); if (found.length && picked > 0) run(found[picked].name); else if (found.length && !COMMANDS[text.trim().toUpperCase()] && !text.trim().includes(" ")) run(found[0].name); else send(text); }}>
            <label htmlFor="command">{ask ? `${COMMANDS[engine.name]?.[0] ?? engine.name}: ${ask.msg}` : engine.sel.size ? `${engine.sel.size} selected` : "Command"}{ask?.k !== "text" && ask?.def !== undefined && ` <${ask.def}>`}</label>
            {ask?.k === "key" || ask?.opts?.length ? <span className="opts">{ask.opts!.slice(0, 9).map((o) => <button key={o} type="button" onClick={() => { engine.type(o); input.current?.focus(); }}>{o}</button>)}</span> : null}
            {ask?.k === "select" && <span className="opts"><button type="button" onClick={() => engine.enter()} disabled={!engine.sel.size}>Done ({engine.sel.size})</button></span>}
            <input id="command" ref={input} value={text} autoComplete="off" autoCorrect="off" autoCapitalize="off" spellCheck={false} placeholder={ask ? "" : "Type a command"} onChange={(e) => { setText(e.target.value); setPicked(0); }}
              onKeyDown={(e) => {
                if (e.key === " " && ask?.k !== "text") { e.preventDefault(); e.currentTarget.form!.requestSubmit(); }
                else if (e.key === "Tab" && found.length) { e.preventDefault(); setText(found[picked].name); }
                else if (e.key === "ArrowUp" || e.key === "ArrowDown") { e.preventDefault(); const d = e.key === "ArrowUp" ? -1 : 1; if (found.length) return setPicked((picked + d + found.length) % found.length); const n = c.past < 0 ? c.history.length : c.past; c.past = Math.max(0, Math.min(c.history.length, n + d)); setText(c.history[c.past] ?? ""); }
              }} />
          </form>
          <div className="status"><span ref={coords} className="coords">0.00, 0.00</span><i />{STATUS.map(([k, l, key, about]) => <Tooltip key={k} content={about} shortcut={key}><button aria-pressed={engine.modes[k]} onClick={() => engine.toggle(k)}>{l}</button></Tooltip>)}<i /><Tooltip content="Zoom to everything" shortcut="⌘0"><IconButton icon={svg("M4 9V4h5M15 4h5v5M20 15v5h-5M9 20H4v-5")} label="Zoom to everything" size="sm" onClick={() => fit()} /></Tooltip></div>
        </div>
      </div>

      <Dialog open={plot} onOpenChange={setPlot} title="Print to PDF" size="sm" footer={<><Button variant="secondary" onClick={() => setPlot(false)}>Cancel</Button><Button icon={Icons.save} onClick={() => { try { const r = writePdf(engine.doc, { ...paper, scale: +paper.scale, title: "Drawing" }); setPlot(false); onPdf(r.pdf); } catch (e) { say(e instanceof Error ? e.message : String(e), true); } }}>Save PDF</Button></>}>
        <div className="form">
          <div className="pair"><Select label="Paper" value={paper.paper} options={Object.keys(PAPERS).map((p) => ({ value: p, label: p }))} onChange={(v) => setPaper({ ...paper, paper: v })} />
            <Select label="Scale" value={paper.scale} options={[["0", "Fit the page"], ["10", "10:1"], ["5", "5:1"], ["2", "2:1"], ["1", "1:1"], ["0.5", "1:2"], ["0.2", "1:5"], ["0.1", "1:10"], ["0.05", "1:20"], ["0.02", "1:50"], ["0.01", "1:100"]].map(([value, label]) => ({ value, label }))} onChange={(v) => setPaper({ ...paper, scale: v })} /></div>
          <SegmentedControl aria-label="Direction" value={paper.portrait ? "p" : "l"} onChange={(v) => setPaper({ ...paper, portrait: v === "p" })} options={[{ value: "l", label: "Landscape" }, { value: "p", label: "Portrait" }]} />
          <Switch label="Black ink only" checked={paper.mono} onChange={(e) => setPaper({ ...paper, mono: e.target.checked })} />
        </div>
      </Dialog>
    </>
  );
}

function Num({ value, onDone }: { value: number; onDone: (n: number) => void }) {
  const [t, setT] = useState<string | null>(null);
  const done = () => { if (t !== null) { const n = Number(t.replace(",", ".")); if (Number.isFinite(n) && t.trim()) onDone(n); setT(null); } };
  return <input className="num" value={t ?? G.fmt(value, 3)} onFocus={(e) => e.currentTarget.select()} onChange={(e) => setT(e.target.value)} onBlur={done} onKeyDown={(e) => { if (e.key === "Enter") { e.stopPropagation(); e.currentTarget.blur(); } if (e.key === "Escape") { setT(null); } }} />;
}
type Field = [string, ReactNode | number, ((n: number) => Shape | null)?];
/** What can be read and typed for one object. */
function fields(e: Ent): Field[] {
  const d = (r: number) => (r * 180) / Math.PI, at = (key: "a" | "b" | "c" | "at", l: string): Field[] => { const p = (e as unknown as Record<string, P>)[key]; return [[`${l} X`, p[0], (n) => ({ ...e, [key]: [n, p[1]] }) as Shape], [`${l} Y`, p[1], (n) => ({ ...e, [key]: [p[0], n] }) as Shape]]; }, mm = (n: number) => `${G.fmt(n, 3)} mm`, area: Field[] = G.isClosed(e) ? [["Area", `${G.fmt(G.area(e), 2)} mm²`]] : [];
  switch (e.t) {
    case "line": { const l = G.dist(e.a, e.b), w = G.angle(e.a, e.b); return [...at("a", "Start"), ...at("b", "End"), ["Length", l, (n) => (n > 0 ? { ...e, b: G.polar(e.a, w, n) } : null)], ["Angle", d(G.norm(w)), (n) => ({ ...e, b: G.polar(e.a, (n * Math.PI) / 180, l) })]]; }
    case "circle": return [...at("c", "Centre"), ["Radius", e.r, (n) => (n > 0 ? { ...e, r: n } : null)], ["Diameter", e.r * 2, (n) => (n > 0 ? { ...e, r: n / 2 } : null)], ["Around", mm(G.length(e))], ...area];
    case "arc": return [...at("c", "Centre"), ["Radius", e.r, (n) => (n > 0 ? { ...e, r: n } : null)], ["From", d(e.s), (n) => ({ ...e, s: G.norm((n * Math.PI) / 180) })], ["To", d(e.e), (n) => ({ ...e, e: G.norm((n * Math.PI) / 180) })], ["Length", mm(G.length(e))]];
    case "text": return [...at("at", "Position"), ["Height", e.h, (n) => (n > 0 ? { ...e, h: n } : null)], ["Angle", d(e.rot), (n) => ({ ...e, rot: (n * Math.PI) / 180 })]];
    case "dim": return [["Measures", e.kind === "angular" ? `${G.fmt(G.measure(e), 2)}°` : mm(G.measure(e))], ["Text height", e.h, (n) => (n > 0 ? { ...e, h: n } : null)]];
    case "leader": return [["Text height", e.h, (n) => (n > 0 ? { ...e, h: n } : null)]];
    case "hatch": return [["Spacing", e.scale, (n) => (n > 0 ? { ...e, scale: n } : null)], ["Angle", d(e.angle), (n) => ({ ...e, angle: (n * Math.PI) / 180 })], ["Area", `${G.fmt(G.area(e), 2)} mm²`]];
    case "insert": return [["Name", e.name], ...at("at", "Position"), ["Scale", e.scale, (n) => (n > 0 ? { ...e, scale: n } : null)], ["Angle", d(e.rot), (n) => ({ ...e, rot: (n * Math.PI) / 180 })]];
    case "point": return at("at", "Position"); case "xline": return at("a", "Through");
    case "pline": return [["Corners", String(e.pts.length)], ["Closed", e.closed ? "Yes" : "No"], ["Length", mm(G.length(e))], ...area];
    default: return [["Length", mm(G.length(e))], ...area];
  }
}
