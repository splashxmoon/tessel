import * as THREE from "three";
import { OrbitControls } from "three/examples/jsm/controls/OrbitControls.js";
import { TransformControls } from "three/examples/jsm/controls/TransformControls.js";
import { LineMaterial } from "three/examples/jsm/lines/LineMaterial.js";
import { LineSegments2 } from "three/examples/jsm/lines/LineSegments2.js";
import { LineSegmentsGeometry } from "three/examples/jsm/lines/LineSegmentsGeometry.js";
import type { Vec3 } from "./api";
import { FlowView, flowStore } from "./flowview";
import { length, Overlay } from "./overlay";
import { StressView } from "./stressview";
import type { Mover } from "./motion";
import type { Told } from "./stressview";
import type { Spot as Laid } from "./plate";
import { PlateView, type PlateHit } from "./plateview";
import { bendOf, draftOf } from "./measure";
import { boxed, Tree } from "./pick";
import { catches, type Spot } from "./spots";
import { DiffView, type Compared } from "./differ";
import { ease, focus, framed, glide, pin, soft, turn, zoom, type Eye, type Room } from "./camera.ts";
import { lineUp, Through, toGrid, type Box, type Catch } from "./canvas.ts";
import { printOf, since, type How } from "./living.ts";

/** Draft is flat and draws itself; the 3D view waits behind it. */
type Hit = { p: THREE.Vector3; /** The same place on the part as it was built, before it was moved for show. */ own?: THREE.Vector3; i: number; x: number; y: number; t: number; far: number; line?: THREE.LineSegments };
export type Mode = "draft" | "design" | "electronics" | "print" | "flow" | "stress" | "motion" | "engine" | "goals" | "explore";
export type Look = "edges" | "plain" | "xray" | "wire";
export type Axis = "x" | "y" | "z";
/** The handles on a chosen part: move, turn or scale it. */
export type Handle = "move" | "turn" | "scale" | "pull";
/** What a click in the view chooses. "place" picks a spot to put something on. */
export type Aim = "part" | "piece" | "face" | "edge" | "corner" | "place";
/** Colours over the surface: how thick, how it leans to a mould, how tightly it bends. */
export type Paint = "none" | "thickness" | "draft" | "curve";
export type From = "iso" | "front" | "back" | "left" | "right" | "top" | "bottom";
/** A place on the model or the bed, and the way it looks. */
export type Place = { p: Vec3; n: Vec3; part: number };
/** Where the camera stands and what it looks at, to come back to later. */
export type Camera = { at: Vec3; to: Vec3; flat: boolean };
export type Unit = "mm" | "in";
/** The camera's own small steps, for the trackpad and the view cube. */
type Inner = { _rotateLeft(a: number): void; _rotateUp(a: number): void; _pan(x: number, y: number): void; _dollyIn(s: number): void; _updateZoomParameters(x: number, y: number): void };
type Piece = { title?: string; mesh: THREE.Mesh<THREE.BufferGeometry, THREE.MeshStandardMaterial>; line: THREE.LineSegments<THREE.BufferGeometry, THREE.LineBasicMaterial>; name: number; print: string; faces: Uint32Array; chains: Uint32Array; snaps?: ReturnType<typeof catches>; tree?: Tree; ink: THREE.Color; grow: { from: { value: number }; to: { value: number } } };
const ACCENT = new THREE.Color("#ff7a50"), NEW = new THREE.Color("#1f8f5f"), GONE = new THREE.Color("#c8401c");
/** What is to be drawn again: the flat things on top, the picture, and the shadows in it. */
const FLAT = 1, PICTURE = 2, SHADOWS = 4;
/** Print and Airflow look at more than the model; everywhere else the camera stays where it is. */
const stageOf = (m: Mode) => (m === "print" ? "bed" : m === "flow" ? "air" : "model");
const html = (t: string) => t.replace(/[&<>"]/g, (c) => `&#${c.charCodeAt(0)};`);
export const PATH_COLORS = ["#ff8a5c", "#ffc48a", "#6d8dff", "#8fd6c4", "#c9b8f5", "#b9bcc4", "#ffd400", "#e0559a", "#4c6fff", "#9fb4ff", "#a58df0", "#9a8f86", "#6f747d"];
export const PATH_NAMES = ["Outer wall", "Inner wall", "Solid fill", "Infill", "Support", "Skirt or brim", "Bridge", "Thin wall", "Top", "Ironing", "Support roof", "Raft", "Purge"];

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
  /** What the air looks like: lines, slice, surface pressure, legend. */
  private flow: FlowView;
  private clip = new THREE.Plane(new THREE.Vector3(0, -1, 0), 0);
  /** The checked parts, coloured and bent, with their holds and pushes. */
  private stress: StressView;
  /** A face is being chosen for a test, outside Design. */
  private facing: ((s: Spot) => void) | null = null;
  /** On the print bed: the pieces as they will be printed. */
  readonly plate = new PlateView(this.clip, () => (this.dirty = true));
  private mode: Mode = "design";
  private lo = new THREE.Vector3(-20, -20, 0);
  private hi = new THREE.Vector3(20, 20, 40);
  private bedSize: Vec3 = [256, 256, 256];
  private need = 0;
  private get dirty() { return this.need >= SHADOWS; }
  private set dirty(on: boolean) { if (on) this.want(FLAT | PICTURE | SHADOWS); }
  /** Asks for a frame. With nothing to draw and nothing in motion the view sleeps. */
  private want(what: number) { this.need |= what; this.wake(); }
  private wake() { if (!this.raf && !this.dead) this.raf = requestAnimationFrame(this.loop); }
  private raf = 0;
  /** When the last frame was, to move by the clock and not by the screen's rate. */
  private last = 0;
  private dead = false;
  private seen: ResizeObserver;
  private fly: { from: Eye; to: Eye; at: number } | null = null;
  /** Turning and zooming still to be done, and the point they go about. */
  private going = { round: 0, over: 0, zoom: 0 };
  private about = new THREE.Vector3();
  private aboutAt = 0;
  /** The camera as it was before following an agent moved it. */
  private home: Camera | null = null;
  private followed = false;
  /** The camera as it was left in Print, in Airflow and at the model. */
  private kept: Partial<Record<string, { cam: Camera; across: number }>> = {};
  private section = 1;
  private still = matchMedia("(prefers-reduced-motion: reduce)").matches;
  /** Room taken by the panels at the sides, so the model sits in the gap. */
  private inset = { left: 0, right: 0 };
  /** Lets go of everything heard on the window when the view goes. */
  private off = new AbortController();
  /** How far the picture is moved aside for them now, and the way there. */
  private aside = 0;
  private slide: { from: number; to: number; at: number } | null = null;
  private pieces: Piece[] = [];
  private mover: Mover | null = null;
  private turn = new THREE.Quaternion();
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
  private glow = new Map<number, { at: number; grows: boolean; how: How; tag: string }>();
  private active = 0;
  /** Parts just taken away, fading. */
  private ghosts = new THREE.Group();
  private ghostAt = 0;
  /** The next model tells what it changed. */
  private telling = false;
  /** During live work the camera keeps up, until the person takes it. */
  private follow = false;
  private framed = 0;
  /** A part was clicked; -1 for the empty space around it. `add` keeps the others chosen. */
  onPick: (i: number, add: boolean) => void = () => {};
  /** A right-click, on a part or on the space around it (-1), at a place in the window. */
  onMenu: (i: number, x: number, y: number) => void = () => {};
  /** The handles while they are dragged (`done` false) and when they are let go. */
  onHandle: (kind: Handle, v: Vec3, done: boolean) => void = () => {};
  /** A face or an edge was clicked, or nothing (null). */
  onSpot: (s: Spot | null, add: boolean) => void = () => {};
  /** Pieces of the script under a click, the smallest first. */
  onPiece: (list: number[], part: number) => void = () => {};
  onPlace: (at: Place) => void = () => {};
  /** Everything in a dragged box, of the kind being chosen. */
  onBox: (parts: number[], spots: Spot[], add: boolean) => void = () => {};
  /** How far each part has gone in the exploded view, and which planes and axes are drawn. */
  private gone: THREE.Vector3[] = [];
  private refs: { name: string; plane: boolean; p: Vec3; n: Vec3 }[] = [];
  private marks = new THREE.Group();
  private threads = new THREE.Group();
  /** What a suggestion would change, over the model. */
  private diff = new DiffView(this.clip, () => (this.dirty = true));
  /** A section by a plane of its own, instead of along an axis. */
  private slab: { p: Vec3; n: Vec3 } | null = null;
  private aim: Aim = "part";
  /** The model as it was while a change is only being tried: clicks still land on it. */
  private under: Piece[] | null = null;
  /** Lit faces and edges, and the one under the pointer. */
  private spots = new THREE.Group();
  private over = new THREE.Group();
  private overKey = "";
  /** The script's pieces, never drawn unless chosen. */
  private bits: { mesh: THREE.Mesh; line: Float32Array; part: number }[] = [];
  private bit = new THREE.Group();
  private bitAt = -1;
  private chosen = new Set<number>();
  private hovered = -1;
  private gizmo: TransformControls;
  private grip = new THREE.Object3D();
  /** Where the handles belong, in model space, and how far aside they stand to stay in sight. */
  private pivot = new THREE.Vector3();
  private apart = new THREE.Vector3();
  /** What a drag can catch on, and what it has caught. */
  private beside: { own: { lo: Vec3; hi: Vec3 } | null; others: Box[] } = { own: null, others: [] };
  private caught: Catch | null = null;
  private through = new Through();
  private handle: Handle | null = null;
  private gripFrom = new THREE.Matrix4();
  /** The snap for moves, in millimetres; 0 when off. */
  private snapStep = 0;
  /** A number typed while a handle is held, and what the drag says next to the pointer. */
  private typed: string | null = null;
  private byKey = false;
  private readout = document.createElement("div");
  private pointer: [number, number] = [0, 0];
  /** The piece under the pointer while pieces are being chosen. */
  private bitOver = new THREE.Group();
  private bitHover = -1;
  /** When the moving air was last drawn. */
  private airAt = 0;
  /** Development only, with #frames: what the loop does over three seconds. */
  private tally = import.meta.env.DEV && location.hash.includes("frames") ? { from: 0, ticks: 0, draws: 0, shadows: 0, ms: 0 } : null;

  constructor(private host: HTMLElement) {
    const r = (this.renderer = new THREE.WebGLRenderer({ antialias: true, alpha: true, powerPreference: "high-performance" }));
    r.setPixelRatio(Math.min(devicePixelRatio, 2));
    r.shadowMap.enabled = true;
    r.shadowMap.type = THREE.PCFShadowMap;
    r.shadowMap.autoUpdate = false;
    r.toneMapping = THREE.NeutralToneMapping;
    r.localClippingEnabled = true;
    host.appendChild(r.domElement);
    this.camera.up.set(0, 0, 1);
    this.controls = new OrbitControls(this.camera, r.domElement);
    this.controls.enableDamping = false;
    this.controls.zoomToCursor = true;
    this.controls.addEventListener("change", () => this.want(FLAT | PICTURE));
    // A press stops a glide; only moving the camera takes it from an agent that is being followed.
    this.controls.addEventListener("start", () => { this.fly = null; });
    const pan = (this.controls as unknown as Inner)._pan.bind(this.controls);
    // The controls read the mouse and the fingers; the camera is moved here, about what is under the pointer.
    Object.assign(this.controls, {
      _pan: (x: number, y: number) => { this.hands(); pan(x, y); },
      _rotateLeft: (a: number) => { this.hands(); this.going.round -= a; this.wake(); },
      _rotateUp: (a: number) => { this.going.over -= a; this.wake(); },
      _dollyIn: (k: number) => { this.hands(); this.going.zoom += Math.log(k); this.wake(); },
      _dollyOut: (k: number) => { this.hands(); this.going.zoom -= Math.log(k); this.wake(); },
      _updateZoomParameters: (x: number, y: number) => { const b = r.domElement.getBoundingClientRect(); this.take(x - b.left, y - b.top, performance.now() - this.aboutAt < 250); },
    });
    this.key.castShadow = true;
    this.key.shadow.mapSize.set(2048, 2048);
    this.key.shadow.radius = 6;
    this.key.shadow.bias = -0.0004;
    this.key.shadow.normalBias = 0.4;
    const fill = new THREE.DirectionalLight(0xdfe6ff, 0.7);
    fill.position.set(-1, 0.6, 0.3);
    this.scene.add(this.hemi, this.key, this.key.target, fill, this.bed, this.model, this.plate.group, this.air, this.spots, this.over, this.marks, this.bit, this.bitOver, this.ghosts);
    this.flow = new FlowView({
      host, air: this.air, camera: this.camera, canvas: r.domElement, redraw: () => (this.dirty = true),
      hold: (on) => (this.controls.enabled = !on), orbit: (a) => { this.about.copy(this.controls.target); (this.controls as unknown as Inner)._rotateLeft(a); },
    });
    this.stress = new StressView({ host, clip: this.clip, redraw: () => { this.dirty = true; if (this.covered !== this.stress.covers.join()) this.dress(); } });
    this.scene.add(this.stress.group);
    // The cube is small: a drag on it turns the view three times as far.
    this.overlay = new Overlay(host, (d) => this.look3(d), (dx, dy, first) => { if (first) this.take(...this.middle(), false); this.spin(dx * 3, dy * 3); });
    this.gizmo = new TransformControls(this.camera, r.domElement);
    this.gizmo.setColors("#d9534a", "#3f9b62", "#3f7fe0", "#ef6a47");
    this.gizmo.setSpace("world");
    this.gizmo.addEventListener("change", () => this.want(PICTURE));
    this.gizmo.addEventListener("dragging-changed", (e) => {
      const on = !!(e as unknown as { value: boolean }).value;
      // Ended by Enter or Esc with the button still down: the camera waits for the button.
      if (on || !this.byKey) this.controls.enabled = !on;
      if (on) { this.grip.updateMatrixWorld(); this.gripFrom.copy(this.grip.matrixWorld); this.typed = null; this.lookBeside(); }
      else if (this.handle) this.onHandle(this.handle, this.gripValue(), true);
      if (!on) this.dragOver();
    });
    this.gizmo.addEventListener("objectChange", () => { if (this.handle) this.dragged(); });
    this.scene.add(this.diff.group);
    this.scene.add(this.grip, this.gizmo.getHelper());
    this.gizmo.getHelper().visible = false;
    this.readout.className = "drag-readout";
    this.readout.hidden = true;
    host.append(this.readout);
    this.watchHold();
    this.watchPointer(r.domElement);
    this.setBed(this.bedSize);
    this.seen = new ResizeObserver(() => this.resize());
    this.seen.observe(host);
    this.resize();
    this.view("iso", true);
    this.wake();
  }
  private loop = (t: number) => {
    this.raf = 0;
    if (this.dead) return;
    const ms = this.last && t - this.last < 100 ? t - this.last : 16;
    this.last = t;
    if (this.fly) {
      const k = (t - this.fly.at) / 460;
      this.stand(glide(this.fly.from, this.fly.to, ease(k)));
      if (k >= 1) this.fly = null;
    }
    this.move(ms);
    if (this.slide) {
      const k = (t - this.slide.at) / 260;
      this.aside = this.slide.from + (this.slide.to - this.slide.from) * ease(k);
      if (k >= 1) this.slide = null;
      this.shift();
    }
    if (this.glow.size) this.shine(t);
    if (this.ghosts.children.length) this.fade(t);
    if (this.mover?.tick(t)) this.pose();
    // Moving air alone is drawn at 30 frames a second: its pulses keep time
    // by the clock, so they run as fast, and the screen's own 60 or 120 a
    // second would only cost the whole page the GPU.
    const moving = this.mode === "flow" && this.flow.moving && !this.still;
    const air = moving && (this.need >= PICTURE || t - this.airAt >= 1000 / 30 - 2);
    if (air) { this.airAt = t; this.flow.tick(t); }
    if (this.need >= PICTURE || air) this.draw(); else if (this.need) { this.need = 0; this.drawOver(); }
    const n = this.tally;
    if (n) {
      n.ticks++;
      if (!n.from) n.from = t;
      if (t - n.from >= 3000) {
        const s = (t - n.from) / 1000;
        console.warn(`[frames] ${Math.round(n.ticks / s)} refreshes, ${Math.round(n.draws / s)} draws, ${Math.round(n.shadows / s)} shadow passes a second; ${(n.ms / Math.max(1, n.draws)).toFixed(2)} ms a draw`);
        Object.assign(n, { from: t, ticks: 0, draws: 0, shadows: 0, ms: 0 });
      }
    }
    if (moving || this.need || this.fly || this.slide || this.glow.size || this.ghosts.children.length || this.mover || this.going.round || this.going.over || this.going.zoom) this.wake();
  };

  // ---- The camera ----

  private eye(): Eye { return { at: this.camera.position.toArray(), to: this.controls.target.toArray() }; }
  private stand(e: Eye) {
    this.camera.position.set(...e.at);
    this.controls.target.set(...e.to);
    this.camera.lookAt(this.controls.target);
    this.camera.updateMatrixWorld();
    this.depth(this.camera.position.distanceTo(this.controls.target));
    this.want(FLAT | PICTURE);
  }
  /** Does a share of the turning and zooming asked for: at once without motion, else over a few frames. */
  private move(ms: number) {
    const g = this.going;
    if (!g.round && !g.over && !g.zoom) { this.overlay.about = null; return; }
    const rest = Math.abs(g.round) + Math.abs(g.over) + Math.abs(g.zoom) < 4e-4, k = this.still || rest ? 1 : soft(ms), about = this.about.toArray() as Vec3;
    let e = this.eye();
    if (g.round || g.over) { e = turn(e, about, g.round * k, g.over * k); this.overlay.about = about; }
    if (g.zoom) e = zoom(e, about, Math.exp(g.zoom * k));
    g.round *= 1 - k; g.over *= 1 - k; g.zoom *= 1 - k;
    if (k === 1) g.round = g.over = g.zoom = 0;
    this.stand(e);
  }
  /** The person has the camera: whatever moved it by itself lets go. */
  private hands() { this.fly = null; this.follow = this.followed = false; }
  /** The middle of what the panels leave free. */
  private middle(): [number, number] { const r = this.room(); return [(r.x0 + r.x1) / 2, (r.y0 + r.y1) / 2]; }
  /** What the panels leave free of the window. */
  private room(): Room { return { x0: this.inset.left, y0: 0, x1: Math.max(this.inset.left + 1, this.host.clientWidth - this.inset.right), y1: Math.max(1, this.host.clientHeight) }; }
  /** Turning, zooming and sliding go about what is under this place; over nothing, about the depth of the model. `same` keeps the last one, for a gesture that goes on. */
  private take(x: number, y: number, same: boolean) {
    this.aboutAt = performance.now();
    if (same) return;
    const g = this.going;
    g.round = g.over = g.zoom = 0;
    const b = this.renderer.domElement.getBoundingClientRect(), h = this.hit({ clientX: x + b.left, clientY: y + b.top });
    if (h) this.about.copy(h.p);
    else {
      const [lo, hi] = this.span(), e = focus(this.eye(), lo.add(hi).multiplyScalar(0.5).toArray()), at = new THREE.Vector3(...e.to), n = new THREE.Vector3(...e.at).sub(at).normalize();
      if (!this.ray.ray.intersectPlane(new THREE.Plane().setFromNormalAndCoplanarPoint(n, at), this.about)) this.about.copy(at);
      // Empty space turns about the middle of the view, not about a point beside the model.
      this.beyond.copy(at);
    }
    this.onIt = !!h;
    this.controls.target.set(...focus(this.eye(), this.about.toArray()).to);
  }
  private onIt = false;
  private beyond = new THREE.Vector3();
  /** Whether what is on show can be seen whole, and not as a speck. */
  private wellSeen() {
    const [lo, hi] = this.span(), to = this.project(), pts: [number, number][] = [];
    this.camera.updateMatrixWorld();
    for (const x of [lo.x, hi.x]) for (const y of [lo.y, hi.y]) for (const z of [lo.z, hi.z]) pts.push(to([x, y, z]));
    return framed(pts, this.room());
  }

  dispose() {
    this.dead = true;
    this.off.abort();
    cancelAnimationFrame(this.raf);
    this.seen.disconnect();
    this.controls.dispose();
    this.gizmo.dispose();
    this.overlay.remove();
    this.stress.dispose();
    this.renderer.dispose();
    this.renderer.domElement.remove();
  }

  /** The panels opened, closed or changed width: the picture slides to the middle of what is left. */
  setInset(left: number, right: number, sizing = false) {
    const first = !this.last;
    this.inset = { left, right };
    const to = (right - left) / 2;
    if (first || sizing || this.still) { this.slide = null; this.aside = to; this.shift(); }
    else if (to !== (this.slide?.to ?? this.aside)) { this.slide = { from: this.aside, to, at: performance.now() }; this.wake(); }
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
    // Shadows change only with the scene, never with the air moving on its own.
    const shadows = this.need >= SHADOWS;
    if (shadows) this.renderer.shadowMap.needsUpdate = true;
    const n = this.tally, at = n ? performance.now() : 0;
    if (n) { n.draws++; if (shadows) n.shadows++; }
    this.need = 0;
    this.standBy();
    this.renderer.render(this.scene, this.camera);
    if (n) n.ms += performance.now() - at;
    this.drawOver();
  }
  private shift() {
    const w = Math.max(1, this.host.clientWidth), h = Math.max(1, this.host.clientHeight);
    this.camera.setViewOffset(w, h, this.aside, 0, w, h);
    this.camera.updateProjectionMatrix();
    // The handles are the same size on any window.
    this.gizmo.size = Math.min(1.6, 760 / h);
    this.want(FLAT | PICTURE);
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
  setModel(data: ArrayBuffer, colors: Vec3[], lo: Vec3, hi: Vec3, fit: boolean, trial = false, titles: string[] = []) {
    const framed = this.follow || !this.living, was = this.under ?? this.pieces, tell = this.telling && !trial && !fit;
    this.endLive();
    // A model a tool is trying stands in for the person's own, which waits underneath.
    const own = this.under;
    if (trial && !own) this.under = this.pieces;
    if (!trial) { this.under = null; this.telling = this.looking = false; if (this.gizmo.dragging) this.dragStop(); }
    const before = tell ? was.map((p) => ({ name: p.title ?? "", print: p.print })) : [];
    this.fill(new Uint32Array(data), new Float32Array(data), 0, colors, colors.map((_, i) => i), trial ? (own ? this.pieces : []) : [...new Set([...this.pieces, ...(own ?? [])])], tell);
    this.pieces.forEach((p, i) => (p.title = titles[i] ?? p.title));
    this.frame(lo, hi);
    if (tell) this.tell(before, this.pieces.map((p) => ({ name: p.title ?? "", print: p.print })), was, true);
    if (fit) this.kept = {};
    if (fit && framed) this.view("iso");
  }
  /** The next model that comes in shows what it changed, for a moment. */
  announce() { this.telling = true; }
  /** Lights what is new or changed and lets what is gone fade away. */
  private tell(before: { name: string | number; print: string }[], now: { name: string | number; print: string }[], old: Piece[], named: boolean) {
    const { how, gone } = since(before, now), at = performance.now();
    // Where nearly everything is new, pointing at each part says nothing.
    const busy = how.filter((h) => h !== "same").length;
    how.forEach((h, i) => { if (h !== "same") this.glow.set(i, { at, grows: false, how: h, tag: named && busy <= 8 ? `${h === "new" ? "New" : "Changed"}: ${now[i].name}` : "" }); });
    free(this.ghosts);
    for (const j of gone.slice(0, 40)) {
      const g = old[j].line.geometry, l = new THREE.LineSegments(new THREE.BufferGeometry().setAttribute("position", g.getAttribute("position").clone()), new THREE.LineDashedMaterial({ color: GONE, transparent: true, depthTest: false, dashSize: this.across / 60, gapSize: this.across / 90 }));
      l.computeLineDistances();
      l.renderOrder = 5;
      this.ghosts.add(l);
    }
    this.ghosts.position.copy(this.model.position);
    this.ghostAt = at;
    this.wake();
  }
  private fade(t: number) {
    const k = (t - this.ghostAt) / (this.telling || !this.living ? 2600 : 900);
    if (k >= 1) free(this.ghosts); else if (!this.still) for (const o of this.ghosts.children) ((o as THREE.LineSegments).material as THREE.Material).opacity = 1 - k * k;
    this.want(PICTURE);
  }

  /** The agent's model is on show, and the person's waits underneath. */
  get living() { return !!this.overlay.svg.dataset.live; }
  /** Another model is only being looked at, a suggestion or an older version: there is nothing of the person's in it to choose. */
  get looking() { return this.elsewhere; }
  set looking(on: boolean) { if (on !== this.elsewhere) { this.elsewhere = on; this.dress(); } }
  private elsewhere = false;
  /** Chosen, and on show: what is chosen in the person's own model says nothing about another one. */
  private picked(i: number) { return !this.elsewhere && this.chosen.has(i); }
  private get guest() { return this.living || this.looking; }
  /** The parts that clicks and measures land on: what is seen, but the person's own while a tool only tries something. */
  private get solid() { return this.guest ? this.pieces : this.under ?? this.pieces; }

  /** One frame of a model an agent is still writing. Returns its number. */
  setLive(data: ArrayBuffer): number {
    const u = new Uint32Array(data), f = new Float32Array(data), [rev, active, n] = u;
    const colors: Vec3[] = [], names: number[] = [];
    for (let i = 0; i < n; i++) { const at = 3 + i * 4; colors.push([u[at], u[at + 1], u[at + 2]]); names.push(u[at + 3]); }
    const first = !this.living, old = this.pieces, before = first ? [] : old.map((p) => ({ name: p.name, print: p.print }));
    if (first) {
      // The camera keeps up only for someone who was looking at the whole of it.
      this.home = this.getCamera(); this.follow = !old.length || this.wellSeen(); this.followed = false;
      this.dragStop(); this.setHandles(null, null, false); this.point(null); this.hoverPiece(-1); this.overlay.points = []; this.overlay.aim = null;
      this.overlay.svg.dataset.live = "1"; this.hidden.clear(); this.chosen.clear();
    }
    // The person's own model waits underneath, to be back at once.
    const fresh = !this.under;
    if (fresh) this.under = old;
    this.setPaths(null);
    this.fill(u, f, 3 + n * 4, colors, names, fresh ? [] : old, true);
    const lo = new THREE.Vector3(Infinity, Infinity, Infinity), hi = lo.clone().negate();
    for (const p of this.pieces) { const b = boxIn(p); lo.min(b.min); hi.max(b.max); }
    this.frame(lo.toArray(), hi.toArray());
    this.active = this.pieces[active] ? active : 0;
    if (!first) this.tell(before, this.pieces.map((p) => ({ name: p.name, print: p.print })), old, false);
    // Built up from the bed when it is new; only lit when it was changed. The one being worked on is named beside it.
    const now = this.pieces[active], g = this.glow.get(active), isNew = !!now && (first || g?.how === "new");
    if (now) this.glow.set(active, { at: performance.now(), grows: isNew && !this.still, how: isNew ? "new" : "changed", tag: "" });
    if (this.glow.size) this.shine(performance.now());
    // Follow when it leaves the picture or is lost in it, from the same side.
    if (this.follow && !this.wellSeen()) { this.followed = true; this.fit(-1, 1.4); }
    return rev;
  }
  /** Back from the agent's model to the person's own. When the agent is done (`end`) the camera stays if it shows the model well. */
  leaveLive(end: boolean) {
    if (!this.living) return this.endTrial();
    const home = this.followed ? this.home : null;
    this.endLive();
    this.endTrial();
    // Only what following did is undone. A camera the person moved stays where they put it.
    if (home && !(end && this.wellSeen())) this.goTo(home);
    this.home = null;
  }
  /** Draws what a suggestion adds and takes away; null takes it off. */
  showDiff(data: ArrayBuffer | null, c: Compared | null) { this.diff.set(data, c); }
  /** Points at a place on the model and looks at it from where the camera is. */
  showPlace(lo: Vec3, hi: Vec3, text: string) {
    this.diff.show(lo, hi, text);
    const o = this.model.position, mid = new THREE.Vector3(...lo).add(new THREE.Vector3(...hi)).multiplyScalar(0.5).add(o), r = Math.max(new THREE.Vector3(...lo).distanceTo(new THREE.Vector3(...hi)) / 2, this.across * 0.14);
    const way = this.camera.position.clone().sub(this.controls.target).normalize(), far = (r / Math.sin((this.camera.fov * Math.PI) / 360)) * 1.5;
    this.goTo({ at: mid.clone().addScaledVector(way, far).toArray(), to: mid.toArray(), flat: this.flat });
  }
  /** The agent's pointer, on the piece it works on. */
  setHand(name: string | null, text = "") {
    const m = this.pieces[this.active]?.mesh;
    if (!name || !m) return this.overlay.point(null);
    m.geometry.computeBoundingBox();
    const b = m.geometry.boundingBox!, c = b.getCenter(new THREE.Vector3());
    this.overlay.point({ at: [c.x + this.model.position.x, c.y + this.model.position.y, b.max.z + this.model.position.z], name, text });
    this.want(FLAT);
  }
  private endLive() {
    delete this.overlay.svg.dataset.live;
    this.settleGlow();
    this.overlay.point(null);
  }
  /** Ends what is lit or fading at once, for another model on show. */
  private settleGlow() {
    for (const i of this.glow.keys()) { const p = this.pieces[i]; if (p) { p.grow.from.value = 0; p.grow.to.value = 1e6; } }
    this.glow.clear();
    free(this.ghosts);
  }
  private shine(t: number) {
    for (const [i, g] of this.glow) {
      const p = this.pieces[i], k = (t - g.at) / 1000, long = g.tag ? 3.4 : 1.1;
      if (!p) { this.glow.delete(i); continue; }
      const b = boxIn(p), up = g.grows ? Math.min(1, k / 0.32) : 1;
      p.grow.to.value = up < 1 ? b.min.z + (b.max.z - b.min.z) * (1 - (1 - up) ** 2) * 1.01 + 0.01 : 1e6;
      p.grow.from.value = up < 1 ? (b.max.z - b.min.z) * 0.12 + 0.2 : 0;
      // Without motion it is lit, and then it is not.
      const heat = this.still ? Number(k < long) : Math.max(0, 1 - k / long), ink = g.how === "new" ? NEW : ACCENT;
      p.mesh.material.emissive.copy(ink);
      p.mesh.material.emissiveIntensity = heat * 0.45;
      p.line.material.color.copy(p.ink).lerp(ink, heat);
      p.line.visible = this.look !== "plain" && up >= 1 && p.mesh.visible;
      if (heat <= 0 && up >= 1) { this.glow.delete(i); this.tint(i); }
    }
    this.want(FLAT | PICTURE);
  }

  private frame(lo: Vec3, hi: Vec3) {
    this.lo.set(...lo);
    this.hi.set(...hi);
    this.stress.setSize(this.across);
    this.place();
    this.setSection(this.section);
  }
  /** The model as it was before a tool showed what it would do. */
  endTrial() {
    this.looking = false;
    if (!this.under) return;
    this.settleGlow();
    free(this.model);
    this.pieces = this.under;
    this.under = null;
    const lo = new THREE.Vector3(Infinity, Infinity, Infinity), hi = lo.clone().negate();
    for (const p of this.pieces) { this.model.add(p.mesh, p.line); const b = boxIn(p); lo.min(b.min); hi.max(b.max); }
    if (this.pieces.length) this.frame(lo.toArray(), hi.toArray());
    this.lit = this.hovered = -1;
    this.dress();
  }
  /** Puts parts on show. Those of `old` that have not changed are used again: no flash, and nothing sent to the graphics chip twice. */
  private fill(u32: Uint32Array, f32: Float32Array, at: number, colors: Vec3[], names: number[], old: Piece[], keepLit = false) {
    if (!keepLit || this.glow.size) this.settleGlow();
    this.model.clear();
    const spare = new Map<string, Piece[]>();
    for (const p of old) { const l = spare.get(p.print); if (l) l.push(p); else spare.set(p.print, [p]); }
    this.pieces = [];
    this.lit = -1;
    this.hovered = -1;
    const count = u32[at++];
    for (let p = 0; p < count; p++) {
      const [corners, edges] = [u32[at], u32[at + 1]];
      at += 2;
      const long = corners * 6 + edges * 6, print = printOf(u32.subarray(at, at + corners * 3), u32.subarray(at + corners * 6, at + long), u32.subarray(at + long, at + long + corners / 3 + edges)), same = spare.get(print)?.shift();
      if (same) {
        at += long + corners / 3 + edges;
        same.name = names[p];
        same.title = undefined;
        const c = new THREE.Color().setRGB(colors[p][0] / 255, colors[p][1] / 255, colors[p][2] / 255, THREE.SRGBColorSpace);
        if (!same.mesh.material.vertexColors) same.mesh.material.color.copy(c);
        same.ink.copy(c).multiplyScalar(0.28);
        for (const o of [same.mesh, same.line]) if (!o.matrixAutoUpdate) { o.matrixAutoUpdate = true; o.updateMatrix(); }
        this.model.add(same.mesh, same.line);
        this.pieces.push(same);
        continue;
      }
      // Copies, so that one part kept does not hold on to the whole of an old model.
      const cut = (from: number, n: number) => f32.slice(from, from + n), tail = at + long;
      const made = this.make({ pos: cut(at, corners * 3), nor: cut(at + corners * 3, corners * 3), lines: cut(at + corners * 6, edges * 6), faces: u32.slice(tail, tail + corners / 3), chains: u32.slice(tail + corners / 3, tail + corners / 3 + edges) }, colors[p], names[p], print);
      at = tail + corners / 3 + edges;
      this.model.add(made.mesh, made.line);
      this.pieces.push(made);
    }
    for (const l of spare.values()) for (const p of l) for (const o of [p.mesh, p.line]) { o.geometry.dispose(); o.material.dispose(); }
    this.spread();
    this.dress();
  }
  /** One part ready to be drawn. Apart from `fill`, as what a material calls back would keep all that `fill` read from. */
  private make(at: { pos: Float32Array<ArrayBuffer>; nor: Float32Array<ArrayBuffer>; lines: Float32Array<ArrayBuffer>; faces: Uint32Array; chains: Uint32Array }, color: Vec3, name: number, print: string): Piece {
    const g = new THREE.BufferGeometry();
    g.setAttribute("position", new THREE.BufferAttribute(at.pos, 3));
    g.setAttribute("normal", new THREE.BufferAttribute(at.nor, 3));
    const c = new THREE.Color().setRGB(color[0] / 255, color[1] / 255, color[2] / 255, THREE.SRGBColorSpace);
    const mat = new THREE.MeshStandardMaterial({ color: c, roughness: 0.62, metalness: 0, side: THREE.DoubleSide, shadowSide: THREE.BackSide, clippingPlanes: [this.clip] });
    const grow = { from: { value: 0 }, to: { value: 1e6 } };
    // In the wind tunnel the surface shows the pressure on it. A new piece
    // rises out of the bed with a bright rim.
    mat.onBeforeCompile = (s) => {
      Object.assign(s.uniforms, { rim: grow.from, upto: grow.to, sliced: this.sliced });
      s.vertexShader = s.vertexShader
        .replace("#include <common>", "#include <common>\nvarying vec3 vAt;")
        .replace("#include <begin_vertex>", "#include <begin_vertex>\nvAt = position;");
      s.fragmentShader = s.fragmentShader
        .replace("#include <common>", `#include <common>\nvarying vec3 vAt; uniform float rim; uniform float upto; uniform float sliced;`)
        .replace("#include <color_fragment>", `#include <color_fragment>
          if (vAt.z > upto) discard;`)
        // Behind a cut, the inside of a wall shows as solid, hatched material.
        .replace("#include <dithering_fragment>", `#include <dithering_fragment>
          if (sliced > 0.5 && !gl_FrontFacing) { float h = step(0.72, fract((gl_FragCoord.x + gl_FragCoord.y) / 14.0)); gl_FragColor = vec4(sRGBTransferOETF(vec4(diffuse, 1.0)).rgb * (0.86 - 0.22 * h), opacity); }`)
        .replace("#include <emissivemap_fragment>", `#include <emissivemap_fragment>
          if (rim > 0.0) totalEmissiveRadiance += vec3(1.0, 0.32, 0.12) * 1.6 * smoothstep(rim, 0.0, upto - vAt.z);`);
      this.flow.paint(s);
    };
    const mesh = new THREE.Mesh(g, mat);
    mesh.castShadow = mesh.receiveShadow = true;
    const eg = new THREE.BufferGeometry();
    eg.setAttribute("position", new THREE.BufferAttribute(at.lines, 3));
    const ink = c.clone().multiplyScalar(0.28);
    const line = new THREE.LineSegments(eg, new THREE.LineBasicMaterial({ color: ink.clone(), transparent: true, opacity: 0.75, clippingPlanes: [this.clip] }));
    line.name = "edges";
    return { mesh, line, name, print, faces: at.faces, chains: at.chains, ink, grow };
  }
  /** Shading, hidden parts and the part under the pointer. */
  private dress() {
    const dark = document.documentElement.classList.contains("dark"), covers = this.stress.covers;
    this.covered = covers.join();
    this.pieces.forEach((p, i) => {
      const m = p.mesh.material, on = !this.hidden.has(i) && !covers.includes(i), thin = this.look === "xray" || this.look === "wire";
      p.mesh.visible = on;
      // A chosen part is outlined in the accent colour, whatever the style.
      const picked = this.picked(i);
      p.line.visible = on && (this.look !== "plain" || picked);
      p.mesh.castShadow = !thin;
      if (m.transparent !== thin) { m.transparent = thin; m.needsUpdate = true; }
      m.opacity = this.look === "wire" ? 0.04 : thin ? 0.28 : 1;
      m.depthWrite = !thin;
      p.line.material.opacity = thin ? 0.9 : 0.75;
      if (picked) p.line.material.color.copy(ACCENT);
      else if (this.look === "wire") p.line.material.color.set(dark ? 0xdfe3ee : 0x30343f); else p.line.material.color.copy(p.ink);
      if (picked) p.line.material.opacity = 1;
      this.warm(i);
    });
    this.dirty = true;
  }
  private warm(i: number) { const m = this.pieces[i]?.mesh.material; if (m && !this.glow.has(i)) { m.emissive.copy(ACCENT); m.emissiveIntensity = i === this.lit ? 0.3 : this.picked(i) ? 0.24 : i === this.hovered ? 0.12 : 0; } }
  /** One part as it is when nothing is said about it. */
  private tint(i: number) { this.warm(i); const p = this.pieces[i]; if (p) { p.line.material.color.copy(this.picked(i) ? ACCENT : p.ink); if (this.look === "wire" && !this.picked(i)) this.dress(); } }
  /** The part under the pointer; the others need no look. */
  private hover(i: number) { if (i === this.hovered) return; const was = this.hovered; this.hovered = i; this.warm(was); this.warm(i); this.want(PICTURE); }
  /** The parts the stress view draws in place of these, as last seen. */
  private covered = "";
  setLook(l: Look) { this.look = l; this.dress(); }
  setHidden(list: number[]) { this.hidden = new Set(list); this.dress(); }
  light(i: number) { if (i !== this.lit) { const was = this.lit; this.lit = i; this.warm(was); this.warm(i); this.want(PICTURE); } }
  /** The parts chosen in the view and the list, lit together. */
  choose(list: number[]) { if (this.living) return; if (!list.length || list.length > 1) this.through.forget(); this.chosen = new Set(list); this.dress(); }

  // ---- Handles ----

  /** Shows the handles at `pivot` (model space), or hides them with null. */
  setHandles(kind: Handle | null, pivot: Vec3 | null, snap: boolean) {
    const on = !!kind && !!pivot && this.mode === "design" && !this.living;
    // Taken away in the middle of a drag, by an agent's model or another tab: the drag is over.
    if (!on || kind !== this.handle) this.dragStop();
    this.handle = on ? kind : null;
    this.unpreview();
    this.gizmo.setSpace("world");
    this.gizmo.showX = this.gizmo.showY = true;
    if (!on) { this.gizmo.detach(); this.gizmo.getHelper().visible = false; this.dirty = true; return; }
    this.pivot.set(...pivot!);
    this.apart.set(0, 0, 0);
    this.grip.position.copy(this.pivot).add(this.model.position);
    this.grip.rotation.set(0, 0, 0);
    this.grip.scale.set(1, 1, 1);
    this.grip.updateMatrixWorld();
    this.gizmo.attach(this.grip);
    this.gizmo.setMode(kind === "move" ? "translate" : kind === "turn" ? "rotate" : "scale");
    this.snapStep = snap ? (this.overlay.unit === "in" ? 1.27 : 1) : 0;
    // Moves are caught in `dragged`, which can say on what.
    this.gizmo.setTranslationSnap(null);
    this.gizmo.setRotationSnap(snap ? THREE.MathUtils.degToRad(15) : null);
    this.gizmo.setScaleSnap(snap ? 0.05 : null);
    this.gizmo.getHelper().visible = true;
    this.dirty = true;
  }
  /** An arrow standing on a face, to pull or press it. */
  setPull(at: Vec3 | null, n: Vec3, snap: boolean) {
    if (!at) return this.setHandles(null, null, snap);
    this.setHandles("move", at, snap);
    this.handle = "pull";
    this.grip.quaternion.setFromUnitVectors(new THREE.Vector3(0, 0, 1), new THREE.Vector3(...n).normalize());
    this.grip.updateMatrixWorld();
    this.gizmo.setSpace("local");
    this.gizmo.showX = this.gizmo.showY = false;
    this.dirty = true;
  }
  /** How far the handles have been dragged: mm, degrees, or a scale on each axis. */
  private gripValue(): Vec3 {
    const g = this.grip, from = new THREE.Vector3().setFromMatrixPosition(this.gripFrom);
    if (this.handle === "pull") return [0, 0, Math.round(g.position.clone().sub(from).dot(new THREE.Vector3(0, 0, 1).applyQuaternion(g.quaternion)) * 1000) / 1000];
    if (this.handle === "move") return g.position.clone().sub(from).toArray().map((n) => Math.round(n * 1000) / 1000) as Vec3;
    if (this.handle === "scale") return g.scale.toArray().map((n) => Math.max(0.01, Math.round(n * 1000) / 1000)) as Vec3;
    // The script turns about X, then Y, then Z, which is three.js's "ZYX".
    const e = new THREE.Euler().setFromQuaternion(g.quaternion, "ZYX");
    return [e.x, e.y, e.z].map((n) => Math.round(THREE.MathUtils.radToDeg(n) * 100) / 100) as Vec3;
  }
  /** The chosen pieces follow the handles until the new model is built. */
  private preview() {
    this.grip.updateMatrixWorld();
    // The handles may stand aside of the middle; the part still turns and scales about its own.
    const m = this.grip.matrixWorld.clone().multiply(this.gripFrom.clone().invert()).multiply(new THREE.Matrix4().makeTranslation(this.apart)).premultiply(new THREE.Matrix4().makeTranslation(this.apart.clone().negate()));
    if (this.handle === "pull") return;
    if (this.bitAt >= 0) { this.bit.matrixAutoUpdate = false; this.bit.matrix.copy(m); this.bit.matrixWorldNeedsUpdate = true; this.dirty = true; return; }
    for (const i of this.chosen) for (const o of [this.pieces[i]?.mesh, this.pieces[i]?.line]) if (o) { o.matrixAutoUpdate = false; o.matrix.copy(m); o.matrixWorldNeedsUpdate = true; }
    this.dirty = true;
  }
  /** The handles moved: by whole steps when snapping, or to the number typed. */
  private dragged() {
    const from = new THREE.Vector3().setFromMatrixPosition(this.gripFrom), g = this.grip, step = this.snapStep;
    if (this.typed !== null) this.applyTyped();
    else if (step && this.handle === "pull") {
      const n = new THREE.Vector3(0, 0, 1).applyQuaternion(g.quaternion);
      g.position.copy(from).add(n.multiplyScalar(Math.round(g.position.clone().sub(from).dot(n) / step) * step));
      g.updateMatrixWorld();
    } else if (step && this.handle === "move") this.catchOn(from, step);
    this.preview();
    this.onHandle(this.handle!, this.gripValue(), false);
    this.tellDrag();
  }
  /** What a drag may line up with: the parts that stay where they are. */
  private lookBeside() {
    this.caught = null;
    this.beside = { own: null, others: [] };
    if (this.handle !== "move" || this.bitAt >= 0 || !this.chosen.size) return;
    const lo = new THREE.Vector3(Infinity, Infinity, Infinity), hi = lo.clone().negate();
    this.pieces.forEach((p, i) => {
      if (this.hidden.has(i)) return;
      const b = boxIn(p);
      if (this.chosen.has(i)) { lo.min(b.min); hi.max(b.max); }
      else if (this.beside.others.length < 300) this.beside.others.push({ lo: b.min.toArray(), hi: b.max.toArray(), name: p.title || "the part beside it" });
    });
    this.beside.own = { lo: lo.toArray(), hi: hi.toArray() };
  }
  /** Moves the grip to what is near on each axis being dragged, else to whole steps. */
  private catchOn(from: THREE.Vector3, step: number) {
    const g = this.grip, axes = this.gizmo.axis === "XYZ" ? "XYZ" : this.gizmo.axis ?? "", by = g.position.clone().sub(from), reach = 7 * this.perPixel(g.position);
    this.caught = null;
    for (const k of [0, 1, 2] as const) {
      if (!axes.includes("XYZ"[k])) continue;
      const c = this.beside.own && lineUp(this.beside.own, k, by.toArray(), this.beside.others, reach);
      by.setComponent(k, c ? c.by : toGrid(this.pivot.getComponent(k), by.getComponent(k), step));
      if (c) this.caught = c;
    }
    g.position.copy(from).add(by);
    g.updateMatrixWorld();
  }
  /** Millimetres to a pixel at a place in the view. */
  private perPixel(p: THREE.Vector3) { return (2 * Math.tan((this.camera.fov * Math.PI) / 360) * p.distanceTo(this.camera.position)) / Math.max(1, this.host.clientHeight); }
  /** The handles stand on the part, or at the nearest place that no panel covers. */
  private standBy() {
    if (!this.handle || this.gizmo.dragging) return;
    const w = this.host.clientWidth, h = this.host.clientHeight, at = this.pivot.clone().add(this.model.position), v = at.clone().project(this.camera), r = this.room();
    // Behind the eye, or too far to draw: at the depth of what is looked at.
    if (Math.abs(v.z) > 1) v.z = this.controls.target.clone().project(this.camera).z;
    const p = pin(this.project()(at.toArray()), { ...r, y0: 130, y1: h - 120 }, 90);
    const to = p.off ? new THREE.Vector3((p.at[0] / w) * 2 - 1, 1 - (p.at[1] / h) * 2, v.z).unproject(this.camera) : at;
    this.apart.copy(to).sub(at);
    if (to.distanceToSquared(this.grip.position) < 1e-12) return;
    this.grip.position.copy(to);
    this.grip.updateMatrixWorld();
  }
  private dragOver() { this.typed = null; this.readout.hidden = true; this.caught = null; this.overlay.guide = null; this.want(FLAT); }
  /** Puts back what is being dragged and ends the drag, wherever the pointer is. */
  private dragStop() {
    if (!this.gizmo.dragging) return this.dragOver();
    const was = this.handle;
    // Nothing is told: a drag cut short changes nothing.
    this.handle = null;
    this.gizmo.pointerUp({ button: 0 } as unknown as Parameters<TransformControls["pointerUp"]>[0]);
    this.gizmo.axis = null;
    this.handle = was;
    this.controls.enabled = true;
    this.unpreview();
    this.dragOver();
    this.onDragLost();
  }
  /** A drag ended without a result. */
  onDragLost: () => void = () => {};
  /** One arrow, ring or box of the handles, as 0, 1 or 2; -1 for a plane or all three. */
  private axisOf() { const a = this.gizmo.axis ?? ""; return a.length === 1 ? "XYZ".indexOf(a) : -1; }
  /** Puts the handles where the typed number says, from where the drag started. */
  private applyTyped() {
    const raw = this.typed ?? "", n = Number(raw), k = this.axisOf(), g = this.grip;
    if (!raw || !Number.isFinite(n)) return;
    const from = new THREE.Vector3(), q = new THREE.Quaternion(), s = new THREE.Vector3();
    this.gripFrom.decompose(from, q, s);
    const mm = n * (this.overlay.unit === "in" ? 25.4 : 1);
    if (this.handle === "pull") g.position.copy(from).add(new THREE.Vector3(0, 0, 1).applyQuaternion(g.quaternion).multiplyScalar(mm));
    else if (this.handle === "move" && k >= 0) g.position.copy(from).add(new THREE.Vector3().setComponent(k, mm));
    else if (this.handle === "turn" && k >= 0) g.quaternion.setFromAxisAngle(new THREE.Vector3().setComponent(k, 1), THREE.MathUtils.degToRad(n));
    else if (this.handle === "scale" && (k >= 0 || this.gizmo.axis === "XYZ")) { const f = Math.max(0.01, n / 100); g.scale.set(1, 1, 1); if (k >= 0) g.scale.setComponent(k, f); else g.scale.setScalar(f); }
    g.updateMatrixWorld();
  }
  /** How far the drag has gone, next to the pointer, and what a key would do. */
  private tellDrag() {
    const h = this.handle, v = this.gripValue(), k = this.axisOf(), a = this.gizmo.axis ?? "", u = this.overlay.unit;
    const len = (n: number) => `${n < 0 ? "-" : "+"}${length(Math.abs(n), u)}`, deg = (n: number) => `${+n.toFixed(1)}°`, pct = (n: number) => `${+(n * 100).toFixed(1)}%`;
    const one = k >= 0 || (h === "scale" && a === "XYZ") || h === "pull";
    const now = h === "pull" ? len(v[2]) : h === "move" ? (k >= 0 ? `${a} ${len(v[k])}` : v.map(len).join("  ")) : h === "turn" ? (k >= 0 ? `${a} ${deg(v[k])}` : "Turning") : k >= 0 ? `${a} ${pct(v[k])}` : pct(v[0]);
    const typed = this.typed !== null && one, what = h === "turn" ? "°" : h === "scale" ? "%" : ` ${u}`;
    this.readout.innerHTML = typed
      ? `<b>${a.length === 1 ? `${a} ` : ""}${this.typed || "0"}<i></i>${what}</b><span>Enter keeps it, Esc goes back</span>`
      : `<b>${now}</b><span>${this.caught ? html(this.caught.why) : one ? "Type a number for an exact value" : "Drag one arrow to type a number"}</span>`;
    this.overlay.guide = !typed && this.caught?.line ? (this.caught.line.map((p) => p.map((v, k) => v + this.model.position.getComponent(k))) as [Vec3, Vec3]) : null;
    this.readout.hidden = false;
    // Beside the pointer, on the side that no panel covers.
    const r = this.room(), wide = this.readout.offsetWidth, tall = this.readout.offsetHeight, [x, y] = this.pointer;
    this.readout.style.transform = `translate(${Math.max(r.x0 + 8, x + 18 + wide > r.x1 - 8 ? x - 18 - wide : x + 18)}px, ${y + 18 + tall > r.y1 - 110 ? y - 18 - tall : y + 18}px)`;
    this.want(FLAT);
  }
  /** Ends the drag from the keyboard while the button is still down. */
  private letGo() {
    this.byKey = true;
    this.gizmo.pointerUp({ button: 0 } as unknown as Parameters<TransformControls["pointerUp"]>[0]);
  }
  /** Turns the view as a drag across it would. */
  private spin(dx: number, dy: number) {
    const c = this.controls as unknown as Inner, h = this.renderer.domElement.clientHeight || 1;
    this.hands();
    c._rotateLeft((2 * Math.PI * dx) / h);
    c._rotateUp((2 * Math.PI * dy) / h);
  }
  private unpreview() {
    if (!this.bit.matrixAutoUpdate) { this.bit.matrixAutoUpdate = true; this.bit.matrix.identity(); this.bit.updateMatrix(); }
    for (const p of this.pieces) for (const o of [p.mesh, p.line]) if (!o.matrixAutoUpdate) { o.matrixAutoUpdate = true; o.matrix.identity(); o.updateMatrix(); }
    this.spread();
    this.dirty = true;
  }
  /** Parts that move by themselves: a movement being played, or fans turning. Null stands them as built. */
  setMover(m: Mover | null) { if (this.mover && !m) this.unpreview(); this.mover = m; if (m) this.pose(); this.wake(); }
  private pose() {
    const l = this.mover?.poses();
    if (!l || this.under) return;
    l.forEach((p, i) => {
      if (!p) return;
      this.turn.set(p[3], p[4], p[5], p[6]);
      for (const o of [this.pieces[i]?.mesh, this.pieces[i]?.line]) if (o) { o.matrixAutoUpdate = false; o.matrix.makeRotationFromQuaternion(this.turn).setPosition(p[0], p[1], p[2]); o.matrixWorldNeedsUpdate = true; }
    });
    this.dirty = true;
  }
  /** Pulls the parts apart by `gone`, for looking only. Clicks and measures still speak of the parts where they belong. */
  setExplode(gone: Vec3[]) {
    const on = gone.some((g) => g.some((v) => Math.abs(v) > 1e-6));
    if (!on && !this.gone.length) return;
    this.gone = on ? gone.map((g) => new THREE.Vector3(...g)) : [];
    this.unpreview();
    this.showSpots(this.lights);
    this.drawTrail();
    this.place();
  }
  private spread() {
    if (!this.gone.length || this.under) return;
    this.pieces.forEach((p, i) => { const g = this.gone[i]; if (g) for (const o of [p.mesh, p.line]) { o.matrixAutoUpdate = false; o.matrix.makeTranslation(g); o.matrixWorldNeedsUpdate = true; } });
  }
  get exploded() { return this.gone.length > 0; }
  /** Lines from where parts belong to where they are pulled, and a box around a place to look at. */
  private trail = new THREE.Group();
  private marked = new THREE.Group();
  private drawTrail() {
    free(this.trail);
    const pts: number[] = [];
    this.gone.forEach((g, i) => { const b = this.hidden.has(i) || g.length() < 0.5 ? null : this.boxOf(i); if (b) pts.push(...b.mid, b.mid[0] + g.x, b.mid[1] + g.y, b.mid[2] + g.z); });
    if (pts.length) this.trail.add(this.stroke(new Float32Array(pts), ACCENT, 1.2));
    if (!this.trail.parent) this.model.parent!.add(this.trail, this.marked);
    this.trail.position.copy(this.model.position);
    this.dirty = true;
  }
  /** Goes to a place in the model and draws a box around it; null takes the box away. */
  see(box: [Vec3, Vec3] | null) {
    free(this.marked);
    this.dirty = true;
    if (!box) return;
    const pad = 0.4, a = box[0].map((v) => v - pad), b = box[1].map((v) => v + pad), pts: number[] = [];
    for (let k = 0; k < 3; k++) for (const u of [0, 1]) for (const v of [0, 1]) { const c = [0, 0, 0], d = [0, 0, 0], i = (k + 1) % 3, j = (k + 2) % 3; c[k] = a[k]; d[k] = b[k]; c[i] = d[i] = u ? b[i] : a[i]; c[j] = d[j] = v ? b[j] : a[j]; pts.push(...c, ...d); }
    this.marked.add(this.stroke(new Float32Array(pts), ACCENT, 2.5));
    if (!this.marked.parent) this.model.parent!.add(this.trail, this.marked);
    this.marked.position.copy(this.model.position);
    const mid = new THREE.Vector3(...a.map((v, k) => (v + b[k]) / 2) as Vec3).add(this.model.position), size = Math.max(12, Math.hypot(...a.map((v, k) => b[k] - v)));
    const way = this.camera.position.clone().sub(this.controls.target).normalize();
    this.go({ at: mid.clone().addScaledVector(way, (size * 2.4) / Math.tan((this.camera.fov * Math.PI) / 360) / 2).toArray(), to: mid.toArray() });
  }
  /** The face under a point of the window. */
  faceUnder(x: number, y: number): Spot | null {
    if (document.elementFromPoint(x, y) !== this.renderer.domElement) return null;
    const h = this.hit({ clientX: x, clientY: y } as MouseEvent);
    return h && this.faceAt(h);
  }
  /** Takes a press on a part before the camera does, to drag it as its mates let it. */
  hold: { pull: (i: number, grab: Vec3, to: Vec3, fresh: boolean) => void; drop: () => void } | null = null;
  private watchHold() {
    let on: { of: Piece[]; i: number; grab: Vec3; plane: THREE.Plane; x: number; y: number; moved: boolean } | null = null;
    this.host.addEventListener("pointerdown", (e) => {
      if (!this.hold || this.guest || e.button !== 0 || e.shiftKey || e.target !== this.renderer.domElement || this.measuring) return;
      const h = this.hit(e);
      if (!h) return;
      e.stopPropagation(); e.preventDefault();
      this.controls.enabled = false;
      on = { of: this.solid, i: h.i, grab: (h.own ?? h.p.clone().sub(this.model.position)).toArray() as Vec3, plane: new THREE.Plane().setFromNormalAndCoplanarPoint(this.camera.getWorldDirection(new THREE.Vector3()), h.p), x: e.clientX, y: e.clientY, moved: false };
    }, true);
    addEventListener("pointermove", (e) => {
      if (!on || !this.hold || (!on.moved && Math.hypot(e.clientX - on.x, e.clientY - on.y) < 4)) return;
      const b = this.renderer.domElement.getBoundingClientRect(), to = new THREE.Vector3();
      this.ray.setFromCamera(new THREE.Vector2(((e.clientX - b.left) / b.width) * 2 - 1, 1 - ((e.clientY - b.top) / b.height) * 2), this.camera);
      if (!this.ray.ray.intersectPlane(on.plane, to)) return;
      this.hold.pull(on.i, on.grab, to.sub(this.model.position).toArray() as Vec3, !on.moved);
      on.moved = true;
    }, true);
    const end = () => { if (!on) return; const was = on; on = null; this.controls.enabled = true; if (was.moved) this.hold?.drop(); else if (was.of === this.solid) this.onPick(was.i, false); };
    addEventListener("pointerup", end, { capture: true, signal: this.off.signal });
    addEventListener("pointercancel", end, { capture: true, signal: this.off.signal });
  }
  /** The middle of a piece's box and its size, in model space, or where `back` takes each point of it. */
  boxOf(i: number, back?: (x: number, y: number, z: number) => Vec3): { mid: Vec3; lo: Vec3; hi: Vec3 } | null {
    const g = this.solid[i]?.mesh.geometry;
    if (!g) return null;
    if (back) {
      const l = g.getAttribute("position").array, lo: Vec3 = [Infinity, Infinity, Infinity], hi: Vec3 = [-Infinity, -Infinity, -Infinity];
      for (let j = 0; j < l.length; j += 3) back(l[j], l[j + 1], l[j + 2]).forEach((v, k) => { lo[k] = Math.min(lo[k], v); hi[k] = Math.max(hi[k], v); });
      return { lo, hi, mid: lo.map((v, k) => (v + hi[k]) / 2) as Vec3 };
    }
    if (!g.boundingBox) g.computeBoundingBox();
    const b = g.boundingBox!;
    return { mid: b.getCenter(new THREE.Vector3()).toArray(), lo: b.min.toArray(), hi: b.max.toArray() };
  }

  // ---- Saved views ----

  getCamera(): Camera { return { ...(this.fly?.to ?? this.eye()), flat: this.flat }; }
  goTo(c: Camera) {
    if (c.flat !== this.flat) this.setFlat(c.flat);
    this.go({ at: c.at, to: c.to });
  }
  /** Glides to a view, or is there at once. Any hand on the camera takes it from there. */
  private go(to: Eye, now = false) {
    this.going.round = this.going.over = this.going.zoom = 0;
    if (now || this.still) { this.fly = null; this.stand(to); }
    else { this.fly = { from: this.eye(), to, at: performance.now() }; this.wake(); }
  }
  /** What the middle and right buttons do, for people who come from another program, and the wheel the other way round. */
  setMouse(of: (e: PointerEvent) => "turn" | "slide" | "zoom" | null, backwards: boolean) { this.mouse = of; this.backwards = backwards; }
  private mouse: ((e: PointerEvent) => "turn" | "slide" | "zoom" | null) | null = null;
  private backwards = false;
  setUnit(u: Unit) { this.overlay.unit = u; if (this.snapStep) this.snapStep = u === "in" ? 1.27 : 1; this.dirty = true; }
  /** No perspective: a very long lens from far away. */
  setFlat(on: boolean) {
    const k = Math.tan((this.camera.fov * Math.PI) / 360);
    this.flat = on;
    this.camera.fov = on ? 2 : 32;
    const at = this.controls.target, d = this.camera.position.clone().sub(at).multiplyScalar(k / Math.tan((this.camera.fov * Math.PI) / 360));
    this.fly = null;
    this.stand({ at: at.clone().add(d).toArray(), to: at.toArray() });
  }
  private depth(d: number) {
    // Close up, the rest of the model and the bed are still behind.
    const near = this.flat ? d / 12 : d / 200, far = Math.max(d * (this.flat ? 6 : 40), d + this.across * 6 + 600);
    if (Math.abs(near / this.camera.near - 1) < 0.02 && Math.abs(far / this.camera.far - 1) < 0.02) return;
    this.camera.near = near;
    this.camera.far = far;
    this.camera.updateProjectionMatrix();
    this.want(FLAT | PICTURE);
  }
  setSizes(on: boolean) { this.sizes = on; this.dirty = true; }
  setMeasure(on: boolean) {
    this.measuring = on;
    this.hover(-1);
    this.overlay.points = [];
    this.overlay.aim = null;
    this.point(null);
    this.renderer.domElement.style.cursor = on || this.aim === "place" ? "crosshair" : "";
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

  // ---- Pointing at things ----

  setAim(a: Aim) { this.aim = a; this.overlay.aim = null; this.through.forget(); this.want(FLAT); this.point(null); this.hoverPiece(-1); this.hover(-1); this.renderer.domElement.style.cursor = a === "place" ? "crosshair" : ""; }
  /** Faces and edges that stay lit. */
  private lights: Spot[] = [];
  showSpots(list: Spot[]) { this.lights = list; free(this.spots); for (const s of list) this.spots.add(this.drawSpot(s, 0.55)); this.spots.position.copy(this.model.position); this.dirty = true; }
  private point(s: Spot | null) {
    if ((s?.key ?? "") === this.overKey) return;
    this.overKey = s?.key ?? "";
    free(this.over);
    if (s) this.over.add(this.drawSpot(s, 0.3));
    this.over.position.copy(this.model.position);
    this.want(PICTURE);
  }
  /** One chosen thing lit up for a moment, from the list of what is chosen. */
  lightSpot(s: Spot | null) { this.point(s); }
  private drawSpot(s: Spot, strength: number) { const m = this.sketchSpot(s, strength), g = this.gone[s.part]; if (g) m.position.copy(g); return m; }
  private sketchSpot(s: Spot, strength: number): THREE.Object3D {
    if (s.kind === "edge") return this.stroke(s.pts, ACCENT, strength > 0.5 ? 4 : 3);
    if (s.kind === "corner") {
      const m = new THREE.Points(new THREE.BufferGeometry().setAttribute("position", new THREE.BufferAttribute(s.pts, 3)), new THREE.PointsMaterial({ color: ACCENT, size: strength > 0.5 ? 11 : 8, sizeAttenuation: false, depthTest: false, transparent: true }));
      m.renderOrder = 4;
      return m;
    }
    const g = new THREE.BufferGeometry().setAttribute("position", new THREE.BufferAttribute(s.pts, 3));
    const m = new THREE.Mesh(g, new THREE.MeshBasicMaterial({ color: ACCENT, transparent: true, opacity: strength, side: THREE.DoubleSide, depthWrite: false, polygonOffset: true, polygonOffsetFactor: -2, polygonOffsetUnits: -2, clippingPlanes: [this.clip] }));
    m.renderOrder = 3;
    return m;
  }
  private stroke(pts: Float32Array, color: THREE.Color, wide: number) {
    const g = new LineSegmentsGeometry();
    g.setPositions(pts);
    const m = new LineMaterial({ color, linewidth: wide, transparent: true, depthTest: false });
    m.resolution.set(this.host.clientWidth, this.host.clientHeight);
    const l = new LineSegments2(g, m);
    l.renderOrder = 4;
    return l;
  }

  /** Where each piece of the script is, as the core sent them. */
  setPieces(data: ArrayBuffer | null, parts: number[] = []) {
    this.bits.forEach((b) => b.mesh.geometry.dispose());
    this.bits = [];
    this.showPiece(-1, false);
    if (!data) return;
    const u = new Uint32Array(data), f = new Float32Array(data);
    for (let i = 0, at = 1; i < u[0]; i++) {
      const c = u[at], e = u[at + 1];
      at += 2;
      const g = new THREE.BufferGeometry().setAttribute("position", new THREE.BufferAttribute(f.subarray(at, at + c * 3), 3));
      g.setAttribute("normal", new THREE.BufferAttribute(f.subarray(at + c * 3, at + c * 6), 3));
      at += c * 6;
      this.bits.push({ mesh: new THREE.Mesh(g, new THREE.MeshBasicMaterial({ side: THREE.DoubleSide })), line: f.subarray(at, at + e * 6), part: parts[i] });
      at += e * 7 + c / 3;
    }
  }
  /** One piece, shown through what is around it. A cut is drawn in red. */
  showPiece(i: number, cut: boolean) {
    this.hoverPiece(-1);
    free(this.bit);
    this.bitAt = i;
    const b = this.bits[i], color = cut ? new THREE.Color("#ef4d5a") : ACCENT;
    if (b) {
      const m = new THREE.Mesh(b.mesh.geometry.clone(), new THREE.MeshBasicMaterial({ color, transparent: true, opacity: 0.28, depthWrite: false, depthTest: false }));
      m.renderOrder = 3;
      this.bit.add(m);
      if (b.line.length) this.bit.add(this.stroke(b.line, color, 2));
    }
    this.bit.position.copy(this.model.position);
    this.dirty = true;
  }

  private onPlate(x: number, y: number): Hit | null { const h = this.plate.hit(this.ray, x, y); return h && { ...h, t: h.face, far: 0 }; }
  private hit(e: { clientX: number; clientY: number }): Hit | null {
    const b = this.renderer.domElement.getBoundingClientRect(), x = e.clientX - b.left, y = e.clientY - b.top;
    this.ray.setFromCamera(new THREE.Vector2((x / b.width) * 2 - 1, 1 - (y / b.height) * 2), this.camera);
    this.xy = [x, y];
    if (this.mode === "print" && this.plate.shown) return this.onPlate(x, y);
    if (!this.model.visible) return null;
    let best: Hit | null = null;
    this.cast((i, tree, o, d, m) => {
      const h = tree.first(o, d, (far) => (!best || far < best.far) && this.seenAt(far));
      if (h) best = this.landed(i, h, m, x, y);
    });
    return best;
  }
  /** Not cut away by the section. */
  private seenAt(far: number) { return this.clip.distanceToPoint(this.probe.copy(this.ray.ray.origin).addScaledVector(this.ray.ray.direction, far)) >= 0; }
  private probe = new THREE.Vector3();
  private landed(i: number, h: { t: number; far: number }, m: THREE.Matrix4, x: number, y: number): Hit {
    const p = this.ray.ray.at(h.far, new THREE.Vector3());
    return { p, own: p.clone().applyMatrix4(m.clone().invert()), i, x, y, t: h.t, far: h.far };
  }
  /** The ray, as each part on show sees it from where it was built. */
  private cast(f: (i: number, tree: Tree, o: Vec3, d: Vec3, m: THREE.Matrix4) => void) {
    this.solid.forEach((p, i) => {
      if (this.hidden.has(i)) return;
      const m = this.stands(p, i), back = m.clone().invert(), g = p.mesh.geometry;
      if (!g.boundingSphere) g.computeBoundingSphere();
      const r = this.ray.ray.clone().applyMatrix4(back);
      if (!r.intersectsSphere(g.boundingSphere!)) return;
      p.tree ??= new Tree(g.getAttribute("position").array as Float32Array);
      f(i, p.tree, r.origin.toArray(), r.direction.toArray(), m);
    });
  }
  /** Where a part stands on the screen: as built, or moved for show. */
  private stands(p: Piece, i: number): THREE.Matrix4 {
    if (this.under && !this.guest) return new THREE.Matrix4().makeTranslation(this.model.position.clone().add(this.gone[i] ?? new THREE.Vector3()));
    p.mesh.updateWorldMatrix(true, false);
    return p.mesh.matrixWorld;
  }
  /** Everything of one kind under the pointer, the nearest first: a click with ⌥ goes on to the next. */
  private behind(e: MouseEvent, kind: "part" | "face"): Hit[] {
    const near = this.hit(e), all: Hit[] = [], seen = new Set<string>(), [x, y] = this.xy;
    if (!near || this.mode === "print") return near ? [near] : [];
    this.cast((i, tree, o, d, m) => { for (const h of tree.all(o, d)) if (this.seenAt(h.far)) all.push(this.landed(i, h, m, x, y)); });
    return all.sort((a, b) => a.far - b.far).filter((h) => { const k = kind === "part" ? `${h.i}` : `${h.i}:${this.solid[h.i].faces[h.t]}`; return !seen.has(k) && !!seen.add(k); });
  }
  private xy: [number, number] = [0, 0];

  private faceAt(h: NonNullable<ReturnType<Viewport["hit"]>>): Spot {
    if (this.lastFace?.key === `f${h.i}:${this.solid[h.i].faces[h.t]}` && this.lastFace.flat && this.lastOf === this.solid) return { ...this.lastFace, p: tidy((h.own ?? h.p).toArray()) };
    const s = this.faceOf(h.i, h.t, h.own ?? h.p.clone().sub(this.model.position));
    this.lastOf = this.solid;
    return (this.lastFace = s);
  }
  private lastFace: Spot | null = null;
  private lastOf: Piece[] | null = null;
  /** The face a triangle belongs to; `p` is the place on it that was meant, else the middle of the triangle. */
  private faceOf(i: number, t0: number, p?: THREE.Vector3, all?: number[]): Spot {
    const h = { i, t: t0 }, q = this.solid[h.i], id = q.faces[h.t], from = q.mesh.geometry.getAttribute("position").array as Float32Array, at = q.mesh.geometry.getAttribute("normal").array as Float32Array;
    if (!all) { all = []; for (let t = 0; t < q.faces.length; t++) if (q.faces[t] === id) all.push(t); }
    const pts = new Float32Array(all.length * 9), a = new THREE.Vector3(), b = new THREE.Vector3(), c = new THREE.Vector3();
    let k = 0, flat = true;
    for (const t of all) { pts.set(from.subarray(t * 9, t * 9 + 9), k); k += 9; }
    a.fromArray(from, h.t * 9); b.fromArray(from, h.t * 9 + 3); c.fromArray(from, h.t * 9 + 6);
    const dir = b.clone().sub(a).cross(c.clone().sub(a));
    if (dir.lengthSq() < 1e-12) dir.fromArray(at, h.t * 9);
    dir.normalize();
    // Flat when every corner lies in the plane of the triangle under the pointer.
    for (let i = 0; i < pts.length && flat; i += 3) flat = Math.abs((pts[i] - a.x) * dir.x + (pts[i + 1] - a.y) * dir.y + (pts[i + 2] - a.z) * dir.z) < 0.02;
    p ??= a.clone().add(b).add(c).divideScalar(3);
    return { key: `f${h.i}:${id}`, kind: "face", part: h.i, p: tidy(p.toArray()), n: tidy(dir.toArray(), 5), pts, flat };
  }
  /** The edge nearest the pointer that can be seen: one behind a part is never chosen, and one just beside the pointer is. */
  private edgeAt(h: ReturnType<Viewport["hit"]>): Spot | null {
    const a = new THREE.Vector3(), b = new THREE.Vector3(), on = new THREE.Vector3(), near = new THREE.Vector3();
    const k = Math.tan((this.camera.fov * Math.PI) / 360) * 2 / Math.max(1, this.host.clientHeight), found: { i: number; e: number; p: THREE.Vector3; at: THREE.Vector3; px: number }[] = [];
    this.solid.forEach((q, i) => {
      if (this.hidden.has(i)) return;
      const g = q.line.geometry, l = g.getAttribute("position").array as Float32Array, m = this.stands(q, i), r = this.ray.ray.clone().applyMatrix4(m.clone().invert());
      if (!g.boundingSphere) g.computeBoundingSphere();
      const s = g.boundingSphere!, past = Math.sqrt(r.distanceSqToPoint(s.center)) - s.radius;
      if (past > 14 * k * (r.origin.distanceTo(s.center) + s.radius)) return;
      let best = 14, got: (typeof found)[number] | null = null;
      for (let e = 0; e < q.chains.length; e++) {
        a.fromArray(l, e * 6); b.fromArray(l, e * 6 + 3);
        const d = Math.sqrt(r.distanceSqToSegment(a, b, near, on)), far = near.distanceTo(r.origin), px = d / (k * far);
        if (px >= best || (h && far > h.far + k * far * 30)) continue;
        const at = on.clone().applyMatrix4(m);
        if (this.clip.distanceToPoint(at) < -1e-3) continue;
        // The parts of the edge that turn away from the eye do not count.
        if (px < best - 1 || !got) { if (!this.inSight(at, k)) continue; }
        best = px; got = { i, e, p: on.clone(), at, px };
      }
      if (got) found.push(got);
    });
    const f = found.sort((x, y) => x.px - y.px).find((x) => this.inSight(x.at, k));
    return f ? this.edgeOf(f.i, f.e, f.p) : null;
  }
  /** Nothing stands between the eye and a place on the model. */
  private inSight(at: THREE.Vector3, k: number) {
    const was = this.ray.ray.clone(), o = this.camera.position, d = at.distanceTo(o);
    this.ray.ray.set(o, at.clone().sub(o).divideScalar(d));
    let clear = true;
    this.cast((_, tree, from, dir) => { if (clear && tree.first(from, dir, (far) => far < d - k * d * 3 - 1e-3 && this.seenAt(far))) clear = false; });
    this.ray.ray.copy(was);
    return clear;
  }
  private edgeOf(i: number, e: number, p?: THREE.Vector3, all?: number[]): Spot {
    const q = this.solid[i], a = new THREE.Vector3(), b = new THREE.Vector3(), l = q.line.geometry.getAttribute("position").array as Float32Array, id = q.chains[e], at: number[] = [];
    const put = (j: number) => { for (let m = 0; m < 6; m++) at.push(l[j * 6 + m]); };
    if (all) all.forEach(put); else q.chains.forEach((c, j) => { if (c === id) put(j); });
    a.fromArray(l, e * 6); b.fromArray(l, e * 6 + 3);
    return { key: `e${i}:${id}`, kind: "edge", part: i, p: tidy((p ?? a.clone().add(b).multiplyScalar(0.5)).toArray()), n: tidy(b.clone().sub(a).normalize().toArray(), 5), pts: new Float32Array(at), flat: false };
  }
  /** The corner, middle or centre nearest the pointer. */
  private cornerAt(h: ReturnType<Viewport["hit"]>): Spot | null {
    if (!h) return null;
    const c = this.corner(h);
    if (!c.snapped) return null;
    const p = tidy(new THREE.Vector3(...c.p).applyMatrix4(this.stands(this.solid[h.i], h.i).clone().invert()).toArray());
    return this.cornerOf(h.i, p);
  }
  private cornerOf(i: number, p: Vec3): Spot { return { key: `c${i}:${p.join()}`, kind: "corner", part: i, p, n: [0, 0, 1], pts: new Float32Array(p), flat: false }; }
  /** The way an edge points out of its part, halfway between its two faces: where a handle on it stands. */
  wayOf(s: Spot): Vec3 {
    const q = this.solid[s.part], sum = new THREE.Vector3();
    if (!q) return [0, 0, 1];
    const l = q.mesh.geometry.getAttribute("position").array as Float32Array, at = q.mesh.geometry.getAttribute("normal").array as Float32Array, a = new THREE.Vector3(...s.p), t = new THREE.Triangle(), on = new THREE.Vector3(), near = this.across * 1e-5 + 0.02;
    for (let i = 0; i < l.length; i += 9) {
      if (Math.min(l[i], l[i + 3], l[i + 6]) > a.x + near || Math.max(l[i], l[i + 3], l[i + 6]) < a.x - near || Math.min(l[i + 2], l[i + 5], l[i + 8]) > a.z + near || Math.max(l[i + 2], l[i + 5], l[i + 8]) < a.z - near) continue;
      t.a.fromArray(l, i); t.b.fromArray(l, i + 3); t.c.fromArray(l, i + 6);
      if (t.closestPointToPoint(a, on).distanceTo(a) < near) sum.add(new THREE.Vector3(at[i] + at[i + 3] + at[i + 6], at[i + 1] + at[i + 4] + at[i + 7], at[i + 2] + at[i + 5] + at[i + 8]).normalize());
    }
    return sum.lengthSq() > 1e-6 ? tidy(sum.normalize().toArray(), 5) : [0, 0, 1];
  }
  /** The edges that run around a face. */
  edgesOf(s: Spot): Spot[] {
    const q = this.solid[s.part];
    if (!q || s.kind !== "face") return [];
    const key = (l: Float32Array, i: number) => `${Math.round(l[i] * 500)},${Math.round(l[i + 1] * 500)},${Math.round(l[i + 2] * 500)}`, on = new Set<string>(), l = q.line.geometry.getAttribute("position").array as Float32Array, out: Spot[] = [], had = new Set<number>();
    for (let i = 0; i < s.pts.length; i += 3) on.add(key(s.pts, i));
    q.chains.forEach((c, e) => { if (!had.has(c) && on.has(key(l, e * 6)) && on.has(key(l, e * 6 + 3))) { had.add(c); out.push(this.edgeOf(s.part, e)); } });
    return out;
  }
  /** What a box dragged over the screen holds. From the left it takes what is all inside, from the right what it touches. */
  private pickBox(a: [number, number], b: [number, number], add: boolean) {
    const r = { x0: Math.min(a[0], b[0]), y0: Math.min(a[1], b[1]), x1: Math.max(a[0], b[0]), y1: Math.max(a[1], b[1]) }, whole = b[0] >= a[0], parts: number[] = [], spots: Spot[] = [], most = 400, w = this.host.clientWidth, h = this.host.clientHeight, v = new THREE.Vector3();
    // The pieces of each thing the box holds, found in one pass: a scan for each would take seconds on a large model.
    const held = (ids: Uint32Array, inside: Set<number>) => {
      const by = new Map<number, number[]>();
      for (const id of inside) { if (spots.length + by.size >= most) break; by.set(id, []); }
      ids.forEach((id, k) => by.get(id)?.push(k));
      return by.values();
    };
    this.solid.forEach((q, i) => {
      if (this.hidden.has(i)) return;
      const m = this.stands(q, i).clone().premultiply(this.camera.matrixWorldInverse).premultiply(this.camera.projectionMatrix), n = this.stands(q, i);
      const to = (x: number, y: number, z: number): [number, number] | null => { if (this.clip.distanceToPoint(v.set(x, y, z).applyMatrix4(n)) < -1e-3) return null; v.set(x, y, z).applyMatrix4(m); return v.z > 1 ? null : [((v.x + 1) / 2) * w, ((1 - v.y) / 2) * h]; };
      const mesh = q.mesh.geometry.getAttribute("position").array as Float32Array, lines = q.line.geometry.getAttribute("position").array as Float32Array;
      if (this.aim === "face") for (const l of held(q.faces, boxed(mesh, 3, (t) => q.faces[t], to, r, whole))) spots.push(this.faceOf(i, l[0], undefined, l));
      else if (this.aim === "edge") for (const l of held(q.chains, boxed(lines, 2, (e) => q.chains[e], to, r, whole))) spots.push(this.edgeOf(i, l[0], undefined, l));
      else if (this.aim === "corner") { q.snaps ??= catches(lines, q.chains); for (const c of q.snaps) if (c.kind === "corner" && !c.rim) { const s = to(...c.p); if (!s || s[0] < r.x0 || s[0] > r.x1 || s[1] < r.y0 || s[1] > r.y1) continue; if (spots.length >= most) break; spots.push(this.cornerOf(i, tidy(c.p))); } }
      else if (boxed(mesh, 3, () => 0, to, r, whole).size) parts.push(i);
    });
    this.onBox(parts, spots, add);
  }

  // ---- Planes, axes and colours ----

  /** The script's reference planes and axes, drawn over the model. */
  setRefs(list: { name: string; plane: boolean; p: Vec3; n: Vec3 }[]) {
    this.refs = list;
    free(this.marks);
    const r = Math.max(this.across * 0.42, 6), blue = new THREE.Color("#4a86e8");
    for (const f of list) {
      const s = this.refSpot(f, r);
      if (f.plane) { const m = this.sketchSpot(s, 0.13) as THREE.Mesh; (m.material as THREE.MeshBasicMaterial).color = blue; (m.material as THREE.MeshBasicMaterial).clippingPlanes = null; this.marks.add(m); const c = s.pts, q = [0, 3, 3, 6, 6, 12, 12, 0].flatMap((i) => [c[i], c[i + 1], c[i + 2]]); this.marks.add(this.stroke(new Float32Array(q), blue, 1.5)); }
      else this.marks.add(this.stroke(s.pts, blue, 2));
    }
    this.marks.position.copy(this.model.position);
    this.dirty = true;
  }
  /** Rings where a screw thread is marked rather than modelled; the part hides what is behind it. */
  setThreads(pts: Float32Array) {
    free(this.threads);
    if (pts.length) { const l = this.stroke(pts, new THREE.Color("#4a86e8"), 1.2); (l.material as LineMaterial).depthTest = true; this.threads.add(l); }
    this.threads.position.copy(this.model.position);
    this.scene.add(this.threads);
    this.dirty = true;
  }
  /** A reference as something to choose: a flat face or a straight edge of no part. */
  refSpot(f: { name: string; plane: boolean; p: Vec3; n: Vec3 }, r = Math.max(this.across * 0.42, 6)): Spot {
    const n = new THREE.Vector3(...f.n).normalize(), p = new THREE.Vector3(...f.p);
    if (!f.plane) return { key: `r${f.name}`, kind: "edge", part: -1, p: f.p, n: f.n, flat: false, pts: new Float32Array([...p.clone().addScaledVector(n, -r * 1.3).toArray(), ...p.clone().addScaledVector(n, r * 1.3).toArray()]) };
    const u = (Math.abs(n.z) > 0.9 ? new THREE.Vector3(1, 0, 0) : new THREE.Vector3(0, 0, 1)).cross(n).normalize(), v = n.clone().cross(u), at = (a: number, b: number) => p.clone().addScaledVector(u, a * r).addScaledVector(v, b * r).toArray();
    return { key: `r${f.name}`, kind: "face", part: -1, p: f.p, n: f.n, flat: true, pts: new Float32Array([...at(-1, -1), ...at(1, -1), ...at(1, 1), ...at(-1, -1), ...at(1, 1), ...at(-1, 1)]) };
  }
  /** Colours the surface by a value at every corner of every triangle, from blue at `lo` to red at `hi`; null takes them off. */
  paint(kind: Paint, thick: Float32Array[] | null, lo: number, hi: number, pull: Vec3 = [0, 0, 1]) {
    this.pieces.forEach((p, i) => {
      const g = p.mesh.geometry, m = p.mesh.material, pos = g.getAttribute("position").array as Float32Array, nor = g.getAttribute("normal").array as Float32Array;
      const l = kind === "thickness" ? thick?.[i] : kind === "draft" ? draftOf(nor, pull) : kind === "curve" ? bendOf(pos, nor) : null;
      if (!l) { if (m.vertexColors) { m.vertexColors = false; m.color.copy(p.ink).multiplyScalar(1 / 0.28); g.deleteAttribute("color"); m.needsUpdate = true; } return; }
      const each = l.length * 3 === pos.length ? 1 : 3, c = new Float32Array(pos.length), t = new THREE.Color();
      for (let j = 0; j < pos.length / 3; j++) {
        const v = l[Math.floor(j / each)], k = kind === "draft" ? (v < -0.05 ? 0 : v < lo ? 0.5 : 1) : Math.max(0, Math.min(1, (v - lo) / (hi - lo || 1)));
        t.copy(scaleAt(kind === "curve" ? 1 - k : k)).toArray(c, j * 3);
      }
      g.setAttribute("color", new THREE.BufferAttribute(c, 3));
      m.vertexColors = true;
      m.color.set(0xffffff);
      m.needsUpdate = true;
    });
    this.dirty = true;
  }
  /** Cuts the view by a plane, dropping the side it faces; null goes back to the axes. */
  setSlab(s: { p: Vec3; n: Vec3 } | null) { this.slab = s; this.setSection(this.section); }
  /** The line between the closest points of two chosen things. */
  showGap(g: [Vec3, Vec3] | null) { this.overlay.gap = this.exploded ? null : g; this.dirty = true; }
  /** The pieces whose surface is at a hit, the smallest first. */
  private piecesAt(h: NonNullable<ReturnType<Viewport["hit"]>>): number[] {
    const got: { i: number; size: number }[] = [];
    this.bits.forEach((b, i) => {
      if (b.part !== h.i) return;
      b.mesh.matrixWorld.makeTranslation(this.model.position.clone().add(this.gone[h.i] ?? new THREE.Vector3()));
      if (!this.ray.intersectObject(b.mesh, false).some((x) => Math.abs(x.distance - h.far) < 0.02 + h.far * 2e-5)) return;
      b.mesh.geometry.computeBoundingBox();
      const s = b.mesh.geometry.boundingBox!.getSize(new THREE.Vector3());
      got.push({ i, size: (s.x + 0.1) * (s.y + 0.1) * (s.z + 0.1) });
    });
    return got.sort((a, b) => a.size - b.size || a.i - b.i).map((g) => g.i);
  }
  /** A place to put something: on the model, else on the bed, on whole millimetres. */
  private placeAt(h: ReturnType<Viewport["hit"]>): Place | null {
    if (h) { const f = this.faceAt(h); return { p: f.p.map((v, k) => (Math.abs(f.n[k]) > 0.999 ? v : Math.round(v))) as Vec3, n: f.n, part: h.i }; }
    const p = this.ray.ray.intersectPlane(new THREE.Plane(new THREE.Vector3(0, 0, 1), 0), new THREE.Vector3());
    return p && p.length() < 2000 ? { p: [Math.round(p.x), Math.round(p.y), 0], n: [0, 0, 1], part: -1 } : null;
  }
  /** The nearest corner, middle or centre within reach of the pointer, else the spot itself. */
  private corner(h: { p: THREE.Vector3; i: number; x: number; y: number; line?: THREE.LineSegments }) {
    const to = this.project();
    let best = 12, p: Vec3 = h.p.toArray(), kind = "";
    if (h.line) { // on the bed, where pieces are turned
      const a = h.line.geometry.getAttribute("position"), at = new THREE.Vector3(), step = Math.max(1, Math.floor(a.count / 40000));
      for (let i = 0; i < a.count; i += step) {
        const v = at.fromBufferAttribute(a, i).applyMatrix4(h.line.matrixWorld).toArray() as Vec3, s = to(v), d = Math.hypot(s[0] - h.x, s[1] - h.y);
        if (d < best) { best = d; p = v; kind = "corner"; }
      }
      return { p, snapped: !!kind, kind };
    }
    const q = this.solid[h.i], m = this.stands(q, h.i), o = new THREE.Vector3();
    q.snaps ??= q.chains.length < 60000 ? catches(q.line.geometry.getAttribute("position").array as Float32Array, q.chains) : [];
    for (const c of q.snaps) {
      const v = o.set(...c.p).applyMatrix4(m).toArray() as Vec3, s = to(v), d = Math.hypot(s[0] - h.x, s[1] - h.y) + (c.kind === "corner" ? 0 : 2);
      if (d < best) { best = d; p = v; kind = c.kind; }
    }
    return { p, snapped: !!kind, kind };
  }
  private watchPointer(el: HTMLElement) {
    const { signal } = this.off, late = { capture: true, signal };
    let began: Piece[] = [];
    let down: [number, number] | null = null, wait = 0, onGrip = false, box: [number, number] | null = null, last = { at: 0, x: 0, y: 0 };
    // The pointer was taken away, by another window or the system: what it held goes back.
    addEventListener("pointercancel", () => { if (this.gizmo.dragging) this.dragStop(); boxEnd(false); }, late);
    addEventListener("blur", () => { if (this.gizmo.dragging) this.dragStop(); boxEnd(false); }, { signal });
    // Turning goes about what is under the pointer as it goes down, before the camera hears of it.
    el.addEventListener("pointerdown", (e) => {
      const b = el.getBoundingClientRect();
      if (this.handle && this.gizmo.axis !== null && e.button === 0) return;
      this.take(e.clientX - b.left, e.clientY - b.top, false);
      if (e.button === 0 && !this.onIt) this.about.copy(this.beyond);
    }, true);
    // The handles take the press before the camera does.
    el.addEventListener("pointerdown", (e) => { down = [e.clientX, e.clientY]; began = this.solid; onGrip = !!this.handle && this.gizmo.axis !== null;
      // ⇧ and a drag draws a box around things, in Design.
      if (e.shiftKey && e.button === 0 && !onGrip && this.mode === "design" && !this.guest && !this.measuring && this.aim !== "place" && this.controls.enabled) { box = this.pointer = [e.clientX - this.host.getBoundingClientRect().left, e.clientY - this.host.getBoundingClientRect().top]; this.controls.enabled = false; }
    }, true);
    el.addEventListener("pointerdown", (e) => {
      const way = e.button ? this.mouse?.(e) : null;
      // The camera swaps turning and sliding by itself while ⇧, ⌘ or Control is down.
      if (way) this.controls.mouseButtons[e.button === 1 ? "MIDDLE" : "RIGHT"] = way === "zoom" ? THREE.MOUSE.DOLLY : (way === "turn") !== (e.shiftKey || e.metaKey || e.ctrlKey) ? THREE.MOUSE.ROTATE : THREE.MOUSE.PAN;
      this.controls.zoomSpeed = 1;
    }, true);
    const boxEnd = (keep: boolean, add = false) => {
      if (!box) return;
      const a = box, b = this.pointer, big = Math.hypot(b[0] - a[0], b[1] - a[1]) > 5;
      box = null; this.controls.enabled = true; this.overlay.rect = null; this.want(FLAT);
      if (keep && big && began === this.solid) this.pickBox(a, b, add);
    };
    addEventListener("pointermove", (e) => {
      if (!box) return;
      const r = this.host.getBoundingClientRect();
      this.pointer = [e.clientX - r.left, e.clientY - r.top];
      this.overlay.rect = { x0: box[0], y0: box[1], x1: this.pointer[0], y1: this.pointer[1], touch: this.pointer[0] < box[0] };
      this.want(FLAT);
    }, late);
    addEventListener("pointerup", (e) => boxEnd(true, e.metaKey || e.ctrlKey || e.altKey), late);
    addEventListener("keydown", (e) => { if (box && e.key === "Escape") { e.stopImmediatePropagation(); boxEnd(false); } }, late);
    // A drag ended by Enter or Esc gives the camera back when the button comes up.
    addEventListener("pointerup", () => { if (this.byKey && !this.gizmo.dragging) { this.byKey = false; this.controls.enabled = true; } }, late);
    // While a handle is held: numbers set it exactly, Enter keeps it, Esc puts it back. Other keys wait.
    addEventListener("keydown", (e) => {
      if (!this.gizmo.dragging || !this.handle) return;
      const k = e.key;
      e.preventDefault();
      e.stopImmediatePropagation();
      if (k === "Escape") {
        this.typed = null;
        this.gripFrom.decompose(this.grip.position, this.grip.quaternion, this.grip.scale);
        this.grip.updateMatrixWorld();
        this.preview();
        return this.letGo();
      }
      if (k === "Enter") return this.letGo();
      const t = this.typed ?? "";
      if (k === "Backspace") this.typed = t.slice(0, -1) || null;
      else if (k === "-") this.typed = t.startsWith("-") ? t.slice(1) : `-${t}`;
      else if (/^[\d.,]$/.test(k) && !(/[.,]/.test(k) && t.includes("."))) this.typed = t + (k === "," ? "." : k);
      else return;
      this.dragged();
    }, late);
    // Two fingers on a trackpad turn the view, and slide it with ⇧. A pinch and a mouse wheel zoom.
    let pad = false, padAt = 0;
    this.host.addEventListener("wheel", (e) => {
      this.controls.zoomSpeed = this.backwards && !e.ctrlKey ? -1 : 1;
      if (e.target !== el || e.ctrlKey || !this.controls.enabled) return;
      const w = e as WheelEvent & { wheelDeltaY?: number }, now = performance.now();
      // A trackpad's old wheelDelta is three times its delta; a wheel's is not. One gesture keeps its kind.
      if (now - padAt > 250) pad = w.deltaMode === 0 && (w.deltaX !== 0 || (!!w.wheelDeltaY && Math.abs(w.wheelDeltaY + 3 * w.deltaY) < 1.5));
      padAt = now;
      if (!pad) return;
      e.preventDefault();
      e.stopPropagation();
      const b = el.getBoundingClientRect();
      this.take(e.clientX - b.left, e.clientY - b.top, now - this.aboutAt < 250);
      if (e.shiftKey) { (this.controls as unknown as Inner)._pan(-e.deltaX, -e.deltaY); this.controls.update(); this.want(FLAT | PICTURE); }
      else this.spin(-e.deltaX, -e.deltaY);
    }, { capture: true, passive: false });
    // Safari's pinch comes as a gesture rather than a wheel.
    let pinch = 1;
    const gesture = (e: Event & { scale?: number; clientX?: number; clientY?: number }, start: boolean) => {
      e.preventDefault();
      if (start) { pinch = 1; return; }
      const s = e.scale ?? 1, c = this.controls as unknown as Inner;
      if (!this.controls.enabled || !(s > 0)) return;
      this.hands();
      c._updateZoomParameters(e.clientX ?? 0, e.clientY ?? 0);
      c._dollyIn(pinch / s);
      pinch = s;
    };
    el.addEventListener("gesturestart", (e) => gesture(e, true));
    el.addEventListener("gesturechange", (e) => gesture(e, false));
    el.addEventListener("pointermove", (e) => {
      const b = this.host.getBoundingClientRect();
      this.pointer = [e.clientX - b.left, e.clientY - b.top];
      if (e.buttons) return;
      cancelAnimationFrame(wait);
      wait = requestAnimationFrame(() => {
        const h = this.hit(e), grip = !!this.handle && this.gizmo.axis !== null, aim = this.overlay.aim;
        if (this.guest && !this.measuring) this.hover(h ? h.i : -1);
        else if (this.measuring) {
          // Past the edge of a hole its centre still catches.
          this.overlay.aim = h && this.overlay.points.length < 2 ? this.corner(h) : null;
        } else if (this.facing && this.mode === "stress") {
          this.point(h && this.faceAt(h));
          el.style.cursor = this.overKey ? "pointer" : "";
        } else if (this.mode === "design" && (this.aim === "face" || this.aim === "edge" || this.aim === "corner")) {
          this.point(grip ? null : this.refAt(h) ?? (this.aim === "face" ? h && this.faceAt(h) : this.aim === "edge" ? this.edgeAt(h) : this.cornerAt(h)));
          el.style.cursor = this.overKey || grip ? "pointer" : "";
        } else if (this.mode === "design" && this.aim === "place") {
          const at = this.placeAt(h);
          this.overlay.aim = at && { p: at.p, snapped: true, kind: `${at.p.map((v) => +v.toFixed(1)).join(", ")}` };
        } else if (this.mode === "design" && this.aim === "piece" && this.bits.length) {
          // The piece a click would choose, faintly, rather than the whole part.
          const l = h && !grip ? this.piecesAt(h) : [], i = l.length ? l[(l.indexOf(this.bitAt) + 1) % l.length] : -1;
          el.style.cursor = grip || i >= 0 ? "pointer" : "";
          this.hoverPiece(i);
        } else if (this.mode === "design") {
          const i = h && !grip ? h.i : -1;
          el.style.cursor = grip || i >= 0 ? "pointer" : "";
          this.hover(i);
        } else if (this.mode === "print" && this.plate.shown) el.style.cursor = this.plate.hover(h as unknown as PlateHit | null);
        // A pointer over nothing new draws nothing.
        if (aim !== this.overlay.aim) this.want(FLAT);
      });
    });
    el.addEventListener("pointerleave", () => { this.point(null); this.hoverPiece(-1); if (this.overlay.aim) { this.overlay.aim = null; this.want(FLAT); } this.hover(-1); });
    el.addEventListener("contextmenu", (e) => {
      e.preventDefault();
      // A right-drag moves the camera; only a still right-click opens the menu.
      if (down && Math.hypot(e.clientX - down[0], e.clientY - down[1]) > 4) return;
      const h = this.measuring || this.guest ? null : this.hit(e);
      this.onBit = !!h && this.bitAt >= 0 && this.piecesAt(h).includes(this.bitAt);
      this.onMenu(h ? h.i : -1, e.clientX, e.clientY);
    });
    el.addEventListener("pointerup", (e) => {
      if (!down || e.button !== 0 || onGrip || Math.hypot(e.clientX - down[0], e.clientY - down[1]) > 4) return;
      let h = this.hit(e);
      const o = this.overlay, add = e.shiftKey || e.metaKey || e.ctrlKey;
      // The second click of a double-click frames; it does not let go of what the first chose.
      const now = performance.now(), again = now - last.at < 400 && Math.hypot(e.clientX - last.x, e.clientY - last.y) < 6;
      last = again ? { at: 0, x: 0, y: 0 } : { at: now, x: e.clientX, y: e.clientY };
      if (!this.measuring && this.mode === "print" && this.plate.shown) return this.plate.click(h as unknown as PlateHit | null);
      // What was on show when the button went down is what is meant.
      if (began !== this.solid || (this.guest && !this.measuring)) return;
      if (!this.measuring) {
        if (again && this.aim !== "place") return;
        // Clicked again in one spot, or with ⌥, it goes on to what is behind. Faces need the ⌥: a tool takes a second click to let one go.
        if (h && this.mode === "design" && (this.aim === "part" ? !add || e.altKey : this.aim === "face" && e.altKey)) {
          const l = this.behind(e, this.aim as "part" | "face"), n = this.through.pick(e.clientX, e.clientY, l.map((x) => (this.aim === "part" ? `${x.i}` : `${x.i}:${this.solid[x.i].faces[x.t]}`)), e.altKey);
          h = l[n] ?? h;
        }
        if (this.facing && this.mode === "stress") { if (h) this.facing(this.faceAt(h)); return; }
        if (this.mode === "design") {
          const ref = this.refAt(h);
          if (ref && !e.altKey) return this.onSpot(ref, add);
          if (this.aim === "face") return this.onSpot(h && this.faceAt(h), add);
          if (this.aim === "edge") return this.onSpot(this.edgeAt(h), add);
          if (this.aim === "corner") return this.onSpot(this.cornerAt(h), add);
          if (this.aim === "piece") return this.onPiece(h ? this.piecesAt(h) : [], h ? h.i : -1);
          if (this.aim === "place") { const at = this.placeAt(h); if (at) this.onPlace(at); return; }
        }
        return this.onPick(h ? h.i : -1, add);
      }
      if (!h) return;
      const p = this.corner(h).p;
      o.points = o.points.length >= 2 ? [p] : [...o.points, p];
      o.aim = null;
      this.dirty = true;
    });
    // A double-click frames the part under it, or everything from empty space, and keeps the angle.
    el.addEventListener("dblclick", (e) => { if (this.measuring || this.aim === "place") return; const h = this.hit(e); this.fit(h && this.mode !== "print" ? h.i : -1); });
  }
  /** The last right-click was on the chosen piece. */
  onBit = false;
  /** One step back in what the view itself holds: the point being measured from. False when there is none. */
  back() { if (!this.measuring || !this.overlay.points.length) return false; this.overlay.points = []; this.want(FLAT); return true; }
  /** A reference plane or axis under the pointer, when nothing of the model is in front of it. */
  private refAt(h: ReturnType<Viewport["hit"]>): Spot | null {
    if (!this.refs.length || (this.aim !== "face" && this.aim !== "edge")) return null;
    const r = this.ray.ray, k = Math.tan((this.camera.fov * Math.PI) / 360) * 2 / Math.max(1, this.host.clientHeight);
    for (const f of this.refs) {
      if (f.plane !== (this.aim === "face")) continue;
      const s = this.refSpot(f), at = (i: number) => new THREE.Vector3().fromArray(s.pts, i * 3).add(this.model.position), on = new THREE.Vector3();
      if (!f.plane) { const near = new THREE.Vector3(); if (Math.sqrt(r.distanceSqToSegment(at(0), at(1), near, on)) / (k * near.distanceTo(r.origin)) < 8) return s; continue; }
      const p = r.intersectTriangle(at(0), at(1), at(2), false, on) ?? r.intersectTriangle(at(3), at(4), at(5), false, on);
      if (p && (!h || p.distanceTo(r.origin) < h.far - 1e-3)) return s;
    }
    return null;
  }
  private project() {
    const w = this.host.clientWidth, h = this.host.clientHeight, v = new THREE.Vector3();
    // A place behind the eye comes out mirrored: turned back and far off, it is on the side where it is.
    return (p: Vec3): [number, number] => { v.set(...p).project(this.camera); const k = v.z > 1 ? -1e3 : 1; return [((v.x * k + 1) / 2) * w, ((1 - v.y * k) / 2) * h]; };
  }
  private drawOver() {
    this.camera.updateMatrixWorld();
    const m = this.camera.matrixWorldInverse, v = new THREE.Vector3(), [lo, hi] = this.span();
    const real = this.sizes && this.mode !== "flow" && (this.model.visible || this.plate.group.visible) && this.pieces.length;
    this.overlay.box = real ? [lo.toArray(), hi.toArray()] : null;
    this.overlay.tags = this.marks.visible ? this.refs.map((f) => { const s = this.refSpot(f); return { text: f.name, p: [0, 1, 2].map((k) => (f.plane ? s.pts[6 + k] : s.pts[3 + k]) + this.model.position.getComponent(k)) as Vec3 }; }) : [];
    this.overlay.tags.push(...this.diff.tags());
    for (const [i, g] of this.glow) if (g.tag) { const b = boxIn(this.pieces[i]); this.overlay.tags.push({ text: g.tag, p: [(b.min.x + b.max.x) / 2 + this.model.position.x, (b.min.y + b.max.y) / 2 + this.model.position.y, b.max.z + this.model.position.z] }); }
    this.overlay.draw(this.project(), this.host.clientWidth - this.inset.right, this.host.clientHeight, (d) => v.set(...d).transformDirection(m).toArray(), this.inset.left);
  }

  setMode(mode: Mode) {
    const was = stageOf(this.mode), now = stageOf(mode);
    if (was !== now) this.kept[was] = { cam: this.getCamera(), across: this.across };
    this.dragStop();
    this.mode = mode;
    if (mode !== "design") { this.setHandles(null, null, false); this.point(null); }
    this.over.visible = mode === "design" || mode === "stress";
    this.marks.visible = this.spots.visible = this.bit.visible = this.bitOver.visible = mode === "design";
    this.threads.visible = mode === "design";
    this.diff.group.visible = mode === "design";
    this.overlay.points = [];
    this.hover(-1);
    this.place();
    // The tabs that look at the model share one camera. Print and Airflow have their own, found again as they were left.
    if (was === now) return;
    const k = this.kept[now];
    if (k && Math.abs(k.across / this.across - 1) < 0.25) this.goTo(k.cam); else this.fit();
  }

  /** The corners of what is on show, where it stands. */
  private span(): [THREE.Vector3, THREE.Vector3] {
    if (this.mode === "print" && this.plate.shown) return [this.plate.lo.clone(), this.plate.hi.clone()];
    const o = this.model.position, lo = this.lo.clone(), hi = this.hi.clone();
    // Pulled apart, it takes more room.
    this.gone.forEach((g, i) => { const b = this.boxOf(i); if (b) { lo.min(new THREE.Vector3(...b.lo).add(g)); hi.max(new THREE.Vector3(...b.hi).add(g)); } });
    return [lo.add(o), hi.add(o)];
  }
  /** The pieces laid out for printing, or none. Frames them when they are new. */
  setPlate(data: ArrayBuffer | null, spots: Laid[], bed: Vec3) {
    const had = this.plate.shown, was = this.plate.lo.distanceTo(this.plate.hi);
    this.plate.set(data, spots, bed);
    this.place();
    this.setSection(this.section);
    const now = this.plate.lo.distanceTo(this.plate.hi);
    if (this.mode === "print" && this.plate.shown && (!had || Math.abs(now - was) > was * 0.25)) this.fit();
  }

  /** The pieces rather than their layers, to turn them or see a problem. */
  showPieces(on: boolean) { if (on !== this.plate.front) { this.plate.front = on; this.place(); } }

  private place() {
    const print = this.mode === "print", flow = this.mode === "flow";
    // On the print bed the model stands where it will be printed.
    this.model.position.set(print ? -(this.lo.x + this.hi.x) / 2 : 0, print ? -(this.lo.y + this.hi.y) / 2 : 0, print ? -this.lo.z : 0);
    this.model.visible = !(print && (this.paths || this.plate.shown));
    this.plate.group.visible = print && (!this.paths || this.plate.front);
    if (this.paths) this.paths.visible = print && !this.plate.front;
    this.air.visible = flow;
    this.bed.visible = !flow || !this.flow.field;
    this.bed.position.z = print ? 0 : Math.min(0, this.lo.z);
    this.flow.show(flow);
    this.stress.show(this.mode === "stress");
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
    if (this.slab) {
      const n = new THREE.Vector3(...this.slab.n).normalize().negate();
      this.sliced.value = 1;
      this.clip.normal.copy(n);
      this.clip.constant = -n.dot(new THREE.Vector3(...this.slab.p).add(this.model.position));
      this.dirty = true;
      return;
    }
    this.sliced.value = k < 0.999 ? 1 : 0;
    this.cutAxis = axis;
    const [a, b] = this.span(), lo = a[axis], hi = b[axis];
    // From the front, from the left, and from above: what is nearest goes.
    const n = { x: [1, 0, 0], y: [0, 1, 0], z: [0, 0, -1] }[axis] as Vec3;
    this.clip.normal.set(...n);
    this.clip.constant = k >= 0.999 ? 1e6 : axis === "z" ? lo + (hi - lo) * k : -(lo + (hi - lo) * (1 - k));
    this.dirty = true;
  }

  /** Look along a direction: a face, an edge or a corner of the view cube. */
  /** Everything, or one part, filling the view from where the camera looks now. */
  fit(piece = -1, slack = 1.12) { const e = this.fly?.to ?? this.eye(); this.view(e.at.map((v, k) => v - e.to[k]) as Vec3, false, piece, slack); }
  /** The piece a click would choose, drawn faintly; -1 for none. */
  private hoverPiece(i: number) {
    if (i === this.bitHover) return;
    this.bitHover = i;
    free(this.bitOver);
    const b = this.bits[i];
    if (b && i !== this.bitAt) {
      const m = new THREE.Mesh(b.mesh.geometry.clone(), new THREE.MeshBasicMaterial({ color: ACCENT, transparent: true, opacity: 0.12, depthWrite: false, depthTest: false }));
      m.renderOrder = 3;
      this.bitOver.add(m);
      if (b.line.length) this.bitOver.add(this.stroke(b.line, ACCENT, 1.5));
    }
    this.bitOver.position.copy(this.model.position);
    this.want(PICTURE);
  }
  private look3(d: Vec3) { this.view(d, false, this.chosen.size === 1 ? [...this.chosen][0] : -1); }
  view(from: From | Vec3, now = false, piece = -1, slack = 1.12) {
    const only = this.solid[piece]?.mesh.geometry;
    only?.computeBoundingBox();
    const o = this.model.position, [lo, hi] = only ? [only.boundingBox!.min.clone().add(o), only.boundingBox!.max.clone().add(o)] : this.span();
    const mid = lo.clone().add(hi).multiplyScalar(0.5);
    let r = Math.max(lo.distanceTo(hi) / 2, 4);
    if (this.mode === "flow") r *= 1.55;
    if (this.mode === "print" && !only) r = Math.max(r, this.bedSize[0] * 0.36);
    const w = this.host.clientWidth, h = this.host.clientHeight;
    const free = Math.max(0.35, (w - this.inset.left - this.inset.right) / Math.max(w, 1));
    const half = Math.tan((this.camera.fov * Math.PI) / 360);
    const d = (r * slack) / Math.min(half, half * (w / Math.max(h, 1)) * free);
    const dir = typeof from !== "string" ? (from[0] || from[1] ? from : [0, -0.0001, from[2]])
      : { iso: [-0.62, -1, 0.62], front: [0, -1, 0.0001], back: [0, 1, 0.0001], left: [-1, 0, 0.0001], right: [1, 0, 0.0001], top: [0, -0.0001, 1], bottom: [0, -0.0001, -1] }[from];
    const to = mid.clone().add(new THREE.Vector3(...(dir as Vec3)).normalize().multiplyScalar(d));
    this.go({ at: to.toArray(), to: mid.toArray() }, now);
  }

  // ---- Printing ----

  /** Where each sliced layer ends, mm above the bed. */
  heights: number[] = [];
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
    this.heights = [...z];
    const tops = new Float32Array(segs * 3);
    for (let l = 0, i = 0; l < layers; l++) for (; i < this.pathEnds[l]; i++) { tops[i * 3] = z[l]; tops[i * 3 + 1] = l; tops[i * 3 + 2] = l ? z[l] - z[l - 1] : z[0]; }
    const box = new THREE.BoxGeometry(1, 1, 1);
    const g = new THREE.InstancedBufferGeometry();
    g.index = box.index;
    g.setAttribute("position", box.getAttribute("position"));
    g.setAttribute("normal", box.getAttribute("normal"));
    const ib = new THREE.InstancedInterleavedBuffer(seg, 5);
    g.setAttribute("ends", new THREE.InterleavedBufferAttribute(ib, 4, 0));
    g.setAttribute("kind", new THREE.InterleavedBufferAttribute(ib, 1, 4));
    g.setAttribute("top", new THREE.InstancedBufferAttribute(tops, 3));
    g.instanceCount = segs;
    const mat = new THREE.ShaderMaterial({
      uniforms: {
        width: { value: width }, last: { value: layers - 1 },
        colors: { value: PATH_COLORS.map((c) => new THREE.Color(c).convertLinearToSRGB()) },
      },
      vertexShader: `attribute vec4 ends; attribute float kind; attribute vec3 top; uniform float width; uniform float last; uniform vec3 colors[13];
        varying vec3 c; varying vec3 n;
        void main() {
          vec2 d = ends.zw - ends.xy; float l = max(length(d), 1e-4); d /= l; vec2 s = vec2(-d.y, d.x);
          vec2 p = mix(ends.xy, ends.zw, position.x + 0.5) + d * position.x * width * 0.9 + s * position.y * width * 0.94;
          n = normalize(vec3(d * normal.x + s * normal.y, normal.z));
          c = colors[int(mod(kind, 16.0) + 0.5)] * (top.y > last - 0.5 ? 1.0 : 0.82);
          gl_Position = projectionMatrix * modelViewMatrix * vec4(p, top.x + (position.z - 0.5) * top.z, 1.0);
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

  // ---- Stress: drawn by stressview.ts ----

  /** An answer of the core about these parts, or none. */
  setStress(data: ArrayBuffer | null, told: Told | null = null) {
    const get = (g: THREE.BufferGeometry, name: string) => g.getAttribute(name).array as Float32Array;
    this.stress.setField(data, told, (told?.parts ?? []).flatMap((i) => { const p = this.pieces[i]; return p ? [{ pos: get(p.mesh.geometry, "position"), normal: get(p.mesh.geometry, "normal"), edges: get(p.line.geometry, "position"), ink: p.ink }] : []; }));
  }
  /** Faces light up under the pointer and a click hands one over, until this is called with null. */
  chooseFace(f: ((s: Spot) => void) | null) {
    this.facing = f;
    if (!f) this.point(null);
    this.renderer.domElement.style.cursor = "";
  }
  /** The length across the whole model, mm. */
  get across() { return this.lo.distanceTo(this.hi); }

  // ---- Airflow: drawn by flowview.ts ----

  setField(data: ArrayBuffer | null, direction = "+x") { this.flow.setField(data, direction); this.place(); }
  setStreams(data: ArrayBuffer | null) { this.flow.setLines(data); }
  /** Where the slice stands across the model: 0.5 is the middle. */
  setPlane(k: number) { flowStore.look({ at: k }); }
  setFlags(f: { streams: boolean; plane: boolean; pressure: boolean }) {
    const l = flowStore.get().look;
    flowStore.look({ lines: f.streams ? (l.lines === "off" ? "tubes" : l.lines) : "off", slice: f.plane ? (l.slice === "off" ? "speed" : l.slice) : "off", skin: f.pressure });
  }
}

const SCALE = ["#d43d2a", "#f09a3e", "#f2df72", "#66bd8a", "#3f7fd6"].map((c) => new THREE.Color(c));
/** From red at 0 to blue at 1. */
function scaleAt(k: number): THREE.Color { const x = Math.max(0, Math.min(1, k)) * (SCALE.length - 1), i = Math.min(SCALE.length - 2, Math.floor(x)); return new THREE.Color().lerpColors(SCALE[i], SCALE[i + 1], x - i); }
/** Without the last digits a 32-bit number makes up. */
const tidy = (v: number[], digits = 3) => v.map((n) => +n.toFixed(digits) + 0) as Vec3;
const boxIn = (p: Piece) => { const g = p.mesh.geometry; if (!g.boundingBox) g.computeBoundingBox(); return g.boundingBox!; };
function free(g: THREE.Group) {
  for (const o of [...g.children]) {
    const m = o as THREE.Mesh;
    m.geometry?.dispose();
    (m.material as THREE.Material | undefined)?.dispose();
    g.remove(o);
  }
}
