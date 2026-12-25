import { useEffect, useRef, useState, useSyncExternalStore, type ReactNode } from "react";
import { Button } from "@/components/ui/button";
import { SegmentedControl } from "@/components/ui/segmented-control";
import { Select } from "@/components/ui/select";
import { Switch } from "@/components/ui/switch";
import { call, type ModelInfo } from "@/lib/api";
import { figure, heatMeant, heldBack, lacking, LOOKS, moved, safetyText, safetyWords, SIMS, type SimId, type SimPoll, type StressState } from "@/lib/sim";
import { PRINT } from "@/lib/strength";
import { long, place, verdict, within } from "@/lib/strengthsays";
import { stressStore } from "@/lib/stressview";
import { Icons } from "./icons";
import { Section } from "./Section";
import { Field, Notice, Running, Withheld } from "./SimParts";
import { Slider } from "./Slider";
import { Beyond, Change, Closer, Together } from "./StressClose";
import { AlsoAsk, Holds, Meeting, Pushes, Spin, Step, type Unit } from "./StressSetup";
import { Folding, HeatInputs, HeatResult, TurnInputs, Vibration, type Folded, type HeatReport, type Shaken } from "./StressMore";

type Props = {
  head: ReactNode;
  model: ModelInfo | null;
  /** The material chosen for printing, used for parts that do not say theirs. */
  material: string;
  stress: StressState | null;
  /** How the window shows lengths. */
  unit: Unit;
  /** The model changed after the check. */
  stale: boolean;
  busy: boolean;
  /** The wind tunnel has run on this very model. */
  windy: boolean;
  /** The movement of this very model: how long it is and which parts move. Null when it has not run. */
  moving: { end: number; parts: string[] } | null;
  /** Heat, vibration and folding: how each stands, and its last answer. */
  sims: Record<SimId, SimPoll> | null;
  sums: { heat: HeatReport | null; shake: Shaken | null; buckle: Folded | null };
  /** Which way of ringing the view shows. */
  ring: number;
  onRing: (i: number) => void;
  onMore: (kind: "heat" | "shake" | "buckle") => void;
  onHalt: (kind: SimId) => void;
  onRun: () => void;
  onStop: () => void;
  onStrengthen: (what: string, lighter: boolean) => void;
};

const ABOUT = {
  load: "Say where the part is held and what pushes on it, to see whether it holds and how far it bends.",
  heat: "Say what warms the part and what cools it, to see how hot it gets.",
  shake: "Say where the part is held, to find the speeds at which it rings like a bell. Held nowhere, it is taken as hanging free.",
  buckle: "Say where a thin part is held and what presses on it, to see whether it folds sideways.",
};
const GO = { heat: ["Work out the heat", "Work it out again"], shake: ["Find how it shakes", "Find it again"], buckle: ["Check if it folds", "Check again"] };
const DETAIL: [string, string, string][] = [["quick", "Quick", "A second or two, for a first look."], ["normal", "Normal", "Up to half a minute. Good for most parts."], ["fine", "Fine", "A minute or more. For thin or curved walls, and small holes."]];

export function StressPanel({ head, model, material, stress: last, unit, stale, busy, windy, moving, sims, sums, ring, onRing, onMore, onHalt, onRun, onStop, onStrengthen }: Props) {
  const { setup: s, picking, look, times, test, heat, turns, cases, showing } = useSyncExternalStore(stressStore.subscribe, stressStore.get), set = stressStore.set;
  // A kept answer stands in for the last one while it is on show.
  const kept = cases.find((c) => c.id === showing), stress = kept && !last?.running ? kept.state : last;
  const [stuff, setStuff] = useState<string[]>([]);
  useEffect(() => { void call<string[]>("stress_materials").then(setStuff, () => {}); }, []);
  const sim = test === "load" ? null : sims?.[test] ?? null, sum = test === "load" ? null : sums[test];
  const run = test === "load" ? !!stress?.running : !!sim?.running, error = test === "load" ? stress?.error : sim?.error, old = test === "load" ? stale : !!sum && !sim?.fits;
  const r = test !== "load" || run || stale ? null : stress?.report ?? null, m = run || old ? null : sum, any = run || !!r || !!m;
  const hot = !!sims?.heat.fits && !!sums.heat && !heldBack(sums.heat.withheld, "max_c") && !sims.heat.running;
  const [setup, setSetup] = useState(!any);
  useEffect(() => { setSetup(!any); }, [any]);
  const began = useRef(0);
  if (run && !began.current) began.current = Date.now();
  if (!run) began.current = 0;
  const parts = model?.parts.filter((p) => !p.aid) ?? [], lacks = lacking(test, s, heat), size = model ? Math.hypot(...model.max.map((v, k) => v - model.min[k])) : 100;
  const held = s.holds.length + +s.floor, pushed = s.pushes.length + +(s.weight && s.moment === null) + +(s.wind && test === "load") + +s.heat + +(!!s.extra.spin && test !== "shake"), load = test === "load", apart = load && parts.length > 1 && !s.part && s.extra.between !== "", alone = "Only for one part, or all of them as one piece", count = (n: number, one: string) => `${n} ${one}${n === 1 ? "" : "s"}`;
  return (
    <section className="panel side" aria-label="Stress">
      {head}
      <div className="panel-body">
        <Field label="Look at"><SegmentedControl aria-label="Look at" size="sm" value={test} onChange={stressStore.test} options={LOOKS} /></Field>
        <Section id="stress-setup" title={test === "heat" ? "Heat in and out" : "Holds and pushes"} open={setup} onOpen={setSetup} summary={lacks ?? (test === "heat" ? `${[heat.watts ? `${heat.watts} W made in it` : "", heat.spots.length ? count(heat.spots.length, "face") : ""].filter(Boolean).join(", ")}, ${heat.around} °C round it.` : null) ?? (s.moment !== null ? `${s.part}, ${s.moment.toFixed(2)} s into the movement.` : null) ?? `${count(held, "hold")}, ${count(pushed, "push").replace("pushs", "pushes")}, ${apart && !s.material ? "each part in its own material" : `in ${s.material || r && stress?.material?.name || "its own material"}`}.`}>
          {!any && <p className="note">{ABOUT[test]}</p>}
          {parts.length > 1 && <Select label="Check" value={s.part || "*"} onChange={(v) => set({ part: v === "*" ? "" : v })} options={[{ value: "*", label: test === "load" ? "All the parts" : "All parts as one piece" }, ...parts.map((p) => ({ value: p.name, label: p.name }))]} />}

          {test === "heat" ? <HeatInputs heat={heat} picking={picking} off={!model || run} /> : <>
          {test === "shake" && <TurnInputs turns={turns} />}
          {(moving || s.moment !== null) && (
            <Field label="As the machine runs">
              <Switch size="sm" placement="end" label="Take its loads from the movement" description={moving ? "What its joints do to it, its weight, and how it speeds up and turns" : "Run the movement of this model first"} checked={s.moment !== null} disabled={!moving && s.moment === null}
                onChange={(e) => set(e.target.checked ? { moment: 0, part: moving!.parts.includes(s.part) ? s.part : moving!.parts[0] } : { moment: null })} />
              {s.moment !== null && moving && <Slider label="Moment" unit="s" value={Math.min(s.moment, moving.end)} min={0} max={moving.end} step={moving.end > 2 ? 0.01 : 0.001} onCommit={(v) => set({ moment: v })} />}
              {s.moment !== null && <p className="note small">These loads balance by themselves, so it needs no holds{test === "buckle" ? ", but to see if it folds, say where it is held" : ""}.</p>}
            </Field>
          )}
          {load && parts.length > 1 && !s.part && s.moment === null && <Meeting model={model!} unit={unit} off={!model || run} />}
          {(s.moment === null || held > 0 || test === "buckle") && <div className="field">
            <Step n={1} done={held > 0}>What holds it</Step>
            <Holds unit={unit} off={!model || run} rich={load} />
          </div>}

          <div className="field">
            <Step n={s.moment === null ? 2 : 1} done={pushed > 0 || s.moment !== null}>What pushes on it</Step>
            <Pushes unit={unit} off={!model || run} size={size} rich={load} />
            <Switch size="sm" placement="end" label="Its own weight" description={s.moment !== null ? "In the loads of the movement already" : undefined} checked={s.weight || s.moment !== null} disabled={s.moment !== null} onChange={(e) => set({ weight: e.target.checked })} />
            {s.moment === null && test !== "shake" && <Spin model={model} unit={unit} />}
            {load && <Switch size="sm" placement="end" label="The wind" description={apart ? alone : windy ? "The pressure from the last wind tunnel run" : "Run the wind tunnel on this model first"} checked={s.wind} disabled={(!windy || apart) && !s.wind} onChange={(e) => set({ wind: e.target.checked })} />}
            <Switch size="sm" placement="end" label="The heat" description={apart ? alone : hot ? "It swells, softens and weakens as warm as the last heat run made it" : "Work out the heat of this very part first"} checked={s.heat} disabled={(!hot || apart) && !s.heat} onChange={(e) => set({ heat: e.target.checked })} />
          </div>
          </>}

          <Select label="Made of" hint={apart && s.material ? "Every part is taken as this." : undefined} value={s.material || "*"} onChange={(v) => set({ material: v === "*" ? "" : v })} options={[{ value: "*", label: `What the model says, or ${material}` }, ...stuff.map((m) => ({ value: m, label: m }))]} />
          <Field label="Detail" hint={`${DETAIL.find((d) => d[0] === s.detail)?.[2]}${test === "shake" || test === "buckle" ? " This sum takes several times longer than the stress." : ""}`}><SegmentedControl aria-label="Detail" size="sm" fullWidth value={s.detail} onChange={(v) => set({ detail: v })} options={DETAIL.map(([value, label]) => ({ value, label }))} /></Field>
          {load && <AlsoAsk />}
        </Section>

        {run && <Running title={test === "load" ? "Working out the stress" : SIMS[test].what} progress={test === "load" ? stress!.progress : sim!.progress} since={began.current} />}
        {old && !run && (test !== "load" || stress?.report) && <Notice level="warn">The model changed after the last check. Run it again to see how it does now.</Notice>}
        {m && <p className="note small">{m.what[0].toUpperCase() + m.what.slice(1)}, in {m.material}.</p>}
        {m && "careful" in m && m.careful.map((c) => <Notice key={c} level="warn">{c}</Notice>)}
        {m && "max_c" in m && <HeatResult heat={m} asked={heatMeant(sim?.ask, heat)} />}
        {m && "modes" in m && <Vibration modes={m.modes} spin={m.spin} at={ring} onAt={onRing} />}
        {m && "buckling" in m && <Folding buckling={m.buckling} />}
        {r && kept && <Notice level="warn" action={<button className="link" onClick={() => stressStore.showCase(null)}>Show the last check</button>}>This is the answer you kept as {kept.name}.</Notice>}
        {r && stress!.careful.map((c) => <Notice key={c} level="warn">{c}</Notice>)}
        {r && <StressResult stress={stress!} unit={unit} busy={busy} onStrengthen={onStrengthen} />}
        {r && <Change stress={stress!} unit={unit} onAct={(act) => { if ("up" in act) stressStore.more({ print: { ...(s.extra.print ?? PRINT), up: act.up } }); else set({ detail: act.detail }); onRun(); }} />}
        {r && <Beyond stress={stress!} unit={unit} />}
        {r && <Together stress={stress!} unit={unit} />}
        {r && (
          <Section id="stress-show" title="In the view">
            <Field label="Colour by"><SegmentedControl aria-label="Colour by" size="sm" fullWidth value={look.show} onChange={(v) => stressStore.look({ show: v as typeof look.show })} options={[{ value: "stress", label: "Stress" }, { value: "move", label: "Movement" }, { value: "off", label: "Off" }]} /></Field>
            {look.show === "stress" && (
              <Field label="Red means" hint={look.scale === "limit" ? "Red is where the material gives way, so a strong part stays blue." : "Red is the most worked spot, however strong the part is."}>
                <SegmentedControl aria-label="Red means" size="sm" fullWidth value={look.scale} onChange={(v) => stressStore.look({ scale: v as typeof look.scale })} options={[{ value: "part", label: "Highest here" }, { value: "limit", label: "Gives way" }]} />
              </Field>
            )}
            {look.show !== "off" && (
              <div className="field">
                <Slider label="Show the bend" unit="%" value={Math.round(look.bend * 100)} min={0} max={200} step={5} origin={100} onLive={(v) => stressStore.look({ bend: v / 100 })} onCommit={(v) => stressStore.look({ bend: v / 100 })} />
                <p className="note small">{times > 1 ? `Drawn ${times.toLocaleString("en")} times larger than it really is.` : times === 1 ? "Drawn at its real size." : "Drawn without the bend."}</p>
              </div>
            )}
          </Section>
        )}
        {r && <Closer stress={stress!} unit={unit} off={run} />}
        {r && <StressDetails stress={stress!} unit={unit} />}
      </div>
      <footer className="panel-foot">
        {error && !run && error !== "Stopped." && <Notice level="bad">{error}</Notice>}
        {run ? <Button variant="secondary" icon={Icons.stop} onClick={() => (test === "load" ? onStop() : onHalt(test))}>Stop</Button> : <>
          {lacks && <p className="note small">{lacks}</p>}
          <Button onClick={() => (test === "load" ? onRun() : onMore(test))} disabled={busy || !!lacks}>{test === "load" ? (r ? "Check again" : "Check the stress") : GO[test][m ? 1 : 0]}</Button>
        </>}
      </footer>
    </section>
  );
}

/** Does it hold, how hard is it worked and how far does it bend. */
export function StressResult({ stress, unit = "mm", busy, onStrengthen }: { stress: StressState; unit?: Unit; busy: boolean; onStrengthen: (what: string, lighter: boolean) => void }) {
  const r = stress.report!, w = stress.withheld, noSafety = heldBack(w, "safety"), noStress = heldBack(w, "max_stress_mpa"), noMove = heldBack(w, "max_move_mm");
  const words = safetyWords(r.safety), m = stress.material, several = (r.more?.parts.length ?? 0) > 1, limit = m && !several && !r.more?.print ? m.strength_mpa * m.across_layers : null, inches = unit === "in";
  // Held back by a sharp corner or a hold's edge: a little way off, it can still be told.
  const clear = noSafety && !noMove && r.settled && !heldBack(w, "all") ? r.more?.clear ?? null : null, off = clear && safetyWords(clear.safety);
  // What it says on top also counts repeats and screws; a kind word about a steady load would mislead under it.
  const top = verdict(stress, clear ? clear.safety : r.safety, !!clear), about = (w: { level: string; about: string }) => (top.level === w.level ? w.about : "That is for a load that comes once and stays.");
  const lighter = !noSafety && r.safety >= 3 && top.level === "good";
  const give = (e: number | null | undefined) => within(e) && <small className="note"> ± {within(e)}</small>;
  return (
    <Section id="stress-result" title="Does it hold?">
      {clear && off && (
        <div className="pull">
          <b data-level={top.level}>{top.title}</b>
          <p>Safety factor <strong>{safetyText(clear.safety)}</strong>, read more than {long(clear.off_mm, inches)} away from sharp spots: {figure(clear.stress_mpa)} MPa at {place(clear.at, inches)}. {clear.error !== null && `Within ${within(clear.error)}. `}{about(off)}</p>
        </div>
      )}
      {noSafety ? <Withheld what={clear ? "Safety factor right at the sharpest spot" : "Safety factor"} why={noSafety} /> : (
        <div className="pull">
          <b data-level={top.level}>{top.title}</b>
          <p>Safety factor <strong>{safetyText(r.safety)}</strong>: {r.safety >= 1 ? `it would take ${r.safety >= 100 ? "over 100" : safetyText(r.safety)} times this load to make it give way.` : `it gives way at ${Math.round(r.safety * 100)}% of this load.`} {about(words)}</p>
        </div>
      )}
      <dl className="facts">
        <div><dt>Highest stress</dt>{noStress ? <dd data-warn title={noStress}>Withheld</dd> : <dd>{figure(r.max_stress_mpa)} MPa{give(r.stress_error)}</dd>}</div>
        {limit && <div><dt title={m!.across_layers < 1 ? "Between its layers, where a print is weakest" : undefined}>Gives way at</dt><dd>{figure(limit)} MPa</dd></div>}
        <div><dt>Moves at most</dt>{noMove ? <dd data-warn title={noMove}>Withheld</dd> : <dd>{inches ? long(r.max_move_mm, true) : moved(r.max_move_mm)}{give(r.move_error)}</dd>}</div>
      </dl>
      <p className="note small">Stress is how hard the material is pulled or pressed, for its area. {!noStress && <>The white dot marks the {stressStore.get().look.show === "move" ? "spot that moves most" : "most worked spot"}. </>}This is a calculation and no proof.{!r.more?.print && m && m.across_layers < 1 && " It takes the part as solid: set how it is printed under Also look at."} Folding sideways is a check of its own.</p>
      <Button variant="secondary" icon={Icons.spark} disabled={busy} onClick={() => onStrengthen(noSafety && !clear ? "its figures were withheld" : `its safety factor is ${safetyText(clear ? clear.safety : r.safety)}${top.level === "good" ? "" : `, and the check says: ${top.title}`}`, lighter)}>{lighter ? "Ask the agent to make it lighter" : "Ask the agent to make it stronger"}</Button>
    </Section>
  );
}

function StressDetails({ stress, unit }: { stress: StressState; unit: Unit }) {
  const r = stress.report!, total = Math.hypot(...r.load_n);
  return (
    <Section id="stress-details" title="About this check" closed>
      <dl className="facts">
        <div><dt>Checked</dt><dd>{stress.what}</dd></div>
        {stress.material && !((r.more?.parts.length ?? 0) > 1) && <div><dt>Material</dt><dd>{stress.material.name}</dd></div>}
        <div><dt>All pushes together</dt><dd>{figure(total)} N</dd></div>
        <div><dt>Grid</dt><dd>{r.grid.join(" × ")} cells of {long(r.cell_mm, unit === "in")}</dd></div>
        <div><dt>Took</dt><dd>{r.seconds < 1 ? "under 1 s" : `${r.seconds.toFixed(0)} s`}</dd></div>
      </dl>
      {stress.notes.map((n) => <p key={n} className="note small">{n}</p>)}
    </Section>
  );
}
