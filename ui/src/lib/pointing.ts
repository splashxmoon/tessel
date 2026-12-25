/** Pointing both ways: places an agent names in its answer, and the short answers it offers to a question of its own. */
import type { V3 } from "./spots.ts";

export type Pointed = { kind: "part"; name: string; at: V3 | null } | { kind: "size"; name: string };

/** What a link of the agent's points at: place:part, place:part@x,y,z or size:name. Null when it is none of them. */
export function pointed(url: string): Pointed | null {
  const m = url.match(/^(place|size):([^@]*)(?:@(.*))?$/);
  if (!m) return null;
  let name = m[2];
  try { name = decodeURIComponent(name); } catch { /* a bare % is part of the name */ }
  name = name.replace(/_/g, " ").trim();
  if (m[1] === "size") return name ? { kind: "size", name } : null;
  const n = m[3]?.split(",").map((s) => (s.trim() ? Number(s) : NaN));
  const at = n?.length === 3 && n.every(Number.isFinite) ? (n as V3) : null;
  // A place that cannot be read must not light up somewhere else.
  if (m[3] !== undefined && !at) return null;
  return name || at ? { kind: "part", name, at } : null;
}

const flat = (s: string) => s.replace(/_/g, " ").trim().toLowerCase();
/** The part or size meant: a name as it is, or without its underscores and capitals. -1 when there is none. */
export const named = (names: string[], name: string) => { const i = names.indexOf(name); return i >= 0 ? i : names.findIndex((n) => flat(n) === flat(name)); };

/** Without the links only Tessel can follow, to paste elsewhere. */
export const bare = (text: string) => text.replace(/\[([^\]]+)\]\((?:place|size):[^)\n]+\)/g, "$1");

/** The answers to choose from when a message ends in a question with a short list, or none. */
export function choices(text: string): string[] {
  // Tessel puts how the goals stand under an answer: that is not part of the question.
  const lines = bare(text).replace(/\n+\d+ of \d+ goals met[\s\S]*$/, "").split("\n").map((l) => l.trim()).filter(Boolean), out: string[] = [];
  while (lines.length) {
    const m = lines.at(-1)!.match(/^(?:[-*•]|\d+[.)])\s+(.*)/);
    if (!m) break;
    out.unshift(m[1].replace(/\*\*|`/g, "").trim());
    lines.pop();
  }
  const asks = /\?["”*]*$/.test(lines.at(-1) ?? "");
  return asks && out.length >= 2 && out.length <= 4 && out.every((o) => o && o.length <= 80) ? out : [];
}
