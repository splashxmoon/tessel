import { useEffect, useState } from "react";
import { Button } from "@/components/ui/button";
import { IconButton } from "@/components/ui/icon-button";
import { NumberInput } from "@/components/ui/number-input";
import { Select } from "@/components/ui/select";
import { Switch } from "@/components/ui/switch";
import { call, type Machine, type Material, type SliceSettings, type Vec3 } from "@/lib/api";
import type { Bed, Brush } from "@/lib/plate";
import { INKS, type Paint } from "@/lib/plateview";
import { layersFor, without, type Way } from "@/lib/printing";
import { Icons } from "./icons";
import { Section } from "./Section";
import { Slider } from "./Slider";

/** Names and a line about each way to fill the inside, as the core has them. */
export type Pattern = [id: string, label: string, about: string];
const rgb = (c: Vec3) => `rgb(${c.join(" ")})`;
const LINES: Pattern[] = [["lines", "Lines", "Quick, for most things."]];
const picks = (patterns?: Pattern[]) => (patterns ?? LINES).map(([value, label, description]) => ({ value, label, description }));

// ---- Which way up ----

const FOR: Record<Way["picks"][number], string> = { best: "best overall", now: "as it lies now", strong: "strongest", clean: "least support", looks: "best looking" };
const title = (w: Way) => {
  const l = w.picks.filter((p) => p !== "now"), t = l.length === 4 ? "best in every way" : (l.length ? l : w.picks).map((p) => FOR[p]).join(", "); return t.charAt(0).toUpperCase() + t.slice(1);
};

/** Lays a piece the best way up and says why, with the other ways beside it. */
export function Ways({ bed, piece, say }: { bed: Bed; piece: number; say: (t: string, bad?: boolean) => void }) {
  const [open, setOpen] = useState(false), [ways, setWays] = useState<Way[] | null>(null), [busy, setBusy] = useState(false);
  const b = bed.plate?.bodies[piece], key = b?.key ?? "", turn = JSON.stringify(bed.choice(key).turn);
  const get = () => call<Way[]>("print_ways", { ...bed.ask, piece });
  useEffect(() => {
    if (!open || !key) return;
    let off = false;
    get().then((w) => { if (!off) setWays(w); }, (e) => { if (!off) { setWays(null); setOpen(false); say(e.message, true); } });
    return () => { off = true; };
  }, [open, key, turn, bed.plate]); // eslint-disable-line
  const best = async () => {
    setBusy(true);
    try {
      const w = await get();
      if (w[0].picks.includes("now")) say("It already lies the best way up.");
      else bed.put(key, { turn: w[0].turn });
      setOpen(true);
    } catch (e) { say((e as Error).message, true); } finally { setBusy(false); }
  };
  return (
    <>
      <Button size="sm" variant="secondary" loading={busy} onClick={() => void best()}>Best way up</Button>
      <Button size="sm" variant={bed.picking ? "primary" : "secondary"} aria-pressed={bed.picking} onClick={() => bed.setPicking(!bed.picking)}>{bed.picking ? "Click the face" : "Pick a face"}</Button>
      <button className="link quiet fold" aria-expanded={open} onClick={() => setOpen(!open)}><i>{Icons.down}</i>Compare ways up</button>
      {open && (ways ? (
        <ul className="ways">
          {ways.map((w) => (
            <li key={title(w)}><button aria-pressed={w.picks.includes("now")} onClick={() => { if (!w.picks.includes("now")) bed.put(key, { turn: w.turn }); }}>
              <b>{title(w)}</b>{w.picks.includes("now") && w.picks.length > 1 && <small>As it lies now.</small>}{w.why.map((y) => <small key={y}>{y}</small>)}
            </button></li>
          ))}
        </ul>
      ) : <p className="note small wide" role="status">Weighing the ways up…</p>)}
    </>
  );
}

/** One plate at a time, when it takes more than one. */
export function Sheets({ bed }: { bed: Bed }) {
  const n = bed.plate?.sheets ?? [];
  if (n.length < 2) return null;
  const to = (i: number) => bed.setSheet(i);
  return (
    <div className="sheets">
      <IconButton icon={Icons.down} label="Plate before" size="sm" disabled={bed.sheet <= 0} onClick={() => to(bed.sheet - 1)} />
      <p role="status"><b>Plate {bed.sheet + 1} of {n.length}</b><small>{n[bed.sheet] ?? 0} {n[bed.sheet] === 1 ? "piece" : "pieces"}. Slice and print each one.</small></p>
      <IconButton icon={Icons.down} label="Next plate" size="sm" disabled={bed.sheet >= n.length - 1} onClick={() => to(bed.sheet + 1)} />
    </div>
  );
}

// ---- Painted places ----

const BRUSHES: { what: Brush["what"]; label: string; about: string }[] = [
  { what: "prop", label: "Support", about: "Click where a support has to stand under it." },
  { what: "noprop", label: "Block", about: "Click where no support may touch it." },
  { what: "seam", label: "Seam", about: "Click where each layer should start, on a corner or round the back." },
  { what: "inside", label: "Region", about: "Click a place that needs its own infill and walls." },
  { what: "erase", label: "Erase", about: "Click a painted place to take it away." },
];
const NAMES: Record<Paint, [string, string]> = { prop: ["support", "supports"], noprop: ["block", "blocks"], seam: ["seam", "seams"], inside: ["region", "regions"] };
export const painted = (bed: Bed) => (Object.keys(NAMES) as Paint[]).flatMap((k) => { const n = bed.extras.dabs.filter((d) => d.what === k).length; return n ? [`${n} ${NAMES[k][n > 1 ? 1 : 0]}`] : []; });

export function Painting({ bed, s, bambu, patterns }: { bed: Bed; s: SliceSettings; bambu: boolean; patterns?: Pattern[] }) {
  const { brush } = bed, dabs = bed.extras.dabs, kinds = painted(bed);
  const [last, setLast] = useState<Brush>({ what: "prop", r: 5, infill: 60, walls: 5, pattern: "gyroid" });
  const set = (v: Partial<Brush>) => { const b = { ...(brush ?? last), ...v }; setLast(b); bed.setBrush(b); };
  const now = BRUSHES.find((b) => b.what === brush?.what);
  return (
    <Section id="paint" title="Paint on the model" closed summary={kinds.length ? kinds.join(", ") : "Supports, seams and stronger regions by hand"}>
      <div className="brushes" role="group" aria-label="What to paint">
        {BRUSHES.map((b) => <button key={b.what} aria-pressed={brush?.what === b.what} disabled={b.what === "erase" && !dabs.length} onClick={() => (brush?.what === b.what ? bed.setBrush(null) : set({ what: b.what }))}><i style={{ background: INKS[b.what] }} />{b.label}</button>)}
      </div>
      <p className="note small">{now ? `${now.about} Escape stops.` : "Choose one, then click on the pieces. It stays put when you turn or copy them."}</p>
      {brush && brush.what !== "erase" && <Slider label="Size" unit="mm" value={brush.r * 2} min={2} max={60} step={1} onCommit={(v) => set({ r: v / 2 })} />}
      {brush?.what === "inside" && <>
        <Slider label="Infill here" unit="%" value={brush.infill} min={0} max={100} step={5} onCommit={(v) => set({ infill: v })} />
        <Slider label="Walls here" value={brush.walls} min={1} max={12} step={1} onCommit={(v) => set({ walls: v })} />
        <Select label="Pattern here" size="sm" value={brush.pattern} onChange={(v) => set({ pattern: v })} options={picks(patterns)} />
      </>}
      {brush?.what === "noprop" && !s.supports && !dabs.some((d) => d.what === "prop") && <p className="note small">Supports are off, so there is nothing to block yet.</p>}
      {bambu && dabs.some((d) => d.what === "seam") && <p className="note small">Painted seams do not reach a Bambu printer: Bambu's slicer places its own. The other painted places do.</p>}
      {dabs.length > 0 && <div className="row painted"><span className="note small">{kinds.join(", ")}</span>
        <button className="link quiet" onClick={() => bed.setExtras({ dabs: dabs.slice(0, -1) })}>Undo last</button>
        <button className="link quiet" onClick={() => { bed.setExtras({ dabs: [] }); bed.setBrush(null); }}>Clear all</button></div>}
    </Section>
  );
}

// ---- Several filaments ----

/** Each part in its own filament; the first is the material chosen above. */
export function Filaments({ bed, first, machine, materials }: { bed: Bed; first: string; machine: Machine; materials: Material[] }) {
  const e = bed.extras, bodies = bed.plate?.bodies ?? [];
  const parts = [...new Map(bodies.flatMap((b) => b.parts.map((name, i) => [name, b.colors[i]] as const))).entries()];
  const add = () => {
    // The next part of another colour goes into it: most often that is what is wanted.
    const n = e.more.length + 1, seen = new Set(parts.filter(([p]) => (e.tools[p] ?? 0) > 0 || p === parts[0]?.[0]).map(([, c]) => c?.join()));
    const move = parts.filter(([p, c]) => !e.tools[p] && c && !seen.has(c.join()));
    const like = move[0]?.[1]?.join();
    bed.setExtras({ more: [...e.more, first], tools: { ...e.tools, ...Object.fromEntries(move.filter(([, c]) => c.join() === like).map(([p]) => [p, n])) } });
  };
  if (parts.length < 2 && !e.more.length) return null;
  if (!e.more.length) return <button className="link quiet add-link" onClick={add}>{Icons.plus}Print parts in different filaments</button>;
  const names = [first, ...e.more];
  return (
    <div className="filaments">
      <ul>
        {names.map((n, i) => (
          <li key={i}><b>{i + 1}</b>
            {i ? <Select size="sm" aria-label={`Filament ${i + 1}`} value={n} onChange={(v) => bed.setExtras({ more: e.more.map((m, k) => (k === i - 1 ? v : m)) })} options={materials.map((m) => ({ value: m.name, label: m.name }))} /> : <span>{n}<small>chosen above</small></span>}
            {i > 0 && <IconButton icon={Icons.close} size="sm" label={`Take away filament ${i + 1}`} onClick={() => bed.setExtras(without(e, i))} />}
          </li>
        ))}
      </ul>
      {names.length < 8 && <button className="link quiet add-link" onClick={add}>{Icons.plus}Another filament</button>}
      <ul className="which">
        {parts.map(([p, c]) => (
          <li key={p}><span>{c && <i className="swatch" style={{ background: rgb(c) }} />}{p}</span>
            <Select size="sm" aria-label={`Filament for ${p}`} value={String(Math.min(e.tools[p] ?? 0, e.more.length))} onChange={(v) => bed.setExtras({ tools: { ...e.tools, [p]: +v } })} options={names.map((n, i) => ({ value: String(i), label: `${i + 1}  ${n}` }))} />
          </li>
        ))}
      </ul>
      <p className="note small">{machine.bambu || machine.tools > 1 ? "Each change throws some plastic away. Slice to see how much." : "This printer has one filament at a time: it stops at each change and waits for you. Slice to see how often."}</p>
    </div>
  );
}

// ---- Pauses ----

export function Pauses({ bed, bambu, layer, layers, height }: { bed: Bed; bambu: boolean; layer: number; layers: number; height: number }) {
  const list = bed.extras.pauses, [z, setZ] = useState<number | null>(null);
  const top = Math.max(0, ...(bed.plate?.bodies ?? []).map((b) => b.size?.[2] ?? 0));
  const at = z ?? (layers > 1 && layer < layers && !bed.solid ? +height.toFixed(2) : null);
  const good = at !== null && at > 0 && at < top;
  const put = (l: typeof list) => bed.setExtras({ pauses: [...l].sort((a, b) => a.z - b.z) });
  return (
    <Section id="pauses" title="Pauses" closed summary={list.length ? list.map((p) => `${p.z.toFixed(1)} mm`).join(", ") : "Stop to put in a nut or change the colour"}>
      {list.length > 0 && <ul className="pauses">{list.map((p, i) => (
        <li key={i}><b>{p.z.toFixed(2)} mm</b>
          <Select size="sm" aria-label={`What happens at ${p.z.toFixed(2)} mm`} value={p.what} onChange={(v) => put(list.map((q, k) => (k === i ? { ...q, what: v as "pause" } : q)))} options={[{ value: "pause", label: "Pause" }, { value: "filament", label: "Change filament" }]} />
          <IconButton icon={Icons.close} size="sm" label={`Take away the pause at ${p.z.toFixed(2)} mm`} onClick={() => put(list.filter((_, k) => k !== i))} /></li>
      ))}</ul>}
      <div className="add-pause">
        <NumberInput size="sm" aria-label="Height of the pause" unit="mm" min={0} max={Math.max(0.1, top)} step={0.2} placeholder="Height" value={at} onValueChange={setZ} formatOptions={{ maximumFractionDigits: 2 }} />
        <Button size="sm" variant="secondary" disabled={!good || list.some((p) => Math.abs(p.z - at!) < 0.01)} onClick={() => { put([...list, { z: at!, what: "pause" }]); setZ(null); }}>Add a pause</Button>
      </div>
      <p className="note small">{bambu && list.length ? "Pauses do not reach a Bambu printer from here yet. Add them in Bambu Studio, on its layer slider." : layers > 1 ? "Slide through the layers on the bed to pick the height." : "It stops once the layer at that height is done. After slicing you can pick the height on the layers."}</p>
    </Section>
  );
}

// ---- All settings ----

const Setting = ({ about, children }: { about: string; children: React.ReactNode }) => <div>{children}<p className="note small">{about}</p></div>;
const SEAMS = [{ value: "aligned", label: "One line", description: "Hidden in a corner where there is one" }, { value: "back", label: "At the back", description: "Behind the piece as it stands" }, { value: "nearest", label: "Nearest", description: "Quickest, anywhere" }, { value: "random", label: "Scattered", description: "No line, small dots all over" }];

export function Detail({ s, set, machine, patterns }: { s: SliceSettings; set: (v: Partial<SliceSettings>) => void; machine: Machine; patterns?: Pattern[] }) {
  const [thin, thick] = layersFor(machine.nozzle || 0.4), kinds = patterns ?? LINES;
  const sw = (label: string, description: string, k: "adaptive" | "thin" | "ironing" | "support_bed_only") => <Switch label={label} description={description} placement="end" size="sm" checked={s[k]} onChange={(e) => set({ [k]: e.target.checked })} />;
  return (
    <div className="detail">
      <Section id="set-layers" title="Layers and walls" summary={`${s.layer} mm, ${s.walls} ${s.walls === 1 ? "wall" : "walls"}${s.adaptive ? ", varying" : ""}`}>
        <Setting about="Thin layers look smoother, thick ones print faster."><Slider label="Layer height" unit="mm" value={s.layer} min={thin} max={thick} step={0.02} onCommit={(v) => set({ layer: v })} /></Setting>
        <Setting about="0 picks one that sticks well."><Slider label="First layer" unit="mm" value={s.first} min={0} max={thick} step={0.02} onCommit={(v) => set({ first: v })} /></Setting>
        {sw("Vary the layers", "Thin on slopes and curves, thick on upright walls.", "adaptive")}
        <Setting about="Lines around the outside. More walls add more strength than more infill."><Slider label="Walls" value={s.walls} min={1} max={12} step={1} onCommit={(v) => set({ walls: v })} /></Setting>
        {sw("Fill thin walls", "One line where two have no room.", "thin")}
        <Select label="Seam" size="sm" value={s.seam} onChange={(v) => set({ seam: v })} options={SEAMS} />
      </Section>
      <Section id="set-fill" title="Inside, top and bottom" closed summary={`${s.infill}% ${(kinds.find((k) => k[0] === s.pattern)?.[1] ?? s.pattern).toLowerCase()}, ${s.top ?? s.shells} on top, ${s.bottom ?? s.shells} below`}>
        <Setting about="How full the inside is. 15% is plenty for most things, 100% is solid."><Slider label="Infill" unit="%" value={s.infill} min={0} max={100} step={5} onCommit={(v) => set({ infill: v })} /></Setting>
        <Select label="Pattern" size="sm" value={s.pattern} onChange={(v) => set({ pattern: v })} options={picks(patterns)} />
        <Setting about="Solid layers. Too few and the infill shows through."><Slider label="Layers on top" value={s.top ?? s.shells} min={0} max={20} step={1} onCommit={(v) => set({ top: v })} /></Setting>
        <Slider label="Layers underneath" value={s.bottom ?? s.shells} min={0} max={20} step={1} onCommit={(v) => set({ bottom: v })} />
        {sw("Iron the top", "The nozzle smooths flat tops once more. Slow.", "ironing")}
      </Section>
      <Section id="set-props" title="Supports" closed summary={s.supports ? `${s.support_style === "tree" ? "Tree" : "Normal"}, from ${s.support_angle}°` : "Off"}>
        <Select label="Kind" size="sm" value={s.support_style} onChange={(v) => set({ support_style: v })} options={[{ value: "normal", label: "Normal", description: "Straight up. Holds wide, flat overhangs" }, { value: "tree", label: "Tree", description: "Branches. Less plastic, fewer marks" }]} />
        <Setting about="How far a wall may lean before it gets a support. 0° is upright, 90° is flat."><Slider label="Lean it can hold" unit="°" value={s.support_angle} min={20} max={80} step={5} onCommit={(v) => set({ support_angle: v })} /></Setting>
        <Setting about="Gaps up to this long are crossed in the air."><Slider label="Longest bridge" unit="mm" value={s.bridge} min={0} max={60} step={1} onCommit={(v) => set({ bridge: v })} /></Setting>
        {sw("Only from the bed", "Never stand one on the model itself.", "support_bed_only")}
      </Section>
      <Section id="set-hold" title="Holding on to the bed" closed summary={s.raft ? `Raft of ${s.raft} layers` : s.brim ? `Brim, ${s.brim_width} mm` : "Nothing extra"}>
        <Setting about="How far the brim reaches, while it is on."><Slider label="Brim width" unit="mm" value={s.brim_width} min={1} max={20} step={1} onCommit={(v) => set({ brim_width: v })} /></Setting>
        <Setting about="A thick mat under everything, for a bed that is not flat. 0 is none."><Slider label="Raft layers" value={s.raft} min={0} max={8} step={1} onCommit={(v) => set({ raft: v })} /></Setting>
        <Setting about="Draws the first layer in where it squashes outwards."><Slider label="Trim the foot" unit="mm" value={s.foot} min={0} max={0.5} step={0.05} onCommit={(v) => set({ foot: v })} /></Setting>
      </Section>
      <Section id="set-size" title="Size, flow and speed" closed summary={[s.xy ? `${s.xy > 0 ? "+" : ""}${s.xy} mm` : "", `${Math.round(s.flow * 100)}% plastic`, machine.bambu ? "" : s.speed ? `${s.speed} mm/s` : "printer's own speed"].filter(Boolean).join(", ")}>
        <Setting about="Moves every outline out, or in below 0. For holes that come out tight."><Slider label="Outline" unit="mm" value={s.xy} min={-0.5} max={0.5} step={0.01} onCommit={(v) => set({ xy: v })} /></Setting>
        <Setting about="A flow test finds this for you."><Slider label="Plastic" unit="%" value={Math.round(s.flow * 100)} min={80} max={120} step={1} onCommit={(v) => set({ flow: v / 100 })} /></Setting>
        {!machine.bambu && <Setting about={s.speed ? "Outer walls go at half this speed." : `0 is the printer's own pace, ${machine.speed} mm/s. Outer walls go at half that.`}><Slider label="Speed" unit="mm/s" value={s.speed} min={0} max={Math.max(300, machine.speed)} step={10} onCommit={(v) => set({ speed: v })} /></Setting>}
      </Section>
    </div>
  );
}
