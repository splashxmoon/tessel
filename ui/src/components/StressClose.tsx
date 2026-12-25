import { useMemo, useState, useSyncExternalStore } from "react";
import { Button } from "@/components/ui/button";
import { SegmentedControl } from "@/components/ui/segmented-control";
import type { Vec3 } from "@/lib/api";
import { figure, heldBack, moved, safetyText, safetyWords, type StressState } from "@/lib/sim";
import { across } from "@/lib/strength";
import { band, caseName, caseSafety, hardest, long, often, place, readAt, readLine, tips, trusted, wayUp, within, type Tip } from "@/lib/strengthsays";
import { MOST_CASES, stressStore } from "@/lib/stressview";
import "../stress.css";
import { Icons } from "./icons";
import { Section } from "./Section";
import { Chart, Field, Notice } from "./SimParts";
import type { Unit } from "./StressSetup";

/** What came out of the stress check past its three main figures: what to
 *  change, and for who wants to look closer, values anywhere on the part,
 *  load cases side by side and how the answer settled. */

const level = (s: number) => { const l = safetyWords(s).level; return l === "good" ? undefined : l; };
const size = (mm: number, inches: boolean) => (inches ? long(mm, true) : moved(mm));

/** What to change, most pressing first. */
export function Change({ stress, unit, onAct }: { stress: StressState; unit: Unit; onAct: (act: NonNullable<Tip["act"]>) => void }) {
  const list = tips(stress, unit === "in");
  if (!list.length) return null;
  return (
    <Section id="stress-change" title="What to change">
      <ul className="tips">
        {list.map((t) => <li key={t.text} data-level={t.level}>{t.text}{t.act && <button className="link" onClick={() => onAct(t.act!)}>{"up" in t.act ? "Set it that way and check again" : "Check in fine detail"}</button>}</li>)}
      </ul>
    </Section>
  );
}

/** Prints, loads that come and go, yielding: only what was asked for or what came up. */
export function Beyond({ stress, unit }: { stress: StressState; unit: Unit }) {
  const m = stress.report?.more, w = stress.withheld;
  if (!m || heldBack(w, "all") || !stress.report!.settled) return null;
  const { print, life, past } = m;
  if (!print && !life && !past) return null;
  return (
    <>
      {past && <Notice level="warn">{Math.max(0.1, 100 * past.share).toFixed(past.share < 0.1 ? 1 : 0)}% of the material is worked past its strength. {past.says}</Notice>}
      {print && (
        <Section id="stress-print" title="As it is printed">
          <div className="pull"><b data-level={safetyWords(print.safety[0]).level}>{safetyText(print.safety[0]) === safetyText(print.safety[1]) ? safetyText(print.safety[0]) : `${safetyText(print.safety[0])} to ${safetyText(print.safety[1])}`}</b>
            <p>Safety factor of the print. {print.layers_first ? "The layers part first." : "The plastic gives before the layers part."} How well layers stick differs from print to print, so this is a range.</p></div>
          <table className="grid-of"><thead><tr><th>Points up</th><th>At worst</th><th>At best</th></tr></thead>
            <tbody>{print.ways.map((v, i) => <tr key={i}><td>{wayUp(v.up)}{i === 0 && ", strongest"}</td><td data-level={level(v.safety[0])}>{safetyText(v.safety[0])}</td><td>{safetyText(v.safety[1])}</td></tr>)}</tbody></table>
          <p className="note small">Between its layers it is taken as {Math.round(print.across[0] * 100)} to {Math.round(print.across[1] * 100)}% as strong as along them. From {print.source}.</p>
        </Section>
      )}
      {life && (
        <Section id="stress-life" title="When the load comes and goes">
          <div className="pull"><b data-level={{ yes: "good", maybe: "warn", no: "bad" }[life.enough]}>{{ yes: "It lasts", maybe: "It may not last", no: "It cracks too soon" }[life.enough]}</b>
            <p>It takes the load {band(life.times)}. You asked for {often(life.wanted)}.</p></div>
          <p className="note small">The first crack is likely at {place(life.at, unit === "in")}, where the stress swings {figure(life.amplitude_mpa)} MPa either way on top of a steady {life.mean_mpa < 0 ? "press" : "pull"} of {figure(Math.abs(life.mean_mpa))} MPa. The steady part adds up all three directions{print ? ", and both count that layers are weaker" : ""}.</p>
          {life.factors.length > 0 && <dl className="facts">{life.factors.map(([why, k]) => <div key={why}><dt>{why[0].toUpperCase() + why.slice(1)}</dt><dd>× {figure(k)}</dd></div>)}</dl>}
          <p className="note small">Tests of the same material scatter widely, so this is a band and no promise. From {life.source}.</p>
        </Section>
      )}
    </>
  );
}

/** Each part, each joint and each screw of a check of several. */
export function Together({ stress, unit }: { stress: StressState; unit: Unit }) {
  const m = stress.report?.more, inches = unit === "in", noStress = heldBack(stress.withheld, "max_stress_mpa"), noMove = heldBack(stress.withheld, "max_move_mm");
  if (!m || !m.parts.length || heldBack(stress.withheld, "all") || !stress.report!.settled) return null;
  return (
    <Section id="stress-parts" title="Part by part">
      <table className="grid-of"><thead><tr><th>Part</th><th>MPa</th><th>Safety</th><th>Moves</th></tr></thead>
        <tbody>{m.parts.map((p) => <tr key={p.name}><td title={`${p.material}, worked hardest at ${place(p.max_stress_at, inches)}`}>{p.name}</td><td>{noStress ? "–" : figure(p.max_stress_mpa)}</td><td data-level={noStress ? undefined : level(p.safety)}>{noStress ? "–" : safetyText(p.safety)}</td><td>{noMove ? "–" : size(p.max_move_mm, inches)}</td></tr>)}</tbody></table>
      {noStress && <p className="note small">The stress in each part is withheld for the same reason as above.</p>}
      {m.joints.length > 0 && <>
        <table className="grid-of"><thead><tr><th>Where they meet</th><th>Press</th><th>Along</th><th>Closed</th></tr></thead>
          <tbody>{m.joints.map((j, i) => <tr key={i}><td>{j.a} and {j.b}</td><td>{figure(j.press_n)} N</td><td>{figure(j.along_n)} N</td><td data-level={j.fit === "touch" && j.closed < 0.5 ? "warn" : undefined}>{j.fit === "touch" ? `${Math.round(j.closed * 100)}%` : "Glued"}</td></tr>)}</tbody></table>
        <p className="note small">What passes from one part to the other. Below zero it pulls. Closed is how much of the face still presses.{m.joints.some((j) => j.sliding > 0.02) && ` ${m.joints.filter((j) => j.sliding > 0.02).map((j) => `Where ${j.a} meets ${j.b}, bits of the face rub by up to ${size(j.slip_mm, inches)}`).join(". ")}.`}</p>
      </>}
      {m.screws.length > 0 && <>
        <table className="grid-of"><thead><tr><th>Screw</th><th>Pull</th><th>Across</th><th>Safety</th></tr></thead>
          <tbody>{m.screws.map((w, i) => <tr key={i}><td>{i + 1}, {w.size} {w.class}</td><td>{figure(w.pull_n)} N</td><td>{figure(w.shear_n)} N</td><td data-level={level(w.safety)}>{safetyText(w.safety)}</td></tr>)}</tbody></table>
        <p className="note small">With the loads on, against the stress each screw is tested to. The thread in the part it bites into is not checked: let it reach at least {m.screws.length === 1 ? `${long(1.5 * across(m.screws[0].size), inches)}` : "one and a half times its size"} deep in metal, and twice that in plastic.</p>
      </>}
    </Section>
  );
}

/** Read the answer at spots and along a line picked in the view. */
function Reading({ unit, stress: st, off }: { unit: Unit; stress: StressState; off: boolean }) {
  const withheld = st.withheld;
  const { answer, probes, line, picking, look } = useSyncExternalStore(stressStore.subscribe, stressStore.get), [what, setWhat] = useState<"stress" | "move">("stress"), inches = unit === "in";
  const noStress = heldBack(withheld, "max_stress_mpa"), noMove = heldBack(withheld, "max_move_mm"), grid = answer?.load ? answer.grid : null;
  const along = useMemo(() => (grid && line.length === 2 ? readLine(grid, line[0], line[1]) : null), [grid, line]);
  const sure = useMemo(() => (grid ? trusted(st, grid) : () => false), [grid, st]);
  if (!grid) return <p className="note small">The answer is not in the view yet.</p>;
  const k = inches ? 25.4 : 1, part = !!noStress && !!st.report?.more?.clear, gone = what === "stress" ? !part && noStress : noMove;
  const pick = (p: "probe" | "line") => { if (look.show === "off") stressStore.look({ show: "stress" }); stressStore.pick(picking === p ? null : p); };
  return (
    <>
      <Field label="Read at a spot">
        {probes.map((p, i) => { const v = readAt(grid, p.p); return <div className="pick" key={p.id}><span>{i + 1}. {!v ? "No material here" : `${!sure(p.p as Vec3, v) ? (part ? "stress withheld, too near a sharp spot" : "stress withheld") : `${figure(v.stress)} MPa`}, ${noMove ? "movement withheld" : `moves ${size(v.move, inches)}`}`}<small>at {place(p.p as Vec3, inches)}</small></span><button className="link quiet" aria-label={`Remove spot ${i + 1}`} onClick={() => stressStore.unprobe(p.id)}>Remove</button></div>; })}
        <Button variant="secondary" size="sm" icon={Icons.pointer} aria-pressed={picking === "probe"} disabled={off} onClick={() => pick("probe")}>{picking === "probe" ? "Done reading" : "Pick a spot"}</Button>
        {picking === "probe" && <p className="note small" role="status">Click anywhere on the part. The bend is not drawn while you pick.</p>}
      </Field>
      <Field label="Read along a line">
        {along && <>
          <SegmentedControl aria-label="Along the line" size="sm" fullWidth value={what} onChange={(v) => setWhat(v as "move")} options={[{ value: "stress", label: "Stress" }, { value: "move", label: "Movement" }]} />
          {gone ? <p className="note small">The figures are withheld: {gone}.</p> : along.some((p) => p.at) ? <Chart zero lines={pieces(along.map((p, i) => [p.mm / k, p.at && (what === "move" || sure(on(line, i / (along.length - 1)), p.at)) ? (what === "stress" ? p.at.stress : p.at.move / k) : NaN]))} x={`From A to B, ${unit}`} y={what === "stress" ? "Stress, MPa" : `Movement, ${unit}`} /> : <p className="note small">There is no material along this line.</p>}
          <p className="note small">Straight from A to B. Where it leaves the material the line stops, unless the gap is less than two cells wide.{part && what === "stress" && ` The stress is left out within ${long(st.report!.more!.clear!.off_mm, inches)} of holds, pushes and sharp corners.`}</p>
        </>}
        <Button variant="secondary" size="sm" icon={Icons.path} aria-pressed={picking === "line"} disabled={off} onClick={() => pick("line")}>{picking === "line" ? "Never mind" : along ? "Pick another line" : "Pick a line"}</Button>
        {picking === "line" && <p className="note small" role="status">{line.length ? "Now click where it ends." : "Click where the line begins."}</p>}
      </Field>
    </>
  );
}
const on = ([a, b]: Vec3[], t: number) => a.map((v, k) => v + (b[k] - v) * t) as Vec3;
/** A line with gaps as one line for each stretch, all of one look. */
function pieces(all: [number, number][]) {
  const out: { name: string; look: number; points: [number, number][] }[] = [];
  let open = false;
  for (const p of all) { if (!Number.isFinite(p[1])) { open = false; continue; } if (!open) { out.push({ name: "", look: 0, points: [] }); open = true; } out.at(-1)!.points.push(p); }
  return out.filter((l) => l.points.length > 1);
}

/** Answers kept side by side. */
function Cases({ stress, unit }: { stress: StressState; unit: Unit }) {
  const { cases, showing, setup } = useSyncExternalStore(stressStore.subscribe, stressStore.get), worst = hardest(cases), kept = cases.some((c) => c.state.field === stress.field && c.state.model === stress.model);
  return (
    <Field label="Compare load cases" hint={cases.length ? undefined : "Keep this answer, change the pushes and check again. Then both stand side by side here."}>
      {cases.map((c) => {
        const s = caseSafety(c.state), r = c.state.report!, old = c.state.model !== stress.model;
        return (
          <div className="case" key={c.id} data-on={showing === c.id || undefined}>
            <input aria-label="Name of this case" value={c.name} onChange={(e) => stressStore.rename(c.id, e.target.value)} />
            <p>{s ? <>Safety <b data-level={level(s.value)}>{safetyText(s.value)}</b>{s.off && " a little way off a sharp spot"}</> : "Safety withheld"}{!heldBack(c.state.withheld, "max_stress_mpa") && `, ${figure(r.max_stress_mpa)} MPa`}{!heldBack(c.state.withheld, "max_move_mm") && `, moves ${size(r.max_move_mm, unit === "in")}`}.{worst === c.id && " The hardest of these."}{old && " For the shape as it was before."}</p>
            <nav>
              {c.data && !old && <button className="link" aria-pressed={showing === c.id} onClick={() => stressStore.showCase(showing === c.id ? null : c.id)}>{showing === c.id ? "Show the last check" : "Show"}</button>}
              <button className="link" onClick={() => stressStore.set(c.setup)}>Use its pushes</button>
              <button className="link quiet" aria-label={`Remove ${c.name}`} onClick={() => stressStore.drop(c.id)}>Remove</button>
            </nav>
          </div>
        );
      })}
      <Button variant="secondary" size="sm" icon={Icons.copy} disabled={kept || showing !== null || cases.length >= MOST_CASES} onClick={() => stressStore.keep(caseName(setup), stress)}>{kept ? "This answer is kept" : cases.length >= MOST_CASES ? "Remove one to keep another" : "Keep this answer"}</Button>
    </Field>
  );
}

/** How the figures settle on finer and finer grids. */
function Settling({ stress, unit }: { stress: StressState; unit: Unit }) {
  const r = stress.report!, g = r.more?.grids ?? [], [what, setWhat] = useState<"stress" | "move">("stress"), k = unit === "in" ? 25.4 : 1;
  if (g.length < 2) return <p className="note small">There was no room for three grids, so how far off this is cannot be said.</p>;
  const lines = what === "move" ? [{ name: "", dots: true, points: g.map((v): [number, number] => [v.cells / 1000, v.max_move_mm / k]) }]
    : [{ name: "Top", dots: true, points: g.map((v): [number, number] => [v.cells / 1000, v.max_stress_mpa]) }, ...(g.every((v) => v.clear_mpa !== null) && g.some((v) => v.clear_mpa! < 0.999 * v.max_stress_mpa) ? [{ name: "Off", dots: true, points: g.map((v): [number, number] => [v.cells / 1000, v.clear_mpa!]) }] : [])];
  return (
    <Field label="How it settles">
      <SegmentedControl aria-label="How it settles" size="sm" fullWidth value={what} onChange={(v) => setWhat(v as "move")} options={[{ value: "stress", label: "Stress" }, { value: "move", label: "Movement" }]} />
      <Chart lines={lines} x="Thousand cells" y={what === "stress" ? "Highest stress, MPa" : `Most it moves, ${unit}`} />
      <p className="note small">{what === "stress" ? `Top is the highest anywhere${lines.length > 1 && r.more?.clear ? `, Off the highest more than ${long(r.more.clear.off_mm, unit === "in")} from holds, pushes and sharp inside corners` : ""}. ` : ""}A line that levels out can be trusted. One that keeps climbing has no true value.{within(what === "stress" ? r.stress_error : r.move_error) && ` By these grids it is within ${within(what === "stress" ? r.stress_error : r.move_error)}.`}</p>
    </Field>
  );
}

/** For who wants to look closer: one click away, never in the way. */
export function Closer({ stress, unit, off }: { stress: StressState; unit: Unit; off: boolean }) {
  const { cases } = useSyncExternalStore(stressStore.subscribe, stressStore.get), holds = stress.report?.more?.holds ?? [];
  return (
    <Section id="stress-closer" title="Look closer" closed summary={cases.length ? `${cases.length} ${cases.length === 1 ? "answer" : "answers"} kept. Read values, compare load cases, see how it settles.` : "Read values, compare load cases, see how it settles."}>
      <Cases stress={stress} unit={unit} />
      <Reading unit={unit} stress={stress} off={off} />
      <Settling stress={stress} unit={unit} />
      {holds.length > 0 && !heldBack(stress.withheld, "all") && (
        <Field label="What the holds push back with" hint="In N, along x, y and z.">
          <table className="grid-of"><thead><tr><th>Hold</th><th>x</th><th>y</th><th>z</th></tr></thead><tbody>{holds.map((h, i) => <tr key={i}><td>{stress.settings?.holds[i] === "Floor" ? "The bottom" : `Face ${i + 1 - +(stress.settings?.holds[0] === "Floor")}`}</td>{h.map((v, k) => <td key={k}>{figure(Math.abs(v) < 1e-3 * Math.hypot(...h) ? 0 : v)}</td>)}</tr>)}</tbody></table>
        </Field>
      )}
    </Section>
  );
}
