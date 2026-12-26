import { useEffect, useId, useState } from "react";
import { Button } from "@/components/ui/button";
import { DropdownMenu } from "@/components/ui/dropdown-menu";
import { IconButton } from "@/components/ui/icon-button";
import { SegmentedControl } from "@/components/ui/segmented-control";
import type { Compared, Side } from "@/lib/differ";
import type { Companion, Hint, Sight } from "@/lib/companion";
import { LEVELS, wrong, type Change, type Level, type Value } from "@/lib/suggest";
import { cap } from "./DesignPanel";
import { Icons } from "./icons";

/** How much the agent does by itself, beside the message box. */
export function LevelPick({ level, onLevel, flat, wired }: { level: Level; onLevel: (l: Level) => void; flat: boolean; wired?: boolean }) {
  const now = LEVELS.find(([v]) => v === level) ?? LEVELS[1];
  return (
    <DropdownMenu aria-label="How much the agent does" width={270}
      trigger={({ toggle, triggerProps }) => <button type="button" className="level" title={`How much the agent does by itself. ${now[2]}`} {...triggerProps} onClick={toggle}>{now[1]}<svg width="10" height="10" viewBox="0 0 12 12" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" aria-hidden="true"><path d="m3 4.500 3 3 3-3" /></svg></button>}
      items={LEVELS.map(([v, label, about]) => ({ label, description: wired ? { advise: "Answers only. Never changes the circuit.", suggest: "Shows a circuit you can keep, in part or whole.", do: "Changes go straight into your circuit. Undo takes them back." }[v] : flat && v === "suggest" ? "A drawing goes straight in. One undo takes it back." : flat && v === "advise" ? "Answers only. Never changes the drawing." : about, type: "radio" as const, checked: v === level, onSelect: () => onLevel(v) }))} />
  );
}

const WORD = { pass: "met", fail: "not met", unknown: "cannot tell", stale: "needs a new check", unchecked: "not checked" };
const stands = (s: Side) => (s ? `${WORD[s.state]}${s.figure && (s.state === "pass" || s.state === "fail") ? `, ${s.figure}` : ""}` : "");
/** What it does to goals, size and weight. Only what was worked out on the suggested shape. */
function facts(c: Compared, unit: "mm" | "in"): string[] {
  const out = c.goals.map((g) => (!g.to ? `Goal taken out: ${g.title}` : g.retest ? `${g.title}: was ${stands(g.from)}, needs a new check` : g.from ? `${g.title}: ${stands(g.from)} → ${stands(g.to)}` : `New goal: ${g.title}, ${stands(g.to)}`));
  const k = unit === "in" ? 25.4 : 1, n = (v: number) => +(v / k).toFixed(unit === "in" ? 3 : 2), box = (v: number[]) => v.map(n).join(" x ");
  if (box(c.size.from) !== box(c.size.to)) out.push(`Overall ${box(c.size.from)} → ${box(c.size.to)} ${unit}`);
  const { from, to } = c.grams, g = (v: number) => (v < 10 ? v.toFixed(2) : v.toFixed(1));
  if (from !== null && to !== null && g(from) !== g(to)) out.push(`Weight if solid ${g(from)} → ${g(to)} g`);
  return out;
}

/** The suggestion in words, change by change, over the message box. */
export function SuggestCard({ s, unit, design, rolled, broken, onDesign, onOpen }: { s: Companion; unit: "mm" | "in"; /** The model is on screen. */ design: boolean; rolled: boolean; /** The person's own script does not build just now. */ broken: boolean; onDesign: () => void; /** Open it as a model of its own. */ onOpen: () => void }) {
  const [folded, setFolded] = useState(false), o = s.offer, title = useId();
  if (!o || s.working) return null;
  if (s.holding) return <div className="sug-strip" role="status"><p>A new version goes in when you are done here.</p></div>;
  if (!s.here) return o.state !== "open" ? null : (
    <section className="sug" aria-label="Suggestion for another file">
      <header><b>A suggestion for {o.name || "another file"}</b></header>
      <p className="sug-note">You have another file open, so nothing here was touched.</p>
      <footer><Button size="sm" onClick={onOpen}>Open it as its own model</Button><Button size="sm" variant="ghost" onClick={s.drop}>Drop</Button></footer>
    </section>
  );
  if (s.aside) return <div className="sug-strip"><p>{o.state === "dropped" ? "You dropped the suggestion." : "Not all of the suggestion is in your model."}</p><button className="link" onClick={s.again}>Show it again</button></div>;
  if (!s.active || !s.reading) return null;
  const all = s.reading.changes.filter((c) => c.state !== "there"), taken = s.taken, more = s.diff ? facts(s.diff, unit) : [];
  return (
    <section className="sug" aria-labelledby={title}>
      <header>
        <b id={title}>{s.fresh ? "Suggested: a new model" : `Suggested: ${all.length} ${all.length === 1 ? "change" : "changes"}`}</b>
        {!design && <button className="link" onClick={onDesign}>See it on the model</button>}
        <IconButton icon={folded ? Icons.up : Icons.down} label={folded ? "Show the changes" : "Fold this away"} size="sm" onClick={() => setFolded(!folded)} />
      </header>
      {!folded && <div className="sug-in">
        {!o.whole && <p className="sug-note">The agent did not finish. This is its last version that built.</p>}
        <ul>{all.map((c) => <Row key={c.id} c={c} s={s} only={all.length === 1} />)}</ul>
        {more.length > 0 && <ul className="sug-facts" aria-label="What it does">{more.map((f) => <li key={f}>{f}</li>)}</ul>}
        {s.problem && <p className="sug-bad" role="alert">{taken.length < all.length ? "These do not build without the others. Keep more of them, or ask the agent." : `This does not build on your model as it is now. ${s.problem}`}</p>}
        {rolled && <p className="sug-note">The model is rolled back. Roll forward to see and keep this.</p>}
        {broken && <p className="sug-note">Your own script does not build just now, so this is held against the last one that did.</p>}
      </div>}
      <footer>
        <Button size="sm" disabled={!s.ready || rolled} onClick={s.keep}>{s.keeping}</Button>
        <Button size="sm" variant="ghost" onClick={s.drop}>Drop</Button>
        {s.some && !s.ready && !s.bad && !s.problem && !rolled && <small role="status">Working out what changes</small>}
      </footer>
    </section>
  );
}

const SIGN = { add: "+", remove: "−", change: "~" }, HOW = { add: "Added", remove: "Taken away", change: "Changed" };
function Row({ c, s, only }: { c: Change; s: Companion; only: boolean }) {
  const clash = c.state === "clash", on = clash ? s.picked.force.includes(c.id) : !s.picked.skip.includes(c.id);
  const flip = () => { const k = clash ? "force" : "skip", l = s.picked[k]; s.pick({ [k]: l.includes(c.id) ? l.filter((x) => x !== c.id) : [...l, c.id] }); };
  const goals = c.goals.filter((g) => g !== c.title && !c.lines.includes(g));
  return (
    <li data-off={!on || undefined}>
      <label className="sug-row">
        {(!only || clash) && <input type="checkbox" checked={on} onChange={flip} />}
        <i data-how={c.how} role="img" aria-label={HOW[c.how]}>{SIGN[c.how]}</i>
        <span>{c.title}</span>
      </label>
      {(c.lines.length > 0 || goals.length > 0) && <ul className="sug-lines">{[...c.lines, ...goals].slice(0, 6).map((l) => <li key={l}>{l}</li>)}{c.lines.length > 6 && <li>and {c.lines.length - 6} more</li>}</ul>}
      {clash && <div className="sug-clash"><p>You changed this too, so yours stays.</p><dl><dt>Yours</dt><dd><code>{c.yours}</code></dd><dt>Agent</dt><dd><code>{c.theirs}</code></dd></dl><small>Tick it to use the agent's instead.</small></div>}
      {on && c.values.map((v) => <Tune key={v.id} v={v} was={c.title.includes("→") ? null : v.from} now={s.picked.tune[v.id] ?? v.to} onTune={(n) => s.pick({ tune: { ...s.picked.tune, [v.id]: n } })} />)}
    </li>
  );
}
function Tune({ v, was, now, onTune }: { v: Value; /** Said beside it when the title does not. */ was: number | null; now: number; onTune: (n: number) => void }) {
  const [text, setText] = useState<string | null>(null), id = useId(), why = wrong(v, now);
  return (
    <div className="sug-tune">
      <label htmlFor={id}>{cap(v.label)}</label>
      <input id={id} inputMode="decimal" value={text ?? (Number.isFinite(now) ? String(now) : "")} aria-invalid={!!why} aria-describedby={why ? `${id}-w` : undefined}
        onChange={(e) => { setText(e.target.value); onTune(e.target.value.trim() ? Number(e.target.value.replace(",", ".")) : NaN); }} onBlur={() => setText(null)} />
      {was !== null && <small>was {+was.toFixed(3)}</small>}
      {now !== v.to && <button type="button" className="link" onClick={() => { setText(null); onTune(v.to); }}>Back to {v.to}</button>}
      {why && <small id={`${id}-w`} role="alert">{why}</small>}
    </div>
  );
}

const SIGHTS: { value: Sight; label: string; ariaLabel: string }[] = [{ value: "yours", label: "Yours", ariaLabel: "Your model" }, { value: "both", label: "Changes", ariaLabel: "Your model with the changes on it" }, { value: "theirs", label: "Suggested", ariaLabel: "As suggested" }];
/** Over the model: what is looked at, what the hatching means, and the one obvious step. */
export function SuggestBar({ s, chat, onChat }: { s: Companion; /** The list is on screen already. */ chat: boolean; onChat: () => void }) {
  if (!s.active) return null;
  const kinds = new Set(s.diff?.pieces.map((p) => p.kind)), heavy = s.diff?.parts.some((p) => p.heavy);
  return (
    <div className="float sug-bar" role="group" aria-label="Suggestion">
      <SegmentedControl aria-label="What to look at" size="sm" value={s.sight} onChange={s.setSight} options={s.fresh ? SIGHTS.filter((x) => x.value !== "both") : SIGHTS} />
      {s.sight === "both" && kinds.size > 0 && <span className="sug-key">{kinds.has("added") && <span><i data-look="added" />Added</span>}{kinds.has("removed") && <span><i data-look="removed" />Taken away</span>}</span>}
      {s.sight === "both" && !!s.diff && !kinds.size && <small>{heavy ? "Too detailed to draw the difference. Look at Suggested." : "The shape stays as it is."}</small>}
      {s.problem && <small>It does not build as chosen.</small>}
      {s.bad && <small>A size is outside its limits.</small>}
      {chat ? null : <button className="link" onClick={onChat}>Details</button>}
      <span className="sug-do"><Button size="sm" disabled={!s.ready} onClick={s.keep}>{s.keeping}</Button><Button size="sm" variant="ghost" onClick={s.drop}>Drop</Button></span>
    </div>
  );
}

/** What the checks noticed by themselves: one quiet line, opened by a click. */
export function Hints({ s, onShow, onAsk }: { s: Companion; onShow: (h: Hint) => void; onAsk: (text: string) => void }) {
  const [open, setOpen] = useState(false), l = s.hints;
  // The suggestion comes first: both open at once would push the conversation off the panel.
  useEffect(() => { if (s.active) setOpen(false); }, [s.active]);
  if (!l.length) return null;
  return (
    <section className="hints" aria-label="Worth a look">
      <button className="hints-head" aria-expanded={open} onClick={() => setOpen(!open)}><span>{Icons.eye}</span><b>{l.length === 1 ? cap(l[0].title) : `${l.length} things worth a look`}</b>{open ? Icons.down : Icons.up}</button>
      {open && <ul>{l.map((h) => (
        <li key={h.key}>
          {l.length > 1 && <b>{cap(h.title)}</b>}
          <p>{h.why}</p>
          <div>
            {h.place && <button className="link" onClick={() => onShow(h)}>Show me</button>}
            <button className="link" onClick={() => onAsk(`${h.title}. ${h.why} What do you suggest?`)}>Ask the agent</button>
            <DropdownMenu aria-label="Don't show again" width={230} trigger={({ toggle, triggerProps }) => <button className="link" {...triggerProps} onClick={toggle}>Don't show again</button>}
              items={[{ label: "This one", onSelect: () => s.mute(h, false) }, { label: "Anything of this kind", onSelect: () => s.mute(h, true) }, ...(s.hidden ? [{ label: "Bring all hidden ones back", divider: true, onSelect: s.unmute }] : [])]} />
          </div>
        </li>))}</ul>}
    </section>
  );
}
