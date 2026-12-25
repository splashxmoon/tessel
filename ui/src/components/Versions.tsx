import { useEffect, useRef, useState } from "react";
import { Button } from "@/components/ui/button";
import { Dialog } from "@/components/ui/dialog";
import { DropdownMenu } from "@/components/ui/dropdown-menu";
import { IconButton } from "@/components/ui/icon-button";
import { Select } from "@/components/ui/select";
import { Spinner } from "@/components/ui/spinner";
import { TextArea } from "@/components/ui/text-area";
import { TextField } from "@/components/ui/text-field";
import { bin, bytes, call } from "@/lib/api";
import type { Work } from "@/lib/useWork";
import { called, type Compared, find, lines, rows, type Version, volume, when, words } from "@/lib/versions";
import { Icons } from "./icons";
import "../work.css";

type Unit = "mm" | "in";
/** Less than this in mm³ is rounding, not a change. */
const few = (v: number) => v < 1e-3;

/** A picture out of the core, fetched once it is in sight. */
function Picture({ name, alt = "" }: { name: string; alt?: string }) {
  const [url, setUrl] = useState<string | null>(null), box = useRef<HTMLElement>(null);
  useEffect(() => {
    let made = "", off = false;
    const load = () => void bin(name).then((b) => { if (!off) setUrl((made = URL.createObjectURL(new Blob([b])))); }, () => {});
    const eye = new IntersectionObserver((l) => { if (l.some((e) => e.isIntersecting)) { eye.disconnect(); load(); } }, { rootMargin: "200px" });
    if (box.current) eye.observe(box.current);
    return () => { off = true; eye.disconnect(); if (made) URL.revokeObjectURL(made); };
  }, [name]);
  return <i ref={box}>{url && <img src={url} alt={alt} />}</i>;
}

/** Every version of the model, the newest first. */
export function Versions({ work, locked, onGo, say }: { work: Work; locked: boolean; onGo: (id: string) => void; say: (t: string, bad?: boolean) => void }) {
  const [edit, setEdit] = useState<{ id: string; name: string; note: string } | null>(null);
  const [only, setOnly] = useState(false);
  const { tree } = work, all = rows(tree), named = all.filter((v) => v.name || v.note), list = only && named.length ? named : all;
  const keep = async () => { const e = edit!; try { await work.rename(e.id, e.name, e.note); setEdit(null); } catch (x) { say((x as Error).message, true); } };
  if (!all.length) return <p className="note">Every change you make is kept here as a version. There is none yet.</p>;
  return <>
    <p className="note">Every change is kept here, also after you close Tessel. Click one to go back to it. A change made from there starts a branch, and the rest stays.</p>
    <div className="versions-head">
      <Button size="sm" variant="secondary" disabled={!tree.at} onClick={() => { const v = find(tree, tree.at)!; setEdit({ id: v.id, name: v.name, note: v.note }); }}>Name this version</Button>
      {named.length > 0 && <button className="link" aria-pressed={only} onClick={() => setOnly(!only)}>{only ? "Show all" : `Only named (${named.length})`}</button>}
    </div>
    <ol className="versions">
      {list.map((v) => (
        <li key={v.id} data-aside={!v.on || undefined}>
          <button aria-current={v.id === tree.at || undefined} disabled={locked} onClick={() => onGo(v.id)}>
            {v.picture ? <Picture name={`work:picture:${v.id}`} key={v.at} /> : <i />}
            <span><b>{called(v)}</b>{v.name && <small>{v.label}</small>}<small>{v.id === tree.at ? "Now" : when(v.at)}{!only && v.from && `, from "${called(v.from)}"`}</small>{v.note && <small className="version-note">{v.note}</small>}</span>
          </button>
          <DropdownMenu aria-label={`Version ${called(v)}`} align="end" width={230} trigger={({ toggle, triggerProps }) => <IconButton size="sm" icon={Icons.more} label={`More for ${called(v)}`} {...triggerProps} onClick={toggle} />}
            items={[
              { label: "Compare with now", icon: Icons.look, disabled: v.id === tree.at, onSelect: () => work.setAsk({ kind: "compare", a: v.id, b: tree.at }) },
              { label: v.name || v.note ? "Change name and note" : "Name and note", icon: Icons.pen, onSelect: () => setEdit({ id: v.id, name: v.name, note: v.note }) },
              { label: "Open as a new model", icon: Icons.copy, disabled: locked, onSelect: () => void work.create(`${work.name}, ${called(v)}`.slice(0, 80), v.script).catch((e) => say((e as Error).message, true)) },
              { label: "Delete", icon: Icons.trash, divider: true, disabled: v.id === tree.at, description: v.id === tree.at ? "It is the one on show" : undefined, onSelect: () => void work.lose(v.id).then(() => say("That version is gone. Those made from it stay."), (e) => say((e as Error).message, true)) },
            ]} />
        </li>
      ))}
    </ol>
    {all.length >= 280 && <p className="note small">Past 300, the oldest versions without a name make room.</p>}
    <Dialog open={!!edit} onOpenChange={(o) => !o && setEdit(null)} size="sm" title="Name and note" footer={<><Button variant="secondary" onClick={() => setEdit(null)}>Cancel</Button><Button onClick={() => void keep()}>Save</Button></>}>
      <form className="form" onSubmit={(e) => { e.preventDefault(); void keep(); }}>
        <TextField label="Name" autoFocus maxLength={120} value={edit?.name ?? ""} hint="A named version is never thinned out" onChange={(e) => setEdit((o) => o && { ...o, name: e.target.value })} />
        <TextArea label="Note" minRows={3} maxLength={4000} value={edit?.note ?? ""} placeholder="What is good about it, or what to try next" onChange={(e) => setEdit((o) => o && { ...o, note: e.target.value })} />
      </form>
    </Dialog>
  </>;
}

/** Two versions next to each other: pictures from one place, what changed in words, and the way to see it on the model. */
export function Compare({ work, unit, onShow }: { work: Work; unit: Unit; onShow: (c: Compared) => void }) {
  const ask = work.ask?.kind === "compare" ? work.ask : null, a = ask && find(work.tree, ask.a), b = ask && find(work.tree, ask.b);
  const [got, setGot] = useState<{ key: string; c?: Compared; error?: string } | null>(null), [script, setScript] = useState(false);
  const key = a && b ? `${a.id} ${a.at} ${b.id} ${b.at}` : "";
  useEffect(() => {
    if (!a || !b) return;
    let off = false;
    const one = (v: Version) => ({ script: v.script, ...(v.cut !== null && { upto: bytes(v.script.slice(0, v.cut)) }) });
    setGot(null); setScript(false);
    void call<Compared>("work_compare", { a: one(a), b: one(b) }).then((c) => { if (!off) setGot({ key, c }); }, (e) => { if (!off && (e as Error).message !== "superseded") setGot({ key, error: (e as Error).message }); });
    return () => { off = true; };
  }, [key]); // eslint-disable-line
  const list = rows(work.tree), choice = (side: "a" | "b") => (
    <Select label={side === "a" ? "Before" : "After"} value={ask?.[side] ?? ""} onChange={(id) => { if (id && ask) work.setAsk({ ...ask, [side]: id }); }}
      options={list.map((v) => ({ value: v.id, label: `${called(v)}, ${v.id === work.tree.at ? "now" : when(v.at)}` }))} />
  );
  const c = got?.key === key ? got.c : undefined, diff = script && a && b ? lines(a.script, b.script) : null;
  return (
    <Dialog open={!!ask && !!a && !!b} onOpenChange={(o) => !o && work.setAsk(null)} size="lg" title="Compare two versions"
      footer={<><Button variant="secondary" onClick={() => work.setAsk(null)}>Close</Button><Button disabled={!c?.colors} onClick={() => { onShow(c!); work.setAsk(null); }}>Show on the model</Button></>}>
      <div className="versus">
        {choice("a")}{choice("b")}
        {c ? <><Picture key={`${key}a`} name="work:before" alt="The version before" /><Picture key={`${key}b`} name="work:after" alt="The version after" /></> : <><i /><i /></>}
      </div>
      {got?.error ? <p className="cad-say" role="alert">{got.error}</p> : !c ? <p className="looking" role="status"><Spinner />Building both</p> : <>
        <ul className="versus-said">{words(c, a!.script, b!.script, unit).slice(0, 40).map((w, i) => <li key={i}>{w}</li>)}</ul>
        <p className="note">{volume(c.a.volume, unit)} before, {volume(c.b.volume, unit)} after.{c.added !== undefined && ` ${few(c.added) ? "Nothing" : volume(c.added, unit)} was added and ${few(c.removed!) ? "nothing" : volume(c.removed!, unit)} taken away.`}{c.added === undefined && " The two shapes could not be held against each other, so only the words and pictures show here."}</p>
        <button className="link" aria-expanded={script} onClick={() => setScript(!script)}>{script ? "Hide the script" : "What changed in the script"}</button>
        {diff && <pre className="versus-lines">{diff.out.length + diff.put.length === 0 ? "Nothing but spaces" : [...diff.out.slice(0, 200).map((l, i) => <del key={`o${i}`}>{l}</del>), ...diff.put.slice(0, 200).map((l, i) => <ins key={`p${i}`}>{l}</ins>)]}</pre>}
        {script && !diff && <p className="note">The scripts are too different to set side by side.</p>}
      </>}
    </Dialog>
  );
}

/** What the colours mean while the difference is on the model. */
export function CompareKey({ c, unit, onClose }: { c: Compared; unit: Unit; onClose: () => void }) {
  return (
    <div className="float versus-key" role="status">
      <span data-c="both">In both</span>{few(c.added ?? 0) ? null : <span data-c="new">Added, {volume(c.added!, unit)}</span>}{few(c.removed ?? 0) ? null : <span data-c="gone">Taken away, {volume(c.removed!, unit)}</span>}
      <Button size="sm" variant="secondary" onClick={onClose}>Done</Button>
    </div>
  );
}
