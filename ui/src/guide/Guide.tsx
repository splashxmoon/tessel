import "./guide.css";
import { useEffect, useRef, useState } from "react";
import type { Action } from "@/components/Shell";
import { Button } from "@/components/ui/button";
import { Icons } from "@/components/icons";
import { recall, keep, type Attached, type ModelInfo, type Poll, type Start } from "@/lib/api";
import { stressStore } from "@/lib/stressview";
import type { Mode, Viewport } from "@/lib/viewport";
import { HelpHere } from "./HelpHere";
import { Home } from "./Home";
import { LessonCard } from "./Lesson";
import { begin, COIN, lessonOf, LESSONS, type LessonId, type Seen } from "./lessons.ts";
import { PRESETS } from "./presets.ts";
import { guide, thumbs, useGuide } from "./store.ts";
import { usePreset } from "./presets-store.ts";
import type { Fix } from "./why.ts";

type Example = { name: string; script: string };
/** What the guide can ask of the window. */
export type Doing = {
  ask: (t: string) => void; make: (script: string, name: string) => void; part: () => void; drawing: () => void;
  /** Lets a person pick a file; the start screen goes once one is picked. */
  open: (kind?: "dxf") => void; openAt: (p: string) => void; example: (x: Example) => void; accounts: () => void; keys: () => void;
  stop: () => void; script: () => void; insert: () => void; roll: () => void; design: () => void; choose: () => void;
};
type Props = {
  boot: Start | null; recent: string[]; agent: string | null; locked: boolean; going: Doing; setMode: (m: Mode) => void; view: Viewport | null;
  /** The name of what is open, and the file it is in. */
  name: string; path: string | null;
  mode: Mode; script: string; model: ModelInfo | null; rev: number; error: string | null; tool: string | null; chosen: number; faces: number;
  sketch: { session: { engine: { doc: { geos: unknown[] } } } | null } | null;
  at: number; poll: Poll | null; layer: number; layers: number; agentShown: boolean; saved: number; asked: number; files?: Attached[];
};

export function Guide(p: Props) {
  const g = useGuide(), live = useRef(p), cam = useRef({ at: 0, now: "" }), [wait, setWait] = useState<{ id: LessonId; script: string; rev: number } | null>(null);
  live.current = p;
  usePreset(p.view);
  // The first time on this Mac: a short row of tools and the start screen. Someone who has a model already keeps what they know.
  useEffect(() => {
    if (!p.boot) return;
    const h = import.meta.env.DEV ? location.hash : "", met = guide.met();
    if (!met) guide.set({ layout: p.boot.script ? "full" : "simple" });
    if (h.includes("simple")) guide.set({ layout: "simple" });
    if (h.includes("full")) guide.set({ layout: "full" });
    if (h ? h.includes("home") : !p.boot.script || guide.get().atStart) guide.set({ home: true });
    const l = h.match(/lesson=(\w+),?(\d*)/);
    if (l) { if (l[2]) guide.set({ progress: { ...guide.get().progress, [l[1]]: +l[2] } }); setTimeout(() => start(l[1] as LessonId), 600); }
  }, [p.boot]); // eslint-disable-line react-hooks/exhaustive-deps
  // Development only: the pictures in guide/pictures.
  useEffect(() => {
    if (!import.meta.env.DEV) return;
    const m = decodeURIComponent(location.hash).match(/pictures=([^&,]+),?(.*)/);
    if (m) setTimeout(() => void import("./pictures/make").then((x) => x.make(m[1], m[2] || null)), 2500);
  }, []);
  // Only a person turning the view counts, not the camera moving to fit a model.
  useEffect(() => {
    const f = (e: Event) => { if ((e.type === "keydown" && /^[1-6]$/.test((e as KeyboardEvent).key)) || ((e.type === "wheel" || (e as PointerEvent).buttons) && (e.target as Element).closest?.(".stage"))) cam.current.at = performance.now(); };
    for (const t of ["wheel", "pointermove", "keydown"]) addEventListener(t, f, { capture: true, passive: true });
    return () => { for (const t of ["wheel", "pointermove", "keydown"]) removeEventListener(t, f, { capture: true }); };
  }, []);
  const look = (): Seen => {
    const { model, poll, sketch, ...q } = live.current, { setup } = stressStore.get(), c = performance.now() - cam.current.at < 700 ? q.view?.getCamera() : null;
    if (c) cam.current.now = c.at.map((v) => Math.round(v)).join();
    return {
      mode: q.mode, script: q.script, parts: model?.parts.length ?? 0, sizes: model?.params.map((x) => x.value) ?? [], tool: q.tool, chosen: q.chosen, faces: q.faces,
      sketch: sketch ? (sketch.session ? "open" : "plane") : "none", drawn: sketch?.session?.engine.doc.geos.length ?? 0, version: q.at, camera: cam.current.now,
      holds: setup.holds.length + (setup.floor ? 1 : 0), pushes: setup.pushes.length, stress: poll?.stress.running ? "running" : poll?.stress.report && poll.stress.fits ? "done" : "none", answer: poll?.stress.field ?? 0,
      slice: poll?.slice.running ? "running" : q.layers ? "done" : "none", layer: q.layer, layers: q.layers, saved: q.saved, agentShown: q.agentShown, signedIn: !!q.agent, agent: q.locked ? "working" : "idle", asked: q.asked, changes: 0,
    };
  };
  /** Room for a part beside the coin. */
  const room = (script: string) => {
    if (script === COIN) setTimeout(() => { const v = live.current.view, c = v?.getCamera(); if (c) v!.goTo({ ...c, at: c.at.map((x, i) => c.to[i] + (x - c.to[i]) * 3) as typeof c.at }); }, 900);
  };
  /** Sets the bed and begins, or goes on with the model as it was left. */
  const start = (id: LessonId, over = false) => {
    const l = lessonOf(id), q = live.current;
    if (!l || q.locked) return;
    if (over) guide.set({ progress: { ...guide.get().progress, [id]: 0 } });
    const step = guide.get().progress[id], left = typeof step === "number" && step > 0 ? recall<{ script: string; mode: Mode } | null>(`lesson:${id}`, null) : null;
    const script = left?.script ?? (l.start === "coin" ? COIN : q.boot?.examples.find((x) => x.name === (l.start as { example: string }).example)?.script ?? "");
    guide.set({ running: null, home: false });
    cam.current = { at: 0, now: q.view?.getCamera().at.map((v) => Math.round(v)).join() ?? "" };
    q.setMode(left?.mode ?? "design");
    if (id !== "print" && id !== "agent") stressStore.pick(null);
    if (script === q.script && !q.error) { room(script); return guide.begin(id, begin(id, guide.get().progress, look())); }
    setWait({ id, script, rev: q.rev });
    q.going.example({ name: `Lesson: ${l.title}`, script });
  };
  // It begins once its model stands there, so that building it does not count as a step.
  useEffect(() => { if (wait && p.rev !== wait.rev && p.script === wait.script && !p.error) { const id = wait.id; setWait(null); setTimeout(() => {
    room(p.script);
    guide.begin(id, begin(id, guide.get().progress, look()));
  }); } }, [wait, p.rev, p.script, p.error]); // eslint-disable-line react-hooks/exhaustive-deps
  const run = g.running;
  useEffect(() => { if (run && !p.error) keep(`lesson:${run.id}`, { script: live.current.script, mode: live.current.mode }); }, [run?.id, run?.step, p.error]); // eslint-disable-line react-hooks/exhaustive-deps
  // The first shape on an empty bed is brought into view.
  useEffect(() => { if (run && lessonOf(run.id)?.start === "coin" && p.model?.parts.length === 2) p.view?.fit(-1); }, [run?.id, p.model?.parts.length]); // eslint-disable-line react-hooks/exhaustive-deps
  // A picture of each file, taken while it is open.
  useEffect(() => {
    if (!p.path || !p.rev || p.error || !/\.rhai$/i.test(p.path)) return;
    const at = p.path, t = setTimeout(() => { if (live.current.path === at && live.current.mode === "design" && live.current.view) thumbs.keep(at, live.current.view.snap(90, 90)); }, 1600);
    return () => clearTimeout(t);
  }, [p.path, p.rev, p.saved, p.error]);
  return <>
    <Home examples={p.boot?.examples ?? []} recent={p.recent} agent={p.agent} locked={p.locked} going={p.going} onLesson={start}
      now={p.model ? { name: p.name, picture: () => (p.mode === "draft" ? null : p.view?.snap(140, 140) ?? null) } : null} />
    <LessonCard look={look} onStart={start} onLeave={() => guide.set({ running: null })} />
    <HelpHere onKeys={p.going.keys} />
    <Bridge start={start} />
  </>;
}
/** Lets the search start a lesson. */
let starter: (id: LessonId) => void = () => {};
function Bridge({ start }: { start: (id: LessonId) => void }) { useEffect(() => { starter = start; }); return null; }

/** What the guide adds to the search. */
export function guideActions(s: { locked: boolean; chosen: boolean; help: (word: string) => void; from: (id: (typeof PRESETS)[number]["id"]) => void }): Action[] {
  const { layout, progress } = guide.get(), none = () => {};
  return [
    { group: "File", label: "Start screen", icon: Icons.home, words: "home welcome recent files examples new begin", run: () => guide.set({ home: true }) },
    { group: "View", label: layout === "simple" ? "Show every tool" : "Show fewer tools", icon: Icons.look, words: "simple full layout basic advanced beginner expert workspace toolbar", run: () => guide.set({ layout: layout === "simple" ? "full" : "simple" }) },
    ...LESSONS.map((l) => ({ group: "Lessons", label: l.title, about: progress[l.id] === "done" ? "Done" : `Lesson, ${l.minutes} min`, icon: Icons.book, words: `learn tutorial teach help how start ${l.about}`, off: s.locked, run: () => starter(l.id) })),
    ...PRESETS.map((p) => ({ group: "Tessel", label: p.id === "tessel" ? "Tessel's own keys and mouse" : `Keys and mouse like ${p.name}`, icon: Icons.keys, words: "shortcuts preset navigation mouse buttons switch from", run: () => s.from(p.id) })),
    ...([["Loft", "loft", "blend between outlines profiles sections"], ["Sweep along a path", "sweep", "pipe tube cable profile path"], ["Threads", "thread", "screw bolt nut metric helix tap"], ["Gears", "gear", "involute teeth cog rack"], ["Standard screws and bearings", "screw(", "hardware fasteners toolbox bolts nuts washers bearing insert"], ["Fits and tolerances", "iso_fit", "clearance press slide h7 g6 iso 286"]] as const)
      .map(([label, word, words]) => ({ group: "In the script", label, about: "Made in the script, see Help", icon: Icons.file, words, run: () => s.help(word) })),
    ...(s.chosen ? [] : ["Duplicate", "Rename", "Pattern", "Join the chosen parts", "Delete"].map((label) => ({ group: "Chosen part", label, icon: Icons.pointer, off: true, run: none }))),
  ];
}
export type Held = { why: string; does: string; fix: Fix | "roll" } | null;
/** At the top of a panel that has to wait: what for, and what a person can do about it. */
export function HeldNote({ held, onFix }: { held: Held; onFix: (f: Fix | "roll") => void }) {
  if (!held) return null;
  return <div className="held" role="status"><span aria-hidden="true">{Icons.warn}</span><p>{held.why}</p>{held.does && <Button size="sm" variant="secondary" onClick={() => onFix(held.fix)}>{held.does}</Button>}</div>;
}
