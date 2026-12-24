import assert from "node:assert/strict";
import { test } from "node:test";
import * as H from "./history.ts";

const SRC = `// A bracket
let w = param("width", 60.0, 30.0, 120.0);
let half = w / 2;

// ---- Body ----
let body = box(w, 40, 6);
let rib = wedge(30, 6, 40);
// Stiffens it
body += rib.move(0, 0, 6);
body -= cylinder(3.3, 20); // Bolt hole
body = body.round_edges("vertical", 3);
for x in [-1, 1] {
  body -= cylinder(2, 9).move(x * half, 0, 0);
}
let lid = box(w, 40, 2);
part("body", body, "#7aa2d6");
part("lid", lid.move(0, 0, 60));
mate("coincident", "lid", [0, 0, 60], [0, 0, -1], "body", [0, 0, 6], [0, 0, 1]);
`;
const at = (src: string, label: string) => { const i = H.steps(src).findIndex((s) => s.label === label); assert.ok(i >= 0, `no step ${label} in ${H.steps(src).map((s) => s.label)}`); return i; };
const ok = (d: H.Done) => { if ("why" in d) assert.fail(d.why); return d; };
const why = (d: H.Done) => ("why" in d ? d.why : assert.fail("it was done"));

test("a script reads as steps", () => {
  assert.deepEqual(H.steps(SRC).map((s) => [s.kind, s.label, s.about]), [
    ["size", "Width", ""], ["size", "Half", "worked out"], ["make", "Body", "box"], ["make", "Rib", "wedge"], ["change", "Join rib", "body"], ["change", "Bolt hole", "cut cylinder"], ["change", "Round edges", "body"],
    ["loop", "Cut cylinder", "repeated, body"], ["make", "Lid", "box"], ["part", "Body", "part"], ["part", "Lid", "part"], ["mate", "Coincident", "lid and body"],
  ]);
  assert.deepEqual(H.steps("let a = box(1,1,1);\na.move(1,0,0)\n").at(-1)!.kind, "model");
});

test("an error leads to its step", () => {
  assert.equal(H.steps(SRC)[H.stepAt(SRC, 13)].kind, "loop");
  assert.equal(H.steps(SRC)[H.stepAt(SRC, 11)].label, "Round edges");
});

test("a step moves with its own notes, as far as it can", () => {
  const i = at(SRC, "Join rib"), s = ok(H.move(SRC, i, at(SRC, "Round edges"))).src;
  assert.match(s, /round_edges\("vertical", 3\);\n\/\/ Stiffens it\nbody \+= rib/);
  assert.match(s, /\/\/ ---- Body ----\nlet body/);
  assert.equal(ok(H.move(s, at(s, "Join rib"), at(s, "Bolt hole"))).src, SRC);
  assert.match(why(H.move(SRC, at(SRC, "Join rib"), at(SRC, "Rib"))), /"Join rib" needs rib, which "Rib" makes/);
  assert.match(why(H.move("let a = box(1,1,1);\na", 0, 1)), /last line/);
  const l = H.steps(SRC);
  assert.deepEqual(H.reach(l, i), [4, 8]);
});

test("a step left out takes what needs it along, and comes back whole", () => {
  const a = ok(H.suppress(SRC, at(SRC, "Rib")));
  assert.deepEqual(a.also, ["Join rib"]);
  assert.match(a.src, /\n\/\/~ let rib = wedge\(30, 6, 40\);\n\/\/ Stiffens it\n\/\/~> body \+= rib\.move\(0, 0, 6\);\n/);
  assert.deepEqual(H.steps(a.src).filter((s) => s.off).map((s) => [s.label, s.off]), [["Rib", "own"], ["Join rib", "along"]]);
  assert.equal(ok(H.restore(a.src, at(a.src, "Rib"))).src, SRC);
  // Asked for by itself, what it needs comes too.
  assert.equal(ok(H.restore(a.src, at(a.src, "Join rib"))).src, SRC);
  const loop = H.steps(SRC).findIndex((s) => s.kind === "loop"), b = ok(H.suppress(SRC, loop));
  assert.match(b.src, /\/\/~ for x in \[-1, 1\] \{\n\/\/~   body -= cylinder\(2, 9\)\.move\(x \* half, 0, 0\);\n\/\/~ \}\n/);
  assert.equal(H.steps(b.src)[loop].kind, "loop");
  assert.equal(ok(H.restore(b.src, loop)).src, SRC);
  // A part takes its mates along.
  assert.deepEqual(ok(H.suppress(SRC, at(SRC, "Lid") + 2)).also, ["Coincident"]);
});

test("what cannot be left out is said", () => {
  assert.match(why(H.suppress("let a = box(1,1,1);\na", 0)), /nothing would be left/);
  assert.match(why(H.suppress("let a = box(1,1,1);\na", 1)), /last line/);
  assert.match(why(H.erase(SRC, at(SRC, "Rib"))), /"Join rib" needs it/);
  assert.doesNotMatch(ok(H.erase(SRC, at(SRC, "Join rib"))).src, /Stiffens/);
});

test("two steps on one line come apart when one is left out", () => {
  const s = "let a = box(1, 1, 1); a -= sphere(1); // Dent\na\n", r = ok(H.suppress(s, 1));
  assert.equal(r.src, "let a = box(1, 1, 1); \n//~ a -= sphere(1); // Dent\na\n");
});

test("a name changes everywhere it is used, and nowhere else", () => {
  const src = 'let rib = box(1, 2, 3);\nfn f(rib) { rib + 1 }\nlet k = #{ rib: 2 };\nlet t = text("rib", 4); // rib\nlet o = rib.move(k.rib, 0, 0) - rib;\nprint(`rib ${rib}`);\no';
  assert.equal(ok(H.rename(src, 0, "Main rib")).src, 'let main_rib = box(1, 2, 3);\nfn f(rib) { rib + 1 }\nlet k = #{ rib: 2 };\nlet t = text("rib", 4); // rib\nlet o = main_rib.move(k.rib, 0, 0) - main_rib;\nprint(`rib ${main_rib}`);\no');
  assert.match(why(H.rename(src, 0, "k")), /in use/);
  const s = ok(H.rename(SRC, at(SRC, "Lid") + 2, "Cover")).src;
  assert.match(s, /part\("Cover", lid/);
  assert.match(s, /mate\("coincident", "Cover"/);
  assert.match(ok(H.rename(SRC, at(SRC, "Round edges"), "Soft corners")).src, /3\); \/\/ Soft corners\nfor/);
  assert.match(ok(H.rename(SRC, at(SRC, "Bolt hole"), "M6")).src, /20\); \/\/ M6\nbody/);
  // One that is left out keeps its marks.
  const off = ok(H.suppress(SRC, H.steps(SRC).findIndex((x) => x.kind === "loop"))).src;
  assert.match(ok(H.rename(off, 2, "plate")).src, /\n\/\/~   plate -= cylinder/);
});

test("one step of a chain can be left out", () => {
  const src = "let a = box(9, 9, 9).round_edges(\"top\", 1).move(1, 0, 0);\na", s = src.indexOf(".round"), off = H.hush(src, { start: s, end: src.indexOf(".move") })!;
  assert.equal(off, 'let a = box(9, 9, 9)/*~ .round_edges("top", 1) */.move(1, 0, 0);\na');
  const [q] = H.quiet(off, { start: 0, end: off.length });
  assert.equal(q.name, "round_edges");
  assert.equal(H.speak(off, q), src);
});

test("a roll-back keeps its place while the script changes", () => {
  const i = at(SRC, "Bolt hole"), cut = H.cutAfter(SRC, i)!;
  assert.ok(SRC.slice(0, cut).endsWith("// Bolt hole\n"));
  assert.equal(H.cutAfter(SRC, H.steps(SRC).length - 1), null);
  const grown = `${SRC.slice(0, cut)}body -= sphere(1);\n${SRC.slice(cut)}`;
  assert.equal(H.carryCut(SRC, grown, cut), cut + 19);
  assert.equal(H.carryCut(SRC, SRC.replace("0, 0, 60", "0, 0, 61"), cut), cut);
  assert.equal(H.carryCut(SRC, "box(1,1,1)", cut), null);
});

test("the steps behind a part, and the numbers of a step", () => {
  const l = H.steps(SRC);
  assert.deepEqual([...H.behind(l, at(SRC, "Lid") + 2)].sort((a, b) => a - b).map((i) => l[i].label), ["Width", "Lid", "Lid"]);
  assert.equal(H.behind(l, at(SRC, "Lid") + 1).has(at(SRC, "Bolt hole")), true);
  const f = H.fields(SRC, l[at(SRC, "Body")]);
  assert.deepEqual(f.map((g) => [g.label, g.args.map((a) => a.text)]), [["Box", ["w", "40", "6"]]]);
  assert.deepEqual(H.fields(SRC, l[at(SRC, "Round edges")]).map((g) => [g.label, g.args.length]), [["Round edges", 2]]);
  assert.deepEqual(H.fields(SRC, l[1]).map((g) => g.args[0].text), ["w / 2"]);
  assert.deepEqual(H.fields(SRC, l.at(-1)!).map((g) => g.args.length), [7]);
  const q = 'let a = box(9, 9, 9)/*~ .round_edges("top", 1) */.move(1, 0, 0);\na';
  assert.deepEqual(H.fields(q, H.steps(q)[0]).map((g) => [g.label, !!g.quiet]), [["Box", false], ["Round edges", true], ["Move", false]]);
});
