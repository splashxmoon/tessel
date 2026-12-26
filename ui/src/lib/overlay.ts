import type { Vec3 } from "./api";
import { pin } from "./camera.ts";

export type Project = (p: Vec3) => [number, number];
const NS = "http://www.w3.org/2000/svg";
/** A length for the screen, in millimetres or inches. */
export const length = (n: number, unit: "mm" | "in" = "mm") => unit === "in" ? `${(n / 25.4).toFixed(Math.abs(n) >= 254 ? 2 : 3)} in` : `${n.toFixed(Math.abs(n) >= 100 ? 1 : 2)} mm`;

/** The cube's sides: name, the way out, then right and up as it is read. */
const SIDES: [string, Vec3, Vec3, Vec3][] = [
  ["FRONT", [0, -1, 0], [1, 0, 0], [0, 0, 1]], ["BACK", [0, 1, 0], [-1, 0, 0], [0, 0, 1]],
  ["RIGHT", [1, 0, 0], [0, 1, 0], [0, 0, 1]], ["LEFT", [-1, 0, 0], [0, -1, 0], [0, 0, 1]],
  ["TOP", [0, 0, 1], [1, 0, 0], [0, 1, 0]], ["BASE", [0, 0, -1], [1, 0, 0], [0, -1, 0]],
];

/** Flat things on top of the 3D view: sizes, measurements, the axes and an agent's pointer. */
export class Overlay {
  readonly svg = document.createElementNS(NS, "svg");
  private hand = document.createElement("div");
  /** What the svg holds now. */
  private drawn = "";
  private at: Vec3 | null = null;
  /** The model's box, when its sizes are shown. */
  box: [Vec3, Vec3] | null = null;
  /** Points being measured, and where the pointer would land. */
  points: Vec3[] = [];
  aim: { p: Vec3; snapped: boolean; kind?: string } | null = null;
  unit: "mm" | "in" = "mm";
  /** Names of planes and axes, and a line between the closest points of two picks. */
  tags: { p: Vec3; text: string }[] = [];
  gap: [Vec3, Vec3] | null = null;
  /** The line to what a drag has caught on, and the point the view is turning about. */
  guide: [Vec3, Vec3] | null = null;
  about: Vec3 | null = null;
  /** Until then the agent's pointer glides to where it goes next; after that it stays with the model. */
  private going = 0;
  /** The box being dragged; one from the right takes all it touches. */
  rect: { x0: number; y0: number; x1: number; y1: number; touch: boolean } | null = null;

  constructor(host: HTMLElement, private pick: (from: Vec3) => void, spin: (dx: number, dy: number, first: boolean) => void = () => {}) {
    this.svg.setAttribute("class", "overlay");
    this.hand.className = "agent-hand";
    this.hand.hidden = true;
    this.hand.innerHTML = `<svg width="18" height="20" viewBox="0 0 18 20"><path d="M2 2l5.200 14.5 2.5-5.7 5.8-2.300z" fill="currentColor" stroke="#fff" stroke-width="1.5" stroke-linejoin="round"/></svg><p><b></b><span></span></p>`;
    host.append(this.svg, this.hand);
    // The cube is drawn again on every frame the view moves, so a click, which
    // wants the same element under press and release, would often be lost.
    // A press that lets go where it started looks from there; a drag turns the view.
    this.svg.addEventListener("pointerdown", (e) => {
      const a = (e.target as Element).closest<SVGElement>("[data-from]")?.dataset.from;
      if (!a || e.button !== 0) return;
      e.preventDefault();
      let x = e.clientX, y = e.clientY, moved = false;
      const move = (m: PointerEvent) => {
        if (!moved && Math.hypot(m.clientX - e.clientX, m.clientY - e.clientY) < 4) return;
        spin(m.clientX - x, m.clientY - y, !moved);
        moved = true;
        x = m.clientX; y = m.clientY;
      };
      const up = () => { removeEventListener("pointermove", move, true); removeEventListener("pointerup", up, true); if (!moved) this.pick(a.split(",").map(Number) as Vec3); };
      addEventListener("pointermove", move, true);
      addEventListener("pointerup", up, true);
    });
  }
  remove() { this.svg.remove(); this.hand.remove(); }

  /** Where the agent is working and what it is doing; null hides it. */
  point(p: { at: Vec3; name: string; text: string } | null) {
    if (p && (!this.at || p.at.some((v, i) => Math.abs(v - this.at![i]) > 1e-3))) this.going = this.at ? performance.now() + 260 : 0;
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
    for (const t of this.tags) { const p = to(t.p); label(p[0], p[1], t.text.replace(/[<&>]/g, ""), "tag-ref"); }
    if (this.gap) { const [p, q] = this.gap.map(to); line(p, q, "measure"); for (const e of [p, q]) out.push(`<circle class="spot" cx="${e[0].toFixed(1)}" cy="${e[1].toFixed(1)}" r="3.5"/>`); }
    if (this.guide) { const [p, q] = this.guide.map(to); line(p, q, "guide"); for (const e of [p, q]) out.push(`<circle class="spot" cx="${e[0].toFixed(1)}" cy="${e[1].toFixed(1)}" r="3"/>`); }
    if (this.about) { const p = to(this.about); out.push(`<circle class="about" cx="${p[0].toFixed(1)}" cy="${p[1].toFixed(1)}" r="4"/>`); }
    if (this.rect) { const r = this.rect; out.push(`<rect class="box-pick" data-touch="${r.touch}" x="${Math.min(r.x0, r.x1)}" y="${Math.min(r.y0, r.y1)}" width="${Math.abs(r.x1 - r.x0)}" height="${Math.abs(r.y1 - r.y0)}"/>`); }
    const pts = this.points.map(to);
    const next = this.aim && to(this.aim.p);
    if (next) out.push(`<circle class="aim" data-on="${this.aim!.snapped}" cx="${next[0].toFixed(1)}" cy="${next[1].toFixed(1)}" r="${this.aim!.snapped ? 6 : 3.5}"/>`);
    if (next && this.aim!.kind) label(next[0], next[1] - 22, this.aim!.kind);
    for (const p of pts) out.push(`<circle class="spot" cx="${p[0].toFixed(1)}" cy="${p[1].toFixed(1)}" r="4"/>`);
    const a = this.points[0], b = this.points[1] ?? (a && this.aim?.p);
    if (a && b) {
      const p = to(a), q = to(b), d = [0, 1, 2].map((i) => Math.abs(b[i] - a[i]));
      line(p, q, "measure");
      const x = (p[0] + q[0]) / 2, y = (p[1] + q[1]) / 2;
      label(x, y, length(Math.hypot(d[0], d[1], d[2]), this.unit), "tag-strong");
      if (this.points.length === 2 && d.filter((n) => n > 0.005).length > 1) label(x, y + 26, `X ${mm(d[0])}  Y ${mm(d[1])}  Z ${mm(d[2])}`);
    }
    // The view cube: a click on a side or a corner looks from there.
    // Under the tools, clear of the bars at the bottom.
    const R = 21, o: [number, number] = [right - 52, 210];
    const at = (v: Vec3): [number, number, number] => { const q = turn(v); return [o[0] + q[0] * R, o[1] - q[1] * R, q[2]]; };
    const put = (q: number[]) => `${q[0].toFixed(1)},${q[1].toFixed(1)}`;
    out.push(`<g class="cube">`);
    for (const [name, n, u, v] of SIDES) {
      const c = turn(n);
      if (c[2] < 0.02) continue;
      const p = (a: number, b: number): Vec3 => [n[0] + u[0] * a + v[0] * b, n[1] + u[1] * a + v[1] * b, n[2] + u[2] * a + v[2] * b];
      const m = at(n), x = turn(u), y = turn(v), f = R / 21;
      out.push(`<g data-from="${n}"><polygon points="${[p(-1, -1), p(1, -1), p(1, 1), p(-1, 1)].map((q) => put(at(q))).join(" ")}" style="--lit:${(0.35 + c[2] * 0.65).toFixed(2)}"/><text transform="matrix(${(x[0] * f).toFixed(3)} ${(-x[1] * f).toFixed(3)} ${(-y[0] * f).toFixed(3)} ${(y[1] * f).toFixed(3)} ${m[0].toFixed(1)} ${m[1].toFixed(1)})" y="3.6">${name}</text></g>`);
    }
    for (const x of [-1, 1]) for (const y of [-1, 1]) for (const z of [-1, 1]) {
      const q = at([x, y, z]);
      if (q[2] > -0.6) out.push(`<circle data-from="${x},${y},${z}" class="cube-corner" cx="${q[0].toFixed(1)}" cy="${q[1].toFixed(1)}" r="5"/>`);
    }
    for (const [i, n] of (["X", "Y", "Z"] as const).entries()) {
      const from = at([-1, -1, -1]), d: Vec3 = [-1, -1, -1];
      d[i] = 1.75;
      const to2 = at(d);
      out.push(`<g class="axis-${n.toLowerCase()} cube-axis"><line x1="${from[0].toFixed(1)}" y1="${from[1].toFixed(1)}" x2="${to2[0].toFixed(1)}" y2="${to2[1].toFixed(1)}"/><text x="${(to2[0] + (to2[0] - from[0]) * 0.13).toFixed(1)}" y="${(to2[1] + (to2[1] - from[1]) * 0.13 + 3.5).toFixed(1)}">${n}</text></g>`);
    }
    out.push(`</g>`);
    // Unchanged while only the air moves: leave the page's layout alone.
    const html = out.join("");
    if (html !== this.drawn) { this.drawn = html; this.svg.innerHTML = html; }
    if (!this.at) return;
    // Always in sight: when its part is not, it waits at the side where the part is.
    const w = this.hand.offsetWidth, p = pin(to(this.at), { x0: left + 12, y0: 130, x1: Math.max(left + 40, right - w - 12), y1: bottom - 150 });
    this.hand.dataset.off = String(p.off);
    this.hand.style.transition = performance.now() < this.going ? "" : "none";
    this.hand.style.transform = `translate(${p.at[0].toFixed(1)}px, ${p.at[1].toFixed(1)}px)`;
  }
}
