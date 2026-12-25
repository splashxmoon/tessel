/**
 * Development only: takes the pictures in this folder, with the app's own view, so they always look like the app.
 * Open the dev page with #light&pictures=ui/src/guide/pictures (or &pictures=...,HOLE for one); the title of the page says when it is done.
 * A picture has no background, so one does for light and dark.
 */
import { bin, call, type ModelInfo } from "@/lib/api";
import type { Viewport } from "@/lib/viewport";

const at = (a: number, b: number, c: number) => `[${a}, ${b}, ${c}]`;
const BLOCK = 'part("a", box(44, 30, 16), "#5b8def");', a = (s: string) => `part("a", ${s}, "#5b8def");`, b = (s: string) => `part("b", ${s}, "#ef6a47");`;
const POST = `box(30, 30, 8) + cylinder(8, 24)`, SMALL = "box(14, 14, 14)";
/** Before and after, by the id of the tool. */
export const TOOLS: Record<string, [string | null, string]> = {
  BOX: [null, a("box(40, 30, 20)")], CYLINDER: [null, a("cylinder(15, 26)")], SPHERE: [null, a("sphere(16).move(0, 0, 16)")], CONE: [null, a("cone(16, 5, 28)")], TORUS: [null, a("torus(16, 5).move(0, 0, 5)")], TUBE: [null, a("tube(16, 11, 26)")], WEDGE: [null, a("wedge(40, 26, 22)")], PYRAMID: [null, a("pyramid(4, 20, 26)")], TEXT: [null, a('text("Ab", 22).extrude(6).rotate(90, 0, 0)')], SPRING: [null, a("spring(12, 2, 7, 4)")],
  SKETCH: [a("(path([-20, -14]).line([20, -14]).line([20, 2]).arc([-4, 14], 24).line([-20, 14]).close()).extrude(0.6)"), a("(path([-20, -14]).line([20, -14]).line([20, 2]).arc([-4, 14], 24).line([-20, 14]).close()).extrude(16)")],
  PRESSPULL: [BLOCK, a("box(44, 30, 16).push_face([0, 0, 16], [0, 0, 1], 12)")], FILLET: [BLOCK, a(`box(44, 30, 16).round_edges("top", 5)`)], CHAMFER: [BLOCK, a(`box(44, 30, 16).bevel_edges("top", 4)`)],
  HOLE: [BLOCK, a("box(44, 30, 16).hole([0, 0, 16], [0, 0, 1], 14)")], SHELL: [BLOCK, a("box(44, 30, 16).shell(3, [0, 0, 16], [0, 0, 1])")], MOVEFACE: [BLOCK, a(`box(44, 30, 16).move_face(${at(22, 0, 8)}, [1, 0, 0], [12, 0, 8])`)],
  DRAFT: [BLOCK, a("box(44, 30, 16).draft([[[22, 0, 8], [1, 0, 0]], [[0, -15, 8], [0, -1, 0]], [[-22, 0, 8], [-1, 0, 0]], [[0, 15, 8], [0, 1, 0]]], [0, 0, 0], [0, 0, 1], 18)")],
  RIB: [a("box(40, 24, 4) + box(4, 24, 30).move(-18, 0, 0)"), a("box(40, 24, 4) + box(4, 24, 30).move(-18, 0, 0) + wedge(30, 4, 24).move(-1, 0, 4)")],
  SLICE: [BLOCK, a("box(24, 30, 16).move(-14, 0, 0)") + b("box(18, 30, 16).move(13, 0, 0)")],
  UNION: [a("box(26, 26, 14).move(-6, 0, 0)") + b("cylinder(10, 26).move(10, 0, 0)"), a("box(26, 26, 14).move(-6, 0, 0) + cylinder(10, 26).move(10, 0, 0)")],
  SUBTRACT: [a("box(26, 26, 14).move(-6, 0, 0)") + b("cylinder(10, 26).move(10, 0, 0)"), a("box(26, 26, 14).move(-6, 0, 0) - cylinder(10, 26).move(10, 0, 0)")],
  INTERSECT: [a("box(26, 26, 14).move(-6, 0, 0)") + b("cylinder(10, 26).move(10, 0, 0)"), a("box(26, 26, 14).move(-6, 0, 0) & cylinder(10, 26).move(10, 0, 0)")],
  MATE: [a("box(30, 30, 10).move(-12, 0, 0)") + b("cylinder(8, 14).move(22, 0, 0)"), a("box(30, 30, 10)") + b("cylinder(8, 14).move(0, 0, 10)")],
  MOVE: [a(`${SMALL}.move(-14, 0, 0)`), a(`${SMALL}.move(16, 0, 0)`)], ROTATE: [a("box(36, 14, 10)"), a("box(36, 14, 10).rotate(0, 0, 50)")], SCALE: [a(SMALL), a("box(28, 28, 28)")],
  COPY: [a(`${SMALL}.move(-14, 0, 0)`), a(`${SMALL}.move(-14, 0, 0)`) + a(`${SMALL}.move(14, 0, 0)`).replace('"a"', '"c"')],
  MIRROR: [a("wedge(18, 18, 18).mirror_x().move(-14, 0, 0)"), a("wedge(18, 18, 18).mirror_x().move(-14, 0, 0)") + b("wedge(18, 18, 18).move(14, 0, 0)")],
  ARRAY: [a("cylinder(5, 10).move(-15, -8, 0)"), a("cylinder(5, 10).grid(3, 2, 15, 16)")], ARRAYPOLAR: [a("cylinder(4, 10).move(16, 0, 0)"), a("cylinder(4, 10).move(16, 0, 0).around(6)")],
  ARRAYPATH: [a("box(44, 30, 4)") + b("cylinder(2.5, 12).move(-19, -12, 4)"), a("box(44, 30, 4)") + b("cylinder(2.5, 12).move(-19, -12, 4).repeat(5, 9.5, 0, 0)")],
  ALIGN: [a("box(12, 12, 10).move(-16, -8, 0)") + b("box(12, 12, 20).move(0, 6, 0)"), a("box(12, 12, 10).move(-10, 0, 0)") + b("box(12, 12, 20).move(8, 0, 0)")],
  DISTRIBUTE: [a("box(8, 20, 12).move(-20, 0, 0) + box(8, 20, 12).move(-8, 0, 0) + box(8, 20, 12).move(20, 0, 0)"), a("box(8, 20, 12).repeat(3, 20, 0, 0).move(-20, 0, 0)")],
  DROP: [a("box(24, 20, 10).rotate(0, 25, 0).move(0, 0, 14)"), a("box(24, 20, 10)")], SECTION: [a(`${POST} - cylinder(5, 60).move(0, 0, -1)`), a(`(${POST} - cylinder(5, 60).move(0, 0, -1)) - box(60, 40, 60).move(0, -20, -1)`)],
  EXPLODE: [a("box(26, 26, 8)") + b("box(26, 26, 8).move(0, 0, 8)"), a("box(26, 26, 8)") + b("box(26, 26, 8).move(0, 0, 24)")],
};
const wait = (ms: number) => new Promise((r) => setTimeout(r, ms));
const slug = (s: string) => s.toLowerCase().replace(/\W+/g, "-");

/** `beside` is framed too, so that a before and its after are seen from the same place. */
async function shot(view: Viewport, script: string, w: number, h: number, beside = script): Promise<HTMLImageElement> {
  const o = await call<ModelInfo>("try", { script: beside }), m = await call<ModelInfo>("try", { script }), pick = (f: typeof Math.min, a: number[], b: number[]) => a.map((v, i) => f(v, b[i])) as [number, number, number];
  view.setModel(await bin("try"), m.parts.map((p) => p.color), pick(Math.min, m.min, o.min), pick(Math.max, m.max, o.max), true);
  view.view("iso");
  await wait(1300);
  // The picture is lower than the window, so a little further away.
  const c = view.getCamera(), out = w > 150 ? 1.3 : 1;
  if (out > 1) { view.goTo({ ...c, at: c.at.map((v, i) => c.to[i] + (v - c.to[i]) * out) as typeof c.at }); await wait(1100); }
  const i = new Image();
  i.src = view.snap(w, h);
  await i.decode();
  return i;
}
async function write(c: HTMLCanvasElement, to: string) {
  await call("save", { path: to, kind: "bytes", text: atob(c.toDataURL("image/webp", 0.86).split(",")[1]) });
}
export async function make(folder: string, only: string | null) {
  const view = (window as unknown as { tessel: { view: Viewport } }).tessel.view, bad: string[] = [];
  view.setGrid(false);
  const s = await call<{ examples: { name: string; script: string }[] }>("start"), todo: [string, () => Promise<void>][] = [
    ...s.examples.map((x): [string, () => Promise<void>] => [slug(x.name), async () => {
      const i = await shot(view, x.script, 180, 120), c = Object.assign(document.createElement("canvas"), { width: 360, height: 240 });
      c.getContext("2d")!.drawImage(i, 0, 0, 360, 240);
      await write(c, `${folder}/${slug(x.name)}.webp`);
    }]),
    ...Object.entries(TOOLS).map(([id, [from, to]]): [string, () => Promise<void>] => [id, async () => {
      const c = Object.assign(document.createElement("canvas"), { width: from ? 440 : 200, height: 150 }), g = c.getContext("2d")!;
      if (from) {
        g.drawImage(await shot(view, from, 100, 75, to), 0, 0, 200, 150);
        g.strokeStyle = "#8a8a94"; g.lineWidth = 4; g.lineCap = g.lineJoin = "round";
        g.beginPath(); g.moveTo(206, 80); g.lineTo(234, 80); g.moveTo(224, 70); g.lineTo(234, 80); g.lineTo(224, 90); g.stroke();
      }
      g.drawImage(await shot(view, to, 100, 75, from ?? to), from ? 240 : 0, 0, 200, 150);
      await write(c, `${folder}/tool-${id.toLowerCase()}.webp`);
    }]),
  ];
  for (const [n, f] of todo) if (!only || only.split("+").includes(n)) { document.title = `Taking ${n}`; try { await f(); } catch (e) { bad.push(`${n}: ${String(e)}`); } }
  document.title = bad.length ? `Failed ${bad.join(" | ")}` : "Pictures done";
  await call("save", { path: `${folder}/done.txt`, kind: "text", text: document.title });
}
