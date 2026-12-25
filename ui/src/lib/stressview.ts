import * as THREE from "three";
import type { Vec3 } from "./api";
import * as F from "./flowmath";
import { refine, refineLines } from "./refine";
import { across, roundOf, screwOf, type Round } from "./strength";
import { readAt, type Case } from "./strengthsays";
import { direction, exaggerate, faceHold, facePush, figure, HEAT, heldBack, holdOf, LOOKS, moved, STRESS, type HeatSetup, type Look, type StressReport, type StressSetup, type StressState, type Turns } from "./sim";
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
export type Told = Pick<StressState, "parts" | "withheld" | "material"> & { report: Pick<StressReport, "max_move_mm" | "max_move_at" | "max_stress_mpa" | "max_stress_at"> & Partial<Pick<StressReport, "safety" | "more">> | null; as?: { heat: [number, number] } | { shape: string } };
type State = { setup: StressSetup; look: StressLook; /** Which of the sums is on show, and what the heat and the shaking take beside the setup. */ test: Look; heat: HeatSetup; turns: Turns | null; picking: Picking | null; /** How many times larger the bend is drawn now. */ times: number;
  /** What went wrong with the last click, and the first of a screw's two holes. */ hint: string; half: Round | null;
  /** The answer in the view, for reading values off it. */ answer: { data: ArrayBuffer; grid: F.Grid; load: boolean } | null;
  /** Spots to read, and the ends of a line to read along. */ probes: { id: number; p: Vec3 }[]; line: Vec3[];
  /** Answers kept to compare, and the one shown in place of the last. */ cases: Case[]; showing: number | null };
export type Picking = "hold" | "push" | "warm" | "kept" | "screw" | "probe" | "line";
/** These look at the answer, so its colours stay on. */
const reads = (p: Picking | null) => p === "probe" || p === "line";
/** Kept answers hold their picture in memory, up to about 40 MB each. */
export const MOST_CASES = 6;
// Development only: #stress&floor&push=0,-5,50,0,-1,0,80 stands the part on its bottom and pushes at a point, against a normal, by newtons.
const first: StressSetup = { ...STRESS };
if (import.meta.env.DEV && location.hash.includes("stress")) {
  const h = location.hash, v = h.match(/push=([-\d.,]+)/)?.[1].split(",").map(Number);
  first.floor = h.includes("floor");
  if (v?.length === 7) first.pushes = [{ id: 0, at: [v[0], v[1], v[2]], n: [v[3], v[4], v[5]], newtons: v[6], way: "in", spread: 5 }];
}
if (import.meta.env.DEV) {
  // #stress&setup={...} fills in any of the setup, as JSON.
  const more = decodeURIComponent(location.hash).match(/setup=(\{.*\})/)?.[1];
  if (more) { const m = JSON.parse(more); Object.assign(first, m, { extra: { ...first.extra, ...m.extra } }); }
}
let state: State = { setup: first, look: { show: import.meta.env.DEV && location.hash.includes("moves") ? "move" : "stress", bend: 1, scale: "part" }, test: (import.meta.env.DEV && LOOKS.find((l) => location.hash.includes(`stress=${l.value}`))?.value) || "load", heat: HEAT, turns: null, picking: null, times: 0, hint: "", half: null, answer: null, probes: [], line: [], cases: [], showing: null };
const watchers = new Set<() => void>();
const put = (s: Partial<State>) => { state = { ...state, ...s }; watchers.forEach((f) => f()); };
let next = 1;
/** Shared by the panel and the view. */
export const stressStore = {
  get: () => state,
  subscribe: (f: () => void) => { watchers.add(f); return () => { watchers.delete(f); }; },
  look: (l: Partial<StressLook>) => put({ look: { ...state.look, ...l } }),
  set: (s: Partial<StressSetup>) => put({ setup: { ...state.setup, ...s } }),
  more: (e: Partial<StressSetup["extra"]>) => stressStore.set({ extra: { ...state.setup.extra, ...e } }),
  pick: (picking: State["picking"]) => put({ picking, hint: "", half: null, ...(picking === "line" ? { line: [] } : {}) }),
  /** Another model: what was picked on the old one means nothing on it. */
  reset: () => put({ setup: { ...first, detail: state.setup.detail }, heat: { ...state.heat, spots: [] }, picking: null, hint: "", half: null, probes: [], line: [], cases: [], showing: null }),
  test: (test: Look) => put({ test, picking: null, hint: "", half: null }),
  unprobe: (id: number) => put({ probes: state.probes.filter((p) => p.id !== id) }),
  unline: () => put({ line: [], picking: state.picking === "line" ? null : state.picking }),
  /** Keep the answer on show, to set another beside it. */
  keep: (name: string, now: StressState) => { if (state.cases.length < MOST_CASES) put({ cases: [...state.cases, { id: next++, name, setup: state.setup, state: now, data: state.answer?.load && state.showing === null ? state.answer.data : null }] }); },
  rename: (id: number, name: string) => put({ cases: state.cases.map((c) => (c.id === id ? { ...c, name } : c)) }),
  drop: (id: number) => put({ cases: state.cases.filter((c) => c.id !== id), ...(state.showing === id ? { showing: null } : {}) }),
  /** One of the kept answers in the view, or the last one again. */
  showCase: (showing: number | null) => put({ showing }),
  warm: (h: Partial<HeatSetup>) => put({ heat: { ...state.heat, ...h } }),
  turn: (turns: Turns | null) => put({ turns }),
  /** A face was clicked while picking. Holds go on being picked; a push is one at a time. */
  take: (s: Spot, size: number) => {
    const { setup, picking } = state;
    if (picking === "hold") stressStore.set({ holds: [...setup.holds, faceHold(next++, s)] });
    if (picking === "probe") put({ probes: [...state.probes, { id: next++, p: s.p }].slice(-8) });
    if (picking === "line") { const line = [...state.line, s.p].slice(-2); put({ line, ...(line.length === 2 ? { picking: null } : {}) }); }
    if (picking === "screw") {
      const hole = s.flat ? null : roundOf(s.pts), made = hole?.hole && state.half ? screwOf(next++, state.half, hole) : null;
      if (!hole?.hole) put({ hint: "That is not the inside of a round hole." });
      else if (!made) put({ half: hole, hint: "" });
      else if (typeof made === "string") put({ half: null, hint: made });
      else { stressStore.more({ screws: [...setup.extra.screws, made] }); put({ picking: null, half: null, hint: "" }); }
    }
    if (picking === "warm" || picking === "kept") {
      stressStore.warm({ spots: [...state.heat.spots, { ...holdOf(next++, s), area: area(s.pts), kind: picking === "warm" ? "watts" : "kept", value: picking === "warm" ? 10 : 20 }] });
      put({ picking: null });
    }
    if (picking === "push") { stressStore.set({ pushes: [...setup.pushes, facePush(next++, s, size)] }); put({ picking: null }); }
  },
};

export type Skin = { pos: Float32Array; normal: Float32Array; edges: Float32Array; ink: THREE.Color };
type Stage = { host: HTMLElement; clip: THREE.Plane; redraw: () => void };

export class StressView {
  readonly group = new THREE.Group();
  private marks = new THREE.Group();
  /** The spots and the line that are read. */
  private pins = new THREE.Group();
  /** What was last handed in, to come back to after a kept one. */
  private last: { data: ArrayBuffer | null; told: Told | null; skins: Skin[] } = { data: null, told: null, skins: [] };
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
    // A white dot with a dark rim, faint where the part hides it.
    const ball = (r: number, color: string, front: boolean, order: number) => {
      const m = new THREE.Mesh(new THREE.SphereGeometry(r, 20, 12), new THREE.MeshBasicMaterial({ color, depthTest: front, depthWrite: false, transparent: true, opacity: front ? 1 : 0.3 }));
      m.renderOrder = order;
      return m;
    };
    this.worst = ball(1, "#ffffff", false, 6);
    this.worst.add(ball(1.5, "#16171b", false, 5), ball(1.5, "#16171b", true, 7), ball(1, "#ffffff", true, 8));
    this.group.add(this.body, this.marks, this.pins, this.worst);
    this.group.visible = false;
    this.legend.className = "flow-legend";
    this.legend.hidden = true;
    stage.host.appendChild(this.legend);
    this.stop = stressStore.subscribe(() => this.follow());
  }

  /** Whether the checked parts are drawn here instead of by the view. */
  get covers(): number[] { return this.on && this.grid && this.shows !== "off" && (!state.picking || reads(state.picking)) ? this.told!.parts : []; }

  /** Heat is always colours and a shape always a bend; only a load has the choice. */
  private get shows(): StressLook["show"] { const as = this.told?.as; return !as ? state.look.show : "heat" in as ? "stress" : "move"; }

  show(on: boolean) { this.on = on; this.group.visible = on; this.dress(); }
  setSize(n: number) { if (n !== this.across) { this.across = n; this.mark(); } }

  /** An answer as the core packs it, with the skins of the parts it is about; or none. */
  setField(data: ArrayBuffer | null, told: Told | null, skins: Skin[]) {
    this.last = { data, told, skins };
    this.draw(data, told, skins);
    if (state.showing !== null) put({ showing: null });
  }
  private draw(data: ArrayBuffer | null, told: Told | null, skins: Skin[]) {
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
    if (this.grid || state.answer) put({ answer: this.grid && data ? { data, grid: this.grid, load: !told?.as } : null });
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

  dispose() { this.stop(); this.u.sField.value?.dispose(); clear(this.body); clear(this.marks); clear(this.pins); this.legend.remove(); }

  private follow() {
    const was = this.was;
    this.was = state;
    if (was.showing !== state.showing) {
      const c = state.cases.find((c) => c.id === state.showing);
      if (c?.data) this.draw(c.data, c.state, this.last.skins); else if (was.showing !== null) this.draw(this.last.data, this.last.told, this.last.skins);
    }
    if (was.setup.extra !== state.setup.extra || was.half !== state.half) this.mark();
    if (was.probes !== state.probes || was.line !== state.line) this.pin();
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
      const held = this.told!.withheld, m = this.told!.material;
      // A print gives way by its direction, and several parts each at their own: there red is this load times the safety factor.
      const mixed = !!r.more?.print || (r.more?.parts.length ?? 0) > 1, limit = mixed && r.safety && !heldBack(held, "safety") ? r.max_stress_mpa * r.safety : m ? m.strength_mpa * m.across_layers : r.max_stress_mpa;
      // A click lands on the part as it was made, so while one is asked for the part is drawn that way.
      const times = reads(state.picking) ? 0 : exaggerate(this.size, r.max_move_mm, l.bend), top = l.scale === "limit" && !as ? limit : r.max_stress_mpa;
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
      this.pin();
      this.key(top, mixed ? null : limit);
    } else { this.legend.innerHTML = ""; clear(this.pins); }
    this.legend.hidden = !live;
    this.stage.redraw();
  }
  /** Numbered dots where values are read, on the part as it is drawn. */
  private pin() {
    clear(this.pins);
    if (!this.covers.length || this.told?.as) return;
    const k = state.times, r = this.size / 220, spot = (p: Vec3) => new THREE.Vector3(...p).addScaledVector(at.fromArray(this.moveAt(p)), k);
    const dot = (p: Vec3, text: string) => {
      const m = new THREE.Mesh(new THREE.SphereGeometry(r, 16, 10), new THREE.MeshBasicMaterial({ color: "#16171b", depthTest: false, transparent: true })), tag = label(text);
      m.position.copy(spot(p)); m.renderOrder = 7;
      tag.position.copy(m.position); tag.scale.setScalar(this.size / 22); tag.center.set(0.5, -0.25); tag.renderOrder = 8;
      this.pins.add(m, tag);
    };
    state.probes.forEach((p, i) => dot(p.p, `${i + 1}`));
    state.line.forEach((p, i) => dot(p, "AB"[i]));
    if (state.line.length === 2) {
      const [a, b] = state.line, n = 40, pts = Array.from({ length: n + 1 }, (_, i) => { const p = a.map((v, j) => v + ((b[j] - v) * i) / n) as Vec3; return readAt(this.grid!, p) ? spot(p) : new THREE.Vector3(...p); });
      const l = new THREE.Line(new THREE.BufferGeometry().setFromPoints(pts), new THREE.LineBasicMaterial({ color: "#16171b", depthTest: false, transparent: true }));
      l.renderOrder = 7;
      this.pins.add(l);
    }
    this.stage.redraw();
  }
  /** How far the nearest cell to a point moves, mm. */
  private moveAt(p: Vec3): Vec3 {
    const g = this.grid!, i = p.map((v, k) => Math.min(g.dims[k] - 1, Math.max(0, Math.round((v - g.origin[k]) / g.cell)))), n = ((i[2] * g.dims[1] + i[1]) * g.dims[0] + i[0]) * 4;
    return [g.data[n], g.data[n + 1], g.data[n + 2]];
  }

  private key(top: number, limit: number | null) {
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
      rows.push(F.legendRow("Stress", why ? "" : "MPa", F.SPEED, marks, why ? "The figures are withheld. The colours only show where it is worked harder." : `How hard the material is pulled or pressed.${limit === null ? "" : ` It gives way at ${figure(limit)} MPa.`}`));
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
    const red = ink("--accent", "#ef6a47"), long = this.across * 0.16, mat = () => new THREE.MeshBasicMaterial({ color: red, depthTest: false, transparent: true });
    /** An arrow along y from 0 to `long`, moved along by `back`. */
    const arrow = (at: Vec3, d: THREE.Vector3, back: number) => {
      const g = new THREE.Group(), shaft = new THREE.Mesh(new THREE.CylinderGeometry(long * 0.035, long * 0.035, long * 0.72, 12), mat()), head = new THREE.Mesh(new THREE.ConeGeometry(long * 0.11, long * 0.28, 20), mat());
      shaft.position.y = back + long * 0.36;
      head.position.y = back + long * 0.86;
      shaft.renderOrder = head.renderOrder = 4;
      g.add(shaft, head);
      g.quaternion.setFromUnitVectors(UP, d.clone().normalize());
      g.position.set(...at);
      this.marks.add(g);
    };
    /** Three quarters of a ring with a point, right-handed about `d`. */
    const ring = (at: Vec3, d: THREE.Vector3, r: number) => {
      const g = new THREE.Group(), arc = new THREE.Mesh(new THREE.TorusGeometry(r, long * 0.035, 10, 48, Math.PI * 1.5), mat()), head = new THREE.Mesh(new THREE.ConeGeometry(long * 0.11, long * 0.28, 20), mat());
      head.position.set(long * 0.12, -r, 0);
      head.rotation.z = -Math.PI / 2;
      arc.renderOrder = head.renderOrder = 4;
      g.add(arc, head);
      g.quaternion.setFromUnitVectors(new THREE.Vector3(0, 0, 1), d.clone().normalize());
      g.position.set(...at);
      this.marks.add(g);
    };
    const slab = (lo: Vec3, hi: Vec3, c: THREE.Color) => {
      const m = new THREE.Mesh(new THREE.BoxGeometry(...(hi.map((v, k) => v - lo[k] + 2 * pad) as Vec3)), new THREE.MeshBasicMaterial({ color: c, transparent: true, opacity: 0.3, depthWrite: false }));
      m.position.set(...(hi.map((v, k) => (v + lo[k]) / 2) as Vec3));
      m.renderOrder = 3;
      this.marks.add(m);
    };
    for (const p of state.test === "heat" ? [] : state.setup.pushes) {
      const kind = p.kind ?? "force", d = new THREE.Vector3(...direction(p)), mid = p.lo && p.hi ? (p.hi.map((v, k) => (v + p.lo![k]) / 2) as Vec3) : p.at;
      if (kind !== "force" && p.lo && p.hi) slab(p.lo, p.hi, red);
      if (kind === "torque") { ring(p.flat ? p.at : mid, d, long * 0.45); continue; }
      if (kind === "bearing") { arrow(mid, d, 0); continue; }
      if (kind === "pressure") { arrow(p.at, new THREE.Vector3(...p.n).multiplyScalar((p.bar ?? 1) < 0 ? 1 : -1), (p.bar ?? 1) < 0 ? 0 : -long); continue; }
      if (kind === "remote") {
        const from = p.from ?? p.at, l = new THREE.Line(new THREE.BufferGeometry().setFromPoints([new THREE.Vector3(...from), new THREE.Vector3(...mid)]), new THREE.LineBasicMaterial({ color: red, depthTest: false, transparent: true, opacity: 0.8 }));
        l.renderOrder = 4;
        this.marks.add(l);
        arrow(from, d, 0);
        continue;
      }
      // A push ends at the surface; a pull starts there.
      arrow(p.at, d, d.dot(new THREE.Vector3(...p.n)) > 0.01 ? 0 : -long);
      const patch = new THREE.Mesh(new THREE.CircleGeometry(p.spread, 40), new THREE.MeshBasicMaterial({ color: red, transparent: true, opacity: 0.35, side: THREE.DoubleSide, depthWrite: false }));
      patch.quaternion.setFromUnitVectors(new THREE.Vector3(0, 0, 1), new THREE.Vector3(...p.n).normalize());
      patch.position.set(...p.at).addScaledVector(at.set(...p.n), pad);
      patch.renderOrder = 4;
      this.marks.add(patch);
    }
    const e = state.setup.extra;
    if (state.test === "load" || state.test === "buckle") {
      if (e.spin) ring(e.spin.centre, new THREE.Vector3(+(e.spin.axis === "x"), +(e.spin.axis === "y"), +(e.spin.axis === "z")).multiplyScalar(e.spin.rpm < 0 ? -1 : 1), this.across * 0.2);
    }
    if (state.test === "load" && !state.setup.part && e.between) {
      const steel = ink("--axis-z", "#3f7fe0");
      const rod = (from: Vec3, to: Vec3, r: number) => {
        const a = new THREE.Vector3(...from), b = new THREE.Vector3(...to), m = new THREE.Mesh(new THREE.CylinderGeometry(r, r, a.distanceTo(b), 20), new THREE.MeshBasicMaterial({ color: steel, depthTest: false, transparent: true, opacity: 0.55 }));
        m.position.copy(a).add(b).multiplyScalar(0.5);
        m.quaternion.setFromUnitVectors(UP, b.clone().sub(a).normalize());
        m.renderOrder = 4;
        this.marks.add(m);
      };
      for (const w of e.screws) {
        rod(w.from, w.to, across(w.size) / 2);
        // Its head, outside the part.
        const d = new THREE.Vector3(...w.from).sub(new THREE.Vector3(...w.to)).normalize().multiplyScalar(across(w.size) * 0.6);
        rod(w.from, w.from.map((v, k) => v + d.getComponent(k)) as Vec3, across(w.size) * 0.85);
      }
      if (state.half) rod(...state.half.ends, state.half.r);
    }
    this.stage.redraw();
  }
}

const at = new THREE.Vector3(), UP = new THREE.Vector3(0, 1, 0);
/** A short text that always faces the eye. */
function label(text: string): THREE.Sprite {
  const c = document.createElement("canvas"), g = c.getContext("2d")!;
  c.width = c.height = 64;
  g.fillStyle = "#16171b"; g.beginPath(); g.arc(32, 32, 30, 0, 7); g.fill();
  g.fillStyle = "#ffffff"; g.font = "600 38px system-ui, sans-serif"; g.textAlign = "center"; g.textBaseline = "middle"; g.fillText(text, 32, 34);
  const map = new THREE.CanvasTexture(c);
  map.colorSpace = THREE.SRGBColorSpace;
  return new THREE.Sprite(new THREE.SpriteMaterial({ map, depthTest: false, transparent: true }));
}
function clear(g: THREE.Group) {
  g.traverse((o) => { const m = o as THREE.Mesh; if (o === g) return; const mat = m.material as (THREE.Material & { map?: THREE.Texture | null }) | undefined; if (o instanceof THREE.Sprite) mat?.map?.dispose(); else m.geometry?.dispose(); mat?.dispose(); });
  g.clear();
}
