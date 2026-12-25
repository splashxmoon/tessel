import { useEffect, useRef, useState } from "react";
import { Button } from "@/components/ui/button";
import { IconButton } from "@/components/ui/icon-button";
import { NumberInput } from "@/components/ui/number-input";
import { Select } from "@/components/ui/select";
import { Spinner } from "@/components/ui/spinner";
import { call, keep, recall } from "@/lib/api";
import { asked, back, empty, given, line, say, shown, value, type Answer, type Field, type Filled, type Sum, type Value, type Values } from "@/lib/calc";
import type { Library } from "@/lib/materials";
import "../results.css";
import { Icons } from "./icons";
import { Section } from "./Section";
import { Notice } from "./SimParts";

type Props = {
  /** Goes up when the model changes. */
  rev: number; model: boolean;
  /** The chosen part, or -1; its name for the button. */
  part: number; name: string | null;
  material: string; inches: boolean;
  onClose: () => void; onCopy: (text: string, what: string) => void;
};
const text = (e: unknown) => (e instanceof Error ? e.message : String(e));

/** A quick sum beside the model, filled in from it as far as it can tell. */
export function CalcPanel({ rev, model, part, name, material, inches, onClose, onCopy }: Props) {
  const [sums, setSums] = useState<Sum[] | null>(null), [stuffs, setStuffs] = useState<string[]>([]);
  const [id, setId] = useState(() => recall("calc", "beam")), [all, setAll] = useState<Record<string, Values>>({});
  const [read, setRead] = useState<Filled | null>(null), [answer, setAnswer] = useState<Answer | null>(null), [error, setError] = useState<string | null>(null);
  const s = sums?.find((x) => x.id === id) ?? sums?.[0], own = all[s?.id ?? ""] ?? {};
  useEffect(() => {
    void call<Sum[]>("calc_list").then(setSums, (e) => setError(text(e)));
    void call<Library>("materials_list").then((l) => setStuffs(l.materials.map((m) => m.name)), () => {});
  }, []);
  // What the model says of it, again whenever the model or the chosen part changes.
  useEffect(() => {
    setRead(null);
    if (!s || !model) return;
    let off = false;
    void call<Filled>("calc_fill", { id: s.id, part: part < 0 ? null : part, printing: material }).then((r) => { if (!off) setRead(r); }, () => {});
    return () => { off = true; };
  }, [s?.id, rev, part, material, model]);
  const values = s ? given(s, own, read) : {}, key = JSON.stringify(values), lack = s && empty(s, own, read), turn = useRef(0);
  useEffect(() => {
    if (!s) return;
    const mine = ++turn.current;
    if (lack) { setAnswer(null); setError(null); return; }
    const t = setTimeout(() => void call<Answer>("calc_run", { id: s.id, values: JSON.parse(key) }).then((a) => { if (mine === turn.current) { setAnswer(a); setError(null); } }, (e) => { if (mine === turn.current) { setAnswer(null); setError(text(e)); } }), 120);
    return () => clearTimeout(t);
  }, [s?.id, key]); // eslint-disable-line react-hooks/exhaustive-deps
  const set = (k: string, v: Value | undefined) => s && setAll((o) => { const n = { ...(o[s.id] ?? {}) }; if (v === undefined) delete n[k]; else n[k] = v; return { ...o, [s.id]: n }; });
  const known = read && s ? s.fields.filter((f) => read.values[f.key] && asked(f, s, own, read)).length : 0;
  return (
    <section className="panel side aside" aria-label="Calculators">
      <header className="panel-head" data-tauri-drag-region="deep"><h2>Calculators</h2><IconButton icon={Icons.close} label="Close the calculators" size="sm" onClick={onClose} /></header>
      <div className="panel-body">
        {!sums && !error && <p className="looking" role="status"><Spinner />Getting the calculators</p>}
        {s && <>
          <Select aria-label="Calculator" value={s.id} onChange={(v) => { setAnswer(null); setError(null); setId(v); keep("calc", v); }} options={sums!.map((x) => ({ value: x.id, label: x.title }))} />
          <p className="note">{s.about}</p>
          {answer && <dl className="calc-out" aria-live="polite">{answer.out.map((o) => {
            const v = o.value === null ? null : shown(o.value, o.unit, inches);
            return <div key={o.key}><dt>{o.label}</dt><dd data-level={o.level || undefined}>{v ? `${say(v.value)}${v.unit && ` ${v.unit}`}` : "Withheld"}</dd>{!v && o.why && <p>{o.why[0].toUpperCase() + o.why.slice(1)}.</p>}{v && o.level === "bad" && !o.unit && <p>Under 1: it gives way.</p>}</div>;
          })}</dl>}
          {lack && <p className="note">Give a value for "{lack.label}" to get an answer.</p>}
          {error && <Notice level="bad">{error}</Notice>}
          {answer && answer.notes.length > 0 && <ul className="plain-list">{answer.notes.map((n) => <li key={n}>{n}</li>)}</ul>}
          <Section id="calc-fields" title="What goes in">
            {known > 0 && <p className="note small">{known === 1 ? "One value is" : `${known} values are`} read from {name ?? "the model"}. The rest are only to start from, so set them to yours.</p>}
            {read?.notes.map((n) => <p key={n} className="note small">{n}</p>)}
            <div className="calc-fields">{s.fields.filter((f) => asked(f, s, own, read)).map((f) => <One key={`${s.id} ${f.key}`} f={f} v={value(f, own, read)} from={f.key in own ? null : read?.values[f.key]?.from ?? null} typed={f.key in own && !!read?.values[f.key]} inches={inches} stuffs={stuffs} onSet={(v) => set(f.key, v)} />)}</div>
          </Section>
          <Section id="calc-sources" title="Formulas and sources" closed>
            <ul className="plain-list formulas">{s.formulas.map((f) => <li key={f}>{f}</li>)}</ul>
            <ul className="plain-list">{s.sources.map((f) => <li key={f}>{f}</li>)}</ul>
          </Section>
        </>}
      </div>
      {s && <footer className="panel-foot"><div className="two">
        <Button size="sm" variant="secondary" icon={Icons.copy} disabled={!!lack} onClick={() => onCopy(line(s, own, read), "The line for the script")}>Copy for the script</Button>
        <Button size="sm" variant="ghost" disabled={!Object.keys(own).length} onClick={() => setAll((o) => ({ ...o, [s.id]: {} }))}>Start again</Button>
      </div></footer>}
    </section>
  );
}

function One({ f, v, from, typed, inches, stuffs, onSet }: { f: Field; v: Value; from: string | null; typed: boolean; inches: boolean; stuffs: string[]; onSet: (v: Value | undefined) => void }) {
  const under = from ? `From ${from}.${f.hint && ` ${f.hint}`}` : f.hint || undefined;
  const field = f.kind === "choice" ? <Select label={f.label} size="sm" value={String(v)} hint={under} onChange={onSet} options={f.of.map(([value, label]) => ({ value, label }))} />
    : f.kind === "material" ? <Select label={f.label} size="sm" value={String(v)} hint={under} onChange={onSet} options={[...new Set([...stuffs, String(v)])].map((n) => ({ value: n, label: n }))} />
    : (() => {
      const to = (n: number) => shown(n, f.unit, inches), fine = Math.abs(f.max) <= 1 ? 0.0001 : 0.001;
      return <NumberInput label={f.label} size="sm" optional={f.kind === "maybe"} unit={to(0).unit || undefined} hint={under} value={typeof v === "number" ? to(v).value : null} min={to(f.min).value} max={to(f.max).value}
        step={fine} largeStep={1} formatOptions={{ maximumFractionDigits: 4 }} onValueChange={(n) => onSet(n === null ? null : back(n, f.unit, inches))} />;
    })();
  return <div>{field}{typed && <p className="calc-from note small"><span>Typed by you.</span><button className="link" onClick={() => onSet(undefined)}>Use the model's</button></p>}</div>;
}
