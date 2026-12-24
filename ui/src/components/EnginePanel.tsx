import { useState, type ReactNode } from "react";
import { Button } from "@/components/ui/button";
import { Select } from "@/components/ui/select";
import { TextField } from "@/components/ui/text-field";
import { inputName, lineOf, surgeWords, type EngineAnswer, type EngineReport, type EngineSetup, type EngineState, type Input, type Origin, type Point, type Station, type Take } from "@/lib/engine";
import { figure, heldBack } from "@/lib/sim";
import { Icons } from "./icons";
import { Section } from "./Section";
import { Chart, Notice, said, Withheld } from "./SimParts";
import { Slider } from "./Slider";

type Props = { head: ReactNode; engine: EngineState | null; at: Point; setup: EngineSetup; stale: boolean; busy: boolean; onAt: (p: Point) => void; onSetup: (s: EngineSetup) => void; onRun: () => void; onStop: () => void };

export function EnginePanel({ head, engine, at, setup, stale, busy, onAt, onSetup, onRun, onStop }: Props) {
  const run = !!engine?.running, a = !run && !stale && engine?.report ? (engine as EngineAnswer) : null, r = a?.report ?? null;
  return (
    <section className="panel side" aria-label="Engine">
      {head}
      <div className="panel-body">
        <Section id="engine-setup" title="Where it runs" summary={`${Math.round(at.throttle * 100)}% throttle, ${at.altitude_m.toLocaleString("en")} m up, Mach ${at.mach.toFixed(2)}.`}>
          {!r && <p className="note">Works out the thrust and fuel of a jet engine from the shape of its parts.</p>}
          <Slider label="Throttle" unit="%" value={Math.round(at.throttle * 100)} min={0} max={100} step={1} onCommit={(v) => onAt({ ...at, throttle: v / 100 })} />
          <Slider label="Height" unit="m" value={at.altitude_m} min={0} max={15000} step={100} onCommit={(v) => onAt({ ...at, altitude_m: v })} />
          <Slider label="Flying at Mach" value={at.mach} min={0} max={2} step={0.05} onCommit={(v) => onAt({ ...at, mach: v })} />
          <p className="note small">Mach 1 is the speed of sound. Nought is an engine on a test stand.</p>
          <Select label="Its shaft runs" size="sm" value={setup.axis || "*"} onChange={(v) => onSetup({ ...setup, axis: v === "*" ? "" : v })} options={[{ value: "*", label: "Found from its parts" }, { value: "x", label: "Left to right (x)" }, { value: "y", label: "Front to back (y)" }, { value: "z", label: "Up and down (z)" }]} />
          <Select label="Built in the way of" size="sm" value={setup.technology || "*"} onChange={(v) => onSetup({ ...setup, technology: v === "*" ? "" : v })} options={ERAS.map(([value, label]) => ({ value, label }))} />
          {/* Here, not with the inputs: a value that stops a run must still be there to take out. */}
          {Object.entries(setup.inputs).map(([k, v]) => { const x = engine?.report ? engine.takes.find((y) => y.name === k) : undefined; return <div className="pick" key={k}><span>{inputName(x ?? { name: k, what: "" })}<small>given: {v} {x?.unit}</small></span><button type="button" className="link quiet" aria-label={`Forget ${k}`} onClick={() => { const { [k]: _, ...inputs } = setup.inputs; onSetup({ ...setup, inputs }); }}>Remove</button></div>; })}
        </Section>
        {run && <p className="note" role="status">Working out the engine…</p>}
        {stale && !run && engine?.report && <Notice level="warn">The model changed after this run. Run it again for current numbers.</Notice>}
        {r && <>
          <EngineResult r={r} limits={a!.limits} away={a!.away} />
          <Section id="engine-stations" title="Through the engine"><Stations r={r} /></Section>
          <OperatingLine line={a!.line} />
          <Inputs inputs={r.inputs} given={setup.inputs} onGive={(inputs) => onSetup({ ...setup, inputs })} takes={a!.takes} />
          {r.rows.length > 0 && <Section id="engine-rows" title="Blade rows" closed><Rows r={r} /></Section>}
        </>}
      </div>
      <footer className="panel-foot">
        {engine?.error && !run && engine.error !== "Stopped." && <Notice level="bad">{engine.error}</Notice>}
        {run ? <Button variant="secondary" icon={Icons.stop} onClick={onStop}>Stop</Button> : <Button disabled={busy} onClick={onRun}>{r ? "Run again" : "Run the engine"}</Button>}
      </footer>
    </section>
  );
}

const ERAS: [string, string][] = [["*", "Whatever its size suggests"], ["hobby", "Palm-sized hobby engines"], ["1945-65", "1945 to 1965"], ["1965-85", "1965 to 1985"], ["1985-2005", "1985 to 2005"], ["2005-25", "2005 to 2025"]];

function EngineResult({ r, limits, away }: { r: EngineReport; limits: string[]; away: boolean }) {
  const no = (...n: string[]) => heldBack(r.withheld, ...n), noThrust = no("thrust_n", "thrust"), noSurge = no("surge_margin");
  /** A figure, the reason it is held back, or that this engine has none. */
  const fact = (name: string, about: string, key: string, v: number | null, say: (n: number) => string) => {
    const why = no(key);
    return why ? <div><dt title={about}>{name}</dt><dd data-warn title={why}>Withheld</dd></div> : v === null ? null : <div><dt title={about}>{name}</dt><dd>{say(v)}</dd></div>;
  };
  const surge = r.surge_margin === null || noSurge ? null : surgeWords(r.surge_margin);
  const guessed = r.inputs.filter((v) => v.from === "assumed").length, others = r.withheld.filter((w) => !/^thrust/.test(w)).map((w) => w.slice(w.indexOf(": ") + 2));
  return (
    <Section id="engine-result" title="Result">
      {noThrust ? <Withheld what="Thrust" why={noThrust} /> : <div className="pull"><b>{said(r.thrust_n)}</b><p>of thrust: the push it gives{r.rpm !== null && !no("rpm") && `, at ${Math.round(r.rpm).toLocaleString("en")} turns a minute`}.</p></div>}
      {r.warnings.map((w) => <Notice key={w} level="warn">{w[0].toUpperCase() + w.slice(1)}{/[.!?]$/.test(w) ? "" : "."}</Notice>)}
      {/* How it did against real engines goes with the figures, not under a fold. */}
      {limits.slice(0, away ? 2 : 1).map((l) => <Notice key={l} level="warn">{l}</Notice>)}
      <dl className="facts">
        {fact("Fuel", "Burned each second", "fuel_kg_s", r.fuel_kg_s, (n) => `${figure(n * 1000)} g/s`)}
        {fact("Fuel for its thrust", "Fuel burned in an hour for each newton of thrust: lower is better", "sfc_kg_n_h", r.sfc_kg_n_h, (n) => `${figure(n)} kg/N h`)}
        {fact("Electric power", "What the motor of the fan draws", "electric_power_w", r.electric_power_w, (n) => `${figure(n / 1000)} kW`)}
        {fact("Shaft power", r.electric_power_w === null ? "What the shaft gives to something else, such as a propeller" : "What the motor gives the fan", "shaft_power_w", r.shaft_power_w, (n) => `${figure(n / 1000)} kW`)}
        {fact("Heat turned into work", "Thermal efficiency", "thermal_efficiency", r.thermal_efficiency, (n) => `${figure(n * 100)}%`)}
        {fact("Work turned into flight", "Propulsive efficiency. Nought on a test stand, which goes nowhere", "propulsive_efficiency", r.propulsive_efficiency, (n) => `${figure(n * 100)}%`)}
        {fact("Room before stalling", "Surge margin of the compressor", "surge_margin", r.surge_margin, (n) => `${figure(n)}%`)}
      </dl>
      {surge && (surge.level === "good" ? <p className="note small">Room before stalling: {surge.about[0].toLowerCase() + surge.about.slice(1)}</p> : <Notice level={surge.level}>{surge.about}</Notice>)}
      {[...new Set(others)].map((why) => <p key={why} className="note small">Withheld: {why}</p>)}
      {limits.slice(away ? 2 : 1).map((l) => <p key={l} className="note small">{l}</p>)}
      {guessed > 0 && <p className="note small">{guessed} of its {r.inputs.length} inputs {guessed === 1 ? "is a usual value" : "are usual values"} nobody measured or gave, listed below. Take the figures as a first estimate.</p>}
      {r.notes.map((n) => <p key={n} className="note small">{n[0].toUpperCase() + n.slice(1)}{/[.!?]$/.test(n) ? "" : "."}</p>)}
    </Section>
  );
}

/** Pressure and temperature from the front of the engine to the back, one column a station. */
export function Stations({ r }: { r: EngineReport }) {
  const l = r.stations, noP = heldBack(r.withheld, "total_kpa", "stations"), noT = heldBack(r.withheld, "total_k", "stations");
  if (!l.length) return null;
  const W = 300, w = W / l.length, H = 62;
  const band = (top: number, name: string, tone: string, of: (s: Station) => number, say: (s: Station) => string) => {
    const most = Math.max(...l.map(of), 1e-9);
    return (
      <g transform={`translate(0 ${top})`} className={`chart-line ${tone}`}>
        <text className="chart-name" x={0} y={8}>{name}</text>
        {l.map((s, i) => { const h = Math.max(1, (of(s) / most) * (H - 14)); return <g key={i}><rect className="station" x={i * w + 3} y={24 + H - 14 - h} width={w - 6} height={h} rx={2}><title>{`${s.name}: ${say(s)}`}</title></rect><text x={i * w + w / 2} y={24 + H - 14 - h - 3} textAnchor="middle">{say(s)}</text></g>; })}
      </g>
    );
  };
  const round = (n: number) => (n >= 100 ? n.toFixed(0) : n.toFixed(1)), two = !noP && !noT;
  return (
    <>
      {!(noP && noT) && (
        <figure className="chart">
          <svg viewBox={`0 0 ${W} ${two ? 186 : 98}`} role="img" aria-label={`Along the engine. ${l.map((s, i) => `${i + 1}, ${s.name}${noP ? "" : `: ${round(s.total_kpa)} kPa`}${noT ? "" : `, ${round(s.total_k - 273.15)} °C`}`).join(". ")}`}>
            {!noP && band(0, "Pressure, kPa", "s1", (s) => s.total_kpa, (s) => round(s.total_kpa))}
            {!noT && band(noP ? 0 : 86, "Temperature, °C", "s0", (s) => s.total_k, (s) => round(s.total_k - 273.15))}
            {l.map((_, i) => <text key={i} className="chart-name" x={i * w + w / 2} y={two ? 184 : 96} textAnchor="middle">{i + 1}</text>)}
          </svg>
        </figure>
      )}
      {noP && <Withheld what="Pressure" why={noP} />}
      {noT && <Withheld what="Temperature" why={noT} />}
      <ol className="stations">{l.map((s, i) => <li key={i}><span>{s.name}</span><small title={s.speed_from === "assumed" ? "The speed rests on an assumed value" : undefined}>{s.speed_from === "assumed" && "about "}{Math.round(s.speed_m_s)} m/s, {figure(s.kg_s)} kg/s</small></li>)}</ol>
      <p className="note small">Front to back. Pressure and temperature are what the air would have if it were brought gently to rest there. The compressor raises both, burning fuel raises the heat, and the turbine takes some back to drive the compressor.</p>
    </>
  );
}

function OperatingLine({ line }: { line: EngineAnswer["line"] }) {
  const { points, lost } = lineOf(line, (w) => !!heldBack(w, "thrust_n", "thrust"));
  if (points.length < 2 && !lost.length) return null;
  return (
    <Section id="engine-line" title="Over the throttle">
      <Chart lines={[{ name: "Thrust", points, dots: true }]} x="Throttle, %" y="Thrust, N" zero />
      <p className="note small">A trend: part throttle was never compared with a real engine.</p>
      {lost.map((l) => <p key={l} className="note small">Could not run at {l}</p>)}
    </Section>
  );
}

const FROM = { measured: ["Measured", "Read from the shape of your parts."], given: ["Given", "Set by you or the agent."], assumed: ["Assumed", "Nobody said, so a usual value was taken. Give the real ones for better numbers."] } as const;
/** Every input and where it came from; the assumed ones first, since they decide how far to trust the rest. */
export function Inputs({ inputs: all, given = {}, onGive, takes = [] }: { inputs: Input[]; given?: Record<string, number>; onGive?: (v: Record<string, number>) => void; takes?: Take[] }) {
  const count = (f: Origin) => all.filter((v) => v.from === f).length;
  if (!all.length) return null;
  return (
    <Section id="engine-inputs" title="What it was worked out from" closed summary={`${count("measured")} measured, ${count("given")} given, ${count("assumed")} assumed.`}>
      {(["assumed", "given", "measured"] as const).map((f) => {
        const l = all.filter((v) => v.from === f);
        return l.length > 0 && <div className="field" key={f}><span className="field-name">{FROM[f][0]}</span><p className="note small">{FROM[f][1]}</p><dl className="facts">{l.map((v, i) => <div key={i}><dt>{inputName(v)}</dt><dd>{!v.unit && Number.isInteger(v.value) ? v.value : figure(v.value)} {v.unit}</dd></div>)}</dl></div>;
      })}
      {onGive && <Give takes={takes} given={given} onGive={onGive} now={all} />}
    </Section>
  );
}

/** Put in what is known of the real engine, one figure at a time. */
function Give({ takes, given, onGive, now }: { takes: Take[]; given: Record<string, number>; onGive: (v: Record<string, number>) => void; now: Input[] }) {
  const [pick, setPick] = useState(""), [text, setText] = useState("");
  const t = takes.find((x) => x.name === (pick || takes[0]?.name));
  if (!t) return null;
  const n = Number(text), bad = text.trim() !== "" && !(n >= t.lo && n <= t.hi);
  const was = now.find((v) => v.name === t.name);
  const add = () => { if (text.trim() && !bad) { onGive({ ...given, [t.name]: n }); setText(""); } };
  return (
    <form className="field" onSubmit={(e) => { e.preventDefault(); add(); }}>
      <Select label="What you know of it" size="sm" value={t.name} onChange={(v) => { setPick(v); setText(""); }} options={takes.map((x) => ({ value: x.name, label: inputName(x) }))} />
      <TextField label={t.unit ? `Value, ${t.unit}` : "Value"} inputMode="decimal" value={text} placeholder={was ? figure(was.value) : ""} onChange={(e) => setText(e.target.value)} error={bad ? `From ${t.lo} to ${t.hi}.` : undefined} />
      <Button type="submit" variant="secondary" size="sm" disabled={!text.trim() || bad}>Use this value</Button>
    </form>
  );
}

function Rows({ r }: { r: EngineReport }) {
  const why = heldBack(r.withheld, "rows");
  if (why) return <Withheld what="Blade rows" why={why} />;
  return (
    <>
      {r.rows.map((x, i) => (
        <div className="push" key={i}>
          <b>{x.name}</b>
          <dl className="facts">
            <div><dt title="Loading: how hard each blade works on the air">Work of each blade</dt><dd>{figure(x.loading)}</dd></div>
            <div><dt title="Flow coefficient: how fast air passes, against how fast the blades move">Air speed over blade speed</dt><dd>{figure(x.flow)}</dd></div>
            {x.diffusion !== null && <div><dt title="Diffusion: how much the air is slowed. Above about 0.6 it breaks away">Slowing of the air</dt><dd data-warn={x.diffusion > 0.6 || undefined}>{figure(x.diffusion)}</dd></div>}
            <div><dt>Tip speed</dt><dd>Mach {x.tip_mach.toFixed(2)}</dd></div>
            <div><dt>Efficiency</dt><dd>{figure(x.efficiency * 100)}%</dd></div>
          </dl>
          {x.warnings.map((w) => <Notice key={w} level="warn">{w[0].toUpperCase() + w.slice(1)}</Notice>)}
        </div>
      ))}
    </>
  );
}
