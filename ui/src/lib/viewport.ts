import * as THREE from "three";
import { OrbitControls } from "three/examples/jsm/controls/OrbitControls.js";
import type { Vec3 } from "./api";

/** Draft is flat and draws itself; the 3D view waits behind it. */
export type Mode = "draft" | "design" | "print" | "flow";
export const PATH_COLORS = ["#ff8a5c", "#ffc48a", "#6d8dff", "#8fd6c4", "#c9b8f5", "#b9bcc4"];
export const PATH_NAMES = ["Outer wall", "Inner wall", "Solid fill", "Infill", "Support", "Skirt or brim"];

/** Slow to fast, shared by the slice, the streamlines and the legend. */
const RAMP = /* glsl */ `
vec3 ramp(float t) {
  t = clamp(t, 0.0, 1.0);
  vec3 a = vec3(0.18, 0.20, 0.52), b = vec3(0.20, 0.52, 0.88), c = vec3(0.36, 0.80, 0.72), d = vec3(0.99, 0.82, 0.42), e = vec3(0.95, 0.39, 0.27);
  if (t < 0.25) return mix(a, b, t * 4.0);
  if (t < 0.5) return mix(b, c, t * 4.0 - 1.0);
  if (t < 0.75) return mix(c, d, t * 4.0 - 2.0);
  return mix(d, e, t * 4.0 - 3.0);
}
vec3 press(float p) {
  vec3 mid = vec3(0.93, 0.93, 0.94);
  return p > 0.0 ? mix(mid, vec3(0.93, 0.32, 0.26), min(p, 1.0)) : mix(mid, vec3(0.20, 0.42, 0.92), min(-p / 1.4, 1.0));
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

  constructor(private host: HTMLElement) {
    const r = (this.renderer = new THREE.WebGLRenderer({ antialias: true, alpha: true, powerPreference: "high-performance" }));
    r.setPixelRatio(Math.min(devicePixelRatio, 2));
    r.shadowMap.enabled = true;
    r.shadowMap.type = THREE.PCFSoftShadowMap;
    r.toneMapping = THREE.NeutralToneMapping;
    r.localClippingEnabled = true;
    host.appendChild(r.domElement);
    this.camera.up.set(0, 0, 1);
    this.controls = new OrbitControls(this.camera, r.domElement);
    this.controls.enableDamping = !this.still;
    this.controls.dampingFactor = 0.12;
    this.controls.zoomToCursor = true;
    this.controls.addEventListener("change", () => (this.dirty = true));
    this.controls.addEventListener("start", () => (this.fly = null));
    this.key.castShadow = true;
    this.key.shadow.mapSize.set(2048, 2048);
    this.key.shadow.radius = 6;
    this.key.shadow.bias = -0.0004;
    this.key.shadow.normalBias = 0.4;
    const fill = new THREE.DirectionalLight(0xdfe6ff, 0.7);
    fill.position.set(-1, 0.6, 0.3);
    this.scene.add(this.hemi, this.key, this.key.target, fill, this.bed, this.model, this.air);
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
      this.controls.update();
      const moving = this.mode === "flow" && this.streams?.visible && !this.still;
      if (moving) (this.streams!.material as THREE.ShaderMaterial).uniforms.time.value = t / 1000;
      if (this.dirty || moving) {
        this.dirty = false;
        this.renderer.render(this.scene, this.camera);
      }
    };
    this.raf = requestAnimationFrame(loop);
  }

  dispose() {
    this.dead = true;
    cancelAnimationFrame(this.raf);
    this.seen.disconnect();
    this.controls.dispose();
    this.renderer.dispose();
    this.renderer.domElement.remove();
  }

  setInset(left: number, right: number) {
    this.inset = { left, right };
    this.resize();
  }

  private resize() {
    const w = Math.max(1, this.host.clientWidth), h = Math.max(1, this.host.clientHeight);
    this.renderer.setSize(w, h);
    this.camera.aspect = w / h;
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
    this.place();
  }

  /** `fit` frames the model again, for a new model rather than a moved slider. */
  setModel(data: ArrayBuffer, colors: Vec3[], lo: Vec3, hi: Vec3, fit: boolean) {
    free(this.model);
    const u32 = new Uint32Array(data, 0, data.byteLength >> 2);
    const f32 = new Float32Array(data, 0, data.byteLength >> 2);
    let at = 1;
    for (let p = 0; p < u32[0]; p++) {
      const [corners, edges] = [u32[at], u32[at + 1]];
      at += 2;
      const take = (n: number) => f32.subarray(at, (at += n));
      const g = new THREE.BufferGeometry();
      g.setAttribute("position", new THREE.BufferAttribute(take(corners * 3), 3));
      g.setAttribute("normal", new THREE.BufferAttribute(take(corners * 3), 3));
      const c = new THREE.Color().setRGB(colors[p][0] / 255, colors[p][1] / 255, colors[p][2] / 255, THREE.SRGBColorSpace);
      const mat = new THREE.MeshStandardMaterial({ color: c, roughness: 0.62, metalness: 0, side: THREE.DoubleSide, shadowSide: THREE.BackSide, clippingPlanes: [this.clip] });
      // In the wind tunnel the surface shows the pressure on it.
      mat.onBeforeCompile = (s) => {
        Object.assign(s.uniforms, this.fieldU);
        s.vertexShader = s.vertexShader
          .replace("#include <common>", "#include <common>\nvarying vec3 vAt; varying vec3 vOut;")
          .replace("#include <begin_vertex>", "#include <begin_vertex>\nvAt = position; vOut = normal;");
        s.fragmentShader = s.fragmentShader
          .replace("#include <common>", `#include <common>\nprecision highp sampler3D; varying vec3 vAt; varying vec3 vOut; uniform float cell; uniform float show; ${FIELD} ${RAMP}`)
          .replace("#include <color_fragment>", `#include <color_fragment>
            if (show > 0.5) { vec3 q = vAt + normalize(vOut) * cell * 1.5; if (within(q)) diffuseColor.rgb = pow(press(at(q).w), vec3(2.2)); }`);
      };
      const mesh = new THREE.Mesh(g, mat);
      mesh.castShadow = mesh.receiveShadow = true;
      const eg = new THREE.BufferGeometry();
      eg.setAttribute("position", new THREE.BufferAttribute(take(edges * 6), 3));
      const line = new THREE.LineSegments(eg, new THREE.LineBasicMaterial({ color: c.clone().multiplyScalar(0.28), transparent: true, opacity: 0.75, clippingPlanes: [this.clip] }));
      line.name = "edges";
      this.model.add(mesh, line);
    }
    this.lo.set(...lo);
    this.hi.set(...hi);
    this.place();
    this.setSection(this.section);
    if (fit) this.view("iso");
  }

  setMode(mode: Mode) {
    this.mode = mode;
    this.place();
    this.view("iso");
  }

  private place() {
    const print = this.mode === "print", flow = this.mode === "flow";
    // On the print bed the model stands where it will be printed.
    this.model.position.set(print ? -(this.lo.x + this.hi.x) / 2 : 0, print ? -(this.lo.y + this.hi.y) / 2 : 0, print ? -this.lo.z : 0);
    this.model.visible = !(print && this.paths);
    if (this.paths) this.paths.visible = print;
    this.air.visible = flow;
    this.bed.visible = !flow || !this.tex;
    this.bed.position.z = print ? 0 : Math.min(0, this.lo.z);
    this.fieldU.show.value = flow && this.tex && this.flags.pressure ? 1 : 0;
    const size = this.hi.clone().sub(this.lo);
    const mid = this.lo.clone().add(this.hi).multiplyScalar(0.5).add(this.model.position);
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

  /** 1 shows everything; lower cuts the front of the model away. */
  setSection(k: number) {
    this.section = k;
    const y = this.lo.y + (this.hi.y - this.lo.y) * (1 - k);
    // Keep the far side: hide what is nearer than the cut.
    this.clip.normal.set(0, 1, 0);
    this.clip.constant = k >= 0.999 ? 1e6 : -(y + (this.mode === "print" ? this.model.position.y : 0));
    this.dirty = true;
  }

  view(from: "iso" | "front" | "right" | "top", now = false) {
    const lo = this.lo.clone().add(this.model.position), hi = this.hi.clone().add(this.model.position);
    const mid = lo.clone().add(hi).multiplyScalar(0.5);
    let r = Math.max(lo.distanceTo(hi) / 2, 4);
    if (this.mode === "flow") r *= 1.55;
    if (this.mode === "print") r = Math.max(r, this.bedSize[0] * 0.36);
    const w = this.host.clientWidth, h = this.host.clientHeight;
    const free = Math.max(0.35, (w - this.inset.left - this.inset.right) / Math.max(w, 1));
    const half = Math.tan((this.camera.fov * Math.PI) / 360);
    const d = (r * 1.12) / Math.min(half, half * (w / Math.max(h, 1)) * free);
    const dir = { iso: [-0.62, -1, 0.62], front: [0, -1, 0.0001], right: [1, 0, 0.0001], top: [0, -0.0001, 1] }[from];
    const to = mid.clone().add(new THREE.Vector3(...(dir as Vec3)).normalize().multiplyScalar(d));
    this.camera.near = d / 200;
    this.camera.far = d * 40;
    this.camera.updateProjectionMatrix();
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
