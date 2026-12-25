import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { Dialog } from "@/components/ui/dialog";
import { Kbd } from "@/components/ui/kbd";
import { change, KEYS as OWN, keyOf, load, store, type Changed } from "@/lib/keys";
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

/** Everything the app can do, a few letters away. */
export function Palette({ open, onClose, actions }: { open: boolean; onClose: () => void; actions: Action[] }) {
  const box = useRef<HTMLDialogElement>(null), list = useRef<HTMLUListElement>(null);
  const [q, setQ] = useState(""), [at, setAt] = useState(0);
  useEffect(() => {
    const d = box.current!;
    if (open && !d.open) { setQ(""); setAt(0); d.showModal(); }
    if (!open && d.open) d.close();
  }, [open]);
  const found = useMemo(() => {
    const words = q.toLowerCase().split(/\s+/).filter(Boolean);
    const score = (a: Action) => {
      const l = a.label.toLowerCase(), all = `${l} ${a.group} ${a.about ?? ""} ${a.words ?? ""}`.toLowerCase();
      if (!words.every((w) => all.includes(w))) return -1;
      return words.reduce((n, w) => n + (l.startsWith(w) ? 4 : l.includes(` ${w}`) ? 3 : l.includes(w) ? 2 : 0), 1);
    };
    const hits = actions.filter((a) => !a.off).map((a, i) => ({ a, i, s: score(a) })).filter((h) => h.s > 0);
    return (words.length ? hits.sort((x, y) => y.s - x.s || x.i - y.i).slice(0, 40) : hits).map((h) => h.a);
  }, [q, actions]);
  useEffect(() => { list.current?.querySelector('[aria-selected="true"]')?.scrollIntoView({ block: "nearest" }); }, [at, found]);
  const run = (a?: Action) => { if (a) { onClose(); a.run(); } };
  return (
    <dialog ref={box} className="palette" aria-label="Search everything" onClose={onClose} onClick={(e) => { if (e.target === box.current) onClose(); }}>
      {open && <>
        <div className="palette-top">{Icons.search}
          <input autoFocus role="combobox" aria-expanded="true" aria-controls="palette-list" aria-activedescendant={found[at] && `palette-${at}`} placeholder="Search actions, sizes, files and examples" value={q} spellCheck={false}
            onChange={(e) => { setQ(e.target.value); setAt(0); }}
            onKeyDown={(e) => {
              if (e.key === "ArrowDown" || e.key === "ArrowUp") { e.preventDefault(); setAt((at + (e.key === "ArrowDown" ? 1 : -1) + found.length) % Math.max(1, found.length)); }
              if (e.key === "Enter") { e.preventDefault(); run(found[at]); }
            }} />
        </div>
        <ul id="palette-list" role="listbox" ref={list}>
          {found.map((a, i) => (
            <li key={`${a.group}${a.label}`} role="presentation">
              {!q && a.group !== found[i - 1]?.group && <h4>{a.group}</h4>}
              <button id={`palette-${i}`} role="option" aria-selected={i === at} tabIndex={-1} onPointerMove={() => i !== at && setAt(i)} onClick={() => run(a)}>
                <i>{a.icon}</i><span>{a.label}</span>{(a.about || q) && <small>{a.about ?? a.group}</small>}{a.keys && (isMac ? <Kbd keys={a.keys} /> : <kbd>{keysOf(a.keys)}</kbd>)}
              </button>
            </li>
          ))}
          {!found.length && <li className="palette-none" role="presentation">Nothing called “{q}”. Ask the agent instead: it can make most things.</li>}
        </ul>
        <footer className="palette-foot" aria-hidden="true"><span><Kbd keys={["up", "down"]} /> Move</span><span><Kbd keys="enter" /> Run</span><span><Kbd keys="esc" /> Close</span></footer>
      </>}
    </dialog>
  );
}

const KEYS: [string, [string, string][]][] = [
  ["Anywhere", [["⌘K", "Search everything"], ["⌘1 to ⌘4", "Draft, Design, Print, Simulate"], ["⌘B", "Show or hide the agent"], ["⌥⌘B", "Show or hide the side panel"], ["⌘.", "Only the model"], ["⌘J", "Write to the agent"], ["⌘S", "Save"], ["⌘O", "Open"], ["⌘N", "New part"], ["⌘Z", "Undo"], ["⇧⌘Z", "Redo"]]],
  ["The model", [["Double-click", "Fit a part, or everything from empty space"], ["⌥1 to ⌥9", "Saved views"], ["Two fingers", "Turn the view on a trackpad"], ["⇧ two fingers", "Slide the view"], ["Pinch", "Zoom"], ["Drag the cube", "Turn the view"]]],
  ["Parts", [["⇧-click", "Choose more than one"], ["⌘A", "Choose all"], ["Numbers while dragging", "An exact distance, angle or %, Return keeps it, Esc puts it back"], ["Arrows", "Nudge 1 mm, ⇧ for 10"], ["Page up, down", "Nudge up and down"], ["⌘D", "Duplicate"], ["⌫", "Delete"], ["⇧F10", "Menu for the chosen part"], ["Esc", "Choose nothing"]]],
  ["Design tools", [["/", "Type a command"], ["Return", "Finish a tool, or repeat the last one"], ["⌘Z", "Put the tool away"], ["⇧ and drag", "A box around things: from the left all inside, from the right what it touches"], ["⌥-click", "What is behind"], ["Esc", "One step back"]]],
  ["The script", [["⌘/", "Comment lines out"], ["Tab", "Indent"], ["Esc", "Leave the editor"]]],
  ["Drawing", [["Space, Return", "Enter, or repeat the last command"], ["F3", "Catch corners and centres"], ["F8", "Right angles only"], ["⌘0", "Zoom to everything"], ["⌥ and drag", "Move the sheet"]]],
];
export function Shortcuts({ open, onOpenChange }: { open: boolean; onOpenChange: (o: boolean) => void }) {
  const [own, setOwn] = useState<Changed>(load), [on, setOn] = useState<string | null>(null), [why, setWhy] = useState<string | null>(null);
  useEffect(() => { if (!open) { setOn(null); setWhy(null); } }, [open]);
  const put = (o: Changed) => { store(o); setOwn(o); };
  return (
    <Dialog open={open} onOpenChange={onOpenChange} title="Keyboard shortcuts" size="lg" description="Click a key with a border to give it another."
      footer={Object.keys(own).length ? <button className="link quiet" onClick={() => { put({}); setWhy(null); }}>Usual keys</button> : undefined}>
      {why && <p className="note" data-bad role="alert">{why}</p>}
      <div className="keys">{KEYS.map(([t, rows]) => <section key={t}><h3>{t}</h3><dl>
        {OWN.filter((k) => k.group === t).map((k) => <div key={k.id}><dt>{k.label}</dt><dd><button className="key-own" data-changed={own[k.id] ? "" : undefined} aria-label={`${k.label}: ${keyOf(k.id, own).toUpperCase()}. Change it`}
          onClick={() => { setOn(on === k.id ? null : k.id); setWhy(null); }} onBlur={() => setOn(null)}
          onKeyDown={(e) => {
            if (on !== k.id || e.metaKey || e.ctrlKey || e.altKey || e.key === "Tab" || e.key === "Shift") return;
            e.preventDefault(); e.stopPropagation(); setOn(null);
            if (e.key === "Escape") return;
            const r = change(k.id, e.key, own);
            if ("why" in r) setWhy(r.why); else { put(r.own); setWhy(null); }
          }}>{on === k.id ? "Press a key" : keyOf(k.id, own).toUpperCase()}</button></dd></div>)}
        {rows.map(([k, l]) => <div key={k}><dt>{keysOf(l)}</dt><dd><kbd>{keysOf(k)}</kbd></dd></div>)}</dl></section>)}</div>
    </Dialog>
  );
}
