/** Drawing a sketch on a plane or a face of the part, held together by rules and sizes. */
import { useEffect, useLayoutEffect, useMemo, useReducer, useRef, useState } from "react";
import { DropdownMenu } from "@/components/ui/dropdown-menu";
import { IconButton } from "@/components/ui/icon-button";
import { Tooltip } from "@/components/ui/tooltip";
import { RibbonBar } from "@/components/RibbonBar";
import { svg } from "../draft/art";
import * as G from "../draft/geom.ts";
import type { P, Shape } from "../draft/geom.ts";
import { mark as sign, toScreen, toWorld, type Eye } from "../draft/paint.ts";
import { ART, SIGNS } from "./art";
import { COMMANDS, resolve, suggest } from "./commands.ts";
import { caps, type Hit, type Modes, type Sketcher } from "./engine.ts";
import { layout, markAt, paint as put, type Mark, type Tones } from "./marks.ts";
import { Panel, type Finish } from "./Panel";
import "../draft/draft.css";
import "./sketch.css";

const STATUS: [keyof Modes, string, string, string][] = [["grid", "Grid", "F7", "Show the grid"], ["snap", "Snap", "F9", "Jump to grid points"], ["ortho", "Ortho", "F8", "Level and upright only"], ["osnap", "Osnap", "F3", "Catch ends, middles, centres and crossings"], ["auto", "Suggest", "F10", "Suggest rules while drawing"], ["marks", "Signs", "F11", "Show the rules on the sketch"]];
const RIBBON: { title: string; buttons: string[] }[] = [
  { title: "Draw", buttons: ["LINE", "RECTANGLE", "CIRCLE", "ARC", "SLOT", "POLYGON", "ELLIPSE", "SPLINE", "POINT", "PROJECT", "INTERSECT", "IMPORT"] },
  { title: "Change", buttons: ["TRIM", "EXTEND", "OFFSET", "FILLET", "MIRROR", "ROW", "AROUND", "GUIDE", "ERASE"] },
  { title: "Rules", buttons: ["COINCIDENT", "HORIZONTAL", "VERTICAL", "PARALLEL", "PERPENDICULAR", "TANGENT", "EQUAL", "CONCENTRIC", "MIDPOINT", "SYMMETRIC", "COLLINEAR", "FIXED"] },
  { title: "Size", buttons: ["DIMENSION"] },
];
const tones = (dark: boolean): Tones => dark
  ? { ink: "#eceef3", muted: "#a6a6b0", free: "#7ab0ff", bad: "#ff7a68", hot: "#ff855f", panel: "#232326", warn: "#f0b45a", guide: "#8f95a3" }
  : { ink: "#1d1f26", muted: "#65656e", free: "#2468d8", bad: "#c22f1c", hot: "#d9502a", panel: "#ffffff", warn: "#9a5b00", guide: "#7a8090" };

type View = { x: number; y: number; k: number };
type Drag = { x: number; y: number; moved: boolean } & ({ kind: "pan" } | { kind: "window"; a: P } | { kind: "hold"; hit: Hit; more: boolean } | { kind: "size"; i: number; off: P });

export function SketchView({ engine: E, dark, inset, title, finish, onClose, onDraw }: { engine: Sketcher; dark: boolean; inset: { left: number; right: number }; title: string; finish: Finish; onClose: () => void; /** Told when undo or redo becomes possible, or stops being so. */ onDraw: (n: number) => void }) {
  const [, redraw] = useReducer((n: number) => n + 1, 0);
  const canvas = useRef<HTMLCanvasElement>(null), tip = useRef<HTMLDivElement>(null), coords = useRef<HTMLSpanElement>(null), input = useRef<HTMLInputElement>(null), field = useRef<HTMLInputElement>(null), logBox = useRef<HTMLDivElement>(null), consoleBox = useRef<HTMLDivElement>(null);
  const [text, setText] = useState(""), [picked, setPicked] = useState(0), [tall, setTall] = useState(false), [wide, setWide] = useState(0);
  const c = useRef({ view: { x: 0, y: 0, k: 6 } as View, raw: [0, 0] as P, px: [0, 0] as P, on: false, seen: false, drag: null as Drag | null, hover: null as string | null, hit: undefined as Hit | undefined, marks: [] as Mark[], moved: null as { i: number; at: P } | null, frame: 0, fitted: false, dark, inset, W: 0, H: 0, wheel: { at: 0, mouse: false }, pinch: 0, middle: 0, history: [] as string[], past: -1 }).current;
  c.dark = dark; c.inset = inset;
  const live = useRef({ onClose, onDraw, done: finish.done }); live.current = { onClose, onDraw, done: finish.done };

  const eye = (): Eye => ({ ...c.view, ox: c.W / 2, oy: c.H / 2 }), world = (x: number, y: number): P => toWorld(eye(), [x, y]), screen = (p: P): P => toScreen(eye(), p);
  /** A grid step that stays readable: 1, 2 or 5 of something. */
  const step = () => { const w = 14 / c.view.k, t = 10 ** Math.floor(Math.log10(w)); return [1, 2, 5, 10].map((n) => n * t).find((n) => n >= w)!; };
  const look = (v: View) => { c.view = { ...v, k: Math.min(5e3, Math.max(1e-3, v.k)) }; paint(); };
  const fit = () => {
    const all = [...E.doc.geos.flatMap((g) => (g.kind === "circle" ? [G.sub(g.pts[0], [g.r, g.r]), G.add(g.pts[0], [g.r, g.r])] : g.pts)), ...E.edges.flatMap((e) => (e.on || !E.edges.some((x) => x.on) ? e.pts : []))], b = all.length ? G.boxOf(all) : ([-40, -30, 40, 30] as G.Box);
    const top = 164, bottom = 150, w = Math.max(100, c.W - c.inset.left - c.inset.right - 110), h = Math.max(100, c.H - top - bottom), k = Math.min(w / Math.max(1, b[2] - b[0]), h / Math.max(1, b[3] - b[1])) * 0.9;
    look({ k, x: (b[0] + b[2]) / 2 - (c.inset.left - c.inset.right) / 2 / k, y: (b[1] + b[3]) / 2 + (top - bottom) / 2 / k });
  };
  const zoom = (f: number, x: number, y: number) => { const p = world(x, y), k = Math.min(5e3, Math.max(1e-3, c.view.k * f)); look({ k, x: p[0] - (x - c.W / 2) / k, y: p[1] + (y - c.H / 2) / k }); };

  // ---- Painting ----

  const paint = () => { if (!c.frame) c.frame = requestAnimationFrame(() => { c.frame = 0; draw(); }); };
  const grid = (g: CanvasRenderingContext2D) => {
    const a = world(0, c.H), b = world(c.W, 0), q = step();
    if (E.modes.grid) for (const [m, o] of [[1, c.dark ? 0.045 : 0.05], [5, c.dark ? 0.075 : 0.09]] as const) { g.strokeStyle = c.dark ? `rgba(255,255,255,${o})` : `rgba(20,25,45,${o})`; g.lineWidth = 1; g.beginPath(); const w = q * m; for (let x = Math.ceil(a[0] / w) * w; x < b[0]; x += w) { const p = Math.round(screen([x, 0])[0]) + 0.5; g.moveTo(p, 0); g.lineTo(p, c.H); } for (let y = Math.ceil(a[1] / w) * w; y < b[1]; y += w) { const p = Math.round(screen([0, y])[1]) + 0.5; g.moveTo(0, p); g.lineTo(c.W, p); } g.stroke(); }
    const o = screen([0, 0]); g.lineWidth = 1; g.strokeStyle = "rgba(226,92,82,.55)"; g.beginPath(); g.moveTo(0, o[1]); g.lineTo(c.W, o[1]); g.stroke(); g.strokeStyle = "rgba(76,175,110,.55)"; g.beginPath(); g.moveTo(o[0], 0); g.lineTo(o[0], c.H); g.stroke();
  };
  const draw = () => {
    const el = canvas.current; if (!el || !c.W) return;
    const g = el.getContext("2d")!, r = devicePixelRatio || 1, v = eye(), t = tones(c.dark); g.setTransform(r, 0, 0, r, 0, 0); g.clearRect(0, 0, c.W, c.H);
    const run = (l: P[], shut = false) => { g.beginPath(); l.forEach((p, i) => (i ? g.lineTo(...screen(p)) : g.moveTo(...screen(p)))); if (shut) g.closePath(); }, shapes = (l: Shape[], col: string, w: number, dash: number[] = []) => { g.strokeStyle = col; g.lineWidth = w; g.setLineDash(dash); for (const s of l) try { run(G.flatten(s), G.isClosed(s)); g.stroke(); } catch { /* not a shape yet */ } g.setLineDash([]); };
    grid(g);
    for (const e of E.edges) { run(e.pts, e.shut); g.strokeStyle = t.guide; g.globalAlpha = e.on ? 0.75 : 0.28; g.lineWidth = e.on ? 1.3 : 1; g.stroke(); } g.globalAlpha = 1;
    const moved = c.moved && E.doc.rules[c.moved.i], shown = moved ? { ...E.doc, rules: E.doc.rules.map((x, i) => (i === c.moved!.i ? { ...x, at: c.moved!.at } : x)) } : null, was = E.doc;
    g.font = "500 12px Inter, -apple-system, sans-serif";
    if (shown) E.doc = shown;
    c.marks = layout(E, v, (s) => g.measureText(s).width);
    put(g, E, v, c.marks, t, c.hover, SIGNS);
    E.doc = was;
    const f = field.current, m = E.editing !== null && c.marks.find((x) => x.size && x.i === E.editing); if (f && m) f.parentElement!.style.transform = `translate(${Math.round(m.at[0])}px, ${Math.round(m.at[1])}px) translate(-50%, -50%)`;
    const a = E.ask, aim = E.aimed, q = screen(aim?.p ?? c.raw);
    if (a && c.on) {
      if (a.edge) { const e = c.hover === "edge" && nearEdge(); if (e) { run(e.pts, e.shut); g.strokeStyle = t.hot; g.lineWidth = 3; g.stroke(); } }
      const gone = c.hit && a.gone?.(c.hit); if (gone) shapes([gone], t.bad, 3, [5, 4]);
      if (aim && a.show) try { shapes(a.show(aim), t.hot, 1.5); } catch { /* not possible here */ }
      if (a.k !== "pick") for (const [x, y] of aim?.guide ?? []) { const p = screen(x), z = screen(y), u = G.unit(G.sub(z, p)); g.strokeStyle = "#4caf6e"; g.setLineDash([2, 4]); g.lineWidth = 1; g.beginPath(); g.moveTo(...p); g.lineTo(z[0] + u[0] * 60, z[1] + u[1] * 60); g.stroke(); g.setLineDash([]); }
    }
    const d = c.drag;
    if (d?.kind === "window" && c.on) { const p = screen(d.a), cross = c.px[0] < p[0]; g.fillStyle = cross ? "rgba(76,175,110,.13)" : "rgba(80,140,245,.13)"; g.strokeStyle = cross ? "#4caf6e" : "#508cf5"; g.lineWidth = 1; g.setLineDash(cross ? [5, 4] : []); g.fillRect(p[0], p[1], c.px[0] - p[0], c.px[1] - p[1]); g.strokeRect(p[0] + 0.5, p[1] + 0.5, c.px[0] - p[0], c.px[1] - p[1]); g.setLineDash([]); }
    if (!c.on || d?.kind === "pan" || E.dragging) return;
    const pick = !a || a.k === "pick", hole = pick ? 5 : 0, X = Math.round(q[0]) + 0.5, Y = Math.round(q[1]) + 0.5, long = 26;
    g.strokeStyle = c.dark ? "rgba(255,255,255,.8)" : "rgba(20,22,35,.75)"; g.lineWidth = 1; g.beginPath(); g.moveTo(X - long, Y); g.lineTo(X - hole, Y); g.moveTo(X + hole, Y); g.lineTo(X + long, Y); g.moveTo(X, Y - long); g.lineTo(X, Y - hole); g.moveTo(X, Y + hole); g.lineTo(X, Y + long); g.stroke(); if (pick) g.strokeRect(X - 5, Y - 5, 10, 10);
    if (!pick && aim?.mark) sign(g, aim.mark, X, Y);
  };

  // ---- The pointer ----

  const reach = () => 9 / c.view.k, nearEdge = () => E.edgeNear(c.raw, reach());
  const track = () => {
    const a = E.ask, d = c.drag; if (c.seen) E.aim(c.raw, 11 / c.view.k, step());
    const free = !d || !d.moved, m = free && !a ? markAt(c.marks, c.px) : undefined;
    c.hit = c.seen && free && !m && (!a || a.k === "pick" || a.k === "point") && !a?.edge ? E.hit(c.raw, reach(), a?.want ? (h, g) => a.want!(h, g) : undefined) : undefined;
    c.hover = a?.edge ? (nearEdge() ? "edge" : null) : m ? `#${m.i}` : a && a.k !== "pick" ? null : (c.hit?.point ?? c.hit?.id ?? null);
    const p = E.aimed?.p ?? c.raw, base = E.base; if (coords.current) coords.current.textContent = `${G.fmt(p[0])}, ${G.fmt(p[1])}`;
    const t = tip.current; if (!t) return;
    const r = m && E.doc.rules[m.i], gap = base && G.dist(base, p);
    const lines = [a && a.k !== "pick" ? (input.current?.value ?? "") : "", ...(a && a.k === "point" && E.modes.auto ? (E.aimed?.says ?? []) : []), a && base && a.k !== "pick" && gap ? (a.box ? `${G.fmt(Math.abs(p[0] - base[0]))} × ${G.fmt(Math.abs(p[1] - base[1]))}` : `${G.fmt(gap)}  ${G.fmt((G.norm(G.angle(base, p)) * 180) / Math.PI, 1)}°`) : "", d?.kind === "window" && d.moved ? (c.px[0] < screen(d.a)[0] ? "Takes what it touches" : "Takes what is inside") : "", r && !m!.size ? E.words(m!.i) : ""].filter(Boolean);
    t.hidden = !c.on || !lines.length || d?.kind === "pan"; t.textContent = lines.join("  ·  "); if (t.hidden) return;
    const q = screen(p), w = t.offsetWidth, h = t.offsetHeight, right = c.W - c.inset.right - 8, low = consoleBox.current?.offsetTop ?? c.H;
    t.style.transform = `translate(${Math.round(q[0] + 18 + w > right ? q[0] - 18 - w : q[0] + 18)}px, ${Math.round(q[1] + 18 + h > low - 8 ? q[1] - 18 - h : q[1] + 18)}px)`;
  };
  const move = (e: PointerEvent) => {
    const b = canvas.current!.getBoundingClientRect(), d = c.drag; c.px = [e.clientX - b.left, e.clientY - b.top]; c.on = c.seen = true;
    if (d?.kind === "pan") { look({ ...c.view, x: c.view.x - (c.px[0] - d.x) / c.view.k, y: c.view.y + (c.px[1] - d.y) / c.view.k }); d.x = c.px[0]; d.y = c.px[1]; }
    c.raw = world(...c.px);
    if (d && d.kind !== "pan" && !d.moved && Math.hypot(c.px[0] - d.x, c.px[1] - d.y) > 4) { d.moved = true; if (d.kind === "hold") { if (!E.sel.has(d.hit.id)) E.choose(d.hit.point ?? d.hit.id, false); E.hold(d.hit); } }
    if (d?.kind === "hold" && d.moved) E.pull(E.modes.snap ? (c.raw.map((v) => Math.round(v / step()) * step()) as P) : c.raw);
    if (d?.kind === "size" && d.moved) c.moved = { i: d.i, at: world(c.px[0] - d.off[0], c.px[1] - d.off[1]) };
    track(); paint();
  };
  const down = (e: PointerEvent) => {
    move(e); const at = { x: c.px[0], y: c.px[1], moved: false }, take = (d: Drag) => { c.drag = d; try { canvas.current!.setPointerCapture(e.pointerId); } catch { /* the pointer is gone */ } paint(); };
    if (document.activeElement === field.current) field.current!.blur();
    if (e.button === 1) { const t = performance.now(), twice = t - c.middle < 350; c.middle = twice ? 0 : t; if (twice) { e.preventDefault(); fit(); return; } }
    if (e.button === 1 || (e.button === 0 && e.altKey)) { e.preventDefault(); take({ ...at, kind: "pan" }); canvas.current!.style.cursor = "grabbing"; return; }
    if (e.button !== 0) return;
    if (c.drag?.kind === "window") { release(e.shiftKey); return; }
    if (E.ask) { setText(""); E.click(E.aimed ?? { p: c.raw, hints: [], says: [], guide: [] }, c.hit); track(); paint(); return; }
    const m = markAt(c.marks, c.px);
    if (m) { E.choose(`#${m.i}`, e.shiftKey); if (m.size) take({ ...at, kind: "size", i: m.i, off: G.sub(c.px, m.at) }); return; }
    if (c.hit) take({ ...at, kind: "hold", hit: c.hit, more: e.shiftKey }); else take({ ...at, kind: "window", a: c.raw });
  };
  const release = (more: boolean) => {
    const d = c.drag; c.drag = null; if (!d) return; canvas.current!.style.cursor = "";
    if (d.kind === "window") { if (d.moved) E.window(d.a, c.raw, more); else { if (!more && E.sel.size) { E.sel.clear(); E.changed(); } if (!d.moved) c.drag = { ...d, moved: false }; } }
    if (d.kind === "hold") { if (d.moved) void E.drop(reach()); else E.choose(d.hit.point ?? d.hit.id, d.more || more); }
    if (d.kind === "size" && c.moved) { const { i, at } = c.moved; c.moved = null; void E.change({ rules: E.doc.rules.map((r, j) => (j === i ? { ...r, at } : r)) }); }
    track(); paint();
  };
  // Press and drag, or click twice: both work for a window, as in the drawing.
  const up = (e: PointerEvent) => { const d = c.drag; if (d?.kind === "pan") { c.drag = null; canvas.current!.style.cursor = ""; paint(); } else if (d) release(e.shiftKey); };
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
  const twice = () => { if (E.ask) return; const m = markAt(c.marks, c.px); if (m?.size) edit(m.i); };
  const edit = (i: number) => { c.drag = null; E.editing = i; E.changed(); };

  // ---- Wiring ----

  const send = (raw: string) => { const t = raw.trim(); if (t) c.history = [...c.history.filter((h) => h !== t), t].slice(-50); c.past = -1; setText(""); setPicked(0); void E.type(raw).then(() => { track(); paint(); }); };
  const run = (name: string) => { setText(""); E.start(name); input.current?.focus({ preventScroll: true }); track(); };
  useLayoutEffect(() => {
    const el = canvas.current!, resize = () => { const w = el.clientWidth, h = el.clientHeight, r = devicePixelRatio || 1; if (!w || !h) return; c.W = w; c.H = h; setWide(w); el.width = w * r; el.height = h * r; if (!c.fitted) { c.fitted = true; fit(); } draw(); };
    const seen = new ResizeObserver(resize); seen.observe(el); resize();
    const off = E.listen(() => { live.current.onDraw((E.canUndo ? 1 : 0) + (E.canRedo ? 2 : 0)); redraw(); paint(); });
    const leave = () => { c.on = false; c.hover = null; if (tip.current) tip.current.hidden = true; paint(); };
    const menu = (e: MouseEvent) => { e.preventDefault(); if (c.drag) { c.drag = null; paint(); return; } const typed = input.current?.value ?? ""; if (typed.trim()) send(typed); else { E.enter(); track(); paint(); } };
    for (const n of ["gesturestart", "gesturechange", "gestureend"]) el.addEventListener(n, pinch);
    el.addEventListener("pointermove", move); el.addEventListener("pointerdown", down); el.addEventListener("pointerup", up); el.addEventListener("wheel", wheel, { passive: false });
    el.addEventListener("pointerleave", leave); el.addEventListener("contextmenu", menu); el.addEventListener("dblclick", twice); input.current?.focus({ preventScroll: true });
    return () => { seen.disconnect(); off(); cancelAnimationFrame(c.frame); c.frame = 0; for (const n of ["gesturestart", "gesturechange", "gestureend"]) el.removeEventListener(n, pinch); el.removeEventListener("pointermove", move); el.removeEventListener("pointerdown", down); el.removeEventListener("pointerup", up); el.removeEventListener("wheel", wheel); el.removeEventListener("pointerleave", leave); el.removeEventListener("contextmenu", menu); el.removeEventListener("dblclick", twice); };
  }, [E]); // eslint-disable-line
  useEffect(paint, [dark]); // eslint-disable-line
  // The edges of the part come in a moment later, and the view makes room for them.
  useEffect(() => { if (E.edges.length && !E.doc.geos.length) fit(); }, [E.edges]); // eslint-disable-line
  useEffect(() => {
    const keys = (e: KeyboardEvent) => {
      const el = e.target as HTMLElement, mine = el === input.current, other = !mine && /TEXTAREA|INPUT|SELECT/.test(el.tagName); if (other || document.querySelector("dialog[open],[role=dialog]")) return;
      const k = e.key.toLowerCase(), f = STATUS.find((x) => x[2].toLowerCase() === k);
      if (f) { e.preventDefault(); toggle(f[0]); return; }
      if (e.metaKey || e.ctrlKey) {
        const typed = mine && !!input.current!.value;
        if (k === "z") { e.preventDefault(); setText(""); if (e.shiftKey) E.redo(); else E.undo(); track(); } else if (k === "0") { e.preventDefault(); fit(); } else if (k === "enter") { e.preventDefault(); live.current.done(); } else if (k === "a" && !typed) { e.preventDefault(); E.start("ALL"); } else if (k === "s") e.preventDefault();
        return;
      }
      if (e.key === "Escape") { e.preventDefault(); const typing = mine && !E.ask && !c.drag && !!input.current!.value; setText(""); if (typing) return; c.moved = null; if (c.drag?.kind === "window") c.drag = null; else if (c.drag?.kind !== "hold") { c.drag = null; E.cancel(); } canvas.current!.style.cursor = ""; track(); paint(); return; }
      if ((e.key === "Delete" || e.key === "Backspace") && !input.current?.value) { if (!E.ask && E.sel.size) { e.preventDefault(); E.erase(); } return; }
      if (!mine && !el.closest("button,[role=menu],[role=listbox],[role=radio],[role=switch]") && (e.key.length === 1 || e.key === "Enter")) input.current?.focus({ preventScroll: true });
      if (!mine && e.key === "Enter" && !el.closest("button,[role=menu],[role=listbox],[role=radio],[role=switch]")) { e.preventDefault(); E.enter(); track(); paint(); }
    };
    addEventListener("keydown", keys); return () => removeEventListener("keydown", keys);
  }, [E]); // eslint-disable-line
  const toggle = (k: keyof Modes) => { E.modes = { ...E.modes, [k]: !E.modes[k] }; E.changed(); track(); };
  const ask = E.ask;
  useEffect(track, [text, ask]); // eslint-disable-line
  useEffect(() => { if (logBox.current) logBox.current.scrollTop = 1e6; }, [E.log, tall]);
  useEffect(() => { if (E.editing !== null) { draw(); field.current?.focus({ preventScroll: true }); field.current?.select(); } else if (document.activeElement === document.body) input.current?.focus({ preventScroll: true }); }, [E.editing]); // eslint-disable-line

  const found = useMemo(() => (ask ? [] : suggest(text)), [text, ask]), options = ask?.opts ?? [], size = E.editing !== null ? E.doc.rules[E.editing] : undefined;
  // Where all the groups do not fit, the last ones fold into menus, so no tool is out of sight.
  const room = wide - inset.left - inset.right - 16, packed = !wide || room > 620 ? [] : room > 470 ? ["Rules"] : ["Change", "Rules"];
  const chevron = <svg width="8" height="8" viewBox="0 0 8 8" aria-hidden="true"><path d="M1 2.500 4 5.500 7 2.500" fill="none" stroke="currentColor" strokeWidth="1.4" /></svg>, shown = RIBBON.filter((x) => !packed.includes(x.title));

  return (
    <div className="sketch">
      <canvas ref={canvas} className="draft-canvas" aria-label="Sketch" />
      <div className="draft-tip" ref={tip} hidden />
      {size && E.editing !== null && <form className="sketch-size" key={E.editing} onSubmit={(e) => { e.preventDefault(); const i = E.editing; if (field.current!.value === field.current!.defaultValue) { E.editing = null; E.changed(); input.current?.focus({ preventScroll: true }); } else if (i !== null) void E.setSize(i, field.current!.value).then((ok) => { if (!ok) field.current?.select(); }); }}>
        <input ref={field} aria-label="Size" defaultValue={size.sizes[0]?.text || (size.sizes[0] ? G.fmt(size.sizes[0].v, 4) : G.fmt(E.solved?.sizes[E.editing] ?? 0, 4))} autoComplete="off" spellCheck={false} size={12} onKeyDown={(e) => { if (e.key === "Escape") { e.preventDefault(); e.stopPropagation(); E.cancel(); input.current?.focus({ preventScroll: true }); } }}
          onBlur={(e) => { const i = E.editing, v = e.currentTarget.value, was = e.currentTarget.defaultValue; if (i === null) return; if (v === was || !v.trim()) { E.editing = null; E.changed(); } else void E.setSize(i, v); }} />
      </form>}
      <RibbonBar label="Sketch commands" counts={[...shown.map((r) => r.buttons.length), ...(packed.length ? [4] : [])]}>
        {shown.map(({ title, buttons }) => <div key={title} role="group" aria-label={title}><div>{buttons.map((n) => <Tooltip key={n} content={`${COMMANDS[n].label}. ${COMMANDS[n].about}`} shortcut={COMMANDS[n].short[0]}><IconButton icon={ART[n]} label={COMMANDS[n].label} size="sm" pressed={E.name === n} onClick={() => run(n)} /></Tooltip>)}</div><span>{title}</span></div>)}
        {packed.length > 0 && <div role="group" aria-label="More commands"><div className="draft-packed">{RIBBON.filter((x) => packed.includes(x.title)).map(({ title, buttons }) => <DropdownMenu key={title} aria-label={title} width={300} trigger={({ toggle: open, triggerProps }) => <button className="draft-more" {...triggerProps} onClick={open}>{title}{chevron}</button>} items={buttons.map((n) => ({ label: COMMANDS[n].label, icon: ART[n], shortcut: COMMANDS[n].short[0], onSelect: () => run(n) }))} />)}</div></div>}
      </RibbonBar>

      <Panel engine={E} title={title} finish={finish} onClose={onClose} onEdit={edit} run={run} />

      <div className="console" ref={consoleBox}>
        {found.length > 0 && <ul className="suggest" role="listbox" aria-label="Commands">{found.map((f, i) => <li key={f.id} role="option" aria-selected={i === picked} onPointerDown={(e) => { e.preventDefault(); run(f.id); }}><b>{f.id}</b><span>{f.about}</span>{f.short && <kbd>{f.short}</kbd>}</li>)}</ul>}
        <div className="console-box">
          <div className="console-log" ref={logBox} data-tall={tall || undefined} role="log" onClick={() => setTall(!tall)}>{E.log.slice(tall ? -60 : -2).map((l, i) => <p key={i} data-kind={l.kind}>{l.text}</p>)}</div>
          <form onSubmit={(e) => { e.preventDefault(); if (found.length && picked > 0) run(found[picked].id); else if (found.length && !resolve(text)) run(found[0].id); else send(text); }}>
            <label htmlFor="command">{ask ? <><small>{E.name}</small> {ask.msg}</> : E.sel.size ? `${E.sel.size} selected` : "Command"}{ask?.def !== undefined && ` <${ask.def}>`}</label>
            {options.length > 0 && <span className="opts">{options.map((o) => <button key={o} type="button" onClick={() => { void E.type(o); input.current?.focus(); }}><u>{caps(o)[0]}</u>{o.slice(1)}</button>)}</span>}
            <input id="command" ref={input} value={text} autoComplete="off" autoCorrect="off" autoCapitalize="off" spellCheck={false} placeholder={ask ? "" : "Type a command"} onChange={(e) => { setText(e.target.value); setPicked(0); }}
              onKeyDown={(e) => {
                // A space sends, as Enter does; after an equals sign it is part of a formula.
                if (e.key === " " && !text.includes("=")) { e.preventDefault(); e.currentTarget.form!.requestSubmit(); }
                else if (e.key === "Tab" && found.length) { e.preventDefault(); setText(found[picked].id); }
                else if (e.key === "ArrowUp" || e.key === "ArrowDown") { e.preventDefault(); const d = e.key === "ArrowUp" ? -1 : 1; if (found.length) return setPicked((picked + d + found.length) % found.length); const n = c.past < 0 ? c.history.length : c.past; c.past = Math.max(0, Math.min(c.history.length, n + d)); setText(c.history[c.past] ?? ""); }
              }} />
          </form>
          <div className="status"><span ref={coords} className="coords">0, 0</span><i />{STATUS.map(([k, l, key, about]) => <Tooltip key={k} content={about} shortcut={key}><button aria-pressed={E.modes[k]} onClick={() => toggle(k)}>{l}</button></Tooltip>)}<i /><Tooltip content="Zoom to everything" shortcut="⌘0"><IconButton icon={svg("M4 9V4h5M15 4h5v5M20 15v5h-5M9 20H4v-5")} label="Zoom to everything" size="sm" onClick={fit} /></Tooltip></div>
        </div>
      </div>
    </div>
  );
}
