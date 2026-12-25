import { memo, useMemo, useState } from "react";
import { IconButton } from "@/components/ui/icon-button";
import type { ModelInfo } from "@/lib/api";
import { rowsOf, type Line } from "@/lib/partrows";
import { cap } from "./DesignPanel";
import { Icons } from "./icons";

type Props = { model: ModelInfo; sel: number[]; hidden: number[]; locked: boolean; onPick: (i: number, add: boolean) => void; onChoose: (l: number[]) => void; onHidden: (l: number[]) => void; onHover: (i: number) => void; onRename: (i: number) => void; onRowMenu: (i: number, x: number, y: number) => void };

/** The parts, folded by assembly and by what is the same, so that hundreds stay a short list. */
export function PartsList(p: Props) {
  const { model, sel, hidden } = p, [open, setOpen] = useState<Set<string>>(new Set()), [find, setFind] = useState("");
  const rows = useMemo(() => rowsOf(model.parts, model.extra.kept?.groups ?? [], model.extra.kept?.stock ?? [], find), [model, find]);
  const on = useMemo(() => new Set(sel), [sel]), off = useMemo(() => new Set(hidden), [hidden]);
  const list: { l: Line; deep: number }[] = [], walk = (l: Line[], deep: number) => { for (const x of l) { list.push({ l: x, deep }); if (x.inner && (open.has(x.key) || find || (!deep && x.inner.length > 1 && sel.length === 1 && x.parts.includes(sel[0])))) walk(x.inner, deep + 1); } };
  walk(rows, 0);
  const most = 300;
  return <>
    {model.parts.length > 12 && <input className="find" type="search" placeholder="Find a part" aria-label="Find a part" value={find} onChange={(e) => setFind(e.target.value)} />}
    <ul className="parts" onPointerLeave={() => p.onHover(-1)}>{list.slice(0, most).map(({ l, deep }) => {
      const gone = l.parts.every((i) => off.has(i)), chosen = l.parts.every((i) => on.has(i));
      return <Row key={l.key} l={l} deep={deep} on={chosen} off={gone} open={open.has(l.key)} color={model.parts[l.parts[0]].color} aid={!l.inner && !!model.parts[l.parts[0]].aid}
        onPick={(add) => (l.inner ? p.onChoose(add ? [...new Set([...sel, ...l.parts])] : l.parts) : p.onPick(l.parts[0], add))} onOpen={() => setOpen((o) => { const n = new Set(o); if (!n.delete(l.key)) n.add(l.key); return n; })}
        onHover={() => p.onHover(l.inner ? -1 : l.parts[0])} onRename={() => !p.locked && !l.inner && p.onRename(l.parts[0])}
        onMenu={(x, y) => { if (l.inner && !chosen) p.onChoose(l.parts); requestAnimationFrame(() => p.onRowMenu(l.parts[0], x, y)); }}
        onEye={() => p.onHidden(gone ? hidden.filter((i) => !l.parts.includes(i)) : [...new Set([...hidden, ...l.parts])])} />;
    })}</ul>
    {list.length > most && <p className="note small">{list.length - most} more. Search to find one.</p>}
    {find && !list.length && <p className="note">No part is called that.</p>}
  </>;
}
const Row = memo(function Row({ l, deep, on, off, open, color, aid, onPick, onOpen, onHover, onRename, onMenu, onEye }: { l: Line; deep: number; on: boolean; off: boolean; open: boolean; color: number[]; aid: boolean; onPick: (add: boolean) => void; onOpen: () => void; onHover: () => void; onRename: () => void; onMenu: (x: number, y: number) => void; onEye: () => void }) {
  return (
    <li data-on={on || undefined} data-off={off || undefined} style={deep ? { paddingLeft: deep * 14 } : undefined} onPointerEnter={onHover} onContextMenu={(e) => { e.preventDefault(); onMenu(e.clientX, e.clientY); }}>
      {l.inner && <button className="fold" aria-expanded={open} aria-label={`${open ? "Fold" : "Open"} ${l.name}`} onClick={onOpen}><i>{Icons.down}</i></button>}
      <button className="layer-name" aria-pressed={on} title={l.inner ? "Click to choose all of it" : "Click to choose, ⇧-click to choose more, double-click to rename"} onClick={(e) => onPick(e.shiftKey || e.metaKey)} onDoubleClick={onRename}><i className="swatch" style={{ background: `rgb(${color.join(" ")})` }} /><span>{cap(l.name)}</span>{l.inner ? <small>{l.parts.length}</small> : aid && <small title="Only there to check the fit. It is left out of prints and exports.">not printed</small>}</button>
      <IconButton className="on-hover" icon={Icons.more} label={`More for ${l.name}`} size="sm" aria-haspopup="menu" onClick={(e: React.MouseEvent) => { const b = e.currentTarget.getBoundingClientRect(); onMenu(b.left, b.bottom + 4); }} />
      <IconButton icon={off ? Icons.eyeOff : Icons.eye} label={`${off ? "Show" : "Hide"} ${l.name}`} size="sm" onClick={onEye} />
    </li>
  );
});
