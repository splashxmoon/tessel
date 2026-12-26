import { test } from "node:test";
import assert from "node:assert/strict";
import { arrives, merge, read, same, take, wrong } from "./suggest.ts";

const BASE = `// A bracket for a shelf.
let width = param("width", 40.0, 10.0, 120.0);
let depth = param("depth", 30.0, 10.0, 120.0);   // front to back
let thick = 4.0;

// The body
let body = rounded_box(width, depth, thick, 3);
body = body.hole([0, 0, thick], [0, 0, 1], 5);
goal("weight < 200 g");
part("bracket", body, "#7aa2d6");
`;
const has = (s: string, t: string) => assert.ok(s.includes(t), `${t}\nis not in\n${s}`);
const not = (s: string, t: string) => assert.ok(!s.includes(t), `${t}\nis in\n${s}`);
const titles = (b: string, m: string, t: string) => read(b, m, t).changes.map((c) => c.title);

test("a changed size is one change, from and to", () => {
  const r = read(BASE, BASE, BASE.replace("40.0", "60.0"));
  assert.equal(r.fresh, false);
  assert.equal(r.changes.length, 1);
  const c = r.changes[0];
  assert.deepEqual([c.title, c.how, c.state], ["Width 40 → 60", "change", "open"]);
  assert.deepEqual(c.values.map(({ id, ...v }) => v), [{ label: "Width", from: 40, to: 60, min: 10, max: 120, whole: false }]);
});

test("taking everything gives the agent's script when nobody else touched it", () => {
  const theirs = BASE.replace("40.0", "60.0").replace("let thick = 4.0;", "let thick = 5.0;\nlet rib = param(\"rib\", 3.0, 1.0, 8.0);").replace("goal(", "// Stiffer.\nbody += box(rib, depth, 20);\ngoal(");
  const ids = read(BASE, BASE, theirs).changes.map((c) => c.id);
  assert.equal(take(BASE, BASE, theirs, ids), theirs);
  assert.equal(merge(BASE, BASE, theirs).src, theirs);
  assert.ok(read(BASE, theirs, theirs).changes.every((c) => c.state === "there"));
});

test("what belongs together is one change, what stands apart is not", () => {
  const theirs = BASE.replace("40.0", "60.0").replace("let thick = 4.0;", "let thick = 4.0;\nlet rib = param(\"rib\", 3.0, 1.0, 8.0);").replace("goal(", "body += box(rib, depth, 20);\ngoal(");
  const r = read(BASE, BASE, theirs).changes;
  assert.equal(r.length, 2);
  const rib = r.find((c) => c.how === "add")!;
  assert.deepEqual([rib.title, rib.lines], ["New step: join box on body", ["New size: Rib, 3"]]);
  const only = take(BASE, BASE, theirs, [rib.id]);
  has(only, "rib, depth, 20"); has(only, '"width", 40.0');
  // The rest is still there to take afterwards, under the same name.
  const rest = read(BASE, only, theirs).changes.filter((c) => c.state === "open");
  assert.deepEqual(rest.map((c) => c.title), ["Width 40 → 60"]);
  assert.equal(take(BASE, only, theirs, [rest[0].id]), theirs);
});

test("the person's edits stay, wherever they are", () => {
  const mine = BASE.replace("// A bracket", "// My bracket").replace("30.0, 10.0", "35.0, 10.0").replace("goal(", "body -= box(2, 2, 2);\ngoal(");
  const { src, left } = merge(BASE, mine, BASE.replace("40.0", "60.0").replace("part(", "made_of(\"bracket\", \"6061\");\npart("));
  assert.deepEqual(left, []);
  for (const t of ["// My bracket", '"depth", 35.0', "body -= box(2, 2, 2);", '"width", 60.0', 'made_of("bracket", "6061");', "// front to back"]) has(src, t);
});

test("both in one statement: another argument merges, the same one stays the person's", () => {
  const mine = BASE.replace("40.0, 10.0, 120.0", "50.0, 10.0, 120.0");
  const range = merge(BASE, mine, BASE.replace("40.0, 10.0, 120.0", "40.0, 10.0, 200.0"));
  has(range.src, 'param("width", 50.0, 10.0, 200.0)');
  assert.deepEqual(range.left, []);
  const theirs = BASE.replace("40.0, 10.0, 120.0", "60.0, 10.0, 120.0"), r = read(BASE, mine, theirs).changes[0];
  assert.deepEqual([r.state, merge(BASE, mine, theirs).src], ["clash", mine]);
  assert.deepEqual([r.yours, r.theirs], ["50", "60"]);
  has(take(BASE, mine, theirs, [r.id]), "50.0");
  has(take(BASE, mine, theirs, [r.id], { force: true }), "60.0");
});

test("a step added to the end of a chain merges with a number changed before it", () => {
  const mine = BASE.replace("thick, 3)", "thick, 2)"), theirs = BASE.replace("thick, 3);", "thick, 3).bevel_edges(\"bottom\", 0.5);");
  has(merge(BASE, mine, theirs).src, 'rounded_box(width, depth, thick, 2).bevel_edges("bottom", 0.5);');
});

test("the same edit by both is no longer a change", () => {
  const both = BASE.replace("40.0", "60");
  assert.deepEqual(read(BASE, both, BASE.replace("40.0", "60.0")).changes.map((c) => c.state), ["there"]);
});

test("what the person took out or left out does not come back by itself", () => {
  const theirs = BASE.replace("[0, 0, 1], 5)", "[0, 0, 1], 6)");
  for (const mine of [BASE.replace(/body = body\.hole.*\n/, ""), BASE.replace("body = body.hole", "//~ body = body.hole")]) {
    const r = read(BASE, mine, theirs).changes[0];
    assert.equal(r.state, "clash");
    assert.equal(r.yours, "Taken out");
    assert.equal(merge(BASE, mine, theirs).src, mine);
  }
});

test("taking out something the person has built on is a clash", () => {
  const base = BASE.replace("// The body", "let lip = 2.0;\n// The body"), mine = base.replace("goal(", "body += box(lip, lip, lip);\ngoal(");
  const r = read(base, mine, BASE).changes;
  assert.deepEqual(r.map((c) => [c.title, c.state]), [["Size taken out: Lip", "clash"]]);
  assert.equal(merge(base, base, BASE).src.includes("lip"), false);
});

test("the same new name from both is a clash, and forcing it leaves one", () => {
  const mine = BASE.replace("// The body", "let lip = 2.0;\n// The body"), theirs = BASE.replace("// The body", "let lip = 3.0;\n// The body");
  assert.equal(merge(BASE, mine, theirs).src, mine);
  const src = take(BASE, mine, theirs, [read(BASE, mine, theirs).changes[0].id], { force: true });
  assert.equal(src.match(/let lip/g)!.length, 1);
  has(src, "lip = 3.0");
});

test("the agent's additions come after the person's in the same place", () => {
  const mine = BASE.replace("goal(", "body -= sphere(2);\ngoal("), src = merge(BASE, mine, BASE.replace("goal(", "body = body.round_edges(\"top\", 1);\ngoal(")).src;
  assert.ok(src.indexOf("sphere(2)") < src.indexOf("round_edges") && src.indexOf("round_edges") < src.indexOf("goal("));
});

test("a last line that is the model turns into parts as one change", () => {
  const base = "let a = box(1, 2, 3);\na", theirs = "let a = box(1, 2, 3);\nlet b = sphere(4);\npart(\"base\", a);\npart(\"ball\", b);\n";
  const r = read(base, base, theirs).changes;
  assert.equal(r.length, 1);
  const src = take(base, base, theirs, [r[0].id]);
  assert.ok(same(src, theirs), src);
});

test("something put after a last line without a semicolon gets one", () => {
  const src = merge("box(1, 2, 3)", "box(1, 2, 3)", "box(1, 2, 3);\ngoal(\"weight < 5 g\");").src;
  assert.ok(same(src, "box(1, 2, 3); goal(\"weight < 5 g\");"), src);
});

test("a statement moved up goes with what needs it there", () => {
  const base = "let a = box(1, 1, 1);\nlet r = 2.0;\nlet c = sphere(r);\npart(\"x\", a + c);\n", theirs = "let r = 2.0;\nlet a = box(r, 1, 1);\nlet c = sphere(r);\npart(\"x\", a + c);\n";
  const r = read(base, base, theirs).changes;
  const src = take(base, base, theirs, r.map((c) => c.id));
  assert.ok(same(src, theirs), src);
  assert.ok(src.indexOf("let r") < src.indexOf("let a"));
});

test("goals are named with their old and new limit", () => {
  const theirs = BASE.replace("< 200 g", "< 250 g"), c = read(BASE, BASE, theirs).changes[0];
  assert.deepEqual([c.title, c.goals], ["Goal weight < 200 g → weight < 250 g", ["Goal weight < 200 g → weight < 250 g"]]);
  assert.deepEqual(titles(BASE, BASE, BASE.replace(/goal.*\n/, "")), ["Goal taken out: weight < 200 g"]);
});

test("a value can be changed before it is kept", () => {
  const theirs = BASE.replace("40.0", "60.0").replace("thick = 4.0", "thick = 5.0").replace("[0, 0, 1], 5)", "[0, 0, 1], 6)"), r = read(BASE, BASE, theirs).changes;
  const tune = Object.fromEntries(r.flatMap((c) => c.values).map((v) => [v.id, { Width: 55, Thick: 4.5 }[v.label] ?? 7]));
  assert.equal(Object.keys(tune).length, 3);
  const src = take(BASE, BASE, theirs, r.map((c) => c.id), { tune });
  for (const t of ['"width", 55.0, 10.0', "thick = 4.5;", "[0, 0, 1], 7)"]) has(src, t);
  const w = r.flatMap((c) => c.values).find((v) => v.label === "Width")!;
  assert.deepEqual([wrong(w, 55), wrong(w, 5), wrong(w, 500), wrong(w, NaN)], [null, "At least 10.", "At most 120.", "Type a number."]);
});

test("negative numbers keep one sign", () => {
  const b = "let drop = -4.0;\nbox(1, 1, 1).move(0, 0, drop)", t = b.replace("-4.0", "-6.0"), v = read(b, b, t).changes[0].values[0];
  assert.deepEqual([v.from, v.to], [-4, -6]);
  has(take(b, b, t, [read(b, b, t).changes[0].id], { tune: { [v.id]: -5 } }), "let drop = -5.0;");
  has(take(b, b, t, [read(b, b, t).changes[0].id], { tune: { [v.id]: 5 } }), "let drop = 5.0;");
});

test("another model altogether is one change, and never pushes the person's work aside", () => {
  const theirs = "let r = param(\"radius\", 9.0, 2.0, 30.0);\nlet ball = sphere(r);\npart(\"ball\", ball);\n", r = read(BASE, BASE, theirs);
  assert.deepEqual([r.fresh, r.changes.length, r.changes[0].title], [true, 1, "A new model in place of this one"]);
  assert.equal(take(BASE, BASE, theirs, [r.changes[0].id]), theirs);
  assert.equal(merge(BASE, BASE, theirs).src, theirs);
  const mine = BASE.replace("40.0", "44.0");
  assert.deepEqual(merge(BASE, mine, theirs), { src: mine, left: ["all"] });
  assert.equal(read("", "", theirs).changes[0].title, "A new model");
});

test("comments and spacing alone change nothing", () => {
  const r = read(BASE, BASE, BASE.replace("// The body", "// Body, rounded").replace("width, depth", "width,depth"));
  assert.deepEqual(r.changes, []);
});

test("a note that says the old size does not outlive it", () => {
  const b = "let t = 4.0; // 4 mm sheet\nbox(t, t, t)", theirs = "let t = 5.0; // 5 mm sheet\nbox(t, t, t)";
  assert.equal(merge(b, b, theirs).src, theirs);
  has(merge(b, b.replace("4 mm sheet", "what I had"), theirs).src, "5.0; // what I had");
});

test("empty, half written and very long scripts do not break it", () => {
  assert.deepEqual(read("", "", "").changes, []);
  for (const s of ["let a = box(1,", "part(\"x\"", "}", "\"", "/*"]) for (const [b, m, t] of [[BASE, s, BASE.replace("40.0", "60.0")], [s, BASE, BASE], [BASE, BASE, s]]) { read(b, m, t); merge(b, m, t); }
  const long = Array.from({ length: 1500 }, (_, i) => `let v${i} = box(${i + 1}, 2, 3);`).join("\n") + "\nv1\n", began = Date.now();
  const theirs = long.replace("let v700 = box(701", "let v700 = box(999").replace("let v9 =", "let extra = 1.0;\nlet v9 ="), r = merge(long, long.replace("v1400 = box(1401", "v1400 = box(5"), theirs);
  has(r.src, "v700 = box(999"); has(r.src, "v1400 = box(5"); has(r.src, "let extra");
  assert.ok(Date.now() - began < 6000);
});

const STEPS = `let body = box(40, 30, 4);
body = body.hole([0, 0, 4], [0, 0, 1], 5);
body = body.fillet(1);
body = body.chamfer(0.5);
part("b", body);
`, OFF = STEPS.replace("body = body.hole", "//~ body = body.hole");
test("what the person switched off stays there, whatever the agent does to the steps after it", () => {
  const kept = "//~ body = body.hole([0, 0, 4], [0, 0, 1], 5);\n";
  for (const theirs of [STEPS.replace("body = body.fillet(1);\n", ""), STEPS.replace("body = body.fillet(1);\n", "").replace("chamfer(0.5)", "chamfer(0.8)"), STEPS.replace("body = body.fillet(1);\nbody = body.chamfer(0.5);\n", "")]) has(merge(STEPS, OFF, theirs).src, kept);
  const last = "let body = box(4, 3, 4);\nbody = body.fillet(1);\nbody\n";
  const r = merge(last, last.replace("body = body.fillet", "//~ body = body.fillet"), last.replace("\nbody\n", "\npart(\"b\", body);\n")).src;
  has(r, "//~ body = body.fillet(1);\npart(");
});
test("a note at the end of a line never swallows what the person put behind it", () => {
  const r = merge(STEPS, STEPS.replace("5);\n", "5); body = body.move(1, 0, 0);\n"), STEPS.replace("5);\n", "6); // clears M6\n")).src;
  has(r, "6); // clears M6\nbody = body.move(1, 0, 0);");
});
test("the person's notes inside a statement stay, or the change waits for them", () => {
  const mine = STEPS.replace("box(40, 30, 4)", "box(40, /* measured 30.2 */ 30, 4)");
  has(merge(STEPS, mine, STEPS.replace("box(40, 30, 4)", "box(44, 30, 4)")).src, "box(44, /* measured 30.2 */ 30, 4)");
  const fn = "fn rib(w) {\n  let a = box(w, 2, 2);\n  a\n}\npart(\"r\", rib(3));\n", own = fn.replace("  let a", "  // MINE\n  //~ let old = 3;\n  let a"), r = merge(fn, own, fn.replace("2, 2", "3, 2")).src;
  has(r, "// MINE"); has(r, "//~ let old = 3;"); has(r, "box(w, 3, 2)");
  // Taking out what the person wrote a note in is theirs to decide.
  assert.equal(merge(fn, own, "part(\"r\", box(3, 2, 2));\n").src.includes("// MINE"), true);
  has(merge(STEPS, STEPS.replace("fillet(1);", "fillet(1); // customer wants this"), STEPS.replace("body = body.fillet(1);\n", "")).src, "// customer wants this");
});
test("the agent's notes in a block come whole", () => {
  for (const note of ["/* Stiffer\n\nmuch */", "/*\nStiffer\n*/"]) for (const top of ["", "/*\nMine\n*/\n"]) has(merge(top + STEPS, top + STEPS, top + STEPS.replace("part(", `${note}\nbody += box(3, 30, 20);\npart(`)).src, `${note}\nbody += box(3, 30, 20);`);
});
test("what needs something the person took out waits for them", () => {
  const b = "let thick = 4.0;\nlet body = box(40, 30, thick);\npart(\"b\", body);\n", mine = "let body = box(40, 30, 4.0);\npart(\"b\", body);\n";
  const r = merge(b, mine, b.replace("part(", "body += box(3, 30, thick * 5);\npart("));
  assert.deepEqual([r.src, r.left.length], [mine, 1]);
});
test("a step in another place is one change, and never made twice", () => {
  const theirs = STEPS.replace("body = body.fillet(1);\nbody = body.chamfer(0.5);", "body = body.chamfer(0.5);\nbody = body.fillet(1);"), r = read(STEPS, STEPS, theirs);
  assert.equal(r.changes.length, 1);
  has(r.changes[0].title, "Moves ");
  assert.equal(merge(STEPS, STEPS, theirs).src, theirs);
  const mine = STEPS.replace("fillet(1)", "fillet(2)");
  assert.deepEqual([merge(STEPS, mine, theirs).src, read(STEPS, mine, theirs).changes[0].state], [mine, "clash"]);
});
test("of several parts with one name, the agent's change never lands on another one", () => {
  const b = "let f = box(5, 5, 5);\npart(\"foot\", f.move(0, 0, 0));\npart(\"foot\", f.move(20, 0, 0));\npart(\"foot\", f.move(40, 0, 0));\n";
  const mine = b.replace("part(\"foot\", f.move(0, 0, 0));\n", "").replace("20, 0, 0", "25, 0, 0"), theirs = b.replace("0, 0, 0", "0, 0, 9");
  assert.equal(merge(b, mine, theirs).src, mine);
  // Nothing taken out: each is known by its place.
  has(merge(b, b.replace("40, 0, 0", "45, 0, 0"), theirs).src, "f.move(0, 0, 9)");
});

/** Agents and people change random statements; what each changed alone must be there, and nothing twice. */
test("random edits on both sides merge without losing one of the person's", () => {
  let seed = 7;
  const rnd = (n: number) => (seed = (seed * 1103515245 + 12345) % 2147483648) % n;
  for (let run = 0; run < 400; run++) {
    const n = 12, line = (i: number, v: number) => `let s${i} = box(${v}.0, ${i + 1}.0, 3.0);`, base = Array.from({ length: n }, (_, i) => line(i, i + 10));
    const edit = (tag: string) => { const l: (string | null)[] = [...base], did: string[] = [], hit = new Set<number>(); for (let k = 0; k < 3; k++) { const i = rnd(n); if (hit.has(i)) continue; hit.add(i); const what = rnd(5); if (what === 0) { l[i] = line(i, 100 + rnd(50)); did.push(l[i]!); } else if (what === 1) l[i] = null; else if (what === 3) { const note = `//~ off ${tag}${i}`; l[i] = `${note}\n${base[i]}`; did.push(note); } else if (what === 4) { const note = `// ${tag} says ${i}`; l[i] = `${base[i]} ${note}`; did.push(note); } else { const extra = `let ${tag}${i} = sphere(${rnd(90) + 1}.0);`; l[i] += `\n${extra}`; did.push(extra); } } return { src: `${l.filter((x) => x !== null).join("\n")}\ns0\n`, did, l }; };
    const m = edit("m"), t = edit("t"), r = merge(`${base.join("\n")}\ns0\n`, m.src, t.src);
    for (const s of m.did) has(r.src, s);
    m.l.forEach((s, i) => { if (s === null) not(r.src, `let s${i} =`); });
    const names = [...r.src.matchAll(/let (\w+)/g)].map((x) => x[1]);
    assert.equal(new Set(names).size, names.length);
    // Merging again changes nothing.
    assert.equal(merge(`${base.join("\n")}\ns0\n`, r.src, t.src).src, r.src);
  }
});

test("a new model comes on show once and does not leave under a click", () => {
  const idle = () => true, busy = () => false;
  assert.equal(arrives(null, "a|1", true, busy), null, "not while the person is at work");
  assert.equal(arrives(null, "a|1", false, idle), null, "not when it was made for something else");
  assert.equal(arrives(null, "a|1", true, idle), "a|1");
  assert.equal(arrives("a|1", "a|1", true, busy), "a|1", "a click makes the person busy, and changes nothing");
  assert.equal(arrives("a|1", "a|2", true, busy), null, "another one waits its turn");
  assert.equal(arrives("a|1", null, true, idle), null);
});
