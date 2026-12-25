/**
 * Keys and mouse buttons for people who come from another program.
 *
 * Sources: Onshape's own list, cad.onshape.com/help/Content/shortcut_keys.htm; Fusion's, autodesk.com/shortcuts/fusion-360;
 * SolidWorks' middle button, help.solidworks.com/2021/English/SolidWorks/sldworks/r_Middle_Mouse_Button.htm (read December 2026).
 * Only keys that have a match here are taken over; all can be changed one by one.
 */
import type { Changed } from "../lib/keys.ts";

export type From = "tessel" | "fusion" | "solidworks" | "onshape" | "autocad";
export type Drag = "turn" | "slide" | "zoom";
/** What a drag with a button does: plain, with ⇧, with ⌘ or Control. */
export type Buttons = { middle: [Drag, Drag, Drag]; right: [Drag, Drag, Drag] };
export type Preset = {
  id: From; name: string;
  /** The app's own single keys under this preset. An empty one is given up, because another command took it. */
  own: Changed;
  /** More keys, and the command each starts. "+x" is ⇧ and x. */
  quick: Record<string, string>;
  /** Any letter goes to the command box. */
  types?: boolean;
  mouse: Buttons;
  /** What to know before choosing it. */
  about: string;
};
const USUAL: Buttons = { middle: ["zoom", "zoom", "zoom"], right: ["slide", "turn", "turn"] };

export const PRESETS: Preset[] = [
  { id: "tessel", name: "Tessel", own: {}, quick: {}, mouse: USUAL, about: "The left button turns the view, the right one slides it, the wheel zooms." },
  { id: "fusion", name: "Fusion", mouse: { middle: ["slide", "turn", "slide"], right: ["slide", "turn", "turn"] },
    own: { fit: "", edges: "", hide: "", move: "m", measure: "i", push: "q", scale: "", next: "" }, quick: { e: "SKETCH", f: "FILLET", h: "HOLE", s: "SEARCH", v: "HIDE", f6: "ZOOM" },
    about: "The middle button slides the view and turns it with ⇧. E starts a sketch, because extruding is its last step here." },
  { id: "solidworks", name: "SolidWorks", mouse: { middle: ["turn", "zoom", "slide"], right: ["slide", "turn", "turn"] },
    own: { scale: "" }, quick: { s: "SEARCH" }, about: "The middle button turns the view, slides it with Control and zooms with ⇧. F fits the view, Return repeats the last tool." },
  { id: "onshape", name: "Onshape", mouse: { middle: ["slide", "turn", "turn"], right: ["turn", "slide", "slide"] },
    own: { mate: "m", measure: "[", hide: "y" }, quick: { "+s": "SKETCH", "+e": "SKETCH", "+f": "FILLET", "+x": "SECTION", "+1": "FRONT", "+2": "BACK", "+3": "LEFT", "+4": "RIGHT", "+5": "TOP", "+6": "BOTTOM" },
    about: "The right button turns the view, the middle one slides it. ⇧S and ⇧E start a sketch, ⇧F rounds edges, ⇧1 to ⇧6 look from each side." },
  { id: "autocad", name: "AutoCAD", mouse: { middle: ["slide", "turn", "slide"], right: ["slide", "turn", "turn"] },
    own: {}, quick: {}, types: true, about: "Letters go to the command box: type BOX, F, CO or MI and press Return. The middle button slides the view and turns it with ⇧." },
];
export const presetOf = (id: string | null | undefined) => PRESETS.find((p) => p.id === id) ?? PRESETS[0];

/** The command a key press starts under this preset, or null when it has none of its own. */
export function quick(p: Preset, e: { key: string; code: string; shiftKey: boolean; altKey: boolean; metaKey: boolean; ctrlKey: boolean }): string | null {
  if (e.altKey || e.metaKey || e.ctrlKey) return null;
  // ⇧1 types "!" on one keyboard and "+" on another, so digits go by the key itself.
  const k = e.code.match(/^Digit(\d)$/)?.[1] ?? e.key.toLowerCase();
  return p.quick[e.shiftKey ? `+${k}` : k] ?? null;
}
/** The signs for a key of `quick`. */
export const sign = (k: string) => (k.startsWith("+") ? `⇧${k.slice(1).toUpperCase()}` : k.toUpperCase());
export const drag = (b: Buttons, button: number, e: { shiftKey: boolean; metaKey: boolean; ctrlKey: boolean }): Drag | null => {
  const l = button === 1 ? b.middle : button === 2 ? b.right : null;
  return l && l[e.metaKey || e.ctrlKey ? 2 : e.shiftKey ? 1 : 0];
};
