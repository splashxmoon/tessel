/** Your own sheets: a title block drawn as a symbol, a logo, and templates that bring both to every new drawing. */
import type { Doc, Engine, Run } from "./commands.ts";
import type { Blocks, DimStyle } from "./geom.ts";
import { tagsOf, type Sheet } from "./sheet.ts";
import type { Std } from "./tables.ts";

/** A picture as it goes into a PDF: JPEG bytes in base 64, with its size in dots. */
export type Logo = { jpeg: string; w: number; h: number };
export type Template = { name: string; paper: string; portrait: boolean; block: boolean; title: Record<string, string>; logo?: Logo; own?: { name: string; blocks: Blocks }; std?: Std; dims?: Record<string, DimStyle>; /** Every new drawing starts with it. */ always?: boolean };
/** Where templates are kept between drawings. */
export type Store = { all: () => Template[]; put: (l: Template[]) => void };
/** What belongs to the firm and not to one part. */
const FIRM = ["Company", "Drawn by", "Checked by"];

const storeOf = (E: Engine): Store => { if (!E.shell.store) throw new Error("Templates cannot be kept here."); return E.shell.store; };
/** The symbols that make up another one. */
function within(blocks: Blocks, name: string, out: Blocks = {}): Blocks { const b = blocks[name]; if (!b || out[name]) return out; out[name] = b; for (const e of b.ents) if (e.t === "insert") within(blocks, e.name, out); return out; }
/** Symbols that can serve as a title block: they have at least one blank that a sheet knows how to fill. */
export const titleSymbols = (d: Doc) => Object.keys(d.blocks).filter((n) => !d.blocks[n].view && tagsOf(d, n).length);

export function saveTemplate(E: Engine, name: string): Template {
  const n = name.trim(); if (!n) throw new Error("A template needs a name."); const s = E.doc.sheets[Math.max(0, E.tab)]; if (!s) throw new Error("There is no sheet to make a template from. LAYOUT makes one.");
  const store = storeOf(E), old = store.all().find((t) => t.name.toLowerCase() === n.toLowerCase()), t: Template = { name: old?.name ?? n, paper: s.paper, portrait: s.portrait, block: s.block, title: Object.fromEntries(FIRM.flatMap((f) => (s.title[f] ? [[f, s.title[f]]] : []))), ...(E.doc.logo ? { logo: E.doc.logo } : {}), ...(s.own && E.doc.blocks[s.own] ? { own: { name: s.own, blocks: within(E.doc.blocks, s.own) } } : {}), ...(E.doc.std ? { std: E.doc.std } : {}), ...(old?.always ? { always: true } : {}) };
  store.put([...store.all().filter((x) => x !== old && x.name !== t.name), t]); return t;
}
/** Puts a template's title block, logo and names on a sheet, or on what comes when there is none yet. */
export function useTemplate(E: Engine, t: Template, tab = E.tab) {
  let blocks = E.doc.blocks, own = t.own?.name; if (t.own) { let n = 1; while (blocks[own!] && JSON.stringify(blocks[own!]) !== JSON.stringify(t.own.blocks[t.own.name])) own = `${t.own.name} ${++n}`; blocks = { ...t.own.blocks, ...blocks, [own!]: t.own.blocks[t.own.name] }; }
  const on = (s: Sheet): Sheet => { const { own: _, ...rest } = s; return { ...rest, block: t.block, title: { ...s.title, ...t.title }, ...(own ? { own } : {}) }; };
  E.doc = { ...E.doc, blocks, ...(t.logo ? { logo: t.logo } : {}), ...(t.std && !E.doc.std ? { std: t.std } : {}), firm: { title: t.title, block: t.block, paper: t.paper, ...(own ? { own } : {}) }, sheets: E.doc.sheets.map((s, i) => (i === tab || tab < 0 ? on(s) : s)) };
}
/** The template for every new drawing, when this one has nothing of its own yet. */
export function greet(E: Engine) { if (E.doc.sheets.length || E.doc.firm || E.doc.logo) return; const t = E.shell.store?.all().find((x) => x.always); if (t) { useTemplate(E, t); E.print(`Sheets follow your template ${t.name}.`); } }

export const TEMPLATE: Record<string, (E: Engine) => Run> = {
  *TEMPLATE(E) {
    const l = storeOf(E).all(), k = yield* E.key1("Template", ["Save", ...(l.length ? ["Use", "Always", "Delete"] : [])], l.length ? "Use" : "Save"); if (k === "Save") { const t = saveTemplate(E, yield* E.text("Name of the template", "My sheet")); E.print(`Template ${t.name} saved: ${[t.own ? "your own title block" : "the title block", t.logo && "the logo", Object.keys(t.title).length && Object.keys(t.title).join(", ").toLowerCase()].filter(Boolean).join(", ")}.`); return; }
    const n = (yield* E.text(`Which one (${l.map((t) => t.name).join(", ")})`, l[0].name)).trim(), t = l.find((x) => x.name.toLowerCase() === n.toLowerCase()); if (!t) throw new Error(`There is no template "${n}".`);
    if (k === "Use") { useTemplate(E, t); E.print(`${t.name} is on ${E.tab >= 0 ? "this sheet" : E.doc.sheets.length ? "every sheet" : "the sheets to come"}.`); } if (k === "Delete") { storeOf(E).put(l.filter((x) => x !== t)); E.print(`Template ${t.name} deleted. Drawings made with it keep what they have.`); } if (k === "Always") { storeOf(E).put(l.map(({ always: _, ...x }) => (x.name === t.name && !t.always ? { ...x, always: true } : x))); E.print(t.always ? `New drawings no longer start with ${t.name}.` : `Every new drawing starts with ${t.name}.`); }
  },
};
