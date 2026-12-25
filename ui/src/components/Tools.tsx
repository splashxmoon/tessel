import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { Button } from "@/components/ui/button";
import { DropdownMenu, type DropdownMenuItem } from "@/components/ui/dropdown-menu";
import { IconButton } from "@/components/ui/icon-button";
import { SegmentedControl } from "@/components/ui/segmented-control";
import { Select } from "@/components/ui/select";
import { Tooltip } from "@/components/ui/tooltip";
import { bin, bytes, call, type ModelInfo } from "@/lib/api";
import { length } from "@/lib/overlay";
import { closest, type Fact, settle } from "@/lib/measure";
import { known, source, type Told, truths } from "@/lib/exact";
import { left, mated, offers } from "@/lib/assemble";
import * as P from "@/lib/pieces";
import { facts, type Spot, type V3 } from "@/lib/spots";
import * as T from "@/lib/tools";
import { sum } from "@/lib/sums";
import { readSvg } from "@/lib/svgfile";
import type { Aim, Handle, Place, Unit, Viewport } from "@/lib/viewport";
import { cap } from "./DesignPanel";
import { Icons } from "./icons";
import { RibbonBar } from "./RibbonBar";
import { fromUnit, toUnit } from "./Parts";

type Host = {
  /** The script as far as it is built, and what comes after it in a rolled-back model. */
  script: string; rest: string; model: ModelInfo | null; rev: number; sel: number[]; hidden: number[]; locked: boolean; on: boolean; view: Viewport | null; unit: Unit; snap: boolean; handle: Handle;
  change: (src: string, label: string, pick?: string[]) => void;
  /** Shows what a script would make without keeping it; tells whether it could. */
  trial: (src: string, done: (error: string | null, made?: ModelInfo) => void) => void;
  /** Back to the model as it is. */
  restore: () => void;
  setSel: (l: number[]) => void; say: (t: string, bad?: boolean) => void;
  /** Commands that belong to the window: views, files, undo. */
  act: (id: string) => void;
  /** Parts are pulled apart for looking: tools other than a mate put them back first. */
  apart: boolean; together: () => void;
};
const AIMS: [Exclude<Aim, "place">, string, string, string][] = [["part", "Parts", "pointer", "Whole parts"], ["piece", "Pieces", "pieces", "The pieces a part is made of, cuts too"], ["face", "Faces", "face", "One face"], ["edge", "Edges", "edge", "One edge and all it runs on into"], ["corner", "Corners", "corner", "One corner, to measure from or build on"]];

/** The Design tab's tools, and what is chosen for them. */
export function useTools(h: Host) {
  const names = useMemo(() => h.model?.parts.map((p) => p.name) ?? [], [h.model]);
  const [aim, setAimState] = useState<Exclude<Aim, "place">>("part");
  const [id, setId] = useState<string | null>(null);
  const [values, setValues] = useState<T.Values>({});
  const [spots, setSpots] = useState<Spot[]>([]);
  const [at, setAt] = useState<Place | null>(null);
  const [state, setState] = useState<{ ok: boolean; text: string } | null>(null);
  const [marks, setMarks] = useState<P.Mark[]>([]);
  const [placed, setPlaced] = useState<P.Placed[]>([]);
  /** What the script's own sizes come to now, for sums in a field. */
  const sizes = useMemo(() => Object.fromEntries(h.model?.extra.worked ?? []), [h.model]);
  /** The chosen piece: its mark, and which of its copies. */
  const [bit, setBit] = useState<{ id: number; nth: number } | null>(null);
  const [wanted, setWanted] = useState(false);
  const [grip, regrip] = useState(0);
  const last = useRef<{ id: string; values: T.Values } | null>(null), tried = useRef(false), hits = useRef<number[]>([]), held = useRef<number | null>(null);
  const tool = id ? T.toolOf(id) : null;

  const chosen = useMemo(() => { if (!bit) return null; const i = placed.findIndex((p, j) => p.id === bit.id && placed.slice(0, j).filter((q) => q.id === bit.id).length === bit.nth), mark = marks.find((m) => m.id === bit.id); return i < 0 || !mark ? null : { i, mark, placed: placed[i] }; }, [bit, placed, marks]);
  const busy = () => { if (h.locked) h.say("You are looking at the agent's version. Go back to yours to change it.", true); return h.locked; };

  // What a click in the view chooses, for the tool in hand.
  const on = !!(chosen || h.sel.length || names.length === 1), also = tool && on ? tool.also?.(values) ?? null : null;
  const mode: Aim = !tool ? aim : tool.aim ? tool.aim(values) : also ? also : tool.need === "face" || tool.need === "edge" || tool.need === "corner" ? tool.need : tool.need === "place" ? "place" : chosen ? "piece" : "part";
  useEffect(() => { h.view?.setAim(h.on ? mode : "part"); }, [h.view, mode, h.on]);
  useEffect(() => { h.view?.showSpots(h.on ? spots : []); }, [h.view, spots, h.on]);
  // A new model has new faces: what was picked on the old one is gone.
  const seen = useRef(h.rev);
  useEffect(() => { if (seen.current !== h.rev) { seen.current = h.rev; setSpots([]); setAt(null); } }, [h.rev]);

  // Where every piece ended up, asked for once someone wants to know.
  const need = h.on && !h.locked && !!h.model && (aim === "piece" || wanted);
  const asked = useRef("");
  useEffect(() => {
    if (!need) return;
    let on = true;
    const src = h.script, all = P.marks(src);
    void (async () => {
      try {
        const list = await call<P.Placed[]>("pieces", { script: P.marked(src, all) + h.rest, ...(h.rest && { upto: bytes(P.marked(src, all)) }) }), data = await bin("pieces");
        if (!on) return;
        asked.current = src;
        h.view?.setPieces(data, list.map((p) => p.part));
        setMarks(all); setPlaced(list);
      } catch (e) { if (on && (e as Error).message !== "superseded") { h.view?.setPieces(null); setMarks(all); setPlaced([]); } }
    })();
    return () => { on = false; };
  }, [need, h.rev, h.script]); // eslint-disable-line
  useEffect(() => { h.view?.showPiece(h.on && chosen ? chosen.i : -1, !!chosen?.placed.cut); }, [h.view, chosen, h.on]);

  const setAim = (a: Exclude<Aim, "place">) => { setAimState(a); setBit(null);
    // A face stays in hand while its partner to measure to is an edge or a corner.
    if (![a, aim].every((x) => x === "face" || x === "edge" || x === "corner")) setSpots([]); if (a !== "part") h.setSel([]); };
  const pickPiece = (i: number) => { const p = placed[i]; setBit(p ? { id: p.id, nth: placed.slice(0, i).filter((q) => q.id === p.id).length } : null); };
  const onPiece = (list: number[]) => {
    const old = chosen ? list.indexOf(chosen.i) : -1;
    // The same place again goes on to what the piece is part of.
    hits.current = list;
    pickPiece(list.length ? list[(old + 1) % list.length] : -1);
    h.setSel([]);
  };
  const cycle = () => { const l = hits.current; if (l.length > 1 && chosen) pickPiece(l[(l.indexOf(chosen.i) + 1) % l.length]); };
  const onSpot = (s: Spot | null, add: boolean) => {
    if (!s) return void (tool || add || setSpots([]));
    // A tool on edges or faces collects them; clicking one again lets it go. To measure, a face goes with an edge or a corner.
    const many = add || !!tool, most = also ? 1 : tool?.most ?? 1000;
    setSpots((l) => (l.some((x) => x.key === s.key) ? l.filter((x) => x.key !== s.key) : many ? [...l.filter((x) => !tool || !!tool.aim || x.kind === s.kind), s].slice(-most) : [s]));
  };
  /** What a box drawn over the view holds. */
  const onBox = (parts: number[], found: Spot[], add: boolean) => {
    if (mode === "part" || mode === "piece") { if (mode === "piece" && !tool) setAim("part"); return h.setSel(add || tool?.need === "parts" ? [...new Set([...h.sel, ...parts])] : parts); }
    if (also || tool?.most) return;
    setSpots((l) => (add || tool ? [...l, ...found.filter((s) => !l.some((x) => x.key === s.key))] : found));
    if (found.length >= 400) h.say("That is a lot at once. The first 400 are chosen.");
  };

  /** Where mates took each part from: tools write points as the part was made. */
  const stood = useMemo(() => names.map((n) => P.within(h.model?.extra.free.find((f) => f.part === n))), [names, h.model]);
  const ctx = (t: T.Tool | null = tool, v: T.Values = values): T.Ctx => {
    const m = h.model, box = m && names.length ? { lo: m.min, hi: m.max, mid: m.min.map((x, k) => (x + m.max[k]) / 2) as V3 } : null;
    const base = chosen ? chosen.placed.part : h.sel[0] ?? 0, frame = (part: number) => (t?.stands ? null : stood[t?.also?.(v) ? base : part] ?? null);
    const told = (s: Spot): Spot => { const w = frame(s.part); if (!w || (chosen && t?.also)) return s; const pts = new Float32Array(s.pts.length); for (let i = 0; i < pts.length; i += 3) pts.set(w.p([s.pts[i], s.pts[i + 1], s.pts[i + 2]]), i); return { ...s, p: w.p(s.p), n: w.n(s.n), pts }; };
    const w = at && v.how !== "new" ? stood[at.part] : null;
    return { src: h.script, names, sel: h.sel, spots: spots.map(told), looks: spots.map((s) => s.n), outs: spots.map((s) => { const o = s.kind === "edge" && s.part >= 0 ? h.view?.wayOf(s) : null; return (o && frame(s.part)?.n(o)) ?? o ?? s.n; }), at: at && w ? { ...at, p: w.p(at.p), n: w.n(at.n) } : at, piece: chosen, all: box, boxOf: (i) => h.view?.boxOf(i) ?? null,
      made: (i) => { const w = stood[i], b = w && h.view?.boxOf(i, (x, y, z) => w.p([x, y, z])); return w && b ? { box: b, in: w } : null; } };
  };
  const missing = (t: T.Tool, v: T.Values = values): string | null =>
    t.ask ? t.ask(ctx(t, v), v)
    // Joined to or cut from a part: which one, when there is more than one.
      : t.need === "place" && v.how && v.how !== "new" && !(at && at.part >= 0) && !h.sel.length && names.length > 1 ? (v.how === "cut" ? "Click the part to cut it from" : "Click the part to join it to")
      : t.need === "face" && t.id !== "SHELL" && !spots.length ? "Click a face" : t.need === "edge" && !spots.length ? "Click one or more edges"
      : t.id === "SHELL" && !spots.length && !h.sel.length && names.length > 1 ? "Click a face to leave open" : t.need === "part" && !h.sel.length && !chosen && names.length > 1 ? "Choose a part"
        : t.need === "parts" && h.sel.length < 2 ? "Choose two or more parts"
          : t.also?.(v) && !spots.length ? (t.id === "MIRROR" ? "Click the face or plane to mirror across" : t.id === "SLICE" ? "Click the face or plane to cut along" : t.also(v) === "edge" ? "Click the edge to follow" : "Click a round face, such as a hole, to go around") : null;

  // Every change of a value or a pick shows at once, and is only kept with Enter.
  useEffect(() => {
    if (!tool) return;
    const t = setTimeout(() => {
      if (missing(tool)) { setState(null); if (tried.current) { tried.current = false; h.restore(); } return; }
      try {
        const r = tool.run(ctx(), values);
        tried.current = true;
        h.trial(r.src, (e, m) => setState(e ? { ok: false, text: plainly(e) } : { ok: true, text: tool.id === "MATE" && m ? left(m.extra.free, r.pick?.[0] ?? "") : "" }));
      } catch (e) { setState({ ok: false, text: (e as Error).message }); }
    }, 60);
    return () => clearTimeout(t);
  }, [id, values, spots, at, h.sel, chosen, h.script]); // eslint-disable-line

  const close = (kept = false) => { if (tried.current && !kept) h.restore(); tried.current = false; held.current = null; from.current = null; setId(null); setSpots([]); setAt(null); setState(null); };
  const commit = (t: T.Tool, v: T.Values) => {
    if (busy()) return;
    const why = missing(t, v);
    if (why) return h.say(`${why}.`, true);
    try {
      const r = t.run(ctx(t, v), v);
      last.current = { id: t.id, values: v };
      close(true);
      h.change(r.src, r.label, r.pick);
      if (t.group !== "Shape" && !chosen) setAimState("part");
    } catch (e) { h.say((e as Error).message, true); }
  };
  const apply = () => { if (tool) commit(tool, values); };
  const start = (name: string, given: T.Values = {}, typed = false) => {
    const t = T.toolOf(name);
    if (!t) return h.act(name);
    if (busy() || !h.model) return;
    if (h.apart && t.id !== "MATE") h.together();
    if (tried.current) { h.restore(); tried.current = false; }
    const v = { ...T.defaults(t), ...recallValues(t), ...given };
    // With nothing to set, it is done at once, or waits until enough is chosen.
    if (!t.fields.length && !missing(t, v)) { setId(null); return commit(t, v); }
    const kind = t.need === "face" || t.need === "edge" || t.need === "corner" ? t.need : null, fits = kind ? spots.every((s) => s.kind === kind) : false;
    if (!fits) setSpots([]); else if (t.most && spots.length > t.most) setSpots(spots.slice(-t.most));
    // Two faces of one part in hand cannot be mated: the first is what it starts from.
    if (fits && t.id === "MATE" && spots.length === 2 && spots[0].part === spots[1].part) setSpots(spots.slice(0, 1));
    if (t.need !== "place") setAt(null);
    if (t.group === "Shape" || t.need === "place") setBit(null);
    setState(null);
    // Typed with its values and nothing left to choose, it is done at once.
    if (typed && Object.keys(given).length && !kind && !missing(t, v)) { setId(null); return commit(t, v); }
    setValues(v);
    setId(t.id);
  };
  const recallValues = (t: T.Tool): T.Values => (last.current?.id === t.id ? { ...Object.fromEntries(Object.entries(last.current.values).filter(([k]) => k[0] !== "=")), ...(t.id === "TEXT" ? {} : { t: undefined }), ...(t.id === "MATE" && { kind: "auto", way: "" }) } as T.Values : {});
  const repeat = () => { if (last.current) start(last.current.id); };
  /** A line from the command box: a command, or numbers for the one in hand. */
  const typed = (line: string): string | null => {
    const s = line.trim();
    if (!s) { if (tool) apply(); else repeat(); return null; }
    if (tool && (/^[-+.\d(]/.test(s) || Object.hasOwn(sizes, s.match(/^\w+/)?.[0] ?? ""))) {
      const p = T.parse(`${tool.id} ${s}`, h.unit === "in" ? 25.4 : 1, sizes);
      if (!p) return "That does not fit this command.";
      setValues((v) => ({ ...v, ...p.values }));
      return null;
    }
    const p = T.parse(s, h.unit === "in" ? 25.4 : 1, sizes);
    if (!p) return T.parse(s.split(/\s/)[0]) ? "Those values do not fit that command." : `There is no command "${s.split(/\s/)[0]}". Type a few letters to see what there is.`;
    if (tool) close();
    start(p.id, p.values, p.given);
    return null;
  };

  // ---- A piece, changed where it is written ----

  const write = (src: string, label: string, keepBit = true) => { if (busy()) return; if (!keepBit) setBit(null); h.change(src, label, []); };
  const carry = (how: Parameters<typeof P.carried>[3], word: string) => { if (chosen) write(P.carried(h.script, chosen.mark, chosen.placed, how), `${word} ${chosen.mark.label.toLowerCase()}`); };
  const pieceItems = (): DropdownMenuItem[] => {
    if (!chosen) return [];
    const m = chosen.mark, name = m.label.toLowerCase(), many = placed.filter((p) => p.id === m.id).length;
    const up = marks.filter((x) => x.start <= m.start && x.end >= m.end && x.id !== m.id).sort((a, b) => b.start - a.start)[0];
    return [
      ...(up ? [{ label: `What it is part of: ${up.label.toLowerCase()}`, icon: Icons.pieces, shortcut: "V", onSelect: () => setBit({ id: up.id, nth: 0 }) }] : []),
      { label: "Copy", icon: Icons.copy, disabled: h.locked, onSelect: () => start("COPY") },
      { label: "Rows", icon: Icons.pattern, disabled: h.locked, onSelect: () => start("ARRAY") },
      ...(m.op ? (["add", "cut", "keep"] as const).filter((r) => r !== m.role).map((r, i) => ({ label: { add: "Join it instead", cut: "Cut it out instead", keep: "Keep only the overlap" }[r], icon: { add: Icons.join, cut: Icons.subtract, keep: Icons.overlap }[r], divider: i === 0, disabled: h.locked, onSelect: () => write(P.setRole(h.script, m, r)!, `Changed how ${name} goes in`) })) : []),
      { label: "Delete", icon: Icons.trash, shortcut: "⌫", danger: true, divider: true, disabled: h.locked, description: many > 1 ? `All ${many} of it` : undefined, onSelect: removePiece },
    ];
  };
  const removePiece = () => { if (chosen) write(P.without(h.script, chosen.mark), `Deleted ${chosen.mark.label.toLowerCase()}`, false); };

  // The arrow that pulls a face, or the handles on a piece.
  const round = tool?.id === "FILLET" || tool?.id === "CHAMFER", face = tool?.id === "PRESSPULL" || tool?.id === "THICKEN" || round ? spots.at(-1) : null, d = Number((round ? values.r : values.d) ?? 0);
  const out = useMemo(() => (face && h.view ? (round ? h.view.wayOf(face) : face.n) : null), [face, round, h.view]);
  const carried = tool?.id === "MOVEFACE" ? spots.at(-1) ?? null : null, by = JSON.stringify(carried ? [values.x, values.y, values.z].map(Number) : 0);
  useEffect(() => {
    const v = h.view;
    if (!v || !h.on || h.locked) return;
    if (h.apart && !tool) return v.setHandles(null, null, h.snap);
    if (face && out) { if (held.current === null) v.setPull(face.p.map((x, k) => x + out[k] * d) as V3, out, h.snap && !round); }
    else if (carried) { if (!from.current) v.setHandles("move", carried.p.map((x, k) => x + (JSON.parse(by) as V3)[k]) as V3, h.snap); }
    else if (tool) v.setHandles(null, null, h.snap);
    else if (chosen) v.setHandles(h.handle, chosen.placed.min.map((x, k) => (x + chosen.placed.max[k]) / 2) as V3, h.snap);
    else if (aim !== "part") v.setHandles(null, null, h.snap);
  }, [h.view, h.on, h.locked, h.rev, h.snap, h.handle, h.apart, face, out, by, d, chosen, tool, aim, grip]); // eslint-disable-line
  const from = useRef<V3 | null>(null);
  /** A handle was dragged. False when it is not one of ours. */
  const onHandle = (kind: Handle, v: V3, done: boolean): boolean => {
    if (kind === "pull") {
      held.current ??= d;
      const to = Math.round((held.current + v[2]) * (round ? 10 : 100)) / (round ? 10 : 100);
      if (done) { held.current = null; regrip((n) => n + 1); }
      setValues((o) => ({ ...o, ...(round ? { r: Math.max(0.1, to) } : { d: to }) }));
      return true;
    }
    if (carried) {
      const f = (from.current ??= JSON.parse(by) as V3), to = f.map((x, k) => Math.round((x + v[k]) * 100) / 100);
      if (done) { from.current = null; regrip((n) => n + 1); }
      setValues((o) => ({ ...o, x: to[0], y: to[1], z: to[2] }));
      return true;
    }
    if (!chosen) return false;
    if (!done) return true;
    const still = kind === "scale" ? v.every((x) => Math.abs(x - 1) < 1e-4) : v.every((x) => Math.abs(x) < 1e-4);
    if (still) setBit({ ...bit! });
    else if (kind === "move") carry({ move: v }, "Moved");
    else if (kind === "turn") carry({ turn: v }, "Turned");
    else carry({ scale: v.every((x) => Math.abs(x - v[0]) < 1e-6) ? v[0] : v }, "Scaled");
    return true;
  };
  /** Escape goes one step back. False when there is nothing left to leave. */
  const escape = () => { if (tool) { close(); return true; } if (spots.length) { setSpots([]); return true; } if (bit) { setBit(null); return true; } if (aim !== "part") { setAim("part"); return true; } return false; };

  // Another tab, or an agent at work, puts the tool down.
  useEffect(() => { if ((!h.on || h.locked) && tool) close(); }, [h.on, h.locked]); // eslint-disable-line

  /** What is chosen, in words an agent can act on. */
  const tell = (): string | null => {
    const line = (i: number) => h.script.slice(0, i).split("\n").length, p3 = (v: V3) => `[${v.map((n) => +n.toFixed(2)).join(", ")}]`;
    if (chosen) return `the piece \`${P.textOf(h.script, chosen.mark).replace(/\s+/g, " ").slice(0, 300)}\` on line ${line(chosen.mark.start)} of the script${chosen.placed.cut ? ", which is cut away" : ""}, in part "${names[chosen.placed.part]}"; it stands from ${p3(chosen.placed.min)} to ${p3(chosen.placed.max)}`;
    if (spots.length) return spots.map((s) => `${s.kind === "face" ? `the ${s.flat ? "flat" : "curved"} face looking to ${p3(s.n)}` : `the ${s.kind}`} at ${p3(s.p)} of ${s.part < 0 ? `the reference "${s.key.slice(1)}"` : `part "${names[s.part]}"`} (${facts([s]).map((f) => `${f.label.toLowerCase()} ${+f.value.toFixed(2)} ${f.unit}`).join(", ")})`).join("; ");
    if (h.sel.length) return h.sel.map((i) => { const b = h.view?.boxOf(i); return `the part "${names[i]}"${b ? `, from ${p3(b.lo)} to ${p3(b.hi)}` : ""}`; }).join("; ");
    return null;
  };
  const label = chosen ? chosen.mark.label : spots.length ? (spots.length > 1 ? `${spots.length} ${spots.every((s) => s.kind === spots[0].kind) ? `${spots[0].kind}s` : "things"}` : spots[0].kind) : h.sel.length === 1 ? names[h.sel[0]] : h.sel.length ? `${h.sel.length} parts` : null;

  return { src: h.script, aim, setAim, tool, values, setValues, spots, at, setAt, state, missing, start, apply, close, typed, repeat, escape, onSpot, onBox, setSpots, choose: (i: number) => h.setSel([i]), onPiece, onHandle, cycle, carry, chosen, marks, placed, pickPiece, pick: (m: P.Mark | null) => { setBit(m && { id: m.id, nth: 0 }); if (m) { h.setSel([]); hits.current = []; } }, pieceItems, removePiece, write, setWanted, tell, label, names, stood, sizes, script: h.script,
    /** Tools, pieces, faces and edges have handles of their own. */
    owns: !!tool || aim !== "part" || !!chosen };
}
export type Tools = ReturnType<typeof useTools>;
/** An error from the script, without where in the script it came from. */
const plainly = (e: string) => cap(e.replace(/Variable not found: (\w+)/, "This part is made before $1 has a value in the script. Move that line further up, or type a number").replace(/^Runtime error: /, "").replace(/ \(line \d+, position \d+\)$/, "").replace(/in call to function .*$/, "").trim());

// ---- The ribbon ----

export function Ribbon({ t, locked }: { t: Tools; locked: boolean }) {
  const groups: T.Group[] = ["Create", "Shape", "Combine", "Arrange"], near = (g: T.Group) => T.TOOLS.filter((x) => x.group === g && !x.more), far = (g: T.Group) => T.TOOLS.filter((x) => x.group === g && x.more);
  return (
    <RibbonBar label="Tools" counts={[AIMS.length, ...groups.map((g) => near(g).length + (g === "Create" ? 1 : 0) + (far(g).length ? 1 : 0))]}>
      <div role="group" aria-label="Choose"><div>{AIMS.map(([a, name, icon, about]) => <Tooltip key={a} content={`Choose ${name.toLowerCase()}: ${about.toLowerCase()}`} shortcut={{ part: undefined, piece: "C", face: "A", edge: "E", corner: "K" }[a]}><IconButton icon={Icons[icon as "cube"]} label={`Choose ${name.toLowerCase()}`} size="sm" pressed={!t.tool && t.aim === a} disabled={locked} onClick={() => { if (t.tool) t.close(); t.setAim(a); }} /></Tooltip>)}</div><span>Choose</span></div>
      {groups.map((g) => (
        <div key={g} role="group" aria-label={g}><div>{g === "Create" && <Tooltip content="Sketch: draw on a plane or a flat face" shortcut="SK"><IconButton icon={Icons.pen} label="Sketch" size="sm" disabled={locked} onClick={() => t.start("SKETCH")} /></Tooltip>}{near(g).map((x) => (
          <Tooltip key={x.id} content={`${x.label}: ${x.about.charAt(0).toLowerCase()}${x.about.slice(1)}`} shortcut={x.short[0] ?? x.id}><IconButton icon={Icons[x.icon as "cube"]} label={x.label} size="sm" pressed={t.tool?.id === x.id} disabled={locked} onClick={() => (t.tool?.id === x.id ? t.close() : t.start(x.id))} /></Tooltip>
        ))}{far(g).length > 0 && <DropdownMenu aria-label={`More tools to ${g.toLowerCase()}`} width={250} items={far(g).map((x) => ({ label: x.label, description: x.about, icon: Icons[x.icon as "cube"], onSelect: () => t.start(x.id) }))}
          trigger={({ toggle, triggerProps }) => <Tooltip content={far(g).map((x) => x.label).join(", ")}><IconButton icon={Icons.more} label={`More tools to ${g.toLowerCase()}`} size="sm" pressed={!!t.tool?.more && t.tool.group === g} disabled={locked} {...triggerProps} onClick={toggle} /></Tooltip>} />}</div><span>{g}</span></div>
      ))}
    </RibbonBar>
  );
}

// ---- What the tool in hand wants to know ----

/** A value that applies as it is typed. */
function Value({ f, value, sizes, unit, onSet, onBad, onEnter, first }: { f: Exclude<T.Field, { kind: "choice" | "file" }>; value: number | string; sizes: Record<string, number>; unit: Unit; onSet: (v: number | string, text?: string | null) => void; /** Why what is typed is no value, or nothing when it is one. */ onBad: (why: string | null) => void; onEnter: () => void; first: boolean }) {
  const len = f.kind === "len", show = (v: number | string) => (typeof v === "string" ? v : String(+(len ? toUnit(v, unit) : v).toFixed(3)));
  const [text, setText] = useState(show(value)), [bad, setBad] = useState<string | null>(null), [came, setCame] = useState(false), input = useRef<HTMLInputElement>(null), own = useRef(value);
  useEffect(() => { if (own.current !== value) { own.current = value; setText(show(value)); setBad(null); setCame(false); } }, [value]); // eslint-disable-line
  useEffect(() => setText(show(value)), [unit]); // eslint-disable-line
  useEffect(() => { if (first) requestAnimationFrame(() => { input.current?.focus(); input.current?.select(); }); }, []); // eslint-disable-line
  useEffect(() => { onBad(bad); return () => onBad(null); }, [bad]); // eslint-disable-line
  const put = (s: string) => {
    setText(s);
    if (f.kind === "text") { own.current = s; return onSet(s); }
    const n = Number(s.replace(",", "."));
    if (s.trim() && Number.isFinite(n)) { own.current = len ? fromUnit(n, unit) : n; setBad(null); setCame(false); return onSet(own.current); }
    // Anything else is a sum. While it is half typed, the last value stands.
    try { const r = sum(s, sizes, len && unit === "in" ? 25.4 : 1); own.current = r.v; setBad(null); setCame(true); onSet(r.v, r.text); } catch (e) { setBad((e as Error).message); setCame(false); }
  };
  const nudge = (d: number) => { if (f.kind === "text") return; const n = +((Number(text) || Number(show(value)) || 0) + d).toFixed(3); put(String(f.min !== undefined ? Math.max(f.min, n) : n)); };
  return (
    <label className="axis-field tool-field" data-text={f.kind === "text" || undefined} data-sum={came || !!bad || undefined} data-bad={!!bad || undefined} title={bad ?? undefined}>
      <b>{f.label}</b>
      <input ref={input} value={text} inputMode={f.kind === "text" ? "text" : "decimal"} spellCheck={false} aria-label={f.label} aria-invalid={!!bad || undefined} onFocus={(e) => e.target.select()} onChange={(e) => put(e.target.value)}
        onKeyDown={(e) => { if (e.key === "Enter") { e.preventDefault(); if (!bad) onEnter(); } if (f.kind !== "text" && (e.key === "ArrowUp" || e.key === "ArrowDown")) { e.preventDefault(); nudge((e.key === "ArrowUp" ? 1 : -1) * (e.shiftKey ? 10 : e.altKey ? 0.1 : unit === "in" && len ? 0.05 : 1)); } }} />
      <i>{f.kind === "text" ? "" : came ? `= ${show(value)}` : "hint" in f && f.hint && Number(value) === 0 ? f.hint : len ? unit : f.kind === "angle" ? "°" : f.kind === "percent" ? "%" : ""}</i>
    </label>
  );
}
/** An SVG file, read here and kept in the script as outlines. */
function FileValue({ f, value, name, onSet }: { f: T.Field; value: string; name: string; onSet: (v: string, name: string) => void }) {
  const input = useRef<HTMLInputElement>(null), [why, setWhy] = useState<string | null>(null);
  const read = async (file?: File) => {
    if (!file) return;
    try {
      const d = readSvg(await file.text()), data = JSON.stringify(d.paths);
      if (data.length > 90_000) throw new Error("That picture has too much detail. Simplify its outlines and try again.");
      onSet(`${data}, WIDTH`, file.name);
      setWhy(d.left.length ? `Left out: ${d.left.join(", ")}` : null);
    } catch (e) { setWhy((e as Error).message); }
  };
  return <span className="tool-file"><input ref={input} type="file" accept=".svg,image/svg+xml" hidden onChange={(e) => { void read(e.target.files?.[0]); e.target.value = ""; }} /><Button size="sm" variant="secondary" icon={Icons.open} aria-label={f.label} onClick={() => input.current?.click()}>{value ? name : "Choose an SVG file"}</Button>{why && <small role="status">{why}</small>}</span>;
}

export function ToolBar({ t, unit }: { t: Tools; unit: Unit }) {
  const x = t.tool!;
  const show = x.show?.(t.values) ?? x.fields.map((f) => f.key), list = show.map((k) => x.fields.find((f) => f.key === k)!).filter(Boolean), why = t.missing(x);
  const [wrongs, setWrongs] = useState<Record<string, string | null>>({}), wrong = Object.values(wrongs).find(Boolean) ?? null;
  const firstNumber = list.find((f) => f.kind !== "choice")?.key, options = (f: Extract<T.Field, { kind: "choice" }>) => [...f.options, ...(f.more?.(t.script) ?? [])];
  const set = (k: string, v: number | string, text: string | null = null) => t.setValues((o) => (typeof v === "number" ? T.typed(o, k, { v, text }) : { ...o, [k]: v }));
  const note = why ?? wrong ?? (t.state && (!t.state.ok || t.state.text) ? cap(t.state.text) : x.need === "place" ? (t.at ? "Click elsewhere to move it" : "Click where it goes, or press Enter") : x.id === "FILLET" || x.id === "CHAMFER" ? `${t.spots.length} edge${t.spots.length === 1 ? "" : "s"}. Click more, or drag the arrow` : x.id === "SHELL" ? (t.spots.length ? `${t.spots.length} face${t.spots.length === 1 ? "" : "s"}. Click more, or one again to let it go` : "Closed all round. Click the faces to leave open") : x.id === "PRESSPULL" || x.id === "MOVEFACE" || x.id === "THICKEN" ? "Drag the arrows, or type how far" : x.id === "HOLE" && t.values.many !== "one" ? "Numbers under Leave out count from the hole you clicked" : x.id === "HOLE" ? `${t.spots.length} hole${t.spots.length === 1 ? "" : "s"}. Click more places for more` : x.about);
  // The mates these two places could mean, the likely one first.
  const could = x.id === "MATE" && !why ? offers(t.spots[0], t.spots[1], mated(t.src, t.names[t.spots[0].part] ?? "") && t.spots[0].n.reduce((n, v, k) => n + v * t.spots[1].n[k], 0) > 0.99) : [], now = t.values.kind === "auto" ? could[0]?.id : t.values.kind;
  return (
    <div className="float tool-bar" role="dialog" aria-label={x.label} onKeyDown={(e) => {
      if (e.key === "Escape") { e.stopPropagation(); t.close(); }
      // Enter on a choice keeps the result, as it does in a number.
      if (e.key === "Enter" && (e.target as HTMLElement).closest(".ui-seg")) { e.preventDefault(); e.stopPropagation(); if (!wrong) t.apply(); }
    }}>
      <header><span className="tool-icon">{Icons[x.icon as "cube"]}</span><b>{x.label}</b><p data-bad={(!why && (!!wrong || (t.state && !t.state.ok))) || undefined} role="status">{note}</p>
        <Button size="sm" variant="secondary" onClick={() => t.close()}>Cancel</Button><Button size="sm" disabled={!!why || !!wrong || (!!t.state && !t.state.ok)} onClick={t.apply}>Done</Button></header>
      {could.length > 1 && <div className="offers" role="group" aria-label="Which mate">{could.map((o) => <button key={o.id} aria-pressed={now === o.id} onClick={() => set("kind", o.id)}>{o.label}</button>)}</div>}
      <div className="tool-fields">
        {list.map((f) => f.kind === "choice" ? (
          options(f).length > 4
            ? <Select key={f.key} aria-label={f.label} size="sm" value={String(t.values[f.key])} options={options(f).map(([value, label]) => ({ value, label }))} onChange={(v) => set(f.key, v)} />
            : <SegmentedControl key={f.key} aria-label={f.label} size="sm" value={String(t.values[f.key])} onChange={(v) => set(f.key, v)} options={options(f).map(([value, label]) => ({ value, label }))} />
        ) : f.kind === "file" ? <FileValue key={f.key} f={f} value={String(t.values[f.key] ?? "")} name={String(t.values.fileName ?? "Another file")} onSet={(v, name) => t.setValues((o) => ({ ...o, [f.key]: v, fileName: name }))} />
          : <Value key={`${x.id}${f.key}`} f={f} value={t.values[f.key]} sizes={t.sizes} unit={unit} first={f.key === firstNumber && x.need !== "face" && x.need !== "edge" && x.need !== "corner"} onSet={(v, text) => set(f.key, v, text)} onBad={(w) => setWrongs((o) => ((o[f.key] ?? null) === w ? o : { ...o, [f.key]: w }))} onEnter={() => { if (!wrong) t.apply(); }} />)}
      </div>
    </div>
  );
}

/** What is chosen when it is a face, an edge or a piece, and what can be done with it. */
export function ChosenBar({ t, unit, handle, setHandle, onAsk, drag, view, onCut, model }: { t: Tools; unit: Unit; model: ModelInfo | null; handle: Handle; setHandle: (h: Handle) => void; onAsk: () => void; drag: V3 | null; view: Viewport | null; /** Cuts the view open at the chosen face. */ onCut: () => void }) {
  if (t.chosen) {
    const { mark, placed } = t.chosen, many = t.placed.filter((p) => p.id === mark.id).length, k = handle === "pull" ? "move" : handle;
    const mid = placed.min.map((v, i) => (v + placed.max[i]) / 2);
    return (
      <div className="float part-bar" role="toolbar" aria-label="Chosen piece">
        <div className="part-bar-top">
          <DropdownMenu aria-label="Piece" side="top" width={250} items={t.pieceItems()} trigger={({ toggle, triggerProps }) => <button className="part-name" {...triggerProps} onClick={toggle}><i className="swatch" data-cut={placed.cut || undefined} /><span>{cap(mark.label)}</span>{Icons.down}</button>} />
          <SegmentedControl aria-label="Handles" size="sm" value={k} onChange={setHandle} options={[{ value: "move", label: "Move", icon: Icons.move }, { value: "turn", label: "Turn", icon: Icons.turn }, { value: "scale", label: "Scale", icon: Icons.scale }]} />
          <Tooltip content="Ask the agent about it"><IconButton icon={Icons.spark} label="Ask the agent about it" size="sm" onClick={onAsk} /></Tooltip>
        </div>
        <p className="part-bar-note">{cap([placed.cut ? "Cut away" : null, many > 1 ? `used ${many} times, and a change reaches all of them` : null, `${placed.max.map((v, i) => +toUnit(v - placed.min[i], unit).toFixed(2)).join(" × ")} ${unit}`, `centre ${mid.map((v, i) => +toUnit(v + (k === "move" ? drag?.[i] ?? 0 : 0), unit).toFixed(1)).join(", ")}`].filter(Boolean).join(" · "))}</p>
      </div>
    );
  }
  return <SpotBar t={t} unit={unit} onAsk={onAsk} view={view} onCut={onCut} model={model} />;
}

const DO: Record<Spot["kind"] | "round", [string[], string[]]> = { face: [["PRESSPULL", "HOLE"], ["SHELL", "WRAP", "FILLHOLES", "THICKEN", "DELETEFACE", "MOVEFACE", "DRAFT", "LOFT", "MATE", "PLANE"]], round: [["PRESSPULL", "THREAD"], ["HOLE", "WRAP", "THICKEN", "DELETEFACE", "MOVEFACE", "MATE"]], edge: [["FILLET", "CHAMFER"], ["SWEEP", "AXIS"]], corner: [[], ["RIB"]] };
/** Faces, edges and corners in hand: what they measure, what each one is, and what to do with them. */
function SpotBar({ t, unit, onAsk, view, onCut, model }: { t: Tools; unit: Unit; onAsk: () => void; view: Viewport | null; onCut: () => void; model: ModelInfo | null }) {
  const [open, setOpen] = useState(false), s = t.spots, two = s.length === 2, kind = s.every((x) => x.kind === s[0].kind) ? s[0].kind : null, refs = s.some((x) => x.part < 0);
  const [asked, setAsked] = useState<{ of: Spot[]; told: Told[] } | null>(null), now = asked?.of === s ? asked.told : null;
  // The mesh answers at once, the exact shape as soon as it is made.
  useEffect(() => {
    if (!model || !s.some((x) => model.parts[x.part]?.exact || model.parts[x.part]?.lost)) return;
    let on = true;
    truths(s, model).catch((e) => s.map(() => ({ why: String(e instanceof Error ? e.message : e) }))).then((l) => on && setAsked({ of: s, told: l }));
    return () => { on = false; };
  }, [s, model]);
  const truth = useMemo(() => now?.map(known) ?? [], [now]), told = useMemo(() => facts(s, truth), [s, truth]), from = model ? source(now, s, model) : "";
  useEffect(() => { if (!view) return; const m = two ? closest(s[0], s[1]) : null, c = m && truth[0] && truth[1] ? settle(m.from, m.to, s[0], s[1], truth[0], truth[1]) ?? m : m; view.showGap(c && c.d > 0.005 ? [c.from, c.to] : null); return () => view.showGap(null); }, [s, two, view, truth]);
  useEffect(() => () => view?.lightSpot(null), [view]);
  const say = (f: Fact) => `${f.about ? "about " : ""}${f.unit === "°" ? `${f.value.toFixed(1)}°` : f.unit === "mm²" ? (unit === "in" ? `${(f.value / 645.16).toFixed(3)} in²` : `${f.value.toFixed(1)} mm²`) : length(f.value, unit)}`;
  const go = (id: string) => { const x = T.toolOf(id)!; return { label: x.label, icon: Icons[x.icon as "cube"], onSelect: () => t.start(id) }; };
  const does = kind === "face" && s.every((x) => !x.flat) ? "round" : kind;
  const flat = kind === "face" && s.at(-1)!.flat ? s.at(-1)! : null, names = { face: "Faces", edge: "Edges", corner: "Corners" };
  const what = (x: Spot) => (x.part < 0 ? x.key.slice(1) : x.kind === "face" ? (x.flat ? "Flat face" : "Curved face") : x.kind === "edge" ? "Edge" : "Corner");
  const more: DropdownMenuItem[] = [
    ...(does && !refs ? DO[does][1].map(go) : flat ? [go("MATE")] : []),
    ...(kind === "face" && !refs ? [{ label: "Choose its edges", icon: Icons.edge, divider: true, onSelect: () => { const l = s.flatMap((x) => view?.edgesOf(x) ?? []); t.setAim("edge"); t.setSpots(l); } }] : []),
    ...(flat ? [{ label: "Look straight at it", icon: Icons.eye, divider: refs, onSelect: () => view?.view(flat.n) }, { label: "Cut the view here", icon: Icons.cut, onSelect: onCut }] : []),
    { label: "Choose nothing", divider: true, shortcut: "Esc", onSelect: () => t.setSpots([]) },
  ];
  return (
    <div className="float part-bar" role="toolbar" aria-label={s.length === 1 ? `Chosen ${s[0].kind}` : "Chosen"}>
      <div className="part-bar-top"><dl className="spot-facts">{told.length ? told.map((f) => <div key={f.label}><dt>{f.label}</dt><dd>{say(f)}</dd></div>) : s.length === 1 ? (truth[0]?.at ?? s[0].p).map((v, k) => <div key={k}><dt>{"XYZ"[k]}</dt><dd>{length(v, unit)}</dd></div>) : <div><dt>Chosen</dt><dd>{s.length} {kind ? names[kind].toLowerCase() : "things"}</dd></div>}</dl>
        {does && !refs && DO[does][0].map((id) => { const x = T.toolOf(id)!; return <Button key={id} size="sm" variant="secondary" icon={Icons[x.icon as "cube"]} onClick={() => t.start(id)}>{x.label}</Button>; })}
        <Tooltip content="Ask the agent about it"><IconButton icon={Icons.spark} label="Ask the agent about it" size="sm" onClick={onAsk} /></Tooltip>
        <DropdownMenu aria-label="More to do" side="top" align="end" width={220} items={more} trigger={({ toggle, triggerProps }) => <IconButton icon={Icons.more} label="More to do" size="sm" {...triggerProps} onClick={toggle} />} />
      </div>
      {from && s.length > 1 && <p className="part-bar-note">{from}</p>}
      {s.length === 1 ? <p className="part-bar-note">{from && `${from} `}⇧‑click another to measure between them, or ⇧‑drag a box around many.</p>
        : <button className="picks-head" aria-expanded={open} onClick={() => setOpen(!open)}><i>{Icons.down}</i>{s.length} chosen{s.length === 2 && t.names.length > 1 && s[0].part !== s[1].part && s.every((x) => x.part >= 0) ? `, on ${t.names[s[0].part]} and ${t.names[s[1].part]}` : ""}</button>}
      {open && s.length > 1 && <ul className="picks" aria-label="What is chosen" onPointerLeave={() => view?.lightSpot(null)}>{s.slice(0, 200).map((x, i) => (
        <li key={x.key} onPointerEnter={() => view?.lightSpot(x)}><i>{Icons[x.kind]}</i><span>{what(x)}</span><small>{[t.names.length > 1 && x.part >= 0 ? t.names[x.part] : "", s.length <= 40 && x.part >= 0 ? facts([x], [truth[i] ?? null]).filter((f) => !f.label.startsWith("Radius")).slice(0, 2).map(say).join(", ") : ""].filter(Boolean).join(" · ")}</small>
          <IconButton icon={Icons.close} label={`Let go of ${what(x).toLowerCase()} ${i + 1}`} size="sm" onClick={() => { view?.lightSpot(null); t.setSpots((l) => l.filter((y) => y.key !== x.key)); }} /></li>
      ))}</ul>}
    </div>
  );
}

// ---- The command line ----

export function CommandLine({ t, locked, children }: { t: Tools; locked: boolean; children: ReactNode }) {
  const [text, setText] = useState(""), [on, setOn] = useState(false), [pick, setPick] = useState(0), [why, setWhy] = useState<string | null>(null), back = useRef<string[]>([]), at = useRef(-1);
  const found = useMemo(() => (on ? T.suggest(text) : []), [text, on]);
  const send = (s: string) => { const e = t.typed(s); setWhy(e); if (s.trim()) back.current = [...back.current.filter((x) => x !== s.trim()), s.trim()].slice(-40); at.current = -1; if (!e) setText(""); setPick(0); };
  return (
    <div className="command">
      {found.length > 0 && <ul className="suggest float" role="listbox" aria-label="Commands">{found.map((f, i) => <li key={f.id} role="option" aria-selected={i === pick} onPointerDown={(e) => { e.preventDefault(); setText(""); t.start(f.id); }}><b>{f.label}</b><span>{f.about}</span><kbd>{f.short || f.id}</kbd></li>)}</ul>}
      {why && <div className="float hint" role="alert">{why}</div>}
      <div className="float tools-row">
        <form className="command-box" onSubmit={(e) => { e.preventDefault(); if (found.length && !T.parse(text) && !/\s/.test(text.trim())) { setText(""); setWhy(null); t.start(found[pick].id); } else send(text); }}>
          <Tooltip content="Type a command: BOX 40,30,10, or F for round edges" shortcut="/">
            <input id="command3d" value={text} disabled={locked} placeholder={t.tool ? t.tool.label : "Command"} aria-label="Command" autoComplete="off" autoCorrect="off" autoCapitalize="off" spellCheck={false}
              onFocus={() => setOn(true)} onBlur={() => { setOn(false); setWhy(null); }} onChange={(e) => { setText(e.target.value); setPick(0); setWhy(null); }}
              onKeyDown={(e) => {
                if (e.key === "Escape") { e.stopPropagation(); if (text) setText(""); else { t.escape(); e.currentTarget.blur(); } }
                else if (e.key === "Tab" && found.length) { e.preventDefault(); setText(`${found[pick].id} `); }
                else if (e.key === "ArrowUp" || e.key === "ArrowDown") {
                  e.preventDefault();
                  const d = e.key === "ArrowUp" ? -1 : 1;
                  if (found.length) return setPick((pick + d + found.length) % found.length);
                  const l = back.current, n = at.current < 0 ? l.length : at.current;
                  at.current = Math.max(0, Math.min(l.length, n + d));
                  setText(l[at.current] ?? "");
                }
              }} />
          </Tooltip>
        </form>
        <s />
        {children}
      </div>
    </div>
  );
}
