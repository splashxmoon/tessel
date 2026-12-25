/** What the window does with an assembly: dragging within the mates, showing what can move, playing the steps, places to look at, and linked files. */
import { useEffect, useMemo, useRef, useState } from "react";
import { call, type ModelInfo, type Vec3 } from "./api";
import * as A from "./assemble";
import type { Mover, Pose } from "./motion";
import type { Viewport } from "./viewport";

type Host = {
  model: ModelInfo | null; script: string; rev: number; tick: number; error: string | null; on: boolean; locked: boolean; view: Viewport | null; hidden: number[]; path: string | null;
  /** Something else is in hand: files that changed wait. */
  busy: boolean;
  change: (src: string, label: string, pick?: string[]) => void; say: (t: string, bad?: boolean) => void; together: () => void;
};
export type Moved = { part: number; lin: [Vec3, Vec3, Vec3]; at: Vec3 };
export type Plan = { steps: { parts: number[]; say: string; group: string; warn: string }[]; given: boolean };
export type LinkState = A.Link & { state: "same" | "changed" | "gone" | "bad"; why?: string };
/** Files taken in once: after an undo the person decides. */

/** Poses that are set, and drawn when they change. */
class Held implements Mover {
  list: (Pose | null)[]; private fresh = true;
  constructor(n: number) { this.list = Array(n).fill(null); }
  set(l: (Pose | null)[]) { this.list = l; this.fresh = true; }
  tick(_now: number) { const f = this.fresh; this.fresh = false; return f; }
  poses() { return this.list; }
}
/** A turn as rows to the four numbers of a pose. */
export function pose(m: [Vec3, Vec3, Vec3], at: Vec3): Pose {
  const t = m[0][0] + m[1][1] + m[2][2];
  let q: [number, number, number, number];
  if (t > 0) { const s = 2 * Math.sqrt(t + 1); q = [(m[2][1] - m[1][2]) / s, (m[0][2] - m[2][0]) / s, (m[1][0] - m[0][1]) / s, s / 4]; }
  else {
    const i = m[0][0] > m[1][1] && m[0][0] > m[2][2] ? 0 : m[1][1] > m[2][2] ? 1 : 2, j = (i + 1) % 3, k = (i + 2) % 3, s = 2 * Math.sqrt(Math.max(1e-12, 1 + m[i][i] - m[j][j] - m[k][k]));
    q = [0, 0, 0, (m[k][j] - m[j][k]) / s]; q[i] = s / 4; q[j] = (m[j][i] + m[i][j]) / s; q[k] = (m[k][i] + m[i][k]) / s;
  }
  return [...at, ...q];
}
/** A pose a little along a motion: a shift and a turn about `mid`. */
function along(v: number[], mid: Vec3, k: number): Pose {
  const w = [v[3], v[4], v[5]] as Vec3, l = Math.hypot(...w), a = l * k, u = (l > 1e-9 ? w.map((x) => x / l) : [0, 0, 1]) as Vec3, s = Math.sin(a / 2), q = [u[0] * s, u[1] * s, u[2] * s, Math.cos(a / 2)] as const;
  const [x, y, z] = mid, tx = 2 * (q[1] * z - q[2] * y), ty = 2 * (q[2] * x - q[0] * z), tz = 2 * (q[0] * y - q[1] * x);
  const r = [x + q[3] * tx + q[1] * tz - q[2] * ty, y + q[3] * ty + q[2] * tx - q[0] * tz, z + q[3] * tz + q[0] * ty - q[1] * tx];
  return [mid[0] - r[0] + v[0] * k, mid[1] - r[1] + v[1] * k, mid[2] - r[2] + v[2] * k, ...q];
}

export function useAssembly(h: Host) {
  const [drag, setDrag] = useState(false), [shop, setShop] = useState(false), [bill, setBill] = useState(false);
  const [play, setPlay] = useState<{ plan: Plan; at: number; on: boolean } | null>(null);
  const [links, setLinks] = useState<LinkState[]>([]);
  const now = useRef(h); now.current = h;
  const held = useRef<Held | null>(null), pull = useRef<{ busy: boolean; next: (() => void) | null; told: boolean; last: Moved[] }>({ busy: false, next: null, told: false, last: [] });
  const names = useMemo(() => h.model?.parts.map((p) => p.name) ?? [], [h.model]), free = h.model?.extra.free ?? [];
  const loose = free.some((f) => !f.still && f.left > 0);

  const stand = (l: Moved[]) => { const n = now.current.model?.parts.length ?? 0, p: (Pose | null)[] = Array(n).fill(null); for (const m of l) p[m.part] = pose(m.lin, m.at); if (!held.current) now.current.view?.setMover((held.current = new Held(n))); held.current!.set(p); };
  const back = () => { if (held.current) { held.current = null; now.current.view?.setMover(null); } };
  // A new model, or one that was put back, stands as it was built.
  useEffect(() => { back(); pull.current = { busy: false, next: null, told: false, last: [] }; }, [h.rev, h.tick, h.on]); // eslint-disable-line

  /** The newest place wins; one question at a time. */
  const ask = (args: object, then: (l: Moved[]) => void) => {
    const p = pull.current, run = async () => {
      p.busy = true;
      try { const l = await call<Moved[]>("assembly", { do: "drag", ...args }); if (pull.current === p) { p.last = l; stand(l); then(l); } }
      catch (e) { if (!p.told) { p.told = true; now.current.say((e as Error).message, true); } }
      finally { p.busy = false; const n = p.next; p.next = null; n?.(); }
    };
    if (p.busy) p.next = () => void run(); else void run();
  };
  const drop = (part: number) => {
    const p = pull.current, end = async () => {
      if (!p.last.length) return back();
      try {
        const l = await call<A.Stood[] | null>("assembly", { do: "rest" }), src = l?.length ? A.rested(now.current.script, l) : now.current.script;
        if (src === now.current.script) return back();
        now.current.change(src, `Dragged ${now.current.model?.parts[part]?.name ?? "a part"}`);
      } catch (e) { back(); now.current.say((e as Error).message, true); }
    };
    // What is still being worked out comes first.
    if (p.busy) { const n = p.next; p.next = () => { n?.(); if (pull.current.busy) pull.current.next = () => void end(); else void end(); }; } else void end();
  };
  const dragging = drag && h.on && !h.locked && !!h.model && loose;
  useEffect(() => {
    const v = h.view;
    if (!v) return;
    let part = 0;
    v.hold = dragging ? { pull: (i, grab, to, fresh) => { part = i; if (fresh) { pull.current.told = false; pull.current.last = []; } ask({ part: i, grab, to, fresh }, () => {}); }, drop: () => drop(part) } : null;
    return () => { v.hold = null; };
  }, [h.view, dragging]); // eslint-disable-line
  useEffect(() => { if (drag && h.model && !loose) setDrag(false); }, [loose]); // eslint-disable-line

  /** A mated part moved with its arrows goes only where its mates let it. False when no mate holds it. */
  const moved = (sel: number[], d: Vec3): boolean => {
    if (sel.length > 1 && sel.some((i) => free.some((x) => x.part === names[i] && !x.still))) { h.say("Some of these are held by mates. Move what they are mated to, or one of them at a time.", true); return true; }
    const f = sel.length === 1 ? free.find((x) => x.part === names[sel[0]]) : undefined, mid = f && h.view?.boxOf(sel[0])?.mid;
    if (!f || f.still || !mid) return false;
    if (!f.left) { h.say(`${f.part[0].toUpperCase()}${f.part.slice(1)} is held fast by its mates. Change or delete one to move it.`, true); return true; }
    pull.current.told = false;
    ask({ part: sel[0], grab: mid, to: mid.map((v, k) => v + d[k]), fresh: true }, (l) => {
      if (l.some((m) => Math.hypot(...m.at) > 0.005 || Math.abs(m.lin[0][0] + m.lin[1][1] + m.lin[2][2] - 3) > 1e-6)) drop(sel[0]);
      else { back(); h.say(`${f.part[0].toUpperCase()}${f.part.slice(1)} cannot go that way. It still ${f.ways.join(", ")}.`, true); }
    });
    return true;
  };

  // ---- What can still move, shown ----
  const wiggle = useRef(0);
  const show = (part: string) => {
    const f = free.find((x) => x.part === part), i = names.indexOf(part), box = h.view?.boxOf(i);
    if (!f?.moves?.length || !f.mid || i < 0 || !box) return;
    cancelAnimationFrame(wiggle.current);
    h.together();
    const size = Math.hypot(...box.hi.map((v, k) => v - box.lo[k])), t0 = performance.now(), each = 1100;
    const run = (t: number) => {
      const k = Math.floor((t - t0) / each), m = f.moves![k];
      if (!m) return back();
      const turn = Math.hypot(m[3], m[4], m[5]), far = turn > 1e-6 ? 0.45 / turn : (size * 0.22) / (Math.hypot(m[0], m[1], m[2]) || 1), p: (Pose | null)[] = Array(names.length).fill(null);
      p[i] = along(m, f.mid!, Math.sin((((t - t0) % each) / each) * 2 * Math.PI) * far);
      if (!held.current) h.view?.setMover((held.current = new Held(names.length)));
      held.current!.set(p);
      wiggle.current = requestAnimationFrame(run);
    };
    wiggle.current = requestAnimationFrame(run);
  };
  useEffect(() => () => cancelAnimationFrame(wiggle.current), [h.rev, h.on]);

  // ---- The steps, played ----
  const start = async () => { try { h.together(); const plan = await call<Plan>("assembly", { do: "order" }); if (plan.steps.length) setPlay({ plan, at: 0, on: true }); } catch (e) { h.say((e as Error).message, true); } };
  const stop = () => setPlay(null);
  useEffect(() => { setPlay(null); }, [h.rev, h.on]);
  const step = play?.plan.steps[play.at], playing = !!play;
  useEffect(() => {
    const v = h.view, m = h.model;
    if (!v || !m || !play || !step) return;
    const there = new Set(play.plan.steps.slice(0, play.at + 1).flatMap((s) => s.parts));
    v.setHidden(names.map((_, i) => i).filter((i) => !there.has(i)));
    v.choose(step.parts);
    let raf = 0;
    const t0 = performance.now(), calm = matchMedia("(prefers-reduced-motion: reduce)").matches, ways = step.parts.map((i) => m.explode[i] ?? [0, 0, 0]);
    // A group comes in as one, along the way of the part that goes furthest.
    const way = step.parts.length > 6 ? null : ways;
    const fly = (t: number) => {
      const k = calm ? 0 : Math.pow(1 - Math.min(1, (t - t0) / 900), 3), p: (Pose | null)[] = Array(names.length).fill(null);
      step.parts.forEach((i, j) => { const g = way?.[j] ?? ways[0]; p[i] = [g[0] * k, g[1] * k, g[2] * k, 0, 0, 0, 1]; });
      if (!held.current) v.setMover((held.current = new Held(names.length)));
      held.current!.set(p);
      if (k > 0) raf = requestAnimationFrame(fly);
    };
    raf = requestAnimationFrame(fly);
    const next = play.on ? setTimeout(() => setPlay((o) => o && (o.at + 1 < o.plan.steps.length ? { ...o, at: o.at + 1 } : { ...o, on: false })), 2100) : 0;
    return () => { cancelAnimationFrame(raf); clearTimeout(next); };
  }, [play]); // eslint-disable-line
  useEffect(() => { if (!playing) return; return () => { back(); now.current.view?.setHidden(now.current.hidden); now.current.view?.choose([]); }; }, [playing]); // eslint-disable-line

  // ---- Parts from other files ----
  const linked = useMemo(() => A.links(h.script), [h.script]), tried = useRef(new Set<string>());
  const look = async () => {
    const c = now.current;
    if (!linked.length || c.locked || c.busy || c.error || !c.model) return;
    const texts = await call<(string | null)[]>("assembly", { do: "linked", paths: linked.map((l) => l.path) }).catch(() => null);
    if (!texts || now.current.script !== c.script || now.current.busy || now.current.locked) return;
    const out: LinkState[] = [];
    let src = c.script, took: string[] = [], lost: string[] = [];
    // From the end, so that the places before still hold.
    for (let i = linked.length - 1; i >= 0; i--) {
      const l = linked[i], t = texts[i];
      if (t === null) { out.unshift({ ...l, state: "gone" }); continue; }
      const mark = A.markOf(t), id = `${l.base}:${mark}`;
      if (mark === l.mark || l.path === c.path) { out.unshift({ ...l, state: "same" }); continue; }
      if (tried.current.has(id)) { const was = links.find((x) => x.base === l.base && x.state === "bad"); out.unshift({ ...l, state: was ? "bad" : "changed", why: was?.why }); continue; }
      const r = A.relink(src, c.model.parts.map((p) => p.name), l, t);
      if ("why" in r) { tried.current.add(id); out.unshift({ ...l, state: "bad", why: r.why }); continue; }
      // Taken in only when the whole still builds.
      const e = await call("try", { script: r.src }).then(() => null, (e: Error) => e.message);
      if (e === "superseded") return;
      if (e) { tried.current.add(id); out.unshift({ ...l, state: "bad", why: e }); continue; }
      tried.current.add(id); src = r.src; took.unshift(l.called); lost.push(...r.gone); out.unshift({ ...l, state: "same" });
    }
    if (now.current.script !== c.script || now.current.busy) return;
    setLinks(out);
    if (took.length) { c.change(src, `Took in ${took.join(" and ")} as saved`); c.say(`${took.join(" and ")} changed in ${took.length > 1 ? "their files" : "its file"}, so ${took.length > 1 ? "they are" : "it is"} new here too. Undo brings the old one back${lost.length ? `. Gone: ${lost.join(", ")}` : ""}.`); }
  };
  const take = () => { tried.current.clear(); void look(); };
  useEffect(() => {
    if (!linked.length) return setLinks([]);
    void look();
    const f = () => void look(), t = setInterval(f, 4000);
    addEventListener("focus", f);
    return () => { clearInterval(t); removeEventListener("focus", f); };
  }, [h.script, h.rev]); // eslint-disable-line

  return { drag: dragging, setDrag, loose, moved, show, shop, setShop, bill, setBill, play, setPlay, start, stop, links, take };
}
export type Asm = ReturnType<typeof useAssembly>;
