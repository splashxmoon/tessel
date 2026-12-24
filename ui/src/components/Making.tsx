import { useEffect, useMemo, useState } from "react";
import { IconButton } from "@/components/ui/icon-button";
import { Tooltip } from "@/components/ui/tooltip";
import * as E from "@/lib/edits";
import * as P from "@/lib/pieces";
import { cap } from "./DesignPanel";
import { Icons } from "./icons";
import { Section } from "./Section";
import type { Tools } from "./Tools";

/** One value as it stands in the script: a number, or the sum it is worked out with. */
export function ArgField({ label, arg, disabled, onSet, onSlider }: { label: string; arg: P.Arg; disabled: boolean; onSet: (text: string) => void; onSlider: (() => void) | null }) {
  const [text, setText] = useState(arg.text), number = /^-?\d+(\.\d+)?$/.test(arg.text);
  useEffect(() => setText(arg.text), [arg.text]);
  // Points picked in the view are not for typing.
  if (arg.text.startsWith("[")) { const n = arg.text.startsWith("[[") ? (arg.text.match(/\[/g)?.length ?? 1) - 1 : 1; return <div className="arg" data-still><span>{label}</span><small>{n > 1 ? `${n} picked` : arg.text.replace(/[[\]]/g, "")}</small></div>; }
  const done = () => { const s = text.trim(); if (!s) setText(arg.text); else if (s !== arg.text) onSet(s); };
  return (
    <label className="arg">
      <span>{label}</span>
      <input value={text} disabled={disabled} spellCheck={false} autoCapitalize="off" autoCorrect="off" data-worked={!number || undefined} title={number ? undefined : "Worked out from other sizes. Type a number to fix it."}
        onChange={(e) => setText(e.target.value)} onBlur={done} onFocus={(e) => e.target.select()}
        onKeyDown={(e) => {
          if (e.key === "Enter") e.currentTarget.blur();
          if (e.key === "Escape") { e.stopPropagation(); setText(arg.text); }
          if (number && (e.key === "ArrowUp" || e.key === "ArrowDown")) { e.preventDefault(); onSet(E.num(Number(arg.text) + (e.key === "ArrowUp" ? 1 : -1) * (e.shiftKey ? 10 : e.altKey ? 0.1 : 1))); }
        }} />
      {number && onSlider && <Tooltip content="Make it a slider"><button type="button" className="to-slider" aria-label={`Make ${label.toLowerCase()} a slider`} disabled={disabled} onClick={(e) => { e.preventDefault(); onSlider(); }}>{Icons.sizes}</button></Tooltip>}
    </label>
  );
}

/** What the chosen part or piece is made of, each number and step open to change. */
export function Making({ t, script, sel, locked, onScript }: { t: Tools; script: string; sel: number[]; locked: boolean; onScript: (row: number) => void }) {
  const [path, setPath] = useState<number[]>([]);
  useEffect(() => { t.setWanted(true); return () => t.setWanted(false); }, []); // eslint-disable-line
  const marks = useMemo(() => P.marks(script), [script]);
  const part = sel.length === 1 ? sel[0] : t.names.length === 1 && !t.chosen ? 0 : -1;
  const target = useMemo(() => { const f = part >= 0 ? E.locate(script, t.names, part) : null; return f?.ok ? f.target : null; }, [script, part, t.names]);
  // The part's own expression, where it stands in its statement.
  const span = useMemo((): P.Span | null => {
    if (t.chosen) return marks.find((m) => m.id === t.chosen!.mark.id) ?? null;
    if (!target?.stmt) return null;
    const i = target.kind === "final" ? 0 : target.stmt.text.indexOf(target.expr, target.stmt.text.indexOf(",") + 1);
    return i < 0 ? null : { start: target.stmt.start + i, end: target.stmt.start + i + target.expr.length };
  }, [t.chosen, marks, target]);
  const rows = useMemo(() => (span ? P.making(script, marks, span) : []), [script, marks, span]);
  const mark = t.chosen?.mark ?? null;
  useEffect(() => { if (!t.chosen) setPath([]); }, [t.chosen]);
  if (!span) return target?.kind === "late" ? <Section id="making" title="How it is made"><p className="note">This part is made in a loop or a function. Choose Pieces above the model and click it to change every copy where it is written.</p></Section> : null;

  const go = (m: P.Mark) => { setPath((p) => (mark ? [...p, mark.id] : p)); t.pick(m); };
  const up = path.at(-1), title = mark ? cap(mark.label) : cap(t.names[part] === "Model" || t.names[part] === "Result" ? "Model" : t.names[part] ?? "");
  const inFn = mark?.fn ?? false;
  const args = (list: P.Arg[], sign: string) => list.length > 0 && (
    <div className="args">{list.map((a, i) => {
      const label = P.SIGNS[sign]?.[i] ?? `Value ${i + 1}`;
      return <ArgField key={i} label={label} arg={a} disabled={locked} onSet={(s) => t.write(P.setSpan(script, a, s), `${title}, ${label.toLowerCase()} ${a.text.slice(0, 14)} → ${s.slice(0, 14)}`)}
        onSlider={inFn ? null : () => { const r = P.slider(script, a, `${title} ${label}`); if (r) t.write(r.src, `Made ${r.name} a slider`); }} />;
    })}</div>
  );
  return (
    <Section id="making" title="How it is made" extra={<Tooltip content="Show it in the script"><IconButton icon={Icons.file} label="Show it in the script" size="sm" onClick={() => onScript(script.slice(0, span.start).split("\n").length)} /></Tooltip>}>
      <div className="making-path">
        {(mark || path.length > 0) && <button className="link quiet" onClick={() => { const m = marks.find((x) => x.id === up); setPath((p) => p.slice(0, -1)); t.pick(m ?? null); }}>{Icons.left2}Back</button>}
        <b>{title}</b>
      </div>
      <ol className="making">
        {rows.map((r, i) => {
          if (r.kind === "piece") {
            const cut = r.role === "cut", at = t.placed.findIndex((p) => p.id === r.mark.id);
            return (
              <li key={i} data-kind="piece" data-cut={cut || undefined}>
                <button className="making-row" onClick={() => go(r.mark)}><i>{cut ? Icons.subtract : r.role === "keep" ? Icons.overlap : Icons.join}</i><span>{cap(r.mark.label)}</span><small>{cut ? "cut away" : r.role === "keep" ? "overlap" : ""}{at < 0 && t.placed.length && !/^\s*sketch\s*\(/.test(P.textOf(script, r.mark)) ? " not in use" : ""}</small></button>
                {r.mark.op && !locked && <Tooltip content="Delete"><IconButton className="on-hover" icon={Icons.trash} label={`Delete ${r.mark.label}`} size="sm" onClick={() => t.write(P.without(script, r.mark), `Deleted ${r.mark.label.toLowerCase()}`)} /></Tooltip>}
              </li>
            );
          }
          if (r.kind === "shape") return <li key={i} data-kind="shape"><div className="making-row"><i>{Icons[r.fn as "box"] ?? Icons.box}</i><span>{r.label}</span></div>{args(r.args, r.fn)}</li>;
          if (r.kind === "step") {
            const s = r.step;
            return (
              <li key={i} data-kind="step">
                <div className="making-row"><i>{Icons[STEP_ICON[s.name] as "box"] ?? Icons.gear}</i><span>{P.STEPS[s.name] ?? cap(s.name)}</span>
                  {!locked && <Tooltip content="Take this step out"><IconButton className="on-hover" icon={Icons.trash} label={`Take out ${P.STEPS[s.name] ?? s.name}`} size="sm" onClick={() => t.write(P.setSpan(script, s, ""), `Took out ${(P.STEPS[s.name] ?? s.name).toLowerCase()}`)} /></Tooltip>}
                </div>
                {args(s.args, `.${s.name}`)}
              </li>
            );
          }
          return <li key={i} data-kind="code"><div className="making-row"><code>{script.slice(r.span.start, r.span.end).replace(/\s+/g, " ").slice(0, 60)}</code></div></li>;
        })}
      </ol>
    </Section>
  );
}
const STEP_ICON: Record<string, string> = { move: "move", rotate: "turn", scale: "scale", mirror_x: "mirror", mirror_y: "mirror", mirror_z: "mirror", shell: "shell", on_bed: "bed", repeat: "pattern", around: "around", extrude: "pull", round_edges: "round", fillet: "round", bevel_edges: "bevel", push_face: "pull", hole: "hole", counterbore: "hole", countersink: "hole", keep_side: "slice" };
