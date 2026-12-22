/** Dimensions, notes and hatches that follow the objects they were put on. */
import * as G from "./geom.ts";
import type { Blocks, Ent, P, Shape, Tie } from "./geom.ts";

type Dim = Extract<Ent, { t: "dim" }>;
const seg = (e: Shape, at: string): { s: G.Seg; t: number } | null => { const [i, t] = at.slice(1).split(":").map(Number), s = G.segs(e)[i]; return s ? { s, t: t || 0 } : null; };
/** Where a tie points on its object: a named point, or a place along one side ("s2:0.5"). */
export function spot(e: Shape, at: string): P | null {
  if (at[0] === "s") { const x = seg(e, at); return x && G.segAt(x.s, x.t); }
  return G.anchors(e).find(([k]) => k === at)?.[1] ?? null;
}
/** The object and point name at a place, for a new dimension to hold on to. */
export function tieAt(p: P, near: Ent[]): Tie | undefined {
  for (const e of near) for (const [k, q] of G.anchors(e)) if (G.same(p, q, 1e-6)) return [e.id, k];
}
const mend = (e: Ent, blocks: Blocks): Shape[] => (e.t === "insert" ? G.unpack(e, blocks) : [e]);

/** Objects whose ties need new points after a change, or null when there are none. */
export function relink(before: { ents: Ent[] }, now: { ents: Ent[]; blocks: Blocks }): Map<number, Ent> | null {
  if (before.ents === now.ents) return null;
  const tied = now.ents.filter((e) => "tie" in e && e.tie) as Extract<Ent, { tie?: unknown }>[];
  if (!tied.length) return null;
  const want = new Set<number>();
  for (const e of tied) { want.add(e.id); if (e.t === "hatch") e.tie!.ids.forEach((i) => want.add(i)); else for (const t of Object.values(e.tie!)) if (t) want.add((t as Tie)[0]); }
  const was = new Map<number, Ent>(), is = new Map<number, Ent>(), out = new Map<number, Ent>();
  for (const e of before.ents) if (want.has(e.id)) was.set(e.id, e);
  for (const e of now.ents) if (want.has(e.id)) is.set(e.id, e);
  for (const e of tied) { const n = e.t === "hatch" ? hatch(e, was, is, now.blocks) : e.t === "leader" || e.t === "dim" ? note(e, was, is) : e; if (n !== e) out.set(e.id, n as Ent); }
  return out.size ? out : null;
}
function note(e: Dim | Extract<Ent, { t: "leader" }>, was: Map<number, Ent>, is: Map<number, Ent>): Ent {
  let tie: Record<string, Tie | undefined> = { ...e.tie }, moved = false, cut = false; const got: Record<string, P> = {}, self = was.get(e.id) !== e;
  const points = e.t === "leader" ? { a: e.pts[0] } : { a: e.a, b: e.b, c: e.c };
  if (e.t === "dim" && (e.kind === "radius" || e.kind === "diameter" || e.kind === "arc") && tie.c) {
    const [id, at] = tie.c, now = is.get(id), s = now && seg(now, at)?.s;
    if (!s || s.k !== "a") return bare(e);
    const c = e.kind === "arc" ? e.c! : e.a;
    if (was.get(id) === now) return self && !(G.same(c, s.c, 1e-5) && Math.abs(G.dist(c, e.b) - s.r) < 1e-5) ? bare(e) : e;
    const d = G.sub(s.c, c), old = was.get(id), r0 = old && seg(old, at)?.s, grow = r0?.k === "a" && e.kind !== "arc" ? G.mul(G.unit(G.sub(e.at, e.a)), s.r - r0.r) : [0, 0] as P, by = G.add(d, grow), txt = e.txt ? { txt: G.add(e.txt, by) } : {};
    if (e.kind === "arc") { const [a, b] = s.sweep > 0 ? [0, 1] : [1, 0]; return { ...e, ...txt, a: G.segAt(s, a), b: G.segAt(s, b), c: s.c, at: G.add(e.at, by) }; }
    // Already moved together with its circle.
    if (G.same(c, s.c, 1e-6) && Math.abs(G.dist(e.a, e.b) - s.r) < 1e-6) return e;
    return { ...e, ...txt, a: s.c, b: G.polar(s.c, G.angle(e.a, e.b), s.r), at: G.add(e.at, by) };
  }
  for (const k of ["a", "b", "c"] as const) {
    const t = tie[k], p = points[k as "a"]; if (!t || !p) continue;
    const now = is.get(t[0]), q = now && spot(now, t[1]);
    if (!q || (was.get(t[0]) === now && self && !G.same(p, q, 1e-5))) { const { [k]: _, ...rest } = tie; tie = rest; cut = true; continue; }
    if (!G.same(p, q, 1e-9) && was.get(t[0]) !== now) { got[k] = q; moved = true; }
  }
  if (!moved && !cut) return e;
  const kept = Object.keys(tie).length ? { tie } : { tie: undefined };
  if (e.t === "leader") return { ...e, ...kept, pts: got.a ? [got.a, ...e.pts.slice(1)] : e.pts } as Ent;
  const a = got.a ?? e.a, b = got.b ?? e.b; let c = e.c, at = e.at, txt = e.txt;
  if (e.kind === "angular") {
    // Two sides: their crossing may have moved too.
    const side = (k: "a" | "b") => { const t = tie[k], x = t && is.get(t[0]); return x && t![1][0] === "s" ? seg(x, t![1])?.s : null; }, s = side("a"), t = side("b"), m = s && t ? G.meet(s, t, true, true)[0] : null, n = m ?? got.c;
    if (n && c) { const r = G.dist(c, at), w = G.angle(c, at), turn = G.angle(n, a) - G.angle(c, e.a), half = (G.angle(n, b) - G.angle(c, e.b) - turn) / 2; at = G.polar(n, w + turn + half, r); c = n; txt = undefined; }
  } else {
    const da = G.sub(a, e.a), db = G.sub(b, e.b), way = G.sub(e.b, e.a), turned = e.kind === "aligned" && G.len(way) > 1e-9 && !G.same(a, b);
    if (G.same(da, db)) { at = G.add(at, da); if (txt) txt = G.add(txt, da); }
    else if (turned) { const u = G.unit(way), n = G.unit(G.sub(b, a)), carry = (p: P) => { const d = G.sub(p, e.a); return G.add(a, G.add(G.mul(n, (G.dot(d, u) / G.len(way)) * G.dist(a, b)), G.mul(G.left(n), G.cross(u, d)))); }; at = carry(at); if (txt) txt = carry(txt); }
    else if (e.kind === "ordinate" && got.a) at = G.add(at, da);
  }
  return { ...e, ...kept, a, b, ...(c ? { c } : {}), at, ...(txt ? { txt } : { txt: undefined }) } as Ent;
}
function bare<T extends Ent>(e: T): T { const { tie: _, ...rest } = e as T & { tie?: unknown }; return rest as unknown as T; }
function hatch(e: Extract<Ent, { t: "hatch" }>, was: Map<number, Ent>, is: Map<number, Ent>, blocks: Blocks): Ent {
  const { ids, seed } = e.tie!, src = ids.map((i) => is.get(i)), before = was.get(e.id);
  if (src.some((x) => !x)) return bare(e);
  const changed = ids.some((i) => was.get(i) !== is.get(i));
  if (!changed) return before && before !== e && before.t === "hatch" && before.loops !== e.loops ? bare(e) : e;
  const now = (src as Ent[]).flatMap((x) => mend(x, blocks));
  if (!seed) { const l = now.filter(G.isClosed).map((x) => G.flatten(x, 0.01).slice(1)); return l.length ? { ...e, loops: l } : bare(e); }
  const centre = (l: (Ent | undefined)[]): P | null => { const p = l.flatMap((x) => (x ? mend(x, blocks).flatMap((y) => G.flatten(y, 0.5)) : [])); if (!p.length) return null; const b = G.boxOf(p); return [(b[0] + b[2]) / 2, (b[1] + b[3]) / 2]; };
  const a = centre(ids.map((i) => was.get(i))), b = centre(src), tries = [seed, ...(a && b ? [G.add(seed, G.sub(b, a))] : []), ...(b ? [b] : [])];
  for (const p of tries) { const loops = G.boundary(p, now); if (loops) return { ...e, loops, tie: { ids, seed: p } }; }
  return bare(e);
}
