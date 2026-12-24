import { useEffect, useRef, useState, type ReactNode } from "react";
import { DropdownMenu, type DropdownMenuItem } from "@/components/ui/dropdown-menu";
import { IconButton } from "@/components/ui/icon-button";
import { SegmentedControl } from "@/components/ui/segmented-control";
import { Tooltip } from "@/components/ui/tooltip";
import type { ChatItem, Poll } from "@/lib/api";
import type { Axis, Look } from "@/lib/viewport";
import { Icons } from "./icons";
import { Slider } from "./Slider";

export type Eyes = { look: Look; flat: boolean; sizes: boolean; measure: boolean; cut: number; axis: Axis; cutting: boolean };
export const LOOKS: [Look, string][] = [["edges", "Shaded with edges"], ["plain", "Shaded"], ["xray", "See-through"], ["wire", "Edges only"]];

/** How the model is looked at. */
export function ViewBar({ eyes, set, onView, views, adds, frame }: { eyes: Eyes; set: (e: Partial<Eyes>) => void; onView: (v: "iso" | "front" | "right" | "top") => void; views: DropdownMenuItem[]; adds: DropdownMenuItem[] | null; frame?: (bar: ReactNode) => ReactNode }) {
  const bar = (
    <>
        {adds && <>
          <DropdownMenu aria-label="Add a shape" side="top" width={190} items={adds}
            trigger={({ toggle, triggerProps }) => <Tooltip content="Add a shape"><IconButton icon={Icons.plus} label="Add a shape" size="sm" {...triggerProps} onClick={toggle} /></Tooltip>} />
          <s />
        </>}
        {([["iso", "Fit in view", Icons.home, "F"], ["front", "Front", Icons.front, "1"], ["right", "Right", Icons.right, "2"], ["top", "Top", Icons.top, "3"]] as const).map(([v, l, i, k]) => (
          <Tooltip key={v} content={l} shortcut={k}><IconButton icon={i} label={l} size="sm" onClick={() => onView(v)} /></Tooltip>
        ))}
        <DropdownMenu aria-label="Views" side="top" width={210} items={views}
          trigger={({ toggle, triggerProps }) => <Tooltip content="Saved views"><IconButton icon={Icons.camera} label="Saved views" size="sm" {...triggerProps} onClick={toggle} /></Tooltip>} />
        <s />
        <Tooltip content="Measure" shortcut="M"><IconButton icon={Icons.ruler} label="Measure" size="sm" pressed={eyes.measure} onClick={() => set({ measure: !eyes.measure })} /></Tooltip>
        <Tooltip content="Overall sizes" shortcut="D"><IconButton icon={Icons.sizes} label="Overall sizes" size="sm" pressed={eyes.sizes} onClick={() => set({ sizes: !eyes.sizes })} /></Tooltip>
        <Tooltip content="Look inside" shortcut="X"><IconButton icon={Icons.cut} label="Look inside" size="sm" pressed={eyes.cutting} onClick={() => set({ cutting: !eyes.cutting })} /></Tooltip>
        <DropdownMenu aria-label="Style" side="top" align="end" width={210}
          trigger={({ toggle, triggerProps }) => <Tooltip content="Style"><IconButton icon={Icons.look} label="Style" size="sm" {...triggerProps} onClick={toggle} /></Tooltip>}
          items={[...LOOKS.map(([v, label]) => ({ label, type: "radio" as const, checked: eyes.look === v, onSelect: () => set({ look: v }) })),
            { label: "Perspective", type: "checkbox" as const, divider: true, shortcut: "O", checked: !eyes.flat, onSelect: () => set({ flat: !eyes.flat }) }]} />
    </>
  );
  return (
    <>
      {eyes.cutting && (
        <div className="float cutter">
          <SegmentedControl aria-label="Cut along" size="sm" fullWidth value={eyes.axis} onChange={(axis) => set({ axis })} options={[{ value: "y", label: "Front" }, { value: "x", label: "Side" }, { value: "z", label: "Top" }]} />
          <Slider label="Depth" unit="%" value={Math.round((1 - eyes.cut) * 100)} min={0} max={95} step={1} onLive={(v) => set({ cut: 1 - v / 100 })} onCommit={(v) => set({ cut: 1 - v / 100 })} />
        </div>
      )}
      {eyes.measure && <div className="float hint">Click two points. Corners, middles and centres catch the pointer. <button className="link" onClick={() => set({ measure: false })}>Done</button></div>}
      {frame ? frame(bar) : <div className="float tools-row" role="toolbar" aria-label="View">{bar}</div>}
    </>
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
      <span>Layer <b>{layer}</b> of {layers}<i>{(layer * height).toFixed(2)} mm</i>{each && <i title="About how long this layer takes, and its plastic">{each[0] >= 90 ? `${(each[0] / 60).toFixed(1)} min` : `${Math.round(each[0])} s`}, {each[1].toFixed(2)} g</i>}</span>
      </>}
    </div>
  );
}

const clock = (s: number) => `${Math.floor(s / 60)}:${String(Math.floor(s % 60)).padStart(2, "0")}`;
/** What the agent is doing this moment, over the model it is doing it to. */
export function LiveBar({ poll, name, items, onStop }: { poll: Poll; name: string; items: ChatItem[]; onStop: () => void }) {
  const [began] = useState(Date.now), [, tick] = useState(0);
  useEffect(() => { const t = setInterval(() => tick((n) => n + 1), 1000); return () => clearInterval(t); }, []);
  const c = poll.chat, step = items.findLast((i) => i.kind === "step" && i.state === "running");
  const test = poll.flow.running ? { what: "Running the wind tunnel", at: poll.flow.progress } : poll.stress.running ? { what: "Checking the stress", at: poll.stress.progress } : null, drawing = c.kind === "draft";
  const what = test ? test.what : c.live ? "Building" : drawing ? "Drawing" : step ? step.name! : c.status || "Working";
  const line = test ? `${Math.round(test.at * 100)}%` : c.live ? c.live.line : drawing ? c.sketching.trimEnd().split("\n").at(-1) : step?.summary;
  return (
    <div className="float live-bar" role="status">
      <span className="live-dot" />
      <div><b>{name} · {what}</b>{line && (test ? <div className="bar"><i style={{ width: line }} /></div> : <code key={line}>{line}</code>)}</div>
      {c.live && c.live.row > 0 && <small>line {c.live.row}</small>}
      <time>{clock((Date.now() - began) / 1000)}</time>
      <IconButton icon={Icons.stop} label="Stop the agent" size="sm" onClick={onStop} />
    </div>
  );
}
