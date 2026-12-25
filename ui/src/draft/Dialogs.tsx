/** Printing, and dimension styles. */
import { useState } from "react";
import { Button } from "@/components/ui/button";
import { Dialog } from "@/components/ui/dialog";
import { SegmentedControl } from "@/components/ui/segmented-control";
import { Select } from "@/components/ui/select";
import { Switch } from "@/components/ui/switch";
import { Icons } from "@/components/icons";
import { Num, Txt } from "./Side";
import { amount, type Engine } from "./commands.ts";
import { strangers, writePdf, type Letters, type PlotAs } from "./files.ts";
import * as G from "./geom.ts";
import { STYLE_FIELDS, styleValue } from "./props.ts";
import { PAPERS, SCALES, sayScale } from "./sheet.ts";

export type Print = { what: "all" | "area" | "sheet" | "sheets"; area?: G.Box };
export function PrintDialog({ engine, print, setPrint, onArea, onPdf, say }: { engine: Engine; print: Print | null; setPrint: (p: Print | null) => void; onArea: () => void; onPdf: (pdf: string) => void; say: (t: string, bad?: boolean) => void }) {
  const [paper, setPaper] = useState({ paper: "A4", portrait: false, scale: "0", mono: true }), sheets = engine.doc.sheets, p = print ?? { what: "all" as const }, on = p.what === "sheet" || p.what === "sheets";
  const save = async () => {
    try {
      const o: PlotAs = { ...paper, scale: +paper.scale, title: "Drawing", window: p.what === "area" ? p.area : undefined, sheets: p.what === "sheets" ? sheets.map((_, i) => i) : p.what === "sheet" ? [Math.max(0, engine.tab)] : undefined }, odd = strangers(engine.doc, o);
      const r = writePdf(engine.doc, odd && engine.model ? { ...o, letters: ((await engine.model({ do: "letters", text: odd })) as { letters: Letters }).letters } : o); setPrint(null); onPdf(r.pdf);
    } catch (e) { say(e instanceof Error ? e.message : String(e), true); }
  };
  return (
    <Dialog open={!!print} onOpenChange={(o) => !o && setPrint(null)} title="Print to PDF" size="sm" footer={<><Button variant="secondary" onClick={() => setPrint(null)}>Cancel</Button><Button icon={Icons.save} onClick={() => void save()}>Save PDF</Button></>}>
      <div className="form">
        <Select label="Print" value={p.what} options={[{ value: "all", label: "The whole drawing" }, { value: "area", label: "Part of the drawing" }, ...(sheets.length ? [{ value: "sheet", label: sheets[Math.max(0, engine.tab)].name }, { value: "sheets", label: `All sheets (${sheets.length})` }] : [])]} onChange={(v) => (v === "area" ? onArea() : setPrint({ what: v as Print["what"] }))} />
        {p.what === "area" && <Button size="sm" variant="secondary" onClick={onArea}>Choose the part again</Button>}
        {!on && <>
          <div className="pair"><Select label="Paper" value={paper.paper} options={Object.keys(PAPERS).map((x) => ({ value: x, label: x }))} onChange={(v) => setPaper({ ...paper, paper: v })} />
            <Select label="Scale" value={paper.scale} options={[{ value: "0", label: "Fit the page" }, ...SCALES.map((s) => ({ value: String(s), label: sayScale(s) }))]} onChange={(v) => setPaper({ ...paper, scale: v })} /></div>
          <SegmentedControl aria-label="Direction" value={paper.portrait ? "p" : "l"} onChange={(v) => setPaper({ ...paper, portrait: v === "p" })} options={[{ value: "l", label: "Landscape" }, { value: "p", label: "Portrait" }]} />
        </>}
        <Switch label="Black ink only" checked={paper.mono} onChange={(e) => setPaper({ ...paper, mono: e.target.checked })} />
      </div>
    </Dialog>
  );
}

export function StyleDialog({ engine, open, onClose, say }: { engine: Engine; open: boolean; onClose: () => void; say: (t: string, bad?: boolean) => void }) {
  const [fresh, setFresh] = useState(false), d = engine.doc, s = engine.dimStyle, name = d.dim;
  const set = (k: keyof G.DimStyle, v: string) => { const x = styleValue(k, v); if (x === undefined) return say("That value does not fit.", true); engine.change(() => { engine.doc = { ...engine.doc, dims: { ...engine.doc.dims, [name]: { ...engine.dimStyle, [k]: x } } }; }); };
  const used = name === "Standard" || d.ents.some((e) => (e.t === "dim" || e.t === "leader" || e.t === "sym" || e.t === "table") && (e.style ?? "Standard") === name);
  // A sample at a size that suits the text.
  const u = s.h * s.all || 1, shape = G.drawDim({ t: "dim", kind: "linear", a: [0, 0], b: [u * 16, 0], at: [0, u * 5] }, s), path = (l: G.P[]) => l.map((p, i) => `${i ? "L" : "M"}${p[0]} ${-p[1]}`).join("");
  return (
    <Dialog open={open} onOpenChange={(o) => !o && onClose()} title="Dimension style" size="md" footer={<><Button variant="secondary" disabled={used} onClick={() => engine.change(() => { const { [name]: _, ...rest } = engine.doc.dims; engine.doc = { ...engine.doc, dims: rest, dim: "Standard" }; })}>Delete</Button><Button onClick={onClose}>Done</Button></>}>
      <div className="form">
        <div className="draft-styles"><Select aria-label="Style" value={name} options={Object.keys(d.dims).map((n) => ({ value: n, label: n }))} onChange={(v) => engine.change(() => { engine.doc = { ...engine.doc, dim: v }; })} />
          {fresh ? <Txt label="Name of the new style" focus value="" placeholder="Name" onDone={(v) => { const n = v.trim(); if (!n) return; if (d.dims[n]) return say(`"${n}" exists already.`, true); engine.change(() => { engine.doc = { ...engine.doc, dims: { ...engine.doc.dims, [n]: { ...engine.dimStyle } }, dim: n }; }); }} onEnd={() => setFresh(false)} /> : <Button variant="secondary" onClick={() => setFresh(true)}>New from this</Button>}</div>
        <svg className="draft-sample" viewBox={`${-u * 2} ${-u * 7.5} ${u * 20} ${u * 8.5}`} role="img" aria-label="How it looks"><path d={`M0 0H${u * 16}`} strokeWidth={u * 0.14} />{shape.lines.map((l, i) => <path key={i} d={path(l)} strokeWidth={u * 0.07} />)}{shape.fills.map((l, i) => <path key={i} d={`${path(l)}Z`} fill="currentColor" stroke="none" />)}{shape.text && <text x={shape.text.at[0]} y={-shape.text.at[1]} fontSize={shape.text.h / 0.72} textAnchor="middle" fill="currentColor" stroke="none" transform={`rotate(${(-shape.text.rot * 180) / Math.PI} ${shape.text.at[0]} ${-shape.text.at[1]})`}>{shape.text.text}</text>}</svg>
        <dl className="facts draft-two">
          {STYLE_FIELDS.filter((f) => (f.k !== "up" && f.k !== "low") || s.tol !== "none").map((f) => { const v = s[f.k]; return <div key={f.k}><dt>{f.n}</dt><dd>{f.kind === "list" ? <Select aria-label={f.n} size="sm" className="draft-pick" value={String(v)} options={f.list!.map(([value, label]) => ({ value, label }))} onChange={(x) => set(f.k, x)} /> : f.kind === "yes" ? <Switch aria-label={f.n} size="sm" checked={!!v} onChange={(e) => set(f.k, e.target.checked ? "yes" : "no")} /> : f.kind === "text" ? <Txt label={f.n} value={String(v)} onDone={(x) => set(f.k, x)} /> : <Num label={f.n} value={v as number} parse={(x) => amount(x)} onDone={(n) => set(f.k, String(n))} />}</dd></div>; })}
        </dl>
      </div>
    </Dialog>
  );
}
