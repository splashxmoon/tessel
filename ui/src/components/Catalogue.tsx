import { useEffect, useMemo, useRef, useState } from "react";
import { Button } from "@/components/ui/button";
import { IconButton } from "@/components/ui/icon-button";
import { SegmentedControl } from "@/components/ui/segmented-control";
import { Select } from "@/components/ui/select";
import { Switch } from "@/components/ui/switch";
import { call, keep, recall, type ModelInfo, type Vec3 } from "@/lib/api";
import * as A from "@/lib/assemble";
import { found, type Family } from "@/lib/finding";
import type { Spot } from "@/lib/spots";
import { cap } from "./DesignPanel";
import { Icons } from "./icons";

type Props = {
  model: ModelInfo | null; script: string; rev: number; locked: boolean; spot: Spot | null; onSpot: (s: Spot | null) => void;
  /** Where something goes that is put down on its own. */
  beside: Vec3;
  /** The part under a point of the window, for what is dragged from here onto the model. */
  spotAt: (x: number, y: number) => Spot | null;
  trial: (src: string, done: (error: string | null) => void) => void; restore: () => void;
  change: (src: string, label: string, pick?: string[]) => void; say: (t: string, bad?: boolean) => void; onClose: () => void;
};
type Picture = { svg: string; size: Vec3 };
const seen = new Map<string, Promise<Picture>>();
const picture = (family: string, size: string) => { const k = `${family}|${size}`; if (!seen.has(k)) { const p = call<Picture>("assembly", { do: "picture", family, size }); p.catch(() => seen.delete(k)); seen.set(k, p); } return seen.get(k)!; };
let families: Promise<Family[]> | null = null;

/** Drawn when it comes into view: a hundred of them at once would keep the window waiting. */
function Pic({ family, size, big }: { family: string; size: string; big?: boolean }) {
  const [svg, setSvg] = useState(""), at = useRef<SVGSVGElement>(null);
  useEffect(() => {
    let on = true;
    const go = () => void picture(family, size).then((p) => on && setSvg(p.svg)).catch(() => {});
    if (big) { go(); return () => { on = false; }; }
    const o = new IntersectionObserver((l) => { if (l.some((e) => e.isIntersecting)) { o.disconnect(); go(); } }, { rootMargin: "120px" });
    o.observe(at.current!);
    return () => { on = false; o.disconnect(); };
  }, [family, size, big]);
  return <svg ref={at} className="cat-pic" data-big={big || undefined} viewBox="0 0 96 96" aria-hidden dangerouslySetInnerHTML={{ __html: svg }} />;
}
/** The size a family shows itself with: one in the middle, with a length that suits it. */
const usual = (f: Family) => { const r = f.rows[Math.floor(f.rows.length / 2)], l = r.lengths[Math.floor(r.lengths.length / 3)]; return l ? `${r.size}x${l}` : r.size; };

/** Standard parts by name, put where a click says, in the size that fits there. */
export function Catalogue({ model, script, rev, locked, spot, onSpot, beside, spotAt, trial, restore, change, say, onClose }: Props) {
  const [all, setAll] = useState<Family[] | null>(null), [why, setWhy] = useState("");
  const [text, setText] = useState(""), [group, setGroup] = useState(""), [id, setId] = useState<string | null>(() => recall<string | null>("catalogue", null));
  const [size, setSize] = useState(""), [long, setLong] = useState(""), [how, setHow] = useState(""), [washer, setWasher] = useState(() => recall("catalogue:washer", true)), [holes, setHoles] = useState(true), [every, setEvery] = useState(false);
  const [fit, setFit] = useState<A.Fit | null>(null), [bad, setBad] = useState(""), [busy, setBusy] = useState(false);
  const made = useRef<{ src: string; parts: string[] } | null>(null), turn = useRef(0), shown = useRef(false);
  useEffect(() => { (families ??= call<Family[]>("assembly", { do: "catalogue" })).then(setAll).catch((e: Error) => { families = null; setWhy(e.message); }); }, []);
  const list = useMemo(() => found(all ?? [], text, group), [all, text, group]), groups = useMemo(() => [...new Set((all ?? []).map((f) => f.group))], [all]);
  const f = all?.find((x) => x.id === id) ?? null, row = f?.rows.find((r) => r.size === size) ?? null;
  const names = model?.parts.map((p) => p.name) ?? [];
  const choose = (x: Family | null, at = "") => { setId(x?.id ?? null); keep("catalogue", x?.id ?? null); setSize(at); setLong(""); setHow(""); setEvery(false); };
  const clear = () => { turn.current++; made.current = null; setFit(null); setBad(""); setBusy(false); if (shown.current) { shown.current = false; restore(); } };
  // A new model has new places.
  useEffect(() => { clear(); }, [rev]); // eslint-disable-line
  useEffect(() => () => { turn.current++; if (shown.current) restore(); }, []); // eslint-disable-line

  const wish = { size: size ? (long ? `${size}x${long}` : size) : undefined, how: how || undefined, washer };
  const ask = (p: Vec3, n: Vec3, part: number) => call<A.Fit>("assembly", { do: "fit", family: id, wish, part, p, n });
  useEffect(() => {
    if (!f || !spot || locked) return clear();
    if (spot.part < 0) { clear(); return setBad("Click a face of a part. A plane or an axis cannot hold it."); }
    const me = ++turn.current;
    setBusy(true); setBad("");
    void (async () => {
      try {
        const one = await ask(spot.p, spot.n, spot.part);
        if (me !== turn.current) return;
        setFit(one);
        const fits = [one, ...(every ? await Promise.all(one.alike.map((s) => ask(s.p, s.n, spot.part))) : [])];
        if (me !== turn.current) return;
        const r = A.put(script, names, fits, holes);
        if ("why" in r) throw new Error(r.why);
        made.current = null; shown.current = true;
        trial(r.src, (e) => { if (me !== turn.current) return; setBusy(false); if (e) setBad(cap(e.replace(/^Runtime error: /, ""))); else made.current = r; });
      } catch (e) { if (me !== turn.current) return; setBusy(false); setFit(null); made.current = null; if (shown.current) { shown.current = false; restore(); } setBad((e as Error).message); }
    })();
  }, [id, size, long, how, washer, holes, every, spot, all, locked]); // eslint-disable-line

  const keepIt = () => {
    const m = made.current;
    if (!m) return;
    turn.current++; shown.current = false; made.current = null;
    change(m.src, `Put in ${m.parts.length === 1 ? m.parts[0] : `${m.parts.length} parts`}`, m.parts); onSpot(null);
  };
  const alone = () => {
    if (!f) return;
    const at = size || f.rows[Math.floor(f.rows.length / 2)].size, r = f.rows.find((x) => x.size === at)!, whole = r.lengths.length ? `${at}x${long || r.lengths[Math.floor(r.lengths.length / 3)]}` : at;
    const p: A.Put = { family: f.id, size: whole, name: `${whole} ${f.name.toLowerCase()}`, on: null, on_item: null, q: [0, 0, 0], m: [0, 0, 1], flipped: false, rest: null }, out = A.put(script, names, [{ put: [p], cut: [], found: "", hows: [], washer: false, can_washer: false, notes: [], alike: [] }], false);
    if ("why" in out) return say(out.why, true);
    change(out.src.replace(/(stock\("[^"]*", "[^"]*"\))(?![\s\S]*stock\()/, `$1.move(${beside.join(", ")})`), `Put in ${out.parts[0]}`, out.parts);
  };
  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      if ((e.target as HTMLElement).closest?.("input, textarea, [contenteditable], dialog, [role=listbox]")) return;
      if (e.key === "Enter" && made.current) { e.preventDefault(); e.stopImmediatePropagation(); keepIt(); }
      if (e.key === "Escape") { e.preventDefault(); e.stopImmediatePropagation(); if (spot) onSpot(null); else if (id) choose(null); else onClose(); }
    };
    addEventListener("keydown", key, true);
    return () => removeEventListener("keydown", key, true);
  });
  // Dragged from the list onto the model.
  const [air, setAir] = useState<{ x: number; y: number; f: Family } | null>(null);
  const lift = (x: Family) => (e: React.PointerEvent) => {
    if (e.button !== 0 || locked) return;
    const from = [e.clientX, e.clientY];
    let on = false;
    const move = (m: PointerEvent) => { if (!on && Math.hypot(m.clientX - from[0], m.clientY - from[1]) < 6) return; on = true; setAir({ x: m.clientX, y: m.clientY, f: x }); };
    const up = (m: PointerEvent) => {
      removeEventListener("pointermove", move); removeEventListener("pointerup", up); setAir(null);
      if (!on) return;
      addEventListener("click", (c) => { c.stopPropagation(); c.preventDefault(); }, { capture: true, once: true });
      const s = spotAt(m.clientX, m.clientY);
      choose(x);
      if (s) onDrop(s);
    };
    addEventListener("pointermove", move); addEventListener("pointerup", up);
  };
  const onDrop = (s: Spot) => onSpot(s);
  const main = fit?.put.find((p) => p.family === id), others = fit?.put.filter((p) => p !== main) ?? [];
  return (
    <section className="panel side catalogue" aria-label="Catalogue">
      <header className="panel-head"><h3>{f ? <button className="link quiet" onClick={() => { onSpot(null); choose(null); }}>Catalogue</button> : "Catalogue"}</h3><IconButton icon={Icons.close} label="Close the catalogue" size="sm" onClick={onClose} /></header>
      {!f ? <div className="panel-body">
        <input className="find" type="search" autoFocus placeholder="M4 screw, 608, NEMA 17, spring" aria-label="Find a part" value={text} onChange={(e) => setText(e.target.value)} onKeyDown={(e) => { if (e.key === "Enter" && list.length) { e.preventDefault(); choose(list[0].f, list[0].size); } if (e.key === "Escape") { e.stopPropagation(); if (text) setText(""); else onClose(); } }} />
        <Select aria-label="Kind of part" size="sm" value={group || "all"} options={[{ value: "all", label: "All kinds" }, ...groups.map((g) => ({ value: g, label: g }))]} onChange={(v) => setGroup(v === "all" ? "" : v)} />
        {why ? <p className="note bad">{why}</p> : !all ? <p className="note">Opening the catalogue</p> : <ul className="cat-list">{list.map(({ f: x, size: s }) => (
          <li key={x.id}><button onPointerDown={lift(x)} onClick={() => choose(x, s)} title={x.source}><Pic family={x.id} size={usual(x)} /><span><b>{x.name}{s ? ` ${s}` : ""}</b><small>{x.id}{x.rough ? ", approximate" : ""}</small></span></button></li>
        ))}</ul>}
        {all && !list.length && <p className="note">Nothing here is called that. Try a size such as M3, a number such as 608, or a plainer word.</p>}
      </div> : <div className="panel-body">
        <div className="cat-head"><Pic key={f.id} big family={f.id} size={main?.size ?? (row ? (row.lengths.length ? `${row.size}x${long || row.lengths[Math.floor(row.lengths.length / 3)]}` : row.size) : usual(f))} /><div><b>{f.name}</b><small>{f.id}</small></div></div>
        <div className="cat-sizes">
          <Select aria-label="Size" size="sm" value={size || "fit"} options={[{ value: "fit", label: f.fits ? "Size that fits" : `Usual size, ${f.rows[Math.floor(f.rows.length / 2)].size}` }, ...f.rows.map((r) => ({ value: r.size, label: r.size }))]} onChange={(v) => { setSize(v === "fit" ? "" : v); setLong(""); }} />
          {f.rows.some((r) => r.lengths.length > 0) && <Select aria-label="Length" size="sm" disabled={!row} value={long || "fit"} options={[{ value: "fit", label: f.sawn ? "Usual length" : "Length that fits" }, ...(row?.lengths ?? []).map((l) => ({ value: l, label: f.inch ? `${l} in` : `${l} mm` }))]} onChange={(v) => setLong(v === "fit" ? "" : v)} />}
        </div>
        {fit && fit.hows.length > 1 && <SegmentedControl aria-label="Held by" size="sm" fullWidth value={how || fit.hows[0]} onChange={setHow} options={fit.hows.map((h) => ({ value: h, label: { nut: "Nut", insert: "Insert", thread: "Thread", none: "Only the screw" }[h] ?? cap(h) }))} />}
        {f.screw && <label className="cat-switch"><span>With washers</span><Switch aria-label="With washers" checked={washer} onChange={(e) => { setWasher(e.target.checked); keep("catalogue:washer", e.target.checked); }} /></label>}
        {fit && fit.cut.length > 0 && <label className="cat-switch"><span>{fit.cut.length > 1 ? `Make its ${fit.cut.length} holes` : fit.cut[0].inner ? "Cut its groove" : "Make its hole"}</span><Switch aria-label="Make its holes" checked={holes} onChange={(e) => setHoles(e.target.checked)} /></label>}
        {fit && fit.alike.length > 0 && <label className="cat-switch"><span>{fit.alike.length === 1 ? "The other hole like it too" : `The ${fit.alike.length} other holes like it too`}</span><Switch aria-label="Holes like it too" checked={every} onChange={(e) => setEvery(e.target.checked)} /></label>}
        {bad ? <p className="note bad" role="alert">{bad}</p> : !spot ? <p className="note">{f.fits === "shaft" || f.fits === "bore" ? "Click a hole or a shaft in the view." : f.fits ? "Click a hole or a face in the view." : "Click the face it stands on."} You see it there before it is kept.</p> : main ? <div className="cat-fit" role="status">
          <p>{main.size} in the {fit!.found}{others.length ? ", with" : ""}</p>
          {others.length > 0 && <ul>{[...new Set(others.map((o) => o.name))].map((n) => { const k = others.filter((o) => o.name === n).length; return <li key={n}>{k > 1 ? `${k} x ${n}` : n}</li>; })}</ul>}
          {fit!.notes.map((n) => <p key={n} className="note small">{n}</p>)}
        </div> : <p className="note">Looking for what fits</p>}
        <div className="cat-do">
          {spot ? <><Button size="sm" disabled={busy || !!bad || !made.current || locked} onClick={keepIt}>{every && fit?.alike.length ? `Put in all ${fit.alike.length + 1}` : "Put it in"}</Button><Button size="sm" variant="secondary" onClick={() => onSpot(null)}>Another place</Button></>
            : <Button size="sm" variant="secondary" disabled={locked} onClick={alone}>Put it beside the model</Button>}
        </div>
        <p className="note small">Sizes from {f.source}.{f.rough ? ` Approximate: ${f.rough}.` : ""}</p>
      </div>}
      {air && <div className="cat-air" style={{ left: air.x, top: air.y }}><Pic big family={air.f.id} size={usual(air.f)} /></div>}
    </section>
  );
}
