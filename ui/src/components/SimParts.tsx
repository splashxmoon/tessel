import { useEffect, useRef, type ReactNode } from "react";
import { Button } from "@/components/ui/button";
import { short, ticks } from "@/lib/flowmath";
import "../flow.css";
import "../sim.css";
import { Icons } from "./icons";

/** The pieces the Simulate panels are made of. */

export const force = (n: number) => {
  const a = Math.abs(n);
  const [k, unit, d] = a >= 1 ? [1, "N", 2] : a >= 0.001 ? [1000, "mN", a >= 0.01 ? 0 : 1] : [1e6, "µN", 0];
  return { value: n * (k as number), unit: unit as string, digits: d as number };
};
export const said = (n: number) => { if (!n) return "0 N"; const f = force(n); return `${f.value.toFixed(f.digits).replace("-", "−")} ${f.unit}`; };
/** A force as the weight of something in the hand. */
export const weight = (n: number, unit = "mm") => {
  if (unit === "in") return `${+(Math.abs(n) / 4.4482).toPrecision(2)} lb`;
  const g = (Math.abs(n) / 9.81) * 1000;
  return g >= 1000 ? `${(g / 1000).toFixed(1)} kg` : g >= 10 ? `${g.toFixed(0)} g` : g >= 0.1 ? `${g.toFixed(1)} g` : "less than 0.1 g";
};

export function Field({ label, hint, children }: { label: string; hint?: string; children: ReactNode }) {
  return <div className="field"><span className="field-name" aria-hidden="true">{label}</span>{children}{hint && <p className="note small">{hint}</p>}</div>;
}
export function Notice({ level, children, action }: { level: "warn" | "bad"; children: ReactNode; action?: ReactNode }) {
  return <div className="notice" data-level={level} role={level === "bad" ? "alert" : undefined}>{Icons.warn}<p>{children}</p>{action}</div>;
}

/** A figure the run cannot support: the word and the reason, never the number. */
export function Withheld({ what, why }: { what: string; why: string }) {
  return <div className="withheld"><b>{what} withheld</b><p>{why[0].toUpperCase() + why.slice(1)}{/[.!?]$/.test(why) ? "" : "."}</p></div>;
}

/** A run at work: how far it is, about how long is left, and the way to stop it. */
export function Running({ title, progress, since, onStop, children }: { title: string; progress: number; since: number; onStop?: () => void; children?: ReactNode }) {
  const gone = (Date.now() - since) / 1000, left = progress > 0.08 && gone > 3 ? (gone / progress) * (1 - progress) : null, pct = Math.round(progress * 100);
  return (
    <div className="running">
      <p><strong>{title}</strong><span>{pct}%{left !== null && `, ${left < 60 ? `about ${Math.max(5, Math.ceil(left / 5) * 5)} s` : `about ${Math.ceil(left / 60)} min`} left`}</span></p>
      <div className="bar" role="progressbar" aria-label={title} aria-valuemin={0} aria-valuemax={100} aria-valuenow={pct}><i style={{ width: `${progress * 100}%` }} /></div>
      {children}
      {onStop && <Button variant="secondary" size="sm" icon={Icons.stop} onClick={onStop}>Stop</Button>}
    </div>
  );
}

export type Line = { name: string; points: [number, number][]; dots?: boolean; /** Which of the three looks, when not its place in the list. */ look?: number };
/** A small chart with marked axes. Lines are named at their ends, not by colour alone. */
export function Chart({ lines, x, y, mark, zero, now }: { lines: Line[]; x: string; y: string; /** A level worth a dashed line. */ mark?: number; /** Keep nought in sight. */ zero?: boolean; /** Where "now" is along x: heard as it moves, and drawn without React. */ now?: { at: () => number; watch: (f: () => void) => () => void } }) {
  const hand = useRef<SVGPathElement>(null), placeHand = useRef<(() => void) | null>(null);
  useEffect(() => { placeHand.current?.(); return now?.watch(() => placeHand.current?.()); }, [now]);
  const all = lines.flatMap((l) => l.points).filter((p) => Number.isFinite(p[0]) && Number.isFinite(p[1]));
  if (all.length < 2) return null;
  const W = 300, H = 180, L = 40, R = 12 + (lines.length > 1 && lines.some((l) => l.name) ? 22 : 0), T = 18, B = 32;
  const xs = all.map((p) => p[0]), ys = all.map((p) => p[1]).concat(mark ?? [], zero ? 0 : []);
  let [x0, x1, y0, y1] = [Math.min(...xs), Math.max(...xs), Math.min(...ys), Math.max(...ys)];
  if (x1 === x0) { x0 -= 1; x1 += 1; }
  const pad = (y1 - y0 || Math.abs(y1) || 1) * 0.08;
  y0 -= pad; y1 += pad;
  const px = (v: number) => L + ((v - x0) / (x1 - x0)) * (W - L - R), py = (v: number) => H - B - ((v - y0) / (y1 - y0)) * (H - T - B);
  placeHand.current = now ? () => hand.current?.setAttribute("transform", `translate(${px(Math.min(x1, Math.max(x0, now.at()))).toFixed(1)} 0)`) : null;
  const tx = ticks(x0, x1, 5), ty = ticks(y0, y1, 4);
  return (
    <figure className="chart">
      <svg viewBox={`0 0 ${W} ${H}`} role="img" aria-label={`${y} against ${x}. ${lines.map((l) => `${l.name}: ${l.points.map((p) => `${short(p[1])} at ${short(p[0])}`).slice(0, 12).join(", ")}`).join(". ")}`}>
        {ty.map((v) => <g key={v}><path className="chart-grid" d={`M${L} ${py(v)}H${W - R}`} /><text className="chart-tick" x={L - 5} y={py(v) + 3} textAnchor="end">{short(v, y1 - y0)}</text></g>)}
        {tx.map((v) => <g key={v}><path className="chart-grid" d={`M${px(v)} ${H - B}v4`} /><text className="chart-tick" x={px(v)} y={H - B + 14} textAnchor="middle">{short(v, x1 - x0)}</text></g>)}
        {y0 < 0 && y1 > 0 && <path className="chart-zero" d={`M${L} ${py(0)}H${W - R}`} />}
        {mark !== undefined && <path className="chart-mark" d={`M${L} ${py(mark)}H${W - R}`} />}
        {now && <path ref={hand} className="chart-now" d={`M0 ${T}V${H - B}`} transform={`translate(${px(Math.min(x1, Math.max(x0, now.at())))} 0)`} />}
        <text className="chart-name" x={(L + W - R) / 2} y={H - 3} textAnchor="middle">{x}</text>
        <text className="chart-name" x={2} y={8}>{y}</text>
        {lines.map((l, i) => {
          const p = l.points.filter((q) => Number.isFinite(q[0]) && Number.isFinite(q[1]));
          if (!p.length) return null;
          const end = p[p.length - 1];
          return (
            <g key={l.name || i} className={`chart-line s${l.look ?? i % 3}`}>
              <path d={p.map((q, k) => `${k ? "L" : "M"}${px(q[0]).toFixed(1)} ${py(q[1]).toFixed(1)}`).join("")} />
              {l.dots && p.map((q) => <circle key={q[0]} cx={px(q[0])} cy={py(q[1])} r={2.6}><title>{`${short(q[1])} at ${short(q[0])}`}</title></circle>)}
              {lines.length > 1 && l.name && <text x={px(end[0]) + 4} y={py(end[1]) + 3}>{l.name}</text>}
            </g>
          );
        })}
      </svg>
    </figure>
  );
}
