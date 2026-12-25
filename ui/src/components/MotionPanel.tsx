import { useEffect, useMemo, useRef, useState, useSyncExternalStore, type ReactNode } from "react";
import { Button } from "@/components/ui/button";
import { SegmentedControl } from "@/components/ui/segmented-control";
import { Select } from "@/components/ui/select";
import { figure, heldBack } from "@/lib/sim";
import { isTurning, outline, peak, touches, type JointSeries, type MotionState, type Player } from "@/lib/motion";
import { Icons } from "./icons";
import { Section } from "./Section";
import { Chart, Field, Notice, Running, Withheld } from "./SimParts";

type Props = {
  head: ReactNode;
  motion: MotionState | null;
  /** Null when the model has no joints. */
  joints: number | null;
  /** The clock the view plays from. */
  player: Player | null;
  stale: boolean; busy: boolean;
  onRun: () => void; onStop: () => void; onAsk: () => void;
  /** Take a part's loads at this moment to the stress check. */
  onStress: (part: string, at: number) => void;
};

/** What each chart is called, its unit, and what it means. */
const SHOWS = {
  place: { label: "Position", series: "angle_or_mm", names: ["angle_or_mm"], unit: (t: boolean) => (t ? "°" : "mm"), about: "How far it has turned or slid from where it was built." },
  speed: { label: "Speed", series: "speed", names: ["speed"], unit: (t: boolean) => (t ? "rpm" : "mm/s"), about: "How fast it turns or slides." },
  torque: { label: "Torque", series: "torque_nm", names: ["torque_nm"], unit: () => "N m", about: "What turns it: motor, springs, gears, rubbing and stops together. On a slide, the turning force it must carry." },
  power: { label: "Power", series: "power_w", names: ["power_w"], unit: () => "W", about: "The work its motor puts in each second. Below nought the motor is braking." },
} as const;
type Show = keyof typeof SHOWS;

export function MotionPanel({ head, motion, joints, player, stale, busy, onRun, onStop, onAsk, onStress }: Props) {
  const run = !!motion?.running, r = run || stale ? null : motion?.report ?? null, began = useRef(0);
  if (run && !began.current) began.current = Date.now();
  if (!run) began.current = 0;
  return (
    <section className="panel side" aria-label="Motion">
      {head}
      <div className="panel-body">
        {joints === null && <p className="note">Nothing in this model is joined to move yet. The example Crank press shows how hinges, slides and motors are written, and an agent can add them to yours.</p>}
        {joints !== null && !r && !run && <p className="note">{joints ? `${joints} ${joints === 1 ? "joint" : "joints"} in this model.` : "Parts of this model can move freely."} Run it to see the parts move, what each motor must give, and what bumps into what.</p>}
        {run && <Running title="Working out the movement" progress={motion!.progress} since={began.current} />}
        {stale && !run && motion?.report && <Notice level="warn">The model changed after this run. Run it again to see how it moves now.</Notice>}
        {r && motion!.track && player && <><Playback motion={motion!} player={player} /><Joints motion={motion!} player={player} /><Bears motion={motion!} player={player} onStress={onStress} /><About motion={motion!} /></>}
      </div>
      <footer className="panel-foot">
        {motion?.error && !run && motion.error !== "Stopped." && <Notice level="bad">{motion.error}</Notice>}
        {run ? <Button variant="secondary" icon={Icons.stop} onClick={onStop}>Stop</Button>
          : joints === null ? <Button icon={Icons.spark} disabled={busy} onClick={onAsk}>Ask the agent to add joints</Button>
          : <Button disabled={busy} onClick={onRun}>{r ? "Run again" : "Run the movement"}</Button>}
      </footer>
    </section>
  );
}

/** Play, pause, scrub and speed. The slider and the clock are moved by hand, so playing never re-renders React. */
export function Playback({ motion, player }: { motion: MotionState; player: Player }) {
  const playing = useSyncExternalStore((f) => player.watch(f), () => player.playing, () => false);
  const [speed, setSpeed] = useState(String(player.speed));
  const bar = useRef<HTMLInputElement>(null), clock = useRef<HTMLOutputElement>(null), end = player.end;
  const time = (t: number) => `${t.toFixed(2)} s`;
  useEffect(() => {
    const put = () => { if (bar.current) { bar.current.value = String(player.at); bar.current.setAttribute("aria-valuetext", time(player.at)); } if (clock.current) clock.current.value = time(player.at); };
    put();
    return player.watch(put);
  }, [player]);
  const hits = useMemo(() => touches(motion.report!.hits, end / 60), [motion.report, end]);
  return (
    <Section id="motion-play" title="Play">
      <div className="play">
        <Button variant="secondary" size="sm" icon={playing ? Icons.pause : Icons.play} onClick={() => (playing ? player.pause() : player.play())}>{playing ? "Pause" : "Play"}</Button>
        <output ref={clock}>{time(player.at)}</output><span>of {time(end)}</span>
      </div>
      <div className="scrub">
        <input ref={bar} type="range" aria-label="Time" min={0} max={end} step={end / 1000 || 1} defaultValue={player.at} onChange={(e) => { player.pause(); player.seek(+e.target.value); }} />
        <div className="scrub-hits" aria-hidden="true">{hits.map((h, i) => <i key={i} style={{ left: `${(h.time / (end || 1)) * 100}%`, width: `${((h.until - h.time) / (end || 1)) * 100}%` }} />)}</div>
      </div>
      <Field label="Speed"><SegmentedControl aria-label="Speed" size="sm" fullWidth value={speed} onChange={(v) => { player.speed = +v; setSpeed(v); }} options={[{ value: "0.1", label: "0.1×" }, { value: "0.25", label: "¼×" }, { value: "1", label: "Real" }, { value: "2", label: "2×" }]} /></Field>
      {hits.length > 0 ? (
        <Field label={`${hits.length} ${hits.length === 1 ? "collision" : "collisions"}`} hint="Marked red on the timeline. Choose one to go to it.">
          {hits.slice(0, 8).map((h, i) => <button key={i} className="hit" onClick={() => { player.pause(); player.seek(h.time); }}><span>{h.a} and {h.b}</span><small>{time(h.time)}, {figure(h.depth_mm)} mm deep</small></button>)}
          {hits.length > 8 && <p className="note small">And {hits.length - 8} more.</p>}
        </Field>
      ) : <p className="note small">Nothing bumped into anything.</p>}
    </Section>
  );
}

/** Each joint with its peaks, and the chosen one over time. */
export function Joints({ motion, player }: { motion: MotionState; player: Player }) {
  const r = motion.report!, [at, setAt] = useState(0), [show, setShow] = useState<Show>("place");
  const now = useMemo(() => ({ at: () => player.at, watch: (f: () => void) => player.watch(f) }), [player]);
  const j: JointSeries | undefined = r.joints[at] ?? r.joints[0];
  if (!j) return null;
  const s = SHOWS[show], turns = isTurning(j.kind), why = heldBack(r.withheld, ...s.names), shared = heldBack(r.withheld, "force_n");
  const top = (key: "force_n" | "torque_nm" | "power_w" | "motor", unit: string) => { const no = heldBack(r.withheld, key); return no ? <dd data-warn title={no}>Withheld</dd> : <dd>{figure(peak(j[key]))} {unit}</dd>; };
  return (
    <Section id="motion-joints" title="Joints">
      <Select label="Joint" value={String(r.joints.indexOf(j))} onChange={(v) => setAt(+v)} options={r.joints.map((x, i) => ({ value: String(i), label: x.name }))} />
      <p className="note small">{j.kind}, between {j.a} and {j.b}.</p>
      <dl className="facts">
        <div><dt>Most force through it</dt>{top("force_n", "N")}</div>
        <div><dt>Most torque</dt>{top("torque_nm", "N m")}</div>
        {r.motors.includes(j.name) && <><div><dt>Its motor must give</dt>{top("motor", turns ? "N m" : "N")}</div>
          <div><dt>Most motor power</dt>{peak(j.power_w) < 0 && !heldBack(r.withheld, "power_w") ? <dd>{figure(-peak(j.power_w))} W, braking</dd> : top("power_w", "W")}</div></>}
      </dl>
      {shared && <p className="note small">Force withheld: {shared}</p>}
      <SegmentedControl aria-label="Chart" size="sm" fullWidth value={show} onChange={(v) => setShow(v as Show)} options={(Object.keys(SHOWS) as Show[]).map((k) => ({ value: k, label: k === "place" && turns ? "Angle" : SHOWS[k].label }))} />
      {why ? <Withheld what={s.label} why={why} /> : <Chart lines={[{ name: j.name, points: outline(motion.track!.times, j[s.series]) }]} x="Seconds" y={`${show === "place" && turns ? "Angle" : s.label}, ${s.unit(turns)}`} zero now={now} />}
      <p className="note small">{s.about}</p>
    </Section>
  );
}

/** From the movement to the stress check: one part, as it is loaded at the moment on show. */
function Bears({ motion, player, onStress }: { motion: MotionState; player: Player; onStress: Props["onStress"] }) {
  const names = [...new Set(motion.report!.parts.map((p) => p.name))], [part, setPart] = useState(names[0] ?? "");
  if (!names.length) return null;
  return (
    <Section id="motion-stress" title="Does a part hold?" closed>
      <p className="note small">Stop at the hardest moment, then check one part with everything its joints do to it there.</p>
      <Select label="Part" value={names.includes(part) ? part : names[0]} onChange={setPart} options={names.map((n) => ({ value: n, label: n }))} />
      <Button variant="secondary" size="sm" icon={Icons.bed} onClick={() => { player.pause(); onStress(names.includes(part) ? part : names[0], player.at); }}>Check it at this moment</Button>
    </Section>
  );
}

function About({ motion }: { motion: MotionState }) {
  const r = motion.report!, no = heldBack(r.withheld, "energy_drift");
  return (
    <Section id="motion-about" title="About this run" closed>
      <dl className="facts">
        <div><dt title="Work that appeared or vanished without a cause: the smaller, the better the run">Energy lost by the sums</dt>{no ? <dd data-warn title={no}>Withheld</dd> : <dd>{figure(r.energy_drift * 100)}%</dd>}</div>
        <div><dt>Took</dt><dd>{r.seconds < 1 ? "under 1 s" : `${r.seconds.toFixed(0)} s`}</dd></div>
      </dl>
      {r.notes.map((n) => <p key={n} className="note small">{n}</p>)}
    </Section>
  );
}
