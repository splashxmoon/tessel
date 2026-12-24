/** Where a sketch goes in the script, and what is made of it. */
import * as E from "../lib/edits.ts";

/** A sketch on the way in or out of the script. */
export type Where = {
  /** What it is kept in: `let plate = sketch(…)`. */
  name: string;
  /** The words of the call as they were, for a sketch that is there already. */
  call: string | null;
  /** How the script names the plane: `"top"`, or a point and a direction. */
  plane: string;
  /** The part whose face it is on. */
  part: number | null;
};
export type Make = { shape: "extrude" | "revolve"; amount: string; as: "new" | "join" | "cut"; part: number; /** Longer than the part, for a cut that goes right through. */ through?: number } | { shape: "none" };

const MARK = "\u0001";
/** Where a new sketch would stand: before the part whose face it is on, else after everything but the last word. */
export function spot(src: string, names: string[], w: Where): number {
  if (w.call !== null) return src.indexOf(w.call);
  const f = w.part === null ? null : E.locate(src, names, w.part);
  if (f?.ok && f.target.stmt && f.target.kind !== "late") return f.target.stmt.start;
  return E.append(src, MARK).indexOf(MARK);
}
/** In front of the notes that belong to what stands at a place. */
function above(src: string, at: number): number {
  for (let from = at; from > 0; from = at) { const start = src.lastIndexOf("\n", from - 2) + 1; if (src[from - 1] !== "\n" || !/^[ \t]*\/\//.test(src.slice(start, from))) break; at = start; }
  return at;
}
/** Lines at the end of the script, before its last word when that is the model. */
function append(src: string, lines: string): string {
  const all = E.append(src, MARK), at = all.indexOf(MARK), up = at < src.trimEnd().length && src.startsWith(all.slice(0, at)) ? above(src, at) : at;
  return up < at ? `${src.slice(0, up)}${lines}\n${src.slice(up)}` : E.append(src, lines);
}
/** The start of the statement a place is in. */
export function statement(src: string, at: number): number { return E.statements(src).find((s) => s.start <= at && at < s.end)?.start ?? at; }
/** A name for the sketch that nothing in the script uses. */
export function fresh(src: string): string { for (let i = 1; ; i++) if (!new RegExp(`\\bsketch${i}\\b`).test(src)) return `sketch${i}`; }

/** The names a text needs from the script: not what it calls, and not what is in quotes. */
export function uses(text: string): string[] {
  const t = text.replace(/"(?:[^"\\]|\\.)*"/g, '""').replace(/\/\/.*|\/\*[\s\S]*?\*\//g, "");
  return [...new Set([...t.matchAll(/(?<![\w.])([A-Za-z_]\w*)\b(?!\s*\()/g)].map((m) => m[1]))];
}

/** The script with the sketch in it, and what is made of it. */
export function put(src: string, names: string[], w: Where, text: string, params: string[], make: Make): { src: string; label: string; pick?: string[] } | { why: string } {
  if (w.call !== null) {
    const at = src.indexOf(w.call);
    if (at < 0) return { why: "The script changed while you were drawing, and this sketch is no longer in it. Undo that change first, or copy your sketch." };
    const start = statement(src, at), lines = params.map((p) => `${p}\n`).join("");
    return { src: src.slice(0, start) + lines + src.slice(start, at) + text + src.slice(at + w.call.length), label: `Changed ${w.name ? `the sketch ${w.name}` : "a sketch"}` };
  }
  const lines = [...params, `let ${w.name} = ${text};`].join("\n");
  if (make.shape === "none") return { src: append(src, lines), label: "Drew a sketch" };
  const n = Number(make.amount), known = Number.isFinite(n) && make.amount.trim() !== "", amount = known ? E.num(n) : make.amount.trim();
  const less = known ? E.num(-n) : `-(${amount})`;
  const solid = (() => {
    if (make.shape === "revolve") return known && Math.abs(n) >= 360 ? `${w.name}.revolve()` : `${w.name}.revolve(${amount})`;
    if (make.as !== "cut") return `${w.name}.extrude(${amount})`;
    // Into the face it was drawn on. A plane has no inside, so a cut right through goes both ways.
    if (make.through) return w.part === null ? `(${w.name}.extrude(${E.num(make.through)}) + ${w.name}.extrude(${E.num(-make.through)}))` : `${w.name}.extrude(${E.num(-make.through)})`;
    return `${w.name}.extrude(${less})`;
  })();
  if (make.as === "new") { const r = E.addPart(append(src, lines), names, make.shape === "revolve" ? "turned" : "body", solid); return { src: r.src, label: make.shape === "revolve" ? "Turned a sketch" : "Extruded a sketch", pick: [r.name] }; }
  const f = E.locate(src, names, make.part);
  if (!f.ok) return { why: f.why };
  const t = f.target, sign = make.as === "cut" ? " - " : " + ", label = `${make.as === "cut" ? "Cut a sketch from" : "Joined a sketch to"} ${names[make.part]}`, pick = [t.kind === "part" || t.kind === "late" ? t.name : names[make.part]];
  // In front of the part, when all it needs is there already; else after everything, as a change to the part.
  const start = t.kind === "late" ? -1 : above(src, t.stmt.start), own = new Set([...params.map((p) => p.match(/^let (\w+)/)?.[1]), w.name]);
  const ready = start >= 0 && uses(`${text} ${params.map((p) => p.replace(/^let \w+/, "")).join(" ")} ${amount}`).every((u) => own.has(u) || !new RegExp(`\\blet\\s+${u}\\b`).test(src) || new RegExp(`\\blet\\s+${u}\\b`).test(src.slice(0, start)));
  if (ready) {
    const next = `${src.slice(0, start)}${lines}\n${src.slice(start)}`, g = E.locate(next, names, make.part);
    if (g.ok) return { src: E.rewrite(next, g.target, { expr: `${E.wrap(g.target.expr)}${sign}${solid}` }), label, pick };
  }
  if (t.kind === "final") return { why: "Give the model a name first (Rename), then add to it." };
  const nth = names.slice(0, make.part + 1).filter((x) => x === names[make.part]).length, q = JSON.stringify(names[make.part]);
  const late: E.Target = t.kind === "late" ? t : { kind: "late", stmt: null, name: t.name, nth, expr: `made(${q}, ${nth})`, color: null };
  const next = append(src, lines);
  if (late.stmt === null) return { src: E.rewrite(next, late, { expr: `${late.expr}${sign}${solid}` }), label, pick };
  return { src: E.append(next, `redo(${q}, ${nth}, made(${q}, ${nth})${sign}${solid});`), label, pick };
}
