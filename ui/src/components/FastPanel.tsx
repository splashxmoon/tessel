import { useEffect, useRef, useState, useSyncExternalStore, type ReactNode } from "react";
import { Button } from "@/components/ui/button";
import { SegmentedControl } from "@/components/ui/segmented-control";
import { Select } from "@/components/ui/select";
import { Switch } from "@/components/ui/switch";
import type { FastAnswer, FastSetup } from "@/lib/fast";
import { fastLacks, SOUND } from "@/lib/fast";
import { flowStore } from "@/lib/flowview";
import { figure, heldBack, SIMS, type SimPoll } from "@/lib/sim";
import { Icons } from "./icons";
import { Section } from "./Section";
import { Chart, Field, Notice, Running, said, Withheld } from "./SimParts";
import { Slider } from "./Slider";

const WAYS = [["+x", "Left to right"], ["-x", "Right to left"], ["+y", "Front to back"], ["-y", "Back to front"], ["+z", "Upwards"], ["-z", "Downwards"]];
const DETAIL: [string, string, string][] = [["40", "Quick", "For a first look."], ["64", "Normal", "Good for most shapes."], ["100", "Fine", "Several times longer. For narrow throats and sharp shocks."]];

/** Which of the two airflow tests: slow air, or air fast enough to squeeze together. */
export function AirChoice({ fast, onFast }: { fast: boolean; onFast: (v: boolean) => void }) {
  return <Field label="Look at"><SegmentedControl aria-label="Look at" size="sm" fullWidth value={fast ? "fast" : "wind"} onChange={(v) => onFast(v === "fast")} options={[{ value: "wind", label: "Wind tunnel" }, { value: "fast", label: "Fast air and ducts" }]} /></Field>;
}

type Props = {
  head: ReactNode; choice: ReactNode;
  setup: FastSetup; onSetup: (s: FastSetup) => void;
  sim: SimPoll | null; answer: FastAnswer | null;
  parts: string[]; busy: boolean;
  onRun: () => void; onStop: () => void;
};

/** Air past Mach 0.7, and gas through ducts and nozzles. */
export function FastPanel({ head, choice, setup: s, onSetup, sim, answer, parts, busy, onRun, onStop }: Props) {
  const run = !!sim?.running, stale = !!answer && !sim?.fits, a = run || stale ? null : answer, any = run || !!a, lacks = fastLacks(s);
  const [open, setOpen] = useState(!any);
  useEffect(() => { setOpen(!any); }, [any]);
  const began = useRef(0);
  if (run && !began.current) began.current = Date.now();
  if (!run) began.current = 0;
  const set = (v: Partial<FastSetup>) => onSetup({ ...s, ...v }), way = WAYS.find(([v]) => v === s.direction)![1], detail = DETAIL.find(([v]) => v === String(s.cells));
  return (
    <section className="panel side" aria-label="Fast air">
      {head}
      <div className="panel-body">
        {choice}
        <Section id="fast-setup" title="Fast air" open={open} onOpen={setOpen} summary={s.way === "past" ? `Past it at Mach ${(s.speed / SOUND).toFixed(2)}, ${way.toLowerCase()}.` : `Through it from ${s.bar} bar, ${way.toLowerCase()}.`}>
          {!any && <p className="note">Near the speed of sound and past it, air squeezes together and shock waves form. For nozzles, ducts, and anything faster than Mach 0.7.</p>}
          <Field label="The air goes"><SegmentedControl aria-label="The air goes" size="sm" fullWidth value={s.way} onChange={(v) => set({ way: v as FastSetup["way"] })} options={[{ value: "through", label: "Through it" }, { value: "past", label: "Past it" }]} /></Field>
          <Select label="Which way" value={s.direction} onChange={(v) => set({ direction: v })} options={WAYS.map(([value, label]) => ({ value, label: `${label} (${value})` }))} />
          {s.way === "past" ? (
            <div className="field">
              <Slider label="Speed" unit="m/s" value={s.speed} min={240} max={1360} step={5} onCommit={(v) => set({ speed: v })} />
              <p className="note small">Mach {(s.speed / SOUND).toFixed(2)}: {(s.speed / SOUND).toFixed(1)} times the speed of sound. For slower air use the wind tunnel.</p>
            </div>
          ) : <>
            {parts.length > 1 && <Select label="The duct is" value={s.part || "*"} onChange={(v) => set({ part: v === "*" ? "" : v })} options={[{ value: "*", label: "All parts together" }, ...parts.map((p) => ({ value: p, label: p }))]} />}
            <p className="note small">The room inside is found by itself. Its walls must go all the way round, with two flat, open ends.</p>
            <Slider label="Pressure before it" unit="bar" value={s.bar} min={1.05} max={s.bar > 10 ? 100 : 10} step={0.05} onCommit={(v) => set({ bar: v })} />
            <Slider label="Temperature before it" unit="°C" value={s.warm} min={-50} max={s.warm > 500 ? 1700 : 500} step={5} onCommit={(v) => set({ warm: v })} />
            <Slider label="Pressure outside" unit="bar" value={s.outside} min={0.05} max={5} step={0.05} onCommit={(v) => set({ outside: v })} />
            <p className="note small">Ordinary air outside is about 1 bar.</p>
          </>}
          <Switch size="sm" placement="end" label="It rubs along the walls" description="Adds friction. Good to about a tenth, and takes longer" checked={s.friction} onChange={(e) => set({ friction: e.target.checked })} />
          <Field label="Detail" hint={detail?.[2]}><SegmentedControl aria-label="Detail" size="sm" fullWidth value={String(s.cells)} onChange={(v) => set({ cells: +v })} options={DETAIL.map(([value, label]) => ({ value, label }))} /></Field>
        </Section>
        {run && <Running title={SIMS.gas.what} progress={sim!.progress} since={began.current} />}
        {stale && !run && <Notice level="warn">The model changed after the last run. Run it again for current numbers.</Notice>}
        {a && <FastResult a={a} />}
        {a?.report.converged && <FastView />}
      </div>
      <footer className="panel-foot">
        {sim?.error && !run && sim.error !== "Stopped." && <Notice level="bad">{sim.error}</Notice>}
        {run ? <Button variant="secondary" icon={Icons.stop} onClick={onStop}>Stop</Button> : <>
          {lacks && <p className="note small">{lacks}</p>}
          <Button onClick={onRun} disabled={busy || !!lacks}>{a ? "Run again" : "Run the fast air"}</Button>
        </>}
      </footer>
    </section>
  );
}

/** What came of it. A flow that never came to rest has no figures at all. */
export function FastResult({ a }: { a: FastAnswer }) {
  const r = a.report, no = (name: string) => heldBack(r.withheld, name), duct = a.way === "through";
  if (!r.converged) return (
    <Section id="fast-result" title="Result">
      <Withheld what="Every figure is" why={no(duct ? "exit_mach" : "lift_n") ?? "the flow never came to rest"} />
      <p className="note small">The flow never came to rest, so there is nothing to read from it, and no picture. {duct ? "More detail, or a larger drop in pressure, may settle it." : "Slower than sound, air round blunt ends often does this. More detail sometimes helps."}</p>
    </Section>
  );
  const row = (label: string, name: string, value: string, title?: string) => <div><dt title={title}>{label}</dt>{no(name) ? <dd data-warn title={no(name)!}>Withheld</dd> : <dd>{value}</dd>}</div>;
  const held = [...new Set((duct ? ["exit_mach", "exit_temperature_k", "total_pressure_loss", "thrust_n"] : ["drag_n", "lift_n", "side_n"]).map(no).filter((w) => w !== null))];
  return <>
    <Section id="fast-result" title="Result">
      {duct ? <>
        {!no("exit_mach") && <div className="pull"><b>Mach {r.exit_mach.toFixed(2)}</b><p>as it leaves, {r.exit_mach >= 1 ? "faster than sound" : "slower than sound"}: {Math.round(r.exit_velocity_m_s).toLocaleString("en")} m/s.</p></div>}
        <dl className="facts">
          {row("Air through it", "mass_out_kg_s", r.mass_out_kg_s < 0.1 ? `${figure(r.mass_out_kg_s * 1000)} g/s` : `${figure(r.mass_out_kg_s)} kg/s`)}
          {row("Pressure as it leaves", "exit_pressure_pa", `${figure(r.exit_pressure_pa / 1e5)} bar`)}
          {row("Temperature as it leaves", "exit_temperature_k", `${String(Math.round(r.exit_temperature_k - 273.15)).replace("-", "−")} °C`)}
          {row("Pressure lost on the way", "total_pressure_loss", `${figure(Math.abs(r.total_pressure_loss) < 5e-4 ? 0 : r.total_pressure_loss * 100)}%`, "Of the pressure it had at rest. Shock waves and friction take it")}
          {row("Push of the stream", "thrust_n", said(r.thrust_n))}
        </dl>
        <Notice level="warn">{a.stream_only}</Notice>
      </> : <>
        {no("drag_n") ? <Withheld what="Drag" why={no("drag_n")!} /> : <div className="pull"><b>{said(r.drag_n)}</b><p>of drag, at Mach {r.mach.toFixed(2)}. Cd {r.cd.toFixed(2)}.</p></div>}
        <dl className="facts">
          {row(a.direction[1] === "z" ? "Push across" : "Lift", "lift_n", said(r.lift_n))}
          {row("Push to the side", "side_n", said(r.side_n))}
          {row("Fastest air", "mach_max", `Mach ${r.mach_max.toFixed(2)}`)}
        </dl>
      </>}
      {held.filter((w) => duct || w !== no("drag_n")).map((w) => <p key={w} className="note small">Withheld: {w}.</p>)}
      <p className="note small">{duct ? "Ducts and nozzles came out within about 1% of the textbook without friction." : "Pressures in air faster than sound came out within a few percent of the textbook. The only drag ever checked is a ball's."}</p>
    </Section>
    {duct && !no("stations") && r.stations.length > 1 && (
      <Section id="fast-along" title="Along the way">
        <Chart lines={[{ name: "Mach", points: r.stations.map((x) => [x.at_mm, x.mach]) }]} x={`Along ${a.direction[1]}, mm`} y="Mach number" mark={1} zero />
        <p className="note small">The dashed line is the speed of sound.</p>
        <Chart lines={[{ name: "Pressure", points: r.stations.map((x) => [x.at_mm, x.pressure_pa / 1e5]) }]} x={`Along ${a.direction[1]}, mm`} y="Pressure, bar" zero />
      </Section>
    )}
    <Section id="fast-about" title="About this run" closed>
      <dl className="facts"><div><dt>Took</dt><dd>{r.seconds < 1 ? "under 1 s" : `${r.seconds.toFixed(0)} s`}</dd></div></dl>
      {r.notes.map((n) => <p key={n} className="note small">{n}</p>)}
    </Section>
  </>;
}

/** What the 3D view shows of it. */
function FastView() {
  const look = useSyncExternalStore(flowStore.subscribe, () => flowStore.get().look), set = flowStore.look;
  return (
    <Section id="fast-show" title="In the view">
      <Field label="Streamlines"><SegmentedControl aria-label="Streamlines" size="sm" fullWidth value={look.lines} onChange={(v) => set({ lines: v as typeof look.lines })} options={[{ value: "off", label: "Off" }, { value: "tubes", label: "Tubes" }, { value: "particles", label: "Particles" }]} /></Field>
      <Select label="Slice" value={look.slice} onChange={(v) => set({ slice: v as typeof look.slice })} options={[{ value: "off", label: "Off" }, { value: "speed", label: "Air speed" }, { value: "pressure", label: "Pressure" }]} />
      {look.slice !== "off" && <Field label="Cut across"><SegmentedControl aria-label="Cut across" size="sm" fullWidth value={look.axis} onChange={(v) => set({ axis: v as typeof look.axis })} options={[{ value: "x", label: "X" }, { value: "y", label: "Y" }, { value: "z", label: "Z" }]} /></Field>}
      <p className="note small">Look inside (X) cuts the walls open.</p>
    </Section>
  );
}
