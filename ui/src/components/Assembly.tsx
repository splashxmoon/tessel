import { useEffect, useMemo, useState } from "react";
import { Button } from "@/components/ui/button";
import { IconButton } from "@/components/ui/icon-button";
import { Tooltip } from "@/components/ui/tooltip";
import { call, type ModelInfo, type Pair } from "@/lib/api";
import * as H from "@/lib/history";
import { length } from "@/lib/overlay";
import type { Unit } from "@/lib/viewport";
import { cap } from "./DesignPanel";
import { Icons } from "./icons";
import { fromUnit, toUnit } from "./Parts";
import { Section } from "./Section";
import { Slider } from "./Slider";

type Props = {
  model: ModelInfo; script: string; locked: boolean; unit: Unit;
  /** How far the parts are pulled apart, 0 to 1. */
  apart: number; setApart: (k: number) => void;
  onMate: () => void; onInsert: () => void; onPick: (l: number[]) => void; onChange: (src: string, label: string) => void; say: (t: string, bad?: boolean) => void;
};

/** How the parts sit together: mates, what each part can still do, and whether anything is too close. */
export function Assembly({ model, script, locked, unit, apart, setApart, onMate, onInsert, onPick, onChange, say }: Props) {
  const mates = useMemo(() => H.steps(script).map((s, i) => ({ s, i })).filter((x) => x.s.kind === "mate"), [script]);
  const names = model.parts.map((p) => p.name), free = model.extra.free;
  const [gap, setGap] = useState(0.2), [text, setText] = useState<string | null>(null), [close, setClose] = useState<Pair[] | null>(null), [busy, setBusy] = useState(false);
  // An answer belongs to the model it was asked of.
  useEffect(() => setClose(null), [model]);
  const check = async (least = gap) => { setBusy(true); try { setClose(await call<Pair[]>("clearance", { least, pair: null })); } catch (e) { say((e as Error).message, true); } finally { setBusy(false); } };
  const both = (s: H.Item) => names.flatMap((n, i) => (new RegExp(`"${n.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}"`).test(script.slice(s.start, s.end)) ? [i] : []));
  const done = () => { const v = parseFloat((text ?? "").replace(",", ".")); setText(null); if (v >= 0) { const g = fromUnit(v, unit); setGap(g); return g; } return gap; };
  const bad = close?.filter((c) => c.clash_mm3 > 0).length ?? 0;
  return (
    <Section id="assembly" title="Assembly" summary={mates.length ? `${mates.length} mate${mates.length === 1 ? "" : "s"}` : "No mates"} extra={<span className="head-end">
      <Tooltip content="Insert another model"><IconButton icon={Icons.insert} label="Insert another model" size="sm" disabled={locked} onClick={onInsert} /></Tooltip>
      <Tooltip content="Mate two faces" shortcut="J"><IconButton icon={Icons.mate} label="Mate two faces" size="sm" disabled={locked} onClick={onMate} /></Tooltip>
    </span>}>
      <div className="group"><Slider label="Pull apart" unit="%" value={Math.round(apart * 100)} min={0} max={100} step={1} onLive={(v) => setApart(v / 100)} onCommit={(v) => setApart(v / 100)} /></div>
      {mates.length > 0 && <ul className="making mates" aria-label="Mates">{mates.map(({ s, i }) => (
        <li key={i} data-off={s.off || undefined}><button className="making-row" title="Choose its parts. Change its numbers under History" onClick={() => onPick(both(s))}><i>{Icons.mate}</i><span>{s.label}</span><small>{s.off ? "left out" : s.about}</small></button>
          <IconButton className="on-hover" icon={Icons.trash} label={`Delete the ${s.label.toLowerCase()} mate`} size="sm" disabled={locked} onClick={() => { const r = H.erase(script, i); if ("why" in r) say(r.why, true); else onChange(r.src, `Deleted the ${s.label.toLowerCase()} mate`); }} /></li>
      ))}</ul>}
      {free.length > 0 && <dl className="facts held" aria-label="What each part can still do">{free.map((f) => <div key={f.part} title={f.ways.length ? cap(f.ways.join(", ")) : undefined}><dt>{cap(f.part)}</dt><dd>{f.still ? "stands still" : f.left ? f.ways.join(", ") : "held fast"}</dd></div>)}</dl>}
      {!mates.length && <p className="note small">Mates put a face of one part to a face of another, and keep it there when sizes change. Start with <button className="link" disabled={locked} onClick={onMate}>a mate</button>.</p>}
      <div className="clear-row">
        <label>Parts keep<input value={text ?? String(+toUnit(gap, unit).toFixed(3))} inputMode="decimal" aria-label={`Least distance between parts, ${unit}`} onFocus={(e) => e.target.select()} onChange={(e) => setText(e.target.value)} onBlur={done} onKeyDown={(e) => { if (e.key === "Enter") void check(done()); }} /><i>{unit} apart</i></label>
        <Button size="sm" variant="secondary" disabled={busy || locked} onClick={() => void check()}>{busy ? "Checking" : "Check"}</Button>
      </div>
      {close && (close.length ? <>
        <p className="note small" role="status">{bad ? `${bad} ${bad === 1 ? "pair runs" : "pairs run"} into each other. ` : ""}{close.length - bad ? `${close.length - bad} ${close.length - bad === 1 ? "pair is" : "pairs are"} closer than ${length(gap, unit)}.` : ""}</p>
        <ul className="fits">{close.slice(0, 40).map((c) => <li key={`${c.a}-${c.b}`}><button onClick={() => onPick([c.a, c.b])} title="Choose both parts"><span>{names[c.a]} and {names[c.b]}</span>{c.clash_mm3 > 0 ? <b data-bad>overlap {c.clash_mm3 >= 100 ? `${(c.clash_mm3 / 1000).toFixed(2)} cm³` : `${c.clash_mm3.toFixed(1)} mm³`}</b> : <b>{c.gap > 1e-4 ? `${length(c.gap, unit)} apart` : "touch"}</b>}</button></li>)}</ul>
      </> : <p className="note small" role="status">Every part keeps {length(gap, unit)} or more from the others.</p>)}
    </Section>
  );
}
