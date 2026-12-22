import { useEffect, useRef, useState, useSyncExternalStore, type ReactNode } from "react";
import { Button } from "@/components/ui/button";
import { NumberTicker } from "@/components/ui/number-ticker";
import { SegmentedControl } from "@/components/ui/segmented-control";
import { Select } from "@/components/ui/select";
import { Switch } from "@/components/ui/switch";
import { call, keep, pickSave, recall, reveal, type FlowReport, type FlowSettings, type Poll, type Prefs } from "@/lib/api";
import { short, ticks } from "@/lib/flowmath";
import { flowStore, LOOK, type Look } from "@/lib/flowview";
import "../flow.css";
import { Icons } from "./icons";
import { Section } from "./Section";
import { Slider } from "./Slider";

export type Flags = { streams: boolean; plane: boolean; pressure: boolean };
/** `label` is the version of the model that was tested, `area` its front in mm². */
export type Run = { cd: number; drag: number; lift: number; what: string; at: number; label?: string; area?: number };
/** The figures of a run, as the core works them out once for the window, the files and the agent. */
type Numbers = {
  cd: number; cl: number; cs: number; cm: number; lift_over_drag: number; drag_n: number; lift_n: number; side_n: number;
  pitch_moment_nmm: number; cd_spread: number; settled: boolean; dynamic_pressure_pa: number;
  reference_area_mm2: number; reference_length_mm: number; speed_m_s: number; fluid: string; reynolds: number;
};
type Row = Numbers & { x: number; seconds: number };
type Table = { kind: string; label: string; unit: string; reference: string; reference_area_mm2: number; reference_length_mm: number; rows: Row[]; notes: string[] };
type Sweeping = { running: boolean; progress: number; table: Table | null; error: string | null };
/** What the core adds to the flow it reports, beyond the first version of the window. */
type More = { settings?: FlowSettings | null; numbers?: Numbers | null; sweep?: Sweeping; report: (FlowReport & { forces?: [number, number, number, number][] }) | null };
type Probe = { along_mm: number; fluid: boolean; speed_m_s: number; cp: number };
type Wake = { behind_mm: number; cd_wake: number; slowest: number; profile: [number, number, number][]; notes: string[] };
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

// Development only: #flow&charts opens the folded parts, #flow&sweep the sweep, to look at them.
if (import.meta.env.DEV && location.hash.includes("flow")) {
  const h = location.hash, open = (id: string, on: boolean) => keep(`section:${id}`, on);
  for (const id of ["flow-history", "flow-measure"]) open(id, h.includes("charts"));
  for (const id of ["flow-sweep", "flow-files"]) open(id, h.includes("sweep"));
  for (const id of ["flow-result", "flow-show"]) open(id, !h.includes("charts") && !h.includes("sweep"));
}

type Line = { name: string; points: [number, number][]; dots?: boolean };
/** A small chart with marked axes. Lines are named at their ends, not by colour alone. */
function Chart({ lines, x, y, mark, zero }: { lines: Line[]; x: string; y: string; /** A level worth a dashed line. */ mark?: number; /** Keep nought in sight. */ zero?: boolean }) {
  const all = lines.flatMap((l) => l.points).filter((p) => Number.isFinite(p[0]) && Number.isFinite(p[1]));
  if (all.length < 2) return null;
  const W = 300, H = 180, L = 40, R = 12 + (lines.length > 1 ? 22 : 0), T = 18, B = 32;
  const xs = all.map((p) => p[0]), ys = all.map((p) => p[1]).concat(mark ?? [], zero ? 0 : []);
  let [x0, x1, y0, y1] = [Math.min(...xs), Math.max(...xs), Math.min(...ys), Math.max(...ys)];
  if (x1 === x0) { x0 -= 1; x1 += 1; }
  const pad = (y1 - y0 || Math.abs(y1) || 1) * 0.08;
  y0 -= pad; y1 += pad;
  const px = (v: number) => L + ((v - x0) / (x1 - x0)) * (W - L - R), py = (v: number) => H - B - ((v - y0) / (y1 - y0)) * (H - T - B);
  const tx = ticks(x0, x1, 5), ty = ticks(y0, y1, 4);
  return (
    <figure className="chart">
      <svg viewBox={`0 0 ${W} ${H}`} role="img" aria-label={`${y} against ${x}. ${lines.map((l) => `${l.name}: ${l.points.map((p) => `${short(p[1])} at ${short(p[0])}`).slice(0, 12).join(", ")}`).join(". ")}`}>
        {ty.map((v) => <g key={v}><path className="chart-grid" d={`M${L} ${py(v)}H${W - R}`} /><text className="chart-tick" x={L - 5} y={py(v) + 3} textAnchor="end">{short(v, y1 - y0)}</text></g>)}
        {tx.map((v) => <g key={v}><path className="chart-grid" d={`M${px(v)} ${H - B}v4`} /><text className="chart-tick" x={px(v)} y={H - B + 14} textAnchor="middle">{short(v, x1 - x0)}</text></g>)}
        {y0 < 0 && y1 > 0 && <path className="chart-zero" d={`M${L} ${py(0)}H${W - R}`} />}
        {mark !== undefined && <path className="chart-mark" d={`M${L} ${py(mark)}H${W - R}`} />}
        <text className="chart-name" x={(L + W - R) / 2} y={H - 3} textAnchor="middle">{x}</text>
        <text className="chart-name" x={2} y={8}>{y}</text>
        {lines.map((l, i) => {
          const p = l.points.filter((q) => Number.isFinite(q[0]) && Number.isFinite(q[1]));
          if (!p.length) return null;
          const end = p[p.length - 1];
          return (
            <g key={l.name} className={`chart-line s${i % 3}`}>
              <path d={p.map((q, k) => `${k ? "L" : "M"}${px(q[0]).toFixed(1)} ${py(q[1]).toFixed(1)}`).join("")} />
              {l.dots && p.map((q) => <circle key={q[0]} cx={px(q[0])} cy={py(q[1])} r={2.6}><title>{`${short(q[1])} at ${short(q[0])}`}</title></circle>)}
              {lines.length > 1 && <text x={px(end[0]) + 4} y={py(end[1]) + 3}>{l.name}</text>}
            </g>
          );
        })}
      </svg>
    </figure>
  );
}

/** Drag, and lift and side force when the core sends them, while the run settled. */
function History({ flow, n }: { flow: Poll["flow"] & More; n: Numbers }) {
  const per = n.reference_length_mm / 1000 / Math.max(n.speed_m_s, 1e-9), last = (flow.history[flow.history.length - 1]?.[0] ?? 0) * per;
  // Short runs read better in thousandths of a second.
  const [k, unit] = last < 0.5 ? [1000, "ms"] : [1, "s"], settled = (q: number[]) => q[0] > 0.4 && q.every(Number.isFinite);
  const forces = flow.report?.forces?.filter(settled);
  const lines: Line[] = forces?.length ? ["Cd", "Cl", "Cs"].map((name, i) => ({ name, points: forces.map((q) => [q[0] * per * k, q[i + 1]]) }))
    : [{ name: "Cd", points: flow.history.filter(settled).map((q) => [q[0] * per * k, q[1]]) }];
  const one = said(n.dynamic_pressure_pa * n.reference_area_mm2 * 1e-6);
  return (
    <>
      <Chart lines={lines} x={`Time, ${unit}`} y={forces?.length ? "Force coefficients" : "Drag coefficient, Cd"} mark={n.cd} zero />
      <p className="note small">The dashed line is the Cd of the result, {n.cd.toFixed(3)} ± {n.cd_spread.toFixed(3)}. A coefficient of 1 is {one} here. The wind passes the body once every {short(per * k)} {unit}.</p>
    </>
  );
}

const KINDS: Record<string, { label: string; unit: string; min: number; max: number; step: number; from: number; to: number; steps: number }> = {
  angle: { label: "Angle of attack", unit: "°", min: -20, max: 30, step: 1, from: -4, to: 12, steps: 5 },
  yaw: { label: "Yaw (side wind)", unit: "°", min: -30, max: 30, step: 1, from: 0, to: 15, steps: 4 },
  speed: { label: "Wind speed", unit: "m/s", min: 1, max: 80, step: 1, from: 5, to: 40, steps: 4 },
};
const SHOWN: [string, string, (r: Row) => number][] = [["cl", "Cl", (r) => r.cl], ["cd", "Cd", (r) => r.cd], ["cm", "Cm", (r) => r.cm], ["ld", "L/D", (r) => r.lift_over_drag]];

/** One run after another with the angle or the speed changed, and what came of it. */
function Sweep({ s, sweep, busy, onStop }: { s: FlowSettings; sweep?: Sweeping; busy: boolean; onStop: () => void }) {
  const [ask, setAskState] = useState(() => recall("flow-sweep", { kind: "angle", from: -4, to: 12, steps: 5 }));
  const [pick, setPick] = useState("cl");
  const [failed, setFailed] = useState<string | null>(null);
  const setAsk = (v: Partial<typeof ask>) => { const next = { ...ask, ...v }; setAskState(next); keep("flow-sweep", next); };
  const kind = KINDS[ask.kind] ?? KINDS.angle, t = sweep?.table, rows = t?.rows ?? [], xu = t ? `${t.label}, ${t.unit}` : "";
  const start = () => { setFailed(null); call("flow_sweep", { settings: s, sweep: ask }).catch((e: Error) => setFailed(e.message)); };
  const shown = SHOWN.find((x) => x[0] === pick);
  return (
    <>
      {t && rows.length > 0 && (
        <>
          <SegmentedControl aria-label="Show" size="sm" fullWidth value={pick} onChange={setPick} options={[...SHOWN.map(([value, label]) => ({ value, label })), { value: "polar", label: "Cl–Cd" }]} />
          {shown ? <Chart lines={[{ name: shown[1], points: rows.map((r) => [r.x, shown[2](r)]), dots: true }]} x={xu} y={shown[1] === "L/D" ? "Lift over drag, L/D" : shown[1]} zero />
            : <Chart lines={[{ name: "Polar", points: rows.map((r) => [r.cd, r.cl]), dots: true }]} x="Cd" y="Cl" zero />}
          <table className="runs polar">
            <thead><tr><th scope="col">{t.unit === "deg" ? "Angle, °" : "Speed, m/s"}</th><th scope="col">Cl</th><th scope="col">Cd</th><th scope="col">Cm</th><th scope="col">L/D</th></tr></thead>
            <tbody>{rows.map((r) => (
              <tr key={r.x} title={r.settled ? undefined : "This run had not settled"}><th scope="row">{short(r.x)}{!r.settled && " *"}</th><td>{r.cl.toFixed(3)}</td><td>{r.cd.toFixed(3)}</td><td>{r.cm.toFixed(3)}</td><td>{r.lift_over_drag.toFixed(1)}</td></tr>
            ))}</tbody>
          </table>
          <p className="note small">On the {t.reference} area, {(t.reference_area_mm2 / 100).toFixed(1)} cm², and a length of {t.reference_length_mm.toFixed(1)} mm. Cm is nose up positive, about the middle of the body.{rows.some((r) => !r.settled) && " * had not settled."}</p>
        </>
      )}
      <p className="note">Runs the tunnel several times with one thing changed, for a polar: lift, drag and turning moment against the angle or the speed.</p>
      <Select label="Change" value={ask.kind} onChange={(v) => setAsk({ kind: v, from: KINDS[v].from, to: KINDS[v].to, steps: KINDS[v].steps })} options={Object.entries(KINDS).map(([value, k]) => ({ value, label: k.label }))} />
      <Slider label="From" unit={kind.unit} value={ask.from} min={kind.min} max={kind.max} step={kind.step} onCommit={(v) => setAsk({ from: v })} />
      <Slider label="To" unit={kind.unit} value={ask.to} min={kind.min} max={kind.max} step={kind.step} onCommit={(v) => setAsk({ to: v })} />
      <div className="field">
        <Slider label="Runs" value={ask.steps} min={2} max={15} step={1} onCommit={(v) => setAsk({ steps: v })} />
        <p className="note small">Takes {ask.steps} times as long as one run, at the detail set above.</p>
      </div>
      {sweep?.running ? (
        <div className="running">
          <p><strong>Sweeping</strong><span>run {Math.min(ask.steps, rows.length + 1)} of {ask.steps}, {Math.round(sweep.progress * 100)}%</span></p>
          <div className="bar" role="progressbar" aria-label="Sweep" aria-valuemin={0} aria-valuemax={100} aria-valuenow={Math.round(sweep.progress * 100)}><i style={{ width: `${sweep.progress * 100}%` }} /></div>
          <Button variant="secondary" size="sm" icon={Icons.stop} onClick={onStop}>Stop the sweep</Button>
        </div>
      ) : <Button variant="secondary" icon={Icons.wind} onClick={start} disabled={busy}>Run the sweep</Button>}
      {(failed ?? sweep?.error) && <Notice level="bad">{failed ?? sweep?.error}</Notice>}
    </>
  );
}

/** A reading along the rake, and a cut through the wake. */
function Measure({ rev, n, look }: { rev: number; n: Numbers; look: Look }) {
  const ends = useSyncExternalStore(flowStore.subscribe, () => flowStore.get().ends);
  const [probe, setProbe] = useState<Probe[]>([]);
  const [wake, setWake] = useState<Wake | null>(null);
  const [behind, setBehind] = useState(1);
  const key = ends?.flat().map((v) => v.toFixed(1)).join();
  useEffect(() => {
    if (!ends || look.seed !== "rake") return setProbe([]);
    // Wait for the rake to come to rest before asking.
    const t = setTimeout(() => { call<Probe[]>("flow_probe", { a: ends[0], b: ends[1], n: 80 }).then(setProbe, () => setProbe([])); }, 160);
    return () => clearTimeout(t);
  // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [key, rev, look.seed]);
  useEffect(() => { call<Wake>("flow_wake", { behind }).then(setWake, () => setWake(null)); }, [rev, behind]);
  const read = probe.filter((p) => p.fluid);
  return (
    <>
      {look.seed === "rake" ? read.length > 1 && (
        <div className="field"><span className="field-name">Along the rake</span>
          <Chart lines={[{ name: "Speed", points: read.map((p) => [p.along_mm, p.speed_m_s]) }]} x="Distance along the rake, mm" y="Air speed, m/s" mark={n.speed_m_s} zero />
          <p className="note small">The dashed line is the wind, {short(n.speed_m_s)} m/s. Move the rake in the view to read somewhere else.</p>
        </div>
      ) : <p className="note small">Seed the lines from a rake to read the air speed along it.</p>}
      {wake && wake.profile.length > 1 && (
        <div className="field"><span className="field-name">Wake survey</span>
          <Slider label="Behind the body" unit="lengths" value={behind} min={0.25} max={4} step={0.25} onCommit={setBehind} />
          <Chart lines={[{ name: "Speed", points: wake.profile.map((p) => [p[0], p[1]]) }]} x="Height, mm" y="Speed along the wind, m/s" mark={n.speed_m_s} zero />
          <dl className="facts">
            <div><dt>Cut</dt><dd>{wake.behind_mm.toFixed(0)} mm behind the body</dd></div>
            <div><dt>Slowest air</dt><dd>{short(wake.slowest * n.speed_m_s)} m/s</dd></div>
            <div><dt>Wake drag, rough (Cd)</dt><dd>{wake.cd_wake.toFixed(2)}</dd></div>
          </dl>
          <p className="note small">{wake.notes[0]}</p>
        </div>
      )}
    </>
  );
}

const FILES: [string, string, string, string][] = [
  ["report", "Report", "airflow-report.json", "Figures, settings and units"],
  ["field", "Flow field", "airflow.vti", "Velocity and pressure, for ParaView"],
  ["surface", "Surface", "airflow-surface.vtp", "Pressure and friction on the skin, for ParaView"],
  ["history", "Force history", "airflow-history.csv", "Drag over time"],
  ["wake", "Wake survey", "airflow-wake.csv", "The cut behind the body"],
  ["rake", "Rake", "airflow-rake.csv", "Speed and pressure along the rake"],
  ["polar", "Sweep", "airflow-polar.csv", "The table of the last sweep"],
];
function Files({ polar }: { polar: boolean }) {
  const [saved, setSaved] = useState<{ path?: string; error?: string } | null>(null);
  const save = async (kind: string, name: string) => {
    try {
      const path = await pickSave(name);
      if (!path) return;
      const ends = flowStore.get().ends;
      setSaved({ path: await call<string>("flow_export", { kind, path, ...(kind === "rake" && ends ? { a: ends[0], b: ends[1], n: 80 } : {}) }) });
    } catch (e) { setSaved({ error: (e as Error).message }); }
  };
  return (
    <>
      <ul className="files">
        {FILES.filter(([kind]) => kind !== "polar" || polar).map(([kind, label, name, about]) => (
          <li key={kind}><button onClick={() => void save(kind, name)}><b>{label}</b><span>{about}</span><i>.{name.split(".").pop()}</i></button></li>
        ))}
      </ul>
      {saved?.path && <p className="note small" role="status">Saved {saved.path.split(/[\\/]/).pop()}. <button className="link" onClick={() => void reveal(saved.path!)}>Show</button></p>}
      {saved?.error && <Notice level="bad">{saved.error}</Notice>}
    </>
  );
}

/** What the 3D view shows of the air. */
function View({ look }: { look: Look }) {
  const cut = useSyncExternalStore(flowStore.subscribe, () => flowStore.get().cut);
  const set = flowStore.look, rake = look.rake;
  return (
    <>
      <Field label="Streamlines"><SegmentedControl aria-label="Streamlines" size="sm" fullWidth value={look.lines} onChange={(v) => set({ lines: v as Look["lines"] })} options={[{ value: "off", label: "Off" }, { value: "tubes", label: "Tubes" }, { value: "particles", label: "Particles" }]} /></Field>
      {look.lines !== "off" && (
        <Field label="Start them" hint={look.seed === "rake" ? "Drag the rake's middle dot in the view to move it, an end to turn or stretch it, or use the sliders below." : undefined}>
          <SegmentedControl aria-label="Start the lines" size="sm" fullWidth value={look.seed} onChange={(v) => set({ seed: v as Look["seed"] })} options={[{ value: "around", label: "All round" }, { value: "rake", label: "From a rake" }]} />
        </Field>
      )}
      {look.lines !== "off" && look.seed === "rake" && (
        <>
          <Slider label="Lines" value={look.count} min={8} max={160} step={4} onLive={(v) => set({ count: v })} onCommit={(v) => set({ count: v })} />
          <Field label="Rake">
            <SegmentedControl aria-label="Rake" size="sm" fullWidth value={rake.turn === 0 ? "up" : rake.turn === 90 ? "flat" : ""} onChange={(v) => set({ rake: { ...rake, turn: v === "flat" ? 90 : 0, length: v === "flat" ? Math.max(rake.length, 2.2) : rake.length } })} options={[{ value: "up", label: "Standing" }, { value: "flat", label: "Lying flat" }]} />
          </Field>
          {([
            ["along", "Along the body", "lengths", -1, 2.5, 0.05],
            ["up", "Height", "of its height", -0.6, 0.8, 0.02],
            ["across", "Side to side", "of its width", -0.8, 0.8, 0.02],
            ["length", "Size", "heights", 0.1, 4, 0.05],
            ["turn", "Turn", "°", 0, 180, 5],
          ] as const).map(([k, label, unit, min, max, step]) => (
            <Slider key={k} label={label} unit={unit} value={rake[k]} min={min} max={max} step={step} origin={LOOK.rake[k]} onLive={(v) => set({ rake: { ...rake, [k]: v } })} onCommit={(v) => set({ rake: { ...rake, [k]: v } })} />
          ))}
          <button className="link quiet" onClick={() => set({ rake: LOOK.rake, count: LOOK.count })}>Put the rake back</button>
        </>
      )}
      <Select label="Slice" value={look.slice} onChange={(v) => set({ slice: v as Look["slice"] })} options={[{ value: "off", label: "Off" }, { value: "speed", label: "Air speed" }, { value: "pressure", label: "Pressure" }, { value: "spin", label: "Spin (vorticity)" }]} />
      {look.slice !== "off" && (
        <>
          <Field label="Cut across"><SegmentedControl aria-label="Cut across" size="sm" fullWidth value={look.axis} onChange={(v) => set({ axis: v as Look["axis"] })} options={[{ value: "x", label: "X" }, { value: "y", label: "Y" }, { value: "z", label: "Z" }]} /></Field>
          {cut && cut.to > cut.from ? (() => {
            // In millimetres over the body, so the ends of the slider are its bottom and top (or its sides).
            const step = (cut.to - cut.from) > 200 ? 1 : (cut.to - cut.from) > 20 ? 0.5 : 0.1, to = (v: number) => set({ at: (v - cut.from) / (cut.to - cut.from) });
            const label = cut.way === "up" ? "Height" : cut.way === "along" ? "Along the wind" : "Across";
            return <Slider label={label} unit="mm" value={Math.round(cut.at / step) * step} min={Math.round(cut.from / step) * step} max={Math.round(cut.to / step) * step} step={step} origin={Math.round((cut.from + cut.to) / 2 / step) * step} onLive={to} onCommit={to} />;
          })() : <Slider label="Slice position" unit="%" value={Math.round(look.at * 100)} min={0} max={100} step={1} origin={50} onLive={(v) => set({ at: v / 100 })} onCommit={(v) => set({ at: v / 100 })} />}
          <Switch size="sm" placement="end" label="Contour bands" description="Even steps with lines between them" checked={look.bands} onChange={(e) => set({ bands: e.target.checked })} />
        </>
      )}
      <Switch size="sm" placement="end" label="Colour the surface" description={look.skinOf === "speed" ? "Air speed just off it: where the air speeds up and stalls" : "Cp: blue pulls, red pushes"} checked={look.skin} onChange={(e) => set({ skin: e.target.checked })} />
      {look.skin && <SegmentedControl aria-label="What the surface shows" size="sm" fullWidth value={look.skinOf} onChange={(v) => set({ skinOf: v as "pressure" | "speed" })} options={[{ value: "pressure", label: "Pressure" }, { value: "speed", label: "Air speed" }]} />}
      <Switch size="sm" placement="end" label="Vortex cores" description="Where the air spins more than it shears (Q)" checked={look.cores} onChange={(e) => set({ cores: e.target.checked })} />
      {look.cores && <Slider label="How much to show" unit="%" value={Math.round(look.core * 100)} min={0} max={100} step={5} onLive={(v) => set({ core: v / 100 })} onCommit={(v) => set({ core: v / 100 })} />}
    </>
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

export function FlowPanel({ runs, onForget, prefs, setPrefs, flow: told, stale, busy, onRun, onStop, onImprove }: Props) {
  const flow = told as (Poll["flow"] & More) | null;
  const s = prefs.flow, look = useSyncExternalStore(flowStore.subscribe, () => flowStore.get().look);
  const n = flow?.running ? null : flow?.numbers ?? null, sweeping = !!flow?.sweep?.running;
  // The view's scales are in real units once it knows the wind of the run on show.
  const wind = flow?.settings ?? null, q = flow?.numbers?.dynamic_pressure_pa ?? (wind ? 0.5 * (wind.fluid === "water" ? 998.2 : 1.204) * wind.speed ** 2 : 0);
  useEffect(() => { flowStore.wind(wind ? { speed: wind.speed, fluid: wind.fluid, q } : null); }, [wind?.speed, wind?.fluid, q]); // eslint-disable-line react-hooks/exhaustive-deps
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
        {!!flow?.field && <Section id="flow-show" title="In the view"><View look={look} /></Section>}
        {r && n && <Section id="flow-history" title="Forces over time" closed><History flow={flow!} n={n} /></Section>}
        {r && n && <Section id="flow-measure" title="Measure" closed><Measure rev={flow!.field} n={n} look={look} /></Section>}
        <Section id="flow-sweep" title="Sweep and polar" closed><Sweep s={s} sweep={flow?.sweep} busy={busy || run || sweeping} onStop={onStop} /></Section>
        {r && <Section id="flow-files" title="Export" closed><Files polar={!!flow?.sweep?.table?.rows.length} /></Section>}
        {r && (
          <Section id="flow-details" title="About this run" closed>
            <Trace points={flow!.history} end={r.cd} />
            <dl className="facts">
              <div><dt>Front area</dt><dd>{(r.frontal_area_mm2 / 100).toFixed(1)} cm²</dd></div>
              <div><dt>Lift for its size (Cl)</dt><dd>{(Math.abs(r.cl) < 0.005 ? 0 : r.cl).toFixed(2).replace("-", "−")}</dd></div>
              {n && <div><dt>Lift over drag (L/D)</dt><dd>{short(n.lift_over_drag)}</dd></div>}
              {n && <div><dt>Turning moment (Cm)</dt><dd title="Nose up is positive, about the middle of the body">{n.cm.toFixed(3).replace("-", "−")}</dd></div>}
              {n && <div><dt>Dynamic pressure</dt><dd>{short(n.dynamic_pressure_pa)} Pa</dd></div>}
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
          : <Button icon={Icons.wind} onClick={() => onRun()} disabled={busy || sweeping}>{r ? "Run again" : "Run wind tunnel"}</Button>}
      </footer>
    </section>
  );
}
