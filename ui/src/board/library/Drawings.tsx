import type { Footprint, Symbol } from "../types";
import { footprintBox, inner, lettering, named, path, symbolBox, view } from "./draw";

/** A component as the diagram draws it. `plain` leaves out the writing, for a small one. */
export function SymbolDrawing({ symbol: s, plain }: { symbol: Symbol; plain?: boolean }) {
  const names = !plain && named(s);
  return (
    <svg className="lib-symbol" viewBox={view(symbolBox(s))} role={plain ? undefined : "img"} aria-hidden={plain} aria-label={plain ? undefined : `${s.label || s.kind} on the diagram`}>
      {s.lines.map((l, i) => <path key={i} d={path(l)} />)}
      {s.circles.map(([c, r], i) => <circle key={i} cx={c[0]} cy={-c[1]} r={r} />)}
      {!plain && s.pins.map((p) => <circle key={p.pin} className="end" cx={p.at[0]} cy={-p.at[1]} r={0.35} />)}
      {names && s.pins.map((p) => { const [x, y] = inner(s, p.at), right = p.turn === 0; return <text key={p.pin} x={x + (right ? -0.6 : 0.6)} y={-y} dy="0.35em" textAnchor={right ? "end" : "start"}>{p.name}</text>; })}
      {names && s.pins.map((p) => { const [x] = inner(s, p.at); return <text key={p.pin} className="number" x={(x + p.at[0]) / 2} y={-p.at[1] - 0.35} textAnchor="middle">{p.pin}</text>; })}
    </svg>
  );
}

/** A footprint from the front: copper, holes, what is printed, and the room it needs. */
export function FootprintDrawing({ footprint: f }: { footprint: Footprint }) {
  const box = footprintBox(f), [w, d] = f.body;
  return (
    <svg className="lib-land" viewBox={view(box)} role="img" aria-label={`${f.name} on the board`}>
      <rect className="body" x={-w / 2} y={-d / 2} width={w} height={d} />
      <path className="court" d={`${path(f.court)}Z`} />
      {f.pads.map((p, i) => {
        const h = p.bare ? 0 : lettering(p.turn % 180 ? [p.size[1], p.size[0]] : p.size, p.pin.length, box), hole = p.slot ?? [p.drill, p.drill];
        return (
          <g key={i} transform={`translate(${p.at[0]} ${-p.at[1]})`}>
            <g transform={`rotate(${-p.turn})`}>
              {!p.bare && <rect className="pad" x={-p.size[0] / 2} y={-p.size[1] / 2} width={p.size[0]} height={p.size[1]} rx={p.round} />}
              {p.drill > 0 && <rect className="hole" x={-hole[0] / 2} y={-hole[1] / 2} width={hole[0]} height={hole[1]} rx={Math.min(...hole) / 2} />}
            </g>
            {h > 0 && p.drill === 0 && <text fontSize={h} dy="0.35em" textAnchor="middle">{p.pin}</text>}
          </g>
        );
      })}
      {f.silk.map((l, i) => <path key={i} className="silk" d={path(l)} />)}
    </svg>
  );
}
