/** Outlines from a DXF or SVG file as geometry of a sketch. */
import { readDxf } from "../draft/files.ts";
import * as G from "../draft/geom.ts";
import type { P, Shape } from "../draft/geom.ts";
import { readSvg, runs } from "../lib/svgfile.ts";
import { geo, unshape, type Geo } from "./model.ts";

/** Each piece is solved for and drawn, so a drawing far beyond this would only be slow. */
const MOST = 400;
type Fresh = (kind: string, used: string[]) => string;

export function outlinesOf(text: string, kind: "svg" | "dxf", fresh: Fresh): { geos: Geo[]; said: string } {
  return kind === "svg" ? fromSvg(text, fresh) : fromDxf(text, fresh);
}
function checked(geos: Geo[], what: string): Geo[] {
  if (!geos.length) throw new Error(`There are no lines in that ${what} a sketch can use.`);
  if (geos.length > MOST) throw new Error(`That ${what} has ${geos.length} lines, and a sketch takes up to ${MOST}. ${what === "SVG" ? "Use Text or picture on a face instead, or simplify it." : "Take out what you do not need first."}`);
  return geos;
}
function fromDxf(text: string, fresh: Fresh) {
  const { doc, skipped } = readDxf(text), used: string[] = [], geos: Geo[] = [], left = new Set(skipped);
  const put = (k: Geo["kind"], f: (id: string) => Geo | null) => { const id = fresh(k, used), g = f(id); if (g) { used.push(id); geos.push(g); } };
  const one = (s: Shape) => {
    if (s.t === "line" || s.t === "circle" || s.t === "arc" || s.t === "point") put(s.t, (id) => unshape(id, s));
    else if (s.t === "pline") {
      const n = s.pts.length;
      for (let i = 0; i < (s.closed ? n : n - 1); i++) {
        const a = s.pts[i], b = s.pts[(i + 1) % n], w = s.bulge?.[i] ?? 0;
        if (G.dist(a, b) < 1e-6) continue;
        // A bulge is the tangent of a quarter of the angle the arc spans.
        if (Math.abs(w) < 1e-6) put("line", (id) => geo(id, "line", [a, b]));
        else { const h = (1 - w * w) / (4 * w), c: P = [(a[0] + b[0]) / 2 - (b[1] - a[1]) * h, (a[1] + b[1]) / 2 + (b[0] - a[0]) * h]; put("arc", (id) => geo(id, "arc", w > 0 ? [c, a, b] : [c, b, a], G.dist(c, a))); }
      }
    } else if (s.t === "ellipse" && Math.abs(Math.abs(s.e - s.s) - G.TAU) < 1e-6) put("ellipse", (id) => geo(id, "ellipse", [s.c, G.add(s.c, s.major)], G.len(s.major) * s.ratio));
    else if (s.t === "spline" || s.t === "ellipse") { const l = G.flatten(s), shut = G.isClosed(s), step = Math.max(1, Math.ceil(l.length / 24)); put("spline", (id) => ({ ...geo(id, "spline", l.filter((_, i) => i % step === 0 || (!shut && i === l.length - 1))), closed: shut })); }
    else left.add(s.t === "dim" ? "dimensions" : s.t === "text" ? "text" : "hatching and symbols");
  };
  doc.ents.forEach(one);
  return { geos: checked(geos, "DXF"), said: left.size ? `Left out: ${[...left].join(", ")}.` : "" };
}
function fromSvg(text: string, fresh: Fresh) {
  const d = readSvg(text), k = d.mm ? d.mm / d.view[2] : 1, used: string[] = [], geos: Geo[] = [];
  // Its middle comes to the origin, and y goes up.
  const at = ([x, y]: P): P => [+((x - d.view[0] - d.view[2] / 2) * k).toFixed(4), +((d.view[1] + d.view[3] / 2 - y) * k).toFixed(4)];
  const put = (kind: "line" | "spline", pts: P[], closed = false) => { const id = fresh(kind, used); used.push(id); geos.push({ ...geo(id, kind, pts), closed }); };
  for (const r of d.paths.flatMap((p) => runs(p))) {
    let p = r.from, now: P[] = [], way: P | null = null;
    const end = () => { if (now.length > 1) put(now.length > 2 ? "spline" : "line", now.map(at)); now = []; way = null; };
    for (const s of r.segs) {
      if (!s.c) { end(); if (G.dist(p, s.to) * k > 1e-4) put("line", [at(p), at(s.to)]); p = s.to; continue; }
      const [a, b] = s.c, out = G.sub(G.dist(a, p) > 1e-9 ? a : b, p);
      // A new curve where the line turns a corner.
      if (way && G.dot(G.unit(way), G.unit(out)) < 0.98) end();
      if (!now.length) now.push(p);
      for (const t of [0.25, 0.5, 0.75, 1]) { const u = 1 - t; now.push([0, 1].map((i) => u * u * u * p[i] + 3 * u * u * t * a[i] + 3 * u * t * t * b[i] + t * t * t * s.to[i]) as P); }
      way = G.sub(s.to, G.dist(s.to, b) > 1e-9 ? b : a); p = s.to;
    }
    // Curves all the way round, without a corner where they close, are one ring.
    if (now.length > 4 && G.dist(now[0], now[now.length - 1]) * k < 1e-3 && G.dist(now[0], r.from) * k < 1e-3) { now.pop(); put("spline", now.map(at), true); now = []; }
    end();
    if (G.dist(p, r.from) * k > 1e-3) put("line", [at(p), at(r.from)]);
  }
  return { geos: checked(geos, "SVG"), said: [d.mm ? "" : "The file gives no size in mm, so one of its units is 1 mm.", d.left.length ? `Left out: ${d.left.join(", ")}.` : ""].filter(Boolean).join(" ") };
}
