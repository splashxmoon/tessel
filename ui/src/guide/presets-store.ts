import { useEffect } from "react";
import { keep, recall } from "@/lib/api";
import { load, store, type Changed } from "@/lib/keys";
import type { Viewport } from "@/lib/viewport";
import { drag, presetOf, quick, type From } from "./presets.ts";
import { guide, useGuide } from "./store.ts";

/** Takes over the keys and mouse of a program. The keys can still be changed one by one after. */
export function takeOver(id: From) {
  // Keys someone chose for themselves wait here, and come back with Tessel's own.
  if (guide.get().from === "tessel" && id !== "tessel") keep("keys-before", load());
  store(id === "tessel" ? recall<Changed>("keys-before", {}) : { ...presetOf(id).own });
  guide.set({ from: id });
}
/** The view's buttons follow the program a person comes from. */
export function usePreset(view: Viewport | null) {
  const { from, wheel } = useGuide();
  useEffect(() => { view?.setMouse((e) => drag(presetOf(from).mouse, e.button, e), wheel); }, [view, from, wheel]);
}
/** What a single key does under the preset in use: a command to start, a letter for the command box, or nothing of its own. */
export function pressed(e: KeyboardEvent, design: boolean): { start: string } | "type" | null {
  const p = presetOf(guide.get().from), id = quick(p, e);
  if (id && (design || id === "SEARCH")) return { start: id };
  return p.types && design && !e.altKey && !e.metaKey && !e.ctrlKey && /^[a-z]$/i.test(e.key) ? "type" : null;
}
