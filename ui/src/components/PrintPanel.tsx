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
import { call, openUrl, type Fix, type Issue, type Machine, type Material, type Poll, type Prefs, type PrinterState, type PrinterStatus, type Vec3 } from "@/lib/api";
import { upright, UPRIGHT, type Bed } from "@/lib/plate";
import type { Lit } from "@/lib/plateview";
import { PATH_COLORS, PATH_NAMES } from "@/lib/viewport";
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
  const { bed, prefs, setPrefs, machines, materials, poll, layers } = p;
  const s = prefs.slice, plate = bed.plate;
  const set = (v: Partial<typeof s>) => setPrefs({ slice: { ...s, ...v } });
  const machine = machines.find((m) => m.name === prefs.machine) ?? machines[0];
  const recipe = RECIPES.find((r) => Object.entries(r.set).every(([k, x]) => s[k as "layer"] === x));
  const done = layers > 0 && !!poll?.slice.summary;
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
      <div className="panel-body">
        <Section id="setup" title="Printer and material" summary={`${prefs.machine}, ${prefs.material}`}>
          <div className="print-setup">
            <Select aria-label="Printer" value={prefs.machine} onChange={(v) => setPrefs({ machine: v })}
              options={machines.map((m) => ({ value: m.name, label: m.name, description: m.bed.join(" × ") + " mm" }))} />
            <Select aria-label="Material" value={prefs.material} onChange={(v) => setPrefs({ material: v })}
              options={materials.map((m) => ({ value: m.name, label: m.name, description: ABOUT[m.name] ?? `Nozzle ${m.nozzle}°, bed ${m.bed}°` }))} />
          </div>
          {machine.bambu && <Bambu {...p} />}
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
          {bed.error ? <p className="note bad" role="alert">{bed.error}</p> : plate ? <OnBed bed={bed} /> : <p className="note">Laying the parts out…</p>}
        </Section>

        <Section id="quality" title="Quality" summary={[recipe?.name ?? "Your own settings", s.supports && "supports", s.brim && "brim"].filter(Boolean).join(", ")}>
          <div className="recipes" role="group" aria-label="Quality">{RECIPES.map((r) => <button key={r.name} aria-pressed={r === recipe} onClick={() => set(r.set)}>{r.name}</button>)}</div>
          <p className="note">{recipe?.about ?? "Your own settings. Pick one above to go back to a known mix."}</p>
          <Switch label="Supports" description="Snap-off props under steep overhangs." placement="end" size="sm" checked={s.supports} onChange={(e) => set({ supports: e.target.checked })} />
          <Switch label="Brim" description="A peel-off rim that holds it down." placement="end" size="sm" checked={s.brim} onChange={(e) => set({ brim: e.target.checked })} />
          <Section id="settings" title="All settings" closed>
            <div className="group settings">
              <Setting about="Thin layers look smoother, thick ones print faster."><Slider label="Layer height" unit="mm" value={s.layer} min={0.08} max={0.28} step={0.02} onCommit={(v) => set({ layer: v })} /></Setting>
              <Setting about="Lines around the outside. More walls add more strength than more infill."><Slider label="Walls" value={s.walls} min={1} max={8} step={1} onCommit={(v) => set({ walls: v })} /></Setting>
              <Setting about="How full the inside is. 15% is plenty for most things, 100% is solid."><Slider label="Infill" unit="%" value={s.infill} min={0} max={100} step={5} onCommit={(v) => set({ infill: v })} /></Setting>
              <Setting about="Solid layers on top and underneath. Too few and the infill shows through."><Slider label="Top and bottom layers" value={s.shells} min={1} max={10} step={1} onCommit={(v) => set({ shells: v })} /></Setting>
              {!machine.bambu && <Setting about="Slower is safer. Outer walls go at half this speed."><Slider label="Speed" unit="mm/s" value={s.speed} min={20} max={200} step={10} onCommit={(v) => set({ speed: v })} /></Setting>}
            </div>
          </Section>
        </Section>

        {done && <div className="outcome" ref={result}><Result {...p} bambu={machine.bambu} /></div>}
      </div>
      <Next {...p} machine={machine} done={done} fix={fix} />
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
const Setting = ({ about, children }: { about: string; children: React.ReactNode }) => <div>{children}<p className="note small">{about}</p></div>;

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

function OnBed({ bed }: { bed: Bed }) {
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
      <ul className="pieces">
        {plate.bodies.map((x, i) => {
          const n = bed.choice(x.key).copies;
          return (
            <li key={x.key} data-on={(several && i === chosen) || undefined} data-off={!n || undefined}>
              {several && <label title={n ? "Leave it out" : "Print it"}><input type="checkbox" aria-label={`Print ${x.name}`} checked={n > 0} onChange={() => bed.put(x.key, { copies: n ? 0 : 1 })} /></label>}
              <button className="piece" disabled={!several} aria-pressed={several ? i === chosen : undefined} onClick={() => setChosen(i === chosen ? -1 : i)}>
                <span>{x.colors.slice(0, 3).map((c, k) => <i key={k} className="swatch" style={{ background: rgb(c) }} />)}<b>{x.name}</b></span>
                <small>{x.size ? x.size.map((v) => v.toFixed(v < 10 ? 1 : 0)).join(" × ") + " mm" : "Left out"}</small>
              </button>
              {n > 0 && <Count name={x.name} value={n} set={(v) => bed.put(x.key, { copies: v })} />}
            </li>
          );
        })}
      </ul>
      {b?.size ? (
        <div className="lay" ref={turns}>
          <Button size="sm" variant="secondary" onClick={() => void bed.lay(chosen, "best")}>Best side down</Button>
          <Button size="sm" variant={bed.picking ? "primary" : "secondary"} aria-pressed={bed.picking} onClick={() => bed.setPicking(!bed.picking)}>{bed.picking ? "Click the face" : "Pick a face"}</Button>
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

function Result({ bed, poll, prefs, setPrefs, bambu }: Props & { bambu: boolean }) {
  const sum = poll!.slice.summary!, price = prefs.price[prefs.material] ?? USUAL[coin] ?? 20;
  const idle = sum.minutes - sum.kinds.reduce((n, k) => n + k[0], 0);
  const [text, setText] = useState<string | null>(null);
  return (
    <Section id="result" title="What it takes" extra={bed.stale ? <Badge tone="warning" size="sm">Out of date</Badge> : undefined}>
      <div className="takes">
        <div><b>{time(sum.minutes)}</b><span>Time</span></div>
        <div><b>{sum.grams.toFixed(sum.grams < 10 ? 1 : 0)} g</b><span>{sum.metres.toFixed(1)} m</span></div>
        <div><b>{money((sum.grams / 1000) * price)}</b><span>Plastic</span></div>
      </div>
      <table className="lines">
        <thead><tr><th>Line</th><th>Time</th><th>Plastic</th></tr></thead>
        <tbody>{PATH_NAMES.map((n, i) => sum.kinds[i][1] > 0 && (
          <tr key={n}><td><i style={{ background: PATH_COLORS[i] }} />{n}</td><td>{time(sum.kinds[i][0])}</td><td>{sum.kinds[i][1].toFixed(1)} g</td></tr>
        ))}
          {idle >= 1 && <tr><td><i />Moving and cooling</td><td>{time(idle)}</td><td /></tr>}
        </tbody>
      </table>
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

function Next({ bed, poll, printer: st, slicer, layers, done, machine, prefs, locked, fix, say, onSlice, onStop, onExport, onOpenInSlicer }: Props & { machine: Machine; done: boolean; fix: (g: Group, act: Fix["act"]) => void }) {
  const [asking, setAsking] = useState(false);
  const [slot, setSlot] = useState<string | null>(null);
  const groups = grouped(bed.plate?.check.issues ?? []), worries = groups.filter((g) => g.level === "warn" || g.level === "stop").length;
  const c = bed.plate?.check, sum = poll?.slice.summary, s = st?.status, own = st?.printer;
  const stop = c?.blocked ? groups.find((g) => g.level === "stop") : undefined;
  const live = !!s?.online, printing = ["preparing", "printing", "paused"].includes(s?.state ?? "");
  const colours = [...new Map((bed.plate?.bodies ?? []).filter((b) => b.size).flatMap((b) => b.colors).map((k) => [k.join(), k])).values()];
  const best = match(s, prefs.material, colours[0]), pick = slot ?? best;
  const tray = s?.ams.find((t) => String(t.slot) === pick);
  const wrong = tray ? !sameStuff(tray.material, prefs.material) : false;
  const send = (start: boolean) => call("printer_send", { ...bed.ask, start, slot: pick === "none" ? null : +pick, name: "tessel" }).catch((e) => say(e.message, true));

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
    const facts = `About ${time(sum.minutes)} and ${sum.grams.toFixed(0)} g.`;
    if (!machine.bambu) {
      first = "gcode";
      line = `${facts} Copy the file to your printer's card, or open it in your printer's app.`;
      main = <Button size="lg" icon={Icons.save} onClick={() => onExport("gcode")}>Save G-code</Button>;
    } else if (!slicer) {
      first = "3mf";
      line = <>{facts} Open the file in Bambu Studio to print it. <button className="link" onClick={() => openUrl("https://bambulab.com/en/download/studio")}>Get Bambu Studio</button></>;
      main = <Button size="lg" icon={Icons.save} onClick={() => onExport("3mf")}>Save for Bambu Studio</Button>;
    } else if (!live) {
      first = "studio";
      line = `${facts} Finish it in Bambu Studio, or connect your printer above to print from here.`;
      main = <Button size="lg" onClick={onOpenInSlicer}>Open in Bambu Studio</Button>;
    } else if (st?.busy) {
      line = "You can keep working while this runs.";
      main = <Button size="lg" loading>{st.busy}</Button>;
    } else if (printing) {
      line = `${own?.name || "The printer"} is busy with another print. Send the file now and start it later on the printer.`;
      main = <Button size="lg" onClick={() => void send(false)}>Send to printer</Button>;
    } else {
      line = `${facts} Goes to ${own?.name || own?.model}.`;
      main = <Button size="lg" onClick={() => setAsking(true)}>Print</Button>;
    }
    if (st?.error && slicer && live && !st.busy && machine.bambu) line = <span className="bad">It was not sent. {st.error}</span>;
  }
  const more: DropdownMenuItem[] = [
    ...(slicer && first !== "studio" ? [{ label: "Open in Bambu Studio", icon: Icons.open, disabled: c?.blocked, onSelect: onOpenInSlicer }] : []),
    ...(slicer && live && machine.bambu ? [{ label: "Send without printing", description: "Start it later on the printer's screen", icon: Icons.printer, disabled: c?.blocked || !!st?.busy, onSelect: () => void send(false) }] : []),
    ...(first !== "3mf" ? [{ label: "Save 3MF", description: "Keeps pieces, colours and layout", icon: Icons.save, disabled: c?.blocked, onSelect: () => onExport("3mf") }] : []),
    { label: "Save STL", description: "Just the shape", icon: Icons.save, disabled: c?.blocked, onSelect: () => onExport("stl") },
    ...(!machine.bambu && first !== "gcode" ? [{ label: "Save G-code", description: "Slice it first", icon: Icons.save, disabled: true, onSelect: () => onExport("gcode") }] : []),
  ];
  return (
    <footer className="next">
      <p role="status">{line}</p>
      <div>
        {main}{other}
        <DropdownMenu aria-label="Other ways to print" side="top" align="end" width={250} items={more}
          trigger={({ toggle, triggerProps }) => <IconButton icon={Icons.more} label="Other ways to print" variant="secondary" {...triggerProps} onClick={toggle} />} />
      </div>
      <AlertDialog open={asking} onOpenChange={setAsking} title="Start this print?" confirmLabel="Start printing"
        description={`${own?.name || own?.model} will heat up and start by itself. Check that the bed is clear and clean.`}
        onConfirm={() => { setAsking(false); void send(true); }}>
        <div className="form">
          {s?.ams.length ? <Select label="Filament" value={pick} onChange={setSlot}
            options={[...s.ams.map((t) => ({ value: String(t.slot), label: `Slot ${t.slot + 1}, ${t.material || "empty"}${String(t.slot) === best ? ", closest match" : ""}`, disabled: !t.material, icon: <i className="swatch" style={{ background: t.color || "transparent" }} /> })), { value: "none", label: "External spool" }]} />
            : <p className="note">Uses the spool that is loaded. Make sure it is {prefs.material}.</p>}
          {wrong && <p className="note bad" role="alert">That slot holds {tray!.material}, but this is set up for {prefs.material}. Choose another slot, or change the material.</p>}
          {!!s?.ams.length && !wrong && pick === "none" && <p className="note">No slot holds {prefs.material}, so this uses the spool on the holder. Make sure it is {prefs.material}.</p>}
          {colours.length > 1 && <p className="note">Your parts have {colours.length} colours. From here they all print in one. For several colours, use Open in Bambu Studio.</p>}
        </div>
      </AlertDialog>
    </footer>
  );
}

const sameStuff = (a: string, b: string) => a.trim().toLowerCase() === b.trim().toLowerCase();
/** The AMS slot with the right material and the nearest colour, else the holder. */
function match(s: PrinterStatus | null | undefined, material: string, colour?: Vec3): string {
  const far = (hex: string) => {
    const n = parseInt(hex.slice(1), 16);
    return colour && Number.isFinite(n) ? Math.hypot(((n >> 16) & 255) - colour[0], ((n >> 8) & 255) - colour[1], (n & 255) - colour[2]) : 0;
  };
  const fit = (s?.ams ?? []).filter((t) => sameStuff(t.material, material)).sort((a, b) => far(a.color) - far(b.color));
  return fit.length ? String(fit[0].slot) : "none";
}

// ---- The printer itself ----

const BLANK = { name: "", ip: "", serial: "", model: "A1", access_code: "" };

function Bambu({ printer: st, prefs, setPrefs, machines, slicer, say }: Props) {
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
            {s.error && <p className="note bad" role="alert">{s.error}</p>}
            {!!s.ams.length && <ul className="ams" aria-label="Loaded filament">{s.ams.map((t) => <li key={t.slot} data-off={!t.material || undefined}><i className="swatch" style={{ background: t.color || "transparent" }} />{t.slot + 1} {t.material || "Empty"}</li>)}</ul>}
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
