import * as THREE from "three";
import type { Vec3 } from "./api";
import type { Spot } from "./plate";

type Shape = { body: number; faces: Uint32Array; mesh: THREE.BufferGeometry; edges: THREE.BufferGeometry; color: THREE.Color };
type Lying = { body: number; shape: number; quarter: boolean; mesh: THREE.Mesh<THREE.BufferGeometry, THREE.MeshStandardMaterial>; line: THREE.LineSegments<THREE.BufferGeometry, THREE.LineBasicMaterial> };
export type PlateHit = { p: THREE.Vector3; i: number; x: number; y: number; line: THREE.LineSegments; normal: Vec3; at: Lying; face: number };
const ACCENT = new THREE.Color("#ff7a50");
/** What an issue is about, lit up on the pieces. */
export type Lit = { kind: "overhang" | "thin"; bodies: number[] } | null;

/** The pieces as they will lie on the printer's bed, copies and all. */
export class PlateView {
  readonly group = new THREE.Group();
  lo = new THREE.Vector3();
  hi = new THREE.Vector3();
  private shapes: Shape[] = [];
  private marks: { body: number; kind: "overhang" | "thin"; geo: THREE.BufferGeometry }[] = [];
  private lying: Lying[] = [];
  private spots: Spot[] = [];
  private glow = new THREE.Group();
  private chosen = -1;
  private lit: Lit = null;
  /** Waiting for a click on the face that goes down. */
  private picking = false;
  private over = "";
  /** Shown instead of the layers, once there are any. */
  front = false;
  onPick: (body: number) => void = () => {};
  onFace: (body: number, normal: Vec3) => void = () => {};

  constructor(private clip: THREE.Plane, private changed: () => void) { this.group.add(this.glow); }
  get shown() { return this.lying.length > 0; }

  /** The shapes as the "plate" data gives them, and where their copies lie. */
  set(data: ArrayBuffer | null, spots: Spot[], bed: Vec3) {
    this.clear();
    if (data) {
      const u = new Uint32Array(data), f = new Float32Array(data);
      let at = 1;
      const take = (n: number) => f.subarray(at, (at += n));
      const geo = (pos: Float32Array) => new THREE.BufferGeometry().setAttribute("position", new THREE.BufferAttribute(pos, 3));
      for (let p = 0; p < u[0]; p++) {
        const [body, parts, marks] = u.subarray(at, (at += 3));
        for (let i = 0; i < parts; i++) {
          const [r, g, b, corners, edges] = u.subarray(at, (at += 5));
          const mesh = geo(take(corners * 3));
          mesh.setAttribute("normal", new THREE.BufferAttribute(take(corners * 3), 3));
          const line = geo(take(edges * 6)), faces = u.subarray(at, (at += corners / 3));
          at += edges;
          this.shapes.push({ body, faces, mesh, edges: line, color: new THREE.Color().setRGB(r / 255, g / 255, b / 255, THREE.SRGBColorSpace) });
        }
        for (let i = 0; i < marks; i++) {
          const [kind, corners] = u.subarray(at, (at += 2));
          this.marks.push({ body, kind: kind ? "thin" : "overhang", geo: geo(take(corners * 3)) });
        }
      }
    }
    this.spots = spots.map((s) => ({ ...s, x: s.x - bed[0] / 2, y: s.y - bed[1] / 2 }));
    this.lo.setScalar(Infinity);
    this.hi.setScalar(-Infinity);
    for (const s of this.spots) this.shapes.forEach((shape, i) => {
      if (shape.body !== s.body) return;
      const mesh = new THREE.Mesh(shape.mesh, new THREE.MeshStandardMaterial({ color: shape.color, roughness: 0.62, side: THREE.DoubleSide, shadowSide: THREE.BackSide, clippingPlanes: [this.clip] }));
      const line = new THREE.LineSegments(shape.edges, new THREE.LineBasicMaterial({ transparent: true, opacity: 0.75, clippingPlanes: [this.clip] }));
      mesh.castShadow = mesh.receiveShadow = true;
      for (const o of [mesh, line]) { this.lay(o, s); this.group.add(o); }
      shape.mesh.computeBoundingBox();
      const b = shape.mesh.boundingBox!.clone().applyMatrix4(mesh.matrixWorld);
      this.lo.min(b.min);
      this.hi.max(b.max);
      this.lying.push({ body: s.body, shape: i, quarter: s.quarter, mesh, line });
    });
    this.dress();
  }
  private lay(o: THREE.Object3D, s: Spot) {
    o.position.set(s.x, s.y, 0);
    o.rotation.z = s.quarter ? Math.PI / 2 : 0;
    o.updateMatrixWorld();
  }
  private clear() {
    for (const l of this.lying) { l.mesh.material.dispose(); l.line.material.dispose(); this.group.remove(l.mesh, l.line); }
    for (const s of this.shapes) { s.mesh.dispose(); s.edges.dispose(); }
    for (const m of this.marks) m.geo.dispose();
    this.lying = [];
    this.shapes = [];
    this.marks = [];
    this.over = "";
    this.unglow();
  }
  private unglow() {
    for (const o of [...this.glow.children] as THREE.Mesh[]) { (o.material as THREE.Material).dispose(); if (o.userData.own) o.geometry.dispose(); this.glow.remove(o); }
  }
  private shine(geo: THREE.BufferGeometry, body: number, color: string, own = false) {
    for (const s of this.spots) if (s.body === body) {
      // Drawn through the piece too: overhangs face down, away from the eye.
      for (const [opacity, depthTest] of [[0.85, true], [0.28, false]] as const) {
        const o = new THREE.Mesh(geo, new THREE.MeshBasicMaterial({ color, transparent: true, opacity, depthTest, depthWrite: false, side: THREE.DoubleSide, polygonOffset: true, polygonOffsetFactor: -2, polygonOffsetUnits: -2, clippingPlanes: [this.clip] }));
        o.userData.own = own;
        o.renderOrder = 3;
        this.lay(o, s);
        this.glow.add(o);
      }
    }
  }
  /** A frame on the bed around a chosen piece, whatever its own colour. */
  private outline(m: THREE.Mesh) {
    const b = m.geometry.boundingBox!.clone().applyMatrix4(m.matrixWorld), box = (by: number) => [[b.min.x - by, b.min.y - by], [b.max.x + by, b.min.y - by], [b.max.x + by, b.max.y + by], [b.min.x - by, b.max.y + by]].map(([x, y]) => new THREE.Vector2(x, y));
    const shape = new THREE.Shape(box(3));
    shape.holes.push(new THREE.Path(box(2)));
    const o = new THREE.Mesh(new THREE.ShapeGeometry(shape), new THREE.MeshBasicMaterial({ color: ACCENT, side: THREE.DoubleSide, depthWrite: false }));
    o.position.z = 0.15;
    o.userData.own = true;
    this.glow.add(o);
  }
  private dress() {
    for (const l of this.lying) {
      const on = l.body === this.chosen;
      l.mesh.material.emissive.copy(ACCENT);
      l.mesh.material.emissiveIntensity = on && !this.lit ? 0.14 : 0;
      l.line.material.color.copy(on ? ACCENT : this.shapes[l.shape].color).multiplyScalar(on ? 1 : 0.28);
    }
    this.unglow();
    if (!this.lit) for (const l of this.lying) if (l.body === this.chosen) this.outline(l.mesh);
    if (this.lit) for (const m of this.marks) if (m.kind === this.lit.kind && this.lit.bodies.includes(m.body)) this.shine(m.geo, m.body, m.kind === "thin" ? "#e0359a" : "#ff5a2e");
    this.changed();
  }
  choose(body: number) { if (body !== this.chosen) { this.chosen = body; this.dress(); } }
  light(l: Lit) { this.lit = l; this.dress(); }
  pick(on: boolean) { this.picking = on; this.over = ""; this.dress(); }

  hit(ray: THREE.Raycaster, x: number, y: number): PlateHit | null {
    if (!this.group.visible) return null;
    const h = ray.intersectObjects(this.lying.map((l) => l.mesh), false).find((q) => this.clip.distanceToPoint(q.point) >= 0);
    const at = h && this.lying.find((l) => l.mesh === h.object);
    if (!h || !at) return null;
    // The direction the face looks, for the piece as it stands before any quarter turn.
    const n = h.face!.normal;
    return { p: h.point, i: at.body, x, y, line: at.line, normal: [n.x, n.y, n.z], at, face: this.shapes[at.shape].faces[h.faceIndex!] };
  }
  /** Lights the face under the pointer while one is being picked. Returns the cursor. */
  hover(h: PlateHit | null) {
    if (!this.picking) return h ? "pointer" : "";
    const key = h ? `${h.at.shape}:${h.face}` : "";
    if (key !== this.over) {
      this.over = key;
      this.dress();
      if (h) {
        const s = this.shapes[h.at.shape], from = s.mesh.getAttribute("position"), pts: number[] = [];
        s.faces.forEach((f, t) => { if (f === h.face) for (let k = t * 3; k < t * 3 + 3; k++) pts.push(from.getX(k), from.getY(k), from.getZ(k)); });
        this.shine(new THREE.BufferGeometry().setAttribute("position", new THREE.Float32BufferAttribute(pts, 3)), h.i, "#ff7a50", true);
      }
    }
    return h ? "crosshair" : "";
  }
  click(h: PlateHit | null) {
    if (this.picking && h) this.onFace(h.i, h.normal);
    else if (!this.picking) this.onPick(h ? h.i : -1);
  }
}
