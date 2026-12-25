import { useEffect, useRef, useState, useSyncExternalStore, type ReactNode } from "react";
import { Button } from "@/components/ui/button";
import { SegmentedControl } from "@/components/ui/segmented-control";
import { Select } from "@/components/ui/select";
import { Switch } from "@/components/ui/switch";
import { call, type ModelInfo } from "@/lib/api";
import { against, askFor, dots, exploreStore, good, goalsOf, headline, lacks, own, sized, standing, told, WHAT, type ExplorePoll, type Past, type Search, type Setup, type What } from "@/lib/explore";
import { short, ticks } from "@/lib/flowmath";
import { figure } from "@/lib/sim";
import { stressStore } from "@/lib/stressview";
import "../explore.css";
import { Icons } from "./icons";
import { Section } from "./Section";
import { Field, Notice, Running } from "./SimParts";
import { Slider } from "./Slider";

type Props = {
  head: ReactNode; script: string; model: ModelInfo | null; poll: ExplorePoll | null;
  /** The material chosen for printing, used for parts that do not say theirs. */
  material: string;
  busy: boolean;
  look: () => Promise<void>;
  /** To the Stress tab, where the holds, pushes and heat are chosen. */
  onStress: () => void;
  /** Show this script's model without keeping it; null for the design as it is. */
  onShow: (src: string | null, done: (error: string | null) => void) => void;
  /** Put this script in place, as a step that can be undone. */
  onTake: (src: string, label: string) => void;
  /** Set these side by side. */
  onCompare: (list: { name: string; script: string }[]) => void;
  /** The test behind each goal of the script; null for one that is measured. */
  goals: (string | null)[];
};

const AIMS: What[] = ["weight", "stress", "bend", "temperature", "cost"];
const text = (e: unknown) => (e instanceof Error ? e.message : String(e));
const bake = (script: string, p: { name: string; value: number; whole: boolean }) => call<string | null>("bake", { script, ...p });
const count = (n: number, one: string) => `${n} ${one}${n === 1 ? "" : "s"}`;
/** A size as the script has it. */
const plain = (v: number) => `${+v.toFixed(3)}`.replace("-", "−");
const lasting = (s: number) => (s < 90 ? `${Math.round(s)} s` : s < 5400 ? `${Math.round(s / 60)} min` : `${(s / 3600).toFixed(1)} h`);

const meeting = (n: number) => `${n} ${n === 1 ? "meets" : "meet"} every goal`;
export function ExplorePanel({ head, script, model, poll, material, busy, look, onStress, onShow, onTake, onCompare, goals }: Props) {
  const s = useSyncExternalStore(exploreStore.subscribe, exploreStore.get), set = exploreStore.set;
  const { setup: load, heat } = useSyncExternalStore(stressStore.subscribe, stressStore.get);
  const [search, setSearch] = useState<Search | null>(null), [past, setPast] = useState<Past[]>([]), [error, setError] = useState<string | null>(null);
  const [on, setOn] = useState<number | null>(null), [stale, setStale] = useState(false), [fixed, setFixed] = useState<string[]>([]);
  const run = !!poll?.running, rev = poll?.rev ?? 0, id = search?.id, shows = useRef(onShow);
  shows.current = onShow;

  useEffect(() => {
    let off = false;
    void call<Search | null>("explore_report").then((r) => { if (!off) setSearch(r); }, () => {});
    return () => { off = true; };
  }, [rev]);
  useEffect(() => { void call<Past[]>("explore_past").then(setPast, () => {}); }, [id, run]);
  useEffect(() => { setOn(null); }, [id]);
  // The design as it is comes back when the panel goes, or nothing is chosen.
  useEffect(() => () => shows.current(null, () => {}), []);
  useEffect(() => {
    if (on === null || !search) return shows.current(null, () => {});
    let off = false;
    void sized(search.script, search.sizes, search.versions[on].sizes, bake).then((src) => { if (!off) shows.current(src, (e) => { if (e) setError(e); }); }, (e) => { if (!off) setError(text(e)); });
    return () => { off = true; };
  }, [on, id]); // eslint-disable-line react-hooks/exhaustive-deps
  // Another script than the one that was tested, whatever its sizes stand at.
  useEffect(() => {
    if (!search) return setStale(false);
    let off = false;
    const now = search.sizes.map((x) => x.now);
    void Promise.all([sized(script, search.sizes, now, bake), sized(search.script, search.sizes, now, bake)]).then(([a, b]) => { if (!off) setStale(a !== b); }, () => { if (!off) setStale(true); });
    return () => { off = true; };
  }, [script, id]); // eslint-disable-line react-hooks/exhaustive-deps
  const open = model?.params.filter((p) => p.max > p.min) ?? [], all = open.map((p) => p.name).join("\n");
  useEffect(() => {
    let off = false;
    const one = (p: (typeof open)[number]) => sized(script, [{ ...p, now: p.value }], [p.value], bake).then(() => [], () => [p.name]);
    void Promise.all(open.map(one)).then((l) => { if (!off) setFixed(l.flat()); });
    return () => { off = true; };
  }, [all, script]); // eslint-disable-line react-hooks/exhaustive-deps

  const any = run || !!search?.versions.length, [setup, setSetup] = useState(!any);
  useEffect(() => { setSetup(!any); }, [any]);
  const began = useRef(0);
  if (run && !began.current) began.current = Date.now();
  if (!run) began.current = 0;
  const names = open.map((p) => p.name).filter((n) => !s.off.includes(n) && !fixed.includes(n)), brought = goals.flatMap((g) => g ?? []), lack = lacks(s, names, load, heat, brought);
  const attempt = async (f: () => Promise<unknown>) => { setError(null); try { await f(); await look(); } catch (e) { setError(text(e)); } };
  const start = () => attempt(async () => { setOn(null); await call("explore_start", { script, material, ask: askFor(s, names, load, heat, brought) }); });
  const spent = (poll?.progress ?? 0) >= 1, more = s.by === "runs" ? { runs: s.runs } : { minutes: s.minutes };
  const take = () => attempt(async () => {
    if (on === null || !search) return;
    const src = await sized(script, search.sizes, search.versions[on].sizes, bake);
    setOn(null);
    onTake(src, `Sizes of version ${on + 1} from the search`);
  });
  const compare = () => attempt(async () => {
    if (!search) return;
    // The one that is chosen and the design as it was, or else the best.
    const list = [...new Set([0, ...(on === null ? [] : [on]), ...search.best])].slice(0, on === null ? 4 : 2);
    onCompare(await Promise.all(list.map(async (i) => ({ name: i ? `Version ${i + 1}` : "As it was", script: await sized(search.script, search.sizes, search.versions[i].sizes, bake) }))));
  });
  const each = search?.versions.length ? search.seconds / search.versions.length : 0;
  const share = search && run ? Math.min(1, (poll?.progress ?? 0) + (search.ask.runs ? (poll?.part ?? 0) / search.ask.runs : 0)) : 0;
  return (
    <section className="panel side" aria-label="Explore">
      {head}
      <div className="panel-body">
        <Section id="explore-setup" title="What to look for" open={setup} onOpen={setSetup} summary={search && `${search.sizes.map((x) => x.name).join(", ")}: ${search.ask.aims.map((a) => WHAT[a.what].in).join(" against ")}.`}>
          {!any && <p className="note">Choose which sizes may change and what matters. Tessel builds and tests many versions, one after another, and shows the best with what each one costs.</p>}
          <SetupFields s={s} set={set} open={open} fixed={fixed} each={each} off={run} goals={goals.length} />
          {!lack && own(s, load, heat, brought) ? <p className="note small">Held and pushed as the goals in the script say.</p> : !lack && <p className="note small">Held and pushed as in the Stress tab. Holds and pushes keep their distance to the sides of the part as it changes. Where a face they sit on is gone, the version counts as not known. <button className="link" onClick={onStress}>Look at them</button></p>}
        </Section>
        {run && <Running title={poll!.waiting ? "Waiting for another test to end" : poll!.checking != null ? `Testing version ${poll!.checking + 1} in full` : "Trying versions"} progress={share} since={began.current}>
          <p className="note small">{count(poll!.tested, "version")} tested{search ? `, ${meeting(search.versions.filter((v) => good(v, search.ask.aims)).length)}` : ""}. Each is kept as it comes, so you can stop at any time.</p>
        </Running>}
        {stale && any && <Notice level="warn">The script has changed since this search, so its figures are about the older design.</Notice>}
        {search && any && <ExploreResult search={search} on={on} onPick={setOn} run={run} />}
        {search && any && !run && (on ? true : search.best.some((i) => i > 0)) && <Button size="sm" variant="secondary" icon={Icons.table} onClick={() => void compare()}>{on ? `Compare version ${on + 1} with the design as it was` : "Compare the best side by side"}</Button>}
        {search && on !== null && search.versions[on] && <Chosen search={search} on={on} busy={busy || run} onCheck={() => void attempt(() => call("explore_check", { version: on }))} onTake={() => void take()} onBack={() => setOn(null)} />}
        {past.length > 1 && !run && <Select label="Searches" size="sm" value={id ?? null} onChange={(v) => void attempt(() => call("explore_open", { id: v }))}
          options={past.map((p) => ({ value: p.id, label: new Date(+p.id).toLocaleString("en", { month: "short", day: "numeric", hour: "2-digit", minute: "2-digit" }), description: `${p.sizes.join(", ")}: ${count(p.tested, "version")}` }))} />}
      </div>
      <footer className="panel-foot">
        {(error ?? poll?.error) && !run && <Notice level="bad">{error ?? poll?.error}</Notice>}
        {run ? <Button variant="secondary" icon={Icons.stop} onClick={() => void attempt(() => call("explore_stop"))}>Stop</Button> : <>
          {lack && <p className="note small">{lack.why} {lack.at === "stress" && <button className="link" onClick={onStress}>Open Stress</button>}</p>}
          {any && !stale && <Button variant="secondary" disabled={busy} onClick={() => void attempt(() => call("explore_go", spent ? more : {}))}>{spent ? `Go on for ${s.by === "runs" ? count(s.runs, "more version") : `${s.minutes} more min`}` : "Go on with it"}</Button>}
          <Button disabled={busy || !!lack} onClick={() => void start()}>{any ? "Start a new search" : "Try versions"}</Button>
        </>}
      </footer>
    </section>
  );
}

function SetupFields({ s, set, open, fixed, each, off, goals }: { s: Setup; set: (v: Partial<Setup>) => void; open: ModelInfo["params"]; fixed: string[]; each: number; off: boolean; goals: number }) {
  const goal = (g: keyof Setup["goals"], v: Partial<{ on: boolean; at: number }>) => set({ goals: { ...s.goals, [g]: { ...s.goals[g], ...v } } });
  const aims = AIMS.map((w) => ({ value: w as string, label: WHAT[w].name }));
  return <>
    <Field label="Sizes that may change">
      {!open.length && <p className="note small">This model has no sizes to change. Ask the agent to add some, or make a number a slider under History in Design.</p>}
      <div className="choices">{open.map((p) => (
        <Switch key={p.name} size="sm" placement="end" label={p.name} disabled={off || fixed.includes(p.name)} checked={!s.off.includes(p.name) && !fixed.includes(p.name)}
          description={fixed.includes(p.name) ? "Worked out in the script" : `${plain(p.min)} to ${plain(p.max)}, now ${plain(p.value)}${p.whole ? ", whole numbers" : ""}`}
          onChange={(e) => set({ off: e.target.checked ? s.off.filter((n) => n !== p.name) : [...s.off, p.name] })} />
      ))}</div>
    </Field>
    <Select label="Make this as small as it can be" value={s.first} disabled={off} onChange={(v) => set({ first: v as What, ...(v === s.second ? { second: "" } : {}) })} options={aims} />
    <Select label="And weigh it against" value={s.second || "*"} disabled={off} onChange={(v) => set({ second: v === "*" ? "" : (v as What) })} options={[{ value: "*", label: "Nothing, only the goals" }, ...aims.filter((a) => a.value !== s.first)]} />
    <Field label="Goals every version must meet">
      {goals > 0 && <Switch size="sm" placement="end" label={goals === 1 ? "The goal in the script" : `The ${goals} goals in the script`} description="Tested quickly for each version, and in full for the best" disabled={off} checked={s.script} onChange={(e) => set({ script: e.target.checked })} />}
      <Switch size="sm" placement="end" label="It holds" disabled={off} checked={s.goals.safety.on} onChange={(e) => goal("safety", { on: e.target.checked })} />
      {s.goals.safety.on && <Slider label="Safety factor at least" value={s.goals.safety.at} min={1} max={10} step={0.1} disabled={off} onCommit={(at) => goal("safety", { at })} />}
      <Switch size="sm" placement="end" label="It bends little" disabled={off} checked={s.goals.bend.on} onChange={(e) => goal("bend", { on: e.target.checked })} />
      {s.goals.bend.on && <Slider label="Bend at most" unit="mm" value={s.goals.bend.at} min={0.01} max={5} step={0.01} disabled={off} onCommit={(at) => goal("bend", { at })} />}
      <Switch size="sm" placement="end" label="It stays cool" disabled={off} checked={s.goals.temperature.on} onChange={(e) => goal("temperature", { on: e.target.checked })} />
      {s.goals.temperature.on && <Slider label="Hottest spot at most" unit="°C" value={s.goals.temperature.at} min={25} max={300} step={1} disabled={off} onCommit={(at) => goal("temperature", { at })} />}
    </Field>
    <Field label="How long" hint={each > 0 && s.by === "runs" ? `About ${lasting(each * s.runs)} at the pace of the last search.` : each > 0 ? `About ${Math.max(1, Math.round((s.minutes * 60) / each))} versions at the pace of the last search.` : s.by === "minutes" ? "It can run all night. What it finds is kept, even if Tessel closes." : "A version takes from a second to a minute."}>
      <SegmentedControl aria-label="How long" size="sm" fullWidth disabled={off} value={s.by} onChange={(by) => set({ by })} options={[{ value: "runs", label: "Versions" }, { value: "minutes", label: "Minutes" }]} />
      {s.by === "runs" ? <Slider label="Versions to try" value={s.runs} min={5} max={500} step={5} disabled={off} onCommit={(runs) => set({ runs })} /> : <Slider label="Time" unit="min" value={s.minutes} min={1} max={720} step={1} disabled={off} onCommit={(minutes) => set({ minutes })} />}
    </Field>
    <Field label="Detail of each test" hint="Quick is fine for finding the way. Any version can be tested in full after.">
      <SegmentedControl aria-label="Detail of each test" size="sm" fullWidth disabled={off} value={s.detail} onChange={(detail) => set({ detail })} options={[{ value: "quick", label: "Quick" }, { value: "normal", label: "Normal" }, { value: "fine", label: "Fine" }]} />
    </Field>
  </>;
}

/** The best ones: a chart of every version, and a table of them. */
export function ExploreResult({ search: s, on, onPick, run }: { search: Search; on: number | null; onPick: (i: number | null) => void; run: boolean }) {
  const [list, setList] = useState<"best" | "all">("best"), aims = s.ask.aims, up = against(s), pass = s.versions.filter((v) => good(v, aims)).length;
  const cols = [...new Set<What>([aims[0].what, ...(up ? [up] : []), ...(s.versions.some((v) => v.figures.safety !== undefined) ? ["safety" as const] : [])])].slice(0, 3);
  const rows = list === "best" ? s.best : s.versions.map((_, i) => i).reverse().slice(0, 300);
  return (
    <Section id="explore-result" title="Versions">
      <div className="pull">
        <b>{headline(s)}</b>
        <p>{s.versions.length} tested in {lasting(s.seconds)}, {meeting(pass)}. {s.best.length > 1 && `None of these beats another in both ${aims.map((a) => WHAT[a.what].in).join(" and ")}, so which is right is yours to choose.`}{!s.best.length && s.versions.length > 0 && "Ease a goal, or let more sizes change."}</p>
      </div>
      {!run && s.ended && s.ended !== "Stopped." && <p className="note small">{s.ended}</p>}
      {up && <Scatter search={s} up={up} on={on} onPick={onPick} />}
      <SegmentedControl aria-label="Which versions" size="sm" fullWidth value={list} onChange={setList} options={[{ value: "best", label: "Best", count: s.best.length }, { value: "all", label: "All", count: s.versions.length }]} />
      {rows.length > 0 && <div className="versions-list">
        <table>
          <thead><tr><th scope="col">Version</th>{cols.map((c) => <th scope="col" key={c}>{c === "stress" ? "Stress" : c === "safety" ? "Safety" : WHAT[c].name}{WHAT[c].unit && `, ${WHAT[c].unit}`}</th>)}</tr></thead>
          <tbody>{rows.map((i) => {
            const v = s.versions[i], how = standing(v, aims);
            return (
              <tr key={i} data-on={on === i || undefined} onClick={() => onPick(on === i ? null : i)}>
                <th scope="row"><button aria-pressed={on === i} title={how.text}>{i + 1}{i === 0 ? ", as it was" : ""}</button></th>
                {v.error ? <td colSpan={cols.length} data-level="bad" title={v.error}>Does not build</td> : cols.map((c) => <td key={c} data-level={list === "all" && how.level !== "good" ? how.level : undefined}>{v.figures[c] === undefined ? "Not known" : c === "safety" && v.figures[c]! >= 100 ? "Over 100" : figure(v.figures[c]!)}</td>)}
              </tr>
            );
          })}</tbody>
        </table>
      </div>}
    </Section>
  );
}

function Scatter({ search: s, up, on, onPick }: { search: Search; up: What; on: number | null; onPick: (i: number | null) => void }) {
  const d = dots(s, up), over = s.ask.aims[0].what;
  if (!d) return null;
  const W = 300, H = 210, L = 40, R = 12, T = 20, B = 34, [x0, x1] = d.x, [y0, y1] = d.y;
  const px = (v: number) => L + ((v - x0) / (x1 - x0)) * (W - L - R), py = (v: number) => H - B - ((v - y0) / (y1 - y0)) * (H - T - B);
  const name = (w: What) => `${WHAT[w].name}${WHAT[w].unit && `, ${WHAT[w].unit}`}`, order = { other: 0, good: 1, best: 2 };
  const front = d.dots.filter((p) => p.kind === "best").sort((a, b) => a.x - b.x), first = d.dots.find((p) => p.i === 0);
  const kinds = [["best", s.ask.aims[1] ? "Best trade-offs" : "Best"], ["good", "Meets the goals"], ["other", "Misses one, or not known"]] as const;
  return (
    <figure className="chart dots">
      <svg viewBox={`0 0 ${W} ${H}`} role="group" aria-label={`${name(up)} against ${name(over)}, one dot for each version. The table below has the same figures.`}>
        {ticks(y0, y1, 4).map((v) => <g key={v} className="tick"><path className="chart-grid" d={`M${L} ${py(v)}H${W - R}`} /><text x={L - 5} y={py(v) + 3} textAnchor="end">{short(v, y1 - y0)}</text></g>)}
        {ticks(x0, x1, 5).map((v) => <g key={v} className="tick"><path className="chart-grid" d={`M${px(v)} ${H - B}v4`} /><text x={px(v)} y={H - B + 14} textAnchor="middle">{short(v, x1 - x0)}</text></g>)}
        <text className="chart-name" x={(L + W - R) / 2} y={H - 3} textAnchor="middle">{name(over)}</text>
        <text className="chart-name" x={2} y={9}>{name(up)}</text>
        {s.ask.aims[1] && front.length > 1 && <path className="edge" d={front.map((p, k) => `${k ? "L" : "M"}${px(p.x).toFixed(1)} ${py(p.y).toFixed(1)}`).join("")} />}
        {[...d.dots].sort((a, b) => order[a.kind] - order[b.kind] || +(a.i === on) - +(b.i === on)).map((p) => (
          <g key={p.i} data-kind={p.kind} data-on={p.i === on || undefined} onClick={() => onPick(p.i === on ? null : p.i)}>
            <circle className="reach" cx={px(p.x)} cy={py(p.y)} r={9} />
            <circle className="pip" cx={px(p.x)} cy={py(p.y)} r={p.i === on ? 6 : p.kind === "best" ? 4.6 : p.kind === "good" ? 4 : 3} />
            <title>{`Version ${p.i + 1}: ${told(over, p.x)}, ${told(up, p.y)}. ${standing(s.versions[p.i], s.ask.aims).text}.`}</title>
          </g>
        ))}
        {first && <text className="now" x={px(first.x) + (px(first.x) > W - 70 ? -9 : 9)} y={py(first.y) + (py(first.y) < T + 14 ? 12 : -6)} textAnchor={px(first.x) > W - 70 ? "end" : "start"}>As it was</text>}
      </svg>
      <ul className="dots-key">{kinds.filter(([k]) => d.dots.some((p) => p.kind === k)).map(([k, t]) => <li key={k}><i data-kind={k} />{t}</li>)}</ul>
      {(d.left > 0 || d.unknown > 0) && <p className="note small">{[d.left > 0 && `${d.left} ${d.left === 1 ? "lies" : "lie"} far outside the chart`, d.unknown > 0 && `${d.unknown} did not build or have no figure`].filter(Boolean).join(", ")}. They are in the table.</p>}
    </figure>
  );
}

/** One version: its sizes beside those of the design, and what the tests say. */
export function Chosen({ search: s, on, busy, onCheck, onTake, onBack }: { search: Search; on: number; busy: boolean; onCheck: () => void; onTake: () => void; onBack: () => void }) {
  const v = s.versions[on], how = standing(v, s.ask.aims), goals = goalsOf(v), figures = { ...v.figures, ...v.checked?.figures }, here = useRef<HTMLDivElement>(null);
  // It opens under the table, which may be out of sight.
  useEffect(() => { here.current?.scrollIntoView({ block: "nearest" }); }, [on]);
  return (
    <div ref={here}><Section id="explore-chosen" title={`Version ${on + 1}`}>
      <dl className="facts">
        <div><dt>{how.text}</dt><dd data-good={how.level === "good" || undefined} data-warn={how.level !== "good" || undefined}>{goals.length ? `${goals.filter((g) => g.met).length} of ${count(goals.length, "goal")}` : ""}</dd></div>
        {s.sizes.map((z, k) => <div key={z.name}><dt>{z.name}</dt><dd>{v.sizes[k] === z.now ? plain(z.now) : `${plain(z.now)} → ${plain(v.sizes[k])}`}</dd></div>)}
        {(Object.keys(WHAT) as What[]).filter((w) => figures[w] !== undefined).map((w) => <div key={w}><dt>{WHAT[w].name}</dt><dd>{told(w, figures[w]!)}</dd></div>)}
      </dl>
      {v.error && <Notice level="bad">It does not build: {v.error}</Notice>}
      {goals.filter((g) => g.met !== true || g.close).map((g) => <p key={g.name} className="note small">{g.met === false ? "Missed" : g.met ? "Met, but too close to be sure" : g.skipped ? "Not tested" : "Not known"}: {g.name.replace(/\.$/, "")}.{!g.met && g.why && ` ${g.why.replace(/\.$/, "")}.`}</p>)}
      {(v.checked ?? v).withheld.map((w) => <p key={w} className="note small">Not known: {w}.</p>)}
      {v.checked ? <p className="note small">Every test was run in full on this one.</p> : goals.length > 0 && !v.error && <p className="note small">Tested quickly so far. <button className="link" disabled={busy} onClick={onCheck}>Test it in full</button></p>}
      <div className="two">
        <Button size="sm" disabled={busy || !!v.error} onClick={onTake}>Take these sizes</Button>
        <Button size="sm" variant="secondary" onClick={onBack}>Show the design again</Button>
      </div>
      <p className="note small">Taking them changes the script, and Undo brings the old sizes back. Weight is for a solid part.</p>
    </Section></div>
  );
}
