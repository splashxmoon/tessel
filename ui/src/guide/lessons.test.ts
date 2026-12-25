import { strict as assert } from "node:assert";
import { test } from "node:test";
import { begin, LESSONS, lessonOf, next, over, watch, type LessonId, type Seen } from "./lessons.ts";

const START: Seen = { mode: "design", script: "", parts: 0, sizes: [], tool: null, chosen: 0, faces: 0, sketch: "none", drawn: 0, version: 0, camera: "a", holds: 0, pushes: 0, stress: "none", answer: 0, slice: "none", layer: 0, layers: 0, saved: 0, agentShown: false, signedIn: false, agent: "idle", asked: 0, changes: 0 };
/** Walks a lesson through what a person does, and tells the step after each. */
function walk(id: LessonId, from: Partial<Seen>, acts: Partial<Seen>[]) {
  let now = { ...START, ...from }, r = begin(id, {}, now);
  const steps = [r.step];
  for (const a of acts) { now = { ...now, ...a }; r = watch(r, now); steps.push(r.step); }
  return { steps, over: over(r) };
}

test("the first part, done the way it is told", () => {
  const w = walk("first", {}, [{ tool: "BOX" }, { tool: null, parts: 1, version: 1, script: 'part("box", box(20, 20, 20));' }, { camera: "b" }, { tool: "HOLE" }, { faces: 1 },
    { tool: null, faces: 0, script: 'part("box", box(20, 20, 20).hole([0, 0, 20], [0, 0, 1], 5));' }, { script: 'part("box", box(20, 20, 20).hole([0, 0, 20], [0, 0, 1], 5).round_edges([[1, 1, 1]], 2));' }]);
  assert.deepEqual(w, { steps: [0, 1, 2, 3, 3, 4, 5, 6], over: true });
});
test("another way to the same end counts too", () => {
  // Typed in the command box: the tool was never seen in hand.
  assert.deepEqual(walk("first", {}, [{ parts: 1 }]).steps, [0, 1]);
});
test("a preview while a slider moves is not yet a change", () => {
  const w = walk("size", { sizes: [70, 68], version: 3 }, [{ sizes: [71, 68] }, { version: 4 }, { sizes: [80, 68], version: 5 }, { sizes: [71, 68], version: 4 }]);
  assert.deepEqual(w, { steps: [0, 0, 1, 2, 3], over: true });
});
test("a sketch, a check, a print and an agent", () => {
  assert.ok(walk("sketch", {}, [{ sketch: "plane" }, { sketch: "open" }, { drawn: 4 }, { sketch: "none", parts: 1, script: 'let a = sketch("top", []); part("a", a.extrude(5));' }]).over);
  // Closing the sketch without finishing it does not pass for finishing it.
  assert.ok(!walk("sketch", {}, [{ sketch: "plane" }, { sketch: "open" }, { drawn: 4 }, { sketch: "none" }]).over);
  assert.ok(walk("holds", {}, [{ mode: "stress" }, { holds: 1 }, { pushes: 1 }, { stress: "running" }, { stress: "done", answer: 1 }, { camera: "b" }]).over);
  // An answer from before the lesson is not the one it asks for.
  assert.deepEqual(walk("holds", { stress: "done", answer: 4 }, [{ mode: "stress" }, { holds: 1 }, { pushes: 1 }, { camera: "b" }, { stress: "running" }, { stress: "done", answer: 5 }]).steps, [0, 1, 2, 3, 3, 3, 4]);
  assert.ok(walk("print", {}, [{ mode: "print" }, { slice: "running" }, { slice: "done", layers: 90, layer: 90 }, { layer: 40 }, { saved: 1 }]).over);
  assert.ok(walk("agent", { version: 1 }, [{ agentShown: true }, { signedIn: true }, { agent: "working", asked: 1 }, { agent: "idle", version: 2 }, { version: 1 }]).over);
});
test("a lesson left half way goes on where it was", () => {
  assert.equal(begin("first", { first: 3 }, START).step, 3);
  assert.equal(begin("first", { first: "done" }, START).step, 0);
  assert.equal(next({})?.id, "first");
  assert.equal(next({ first: "done", print: 2 })?.id, "print");
  assert.equal(next(Object.fromEntries(LESSONS.map((l) => [l.id, "done"])) as never), null);
  assert.equal(lessonOf("nothing"), null);
});
test("each lesson is short, and nothing in it is said twice", () => {
  for (const l of LESSONS) { assert.ok(l.minutes <= 2 && l.steps.length <= 6, l.id); assert.equal(new Set(l.steps.map((s) => s.say)).size, l.steps.length); for (const s of l.steps) assert.ok(s.say.length < 110 && !/—/.test(s.say + (s.more ?? "")), s.say); }
});
