import type { Vec3 } from "@/lib/api";
import { Select } from "@/components/ui/select";
import { Switch } from "@/components/ui/switch";
import { figure, heldBack } from "@/lib/sim";
import type { Spinner, Spun } from "@/lib/motion";
import { Section } from "./Section";
import { Chart, Notice, said, Withheld } from "./SimParts";
import { Slider } from "./Slider";

const AXES: [string, string, Vec3][] = [["x", "Left to right (x)", [1, 0, 0]], ["y", "Front to back (y)", [0, 1, 0]], ["z", "Up and down (z)", [0, 0, 1]]];
const axisOf = (a: Vec3) => AXES[a.reduce((m, v, i) => (Math.abs(v) > Math.abs(a[m]) ? i : m), 0)][0];

/** Which parts spin in the wind, about what and how fast. Goes in the wind tunnel's setup. */
export function SpinSetup({ parts, spinners, onChange }: { parts: { name: string; centre: Vec3; /** The way it is thinnest, as a fan or a wheel is along its shaft. */ thin: Vec3 }[]; spinners: Spinner[]; onChange: (s: Spinner[]) => void }) {
  return (
    <Section id="flow-spin" title="Parts that spin" closed summary={spinners.length ? spinners.map((s) => `${s.name} at ${Math.abs(s.rpm).toLocaleString("en")} rpm`).join(", ") + "." : "None. For propellers, fans and wheels."}>
      {parts.map((p) => {
        const s = spinners.find((x) => x.name === p.name), to = (v: Partial<Spinner>) => onChange(spinners.map((x) => (x === s ? { ...x, ...v } : x)));
        return (
          <div className="push" key={p.name}>
            <Switch size="sm" placement="end" label={p.name} checked={!!s} onChange={(e) => onChange(e.target.checked ? [...spinners, { name: p.name, axis: p.thin, centre_mm: p.centre, rpm: 3000, inertia_kg_m2: null }] : spinners.filter((x) => x !== s))} />
            {s && <>
              <Select label="Its shaft runs" size="sm" value={axisOf(s.axis)} onChange={(v) => to({ axis: AXES.find((a) => a[0] === v)![2] })} options={AXES.map(([value, label]) => ({ value, label }))} />
              <Slider label="Turns a minute" unit="rpm" value={Math.abs(s.rpm)} min={0} max={Math.abs(s.rpm) > 20000 ? 120000 : 20000} step={50} onCommit={(v) => to({ rpm: s.rpm < 0 ? -v : v })} />
              <Switch size="sm" placement="end" label="The other way round" description="Off: anticlockwise, seen with the shaft pointing at you" checked={s.rpm < 0} onChange={() => to({ rpm: -s.rpm })} />
            </>}
          </div>
        );
      })}
      {spinners.length > 0 && <p className="note small">The view turns them slowly enough to follow, not at their real speed.</p>}
    </Section>
  );
}

/** Thrust, torque and power of each part that spun. */
export function SpinResult({ spun, withheld }: { spun: Spun[]; withheld: string[] }) {
  if (!spun.length) return null;
  return (
    <Section id="flow-spun" title="What the spinning gives">
      {spun.map((s) => {
        const no = (what: string) => heldBack(withheld, `${what} of ${s.name}`), thrust = no("thrust_n"), torque = no("torque_nm"), power = no("power_w");
        return (
          <div className="push" key={s.name}>
            <b>{s.name}</b>
            <dl className="facts">
              <div><dt>Turns at</dt><dd>{Math.round(Math.abs(s.rpm)).toLocaleString("en")} rpm</dd></div>
              <div><dt title="The push along its shaft">Thrust</dt>{thrust ? <dd data-warn>Withheld</dd> : <dd>{said(s.thrust_n)}</dd>}</div>
              {/* The thrust is part of it, so it goes when that does. */}
              <div><dt title="The whole push of the air on it: left and right, front and back, up and down">Push along x, y, z</dt>{thrust ? <dd data-warn>Withheld</dd> : <dd>{s.force_n.map(said).join(", ")}</dd>}</div>
              <div><dt title="How hard the air resists the turning">Torque</dt>{torque ? <dd data-warn>Withheld</dd> : <dd>{figure(s.torque_nm)} N m</dd>}</div>
              <div><dt>{s.power_w < 0 && !power ? "Power from the air" : "Power it needs"}</dt>{power ? <dd data-warn>Withheld</dd> : <dd>{figure(Math.abs(s.power_w))} W</dd>}</div>
              <div><dt title="The speed of its tips against the speed of sound">Tip speed</dt><dd>Mach {s.tip_mach.toFixed(2)}</dd></div>
            </dl>
            {[...new Map([["Thrust", thrust], ["Torque", torque], ["Power", power]].filter((x) => x[1]).map((x) => [x[1]!, x[0]!])).keys()].map((why) => <Withheld key={why} what={[["Thrust", thrust], ["Torque", torque], ["Power", power]].filter((x) => x[1] === why).map((x) => x[0]).join(", ")} why={why} />)}
            {s.tip_mach > 0.7 && !thrust && <Notice level="warn">Its tips pass Mach 0.7, where shock waves form that this tunnel does not model.</Notice>}
            {!thrust && <Chart lines={[{ name: "Thrust", points: s.history.map((h) => [h[0], h[1]]) }]} x="Seconds" y="Thrust, N" zero />}
          </div>
        );
      })}
    </Section>
  );
}
