import { useEffect, useMemo, useRef, useState } from "react";
import { Button } from "@/components/ui/button";
import { DropdownMenu, type DropdownMenuItem } from "@/components/ui/dropdown-menu";
import { IconButton } from "@/components/ui/icon-button";
import { Select } from "@/components/ui/select";
import { useGuide } from "@/guide/store";
import { SegmentedControl } from "@/components/ui/segmented-control";
import { Tooltip } from "@/components/ui/tooltip";
import type { Check, ModelInfo, Param, Poll } from "@/lib/api";
import { length } from "@/lib/overlay";
import type { Unit } from "@/lib/viewport";
import { Assembly } from "./Assembly";
import { Editor } from "./Editor";
import { History } from "./History";
import { Icons } from "./icons";
import { Making } from "./Making";
import { Measured } from "./Measured";
import { Section } from "./Section";
import { Slider } from "./Slider";
import type { Tools } from "./Tools";

export type Tab = "sizes" | "script" | "versions" | "help";
export type Version = { src: string; label: string; at: number; thumb?: string; /** Where the model was rolled back to, if it was. */ cut?: number | null; /** Which document it belongs to, so that undo goes back to that one. */ doc?: string };
type Props = {
  tab: Tab; setTab: (t: Tab) => void;
  model: ModelInfo | null; check: Check | null; material: string; density: number;
  script: string; /** What is built, when the model is rolled back. */ shown: string; cut: number | null; onRoll: (cut: number | null) => void; onHistory: (src: string, label: string) => void; /** A change to the script as far as it is built. */ onShape: (src: string, label: string) => void; say: (t: string, bad?: boolean) => void;
  error: string | null; locked: boolean; language: string;
  /** The sizes as they were when the model was opened. */
  base: Record<string, number>;
  /** The chosen parts; `add` keeps the others chosen. */
  sel: number[]; hidden: number[]; onPick: (i: number, add: boolean) => void; onHidden: (l: number[]) => void; onHover: (i: number) => void;
  partMenu: (list: number[]) => DropdownMenuItem[]; onRename: (i: number) => void; adds: DropdownMenuItem[]; onRowMenu: (i: number, x: number, y: number) => void; unit: Unit;
  versions: Version[]; at: number; onVersion: (i: number) => void;
  /** The script an agent is writing. */
  live: Poll["chat"]["live"];
  /** The same, kept until the agent is done. */
  work: Poll["chat"]["live"];
  agent: string; tools: Tools; onRow: (row: number) => void; row: number | null;
  onScript: (s: string) => void; onLive: (p: Param, v: number) => void; onCommit: (p: Param, v: number) => void;
  apart: number; setApart: (k: number) => void; onInsert: () => void; onChoose: (l: number[]) => void;
  /** Opens the table of configurations, and takes another set in use. */
  onTable: () => void; onUse: (set: string) => void;
  /** What a part that is sheet metal or a frame offers. */
  special?: React.ReactNode;
  onReset: () => void; onFix: () => void; onCopy: (t: string, what: string) => void;
};

export function DesignPanel(p: Props) {
  const { tab, setTab, model, check, script, error, locked, live, base } = p;
  // The script and its words stay one search away.
  const simple = useGuide().layout === "simple";
  const line = error?.match(/line (\d+)/)?.[1];
  const size = model && model.max.map((v, i) => v - model.min[i]);
  const [find, setFind] = useState("");
  const many = (model?.params.length ?? 0) > 8;
  const sizes = model?.params.filter((x) => !many || x.name.toLowerCase().includes(find.toLowerCase())) ?? [];
  const moved = !!model?.params.some((x) => base[x.name] !== undefined && Math.abs(base[x.name] - x.value) > 1e-6);
  return (
    <section className="panel side" data-tall={tab === "script" || tab === "help" || undefined} aria-label="Design">
      <header className="panel-head" data-tauri-drag-region="deep">
        <SegmentedControl aria-label="Design view" size="sm" fullWidth value={tab} onChange={setTab}
          options={([{ value: "sizes", label: "Model" }, { value: "script", label: "Script" }, { value: "versions", label: "Versions" }, { value: "help", label: "Help" }] as const).filter((o) => !simple || o.value === "sizes" || o.value === "versions" || o.value === tab)} />
      </header>
      {tab === "sizes" && p.work && <Steps work={p.work} agent={p.agent} on={!!live} />}
      {tab === "sizes" && !p.work && (
        <div className="panel-body">
          <Section id="sizes" title="Sizes" extra={<span className="head-end">
            {moved && !locked && <button className="link quiet" onClick={p.onReset}>Reset all</button>}
            {!!model?.params.length && <Tooltip content="Configurations: sets of sizes"><IconButton icon={Icons.table} label="Configurations" size="sm" disabled={locked} onClick={p.onTable} /></Tooltip>}
          </span>}>
            {model?.extra.table && <div className="config-now"><span>Configuration</span><Select aria-label="Configuration in use" size="sm" value={model.extra.table.active} disabled={locked} options={model.extra.table.sets.map((v) => ({ value: v, label: v }))} onChange={p.onUse} /></div>}
            {many && <input className="find" type="search" placeholder="Find a size" aria-label="Find a size" value={find} onChange={(e) => setFind(e.target.value)} />}
            {model?.params.length ? (
              <div className="group">
                {sizes.map((x) => (
                  <Slider key={x.name} id={`size-${x.name}`} label={cap(x.name)} value={x.value} min={x.min} max={x.max} step={x.whole ? 1 : undefined} disabled={locked} origin={base[x.name]}
                    onLive={(v) => p.onLive(x, v)} onCommit={(v) => p.onCommit(x, v)} />
                ))}
                {!sizes.length && <p className="note">No size is called that.</p>}
                {model.extra.worked.length > 0 && <Worked list={model.extra.worked} />}
              </div>
            ) : <p className="note">No sizes to slide here yet. Change numbers under How it is made, or write <code>param("width", 40.0, 10.0, 90.0)</code> in the script. An agent can add them too.</p>}
          </Section>
          {model && (
            <Section id="parts" title={model.parts.length > 1 ? `Parts (${model.parts.length})` : "Part"}
              extra={<span className="head-end">
                {p.hidden.length > 0 && <button className="link quiet" onClick={() => p.onHidden([])}>Show all</button>}
                <DropdownMenu aria-label="Add a shape" align="end" width={190} items={p.adds}
                  trigger={({ toggle, triggerProps }) => <Tooltip content="Add a shape"><IconButton icon={Icons.plus} label="Add a shape" size="sm" disabled={locked} {...triggerProps} onClick={toggle} /></Tooltip>} />
              </span>}>
              <ul className="parts" onPointerLeave={() => p.onHover(-1)}>
                {model.parts.map((x, i) => {
                  const off = p.hidden.includes(i), on = p.sel.includes(i);
                  return (
                    <li key={i} data-on={on || undefined} data-off={off || undefined} onPointerEnter={() => p.onHover(i)}
                      onContextMenu={(e) => { e.preventDefault(); p.onRowMenu(i, e.clientX, e.clientY); }}>
                      <button className="layer-name" aria-pressed={on} title="Click to choose, ⇧-click to choose more, double-click to rename" onClick={(e) => p.onPick(i, e.shiftKey || e.metaKey)} onDoubleClick={() => !locked && p.onRename(i)}><i className="swatch" style={{ background: `rgb(${x.color.join(" ")})` }} />{cap(x.name)}{x.aid && <small title="Only there to check the fit. It is left out of prints and exports.">not printed</small>}</button>
                      <DropdownMenu aria-label={`${cap(x.name)} actions`} align="end" width={236} items={p.partMenu(on ? p.sel : [i])}
                        trigger={({ toggle, triggerProps }) => <IconButton className="on-hover" icon={Icons.more} label={`More for ${x.name}`} size="sm" {...triggerProps} onClick={toggle} />} />
                      <IconButton icon={off ? Icons.eyeOff : Icons.eye} label={`${off ? "Show" : "Hide"} ${x.name}`} size="sm" onClick={() => p.onHidden(off ? p.hidden.filter((j) => j !== i) : [...p.hidden, i])} />
                    </li>
                  );
                })}
              </ul>
              {!p.sel.length && !locked && <p className="note small">Click a part here or in the view to move it. ⇧‑click to choose more than one, right‑click for the rest.</p>}
            </Section>
          )}
          {p.special}
          {model && model.parts.length > 1 && <Assembly model={model} script={p.shown} locked={locked} unit={p.unit} apart={p.apart} setApart={p.setApart} onMate={() => p.tools.start("MATE")} onInsert={p.onInsert} onPick={p.onChoose} onChange={p.onShape} say={p.say} />}
          <History script={script} cut={p.cut} error={error} locked={locked} part={p.sel.length === 1 ? model?.parts[p.sel[0]]?.name ?? null : null} onChange={p.onHistory} onRoll={p.onRoll} onShow={p.onRow} onFix={p.onFix} say={p.say} />
          {model && !error && <Making t={p.tools} script={p.shown} sel={p.sel} locked={locked} onScript={p.onRow} />}
          {model && size && (
            <Section id="facts" title="Measures">
              <dl className="facts">
                {(["Width (X)", "Depth (Y)", "Height (Z)"] as const).map((l, i) => <div key={l}><dt>{l}</dt><dd>{length(size[i], p.unit)}</dd></div>)}
                <div><dt>Volume</dt><dd>{p.unit === "in" ? `${(model.volume / 16387.064).toFixed(3)} in³` : `${(model.volume / 1000).toFixed(2)} cm³`}</dd></div>
                {check && <div><dt>Weight, solid {p.material}</dt><dd>{check.solid_grams.toFixed(1)} g</dd></div>}
                <div><dt>Triangles</dt><dd>{model.parts.reduce((n, x) => n + x.triangles, 0).toLocaleString()}</dd></div>
              </dl>
              {!locked && <Measured model={model} density={p.density} unit={p.unit} sel={p.sel} onPick={p.onPick} />}
              {model.log.length > 0 && <pre className="log">{model.log.join("\n")}</pre>}
            </Section>
          )}
        </div>
      )}
      {tab === "script" && <>
        <Editor value={live ? live.script : script} onChange={p.onScript} line={!live && line ? +line : !live ? p.row : null} readOnly={locked} follow={live ? live.row || null : null} />
        <footer className="strip" data-bad={(!!error && !live) || undefined}>
          <span title={error ?? undefined}>{live ? `Writing line ${live.script.split("\n").length}` : error ?? `Builds. ${script.split("\n").length} lines`}</span>
          {error && !live && !locked && <Button size="sm" variant="secondary" icon={Icons.spark} onClick={p.onFix}>Fix it</Button>}
          <Tooltip content="Copy the script"><IconButton icon={Icons.copy} label="Copy the script" size="sm" onClick={() => p.onCopy(script, "Script")} /></Tooltip>
        </footer>
      </>}
      {tab === "versions" && (
        <div className="panel-body">
          <p className="note">Every change in this session. Click one to go back to it; nothing is lost.</p>
          <ol className="versions">
            {p.versions.map((v, i) => (
              <li key={v.at + v.label}><button aria-current={i === p.at || undefined} disabled={locked} onClick={() => p.onVersion(i)}>
                {v.thumb ? <img src={v.thumb} alt="" /> : <i />}
                <span><b>{v.label}</b><small>{i === p.at ? "Now" : new Date(v.at).toLocaleTimeString([], { hour: "numeric", minute: "2-digit" })}</small></span>
              </button></li>
            )).reverse()}
          </ol>
        </div>
      )}
      {tab === "help" && <Reference text={p.language} onCopy={(t) => p.onCopy(t, "Example")} />}
    </section>
  );
}

/** Numbers the script works out from the sizes. */
function Worked({ list }: { list: [string, number][] }) {
  const [on, setOn] = useState(false);
  return <>
    <button className="link quiet" aria-expanded={on} onClick={() => setOn(!on)}>{on ? "Hide what is worked out" : `${list.length} worked out from these`}</button>
    {on && <dl className="facts">{list.map(([k, v]) => <div key={k}><dt>{cap(k)}</dt><dd>{+v.toFixed(3)}</dd></div>)}</dl>}
  </>;
}

type Step = { row: number; kind: "title" | "size" | "make" | "change" | "part"; text: string };
const words = (s: string) => cap(s);
/** The script so far as a person would tell it. */
function steps(src: string): Step[] {
  const out: Step[] = [];
  let depth = 0;
  src.split("\n").forEach((l, i) => {
    const s = l.trim(), row = i + 1, top = depth === 0;
    depth += (l.match(/[{([]/g)?.length ?? 0) - (l.match(/[})\]]/g)?.length ?? 0);
    if (!top || !s) return;
    const note = s.match(/^\/\/[\s=\-*#]*(.*?)[\s=\-*#]*$/), size = s.match(/=\s*(?:param|count)\(\s*"([^"]+)"/), part = s.match(/^part\(\s*"([^"]+)"/), make = s.match(/^let\s+(\w+)\s*=(.*)/), change = s.match(/^(\w+)\s*([-+&]?)=/);
    if (note) { if (note[1]) out.push({ row, kind: "title", text: cap(note[1] === note[1].toUpperCase() ? note[1].toLowerCase() : note[1]) }); }
    else if (size) out.push({ row, kind: "size", text: words(size[1]) });
    else if (part) out.push({ row, kind: "part", text: words(part[1]) });
    else if (make) { if (/[a-z_]\w*\s*\(|[-+&]\s*[a-z]\w*\s*[;-]|\[/.test(make[2]) || /^[\s\w]+[-+&][\s\w+&-]+;?$/.test(make[2])) out.push({ row, kind: "make", text: words(make[1]) }); }
    else if (change) {
      // "a = a - b" is a cut as much as "a -= b" is.
      const own = s.match(new RegExp(`^${change[1]}\\s*=\\s*${change[1]}\\s*([-+&]|\\.\\w+)`))?.[1] ?? change[2];
      const did = { "-": "cut", "+": "add to it", "&": "trim", ".move": "move", ".rotate": "turn", ".on_bed": "set down", ".mirror_x": "mirror", ".mirror_y": "mirror", ".mirror_z": "mirror", ".shell": "hollow out" }[own] ?? "shape";
      out.push({ row, kind: "change", text: `${words(change[1])}, ${did}` });
    }
  });
  return out;
}
function Steps({ work, agent, on }: { work: NonNullable<Props["work"]>; agent: string; on: boolean }) {
  const list = useMemo(() => steps(work.script), [work.script]), end = useRef<HTMLLIElement>(null);
  const now = list.findLastIndex((s) => s.kind !== "title" && s.row <= work.row);
  useEffect(() => { end.current?.scrollIntoView({ block: "nearest" }); }, [now]);
  return (
    <div className="panel-body">
      <div className="card-head"><h3>{agent} is building</h3><span className="note">{list.filter((s) => s.kind !== "title" && s.row <= work.row).length} steps</span></div>
      <ol className="steps">
        {list.map((s, i) => <li key={`${s.row}${s.text}`} ref={i === now ? end : undefined} data-kind={s.kind} data-state={i === now && on ? "now" : s.row <= work.row ? "done" : "next"}><i>{s.kind === "title" ? null : i === now && on ? null : s.row <= work.row ? Icons.check : null}</i><span>{s.text}</span>{s.kind === "size" && <small>size</small>}{s.kind === "part" && <small>finished part</small>}</li>)}
      </ol>
    </div>
  );
}

/** The script language, searchable; a click copies a line. */
function Reference({ text, onCopy }: { text: string; onCopy: (t: string) => void }) {
  const [q, setQ] = useState("");
  const parts = useMemo(() => {
    const out: { title: string; rows: string[] }[] = [{ title: "Start here", rows: [] }];
    for (const l of text.split("\n")) {
      if (/^[A-Z][A-Z ,]{5,}/.test(l)) out.push({ title: cap(l.toLowerCase()), rows: [] });
      else if (l.trim()) out.at(-1)!.rows.push(l);
    }
    return out;
  }, [text]);
  const has = (s: string) => s.toLowerCase().includes(q.toLowerCase());
  const shown = parts.map((s) => ({ ...s, rows: has(s.title) ? s.rows : s.rows.filter(has) })).filter((s) => s.rows.length);
  return (
    <div className="panel-body reference">
      <input className="find" type="search" placeholder="Find a shape or an operation" aria-label="Search the reference" value={q} onChange={(e) => setQ(e.target.value)} />
      {shown.map((s) => (
        <section key={s.title}><h3>{s.title}</h3>
          {s.rows.map((r, i) => {
            const [, code, about] = r.trim().match(/^(\S.*?)(?:\s{3,}(.*))?$/) ?? [];
            return /[(.;=]/.test(code ?? "") && r.startsWith(" ") ? <button key={i} title="Copy" onClick={() => onCopy(code)}><code>{code}</code>{about && <span>{about}</span>}</button> : <p key={i}>{r.trim()}</p>;
          })}
        </section>
      ))}
      {!shown.length && <p className="note">Nothing matches. The agent knows the whole language, so you can ask it.</p>}
    </div>
  );
}
/** "mac_width" as a person writes it. */
export const cap = (s: string) => s.charAt(0).toUpperCase() + s.slice(1).replace(/_/g, " ");
