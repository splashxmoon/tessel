import { useEffect, useRef, useState } from "react";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { AlertDialog, Dialog } from "@/components/ui/dialog";
import { DropdownMenu, type DropdownMenuItem } from "@/components/ui/dropdown-menu";
import { IconButton } from "@/components/ui/icon-button";
import { Select } from "@/components/ui/select";
import { Switch } from "@/components/ui/switch";
import { TextField } from "@/components/ui/text-field";
import { Tooltip } from "@/components/ui/tooltip";
import { call, openUrl, pickSave, type Fix, type Issue, type Machine, type Material, type Poll, type Prefs, type PrinterState, type Vec3 } from "@/lib/api";
import { upright, UPRIGHT, type Bed } from "@/lib/plate";
import type { Lit } from "@/lib/plateview";
import { PATH_COLORS, PATH_NAMES } from "@/lib/viewport";
import { cost, kindOf, sameStuff, unusual } from "@/lib/printing";
import { Kit, Start, Tuning, type Lists } from "./PrintDialogs";
import { Detail, Filaments, Painting, Pauses, Sheets, Ways } from "./PrintMore";
import { Icons } from "./icons";
import { Section } from "./Section";
import { Slider } from "./Slider";

type Props = {
  /** The switch between printing and other ways to make it. */
  head?: React.ReactNode;
  bed: Bed;
  prefs: Prefs;
  setPrefs: (p: Partial<Prefs>) => void;
  machines: Machine[];
  materials: Material[];
  poll: Poll | null;
  printer: PrinterState | null;
  slicer: string | null;
  layers: number;
  /** The layer on show, and where it ends above the bed. */
  layer: number;
  height: number;
  unit: "mm" | "in";
  /** The agent is changing the model. */
  locked: boolean;
  light: (l: Lit) => void;
  onSlice: () => void;
  onStop: () => void;
  onExport: (kind: "gcode" | "3mf" | "stl") => void;
  onOpenInSlicer: () => void;
  /** Start a message to the agent, for the person to look over and send. */
  onAsk: (text: string) => void;
  say: (text: string, bad?: boolean) => void;
};

/** Whole recipes, for when the sliders are too much. */
const RECIPES: { name: string; about: string; set: Partial<Prefs["slice"]> }[] = [
  { name: "Draft", about: "Quick and rough, to try the fit.", set: { layer: 0.28, walls: 2, infill: 10, shells: 3 } },
  { name: "Normal", about: "Good for most things.", set: { layer: 0.2, walls: 3, infill: 15, shells: 4 } },
  { name: "Fine", about: "Smooth curves. Takes nearly twice as long.", set: { layer: 0.12, walls: 3, infill: 15, shells: 6 } },
  { name: "Strong", about: "Thick walls, more infill. For parts under load.", set: { layer: 0.2, walls: 6, infill: 40, shells: 6 } },
];
const time = (m: number) => (m >= 59.5 ? `${Math.floor(Math.round(m) / 60)} h ${Math.round(m) % 60} min` : `${Math.max(1, Math.round(m))} min`);
const rgb = (c: Vec3) => `rgb(${c.join(" ")})`;
const cap = (s: string) => s.charAt(0).toUpperCase() + s.slice(1);

const COIN: Record<string, string> = { US: "USD", GB: "GBP", IN: "INR", CA: "CAD", AU: "AUD", NZ: "NZD", JP: "JPY", CH: "CHF", SE: "SEK", NO: "NOK", DK: "DKK", PL: "PLN", BR: "BRL", MX: "MXN", SG: "SGD", ZA: "ZAR", AE: "AED", CN: "CNY", KR: "KRW" };
const EURO = "AT BE CY DE EE ES FI FR GR HR IE IT LT LU LV MT NL PT SI SK".split(" ");
/** The money of the place this computer is set to. */
const coin = (() => { const r = new Intl.Locale(navigator.language).maximize().region ?? "US"; return EURO.includes(r) ? "EUR" : COIN[r] ?? "USD"; })();
const USUAL: Record<string, number> = { INR: 1500, JPY: 3000, KRW: 30000, CNY: 80, SEK: 230, NOK: 230, DKK: 160, PLN: 90, BRL: 120, MXN: 400, ZAR: 380, AED: 80 };
const money = (v: number) => new Intl.NumberFormat(undefined, { style: "currency", currency: coin }).format(v);

export function PrintPanel(p: Props) {
  const { bed, prefs, setPrefs, poll, layers, say } = p;
  const lists: Lists = bed.lists ?? { machines: p.machines, materials: p.materials, recipes: [], patterns: [["lines", "Lines", "Quick, for most things."]], purge: 0 };
  const { machines, materials } = lists;
  const [kit, setKit] = useState(false);
  // One that was removed, or comes from another computer, gives way to one there is.
  useEffect(() => {
    if (!bed.lists) return;
    const has = (l: { name: string }[], n: string) => (l.some((x) => x.name === n) ? n : l[0].name);
    const machine = has(machines, prefs.machine), material = has(materials, prefs.material);
    if (machine !== prefs.machine || material !== prefs.material) setPrefs({ machine, material });
  }, [bed.lists, prefs.machine, prefs.material]); // eslint-disable-line
  const s = prefs.slice, plate = bed.plate;
  const set = (v: Partial<typeof s>) => setPrefs({ slice: { ...s, ...v } });
  const machine = machines.find((m) => m.name === prefs.machine) ?? machines[0];
  const recipe = RECIPES.find((r) => Object.entries(r.set).every(([k, x]) => s[k as "layer"] === x));
  const done = layers > 0 && !!poll?.slice.summary;
  const mine = lists.recipes.find((r) => JSON.stringify(Object.entries(r.set).sort()) === JSON.stringify(Object.entries(s).sort()));
  /** A 3MF with the settings in it, the way the other program wants them. */
  const saveFor = async (whom: "bambu" | "prusa") => {
    try {
      const to = await pickSave(`${bed.tune ? `${bed.tune} test` : bed.sheet ? `plate ${bed.sheet + 1}` : "model"}.3mf`);
      if (!to) return;
      await call("print_save", { ...bed.job, path: to, for: whom });
      say(`Saved ${to.split("/").pop()}`);
    } catch (e) { say((e as Error).message, true); }
  };
  const result = useRef<HTMLDivElement>(null);
  useEffect(() => { if (layers) result.current?.scrollIntoView({ block: "nearest", behavior: "smooth" }); }, [layers]);
  const issues = plate?.check.issues ?? [];
  const groups = grouped(issues), todo = groups.filter((g) => g.level === "stop" || g.level === "warn"), notes = groups.filter((g) => g.level === "info");
  const well = issues.find((i) => i.level === "ok");
  // A problem lights up while it is pointed at, or for good once it is pressed.
  const [held, setHeld] = useState<string | null>(null);
  const [noted, setNoted] = useState(false);
  const heldNow = groups.find((g) => g.title === held);
  const back = () => p.light(litBy(heldNow));
  useEffect(back, [held, plate, noted]); // eslint-disable-line
  useEffect(() => () => p.light(null), []); // eslint-disable-line

  const fix = (g: Group, act: Fix["act"]) => {
    const each = g.items.flatMap((i) => i.fixes.filter((f) => f.act === act).map((f) => ({ f, i }))), f = each[0].f;
    if (act === "lay") each.forEach((x) => void bed.lay(x.f.value, "best"));
    else if (act === "spin") each.forEach((x) => x.i.piece !== null && void bed.lay(x.i.piece, { turn: [2, x.f.value] }));
    else if (act === "supports") set({ supports: true });
    else if (act === "brim") set({ brim: true });
    else if (act === "scale") bed.setScale(f.value);
    else if (act === "copies") bed.onlyWhatFits();
    else if (act === "apart") bed.setApart(true);
    else if (act === "petg") setPrefs({ material: "PETG" });
    else p.onAsk(`Fix this for printing on the ${prefs.machine} in ${prefs.material}: ${g.title.toLowerCase()}. ${g.items.map((i) => i.detail).join(" ")}`);
  };
  const problem = (g: Group) => {
    const lit = litBy(g), on = held === g.title;
    return (
      <li key={g.title} data-level={g.level} onMouseEnter={() => lit && p.light(lit)} onMouseLeave={() => lit && back()}>
        {g.level !== "info" && <span className="issue-icon">{Icons.warn}</span>}
        <div>
          {!(g.level === "info" && notes.length === 1) && <strong>{g.title}</strong>}
          {told(g).map((t) => <p key={t}>{t}</p>)}
          {(g.items.some((i) => i.fixes.length) || lit) && <div className="row">
            {fixesOf(g).map((f) => <Button key={f.act} size="sm" variant="secondary" disabled={p.locked && f.act === "ask"} onClick={() => fix(g, f.act)}>{f.label}</Button>)}
            {lit && <button className="link quiet show" aria-pressed={on} onClick={() => { setHeld(on ? null : g.title); if (!on) bed.setSolid(true); }}>{on ? "Hide" : "Show where"}</button>}
          </div>}
        </div>
      </li>
    );
  };

  return (
    <section className="panel side print" aria-label="Print">
      {p.head}
      {bed.tune ? <Tuning bed={bed} prefs={prefs} setPrefs={setPrefs} machine={machine} lists={lists} setLists={bed.setLists} poll={poll} done={done} say={say} onSlice={p.onSlice} onStop={p.onStop} onGcode={() => p.onExport("gcode")} onSave={(w) => void saveFor(w)} onAsk={p.onAsk} /> : <>
      <div className="panel-body">
        <Section id="setup" title="Printer and material" summary={[prefs.machine, prefs.material, ...bed.extras.more].join(", ")} extra={<Tooltip content="Your own printers, filaments and settings"><IconButton icon={Icons.gear} size="sm" label="Your own printers, filaments and settings" onClick={() => setKit(true)} /></Tooltip>}>
          <div className="print-setup">
            <Select aria-label="Printer" value={prefs.machine} onChange={(v) => setPrefs({ machine: v })}
              options={machines.map((m) => ({ value: m.name, label: m.name, description: `${m.bed.join(" × ")} mm${m.nozzle !== 0.4 ? `, ${m.nozzle} mm nozzle` : ""}` }))} />
            <Select aria-label="Material" value={prefs.material} onChange={(v) => setPrefs({ material: v })}
              options={materials.map((m) => ({ value: m.name, label: m.name, description: ABOUT[m.name] ?? `Nozzle ${m.nozzle}°, bed ${m.bed}°` }))} />
          </div>
          <Filaments bed={bed} first={prefs.material} machine={machine} materials={materials} />
          {machine.bambu && <Bambu {...p} machines={machines} materials={materials} />}
        </Section>

        {plate && (
          <Section id="check" title="Will it print?" summary={todo.length ? `${todo.length} to look at` : "Ready to print"}>
            {todo.length ? <ul className="issues">{todo.map(problem)}</ul> : well && <p className="well"><span className="issue-icon">{Icons.check}</span><span><strong>{well.title}.</strong> {well.detail}</span></p>}
            {notes.length > 0 && <div className="notes">
              <button className="link quiet" aria-expanded={noted} onClick={() => { setNoted(!noted); if (noted && heldNow?.level === "info") setHeld(null); }}><i>{Icons.down}</i>{notes.length === 1 ? notes[0].title : `${notes.length} notes`}</button>
              {noted && <ul className="issues">{notes.map(problem)}</ul>}
            </div>}
          </Section>
        )}

        <Section id="bed" title="On the bed">
          {bed.error ? <p className="note bad" role="alert">{bed.error}</p> : plate ? <><OnBed bed={bed} unit={p.unit} say={say} /><Painting bed={bed} s={s} bambu={machine.bambu} patterns={lists.patterns} /></> : <p className="note">Laying the parts out…</p>}
        </Section>

        <Section id="quality" title="Quality" summary={[mine?.name ?? recipe?.name ?? "Your own settings", ...unusual(s, Object.fromEntries(lists.patterns))].join(", ")}>
          <div className="recipes" role="group" aria-label="Quality">{RECIPES.map((r) => <button key={r.name} aria-pressed={r === recipe} onClick={() => set(r.set)}>{r.name}</button>)}</div>
          {lists.recipes.length > 0 && <Select size="sm" aria-label="Your own settings" placeholder="Your own settings" value={mine?.name ?? null} onChange={(v) => setPrefs({ slice: { ...s, ...lists.recipes.find((r) => r.name === v)!.set } })} options={lists.recipes.map((r) => ({ value: r.name, label: r.name }))} />}
          <p className="note">{mine ? "Settings of your own." : recipe?.about ?? "Your own settings. Pick one above to go back to a known mix."}</p>
          <Switch label="Supports" description="Snap-off props under steep overhangs." placement="end" size="sm" checked={s.supports} onChange={(e) => set({ supports: e.target.checked })} />
          {s.supports && <div className="recipes two" role="group" aria-label="Kind of supports">{([["normal", "Normal"], ["tree", "Tree"]] as const).map(([v, l]) => <button key={v} aria-pressed={s.support_style === v} onClick={() => set({ support_style: v })}>{l}</button>)}</div>}
          <Switch label="Brim" description="A peel-off rim that holds it down." placement="end" size="sm" checked={s.brim} onChange={(e) => set({ brim: e.target.checked })} />
          <Section id="settings" title="All settings" closed>
            <Detail s={s} set={set} machine={machine} patterns={lists.patterns} />
          </Section>
          <Pauses bed={bed} bambu={machine.bambu} layer={p.layer} layers={layers} height={p.height} />
          <button className="link quiet add-link" onClick={() => bed.setTune("flow")}>{Icons.test}Make a tuning print</button>
        </Section>

        {done && <div className="outcome" ref={result}><Result {...p} machines={machines} materials={materials} bambu={machine.bambu} /></div>}
      </div>
      <Next {...p} materials={materials} machine={machine} done={done} fix={fix} saveFor={saveFor} />
      </>}
      <Kit open={kit} close={() => setKit(false)} lists={lists} setLists={bed.setLists} prefs={prefs} setPrefs={setPrefs} say={say} />
    </section>
  );
}

type Group = { level: Issue["level"]; title: string; items: Issue[] };
/** The same finding on several pieces is said once. */
const grouped = (all: Issue[]) => all.reduce<Group[]>((o, i) => {
  const g = o.find((x) => x.title === i.title && x.level === i.level);
  if (g) g.items.push(i); else o.push({ level: i.level, title: i.title, items: [i] });
  return o;
}, []);
/** One line a piece; a closing sentence they all share comes once, at the end. */
const told = (g: Group) => {
  const cut = g.items.map((i) => /^(.*?\.) ([^.]+\.)$/s.exec(i.detail)), end = cut[0]?.[2];
  return g.items.length > 1 && end && cut.every((c) => c?.[2] === end) ? [...cut.map((c) => c![1]), end] : g.items.map((i) => i.detail);
};
const fixesOf = (g: Group) => {
  const all = g.items.flatMap((i) => i.fixes), n = all.filter((f) => f.act === "lay").length;
  return all.filter((f, k) => all.findIndex((x) => x.act === f.act) === k).map((f) => (f.act === "lay" && n > 1 ? { ...f, label: "Lay them on their best sides" } : f));
};
const litBy = (g?: Group): Lit => {
  const on = g?.items.filter((i) => i.mark && i.piece !== null) ?? [];
  return on.length ? { kind: on[0].mark!, bodies: on.map((i) => i.piece!) } : null;
};

const ABOUT: Record<string, string> = {
  PLA: "The easy one. Softens in a hot car.",
  PETG: "Tougher, fine outdoors.",
  ABS: "Heat proof. Needs a closed printer.",
  TPU: "Bends like rubber. Print it slowly.",
};

// ---- What lies on the bed ----

const MINUS = <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" aria-hidden="true"><path d="M5 12h14" /></svg>;
/** How many copies: press, type, or use the arrow keys. */
function Count({ name, value, set }: { name: string; value: number; set: (n: number) => void }) {
  const [text, setText] = useState<string | null>(null);
  const to = (n: number) => { setText(null); if (n !== value) set(Math.min(200, Math.max(1, n))); };
  const typed = () => { const n = parseInt(text ?? ""); to(Number.isFinite(n) ? n : value); };
  return (
    <div className="count" role="group" aria-label={`Copies of ${name}`}>
      <button aria-label="One less" disabled={value <= 1} onClick={() => to(value - 1)}>{MINUS}</button>
      <input aria-label={`Copies of ${name}`} inputMode="numeric" value={text ?? value} onFocus={(e) => e.target.select()} onChange={(e) => setText(e.target.value.replace(/\D/g, "").slice(0, 3))} onBlur={() => text !== null && typed()}
        onKeyDown={(e) => {
          const by = { ArrowUp: 1, ArrowDown: -1 }[e.key];
          if (by) { e.preventDefault(); to((parseInt(text ?? "") || value) + by); }
          else if (e.key === "Enter") { typed(); e.currentTarget.select(); }
          else if (e.key === "Escape") setText(null);
        }} />
      <button aria-label="One more" disabled={value >= 200} onClick={() => to(value + 1)}>{Icons.plus}</button>
    </div>
  );
}

const sized = (v: number, unit: "mm" | "in") => (unit === "in" ? (v / 25.4).toFixed(2) : v.toFixed(v < 10 ? 1 : 0));
function OnBed({ bed, unit, say }: { bed: Bed; unit: "mm" | "in"; say: Props["say"] }) {
  const { plate, plan, chosen, setChosen } = bed, several = (plate?.bodies.length ?? 0) > 1;
  // A piece chosen on the bed brings its turning buttons into view.
  const turns = useRef<HTMLDivElement>(null);
  useEffect(() => { if (several && chosen >= 0) turns.current?.scrollIntoView({ block: "nearest", behavior: "smooth" }); }, [several, chosen]);
  if (!plate) return null;
  const scale = Math.round(plan.scale * 100), largest = Math.floor(plate.fits_at * 100);
  const joined = plan.apart || plate.check.issues.some((i) => i.fixes.some((f) => f.act === "apart"));
  const b = plate.bodies[chosen];
  return (
    <>
      <Sheets bed={bed} />
      <ul className="pieces">
        {plate.bodies.map((x, i) => {
          const n = bed.choice(x.key).copies;
          return (
            <li key={x.key} data-on={(several && i === chosen) || undefined} data-off={!n || undefined}>
              {several && <label title={n ? "Leave it out" : "Print it"}><input type="checkbox" aria-label={`Print ${x.name}`} checked={n > 0} onChange={() => bed.put(x.key, { copies: n ? 0 : 1 })} /></label>}
              <button className="piece" disabled={!several} aria-pressed={several ? i === chosen : undefined} onClick={() => setChosen(i === chosen ? -1 : i)}>
                <span>{x.colors.slice(0, 3).map((c, k) => <i key={k} className="swatch" style={{ background: rgb(c) }} />)}<b>{x.name}</b></span>
                <small>{x.size ? x.size.map((v) => sized(v, unit)).join(" × ") + ` ${unit}` : "Left out"}</small>
              </button>
              {n > 0 && <Count name={x.name} value={n} set={(v) => bed.put(x.key, { copies: v })} />}
            </li>
          );
        })}
      </ul>
      {b?.size ? (
        <div className="lay" ref={turns}>
          <Ways key={b.key} bed={bed} piece={chosen} say={say} />
          <div className="turn-row">
            <span>Turn 90°</span>
            <span className="turns" role="group" aria-label="Turn by 90 degrees">
              {(["x", "y", "z"] as const).map((a, k) => <Tooltip key={a} content={["Tip it over, forwards", "Tip it over, sideways", "Turn it on the spot"][k]}><button data-axis={a} aria-label={`${["Tip it over, forwards", "Tip it over, sideways", "Turn it on the spot"][k]}, 90 degrees`} onClick={() => void bed.lay(chosen, { turn: [k, 90] })}>{Icons.turn}{a.toUpperCase()}</button></Tooltip>)}
            </span>
          </div>
          {!upright(bed.choice(b.key).turn) && <button className="link quiet" onClick={() => bed.put(b.key, { turn: UPRIGHT })}>As it was drawn</button>}
        </div>
      ) : several && <p className="note small">Click a piece here or on the bed to turn it.</p>}
      <div>
        <Slider label="Size" unit="%" value={scale} min={10} max={Math.max(300, scale)} step={1} origin={100} onCommit={(v) => bed.setScale(v / 100)} />
        {scale > largest && largest >= 10 && <p className="note small">Too big for the bed. <button className="link" onClick={() => bed.setScale(largest / 100)}>Shrink to {largest}%</button></p>}
        {scale !== 100 && scale <= largest && <p className="note small">Only the print. Your design keeps its size.</p>}
      </div>
      {joined && <Switch label="Print touching parts separately" description="Off, parts that touch come out as one piece." placement="end" size="sm" checked={plan.apart} onChange={(e) => bed.setApart(e.target.checked)} />}
    </>
  );
}

// ---- What the slice came to ----

function Result({ bed, poll, prefs, setPrefs, materials, bambu }: Props & { bambu: boolean }) {
  const sum = poll!.slice.summary!, names = [prefs.material, ...bed.extras.more];
  const priceOf = (m: string) => prefs.price[m] ?? USUAL[coin] ?? 20, price = priceOf(prefs.material);
  const idle = sum.minutes - sum.kinds.reduce((n, k) => n + k[0], 0);
  const [text, setText] = useState<string | null>(null);
  return (
    <Section id="result" title="What it takes" extra={bed.stale ? <Badge tone="warning" size="sm">Out of date</Badge> : undefined}>
      <div className="takes">
        <div><b>{time(sum.minutes)}</b><span>Time</span></div>
        <div><b>{sum.grams.toFixed(sum.grams < 10 ? 1 : 0)} g</b><span>{sum.metres.toFixed(1)} m</span></div>
        <div><b>{money(cost(sum, (i) => priceOf(names[i] ?? prefs.material)))}</b><span>Plastic</span></div>
      </div>
      <table className="lines">
        <thead><tr><th>Line</th><th>Time</th><th>Plastic</th></tr></thead>
        <tbody>{PATH_NAMES.map((n, i) => sum.kinds[i][1] > 0 && (
          <tr key={n}><td><i style={{ background: PATH_COLORS[i] }} />{n}</td><td>{time(sum.kinds[i][0])}</td><td>{sum.kinds[i][1].toFixed(1)} g</td></tr>
        ))}
          {idle >= 1 && <tr><td><i />Moving and cooling</td><td>{time(idle)}</td><td /></tr>}
        </tbody>
      </table>
      {sum.changes > 0 && <div className="wasted">
        <p><b>{sum.waste.toFixed(1)} g thrown away</b> on {sum.changes} {sum.changes === 1 ? "change" : "changes"} of filament, {Math.round((sum.waste / Math.max(0.01, sum.grams)) * 100)}% of the plastic.</p>
        <ul>{sum.tools.map((g, i) => g > 0 && <li key={i}>{i + 1}  {names[i] ?? prefs.material}<span>{g.toFixed(1)} g</span></li>)}</ul>
      </div>}
      {sum.notes.map((n) => <p key={n} className="note small">{n}</p>)}
      <label className="price">Price of 1 kg of {prefs.material}
        <span>{coin}<input inputMode="decimal" value={text ?? price} onFocus={(e) => e.target.select()} onChange={(e) => setText(e.target.value)}
          onKeyDown={(e) => { if (e.key === "Enter") e.currentTarget.blur(); }}
          onBlur={() => { const v = parseFloat((text ?? "").replace(",", ".")); if (v >= 0 && Number.isFinite(v)) setPrefs({ price: { ...prefs.price, [prefs.material]: v } }); setText(null); }} /></span>
      </label>
      <p className="note small">{bambu
        ? "All of this is Tessel's own estimate. The real print is sliced by Bambu Studio, so expect it to differ a little."
        : "Time is an estimate and depends on your printer. Tessel's slicer is new, so watch the first layer of your first print."}</p>
    </Section>
  );
}

// ---- The one thing to do next ----

function Next({ bed, poll, printer: st, slicer, layers, done, machine, prefs, locked, fix, say, materials, saveFor, onSlice, onStop, onExport, onOpenInSlicer }: Props & { machine: Machine; done: boolean; fix: (g: Group, act: Fix["act"]) => void; saveFor: (whom: "bambu" | "prusa") => Promise<void> }) {
  const [asking, setAsking] = useState(false);
  const groups = grouped(bed.plate?.check.issues ?? []), worries = groups.filter((g) => g.level === "warn" || g.level === "stop").length;
  const c = bed.plate?.check, sum = poll?.slice.summary, s = st?.status, own = st?.printer;
  const stop = c?.blocked ? groups.find((g) => g.level === "stop") : undefined;
  const live = !!s?.online, printing = ["preparing", "printing", "paused"].includes(s?.state ?? "");
  const names = [prefs.material, ...bed.extras.more], sheets = bed.plate?.sheets.length ?? 1;
  const send = () => call("printer_send", { ...bed.ask, start: false, name: "tessel" }).catch((e) => say(e.message, true));

  let main = <Button size="lg" disabled={!bed.plate || locked} onClick={onSlice}>{layers ? "Slice again" : "Slice"}</Button>;
  let line: React.ReactNode = locked ? "The agent is changing the model." : layers ? "Something changed since the last slice." : "Layers, time and plastic. Nothing prints yet.";
  if (!locked && worries) line = <>{worries === 1 ? "One thing" : `${worries} things`} may go wrong. <button className="link" onClick={() => document.querySelector(".issues")?.scrollIntoView({ block: "center", behavior: "smooth" })}>Look</button></>;
  let other: React.ReactNode = null;
  /** What the big button does, so the menu does not say it again. */
  let first: "" | "gcode" | "3mf" | "studio" = "";
  if (stop) {
    const all = fixesOf(stop), f = all.find((x) => x.act !== "ask") ?? all[0];
    line = stop.title + ".";
    main = f ? <Button size="lg" onClick={() => fix(stop, f.act)}>{f.label}</Button> : <Button size="lg" disabled>Slice</Button>;
  } else if (poll?.slice.running) {
    line = "Working out the layers.";
    main = <Button size="lg" loading>Slicing</Button>;
    other = <Button size="lg" variant="secondary" onClick={onStop}>Stop</Button>;
  } else if (done && !bed.stale && sum) {
    const facts = `${sheets > 1 ? `Plate ${bed.sheet + 1} of ${sheets}. ` : ""}About ${time(sum.minutes)} and ${sum.grams.toFixed(0)} g.`;
    if (!machine.bambu) {
      first = "gcode";
      line = `${facts} Copy the file to your printer's card, or open it in your printer's app.`;
      main = <Button size="lg" icon={Icons.save} onClick={() => onExport("gcode")}>Save G-code</Button>;
    } else if (!slicer) {
      first = "3mf";
      line = <>{facts} Open the file in Bambu Studio to print it. <button className="link" onClick={() => openUrl("https://bambulab.com/en/download/studio")}>Get Bambu Studio</button></>;
      main = <Button size="lg" icon={Icons.save} onClick={() => void saveFor("bambu")}>Save for Bambu Studio</Button>;
    } else if (!live) {
      first = "studio";
      line = `${facts} Finish it in Bambu Studio, or connect your printer above to print from here.`;
      main = <Button size="lg" onClick={onOpenInSlicer}>Open in Bambu Studio</Button>;
    } else if (st?.busy) {
      line = "You can keep working while this runs.";
      main = <Button size="lg" loading>{st.busy}</Button>;
    } else if (printing) {
      line = `${own?.name || "The printer"} is busy with another print. Send the file now and start it later on the printer.`;
      main = <Button size="lg" onClick={() => void send()}>Send to printer</Button>;
    } else {
      line = `${facts} Goes to ${own?.name || own?.model}.`;
      main = <Button size="lg" onClick={() => setAsking(true)}>Print</Button>;
    }
    if (st?.error && slicer && live && !st.busy && machine.bambu) line = <span className="bad">It was not sent. {st.error}</span>;
  }
  const more: DropdownMenuItem[] = [
    ...(slicer && first !== "studio" ? [{ label: "Open in Bambu Studio", icon: Icons.open, disabled: c?.blocked, onSelect: onOpenInSlicer }] : []),
    ...(slicer && live && machine.bambu ? [{ label: "Send without printing", description: "Start it later on the printer's screen", icon: Icons.printer, disabled: c?.blocked || !!st?.busy, onSelect: () => void send() }] : []),
    ...(first !== "3mf" ? [{ label: "Save for Bambu Studio or OrcaSlicer", description: "3MF with layout, parts and settings", icon: Icons.save, disabled: c?.blocked, onSelect: () => void saveFor("bambu") }] : []),
    ...(!machine.bambu ? [{ label: "Save for PrusaSlicer", description: "3MF with layout, parts and settings", icon: Icons.save, disabled: c?.blocked, onSelect: () => void saveFor("prusa") }] : []),
    { label: "Save STL", description: "Just the shape", icon: Icons.save, disabled: c?.blocked, onSelect: () => onExport("stl") },
    ...(!machine.bambu && first !== "gcode" ? [{ label: "Save G-code", description: "Slice it first", icon: Icons.save, disabled: true, onSelect: () => onExport("gcode") }] : []),
  ];
  return (
    <footer className="next">
      <p role="status">{line}</p>
      <div>
        {main}{other}
        <DropdownMenu aria-label="Other ways to print" side="top" align="end" width={280} items={more}
          trigger={({ toggle, triggerProps }) => <IconButton icon={Icons.more} label="Other ways to print" variant="secondary" {...triggerProps} onClick={toggle} />} />
      </div>
      <Start open={asking} close={() => setAsking(false)} bed={bed} status={s} names={names} materials={materials} printer={own?.name || own?.model || "the printer"} say={say} />
    </footer>
  );
}

// ---- The printer itself ----

const BLANK = { name: "", ip: "", serial: "", model: "A1", access_code: "" };

function Bambu({ printer: st, prefs, setPrefs, machines, materials, slicer, say }: Props) {
  const [adding, setAdding] = useState(false);
  const [form, setForm] = useState(BLANK);
  const [found, setFound] = useState<(typeof BLANK)[] | null>(null);
  const [busy, setBusy] = useState<"" | "find" | "join">("");
  const [trust, setTrust] = useState(false);
  const [err, setErr] = useState<string | null>(null);
  const [stopping, setStopping] = useState(false);
  const s = st?.status, own = st?.printer;
  const live = !!s?.online;
  const active = ["preparing", "printing", "paused"].includes(s?.state ?? "");
  const paused = s?.state === "paused";
  // Models without a bed of their own here use the closest one, as the core does.
  const its = (model?: string) => model ? machines.find((m) => m.name === `Bambu Lab ${model}`) ?? machines.find((m) => m.name === (/^[PX]/.test(model) ? "Bambu Lab X1 Carbon" : "Bambu Lab A1")) : undefined;
  const mine = its(own?.model);

  const join = async (printer: typeof BLANK | null) => {
    setBusy("join");
    setErr(null);
    try {
      await call("printer_connect", { printer, trust_again: trust });
      setAdding(false);
      setTrust(false);
      // Check and slice for the printer that is really there.
      const same = its(printer?.model ?? own?.model);
      if (same) setPrefs({ machine: same.name });
      say("Printer connected");
    } catch (e) {
      setErr((e as Error).message);
      if (!adding) edit();
    } finally { setBusy(""); }
  };
  const edit = () => { setForm({ ...BLANK, ...own }); setAdding(true); };
  const find = async () => {
    setBusy("find");
    setErr(null);
    try { setFound(await call("printer_find")); } catch (e) { setErr((e as Error).message); } finally { setBusy(""); }
  };
  const act = (what: string) => call("printer_do", { what }).catch((e) => say(e.message, true));
  const forget = () => { setAdding(false); void call("printer_forget").then(() => say("Printer removed"), (e) => say(e.message, true)); };
  const changed = /certificate|fingerprint|identity/i.test(err ?? "");
  const heat = (now: number, to: number) => <b>{Math.round(now)}°{to > 0 && Math.abs(to - now) > 2 && <i> of {Math.round(to)}°</i>}</b>;

  return (
    <div className="my-printer">
      {!own ? <button className="link quiet connect-link" onClick={() => { setForm(BLANK); setAdding(true); void find(); }}>{Icons.printer}Connect your printer</button> : (
        <div className="card">
          <div className="card-head">
            <span>{Icons.printer}</span>
            <strong>{own.name || own.model}</strong>
            <Badge tone={live ? (s!.state === "failed" ? "danger" : "success") : "neutral"} dot live={live && active} size="sm">{live ? STATES[s!.state] ?? cap(s!.state || "ready") : "Offline"}</Badge>
            <Tooltip content="Connection"><IconButton icon={Icons.gear} label="Printer connection" size="sm" onClick={edit} /></Tooltip>
          </div>
          {!live && <><p className="note">{st?.error || s?.error || "Not connected. Check that it is on and on this network."}</p><Button size="sm" variant="secondary" loading={busy === "join"} onClick={() => join(null)}>Reconnect</Button></>}
          {live && s && <>
            <div className="temps"><span>Nozzle {heat(s.nozzle, s.nozzle_target)}</span><span>Bed {heat(s.bed, s.bed_target)}</span></div>
            {active && <>
              <div className="bar" role="progressbar" aria-label="Print progress" aria-valuenow={s.percent} aria-valuemin={0} aria-valuemax={100}><i style={{ width: `${s.percent}%` }} /></div>
              <p className="note">{s.percent}%, {time(s.minutes_left)} left{s.layers > 0 && `, layer ${s.layer} of ${s.layers}`}{s.file && <><br />{s.file}</>}</p>
              <div className="row"><Button size="sm" variant="secondary" onClick={() => act(paused ? "resume" : "pause")}>{paused ? "Resume" : "Pause"}</Button><Button size="sm" variant="ghost" onClick={() => setStopping(true)}>Stop print</Button></div>
            </>}
            {s.nozzle_size > 0 && Math.abs(s.nozzle_size - 0.4) > 0.01 && <p className="note bad" role="alert">It has a {s.nozzle_size} mm nozzle. From here a Bambu printer is set up for 0.4 mm: fit that one, or finish the print in Bambu Studio.</p>}
            {s.heard > 20 && <p className="note bad" role="status">Not heard from for {s.heard} seconds. What you see here may be old.</p>}
            {s.error && <p className="note bad" role="alert">{s.error}</p>}
            {!!s.ams.length && <ul className="ams" aria-label="Loaded filament">{s.ams.map((t) => <li key={t.slot} data-off={!t.material || undefined}><i className="swatch" style={{ background: t.color || "transparent" }} />{t.slot + 1} {t.material || "Empty"}</li>)}</ul>}
            {s.spool && <p className="note small">On the spool holder: {s.spool}</p>}
            {!active && !!s.ams.length && ![...s.ams.map((t) => t.material), s.spool].some((m) => m && sameStuff(m, kindOf(materials, prefs.material))) && <p className="note bad" role="status">No {prefs.material} is loaded. Load it, or choose what is loaded as the material.</p>}
            {st?.busy && <p className="note" role="status">{st.busy}…</p>}
            {st?.error && <p className="note bad" role="alert">{st.error}</p>}
            {st?.made && <p className="note">Bambu's own estimate for what was sent: {time(st.made[0])}, {st.made[1].toFixed(0)} g.</p>}
          </>}
          {mine && mine.name !== prefs.machine && <p className="note">This is set up for another printer. <button className="link" onClick={() => setPrefs({ machine: mine.name })}>Use {mine.name}</button></p>}
          {live && !slicer && <p className="note">To print from here, Tessel also needs Bambu Studio on this Mac: it knows how to drive each Bambu printer. <button className="link" onClick={() => openUrl("https://bambulab.com/en/download/studio")}>Get Bambu Studio</button></p>}
        </div>
      )}

      <Dialog open={adding} onOpenChange={setAdding} title={own ? "Printer connection" : "Connect your Bambu printer"} size="md"
        description="Over your own network. Nothing goes through Bambu's cloud."
        footer={<>{own && <Button variant="ghost" onClick={forget}>Remove printer</Button>}<Button variant="secondary" onClick={() => setAdding(false)}>Cancel</Button><Button loading={busy === "join"} disabled={!form.ip || !form.serial || (!form.access_code && !own?.has_code)} onClick={() => join(form)}>Connect</Button></>}>
        <div className="form">
          <ol className="howto">
            <li>On the printer's screen open Settings, then the network page (WLAN).</li>
            <li>Turn on LAN Only Mode, and then Developer Mode below it. Without them you can watch the printer, but not send prints.</li>
            <li>Choose the printer here and type the access code from that same page.</li>
          </ol>
          <div className="found">
            {busy === "find" ? <p className="note">Looking on your network…</p> : found?.length ? found.map((f) => (
              <button key={f.serial} data-on={f.serial === form.serial || undefined} onClick={() => setForm({ ...form, name: f.name, ip: f.ip, serial: f.serial, model: f.model })}><strong>{f.name || f.model}</strong><span>{f.model} · {f.ip}</span></button>
            )) : found && <p className="note">No printer answered. Check that it is on and on the same network as this Mac, or fill in the details from its screen.</p>}
            <Button size="sm" variant="ghost" icon={Icons.refresh} disabled={busy === "find"} onClick={find}>{found ? "Search again" : "Search the network"}</Button>
          </div>
          <TextField label="Access code" type="password" autoComplete="off" hint={own?.has_code ? "Leave empty to keep the saved one." : "Eight characters. Kept in your Mac's keychain."} value={form.access_code} onChange={(e) => setForm({ ...form, access_code: e.target.value })} />
          <div className="pair">
            <TextField label="IP address" placeholder="192.168.1.50" value={form.ip} onChange={(e) => setForm({ ...form, ip: e.target.value })} />
            <Select label="Model" value={form.model} onChange={(v) => setForm({ ...form, model: v })} options={[...new Set(["A1", "A1 mini", "P1S", "P1P", "P2S", "X1 Carbon", "X1E", "H2S", "H2D", form.model])].map((m) => ({ value: m, label: m }))} />
          </div>
          <TextField label="Serial number" hint="On the printer's screen under Settings, then Device." value={form.serial} onChange={(e) => setForm({ ...form, serial: e.target.value })} />
          {err && <p className="note bad" role="alert">{err}</p>}
          {changed && <Switch size="sm" label="This is my printer, trust it again" description="Only if you reset or updated it yourself." checked={trust} onChange={(e) => setTrust(e.target.checked)} />}
        </div>
      </Dialog>
      <AlertDialog open={stopping} onOpenChange={setStopping} title="Stop the print?" danger confirmLabel="Stop print"
        description="A stopped print cannot be continued." onConfirm={() => { setStopping(false); void act("stop"); }} />
    </div>
  );
}
const STATES: Record<string, string> = { idle: "Ready", preparing: "Preparing", printing: "Printing", paused: "Paused", finished: "Finished", failed: "Stopped" };
