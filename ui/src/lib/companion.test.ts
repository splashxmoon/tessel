/** What becomes of a suggestion, and the card a person decides on, drawn to text. */
import assert from "node:assert/strict";
import { after, test } from "node:test";
import { fileURLToPath } from "node:url";
import { createElement, type ComponentType } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { createServer } from "vite";
import { belongs, chosen, follow, kept, NOTHING, read, taking, type Offer } from "./suggest.ts";

const BASE = `let width = param("width", 40.0, 10.0, 120.0);
let height = param("height", 10.0, 2.0, 80.0);
let hole = param("hole", 6.0, 0.0, 20.0);
part("plate", box(width, 30, height) - cylinder(hole / 2, 100));
`;
const wide = (s: string, w: string) => s.replace("40.0", w), tall = (s: string, h: string) => s.replace(`"height", 10.0`, `"height", ${h}`);
const offer = (script: string, more: Partial<Offer> = {}): Offer => ({ rev: 1, base: BASE, script, doc: "d1", name: "plate", level: "suggest", state: "open", skip: [], asked: "Wider", whole: true, ...more });

test("a suggestion belongs to the document it was made for, or to one that starts out the same", () => {
  const o = offer(wide(BASE, "60.0"));
  assert.ok(belongs(o, "d1", "something else"));
  assert.ok(belongs(o, "d2", BASE));
  assert.ok(!belongs(o, "d2", "box(1, 1, 1);"));
  // One without a mark is not everybody's.
  assert.ok(!belongs({ ...o, doc: "" }, "", "box(1, 1, 1);"));
});

test("left out, changed first, or taken over one's own", () => {
  const o = offer(tall(wide(BASE, "60.0"), "20.0")), r = read(o.base, BASE, o.script), [w, h] = r.changes;
  assert.equal(chosen(o, BASE, r, NOTHING), o.script);
  assert.equal(chosen(o, BASE, r, { ...NOTHING, skip: [w.id] }), tall(BASE, "20.0"));
  const tuned = { ...NOTHING, skip: [h.id], tune: { [w.values[0].id]: 55 } };
  assert.equal(chosen(o, BASE, r, tuned), wide(BASE, "55.0"));
  assert.equal(kept(r, tuned), "Kept 1 of 2 suggested changes, with width 55 instead of 60. Left out: height 10 → 20.");
  assert.equal(kept(r, NOTHING), "Kept the suggestion.");
  // The person made it 50 meanwhile: theirs stays until they say otherwise.
  const mine = wide(BASE, "50.0"), c = read(o.base, mine, o.script);
  assert.equal(chosen(o, mine, c, NOTHING), tall(mine, "20.0"));
  assert.equal(chosen(o, mine, c, { ...NOTHING, force: [w.id] }), o.script);
});

test("the button says how much goes in, and a value outside its limits holds it back", () => {
  const o = offer(tall(wide(BASE, "60.0"), "20.0")), r = read(o.base, BASE, o.script), [w, h] = r.changes, say = (p: object) => { const t = taking(r, { ...NOTHING, ...p }); return [t.keeping, t.bad]; };
  assert.deepEqual(say({}), ["Keep all", false]);
  assert.deepEqual(say({ skip: [h.id] }), ["Keep 1", false]);
  assert.deepEqual(say({ skip: [w.id, h.id] }), ["Keep", false]);
  assert.deepEqual(say({ tune: { [w.values[0].id]: 130 } }), ["Keep all", true]);
  assert.deepEqual(say({ tune: { [w.values[0].id]: NaN } }), ["Keep all", true]);
  assert.deepEqual(say({ tune: { [w.values[0].id]: 130 }, skip: [w.id] }), ["Keep 1", false], "one left out is in nobody's way");
});

test("Do it goes along with what the person does meanwhile, version after version", () => {
  const one = wide(BASE, "60.0"), two = tall(one, "20.0");
  const a = follow(offer(one), null, BASE);
  assert.deepEqual([a.src, a.left], [one, []]);
  // Between the two versions the person changes the hole, and takes the agent's width back.
  const mine = BASE.replace("6.0", "8.0"), b = follow(offer(two), one, mine);
  assert.equal(b.src, tall(mine, "20.0"), "what was taken back stays back");
  // Both set the same size: the person's stays, and it is said.
  const c = follow(offer(tall(one, "30.0")), two, tall(one, "25.0"));
  assert.equal(c.src, tall(one, "25.0"));
  assert.equal(c.left.length, 1);
});

test("another model altogether never goes in over what the person did since", () => {
  const fresh = `let a = sphere(10);\nlet b = a.move(0, 0, 5);\npart("ball", b);\n`, mine = wide(BASE, "50.0");
  assert.equal(follow(offer(fresh), null, mine).src, mine);
  assert.equal(follow(offer(fresh), null, BASE).src, fresh);
});

Object.assign(globalThis, { window: globalThis, location: { hash: "" }, localStorage: { getItem: () => null, setItem() {} } });
const root = fileURLToPath(new URL("../..", import.meta.url));
const vite = await createServer({ root, configFile: `${root}/vite.config.ts`, server: { middlewareMode: true, hmr: false, ws: false, watch: null }, appType: "custom", logLevel: "error", optimizeDeps: { noDiscovery: true } });
after(() => vite.close());
const draw = async (name: string, props: object) => {
  const m = (await vite.ssrLoadModule("/src/components/Suggest.tsx")) as Record<string, ComponentType<object>>;
  return renderToStaticMarkup(createElement(m[name], props)).replace(/<style.*?<\/style>/gs, "").replace(/<!-- -->/g, "").replace(/<[^>]+>/g, " ").replace(/&#x27;/g, "'").replace(/&quot;/g, "\"").replace(/&gt;/g, ">").replace(/\s+/g, " ").trim();
};
const state = (o: Offer, mine: string, more: object = {}) => {
  const reading = read(o.base, mine, o.script);
  return { offer: o, reading, picked: NOTHING, active: true, here: true, ready: true, some: true, problem: null, holding: false, working: false, fresh: reading.fresh, aside: false, diff: null, sight: "both", hints: [], hidden: 0, ...taking(reading, NOTHING), ...more };
};
const card = (s: object, more: object = {}) => draw("SuggestCard", { s, unit: "mm", design: true, rolled: false, broken: false, ...more });

test("the card says what changes, in words", async () => {
  const s = state(offer(tall(wide(BASE, "60.0"), "20.0")), BASE);
  const h = await card(s);
  for (const t of ["Suggested: 2 changes", "Width 40 → 60", "Height 10 → 20", "Keep all", "Drop"]) assert.ok(h.includes(t), `${t}: ${h}`);
  assert.ok(!h.includes("did not finish"));
  assert.ok((await card({ ...s, offer: { ...s.offer, whole: false } })).includes("The agent did not finish. This is its last version that built."));
  assert.ok((await card(s, { rolled: true })).includes("Roll forward"));
  assert.equal(await card({ ...s, working: true }), "", "nothing to decide on while it may still change");
});
test("where both changed it, both are shown and yours stays", async () => {
  const h = await card(state(offer(wide(BASE, "60.0")), wide(BASE, "50.0")));
  for (const t of ["You changed this too, so yours stays.", "Yours 50", "Agent 60"]) assert.ok(h.includes(t), `${t}: ${h}`);
});
test("for another file it only offers to open it", async () => {
  const h = await card(state(offer(wide(BASE, "60.0")), "", { here: false, reading: null, active: false }));
  assert.ok(h.includes("A suggestion for plate") && h.includes("Open it as its own model") && !h.includes("Keep"), h);
});
test("goals and weight are only given as worked out, in the person's unit", async () => {
  const goal = (state: string, figure: string) => ({ state, figure, limit: "", why: "" });
  const diff = { parts: [], pieces: [], words: [], size: { from: [25.4, 10, 10], to: [50.8, 10, 10] }, grams: { from: 12, to: null }, goals: [
    { title: "Weighs under 20 g", part: "", test: null, retest: false, from: goal("pass", "12 g"), to: goal("fail", "24 g") },
    { title: "Bends under 1 mm", part: "", test: "stress", retest: true, from: goal("pass", "0.4 mm"), to: goal("stale", "0.4 mm") }] };
  const h = await card(state(offer(wide(BASE, "60.0")), BASE, { diff }), { unit: "in" });
  for (const t of ["Weighs under 20 g: met, 12 g → not met, 24 g", "Bends under 1 mm: was met, 0.4 mm, needs a new check", "Overall 1 x 0.394 x 0.394 → 2 x 0.394 x 0.394 in"]) assert.ok(h.includes(t), `${t}: ${h}`);
  assert.ok(!h.includes("Weight"), "a part of unknown stuff has no weight");
});
