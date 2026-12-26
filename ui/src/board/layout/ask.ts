/** What the page asks the core for: shapes of parts, the fill of areas, checks, and automatic work. */
import { useEffect, useMemo, useRef, useState } from "react";
import { ask, halt, type Design, type Finding, type Footprint, type Zone } from "../types";
import type { Pour, Shapes } from "./world";

const known = new Map<string, Footprint>();
const why = (e: unknown) => (e instanceof Error ? e.message : String(e));

/** The shapes of every part, the design's own before the library's, and the names nobody knows. */
export function useShapes(design: Design): { shapes: Shapes; missing: string[]; ready: boolean } {
  const [got, setGot] = useState(0), asked = useRef(new Set<string>()), names = useMemo(() => [...new Set(design.parts.map((p) => p.footprint).filter(Boolean))].sort().join("\n"), [design.parts]);
  useEffect(() => {
    const own = new Set(design.footprints?.map((f) => f.name)), want = names.split("\n").filter((n) => n && !known.has(n) && !own.has(n) && !asked.current.has(n)); if (!want.length) return;
    want.forEach((n) => asked.current.add(n));
    ask<{ footprints: Footprint[] }>("library", "footprints", null, { names: want }).then((r) => { for (const f of r.footprints) known.set(f.name, f); }).catch(() => want.forEach((n) => asked.current.delete(n))).finally(() => setGot((n) => n + 1));
  }, [names, design.footprints]);
  return useMemo(() => {
    const shapes: Shapes = new Map(), list = names.split("\n").filter(Boolean); for (const n of list) { const f = known.get(n); if (f) shapes.set(n, f); }
    for (const f of design.footprints ?? []) shapes.set(f.name, f);
    return { shapes, missing: list.filter((n) => !shapes.has(n)), ready: got > 0 || !list.length || list.every((n) => shapes.has(n)) };
  }, [names, design.footprints, got]);
}

/** The fill of every area, worked out again a moment after each change. One question at a time. */
export function usePour(design: Design, shapes: Shapes): { pour: Pour | null; wrong: string } {
  const [got, setGot] = useState<{ pour: Pour; zones: Zone[] } | null>(null), [wrong, setWrong] = useState(""), box = useRef({ now: design, busy: false, again: false, gone: false }); box.current.now = design;
  const any = design.board.zones.length > 0;
  useEffect(() => { box.current.gone = false; return () => { box.current.gone = true; }; }, []);
  useEffect(() => {
    if (!any) return;
    const run = () => {
      const c = box.current; if (c.busy) { c.again = true; return; } c.busy = true; c.again = false; const d = c.now;
      ask<Pour>("check", "pour", d).then((pour) => { if (!c.gone) { setGot({ pour, zones: d.board.zones }); setWrong(""); } }).catch((e) => { if (!c.gone) setWrong(why(e)); }).finally(() => { c.busy = false; if (c.again && !c.gone) run(); });
    }, t = setTimeout(run, 220);
    return () => clearTimeout(t);
  }, [design.parts, design.nets, design.board, design.rules, shapes, any]);
  // A fill belongs to its area, wherever that now stands in the list.
  const pour = useMemo(() => { if (!got || !any) return null; const zones = got.pour.zones.flatMap((f) => { const old = got.zones[f.zone], now = design.board.zones.findIndex((z) => z === old); return now < 0 ? [] : [{ ...f, zone: now }]; }); return { zones }; }, [got, any, design.board.zones]);
  return { pour, wrong };
}

/** The same track or via as before where nothing about it changed, so that what only we know of it is kept. */
function sameAs<T extends object>(old: readonly T[], next: readonly T[], id: (x: T) => string): T[] { const by = new Map(old.map((x) => [id(x), x])); return next.map((x) => by.get(id(x)) ?? x); }
export type Checked = { findings: Finding[]; busy: boolean; wrong: string; on: boolean };
/** Findings, kept up to date from the first time someone asks for them. */
export function useCheck(design: Design): Checked & { start: () => void } {
  const [on, setOn] = useState(0), [state, setState] = useState<Omit<Checked, "on">>({ findings: [], busy: false, wrong: "" }), turn = useRef(0);
  useEffect(() => {
    if (!on) return; const me = ++turn.current;
    const t = setTimeout(() => { setState((s) => ({ ...s, busy: true })); ask<{ findings: Finding[] }>("check", "board", design, {}, true).then((r) => { if (me === turn.current) setState({ findings: r.findings, busy: false, wrong: "" }); }).catch((e) => { if (me === turn.current) setState((s) => ({ ...s, busy: false, wrong: why(e) })); }); }, on === 1 && !state.findings.length ? 0 : 500);
    return () => { clearTimeout(t); turn.current++; };
  }, [on, design.parts, design.nets, design.board, design.rules]); // eslint-disable-line
  return { ...state, on: on > 0, start: () => setOn((n) => n + 1) };
}

type Report = { joined: number; total: number; missing: { net: string; why: string }[]; length: number; vias: number; stopped: boolean };
export type Offer = { kind: "place" | "route"; from: Design; design: Design; report: Report };
export type Job = { kind: "place" | "route"; done: number; says: string; stopping: boolean };
/** Placing and routing by the computer. What comes back is an offer: nothing changes until the person keeps it. */
export function useAuto(say: (t: string, bad?: boolean) => void) {
  const [job, setJob] = useState<Job | null>(null), [offer, setOffer] = useState<Offer | null>(null), turn = useRef(0), running = useRef(false);
  useEffect(() => () => { turn.current++; if (running.current) void halt("route").catch(() => {}); }, []);
  const start = async (kind: Job["kind"], from: Design) => {
    const me = ++turn.current; running.current = true; setOffer(null); setJob({ kind, done: 0, says: "", stopping: false });
    const poll = setInterval(() => { ask<{ running: boolean; done: number; says: string }>("route", "progress", null).then((p) => { if (me === turn.current && p.running) setJob((j) => j && { ...j, done: p.done, says: p.says }); }).catch(() => {}); }, 350);
    try {
      const r = await ask<{ design: Design; report: Report }>("route", kind, from, {}, true); if (me !== turn.current) return;
      // Only places and copper are taken from the answer; the rest of the design stays as it is.
      const place = new Map(r.design.parts.map((p) => [p.id, p.place]));
      setOffer({ kind, from, report: r.report, design: { ...from, parts: from.parts.map((p) => (place.has(p.id) ? { ...p, place: place.get(p.id) ? { ...p.place, ...place.get(p.id)! } : null } : p)), board: { ...from.board, tracks: sameAs(from.board.tracks, r.design.board.tracks, (t) => JSON.stringify([t.net, t.layer, t.width, t.path, t.fixed])), vias: sameAs(from.board.vias, r.design.board.vias, (v) => JSON.stringify([v.net, v.at, v.drill, v.size, v.fixed])) } } });
    } catch (e) { if (me === turn.current) say(why(e), true); } finally { clearInterval(poll); if (me === turn.current) { running.current = false; setJob(null); } }
  };
  return { job, offer, start, stop: () => { setJob((j) => j && { ...j, stopping: true }); void halt("route").catch((e) => say(why(e), true)); }, drop: () => setOffer(null) };
}
