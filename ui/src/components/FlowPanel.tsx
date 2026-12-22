import { Button } from "@/components/ui/button";
import { NumberTicker } from "@/components/ui/number-ticker";
import { SegmentedControl } from "@/components/ui/segmented-control";
import { Select } from "@/components/ui/select";
import { Switch } from "@/components/ui/switch";
import type { Poll, Prefs } from "@/lib/api";
import { Icons } from "./icons";
import { Section } from "./Section";
import { Slider } from "./Slider";

export type Flags = { streams: boolean; plane: boolean; pressure: boolean };
export type Run = { cd: number; drag: number; lift: number; what: string; at: number };
type Props = {
  runs: Run[];
  onForget: () => void;
  prefs: Prefs;
  setPrefs: (p: Partial<Prefs>) => void;
  flow: Poll["flow"] | null;
  stale: boolean;
  busy: boolean;
  flags: Flags;
  setFlags: (f: Flags) => void;
  plane: number;
  setPlane: (n: number) => void;
  onRun: () => void;
  onStop: () => void;
  onImprove: () => void;
};

const force = (n: number) => {
  const a = Math.abs(n);
  const [k, unit, d] = a >= 1 ? [1, "N", 2] : a >= 0.001 ? [1000, "mN", a >= 0.1 ? 0 : 1] : [1e6, "µN", 0];
  return { value: n * (k as number), unit: unit as string, digits: d as number };
};

function Force({ label, n, sub }: { label: string; n: number; sub: string }) {
  const f = force(n);
  return <div><b><NumberTicker value={f.value} format={{ maximumFractionDigits: f.digits }} /> {f.unit}</b><span>{label}, {sub}</span></div>;
}

/** The drag settling while the tunnel runs. */
function Trace({ points }: { points: [number, number][] }) {
  // The first moments are the fan starting, not the shape.
  const p = points.filter((q) => q[0] > 0.4 && Number.isFinite(q[1]));
  if (p.length < 3) return null;
  const sorted = p.slice(Math.floor(p.length / 4)).map((q) => q[1]).sort((a, b) => a - b);
  const lo = Math.min(0, sorted[0]), hi = Math.max(sorted[sorted.length - 1] * 1.25, 0.05);
  const w = 280, h = 64, x1 = p[p.length - 1][0], x0 = p[0][0];
  const d = p.map((q, i) => `${i ? "L" : "M"}${(((q[0] - x0) / (x1 - x0)) * w).toFixed(1)} ${(h - ((Math.min(hi, Math.max(lo, q[1])) - lo) / (hi - lo)) * h).toFixed(1)}`).join("");
  return (
    <figure className="trace">
      <svg viewBox={`0 0 ${w} ${h}`} preserveAspectRatio="none" role="img" aria-label={`Drag coefficient over time, now ${p[p.length - 1][1].toFixed(2)}`}><path d={d} vectorEffect="non-scaling-stroke" /></svg>
      <figcaption><span>Drag coefficient over time</span><b>{p[p.length - 1][1].toFixed(2)}</b></figcaption>
    </figure>
  );
}

export function FlowPanel({ runs, onForget, prefs, setPrefs, flow, stale, busy, flags, setFlags, plane, setPlane, onRun, onStop, onImprove }: Props) {
  const s = prefs.flow;
  const set = (v: Partial<typeof s>) => setPrefs({ flow: { ...s, ...v } });
  const r = flow?.report, run = !!flow?.running;
  return (
    <section className="panel side" aria-label="Airflow">
      <div className="panel-body">
        <Section id="tunnel" title="Wind tunnel">
        <Select label="The air goes" value={s.direction} onChange={(v) => set({ direction: v })}
          options={[["+x", "Left to right"], ["-x", "Right to left"], ["+y", "Front to back"], ["-y", "Back to front"], ["+z", "Upwards"], ["-z", "Downwards"]].map(([value, label]) => ({ value, label: `${label} (${value})` }))} />
        <SegmentedControl aria-label="Fluid" size="sm" fullWidth value={s.fluid} onChange={(v) => set({ fluid: v, speed: v === "water" ? Math.min(s.speed, 10) : s.speed })} options={[{ value: "air", label: "Air" }, { value: "water", label: "Water" }]} />
        <div className="group">
          <Slider label="Speed" unit="m/s" value={s.speed} min={0.5} max={s.fluid === "water" ? 10 : 80} step={0.5} onCommit={(v) => set({ speed: v })} />
        </div>
        <SegmentedControl aria-label="Detail" size="sm" fullWidth value={String(s.cells)} onChange={(v) => set({ cells: +v })} options={[{ value: "20", label: "Quick" }, { value: "32", label: "Normal" }, { value: "48", label: "Fine" }]} />
        <Switch size="sm" placement="end" label="Moving ground" description="For things that drive: the floor moves with the air" checked={s.ground} disabled={s.direction[1] === "z"} onChange={(e) => set({ ground: e.target.checked })} />
        </Section>
        {run
          ? <><div className="bar" role="progressbar" aria-valuenow={Math.round(flow!.progress * 100)}><i style={{ width: `${flow!.progress * 100}%` }} /></div><Button variant="secondary" onClick={onStop}>Stop</Button></>
          : <Button icon={Icons.wind} onClick={onRun} disabled={busy}>{r ? "Run again" : "Run wind tunnel"}</Button>}
        {flow?.error && !run && <p className="note bad" role="alert">{flow.error}</p>}
        {flow && <Trace points={flow.history} />}
        {r && !run && (
          <>
            {stale && <p className="note bad">The model changed after this run. Run it again for current numbers.</p>}
            <div className="stats">
              <Force label="Drag" n={r.drag_n} sub={`Cd ${r.cd.toFixed(2)}`} />
              <Force label="Lift" n={r.lift_n} sub={`Cl ${r.cl.toFixed(2)}`} />
            </div>
            <dl className="facts">
              <div><dt>Frontal area</dt><dd>{(r.frontal_area_mm2 / 100).toFixed(1)} cm²</dd></div>
              <div><dt>Reynolds number</dt><dd>{Math.round(r.reynolds).toLocaleString()}</dd></div>
              {Math.abs(r.reynolds_simulated / r.reynolds - 1) > 0.02 && <div><dt>Simulated at</dt><dd>{Math.round(r.reynolds_simulated).toLocaleString()}</dd></div>}
              <div><dt>Cells</dt><dd>{(r.grid[0] * r.grid[1] * r.grid[2] / 1e6).toFixed(1)} M at {r.cell_mm.toFixed(1)} mm</dd></div>
              <div><dt>Took</dt><dd>{r.seconds.toFixed(0)} s</dd></div>
            </dl>
            {r.notes.map((n) => <p key={n} className="note">{n}</p>)}
            <Button variant="secondary" icon={Icons.spark} onClick={onImprove}>Ask the agent to lower the drag</Button>
          </>
        )}
        {runs.length > 1 && (
          <Section id="runs" title="Runs compared" extra={<button className="link quiet" onClick={onForget}>Clear</button>}>
            <table className="runs">
              <thead><tr><th>Run</th><th>Cd</th><th>Drag</th><th>Change</th></tr></thead>
              <tbody>{runs.map((x, i) => {
                const f = force(x.drag), was = runs[i - 1], d = was && was.what === x.what && was.drag ? (x.drag / was.drag - 1) * 100 : null;
                return <tr key={x.at} title={x.what}><td>{i + 1}</td><td>{x.cd.toFixed(2)}</td><td>{f.value.toFixed(f.digits)} {f.unit}</td><td data-better={d !== null && d < -0.5 ? true : undefined} data-worse={d !== null && d > 0.5 ? true : undefined}>{d === null ? "" : `${d > 0 ? "+" : "−"}${Math.abs(d).toFixed(1)}%`}</td></tr>;
              }).reverse()}</tbody>
            </table>
            <p className="note">A change is only shown between runs with the same wind.</p>
          </Section>
        )}
        {!!flow?.field && (
          <>
            <Section id="flow-show" title="Show">
            <Switch size="sm" placement="end" label="Streamlines" checked={flags.streams} onChange={(e) => setFlags({ ...flags, streams: e.target.checked })} />
            <Switch size="sm" placement="end" label="Speed slice" checked={flags.plane} onChange={(e) => setFlags({ ...flags, plane: e.target.checked })} />
            {flags.plane && <Slider label="Slice position" unit="%" value={Math.round(plane * 100)} min={0} max={100} step={1} onLive={(v) => setPlane(v / 100)} onCommit={(v) => setPlane(v / 100)} />}
            <Switch size="sm" placement="end" label="Pressure on the surface" checked={flags.pressure} onChange={(e) => setFlags({ ...flags, pressure: e.target.checked })} />
            </Section>
          </>
        )}
      </div>
    </section>
  );
}
