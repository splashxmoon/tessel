import { useEffect, useRef, useState } from "react";
import { Button } from "@/components/ui/button";
import { Dialog } from "@/components/ui/dialog";
import { Select } from "@/components/ui/select";
import { call } from "@/lib/api";
import { type Cad, script, size, told, UNITS } from "@/lib/cad";
import { Icons } from "./icons";
import "../import.css";

/** A file to open: from the disk, or dropped on the window. `into` when it was asked for as an addition. */
export type Job = { path?: string; file?: File; into?: boolean };
const SHOWN = 200;
const count = (n: number, one: string, many = `${one}s`) => `${n} ${n === 1 ? one : many}`;
const sent = (f: File) => new Promise<string>((ok, no) => { const r = new FileReader(); r.onload = () => { const s = r.result as string; ok(s.slice(s.indexOf(",") + 1)); }; r.onerror = () => no(new Error("That file could not be read.")); r.readAsDataURL(f); });

/** Reads a STEP, STL or 3MF file, asks what the file leaves open, and hands over the script that brings it in. */
export function Import({ job, model, onClose, onNew, onAdd }: { job: Job | null; /** Whether there is a model to add to. */ model: boolean; onClose: () => void; onNew: (src: string, name: string, path?: string) => void; onAdd: (src: string, name: string) => Promise<void> }) {
  const [cad, setCad] = useState<Cad | null>(null), [error, setError] = useState<string | null>(null), [far, setFar] = useState(0);
  const [unit, setUnit] = useState("1"), [busy, setBusy] = useState(false), turn = useRef(0);
  const file = job?.path?.split("/").pop() ?? job?.file?.name ?? "", name = file.replace(/\.\w+$/, "");
  useEffect(() => {
    if (!job) return;
    const me = ++turn.current, mine = () => me === turn.current;
    setCad(null); setError(null); setFar(0); setUnit("1"); setBusy(false);
    const t = setInterval(() => void call<number>("import_progress").then((p) => mine() && setFar(p), () => {}), 200);
    void (async () => {
      try {
        const data = job.file && (await sent(job.file));
        if (!mine()) return;
        const c = await call<Cad>("import_open", job.file ? { name: file, data } : { path: job.path });
        if (mine()) setCad(c);
      } catch (e) { if (mine()) setError((e as Error).message); } finally { clearInterval(t); }
    })();
    return () => { clearInterval(t); if (mine()) turn.current++; };
  }, [job]); // eslint-disable-line
  const close = () => { turn.current++; void call("import_stop").catch(() => {}); onClose(); };
  const take = async (add: boolean) => {
    setBusy(true);
    try {
      const src = script(cad!, await call<string>("import_keep"), cad!.stated ? 1 : +unit);
      if (add) await onAdd(src, name); else onNew(src, name, job?.path);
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
    <Dialog open={!!job} onOpenChange={(o) => !o && !busy && close()} size="md" title={error ? `${file} did not open` : cad ? file : `Opening ${file}`}
      description={cad && !error ? `${cad.format}, ${count(cad.parts.length, "part")}, ${told(size(cad.parts, k))} in all` : undefined}
      footer={error || (cad && !good.length) ? <Button onClick={close}>Close</Button> : <><Button variant="ghost" disabled={busy} onClick={close}>Cancel</Button>{cad && (model ? (job?.into ? [fresh, add] : [add, fresh]) : fresh)}</>}>
      {error ? <p className="cad-say" role="alert">{error.replace(/([^.])$/, "$1.")}</p> : !cad ? (
        <div className="cad-wait" role="status">
          <div className="bar" role="progressbar" aria-label="Reading the file" aria-valuemin={0} aria-valuemax={100} aria-valuenow={pct}><i style={{ width: `${pct}%` }} /></div>
          <p>Reading the file. A large STEP file can take a few minutes.</p>
        </div>
      ) : (
        <div className="cad">
          {!cad.stated && <Select label="Which unit was it drawn in?" hint={`The file does not say. This makes it ${told(size(cad.parts, k))}.`} value={unit} onChange={(v) => v && setUnit(v)} options={UNITS.map(([value, label]) => ({ value, label }))} />}
          {torn.length > 0 && (
            <div className="cad-torn" role="alert">
              <i>{Icons.warn}</i>
              <div>
                <strong>{!good.length ? "This file has no closed solid" : `${count(torn.length, "part")} will be left out`}</strong>
                <p>{good.length && torn.length > 1 ? "They have" : "It has"} gaps or damage in the surface, so there is no inside to model with or print. Tessel did not change anything. Repair it in the program it came from, then open it again.</p>
                <ul>{torn.slice(0, 20).map((p, i) => <li key={i}><b>{p.name}</b>: {p.faults.join(", ")}</li>)}{torn.length > 20 && <li>and {torn.length - 20} more</li>}</ul>
              </div>
            </div>
          )}
          {good.length > 0 && <ul className="cad-parts" aria-label="Parts">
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
