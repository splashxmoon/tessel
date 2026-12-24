/** Stands in for the Rust side in tests, with answers it once gave. */
import { readFileSync, writeFileSync } from "node:fs";
import type { Answer, Job, Raw, Spec } from "./views.ts";

const FILE = new URL("./views.fixture.json", import.meta.url);
type Kept = { models: Record<"before" | "after", string>; specs: Spec[]; before: Answer; after: Answer };
export const fixture = JSON.parse(readFileSync(FILE, "utf8")) as Kept;
const key = (v: unknown): string => (Array.isArray(v) ? `[${v.map(key).join()}]` : v && typeof v === "object" ? `{${Object.entries(v).filter(([, x]) => x !== undefined).sort(([a], [b]) => (a < b ? -1 : 1)).map(([k, x]) => `${k}:${key(x)}`).join()}}` : typeof v === "number" ? v.toFixed(5).replace(/^-(0\.0+)$/, "$1") : String(v));
/** Answers at once, for the model as it was before or after a change. */
export const fakeModel = (now: { which: "before" | "after" }) => (job: Job): unknown => {
  const a = fixture[now.which]; if (job.do === "stamp") return { stamp: a.stamp }; if (job.do === "parts") return { stamp: a.stamp, parts: a.parts };
  const views = job.views.map(({ spec, pins }): Raw => {
    const i = fixture.specs.findIndex((s) => key(s) === key(spec));
    if (i < 0 || !a.views?.[i]) { if (process.env.RECORD && i < 0) { const f = JSON.parse(readFileSync(FILE, "utf8")) as Kept; if (!f.specs.some((s) => key(s) === key(spec))) { f.specs.push(spec); writeFileSync(FILE, JSON.stringify(f)); } } throw new Error(`No answer is kept for this view: ${JSON.stringify(spec)}`); }
    const v = structuredClone(a.views[i]); return { ...v, moved: Object.fromEntries(pins.map((p) => [p, v.pins.some((q) => q.n === p) ? { n: p } : (v.moved?.[p] ?? null)])) };
  });
  return { ...structuredClone(a), views };
};
