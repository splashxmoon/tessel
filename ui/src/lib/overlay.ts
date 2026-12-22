import type { Vec3 } from "./api";

export type Project = (p: Vec3) => [number, number];
const NS = "http://www.w3.org/2000/svg";
/** A length for the screen, in millimetres or inches. */
export const length = (n: number, unit: "mm" | "in" = "mm") => unit === "in" ? `${(n / 25.4).toFixed(Math.abs(n) >= 254 ? 2 : 3)} in` : `${n.toFixed(Math.abs(n) >= 100 ? 1 : 2)} mm`;

/** Flat things on top of the 3D view: sizes, measurements, the axes and an agent's pointer. */
export class Overlay {
  readonly svg = document.createElementNS(NS, "svg");
  private hand = document.createElement("div");
  private at: Vec3 | null = null;
  /** The model's box, when its sizes are shown. */
  box: [Vec3, Vec3] | null = null;
  /** Points being measured, and where the pointer would land. */
  points: Vec3[] = [];
  aim: { p: Vec3; snapped: boolean } | null = null;
  unit: "mm" | "in" = "mm";

  constructor(host: HTMLElement, private pick: (axis: "x" | "y" | "z") => void) {
    this.svg.setAttribute("class", "overlay");
    this.hand.className = "agent-hand";
    this.hand.hidden = true;
    this.hand.innerHTML = `<svg width="18" height="20" viewBox="0 0 18 20"><path d="M2 2l5.200 14.5 2.5-5.7 5.8-2.300z" fill="currentColor" stroke="#fff" stroke-width="1.5" stroke-linejoin="round"/></svg><p><b></b><span></span></p>`;
    host.append(this.svg, this.hand);
    this.svg.addEventListener("click", (e) => { const a = (e.target as Element).closest<SVGElement>("[data-axis]")?.dataset.axis; if (a) this.pick(a as "x"); });
  }
  remove() { this.svg.remove(); this.hand.remove(); }

  /** Where the agent is working and what it is doing; null hides it. */
  point(p: { at: Vec3; name: string; text: string } | null) {
    this.hand.hidden = !p;
    this.at = p?.at ?? null;
    if (!p) return;
    this.hand.querySelector("b")!.textContent = p.name;
    this.hand.querySelector("span")!.textContent = p.text;
  }

  draw(to: Project, right: number, bottom: number, turn: (v: Vec3) => Vec3, left = 0) {
    const out: string[] = [], mm = (n: number) => length(n, this.unit).replace(/ (mm|in)$/, "");
    const label = (x: number, y: number, t: string, c = "") => {
      const w = t.length * 6.7 + 14;
      out.push(`<g class="tag ${c}" transform="translate(${x.toFixed(1)} ${y.toFixed(1)})"><rect x="${-w / 2}" y="-11" width="${w}" height="22" rx="7"/><text y="4">${t}</text></g>`);
    };
    const line = (a: [number, number], b: [number, number], c: string) => out.push(`<line class="${c}" x1="${a[0].toFixed(1)}" y1="${a[1].toFixed(1)}" x2="${b[0].toFixed(1)}" y2="${b[1].toFixed(1)}"/>`);
    if (this.box) {
      const [l, h] = this.box, g = Math.max(h[0] - l[0], h[1] - l[1], h[2] - l[2]) * 0.07 + 1;
      const rows: [Vec3, Vec3, Vec3, number][] = [
        [[l[0], l[1], l[2]], [h[0], l[1], l[2]], [0, -g, 0], h[0] - l[0]],
        [[h[0], l[1], l[2]], [h[0], h[1], l[2]], [g, 0, 0], h[1] - l[1]],
        [[l[0], l[1], l[2]], [l[0], l[1], h[2]], [-g, 0, 0], h[2] - l[2]],
      ];
      for (const [a, b, d, n] of rows) {
        const off = (p: Vec3, k = 1): Vec3 => [p[0] + d[0] * k, p[1] + d[1] * k, p[2] + d[2] * k];
        const p = to(off(a)), q = to(off(b));
        // Seen end on, a size says nothing.
        if (Math.hypot(p[0] - q[0], p[1] - q[1]) < 24) continue;
        line(to(a), to(off(a, 1.25)), "dim faint");
        line(to(b), to(off(b, 1.25)), "dim faint");
        line(p, q, "dim");
        for (const e of [p, q]) out.push(`<circle class="dim-end" cx="${e[0].toFixed(1)}" cy="${e[1].toFixed(1)}" r="2.5"/>`);
        label((p[0] + q[0]) / 2, (p[1] + q[1]) / 2, length(n, this.unit));
      }
    }
    const pts = this.points.map(to);
    const next = this.aim && to(this.aim.p);
    if (next) out.push(`<circle class="aim" data-on="${this.aim!.snapped}" cx="${next[0].toFixed(1)}" cy="${next[1].toFixed(1)}" r="${this.aim!.snapped ? 6 : 3.5}"/>`);
    for (const p of pts) out.push(`<circle class="spot" cx="${p[0].toFixed(1)}" cy="${p[1].toFixed(1)}" r="4"/>`);
    const a = this.points[0], b = this.points[1] ?? (a && this.aim?.p);
    if (a && b) {
      const p = to(a), q = to(b), d = [0, 1, 2].map((i) => Math.abs(b[i] - a[i]));
      line(p, q, "measure");
      const x = (p[0] + q[0]) / 2, y = (p[1] + q[1]) / 2;
      label(x, y, length(Math.hypot(d[0], d[1], d[2]), this.unit), "tag-strong");
      if (this.points.length === 2 && d.filter((n) => n > 0.005).length > 1) label(x, y + 26, `X ${mm(d[0])}  Y ${mm(d[1])}  Z ${mm(d[2])}`);
    }
    // The axes: a click looks along one.
    // In a narrow gap the bars at the bottom need the room, so the axes go up to the top corner.
    const o: [number, number] = [right - 46, right - left < 700 ? 112 : bottom - 46];
    const arms = (["x", "y", "z"] as const).map((n, i) => ({ n, v: turn([+(i === 0), +(i === 1), +(i === 2)]) })).sort((p, q) => p.v[2] - q.v[2]);
    out.push(`<g class="axes">`);
    for (const { n, v } of arms) {
      const x = o[0] + v[0] * 26, y = o[1] - v[1] * 26;
      out.push(`<g data-axis="${n}" class="axis-${n}"><line x1="${o[0]}" y1="${o[1]}" x2="${x.toFixed(1)}" y2="${y.toFixed(1)}"/><circle cx="${x.toFixed(1)}" cy="${y.toFixed(1)}" r="9"/><text x="${x.toFixed(1)}" y="${(y + 3.5).toFixed(1)}">${n.toUpperCase()}</text></g>`);
    }
    out.push(`</g>`);
    this.svg.innerHTML = out.join("");
    if (this.at) { const p = to(this.at); this.hand.style.transform = `translate(${p[0].toFixed(1)}px, ${p[1].toFixed(1)}px)`; }
  }
}
