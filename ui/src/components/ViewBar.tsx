import { atWork, SIMS } from "@/lib/sim";
import { useEffect, useRef, useState, type ReactNode } from "react";
import { DropdownMenu, type DropdownMenuItem } from "@/components/ui/dropdown-menu";
import { IconButton } from "@/components/ui/icon-button";
import { SegmentedControl } from "@/components/ui/segmented-control";
import { Tooltip } from "@/components/ui/tooltip";
import type { ChatItem, Poll, Reference, Vec3 } from "@/lib/api";
import { keyOf } from "@/lib/keys";
import { stepWords, waited } from "@/lib/living";
import { length } from "@/lib/overlay";
import type { Axis, Look, Paint, Unit } from "@/lib/viewport";
import { Icons } from "./icons";
import { Slider } from "./Slider";

export type Eyes = { look: Look; flat: boolean; sizes: boolean; measure: boolean; cut: number; axis: Axis; cutting: boolean;
  /** Cut by a face or a plane instead of along an axis: moved off it by `off`, and which side stays. */
  by: { p: Vec3; n: Vec3; name: string; off: number; flip: boolean } | "pick" | null; paint: Paint };
export const LOOKS: [Look, string][] = [["edges", "Shaded with edges"], ["plain", "Shaded"], ["xray", "See-through"], ["wire", "Edges only"]];
export const PAINTS: [Paint, string][] = [["thickness", "Wall thickness"], ["draft", "Draft for a mould"], ["curve", "Curvature"]];
const K = (id: string) => keyOf(id).toUpperCase();

/** How the model is looked at. */
export function ViewBar({ eyes, set, onView, views, adds, frame, refs, across, unit, design }: { refs: Reference[]; /** How large the model is, for how far a cut can go. */ across: number; unit: Unit; design: boolean; eyes: Eyes; set: (e: Partial<Eyes>) => void; onView: (v: "iso" | "front" | "right" | "top") => void; views: DropdownMenuItem[]; adds: DropdownMenuItem[] | null; frame?: (bar: ReactNode) => ReactNode }) {
  const bar = (
    <>
        {adds && <>
          <DropdownMenu aria-label="Add a shape" side="top" width={190} items={adds}
            trigger={({ toggle, triggerProps }) => <Tooltip content="Add a shape"><IconButton icon={Icons.plus} label="Add a shape" size="sm" {...triggerProps} onClick={toggle} /></Tooltip>} />
          <s />
        </>}
        {([["iso", "Fit in view", Icons.home, K("fit")], ["front", "Front", Icons.front, K("front")], ["right", "Right", Icons.right, K("right")], ["top", "Top", Icons.top, K("top")]] as const).map(([v, l, i, k]) => (
          <Tooltip key={v} content={l} shortcut={k}><IconButton icon={i} label={l} size="sm" onClick={() => onView(v)} /></Tooltip>
        ))}
        <DropdownMenu aria-label="Views" side="top" width={210} items={views}
          trigger={({ toggle, triggerProps }) => <Tooltip content="Saved views"><IconButton icon={Icons.camera} label="Saved views" size="sm" {...triggerProps} onClick={toggle} /></Tooltip>} />
        <s />
        <Tooltip content="Measure" shortcut={K("measure")}><IconButton icon={Icons.ruler} label="Measure" size="sm" pressed={eyes.measure} onClick={() => set({ measure: !eyes.measure })} /></Tooltip>
        <Tooltip content="Overall sizes" shortcut={K("sizes")}><IconButton icon={Icons.sizes} label="Overall sizes" size="sm" pressed={eyes.sizes} onClick={() => set({ sizes: !eyes.sizes })} /></Tooltip>
        <Tooltip content="Look inside" shortcut={K("inside")}><IconButton icon={Icons.cut} label="Look inside" size="sm" pressed={eyes.cutting} onClick={() => set({ cutting: !eyes.cutting })} /></Tooltip>
        <DropdownMenu aria-label="Style" side="top" align="end" width={210}
          trigger={({ toggle, triggerProps }) => <Tooltip content="Style"><IconButton icon={Icons.look} label="Style" size="sm" {...triggerProps} onClick={toggle} /></Tooltip>}
          items={[...LOOKS.map(([v, label]) => ({ label, type: "radio" as const, checked: eyes.look === v, onSelect: () => set({ look: v }) })),
            { label: "Perspective", type: "checkbox" as const, divider: true, shortcut: K("flat"), checked: !eyes.flat, onSelect: () => set({ flat: !eyes.flat }) },
            ...(design ? [{ label: "One colour each", type: "radio" as const, divider: true, checked: eyes.paint === "none", onSelect: () => set({ paint: "none" }) }, ...PAINTS.map(([v, label]) => ({ label, type: "radio" as const, checked: eyes.paint === v, onSelect: () => set({ paint: v }) }))] : [])]} />
    </>
  );
  return (
    <>
      {eyes.cutting && (
        <div className="float cutter">
          <SegmentedControl aria-label="Cut along" size="sm" fullWidth value={eyes.by ? "by" : eyes.axis} onChange={(v) => set(v === "by" ? { by: "pick" } : { axis: v as Axis, by: null })} options={[{ value: "y", label: "Front" }, { value: "x", label: "Side" }, { value: "z", label: "Top" }, ...(design ? [{ value: "by", label: "Face" }] : [])]} />
          {!eyes.by ? <Slider label="Depth" unit="%" value={Math.round((1 - eyes.cut) * 100)} min={0} max={95} step={1} onLive={(v) => set({ cut: 1 - v / 100 })} onCommit={(v) => set({ cut: 1 - v / 100 })} />
            : eyes.by === "pick" ? <p className="note small" role="status">Click a flat face to cut by.</p>
              : <CutBy by={eyes.by} set={(by) => set({ by })} across={across} unit={unit} />}
          {eyes.by && refs.some((r) => r.plane) && <div className="cut-refs">{refs.filter((r) => r.plane).map((r) => <button key={r.name} className="link quiet" onClick={() => set({ by: { p: r.p, n: r.n, name: r.name, off: 0, flip: false } })}>{r.name}</button>)}</div>}
        </div>
      )}
      {eyes.measure && <div className="float hint">Click two points. Corners, middles and centres catch the pointer. <button className="link" onClick={() => set({ measure: false })}>Done</button></div>}
      {frame ? frame(bar) : <div className="float tools-row" role="toolbar" aria-label="View">{bar}</div>}
    </>
  );
}

type By = Exclude<Eyes["by"], "pick" | null>;
function CutBy({ by, set, across, unit }: { by: By; set: (b: By) => void; across: number; unit: Unit }) {
  const far = Math.max(1, Math.ceil(across)), k = unit === "in" ? 25.4 : 1;
  return <>
    <Slider label={by.name} unit={unit} value={+(by.off / k).toFixed(3)} min={-Math.ceil(far / k)} max={Math.ceil(far / k)} onLive={(v) => set({ ...by, off: v * k })} onCommit={(v) => set({ ...by, off: v * k })} />
    <button className="link quiet" onClick={() => set({ ...by, flip: !by.flip })}>Show the other side</button>
  </>;
}

/** What the colours on the model mean. */
export function PaintKey({ paint, range, setRange, thinnest, unit, onClose }: { paint: Exclude<Paint, "none">; range: [number, number]; setRange: (r: [number, number]) => void; thinnest: number | null; unit: Unit; onClose: () => void }) {
  const k = unit === "in" ? 25.4 : 1, [lo, hi] = range;
  const field = (label: string, v: number, put: (v: number) => void, of: number, sign: string) => <label key={label}>{label}<input key={v} defaultValue={String(+(v / of).toFixed(3))} inputMode="decimal" aria-label={label} onFocus={(e) => e.target.select()} onBlur={(e) => { const n = parseFloat(e.target.value.replace(",", ".")); if (n > 0) put(n * of); else e.target.value = String(+(v / of).toFixed(3)); }} onKeyDown={(e) => { if (e.key === "Enter") e.currentTarget.blur(); }} /><i>{sign}</i></label>;
  return (
    <div className="float paint-key" role="group" aria-label={PAINTS.find((x) => x[0] === paint)![1]}>
      <header><b>{PAINTS.find((x) => x[0] === paint)![1]}</b><IconButton icon={Icons.close} label="Back to plain colours" size="sm" onClick={onClose} /></header>
      {paint === "draft" ? <ul><li data-c="ok">Comes out, pulled up</li><li data-c="low">Leans less than {lo}°</li><li data-c="no">Faces down: the other half of the mould</li></ul>
        : <><div className="paint-bar" data-turn={paint === "curve" || undefined} /><div className="paint-ends"><span>{paint === "curve" ? "flat" : "0"}</span><span>{paint === "curve" ? `radius ${length(1 / hi, unit)} or less` : `${length(hi, unit)} or more`}</span></div></>}
      <div className="paint-set">
        {paint === "draft" ? field("At least", lo, (v) => setRange([v, hi]), 1, "°") : paint === "curve" ? field("Tightest radius", 1 / hi, (v) => setRange([0, 1 / v]), k, unit) : field("Blue from", hi, (v) => setRange([0, v]), k, unit)}
        {paint === "thickness" && thinnest !== null && <span>Thinnest: about {length(thinnest, unit)}</span>}
      </div>
    </div>
  );
}

/** Step through a sliced print, by hand or as a film. */
export function LayerBar({ layers, layer, height, each, setLayer, pieces, setPieces }: { pieces: boolean; setPieces: (on: boolean) => void; layers: number; layer: number; height: number; each?: [number, number]; setLayer: (n: number) => void }) {
  const [on, setOn] = useState(false), at = useRef(layer);
  at.current = layer;
  useEffect(() => {
    if (!on || pieces) return;
    const step = Math.max(1, Math.round(layers / 160));
    const t = setInterval(() => { const n = Math.min(layers, at.current + step); setLayer(n); if (n >= layers) setOn(false); }, 45);
    return () => clearInterval(t);
  }, [on, layers, pieces]); // eslint-disable-line
  return (
    <div className="float layer-bar" data-pieces={pieces || undefined}>
      <div className="layer-show" role="group" aria-label="Show">
        <button aria-pressed={!pieces} onClick={() => setPieces(false)}>Layers</button>
        <button aria-pressed={pieces} onClick={() => { setOn(false); setPieces(true); }}>Pieces</button>
      </div>
      {!pieces && <>
      <IconButton icon={on ? Icons.pause : Icons.play} label={on ? "Pause" : "Play the print"} size="sm" onClick={() => { if (!on && layer >= layers) setLayer(1); setOn(!on); }} />
      <input type="range" className="range" aria-label="Layer" min={1} max={layers} value={layer} style={{ "--at": `${((layer - 1) / Math.max(1, layers - 1)) * 100}%` } as React.CSSProperties} onChange={(e) => { setOn(false); setLayer(+e.target.value); }} />
      <span>Layer <b>{layer}</b> of {layers}<i>{height.toFixed(2)} mm</i>{each && <i title="About how long this layer takes, and its plastic">{each[0] >= 90 ? `${(each[0] / 60).toFixed(1)} min` : `${Math.round(each[0])} s`}, {each[1].toFixed(2)} g</i>}</span>
      </>}
    </div>
  );
}

const clock = (s: number) => `${Math.floor(s / 60)}:${String(Math.floor(s % 60)).padStart(2, "0")}`;
/** What the agent is doing this moment, over the model it is doing it to. */
export function LiveBar({ poll, name, items, onStop, watching, onWatch, meeting }: { /** How the person's own changes and the agent's come together. */ meeting: string | null; /** The agent's model grows in place of the person's. */ watching: boolean; onWatch: ((on: boolean) => void) | null; poll: Poll; name: string; items: ChatItem[]; onStop: () => void }) {
  const [began] = useState(Date.now), [, tick] = useState(0);
  useEffect(() => { const t = setInterval(() => tick((n) => n + 1), 1000); return () => clearInterval(t); }, []);
  const c = poll.chat, step = items.findLast((i) => i.kind === "step" && i.state === "running");
  const busy = atWork(poll.sims);
  const test = poll.flow.running ? { what: "Running the wind tunnel", at: poll.flow.progress } : poll.stress.running ? { what: "Checking the stress", at: poll.stress.progress } : busy ? { what: SIMS[busy].what, at: poll.sims[busy].progress } : null, drawing = c.kind === "draft" || c.kind === "circuit";
  const what = test ? test.what : c.live ? stepWords(c.live.line) : drawing ? (c.kind === "draft" ? "Drawing" : "Designing the circuit") : step ? step.name! : c.status || "Working";
  const line = test ? `${Math.round(test.at * 100)}%` : c.live ? c.live.line : drawing ? c.sketching.trimEnd().split("\n").at(-1) : step?.summary;
  const long = c.live ? waited(c.live.took) : null;
  return (
    <div className="float live-bar" role="status">
      <span className="live-dot" />
      <div><b>{name} · {what}</b>{line && (test ? <div className="bar"><i style={{ width: line }} /></div> : <code key={line}>{line}</code>)}{meeting && <p className="live-meet">{meeting}</p>}</div>
      {c.live && !test && c.live.steps > 0 && <small title="How many of the steps written so far are on show">{long ? `${long} on ` : ""}step {c.live.step}{c.live.step < c.live.steps ? ` of ${c.live.steps}` : ""}</small>}
      <time>{clock((Date.now() - began) / 1000)}</time>
      {onWatch && <button className="link live-watch" onClick={() => onWatch(!watching)}>{watching ? "Back to my model" : "Watch it build"}</button>}
      <IconButton icon={Icons.stop} label="Stop the agent" size="sm" onClick={onStop} />
    </div>
  );
}
