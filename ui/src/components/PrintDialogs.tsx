import { useEffect, useRef, useState } from "react";
import { Button } from "@/components/ui/button";
import { Dialog } from "@/components/ui/dialog";
import { NumberInput } from "@/components/ui/number-input";
import { SegmentedControl } from "@/components/ui/segmented-control";
import { Select } from "@/components/ui/select";
import { Switch } from "@/components/ui/switch";
import { TextArea } from "@/components/ui/text-area";
import { TextField } from "@/components/ui/text-field";
import { call, DEFAULTS, pickOpen, type Machine, type Material, type Poll, type Prefs, type PrinterStatus, type SliceSettings } from "@/lib/api";
import type { Bed } from "@/lib/plate";
import { freeName, needed, slotsFor, type TuneId } from "@/lib/printing";
import type { Pattern } from "./PrintMore";

export type Recipe = { name: string; set: SliceSettings };
/** What there is to choose from, the person's own included. */
export type Lists = { machines: Machine[]; materials: Material[]; recipes: Recipe[]; patterns: Pattern[]; purge: number };
type Say = (t: string, bad?: boolean) => void;

// ---- Own printers, filaments and settings ----

type OwnMachine = { name: string; bed: [number, number, number]; closed: boolean; bed_heat: number; nozzle_heat: number; nozzle: number; speed: number; accel: number; travel: number; retract: number; firmware: string; tools: number; start: string; end: string; bambu: boolean };
type OwnMaterial = { name: string; kind: string; density: number; nozzle: number; bed: number; range: [number, number]; melt: number; fan: number; warps: boolean };
type Edit = { what: "printer"; was: string | null; value: OwnMachine } | { what: "filament"; was: string | null; value: OwnMaterial };

export function Kit({ open, close, lists, setLists, prefs, setPrefs, say }: { open: boolean; close: () => void; lists: Lists; setLists: (l: Lists) => void; prefs: Prefs; setPrefs: (p: Partial<Prefs>) => void; say: Say }) {
  const [edit, setEdit] = useState<Edit | null>(null), [err, setErr] = useState(""), [told, setTold] = useState<{ kept: string[]; notes: string[] } | null>(null);
  const [sure, setSure] = useState(""), [busy, setBusy] = useState(false), [naming, setNaming] = useState("");
  useEffect(() => { if (open) { setEdit(null); setErr(""); setTold(null); setSure(""); setNaming(""); } }, [open]);
  const run = async (f: () => Promise<unknown>) => { setBusy(true); setErr(""); try { await f(); } catch (e) { setErr((e as Error).message); } finally { setBusy(false); } };
  const own = { printer: lists.machines.filter((m) => m.own).map((m) => m.name), filament: lists.materials.filter((m) => m.own).map((m) => m.name), recipe: lists.recipes.map((r) => r.name) };
  const all = [...lists.machines, ...lists.materials].map((m) => m.name);
  const start = (what: "printer" | "filament", name: string, copy: boolean) => run(async () => {
    const value = await call<OwnMachine & OwnMaterial>("print_profile", { what, name });
    setEdit({ what, was: copy ? null : name, value: copy ? { ...value, name: freeName(name, all) } : value });
  });
  const keep = () => edit && run(async () => {
    setLists(await call<Lists>("print_keep", edit));
    setPrefs(edit.what === "printer" ? { machine: edit.value.name } : { material: edit.value.name });
    say(`${edit.value.name} kept and chosen`);
    setEdit(null);
  });
  const drop = (what: keyof typeof own, name: string) => run(async () => {
    const kind = lists.materials.find((m) => m.name === name)?.kind;
    const l = await call<Lists>("print_drop", { what, name });
    if (what === "printer" && prefs.machine === name) setPrefs({ machine: DEFAULTS.machine });
    if (what === "filament" && prefs.material === name) setPrefs({ material: l.materials.find((m) => m.name === kind)?.name ?? DEFAULTS.material });
    setLists(l);
    setSure("");
  });
  const load = () => run(async () => {
    const path = await pickOpen("settings");
    if (!path) return;
    const l = await call<Lists & { kept: string[]; notes: string[] }>("print_import", { path });
    setLists(l);
    setTold(l);
  });
  const put = (v: object) => setEdit((e) => e && ({ ...e, value: { ...e.value, ...v } }) as Edit);
  const num = (label: string, value: number, set: (n: number) => void, unit = "", step = 1) => <NumberInput label={label} value={value} min={0} step={step} unit={unit || undefined} formatOptions={{ maximumFractionDigits: 3, useGrouping: false }} onValueChange={(n) => set(n ?? 0)} />;
  const row = (what: keyof typeof own, name: string) => (
    <li key={what + name}><span>{name}</span>
      {what === "recipe" ? <button className="link quiet" onClick={() => { setPrefs({ slice: { ...DEFAULTS.slice, ...lists.recipes.find((r) => r.name === name)!.set } }); say(`Using ${name}`); }}>Use</button> : <button className="link quiet" onClick={() => void start(what, name, false)}>Change</button>}
      {sure === what + name ? <button className="link bad" onClick={() => void drop(what, name)}>Remove for good</button> : <button className="link quiet" onClick={() => setSure(what + name)}>Remove</button>}
    </li>
  );
  const group = (what: keyof typeof own, head: string, none: string) => <section><h4>{head}</h4>{own[what].length ? <ul className="kit">{own[what].map((n) => row(what, n))}</ul> : <p className="note small">{none}</p>}</section>;
  const p = edit?.what === "printer" ? edit.value : null, f = edit?.what === "filament" ? edit.value : null;
  return (
    <Dialog open={open} onOpenChange={(o) => { if (!o) close(); }} size="md" title={edit ? (edit.was ? `Change ${edit.was}` : edit.what === "printer" ? "Your own printer" : "Your own filament") : "Your printers, filaments and settings"}
      description={edit ? undefined : "Copies of what Tessel knows, changed to suit yours. The originals stay as they are."}
      footer={edit ? <><Button variant="secondary" onClick={() => { setEdit(null); setErr(""); }}>Back</Button><Button loading={busy} disabled={!edit.value.name.trim()} onClick={() => void keep()}>Keep it</Button></> : <Button variant="secondary" onClick={close}>Done</Button>}>
      <div className="form kit-form">
        {!edit && <>
          {group("printer", "Printers", "None of your own yet.")}
          <Button size="sm" variant="secondary" disabled={busy} onClick={() => void start("printer", prefs.machine, true)}>Start from {prefs.machine}</Button>
          {group("filament", "Filaments", "None of your own yet.")}
          <Button size="sm" variant="secondary" disabled={busy} onClick={() => void start("filament", prefs.material, true)}>Start from {prefs.material}</Button>
          {group("recipe", "Settings", "Keep the ones in use now under a name.")}
          <form className="keep-as" onSubmit={(e) => { e.preventDefault(); void run(async () => { setLists(await call<Lists>("print_keep", { what: "recipe", value: { name: naming.trim(), set: prefs.slice } })); setNaming(""); }); }}>
            <TextField aria-label="Name for these settings" placeholder="Name for the settings in use" value={naming} maxLength={60} onChange={(e) => setNaming(e.target.value)} />
            <Button type="submit" variant="secondary" disabled={!naming.trim() || busy}>{own.recipe.includes(naming.trim()) ? "Replace" : "Keep"}</Button>
          </form>
          <section><h4>From another slicer</h4><p className="note small">Settings saved by Bambu Studio, OrcaSlicer or PrusaSlicer: a .json or .ini file, a bundle, or PrusaSlicer's own G-code.</p></section>
          <Button size="sm" variant="secondary" loading={busy} onClick={() => void load()}>Open a settings file</Button>
          {told && <div role="status"><p className="note">{told.kept.length ? `Kept ${told.kept.join(", ")}.` : "Nothing in it could be used."}</p>{told.notes.map((n) => <p key={n} className="note small">{n}</p>)}</div>}
        </>}
        {edit && <TextField label="Name" value={edit.value.name} maxLength={60} onChange={(e) => put({ name: e.target.value })} />}
        {p && <>
          <div className="trio">{["Width", "Depth", "Height"].map((l, i) => <div key={l}>{num(l, p.bed[i], (n) => put({ bed: p.bed.map((v, k) => (k === i ? n : v)) }), "mm")}</div>)}</div>
          <div className="pair">{num("Nozzle", p.nozzle, (n) => put({ nozzle: n }), "mm", 0.1)}{num("Filaments it holds", p.tools, (n) => put({ tools: Math.round(n) }))}</div>
          <div className="pair">{num("Hottest nozzle", p.nozzle_heat, (n) => put({ nozzle_heat: Math.round(n) }), "°", 5)}{num("Hottest bed", p.bed_heat, (n) => put({ bed_heat: Math.round(n) }), "°", 5)}</div>
          <div className="pair">{num("Speed", p.speed, (n) => put({ speed: n }), "mm/s", 10)}{num("Speed between lines", p.travel, (n) => put({ travel: n }), "mm/s", 10)}</div>
          <div className="pair">{num("Acceleration", p.accel, (n) => put({ accel: n }), "mm/s²", 100)}{num("Pull back", p.retract, (n) => put({ retract: n }), "mm", 0.1)}</div>
          {!p.bambu && <Select label="Its software" value={p.firmware} onChange={(v) => put({ firmware: v })} options={[{ value: "marlin", label: "Marlin", description: "Most printers" }, { value: "klipper", label: "Klipper" }, { value: "prusa", label: "Prusa" }]} />}
          <Switch size="sm" label="Closed all round" description="Walls and a door keep the print warm." checked={p.closed} onChange={(e) => put({ closed: e.target.checked })} />
          {!p.bambu && <><TextArea label="G-code before the print" optional hint="Empty for the plain steps: home, heat, prime." minRows={2} maxRows={8} spellCheck={false} value={p.start} onChange={(e) => put({ start: e.target.value })} />
          <TextArea label="G-code after the print" optional minRows={2} maxRows={8} spellCheck={false} value={p.end} onChange={(e) => put({ end: e.target.value })} /></>}
        </>}
        {f && <>
          <div className="pair"><TextField label="What it is" hint="PLA, PETG, ABS…" value={f.kind} onChange={(e) => put({ kind: e.target.value })} />{num("Density", f.density, (n) => put({ density: n }), "g/cm³", 0.01)}</div>
          <div className="pair">{num("Nozzle", f.nozzle, (n) => put({ nozzle: Math.round(n) }), "°", 5)}{num("Bed", f.bed, (n) => put({ bed: Math.round(n) }), "°", 5)}</div>
          <div className="pair">{num("Coolest nozzle", f.range[0], (n) => put({ range: [Math.round(n), f.range[1]] }), "°", 5)}{num("Hottest nozzle", f.range[1], (n) => put({ range: [f.range[0], Math.round(n)] }), "°", 5)}</div>
          <div className="pair">{num("Melts at most", f.melt, (n) => put({ melt: n }), "mm³/s", 0.5)}{num("Fan", f.fan, (n) => put({ fan: Math.min(100, Math.round(n)) }), "%", 5)}</div>
          <Switch size="sm" label="Needs warm air" description="It lifts or cracks on an open printer." checked={f.warps} onChange={(e) => put({ warps: e.target.checked })} />
        </>}
        {err && <p className="note bad" role="alert">{err}</p>}
      </div>
    </Dialog>
  );
}

// ---- Starting a print ----

type Told = { lines: string[]; warn: string[]; stop: string[]; key: string };

/** Nothing starts before a person has read what will happen and pressed the button here. */
export function Start({ open, close, bed, status, names, materials, printer, say }: { open: boolean; close: () => void; bed: Bed; status: PrinterStatus | null | undefined; /** The filaments, the first one first. */ names: string[]; materials: Material[]; printer: string; say: Say }) {
  const safe = useRef<HTMLButtonElement>(null);
  const bodies = (bed.plate?.bodies ?? []).filter((b) => b.size);
  const used = needed(bed.extras, bodies.flatMap((b) => b.parts));
  const [slots, setSlots] = useState<(number | null)[]>([]), [told, setTold] = useState<Told | null>(null), [err, setErr] = useState(""), [busy, setBusy] = useState(false);
  useEffect(() => {
    if (!open) return;
    const color = (i: number) => bodies.flatMap((b) => b.parts.map((p, k) => [p, b.colors[k]] as const)).find(([p]) => Math.min(bed.extras.tools[p] ?? 0, bed.extras.more.length) === i)?.[1];
    // Only the ones in use take a slot of their own.
    const got = slotsFor(status, used.map((i) => ({ kind: materials.find((m) => m.name === names[i])?.kind ?? names[i], color: color(i) })));
    setSlots(names.map((_, i) => (used.includes(i) ? got[used.indexOf(i)] : null)));
    setErr("");
  }, [open]); // eslint-disable-line
  const loaded = JSON.stringify([status?.online, status?.state, status?.ams, status?.spool, status?.nozzle_size]);
  useEffect(() => {
    if (!open || !slots.length) return;
    let off = false;
    setTold(null);
    call<Told>("print_summary", { ...bed.ask, slots }).then((t) => { if (!off) { setTold(t); setErr(""); } }, (e) => { if (!off) setErr(e.message); });
    return () => { off = true; };
  }, [open, slots, loaded, JSON.stringify(bed.ask)]); // eslint-disable-line
  const go = async () => {
    setBusy(true);
    try { await call("printer_send", { ...bed.ask, slots, start: true, name: "tessel", confirm: told!.key }); close(); } catch (e) { setErr((e as Error).message); } finally { setBusy(false); }
  };
  return (
    <Dialog open={open} onOpenChange={(o) => { if (!o) close(); }} size="sm" initialFocus={safe} title="Start this print?" description={`This is what ${printer} will do.`}
      footer={<><Button ref={safe} variant="secondary" onClick={close}>Cancel</Button><Button loading={busy} disabled={!told || told.stop.length > 0 || !!err} onClick={() => void go()}>Start printing</Button></>}>
      <div className="form start-form">
        {!!status?.ams.length && used.map((i) => (
          <Select key={i} label={used.length > 1 ? `Filament ${i + 1}, ${names[i]}` : "Filament"} value={slots[i] === null || slots[i] === undefined ? "none" : String(slots[i])} onChange={(v) => setSlots(slots.map((s, k) => (k === i ? (v === "none" ? null : +v) : s)))}
            options={[...status.ams.map((t) => ({ value: String(t.slot), label: `Slot ${t.slot + 1}, ${t.material || "empty"}`, disabled: !t.material, icon: <i className="swatch" style={{ background: t.color || "transparent" }} /> })), { value: "none", label: `Spool holder${status.spool ? `, ${status.spool}` : ""}` }]} />
        ))}
        {told ? <>
          <ul className="will">{told.lines.map((l) => <li key={l}>{l}</li>)}</ul>
          {told.stop.map((l) => <p key={l} className="note bad" role="alert">{l}</p>)}
          {told.warn.map((l) => <p key={l} className="note warned">{l}</p>)}
        </> : !err && <p className="note" role="status">Checking with the printer…</p>}
        {err && <p className="note bad" role="alert">{err}</p>}
      </div>
    </Dialog>
  );
}

// ---- Tuning prints ----

const TUNES: { value: TuneId; label: string }[] = [{ value: "heat", label: "Heat" }, { value: "flow", label: "Flow" }, { value: "fit", label: "Fit" }];
type Test = { how: string; picks: { label: string; value: number }[]; samples: number };

/** A small print made from the model that finds one number, and where that number goes. */
export function Tuning({ bed, prefs, setPrefs, machine, lists, setLists, poll, done, say, onSlice, onStop, onGcode, onSave, onAsk }: {
  bed: Bed; prefs: Prefs; setPrefs: (p: Partial<Prefs>) => void; machine: Machine; lists: Lists; setLists: (l: Lists) => void; poll: Poll | null; done: boolean; say: Say;
  onSlice: () => void; onStop: () => void; onGcode: () => void; onSave: (whom: "bambu" | "prusa") => void; onAsk: (t: string) => void;
}) {
  const kind = bed.tune!, [test, setTest] = useState<Test | null>(null), [err, setErr] = useState("");
  const [gap, setGap] = useState<string | null>(null);
  useEffect(() => {
    let off = false;
    setTest(null);
    setErr("");
    setGap(null);
    call<Test>("print_tune", bed.job).then((t) => { if (!off) setTest(t); }, (e) => { if (!off) setErr(e.message); });
    return () => { off = true; };
  }, [kind, prefs.machine, prefs.material, bed.chosen]); // eslint-disable-line
  const pick = async (v: number, label: string) => {
    try {
      if (kind === "flow") { setPrefs({ slice: { ...prefs.slice, flow: v } }); say(`Prints with ${label} plastic from now on`); }
      else if (kind === "heat") {
        const m = lists.materials.find((x) => x.name === prefs.material), was = m?.own ? prefs.material : null;
        const value = { ...(await call<OwnMaterial>("print_profile", { what: "filament", name: prefs.material })), nozzle: v };
        if (!was) value.name = freeName(prefs.material, lists.materials.map((x) => x.name));
        setLists(await call<Lists>("print_keep", { what: "filament", value, was }));
        setPrefs({ material: value.name });
        say(`${value.name} prints at ${label} from now on`);
      } else setGap(label);
    } catch (e) { say((e as Error).message, true); }
  };
  const sum = poll?.slice.summary, ready = done && !bed.stale && sum;
  return (
    <>
      <div className="panel-body">
        <button className="link quiet back-link" onClick={() => bed.setTune(null)}><i>{BACK}</i>Back to your print</button>
        <Head title="Tuning print" about="A small print with your model's shape that finds the best number for this printer and filament." />
        <SegmentedControl aria-label="What to tune" fullWidth options={TUNES} value={kind} onChange={(v) => bed.setTune(v)} />
        {err ? <p className="note bad" role="alert">{err}</p> : !test ? <p className="note" role="status">Making it from your model…</p> : <>
          <p className="note">{test.how}</p>
          <div className="best">
            <h4>Which one came out best?</h4>
            <div>{test.picks.map((x) => <button key={x.label} onClick={() => void pick(x.value, x.label)}>{x.label}</button>)}</div>
            <p className="note small">{kind === "heat" ? "Kept in a filament of your own." : kind === "flow" ? `Now at ${Math.round(prefs.slice.flow * 100)}%. Kept with your settings.` : "The gap your printer needs between parts that slide together."}</p>
            {gap && <p className="note" role="status">Leave {gap} on every side between parts that slide together. <button className="link" onClick={() => onAsk(`On my printer, parts that slide together need a gap of ${gap} on every side. Change the parts of this model that fit into each other to leave that gap.`)}>Ask the agent to do that</button></p>}
          </div>
        </>}
      </div>
      <footer className="next">
        <p role="status">{poll?.slice.running ? "Working out the layers." : ready ? `About ${Math.max(1, Math.round(sum.minutes))} min and ${sum.grams.toFixed(1)} g.` : "Slice it, print it, then pick the best one above."}</p>
        <div>
          {poll?.slice.running ? <><Button size="lg" loading>Slicing</Button><Button size="lg" variant="secondary" onClick={onStop}>Stop</Button></>
            : !ready ? <Button size="lg" disabled={!test} onClick={onSlice}>Slice the test</Button>
            : machine.bambu ? <Button size="lg" onClick={() => onSave("bambu")}>Save for Bambu Studio</Button>
            : <Button size="lg" onClick={onGcode}>Save G-code</Button>}
        </div>
      </footer>
    </>
  );
}
const Head = ({ title, about }: { title: string; about: string }) => <div className="tune-head"><h3>{title}</h3><p className="note">{about}</p></div>;
const BACK = <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true"><path d="m14 6-6 6 6 6" /></svg>;
