import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { Dialog } from "@/components/ui/dialog";
import { Kbd } from "@/components/ui/kbd";
import { change, KEYS as OWN, keyOf, load, store, type Changed } from "@/lib/keys";
import { Select } from "@/components/ui/select";
import { Switch } from "@/components/ui/switch";
import { PRESETS, presetOf, sign, type From } from "@/guide/presets";
import { takeOver } from "@/guide/presets-store";
import { search, used } from "@/guide/search";
import { guide, useGuide } from "@/guide/store";
import { why, type Fix, type State } from "@/guide/why";
import { LOOKS, TOOLS } from "@/lib/tools";
import { isMac, keysOf } from "@/lib/platform";
import { Icons } from "./icons";

/** The edge of a panel: drag it, use the arrow keys, or double-click for the usual width. */
export function Edge({ side, width, min, max, usual, onWidth }: { side: "left" | "right"; width: number; min: number; max: number; usual: number; onWidth: (w: number, done: boolean) => void }) {
  const from = useRef<{ x: number; w: number } | null>(null);
  const way = side === "left" ? 1 : -1, clamp = (w: number) => Math.round(Math.min(max, Math.max(min, w)));
  return (
    <div className="edge" data-side={side} role="separator" aria-orientation="vertical" tabIndex={0} aria-label={side === "left" ? "Width of the agent panel" : "Width of the side panel"} aria-valuenow={width} aria-valuemin={min} aria-valuemax={max}
      onPointerDown={(e) => { e.preventDefault(); e.currentTarget.setPointerCapture(e.pointerId); from.current = { x: e.clientX, w: width }; }}
      onPointerMove={(e) => { const f = from.current; if (f) onWidth(clamp(f.w + (e.clientX - f.x) * way), false); }}
      onPointerUp={(e) => { const f = from.current; from.current = null; if (f) onWidth(clamp(f.w + (e.clientX - f.x) * way), true); }}
      onDoubleClick={() => onWidth(usual, true)}
      onKeyDown={(e) => { const d = { ArrowLeft: -16, ArrowRight: 16 }[e.key]; if (d) { e.preventDefault(); onWidth(clamp(width + d * way), true); } }} />
  );
}

export type Action = { label: string; group: string; about?: string; keys?: string; icon?: ReactNode; words?: string; off?: boolean; run: () => void };

/** Everything the app can do, a few letters away. What cannot be used now is found too, with why, and what to do about it. */
export function Palette({ open, onClose, actions, state, onFix }: { open: boolean; onClose: () => void; actions: Action[]; state: State; onFix: (f: Fix, a: Action) => void }) {
  const box = useRef<HTMLDialogElement>(null), list = useRef<HTMLUListElement>(null);
  const [q, setQ] = useState(""), [at, setAt] = useState(0);
  useEffect(() => {
    const d = box.current!;
    if (open && !d.open) { setQ(""); setAt(0); d.showModal(); }
    if (!open && d.open) d.close();
  }, [open]);
  const use = useMemo(() => guide.get().used, [open]); // eslint-disable-line react-hooks/exhaustive-deps
  const found = useMemo(() => search(q, actions, use), [q, actions, use]);
  const off = useMemo(() => found.map(({ a }) => (a.off ? why(a, state) : null)), [found, state.locked, state.model, state.broken]); // eslint-disable-line react-hooks/exhaustive-deps
  useEffect(() => { list.current?.querySelector('[aria-selected="true"]')?.scrollIntoView({ block: "nearest" }); }, [at, found]);
  const run = (i: number) => {
    const a = found[i]?.a;
    if (!a) return;
    onClose();
    if (off[i]) return onFix(off[i].fix, a);
    // Files and sizes come and go, and have lists of their own.
    if (!/^(Recent|Sizes)$/.test(a.group)) guide.set({ used: used(guide.get().used, a.label, Date.now()) });
    a.run();
  };
  const late = q ? 0 : found.filter(({ a }, i) => i < 5 && use[a.label]).length, head = (i: number) => (i < late ? "Used lately" : found[i]?.a.group);
  return (
    <dialog ref={box} className="palette" aria-label="Search everything" onClose={onClose} onClick={(e) => { if (e.target === box.current) onClose(); }}>
      {open && <>
        <div className="palette-top">{Icons.search}
          <input autoFocus role="combobox" aria-expanded="true" aria-controls="palette-list" aria-label="Search everything" aria-activedescendant={found[at] && `palette-${at}`} placeholder="Search tools, sizes, files, or a name from another program" value={q} spellCheck={false}
            onChange={(e) => { setQ(e.target.value); setAt(0); }}
            onKeyDown={(e) => {
              if (e.key === "ArrowDown" || e.key === "ArrowUp") { e.preventDefault(); setAt((at + (e.key === "ArrowDown" ? 1 : -1) + found.length) % Math.max(1, found.length)); }
              if (e.key === "Enter") { e.preventDefault(); run(at); }
            }} />
        </div>
        <ul id="palette-list" role="listbox" aria-label="Found" ref={list}>
          {found.map(({ a, as }, i) => (
            <li key={`${a.group}${a.label}${a.about ?? ""}`} role="presentation">
              {!q && head(i) !== head(i - 1) && <h4 role="presentation">{head(i)}</h4>}
              <button id={`palette-${i}`} role="option" aria-selected={i === at} data-off={!!off[i] || undefined} tabIndex={-1} onPointerMove={() => i !== at && setAt(i)} onClick={() => run(i)}>
                <i aria-hidden="true">{a.icon}</i><span>{a.label}{off[i] && <em>{off[i].why}</em>}</span>{off[i] ? <small className="palette-fix">{off[i].does}</small> : (as || a.about || q) && <small>{as ?? a.about ?? a.group}</small>}{a.keys && !off[i] && (isMac ? <Kbd keys={a.keys} /> : <kbd>{keysOf(a.keys)}</kbd>)}
              </button>
            </li>
          ))}
          {!found.length && <li className="palette-none" role="status">Nothing called “{q}”. Try a plainer word, such as hole, round or print. An agent can make most other things.</li>}
        </ul>
        <footer className="palette-foot" aria-hidden="true"><span><Kbd keys={["up", "down"]} /> Move</span><span><Kbd keys="enter" /> Run</span><span><Kbd keys="esc" /> Close</span></footer>
      </>}
    </dialog>
  );
}

const KEYS: [string, [string, string][]][] = [
  ["Anywhere", [["⌘K", "Search everything"], ["⌘1 to ⌘5", "Draft, Design, Electronics, Print, Simulate"], ["⌘B", "Show or hide the agent"], ["⌥⌘B", "Show or hide the side panel"], ["⌘.", "Only the model"], ["⌘J", "Write to the agent"], ["?", "What is this? Over a control, held or tapped"], ["F1", "The same, or this list"], ["⌘S", "Save"], ["⌘O", "Open"], ["⌘N", "New part"], ["⌘Z", "Undo"], ["⇧⌘Z", "Redo"]]],
  ["The model", [["Double-click", "Fit a part, or everything from empty space"], ["⌥1 to ⌥9", "Saved views"], ["Two fingers", "Turn the view on a trackpad"], ["⇧ two fingers", "Slide the view"], ["Pinch", "Zoom"], ["Drag the cube", "Turn the view"]]],
  ["Parts", [["⇧-click", "Choose more than one"], ["⌘A", "Choose all"], ["Numbers while dragging", "An exact distance, angle or %, Return keeps it, Esc puts it back"], ["Arrows", "Nudge 1 mm, ⇧ for 10"], ["Page up, down", "Nudge up and down"], ["⌘D", "Duplicate"], ["⌫", "Delete"], ["⇧F10", "Menu for the chosen part"], ["Esc", "Choose nothing"]]],
  ["Design tools", [["/", "Type a command"], ["Return", "Finish a tool, or repeat the last one"], ["⌘Z", "Put the tool away"], ["⇧ and drag", "A box around things: from the left all inside, from the right what it touches"], ["⌥-click", "What is behind"], ["Esc", "One step back"]]],
  ["The script", [["⌘/", "Comment lines out"], ["Tab", "Indent"], ["Esc", "Leave the editor"]]],
  ["Drawing", [["Space, Return", "Enter, or repeat the last command"], ["F3", "Catch corners and centres"], ["F8", "Right angles only"], ["⌘0", "Zoom to everything"], ["⌥ and drag", "Move the sheet"]]],
];
const MOUSE: Record<string, string> = { turn: "Turn the view", slide: "Slide the view", zoom: "Zoom" };
const named = (id: string) => (id === "SEARCH" ? "Search everything" : [...TOOLS, ...LOOKS].find((t) => t.id === id)?.label ?? id);
/** All keys, to look up and to change, and those of the program a person comes from. */
export function Shortcuts({ open, onOpenChange }: { open: boolean; onOpenChange: (o: boolean) => void }) {
  const [own, setOwn] = useState<Changed>(load), [on, setOn] = useState<string | null>(null), [bad, setBad] = useState<string | null>(null), [q, setQ] = useState("");
  const { from, wheel } = useGuide(), p = presetOf(from), find = useRef<HTMLInputElement>(null);
  useEffect(() => { if (open) setOwn(load()); else { setOn(null); setBad(null); setQ(""); } }, [open]);
  useEffect(() => setOwn(load()), [from]);
  const put = (o: Changed) => { store(o); setOwn(o); };
  const fits = (...l: string[]) => q.toLowerCase().split(/\s+/).every((w) => l.join(" ").toLowerCase().includes(w));
  const rows: [string, [string, string][]][] = [
    ...(Object.keys(p.quick).length ? [[`As in ${p.name}`, Object.entries(p.quick).map(([k, id]) => [sign(k), named(id)] as [string, string])] as [string, [string, string][]]] : []),
    ["The mouse", [["Left drag", "Turn the view"], ...([["Middle drag", "middle", 0], ["⇧ middle drag", "middle", 1], ["⌘ or ⌃ middle drag", "middle", 2], ["Right drag", "right", 0], ["⇧ right drag", "right", 1]] as const).map(([k, b, i]) => [k, MOUSE[p.mouse[b][i]]] as [string, string]), ["Right-click", "Menu for what is under it"], ["Wheel", "Zoom to the pointer"]]],
    ...KEYS,
    ["Tools, typed in the command box", TOOLS.map((t) => [t.short[0] ?? t.id, t.label] as [string, string])],
  ];
  const shown = rows.map(([t, l]) => ({ t, own: OWN.filter((k) => k.group === t && fits(k.label, keyOf(k.id, own), t)), rows: l.filter(([k, x]) => fits(k, x, t)) })).filter((s) => s.own.length || s.rows.length);
  return (
    <Dialog open={open} onOpenChange={onOpenChange} title="Keys and mouse" size="lg" initialFocus={find} description="Click a key with a border to give it another. Press ? over any control to see what it does."
      footer={Object.keys(own).length || from !== "tessel" ? <button className="link quiet" onClick={() => { takeOver("tessel"); put({}); setBad(null); }}>Back to Tessel’s own keys</button> : undefined}>
      <div className="keys-top">
        <input ref={find} className="find" type="search" placeholder="Find a key or what it does" aria-label="Find a key or what it does" value={q} onChange={(e) => setQ(e.target.value)} />
        <Select label="Keys and mouse like" size="sm" value={from} onChange={(v) => { takeOver(v as From); setBad(null); }} options={PRESETS.map((x) => ({ value: x.id, label: x.name }))} />
        <p className="note">{p.about}</p>
        <Switch size="sm" label="Turn the wheel the other way to zoom" checked={wheel} onChange={(e) => guide.set({ wheel: e.target.checked })} />
      </div>
      {bad && <p className="note" data-bad role="alert">{bad}</p>}
      {!shown.length && <p className="note" role="status">No key does “{q}”. ⌘K finds everything, also what has no key.</p>}
      <div className="keys">{shown.map((s) => <section key={s.t}><h3>{s.t}</h3><dl>
        {s.own.map((k) => <div key={k.id}><dt>{k.label}</dt><dd><button className="key-own" data-changed={own[k.id] !== undefined ? "" : undefined} aria-label={`${k.label}: ${keyOf(k.id, own).toUpperCase() || "no key"}. Change it`}
          onClick={() => { setOn(on === k.id ? null : k.id); setBad(null); }} onBlur={() => setOn(null)}
          onKeyDown={(e) => {
            if (on !== k.id || e.metaKey || e.ctrlKey || e.altKey || e.key === "Tab" || e.key === "Shift") return;
            e.preventDefault(); e.stopPropagation(); setOn(null);
            if (e.key === "Escape") return;
            const r = change(k.id, e.key, own);
            if ("why" in r) setBad(r.why); else { put(r.own); setBad(null); }
          }}>{on === k.id ? "Press a key" : keyOf(k.id, own).toUpperCase() || "None"}</button></dd></div>)}
        {s.rows.map(([k, l]) => <div key={`${k}${l}`}><dt>{keysOf(l)}</dt><dd><kbd>{keysOf(k)}</kbd></dd></div>)}</dl></section>)}</div>
    </Dialog>
  );
}
