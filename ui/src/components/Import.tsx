import { useEffect, useRef, useState } from "react";
import { Button } from "@/components/ui/button";
import { Dialog } from "@/components/ui/dialog";
import { NumberInput } from "@/components/ui/number-input";
import { Select } from "@/components/ui/select";
import { call } from "@/lib/api";
import { type Cad, fileName, flat, script, size, told, UNITS } from "@/lib/cad";
import { feed, forget, nextFeed } from "@/lib/feed";
import { Icons } from "./icons";
import "../import.css";
import "../work.css";

/** A file to open: from the disk, or dropped on the window. `into` when it was asked for as an addition. */
export type Job = { path?: string; file?: File; into?: boolean };
const SHOWN = 200;
const count = (n: number, one: string, many = `${one}s`) => `${n} ${n === 1 ? one : many}`;
/** What was done to a part to close it, or why it could not be. */
type Mended = { part: string; did?: string[]; error?: string };

/** Reads a file of another program, asks what the file leaves open, and hands over the script that brings it in. */
export function Import({ job, more, unit: shown, model, onClose, onNew, onAdd }: { job: Job | null; /** How many files wait after this one. */ more: number; unit: "mm" | "in"; /** Whether there is a model to add to. */ model: boolean; onClose: () => void; onNew: (src: string, name: string, path?: string) => Promise<void>; onAdd: (src: string, name: string) => Promise<void> }) {
  const [cad, setCad] = useState<Cad | null>(null), [error, setError] = useState<string | null>(null), [far, setFar] = useState(0);
  const [unit, setUnit] = useState("1"), [busy, setBusy] = useState(false), turn = useRef(0);
  const [stage, setStage] = useState<"in" | "read" | "mend">("read"), [mended, setMended] = useState<Mended[] | null>(null), [why, setWhy] = useState<string | null>(null);
  /** For a flat picture, in millimetres. */
  const [width, setWidth] = useState(50), [thick, setThick] = useState(2), one = shown === "in" ? 25.4 : 1;
  const file = (job?.path && fileName(job.path)) || job?.file?.name || "", name = file.replace(/\.\w+$/, "");
  useEffect(() => {
    if (!job) return;
    const me = ++turn.current, mine = () => me === turn.current;
    setCad(null); setError(null); setFar(0); setUnit("1"); setBusy(false); setMended(null); setWhy(null); setWidth(50); setThick(2); setStage(job.file ? "in" : "read");
    let reading = !job.file;
    const t = setInterval(() => { if (reading) void call<number>("import_progress").then((p) => mine() && reading && setFar(p), () => {}); }, 200);
    void (async () => {
      const id = job.file ? nextFeed() : 0;
      try {
        const path = job.file ? await feed(job.file, id, { far: (p) => mine() && setFar(p), stopped: () => !mine() }) : job.path;
        if (!mine()) return;
        reading = true; setStage("read"); setFar(0);
        const c = await call<Cad>("import_open", { path });
        if (mine()) setCad(c);
      } catch (e) { if (mine()) setError((e as Error).message); } finally { clearInterval(t); if (id) forget(id); }
    })();
    return () => { clearInterval(t); if (mine()) turn.current++; };
  }, [job]); // eslint-disable-line
  /** Closes what is torn. The file itself is never touched: what comes out is kept as a new one. */
  const mend = async () => {
    const me = turn.current, mine = () => me === turn.current;
    setStage("mend"); setFar(0); setWhy(null);
    const old = cad, t = setInterval(() => void call<number>("import_progress").then((p) => mine() && setFar(p), () => {}), 200);
    setCad(null);
    try {
      const c = await call<Cad & { mended: Mended[] }>("import_mend");
      if (mine()) { setCad({ ...c, stated: old!.stated, notes: [] }); setMended(c.mended); }
    } catch (e) { if (mine()) { setCad(old); setWhy((e as Error).message); } } finally { clearInterval(t); }
  };
  const close = () => { turn.current++; void call("import_stop").catch(() => {}); onClose(); };
  const picture = cad?.format === "SVG";
  const take = async (add: boolean) => {
    setBusy(true);
    try {
      const kept = await call<string>("import_keep"), src = picture ? flat(cad!, kept, cad!.stated ? null : width, thick) : script(cad!, kept, cad!.stated ? 1 : +unit);
      if (add) await onAdd(src, name); else await onNew(src, name, job?.path);
      onClose();
    } catch (e) { setError((e as Error).message); setBusy(false); }
  };

  const k = cad?.stated ? 1 : +unit, good = cad?.parts.filter((p) => p.usable) ?? [], torn = cad?.parts.filter((p) => !p.usable) ?? [];
  // Said above in other words, or by the question about the unit.
  const notes = cad?.notes.filter((n) => !/is not a closed solid/.test(n) && (cad.stated || !/read as millimetres/.test(n))) ?? [];
  // Which group a part is in says nothing when there is only one.
  const grouped = new Set(cad?.parts.map((p) => p.within.join("/"))).size > 1;
  const pct = Math.round(far * 100), add = <Button key="add" variant={job?.into ? "primary" : "secondary"} disabled={busy} onClick={() => void take(true)}>Add to this model</Button>;
  const fresh = <Button key="new" variant={job?.into ? "secondary" : "primary"} disabled={busy} onClick={() => void take(false)}>Open as a new model</Button>;
  return (
    <Dialog open={!!job} onOpenChange={(o) => !o && !busy && close()} size="md" title={error ? `${file} did not open` : cad ? file : `${stage === "mend" ? "Repairing" : "Opening"} ${file}`}
      description={cad && !error ? `${picture ? `SVG picture${cad.stated ? `, ${told(size(cad.parts, 1)).replace(/ × [^×]+ mm$/, " mm")}` : ""}` : `${cad.format}, ${count(cad.parts.length, "part")}, ${told(size(cad.parts, k))} in all`}${more ? `. ${count(more, "file")} after this one` : ""}` : undefined}
      footer={error || (cad && !good.length) ? <Button onClick={close}>{more ? "Next file" : "Close"}</Button> : <><Button variant="ghost" disabled={busy} onClick={close}>{!cad ? "Stop" : more ? "Skip" : "Cancel"}</Button>{cad && (model ? (job?.into ? [fresh, add] : [add, fresh]) : fresh)}</>}>
      {error ? <p className="cad-say" role="alert">{error.charAt(0).toUpperCase() + error.slice(1).replace(/([^.])$/, "$1.")}</p> : !cad ? (
        <div className="cad-wait" role="status">
          <div className="bar" role="progressbar" aria-label="Reading the file" aria-valuemin={0} aria-valuemax={100} aria-valuenow={pct}><i style={{ width: `${pct}%` }} /></div>
          <p>{stage === "in" ? "Taking in the file." : stage === "mend" ? "Closing gaps and turning faces the right way round." : "Reading the file. A large STEP file can take a few minutes."}</p>
        </div>
      ) : (
        <div className="cad">
          {picture && <div className="cad-flat">
            {!cad.stated && <NumberInput label="Width" unit={shown} min={0.01} step={shown === "in" ? 0.1 : 1} value={+(width / one).toFixed(3)} onValueChange={(v) => v && setWidth(v * one)} hint="The file does not say how large it is" />}
            <NumberInput label="Thickness" unit={shown} min={0.001} step={shown === "in" ? 0.05 : 0.5} value={+(thick / one).toFixed(3)} onValueChange={(v) => v && setThick(v * one)} />
          </div>}
          {!cad.stated && !picture && <Select label="Which unit was it drawn in?" hint={`The file does not say. This makes it ${told(size(cad.parts, k))}.`} value={unit} onChange={(v) => v && setUnit(v)} options={UNITS.map(([value, label]) => ({ value, label }))} />}
          {mended && mended.some((m) => m.did?.length) && (
            <div className="cad-mended" role="status">
              <strong>Repaired. Check that it still looks right.</strong>
              <ul>{mended.filter((m) => m.did?.length).slice(0, 20).map((m, i) => <li key={i}><b>{m.part}</b>: {m.did!.join(", ")}</li>)}</ul>
            </div>
          )}
          {torn.length > 0 && (
            <div className="cad-torn" role="alert">
              <i>{Icons.warn}</i>
              <div>
                <strong>{!good.length ? "This file has no closed solid" : `${count(torn.length, "part")} will be left out`}</strong>
                <p>{good.length && torn.length > 1 ? "They have" : "It has"} gaps or damage in the surface, so there is no inside to model with or print. {mended ? "Repair it in the program it came from." : "Tessel can try to repair it. Your file stays as it is."}</p>
                {why && <p>{why}</p>}
                <ul>{torn.slice(0, 20).map((p, i) => <li key={i}><b>{p.name}</b>: {p.faults.join(", ")}</li>)}{torn.length > 20 && <li>and {torn.length - 20} more</li>}</ul>
                {!mended && <Button size="sm" variant="secondary" disabled={busy} onClick={() => void mend()}>Repair</Button>}
              </div>
            </div>
          )}
          {good.length > 0 && !picture && <ul className="cad-parts" aria-label="Parts">
            {good.slice(0, SHOWN).map((p, i) => (
              <li key={i}><i style={{ background: p.color ? `rgb(${p.color.join(" ")})` : undefined }} /><span><b>{p.name}</b>{grouped && p.within.length > 0 && <small>in {p.within.join(", ")}</small>}</span><small>{told(size([p], k))}</small></li>
            ))}
            {good.length > SHOWN && <li><small>and {good.length - SHOWN} more</small></li>}
          </ul>}
          {notes.length > 0 && <ul className="cad-notes">{notes.slice(0, 12).map((n, i) => <li key={i}>{n}</li>)}{notes.length > 12 && <li>and {notes.length - 12} more notes</li>}</ul>}
        </div>
      )}
    </Dialog>
  );
}
