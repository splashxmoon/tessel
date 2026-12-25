import { useEffect, useMemo, useState } from "react";
import { Button } from "@/components/ui/button";
import { IconButton } from "@/components/ui/icon-button";
import { Tooltip } from "@/components/ui/tooltip";
import { call, type ModelInfo, type Vec3 } from "@/lib/api";
import * as A from "@/lib/assemble";
import * as H from "@/lib/history";
import { length } from "@/lib/overlay";
import type { Asm } from "@/lib/useAssembly";
import type { Unit, Viewport } from "@/lib/viewport";
import { cap } from "./DesignPanel";
import { Icons } from "./icons";
import { fromUnit, toUnit } from "./Parts";
import { Section } from "./Section";
import { Slider } from "./Slider";

type Props = {
  model: ModelInfo; script: string; locked: boolean; unit: Unit; error: string | null; asm: Asm; view: Viewport | null;
  /** How far the parts are pulled apart, 0 to 1. */
  apart: number; setApart: (k: number) => void;
  onMate: () => void; onInsert: () => void; onPick: (l: number[]) => void; onChange: (src: string, label: string) => void; say: (t: string, bad?: boolean) => void;
};
type Touch = { a: number; b: number; gap: number; clash_mm3: number; lo: Vec3; hi: Vec3; meant: string };
type Report = { part: number; state: "good" | "note" | "bad"; held: string; engaged: number; says: string[]; better: string | null; before: number[]; tool: string };
const SOME = 6;

/** A long list shows its first few; the rest is a click away. */
function Some<T>({ list, children }: { list: T[]; children: (x: T, i: number) => React.ReactNode }) {
  const [all, setAll] = useState(false), shown = all ? list.slice(0, 400) : list.slice(0, SOME);
  return <>{shown.map(children)}{list.length > SOME && <li><button className="link quiet" onClick={() => setAll(!all)}>{all ? "Show fewer" : `Show all ${list.length}`}</button></li>}</>;
}

/** How the parts sit together: mates, what each part can still do, and whether anything is too close. */
export function Assembly({ model, script, locked, unit, error, asm, view, apart, setApart, onMate, onInsert, onPick, onChange, say }: Props) {
  const mates = useMemo(() => H.steps(script).map((s, i) => ({ s, i })).filter((x) => x.s.kind === "mate"), [script]);
  const names = useMemo(() => model.parts.map((p) => p.name), [model]), free = model.extra.free, groups = model.extra.kept?.groups ?? [], stock = model.extra.kept?.stock.length ?? 0;
  const [gap, setGap] = useState(0.2), [text, setText] = useState<string | null>(null), [close, setClose] = useState<Touch[] | null>(null), [screws, setScrews] = useState<Report[] | null>(null), [busy, setBusy] = useState("");
  const [touching, setTouching] = useState(false), [faults, setFaults] = useState<number[]>([]);
  // An answer belongs to the model it was asked of.
  useEffect(() => { setClose(null); setScrews(null); return () => view?.see(null); }, [model]); // eslint-disable-line
  useEffect(() => {
    setFaults([]);
    if (!error || !/\bmates?\b/i.test(error)) return;
    let on = true;
    void call<{ lines: number[] }>("assembly", { do: "faults", script }).then((r) => on && setFaults(r.lines)).catch(() => {});
    return () => { on = false; };
  }, [error, script]);
  const ask = async <T,>(what: string, args: object, set: (v: T) => void) => { setBusy(what); view?.see(null); try { set(await call<T>("assembly", { do: what, ...args })); } catch (e) { say((e as Error).message, true); } finally { setBusy(""); } };
  const check = (least = gap) => ask<Touch[]>("touches", { least }, setClose);
  const both = (s: H.Item) => names.flatMap((n, i) => (script.slice(s.start, s.end).includes(JSON.stringify(n)) ? [i] : []));
  const done = () => { const v = parseFloat((text ?? "").replace(",", ".")); setText(null); if (v >= 0) { const g = fromUnit(v, unit); setGap(g); return g; } return gap; };
  const show = (t: Touch) => { setApart(0); onPick([t.a, t.b]); view?.see([t.lo, t.hi]); };
  // Parts that rest on each other touch: told in a line, and listed when asked for.
  const all = close?.filter((c) => !c.meant) ?? [], meant = (close?.length ?? 0) - all.length, resting = all.filter((c) => !c.clash_mm3 && c.gap <= 1e-4), odd = touching ? all : all.filter((c) => !resting.includes(c)), bad = odd.filter((c) => c.clash_mm3 > 0).length;
  const wrong = screws?.filter((r) => r.state !== "good") ?? [];
  const swap = (r: Report) => { const s = A.resize(script, names, r.part, r.better!); if (s) onChange(s, `${cap(names[r.part])} is ${r.better} now`); else say("Its size is not written where it is made. Change it in the script.", true); };
  const bought = new Set((model.extra.kept?.stock ?? []).map(([i]) => names[i])), spins = (f: (typeof free)[number]) => f.left === 1 && bought.has(f.part) && Math.hypot(...(f.moves?.[0]?.slice(3) ?? [])) > 1e-6;
  // That a screw or a washer turns in its hole is no news.
  const able = free.filter((f) => !f.still && f.left > 0), loose = able.filter((f) => !spins(f)), idle = able.length - loose.length, fast = free.filter((f) => !f.still && !f.left).length;
  return (
    <Section id="assembly" title="Assembly" summary={mates.length ? `${mates.length} mate${mates.length === 1 ? "" : "s"}` : "No mates"} extra={<span className="head-end">
      <Tooltip content="Insert another model"><IconButton icon={Icons.insert} label="Insert another model" size="sm" disabled={locked} onClick={onInsert} /></Tooltip>
      <Tooltip content="Mate two parts" shortcut="J"><IconButton icon={Icons.mate} label="Mate two parts" size="sm" disabled={locked} onClick={onMate} /></Tooltip>
    </span>}>
      {error && faults.length > 0 && <div className="faults" role="alert"><p>{cap(error.replace(/^Runtime error: /, "").replace(/ \(line \d+, position \d+\)$/, ""))}</p><p className="note small">Leave one of them out to go on:</p><ul>{A.named(script, faults).map((m) => (
        <li key={m.line}><span>{m.label} <small>{m.about}, line {m.line}</small></span><Button size="sm" variant="secondary" disabled={locked} onClick={() => { const r = A.leaveOut(script, m.line); if ("why" in r) say(r.why, true); else onChange(r.src, `Left out the ${m.label.toLowerCase()} mate`); }}>Leave out</Button></li>
      ))}</ul></div>}
      <div className="group"><Slider label="Pull apart" unit="%" value={Math.round(apart * 100)} min={0} max={100} step={1} onLive={(v) => setApart(v / 100)} onCommit={(v) => setApart(v / 100)} /></div>
      <div className="asm-do">
        {asm.loose && <Button size="sm" variant={asm.drag ? "primary" : "secondary"} aria-pressed={asm.drag} icon={Icons.move} disabled={locked} onClick={() => { setApart(0); asm.setDrag(!asm.drag); }}>{asm.drag ? "Dragging" : "Drag parts"}</Button>}
        <Button size="sm" variant="secondary" icon={Icons.play} onClick={() => void asm.start()}>Play the steps</Button>
        <Button size="sm" variant="secondary" icon={Icons.table} onClick={() => asm.setBill(true)}>Bill of materials</Button>
      </div>
      {asm.drag && <p className="note small">Drag a part in the view. It goes only where its mates let it, and what is mated to it comes along.</p>}
      {mates.length > 0 && <ul className="making mates" aria-label="Mates"><Some list={mates}>{({ s, i }) => (
        <li key={i} data-off={s.off || undefined}><button className="making-row" title="Choose its parts. Change its numbers under History" onClick={() => onPick(both(s))}><i>{Icons.mate}</i><span>{s.label}</span><small>{s.off ? "left out" : s.about}</small></button>
          <IconButton className="on-hover" icon={Icons.trash} label={`Delete the ${s.label.toLowerCase()} mate`} size="sm" disabled={locked} onClick={() => { const r = H.erase(script, i); if ("why" in r) say(r.why, true); else onChange(r.src, `Deleted the ${s.label.toLowerCase()} mate`); }} /></li>
      )}</Some></ul>}
      {loose.length > 0 && <ul className="fits" aria-label="What each part can still do"><Some list={loose}>{(f) => <li key={f.part}><button title="See it move" onClick={() => { onPick([names.indexOf(f.part)]); asm.show(f.part); }}><span>{cap(f.part)}</span><b>{f.ways.join(", ")}</b></button></li>}</Some></ul>}
      {free.length > 0 && <p className="note small">{[loose.length ? "Click one to see how it can move" : "", idle ? `${idle} bought part${idle === 1 ? "" : "s"} only turn${idle === 1 ? "s" : ""} in place` : "", fast ? `${fast} held fast` : "", ...free.filter((f) => f.still).slice(0, 1).map((f) => `${cap(f.part)} stands still`)].filter(Boolean).join(". ")}.</p>}
      {!mates.length && <p className="note small">Mates put a face of one part to a face of another, and keep it there when sizes change. Start with <button className="link" disabled={locked} onClick={onMate}>a mate</button>.</p>}
      {groups.length > 0 && <ul className="making" aria-label="Subassemblies">{groups.map((g) => { const l = A.members(groups, g.name).map((n) => names.indexOf(n)).filter((i) => i >= 0); return <li key={g.name}><button className="making-row" title="Choose its parts" onClick={() => onPick(l)}><i>{Icons.layers}</i><span>{cap(g.name)}</span><small>{l.length} part{l.length === 1 ? "" : "s"}</small></button><IconButton className="on-hover" icon={Icons.trash} label={`Take ${g.name} apart. Its parts stay`} size="sm" disabled={locked} onClick={() => onChange(A.ungroup(script, g.name), `Took the ${g.name} assembly apart`)} /></li>; })}</ul>}
      {asm.links.length > 0 && <ul className="making" aria-label="From other files">{asm.links.map((l) => <li key={l.base}><span className="making-row" title={l.why ?? l.path}><i>{Icons.insert}</i><span>{cap(l.called)}</span><small data-bad={l.state === "bad" || undefined}>{{ same: "follows its file", changed: "its file is newer", gone: "file not found, copy kept", bad: "new version does not fit" }[l.state]}</small></span>{l.state === "changed" && <Button size="sm" variant="secondary" disabled={locked} onClick={asm.take}>Take it in</Button>}</li>)}</ul>}
      <div className="clear-row">
        <label>Parts keep<input value={text ?? String(+toUnit(gap, unit).toFixed(3))} inputMode="decimal" aria-label={`Least distance between parts, ${unit}`} onFocus={(e) => e.target.select()} onChange={(e) => setText(e.target.value)} onBlur={done} onKeyDown={(e) => { if (e.key === "Enter") void check(done()); }} /><i>{unit} apart</i></label>
        <Button size="sm" variant="secondary" disabled={!!busy || locked} onClick={() => void check()}>{busy === "touches" ? "Checking" : "Check"}</Button>
      </div>
      {close && (all.length > resting.length || touching ? <>
        <p className="note small" role="status">{bad ? `${bad} ${bad === 1 ? "pair runs" : "pairs run"} into each other. ` : ""}{all.length - bad - resting.length ? `${all.length - bad - resting.length} ${all.length - bad - resting.length === 1 ? "pair is" : "pairs are"} closer than ${length(gap, unit)}. ` : ""}Click one to go there.</p>
        <ul className="fits"><Some list={odd}>{(c) => <li key={`${c.a}-${c.b}`}><button aria-label={`Show me ${names[c.a]} and ${names[c.b]}`} title="Show me" onClick={() => show(c)}><span>{names[c.a]} and {names[c.b]}</span>{c.clash_mm3 > 0 ? <b data-bad>overlap {c.clash_mm3 >= 100 ? `${(c.clash_mm3 / 1000).toFixed(2)} cm³` : `${c.clash_mm3.toFixed(1)} mm³`}</b> : <b>{c.gap > 1e-4 ? `${length(c.gap, unit)} apart` : "touch"}</b>}</button></li>}</Some></ul>
      </> : <p className="note small" role="status">{resting.length ? `Nothing runs into each other. Parts that do not touch keep ${length(gap, unit)} or more.` : `Every part keeps ${length(gap, unit)} or more from the others.`}</p>)}
      {resting.length > 0 && <p className="note small">{resting.length} pair{resting.length === 1 ? " touches" : "s touch"}, as parts that rest on each other do. <button className="link" onClick={() => setTouching(!touching)}>{touching ? "Leave them out" : "List them"}</button></p>}
      {meant > 0 && <p className="note small">{meant} thread{meant === 1 ? " or insert sits in its hole as it" : "s or inserts sit in their holes as they"} should.</p>}
      {stock > 0 && <div className="clear-row"><span>Screws</span><Button size="sm" variant="secondary" disabled={!!busy || locked} onClick={() => void ask<Report[]>("screws", {}, setScrews)}>{busy === "screws" ? "Checking" : "Check length and reach"}</Button></div>}
      {screws && (!screws.length ? <p className="note small" role="status">There are no screws from the catalogue here.</p> : <>
        <p className="note small" role="status">{wrong.length ? `${wrong.length} of ${screws.length} ${screws.length === 1 ? "needs" : "need"} a look.` : `${screws.length === 1 ? "The screw is" : `All ${screws.length} are`} long enough, and a tool can reach ${screws.length === 1 ? "it" : "them"}.`}</p>
        <ul className="screws"><Some list={wrong}>{(r) => <li key={r.part} data-state={r.state}><button onClick={() => { onPick([r.part]); const b = view?.boxOf(r.part); if (b) view?.see([b.lo, b.hi]); }}><b>{cap(names[r.part])}</b>{r.says.map((s) => <small key={s}>{s}</small>)}</button>{r.better && <Button size="sm" variant="secondary" disabled={locked} onClick={() => swap(r)}>Use {r.better}</Button>}</li>}</Some></ul>
      </>)}
    </Section>
  );
}

/** The steps of building it, played in the view. */
export function StepsBar({ asm, onKeep, locked }: { asm: Asm; locked: boolean; /** Writes the proposed order into the script, to change there. */ onKeep: () => void }) {
  const p = asm.play!, s = p.plan.steps[p.at], n = p.plan.steps.length, go = (at: number, on = false) => asm.setPlay({ ...p, at: Math.min(n - 1, Math.max(0, at)), on });
  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      if ((e.target as HTMLElement).closest?.("input, textarea, dialog")) return;
      const f = { ArrowRight: () => go(p.at + 1), ArrowLeft: () => go(p.at - 1), " ": () => go(p.at === n - 1 && !p.on ? 0 : p.at, !p.on), Escape: asm.stop }[e.key];
      if (f && !(e.key === " " && (e.target as HTMLElement).closest?.("button"))) { e.preventDefault(); e.stopImmediatePropagation(); f(); }
    };
    addEventListener("keydown", key, true);
    return () => removeEventListener("keydown", key, true);
  });
  return (
    <div className="float tool-bar steps-bar" role="region" aria-label="Building steps">
      <header><b>{p.at + 1} of {n}</b><p role="status" aria-live="polite">{s.group && <small>{cap(s.group)} </small>}{s.say}</p>
        <IconButton icon={<span className="to-left">{Icons.down}</span>} label="Step before" size="sm" disabled={p.at === 0} onClick={() => go(p.at - 1)} />
        <IconButton icon={p.on ? Icons.pause : Icons.play} label={p.on ? "Pause" : "Play"} size="sm" onClick={() => go(p.at === n - 1 && !p.on ? 0 : p.at, !p.on)} />
        <IconButton icon={<span className="to-right">{Icons.down}</span>} label="Next step" size="sm" disabled={p.at === n - 1} onClick={() => go(p.at + 1)} />
        <Button size="sm" variant="secondary" onClick={asm.stop}>Close</Button></header>
      <input type="range" min={0} max={n - 1} value={p.at} aria-label="Step" onChange={(e) => go(+e.target.value)} />
      {s.warn && <p className="note bad">{s.warn}</p>}
      {!p.plan.given && <p className="note small">Tessel worked this order out from the mates. <button className="link" disabled={locked} onClick={onKeep}>Write it into the script</button> to change it.</p>}
    </div>
  );
}
