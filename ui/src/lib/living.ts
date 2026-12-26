/** Watching an agent at work: what each step did to the model, said in plain words, and how its work and the person's come together. */
import { belongs, read, type Offer } from "./suggest.ts";

export type How = "new" | "changed" | "same";
/** A part by its name and by a print of its shape. */
export type Seen = { name: string | number; print: string };

/** What became of each part since the last picture, and which of the old ones are gone. */
export function since(before: Seen[], now: Seen[]): { how: How[]; gone: number[] } {
  // Two parts may share a name: the first is held against the first, the second against the second.
  const keys = (l: Seen[]) => { const n = new Map<string | number, number>(); return l.map((s) => { const k = n.get(s.name) ?? 0; n.set(s.name, k + 1); return `${s.name}\n${k}`; }); };
  const was = new Map(keys(before).map((k, i) => [k, i])), at = keys(now), left = new Set(before.keys());
  const how: (How | null)[] = now.map((s, i) => {
    const j = was.get(at[i]);
    if (j === undefined) return null;
    left.delete(j);
    return before[j].print === s.print ? "same" : "changed";
  });
  // The same shape under another name is still the same thing.
  const prints = new Map<string, number[]>();
  for (const j of left) prints.set(before[j].print, [...(prints.get(before[j].print) ?? []), j]);
  return {
    how: now.map((s, i) => { if (how[i]) return how[i]; const j = prints.get(s.print)?.shift(); if (j === undefined) return "new"; left.delete(j); return "same"; }),
    gone: [...left].sort((a, b) => a - b),
  };
}

/** A number for the shape in some buffers: equal shapes give equal numbers. */
export function printOf(...lists: Uint32Array[]): string {
  let a = 0x811c9dc5, b = 0x9e3779b9;
  for (const l of lists) for (let i = 0; i < l.length; i++) { const v = l[i]; a = Math.imul(a ^ v, 0x01000193); b = Math.imul(b + v, 0x85ebca6b) ^ (b >>> 13); }
  return `${lists.map((l) => l.length).join(":")}:${(a >>> 0).toString(36)}${(b >>> 0).toString(36)}`;
}

const said = (n: string) => n.replace(/_/g, " ").trim();
/** A line of the script as a person would say what it does. */
export function stepWords(line: string): string {
  const s = line.trim(), part = s.match(/^part\(\s*["`]([^"`]+)["`]/);
  if (part) return `Adding ${part[1]}`;
  const made = s.match(/^let\s+(\w+)\s*=\s*(\w*)/);
  if (made) return `${made[2] === "param" ? "Setting" : made[2] === "sketch" ? "Sketching" : "Making"} ${said(made[1])}`;
  const put = s.match(/^(\w+)\s*([-+&*/]?)=(?!=)/);
  if (put) return `${{ "-": "Cutting", "+": "Adding to", "&": "Trimming" }[put[2]] ?? "Changing"} ${said(put[1])}`;
  const own = s.match(/^(?:private\s+)?fn\s+(\w+)/);
  if (own) return `Working out ${said(own[1])}`;
  if (/^(for|while|loop)\b/.test(s)) return "Repeating a step";
  if (/^mate\b/.test(s)) return "Joining parts";
  return s ? "Putting it together" : "Building";
}

/** How long a step has taken, once that is long enough to wonder about. */
export const waited = (ms: number): string | null => (ms < 2500 ? null : ms < 90_000 ? `${Math.round(ms / 1000)} s` : `${Math.floor(ms / 60_000)} min ${Math.round((ms % 60_000) / 1000)} s`);

/** Said while an agent works on a model that the person has changed since: how the two will come together. */
export function meet(began: { doc: string; script: string } | null, now: { doc: string; script: string }, level: string, name: string, offer: Offer | null = null): string | null {
  if (!began || level === "advise") return null;
  if (began.doc !== now.doc) return `You have another file open. What ${name} makes is kept for the one it began with.`;
  if (began.script === now.script) return null;
  if (level !== "do") return `Your changes stay. Nothing new goes in until you keep it.`;
  const both = offer && belongs(offer, now.doc, now.script) ? read(offer.base, now.script, offer.script).changes.filter((c) => c.state === "clash").map((c) => c.title) : [];
  if (both.length) return `You both changed ${both.slice(0, 2).join(" and ")}${both.length > 2 ? ` and ${both.length - 2} more` : ""}. Yours stays, and you can take ${name}'s instead when it is done.`;
  return `Your changes stay. The new version goes in around them.`;
}
