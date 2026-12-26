import "./scope.css";
import { useEffect, useMemo, useRef, useState, type CSSProperties } from "react";
import { Icons } from "@/components/icons";
import { Section } from "@/components/Section";
import { Notice, Running } from "@/components/SimParts";
import { Button } from "@/components/ui/button";
import { Dialog } from "@/components/ui/dialog";
import { IconButton } from "@/components/ui/icon-button";
import { SegmentedControl } from "@/components/ui/segmented-control";
import { Select } from "@/components/ui/select";
import { Switch } from "@/components/ui/switch";
import { TextArea } from "@/components/ui/text-area";
import { TextField } from "@/components/ui/text-field";
import { keep, recall } from "@/lib/api";
import { ask, halt, type Design, type PageProps, type Part } from "../types";
import { Chart, type Band, type Curve } from "./Chart";
import { essence, isGround, isSource, nameOf, setField, shownOf, toggle, type Answer, type Key, type PartAnswer, type Run } from "./circuit";
import { Diagram } from "./Diagram";
import { eng, measure, value } from "./measure";
import { Sources } from "./Sources";

const RUNS: { value: Run; label: string; hint: string; button: string; doing: string }[] = [
  { value: "still", label: "Still", hint: "Volts and amps once everything has settled", button: "Work it out", doing: "Finding where it settles" },
  { value: "time", label: "Time", hint: "What happens from one moment to the next", button: "Run over time", doing: "Running over time" },
  { value: "frequency", label: "Frequency", hint: "How much of each frequency gets through", button: "Run over frequency", doing: "Going up the frequencies" },
  { value: "sweep", label: "Sweep", hint: "The settled state while one value changes", button: "Run the sweep", doing: "Sweeping" },
  { value: "noise", label: "Noise", hint: "The hiss the parts make by themselves", button: "Work out the noise", doing: "Adding up the noise" },
];
const MOST = 6;
type Settings = { seconds: string; from: string; cold: boolean; gear: boolean; low: string; high: string; source: string; swept: string; start: string; end: string; points: string; log: boolean; net: string; celsius: string };
const USUAL: Settings = { seconds: "", from: "0", cold: false, gear: false, low: "10", high: "1M", source: "", swept: "", start: "0", end: "5", points: "101", log: false, net: "", celsius: "27" };
type Kept = { a: Answer; of: string };
/** What was found stays while another page is open. */
const kept: Partial<Record<Run, Kept>> = {};

/** The bench: run the circuit, look at its curves and measure on them. */
export function Scope({ design, change, pick, setPick, inset, side, locked, say }: PageProps) {
  const [run, setRunIt] = useState<Run>(() => recall<Run>("scope:run", "still")), [set, setSet] = useState<Settings>(() => ({ ...USUAL, ...recall<Partial<Settings>>("scope:set", {}) }));
  const now = useMemo(() => essence(design), [design]);
  const [found, setFound] = useState<Partial<Record<Run, Kept>>>(() => { for (const k of Object.keys(kept) as Run[]) if (kept[k]!.of !== now) delete kept[k]; return { ...kept }; });
  const [busy, setBusy] = useState<{ run: Run; since: number } | null>(null), [part, setPart] = useState<{ share: number; a: Answer | null }>({ share: 0, a: null });
  const [cursors, setCursors] = useState<[number, number] | null>(null), turn = useRef(0), here = useRef(true);
  const choose = (r: Run) => { setRunIt(r); keep("scope:run", r); setCursors(null); };
  const put = (s: Partial<Settings>) => setSet((o) => { const n = { ...o, ...s }; keep("scope:set", n); return n; });

  const start = async (r: Run, d: Design = design) => {
    const mine = ++turn.current, of = essence(d);
    setBusy({ run: r, since: Date.now() }); setPart({ share: 0, a: null });
    const more = { still: {}, time: { seconds: set.seconds, from: set.from, cold: set.cold, gear: set.gear }, frequency: { from: set.low, to: set.high, source: set.source }, sweep: { source: set.swept, from: set.start, to: set.end, points: +set.points || 101, log: set.log }, noise: { from: set.low, to: set.high, net: set.net || firstNet(d), source: set.source } }[r];
    try {
      const a = await ask<Answer>("spice", r, d, { ...more, celsius: set.celsius }, true);
      kept[r] = { a, of };
      if (mine === turn.current && here.current) { setFound({ ...kept }); setCursors(null); }
    } catch (e) {
      const why = (e as Error).message;
      if (mine === turn.current && here.current && why !== "Stopped.") say(why, true);
    } finally {
      if (mine === turn.current && here.current) setBusy(null);
    }
  };
  // The curves so far, and how far it is.
  useEffect(() => {
    if (!busy) return;
    const t = setInterval(() => { ask<(Partial<Answer> & { share: number }) | null>("spice", "progress", null).then((p) => p && here.current && setPart({ share: p.share, a: p.at ? ({ parts: [], warnings: [], notes: [], sources: [], ...p } as Answer) : null }), () => {}); }, 300);
    return () => clearInterval(t);
  }, [busy]);
  // The still point costs next to nothing, so it is there when the page opens.
  useEffect(() => { here.current = true; if (!found.still && design.parts.some(isSource)) void start("still"); return () => { here.current = false; }; }, []); // eslint-disable-line react-hooks/exhaustive-deps

  const got = found[run], live = busy?.run === run ? part.a : null, a = live ?? (got && !got.a.problem ? got.a : null), problem = busy?.run === run ? undefined : got?.a.problem, old = !!got && got.of !== now && !busy;
  /** It never stands still, which is no fault: over time it can be seen. */
  const swings = run === "still" && /no still point/i.test(problem?.says ?? "");
  const names = design.nets.filter((n) => n.pins.length && !isGround(n.name)).map((n) => n.name);
  const chosen = shownOf(design), guess = chosen.length ? [] : guessed(names), shown: Key[] = chosen.length ? chosen : guess;
  // A curve keeps its colour for as long as it is shown.
  const slots = useRef(new Map<Key, number>());
  for (const k of [...slots.current.keys()]) if (!shown.includes(k)) slots.current.delete(k);
  for (const k of shown) if (!slots.current.has(k)) { const used = new Set(slots.current.values()); for (let i = 0; i < MOST; i++) if (!used.has(i)) { slots.current.set(k, i); break; } }
  const flip = (k: Key) => {
    if (locked) return;
    if (!chosen.includes(k) && chosen.length >= MOST) return say(`${MOST} curves are the most that can be told apart. Take one away first.`);
    const next = toggle(design, k); if (next !== design) change(next, chosen.includes(k) ? `Hid ${nameOf(design, k)}` : `Showed ${nameOf(design, k)}`);
  };

  const bands = useMemo(() => bandsOf(run, a, shown.filter((k) => slots.current.has(k)).map((k) => ({ k, name: nameOf(design, k), slot: slots.current.get(k)! }))), [run, a, design]); // eslint-disable-line react-hooks/exhaustive-deps
  const curves = bands.flatMap((b) => b.curves.map((c) => ({ ...c, unit: b.unit, band: b.title }))), at = a?.at ?? [], unit = run === "time" ? "s" : run === "sweep" ? (a?.unit ?? "") : "Hz", log = run === "frequency" || run === "noise" || (run === "sweep" && set.log);
  const still = found.still && found.still.of === now && !found.still.a.problem ? found.still.a : null;
  const netNotes = Object.fromEntries(Object.entries(still?.volts ?? {}).map(([n, v]) => [n, eng(v as number, "V", 3)]));
  const partNotes = Object.fromEntries((run === "still" ? (still?.parts ?? []) : []).map((p) => [p.id, { text: [ampsOf(p), eng(Math.abs(p.watts), "W", 3)].filter(Boolean).join(", "), bad: !!p.over }]));
  const about = RUNS.find((r) => r.value === run)!, one = pick.parts.length === 1 ? design.parts.find((p) => p.id === pick.parts[0]) : undefined;
  const netSlots = Object.fromEntries(shown.flatMap((k) => (k.startsWith("v:") && slots.current.has(k) ? [[k.slice(2), slots.current.get(k)!]] : [])));
  const chart = run !== "still";
  const copy = () => { const rows = [[unit, ...curves.map((c) => `${c.name} (${c.unit})`)], ...at.map((x, i) => [x, ...curves.map((c) => c.y[i])])]; navigator.clipboard.writeText(rows.map((r) => r.join("\t")).join("\n")).then(() => say("Copied. Paste it into a spreadsheet."), () => say("The numbers could not be copied.", true)); };

  return (
    <div className="scope" style={{ "--from": `${inset.left}px`, "--to": `${inset.right}px` } as CSSProperties}>
      <div className="scope-main" data-chart={chart || undefined}>
        {chart && (
          <div className="scope-curves">
            {a && bands.length ? <Chart at={at} unit={unit} log={log} bands={bands} cursors={cursors} onCursors={setCursors} label={`${about.label} curves`} />
              : <div className="scope-wait"><p className="note">{busy?.run === run ? `${about.doing}…` : a ? "Click a net on the diagram to show its curve." : `${about.hint}. Press "${about.button}" to see it.`}</p></div>}
          </div>
        )}
        <Diagram design={design} pick={pick} slots={netSlots} nets={netNotes} parts={partNotes} trouble={problem ?? { parts: [], nets: [] }} onNet={(n) => { setPick({ parts: [], nets: [n] }); flip(`v:${n}`); }} onPart={(id) => setPick({ parts: pick.parts.includes(id) ? [] : [id], nets: [] })} />
      </div>
      {side && (
        <aside className="panel side" aria-label="Test">
          <div className="panel-head"><SegmentedControl aria-label="What to run" size="sm" value={run} onChange={choose} options={RUNS.map(({ value, label, hint }) => ({ value, label, hint }))} /></div>
          <div className="panel-body">
            <p className="note small">{about.hint}.</p>
            {run !== "still" && <Setup run={run} set={set} put={put} design={design} names={names} />}
            {problem && (
              <Notice level={swings ? "warn" : "bad"} action={swings ? <Button size="sm" variant="secondary" onClick={() => { choose("time"); void start("time"); }}>Run it over time</Button> : problem.leave && !locked ? <Button size="sm" variant="secondary" onClick={() => { const next = setField(design, problem.parts, "sim.skip", "yes"); change(next, "Left parts out of the run"); void start(run, next); }}>{problem.parts.length > 1 ? "Leave them out and run" : "Leave it out and run"}</Button> : undefined}>
                {problem.says}{problem.parts.length > 0 && <> <button className="link" onClick={() => setPick({ parts: problem.parts, nets: problem.nets })}>Show where</button></>}
              </Notice>
            )}
            {old && !problem && <Notice level="warn">The circuit changed after this run. Run it again for current numbers.</Notice>}
            {!busy && a?.warnings.map((w) => <Notice key={w.says} level="warn">{w.says}{w.parts.length > 0 && <> <button className="link" onClick={() => setPick({ parts: w.parts, nets: w.nets })}>Show where</button></>}</Notice>)}
            {chart && curves.length > 0 && (
              <Section id="scope-curves" title="Curves" extra={<IconButton icon={Icons.copy} label="Copy the numbers" size="sm" onClick={copy} />}>
                {guess.length > 0 && run !== "noise" && <p className="note small">A guess at what matters. Click nets on the diagram to choose your own.</p>}
                {curves.map((c) => <Reading key={c.key} c={c} at={at} run={run} cursors={cursors} onHide={chosen.includes(c.key as Key) && !locked && !c.key.endsWith("°") ? () => flip(c.key as Key) : undefined} />)}
                <Switch size="sm" label="Measure between two cursors" checked={!!cursors} onChange={(e) => { const [p, q] = [at[0], at[at.length - 1]]; setCursors(e.target.checked ? (log ? [p * (q / p) ** (1 / 3), p * (q / p) ** (2 / 3)] : [p + (q - p) / 3, p + ((q - p) * 2) / 3]) : null); }} />
                {cursors && <dl className="facts"><div><dt>Cursor 1</dt><dd>{eng(Math.min(...cursors), unit)}</dd></div><div><dt>Cursor 2</dt><dd>{eng(Math.max(...cursors), unit)}</dd></div><div><dt>Between them</dt><dd>{eng(Math.abs(cursors[1] - cursors[0]), unit)}{run === "time" && cursors[0] !== cursors[1] && `, ${eng(1 / Math.abs(cursors[1] - cursors[0]), "Hz")}`}</dd></div></dl>}
              </Section>
            )}
            {run === "noise" && a?.total !== undefined && (
              <Section id="scope-noise" title="Where it comes from">
                <p className="note">{eng(a.total, "V", 3)} RMS in all on {a.net}, over these frequencies.</p>
                <dl className="facts">{a.from!.map((p) => <div key={p.id}><dt>{p.name}</dt><dd>{p.share < 0.01 ? "under 1%" : `${Math.round(p.share * 100)}%`}</dd></div>)}</dl>
              </Section>
            )}
            {one && <OnePart key={one.id} p={one} answer={a?.parts.find((x) => x.id === one.id)} shown={chosen} locked={locked} onShow={flip} onField={(k, v, label) => change(setField(design, [one.id], k, v), label)} />}
            <Section id="scope-sources" title="Sources"><Sources design={design} locked={locked} change={change} /></Section>
            {run === "still" && still && <Section id="scope-nets" title="Volts" summary={`${names.length} nets.`}><dl className="facts">{names.map((n) => <div key={n}><dt>{n}</dt><dd>{eng(still.volts?.[n] as number, "V")}</dd></div>)}</dl></Section>}
            {(run === "still" || run === "time") && a && a.parts.length > 0 && <Section id="scope-power" title={run === "time" ? "Average power" : "Amps and power"}><Power l={a.parts} pick={pick.parts} onPick={(id) => setPick({ parts: [id], nets: [] })} /></Section>}
            {a && a.notes.length > 0 && <Section id="scope-notes" title="How it was worked out" closed summary={`${a.notes.length} ${a.notes.length === 1 ? "note" : "notes"}.`}>{a.notes.map((n) => <p key={n} className="note small">{n}</p>)}</Section>}
          </div>
          <footer className="panel-foot">
            {busy ? <Running title={RUNS.find((r) => r.value === busy.run)!.doing} progress={part.share} since={busy.since} onStop={() => void halt("spice")} /> : <Button disabled={!design.parts.length} onClick={() => void start(run)}>{got && !old ? "Run again" : about.button}</Button>}
          </footer>
        </aside>
      )}
    </div>
  );
}

const firstNet = (d: Design) => guessed(d.nets.filter((n) => n.pins.length && !isGround(n.name)).map((n) => n.name))[0]?.slice(2) ?? "";
/** The nets most worth a look when nobody has said: those called out or in, then any that is no supply. */
function guessed(names: string[]): Key[] {
  const rank = (n: string) => (/^v?out|output/i.test(n) ? 0 : /^v?in\b|input|^sig/i.test(n) ? 1 : /^[+-]?\d|^v(cc|dd|ee|bat|bus)|^\+/i.test(n) ? 3 : 2);
  return [...names].sort((a, b) => rank(a) - rank(b)).slice(0, 2).map((n): Key => `v:${n}`);
}
const ampsOf = (p: PartAnswer) => { const l = Object.values(p.amps ?? {}); return l.length === 2 ? eng(Math.abs(l[0]), "A", 3) : ""; };

function bandsOf(run: Run, a: Answer | null, shown: { k: Key; name: string; slot: number }[]): Band[] {
  if (!a?.at) return [];
  const pick = (kind: string, from: Record<string, number[] | number> | undefined, end = ""): Curve[] => shown.filter((s) => s.k[0] === kind).flatMap((s) => { const y = from?.[s.k.slice(2)]; return Array.isArray(y) && y.length === a.at!.length ? [{ key: s.k + end, name: s.name, slot: s.slot, y }] : []; });
  const all: Band[] = run === "frequency" ? [{ title: `Gain from ${a.source}`, unit: "dB", curves: pick("v", a.gain) }, { title: "Phase", unit: "°", curves: pick("v", a.phase, "°") }]
    : run === "noise" ? [{ title: `Noise for each root hertz`, unit: "V", log: true, curves: [{ key: "out", name: `On ${a.net}`, slot: 0, y: a.out ?? [] }, ...(a.in ? [{ key: "in", name: `As if at ${a.source}`, slot: 1, y: a.in }] : [])] }]
    : [{ title: "Volts", unit: "V", curves: pick("v", a.volts) }, { title: "Amps", unit: "A", curves: pick("a", a.amps) }, { title: "Watts", unit: "W", curves: pick("w", a.watts) }];
  return all.filter((b) => b.curves.length);
}

/** One curve in the panel: its colour, its name and what was measured on it. */
function Reading({ c, at, run, cursors, onHide }: { c: Curve & { unit: string; band: string }; at: number[]; run: Run; cursors: [number, number] | null; onHide?: () => void }) {
  const [p, q] = cursors ? [Math.min(...cursors), Math.max(...cursors)] : [-Infinity, Infinity], m = useMemo(() => measure(at, c.y, p, q), [at, c.y, p, q]);
  const facts: [string, string, string?][] = [];
  if (cursors) { const [v, w] = [value(at, c.y, p), value(at, c.y, q)]; facts.push(["At 1 and 2", `${eng(v, c.unit, 3)}, ${eng(w, c.unit, 3)}`]); if (v !== null && w !== null) facts.push(["Change", eng(w - v, c.unit, 3)]); }
  if (m && run === "time") {
    facts.push(["Low to high", `${eng(m.low, c.unit, 3)} to ${eng(m.high, c.unit, 3)}`], ["Peak to peak", eng(m.swing, c.unit, 3)], ["Average", eng(m.mean, c.unit, 3)], ["RMS", eng(m.rms, c.unit, 3), "The steady value that would heat a resistor as much"]);
    if (m.hz) facts.push(["Frequency", eng(m.hz, "Hz")]);
    if (m.rise) facts.push(["Rise time", eng(m.rise, "s", 3), "From a tenth to nine tenths of the way up"]);
  } else if (m && !cursors) facts.push(["Low to high", `${eng(m.low, c.unit, 3)} to ${eng(m.high, c.unit, 3)}`]);
  if (run === "frequency" && !cursors && c.unit === "dB") { const f = corner(at, c.y); if (f) facts.push(["3 dB down at", eng(f, "Hz"), "Where half the power of its best frequency gets through"]); }
  return (
    <div className="scope-reading">
      <header><i data-slot={c.slot} /><b>{c.name}{c.unit === "°" ? ", phase" : ""}</b>{onHide && <IconButton icon={Icons.close} label={`Hide ${c.name}`} size="sm" onClick={onHide} />}</header>
      <dl className="facts">{facts.map(([k, v, t]) => <div key={k}><dt title={t}>{k}</dt><dd>{v}</dd></div>)}</dl>
    </div>
  );
}
/** The first frequency past the best one that is 3 dB under it, or before it. */
function corner(at: number[], y: number[]): number | null {
  let top = 0; for (let i = 1; i < y.length; i++) if (y[i] > y[top]) top = i;
  const goal = y[top] - 3.0103, cross = (i: number) => at[i - 1] * (at[i] / at[i - 1]) ** ((goal - y[i - 1]) / (y[i] - y[i - 1]));
  for (let i = top + 1; i < y.length; i++) if (y[i] < goal) return cross(i);
  for (let i = top; i > 0; i--) if (y[i - 1] < goal) return cross(i);
  return null;
}

function Power({ l, pick, onPick }: { l: PartAnswer[]; pick: number[]; onPick: (id: number) => void }) {
  const [all, setAll] = useState(false), sorted = [...l].sort((a, b) => +!!b.over - +!!a.over || Math.abs(b.watts) - Math.abs(a.watts)), few = all ? sorted : sorted.slice(0, 8);
  return (
    <>
      <div className="scope-power">{few.map((p) => (
        <button key={p.id} aria-pressed={pick.includes(p.id)} data-over={p.over || undefined} onClick={() => onPick(p.id)}>
          <b>{p.name}</b><span>{ampsOf(p)}</span><span>{p.watts < -1e-12 ? "gives " : ""}{eng(Math.abs(p.watts), "W", 3)}</span>
          {p.limit !== undefined && <small>{p.over && Icons.warn}{p.over ? "over the" : "of the"} {eng(p.limit, "W", 3)} it stands</small>}
        </button>
      ))}</div>
      {sorted.length > 8 && <button className="link quiet" onClick={() => setAll(!all)}>{all ? "Show fewer" : `Show all ${sorted.length}`}</button>}
    </>
  );
}

function Setup({ run, set, put, design, names }: { run: Run; set: Settings; put: (s: Partial<Settings>) => void; design: Design; names: string[] }) {
  const field = (k: keyof Settings, label: string, unit?: string) => <TextField size="sm" label={label} suffix={unit} value={String(set[k])} placeholder={k === "seconds" ? "Worked out" : undefined} onChange={(e) => put({ [k]: e.target.value })} />;
  const sources = design.parts.filter(isSource).map((p) => p.name), values = design.parts.filter((p) => /resistor|capacitor|inductor/.test(p.kind)).map((p) => p.name);
  const swept = [...sources, ...values, "Temperature"], now = swept.includes(set.swept) ? set.swept : (swept[0] ?? "");
  const input = <Select label="The input is" size="sm" value={sources.includes(set.source) ? set.source : "*"} onChange={(v) => put({ source: v === "*" ? "" : v })} options={[{ value: "*", label: "Found by itself" }, ...sources.map((s) => ({ value: s, label: s }))]} />;
  useEffect(() => { if (run === "sweep" && now !== set.swept) put({ swept: now }); }, [run, now]); // eslint-disable-line react-hooks/exhaustive-deps
  return (
    <Section id="scope-setup" title="How to run it">
      {run === "time" && <><div className="scope-two">{field("seconds", "Run for", "s")}{field("from", "Keep from", "s")}</div>
        <Switch size="sm" label="Start with the power off" description="Everything begins empty. A circuit that swings by itself needs this." checked={set.cold} onChange={(e) => put({ cold: e.target.checked })} />
        <Switch size="sm" label="Calmer steps" description="Gear's way. Try it when a curve jitters from point to point." checked={set.gear} onChange={(e) => put({ gear: e.target.checked })} /></>}
      {run === "frequency" && <><div className="scope-two">{field("low", "From", "Hz")}{field("high", "To", "Hz")}</div>{input}</>}
      {run === "noise" && <><div className="scope-two">{field("low", "From", "Hz")}{field("high", "To", "Hz")}</div><Select label="Heard on" size="sm" value={names.includes(set.net) ? set.net : firstNet(design)} onChange={(net) => put({ net })} options={names.map((n) => ({ value: n, label: n }))} />{input}</>}
      {run === "sweep" && <><Select label="Change" size="sm" value={now} onChange={(v) => { const p = design.parts.find((x) => x.name === v), temp = v === "Temperature"; put({ swept: v, ...(temp ? { start: "-20", end: "85", log: false } : p && !isSource(p) ? { start: tenth(p.value, 0.1), end: tenth(p.value, 10), log: true } : { start: "0", end: "5", log: false }) }); }} options={swept.map((s) => ({ value: s, label: s }))} />
        <div className="scope-two">{field("start", "From")}{field("end", "To")}</div>{field("points", "Points")}
        <Switch size="sm" label="Even steps on a log scale" checked={set.log} onChange={(e) => put({ log: e.target.checked })} /></>}
      {!(run === "sweep" && now === "Temperature") && field("celsius", "Temperature", "°C")}
    </Section>
  );
}
/** "4.7k" and a tenth: "0.47k". The letter stays; "4k7" becomes "4.7k" first. */
const tenth = (v: string, by: number) => { const m = v.trim().match(/^(\d*\.?\d+)\s*([a-zA-Zµ]?)(\d*)/); return m ? `${+(+(m[3] && !m[1].includes(".") ? `${m[1]}.${m[3]}` : m[1]) * by).toPrecision(4)}${/[kKMmunpµ]/.test(m[2]) ? m[2] : ""}` : ""; };

function OnePart({ p, answer, shown, locked, onShow, onField }: { p: Part; answer?: PartAnswer; shown: Key[]; locked: boolean; onShow: (k: Key) => void; onField: (k: string, v: string | null, label: string) => void }) {
  const [model, setModel] = useState<{ text: string; pins: string } | null>(null), skip = !!p.fields["sim.skip"] && p.fields["sim.skip"] !== "no", clicks = /switch|button/.test(p.kind);
  if (p.kind === "sim_source") return null;
  return (
    <Section id="scope-part" title={p.name}>
      <dl className="facts">
        {p.value && <div><dt>Value</dt><dd>{p.value}</dd></div>}
        {answer?.volts !== undefined && <div><dt>Across it</dt><dd>{eng(answer.volts, "V")}</dd></div>}
        {Object.entries(answer?.amps ?? {}).map(([pin, i]) => <div key={pin}><dt title="Below nought it comes out">Into pin {pin}</dt><dd>{eng(i, "A")}</dd></div>)}
        {answer && <div><dt>{answer.watts < -1e-12 ? "Gives" : "Takes"}</dt><dd data-warn={answer.over || undefined}>{eng(Math.abs(answer.watts), "W")}</dd></div>}
        {answer?.peak_watts !== undefined && Math.abs(answer.peak_watts) > Math.abs(answer.watts) * 1.05 && <div><dt>At most</dt><dd>{eng(answer.peak_watts, "W")}</dd></div>}
      </dl>
      <Late label="Power it stands" unit="W" value={p.fields.power ?? ""} disabled={locked} onDone={(v) => onField("power", v || null, `Set the power of ${p.name}`)} />
      {clicks && <><Late label="Its state" value={p.fields["sim.switch"] ?? "open"} disabled={locked} onDone={(v) => onField("sim.switch", v || null, `Set ${p.name}`)} /><p className="note small">Write open or closed. "close 1m 3m" closes after a millisecond and opens again at three.</p></>}
      <div className="scope-acts">
        {(["a", "w"] as const).map((k) => <Button key={k} size="sm" variant="secondary" aria-pressed={shown.includes(`${k}:${p.id}`)} disabled={locked || skip} onClick={() => onShow(`${k}:${p.id}`)}>{shown.includes(`${k}:${p.id}`) ? "Hide" : "Show"} {k === "a" ? "amps" : "watts"}</Button>)}
        <Button size="sm" variant="secondary" disabled={locked} onClick={() => setModel({ text: p.fields["sim.model"] ?? "", pins: p.fields["sim.pins"] ?? "" })}>{p.fields["sim.model"] ? "Change its model" : "Paste a model"}</Button>
      </div>
      <Switch size="sm" label="Leave it out of the run" checked={skip} disabled={locked} onChange={(e) => onField("sim.skip", e.target.checked ? "yes" : null, e.target.checked ? `Left ${p.name} out of the run` : `Put ${p.name} back in the run`)} />
      {model && (
        <Dialog open onOpenChange={(o) => !o && setModel(null)} title={`Model of ${p.name}`} description="Paste the SPICE text from the maker's site: a .model line or a whole .subckt." footer={<><Button variant="secondary" onClick={() => setModel(null)}>Cancel</Button><Button onClick={() => { onField("sim.model", model.text.trim() || null, `Set the model of ${p.name}`); setModel(null); }}>Save</Button></>}>
          <div className="form scope-form"><TextArea label="Model" minRows={10} value={model.text} onChange={(e) => setModel({ ...model, text: e.target.value })} spellCheck={false} /></div>
        </Dialog>
      )}
      {/subckt/i.test(p.fields["sim.model"] ?? "") && <><Late label="Pins, in the model's order" value={p.fields["sim.pins"] ?? ""} disabled={locked} onDone={(v) => onField("sim.pins", v || null, `Set the pins of ${p.name}`)} /><p className="note small">Only needed when the model names its pins otherwise. Write the part's pin numbers, like 3 2 7 4 6.</p></>}
    </Section>
  );
}
/** A field that counts once it is left, so typing is one step for undo. */
function Late({ label, unit, value, disabled, onDone }: { label: string; unit?: string; value: string; disabled: boolean; onDone: (v: string) => void }) {
  const [t, setT] = useState(value);
  useEffect(() => setT(value), [value]);
  const done = () => { if (t.trim() !== value) onDone(t.trim()); };
  return <TextField size="sm" label={label} suffix={unit} value={t} disabled={disabled} onChange={(e) => setT(e.target.value)} onBlur={done} onKeyDown={(e) => { if (e.key === "Enter") done(); if (e.key === "Escape") setT(value); }} />;
}
