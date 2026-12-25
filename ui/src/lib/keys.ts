/** The single keys of the Design tab and the view, which a person can change. */

export type Key = { id: string; label: string; key: string; group: string };
/** What each does, and the key it has until someone changes it. */
export const KEYS: Key[] = [
  { id: "fit", label: "Fit in view", key: "f", group: "The model" }, { id: "front", label: "Front", key: "1", group: "The model" }, { id: "right", label: "Right", key: "2", group: "The model" }, { id: "top", label: "Top", key: "3", group: "The model" },
  { id: "back", label: "Back", key: "4", group: "The model" }, { id: "left", label: "Left", key: "5", group: "The model" }, { id: "below", label: "Below", key: "6", group: "The model" },
  { id: "measure", label: "Measure", key: "m", group: "The model" }, { id: "sizes", label: "Overall sizes", key: "d", group: "The model" }, { id: "inside", label: "Look inside", key: "x", group: "The model" }, { id: "flat", label: "Perspective on or off", key: "o", group: "The model" }, { id: "hide", label: "Hide the chosen part, with ⇧ show all", key: "h", group: "The model" },
  { id: "move", label: "Move handles", key: "g", group: "Parts" }, { id: "turn", label: "Turn handles", key: "r", group: "Parts" }, { id: "scale", label: "Scale handles", key: "s", group: "Parts" },
  { id: "catalogue", label: "Catalogue", key: "b", group: "Design tools" }, { id: "push", label: "Press or pull a face", key: "p", group: "Design tools" }, { id: "edges", label: "Choose edges", key: "e", group: "Design tools" }, { id: "faces", label: "Choose faces", key: "a", group: "Design tools" }, { id: "corners", label: "Choose corners", key: "k", group: "Design tools" }, { id: "pieces", label: "Choose pieces of a part", key: "c", group: "Design tools" }, { id: "next", label: "The next piece under the pointer", key: "v", group: "Design tools" }, { id: "mate", label: "Mate two faces", key: "j", group: "Design tools" },
];
export type Changed = Record<string, string>;
let mine: Changed = {};
export function load(): Changed { try { mine = JSON.parse(localStorage.getItem("keys") ?? "{}") as Changed; } catch { mine = {}; } return mine; }
export const keyOf = (id: string, own = mine) => own[id] ?? KEYS.find((k) => k.id === id)?.key ?? "";
/** The key the app was written for, from the one pressed: nothing for a key that has been given away. */
export function heard(pressed: string, own = mine): string {
  const has = KEYS.find((k) => keyOf(k.id, own) === pressed);
  if (has) return has.key;
  return KEYS.some((k) => k.key === pressed) ? "" : pressed;
}
/** Gives something another key, or says why not. */
export function change(id: string, key: string, own = mine): { own: Changed } | { why: string } {
  const k = key.toLowerCase(), it = KEYS.find((x) => x.id === id);
  if (!it || !/^[a-z0-9,.;'[\]=\\-]$/.test(k)) return { why: "Use a letter, a number or a sign. Keys such as Return and the arrows are taken." };
  const other = KEYS.find((x) => x.id !== id && keyOf(x.id, own) === k);
  if (other) return { why: `${k.toUpperCase()} is "${other.label}". Give that another key first.` };
  const next = { ...own, [id]: k };
  if (k === it.key) delete next[id];
  return { own: next };
}
export const store = (own: Changed) => { mine = own; localStorage.setItem("keys", JSON.stringify(own)); };
