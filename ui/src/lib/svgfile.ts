/** An SVG drawing as outlines: every shape in it as one plain path, with groups, moves and turns worked in. */
export type Drawing = { paths: string[]; view: [number, number, number, number]; /** How wide it says it is. */ mm: number | null; /** What was left out, in words. */ left: string[] };
type M = [number, number, number, number, number, number];
type P = [number, number];
const ONE: M = [1, 0, 0, 1, 0, 0];
const mul = (a: M, b: M): M => [a[0] * b[0] + a[2] * b[1], a[1] * b[0] + a[3] * b[1], a[0] * b[2] + a[2] * b[3], a[1] * b[2] + a[3] * b[3], a[0] * b[4] + a[2] * b[5] + a[4], a[1] * b[4] + a[3] * b[5] + a[5]];

export function transform(s: string): M {
  let m = ONE;
  for (const [, f, inner] of s.matchAll(/(\w+)\s*\(([^)]*)\)/g)) {
    const n = (inner.match(/[-+]?(?:\d+\.?\d*|\.\d+)(?:e[-+]?\d+)?/gi) ?? []).map(Number), a = ((n[0] ?? 0) * Math.PI) / 180, [c, d] = [Math.cos(a), Math.sin(a)];
    const t: M | null = f === "matrix" && n.length === 6 ? (n as M) : f === "translate" ? [1, 0, 0, 1, n[0] ?? 0, n[1] ?? 0] : f === "scale" ? [n[0] ?? 1, 0, 0, n[1] ?? n[0] ?? 1, 0, 0] : f === "rotate" ? mul(mul([1, 0, 0, 1, n[1] ?? 0, n[2] ?? 0], [c, d, -d, c, 0, 0]), [1, 0, 0, 1, -(n[1] ?? 0), -(n[2] ?? 0)]) : f === "skewX" ? [1, 0, Math.tan(a), 1, 0, 0] : f === "skewY" ? [1, Math.tan(a), 0, 1, 0, 0] : null;
    if (t) m = mul(m, t);
  }
  return m;
}
/** One piece of an outline: a line to a point, or a curve with its two handles. */
export type Seg = { c?: [P, P]; to: P };
export type Run = { from: P; segs: Seg[]; shut: boolean };

/** Path data as lines and cubic curves, placed by `m`. */
export function runs(d: string, m: M = ONE): Run[] {
  const put = ([x, y]: P): P => [m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5]], out: Run[] = [];
  let i = 0, p: P = [0, 0], start: P = [0, 0], last: P | null = null, kind = "", now: Run | null = null;
  const num = () => { const t = d.slice(i).match(/^[\s,]*([-+]?(?:\d+\.?\d*|\.\d+)(?:e[-+]?\d+)?)/i); if (!t) throw new Error("That SVG has a path that cannot be read."); i += t[0].length; return +t[1]; };
  const flag = () => { const t = d.slice(i).match(/^[\s,]*([01])/); if (!t) throw new Error("That SVG has a path that cannot be read."); i += t[0].length; return t[1] === "1"; };
  const open = () => { if (!now) { now = { from: put(p), segs: [], shut: false }; out.push(now); } return now as Run; };
  const line = (q: P) => { open().segs.push({ to: put(q) }); p = q; }, curve = (a: P, b: P, q: P) => { open().segs.push({ c: [put(a), put(b)], to: put(q) }); p = q; };
  for (;;) {
    while (/[\s,]/.test(d[i] ?? "")) i++;
    if (i >= d.length) break;
    if (/[a-z]/i.test(d[i])) kind = d[i++]; else if (!kind || /z/i.test(kind)) throw new Error("That SVG has a path that cannot be read.");
    const k = kind.toUpperCase(), rel = kind !== k, o: P = rel ? p : [0, 0], at = (): P => { const x = num(); return [o[0] + x, o[1] + num()]; }, was = last; last = null;
    if (k === "M") { p = at(); start = p; now = null; kind = rel ? "l" : "L"; }
    else if (k === "Z") { if (now) (now as Run).shut = true; now = null; p = start; }
    else if (k === "L") line(at());
    else if (k === "H") line([o[0] + num(), p[1]]);
    else if (k === "V") line([p[0], o[1] + num()]);
    else if (k === "C") { const a = at(), b = at(); curve(a, b, at()); last = b; }
    else if (k === "S") { const a: P = was ? [2 * p[0] - was[0], 2 * p[1] - was[1]] : p, b = at(); curve(a, b, at()); last = b; }
    else if (k === "Q" || k === "T") { const c: P = k === "Q" ? at() : was ? [2 * p[0] - was[0], 2 * p[1] - was[1]] : p, q = at(), s = p; curve([s[0] + (2 / 3) * (c[0] - s[0]), s[1] + (2 / 3) * (c[1] - s[1])], [q[0] + (2 / 3) * (c[0] - q[0]), q[1] + (2 / 3) * (c[1] - q[1])], q); last = c; }
    else if (k === "A") { const rx = Math.abs(num()), ry = Math.abs(num()), turn = (num() * Math.PI) / 180, big = flag(), sweep = flag(); for (const [a, b, q] of arc(p, rx, ry, turn, big, sweep, at())) if (a) curve(a, b!, q); else line(q); }
    else throw new Error(`That SVG has a path with "${kind}" in it, which is no path command.`);
  }
  return out.filter((r) => r.segs.length);
}
/** An arc as cubic curves (SVG 1.1, appendix F.6). */
function arc(p: P, rx: number, ry: number, turn: number, big: boolean, sweep: boolean, q: P): [P | null, P | null, P][] {
  if (!rx || !ry) return [[null, null, q]];
  const c = Math.cos(turn), s = Math.sin(turn), dx = (p[0] - q[0]) / 2, dy = (p[1] - q[1]) / 2, x = c * dx + s * dy, y = -s * dx + c * dy;
  if (!x && !y) return [];
  const grow = Math.sqrt(Math.max(1, (x * x) / (rx * rx) + (y * y) / (ry * ry))); rx *= grow; ry *= grow;
  const k = (big === sweep ? -1 : 1) * Math.sqrt(Math.max(0, (rx * rx * ry * ry - rx * rx * y * y - ry * ry * x * x) / (rx * rx * y * y + ry * ry * x * x))), cx = (k * rx * y) / ry, cy = (-k * ry * x) / rx, mx = c * cx - s * cy + (p[0] + q[0]) / 2, my = s * cx + c * cy + (p[1] + q[1]) / 2;
  const a = Math.atan2((y - cy) / ry, (x - cx) / rx); let w = Math.atan2((-y - cy) / ry, (-x - cx) / rx) - a;
  if (sweep && w < 0) w += 2 * Math.PI; if (!sweep && w > 0) w -= 2 * Math.PI;
  const n = Math.max(1, Math.ceil(Math.abs(w) / (Math.PI / 2) - 1e-9)), h = w / n, t = (4 / 3) * Math.tan(h / 4), at = (u: number, v: number): P => [mx + c * rx * u - s * ry * v, my + s * rx * u + c * ry * v];
  return Array.from({ length: n }, (_, i) => { const a0 = a + h * i, a1 = a0 + h; return [at(Math.cos(a0) - t * Math.sin(a0), Math.sin(a0) + t * Math.cos(a0)), at(Math.cos(a1) + t * Math.sin(a1), Math.sin(a1) - t * Math.cos(a1)), i === n - 1 ? q : at(Math.cos(a1), Math.sin(a1))] as [P, P, P]; });
}
const n4 = (v: number) => String(+v.toFixed(4) + 0), pair = (p: P) => `${n4(p[0])} ${n4(p[1])}`;
export const written = (l: Run[]) => l.map((r) => `M${pair(r.from)}${r.segs.map((s) => (s.c ? `C${pair(s.c[0])} ${pair(s.c[1])} ${pair(s.to)}` : `L${pair(s.to)}`)).join("")}Z`).join("");

/** Reads the file. Nothing in it is run or put on the page. */
export function readSvg(text: string): Drawing {
  const doc = new DOMParser().parseFromString(text, "image/svg+xml"), root = doc.documentElement;
  if (root.localName !== "svg" || doc.getElementsByTagName("parsererror").length) throw new Error("That is not an SVG file that can be read.");
  const paths: string[] = [], left = new Set<string>();
  const v = (e: Element, k: string, d = 0) => { const x = parseFloat(e.getAttribute(k) ?? ""); return Number.isFinite(x) ? x : d; };
  const walk = (e: Element, m: M, fill: string | null) => {
    const t = e.localName, own = e.getAttribute("style") ?? "", said = (k: string) => own.match(new RegExp(`(?:^|;)\\s*${k}\\s*:\\s*([^;]+)`))?.[1].trim() ?? e.getAttribute(k);
    if (/^(defs|clipPath|mask|symbol|pattern|marker|metadata|style|script|title|desc)$/.test(t) || said("display") === "none" || said("visibility") === "hidden") return;
    if (/^(text|image|use|foreignObject)$/.test(t)) return void left.add({ text: "text (turn it into outlines first)", image: "a photo", use: "a reused symbol", foreignObject: "a web page" }[t]!);
    const at = e === root ? m : mul(m, transform(e.getAttribute("transform") ?? "")), paint = said("fill") ?? fill;
    const r = v(e, "r"), rx = v(e, "rx", r), ry = v(e, "ry", r), cx = v(e, "cx"), cy = v(e, "cy"), oval = `M${cx - rx} ${cy}A${rx} ${ry} 0 1 0 ${cx + rx} ${cy}A${rx} ${ry} 0 1 0 ${cx - rx} ${cy}Z`;
    const d = t === "path" ? e.getAttribute("d") : t === "circle" || t === "ellipse" ? (rx && ry ? oval : null) : t === "polygon" || t === "polyline" ? `M${e.getAttribute("points") ?? ""}Z` : t === "rect" ? box(v(e, "x"), v(e, "y"), v(e, "width"), v(e, "height"), v(e, "rx", v(e, "ry")), v(e, "ry", v(e, "rx"))) : null;
    if (t === "line") left.add("lines without an inside");
    if (d && d !== "MZ") { if (paint === "none") left.add("lines without an inside"); else { const w = written(runs(d, at)); if (w) paths.push(w); } }
    for (const k of e.children) walk(k, at, paint);
  };
  walk(root, ONE, null);
  if (!paths.length) throw new Error(left.size ? `That SVG has no filled shapes, only ${[...left].join(" and ")}.` : "That SVG has no filled shapes in it.");
  const size = (root.getAttribute("width") ?? "").match(/^\s*([\d.]+)\s*(mm|cm|in|pt)\s*$/), mm = size ? +size[1] * { mm: 1, cm: 10, in: 25.4, pt: 25.4 / 72 }[size[2] as "mm"] : null;
  const b = (root.getAttribute("viewBox") ?? "").split(/[\s,]+/).map(Number), w = v(root, "width", 100), h = v(root, "height", w);
  return { paths, view: b.length === 4 && b.every(Number.isFinite) && b[2] > 0 && b[3] > 0 ? (b as Drawing["view"]) : [0, 0, w, h], mm, left: [...left] };
}
function box(x: number, y: number, w: number, h: number, rx: number, ry: number): string | null {
  if (!(w > 0 && h > 0)) return null;
  rx = Math.min(rx, w / 2); ry = Math.min(ry, h / 2);
  return rx > 0 && ry > 0 ? `M${x + rx} ${y}H${x + w - rx}A${rx} ${ry} 0 0 1 ${x + w} ${y + ry}V${y + h - ry}A${rx} ${ry} 0 0 1 ${x + w - rx} ${y + h}H${x + rx}A${rx} ${ry} 0 0 1 ${x} ${y + h - ry}V${y + ry}A${rx} ${ry} 0 0 1 ${x + rx} ${y}Z` : `M${x} ${y}H${x + w}V${y + h}H${x}Z`;
}
