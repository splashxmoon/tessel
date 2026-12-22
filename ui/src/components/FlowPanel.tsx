import { useEffect, useRef, useState, type ReactNode } from "react";
import { Button } from "@/components/ui/button";
import { NumberTicker } from "@/components/ui/number-ticker";
import { SegmentedControl } from "@/components/ui/segmented-control";
import { Select } from "@/components/ui/select";
import { Switch } from "@/components/ui/switch";
import type { FlowReport, FlowSettings, Poll, Prefs } from "@/lib/api";
import { Icons } from "./icons";
import { Section } from "./Section";
import { Slider } from "./Slider";

export type Flags = { streams: boolean; plane: boolean; pressure: boolean };
/** `label` is the version of the model that was tested, `area` its front in mm². */
export type Run = { cd: number; drag: number; lift: number; what: string; at: number; label?: string; area?: number };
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
  /** `over` changes the settings for this run. */
  onRun: (over?: Partial<FlowSettings>) => void;
  onStop: () => void;
  onImprove: () => void;
};

const WAYS = [["+x", "Left to right"], ["-x", "Right to left"], ["+y", "Front to back"], ["-y", "Back to front"], ["+z", "Upwards"], ["-z", "Downwards"]];
const DETAIL: [string, string, string][] = [["20", "Quick", "A few seconds, for a first look."], ["32", "Normal", "Under a minute for most parts. Good for comparing shapes."], ["48", "Fine", "A minute or more, for the closest figures."]];
const AIR: [number, string][] = [[3, "a light breeze"], [8, "an easy bike ride"], [14, "a fast bike ride"], [23, "driving in town"], [37, "driving on a motorway"], [60, "a racing car"], [85, "a small plane"], [105, "a Formula 1 car flat out"], [180, "a racing drone or a fast propeller tip"], [260, "an airliner cruising"], [Infinity, "the speed of sound"]];
/** The speed of sound in air at 15 °C, m/s. */
const SOUND = 340.3;
const WATER: [number, string][] = [[1, "a slow swim"], [2.5, "a fast swim"], [5, "a rowing boat"], [Infinity, "a motor boat"]];
/** Drag for its size, next to shapes people know. */
const SHAPES: [number, string][] = [[0.05, "Wing"], [0.3, "Car"], [0.55, "Ball"], [1.05, "Cube"]];
const FULL = 1.4;
const verdict = (cd: number) =>
  cd < 0.15 ? "Very slippery, close to a wing." : cd < 0.36 ? "Slippery, about like a modern car." : cd < 0.7 ? "In between, about like a ball or a van." : cd < 1.15 ? "Blunt, about like a cube." : "Very blunt. It catches the wind like a flat board.";

const force = (n: number) => {
  const a = Math.abs(n);
  const [k, unit, d] = a >= 1 ? [1, "N", 2] : a >= 0.001 ? [1000, "mN", a >= 0.01 ? 0 : 1] : [1e6, "µN", 0];
  return { value: n * (k as number), unit: unit as string, digits: d as number };
};
const said = (n: number) => { const f = force(n); return `${f.value.toFixed(f.digits).replace("-", "−")} ${f.unit}`; };
/** A force as the weight of something in the hand. */
const weight = (n: number) => {
  const g = (Math.abs(n) / 9.81) * 1000;
  return g >= 1000 ? `${(g / 1000).toFixed(1)} kg` : g >= 10 ? `${g.toFixed(0)} g` : g >= 0.1 ? `${g.toFixed(1)} g` : "less than 0.1 g";
};

function Field({ label, hint, children }: { label: string; hint?: string; children: ReactNode }) {
  return <div className="field"><span className="field-name" aria-hidden="true">{label}</span>{children}{hint && <p className="note small">{hint}</p>}</div>;
}
function Notice({ level, children, action }: { level: "warn" | "bad"; children: ReactNode; action?: ReactNode }) {
  return <div className="notice" data-level={level} role={level === "bad" ? "alert" : undefined}>{Icons.warn}<p>{children}</p>{action}</div>;
}

/** The drag settling while the tunnel runs. */
function Trace({ points, end }: { points: [number, number][]; end?: number }) {
  // The first moments are the fan starting, not the shape.
  const p = points.filter((q) => q[0] > 0.4 && Number.isFinite(q[1]));
  if (p.length < 3) return null;
  const sorted = p.slice(Math.floor(p.length / 4)).map((q) => q[1]).sort((a, b) => a - b);
  const lo = Math.min(0, sorted[0]), hi = Math.max(sorted[sorted.length - 1] * 1.25, 0.05);
  const w = 280, h = 48, x1 = p[p.length - 1][0], x0 = p[0][0], now = p[p.length - 1][1];
  const y = (v: number) => (h - ((Math.min(hi, Math.max(lo, v)) - lo) / (hi - lo)) * h).toFixed(1);
  const d = p.map((q, i) => `${i ? "L" : "M"}${(((q[0] - x0) / (x1 - x0)) * w).toFixed(1)} ${y(q[1])}`).join("");
  return (
    <figure className="trace">
      <svg viewBox={`0 0 ${w} ${h}`} preserveAspectRatio="none" role="img" aria-label={`Cd while the air settled, now ${now.toFixed(2)}`}>
        <path className="trace-base" d={`M0 ${y(0)}H${w}`} vectorEffect="non-scaling-stroke" />
        {end !== undefined && <path className="trace-end" d={`M0 ${y(end)}H${w}`} vectorEffect="non-scaling-stroke" />}
        <path d={d} vectorEffect="non-scaling-stroke" />
      </svg>
      <figcaption><span>{end === undefined ? "Cd so far" : "Cd while the air settled"}</span><b>{(end ?? now).toFixed(2)}</b></figcaption>
    </figure>
  );
}

function Scale({ cd }: { cd: number }) {
  const at = (v: number) => `${Math.min(100, Math.max(0, (v / FULL) * 100))}%`;
  return (
    <div className="cd" role="img" aria-label={`Cd ${cd.toFixed(2)}. A wing is about 0.05, a car 0.3, a ball 0.55 and a cube 1.05.`}>
      <div className="cd-bar"><i style={{ left: at(cd) }} /></div>
      <ul>{SHAPES.map(([v, l]) => <li key={l} style={{ left: at(v) }}>{l}</li>)}</ul>
    </div>
  );
}

function Result({ r, up }: { r: FlowReport; up: boolean }) {
  const f = force(r.drag_n), big = Math.abs(r.drag_n), none = (n: number) => Math.abs(n) < big * 0.02;
  // Up and down only mean something when the air does not itself go up or down.
  const lift = none(r.lift_n) ? "Hardly any" : `${said(Math.abs(r.lift_n))} ${up ? (r.lift_n > 0 ? "to the back" : "to the front") : r.lift_n > 0 ? "up" : "down"}`;
  return (
    <>
      <div className="pull">
        <b><NumberTicker value={f.value} format={{ maximumFractionDigits: f.digits }} /> {f.unit}</b>
        <p>of drag, like the weight of {weight(r.drag_n)}</p>
      </div>
      <div className="shape"><p><strong>Cd {r.cd.toFixed(2)}</strong> {verdict(r.cd)}</p><Scale cd={r.cd} />
        <p className="note small">Cd is how hard a shape is to push through the air for its size. Lower is better.</p></div>
      <dl className="facts">
        <div><dt>{up ? "Push across" : "Lift"}</dt><dd>{lift}</dd></div>
        {Math.abs(r.side_n) > big * 0.1 && <div><dt>Push to the side</dt><dd>{said(Math.abs(r.side_n))}</dd></div>}
        <div><dt>Steadiness</dt><dd data-good={r.settled || undefined} data-warn={!r.settled || undefined}>{r.settled ? "Settled" : "Still changing"}, ±{(r.unsteadiness * 100).toFixed(0)}%</dd></div>
      </dl>
    </>
  );
}

/** Two runs side by side: any earlier one, and the latest. */
function Compare({ runs }: { runs: Run[] }) {
  const [picked, setPicked] = useState<number | null>(null);
  const last = runs[runs.length - 1], was = runs.find((x) => x.at === picked && x !== last) ?? runs[runs.length - 2];
  const same = was.what === last.what, no = (x: Run) => runs.indexOf(x) + 1, most = Math.max(...runs.map((x) => x.cd), 0.01);
  const change = (a: number, b: number) => (Math.abs(a) > 1e-12 ? (b / a - 1) * 100 : null);
  const diff = (d: number | null, low = true) => d === null ? <td /> : Math.abs(d) < 0.5 ? <td>Same</td> : <td data-better={(low && d < 0) || undefined} data-worse={(low && d > 0) || undefined}>{d > 0 ? "+" : "−"}{Math.abs(d).toFixed(Math.abs(d) < 10 ? 1 : 0)}%</td>;
  const d = change(was.cd, last.cd);
  return (
    <>
      <p className="verdict">{d === null || Math.abs(d) < 0.5 ? "The latest run has the same Cd." : <>The latest run has a <strong>{Math.abs(d).toFixed(0)}% {d < 0 ? "lower" : "higher"}</strong> Cd.</>}</p>
      <table className="runs">
        <thead><tr><td /><th scope="col">Run {no(was)}</th><th scope="col">Run {no(last)}</th><th scope="col">Change</th></tr></thead>
        <tbody>
          <tr><th scope="row">Cd</th><td>{was.cd.toFixed(2)}</td><td>{last.cd.toFixed(2)}</td>{diff(d)}</tr>
          <tr><th scope="row">Drag</th><td>{said(was.drag)}</td><td>{said(last.drag)}</td>{same ? diff(change(was.drag, last.drag)) : <td />}</tr>
          <tr><th scope="row">Lift</th><td>{said(was.lift)}</td><td>{said(last.lift)}</td><td /></tr>
          {was.area && last.area ? <tr><th scope="row">Front</th><td>{(was.area / 100).toFixed(1)} cm²</td><td>{(last.area / 100).toFixed(1)} cm²</td>{diff(change(was.area, last.area), false)}</tr> : null}
        </tbody>
      </table>
      {!same && <p className="note small">These runs had different wind, so compare the Cd and not the drag. Run {no(was)}: {was.what}. Run {no(last)}: {last.what}.</p>}
      <ol className="tries" aria-label="Pick the run to compare with the latest">
        {runs.map((x) => (
          <li key={x.at}><button aria-pressed={x === was} disabled={x === last} title={`${x.label ? `${x.label}. ` : ""}${x.what}`} onClick={() => setPicked(x.at)}>
            <span>{no(x)}</span><span className="tries-name">{x === last ? "Latest" : x.label ?? x.what}</span><i aria-hidden="true"><u style={{ width: `${Math.max(3, (Math.max(0, x.cd) / most) * 100)}%` }} /></i><b>{x.cd.toFixed(2)}</b>
          </button></li>
        )).reverse()}
      </ol>
    </>
  );
}

export function FlowPanel({ runs, onForget, prefs, setPrefs, flow, stale, busy, flags, setFlags, plane, setPlane, onRun, onStop, onImprove }: Props) {
  const s = prefs.flow;
  const set = (v: Partial<typeof s>) => setPrefs({ flow: { ...s, ...v } });
  const run = !!flow?.running, r = run ? null : flow?.report, any = run || !!r, up = s.direction[1] === "z";
  // Settings first; once there is something to look at they fold to one line, and open again on a click.
  const [setup, setSetup] = useState(!any);
  useEffect(() => { setSetup(!any); }, [any]);
  useEffect(() => { if (run) setSetup(false); }, [run]);
  const began = useRef(0);
  if (run && !began.current) began.current = Date.now();
  if (!run) began.current = 0;
  const gone = (Date.now() - began.current) / 1000, k = flow?.progress ?? 0, left = run && k > 0.08 && gone > 3 ? (gone / k) * (1 - k) : null;
  const way = WAYS.find(([v]) => v === s.direction)?.[1] ?? s.direction, detail = DETAIL.find(([v]) => v === String(s.cells));
  const pace = (s.fluid === "water" ? WATER : AIR).find(([v]) => s.speed < v)![1];
  const rough = !!r && r.reynolds_simulated / r.reynolds < 0.98;
  return (
    <section className="panel side" aria-label="Airflow">
      <div className="panel-body">
        <Section id="tunnel" title="Wind tunnel" open={setup} onOpen={setSetup}
          summary={`${s.fluid === "water" ? "Water" : "Air"} at ${s.speed} m/s, ${way.toLowerCase()}. ${detail?.[1] ?? `${s.cells} cells`} detail.`}>
          {!any && <p className="note">Put the model in moving air to see how hard it is pushed, and where.</p>}
          <Field label="Moves through"><SegmentedControl aria-label="Moves through" size="sm" fullWidth value={s.fluid} onChange={(v) => set({ fluid: v, speed: v === "water" ? Math.min(s.speed, 10) : s.speed })} options={[{ value: "air", label: "Air" }, { value: "water", label: "Water" }]} /></Field>
          <Select label={s.fluid === "water" ? "The water goes" : "The air goes"} value={s.direction} onChange={(v) => set({ direction: v })} options={WAYS.map(([value, label]) => ({ value, label: `${label} (${value})` }))} />
          <div className="field">
            <Slider label="Speed" unit="m/s" value={s.speed} min={0.5} max={s.fluid === "water" ? 10 : 340} step={0.5} onCommit={(v) => set({ speed: v })} />
            <p className="note small">{Math.round(s.speed * 3.6)} km/h, like {pace}{s.fluid === "air" && s.speed >= 34 && `. Mach ${(s.speed / SOUND).toFixed(2)}`}</p>
            {s.fluid === "air" && s.speed > 100 && <p className="note small">{s.speed / SOUND > 0.7 ? "Past Mach 0.7 shock waves form, which this tunnel does not model: compare shapes, but do not trust the forces." : "Above about Mach 0.3 air compresses, which this tunnel does not yet allow for: lift and pressure read a little low."}</p>}
          </div>
          <Field label="Detail" hint={detail?.[2]}><SegmentedControl aria-label="Detail" size="sm" fullWidth value={String(s.cells)} onChange={(v) => set({ cells: +v })} options={DETAIL.map(([value, label]) => ({ value, label }))} /></Field>
          <Switch size="sm" placement="end" label="Moving ground" description={up ? "Only when the air goes sideways" : "For things that drive: the floor moves with the air"} checked={s.ground && !up} disabled={up} onChange={(e) => set({ ground: e.target.checked })} />
          <Switch size="sm" placement="end" label="Run longer" description="Twice the time, for shapes whose drag keeps changing" checked={s.passes > 2} onChange={(e) => set({ passes: e.target.checked ? 4 : 2 })} />
        </Section>

        {run && (
          <div className="running">
            <p><strong>Air is flowing</strong><span>{Math.round(k * 100)}%{left !== null && `, ${left < 60 ? `about ${Math.max(5, Math.ceil(left / 5) * 5)} s` : `about ${Math.ceil(left / 60)} min`} left`}</span></p>
            <div className="bar" role="progressbar" aria-label="Wind tunnel" aria-valuemin={0} aria-valuemax={100} aria-valuenow={Math.round(k * 100)}><i style={{ width: `${k * 100}%` }} /></div>
            <Trace points={flow!.history} />
          </div>
        )}
        {r && (
          <Section id="flow-result" title="Result">
            {stale && <Notice level="warn">The model changed after this run. Run it again for current numbers.</Notice>}
            <Result r={r} up={/z/.test(flow!.direction)} />
            {!r.settled && s.passes <= 2 && <Notice level="warn" action={<button className="link" disabled={busy} onClick={() => { set({ passes: 4 }); onRun({ passes: 4 }); }}>Run longer</button>}>The drag was still changing at the end, so take it as a rough figure.</Notice>}
            {rough && <p className="note small">Best for comparing shapes. On its own, a slim shape shows more drag here than in real air.</p>}
            <Button variant="secondary" icon={Icons.spark} onClick={onImprove} disabled={busy}>Ask the agent to lower it</Button>
          </Section>
        )}
        {runs.length > 1 && !run && <Section id="runs" title="Compare runs" extra={<button className="link quiet" onClick={onForget}>Clear</button>}><Compare runs={runs} /></Section>}
        {!!flow?.field && (
          <Section id="flow-show" title="In the view">
            <Switch size="sm" placement="end" label="Streamlines" checked={flags.streams} onChange={(e) => setFlags({ ...flags, streams: e.target.checked })} />
            <Switch size="sm" placement="end" label="Pressure on the surface" checked={flags.pressure} onChange={(e) => setFlags({ ...flags, pressure: e.target.checked })} />
            <Switch size="sm" placement="end" label="Speed slice" checked={flags.plane} onChange={(e) => setFlags({ ...flags, plane: e.target.checked })} />
            {flags.plane && <Slider label="Slice position" unit="%" value={Math.round(plane * 100)} min={0} max={100} step={1} onLive={(v) => setPlane(v / 100)} onCommit={(v) => setPlane(v / 100)} />}
          </Section>
        )}
        {r && (
          <Section id="flow-details" title="About this run" closed>
            <Trace points={flow!.history} end={r.cd} />
            <dl className="facts">
              <div><dt>Front area</dt><dd>{(r.frontal_area_mm2 / 100).toFixed(1)} cm²</dd></div>
              <div><dt>Lift for its size (Cl)</dt><dd>{(Math.abs(r.cl) < 0.005 ? 0 : r.cl).toFixed(2).replace("-", "−")}</dd></div>
              <div><dt>Reynolds number</dt><dd>{Math.round(r.reynolds).toLocaleString()}</dd></div>
              {rough && <div><dt>Simulated at</dt><dd>{Math.round(r.reynolds_simulated).toLocaleString()}</dd></div>}
              <div><dt>Grid</dt><dd>{(r.grid[0] * r.grid[1] * r.grid[2] / 1e6).toFixed(1)} M cells of {r.cell_mm.toFixed(1)} mm</dd></div>
              <div><dt>Took</dt><dd>{r.seconds.toFixed(0)} s</dd></div>
            </dl>
            {r.notes.map((n) => <p key={n} className="note small">{n}</p>)}
          </Section>
        )}
      </div>
      <footer className="panel-foot">
        {flow?.error && !run && <Notice level="bad">{flow.error}</Notice>}
        {run ? <Button variant="secondary" icon={Icons.stop} onClick={onStop}>Stop</Button>
          : <Button icon={Icons.wind} onClick={() => onRun()} disabled={busy}>{r ? "Run again" : "Run wind tunnel"}</Button>}
      </footer>
    </section>
  );
}
