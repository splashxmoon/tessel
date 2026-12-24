import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { Dialog } from "@/components/ui/dialog";
import { Kbd } from "@/components/ui/kbd";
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
                <i>{a.icon}</i><span>{a.label}</span>{(a.about || q) && <small>{a.about ?? a.group}</small>}{a.keys && <Kbd keys={a.keys} />}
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
  ["Anywhere", [["⌘K", "Search everything"], ["⌘1 to ⌘4", "Draft, Design, Print, Simulate"], ["⌘B", "Show or hide the agent"], ["⌥⌘B", "Show or hide the side panel"], ["⌘.", "Only the model"], ["⌘J", "Write to the agent"], ["⌘S", "Save"], ["⌘O", "Open"], ["⌘Z", "Undo"], ["⇧⌘Z", "Redo"]]],
  ["The model", [["F", "Fit in view"], ["1, 2, 3", "Front, right, top"], ["4, 5, 6", "Back, left, below"], ["M", "Measure"], ["D", "Show overall sizes"], ["X", "Look inside"], ["O", "Perspective on or off"], ["H", "Hide the chosen part"], ["⇧H", "Show all parts"], ["Double-click", "Fit a part, or everything from empty space"], ["⌥1 to ⌥9", "Saved views"], ["Two fingers", "Turn the view on a trackpad"], ["⇧ two fingers", "Slide the view"], ["Pinch", "Zoom"], ["Drag the cube", "Turn the view"]]],
  ["Parts", [["⇧-click", "Choose more than one"], ["⌘A", "Choose all"], ["G, R, S", "Move, turn, scale handles"], ["Numbers while dragging", "An exact distance, angle or %, Return keeps it, Esc puts it back"], ["Arrows", "Nudge 1 mm, ⇧ for 10"], ["Page up, down", "Nudge up and down"], ["⌘D", "Duplicate"], ["⌫", "Delete"], ["⇧F10", "Menu for the chosen part"], ["Esc", "Choose nothing"]]],
  ["Design tools", [["/", "Type a command"], ["Return", "Finish a tool, or repeat the last one"], ["⌘Z", "Put the tool away"], ["P", "Press or pull a face"], ["E", "Choose edges"], ["C", "Choose pieces of a part"], ["V", "The next piece under the pointer"], ["Esc", "One step back"]]],
  ["The script", [["⌘/", "Comment lines out"], ["Tab", "Indent"], ["Esc", "Leave the editor"]]],
  ["Drawing", [["Space, Return", "Enter, or repeat the last command"], ["F3", "Catch corners and centres"], ["F8", "Right angles only"], ["⌘0", "Zoom to everything"], ["⌥ and drag", "Move the sheet"]]],
];
export function Shortcuts({ open, onOpenChange }: { open: boolean; onOpenChange: (o: boolean) => void }) {
  return (
    <Dialog open={open} onOpenChange={onOpenChange} title="Keyboard shortcuts" size="lg">
      <div className="keys">{KEYS.map(([t, rows]) => <section key={t}><h3>{t}</h3><dl>{rows.map(([k, l]) => <div key={k}><dt>{l}</dt><dd><kbd>{k}</kbd></dd></div>)}</dl></section>)}</div>
    </Dialog>
  );
}
