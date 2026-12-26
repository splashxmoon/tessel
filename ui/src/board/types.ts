/** The electronics design, as src/board/mod.rs has it. Millimetres, x right, y up, degrees turning left. */
import { call } from "@/lib/api";

export type P = [number, number];
export type Part = {
  id: number; name: string; kind: string; value: string; footprint: string; fields: Record<string, string>; skip: boolean;
  symbol: { sheet: number; at: P; turn: number; mirror: boolean } | null;
  place: { at: P; turn: number; back: boolean; /** Held by the person: nothing automatic moves it. */ fixed: boolean } | null;
};
export type Pin = { part: number; pin: string };
export type Net = { name: string; class: string; pins: Pin[] };
export type Label = { text: string; at: P; turn: number };
export type Sheet = { name: string; wires: { net: string; path: P[] }[]; labels: Label[]; notes: Label[] };
export type Track = { net: string; layer: number; width: number; path: P[]; fixed: boolean };
export type Via = { net: string; at: P; drill: number; size: number; fixed: boolean };
export type Zone = { net: string; layer: number; outline: P[] };
export type Board = {
  /** The edge first, then the holes cut in it. */ outline: P[][]; thickness: number; /** Layer 0 is the front, the last is the back. */ layers: number; copper: number;
  tracks: Track[]; vias: Via[]; zones: Zone[]; texts: (Label & { height: number; back: boolean })[];
};
export type Class = { clearance: number | null; track: number | null; amps: number | null; ohms: number | null };
export type Rules = { clearance: number; track: number; drill: number; via: number; edge: number; classes: Record<string, Class> };
export type Design = { name: string; parts: Part[]; nets: Net[]; sheets: Sheet[]; board: Board; rules: Rules;
  /** Came with the design, from another program or the person's own. They go before the library's of the same name. */ footprints?: Footprint[]; symbols?: Symbol[] };

export type PinKind = "passive" | "input" | "output" | "both" | "open_drain" | "power_in" | "power_out" | "unused";
export type Symbol = { kind: string; label: string; prefix: string; pins: { pin: string; name: string; at: P; turn: number; does: PinKind }[]; lines: P[][]; circles: [P, number][]; footprints: string[] };
export type Footprint = { name: string; pads: { pin: string; at: P; size: P; turn: number; round: number; drill: number; /** The hole's width and height when it is oval. */ slot?: P; bare: boolean }[]; silk: P[][]; court: P[]; body: [number, number, number] };
export type Finding = { /** Stops it from working or being made. */ bad: boolean; rule: string; says: string; parts: number[]; nets: string[]; at: P | null; layer: number | null };

export const EMPTY: Design = {
  name: "", parts: [], nets: [], sheets: [{ name: "Main", wires: [], labels: [], notes: [] }],
  board: { outline: [], thickness: 1.6, layers: 2, copper: 0.035, tracks: [], vias: [], zones: [], texts: [] },
  rules: { clearance: 0.2, track: 0.2, drill: 0.3, via: 0.6, edge: 0.3, classes: {} },
};

/** What is chosen, shared by every page, so a part picked on the diagram is picked on the board. */
export type Pick = { parts: number[]; nets: string[] };

/** What every electronics page is given. */
export type PageProps = {
  design: Design;
  /** One step that undo takes back, named as in "Moved R1". */
  change: (next: Design, label: string) => void;
  pick: Pick; setPick: (p: Pick) => void;
  /** The room the panels at the sides take. */
  inset: { left: number; right: number };
  /** Whether the right side panel is shown: a page draws its own there, as `aside.panel.side`. */
  side: boolean;
  dark: boolean; locked: boolean; say: (text: string, bad?: boolean) => void;
  /** Puts lines at the end of the model's script and shows the model. */
  add?: (script: string, label: string) => void;
};

export type Area = "library" | "check" | "route" | "spice" | "fab" | "physical";
/** Asks the core. `long` work can be stopped, and starting it again stops the one before. */
export const ask = <T,>(area: Area, what: string, design: Design | null, more: object = {}, long = false) => call<T>("board", { ...more, area, do: what, design, long });
export const halt = (area: Area) => call("board_stop", { area });
