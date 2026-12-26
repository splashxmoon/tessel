import type { GoalsPoll } from "./goals";
import type { Spinner, Spun } from "./motion";
import type { ExplorePoll } from "./explore";
import type { Level, Offer } from "./suggest";
import type { SimId, SimPoll, StressState } from "./sim";

/** The Rust core. In the app it is a direct call; in the browser (development) a local server. */
type Tauri = { core: { invoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> } };
const tauri = (window as unknown as { __TAURI__?: Tauri }).__TAURI__;
export const inApp = !!tauri;

async function http(kind: string, name: string, args: unknown) {
  const r = await fetch(`/api/${kind}/${name}`, { method: "POST", body: JSON.stringify(args ?? {}) });
  if (!r.ok) throw new Error(await r.text());
  return r;
}
const fail = (e: unknown) => new Error(e instanceof Error ? e.message : String(e));

export async function call<T = null>(name: string, args: Record<string, unknown> = {}): Promise<T> {
  try {
    if (tauri) return await tauri.core.invoke<T>("call", { name, args });
    return (await (await http("call", name, args)).json()) as T;
  } catch (e) {
    throw fail(e);
  }
}
export async function bin(name: string): Promise<ArrayBuffer> {
  try {
    if (tauri) return await tauri.core.invoke<ArrayBuffer>("bin", { name });
    return await (await http("bin", name, {})).arrayBuffer();
  } catch (e) {
    throw fail(e);
  }
}
/** Ask where to save or what to open. Null when the person cancels. */
export const pickSave = (name: string) => shell<string | null>("pick_save", { name });
export const pickOpen = (kind: "model" | "dxf" | "cad" | "settings" | "board" = "model") => shell<string | null>("pick_open", { kind });
export const openUrl = (url: string) => shell<null>("open_url", { url });
/** Show a file in Finder, or open it in the program that owns it. */
export const reveal = (path: string) => shell<null>("reveal", { path });
/** Files the computer asked Tessel to open since the last time this was asked. */
export const handed = () => shell<string[] | null>("opened", {}).then((l) => l ?? []);
/** Everything is kept: the window may close. */
export const bye = () => { if (inApp) void shell("closed", {}); };
/** Colour what is behind the page like the page. */
export const tone = (dark: boolean) => { if (inApp) void shell("tone", { dark }); };
/** Small things this window remembers, like the width of a panel. */
export function recall<T>(key: string, or: T): T {
  try { const v = localStorage.getItem(key); return v === null ? or : (JSON.parse(v) as T); } catch { return or; }
}
export const keep = (key: string, v: unknown) => localStorage.setItem(key, JSON.stringify(v));
async function shell<T>(name: string, args: Record<string, unknown>): Promise<T> {
  try {
    if (tauri) return await tauri.core.invoke<T>(name, args);
    return (await (await http("shell", name, args)).json()) as T;
  } catch (e) {
    throw fail(e);
  }
}

/** A place in a script as the core counts it. */
export const bytes = (s: string) => new TextEncoder().encode(s).length;
export type Vec3 = [number, number, number];
export type Param = { name: string; value: number; min: number; max: number; whole: boolean };
/** What the mates leave a part free to do, and where they took it from: turned by `lin`, then moved by `at`. */
export type Free = { part: string; still: boolean; left: number; ways: string[]; lin: [Vec3, Vec3, Vec3]; at: Vec3; /** The same as motions about `mid`: a shift in mm and a turn in radians. */ moves?: number[][]; mid?: Vec3 };
/** What the script says about parts beyond their shape: catalogue items by part number, notes, groups and the order of building. */
export type Kept = { stock: [number, { family: string; size: string; code: string }][]; bought: [string, string][]; remarks: [string, string][]; groups: { name: string; parts: string[] }[]; order: { parts: string[]; say: string }[] };
export type Reference = { name: string; plane: boolean; p: Vec3; n: Vec3 };
import type { Thread } from "./sizes";
export type Extra = {
  refs: Reference[]; table: { active: string; sets: string[] } | null;
  /** Numbers the script works out at its top level, by variable. */
  worked: [string, number][]; free: Free[];
  kept?: Kept;
  /** Why this is not the whole model, when it was rolled back. */
  rolled: string | null;
  /** Parts that are sheet metal or a frame of bars (lib/sheet.ts). */
  work?: import("./sheet.ts").Work[];
  /** Screw threads, for the view to mark. */
  threads?: Thread[];
};
/** How two parts sit: how far apart at the closest, or what they share. */
export type Pair = { a: number; b: number; gap: number; clash_mm3: number };
export type ModelInfo = {
  parts: { name: string; color: Vec3; triangles: number; /** Seen, not printed. */ aid?: boolean; /** Every step of it can be made with true curves. */ exact?: boolean; /** The step that can't, where exact shapes are made at all. */ lost?: string | null }[];
  params: Param[];
  log: string[];
  min: Vec3;
  max: Vec3;
  volume: number;
  extra: Extra;
  /** How many joints it has to move by; null when nothing was said about moving. */
  joints: number | null;
  /** How far each part goes when the view is pulled all the way apart. */
  explode: Vec3[];
};
/** What the core measures on the finished model. */
export type Round = { hole: boolean; diameter: number; from: Vec3; to: Vec3 };
export type Facts = {
  parts: { name: string; material?: string; density?: number | null; volume_mm3: number; centre: Vec3; loose: unknown[]; rounds: Round[] }[];
  clashes: { a: number; b: number; volume_mm3: number }[]; gaps: [number, number, number][];
  volume_mm3: number; centre: Vec3;
};
export type Machine = { name: string; bed: Vec3; bambu: boolean; avoid: [number, number]; closed: boolean; bed_heat: number; nozzle: number; nozzle_heat: number; speed: number; tools: number; own: boolean };
export type Material = { name: string; density: number; nozzle: number; bed: number; kind: string; range: [number, number]; own: boolean };
export type Fix = { label: string; act: "lay" | "spin" | "supports" | "brim" | "scale" | "copies" | "apart" | "petg" | "ask"; value: number };
export type Issue = { level: "stop" | "warn" | "info" | "ok"; title: string; detail: string; piece: number | null; mark: "overhang" | "thin" | null; fixes: Fix[] };
export type Check = {
  size: Vec3; volume_cm3: number; solid_grams: number; bed_contact_mm2: number;
  overhang_mm2: number; thinnest_mm: number; bodies: number; issues: Issue[]; blocked: boolean;
};
export type Choice = { id: string; label: string; about: string; efforts: string[] };
export type Account = { id: string; tool: string; label: string; dir: string; ready: boolean; detail: string; models?: Choice[] };
/** A file given to the agent. The thumbnail is only for showing it here. */
export type Attached = { id: string; name: string; kind: "picture" | "mesh" | "pdf" | "text"; about?: string; thumb?: string };
export type Skill = { name: string; about: string };
export type ChatItem = {
  kind: "say" | "step" | "error" | "note";
  /** What was chosen on the model when this was sent, in a few words. */
  about?: string | null;
  who?: "You" | "Designer" | "Reviewer";
  text?: string; files?: Attached[] | null;
  id?: number; name?: string; summary?: string; input?: string; output?: string; error?: string;
  state?: "running" | "success" | "error"; at?: number; took?: number;
};
/** A past chat, as the list shows it. */
export type ChatHead = { id: string; title: string; created: number; used: number; deleted: number; preview: string; model: boolean; news: boolean };
export type ChatList = { chats: ChatHead[]; deleted: ChatHead[]; broken: number; total: number };
export type FlowReport = {
  /** Figures the run cannot support, each "name: why". */
  withheld?: string[];
  drag_n: number; lift_n: number; side_n: number; cd: number; cl: number; frontal_area_mm2: number;
  reynolds: number; reynolds_simulated: number; unsteadiness: number; settled: boolean;
  grid: Vec3; cell_mm: number; seconds: number; notes: string[];
  /** What worked it out, and what each turning part did. */
  device: "gpu" | "cpu"; spinners: Spun[];
};
export type PrinterStatus = {
  online: boolean; state: string; percent: number; minutes_left: number; layer: number; layers: number;
  nozzle: number; nozzle_target: number; bed: number; bed_target: number; file: string; error: string;
  ams: { slot: number; material: string; color: string }[];
  /** The spool holder's filament, the nozzle in mm (0 unsaid), and seconds since it was heard. */
  spool: string; nozzle_size: number; heard: number;
};
export type PrinterState = {
  printer: { name: string; ip: string; serial: string; model: string; has_code: boolean } | null;
  busy: string; error: string | null; status: PrinterStatus | null;
  /** Minutes and grams of the last file made for it, by Bambu's own slicer. */
  made: [number, number] | null;
};
/** `kinds` has minutes and grams per kind of line, in the order of PATH_NAMES. */
export type SliceSummary = { layers: number; height: number; minutes: number; grams: number; metres: number; kinds: [number, number][];
  /** Grams of each filament, how often it changes, and the grams that throws away. */
  tools: number[]; changes: number; waste: number; notes: string[] };
export type Poll = {
  slice: { running: boolean; error: string | null; summary: SliceSummary | null };
  /** `fits`: it was run on the model on show. */
  flow: { fits: boolean; running: boolean; progress: number; history: [number, number][]; field: number; report: FlowReport | null; error: string | null; direction: string; /** The parts that turned in the run, and "gpu" when it was a fast preview. */ spinners: Spinner[]; device: string };
  stress: StressState;
  sims: Record<SimId, SimPoll>;
  goals: GoalsPoll;
  chat: {
    /** The chat on show, the one the agent works in, and one with an answer not seen yet. */
    /** How much the agent may do in this run, whose model came in last, and the suggestion of the chat on show. */
    level: Level; scriptOf: string; offer: { rev: number; state: Offer["state"]; whole: boolean } | null;
    /** The same for a circuit. */
    circuit: { rev: number; state: Offer["state"]; whole: boolean; level: Level; doc: string } | null;
    id: string; title: string; work: { id: string; title: string } | null; news: { id: string; title: string } | null;
    running: boolean; status: string; clock?: string; from: number; items: ChatItem[]; rev: number; script: string | null; draw: { id: number; script: string } | null;
    /** The answer being written, the kind of block it is in, and a drawing's commands so far. */
    typing: string; kind: "" | "rhai" | "draft" | "circuit" | "flow" | "stress" | "goals" | SimId; sketching: string;
    /** The model being written: its text, the step on show, and the number of the picture of it. */
    live: { script: string; line: string; row: number; rev: number; /** Which of the steps written so far is on show, and the ms the one being built has taken. */ step: number; steps: number; took: number } | null };
  printer: PrinterState;
  explore: ExplorePoll;
};
export type Start = {
  version: string; script: string | null; drawing: unknown; prefs: Prefs | null; examples: { name: string; script: string }[];
  language: string; machines: Machine[]; materials: Material[]; slicer: string | null; printer: PrinterState;
};
export type SliceSettings = { layer: number; walls: number; infill: number; shells: number; supports: boolean; brim: boolean;
  /** mm/s, or 0 for the printer's own pace. */
  speed: number;
  top: number | null; bottom: number | null; pattern: string; adaptive: boolean; first: number; seam: string; ironing: boolean; thin: boolean;
  support_style: string; support_angle: number; support_bed_only: boolean; bridge: number; brim_width: number; raft: number; foot: number; xy: number; flow: number };
export type FlowSettings = { direction: string; speed: number; fluid: string; cells: number; ground: boolean; passes: number };
export type Prefs = {
  machine: string; material: string; slice: SliceSettings; flow: FlowSettings;
  account: string; model: string; review: boolean;
  /** How hard the agent thinks; empty for the model's own default. */
  effort: string;
  /** The agent may look things up online, and the skills it should leave alone. */
  web: boolean; skillsOff: string[];
  /** How much the agent does by itself. */
  level: Level;
  /** What a kilogram of each material costs. */
  price: Record<string, number>;
};
export const DEFAULTS: Prefs = {
  machine: "Bambu Lab A1", material: "PLA",
  slice: { layer: 0.2, walls: 3, infill: 15, shells: 4, supports: false, brim: false, speed: 0,
    top: null, bottom: null, pattern: "lines", adaptive: false, first: 0, seam: "aligned", ironing: false, thin: true,
    support_style: "normal", support_angle: 50, support_bed_only: false, bridge: 10, brim_width: 5, raft: 0, foot: 0.1, xy: 0, flow: 1 },
  flow: { direction: "+x", speed: 20, fluid: "air", cells: 32, ground: false, passes: 2 },
  account: "", model: "", effort: "high", review: true, web: true, skillsOff: [], price: {}, level: "suggest",
};
