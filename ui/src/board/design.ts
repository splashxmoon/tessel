/** Reads and starts designs. What is not understood is kept, never dropped. */
import type { Board, Class, Design, Net, Part, Rules, Sheet } from "./types.ts";

const obj = (v: unknown): v is Record<string, unknown> => !!v && typeof v === "object" && !Array.isArray(v);
const list = <T,>(v: unknown, of: (x: T) => T, what: string): T[] => {
  if (v === undefined || v === null) return [];
  if (!Array.isArray(v) || v.some((x) => !obj(x))) throw new Error(`its ${what} are not a list`);
  return v.map((x) => of(x as T));
};
export const fresh = (name = ""): Design => ({
  name, parts: [], nets: [], sheets: [{ name: "Main", wires: [], labels: [], notes: [] }],
  board: { outline: [], thickness: 1.6, layers: 2, copper: 0.035, tracks: [], vias: [], zones: [], texts: [] },
  rules: { clearance: 0.2, track: 0.2, drill: 0.3, via: 0.6, edge: 0.3, classes: {} },
});
/** A design with all that was left out put in, as the core does it. */
export function whole(v: unknown): Design {
  if (!obj(v)) throw new Error("it is no circuit");
  const e = fresh(), d = v as Partial<Design>;
  for (const k of ["board", "rules"] as const) if (d[k] !== undefined && !obj(d[k])) throw new Error(`its ${k} cannot be read`);
  const board = { ...e.board, ...d.board } as Board, rules = { ...e.rules, ...d.rules } as Rules, none: Class = { clearance: null, track: null, amps: null, ohms: null };
  if (!Array.isArray(board.outline)) throw new Error("its board cannot be read");
  const parts = list<Part>(d.parts, (p) => ({ ...({ id: 0, name: "", kind: "", value: "", footprint: "", skip: false, symbol: null, place: null } as unknown as Part), ...p, fields: { ...p.fields } }), "parts");
  const sheets = list<Sheet>(d.sheets, (s) => ({ ...s, name: s.name ?? "", wires: s.wires ?? [], labels: s.labels ?? [], notes: s.notes ?? [] }), "sheets");
  return {
    ...d, name: typeof d.name === "string" ? d.name : "", parts, sheets: sheets.length ? sheets : e.sheets,
    nets: list<Net>(d.nets, (n) => ({ ...n, name: n.name ?? "", class: n.class ?? "", pins: n.pins ?? [] }), "nets"),
    board: { ...board, tracks: list(board.tracks, (x) => x, "tracks"), vias: list(board.vias, (x) => x, "vias"), zones: list(board.zones, (x) => x, "zones"), texts: list(board.texts, (x) => x, "words") },
    rules: { ...rules, classes: Object.fromEntries(Object.entries(rules.classes ?? {}).map(([k, c]) => [k, { ...none, ...c }])) },
  };
}
/** What is kept in a project, read. An empty text is a project without a circuit. */
export function read(text: string): { design: Design; why: null } | { design: null; why: string } {
  if (!text.trim()) return { design: fresh(), why: null };
  try { return { design: whole(JSON.parse(text)), why: null }; } catch (e) {
    return { design: null, why: e instanceof SyntaxError ? "it is cut short or damaged" : (e as Error).message };
  }
}
/** Nothing was drawn or placed yet. */
export const blank = (d: Design) => !d.parts.length && !d.nets.length && !d.board.outline.length && !d.board.tracks.length && !d.board.texts.length;
