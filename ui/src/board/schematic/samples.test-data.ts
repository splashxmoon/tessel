/** Symbols and circuits for the tests. */
import type { Design, P, Part, PinKind, Symbol } from "../types.ts";
import { plainBox } from "./symbols.ts";

const g = 2.54;
const EMPTY: Omit<Design, "name" | "parts" | "nets" | "sheets"> = { board: { outline: [], thickness: 1.6, layers: 2, copper: 0.035, tracks: [], vias: [], zones: [], texts: [] }, rules: { clearance: 0.2, track: 0.2, drill: 0.3, via: 0.6, edge: 0.3, classes: {} } };
type Q = [string, string, number, number, number, PinKind?];
const sym = (kind: string, prefix: string, pins: Q[], lines: P[][], circles: [P, number][] = []): Symbol => ({ kind, label: kind, prefix, footprints: [], circles, lines, pins: pins.map(([pin, name, x, y, turn, does]) => ({ pin, name, at: [x * g, y * g], turn, does: does ?? "passive" })) });
export function ic(kind: string, left: [string, PinKind][], right: [string, PinKind][]): Symbol {
  const s = plainBox(kind, Array.from({ length: Math.max(left.length, right.length) * 2 }, (_, i) => String(i + 1))), n = Math.max(left.length, right.length);
  return { ...s, pins: s.pins.map((p, i) => { const [name, does] = (i < n ? left[i] : right[i - n]) ?? ["NC", "unused"]; return { ...p, name, does }; }) };
}
export const SYMBOLS: Symbol[] = [
  sym("resistor", "R", [["1", "", -2, 0, 180], ["2", "", 2, 0, 0]], [[[-2.54, 1], [2.54, 1], [2.54, -1], [-2.54, -1], [-2.54, 1]], [[-5.08, 0], [-2.54, 0]], [[2.54, 0], [5.08, 0]]]),
  sym("capacitor", "C", [["1", "", 0, 1, 90], ["2", "", 0, -1, 270]], [[[-1.8, 0.5], [1.8, 0.5]], [[-1.8, -0.5], [1.8, -0.5]], [[0, 2.54], [0, 0.5]], [[0, -2.54], [0, -0.5]]]),
  sym("led", "D", [["1", "K", 1, 0, 0], ["2", "A", -1, 0, 180]], [[[-1, 1.2], [1, 0], [-1, -1.2], [-1, 1.2]], [[1, 1.2], [1, -1.2]], [[-2.54, 0], [-1, 0]], [[1, 0], [2.54, 0]]]),
  sym("npn", "Q", [["1", "B", -2, 0, 180, "input"], ["2", "E", 1, -2, 270], ["3", "C", 1, 2, 90]], [[[-5.08, 0], [-0.6, 0]], [[-0.6, 1.6], [-0.6, -1.6]], [[-0.6, 0.6], [2.54, 2.5], [2.54, 5.08]], [[-0.6, -0.6], [2.54, -2.5], [2.54, -5.08]]], [[[0.6, 0], 3]]),
  sym("opamp", "U", [["1", "OUT", 3, 0, 0, "output"], ["2", "V-", 0, -3, 270, "power_in"], ["3", "IN+", -3, 1, 180, "input"], ["4", "IN-", -3, -1, 180, "input"], ["5", "V+", 0, 3, 90, "power_in"]], [[[-5.08, 5.08], [-5.08, -5.08], [5.08, 0], [-5.08, 5.08]], [[-7.62, 2.54], [-5.08, 2.54]], [[-7.62, -2.54], [-5.08, -2.54]], [[5.08, 0], [7.62, 0]], [[0, 7.62], [0, 2.54]], [[0, -7.62], [0, -2.54]]]),
  sym("connector_2", "J", [["1", "", 1, 0, 0], ["2", "", 1, -1, 0]], [[[-1.27, 1.27], [1.27, 1.27], [1.27, -3.81], [-1.27, -3.81], [-1.27, 1.27]]]),
  ic("regulator", [["VIN", "power_in"], ["GND", "power_in"]], [["VOUT", "power_out"]]),
  ic("mcu", [["VCC", "power_in"], ["RST", "input"], ["IN1", "input"], ["IN2", "input"], ["SDA", "both"], ["SCL", "both"], ["GND", "power_in"], ["GND", "power_in"]], [["TX", "output"], ["RX", "input"], ["P1", "output"], ["P2", "output"], ["P3", "output"], ["P4", "output"], ["XT1", "both"], ["XT2", "both"]]),
];
export const part = (id: number, name: string, kind: string, at?: P, turn = 0, value = "", sheet = 0): Part => ({ id, name, kind, value, footprint: "", fields: {}, skip: false, symbol: at ? { sheet, at: [at[0] * g, at[1] * g], turn, mirror: false } : null, place: null });
/** Pins are written "R1.1", by the names of the parts. */
export function design(parts: Part[], nets: Record<string, string> = {}, sheets = 1): Design {
  const id = new Map(parts.map((p) => [p.name, p.id]));
  return { ...EMPTY, name: "Test", parts, nets: Object.entries(nets).map(([name, l]) => ({ name, class: "", pins: l.split(" ").filter(Boolean).map((x) => { const [a, pin] = x.split("."); return { part: id.get(a)!, pin }; }) })), sheets: Array.from({ length: sheets }, (_, i) => ({ name: i ? `Sheet ${i + 1}` : "Main", wires: [], labels: [], notes: [] })) };
}
export const pt = (x: number, y: number): P => [Math.round(x * g * 1e4) / 1e4, Math.round(y * g * 1e4) / 1e4];

/** A regulator, a small processor, an amplifier, a light with its transistor and what goes round them. */
export const BOARD = () => design([
  part(1, "J1", "connector_2"), part(2, "U1", "regulator", undefined, 0, "AMS1117-3.3"), part(3, "C1", "capacitor", undefined, 0, "10u"), part(4, "C2", "capacitor", undefined, 0, "22u"), part(5, "U2", "mcu", undefined, 0, "ATtiny1614"),
  part(6, "C3", "capacitor", undefined, 0, "100n"), part(7, "R1", "resistor", undefined, 0, "10k"), part(8, "R2", "resistor", undefined, 0, "1k"), part(9, "Q1", "npn", undefined, 0, "2N3904"), part(10, "D1", "led", undefined, 0, "Red"), part(11, "R3", "resistor", undefined, 0, "330"),
  part(12, "U3", "opamp", undefined, 0, "MCP6001"), part(13, "R4", "resistor", undefined, 0, "10k"), part(14, "R5", "resistor", undefined, 0, "100k"), part(15, "J2", "connector_2", undefined, 0, "Sensor"), part(16, "C4", "capacitor", undefined, 0, "1u"),
], {
  "+5V": "J1.1 U1.1 C1.1 R3.1", GND: "J1.2 U1.2 C1.2 C2.2 U2.7 U2.8 C3.2 Q1.2 U3.2 R4.2 J2.2", "+3V3": "U1.3 C2.1 U2.1 C3.1 R1.1 U3.5", RESET: "U2.2 R1.2", DRIVE: "U2.11 R2.1", N1: "R2.2 Q1.1", N2: "Q1.3 D1.1", N3: "D1.2 R3.2",
  SENSE: "J2.1 C4.1", N4: "C4.2 U3.3", N5: "U3.4 R4.1 R5.1", AMP: "U3.1 R5.2 U2.3",
});
/** Many blocks of eleven parts, to measure with. */
export function many(n: number, laid = false): Design {
  const parts: Part[] = [], nets: Record<string, string[]> = { GND: [], VCC: [] }; let id = 0;
  for (let b = 0; parts.length < n; b++) {
    const add = (name: string, kind: string, x: number, y: number, turn = 0) => { if (parts.length >= n) return; id++; parts.push(part(id, name, kind, laid ? [(b % 8) * 60 + x, -Math.floor(b / 8) * 40 + y] : undefined, turn, "1k")); };
    const u = `U${b}`; add(u, "mcu", 0, 0); for (let i = 0; i < 6; i++) add(`R${b}_${i}`, "resistor", 14, 3 - i * 3); for (let i = 0; i < 4; i++) add(`C${b}_${i}`, "capacitor", 24 + i * 5, 2);
    const have = new Set(parts.map((p) => p.name)), net = (k: string, ...l: string[]) => { for (const x of l) if (have.has(x.split(".")[0])) (nets[k] ??= []).push(x); };
    net("VCC", `${u}.1`, `C${b}_0.1`, `R${b}_5.1`); net("GND", `${u}.7`, `${u}.8`, ...[0, 1, 2, 3].map((i) => `C${b}_${i}.2`));
    for (let i = 0; i < 4; i++) net(`A${b}_${i}`, `${u}.${9 + i}`, `R${b}_${i}.1`); for (let i = 0; i < 3; i++) net(`B${b}_${i}`, `R${b}_${i}.2`, `C${b}_${i + 1}.1`); net(`L${b}`, `R${b}_3.2`, `R${b}_4.1`); if (b) net(`L${b - 1}`, `${u}.3`); net(`Z${b}`, `R${b}_5.2`, `${u}.2`);
  }
  return design(parts, Object.fromEntries(Object.entries(nets).filter(([, l]) => l.length).map(([k, l]) => [k, l.join(" ")])));
}
