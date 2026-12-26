import * as THREE from "three";
import { OrbitControls } from "three/examples/jsm/controls/OrbitControls.js";
import { colourAt, SPEED } from "@/lib/flowmath";
import type { P } from "../types";

type Text = { text: string; at: P; turn: number; height: number };
type Face = { bare: P[][]; under: P[][]; /** Each piece of a poured area: its outline, then its holes. */ zones: P[][][]; silk: P[][]; texts: Text[] };
/** What `do: "view"` answers. */
export type Seen = {
  board: number[]; thickness: number; lo: P; hi: P; above: number; below: number; notes: string[];
  /** Triangles of one colour in a row. */
  shapes: { at: number[]; runs: [string, number][] }[];
  comps: { part: number; name: string; shape: number; place: { at: P; turn: number; back: boolean }; height: number; half: P }[];
  faces: Face[];
};
/** What `do: "warm"` answers. */
export type Warm = {
  parts: { part: number; name: string; watts: number; board: number; inside: number | null; how: string; limit: number | null }[];
  hottest: number; hottest_at: P; air: number; watts: number; front: (number | null)[]; back: (number | null)[]; nx: number; ny: number; cell: number; lo: P;
  findings: import("../types").Finding[]; notes: string[];
};
const ACCENT = "#ff7a50", COAT = "#1f6b47", COVERED = "#2f8a5e", BARE = "#dcb765", SILK = "#f2f1ea", CORE = "#c8b98a";
/** From the air's warmth to the hottest place, and at least so many degrees, so a cool board does not look hot. */
export const range = (w: Pick<Warm, "air" | "hottest">): [number, number] => [w.air, Math.max(w.hottest, w.air + 20)];
export const tint = (w: Warm, t: number) => { const [a, b] = range(w); return colourAt(SPEED, (t - a) / (b - a)); };

/** The board and its parts in three dimensions. It draws only when something changes. */
export class BoardView {
  private renderer = new THREE.WebGLRenderer({ antialias: true, alpha: true });
  private scene = new THREE.Scene();
  private camera = new THREE.PerspectiveCamera(30, 1, 0.5, 5000);
  private controls: OrbitControls;
  private group = new THREE.Group();
  private parts: { id: number; mesh: THREE.Mesh<THREE.BufferGeometry, THREE.MeshStandardMaterial> }[] = [];
  private faces: THREE.MeshStandardMaterial[] = [];
  private ring = new THREE.Mesh(new THREE.TorusGeometry(2, 0.22, 10, 40), new THREE.MeshBasicMaterial({ color: ACCENT, depthTest: false, transparent: true }));
  private seen: Seen | null = null;
  private warm: Warm | null = null;
  private inset = { left: 0, right: 0 };
  private dirty = 0;
  private watch: ResizeObserver;
  private framed = "";
  onPick: (part: number | null, add: boolean) => void = () => {};

  constructor(private box: HTMLElement) {
    this.renderer.setPixelRatio(Math.min(devicePixelRatio, 2));
    box.append(this.renderer.domElement);
    this.camera.up.set(0, 0, 1);
    this.controls = new OrbitControls(this.camera, this.renderer.domElement);
    this.controls.addEventListener("change", this.draw);
    const key = new THREE.DirectionalLight(0xffffff, 2.2), low = new THREE.DirectionalLight(0xffffff, 1.2);
    key.position.set(-40, -60, 120);
    low.position.set(40, -30, -100);
    this.ring.renderOrder = 5;
    this.ring.visible = false;
    this.scene.add(new THREE.HemisphereLight(0xffffff, 0xb9bcc6, 1.8), key, low, this.group, this.ring);
    let from = [0, 0];
    const c = this.renderer.domElement;
    c.addEventListener("pointerdown", (e) => (from = [e.clientX, e.clientY]));
    c.addEventListener("pointerup", (e) => { if (e.button === 0 && Math.hypot(e.clientX - from[0], e.clientY - from[1]) < 4) this.onPick(this.under(e), e.shiftKey || e.metaKey); });
    this.watch = new ResizeObserver(() => this.size());
    this.watch.observe(box);
  }
  private draw = () => { this.dirty ||= requestAnimationFrame(() => { this.dirty = 0; this.renderer.render(this.scene, this.camera); }); };
  private size() {
    const w = this.box.clientWidth, h = this.box.clientHeight, { left, right } = this.inset;
    if (!w || !h) return;
    this.renderer.setSize(w, h);
    this.camera.aspect = w / h;
    // The board stands in the gap between the panels.
    this.camera.setViewOffset(w, h, (right - left) / 2, 0, w, h);
    this.draw();
  }
  private under(e: PointerEvent) {
    const r = this.renderer.domElement.getBoundingClientRect(), ray = new THREE.Raycaster();
    ray.setFromCamera(new THREE.Vector2(((e.clientX - r.left) / r.width) * 2 - 1, 1 - ((e.clientY - r.top) / r.height) * 2), this.camera);
    const hit = ray.intersectObjects(this.group.children, false)[0];
    return this.parts.find((p) => p.mesh === hit?.object)?.id ?? null;
  }
  setInset(left: number, right: number) { this.inset = { left, right }; this.size(); }
  private clear() {
    for (const o of this.group.children as THREE.Mesh[]) { o.geometry.dispose(); for (const m of [o.material].flat() as THREE.MeshStandardMaterial[]) { m.map?.dispose(); m.dispose(); } }
    this.group.clear();
    this.parts = [];
    this.faces = [];
  }
  set(s: Seen | null) {
    this.clear();
    this.seen = s;
    if (!s) return this.draw();
    // The board's triangles, sorted into its front, its back and its edge.
    const sides: number[][] = [[], [], []];
    for (let i = 0; i < s.board.length; i += 9) {
      const z = [2, 5, 8].map((k) => s.board[i + k]), t = s.thickness;
      sides[z.every((v) => v > t - 1e-3) ? 0 : z.every((v) => v < 1e-3) ? 1 : 2].push(...s.board.slice(i, i + 9));
    }
    const geo = new THREE.BufferGeometry(), all = sides.flat(), uv: number[] = [];
    for (let i = 0; i < all.length; i += 3) uv.push((all[i] - s.lo[0]) / (s.hi[0] - s.lo[0]), (all[i + 1] - s.lo[1]) / (s.hi[1] - s.lo[1]));
    geo.setAttribute("position", new THREE.Float32BufferAttribute(all, 3)).setAttribute("uv", new THREE.Float32BufferAttribute(uv, 2));
    geo.computeVertexNormals();
    let at = 0;
    sides.forEach((l, i) => { geo.addGroup(at, l.length / 3, i); at += l.length / 3; });
    this.faces = [0, 1].map(() => new THREE.MeshStandardMaterial({ roughness: 0.55 }));
    this.group.add(new THREE.Mesh(geo, [...this.faces, new THREE.MeshStandardMaterial({ color: CORE, roughness: 0.8 })]));
    for (const c of s.comps) {
      const shape = s.shapes[c.shape], g = new THREE.BufferGeometry();
      g.setAttribute("position", new THREE.Float32BufferAttribute(shape.at, 3));
      const color: number[] = [], k = new THREE.Color();
      for (const [hex, n] of shape.runs) { k.set(hex); for (let i = 0; i < n * 3; i++) color.push(k.r, k.g, k.b); }
      g.setAttribute("color", new THREE.Float32BufferAttribute(color, 3));
      g.computeVertexNormals();
      const mesh = new THREE.Mesh(g, new THREE.MeshStandardMaterial({ vertexColors: true, roughness: 0.5 }));
      // Over onto the back first, then turned, then moved.
      mesh.rotation.set(0, c.place.back ? Math.PI : 0, (c.place.turn * Math.PI) / 180, "ZYX");
      mesh.position.set(c.place.at[0], c.place.at[1], c.place.back ? 0 : s.thickness);
      this.group.add(mesh);
      this.parts.push({ id: c.part, mesh });
    }
    this.dress();
    // Only another board, not every change to this one, moves the camera.
    const key = [...s.lo, ...s.hi].join();
    if (key !== this.framed) { this.framed = key; this.look(false); }
  }
  setWarm(w: Warm | null) { this.warm = w; this.dress(); }
  private dress() {
    const s = this.seen, w = this.warm;
    if (!s) return;
    this.faces.forEach((m, i) => {
      m.map?.dispose();
      m.map = w ? heat(s, w, i) : paint(s, s.faces[i]);
      m.map.colorSpace = THREE.SRGBColorSpace;
      m.map.anisotropy = 8;
      m.needsUpdate = true;
    });
    for (const p of this.parts) {
      const m = p.mesh.material, of = w?.parts.find((q) => q.part === p.id);
      m.vertexColors = !w;
      m.color.set("#ffffff");
      if (w) { if (of) m.color.setRGB(...tint(w, of.inside ?? of.board), THREE.SRGBColorSpace); else m.color.set("#a9acb4"); }
      m.needsUpdate = true;
    }
    this.draw();
  }
  pick(ids: number[]) {
    for (const p of this.parts) { const on = ids.includes(p.id); p.mesh.material.emissive.set(on ? ACCENT : "#000000"); p.mesh.material.emissiveIntensity = on ? 0.45 : 0; }
    this.draw();
  }
  /** A ring round the place a finding is about. */
  point(at: P | null, back = false) {
    this.ring.visible = !!at && !!this.seen;
    if (at && this.seen) this.ring.position.set(at[0], at[1], back ? 0 : this.seen.thickness);
    this.draw();
  }
  /** From the front, or from the back as if the board was turned over like a page. */
  look(back: boolean) {
    const s = this.seen;
    if (!s) return;
    const mid = new THREE.Vector3((s.lo[0] + s.hi[0]) / 2, (s.lo[1] + s.hi[1]) / 2, s.thickness / 2);
    const wide = Math.max(this.box.clientWidth, 1), gap = Math.max(wide - this.inset.left - this.inset.right, 200) / wide;
    const half = Math.tan((this.camera.fov * Math.PI) / 360), size = Math.hypot(s.hi[0] - s.lo[0], s.hi[1] - s.lo[1]) / 2 + 2;
    const far = Math.max(size / half, size / (half * this.camera.aspect * gap));
    this.controls.target.copy(mid);
    this.camera.position.copy(mid).add(new THREE.Vector3(back ? 0.12 : -0.12, back ? 0.8 : -0.8, back ? -1 : 1).normalize().multiplyScalar(far));
    this.controls.update();
    this.draw();
  }
  close() {
    cancelAnimationFrame(this.dirty);
    this.watch.disconnect();
    this.clear();
    this.ring.geometry.dispose();
    this.ring.material.dispose();
    this.controls.dispose();
    this.renderer.dispose();
    this.renderer.domElement.remove();
  }
}

/** A sheet to draw on in board places. The back is drawn as seen through the board, which is how the texture lies. */
function sheet(s: Seen): [HTMLCanvasElement, CanvasRenderingContext2D] {
  const w = s.hi[0] - s.lo[0], h = s.hi[1] - s.lo[1], k = Math.min(40, 2048 / Math.max(w, h));
  const c = document.createElement("canvas");
  c.width = Math.max(1, Math.round(w * k));
  c.height = Math.max(1, Math.round(h * k));
  const x = c.getContext("2d")!;
  x.setTransform(c.width / w, 0, 0, -c.height / h, (-s.lo[0] * c.width) / w, (s.hi[1] * c.height) / h);
  return [c, x];
}
function paint(s: Seen, f: Face) {
  const [c, x] = sheet(s);
  const lines = (l: P[][], close: boolean) => { x.beginPath(); for (const p of l) { p.forEach((q, i) => (i ? x.lineTo(q[0], q[1]) : x.moveTo(q[0], q[1]))); if (close) x.closePath(); } };
  x.fillStyle = COAT;
  x.fillRect(s.lo[0], s.lo[1], s.hi[0] - s.lo[0], s.hi[1] - s.lo[1]);
  x.fillStyle = "#2a8057";
  for (const z of f.zones) { lines(z, true); x.fill("evenodd"); }
  // One by one: lines that turn the other way would cut holes in each other.
  x.fillStyle = COVERED;
  for (const l of f.under) { lines([l], true); x.fill(); }
  x.strokeStyle = SILK;
  x.lineWidth = 0.15;
  x.lineCap = x.lineJoin = "round";
  lines(f.silk, false);
  x.stroke();
  x.fillStyle = SILK;
  x.textAlign = "center";
  x.textBaseline = "alphabetic";
  const back = f === s.faces[1];
  for (const t of f.texts) {
    x.save();
    x.translate(t.at[0], t.at[1]);
    x.rotate((t.turn * Math.PI) / 180);
    x.scale(back ? -0.01 : 0.01, -0.01);
    // Capitals are 0.73 of the letters' size; drawn large, since browsers round small ones.
    x.font = `600 ${(t.height / 0.73) * 100}px Inter, system-ui, sans-serif`;
    x.fillText(t.text, 0, t.height * 50);
    x.restore();
  }
  x.fillStyle = BARE;
  for (const l of f.bare) { lines([l], true); x.fill(); }
  return new THREE.CanvasTexture(c);
}
function heat(s: Seen, w: Warm, face: number) {
  const small = document.createElement("canvas"), all = face ? w.back : w.front;
  small.width = w.nx;
  small.height = w.ny;
  const x = small.getContext("2d")!, img = x.createImageData(w.nx, w.ny);
  for (let i = 0; i < all.length; i++) {
    const at = ((w.ny - 1 - Math.floor(i / w.nx)) * w.nx + (i % w.nx)) * 4;
    tint(w, all[i] ?? w.air).forEach((v, k) => (img.data[at + k] = v * 255));
    img.data[at + 3] = 255;
  }
  x.putImageData(img, 0, 0);
  const [c, y] = sheet(s);
  // The last cells may reach past the edge of the board.
  y.translate(w.lo[0], w.lo[1] + w.ny * w.cell);
  y.scale(1, -1);
  y.drawImage(small, 0, 0, w.nx * w.cell, w.ny * w.cell);
  return new THREE.CanvasTexture(c);
}
