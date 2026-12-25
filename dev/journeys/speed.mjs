// How quick Tessel is, measured through the calls the window makes: start,
// first build, a large model, and memory over an hour of edits.
//
//   cargo build --release -p tessel-dev && node dev/journeys/speed.mjs [path to tessel-dev]
//
// An hour of edits is taken as one every six seconds. TESSEL_EDITS changes it.
import { execFileSync, spawn } from "node:child_process";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

const tool = process.argv[2] ?? "target/release/tessel-dev";
const port = process.env.TESSEL_PORT ?? "5391";
const edits = Number(process.env.TESSEL_EDITS ?? 600);
const dir = mkdtempSync(join(tmpdir(), "tessel-speed-"));
const began = performance.now();
const child = spawn(tool, [dir], { env: { ...process.env, TESSEL_PORT: port }, stdio: "ignore" });
const ask = async (kind, name, args = {}) => {
  const r = await fetch(`http://127.0.0.1:${port}/api/${kind}/${name}`, { method: "POST", body: JSON.stringify(args) });
  if (!r.ok) throw new Error(`${name}: ${await r.text()}`);
  return r;
};
const call = async (name, args) => (await ask("call", name, args)).json();
const bin = async (name) => (await ask("bin", name)).arrayBuffer();
const megabytes = () => Math.round(Number(execFileSync("ps", ["-o", "rss=", "-p", String(child.pid)])) / 1024);
const timed = async (f) => { const t = performance.now(); const got = await f(); return [performance.now() - t, got]; };
const row = (what, ms, more = "") => console.log(`${what.padEnd(44)}${ms.toFixed(0).padStart(7)} ms  ${more}`);
// What the window does with every change.
const show = async (script, set) => { const m = (await call("build", { script, set })).model; return [m, await bin("mesh")]; };

try {
  let start;
  for (;;) {
    try { start = await call("start"); break; } catch { await new Promise((r) => setTimeout(r, 5)); }
    if (performance.now() - began > 30_000) throw new Error("it never started");
  }
  row("start, until it answers", performance.now() - began, `${megabytes()} MB`);
  for (const { name, script } of start.examples) {
    const [ms, [m, mesh]] = await timed(() => show(script));
    const again = Math.min(...(await Promise.all([0]).then(async () => [(await timed(() => show(script)))[0], (await timed(() => show(script)))[0]])));
    row(`build: ${name}`, ms, `again ${again.toFixed(0)} ms, ${m.parts.reduce((n, p) => n + p.triangles, 0)} triangles, ${(mesh.byteLength / 1e6).toFixed(1)} MB`);
  }
  const many = "for i in 0..500 { part(`post ${i}`, cylinder(2, 6 + i % 7).move((i % 25) * 6, (i / 25).to_int() * 6, 0)); }";
  const [ms, [, mesh]] = await timed(() => show(many));
  row("build: 500 round parts", ms, `${(mesh.byteLength / 1e6).toFixed(1)} MB`);
  for (const [name, args] of [["facts"], ["drawing", { do: "parts" }], ["check", { machine: "Prusa MK4", material: "PLA" }]])
    row(`500 parts: ${name}`, (await timed(() => call(name, args)))[0]);
  const stand = start.examples.find((e) => e.name === "Phone stand").script;
  await show(stand);
  const before = megabytes(), each = [], seen = [];
  for (let i = 0; i < edits; i++) {
    each.push((await timed(() => show(stand, { width: 60 + (i % 50) })))[0]);
    if (i % 10 === 0) { await call("facts"); await call("check", { machine: "Prusa MK4", material: "PLA" }); await call("poll", { chat: 0 }); }
    if (i % Math.ceil(edits / 6) === 0) seen.push(megabytes());
  }
  each.sort((a, b) => a - b);
  row(`one of ${edits} edits, the middle one`, each[edits >> 1], `slowest twentieth ${each[Math.floor(edits * 0.95)].toFixed(0)} ms`);
  console.log(`memory: ${before} MB before the edits, ${[...seen, megabytes()].join(", ")} MB along the way`);
} finally {
  child.kill();
  rmSync(dir, { recursive: true, force: true });
}
