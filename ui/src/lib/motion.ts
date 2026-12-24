/** Playing back a simulated movement: where every part is at a moment, and a
 *  clock to run through it. Nothing is drawn here and React never hears of a
 *  frame: the view asks `tick` once a frame and moves the parts itself. */
import type { Vec3 } from "./api";

/** The core's shapes, as agreed with the motion solver. */
export type Pose = [number, number, number, number, number, number, number];
export type Track = { times: number[]; parts: string[]; /** [time][part]: x, y, z in mm, then a quaternion x, y, z, w about the model's origin. */ poses: Pose[][] };
export type JointSeries = { name: string; kind: string; a: string; b: string; angle_or_mm: number[]; speed: number[]; force_n: number[]; torque_nm: number[]; power_w: number[]; /** The motor's own torque in N m, or its force along a slide in N. */ motor: number[]; slide_mm: number[] };
export type Hit = { a: string; b: string; time: number; depth_mm: number };
export type MotionReport = { joints: JointSeries[]; hits: Hit[]; energy_drift: number; seconds: number; notes: string[]; withheld: string[]; parts: { name: string; kg: number }[]; /** The joints with a motor. */ motors: string[]; /** The parts in the order of the track. */ track: string[] };
export type MotionState = { running: boolean; progress: number; report: MotionReport | null; track: Track | null; error: string | null; fits: boolean };

/** The core's bulk numbers: how many moments and parts, the times, then seven numbers for each part at each moment. */
export function readTrack(data: ArrayBuffer, parts: string[]): Track {
  const [n, p] = new Uint32Array(data, 0, 2), all = new Float32Array(data, 8);
  if (p !== parts.length || all.length !== n + n * p * 7) throw new Error("the movement and its parts do not match");
  const at = (t: number, i: number) => Array.from(all.subarray(n + (t * p + i) * 7, n + (t * p + i + 1) * 7)) as Pose;
  return { times: Array.from(all.subarray(0, n)), parts, poses: Array.from({ length: n }, (_, t) => parts.map((_, i) => at(t, i))) };
}

/** The last sample at or before `t`, and how far it is to the next, 0 to 1. */
export function sampleAt(times: ArrayLike<number>, t: number): [number, number] {
  let lo = 0, hi = times.length - 1;
  if (hi <= 0 || t <= times[0]) return [0, 0];
  if (t >= times[hi]) return [hi, 0];
  while (hi - lo > 1) { const m = (lo + hi) >> 1; if (times[m] <= t) lo = m; else hi = m; }
  return [lo, (t - times[lo]) / (times[hi] - times[lo] || 1)];
}
/** A pose between two, the short way round. */
export function between(a: Pose, b: Pose, k: number, out: Float32Array | number[] = [], at = 0) {
  for (let i = 0; i < 3; i++) out[at + i] = a[i] + (b[i] - a[i]) * k;
  let dot = a[3] * b[3] + a[4] * b[4] + a[5] * b[5] + a[6] * b[6];
  const way = dot < 0 ? -1 : 1;
  dot = Math.min(1, dot * way);
  // Nearly the same: straight between is as good and does not divide by nothing.
  const angle = Math.acos(dot), s = Math.sin(angle), p = s < 1e-4 ? 1 - k : Math.sin((1 - k) * angle) / s, q = (s < 1e-4 ? k : Math.sin(k * angle) / s) * way;
  let n = 0;
  for (let i = 3; i < 7; i++) { out[at + i] = a[i] * p + b[i] * q; n += out[at + i] ** 2; }
  n = Math.sqrt(n) || 1;
  for (let i = 3; i < 7; i++) out[at + i] /= n;
  return out;
}
/** Every part's pose at `t`, seven numbers each in the track's order. */
export function posesAt(track: Track, t: number, out = new Float32Array(track.parts.length * 7)) {
  const [i, k] = sampleAt(track.times, t), a = track.poses[i], b = track.poses[Math.min(i + 1, track.poses.length - 1)];
  for (let p = 0; p < track.parts.length; p++) between(a[p], b[p], k, out, p * 7);
  return out;
}
/** Each part of the model on show and its place in the track, by name; parts of one name in their order. */
export function follow(names: string[], track: string[]): number[] {
  const used = new Set<number>();
  return names.map((n) => { const i = track.findIndex((t, k) => t === n && !used.has(k)); if (i >= 0) used.add(i); return i; });
}

/** What the view needs to move parts: seven numbers for each, or null to stand them as built. */
export type Mover = {
  /** Called once a frame. True when something moved, so the frame is drawn. */
  tick(now: number): boolean;
  /** Poses by the model's own parts. */
  poses(): (Pose | null)[] | null;
};

/** The clock over a track: play, pause, jump and speed. */
export class Player implements Mover {
  at = 0;
  speed = 1;
  playing = false;
  private last = 0;
  private stale = true;
  private flat: Float32Array<ArrayBuffer>;
  private place: number[];
  private watchers = new Set<() => void>();
  readonly track: Track;
  constructor(track: Track, names: string[]) { this.track = track; this.flat = new Float32Array(track.parts.length * 7); this.place = follow(names, track.parts); }
  get end() { return this.track.times.at(-1) ?? 0; }
  /** Hears of every move, to put a slider or a number in its place by hand. */
  watch(f: () => void) { this.watchers.add(f); return () => { this.watchers.delete(f); }; }
  private tell() { this.stale = true; this.watchers.forEach((f) => f()); }
  play() { if (this.at >= this.end) this.at = 0; this.playing = true; this.last = 0; this.tell(); }
  pause() { this.playing = false; this.tell(); }
  seek(t: number) { this.at = Math.min(this.end, Math.max(0, t)); this.tell(); }
  tick(now: number): boolean {
    if (this.playing) {
      // A tab that was asleep goes on from where it was.
      if (this.last) this.at += (Math.min(100, now - this.last) / 1000) * this.speed;
      this.last = now;
      if (this.at >= this.end) { this.at = this.end; this.playing = false; }
      this.tell();
    }
    const moved = this.stale;
    this.stale = false;
    return moved;
  }
  poses() { posesAt(this.track, this.at, this.flat); return this.place.map((p) => (p < 0 ? null : (Array.from(this.flat.subarray(p * 7, p * 7 + 7)) as Pose))); }
}

/** A part that turns in the wind, as agreed with the wind tunnel. */
export type Spinner = { name: string; axis: Vec3; centre_mm: Vec3; rpm: number; inertia_kg_m2: number | null };
export type Spun = { name: string; rpm: number; thrust_n: number; /** The whole push of the air on it along the model's x, y and z. */ force_n: Vec3; torque_nm: number; power_w: number; tip_mach: number; history: [number, number, number, number][] };

/** A pose that turns a part about an axis through a point. Right-handed, radians. */
export function turned(axis: Vec3, centre: Vec3, angle: number): Pose {
  const l = Math.hypot(...axis) || 1, s = Math.sin(angle / 2), [x, y, z] = axis.map((v) => (v / l) * s), w = Math.cos(angle / 2);
  // centre - q centre q*, so that the centre stays where it is.
  const [cx, cy, cz] = centre, tx = 2 * (y * cz - z * cy), ty = 2 * (z * cx - x * cz), tz = 2 * (x * cy - y * cx);
  return [-(w * tx + y * tz - z * ty), -(w * ty + z * tx - x * tz), -(w * tz + x * ty - y * tx), x, y, z, w];
}
/** The turning drawn at no more than this many turns a second: faster, the eye
 *  and the screen's own refresh make a blade seem to stand still or run backwards. */
export const EYE = 0.5;
export const drawnTurns = (rpm: number) => Math.sign(rpm) * Math.min(EYE, Math.abs(rpm) / 60);

/** Turns the parts that spin, at a speed the eye can follow; each keeps its share of the fastest. */
export class Turning implements Mover {
  private from = 0;
  private now = 0;
  private drawn = -1e9;
  private place: number[];
  private spinners: Spinner[];
  constructor(spinners: Spinner[], names: string[]) { this.spinners = spinners; this.place = follow(names, spinners.map((s) => s.name)); }
  /** Thirty frames a second, as the moving air: more would only cost the page the graphics chip. */
  tick(now: number) {
    if (now - this.drawn < 1000 / 30 - 2 || !this.spinners.some((s) => s.rpm !== 0)) return false;
    this.from ||= now; this.drawn = now; this.now = (now - this.from) / 1000;
    return true;
  }
  poses() {
    const top = Math.max(...this.spinners.map((s) => Math.abs(s.rpm)), 1e-9), pace = drawnTurns(top);
    return this.place.map((p) => (p < 0 ? null : turned(this.spinners[p].axis, this.spinners[p].centre_mm, (this.spinners[p].rpm / top) * pace * this.now * 2 * Math.PI)));
  }
}

export const isTurning = (kind: string) => /hinge|cylindrical|ball/i.test(kind);
/** The largest value of a series either way, with its sign. */
export const peak = (l: number[]) => l.reduce((m, v) => (Math.abs(v) > Math.abs(m) ? v : m), 0);
/** No more than `most` points of a series, keeping the highest and lowest of each stretch. */
export function outline(times: number[], values: number[], most = 240): [number, number][] {
  const n = Math.min(times.length, values.length);
  if (n <= most) return Array.from({ length: n }, (_, i) => [times[i], values[i]]);
  const out: [number, number][] = [], step = (2 * n) / most;
  for (let a = 0; a < n; a += step) {
    let lo = Math.floor(a), hi = lo;
    for (let i = lo; i < Math.min(n, Math.floor(a + step)); i++) { if (values[i] < values[lo]) lo = i; if (values[i] > values[hi]) hi = i; }
    for (const i of lo === hi ? [lo] : [Math.min(lo, hi), Math.max(lo, hi)]) out.push([times[i], values[i]]);
  }
  return out;
}
/** Hits close together in time between the same two parts are one touch that goes on. */
export function touches(hits: Hit[], gap: number): (Hit & { until: number })[] {
  const out: (Hit & { until: number })[] = [];
  for (const h of [...hits].sort((a, b) => a.time - b.time)) {
    const was = out.findLast((o) => o.a === h.a && o.b === h.b);
    if (was && h.time - was.until <= gap) { was.until = h.time; was.depth_mm = Math.max(was.depth_mm, h.depth_mm); } else out.push({ ...h, until: h.time });
  }
  return out;
}
