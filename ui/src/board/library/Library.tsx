import { useEffect, useMemo, useRef, useState } from "react";
import { Button } from "@/components/ui/button";
import { AlertDialog, Dialog } from "@/components/ui/dialog";
import { Select } from "@/components/ui/select";
import { TextField } from "@/components/ui/text-field";
import { openUrl } from "@/lib/api";
import { ask, EMPTY, type Footprint, type Symbol } from "../types";
import { alsoFits, ratingName, ratingValue, some, told } from "./draw";
import { FootprintDrawing, SymbolDrawing } from "./Drawings";
import "./library.css";

type Found = { kind: string; name: string; label: string; value: string; footprint: string; footprints: string[]; fields: Record<string, string>; own: boolean; source: string };
type Props = {
  open: boolean; onClose: () => void;
  /** `fields` are for the part's own: its maker, number, and what it stands. */
  onPick: (kind: string, value: string, footprint: string, fields: Record<string, string>) => void;
};
const lib = <T,>(what: string, more: object = {}) => ask<T>("library", what, EMPTY, more);
const key = (f: Found) => `${f.kind}|${f.name}`;
const WHERE = new Set(["maker", "number", "source"]);

/** Components by name, value or package, with how each looks on the diagram and on the board. */
export function Library({ open, onClose, onPick }: Props) {
  const [text, setText] = useState(""), [shown, setShown] = useState(""), [found, setFound] = useState<Found[] | null>(null), [why, setWhy] = useState("");
  const [id, setId] = useState(""), [value, setValue] = useState(""), [land, setLand] = useState("");
  const [symbols, setSymbols] = useState<Map<string, Symbol>>(new Map()), [own, setOwn] = useState<Footprint[]>([]);
  const [pad, setPad] = useState<{ footprint: Footprint; source: string } | null>(null), [bad, setBad] = useState(""), [reads, setReads] = useState("");
  const [notes, setNotes] = useState<string[]>([]), [rev, setRev] = useState(0), [gone, setGone] = useState<Found | null>(null);
  const files = useRef<HTMLInputElement>(null), list = useRef<HTMLUListElement>(null), turn = useRef(0);

  useEffect(() => {
    if (!open) return;
    const me = ++turn.current;
    lib<{ found: Found[] }>("search", { text }).then(async ({ found }) => {
      const kinds = [...new Set(found.map((f) => f.kind))];
      const [s, o] = await Promise.all([lib<{ symbols: Symbol[] }>("symbols", { kinds }), lib<{ footprints: Footprint[] }>("own")]);
      if (me !== turn.current) return;
      setSymbols(new Map(s.symbols.map((x) => [x.kind, x]))); setOwn(o.footprints); setFound(found); setShown(text); setWhy("");
    }).catch((e: Error) => { if (me === turn.current) setWhy(e.message); });
  }, [open, text, rev]);
  useEffect(() => { if (!open) { setText(""); setId(""); setNotes([]); } }, [open]);

  const one = found?.find((f) => key(f) === id) ?? found?.[0] ?? null, symbol = one ? symbols.get(one.kind) : undefined;
  // What was typed is put in: "4k7 0603" gives both.
  useEffect(() => { setValue(one?.value ?? ""); setLand(one?.footprint ?? ""); }, [one]);
  const lands = useMemo(() => one ? [...new Set([...one.footprints, ...(symbol ? alsoFits(symbol, own) : [])])] : [], [one, symbol, own]);
  useEffect(() => {
    setPad(null);
    if (!land) return;
    let on = true;
    lib<{ footprint: Footprint; source: string }>("footprint", { name: land }).then((p) => on && setPad(p)).catch(() => {});
    return () => { on = false; };
  }, [land, rev]);
  useEffect(() => {
    setBad(""); setReads("");
    if (!one || one.source || !value.trim()) return;
    let on = true;
    lib<{ neat: string; unit: string }>("value", { text: value, kind: one.kind })
      .then((v) => { if (on && v.unit) setReads(v.neat === value.trim() ? "" : `Read as ${v.neat}`); })
      // Only what is measured has a spelling to get wrong.
      .catch((e: Error) => { if (on && MEASURED.test(one.kind)) setBad(e.message); });
    return () => { on = false; };
  }, [value, one]);

  const move = (by: number) => {
    if (!found?.length) return;
    const at = Math.max(0, Math.min(found.length - 1, found.indexOf(one!) + by));
    setId(key(found[at])); list.current?.children[at]?.scrollIntoView({ block: "nearest" });
  };
  // While the search runs the list is still the one before: nothing from it is put in by mistake.
  const ready = !!one && shown === text;
  const pick = () => { if (one && ready) { onPick(one.kind, value.trim(), land, one.fields); onClose(); } };
  const bring = async (chosen: FileList | null) => {
    if (!chosen?.length) return;
    try {
      const texts = await Promise.all([...chosen].map(async (f) => ({ name: f.name, text: await f.text() })));
      const r = await lib<{ symbols: string[]; footprints: string[]; notes: string[] }>("import", { files: texts });
      setNotes([`Added ${some([...r.symbols, ...r.footprints], 4, "").join(", ")}.`, ...some(r.notes, 3, " notes")]);
      setText(r.symbols[0] ?? ""); setId(""); setRev((n) => n + 1);
    } catch (e) { setNotes([(e as Error).message]); }
    if (files.current) files.current.value = "";
  };
  const facts = one ? Object.entries(one.fields).filter(([k]) => !WHERE.has(k)) : [];

  return (
    <>
      <Dialog open={open} onOpenChange={(o) => { if (!o) onClose(); }} title="Library" width={860} footer={
        <div className="lib-foot">
          <Button size="sm" variant="secondary" onClick={() => files.current?.click()}>Bring in KiCad files</Button>
          <input ref={files} type="file" hidden multiple accept=".kicad_sym,.kicad_mod" onChange={(e) => void bring(e.target.files)} />
          <span style={{ flex: 1 }} />
          <Button size="sm" disabled={!ready} onClick={pick}>Put it in</Button>
        </div>
      }>
        <div className="lib">
          <section>
            <input className="find" type="search" autoFocus placeholder="4k7 0603, 100n 50V, 555, header 1x5" aria-label="Find a component" value={text}
              onChange={(e) => { setText(e.target.value); setId(""); list.current?.scrollTo(0, 0); }}
              onKeyDown={(e) => {
                if (e.key === "ArrowDown" || e.key === "ArrowUp") { e.preventDefault(); move(e.key === "ArrowDown" ? 1 : -1); }
                if (e.key === "Enter") { e.preventDefault(); pick(); }
                if (e.key === "Escape" && text) { e.preventDefault(); e.stopPropagation(); setText(""); }
              }} />
            {notes.map((n) => <p key={n} className="note small" role="status">{n}</p>)}
            {why ? <p className="note bad" role="alert">{why}</p> : !found ? <p className="note">Opening the library</p> : !found.length ? <p className="note">Nothing here is called that. Try a value such as 10k, a package such as SOT-23, or a plainer word.</p> : (
              <ul className="lib-list" ref={list}>{found.map((f) => {
                const s = symbols.get(f.kind);
                return (
                  <li key={key(f)}><button aria-current={f === one} onClick={() => setId(key(f))} onDoubleClick={pick}>
                    {s ? <SymbolDrawing symbol={s} plain /> : <svg className="lib-symbol" aria-hidden />}
                    <span><b>{f.name}{f.value && !f.source ? ` ${f.value}` : ""}</b><small>{[f.own ? "Your own" : "", f.label, f.footprint].filter(Boolean).join(", ")}</small></span>
                  </button></li>
                );
              })}</ul>
            )}
          </section>
          {one && <section className="lib-one">
            <header><h4>{one.name}</h4>{(one.label || one.fields.maker) && <span className="note">{[one.fields.maker, one.label].filter(Boolean).join(". ")}</span>}</header>
            <div className="lib-pics">
              <figure>{symbol ? <SymbolDrawing symbol={symbol} /> : <div className="lib-none" />}<figcaption>On the diagram</figcaption></figure>
              <figure>{pad ? <FootprintDrawing footprint={pad.footprint} /> : <div className="lib-none">{land ? `${land} is not in the library` : "No footprint yet"}</div>}<figcaption>{pad ? told(pad.footprint) : "On the board"}</figcaption></figure>
            </div>
            <div className="lib-set">
              <TextField label="Value" size="sm" value={value} onChange={(e) => setValue(e.target.value)} error={bad || undefined} hint={reads || undefined} onKeyDown={(e) => { if (e.key === "Enter") { e.preventDefault(); pick(); } }} />
              <Select label="Footprint" size="sm" value={land || null} placeholder="None yet" options={lands.map((l) => ({ value: l, label: l }))} onChange={setLand} />
            </div>
            {facts.length > 0 && <dl className="lib-facts">{facts.map(([k, v]) => [<dt key={k}>{ratingName(k)}</dt>, <dd key={`${k}=`}>{ratingValue(k, v)}</dd>])}</dl>}
            {one.source && <p><button className="link quiet" title={one.source} onClick={() => void openUrl(one.source)}>Open its datasheet</button></p>}
            {pad && <p className="note small">{pad.source === "Your own" ? "The footprint is your own." : `Sizes of the pads: ${pad.source}.`}</p>}
            {one.own && <p><button className="link quiet" onClick={() => setGone(one)}>Delete from the library</button></p>}
          </section>}
        </div>
      </Dialog>
      <AlertDialog open={!!gone} onOpenChange={(o) => { if (!o) setGone(null); }} title={`Delete ${gone?.name}?`} description="Designs that use it can no longer draw it. To have it back, bring in its KiCad file again." confirmLabel="Delete it" danger
        onConfirm={async () => { await lib("forget", { symbol: gone!.kind }); setGone(null); setId(""); setRev((n) => n + 1); }} />
    </>
  );
}
/** The kinds whose value is a number with a unit, as value.rs has them. */
const MEASURED = /^(resistor|capacitor|inductor|crystal|fuse|battery)/;
export default Library;
