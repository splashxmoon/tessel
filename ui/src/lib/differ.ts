/** What a suggestion adds to the model and takes away, drawn over it. Each looks different by its lines too, not only by its colour. */
import * as THREE from "three";
import type { Vec3 } from "./api";

export type Side = { state: "pass" | "fail" | "unknown" | "stale" | "unchecked"; figure: string; limit: string; why: string } | null;
export type Compared = {
  parts: { name: string; was: number | null; now: number | null; how: "new" | "gone" | "changed" | "moved" | "look"; by: Vec3; /** Too detailed to show what differs. */ heavy: boolean; lo: Vec3; hi: Vec3; added_mm3: number; removed_mm3: number; from: Vec3 | null; to: Vec3 | null }[];
  pieces: { part: number; kind: "added" | "removed" }[];
  goals: { title: string; part: string; test: string | null; retest: boolean; from: Side; to: Side }[];
  /** Null when a part's material is not known. */
  grams: { from: number | null; to: number | null };
  size: { from: Vec3; to: Vec3 };
  /** One line for each part. */
  words: string[];
};
export type Tag = { p: Vec3; text: string };

const LOOK = {
  // Slanted lines and a full outline.
  added: { color: "#1f8f5f", hatch: "step(0.5, fract((gl_FragCoord.x + gl_FragCoord.y) / 16.0))" },
  // Crossed lines and a dashed outline.
  removed: { color: "#c8401c", hatch: "max(step(0.78, fract((gl_FragCoord.x + gl_FragCoord.y) / 14.0)), step(0.78, fract((gl_FragCoord.x - gl_FragCoord.y) / 14.0)))" },
};

export class DiffView {
  readonly group = new THREE.Group();
  private shapes = new THREE.Group();
  private mark = new THREE.Group();
  private names: Tag[] = [];
  private pin: Tag | null = null;
  private timer = 0;
  constructor(private clip: THREE.Plane, private redraw: () => void) { this.group.add(this.shapes, this.mark); }

  /** Null takes it off the model. */
  set(data: ArrayBuffer | null, c: Compared | null) {
    empty(this.shapes);
    this.names = [];
    if (data && c) {
      const u = new Uint32Array(data), f = new Float32Array(data);
      for (let i = 0, at = 1; i < u[0] && i < c.pieces.length; i++) {
        const corners = u[at], edges = u[at + 1], kind = c.pieces[i].kind;
        at += 2;
        const take = (n: number) => f.subarray(at, (at += n));
        const pos = take(corners * 3);
        take(corners * 3);
        const lines = take(edges * 6);
        at += corners / 3 + edges;
        this.shapes.add(this.solid(pos, kind), this.outline(lines, kind));
      }
      for (const p of c.parts.slice(0, 12)) {
        const what = { new: "New", gone: "Taken away", changed: "Changed", moved: "Moved", look: "New look" }[p.how];
        this.names.push({ p: [(p.lo[0] + p.hi[0]) / 2, (p.lo[1] + p.hi[1]) / 2, p.hi[2]], text: `${what}: ${p.name}` });
      }
    }
    this.redraw();
  }
  private solid(pos: Float32Array, kind: "added" | "removed") {
    const m = new THREE.MeshBasicMaterial({ color: LOOK[kind].color, transparent: true, side: THREE.DoubleSide, depthWrite: false, polygonOffset: true, polygonOffsetFactor: -2, polygonOffsetUnits: -2, clippingPlanes: [this.clip] });
    m.onBeforeCompile = (s) => { s.fragmentShader = s.fragmentShader.replace("#include <dithering_fragment>", `#include <dithering_fragment>\ngl_FragColor.a = 0.3 + 0.5 * ${LOOK[kind].hatch};`); };
    m.customProgramCacheKey = () => `diff-${kind}`;
    const o = new THREE.Mesh(new THREE.BufferGeometry().setAttribute("position", new THREE.BufferAttribute(pos, 3)), m);
    o.renderOrder = 5;
    return o;
  }
  private outline(pts: Float32Array, kind: "added" | "removed") {
    const g = new THREE.BufferGeometry().setAttribute("position", new THREE.BufferAttribute(pts, 3)), own = { color: LOOK[kind].color, depthTest: false, clippingPlanes: [this.clip] };
    g.computeBoundingSphere();
    const r = Math.max(g.boundingSphere?.radius ?? 1, 0.1);
    const l = new THREE.LineSegments(g, kind === "added" ? new THREE.LineBasicMaterial(own) : new THREE.LineDashedMaterial({ ...own, dashSize: r / 12, gapSize: r / 16 }));
    if (kind === "removed") l.computeLineDistances();
    l.renderOrder = 6;
    return l;
  }

  /** Points at a place for a while: a box around it, and its name. */
  show(lo: Vec3, hi: Vec3, text: string) {
    clearTimeout(this.timer);
    empty(this.mark);
    const b = new THREE.Box3(new THREE.Vector3(...lo), new THREE.Vector3(...hi)).expandByScalar(0.4), size = b.getSize(new THREE.Vector3()), box = new THREE.BoxGeometry(size.x, size.y, size.z);
    const l = new THREE.LineSegments(new THREE.EdgesGeometry(box), new THREE.LineBasicMaterial({ color: "#ef6a47", depthTest: false }));
    box.dispose();
    b.getCenter(l.position);
    l.renderOrder = 7;
    this.mark.add(l);
    this.pin = { p: [l.position.x, l.position.y, b.max.z], text };
    this.timer = window.setTimeout(() => this.unshow(), 9000);
    this.redraw();
  }
  unshow() { clearTimeout(this.timer); empty(this.mark); this.pin = null; this.redraw(); }

  /** Names to write over the view, where the model stands. */
  tags(): Tag[] {
    if (!this.group.visible) return [];
    const o = this.group.position;
    return [...this.names, ...(this.pin ? [this.pin] : [])].map((t) => ({ text: t.text, p: [t.p[0] + o.x, t.p[1] + o.y, t.p[2] + o.z] }));
  }
}
function empty(g: THREE.Group) {
  for (const o of [...g.children] as THREE.Mesh[]) { o.geometry.dispose(); (o.material as THREE.Material).dispose(); g.remove(o); }
}
