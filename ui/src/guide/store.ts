/** What the guide remembers: the layout, where a person is in the lessons, and the program they come from. */
import { useSyncExternalStore } from "react";
import type { From } from "./presets.ts";
import type { LessonId, Progress, Running } from "./lessons.ts";
import type { Used } from "./search.ts";

export type Layout = "simple" | "full";
export type Guiding = {
  /** The start screen is open. */
  home: boolean;
  /** Show it each time Tessel opens. */
  atStart: boolean;
  layout: Layout;
  progress: Progress; running: Running; folded: boolean;
  from: From; /** The wheel zooms the other way. */ wheel: boolean;
  used: Used;
};
const read = <T,>(key: string, or: T): T => { try { const v = localStorage.getItem(key); return v === null ? or : (JSON.parse(v) as T); } catch { return or; } };
/** Kept between starts; the rest is only for now. */
const KEPT = ["atStart", "layout", "progress", "from", "wheel", "used"] as const;
let now: Guiding = { home: false, atStart: false, layout: "full", progress: {}, running: null, folded: false, from: "tessel", wheel: false, used: {}, ...read<Partial<Guiding>>("guide", {}) };
const all = new Set<() => void>();
export const guide = {
  get: () => now,
  set(p: Partial<Guiding>) {
    now = { ...now, ...p };
    if (KEPT.some((k) => k in p)) try { localStorage.setItem("guide", JSON.stringify(Object.fromEntries(KEPT.map((k) => [k, now[k]])))); } catch { /* it still holds until the app closes */ }
    all.forEach((f) => f());
  },
  subscribe(f: () => void) { all.add(f); return () => { all.delete(f); }; },
  /** Whether this Mac has met the guide: the first start decides the layout once. */
  met: () => read<unknown>("guide", null) !== null,
  begin(id: LessonId, running: Running) { guide.set({ running, folded: false, home: false, progress: { ...now.progress, [id]: running?.step ?? 0 } }); },
};
export const useGuide = () => useSyncExternalStore(guide.subscribe, guide.get);
/** Small pictures of files opened or saved here, by path. */
export const thumbs = {
  all: () => read<Record<string, string>>("thumbs", {}),
  keep(path: string, picture: string) {
    const t = { ...thumbs.all() };
    delete t[path];
    // The newest twelve; a full store is no reason to stop.
    try { localStorage.setItem("thumbs", JSON.stringify(Object.fromEntries([...Object.entries(t), [path, picture]].slice(-12)))); } catch { /* no picture then */ }
  },
};
