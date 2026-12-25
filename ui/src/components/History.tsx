import { useEffect, useMemo, useRef, useState } from "react";
import { Button } from "@/components/ui/button";
import { DropdownMenu, type DropdownMenuItem } from "@/components/ui/dropdown-menu";
import { IconButton } from "@/components/ui/icon-button";
import { Tooltip } from "@/components/ui/tooltip";
import * as H from "@/lib/history";
import * as P from "@/lib/pieces";
import { Icons } from "./icons";
import { ArgField } from "./Making";
import { Section } from "./Section";

const ICON: Record<H.Kind, keyof typeof Icons> = { size: "sizes", table: "table", fn: "file", make: "cube", change: "pull", part: "part", model: "part", mate: "mate", joint: "turn", check: "check", ref: "plane", sketch: "pen", loop: "refresh", code: "file" };
const MARK: [RegExp, keyof typeof Icons][] = [[/^cut\b|hole|counter/i, "subtract"], [/^join\b/i, "join"], [/^overlap/i, "overlap"], [/round/i, "round"], [/bevel/i, "bevel"], [/^move$/i, "move"], [/turn/i, "turn"], [/mirror/i, "mirror"], [/pattern/i, "pattern"], [/shell/i, "shell"], [/draft/i, "draft"], [/rib/i, "rib"]];
const iconOf = (s: H.Item) => Icons[(s.kind === "change" || s.kind === "loop" ? MARK.find(([r]) => r.test(s.label) || r.test(s.about))?.[1] : null) ?? ICON[s.kind]];

type Props = {
  script: string; cut: number | null; error: string | null; locked: boolean;
  /** The chosen part's name, to show only what made it. */
  part: string | null;
  onChange: (src: string, label: string) => void; onRoll: (cut: number | null) => void; onShow: (row: number) => void; onFix: () => void; say: (t: string, bad?: boolean) => void;
};

/** The steps that made the model, in order. Each one can be changed, moved, left out, or rolled back to. */
export function History({ script, cut, error, locked, part, onChange, onRoll, onShow, onFix, say }: Props) {
  const list = useMemo(() => H.steps(script), [script]);
  const [open, setOpen] = useState<number | null>(null), [naming, setNaming] = useState<number | null>(null), [sizes, setSizes] = useState(false), [only, setOnly] = useState(false), [find, setFind] = useState("");
  const [drag, setDrag] = useState<{ from: number; to: number; why: string | null } | null>(null), [bar, setBar] = useState<number | null>(null);
  const box = useRef<HTMLOListElement>(null);
  const lastLive = list.findLastIndex((s) => !s.off);
  const line = Number(error?.match(/line (\d+)/)?.[1] ?? 0), bad = error ? (line ? H.stepAt(script, line) : list.length - 1) : -1;
  // What went wrong is worth seeing at once.
  useEffect(() => { if (bad >= 0) { setOnly(false); setFind(""); requestAnimationFrame(() => box.current?.querySelector("[data-bad]")?.scrollIntoView({ block: "nearest" })); } }, [bad, error]);
  useEffect(() => { if (!part) setOnly(false); }, [part]);
  const mine = useMemo(() => { const i = part ? list.findIndex((s) => !s.off && (s.makes.includes(`part:${part}`) || (s.kind === "model" && (part === "Model" || part === "Result")))) : -1; return i >= 0 ? H.behind(list, i) : null; }, [list, part]);
  const shown = (i: number) => (!only || !mine || mine.has(i)) && (!find || `${list[i].label} ${list[i].about}`.toLowerCase().includes(find.toLowerCase()));
  const built = (s: H.Item) => cut === null || s.start < cut, end = cut === null ? list.length - 1 : list.findLastIndex((s) => s.start < cut);

  const put = (d: H.Done, label: string) => {
    if ("why" in d) return say(d.why, true);
    if (d.src === script) return;
    onChange(d.src, label);
    if (d.also.length) say(`${label}. ${d.also.length > 3 ? `${d.also.length} more steps` : d.also.join(", ")} went with it.`);
  };
  const name = (s: H.Item) => s.label.toLowerCase();
  const go = (i: number, to: number) => put(H.move(script, i, to), `Moved ${name(list[i])} ${to < i ? "up" : "down"}`);
  const roll = (i: number) => { if (i < 0) return; const s = list.slice(0, i + 1).findLastIndex((x) => !x.off); onRoll(H.cutAfter(script, Math.max(0, s))); };
  const menu = (i: number): DropdownMenuItem[] => {
    const s = list[i], [lo, hi] = H.reach(list, i);
    return [
      { label: "Rename", icon: Icons.pen, disabled: locked, onSelect: () => setNaming(i) },
      s.off ? { label: "Bring it back", icon: Icons.eye, disabled: locked, onSelect: () => put(H.restore(script, i), `Brought back ${name(s)}`) }
        : { label: "Leave it out", icon: Icons.eyeOff, description: "Suppress it, and what needs it", disabled: locked || s.kind === "model", onSelect: () => put(H.suppress(script, i), `Left out ${name(s)}`) },
      { label: "Move up", icon: Icons.up, divider: true, disabled: locked || i <= lo, onSelect: () => go(i, i - 1) },
      { label: "Move down", icon: Icons.down, disabled: locked || i >= hi, onSelect: () => go(i, i + 1) },
      ...(s.off ? [] : [{ label: "Roll back to here", icon: Icons.undo, divider: true, disabled: locked || i >= lastLive, onSelect: () => roll(i) }]),
      { label: "Show it in the script", icon: Icons.file, divider: !!s.off, onSelect: () => onShow(s.line) },
      { label: "Delete", icon: Icons.trash, danger: true, divider: true, disabled: locked || s.kind === "model", onSelect: () => put(H.erase(script, i), `Deleted ${name(s)}`) },
    ];
  };

  /** The step under the pointer; past the lower half of a row, the place after it. */
  const under = (y: number) => {
    const rows = [...(box.current?.querySelectorAll<HTMLElement>("[data-step]") ?? [])];
    let at = -1;
    for (const r of rows) { const b = r.getBoundingClientRect(); if (y > b.top + Math.min(b.height, 32) / 2) at = Number(r.dataset.last ?? r.dataset.step); }
    return at;
  };
  const dragRow = (i: number) => ({
    onPointerDown: (e: React.PointerEvent) => { if (locked || e.button) return; e.preventDefault(); e.currentTarget.setPointerCapture(e.pointerId); setDrag({ from: i, to: i, why: null }); },
    onPointerMove: (e: React.PointerEvent) => { if (!drag) return; const u = under(e.clientY), to = u < i ? u + 1 : u; if (to === drag.to) return; const r = H.move(script, i, to); setDrag({ from: i, to, why: "why" in r ? r.why : null }); },
    onPointerUp: () => { if (!drag) return; const d = drag; setDrag(null); if (d.to !== d.from) go(d.from, d.to); },
    onPointerCancel: () => setDrag(null),
  });
  const barAt = bar ?? end;
  const rollBar = (
    <li key="roll" className="roll-bar" data-on={cut !== null || bar !== null || undefined}>
      <button disabled={locked} aria-label={cut === null ? "Roll back: drag up, or use the arrow keys" : "Rolled back to here: drag, or use the arrow keys"} title="Drag to roll the model back and forward"
        onPointerDown={(e) => { if (e.button) return; e.preventDefault(); e.currentTarget.focus(); e.currentTarget.setPointerCapture(e.pointerId); setBar(end); }}
        onPointerMove={(e) => { if (bar !== null) setBar(Math.max(0, under(e.clientY))); }}
        onPointerUp={() => { if (bar === null) return; const b = bar; setBar(null); if (b !== end) roll(b); }} onPointerCancel={() => setBar(null)}
        onKeyDown={(e) => { const d = { ArrowUp: -1, ArrowDown: 1 }[e.key]; if (!d) return; e.preventDefault(); e.stopPropagation(); let i = end + d; while (list[i]?.off) i += d; if (list[i]) roll(i); }}><i /></button>
    </li>
  );

  const row = (s: H.Item, i: number) => {
    const on = open === i, wrong = i === bad, groups = on ? H.fields(script, s) : [];
    return (
      <li key={i} data-step={i} data-off={s.off || undefined} data-later={!built(s) || undefined} data-open={on || undefined} data-bad={wrong || undefined} data-drag={drag?.from === i || undefined} data-drop={drag && drag.to === i && drag.from !== i ? (drag.to < drag.from ? "before" : "after") : undefined}>
        <div className="step-row">
          {!locked && s.kind !== "model" && <span className="step-grip" aria-hidden="true" title="Drag to move it" {...dragRow(i)}>{Icons.grip}</span>}
          {naming === i ? <Naming value={s.label} onDone={(v) => { setNaming(null); if (v !== null && v !== s.label) put(H.rename(script, i, v), `Renamed ${name(s)} to ${v}`); }} /> : (
            <button className="making-row" aria-expanded={on} title={s.off ? (s.off === "own" ? "Left out" : "Left out, because it needs something that is") : undefined} onClick={() => setOpen(on ? null : i)} onDoubleClick={() => !locked && setNaming(i)}
              onKeyDown={(e) => { if (e.altKey && (e.key === "ArrowUp" || e.key === "ArrowDown") && !locked) { e.preventDefault(); e.stopPropagation(); go(i, i + (e.key === "ArrowUp" ? -1 : 1)); } if (e.key === "F2" && !locked) setNaming(i); }}>
              <i>{wrong ? Icons.warn : iconOf(s)}</i><span>{s.label}</span><small>{s.off ? "left out" : s.about}</small>
            </button>
          )}
          <DropdownMenu aria-label={`${s.label} actions`} align="end" width={226} items={menu(i)} trigger={({ toggle, triggerProps }) => <IconButton className="on-hover" icon={Icons.more} label={`More for ${s.label}`} size="sm" {...triggerProps} onClick={toggle} />} />
        </div>
        {wrong && <div className="step-bad" role="alert"><p>{plain(error!)}</p>{!locked && <span><Button size="sm" variant="secondary" icon={Icons.spark} onClick={onFix}>Fix it</Button>{s.kind !== "model" && <Button size="sm" variant="ghost" onClick={() => put(H.suppress(script, i), `Left out ${name(s)}`)}>Leave it out</Button>}{i > 0 && <Button size="sm" variant="ghost" onClick={() => roll(i - 1)}>Roll back</Button>}</span>}</div>}
        {on && <div className="step-fields">
          {groups.map((g) => (
            <div key={g.at} data-off={g.quiet ? "" : undefined}>
              {(groups.length > 1 || g.step || g.quiet) && <h4>{g.label}{!locked && g.step && s.kind !== "loop" && <Tooltip content="Leave this out"><IconButton className="on-hover" icon={Icons.eyeOff} label={`Leave out ${g.label}`} size="sm" onClick={() => { const r = H.hush(script, g.step!); if (r) onChange(r, `Left out ${g.label.toLowerCase()}`); else say("That one holds a comment of its own, so leave it out in the script.", true); }} /></Tooltip>}
                {!locked && g.quiet && <Tooltip content="Bring it back"><IconButton icon={Icons.eye} label={`Bring back ${g.label}`} size="sm" onClick={() => onChange(H.speak(script, g.quiet!), `Brought back ${g.label.toLowerCase()}`)} /></Tooltip>}</h4>}
              {g.args.length > 0 && <div className="args">{g.args.map((a, k) => {
                const label = g.sign === "=" ? "Sum" : P.SIGNS[g.sign]?.[k] ?? `Value ${k + 1}`;
                return <ArgField key={k} label={label} arg={a} disabled={locked} onSet={(t) => onChange(P.setSpan(script, a, t), `${s.label}, ${label.toLowerCase()} ${a.text.slice(0, 14)} → ${t.slice(0, 14)}`)}
                  onSlider={s.kind === "fn" || g.sign === "=" ? null : () => { const r = P.slider(script, a, `${s.label} ${label}`); if (r) onChange(r.src, `Made ${r.name} a slider`); }} />;
              })}</div>}
            </div>
          ))}
          {!groups.length && <button className="link quiet" onClick={() => onShow(s.line)}>{s.off ? "Left out. Show it in the script" : "Show it in the script"}</button>}
        </div>}
      </li>
    );
  };

  const out: React.ReactNode[] = [];
  for (let i = 0; i < list.length; i++) {
    // Sizes have a place of their own above; here a run of them is one line.
    let j = i;
    while (list[j + 1]?.kind === "size" && list[i].kind === "size") j++;
    if (!find && j > i) {
      const l = list.slice(i, j + 1), bold = l.some((_, k) => i + k === bad);
      if (l.some((_, k) => shown(i + k))) out.push(<li key={`sizes${i}`} data-step={i} data-last={j} data-later={!built(l[0]) || undefined}><div className="step-row"><button className="making-row" aria-expanded={sizes || bold} onClick={() => setSizes(!sizes)}><i>{Icons.sizes}</i><span>{l.length} sizes</span><small>{sizes ? "" : l.slice(0, 3).map((s) => s.label.toLowerCase()).join(", ")}</small></button></div></li>);
      if (sizes || bold) for (let k = i; k <= j; k++) if (shown(k)) out.push(row(list[k], k));
    } else for (let k = i; k <= j; k++) if (shown(k)) out.push(row(list[k], k));
    if (barAt >= i && barAt <= j) out.push(rollBar);
    i = j;
  }
  return (
    <Section id="history" title="History" summary={`${list.length} steps`} extra={<span className="head-end">
      {cut !== null && <button className="link quiet" disabled={locked} onClick={() => onRoll(null)}>Roll forward</button>}
      {mine && part && <button className="link quiet" aria-pressed={only} onClick={() => setOnly(!only)}>{only ? "Show all" : "Only this part"}</button>}
    </span>}>
      {list.length > 24 && <input className="find" type="search" placeholder="Find a step" aria-label="Find a step" value={find} onChange={(e) => setFind(e.target.value)} />}
      <ol className="making history" ref={box}>{out}</ol>
      {drag?.why && <p className="note small" data-bad role="status">{drag.why}</p>}
    </Section>
  );
}
/** An error without the place it came from: the step shows that. */
const plain = (e: string) => e.replace(/^Runtime error: /, "").replace(/ \(line \d+, position \d+\)$/, "");

function Naming({ value, onDone }: { value: string; onDone: (v: string | null) => void }) {
  const [text, setText] = useState(value), over = useRef(false);
  const done = (v: string | null) => { if (!over.current) { over.current = true; onDone(v); } };
  return <input className="step-name" autoFocus value={text} aria-label="Name of the step" spellCheck={false} onFocus={(e) => e.target.select()} onChange={(e) => setText(e.target.value)} onBlur={() => done(text)}
    onKeyDown={(e) => { if (e.key === "Enter") done(text); if (e.key === "Escape") { e.stopPropagation(); done(null); } }} />;
}
