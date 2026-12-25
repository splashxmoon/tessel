import * as THREE from "three";
import type { Vec3 } from "./api";
import * as F from "./flowmath";
import { refine, refineLines } from "./refine";
import { direction, exaggerate, figure, HEAT, heldBack, holdOf, LOOKS, moved, pushOf, STRESS, type HeatSetup, type Look, type StressReport, type StressSetup, type StressState, type Turns } from "./sim";
import { area } from "./spots";
import type { Spot } from "./spots";

/** Everything the Stress test draws in the 3D view: the checked parts coloured
 *  and bent, where they are held and pushed, the worst spot and the legend.
 *  The bending and the colours are worked out by the graphics card from the
 *  core's grid, so a slider only changes a number and nothing moves by itself. */

export type StressLook = {
  show: "stress" | "move" | "off";
  /** How much larger than real the bend is drawn: 0 none, 1 easy to see. */
  bend: number;
  /** Red at the part's own highest stress, or at the material's limit. */
  scale: "part" | "limit";
};
/** What one of the answers gives the view. Heat colours by how warm, from the coolest to the hottest; a shape has no size of its own. */
export type Told = Pick<StressState, "parts" | "withheld" | "material"> & { report: Pick<StressReport, "max_move_mm" | "max_move_at" | "max_stress_mpa" | "max_stress_at"> | null; as?: { heat: [number, number] } | { shape: string } };
type State = { setup: StressSetup; look: StressLook; /** Which of the sums is on show, and what the heat and the shaking take beside the setup. */ test: Look; heat: HeatSetup; turns: Turns | null; picking: "hold" | "push" | "warm" | "kept" | null; /** How many times larger the bend is drawn now. */ times: number };
// Development only: #stress&floor&push=0,-5,50,0,-1,0,80 stands the part on its bottom and pushes at a point, against a normal, by newtons.
const first: StressSetup = { ...STRESS };
if (import.meta.env.DEV && location.hash.includes("stress")) {
  const h = location.hash, v = h.match(/push=([-\d.,]+)/)?.[1].split(",").map(Number);
  first.floor = h.includes("floor");
  if (v?.length === 7) first.pushes = [{ id: 0, at: [v[0], v[1], v[2]], n: [v[3], v[4], v[5]], newtons: v[6], way: "in", spread: 5 }];
}
let state: State = { setup: first, look: { show: import.meta.env.DEV && location.hash.includes("moves") ? "move" : "stress", bend: 1, scale: "part" }, test: (import.meta.env.DEV && LOOKS.find((l) => location.hash.includes(`stress=${l.value}`))?.value) || "load", heat: HEAT, turns: null, picking: null, times: 0 };
const watchers = new Set<() => void>();
const put = (s: Partial<State>) => { state = { ...state, ...s }; watchers.forEach((f) => f()); };
let next = 1;
/** Shared by the panel and the view. */
export const stressStore = {
  get: () => state,
  subscribe: (f: () => void) => { watchers.add(f); return () => { watchers.delete(f); }; },
  look: (l: Partial<StressLook>) => put({ look: { ...state.look, ...l } }),
  set: (s: Partial<StressSetup>) => put({ setup: { ...state.setup, ...s } }),
  pick: (picking: State["picking"]) => put({ picking }),
  /** Another model: what was picked on the old one means nothing on it. */
  reset: () => put({ setup: { ...first, detail: state.setup.detail }, heat: { ...state.heat, spots: [] }, picking: null }),
  test: (test: Look) => put({ test, picking: null }),
  warm: (h: Partial<HeatSetup>) => put({ heat: { ...state.heat, ...h } }),
  turn: (turns: Turns | null) => put({ turns }),
  /** A face was clicked while picking. Holds go on being picked; a push is one at a time. */
  take: (s: Spot, size: number) => {
    const { setup, picking } = state;
    if (picking === "hold") stressStore.set({ holds: [...setup.holds, holdOf(next++, s)] });
    if (picking === "warm" || picking === "kept") {
      stressStore.warm({ spots: [...state.heat.spots, { ...holdOf(next++, s), area: area(s.pts), kind: picking === "warm" ? "watts" : "kept", value: picking === "warm" ? 10 : 20 }] });
      put({ picking: null });
    }
    if (picking === "push") { stressStore.set({ pushes: [...setup.pushes, pushOf(next++, s, size)] }); put({ picking: null }); }
  },
};

export type Skin = { pos: Float32Array; normal: Float32Array; edges: Float32Array; ink: THREE.Color };
type Stage = { host: HTMLElement; clip: THREE.Plane; redraw: () => void };

export class StressView {
  readonly group = new THREE.Group();
  private marks = new THREE.Group();
  private body = new THREE.Group();
  private worst: THREE.Mesh;
  private grid: F.Grid | null = null;
  private told: Told | null = null;
  /** Across the checked parts, for how far to bend them, and across the model, for how large to draw the marks. */
  private size = 100;
  private across = 100;
  private u = {
    sField: { value: null as THREE.Data3DTexture | null }, sLo: { value: new THREE.Vector3() }, sSpan: { value: new THREE.Vector3(1, 1, 1) },
    /** mm of drawn bend for the largest movement, and the stress at the top of the scale over the highest. */
    sBend: { value: 0 }, sTop: { value: 1 }, sMode: { value: 0 },
  };
  private legend = document.createElement("div");
  private on = false;
  private was = state;
  private stop: () => void;

  constructor(private stage: Stage) {
    this.worst = new THREE.Mesh(new THREE.SphereGeometry(1, 20, 12), new THREE.MeshBasicMaterial({ color: "#ffffff", depthTest: false, transparent: true, opacity: 0.95 }));
    const ring = new THREE.Mesh(new THREE.SphereGeometry(1.5, 20, 12), new THREE.MeshBasicMaterial({ color: "#16171b", depthTest: false, transparent: true }));
    ring.renderOrder = 5;
    this.worst.renderOrder = 6;
    this.worst.add(ring);
    this.group.add(this.body, this.marks, this.worst);
    this.group.visible = false;
    this.legend.className = "flow-legend";
    this.legend.hidden = true;
    stage.host.appendChild(this.legend);
    this.stop = stressStore.subscribe(() => this.follow());
  }

  /** Whether the checked parts are drawn here instead of by the view. */
  get covers(): number[] { return this.on && this.grid && this.shows !== "off" && !state.picking ? this.told!.parts : []; }

  /** Heat is always colours and a shape always a bend; only a load has the choice. */
  private get shows(): StressLook["show"] { const as = this.told?.as; return !as ? state.look.show : "heat" in as ? "stress" : "move"; }

  show(on: boolean) { this.on = on; this.group.visible = on; this.dress(); }
  setSize(n: number) { if (n !== this.across) { this.across = n; this.mark(); } }

  /** An answer as the core packs it, with the skins of the parts it is about; or none. */
  setField(data: ArrayBuffer | null, told: Told | null, skins: Skin[]) {
    this.u.sField.value?.dispose();
    this.u.sField.value = null;
    clear(this.body);
    this.grid = null;
    this.told = told;
    const r = told?.report;
    if (data && r) {
      const g = (this.grid = F.parseField(data)), half = new Uint16Array(g.data.length), top = [r.max_move_mm || 1, r.max_move_mm || 1, r.max_move_mm || 1, r.max_stress_mpa || 1];
      // Over the highest, so that tiny movements keep their figures in 16 bits.
      for (let i = 0; i < half.length; i++) half[i] = THREE.DataUtils.toHalfFloat(Math.max(-60, Math.min(60, g.data[i] / top[i & 3])));
      const t = new THREE.Data3DTexture(half, ...g.dims);
      t.format = THREE.RGBAFormat;
      t.type = THREE.HalfFloatType;
      t.minFilter = t.magFilter = THREE.LinearFilter;
      t.needsUpdate = true;
      this.u.sField.value = t;
      this.u.sLo.value.set(...g.origin).subScalar(g.cell / 2);
      this.u.sSpan.value.set(...g.dims).multiplyScalar(g.cell);
      const box = new THREE.Box3();
      for (const s of skins) for (let i = 0; i < s.pos.length; i += 3) box.expandByPoint(at.fromArray(s.pos, i));
      this.size = skins.length ? box.getSize(new THREE.Vector3()).length() : this.size;
      for (const s of skins) this.body.add(...this.skin(s));
    }
    this.dress();
  }

  private skin(s: Skin): THREE.Object3D[] {
    const h = this.size / 60, fine = refine(s.pos, s.normal, h);
    const g = new THREE.BufferGeometry().setAttribute("position", new THREE.BufferAttribute(fine.pos, 3)).setAttribute("normal", new THREE.BufferAttribute(fine.normal, 3));
    const bend = /* glsl */ `precision highp sampler3D; uniform sampler3D sField; uniform vec3 sLo; uniform vec3 sSpan; uniform float sBend; varying vec3 vSAt;`;
    const patch = (m: THREE.Material, colour: boolean) => {
      m.onBeforeCompile = (p) => {
        Object.assign(p.uniforms, this.u);
        p.vertexShader = p.vertexShader.replace("#include <common>", `#include <common>\n${bend}`)
          .replace("#include <begin_vertex>", "#include <begin_vertex>\nvSAt = (position - sLo) / sSpan; transformed += texture(sField, vSAt).xyz * sBend;");
        if (colour) p.fragmentShader = p.fragmentShader
          .replace("#include <common>", `#include <common>\nprecision highp sampler3D; uniform sampler3D sField; uniform float sTop; uniform int sMode; varying vec3 vSAt; ${F.glslRamp("worked", F.SPEED)} ${F.glslRamp("gone", F.SPIN)}`)
          .replace("#include <color_fragment>", `#include <color_fragment>
            vec4 d = texture(sField, vSAt);
            diffuseColor.rgb = pow(sMode == 0 ? worked(d.w / sTop) : gone(length(d.xyz)), vec3(2.2));`);
      };
      m.customProgramCacheKey = () => (colour ? "stress-skin" : "stress-edge");
      return m;
    };
    const mesh = new THREE.Mesh(g, patch(new THREE.MeshStandardMaterial({ roughness: 0.62, metalness: 0, side: THREE.DoubleSide, clippingPlanes: [this.stage.clip] }), true));
    const line = new THREE.LineSegments(new THREE.BufferGeometry().setAttribute("position", new THREE.BufferAttribute(refineLines(s.edges, h), 3)), patch(new THREE.LineBasicMaterial({ color: s.ink, transparent: true, opacity: 0.55, clippingPlanes: [this.stage.clip] }), false));
    // Bent, they reach outside the box they were made in.
    mesh.frustumCulled = line.frustumCulled = false;
    return [mesh, line];
  }

  dispose() { this.stop(); this.u.sField.value?.dispose(); clear(this.body); clear(this.marks); this.legend.remove(); }

  private follow() {
    const was = this.was;
    this.was = state;
    if (was.setup.holds !== state.setup.holds || was.setup.pushes !== state.setup.pushes || was.heat.spots !== state.heat.spots || was.test !== state.test) this.mark();
    if (was.look !== state.look || was.picking !== state.picking) this.dress();
    this.stage.redraw();
  }

  /** What needs no new sums: which figure shows, how far it is bent, the legend. */
  private dress() {
    const l = state.look, shows = this.shows, as = this.told?.as, r = this.told?.report, live = this.covers.length > 0 && !!r;
    this.body.visible = live;
    this.worst.visible = false;
    if (live) {
      const held = this.told!.withheld, limit = this.told!.material ? this.told!.material.strength_mpa * this.told!.material.across_layers : r.max_stress_mpa;
      const times = exaggerate(this.size, r.max_move_mm, l.bend), top = l.scale === "limit" && !as ? limit : r.max_stress_mpa;
      this.u.sBend.value = times * r.max_move_mm;
      this.u.sTop.value = top / (r.max_stress_mpa || 1);
      this.u.sMode.value = shows === "move" ? 1 : 0;
      const p = shows === "move" ? r.max_move_at : r.max_stress_at;
      if (!(as && "shape" in as) && !heldBack(held, as ? "max_c" : shows === "move" ? "max_move_mm" : "max_stress_mpa")) {
        this.worst.visible = true;
        this.worst.position.fromArray(p).add(at.fromArray(this.moveAt(p)).multiplyScalar(times));
        this.worst.scale.setScalar(this.size / 160);
      }
      if (times !== state.times) put({ times });
      this.key(top, limit);
    } else this.legend.innerHTML = "";
    this.legend.hidden = !live;
    this.stage.redraw();
  }
  /** How far the nearest cell to a point moves, mm. */
  private moveAt(p: Vec3): Vec3 {
    const g = this.grid!, i = p.map((v, k) => Math.min(g.dims[k] - 1, Math.max(0, Math.round((v - g.origin[k]) / g.cell)))), n = ((i[2] * g.dims[1] + i[1]) * g.dims[0] + i[0]) * 4;
    return [g.data[n], g.data[n + 1], g.data[n + 2]];
  }

  private key(top: number, limit: number) {
    const l = state.look, r = this.told!.report!, held = this.told!.withheld, rows: string[] = [], as = this.told!.as;
    if (as && "heat" in as) {
      const [cool, hot] = as.heat, why = heldBack(held, "max_c");
      rows.push(F.legendRow("Temperature", why ? "" : "°C", F.SPEED, [0, 0.25, 0.5, 0.75, 1].map((k): [number, string] => [k, why ? "" : hot - cool < 10 ? (cool + (hot - cool) * k).toFixed(1).replace("-", "−") : figure(cool + (hot - cool) * k)]), why ? "The temperatures are withheld." : ""));
      this.legend.innerHTML = rows.join("");
      return;
    }
    if (as) rows.push(F.legendRow("Moves", "", F.SPIN, [[0, "still"], [1, "most"]], as.shape));
    else if (l.show === "stress") {
      const why = heldBack(held, "max_stress_mpa"), marks = [0, 0.25, 0.5, 0.75, 1].map((k): [number, string] => [k, why ? (k === 0 ? "low" : k === 1 ? "high" : "") : figure(top * k)]);
      rows.push(F.legendRow("Stress", why ? "" : "MPa", F.SPEED, marks, why ? "The figures are withheld. The colours only show where it is worked harder." : `How hard the material is pulled or pressed. It gives way at ${figure(limit)} MPa.`));
    } else {
      const why = heldBack(held, "max_move_mm"), mm = r.max_move_mm < 0.01 ? 1000 : 1;
      rows.push(F.legendRow("Movement", why ? "" : mm > 1 ? "µm" : "mm", F.SPIN, [0, 0.5, 1].map((k): [number, string] => [k, why ? (k === 0 ? "none" : k === 1 ? "most" : "") : figure(r.max_move_mm * k * mm)]), why ? "The figures are withheld. The colours only show where it moves more." : `At most ${moved(r.max_move_mm)}.`));
    }
    rows.push(`<div class="flow-key"><small>${as ? "This sum gives the shape, not how far it goes, so it is drawn at a size that is easy to see." : state.times > 1 ? `The bend is drawn ${state.times.toLocaleString("en")} times larger than it is.` : state.times === 1 ? "The bend is drawn at its real size." : "Drawn without the bend."}</small></div>`);
    this.legend.innerHTML = rows.join("");
  }

  /** Boxes where it is held, arrows where it is pushed. */
  private mark() {
    clear(this.marks);
    const css = getComputedStyle(this.stage.host), ink = (name: string, or: string) => new THREE.Color(css.getPropertyValue(name).trim() || or), pad = this.across * 0.006;
    const boxes = state.test === "heat" ? state.heat.spots.map((s) => ({ ...s, c: s.kind === "watts" ? ink("--accent", "#ef6a47") : ink("--axis-z", "#3f7fe0") })) : state.setup.holds.map((h) => ({ ...h, c: ink("--axis-z", "#3f7fe0") }));
    for (const h of boxes) {
      const size = h.hi.map((v, k) => v - h.lo[k] + 2 * pad), box = new THREE.BoxGeometry(...(size as Vec3)), c = h.c;
      const m = new THREE.Mesh(box, new THREE.MeshBasicMaterial({ color: c, transparent: true, opacity: 0.32, depthWrite: false }));
      const e = new THREE.LineSegments(new THREE.EdgesGeometry(box), new THREE.LineBasicMaterial({ color: c, depthTest: false, transparent: true, opacity: 0.8 }));
      for (const o of [m, e]) { o.position.set(...(h.hi.map((v, k) => (v + h.lo[k]) / 2) as Vec3)); o.renderOrder = 3; this.marks.add(o); }
    }
    for (const p of state.test === "heat" ? [] : state.setup.pushes) {
      const d = new THREE.Vector3(...direction(p)), long = this.across * 0.16, c = ink("--accent", "#ef6a47"), mat = () => new THREE.MeshBasicMaterial({ color: c, depthTest: false, transparent: true });
      const arrow = new THREE.Group(), shaft = new THREE.Mesh(new THREE.CylinderGeometry(long * 0.035, long * 0.035, long * 0.72, 12), mat()), head = new THREE.Mesh(new THREE.ConeGeometry(long * 0.11, long * 0.28, 20), mat());
      // A push ends at the surface; a pull starts there.
      const back = d.dot(new THREE.Vector3(...p.n)) > 0.01 ? 0 : -long;
      shaft.position.y = back + long * 0.36;
      head.position.y = back + long * 0.86;
      arrow.add(shaft, head);
      arrow.quaternion.setFromUnitVectors(new THREE.Vector3(0, 1, 0), d.normalize());
      arrow.position.set(...p.at);
      const patch = new THREE.Mesh(new THREE.CircleGeometry(p.spread, 40), new THREE.MeshBasicMaterial({ color: c, transparent: true, opacity: 0.35, side: THREE.DoubleSide, depthWrite: false }));
      patch.quaternion.setFromUnitVectors(new THREE.Vector3(0, 0, 1), new THREE.Vector3(...p.n).normalize());
      patch.position.set(...p.at).addScaledVector(at.set(...p.n), pad);
      shaft.renderOrder = head.renderOrder = patch.renderOrder = 4;
      this.marks.add(arrow, patch);
    }
    this.stage.redraw();
  }
}

const at = new THREE.Vector3();
function clear(g: THREE.Group) {
  g.traverse((o) => { const m = o as THREE.Mesh; if (o === g) return; m.geometry?.dispose(); (m.material as THREE.Material | undefined)?.dispose(); });
  g.clear();
}
