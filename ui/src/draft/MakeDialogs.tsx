/** Making a whole drawing, and the title block with its logo and templates. */
import { useRef, useState } from "react";
import { Button } from "@/components/ui/button";
import { Dialog } from "@/components/ui/dialog";
import { IconButton } from "@/components/ui/icon-button";
import { SegmentedControl } from "@/components/ui/segmented-control";
import { Select } from "@/components/ui/select";
import { Switch } from "@/components/ui/switch";
import { Icons } from "@/components/icons";
import { keep, recall } from "@/lib/api";
import { Txt } from "./Side";
import { type Engine, type Unit } from "./commands.ts";
import { usual } from "./plan.ts";
import { resize, setSheet } from "./more.ts";
import { FIELDS, PAPERS, sayScale, valueOf } from "./sheet.ts";
import { stdOf } from "./tables.ts";
import { saveTemplate, titleSymbols, useTemplate, type Logo, type Store, type Template } from "./template.ts";

const KEY = "draft-templates";
/** Templates stay on this computer. */
export const store: Store = { all: () => recall<Template[]>(KEY, []), put: (l) => { try { keep(KEY, l); } catch { throw new Error("There is no room left to keep templates. Delete one, or use a smaller logo."); } } };

type Way = "auto" | "baseline" | "chain" | "ordinate";
export function MakeDialog({ engine, open, onClose, onGo }: { engine: Engine; open: boolean; onClose: () => void; onGo: () => void }) {
  const doc = engine.doc, std = stdOf(doc), empty = !doc.ents.length, [paper, setPaper] = useState(""), [scale, setScale] = useState("0"), [way, setWay] = useState<Way>("auto"), inch = doc.units.unit === "in" || doc.units.unit === "ft";
  const change = (p: Partial<typeof std>) => engine.change(() => { engine.doc = { ...engine.doc, std: { ...std, ...p } }; });
  const unit = (u: Unit) => engine.change(() => { engine.doc = { ...engine.doc, units: { ...engine.doc.units, unit: u, prec: u === "in" ? 3 : 2, kind: "decimal" }, ...(engine.doc.std ? {} : { std: undefined }) }; });
  const go = () => { onClose(); onGo(); engine.start("MAKEDRAWING"); if (paper) { engine.type("PAper"); engine.type(paper); } if (+scale) { engine.type("Scale"); engine.type(scale); } if (way !== "auto") { engine.type("SIzes"); engine.type(way[0].toUpperCase() + way.slice(1)); } engine.type("Make"); };
  return (
    <Dialog open={open} onOpenChange={(o) => !o && onClose()} title="Make a drawing" size="sm" footer={<><Button variant="secondary" onClick={onClose}>Cancel</Button><Button icon={Icons.pen} onClick={go}>Make it</Button></>}>
      <form className="form" onSubmit={(e) => { e.preventDefault(); go(); }}>
        <p className="note">A sheet for each part, with the views and sections it needs, every size, and a title block. It stays joined to the 3D model.</p>
        <div className="pair"><Select label="Paper" value={paper} options={[{ value: "", label: "What fits" }, ...Object.keys(PAPERS).map((x) => ({ value: x, label: x }))]} onChange={setPaper} />
          <Select label="Scale" value={scale} options={[{ value: "0", label: "What fits" }, ...usual(inch).map((s) => ({ value: String(s), label: sayScale(s) }))]} onChange={setScale} /></div>
        <Select label="Sizes" value={way} options={[{ value: "auto", label: "What reads best" }, { value: "baseline", label: "All from one edge" }, { value: "chain", label: "One after the other" }, { value: "ordinate", label: "Distances from zero" }]} onChange={(v) => setWay(v as Way)} />
        <div className="pair"><Select label="Style" value={std.rules} options={[{ value: "iso", label: "ISO" }, { value: "asme", label: "ASME" }]} onChange={(v) => change({ rules: v as "iso" })} />
          <Select label="Views laid out in" value={String(std.angle)} options={[{ value: "1", label: "First angle" }, { value: "3", label: "Third angle" }]} onChange={(v) => change({ angle: v === "3" ? 3 : 1 })} /></div>
        {empty ? <SegmentedControl aria-label="Units" fullWidth value={doc.units.unit === "in" ? "in" : "mm"} options={[{ value: "mm", label: "Millimetres" }, { value: "in", label: "Inches" }]} onChange={(v) => unit(v as Unit)} /> : <p className="note">Sizes in {{ mm: "millimetres", cm: "centimetres", m: "metres", in: "inches", ft: "feet" }[doc.units.unit]}. UNITS changes that.</p>}
        <button type="submit" hidden />
      </form>
    </Dialog>
  );
}

/** Any picture as a JPEG on white, no larger than it prints well. */
async function logoFrom(file: File): Promise<Logo> {
  const url = URL.createObjectURL(file); try {
    const im = new Image(); await new Promise<void>((ok, no) => { im.onload = () => ok(); im.onerror = () => no(new Error("That file is not a picture this app can read. Use PNG, JPEG or SVG.")); im.src = url; });
    const W = im.naturalWidth || 600, H = im.naturalHeight || 200, k = Math.min(W < 300 && /svg/.test(file.type) ? 3 : 1, 900 / Math.max(W, H)), c = document.createElement("canvas"); c.width = Math.max(1, Math.round(W * k)); c.height = Math.max(1, Math.round(H * k)); const g = c.getContext("2d")!; g.fillStyle = "#fff"; g.fillRect(0, 0, c.width, c.height); g.drawImage(im, 0, 0, c.width, c.height);
    return { jpeg: c.toDataURL("image/jpeg", 0.9).split(",")[1], w: c.width, h: c.height };
  } finally { URL.revokeObjectURL(url); }
}
export function TitleDialog({ engine, open, onClose, say }: { engine: Engine; open: boolean; onClose: () => void; say: (t: string, bad?: boolean) => void }) {
  const pick = useRef<HTMLInputElement>(null), [naming, setNaming] = useState(false), [, again] = useState(0), sheet = engine.doc.sheets[Math.max(0, engine.tab)], logo = engine.doc.logo, own = titleSymbols(engine.doc); if (!sheet) return null;
  const list = open ? store.all() : [], tell = (f: () => void) => { try { f(); again((n) => n + 1); } catch (e) { say(e instanceof Error ? e.message : String(e), true); } }, tab = Math.max(0, engine.tab), all = (f: (s: typeof sheet) => typeof sheet) => engine.change(() => { engine.doc = { ...engine.doc, sheets: engine.doc.sheets.map(f) }; });
  return (
    <Dialog open={open} onOpenChange={(o) => !o && onClose()} title="Title block" size="md" footer={<Button onClick={onClose}>Done</Button>}>
      <div className="form">
        <dl className="facts draft-two">{FIELDS.map((f) => <div key={f}><dt>{f}</dt><dd><Txt label={f} value={sheet.title[f] ?? ""} placeholder={sheet.title[f] ? undefined : valueOf(sheet, engine.doc, f) || undefined} onDone={(v) => engine.change(() => setSheet(engine, { title: { ...sheet.title, [f]: v } }, tab))} /></dd></div>)}</dl>
        {engine.doc.sheets.length > 1 && <Button size="sm" variant="secondary" onClick={() => all((s) => ({ ...s, title: { ...s.title, ...Object.fromEntries(["Company", "Drawn by", "Checked by", "Date"].flatMap((f) => (sheet.title[f] ? [[f, sheet.title[f]]] : []))) } }))}>Same company, names and date on every sheet</Button>}
        <div className="draft-logo">
          {logo ? <img alt="Your logo" src={`data:image/jpeg;base64,${logo.jpeg}`} /> : <span className="note">No logo yet</span>}
          <Button size="sm" variant="secondary" onClick={() => pick.current?.click()}>{logo ? "Change logo" : "Choose a logo"}</Button>{logo && <Button size="sm" variant="ghost" onClick={() => engine.change(() => { const { logo: _, ...d } = engine.doc; engine.doc = d; })}>Remove</Button>}
          <input ref={pick} type="file" accept="image/*" hidden aria-label="Logo file" onChange={(e) => { const f = e.target.files?.[0]; e.target.value = ""; if (f) void logoFrom(f).then((l) => engine.change(() => { engine.doc = { ...engine.doc, logo: l }; }), (x: Error) => say(x.message, true)); }} />
        </div>
        {logo && <p className="note">The logo shows on the sheet and in the PDF. A DXF leaves it out.</p>}
        <Select label="Layout" value={sheet.own ?? ""} options={[{ value: "", label: "Standard" }, ...own.map((n) => ({ value: n, label: n }))]} onChange={(v) => engine.change(() => { const was = engine.tab; engine.tab = tab; resize(engine, { own: v || undefined, block: true }); engine.tab = was; })} />
        {!own.length && <p className="note">To use a layout of your own, draw it full size on the Drawing tab, mark the blanks with ATTDEF (TITLE, MATERIAL, WEIGHT, SCALE, SHEET, LOGO), and make it a symbol with BLOCK. It then shows up here.</p>}
        <div className="card-head"><h3>Templates</h3>{naming ? <Txt label="Name of the template" focus value="" placeholder="Name" onDone={(v) => v.trim() && tell(() => { const t = saveTemplate(engine, v); say(`Template ${t.name} saved.`); })} onEnd={() => setNaming(false)} /> : <Button size="sm" variant="secondary" onClick={() => setNaming(true)}>Save this one</Button>}</div>
        {list.length ? <ul className="draft-templates">{list.map((t) => <li key={t.name}><span>{t.name}</span><Switch size="sm" label="For new drawings" checked={!!t.always} onChange={(e) => { const on = e.target.checked; tell(() => store.put(store.all().map(({ always: _, ...x }) => (on && x.name === t.name ? { ...x, always: true } : x)))); }} /><Button size="sm" variant="secondary" onClick={() => engine.change(() => useTemplate(engine, t, tab))}>Use</Button><IconButton size="sm" icon={Icons.trash} label={`Delete ${t.name}`} onClick={() => tell(() => store.put(store.all().filter((x) => x.name !== t.name)))} /></li>)}</ul> : <p className="note">A template keeps the paper, title block, logo and names for your next drawings.</p>}
      </div>
    </Dialog>
  );
}
