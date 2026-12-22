import * as THREE from "three";
import { bin, keep, recall } from "./api";
import * as F from "./flowmath";
import type { V3 } from "./flowmath";

/** Everything the Airflow tab draws in the 3D view: lines of flow, a rake to
 *  seed them from, a slice, the pressure on the skin, vortex cores and the
 *  legend. The view (viewport.ts) owns the camera and the frame; this owns
 *  what the air looks like. */

/** What is on show. The panel sets it, the view follows. */
export type Look = {
  lines: "off" | "tubes" | "particles";
  /** Lines from all round the body, or through a rake that can be moved. */
  seed: "around" | "rake";
  count: number;
  rake: F.Rake;
  slice: "off" | "speed" | "pressure" | "spin";
  axis: "x" | "y" | "z";
  /** Where the slice stands, from 0 at one end of its reach to 1 at the other: across the wind
   *  its reach is the body (a little past each side), along the wind it is all that was measured. */
  at: number;
  bands: boolean;
  /** Colour on the surface. */
  skin: boolean;
  /** What the surface shows: the pressure on it, or how fast the air runs just off it. */
  skinOf: "pressure" | "speed";
  cores: boolean;
  /** How much of the spinning air the cores take in, 0 to 1. */
  core: number;
};
export const LOOK: Look = { lines: "tubes", seed: "around", count: 48, rake: F.RAKE, slice: "speed", axis: "y", at: 0.5, bands: true, skin: true, skinOf: "pressure", cores: false, core: 0.5 };
/** The wind of the run on show, for scales in real units. */
export type Wind = { speed: number; fluid: string; q: number };
/** The slice's reach and place in mm along its axis, and which way that is for the wind. */
export type Cut = { from: number; to: number; at: number; way: "along" | "up" | "across" };
type State = { look: Look; wind: Wind | null; /** The rake's ends in mm, when there is a flow to put it in. */ ends: [V3, V3] | null; cut: Cut | null; /** Frames a second, when asked to measure. */ fps: number | null };

const kept = recall<Partial<Look>>("flow-look", {});
let state: State = { look: { ...LOOK, ...kept, rake: { ...F.RAKE, ...kept.rake } }, wind: null, ends: null, cut: null, fps: null };
// Development only: #flow&rake&pressure&cores&particles&spin opens the tab with that on show.
if (import.meta.env.DEV) {
  const h = location.hash, l = state.look;
  if (h.includes("flow")) state.look = { ...LOOK, seed: h.includes("rake") ? "rake" : "around", lines: h.includes("particles") ? "particles" : h.includes("nolines") ? "off" : "tubes", cores: h.includes("cores"), slice: h.includes("pressure") ? "pressure" : h.includes("spin") ? "spin" : h.includes("noslice") ? "off" : "speed", axis: h.includes("cutz") ? "z" : h.includes("cutx") ? "x" : "y", at: h.includes("cutx") ? 0.8 : h.includes("cutz") ? 0.45 : 0.5, rake: h.includes("rake") ? { ...F.RAKE, along: -0.3 } : l.rake };
}
const watchers = new Set<() => void>();
const put = (s: Partial<State>) => { state = { ...state, ...s }; watchers.forEach((f) => f()); };
/** Shared by the panel and the view. */
export const flowStore = {
  get: () => state,
  subscribe: (f: () => void) => { watchers.add(f); return () => { watchers.delete(f); }; },
  look: (l: Partial<Look>) => { put({ look: { ...state.look, ...l } }); keep("flow-look", state.look); },
  wind: (w: Wind | null) => { if (w?.speed !== state.wind?.speed || w?.fluid !== state.wind?.fluid || w?.q !== state.wind?.q) put({ wind: w }); },
};

/** Speeds are drawn up to this many times the wind. */
export const TOP = 1.4;
/** The pressure scale: suction down to −1.5, pressure up to +1, as coefficients. */
export const P_LO = 1.5, P_HI = 1;
const COLOURS = /* glsl */ `${F.glslRamp("speedRamp", F.SPEED)} ${F.glslRamp("pressRamp", F.PRESSURE)} ${F.glslRamp("spinRamp", F.SPIN)}
float pressAt(float p) { return p > 0.0 ? 0.5 + 0.5 * min(p / ${P_HI.toFixed(2)}, 1.0) : 0.5 - 0.5 * min(-p / ${P_LO.toFixed(2)}, 1.0); }`;
const FIELD = /* glsl */ `
uniform highp sampler3D flowField; uniform vec3 flowLo; uniform vec3 flowSpan; uniform float flowCell;
vec4 at(vec3 p) { return texture(flowField, (p - flowLo) / flowSpan); }
bool within(vec3 p) { vec3 q = (p - flowLo) / flowSpan; return all(greaterThan(q, vec3(0.0))) && all(lessThan(q, vec3(1.0))); }`;

/** What the 3D view lends: where to draw, and its camera. */
export type Stage = {
  host: HTMLElement; air: THREE.Group; camera: THREE.PerspectiveCamera; canvas: HTMLCanvasElement;
  redraw: () => void;
  /** Keep the camera still while something of ours is dragged. */
  hold: (on: boolean) => void;
  /** Turn the camera a little, to measure the frame rate. */
  orbit: (angle: number) => void;
};
type Shader = { uniforms: Record<string, THREE.IUniform>; vertexShader: string; fragmentShader: string };

export class FlowView {
  private grid: F.Grid | null = null;
  /** The rake lines the core is tracing along the real surface, by request. */
  private exactDue = 0;
  private asked = 0;
  private box: F.Box | null = null;
  private direction = "+x";
  private tex: THREE.Data3DTexture | null = null;
  private u = {
    flowField: { value: null as THREE.Data3DTexture | null }, flowLo: { value: new THREE.Vector3() }, flowSpan: { value: new THREE.Vector3(1, 1, 1) },
    flowCell: { value: 1 }, flowSkin: { value: 0 }, top: { value: TOP }, spinTop: { value: 1 }, mode: { value: 0 }, bands: { value: 1 },
  };
  private lineU = { time: { value: 0 }, top: this.u.top, period: { value: 100 }, radius: { value: 0.5 }, res: { value: new THREE.Vector2(1, 1) } };
  private lines: THREE.Mesh | null = null;
  private tube: THREE.ShaderMaterial;
  private dust: THREE.ShaderMaterial;
  /** The core's own lines, from all round the body. */
  private around: Float32Array[] = [];
  private plane: THREE.Mesh;
  private cores: THREE.Mesh | null = null;
  private spin: { of: F.Grid; q: F.Volume; order: Float32Array } | null = null;
  private level = 0;
  private rake = new THREE.Group();
  private rakeLine: THREE.Line;
  private rakeDots: THREE.Points;
  private legend = document.createElement("div");
  private on = false;
  private look = state.look;
  private wind = state.wind;
  private stop: () => void;
  private drag: { which: number; id: number } | null = null;
  private due = 0;
  private bench: { from: number; frames: number } | null = null;

  constructor(private stage: Stage) {
    const round = /* glsl */ `attribute vec4 a; attribute vec4 b; attribute vec2 t; uniform vec2 res; uniform float radius; varying float v; varying float s; varying float e;
      void main() {
        vec4 p = projectionMatrix * modelViewMatrix * vec4(a.xyz, 1.0), q = projectionMatrix * modelViewMatrix * vec4(b.xyz, 1.0);
        vec2 d = (q.xy / q.w - p.xy / p.w) * res; float l = length(d); d = l > 1e-4 ? d / l : vec2(1.0, 0.0);
        vec4 o = mix(p, q, position.x);
        // As thick as a tube of that radius looks from here, but never too thin to see.
        float px = clamp(radius * projectionMatrix[1][1] * res.y * 0.5 / max(o.w, 1e-4), 0.85, 9.0);
        o.xy += (vec2(-d.y, d.x) * position.y + d * (position.x * 2.0 - 1.0) * 0.3) * px * 2.0 / res * o.w;
        v = mix(a.w, b.w, position.x); s = mix(t.x, t.y, position.x); e = position.y; gl_Position = o;
      }`;
    const head = /* glsl */ `uniform float time; uniform float top; uniform float period; varying float v; varying float s; varying float e; ${COLOURS}`;
    // A tube lit from the eye: bright along its middle, with a pulse that runs with the air.
    // Sorted with the see-through things, so it comes after the slice (see the plane).
    this.tube = new THREE.ShaderMaterial({
      uniforms: this.lineU, vertexShader: round, side: THREE.DoubleSide, transparent: true,
      fragmentShader: `${head}
        void main() {
          float h = sqrt(max(0.0, 1.0 - e * e)), k = fract(s / period - time * 0.45);
          vec3 c = speedRamp(v / top) * (0.4 + 0.6 * h) + vec3(0.3) * pow(h, 20.0);
          gl_FragColor = vec4(mix(c, vec3(1.0), smoothstep(0.7, 1.0, k) * 0.4 * h), 1.0);
        }`,
    });
    // Smoke: only the pulses show, as particles carried along the same paths.
    this.dust = new THREE.ShaderMaterial({
      uniforms: this.lineU, vertexShader: round, side: THREE.DoubleSide, transparent: true, depthWrite: false,
      fragmentShader: `${head}
        void main() {
          float k = fract(s / (period * 0.45) - time * 1.0);
          float dot = smoothstep(0.72, 0.97, k) * (1.0 - smoothstep(0.97, 1.0, k));
          gl_FragColor = vec4(mix(speedRamp(v / top), vec3(1.0), dot * 0.35), (0.06 + 0.94 * dot) * (1.0 - e * e));
        }`,
    });
    this.plane = new THREE.Mesh(
      new THREE.PlaneGeometry(1, 1),
      new THREE.ShaderMaterial({
        uniforms: this.u, side: THREE.DoubleSide, transparent: true, depthWrite: false,
        vertexShader: `varying vec3 w; void main() { w = (modelMatrix * vec4(position, 1.0)).xyz; gl_Position = projectionMatrix * viewMatrix * vec4(w, 1.0); }`,
        fragmentShader: `precision highp sampler3D; varying vec3 w; uniform float top; uniform float spinTop; uniform int mode; uniform float bands; ${FIELD} ${COLOURS}
          vec3 curl(vec3 p) {
            vec3 x = vec3(flowCell, 0.0, 0.0), y = vec3(0.0, flowCell, 0.0), z = vec3(0.0, 0.0, flowCell);
            vec3 a = at(p + x).xyz - at(p - x).xyz, b = at(p + y).xyz - at(p - y).xyz, c = at(p + z).xyz - at(p - z).xyz;
            return vec3(b.z - c.y, c.x - a.z, a.y - b.x) / (2.0 * flowCell);
          }
          vec3 shade(float t) { return mode == 0 ? speedRamp(t) : mode == 1 ? pressRamp(t) : spinRamp(t); }
          void main() {
            vec4 d = at(w);
            float v = length(d.xyz);
            float t = mode == 0 ? v / top : mode == 1 ? pressAt(d.w) : length(curl(w)) / spinTop;
            vec3 c = shade(t);
            if (bands > 0.5) {
              // Steps of even height, with a fine line where one meets the next.
              float n = mode == 1 ? 20.0 : 14.0, b = clamp(t, 0.0, 1.0) * n;
              float line = 1.0 - smoothstep(0.0, 1.3, abs(fract(b - 0.5) - 0.5) / max(fwidth(b), 1e-5));
              c = shade((floor(b) + 0.5) / n) * (1.0 - 0.3 * line);
            }
            // The body itself, where the slice goes through it.
            float body = 1.0 - smoothstep(0.0, 0.02, v);
            c = mix(c, vec3(0.5), body);
            vec3 q = abs((w - flowLo) / flowSpan - 0.5) * 2.0;
            float edge = 1.0 - smoothstep(0.9, 1.0, max(q.x, max(q.y, q.z)));
            // Undisturbed air is left clear, so the slice shows what the body does to it.
            float stir = mode == 0 ? abs(v - 1.0) : mode == 1 ? abs(d.w) : t * 0.6;
            gl_FragColor = vec4(c, edge * mix(0.92 * smoothstep(0.02, 0.16, stir), 0.3, body));
          }`,
      }),
    );
    this.plane.visible = false;
    // Drawn before the lines: a slice standing in front of them would
    // otherwise paint over every line just behind it, and they would seem
    // to vanish into the body.
    this.plane.renderOrder = 1;

    const ink = new THREE.Color(getComputedStyle(stage.host).getPropertyValue("--accent").trim() || "#ef6a47");
    this.rakeLine = new THREE.Line(new THREE.BufferGeometry().setAttribute("position", new THREE.BufferAttribute(new Float32Array(6), 3)), new THREE.LineBasicMaterial({ color: ink, depthTest: false, transparent: true }));
    this.rakeDots = new THREE.Points(new THREE.BufferGeometry().setAttribute("position", new THREE.BufferAttribute(new Float32Array(9), 3)), new THREE.PointsMaterial({ color: ink, size: 13, sizeAttenuation: false, map: disc(), alphaTest: 0.4, transparent: true, depthTest: false }));
    for (const o of [this.rakeLine, this.rakeDots]) { o.frustumCulled = false; o.renderOrder = 5; }
    this.rake.add(this.rakeLine, this.rakeDots);
    this.rake.visible = false;
    stage.air.add(this.plane, this.rake);

    this.legend.className = "flow-legend";
    this.legend.hidden = true;
    stage.host.appendChild(this.legend);
    const down = (e: PointerEvent) => this.grab(e), move = (e: PointerEvent) => this.pull(e), up = (e: PointerEvent) => this.drop(e);
    stage.host.addEventListener("pointerdown", down, true);
    addEventListener("pointermove", move);
    addEventListener("pointerup", up);
    const off = flowStore.subscribe(() => this.follow());
    this.stop = () => { off(); stage.host.removeEventListener("pointerdown", down, true); removeEventListener("pointermove", move); removeEventListener("pointerup", up); };
    if (import.meta.env.DEV && location.hash.includes("fps")) this.bench = { from: 0, frames: 0 };
  }

  /** Whether there is a flow to show. */
  get field() { return !!this.grid; }
  /** Whether the picture changes by itself, so every frame must be drawn. */
  get moving() { return this.on && !!this.lines?.visible; }

  /** Called before each frame while the air moves. */
  tick(ms: number) {
    this.lineU.time.value = ms / 1000;
    const b = this.bench;
    if (!b) return;
    this.stage.orbit(0.004);
    if (!b.from) b.from = ms;
    b.frames++;
    if (ms - b.from >= 2000) {
      put({ fps: Math.round((b.frames * 1000) / (ms - b.from)) });
      console.warn(`[flow] ${state.fps} frames a second while orbiting`);
      this.bench = { from: ms, frames: 0 };
      this.key();
    }
  }

  /** The Airflow tab came to the front, or went away. */
  show(on: boolean) {
    this.on = on;
    this.u.flowSkin.value = on && this.tex && this.look.skin ? (this.look.skinOf === "speed" ? 2 : 1) : 0;
    this.legend.hidden = !on || !this.grid;
  }

  /** The surface of the model takes its colour from the pressure on it. */
  paint(s: Shader) {
    Object.assign(s.uniforms, this.u);
    s.vertexShader = s.vertexShader
      .replace("#include <common>", "#include <common>\nvarying vec3 vFlowAt; varying vec3 vFlowOut;")
      .replace("#include <begin_vertex>", "#include <begin_vertex>\nvFlowAt = position; vFlowOut = normal;");
    s.fragmentShader = s.fragmentShader
      .replace("#include <common>", `#include <common>\nprecision highp sampler3D; varying vec3 vFlowAt; varying vec3 vFlowOut; uniform float flowSkin; uniform float top; ${FIELD} ${COLOURS}`)
      .replace("#include <color_fragment>", `#include <color_fragment>
        if (flowSkin > 0.5) {
          // Read a cell and a half off the surface, where the grid has air rather than body.
          vec3 q = vFlowAt + normalize(vFlowOut) * flowCell * 1.5;
          if (within(q)) { vec4 d = at(q); diffuseColor.rgb = pow(flowSkin > 1.5 ? speedRamp(length(d.xyz) / top) : pressRamp(pressAt(d.w)), vec3(2.2)); }
        }`);
  }

  /** The measured flow, as the core packs it, or none. */
  setField(data: ArrayBuffer | null, direction = "+x") {
    this.tex?.dispose();
    this.tex = null;
    this.grid = null;
    this.box = null;
    this.spin = null;
    this.u.flowField.value = null;
    this.direction = direction;
    if (data) {
      const g = (this.grid = F.parseField(data)), n = g.data.length;
      const half = new Uint16Array(n);
      for (let i = 0; i < n; i++) half[i] = THREE.DataUtils.toHalfFloat(Math.max(-60, Math.min(60, g.data[i])));
      const t = new THREE.Data3DTexture(half, g.dims[0], g.dims[1], g.dims[2]);
      t.format = THREE.RGBAFormat;
      t.type = THREE.HalfFloatType;
      t.minFilter = t.magFilter = THREE.LinearFilter;
      t.needsUpdate = true;
      this.tex = t;
      this.u.flowField.value = t;
      this.u.flowCell.value = g.cell;
      this.u.flowLo.value.set(g.origin[0] - g.cell / 2, g.origin[1] - g.cell / 2, g.origin[2] - g.cell / 2);
      this.u.flowSpan.value.set(g.dims[0] * g.cell, g.dims[1] * g.cell, g.dims[2] * g.cell);
      this.u.spinTop.value = F.vorticityTop(g);
      this.box = F.bodyBox(g) ?? { lo: g.origin, hi: g.origin.map((o, k) => o + (g.dims[k] - 1) * g.cell) as V3 };
      const size = Math.hypot(...this.box.hi.map((v, k) => v - this.box!.lo[k]));
      this.lineU.period.value = size * 0.55;
      this.lineU.radius.value = size * 0.0015;
    } else this.around = [];
    this.all();
  }

  /** The core's lines from all round the body. */
  setLines(data: ArrayBuffer | null) {
    this.around = data ? F.parseLines(data) : [];
    if (this.look.seed === "around") this.trace();
    this.stage.redraw();
  }

  dispose() {
    this.stop();
    this.tex?.dispose();
    this.legend.remove();
    this.swap(null);
    this.setCores(null);
  }

  private follow() {
    const was = this.look, now = state.look;
    if (this.wind !== state.wind) { this.wind = state.wind; this.key(); }
    if (was === now) return;
    this.look = now;
    if (was.seed !== now.seed || was.rake !== now.rake || was.count !== now.count) this.trace();
    if (was.core !== now.core || was.cores !== now.cores) this.later();
    this.dress();
  }

  /** Everything again, for a new flow. */
  private all() {
    this.trace();
    this.core();
    this.dress();
  }

  /** What needs no new sums: which parts show, where the slice stands, the legend. */
  private dress() {
    const l = this.look, g = this.grid;
    if (this.lines) { this.lines.visible = l.lines !== "off"; this.lines.material = l.lines === "particles" ? this.dust : this.tube; }
    this.rake.visible = !!g && l.seed === "rake" && l.lines !== "off";
    if (this.cores) this.cores.visible = l.cores;
    this.plane.visible = !!g && l.slice !== "off";
    this.u.mode.value = l.slice === "pressure" ? 1 : l.slice === "spin" ? 2 : 0;
    this.u.bands.value = l.bands ? 1 : 0;
    if (g && this.box) {
      const lo = this.u.flowLo.value, span = this.u.flowSpan.value, mid = lo.clone().addScaledVector(span, 0.5);
      const k = "xyz".indexOf(l.axis), { from, to, way } = F.sliceRange(g, this.box, k, this.direction);
      const at = from + Math.min(1, Math.max(0, l.at)) * Math.max(0, to - from);
      const cut: Cut = { from, to, at, way };
      if (JSON.stringify(cut) !== JSON.stringify(state.cut)) put({ cut });
      this.plane.position.copy(mid).setComponent(k, at);
      this.plane.rotation.set(k === 1 ? Math.PI / 2 : 0, k === 0 ? Math.PI / 2 : 0, 0);
      this.plane.scale.set(k === 0 ? span.z : span.x, k === 1 ? span.z : span.y, 1);
    }
    this.show(this.on);
    this.key();
    this.stage.redraw();
  }

  // ---- Lines ----

  private trace() {
    const g = this.grid, l = this.look;
    let lines = this.around, ends: [V3, V3] | null = null;
    if (g && this.box) {
      ends = F.rakeEnds(this.box, this.direction, l.rake);
      if (l.seed === "rake") {
        // At once from the grid alone, then from the core kept to the real surface.
        lines = F.rakeLines(g, ends[0], ends[1], Math.max(2, Math.min(160, l.count))).map(thin);
        this.exact();
      }
      const p = this.rakeLine.geometry.getAttribute("position") as THREE.BufferAttribute, d = this.rakeDots.geometry.getAttribute("position") as THREE.BufferAttribute;
      p.setXYZ(0, ...ends[0]); p.setXYZ(1, ...ends[1]);
      d.setXYZ(0, ...ends[0]); d.setXYZ(1, (ends[0][0] + ends[1][0]) / 2, (ends[0][1] + ends[1][1]) / 2, (ends[0][2] + ends[1][2]) / 2); d.setXYZ(2, ...ends[1]);
      p.needsUpdate = d.needsUpdate = true;
    }
    if (ends?.flat().join() !== state.ends?.flat().join()) put({ ends });
    this.swap(g ? lines : null);
    this.dress();
  }

  /** The rake's lines kept to the real surface of the body. The core traces
   *  them in a few milliseconds where the page would take seconds on a fine
   *  mesh, so they are asked for once the rake rests, and replace the grid's. */
  private exact() {
    clearTimeout(this.exactDue);
    if (this.drag || this.look.seed !== "rake" || !this.grid) return;
    const ask = ++this.asked, grid = this.grid;
    this.exactDue = window.setTimeout(async () => {
      const e = state.ends, n = Math.max(2, Math.min(160, this.look.count));
      if (!e) return;
      try {
        const got = F.parseLines(await bin(`rake:${[...e[0], ...e[1], n].map((v) => +v.toFixed(3)).join(",")}`));
        if (ask !== this.asked || this.drag || grid !== this.grid || this.look.seed !== "rake") return;
        this.swap(got.filter((l) => l.length >= 8).map(thin));
        this.dress();
      } catch { /* the grid's own lines stay */ }
    }, 150);
  }

  /** Lay the lines down as short lengths of tube, one instance each. */
  private swap(lines: Float32Array[] | null) {
    if (this.lines) { this.stage.air.remove(this.lines); this.lines.geometry.dispose(); this.lines = null; }
    const n = lines?.reduce((s, l) => s + Math.max(0, l.length / 4 - 1), 0) ?? 0;
    if (!lines || !n) return;
    const a = new Float32Array(n * 4), b = new Float32Array(n * 4), t = new Float32Array(n * 2);
    let at = 0;
    lines.forEach((f, i) => {
      // Each line's pulses start somewhere else along it, at random: an even
      // stagger lines the pulses of neighbouring lines up into slanted streaks
      // that look like air zigzagging, when every line runs straight.
      let run = scatter(i) * this.lineU.period.value * 2;
      for (let p = 0; p + 4 < f.length; p += 4, at++) {
        const q = p + 4;
        a.set(f.subarray(p, q), at * 4);
        b.set(f.subarray(q, q + 4), at * 4);
        t[at * 2] = run;
        t[at * 2 + 1] = run += Math.hypot(f[q] - f[p], f[q + 1] - f[p + 1], f[q + 2] - f[p + 2]) / Math.max(0.15, f[p + 3]);
      }
    });
    const g = new THREE.InstancedBufferGeometry();
    g.setAttribute("position", new THREE.Float32BufferAttribute([0, -1, 0, 1, -1, 0, 1, 1, 0, 0, 1, 0], 3));
    g.setIndex([0, 1, 2, 0, 2, 3]);
    g.setAttribute("a", new THREE.InstancedBufferAttribute(a, 4));
    g.setAttribute("b", new THREE.InstancedBufferAttribute(b, 4));
    g.setAttribute("t", new THREE.InstancedBufferAttribute(t, 2));
    g.instanceCount = n;
    this.lines = new THREE.Mesh(g, this.tube);
    this.lines.frustumCulled = false;
    this.lines.renderOrder = 2;
    // The tubes' width in the picture follows the picture's size.
    this.lines.onBeforeRender = (r) => { r.getSize(this.lineU.res.value); };
    this.stage.air.add(this.lines);
  }

  // ---- The rake, moved by hand ----

  /** Which of the rake's three dots is under the pointer, or -1. */
  private hit(e: PointerEvent) {
    if (!this.on || !this.rake.visible) return -1;
    const r = this.stage.canvas.getBoundingClientRect(), d = this.rakeDots.geometry.getAttribute("position"), p = new THREE.Vector3();
    for (const i of [1, 0, 2]) {
      p.fromBufferAttribute(d, i).project(this.stage.camera);
      if (p.z < 1 && Math.hypot(r.left + ((p.x + 1) / 2) * r.width - e.clientX, r.top + ((1 - p.y) / 2) * r.height - e.clientY) < 14) return i;
    }
    return -1;
  }
  private grab(e: PointerEvent) {
    const which = e.button === 0 ? this.hit(e) : -1;
    if (which < 0) return;
    e.stopPropagation();
    e.preventDefault();
    this.drag = { which, id: e.pointerId };
    this.stage.hold(true);
    this.stage.host.style.cursor = "grabbing";
  }
  private pull(e: PointerEvent) {
    if (!this.drag) {
      if (this.on && this.rake.visible && e.target === this.stage.canvas) this.stage.host.style.cursor = this.hit(e) >= 0 ? "grab" : "";
      return;
    }
    const box = this.box, ends = state.ends;
    if (e.pointerId !== this.drag.id || !box || !ends) return;
    // Where the pointer meets the wall the rake stands in, across the wind.
    const ax = F.windAxes(this.direction), r = this.stage.canvas.getBoundingClientRect();
    const ray = new THREE.Raycaster(), normal = new THREE.Vector3().setComponent(ax.along, 1), p = new THREE.Vector3();
    ray.setFromCamera(new THREE.Vector2(((e.clientX - r.left) / r.width) * 2 - 1, 1 - ((e.clientY - r.top) / r.height) * 2), this.stage.camera);
    if (!ray.ray.intersectPlane(new THREE.Plane(normal, -ends[0][ax.along]), p)) return;
    const size = box.hi.map((v, k) => v - box.lo[k]), mid = box.hi.map((v, k) => (v + box.lo[k]) / 2), at = p.toArray(), rake = { ...this.look.rake };
    if (this.drag.which === 1) {
      rake.across = clamp((at[ax.across] - mid[ax.across]) / size[ax.across], -3, 3);
      rake.up = clamp((at[ax.up] - mid[ax.up]) / size[ax.up], -3, 3);
    } else {
      // An end turns the rake about its middle and sets how far it reaches.
      const way = this.drag.which === 2 ? 1 : -1, c = [0, 1, 2].map((k) => (ends[0][k] + ends[1][k]) / 2);
      const up = (at[ax.up] - c[ax.up]) * way, across = (at[ax.across] - c[ax.across]) * way;
      rake.turn = Math.round((Math.atan2(across, up) * 180) / Math.PI);
      rake.length = clamp((2 * Math.hypot(up, across)) / size[ax.up], 0.1, 6);
    }
    flowStore.look({ rake });
  }
  private drop(e: PointerEvent) {
    if (!this.drag || e.pointerId !== this.drag.id) return;
    this.drag = null;
    this.exact();
    this.stage.hold(false);
    this.stage.host.style.cursor = "";
  }

  // ---- Vortex cores ----

  /** The cores take a moment, so they wait for the frame after the slider. */
  private later() {
    cancelAnimationFrame(this.due);
    this.due = requestAnimationFrame(() => { this.core(); this.dress(); });
  }

  private core() {
    const g = this.grid;
    if (!g || !this.look.cores) return this.setCores(null);
    if (this.spin?.of !== g) { const q = F.qCriterion(g); this.spin = { of: g, q, order: F.positives(q) }; }
    // From the strongest few cells down to the strongest few in a hundred of the spinning air.
    this.level = F.quantile(this.spin.order, 0.9998 - 0.03 * this.look.core ** 1.5);
    const s = this.level > 0 ? F.isosurface(this.spin.q, this.level) : null;
    if (!s || !s.positions.length) return this.setCores(null);
    const colour = new Float32Array(s.positions.length), v = [0, 0, 0], c = new THREE.Color();
    for (let i = 0; i < colour.length; i += 3) {
      const speed = Math.max(0, F.velocity(g, s.positions[i], s.positions[i + 1], s.positions[i + 2], v));
      c.setRGB(...F.colourAt(F.SPEED, speed / TOP), THREE.SRGBColorSpace).toArray(colour, i);
    }
    const geo = new THREE.BufferGeometry();
    geo.setAttribute("position", new THREE.BufferAttribute(s.positions, 3));
    geo.setAttribute("normal", new THREE.BufferAttribute(s.normals, 3));
    geo.setAttribute("color", new THREE.BufferAttribute(colour, 3));
    this.setCores(new THREE.Mesh(geo, new THREE.MeshStandardMaterial({ vertexColors: true, roughness: 0.45, metalness: 0, side: THREE.DoubleSide, transparent: true, opacity: 0.86 })));
  }
  private setCores(m: THREE.Mesh | null) {
    if (this.cores) { this.stage.air.remove(this.cores); this.cores.geometry.dispose(); (this.cores.material as THREE.Material).dispose(); }
    this.cores = m;
    if (m) { m.frustumCulled = false; m.renderOrder = 1; this.stage.air.add(m); }
  }

  // ---- Legend ----

  private key() {
    const l = this.look, w = this.wind, g = this.grid, rows: string[] = [];
    if (!g) { this.legend.replaceChildren(); return; }
    const scale = (name: string, unit: string, stops: Parameters<typeof F.cssRamp>[0], marks: [number, string][], note = "") =>
      `<div class="flow-key"><p><b>${name}</b><span>${unit}</span></p><i style="background:${F.cssRamp(stops)}"></i><ol>${marks.map(([at, text]) => `<li style="left:${at * 100}%">${text}</li>`).join("")}</ol>${note && `<small>${note}</small>`}</div>`;
    const even = (top: number, n = 4): [number, string][] => Array.from({ length: n + 1 }, (_, i) => [i / n, F.short((top * i) / n, top)]);
    const speedSkin = l.skin && l.skinOf === "speed", pressSkin = l.skin && l.skinOf !== "speed";
    if (l.lines !== "off" || l.slice === "speed" || l.cores || speedSkin) {
      const name = speedSkin && l.lines === "off" && l.slice !== "speed" ? "Air speed by the surface" : "Air speed";
      rows.push(w ? scale(name, "m/s", F.SPEED, even(TOP * w.speed), `Wind ${F.short(w.speed)} m/s, in ${w.fluid}${speedSkin ? ". The surface shows the air just off it." : ""}`) : scale(name, "× wind", F.SPEED, even(TOP)));
    }
    if (pressSkin || l.slice === "pressure") {
      const pa = (cp: number) => (w ? ` <span>${F.short(cp * w.q, w.q)} Pa</span>` : "");
      rows.push(scale(pressSkin ? "Pressure on the surface" : "Pressure", "Cp", F.PRESSURE, [[0, `−${P_LO}${pa(-P_LO)}`], [0.5, "0"], [1, `+${P_HI}${pa(P_HI)}`]], "Blue pulls, red pushes. Cp is pressure over the wind's own."));
    }
    if (l.slice === "spin") {
      const top = this.u.spinTop.value * (w ? w.speed * 1000 : 1);
      rows.push(scale("Spin of the air (vorticity)", w ? "1/s" : "× wind / mm", F.SPIN, even(top)));
    }
    if (l.cores) {
      const q = this.level * (w ? (w.speed * 1000) ** 2 : 1);
      rows.push(`<div class="flow-key"><p><b>Vortex cores</b><span>${this.cores ? `Q above ${q.toExponential(1).replace("e+", "e")} ${w ? "1/s²" : "(wind/mm)²"}` : "none this strong"}</span></p></div>`);
    }
    if (state.fps !== null) rows.push(`<div class="flow-key"><p><b>${state.fps} frames a second</b><span>orbiting</span></p></div>`);
    this.legend.innerHTML = rows.join("");
    this.legend.hidden = !this.on || !rows.length;
  }
}

const clamp = (v: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, v));
/** Every other point of a line traced in half cells: enough to look smooth. */
/** A number from 0 to 1 that looks random but is the same for the same `i`. */
function scatter(i: number): number {
  let h = Math.imul(i + 0x9e3779b9, 0x85ebca6b);
  h = Math.imul(h ^ (h >>> 13), 0xc2b2ae35);
  return ((h ^ (h >>> 16)) >>> 0) / 4294967296;
}
function thin(l: Float32Array): Float32Array {
  const n = l.length / 4, m = Math.ceil((n - 1) / 2) + 1, out = new Float32Array(m * 4);
  for (let i = 0; i < m; i++) out.set(l.subarray(Math.min(n - 1, i * 2) * 4, Math.min(n - 1, i * 2) * 4 + 4), i * 4);
  return out;
}
/** A round dot for the rake's handles. */
function disc(): THREE.Texture {
  const c = document.createElement("canvas");
  c.width = c.height = 64;
  const x = c.getContext("2d")!;
  x.fillStyle = "#fff";
  x.beginPath(); x.arc(32, 32, 26, 0, Math.PI * 2); x.fill();
  x.globalCompositeOperation = "destination-out";
  x.beginPath(); x.arc(32, 32, 11, 0, Math.PI * 2); x.fill();
  return new THREE.CanvasTexture(c);
}
