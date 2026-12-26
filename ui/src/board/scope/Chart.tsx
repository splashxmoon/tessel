import { useEffect, useLayoutEffect, useMemo, useRef, useState, type KeyboardEvent, type PointerEvent } from "react";
import { eng, marks, points, value } from "./measure";

export type Curve = { key: string; name: string; y: number[]; /** Its colour, 0 to 5: kept by the curve, not its place. */ slot: number };
/** Curves of one unit, on one axis of their own. */
export type Band = { title: string; unit: string; curves: Curve[]; log?: boolean };
type Props = { at: number[]; unit: string; log?: boolean; bands: Band[]; cursors: [number, number] | null; onCursors: (c: [number, number] | null) => void; label: string };

const L = 64, R = 24, T = 20, FOOT = 24;

/** Curves over one shared line of time or frequency. Drag to zoom, double click for all of it, and two cursors to measure between. */
export function Chart({ at, unit, log, bands, cursors, onCursors, label }: Props) {
  const box = useRef<HTMLDivElement>(null), [size, setSize] = useState<[number, number]>([600, 300]);
  const [view, setView] = useState<[number, number] | null>(null), [over, setOver] = useState<number | null>(null), [pull, setPull] = useState<{ from: number; to: number } | null>(null);
  const held = useRef<0 | 1 | "zoom" | null>(null);
  useLayoutEffect(() => { const e = box.current!, fit = () => setSize([e.clientWidth, e.clientHeight]), o = new ResizeObserver(fit); fit(); o.observe(e); return () => o.disconnect(); }, []);
  const first = at[0] ?? 0, last = at[at.length - 1] ?? 1;
  // Another run may be shorter or longer: what was zoomed to is then gone.
  useEffect(() => setView(null), [log, unit, first, last]);
  const [x0, x1] = view ?? [first, last > first ? last : first + 1], [W, H] = size, wide = Math.max(10, W - L - R);
  const f = (v: number) => (log ? Math.log10(Math.max(v, 1e-300)) : v), g = (v: number) => (log ? 10 ** v : v);
  const px = (x: number) => L + ((f(x) - f(x0)) / (f(x1) - f(x0))) * wide, ux = (p: number) => g(f(x0) + ((Math.min(W - R, Math.max(L, p)) - L) / wide) * (f(x1) - f(x0)));
  const each = (H - FOOT) / Math.max(1, bands.length);

  const drawn = useMemo(() => bands.map((b, i) => {
    const lines = b.curves.map((c) => ({ ...c, p: points(at, c.y, px, x0, x1, wide) }));
    let lo = Infinity, hi = -Infinity;
    for (const l of lines) for (const [x, y] of l.p) if (x >= x0 && x <= x1 && Number.isFinite(y)) { lo = Math.min(lo, y); hi = Math.max(hi, y); }
    if (!(hi >= lo)) { lo = 0; hi = 1; }
    // A curve flat but for rounding is drawn flat, with nought in sight.
    if (hi - lo < 1e-5 * Math.max(Math.abs(hi), Math.abs(lo))) { const m = (hi + lo) / 2; lo = Math.min(0, m); hi = Math.max(0, m); }
    const lg = !!b.log && lo > 0, pad = lg ? 0 : (hi - lo || 1) * 0.07, [y0, y1] = lg ? [lo / 1.2, hi * 1.2] : [lo - pad, hi + pad];
    const top = i * each + T, tall = Math.max(10, each - T - 8), h = (v: number) => (lg ? Math.log10(Math.max(v, 1e-300)) : v);
    const py = (v: number) => top + (1 - (h(v) - h(y0)) / (h(y1) - h(y0))) * tall;
    const paths = lines.map((l) => ({ ...l, d: l.p.map(([x, y], k) => `${k ? "L" : "M"}${px(x).toFixed(1)} ${py(y).toFixed(1)}`).join("") }));
    // Names at the right end, moved apart where they would lie on each other.
    const names = b.curves.length > 1 && b.curves.length < 5 ? paths.map((l) => ({ name: l.name, slot: l.slot, y: py(value(at, l.y, x1) ?? 0) - 6 })).sort((a, c) => a.y - c.y) : [];
    for (let k = 1; k < names.length; k++) names[k].y = Math.max(names[k].y, names[k - 1].y + 13);
    const past = names.length ? names[names.length - 1].y - (top + tall - 2) : 0; if (past > 0) for (const n of names) n.y -= past;
    for (const n of names) n.y = Math.max(n.y, top + 9);
    return { ...b, top, tall, py, paths, names, ticks: marks(y0, y1, Math.max(2, Math.floor(tall / 38)), lg, b.unit === "°") };
  }), [at, bands, x0, x1, W, H, log]); // eslint-disable-line react-hooks/exhaustive-deps

  const where = (e: PointerEvent) => e.clientX - box.current!.getBoundingClientRect().left;
  const down = (e: PointerEvent<HTMLDivElement>) => {
    if (e.button) return;
    const p = where(e), near = cursors?.map((c) => Math.abs(px(c) - p)) ?? [];
    const k = near.length && Math.min(...near) < 8 ? (near[0] <= near[1] ? 0 : 1) : null;
    held.current = k ?? "zoom"; if (k === null) setPull({ from: p, to: p });
    try { e.currentTarget.setPointerCapture(e.pointerId); } catch { /* the pointer is gone already */ }
  };
  const move = (e: PointerEvent<HTMLDivElement>) => {
    const p = where(e), k = held.current;
    setOver(p >= L && p <= W - R ? p : null);
    if (k === "zoom") setPull((z) => z && { ...z, to: p });
    else if (k !== null && cursors) { const c: [number, number] = [...cursors]; c[k] = ux(p); onCursors(c); }
  };
  const up = () => {
    if (held.current === "zoom" && pull && Math.abs(pull.to - pull.from) > 6) { const a = ux(Math.min(pull.from, pull.to)), b = ux(Math.max(pull.from, pull.to)); if (b > a) setView([a, b]); }
    held.current = null; setPull(null);
  };
  /** Around the pointer, so what is under it stays there. */
  const zoom = (by: number, p = L + wide / 2) => {
    const m = f(ux(p)), a = Math.max(f(first), m - (m - f(x0)) * by), b = Math.min(f(last), m + (f(x1) - m) * by);
    if (b - a > (f(last) - f(first)) * 1e-6) setView(by > 1 && a <= f(first) && b >= f(last) ? null : [g(a), g(b)]);
  };
  const slide = (by: number) => { const w = f(x1) - f(x0), a = Math.min(f(last) - w, Math.max(f(first), f(x0) + by * w)); if (view) setView([g(a), g(a + w)]); };
  const wheel = useRef<(e: WheelEvent) => void>(() => {});
  wheel.current = (e) => { e.preventDefault(); if (Math.abs(e.deltaX) > Math.abs(e.deltaY)) slide(e.deltaX / wide); else zoom(Math.exp(Math.max(-50, Math.min(50, e.deltaY)) * 0.006), e.clientX - box.current!.getBoundingClientRect().left); };
  useEffect(() => { const e = box.current!, h = (v: WheelEvent) => wheel.current(v); e.addEventListener("wheel", h, { passive: false }); return () => e.removeEventListener("wheel", h); }, []);
  const key = (e: KeyboardEvent) => {
    if (e.key === "+" || e.key === "=") zoom(0.6); else if (e.key === "-") zoom(1 / 0.6); else if (e.key === "0") setView(null); else if (e.key === "ArrowLeft") slide(-0.2); else if (e.key === "ArrowRight") slide(0.2); else return;
    e.preventDefault();
  };
  const nudge = (k: 0 | 1) => (e: KeyboardEvent) => {
    const d = { ArrowLeft: -1, ArrowRight: 1 }[e.key]; if (!d || !cursors) return;
    e.preventDefault(); e.stopPropagation();
    const c: [number, number] = [...cursors]; c[k] = Math.min(last, Math.max(first, ux(px(c[k]) + d * (e.shiftKey ? 10 : 1)))); onCursors(c);
  };
  const xOver = over === null ? null : ux(over), xt = marks(x0, x1, Math.max(2, Math.floor(wide / 90)), log), flip = over !== null && over > W * 0.6;
  // Where a mark differs from the next only far behind the point, it needs more figures.
  const figures = log ? 3 : Math.min(9, Math.max(3, Math.ceil(Math.log10(Math.max(Math.abs(x0), Math.abs(x1)) / ((x1 - x0) / 5 || 1))) + 2));
  return (
    <div ref={box} className="scope-chart" data-hold={pull ? "zoom" : undefined} role="group" aria-label={`${label}. Plus and minus zoom, 0 shows all.`} tabIndex={0} onKeyDown={key} onPointerDown={down} onPointerMove={move} onPointerUp={up} onPointerCancel={up} onPointerLeave={() => setOver(null)} onDoubleClick={() => setView(null)}>
      <svg width={W} height={H} aria-hidden="true">
        <defs><clipPath id="scope-clip"><rect x={L} y={0} width={wide} height={H} /></clipPath></defs>
        {xt.map((x) => <g key={x}><path className="scope-grid" d={`M${px(x)} ${T}V${H - FOOT}`} /><text x={px(x)} y={H - 7} textAnchor="middle">{eng(x, unit, figures)}</text></g>)}
        {drawn.map((b) => (
          <g key={b.title}>
            {b.ticks.map((v) => <g key={v}><path className={v === 0 ? "scope-zero" : "scope-grid"} d={`M${L} ${b.py(v)}H${W - R}`} /><text x={L - 7} y={b.py(v) + 3.5} textAnchor="end">{eng(v, b.unit, 3)}</text></g>)}
            <text className="scope-title" x={L} y={b.top - 7}>{b.title}</text>
            <g clipPath="url(#scope-clip)">{b.paths.map((l) => <path key={l.key} className="scope-line" data-slot={l.slot} d={l.d} />)}</g>
            {b.names.map((n) => <text key={n.name} className="scope-name" x={W - R - 5} y={n.y} textAnchor="end">{n.name}</text>)}
            {xOver !== null && !pull && b.paths.map((l) => { const v = value(at, l.y, xOver); return v !== null && Number.isFinite(v) && <circle key={l.key} className="scope-dot" data-slot={l.slot} cx={over!} cy={b.py(v)} r={4} />; })}
          </g>
        ))}
        {pull && <rect className="scope-pull" x={Math.min(pull.from, pull.to)} y={T} width={Math.abs(pull.to - pull.from)} height={H - T - FOOT} />}
        {over !== null && !pull && <path className="scope-over" d={`M${over} ${T}V${H - FOOT}`} />}
      </svg>
      {cursors?.map((c, k) => c >= x0 && c <= x1 && (
        <div key={k} className="scope-cursor" style={{ left: px(c), top: T - 4, bottom: FOOT }} role="slider" tabIndex={0} aria-label={`Cursor ${k + 1}`} aria-valuemin={first} aria-valuemax={last} aria-valuenow={c} aria-valuetext={eng(c, unit)} onKeyDown={nudge(k as 0 | 1)}><b>{k + 1}</b></div>
      ))}
      {xOver !== null && !pull && held.current === null && (
        <dl className="scope-tip" style={flip ? { right: W - over! + 12 } : { left: over! + 12 }}>
          <div><dt>{eng(xOver, unit, 5)}</dt></div>
          {bands.flatMap((b) => b.curves.map((c) => <div key={c.key}><dt><i data-slot={c.slot} />{c.name}</dt><dd>{eng(value(at, c.y, xOver), b.unit)}</dd></div>))}
        </dl>
      )}
    </div>
  );
}
