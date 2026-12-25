/** Words with drafting symbols in them. The symbols are drawn as lines, so screen, PDF and DXF show the same ones. */
type P = [number, number];
type Words = { at: P; h: number; rot: number; text: string; align?: number };
export type Marks = { lines: P[][]; fills: P[][]; texts: Words[] };

const NARROW = "278 278 355 556 556 889 667 191 333 333 389 584 278 333 278 278 556 556 556 556 556 556 556 556 556 556 278 278 584 584 584 556 1015 667 667 722 722 667 611 778 722 278 500 667 556 833 722 778 667 778 722 667 611 722 667 944 667 667 611 278 278 278 469 556 333 556 556 500 556 556 278 556 556 222 222 500 222 833 556 556 556 556 333 500 278 556 500 722 500 500 500 334 260 334 584".split(" ").map(Number);
const REST: Record<string, number> = { "Ø": 778, "⌀": 778, "°": 400, "±": 584, "×": 584, "÷": 584, "¼": 834, "½": 834, "¾": 834, "¹": 333, "²": 333, "³": 333, "ß": 611, "Æ": 1000, "æ": 889, "ø": 611, "‚": 222, "„": 333, "…": 1000, "‰": 1000, "‹": 333, "›": 333, "Œ": 1000, "œ": 944, "‘": 222, "’": 222, "“": 333, "”": 333, "•": 350, "—": 1000, "™": 1000, "®": 737, "©": 737 };
const wideOf = (c: string): number => NARROW[c.charCodeAt(0) - 32] ?? REST[c] ?? (c > "\u2e7f" ? 1000 : (() => { const b = c.normalize("NFD")[0]; return b === c ? 556 : wideOf(b); })());
/** The width of some words in Helvetica at size 1, from its published character widths. */
export const helvetica = (s: string) => [...s].reduce((n, c) => n + wideOf(c), 0) / 1000;
/** Capitals are `h` tall, which is 0.72 of the size of the letters. */
const plainWidth = (s: string, h: number) => (helvetica(s) * h) / 0.72;

const ring = (x: number, y: number, r: number, from = 0, to = 360): P[] => { const n = Math.max(6, Math.round(Math.abs(to - from) / 12)); return Array.from({ length: n + 1 }, (_, i) => { const a = ((from + ((to - from) * i) / n) * Math.PI) / 180; return [x + r * Math.cos(a), y + r * Math.sin(a)]; }); };
/** Each symbol: its width for a letter one unit tall, its lines, and what is filled. */
type Glyph = { w: number; l: P[][]; f?: P[][] };
const arrowUp = (x: number, y: number, dx: number, dy: number, s = 0.3): P[] => { const l = Math.hypot(dx, dy), u: P = [dx / l, dy / l]; return [[x, y], [x - u[0] * s - u[1] * s * 0.35, y - u[1] * s + u[0] * s * 0.35], [x - u[0] * s + u[1] * s * 0.35, y - u[1] * s - u[0] * s * 0.35]]; };
export const GLYPHS: Record<string, Glyph> = {
  "⏤": { w: 1.2, l: [[[0.1, 0.5], [1.1, 0.5]]] },
  "⏥": { w: 1.4, l: [[[0.05, 0.15], [0.95, 0.15], [1.35, 0.85], [0.45, 0.85], [0.05, 0.15]]] },
  "○": { w: 1.1, l: [ring(0.55, 0.5, 0.45)] },
  "⌭": { w: 1.3, l: [ring(0.65, 0.5, 0.3), [[0.1, 0], [0.6, 1]], [[0.7, 0], [1.2, 1]]] },
  "⌒": { w: 1.3, l: [ring(0.65, 0.2, 0.55, 0, 180)] },
  "⌓": { w: 1.3, l: [[...ring(0.65, 0.2, 0.55, 0, 180), [1.2, 0.2]]] },
  "∠": { w: 1.2, l: [[[1.1, 0.1], [0.1, 0.1], [0.95, 0.9]]] },
  "⟂": { w: 1.2, l: [[[0.1, 0.05], [1.1, 0.05]], [[0.6, 0.05], [0.6, 0.95]]] },
  "∥": { w: 1, l: [[[0.1, 0], [0.55, 1]], [[0.45, 0], [0.9, 1]]] },
  "⌖": { w: 1.3, l: [ring(0.65, 0.5, 0.36), [[0.05, 0.5], [1.25, 0.5]], [[0.65, -0.1], [0.65, 1.1]]] },
  "◎": { w: 1.2, l: [ring(0.6, 0.5, 0.5), ring(0.6, 0.5, 0.26)] },
  "⌯": { w: 1.2, l: [[[0.3, 0.85], [0.9, 0.85]], [[0.05, 0.5], [1.15, 0.5]], [[0.3, 0.15], [0.9, 0.15]]] },
  "↗": { w: 1, l: [[[0.1, 0.05], [0.8, 0.9]]], f: [arrowUp(0.85, 0.96, 0.7, 0.85)] },
  "⌰": { w: 1.6, l: [[[0.1, 0.05], [0.7, 0.9]], [[0.7, 0.05], [1.3, 0.9]], [[0.1, 0.05], [0.7, 0.05]]], f: [arrowUp(0.75, 0.96, 0.6, 0.85), arrowUp(1.35, 0.96, 0.6, 0.85)] },
  "⌀": { w: 1.1, l: [ring(0.55, 0.5, 0.4), [[0.2, -0.05], [0.9, 1.05]]] },
  "⌴": { w: 1.3, l: [[[0.1, 0.85], [0.1, 0.1], [1.2, 0.1], [1.2, 0.85]]] },
  "⌵": { w: 1.3, l: [[[0.1, 0.9], [0.65, 0.1], [1.2, 0.9]]] },
  "↧": { w: 1.1, l: [[[0.15, 1], [0.95, 1]], [[0.55, 1], [0.55, 0.25]]], f: [arrowUp(0.55, 0, 0, -1, 0.36)] },
  "□": { w: 1.1, l: [[[0.1, 0.05], [1, 0.05], [1, 0.95], [0.1, 0.95], [0.1, 0.05]]] },
  "↔": { w: 1.5, l: [[[0.3, 0.5], [1.2, 0.5]]], f: [arrowUp(0.05, 0.5, -1, 0), arrowUp(1.45, 0.5, 1, 0)] },
};
/** Letters in a circle, the material modifiers. */
export const CIRCLED: Record<string, string> = { "Ⓜ": "M", "Ⓛ": "L", "Ⓕ": "F", "Ⓟ": "P", "Ⓣ": "T", "Ⓤ": "U", "Ⓢ": "S", "Ⓔ": "E", "Ⓡ": "R" };
const SPECIAL = new RegExp(`[${Object.keys(GLYPHS).filter((k) => k !== "⌀").join("")}${Object.keys(CIRCLED).join("")}]`), ALL = new RegExp(`([${Object.keys(GLYPHS).filter((k) => k !== "⌀").join("")}${Object.keys(CIRCLED).join("")}])`);
/** Whether some words need drawing by `rich`. Ordinary fonts have the diameter sign. */
export const hasGlyph = (s: string) => SPECIAL.test(s);
const CIRC = 1.5;
export const richWidth = (s: string, h: number) => Math.max(...s.split("\n").map((r) => r.split(ALL).reduce((n, t) => n + (GLYPHS[t] ? (GLYPHS[t].w + 0.12) * h : CIRCLED[t] ? CIRC * h : plainWidth(t, h)), 0)));
/** Words with symbols, `at` on the first baseline, as lines, filled shapes and plain words. */
export function rich(t: Words): Marks {
  const out: Marks = { lines: [], fills: [], texts: [] }, c = Math.cos(t.rot), s = Math.sin(t.rot), h = t.h, go = (x: number, y: number): P => [t.at[0] + x * c - y * s, t.at[1] + x * s + y * c];
  t.text.split("\n").forEach((row, i) => {
    let x = -richWidth(row, h) * (t.align ?? 0); const y = -i * h * 1.5;
    for (const k of row.split(ALL)) {
      if (!k) continue; const g = GLYPHS[k];
      if (g) { const put = (l: P[]) => l.map((p) => go(x + p[0] * h, y + p[1] * h)); out.lines.push(...g.l.map(put)); out.fills.push(...(g.f ?? []).map(put)); x += (g.w + 0.12) * h; continue; }
      if (CIRCLED[k]) { const m = x + (CIRC * h) / 2; out.lines.push(ring(0, 0, 0.68 * h).map((p) => go(m + p[0], y + h / 2 + p[1]))); out.texts.push({ at: go(m, y + h * 0.18), h: h * 0.64, rot: t.rot, text: CIRCLED[k], align: 0.5 }); x += CIRC * h; continue; }
      if (k.trim()) out.texts.push({ at: go(x, y), h, rot: t.rot, text: k, align: 0 }); x += plainWidth(k, h);
    }
  });
  return out;
}
