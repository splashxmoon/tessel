import { useEffect, useState } from "react";
import { TOOLS } from "@/lib/tools";
import { Button } from "@/components/ui/button";
import { Dialog } from "@/components/ui/dialog";
import { DropdownMenu, type DropdownMenuItem } from "@/components/ui/dropdown-menu";
import { IconButton } from "@/components/ui/icon-button";
import { SegmentedControl } from "@/components/ui/segmented-control";
import { TextField } from "@/components/ui/text-field";
import { Tooltip } from "@/components/ui/tooltip";
import type { ModelInfo, Vec3 } from "@/lib/api";
import { carried, spun } from "@/lib/assemble";
import * as E from "@/lib/edits";
import { within } from "@/lib/pieces";
import type { Handle, Unit, Viewport } from "@/lib/viewport";
import { cap } from "./DesignPanel";
import { Icons } from "./icons";

export const SHAPES = TOOLS.filter((t) => t.group === "Create");
export const COLOURS: [string, string][] = [["#7aa2d6", "Blue"], ["#e9a15f", "Orange"], ["#8fc79a", "Green"], ["#d78fb8", "Pink"], ["#d9c46e", "Yellow"], ["#9a8fe0", "Violet"], ["#c9ccd4", "Light grey"], ["#4a4d57", "Dark grey"]];
const AXES = ["X", "Y", "Z"] as const;
export const toUnit = (mm: number, u: Unit) => (u === "in" ? mm / 25.4 : mm);
export const fromUnit = (n: number, u: Unit) => (u === "in" ? n * 25.4 : n);

type Ctx = {
  script: string; model: ModelInfo | null; sel: number[]; hidden: number[]; locked: boolean;
  view: Viewport | null; unit: Unit;
  /** Writes the new script through the usual build, and chooses these parts by name after. */
  change: (src: string, label: string, pick?: string[]) => void;
  setSel: (l: number[]) => void; setHidden: (l: number[]) => void; setHandle: (h: Handle) => void;
  say: (t: string, bad?: boolean) => void;
  /** Takes a tool in hand. */
  start: (tool: string) => void;
  /** What an assembly adds to the menu of its parts. */
  more?: (list: number[]) => DropdownMenuItem[];
  /** Moves a part that mates hold, as far as they let it. False when none does. */
  moved?: (list: number[], d: Vec3) => boolean;
};
export type Ask = { kind: "rename" | "pattern" | "colour"; list: number[] } | null;

/** Every change a person can make to parts, each one a script edit. */
export function useParts(c: Ctx) {
  const names = c.model?.parts.map((p) => p.name) ?? [];
  const [ask, setAsk] = useState<Ask>(null);
  const said = (i: number) => (names[i] === "Model" || names[i] === "Result" ? "the model" : names[i]);
  const what = (list: number[]) => (list.length === 1 ? said(list[0]) : `${list.length} parts`);
  const mid = (i: number): Vec3 => c.view?.boxOf(i)?.mid ?? [0, 0, 0];
  const busy = () => { if (c.locked) c.say("You are looking at the agent's version. Go back to yours to change it.", true); return c.locked; };

  /** The same edit on each part, one after the other; any refusal stops it all. */
  const each = (list: number[], f: (t: E.Target, i: number) => string, label: string, pick?: string[], mates?: (src: string, t: E.Target, i: number) => string) => {
    if (busy() || !list.length) return;
    let src = c.script;
    for (const i of list) {
      const found = E.locate(src, names, i);
      if (!found.ok) return c.say(found.why, true);
      src = E.rewrite(src, found.target, { expr: f(found.target, i) });
      if (mates) src = mates(src, found.target, i);
    }
    c.change(src, label, pick ?? list.map((i) => names[i]));
  };
  const target = (i: number) => { const f = E.locate(c.script, names, i); return f.ok ? f.target : null; };

  // Mates took a part from where it was made; its own line of the script speaks of that place.
  const from = (i: number) => within(c.model?.extra.free.find((f) => f.part === names[i]));
  const made = (i: number): Vec3 => { const w = from(i), b = w && c.view?.boxOf(i, (x, y, z) => w.p([x, y, z])); return b?.mid ?? mid(i); };
  /** Mates speak of places on the part as it was made, so those go along with it. */
  const shifted = (d: Vec3) => (src: string, _: E.Target, i: number) => { const w = from(i)?.n(d) ?? d; return carried(src, names[i], (p) => p.map((v, k) => v + w[k]) as Vec3); };
  const about = (t: E.Target, i: number, f: (v: Vec3) => Vec3) => { const m = E.pivot(t, made(i)); return (p: Vec3) => f(p.map((v, k) => v - m[k]) as Vec3).map((v, k) => v + m[k]) as Vec3; };
  const move = (list: number[], d: Vec3) => { if (!c.moved?.(list, d)) each(list, (t, i) => E.moved(t.expr, from(i)?.n(d) ?? d), `Moved ${what(list)}`, undefined, shifted(d)); };
  /** Small steps from the keyboard; a run of them is one version. */
  const nudge = (list: number[], d: Vec3) => { if (!c.moved?.(list, d)) each(list, (t, i) => E.moved(t.expr, from(i)?.n(d) ?? d), `Nudged ${what(list)}`, undefined, shifted(d)); };
  const turn = (i: number, r: Vec3) => {
    if (c.model?.extra.free.some((f) => f.part === names[i] && !f.still)) return c.say(`Mates hold ${what([i])}. Turn it with Drag parts, or change one of its mates.`, true);
    each([i], (t) => E.turned(t.expr, r, made(i)), `Turned ${what([i])}`, undefined, (src, t) => carried(src, names[i], about(t, i, (v) => spun(v, r)), (n) => spun(n, r)));
  };
  const scale = (i: number, k: Vec3) => {
    const same = Math.abs(k[0] - k[1]) < 1e-6 && Math.abs(k[1] - k[2]) < 1e-6;
    if (!same && from(i)) return c.say("Mates turned this part, so scale it the same in every direction, or change its sizes.", true);
    each([i], (t) => E.scaled(t.expr, same ? k[0] : k, made(i)), `Scaled ${what([i])}`, undefined, (src, t) => carried(src, names[i], about(t, i, (v) => v.map((x, j) => x * k[j]) as Vec3), (n) => { const w = n.map((x, j) => x / k[j]), l = Math.hypot(...w) || 1; return w.map((x) => x / l) as Vec3; }));
  };
  const recolour = (list: number[], color: string) => {
    if (busy()) return;
    let src = c.script;
    for (const i of list) {
      const f = E.locate(src, names, i);
      if (!f.ok) return c.say(f.why, true);
      src = E.rewrite(src, f.target, { color });
    }
    c.change(src, `Coloured ${what(list)}`, list.map((i) => (names[i] === "Model" ? "model" : names[i])));
  };
  const rename = (i: number, name: string) => {
    const n = name.replace(/["\\]/g, "").trim();
    if (busy() || !n || n === names[i]) return;
    if (names.some((x, j) => j !== i && x.toLowerCase() === n.toLowerCase())) return c.say(`There is already a part called "${n}".`, true);
    const f = E.locate(c.script, names, i);
    if (!f.ok) return c.say(f.why, true);
    c.change(E.rewrite(c.script, f.target, { name: n }), `Renamed ${said(i)} to ${n}`, [n]);
  };
  /** Copies, each beside its original or mirrored across the middle. */
  const copies = (list: number[], how: "copy" | 0 | 1 | 2) => {
    if (busy() || !list.length) return;
    let src = c.script;
    const taken = [...names], made: string[] = [];
    for (const i of list) {
      const b = c.view?.boxOf(i), w = b ? b.hi[0] - b.lo[0] : 20;
      const base = names[i] === "Model" || names[i] === "Result" ? "model" : names[i];
      const name = E.fresh(how === "copy" ? `${base} copy` : `${base} mirrored`, taken);
      const out = E.duplicate(src, names, i, (e) => { const at = from(i)?.stood(e) ?? e; return how === "copy" ? E.moved(at, [Math.ceil(w + 5), 0, 0]) : E.mirrored(at, how); }, name);
      if (out === null) { const f = E.locate(src, names, i); return c.say(f.ok ? "That part cannot be copied." : f.why, true); }
      src = out;
      taken.push(name);
      made.push(name);
    }
    c.change(src, how === "copy" ? `Duplicated ${what(list)}` : `Mirrored ${what(list)} across ${"XYZ"[how]}`, made);
  };
  const pattern = (i: number, how: { row: Vec3 } | { around: true }, n: number) =>
    each([i], (t) => E.patterned(t.expr, how, n), `${"around" in how ? `${n} of ${said(i)} around the middle` : `${n} of ${said(i)} in a row`}`);
  const remove = (list: number[]) => {
    if (busy() || !list.length) return;
    if (list.length >= names.length) return c.say("A model needs at least one part. Hide it instead, or start a new part.", true);
    const found = list.map((i) => E.locate(c.script, names, i));
    const bad = found.find((f) => !f.ok);
    if (bad && !bad.ok) return c.say(bad.why, true);
    let src = c.script;
    // From the end of the script backwards, so that the places of the rest still hold.
    const at = (t: E.Target) => (t.kind === "late" ? 1e9 + t.nth : t.stmt.start);
    for (const t of found.map((f) => (f as { target: E.Target }).target).sort((a, b) => at(b) - at(a))) src = E.remove(src, t);
    c.change(src, `Deleted ${what(list)}`, []);
  };
  const combine = (list: number[], how: E.Combine) => {
    if (busy()) return;
    const r = E.combine(c.script, names, list, how);
    if ("why" in r) return c.say(r.why, true);
    const [a, ...rest] = list.map(said), others = rest.join(" and ");
    c.change(r.src, how === "join" ? `Joined ${a} and ${others}` : how === "cut" ? `Cut ${others} from ${a}` : `Kept where ${a} and ${others} overlap`, [names[list[0]] === "Model" ? "model" : names[list[0]]]);
  };
  /** The menu for parts: the same on a right-click in the view, in the list, and behind the More button. */
  const menu = (list: number[]): DropdownMenuItem[] => {
    const one = list.length === 1, i = list[0], off = c.locked, editable = list.every((j) => target(j));
    const tool = (id: string) => { const t = TOOLS.find((x) => x.id === id)!; return { label: t.label, icon: Icons[t.icon as "box"], onSelect: () => c.start(id) }; };
    return [
      { label: "Move", icon: Icons.move, shortcut: "G", disabled: off || !editable, onSelect: () => c.setHandle("move") },
      { label: "Turn", icon: Icons.turn, shortcut: "R", disabled: off || !editable || !one, onSelect: () => c.setHandle("turn") },
      { label: "Scale", icon: Icons.scale, shortcut: "S", disabled: off || !editable || !one, onSelect: () => c.setHandle("scale") },
      { label: "Duplicate", icon: Icons.copy, shortcut: "⌘D", divider: true, disabled: off || !editable, onSelect: () => copies(list, "copy") },
      { label: "Mirror a copy", icon: Icons.mirror, disabled: off || !editable, submenu: [
        { label: "Left to right, across X", onSelect: () => copies(list, 0) },
        { label: "Front to back, across Y", onSelect: () => copies(list, 1) },
        { label: "Top to bottom, across Z", onSelect: () => copies(list, 2) },
      ] },
      { label: "Arrange", icon: Icons.align, disabled: off || !editable, submenu: ["MOVE", "ROTATE", "SCALE", "MIRROR", "ARRAY", "ARRAYPOLAR", "ARRAYPATH", "ALIGN", ...(one ? [] : ["DISTRIBUTE"]), "DROP"].map(tool) },
      { label: "Change its shape", icon: Icons.round, disabled: off || !editable, submenu: ["PRESSPULL", "FILLET", "CHAMFER", "HOLE", "SHELL", "DRAFT", "RIB", "SLICE"].map(tool) },
      ...(names.length > 1 ? [{ label: "Mate", icon: Icons.mate, shortcut: "J", disabled: off, onSelect: () => c.start("MATE") }] : []),
      ...(c.more?.(list) ?? []),
      { label: "Combine", icon: Icons.join, disabled: off || list.length < 2, description: list.length < 2 ? "⇧-click to choose more" : undefined, submenu: [
        { label: "Join them", icon: Icons.join, onSelect: () => combine(list, "join") },
        { label: `Cut the others from ${list.length ? said(list[0]) : ""}`, icon: Icons.subtract, onSelect: () => combine(list, "cut") },
        { label: "Keep only the overlap", icon: Icons.overlap, onSelect: () => combine(list, "overlap") },
      ] },
      { label: "Rename", icon: Icons.pen, divider: true, disabled: off || !one || !editable, onSelect: () => setAsk({ kind: "rename", list }) },
      { label: "Colour", icon: Icons.drop, disabled: off || !editable, submenu: [
        ...COLOURS.map(([hex, name]) => ({ label: name, icon: <i className="swatch" style={{ background: hex }} />, onSelect: () => recolour(list, hex) })),
        { label: "Other colour", divider: true, onSelect: () => setAsk({ kind: "colour", list }) },
      ] },
      { label: one ? "Hide" : "Hide them", icon: Icons.eyeOff, shortcut: "H", divider: true, onSelect: () => { c.setHidden([...new Set([...c.hidden, ...list])]); c.setSel([]); } },
      ...(names.length > 1 ? [{ label: "Show only these", icon: Icons.eye, onSelect: () => c.setHidden(names.map((_, j) => j).filter((j) => !list.includes(j))) }] : []),
      { label: one ? "Go to it" : "Go to them", icon: Icons.home, shortcut: "F", onSelect: () => c.view?.view("iso", false, i) },
      { label: "Delete", icon: Icons.trash, shortcut: "⌫", danger: true, divider: true, disabled: off || !editable, onSelect: () => remove(list) },
    ];
  };
  const adds = (): DropdownMenuItem[] => SHAPES.map((t) => ({ label: t.label, icon: Icons[t.icon as "box"], disabled: c.locked || !c.model, onSelect: () => c.start(t.id) }));

  return { names, ask, setAsk, move, nudge, turn, scale, recolour, rename, copies, pattern, remove, combine, menu, adds, target, what };
}
export type Parts = ReturnType<typeof useParts>;

/** A menu at the pointer: a right-click in the view or the list. */
export function MenuAt({ at, items, label, onClose }: { at: { x: number; y: number } | null; items: DropdownMenuItem[]; label: string; onClose: () => void }) {
  // Opened a moment after it mounts, so the focus goes onto its first item as with any menu.
  const [on, setOn] = useState(false);
  useEffect(() => { setOn(false); if (!at) return; const f = requestAnimationFrame(() => setOn(true)); return () => cancelAnimationFrame(f); }, [at]);
  if (!at) return null;
  return (
    <div className="menu-at" style={{ left: at.x, top: at.y }}>
      <DropdownMenu aria-label={label} open={on} width={236} items={items} onOpenChange={(o) => !o && onClose()}
        trigger={({ triggerProps }) => <span {...triggerProps} tabIndex={-1} className="menu-at-anchor" />} />
    </div>
  );
}

/** A number typed in place: Enter or leaving it applies, Escape puts it back, arrows step. */
function Field({ axis, value, unit, onSet, disabled }: { axis: string; value: number; unit: string; onSet: (v: number) => void; disabled?: boolean }) {
  const [text, setText] = useState<string | null>(null);
  const shown = text ?? (Math.round(value * 100) / 100).toString();
  const done = () => { const v = parseFloat((text ?? "").replace(",", ".")); setText(null); if (Number.isFinite(v) && Math.abs(v - value) > 1e-9) onSet(v); };
  return (
    <label className="axis-field" data-axis={axis.toLowerCase()}>
      <b>{axis}</b>
      <input value={shown} inputMode="decimal" disabled={disabled} aria-label={`${axis} ${unit}`} spellCheck={false}
        onFocus={(e) => { setText(shown); requestAnimationFrame(() => e.target.select()); }}
        onChange={(e) => setText(e.target.value)} onBlur={done}
        onKeyDown={(e) => {
          if (e.key === "Enter") e.currentTarget.blur();
          if (e.key === "Escape") { setText(null); requestAnimationFrame(() => (e.target as HTMLInputElement).blur()); }
          if (e.key === "ArrowUp" || e.key === "ArrowDown") { e.preventDefault(); onSet(value + (e.key === "ArrowUp" ? 1 : -1) * (e.shiftKey ? 10 : 1)); setText(null); }
        }} />
      <i>{unit}</i>
    </label>
  );
}

/** The chosen parts: what to do with the handles, and the numbers to type. */
export function PartBar({ parts, sel, handle, setHandle, snap, setSnap, unit, drag, view, locked, color }: {
  parts: Parts; sel: number[]; handle: Handle; setHandle: (h: Handle) => void; snap: boolean; setSnap: (s: boolean) => void; unit: Unit;
  /** The handles' value while they are dragged. */
  drag: Vec3 | null; view: Viewport | null; locked: boolean; color: Vec3 | null;
}) {
  const one = sel.length === 1, i = sel[0];
  const editable = sel.every((j) => parts.target(j));
  const boxes = sel.map((j) => view?.boxOf(j)).filter((b) => !!b);
  const lo = [0, 1, 2].map((k) => Math.min(...boxes.map((b) => b.lo[k]))), hi = [0, 1, 2].map((k) => Math.max(...boxes.map((b) => b.hi[k])));
  const mid = lo.map((v, k) => (v + hi[k]) / 2);
  const kind: Handle = one ? handle : "move";
  const u = unit === "in" ? "in" : "mm";
  const mode = kind === "move" ? "Centre" : kind === "turn" ? "Turn by" : "Scale";
  const value = (k: number) => kind === "move" ? toUnit(mid[k] + (drag?.[k] ?? 0), unit) : kind === "turn" ? drag?.[k] ?? 0 : (drag?.[k] ?? 1) * 100;
  const set = (k: number, v: number) => {
    if (kind === "move") { const d: Vec3 = [0, 0, 0]; d[k] = fromUnit(v, unit) - mid[k]; parts.move(sel, d); }
    else if (kind === "turn") { const r: Vec3 = [0, 0, 0]; r[k] = v; parts.turn(i, r); }
    else { if (v <= 0) return; const s: Vec3 = [1, 1, 1]; s[k] = v / 100; parts.scale(i, s); }
  };
  return (
    <div className="float part-bar" role="toolbar" aria-label="Chosen part">
      <div className="part-bar-top">
        <DropdownMenu aria-label="Part" side="top" width={236} items={parts.menu(sel)}
          trigger={({ toggle, triggerProps }) => (
            <button className="part-name" {...triggerProps} onClick={toggle}>
              {one && color && <i className="swatch" style={{ background: `rgb(${color.join(" ")})` }} />}
              <span>{one ? cap(parts.names[i] ?? "") : parts.what(sel)}</span>{Icons.down}
            </button>
          )} />
        {editable && !locked && <>
          <SegmentedControl aria-label="Handles" size="sm" value={kind} onChange={setHandle}
            options={[{ value: "move", label: "Move", icon: Icons.move }, { value: "turn", label: "Turn", icon: Icons.turn, disabled: !one }, { value: "scale", label: "Scale", icon: Icons.scale, disabled: !one }]} />
          <Tooltip content={snap ? "Snapping to 1 mm, 15° and 5%" : "Moving freely"}><IconButton icon={Icons.magnet} label="Snap" size="sm" pressed={snap} onClick={() => setSnap(!snap)} /></Tooltip>
        </>}
      </div>
      {editable && !locked ? (
        <div className="part-bar-fields">
          <span className="part-bar-mode">{mode}</span>
          {AXES.map((a, k) => <Field key={a} axis={a} value={value(k)} unit={kind === "move" ? u : kind === "turn" ? "°" : "%"} onSet={(v) => set(k, v)} />)}
        </div>
      ) : (
        <p className="part-bar-note">{locked ? "This is the agent's version. Go back to yours to change it." : "Change this one in the script or ask the agent."}</p>
      )}
    </div>
  );
}

/** Rename, pattern and colour: the few changes that need a word or a number. */
export function PartDialogs({ parts }: { parts: Parts }) {
  const a = parts.ask, i = a?.list[0] ?? -1, close = () => parts.setAsk(null);
  const [name, setName] = useState(""), [n, setN] = useState("4"), [step, setStep] = useState("20"), [axis, setAxis] = useState<"x" | "y" | "z" | "around">("x");
  const [color, setColor] = useState("#7aa2d6");
  useEffect(() => { if (a?.kind === "rename") setName(parts.names[i] ?? ""); }, [a]); // eslint-disable-line
  const go = () => {
    if (!a) return;
    if (a.kind === "rename") parts.rename(i, name);
    if (a.kind === "colour") parts.recolour(a.list, color);
    if (a.kind === "pattern") {
      const count = Math.round(+n), d = +step;
      if (!(count >= 2 && count <= 200)) return;
      if (axis === "around") parts.pattern(i, { around: true }, count);
      else { const row: Vec3 = [0, 0, 0]; row["xyz".indexOf(axis)] = d; parts.pattern(i, { row }, count); }
    }
    close();
  };
  const title = a?.kind === "rename" ? "Rename the part" : a?.kind === "pattern" ? "Pattern" : "Colour";
  return (
    <Dialog open={!!a} onOpenChange={(o) => !o && close()} title={title} size="sm"
      description={a?.kind === "pattern" ? "Copies of the part, joined into it. Change the count later in the script." : a?.kind === "colour" ? "Shown here and kept in 3MF files." : undefined}
      footer={<><Button variant="secondary" onClick={close}>Cancel</Button><Button onClick={go}>{a?.kind === "rename" ? "Rename" : a?.kind === "pattern" ? "Make copies" : "Use colour"}</Button></>}>
      <form className="form" onSubmit={(e) => { e.preventDefault(); go(); }}>
        {a?.kind === "rename" && <TextField label="Name" value={name} autoFocus onChange={(e) => setName(e.target.value)} />}
        {a?.kind === "colour" && <label className="colour-pick"><input type="color" value={color} onChange={(e) => setColor(e.target.value)} autoFocus /><span>{color}</span></label>}
        {a?.kind === "pattern" && <>
          <SegmentedControl aria-label="Where the copies go" size="sm" fullWidth value={axis} onChange={setAxis}
            options={[{ value: "x", label: "Along X" }, { value: "y", label: "Along Y" }, { value: "z", label: "Up" }, { value: "around", label: "Around" }]} />
          <div className="pair">
            <TextField label="Copies" inputMode="numeric" value={n} autoFocus onChange={(e) => setN(e.target.value)} hint="2 to 200, counting the first" />
            {axis !== "around" ? <TextField label="Spacing" inputMode="decimal" value={step} suffix="mm" onChange={(e) => setStep(e.target.value)} /> : <p className="note">Spread evenly around the vertical axis through the middle of the bed.</p>}
          </div>
        </>}
        <button hidden type="submit" />
      </form>
    </Dialog>
  );
}
