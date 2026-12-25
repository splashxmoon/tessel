import { useEffect, useMemo, useState } from "react";
import { Button } from "@/components/ui/button";
import { IconButton } from "@/components/ui/icon-button";
import { NumberInput } from "@/components/ui/number-input";
import { Select } from "@/components/ui/select";
import { Switch } from "@/components/ui/switch";
import { TextField } from "@/components/ui/text-field";
import { call } from "@/lib/api";
import { brief, copyName, spread, type Card, type Figure, type Found, type Key, type Library, type Pick } from "@/lib/materials";
import { figure } from "@/lib/sim";
import "../results.css";
import { Icons } from "./icons";
import { Notice } from "./SimParts";

type Props = {
  /** The chosen part to put it on, or the only one; null for none. */
  part: string | null; busy: boolean;
  onUse: (material: string) => void; onClose: () => void;
  /** One of their own was changed, so the model has to be built again. */
  onChanged: () => void;
};
const text = (e: unknown) => (e instanceof Error ? e.message : String(e)), up = (s: string) => s[0].toUpperCase() + s.slice(1);
const EXAMPLES = ["light, holds 80 C, printable", "strong metal, cheap", "conducts heat"];

/** Every material the tests know, how sure each figure is, and choosing one by what it must do. */
export function MaterialsPanel({ part, busy, onUse, onClose, onChanged }: Props) {
  const [lib, setLib] = useState<Library | null>(null), [words, setWords] = useState(""), [found, setFound] = useState<Found | null>(null), [error, setError] = useState<string | null>(null);
  const [open, setOpen] = useState<string | null>(null), [edit, setEdit] = useState<{ card: Card; was: string } | null>(null), [gone, setGone] = useState<Card | null>(null);
  const load = () => call<Library>("materials_list").then(setLib, (e) => setError(text(e)));
  useEffect(() => { void load(); }, []);
  useEffect(() => {
    if (!words.trim()) return setFound(null);
    let off = false;
    const t = setTimeout(() => void call<Found>("materials_find", { words }).then((f) => { if (!off) setFound(f); }, (e) => { if (!off) setError(text(e)); }), 150);
    return () => { off = true; clearTimeout(t); };
  }, [words, lib]);
  const card = lib?.materials.find((c) => c.name === open) ?? null, by = useMemo(() => new Map(lib?.materials.map((c) => [c.name, c])), [lib]);
  // A name typed as it is finds it too, whatever else the words may mean.
  const named = words.trim() ? lib?.materials.filter((c) => c.name.toLowerCase().includes(words.trim().toLowerCase())) ?? [] : [];
  const save = async (c: Card, was: string) => {
    setError(null);
    try { const kept = await call<Card>("materials_save", { material: c, was }); await load(); setEdit(null); setGone(null); setOpen(kept.name); onChanged(); } catch (e) { setError(text(e)); }
  };
  const drop = async (c: Card) => { setError(null); try { await call("materials_delete", { name: c.name }); await load(); setOpen(null); setGone(c); onChanged(); } catch (e) { setError(text(e)); } };
  const copy = (c: Card) => { setError(null); setEdit({ was: "", card: { ...c, name: copyName(c.name, lib!.materials.map((m) => m.name)), own: true, base: c.name } }); };
  const blank = () => { setError(null); setEdit({ was: "", card: { name: copyName("material", lib!.materials.map((m) => m.name)), kind: "plastic", made: "", printable: false, own: true, base: "", note: "", unfit: null, hot_c: null, figures: {} } }); };
  const row = (c: Card, why: string) => <li key={c.name}><button onClick={() => { setError(null); setOpen(c.name); }}><b>{c.name}</b><small>{why}</small></button></li>;
  const list = (l: Pick[]) => l.flatMap((p) => { const c = by.get(p.name); return c ? [row(c, p.why.join(", ") || brief(c))] : []; });
  const at = edit ? (edit.was ? `Change ${edit.was}` : edit.card.base ? `Copy of ${edit.card.base}` : "Your own material") : card?.name ?? "Materials";
  return (
    <section className="panel side aside" aria-label="Materials">
      <header className="panel-head" data-tauri-drag-region="deep">
        {(edit || card) && <IconButton icon={<span className="turn-left">{Icons.down}</span>} label="Back to the list" size="sm" onClick={() => { setError(null); if (edit) setEdit(null); else setOpen(null); }} />}
        <h2 style={{ flex: 1 }}>{at}</h2><IconButton icon={Icons.close} label="Close the materials" size="sm" onClick={onClose} />
      </header>
      {edit ? <Edit key={edit.was || edit.card.name} start={edit.card} lib={lib!} error={error} onSave={(c) => void save(c, edit.was)} onCancel={() => { setError(null); setEdit(null); }} /> : <>
        <div className="panel-body" key={open ?? ""}>
          {gone && !card && <p className="note" role="status">{gone.name} is gone. <button className="link" onClick={() => void save(gone, "")}>Bring it back</button></p>}
          {card ? <Sheet c={card} keys={lib!.keys} /> : <>
            <TextField aria-label="What it must do, or a name" placeholder="What must it do?" clearable value={words} prefix={Icons.search} onChange={(e) => setWords(e.target.value)} />
            {!words.trim() && <div className="chips">{EXAMPLES.map((e) => <button key={e} onClick={() => setWords(e)}>{e}</button>)}</div>}
            {found && words.trim() ? <>
              {named.length > 0 && <ul className="stuffs" aria-label="By name">{named.map((c) => row(c, brief(c)))}</ul>}
              {found.taken.length > 0 && <p className="note small" role="status">Looked for: {found.taken.join(", ")}.</p>}
              {found.lost.length > 0 && !named.length && <p className="note small">No figure for "{found.lost.join('", "')}", so it was left out.</p>}
              {found.taken.length > 0 && (found.fits.length ? <ul className="stuffs" aria-label="These fit">{list(found.fits)}</ul> : <p className="note">Nothing in the library does all of that. Ask for a little less.</p>)}
              {found.unsure.length > 0 && <details><summary className="note small">{found.unsure.length} may fit, but a figure is missing</summary><ul className="stuffs">{list(found.unsure)}</ul></details>}
            </> : lib && lib.kinds.concat("").map((k) => {
              const l = k ? lib.materials.filter((c) => !c.own && c.kind === k) : lib.materials.filter((c) => c.own);
              return l.length ? <div key={k || "own"} style={{ order: k ? 1 : 0 }}><h3 className="field-name">{k ? up(k) : "Your own"}</h3><ul className="stuffs">{l.map((c) => row(c, brief(c)))}</ul></div> : null;
            })}
          </>}
        </div>
        <footer className="panel-foot">
          {error && <Notice level="bad">{error}</Notice>}
          {card ? <>
            {part ? <Button disabled={busy} onClick={() => onUse(card.name)}>Make {part} from this</Button> : <p className="note small">Choose a part in Design to make it of this.</p>}
            <div className="two"><Button size="sm" variant="secondary" icon={Icons.copy} onClick={() => copy(card)}>Copy and change</Button>
              {card.own && <><Button size="sm" variant="secondary" icon={Icons.pen} onClick={() => { setError(null); setEdit({ card, was: card.name }); }}>Change</Button><Button size="sm" variant="ghost" icon={Icons.trash} onClick={() => void drop(card)}>Delete</Button></>}</div>
          </> : <Button variant="secondary" icon={Icons.plus} disabled={!lib} onClick={blank}>Add your own</Button>}
        </footer>
      </>}
    </section>
  );
}

function Sheet({ c, keys }: { c: Card; keys: Key[] }) {
  return <>
    <p className="note">{up(c.kind)}{c.made && `, ${c.made}`}{c.printable && ", comes as filament"}{c.own && c.base && `. Copied from ${c.base}`}.</p>
    {c.note && <p className="note">{c.note}</p>}
    {c.unfit && <Notice level="warn">The strength tests cannot take it: {c.unfit}</Notice>}
    <ul className="stuff-figures">{keys.filter((k) => c.figures[k.key] || !["across", "fatigue_cycles"].includes(k.key)).map((k) => {
      const f = c.figures[k.key];
      return <li key={k.key}><span>{k.label}</span><b>{f ? `${figure(f.value)}${k.unit && ` ${k.unit}`}` : "Not known"}</b>{f && <small>{up(spread(f))}. {f.source}</small>}</li>;
    })}</ul>
    <p className="note small">Typical figures at room temperature. The tests use the figure, not its spread.</p>
  </>;
}

function Edit({ start, lib, error, onSave, onCancel }: { start: Card; lib: Library; error: string | null; onSave: (c: Card) => void; onCancel: () => void }) {
  const [c, setC] = useState(start), lack = !c.name.trim() ? "Give it a name." : lib.keys.filter((k) => k.needed && !c.figures[k.key]).map((k) => k.label.toLowerCase());
  const why = typeof lack === "string" ? lack : lack.length ? `Still needed: ${lack.join(", ")}.` : null;
  const put = (key: string, v: Partial<Figure>) => setC((o) => {
    const figures = { ...o.figures }, f: Figure = { ...(figures[key] ?? { value: NaN, low: null, high: null, source: "" }), ...v };
    if (Number.isNaN(f.value) || v.value === null) delete figures[key]; else figures[key] = f;
    // A new number is not what the old source says.
    if ("value" in v && figures[key] && start.figures[key]?.source === figures[key].source && start.figures[key].value !== v.value) figures[key] = { ...figures[key], source: "", low: null, high: null };
    return { ...o, figures };
  });
  return <>
    <div className="panel-body"><form id="stuff" className="stuff-edit form" onSubmit={(e) => { e.preventDefault(); if (!why) onSave(c); }}>
      <TextField label="Name" autoFocus value={c.name} maxLength={60} onFocus={(e) => e.target.select()} onChange={(e) => setC({ ...c, name: e.target.value })} />
      <Select label="Kind" value={c.kind} onChange={(kind) => setC({ ...c, kind })} options={lib.kinds.map((k) => ({ value: k, label: up(k) }))} />
      <Switch size="sm" placement="end" label="Comes as filament" checked={c.printable} onChange={(e) => setC({ ...c, printable: e.target.checked })} />
      <TextField label="Note" optional value={c.note} onChange={(e) => setC({ ...c, note: e.target.value })} />
      <div>{lib.keys.map((k) => {
        const f = c.figures[k.key], num = (v: number | null | undefined, what: string, set: (n: number | null) => void, off = false) => <NumberInput aria-label={`${k.label}, ${what}`} label={what} size="sm" disabled={off} value={v ?? null} min={k.min} max={k.max} step={0.0001} largeStep={1} formatOptions={{ maximumFractionDigits: 4 }} onValueChange={set} />;
        return <fieldset key={k.key}><legend>{k.label}{k.unit && `, ${k.unit}`}{!k.needed && " (optional)"}</legend>
          {num(f?.value, "Typical", (n) => put(k.key, { value: n as number }))}{num(f?.low, "Lowest", (low) => put(k.key, { low }), !f)}{num(f?.high, "Highest", (high) => put(k.key, { high }), !f)}
          <TextField aria-label={`Where ${k.label.toLowerCase()} is from`} size="sm" disabled={!f} placeholder="Where it is from, such as a data sheet" value={f?.source ?? ""} onChange={(e) => put(k.key, { source: e.target.value })} />
        </fieldset>;
      })}</div>
    </form></div>
    <footer className="panel-foot">
      {error && <Notice level="bad">{error}</Notice>}{why && <p className="note small">{why}</p>}
      <div className="two"><Button type="submit" form="stuff" disabled={!!why}>Save</Button><Button variant="secondary" onClick={onCancel}>Cancel</Button></div>
    </footer>
  </>;
}
