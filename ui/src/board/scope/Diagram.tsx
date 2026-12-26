import { useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { ask, type Design, type P, type Part, type Pick, type Symbol } from "../types";
import { arrange } from "../schematic/auto.ts";
import { Book } from "../schematic/symbols.ts";
import { agree } from "../schematic/wiring.ts";
import { isGround } from "./circuit";

type Props = {
  design: Design; pick: Pick;
  /** The colour a net is shown in, by name. */ slots: Record<string, number>;
  /** What is written on nets and on parts. */ nets: Record<string, string>; parts: Record<number, { text: string; bad: boolean }>;
  trouble: { parts: number[]; nets: string[] };
  onNet: (net: string) => void; onPart: (id: number) => void;
};
type Drawn = { part: Part; lines: P[][]; circles: [P, number][]; pins: { pin: string; at: P }[]; box: [number, number, number, number] };

/** A mirror first, then the turn, then the place; y goes down on the screen. */
function put(s: NonNullable<Part["symbol"]>, [x, y]: P): P {
  const a = s.mirror ? -x : x, t = (((Math.round(s.turn / 90) % 4) + 4) % 4), [u, v] = t === 0 ? [a, y] : t === 1 ? [-y, a] : t === 2 ? [-a, -y] : [y, -a];
  return [u + s.at[0], -(v + s.at[1])];
}
const line = (l: P[]) => l.map((p, i) => `${i ? "L" : "M"}${p[0].toFixed(2)} ${p[1].toFixed(2)}`).join("");

/** The diagram to read from: click a net to show its volts as a curve, or a part to choose it. */
export function Diagram({ design: given, pick, slots, nets, parts, trouble, onNet, onPart }: Props) {
  const [symbols, setSymbols] = useState<Record<string, Symbol>>({}), [sheet, setSheet] = useState(0), box = useRef<HTMLDivElement>(null), [size, setSize] = useState<[number, number]>([600, 300]);
  const kinds = [...new Set(given.parts.map((p) => p.kind))].sort().join();
  useEffect(() => { let on = true; ask<{ symbols: Symbol[] }>("library", "symbols", given, { kinds: kinds.split(",") }).then((r) => on && setSymbols(Object.fromEntries(r.symbols.map((s) => [s.kind, s]))), () => {}); return () => { on = false; }; }, [kinds]); // eslint-disable-line react-hooks/exhaustive-deps
  useLayoutEffect(() => { const e = box.current; if (!e) return; const fit = () => setSize([e.clientWidth, e.clientHeight]), o = new ResizeObserver(fit); fit(); o.observe(e); return () => o.disconnect(); }, []);
  // Parts without a place yet stand where the diagram page would put them.
  const design = useMemo(() => { const l = Object.values(symbols); if (!l.length) return given; const book = new Book(l); book.with(given); return arrange(agree(given, book), book); }, [given, symbols]);
  const at = Math.min(sheet, Math.max(0, design.sheets.length - 1)), page = design.sheets[at];

  const drawn = useMemo<Drawn[]>(() => design.parts.filter((p) => p.symbol && p.symbol.sheet === at && p.kind !== "sim_source").map((part) => {
    const s = part.symbol!, k = symbols[part.kind], lines = (k?.lines ?? [[[-5, -4], [5, -4], [5, 4], [-5, 4], [-5, -4]] as P[]]).map((l) => l.map((p) => put(s, p)));
    const circles = (k?.circles ?? []).map(([c, r]): [P, number] => [put(s, c), r]), pins = (k?.pins ?? []).map((q) => ({ pin: q.pin, at: put(s, q.at) }));
    const all = [...lines.flat(), ...pins.map((p) => p.at), ...circles.flatMap(([c, r]): P[] => [[c[0] - r, c[1] - r], [c[0] + r, c[1] + r]])];
    return { part, lines, circles, pins, box: [Math.min(...all.map((p) => p[0])), Math.min(...all.map((p) => p[1])), Math.max(...all.map((p) => p[0])), Math.max(...all.map((p) => p[1]))] };
  }), [design.parts, symbols, at]);
  const wires = useMemo(() => (page?.wires ?? []).filter((w) => w.path.length > 1).map((w) => ({ net: w.net, path: w.path.map(([x, y]): P => [x, -y]) })), [page]);
  const labels = (page?.labels ?? []).map((l) => ({ text: l.text, at: [l.at[0], -l.at[1]] as P }));

  /** One place for the volts of each net: its longest wire, or else a label or a pin. */
  const tags = useMemo(() => {
    const best = new Map<string, { at: P; long: number }>(), offer = (net: string, p: P, long: number) => { if (net && long > (best.get(net)?.long ?? -1)) best.set(net, { at: p, long }); };
    for (const w of wires) for (let i = 1; i < w.path.length; i++) { const [a, b] = [w.path[i - 1], w.path[i]], flat = Math.abs(a[1] - b[1]) < 0.01; offer(w.net, [(a[0] + b[0]) / 2, (a[1] + b[1]) / 2], Math.hypot(a[0] - b[0], a[1] - b[1]) * (flat ? 2 : 1)); }
    for (const l of labels) offer(l.text, l.at, 0.5);
    for (const d of drawn) for (const q of d.pins) offer(design.nets.find((n) => n.pins.some((x) => x.part === d.part.id && x.pin === q.pin))?.name ?? "", q.at, 0.1);
    return best;
  }, [wires, page, drawn, design.nets]); // eslint-disable-line react-hooks/exhaustive-deps

  if (!drawn.length) return <div ref={box} className="scope-diagram scope-none"><p className="note">Nothing is drawn on the diagram yet. You can still choose nets and parts in the panel.</p></div>;
  const xs = [...drawn.flatMap((d) => [d.box[0], d.box[2] + Math.max(6, 0.95 * Math.max(d.part.name.length + d.part.value.length + 1, parts[d.part.id]?.text.length ?? 0))]), ...wires.flatMap((w) => w.path.map((p) => p[0])), ...labels.flatMap((l) => [l.at[0] - 3, l.at[0] + 3])], ys = [...drawn.flatMap((d) => [d.box[1] - 3, d.box[3] + 3]), ...wires.flatMap((w) => w.path.map((p) => p[1])), ...labels.flatMap((l) => [l.at[1] - 3, l.at[1] + 3])];
  const x0 = Math.min(...xs) - 3, y0 = Math.min(...ys) - 3, w = Math.max(...xs) + 3 - x0, h = Math.max(...ys) + 3 - y0;
  // Never larger than twelve pixels to a millimetre, and letters that stay readable when it is small.
  const scale = Math.min(12, size[0] / w, size[1] / h), T = Math.max(1.6, 10.5 / scale);
  const press = (f: () => void) => ({ role: "button", tabIndex: 0, onClick: f, onKeyDown: (e: React.KeyboardEvent) => { if (e.key === "Enter" || e.key === " ") { e.preventDefault(); f(); } } });
  return (
    <div ref={box} className="scope-diagram">
      <svg width="100%" height="100%" viewBox={`${x0 - (size[0] / scale - w) / 2} ${y0 - (size[1] / scale - h) / 2} ${size[0] / scale} ${size[1] / scale}`} style={{ fontSize: T }}>
        {[...tags].map(([net]) => {
          const mine = wires.filter((v) => v.net === net), ends = labels.filter((l) => l.text === net), ground = isGround(net);
          return (
            <g key={net} className="scope-net" data-slot={slots[net]} data-pick={pick.nets.includes(net) || undefined} data-bad={trouble.nets.includes(net) || undefined} aria-pressed={net in slots} aria-label={`Net ${net}${nets[net] ? `, ${nets[net]}` : ""}`} {...(ground ? {} : press(() => onNet(net)))}>
              {mine.map((v, i) => <g key={i}><path className="hit" d={line(v.path)} /><path className="wire" d={line(v.path)} /></g>)}
              {ends.map((l, i) => ground ? <path key={i} className="wire" d={`M${l.at[0]} ${l.at[1]}v1.3M${l.at[0] - 1.6} ${l.at[1] + 1.3}h3.2M${l.at[0] - 1} ${l.at[1] + 2}h2M${l.at[0] - 0.4} ${l.at[1] + 2.7}h.8`} /> : <text key={i} x={l.at[0]} y={l.at[1] - 0.6} textAnchor="middle">{l.text}</text>)}
            </g>
          );
        })}
        {drawn.map((d) => {
          const note = parts[d.part.id], x = d.box[2] + 0.6, tall = d.pins.some((p) => Math.abs(p.at[1] - d.box[1]) < 0.01 || Math.abs(p.at[1] - d.box[3]) < 0.01) && d.box[3] - d.box[1] > d.box[2] - d.box[0];
          const [tx, ty, anchor] = tall ? [x, (d.box[1] + d.box[3]) / 2 - T * 0.4, "start" as const] : [(d.box[0] + d.box[2]) / 2, d.box[1] - T * 0.5, "middle" as const], below = tall ? ty + T * 1.2 : d.box[3] + T * 1.2;
          return (
            <g key={d.part.id} className="scope-part" data-pick={pick.parts.includes(d.part.id) || undefined} data-bad={trouble.parts.includes(d.part.id) || note?.bad || undefined} aria-pressed={pick.parts.includes(d.part.id)} aria-label={`${d.part.name} ${d.part.value}${note ? `, ${note.text}` : ""}`} {...press(() => onPart(d.part.id))}>
              <rect className="hit" x={d.box[0] - 0.5} y={d.box[1] - 0.5} width={d.box[2] - d.box[0] + 1} height={d.box[3] - d.box[1] + 1} />
              {d.lines.map((l, i) => <path key={i} d={line(l)} />)}
              {d.circles.map(([c, r], i) => <circle key={i} cx={c[0]} cy={c[1]} r={r} />)}
              <text x={tx} y={ty} textAnchor={anchor}>{d.part.name}<tspan className="quiet"> {d.part.value}</tspan></text>
              {note && <text className="scope-note" x={tx} y={below} textAnchor={anchor}>{note.text}</text>}
            </g>
          );
        })}
        {[...tags].map(([net, t]) => nets[net] && !isGround(net) && <g key={net} className="scope-tag" transform={`translate(${t.at[0]} ${t.at[1] + (t.long > 0.5 ? 0 : T)})`}><rect x={-nets[net].length * T * 0.31 - T * 0.3} y={-T * 0.75} width={nets[net].length * T * 0.62 + T * 0.6} height={T * 1.5} rx={T * 0.35} /><text y={T * 0.36} textAnchor="middle">{nets[net]}</text></g>)}
      </svg>
      {design.sheets.length > 1 && <div className="scope-sheets" role="tablist" aria-label="Sheets">{design.sheets.map((s, i) => <button key={i} role="tab" aria-selected={i === at} onClick={() => setSheet(i)}>{s.name || `Sheet ${i + 1}`}</button>)}</div>}
    </div>
  );
}
