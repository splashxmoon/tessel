import { useEffect, useId, useRef, useState, type ReactNode } from "react";
import { Button } from "@/components/ui/button";
import { Select } from "@/components/ui/select";
import { Spinner } from "@/components/ui/spinner";
import { Tooltip } from "@/components/ui/tooltip";
import { call, keep, pickSave, recall, type ModelInfo } from "@/lib/api";
import { length } from "@/lib/overlay";
import * as S from "@/lib/sheet";
import { toolOf } from "@/lib/tools";
import type { Unit } from "@/lib/viewport";
import { cap } from "./DesignPanel";
import { Icons } from "./icons";
import { fromUnit, toUnit } from "./Parts";
import { Section } from "./Section";
import { Slider } from "./Slider";
import type { Tools } from "./Tools";
import "../sheet.css";

type Say = (text: string, bad?: boolean, at?: string) => void;

/** One number, kept when it is left or Enter is pressed. A length comes and goes in millimetres. */
export function Num({ label, value, unit, len, min = 0, max = 1e6, above, disabled, onKeep }: { label: string; value: number; unit?: string; len?: Unit; min?: number; max?: number; /** Zero itself won't do. */ above?: boolean; disabled?: boolean; onKeep: (v: number) => void }) {
  const show = (v: number) => String(+(len ? toUnit(v, len) : v).toFixed(len === "in" ? 4 : 3)), [text, setTextState] = useState<string | null>(null), now = useRef<string | null>(null), setText = (t: string | null) => { now.current = t; setTextState(t); }, v = text === null ? value : Number(text.replace(",", ".")) * (len ? fromUnit(1, len) : 1);
  const bad = text !== null && (!text.trim() || !Number.isFinite(v) || v < min || v > max || (above && v <= 0));
  const done = () => { if (now.current !== null && !bad && Math.abs(v - value) > 1e-9) onKeep(+v.toFixed(6)); setText(null); };
  return <span className="num-with"><input className="num" aria-label={label} aria-invalid={bad || undefined} data-bad={bad || undefined} inputMode="decimal" value={text ?? show(value)} disabled={disabled} onFocus={(e) => e.target.select()} onChange={(e) => setText(e.target.value)} onBlur={done}
    onKeyDown={(e) => { if (e.key === "Enter") { done(); e.currentTarget.blur(); } if (e.key === "Escape" && text !== null) { e.stopPropagation(); setText(null); } }} />{(len ?? unit) && <i>{len ?? unit}</i>}</span>;
}

/** Asks the core again whenever `on` changes; `null` while it has not answered. */
function useAsk<T>(name: string, args: Record<string, unknown>, on: unknown[]): { got: T | null; error: string | null; stale: boolean } {
  const [state, setState] = useState<{ got: T | null; error: string | null; key: string }>({ got: null, error: null, key: "" }), key = JSON.stringify([name, args, on]);
  useEffect(() => {
    let live = true;
    const t = setTimeout(() => call<T>(name, args).then((got) => live && setState({ got, error: null, key })).catch((e) => live && setState({ got: null, error: (e as Error).message, key })), 120);
    return () => { live = false; clearTimeout(t); };
  }, [key]); // eslint-disable-line
  return { ...state, stale: state.key !== key };
}

const deg = (v: number) => `${+v.toFixed(1)}°`;

/** The flat pattern with its bends, to look at and to save. */
export function FlatPattern({ part, name, rev, unit, say, onDraw }: { part: number; name: string; rev: number; unit: Unit; say: Say; onDraw?: (dxf: string) => void }) {
  const { got: f, error, stale } = useAsk<S.Flat>("making_flat", { part }, [rev]);
  if (error && !stale) return <p className="note" role="status">{error}</p>;
  if (!f) return <p className="looking" role="status"><Spinner />Laying it flat</p>;
  const w = f.hi[0] - f.lo[0], h = f.hi[1] - f.lo[1], m = Math.max(w, h) * 0.02, high = Math.max(w, h * 1.4) * 0.045, y = (v: number) => f.hi[1] + f.lo[1] - v, away = f.overlap_mm2 > 0.01;
  const dxf = () => call<string>("flat_pattern", { part }), to = async (f: () => Promise<void>) => { try { await f(); } catch (e) { say((e as Error).message, true); } };
  const save = () => to(async () => { const at = await pickSave(`${name} flat.dxf`); if (!at) return; await call("save", { path: at, kind: "text", text: await dxf() }); say("Saved the flat pattern.", false, at); });
  return <>
    <svg className="flat-view" aria-busy={stale || undefined} viewBox={`${f.lo[0] - m} ${f.lo[1] - m} ${w + 2 * m} ${h + 2 * m}`} role="img" aria-label={`Flat pattern, ${length(w, unit)} by ${length(h, unit)}, ${f.lines.length} bend${f.lines.length === 1 ? "" : "s"}`}>
      <path className="metal" d={S.outline(f)} />
      {f.lines.map((l) => <g key={l.n}>{l.at.map(([a, b], i) => <line key={i} data-down={!l.up || undefined} x1={a[0]} y1={y(a[1])} x2={b[0]} y2={y(b[1])} />)}
        {l.at[0] && f.lines.length < 40 && <text x={(l.at[0][0][0] + l.at[0][1][0]) / 2} y={y((l.at[0][0][1] + l.at[0][1][1]) / 2)} style={{ fontSize: high, strokeWidth: high / 3 }}>{l.n}</text>}</g>)}
    </svg>
    <dl className="facts">
      <div><dt>Flat size</dt><dd>{length(w, unit)} × {length(h, unit)}</dd></div>
      <div><dt>Thickness</dt><dd>{length(f.thickness, unit)}</dd></div>
      <div><dt>To cut</dt><dd>{length(f.cut_mm, unit)}, {f.starts} {f.starts === 1 ? "cut" : "cuts"}</dd></div>
    </dl>
    {f.lines.length > 0 && <div className="small-table" tabIndex={0} role="group" aria-label="Bends"><table><thead><tr><th>Bend</th><th>Angle</th><th title="Inside radius">Radius</th><th title="Taken off the outside sizes for this bend">Deduction</th></tr></thead>
      <tbody>{f.lines.map((l) => <tr key={l.n} title={`Bend allowance ${length(l.allowance, unit)}, K factor ${l.k.toFixed(2)}`}><td><i data-down={!l.up || undefined} />{l.n} {l.up ? "up" : "down"}</td><td>{deg(l.angle)}</td><td>{length(l.radius, unit)}</td><td>{l.angle > 179 ? "-" : length(l.deduction, unit)}</td></tr>)}</tbody></table></div>}
    {away && <p className="note" data-bad>The pattern runs over itself, so it can't be cut from one sheet as it is. Make a flange shorter or move it.</p>}
    {f.lines.length > 0 && <p className="note">Bends worked out with {f.rule}. Try one piece before you cut many: presses and material differ.</p>}
    {f.notes.map((t) => <p key={t} className="note">{t}</p>)}
    <div className="row"><Button size="sm" variant="secondary" onClick={() => void save()}>Save as DXF</Button>
      {onDraw && <Button size="sm" variant="secondary" onClick={() => void to(async () => onDraw(await dxf()))}>Put on the drawing</Button>}</div>
  </>;
}

type Buy = { bar: number; kerf: number; trim: number };
/** What to saw, and what to buy for it. */
export function CutListView({ part, name, rev, unit, say }: { part: number; name: string; rev: number; unit: Unit; say: Say }) {
  const [buy, setBuyState] = useState<Buy>(() => recall("bars", { bar: 6000, kerf: 3, trim: 0 })), setBuy = (b: Partial<Buy>) => { const to = { ...buy, ...b }; setBuyState(to); keep("bars", to); };
  const { got, error, stale } = useAsk<{ list: S.CutList; csv: string }>("cut_list", { part, ...buy }, [rev]), l = got?.list;
  const save = async () => { try { const at = await pickSave(`${name} cut list.csv`); if (!at) return; await call("save", { path: at, kind: "text", text: got!.csv }); say("Saved the cut list.", false, at); } catch (e) { say((e as Error).message, true); } };
  const kg = (v: number) => (unit === "in" ? `${(v * 2.20462).toFixed(1)} lb` : `${v.toFixed(1)} kg`);
  return <>
    <dl className="facts">
      <div><dt>Bars come in</dt><dd><Num label="Length of the bars you buy" value={buy.bar} len={unit} above onKeep={(bar) => setBuy({ bar })} /></dd></div>
      <div><dt>Saw cut</dt><dd><Num label="Width of the saw cut" value={buy.kerf} len={unit} max={50} onKeep={(kerf) => setBuy({ kerf })} /></dd></div>
      <div><dt>Trim off each bar</dt><dd><Num label="Trimmed off each new bar" value={buy.trim} len={unit} onKeep={(trim) => setBuy({ trim })} /></dd></div>
    </dl>
    {error && !stale ? <p className="note" data-bad role="alert">{error}</p> : !l ? <p className="looking" role="status"><Spinner />Measuring the bars</p> : <>
      <div className="small-table" tabIndex={0} role="group" aria-label="Pieces to saw"><table><thead><tr><th>Pieces</th><th>Length</th><th title="How far each end is off a square cut">Ends</th></tr></thead>
        <tbody>{l.cuts.map((c, i) => <tr key={i}><td>{c.count} × {S.plainly(c.profile)}</td><td data-bad={c.too_long || undefined}>{length(c.length, unit)}</td><td title={c.how}>{c.angles.map((a, k) => (c.coped[k] ? "shaped" : deg(a))).join(", ")}{c.how && <><br /><small>{c.how}</small></>}</td></tr>)}
          {l.plates.map((p, i) => <tr key={`p${i}`}><td>{p.count} × {cap(p.kind)}, {length(p.thickness, unit)}</td><td>{length(p.size[0], unit)}</td><td>{length(p.size[1], unit)}</td></tr>)}</tbody></table></div>
      {l.stock.map((s) => <div className="stock" key={s.profile}>
        <p><b>{s.bars.length ? `Buy ${s.bars.length} × ${S.plainly(s.profile)}` : S.plainly(s.profile)}</b><span>{s.bars.length ? `${Math.round(s.waste_pct)}% left over` : "too long for one bar"}</span></p>
        {s.bars.slice(0, 12).map((b, i) => <Tooltip key={i} content={`${b.map((x) => length(x, unit)).join(", ")}`}><div className="stock-bar" tabIndex={0} role="img" aria-label={`Bar ${i + 1}: ${b.map((x) => length(x, unit)).join(", ")}`}>{b.map((x, j) => <span key={j} style={{ width: `${(x / l.bar_mm) * 100}%` }} />)}</div></Tooltip>)}
        {s.bars.length > 12 && <p className="note">and {s.bars.length - 12} more bars, in the saved list</p>}
        {!s.listed && <p className="note">This size is in no table here. Ask your supplier for it.</p>}
      </div>)}
      <dl className="facts"><div><dt>Weight of the frame</dt><dd>{kg(l.kg)}</dd></div></dl>
      {l.stock.some((s) => s.bars.length && !s.fewest) && <p className="note">Laid out by filling each bar as well as it can. A better fit may exist.</p>}
      {l.notes.map((t) => <p key={t} className="note">{t}</p>)}
      <div className="row"><Button size="sm" variant="secondary" disabled={stale} onClick={() => void save()}>Save as a table (CSV)</Button></div>
    </>}
  </>;
}

/** The shop's own table of bends, typed or pasted. */
function BendTable({ value, disabled, onKeep }: { value: string; disabled: boolean; onKeep: (rows: string) => void }) {
  const [text, setText] = useState(value), id = useId(), got = S.readTable(text);
  useEffect(() => setText(value), [value]);
  return <>
    <label htmlFor={id} className="note">One bend a line: inside radius, angle, value, in mm and degrees.</label>
    <textarea id={id} className="bend-table" rows={4} spellCheck={false} value={text} disabled={disabled} placeholder={"2  90  3.6\n2  45  1.7"} onChange={(e) => setText(e.target.value)} />
    {"why" in got && text.trim() && <p className="note" data-bad role="status">{got.why}</p>}
    <div className="row"><Button size="sm" variant="secondary" disabled={disabled || "why" in got || text === value} onClick={() => "rows" in got && onKeep(`[${got.rows.map((r) => `[${r.join(", ")}]`).join(", ")}]`)}>Use this table</Button></div>
  </>;
}

type Props = {
  model: ModelInfo; script: string; rev: number; sel: number[]; locked: boolean; unit: Unit; tools: Tools; say: Say;
  /** Shows a script without keeping it, and back. */
  trial: (src: string, done: (error: string | null) => void) => void; restore: () => void;
  onChange: (src: string, label: string) => void; onDraw: (dxf: string) => void;
  /** Opens what a shop would say, with the cost. */
  onShop: (part: number) => void;
};

/** What can be done with a part that is sheet metal or a frame. Nothing for any other. */
export function SheetPanel(p: Props) {
  const work = p.model.extra.work ?? [], w = p.sel.length ? work.find((x) => p.sel[0] === x.part && p.sel.length === 1) : work[0], names = p.model.parts.map((x) => x.name);
  if (!w || !names[w.part]) return null;
  const title = work.length > 1 ? `: ${names[w.part]}` : "", shop = <button className="link quiet" onClick={() => p.onShop(w.part)}>Cost and shop check</button>;
  return w.kind === "sheet" ? <SheetPart key={w.part} {...p} w={w} names={names} title={title} shop={shop} /> : <FramePart key={w.part} {...p} w={w} names={names} title={title} shop={shop} />;
}
type Inner<K> = Props & { w: Extract<S.Work, { kind: K }>; names: string[]; title: string; shop: ReactNode };

function Doing({ t, ids, locked, part }: { t: Tools; ids: string[]; locked: boolean; part: number }) {
  return <div className="sheet-tools">{ids.map((id) => { const x = toolOf(id)!; return <Tooltip key={id} content={x.about}><Button size="sm" variant="secondary" icon={Icons[x.icon as "fold"]} disabled={locked} aria-pressed={t.tool?.id === id} onClick={() => { if (t.tool?.id === id) return t.close(); if (x.need === "part") t.choose(part); t.start(id); }}>{x.label}</Button></Tooltip>; })}</div>;
}

const RULES = [["usual", "Usual K factors"], ["k", "One K factor"], ["din", "DIN 6935"], ["deductions", "Table of deductions"], ["allowances", "Table of allowances"]].map(([value, label]) => ({ value, label }));

function SheetPart({ w, names, title, shop, ...p }: Inner<"sheet">) {
  const c = S.root(p.script, names, w.part), now = c ? S.settings(c) : {}, thick = c?.name === "sheet_metal" ? S.number(c.args[1]) : null, name = names[w.part];
  const [fold, setFold] = useState(100), [why, setWhy] = useState<string | null>(null), [table, setTable] = useState<"deductions" | "allowances" | null>(null), tried = useRef(false), restore = useRef(p.restore);
  restore.current = p.restore;
  const back = () => { if (tried.current) { tried.current = false; restore.current(); } setFold(100); setWhy(null); };
  // The model moved on, or a tool shows something of its own.
  useEffect(back, [p.rev, p.script, p.tools.tool?.id]); // eslint-disable-line
  useEffect(() => () => { if (tried.current) restore.current(); }, []);
  useEffect(() => setTable(null), [p.script]);
  const show = (k: number) => {
    if (k >= 99.95) return back();
    const src = S.foldedTo(p.script, names, w.part, k / 100);
    setFold(k);
    if (!src) return setWhy("Two parts have this name, so it can't be told which to unfold. Rename one.");
    tried.current = true;
    p.trial(src, setWhy);
  };
  const set = (change: Record<string, string | null>, label: string) => c && p.onChange(S.setTo(p.script, c, change), label);
  const rule = table ?? (now.k !== undefined ? "k" : now.rule !== undefined ? "din" : now.deductions !== undefined ? "deductions" : now.allowances !== undefined ? "allowances" : "usual"), none = { k: null, rule: null, deductions: null, allowances: null };
  const setRule = (v: string) => { if (v === "deductions" || v === "allowances") return setTable(v); setTable(null); set({ ...none, ...(v === "k" ? { k: "0.4" } : v === "din" ? { rule: `"DIN 6935"` } : {}) }, "Changed how bends are worked out"); };
  const own = (key: string, or: number, label: string, change: (v: number) => void, above = false) => {
    const s = key === "t" ? c?.args[1] : now[key], v = key === "t" ? thick : s === undefined ? or : S.number(s);
    return <div><dt>{label}</dt><dd>{!c || v === null ? <Tooltip content="A formula in the script sets this"><span>{key === "t" ? length(w.thickness, p.unit) : s ? <code>{s}</code> : length(or, p.unit)}</span></Tooltip> : <Num label={label} value={v} len={p.unit} above={above} max={key === "t" ? 50 : 1000} disabled={p.locked} onKeep={change} />}</dd></div>;
  };
  const choice = (key: string, label: string, l: [string, string][]) => <div><dt>{label}</dt><dd><Select aria-label={label} size="sm" value={S.word(now[key]) ?? l[0][0]} disabled={p.locked || (now[key] !== undefined && S.word(now[key]) === null)} options={l.map(([value, label]) => ({ value, label }))} onChange={(v) => set({ [key]: v === l[0][0] ? null : `"${v}"` }, `Changed the ${label.toLowerCase()}`)} /></dd></div>;
  return <>
    <Section id="sheet" title={`Sheet metal${title}`} extra={<span className="head-end">{shop}</span>} summary={`${length(w.thickness, p.unit)}, ${w.bends} bend${w.bends === 1 ? "" : "s"}`}>
      <Doing t={p.tools} ids={["FLANGE", "HEM", "BEND", "JOG", "TABS", "SLOTS"]} locked={p.locked} part={w.part} />
      {w.bends === 0 && <p className="note">It is flat so far. Choose Flange, then click an edge to bend up a wall.</p>}
      {w.bends > 0 && <Slider label="Folded" value={fold} min={0} max={100} step={1} unit="%" origin={100} disabled={p.locked || !!p.tools.tool} onLive={show} onCommit={show} />}
      {why && <p className="note" data-bad role="status">{cap(why.replace(/^Runtime error: /, "").replace(/ \(line \d+.*$/, ""))}</p>}
      {fold < 100 && !why && <p className="note">Only shown this way. The part itself stays folded.</p>}
    </Section>
    <Section id="sheet-set" title="Sheet and bends" closed summary={RULES.find((r) => r.value === rule)!.label}>
      <dl className="facts">
        {own("t", w.thickness, "Thickness", (v) => c && p.onChange(S.setArg(p.script, c, 1, String(+v.toFixed(4))), "Changed the thickness"), true)}
        {own("radius", w.radius, "Bend radius, inside", (v) => set({ radius: String(+v.toFixed(4)) }, "Changed the bend radius"))}
        {c && <>
          <div><dt>Bends by</dt><dd><Select aria-label="How bends are worked out" size="sm" value={rule} disabled={p.locked} options={RULES} onChange={setRule} /></dd></div>
          {rule === "k" && (S.number(now.k) === null ? <div><dt>K factor</dt><dd><code>{now.k}</code></dd></div> : <div><dt>K factor</dt><dd><Num label="K factor" value={S.number(now.k)!} max={0.5} disabled={p.locked} onKeep={(v) => set({ k: String(v) }, "Changed the K factor")} /></dd></div>)}
          {choice("relief", "Relief", [["square", "Square"], ["round", "Round"], ["tear", "Torn"]])}
          {choice("corner", "Corners", [["closed", "Closed"], ["overlap", "Overlapping"], ["open", "Open"]])}
        </>}
      </dl>
      {(rule === "deductions" || rule === "allowances") && <BendTable value={S.tableText(now[rule])} disabled={p.locked} onKeep={(rows) => { setTable(null); set({ ...none, [rule]: rows }, "Changed the bend table"); }} />}
      {!c && <p className="note">The script makes this sheet in a way that can't be changed from here. Ask the agent, or change it in the script.</p>}
    </Section>
    <Section id="sheet-flat" title="Flat pattern" closed>
      <FlatPattern part={w.part} name={name} rev={p.rev} unit={p.unit} say={p.say} onDraw={p.onDraw} />
    </Section>
  </>;
}

const JOINTS = [["mitre", "Mitred"], ["butt", "Butted"], ["cope", "Coped"], ["none", "Not cut"]].map(([value, label]) => ({ value, label }));
function FramePart({ w, names, title, shop, ...p }: Inner<"frame">) {
  const f = S.frames(p.script, names, w.part), now = f ? S.settings(f.call) : {}, joint = now.joint === undefined ? "mitre" : S.word(now.joint), known = f?.profile ? S.PROFILES.includes(f.profile) : false;
  const [own, setOwn] = useState(""), [other, setOther] = useState(false);
  useEffect(() => setOther(false), [p.script]);
  const to = (name: string) => f?.profile && name !== f.profile && p.onChange(S.reprofile(p.script, f.call, f.profile, name), `Changed the bars to ${name}`);
  return <>
    <Section id="frame" title={`Frame${title}`} extra={<span className="head-end">{shop}</span>} summary={`${w.members} bar${w.members === 1 ? "" : "s"}${f?.profile ? ` of ${S.plainly(f.profile).toLowerCase()}` : ""}`}>
      <Doing t={p.tools} ids={["BAR", "JOINT", "GUSSET", "CAPS", "TURNBAR"]} locked={p.locked} part={w.part} />
      {f && <dl className="facts">
        {f.profile ? <div><dt>Bars</dt><dd><Select aria-label="Profile of the bars" size="sm" value={other ? "own" : f.profile} disabled={p.locked} options={[...(known ? [] : [f.profile]), ...S.PROFILES].map((v) => ({ value: v, label: S.plainly(v) })).concat({ value: "own", label: "Another size" })} onChange={(v) => (v === "own" ? (setOwn(f.profile!), setOther(true)) : to(v))} /></dd></div>
          : <div><dt>Bars</dt><dd><Tooltip content="A formula in the script sets this"><code>{f.call.args[0]}</code></Tooltip></dd></div>}
        {joint !== null && <div><dt>Joints</dt><dd><Select aria-label="Joints" size="sm" value={joint} disabled={p.locked} options={JOINTS} onChange={(v) => p.onChange(S.setTo(p.script, f.call, { joint: v === "mitre" ? null : `"${v}"` }), "Changed the joints")} /></dd></div>}
        {(now.gap === undefined || S.number(now.gap) !== null) && <div><dt>Gap for the weld</dt><dd><Num label="Gap for the weld" value={S.number(now.gap) ?? 0} len={p.unit} max={20} disabled={p.locked} onKeep={(v) => p.onChange(S.setTo(p.script, f.call, { gap: v ? String(+v.toFixed(4)) : null }), "Changed the gap for the weld")} /></dd></div>}
      </dl>}
      {other && <form className="row" onSubmit={(e) => { e.preventDefault(); if (own.trim()) to(own.trim()); }}>
        <label className="axis-field"><b>Size</b><input autoFocus value={own} aria-label="Size of the bars" spellCheck={false} onChange={(e) => setOwn(e.target.value)} /></label><Button size="sm" type="submit" disabled={p.locked || !own.trim()}>Use it</Button></form>}
      {other && <p className="note">Such as SHS 45x45x3, RHS 70x50x3, CHS 48.3x4, L 50x30x4, flat 40x5, rod 12. Add “in” for inches: SHS 2x2x0.12 in.</p>}
    </Section>
    <Section id="frame-cuts" title="Cut list"><CutListView part={w.part} name={names[w.part]} rev={p.rev} unit={p.unit} say={p.say} /></Section>
  </>;
}
