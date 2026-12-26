/** What is read off a curve: its value anywhere, its peaks, average, RMS, frequency and rise time. */

const SIZES = ["f", "p", "n", "µ", "m", "", "k", "M", "G", "T"];
/** "4.7 mA", with a real minus sign. */
export function eng(v: number | undefined | null, unit: string, figures = 4): string {
  if (v === undefined || v === null || !Number.isFinite(v)) return "–";
  const plain = unit === "dB" || unit === "°" || unit === "°C" || unit === "%", minus = v < 0 ? "−" : "", a = Math.abs(v);
  if (plain) return `${v < 0 && +a.toFixed(2) ? "−" : ""}${+a.toFixed(2)}${unit === "°" || unit === "%" ? "" : " "}${unit}`;
  if (a < 1e-15) return `0 ${unit}`;
  let e = Math.floor(Math.log10(a) / 3 + 1e-12);
  if (+(a / 1000 ** e).toPrecision(figures) >= 1000) e++;
  e = Math.max(-5, Math.min(4, e));
  return `${minus}${+(a / 1000 ** e).toPrecision(figures)} ${SIZES[e + 5]}${unit}`;
}

/** The first place in `at` that is not before x. */
export function find(at: number[], x: number): number {
  let lo = 0, hi = at.length;
  while (lo < hi) { const m = (lo + hi) >> 1; if (at[m] < x) lo = m + 1; else hi = m; }
  return lo;
}
/** The curve at x, straight between its points. */
export function value(at: number[], y: number[], x: number): number | null {
  if (!at.length || x < at[0] || x > at[at.length - 1]) return null;
  const i = find(at, x);
  if (i === 0 || at[i] === x) return y[i];
  const s = (x - at[i - 1]) / (at[i] - at[i - 1]);
  return y[i - 1] + (y[i] - y[i - 1]) * s;
}

export type Measured = { low: number; high: number; mean: number; rms: number; /** Peak to peak. */ swing: number; hz: number | null; /** Seconds from a tenth to nine tenths of the way up. */ rise: number | null };
/** Over from..to, or the whole curve. Null where there is nothing to measure. */
export function measure(at: number[], y: number[], from = -Infinity, to = Infinity): Measured | null {
  if (at.length < 2) return null;
  const a = Math.max(from, at[0]), b = Math.min(to, at[at.length - 1]);
  if (!(b > a)) return null;
  const xs = [a], ys = [value(at, y, a)!];
  for (let i = find(at, a); i < at.length && at[i] < b; i++) if (at[i] > a) { xs.push(at[i]); ys.push(y[i]); }
  xs.push(b); ys.push(value(at, y, b)!);
  let low = Infinity, high = -Infinity, area = 0, square = 0;
  for (const v of ys) { if (v < low) low = v; if (v > high) high = v; }
  for (let i = 1; i < xs.length; i++) { const h = xs[i] - xs[i - 1], p = ys[i - 1], q = ys[i]; area += (h * (p + q)) / 2; square += (h * (p * p + p * q + q * q)) / 3; }
  const swing = high - low, flat = swing <= 1e-6 * Math.max(Math.abs(high), Math.abs(low), 1e-9);
  return { low, high, swing, mean: area / (b - a), rms: Math.sqrt(square / (b - a)), hz: flat ? null : frequency(xs, ys, low, swing), rise: flat ? null : rise(xs, ys, low, swing) };
}
/** From the times it goes up through its middle, having been well under it. */
function frequency(xs: number[], ys: number[], low: number, swing: number): number | null {
  const mid = low + swing / 2, ups: number[] = [];
  let under = false;
  for (let i = 1; i < xs.length; i++) {
    if (ys[i - 1] < mid - swing * 0.1) under = true;
    if (under && ys[i - 1] < mid && ys[i] >= mid) { ups.push(xs[i - 1] + ((xs[i] - xs[i - 1]) * (mid - ys[i - 1])) / (ys[i] - ys[i - 1])); under = false; }
  }
  return ups.length > 1 ? (ups.length - 1) / (ups[ups.length - 1] - ups[0]) : null;
}
function rise(xs: number[], ys: number[], low: number, swing: number): number | null {
  const a = low + swing * 0.1, b = low + swing * 0.9;
  let from: number | null = null;
  const cross = (i: number, v: number) => xs[i - 1] + ((xs[i] - xs[i - 1]) * (v - ys[i - 1])) / (ys[i] - ys[i - 1]);
  for (let i = 1; i < xs.length; i++) {
    if (ys[i - 1] < a && ys[i] >= a) from = cross(i, a);
    if (ys[i] < a) from = null;
    if (from !== null && ys[i - 1] < b && ys[i] >= b) return cross(i, b) - from;
  }
  return null;
}

/** Points enough for `wide` pixels: the least and the most in each, so no peak is lost. */
export function points(at: number[], y: number[], px: (x: number) => number, from: number, to: number, wide: number): [number, number][] {
  const i0 = Math.max(0, find(at, from) - 1), i1 = Math.min(at.length - 1, find(at, to));
  const out: [number, number][] = [];
  if (i1 - i0 < wide * 2) { for (let i = i0; i <= i1; i++) out.push([at[i], y[i]]); return out; }
  let col = NaN, lo = 0, hi = 0, last = 0;
  const flush = () => { if (Number.isNaN(col)) return; for (const k of [...new Set([lo, hi, last])].sort((a, b) => a - b)) out.push([at[k], y[k]]); };
  for (let i = i0; i <= i1; i++) {
    const c = Math.floor(px(at[i]));
    if (c !== col) { flush(); col = c; out.push([at[i], y[i]]); lo = hi = i; }
    if (y[i] < y[lo]) lo = i; if (y[i] > y[hi]) hi = i; last = i;
  }
  flush();
  return out;
}

/** Round places for the marks of an axis. */
export function marks(lo: number, hi: number, about: number, log = false, turn = false): number[] {
  if (!(hi > lo)) return [];
  if (log && lo > 0 && hi / lo > 8) {
    const out: number[] = [], a = Math.ceil(Math.log10(lo) - 1e-9), b = Math.floor(Math.log10(hi) + 1e-9), every = Math.max(1, Math.ceil((b - a + 1) / about));
    for (let k = a; k <= b; k += every) out.push(10 ** k);
    // Too few of them on a short scale: twos and fives as well.
    if (out.length < 3) return Array.from({ length: b - a + 3 }, (_, i) => [1, 2, 5].map((m) => m * 10 ** (a - 1 + i))).flat().filter((v) => v >= lo * 0.999 && v <= hi * 1.001);
    return out;
  }
  const raw = (hi - lo) / Math.max(1, about), p = 10 ** Math.floor(Math.log10(raw)), step = (turn ? [1, 5, 15, 45, 90, 180, 360, 720, 1800] : [1, 2, 5, 10].map((m) => m * p)).find((s) => s >= raw * 0.999) ?? 10 * p;
  const out: number[] = [];
  for (let k = Math.ceil(lo / step - 1e-9); k * step <= hi + step * 1e-9; k++) out.push(k * step + 0);
  return out;
}
