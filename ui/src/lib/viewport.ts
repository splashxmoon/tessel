import * as THREE from "three";
import { OrbitControls } from "three/examples/jsm/controls/OrbitControls.js";
import { TransformControls } from "three/examples/jsm/controls/TransformControls.js";
import type { Vec3 } from "./api";
import { Overlay } from "./overlay";
import type { Spot } from "./plate";
import { PlateView, type PlateHit } from "./plateview";

/** Draft is flat and draws itself; the 3D view waits behind it. */
export type Mode = "draft" | "design" | "print" | "flow";
export type Look = "edges" | "plain" | "xray" | "wire";
export type Axis = "x" | "y" | "z";
/** The handles on a chosen part: move, turn or scale it. */
export type Handle = "move" | "turn" | "scale";
/** Where the camera stands and what it looks at, to come back to later. */
export type Camera = { at: Vec3; to: Vec3; flat: boolean };
export type Unit = "mm" | "in";
type Piece = { mesh: THREE.Mesh<THREE.BufferGeometry, THREE.MeshStandardMaterial>; line: THREE.LineSegments<THREE.BufferGeometry, THREE.LineBasicMaterial>; name: number; print: string; faces: Uint32Array; chains: Uint32Array; ink: THREE.Color; grow: { from: { value: number }; to: { value: number } } };
const ACCENT = new THREE.Color("#ff7a50");
export const PATH_COLORS = ["#ff8a5c", "#ffc48a", "#6d8dff", "#8fd6c4", "#c9b8f5", "#b9bcc4"];
export const PATH_NAMES = ["Outer wall", "Inner wall", "Solid fill", "Infill", "Support", "Skirt or brim"];

/** Slow to fast, shared by the slice, the streamlines and the legend. */
const RAMP = /* glsl */ `
vec3 ramp(float t) {
  t = clamp(t, 0.0, 1.0);
  vec3 a = vec3(0.18, 0.2, 0.52), b = vec3(0.2, 0.52, 0.88), c = vec3(0.36, 0.8, 0.72), d = vec3(0.99, 0.82, 0.42), e = vec3(0.95, 0.39, 0.27);
  if (t < 0.25) return mix(a, b, t * 4.0);
  if (t < 0.5) return mix(b, c, t * 4.0 - 1.0);
  if (t < 0.75) return mix(c, d, t * 4.0 - 2.0);
  return mix(d, e, t * 4.0 - 3.0);
}
vec3 press(float p) {
  vec3 mid = vec3(0.93, 0.93, 0.94);
  return p > 0.0 ? mix(mid, vec3(0.93, 0.32, 0.26), min(p, 1.0)) : mix(mid, vec3(0.2, 0.42, 0.92), min(-p / 1.4, 1.0));
}`;

const FIELD = /* glsl */ `
uniform highp sampler3D field; uniform vec3 lo; uniform vec3 span;
vec4 at(vec3 p) { return texture(field, (p - lo) / span); }
bool within(vec3 p) { vec3 q = (p - lo) / span; return all(greaterThan(q, vec3(0.0))) && all(lessThan(q, vec3(1.0))); }`;

/** The 3D view. It draws only when something changes, or while air is moving. */
export class Viewport {
  private renderer: THREE.WebGLRenderer;
  private scene = new THREE.Scene();
  private camera = new THREE.PerspectiveCamera(32, 1, 1, 20000);
  private controls: OrbitControls;
  private key = new THREE.DirectionalLight(0xffffff, 2.4);
  private hemi = new THREE.HemisphereLight(0xffffff, 0xc9ccd6, 1.7);
  private model = new THREE.Group();
  private bed = new THREE.Group();
  private paths: THREE.Mesh | null = null;
  private pathEnds: Uint32Array = new Uint32Array();
  private air = new THREE.Group();
  private streams: THREE.Mesh | null = null;
  private plane: THREE.Mesh;
  private tex: THREE.Data3DTexture | null = null;
  private fieldU = {
    field: { value: null as THREE.Data3DTexture | null },
    lo: { value: new THREE.Vector3() },
    span: { value: new THREE.Vector3(1, 1, 1) },
    cell: { value: 1 },
    top: { value: 1.4 },
    show: { value: 0 },
  };
  private clip = new THREE.Plane(new THREE.Vector3(0, -1, 0), 0);
  /** On the print bed: the pieces as they will be printed. */
  readonly plate = new PlateView(this.clip, () => (this.dirty = true));
  private mode: Mode = "design";
  private lo = new THREE.Vector3(-20, -20, 0);
  private hi = new THREE.Vector3(20, 20, 40);
  private bedSize: Vec3 = [256, 256, 256];
  private dirty = true;
  private raf = 0;
  private dead = false;
  private seen: ResizeObserver;
  private fly: { from: THREE.Vector3; to: THREE.Vector3; tf: THREE.Vector3; tt: THREE.Vector3; at: number } | null = null;
  private flags = { streams: true, plane: true, pressure: true };
  private section = 1;
  private axis = 1;
  private still = matchMedia("(prefers-reduced-motion: reduce)").matches;
  /** Room taken by the panels at the sides, so the model sits in the gap. */
  private inset = { left: 0, right: 0 };
  private pieces: Piece[] = [];
  private hidden = new Set<number>();
  private lit = -1;
  private look: Look = "edges";
  private flat = false;
  private cutAxis: Axis = "y";
  private overlay: Overlay;
  private sliced = { value: 0 };
  private sizes = false;
  private measuring = false;
  private ray = new THREE.Raycaster();
  /** The piece an agent has just worked on, glowing until it settles. */
  private glow: { i: number; at: number; grows: boolean } | null = null;
  /** During live work the camera keeps up, until the person takes it. */
  private follow = false;
  private framed = 0;
  /** A part was clicked; -1 for the empty space around it. `add` keeps the others chosen. */
  onPick: (i: number, add: boolean) => void = () => {};
  /** A right-click, on a part or on the space around it (-1), at a place in the window. */
  onMenu: (i: number, x: number, y: number) => void = () => {};
  /** The handles while they are dragged (`done` false) and when they are let go. */
  onHandle: (kind: Handle, v: Vec3, done: boolean) => void = () => {};
  private chosen = new Set<number>();
  private hovered = -1;
  private gizmo: TransformControls;
  private grip = new THREE.Object3D();
  private handle: Handle | null = null;
  private gripFrom = new THREE.Matrix4();

  constructor(private host: HTMLElement) {
    const r = (this.renderer = new THREE.WebGLRenderer({ antialias: true, alpha: true, powerPreference: "high-performance" }));
    r.setPixelRatio(Math.min(devicePixelRatio, 2));
    r.shadowMap.enabled = true;
    r.shadowMap.type = THREE.PCFShadowMap;
    r.toneMapping = THREE.NeutralToneMapping;
    r.localClippingEnabled = true;
    host.appendChild(r.domElement);
    this.camera.up.set(0, 0, 1);
    this.controls = new OrbitControls(this.camera, r.domElement);
    this.controls.enableDamping = !this.still;
    this.controls.dampingFactor = 0.12;
    this.controls.zoomToCursor = true;
    this.controls.addEventListener("change", () => (this.dirty = true));
    this.controls.addEventListener("start", () => { this.fly = null; this.follow = false; });
    this.key.castShadow = true;
    this.key.shadow.mapSize.set(2048, 2048);
    this.key.shadow.radius = 6;
    this.key.shadow.bias = -0.0004;
    this.key.shadow.normalBias = 0.4;
    const fill = new THREE.DirectionalLight(0xdfe6ff, 0.7);
    fill.position.set(-1, 0.6, 0.3);
    this.scene.add(this.hemi, this.key, this.key.target, fill, this.bed, this.model, this.plate.group, this.air);
    this.plane = new THREE.Mesh(
      new THREE.PlaneGeometry(1, 1),
      new THREE.ShaderMaterial({
        uniforms: this.fieldU, side: THREE.DoubleSide, transparent: true, depthWrite: false,
        vertexShader: `varying vec3 w; void main() { w = (modelMatrix * vec4(position, 1.0)).xyz; gl_Position = projectionMatrix * viewMatrix * vec4(w, 1.0); }`,
        fragmentShader: `precision highp sampler3D; varying vec3 w; uniform float top; ${FIELD} ${RAMP}
          void main() {
            float v = length(at(w).xyz);
            vec3 q = abs((w - lo) / span - 0.5) * 2.0;
            float edge = 1.0 - smoothstep(0.82, 1.0, max(q.x, max(q.y, q.z)));
            float calm = smoothstep(0.03, 0.3, abs(v - 1.0));
            gl_FragColor = vec4(ramp(v / top), edge * mix(0.0, 0.9, calm));
          }`,
      }),
    );
    this.plane.visible = false;
    this.air.add(this.plane);
    this.overlay = new Overlay(host, (a) => this.view(a === "x" ? "right" : a === "y" ? "front" : "top"));
    this.gizmo = new TransformControls(this.camera, r.domElement);
    this.gizmo.setSpace("world");
    this.gizmo.size = 0.85;
    this.gizmo.addEventListener("change", () => (this.dirty = true));
    this.gizmo.addEventListener("dragging-changed", (e) => {
      const on = !!(e as unknown as { value: boolean }).value;
      this.controls.enabled = !on;
      if (on) { this.grip.updateMatrixWorld(); this.gripFrom.copy(this.grip.matrixWorld); }
      else if (this.handle) this.onHandle(this.handle, this.gripValue(), true);
    });
    this.gizmo.addEventListener("objectChange", () => { if (this.handle) { this.preview(); this.onHandle(this.handle, this.gripValue(), false); } });
    this.scene.add(this.grip, this.gizmo.getHelper());
    this.gizmo.getHelper().visible = false;
    this.watchPointer(r.domElement);
    this.setBed(this.bedSize);
    this.seen = new ResizeObserver(() => this.resize());
    this.seen.observe(host);
    this.resize();
    this.view("iso", true);
    const loop = (t: number) => {
      if (this.dead) return;
      this.raf = requestAnimationFrame(loop);
      if (this.fly) {
        const k = Math.min(1, (t - this.fly.at) / 520);
        const e = 1 - Math.pow(1 - k, 4);
        this.camera.position.lerpVectors(this.fly.from, this.fly.to, e);
        this.controls.target.lerpVectors(this.fly.tf, this.fly.tt, e);
        if (k >= 1) this.fly = null;
        this.dirty = true;
      }
      if (this.glow) this.shine(t);
      this.controls.update();
      const moving = this.mode === "flow" && this.streams?.visible && !this.still;
      if (moving) (this.streams!.material as THREE.ShaderMaterial).uniforms.time.value = t / 1000;
      if (this.dirty || moving) this.draw();
    };
    this.raf = requestAnimationFrame(loop);
  }

  dispose() {
    this.dead = true;
    cancelAnimationFrame(this.raf);
    this.seen.disconnect();
    this.controls.dispose();
    this.gizmo.dispose();
    this.overlay.remove();
    this.renderer.dispose();
    this.renderer.domElement.remove();
  }

  setInset(left: number, right: number) {
    this.inset = { left, right };
    this.shift();
  }

  private resize() {
    const w = Math.max(1, this.host.clientWidth), h = Math.max(1, this.host.clientHeight), was = this.renderer.getSize(new THREE.Vector2());
    if (was.x === w && was.y === h) return;
    this.renderer.setSize(w, h);
    this.camera.aspect = w / h;
    this.shift();
    // A new size empties the canvas. Left for the next frame, that shows as a flicker.
    this.draw();
  }
  private draw() {
    this.dirty = false;
    this.renderer.render(this.scene, this.camera);
    this.drawOver();
  }
  private shift() {
    const w = Math.max(1, this.host.clientWidth), h = Math.max(1, this.host.clientHeight);
    const shift = (this.inset.right - this.inset.left) / 2;
    this.camera.setViewOffset(w, h, shift, 0, w, h);
    this.camera.updateProjectionMatrix();
    this.dirty = true;
  }

  setDark(dark: boolean) {
    this.hemi.intensity = dark ? 1.05 : 1.7;
    this.key.intensity = dark ? 2.1 : 2.4;
    this.hemi.groundColor.set(dark ? 0x3a3d48 : 0xc9ccd6);
    this.bed.traverse((o) => {
      const m = (o as THREE.Mesh).material as THREE.Material & { color?: THREE.Color; opacity: number };
      if (o.name === "grid") { m.color!.set(dark ? 0xffffff : 0x1c2030); m.opacity = dark ? 0.09 : 0.09; }
      if (o.name === "rim") { m.color!.set(dark ? 0xffffff : 0x1c2030); m.opacity = dark ? 0.22 : 0.2; }
      if (o.name === "shade") m.opacity = dark ? 0.42 : 0.16;
    });
    this.dirty = true;
  }

  setBed(size: Vec3) {
    this.bedSize = size;
    const dark = document.documentElement.classList.contains("dark");
    free(this.bed);
    const [x, y] = size;
    const line = (pts: number[], name: string) => {
      const g = new THREE.BufferGeometry().setAttribute("position", new THREE.Float32BufferAttribute(pts, 3));
      const l = new THREE.LineSegments(g, new THREE.LineBasicMaterial({ transparent: true, depthWrite: false }));
      l.name = name;
      this.bed.add(l);
    };
    const grid: number[] = [];
    for (let i = Math.ceil(-x / 20); i <= x / 20; i++) grid.push(i * 10, -y / 2, 0, i * 10, y / 2, 0);
    for (let i = Math.ceil(-y / 20); i <= y / 20; i++) grid.push(-x / 2, i * 10, 0, x / 2, i * 10, 0);
    line(grid, "grid");
    const [a, b] = [x / 2, y / 2];
    line([-a, -b, 0, a, -b, 0, a, -b, 0, a, b, 0, a, b, 0, -a, b, 0, -a, b, 0, -a, -b, 0], "rim");
    const shade = new THREE.Mesh(new THREE.PlaneGeometry(4000, 4000), new THREE.ShadowMaterial({ transparent: true, depthWrite: false }));
    shade.name = "shade";
    shade.receiveShadow = true;
    shade.position.z = -0.05;
    this.bed.add(shade);
    this.setDark(dark);
    this.setGrid(this.gridOn);
    this.place();
  }

  /** `fit` frames the model again, for a new model rather than a moved slider. */
  setModel(data: ArrayBuffer, colors: Vec3[], lo: Vec3, hi: Vec3, fit: boolean) {
    const framed = this.follow || !this.overlay.svg.dataset.live;
    this.endLive();
    this.fill(new Uint32Array(data), new Float32Array(data), 0, colors, colors.map((_, i) => i));
    this.frame(lo, hi);
    if (fit && framed) this.view("iso");
  }

  /** One frame of a model an agent is still writing. Returns its number. */
  setLive(data: ArrayBuffer): number {
    const u = new Uint32Array(data), f = new Float32Array(data), [rev, active, n] = u;
    const colors: Vec3[] = [], names: number[] = [];
    for (let i = 0; i < n; i++) { const at = 3 + i * 4; colors.push([u[at], u[at + 1], u[at + 2]]); names.push(u[at + 3]); }
    const first = !this.overlay.svg.dataset.live, old = this.pieces.map((p) => p.print);
    if (first) { this.follow = true; this.framed = 0; this.overlay.svg.dataset.live = "1"; this.hidden.clear(); }
    this.setPaths(null);
    this.fill(u, f, 3 + n * 4, colors, names);
    const lo = new THREE.Vector3(Infinity, Infinity, Infinity), hi = lo.clone().negate();
    for (const p of this.pieces) { p.mesh.geometry.computeBoundingBox(); lo.min(p.mesh.geometry.boundingBox!.min); hi.max(p.mesh.geometry.boundingBox!.max); }
    this.frame(lo.toArray(), hi.toArray());
    const now = this.pieces[active];
    // Built up from the bed when it is new; only lit when it was changed.
    if (now) this.glow = { i: active, at: performance.now(), grows: !this.still && (first || !old.includes(now.print)) && !this.wasNamed.has(now.name) };
    this.wasNamed = new Set(names);
    if (this.glow) this.shine(performance.now());
    const r = lo.distanceTo(hi);
    // Follow when it outgrows the picture, or turns out much smaller.
    if (this.follow && (r > this.framed * 1.08 || r < this.framed * 0.5)) { this.framed = r; this.view("iso"); }
    return rev;
  }
  private wasNamed = new Set<number>();
  /** The agent's pointer, on the piece it works on. */
  setHand(name: string | null, text = "") {
    const i = this.glow?.i ?? this.lastLit, m = this.pieces[i]?.mesh;
    if (!name || !m) return this.overlay.point(null);
    m.geometry.computeBoundingBox();
    const b = m.geometry.boundingBox!, c = b.getCenter(new THREE.Vector3());
    this.overlay.point({ at: [c.x + this.model.position.x, c.y + this.model.position.y, b.max.z + this.model.position.z], name, text });
    this.dirty = true;
  }
  private lastLit = 0;
  endLive() {
    delete this.overlay.svg.dataset.live;
    this.wasNamed.clear();
    this.glow = null;
    this.overlay.point(null);
  }
  private shine(t: number) {
    const g = this.glow!, p = this.pieces[g.i], k = (t - g.at) / 1000;
    this.lastLit = g.i;
    if (!p) { this.glow = null; return; }
    const b = p.mesh.geometry.boundingBox!, up = g.grows ? Math.min(1, k / 0.32) : 1;
    p.grow.to.value = b.min.z + (b.max.z - b.min.z) * (1 - (1 - up) ** 2) * 1.01 + 0.01;
    p.grow.from.value = up < 1 ? (b.max.z - b.min.z) * 0.12 + 0.2 : 0;
    if (up >= 1) p.grow.to.value = 1e6;
    const heat = Math.max(0, 1 - k / 1.1);
    p.mesh.material.emissive.copy(ACCENT);
    p.mesh.material.emissiveIntensity = heat * 0.45;
    p.line.material.color.copy(p.ink).lerp(ACCENT, heat);
    p.line.visible = this.look !== "plain" && up >= 1 && p.mesh.visible;
    if (heat <= 0 && up >= 1) this.glow = null;
    this.dirty = true;
  }

  private frame(lo: Vec3, hi: Vec3) {
    this.lo.set(...lo);
    this.hi.set(...hi);
    this.place();
    this.setSection(this.section);
  }
  private fill(u32: Uint32Array, f32: Float32Array, at: number, colors: Vec3[], names: number[]) {
    free(this.model);
    this.pieces = [];
    this.lit = -1;
    this.hovered = -1;
    const count = u32[at++];
    for (let p = 0; p < count; p++) {
      const [corners, edges] = [u32[at], u32[at + 1]];
      at += 2;
      const take = (n: number) => f32.subarray(at, (at += n));
      const g = new THREE.BufferGeometry();
      const spots = take(corners * 3);
      g.setAttribute("position", new THREE.BufferAttribute(spots, 3));
      g.setAttribute("normal", new THREE.BufferAttribute(take(corners * 3), 3));
      const c = new THREE.Color().setRGB(colors[p][0] / 255, colors[p][1] / 255, colors[p][2] / 255, THREE.SRGBColorSpace);
      const mat = new THREE.MeshStandardMaterial({ color: c, roughness: 0.62, metalness: 0, side: THREE.DoubleSide, shadowSide: THREE.BackSide, clippingPlanes: [this.clip] });
      const grow = { from: { value: 0 }, to: { value: 1e6 } };
      // In the wind tunnel the surface shows the pressure on it. A new piece
      // rises out of the bed with a bright rim.
      mat.onBeforeCompile = (s) => {
        Object.assign(s.uniforms, this.fieldU, { rim: grow.from, upto: grow.to, sliced: this.sliced });
        s.vertexShader = s.vertexShader
          .replace("#include <common>", "#include <common>\nvarying vec3 vAt; varying vec3 vOut;")
          .replace("#include <begin_vertex>", "#include <begin_vertex>\nvAt = position; vOut = normal;");
        s.fragmentShader = s.fragmentShader
          .replace("#include <common>", `#include <common>\nprecision highp sampler3D; varying vec3 vAt; varying vec3 vOut; uniform float cell; uniform float show; uniform float rim; uniform float upto; uniform float sliced; ${FIELD} ${RAMP}`)
          .replace("#include <color_fragment>", `#include <color_fragment>
            if (vAt.z > upto) discard;
            if (show > 0.5) { vec3 q = vAt + normalize(vOut) * cell * 1.5; if (within(q)) diffuseColor.rgb = pow(press(at(q).w), vec3(2.2)); }`)
          // Behind a cut, the inside of a wall shows as solid, hatched material.
          .replace("#include <dithering_fragment>", `#include <dithering_fragment>
            if (sliced > 0.5 && !gl_FrontFacing) { float h = step(0.72, fract((gl_FragCoord.x + gl_FragCoord.y) / 14.0)); gl_FragColor = vec4(sRGBTransferOETF(vec4(diffuse, 1.0)).rgb * (0.86 - 0.22 * h), opacity); }`)
          .replace("#include <emissivemap_fragment>", `#include <emissivemap_fragment>
            if (rim > 0.0) totalEmissiveRadiance += vec3(1.0, 0.32, 0.12) * 1.6 * smoothstep(rim, 0.0, upto - vAt.z);`);
      };
      const mesh = new THREE.Mesh(g, mat);
      mesh.castShadow = mesh.receiveShadow = true;
      const eg = new THREE.BufferGeometry();
      eg.setAttribute("position", new THREE.BufferAttribute(take(edges * 6), 3));
      const faces = u32.subarray(at, (at += corners / 3)), chains = u32.subarray(at, (at += edges));
      const ink = c.clone().multiplyScalar(0.28);
      const line = new THREE.LineSegments(eg, new THREE.LineBasicMaterial({ color: ink.clone(), transparent: true, opacity: 0.75, clippingPlanes: [this.clip] }));
      line.name = "edges";
      this.model.add(mesh, line);
      this.pieces.push({ mesh, line, name: names[p], print: `${corners}:${spots.slice(0, 9).join()}:${spots.slice(-9).join()}`, faces, chains, ink, grow });
    }
    this.dress();
  }
  /** Shading, hidden parts and the part under the pointer. */
  private dress() {
    const dark = document.documentElement.classList.contains("dark");
    this.pieces.forEach((p, i) => {
      const m = p.mesh.material, on = !this.hidden.has(i), thin = this.look === "xray" || this.look === "wire";
      p.mesh.visible = on;
      // A chosen part is outlined in the accent colour, whatever the style.
      const picked = this.chosen.has(i);
      p.line.visible = on && (this.look !== "plain" || picked);
      p.mesh.castShadow = !thin;
      if (m.transparent !== thin) { m.transparent = thin; m.needsUpdate = true; }
      m.opacity = this.look === "wire" ? 0.04 : thin ? 0.28 : 1;
      m.depthWrite = !thin;
      p.line.material.opacity = thin ? 0.9 : 0.75;
      if (picked) p.line.material.color.copy(ACCENT);
      else if (this.look === "wire") p.line.material.color.set(dark ? 0xdfe3ee : 0x30343f); else p.line.material.color.copy(p.ink);
      if (picked) p.line.material.opacity = 1;
      if (this.glow?.i !== i) { m.emissive.copy(ACCENT); m.emissiveIntensity = i === this.lit ? 0.3 : this.chosen.has(i) ? 0.24 : i === this.hovered ? 0.12 : 0; }
    });
    this.dirty = true;
  }
  setLook(l: Look) { this.look = l; this.dress(); }
  setHidden(list: number[]) { this.hidden = new Set(list); this.dress(); }
  light(i: number) { if (i !== this.lit) { this.lit = i; this.dress(); } }
  /** The parts chosen in the view and the list, lit together. */
  choose(list: number[]) { this.chosen = new Set(list); this.dress(); }

  // ---- Handles ----

  /** Shows the handles at `pivot` (model space), or hides them with null. */
  setHandles(kind: Handle | null, pivot: Vec3 | null, snap: boolean) {
    const on = !!kind && !!pivot && this.mode === "design" && !this.overlay.svg.dataset.live;
    this.handle = on ? kind : null;
    this.unpreview();
    if (!on) { this.gizmo.detach(); this.gizmo.getHelper().visible = false; this.dirty = true; return; }
    this.grip.position.set(...pivot!).add(this.model.position);
    this.grip.rotation.set(0, 0, 0);
    this.grip.scale.set(1, 1, 1);
    this.grip.updateMatrixWorld();
    this.gizmo.attach(this.grip);
    this.gizmo.setMode(kind === "move" ? "translate" : kind === "turn" ? "rotate" : "scale");
    this.gizmo.setTranslationSnap(snap ? 1 : null);
    this.gizmo.setRotationSnap(snap ? THREE.MathUtils.degToRad(15) : null);
    this.gizmo.setScaleSnap(snap ? 0.05 : null);
    this.gizmo.getHelper().visible = true;
    this.dirty = true;
  }
  /** How far the handles have been dragged: mm, degrees, or a scale on each axis. */
  private gripValue(): Vec3 {
    const g = this.grip, from = new THREE.Vector3().setFromMatrixPosition(this.gripFrom);
    if (this.handle === "move") return g.position.clone().sub(from).toArray().map((n) => Math.round(n * 1000) / 1000) as Vec3;
    if (this.handle === "scale") return g.scale.toArray().map((n) => Math.max(0.01, Math.round(n * 1000) / 1000)) as Vec3;
    // The script turns about X, then Y, then Z, which is three.js's "ZYX".
    const e = new THREE.Euler().setFromQuaternion(g.quaternion, "ZYX");
    return [e.x, e.y, e.z].map((n) => Math.round(THREE.MathUtils.radToDeg(n) * 100) / 100) as Vec3;
  }
  /** The chosen pieces follow the handles until the new model is built. */
  private preview() {
    this.grip.updateMatrixWorld();
    const m = this.grip.matrixWorld.clone().multiply(this.gripFrom.clone().invert());
    for (const i of this.chosen) for (const o of [this.pieces[i]?.mesh, this.pieces[i]?.line]) if (o) { o.matrixAutoUpdate = false; o.matrix.copy(m); o.matrixWorldNeedsUpdate = true; }
    this.dirty = true;
  }
  private unpreview() {
    for (const p of this.pieces) for (const o of [p.mesh, p.line]) if (!o.matrixAutoUpdate) { o.matrixAutoUpdate = true; o.matrix.identity(); o.updateMatrix(); }
    this.dirty = true;
  }
  /** The middle of a piece's box and its size, in model space. */
  boxOf(i: number): { mid: Vec3; lo: Vec3; hi: Vec3 } | null {
    const g = this.pieces[i]?.mesh.geometry;
    if (!g) return null;
    g.computeBoundingBox();
    const b = g.boundingBox!;
    return { mid: b.getCenter(new THREE.Vector3()).toArray(), lo: b.min.toArray(), hi: b.max.toArray() };
  }

  // ---- Saved views ----

  getCamera(): Camera { return { at: this.camera.position.toArray(), to: this.controls.target.toArray(), flat: this.flat }; }
  goTo(c: Camera) {
    if (c.flat !== this.flat) this.setFlat(c.flat);
    const to = new THREE.Vector3(...c.at), tt = new THREE.Vector3(...c.to);
    this.depth(to.distanceTo(tt));
    if (this.still) { this.camera.position.copy(to); this.controls.target.copy(tt); }
    else this.fly = { from: this.camera.position.clone(), to, tf: this.controls.target.clone(), tt, at: performance.now() };
    this.dirty = true;
  }
  setUnit(u: Unit) { this.overlay.unit = u; this.dirty = true; }
  /** No perspective: a very long lens from far away. */
  setFlat(on: boolean) {
    const k = Math.tan((this.camera.fov * Math.PI) / 360);
    this.flat = on;
    this.camera.fov = on ? 2 : 32;
    const at = this.controls.target, d = this.camera.position.clone().sub(at).multiplyScalar(k / Math.tan((this.camera.fov * Math.PI) / 360));
    this.fly = null;
    this.camera.position.copy(at).add(d);
    this.depth(d.length());
  }
  private depth(d: number) {
    this.camera.near = this.flat ? d / 12 : d / 200;
    this.camera.far = d * (this.flat ? 6 : 40);
    this.camera.updateProjectionMatrix();
    this.dirty = true;
  }
  setSizes(on: boolean) { this.sizes = on; this.dirty = true; }
  setMeasure(on: boolean) {
    this.measuring = on;
    this.overlay.points = [];
    this.overlay.aim = null;
    this.renderer.domElement.style.cursor = on ? "crosshair" : "";
    this.dirty = true;
  }
  setGrid(on: boolean) { this.bed.traverse((o) => { if (o.name === "grid" || o.name === "rim") o.visible = on; }); this.gridOn = on; this.dirty = true; }
  private gridOn = true;
  /** A small picture of what is on screen now, without the panels. */
  snap(w = 144, h = 96): string {
    const el = this.renderer.domElement, k = this.renderer.getPixelRatio();
    this.renderer.render(this.scene, this.camera);
    const c = document.createElement("canvas");
    c.width = w * 2; c.height = h * 2;
    const free = (this.host.clientWidth - this.inset.left - this.inset.right) * k, tall = Math.min(el.height * 0.8, (free * h) / w), wide = (tall * w) / h;
    c.getContext("2d")!.drawImage(el, this.inset.left * k + (free - wide) / 2, (el.height - tall) / 2, wide, tall, 0, 0, c.width, c.height);
    return c.toDataURL("image/webp", 0.8);
  }

  private hit(e: MouseEvent) {
    const b = this.renderer.domElement.getBoundingClientRect(), x = e.clientX - b.left, y = e.clientY - b.top;
    this.ray.setFromCamera(new THREE.Vector2((x / b.width) * 2 - 1, 1 - (y / b.height) * 2), this.camera);
    if (this.mode === "print" && this.plate.shown) return this.plate.hit(this.ray, x, y);
    if (!this.model.visible) return null;
    const list = this.pieces.map((p) => p.mesh).filter((m) => m.visible);
    const h = this.ray.intersectObjects(list, false).find((q) => this.clip.distanceToPoint(q.point) >= 0);
    return h ? { p: h.point, i: this.pieces.findIndex((q) => q.mesh === h.object), x, y } : null;
  }
  /** The nearest corner within reach of the pointer, else the spot itself. */
  private corner(h: { p: THREE.Vector3; i: number; x: number; y: number; line?: THREE.LineSegments }) {
    const l = h.line ?? this.pieces[h.i].line, to = this.project(), a = l.geometry.getAttribute("position"), at = new THREE.Vector3();
    let best = 12, p: Vec3 = h.p.toArray(), snapped = false;
    const step = Math.max(1, Math.floor(a.count / 40000));
    for (let i = 0; i < a.count; i += step) {
      const v = at.fromBufferAttribute(a, i).applyMatrix4(l.matrixWorld).toArray() as Vec3, q = to(v), d = Math.hypot(q[0] - h.x, q[1] - h.y);
      if (d < best) { best = d; p = v; snapped = true; }
    }
    return { p, snapped };
  }
  private watchPointer(el: HTMLElement) {
    let down: [number, number] | null = null, wait = 0, onGrip = false;
    // The handles take the press before the camera does.
    el.addEventListener("pointerdown", (e) => { down = [e.clientX, e.clientY]; onGrip = !!this.handle && this.gizmo.axis !== null; }, true);
    el.addEventListener("pointermove", (e) => {
      if (e.buttons) return;
      cancelAnimationFrame(wait);
      wait = requestAnimationFrame(() => {
        const h = this.hit(e);
        if (this.measuring) {
          this.overlay.aim = h && this.overlay.points.length < 2 ? this.corner(h) : null;
        } else if (this.mode === "design") {
          const i = h && !(this.handle && this.gizmo.axis !== null) ? h.i : -1;
          el.style.cursor = this.handle && this.gizmo.axis !== null ? "pointer" : i >= 0 ? "pointer" : "";
          if (i !== this.hovered) { this.hovered = i; this.dress(); }
        } else if (this.mode === "print" && this.plate.shown) el.style.cursor = this.plate.hover(h as PlateHit | null);
        this.dirty = true;
      });
    });
    el.addEventListener("pointerleave", () => { if (this.hovered >= 0) { this.hovered = -1; this.dress(); } });
    el.addEventListener("contextmenu", (e) => {
      e.preventDefault();
      // A right-drag moves the camera; only a still right-click opens the menu.
      if (down && Math.hypot(e.clientX - down[0], e.clientY - down[1]) > 4) return;
      const h = this.measuring ? null : this.hit(e);
      this.onMenu(h ? h.i : -1, e.clientX, e.clientY);
    });
    el.addEventListener("pointerup", (e) => {
      if (!down || e.button !== 0 || onGrip || Math.hypot(e.clientX - down[0], e.clientY - down[1]) > 4) return;
      const h = this.hit(e), o = this.overlay;
      if (!this.measuring && this.mode === "print" && this.plate.shown) return this.plate.click(h as PlateHit | null);
      if (!this.measuring) return this.onPick(h ? h.i : -1, e.shiftKey || e.metaKey || e.ctrlKey);
      if (!h) return;
      const p = this.corner(h).p;
      o.points = o.points.length >= 2 ? [p] : [...o.points, p];
      o.aim = null;
      this.dirty = true;
    });
    el.addEventListener("dblclick", (e) => { const h = this.hit(e); if (h && !this.measuring) this.view("iso", false, this.mode === "print" ? -1 : h.i); });
  }
  private project() {
    const w = this.host.clientWidth, h = this.host.clientHeight, v = new THREE.Vector3();
    return (p: Vec3): [number, number] => { v.set(...p).project(this.camera); return [((v.x + 1) / 2) * w, ((1 - v.y) / 2) * h]; };
  }
  private drawOver() {
    this.camera.updateMatrixWorld();
    const m = this.camera.matrixWorldInverse, v = new THREE.Vector3(), [lo, hi] = this.span();
    const real = this.sizes && this.mode !== "flow" && (this.model.visible || this.plate.group.visible) && this.pieces.length;
    this.overlay.box = real ? [lo.toArray(), hi.toArray()] : null;
    this.overlay.draw(this.project(), this.host.clientWidth - this.inset.right, this.host.clientHeight, (d) => v.set(...d).transformDirection(m).toArray(), this.inset.left);
  }

  setMode(mode: Mode) {
    this.mode = mode;
    if (mode !== "design") this.setHandles(null, null, false);
    this.overlay.points = [];
    this.place();
    this.view("iso");
  }

  /** The corners of what is on show, where it stands. */
  private span(): [THREE.Vector3, THREE.Vector3] {
    if (this.mode === "print" && this.plate.shown) return [this.plate.lo.clone(), this.plate.hi.clone()];
    const o = this.model.position;
    return [this.lo.clone().add(o), this.hi.clone().add(o)];
  }
  /** The pieces laid out for printing, or none. Frames them when they are new. */
  setPlate(data: ArrayBuffer | null, spots: Spot[], bed: Vec3) {
    const had = this.plate.shown, was = this.plate.lo.distanceTo(this.plate.hi);
    this.plate.set(data, spots, bed);
    this.place();
    this.setSection(this.section);
    const now = this.plate.lo.distanceTo(this.plate.hi);
    if (this.mode === "print" && this.plate.shown && (!had || Math.abs(now - was) > was * 0.25)) this.view("iso");
  }

  private place() {
    const print = this.mode === "print", flow = this.mode === "flow";
    // On the print bed the model stands where it will be printed.
    this.model.position.set(print ? -(this.lo.x + this.hi.x) / 2 : 0, print ? -(this.lo.y + this.hi.y) / 2 : 0, print ? -this.lo.z : 0);
    this.model.visible = !(print && (this.paths || this.plate.shown));
    this.plate.group.visible = print && !this.paths;
    if (this.paths) this.paths.visible = print;
    this.air.visible = flow;
    this.bed.visible = !flow || !this.tex;
    this.bed.position.z = print ? 0 : Math.min(0, this.lo.z);
    this.fieldU.show.value = flow && this.tex && this.flags.pressure ? 1 : 0;
    const [lo, hi] = this.span(), size = hi.clone().sub(lo), mid = lo.clone().add(hi).multiplyScalar(0.5);
    const r = Math.max(size.length() / 2, 5);
    this.key.target.position.copy(mid);
    this.key.position.copy(mid).add(new THREE.Vector3(-0.9, -1.1, 2.1).normalize().multiplyScalar(r * 4));
    const c = this.key.shadow.camera;
    c.left = c.bottom = -r * 1.9;
    c.right = c.top = r * 1.9;
    c.near = r;
    c.far = r * 9;
    c.updateProjectionMatrix();
    this.dirty = true;
  }

  /** 1 shows everything; lower cuts the near side of the model away. */
  setSection(k: number, axis = this.cutAxis) {
    this.section = k;
    this.sliced.value = k < 0.999 ? 1 : 0;
    this.cutAxis = axis;
    const [a, b] = this.span(), lo = a[axis], hi = b[axis];
    // From the front, from the left, and from above: what is nearest goes.
    const n = { x: [1, 0, 0], y: [0, 1, 0], z: [0, 0, -1] }[axis] as Vec3;
    this.clip.normal.set(...n);
    this.clip.constant = k >= 0.999 ? 1e6 : axis === "z" ? lo + (hi - lo) * k : -(lo + (hi - lo) * (1 - k));
    this.dirty = true;
  }

  view(from: "iso" | "front" | "right" | "top", now = false, piece = -1) {
    const only = this.pieces[piece]?.mesh.geometry;
    only?.computeBoundingBox();
    const o = this.model.position, [lo, hi] = only ? [only.boundingBox!.min.clone().add(o), only.boundingBox!.max.clone().add(o)] : this.span();
    const mid = lo.clone().add(hi).multiplyScalar(0.5);
    let r = Math.max(lo.distanceTo(hi) / 2, 4);
    if (this.mode === "flow") r *= 1.55;
    if (this.mode === "print" && !only) r = Math.max(r, this.bedSize[0] * 0.36);
    const w = this.host.clientWidth, h = this.host.clientHeight;
    const free = Math.max(0.35, (w - this.inset.left - this.inset.right) / Math.max(w, 1));
    const half = Math.tan((this.camera.fov * Math.PI) / 360);
    const d = (r * 1.12) / Math.min(half, half * (w / Math.max(h, 1)) * free);
    const dir = { iso: [-0.62, -1, 0.62], front: [0, -1, 0.0001], right: [1, 0, 0.0001], top: [0, -0.0001, 1] }[from];
    const to = mid.clone().add(new THREE.Vector3(...(dir as Vec3)).normalize().multiplyScalar(d));
    this.depth(d);
    if (now || this.still) {
      this.camera.position.copy(to);
      this.controls.target.copy(mid);
    } else {
      this.fly = { from: this.camera.position.clone(), to, tf: this.controls.target.clone(), tt: mid, at: performance.now() };
    }
    this.dirty = true;
  }

  // ---- Printing ----

  /** Returns the number of layers. */
  setPaths(data: ArrayBuffer | null): number {
    if (this.paths) {
      this.scene.remove(this.paths);
      this.paths.geometry.dispose();
      (this.paths.material as THREE.Material).dispose();
      this.paths = null;
    }
    if (!data) {
      this.place();
      return 0;
    }
    const u = new Uint32Array(data, 0, 2), [layers, segs] = u;
    const width = new Float32Array(data, 8, 1)[0];
    this.pathEnds = new Uint32Array(data.slice(12, 12 + layers * 4));
    const z = new Float32Array(data, 12 + layers * 4, layers);
    const seg = new Float32Array(data, 12 + layers * 8, segs * 5);
    const tops = new Float32Array(segs * 2);
    for (let l = 0, i = 0; l < layers; l++) for (; i < this.pathEnds[l]; i++) { tops[i * 2] = z[l]; tops[i * 2 + 1] = l; }
    const box = new THREE.BoxGeometry(1, 1, 1);
    const g = new THREE.InstancedBufferGeometry();
    g.index = box.index;
    g.setAttribute("position", box.getAttribute("position"));
    g.setAttribute("normal", box.getAttribute("normal"));
    const ib = new THREE.InstancedInterleavedBuffer(seg, 5);
    g.setAttribute("ends", new THREE.InterleavedBufferAttribute(ib, 4, 0));
    g.setAttribute("kind", new THREE.InterleavedBufferAttribute(ib, 1, 4));
    g.setAttribute("top", new THREE.InstancedBufferAttribute(tops, 2));
    g.instanceCount = segs;
    const mat = new THREE.ShaderMaterial({
      uniforms: {
        width: { value: width }, thick: { value: layers > 1 ? z[1] - z[0] : z[0] }, last: { value: layers - 1 },
        colors: { value: PATH_COLORS.map((c) => new THREE.Color(c).convertLinearToSRGB()) },
      },
      vertexShader: `attribute vec4 ends; attribute float kind; attribute vec2 top; uniform float width; uniform float thick; uniform float last; uniform vec3 colors[6];
        varying vec3 c; varying vec3 n;
        void main() {
          vec2 d = ends.zw - ends.xy; float l = max(length(d), 1e-4); d /= l; vec2 s = vec2(-d.y, d.x);
          vec2 p = mix(ends.xy, ends.zw, position.x + 0.5) + d * position.x * width * 0.9 + s * position.y * width * 0.94;
          n = normalize(vec3(d * normal.x + s * normal.y, normal.z));
          c = colors[int(kind + 0.5)] * (top.y > last - 0.5 ? 1.0 : 0.82);
          gl_Position = projectionMatrix * modelViewMatrix * vec4(p, top.x + (position.z - 0.5) * thick, 1.0);
        }`,
      fragmentShader: `varying vec3 c; varying vec3 n; void main() { float l = 0.52 + 0.5 * max(dot(normalize(n), normalize(vec3(-0.45, -0.55, 0.9))), 0.0); gl_FragColor = vec4(c * l, 1.0); }`,
    });
    this.paths = new THREE.Mesh(g, mat);
    this.paths.frustumCulled = false;
    this.scene.add(this.paths);
    this.place();
    return layers;
  }

  setLayer(n: number) {
    if (!this.paths || !this.pathEnds.length) return;
    const l = Math.max(0, Math.min(this.pathEnds.length - 1, n - 1));
    (this.paths.geometry as THREE.InstancedBufferGeometry).instanceCount = this.pathEnds[l];
    (this.paths.material as THREE.ShaderMaterial).uniforms.last.value = l;
    this.dirty = true;
  }

  // ---- Airflow ----

  setField(data: ArrayBuffer | null, direction = "+x") {
    this.tex?.dispose();
    this.tex = null;
    this.fieldU.field.value = null;
    this.plane.visible = false;
    if (data) {
      const d = new Uint32Array(data, 0, 3), f = new Float32Array(data, 12);
      const n = d[0] * d[1] * d[2] * 4, cell = f[3];
      const half = new Uint16Array(n);
      for (let i = 0; i < n; i++) half[i] = THREE.DataUtils.toHalfFloat(Math.max(-60, Math.min(60, f[4 + i])));
      const t = new THREE.Data3DTexture(half, d[0], d[1], d[2]);
      t.format = THREE.RGBAFormat;
      t.type = THREE.HalfFloatType;
      t.minFilter = t.magFilter = THREE.LinearFilter;
      t.needsUpdate = true;
      this.tex = t;
      this.fieldU.field.value = t;
      this.fieldU.cell.value = cell;
      this.fieldU.lo.value.set(f[0] - cell / 2, f[1] - cell / 2, f[2] - cell / 2);
      this.fieldU.span.value.set(d[0] * cell, d[1] * cell, d[2] * cell);
      // The slice runs along the wind and stands upright.
      this.axis = direction[1] === "y" ? 0 : 1;
      this.plane.visible = this.flags.plane;
      this.setPlane(this.planeAt);
    }
    this.place();
  }

  private planeAt = 0.5;
  /** Where the slice stands across the model: 0.5 is the middle. */
  setPlane(k: number) {
    this.planeAt = k;
    const { lo, span } = { lo: this.fieldU.lo.value, span: this.fieldU.span.value };
    const mid = lo.clone().addScaledVector(span, 0.5);
    const [a, b] = this.axis ? [this.lo.y, this.hi.y] : [this.lo.x, this.hi.x];
    const at = a + (b - a) * (k * 1.6 - 0.3);
    if (this.axis) {
      this.plane.position.set(mid.x, at, mid.z);
      this.plane.rotation.set(Math.PI / 2, 0, 0);
      this.plane.scale.set(span.x, span.z, 1);
    } else {
      this.plane.position.set(at, mid.y, mid.z);
      this.plane.rotation.set(0, Math.PI / 2, 0);
      this.plane.scale.set(span.z, span.y, 1);
    }
    this.dirty = true;
  }

  setStreams(data: ArrayBuffer | null) {
    if (this.streams) {
      this.air.remove(this.streams);
      this.streams.geometry.dispose();
      (this.streams.material as THREE.Material).dispose();
      this.streams = null;
    }
    this.dirty = true;
    if (!data) return;
    const u = new Uint32Array(data), f = new Float32Array(data);
    const a: number[] = [], b: number[] = [], t: number[] = [];
    for (let i = 0, at = 1; i < u[0]; i++) {
      const n = u[at++], shift = (i * 0.618034) % 1;
      let run = shift * 100;
      for (let k = 0; k + 1 < n; k++) {
        const p = at + k * 4, q = p + 4;
        a.push(f[p], f[p + 1], f[p + 2], f[p + 3]);
        b.push(f[q], f[q + 1], f[q + 2], f[q + 3]);
        const step = Math.hypot(f[q] - f[p], f[q + 1] - f[p + 1], f[q + 2] - f[p + 2]) / Math.max(0.15, f[p + 3]);
        t.push(run, (run += step));
      }
      at += n * 4;
    }
    const g = new THREE.InstancedBufferGeometry();
    g.setAttribute("position", new THREE.Float32BufferAttribute([0, -1, 0, 1, -1, 0, 1, 1, 0, 0, 1, 0], 3));
    g.setIndex([0, 1, 2, 0, 2, 3]);
    g.setAttribute("a", new THREE.InstancedBufferAttribute(new Float32Array(a), 4));
    g.setAttribute("b", new THREE.InstancedBufferAttribute(new Float32Array(b), 4));
    g.setAttribute("t", new THREE.InstancedBufferAttribute(new Float32Array(t), 2));
    g.instanceCount = t.length / 2;
    const size = this.lo.distanceTo(this.hi);
    const mat = new THREE.ShaderMaterial({
      transparent: true, depthWrite: false, side: THREE.DoubleSide,
      uniforms: { time: { value: 0 }, top: this.fieldU.top, size: { value: size }, px: { value: 2.2 }, res: { value: new THREE.Vector2(this.host.clientWidth, this.host.clientHeight) } },
      vertexShader: `attribute vec4 a; attribute vec4 b; attribute vec2 t; uniform vec2 res; uniform float px; varying float v; varying float s; varying float e;
        void main() {
          vec4 p = projectionMatrix * modelViewMatrix * vec4(a.xyz, 1.0), q = projectionMatrix * modelViewMatrix * vec4(b.xyz, 1.0);
          vec2 d = (q.xy / q.w - p.xy / p.w) * res; float l = length(d); d = l > 1e-4 ? d / l : vec2(1.0, 0.0);
          vec4 o = mix(p, q, position.x);
          o.xy += vec2(-d.y, d.x) * position.y * px / res * o.w;
          v = mix(a.w, b.w, position.x); s = mix(t.x, t.y, position.x); e = position.y; gl_Position = o;
        }`,
      fragmentShader: `uniform float time; uniform float top; uniform float size; varying float v; varying float s; varying float e; ${RAMP}
        void main() {
          float k = fract(s / (size * 0.55) - time * 0.45);
          float glow = smoothstep(0.55, 1.0, k);
          gl_FragColor = vec4(mix(ramp(v / top), vec3(1.0), glow * 0.35), (0.13 + 0.8 * glow) * (1.0 - smoothstep(0.5, 1.0, abs(e))));
        }`,
    });
    this.streams = new THREE.Mesh(g, mat);
    this.streams.frustumCulled = false;
    this.streams.renderOrder = 2;
    this.streams.visible = this.flags.streams;
    this.air.add(this.streams);
  }

  setFlags(f: { streams: boolean; plane: boolean; pressure: boolean }) {
    this.flags = f;
    if (this.streams) this.streams.visible = f.streams;
    this.plane.visible = f.plane && !!this.tex;
    this.place();
  }
}

function free(g: THREE.Group) {
  for (const o of [...g.children]) {
    const m = o as THREE.Mesh;
    m.geometry?.dispose();
    (m.material as THREE.Material | undefined)?.dispose();
    g.remove(o);
  }
}
