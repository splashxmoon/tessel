import assert from "node:assert/strict";
import { test } from "node:test";
import type { Design } from "../types.ts";
import { heatOf, watts, withHeat } from "./says.ts";

const part = (heat?: string) => ({ fields: heat === undefined ? {} : { heat } }) as unknown as Design["parts"][number];
test("the heat of a part is read as people write it", () => {
  assert.equal(heatOf(part("0.25 W")), 0.25);
  assert.equal(heatOf(part("250mW")), 0.25);
  assert.equal(heatOf(part("1/4 W")), 0.25);
  assert.equal(heatOf(part("0,5")), 0.5);
  assert.equal(heatOf(part()), null);
  assert.equal(heatOf(part("warm")), null);
});
test("writing the heat of one part keeps all else", () => {
  const d = { name: "x", more: 1, parts: [{ id: 1, own: 2, fields: { maker: "A" } }, { id: 2, fields: {} }] } as unknown as Design;
  const next = withHeat(d, 1, 0.3);
  assert.deepEqual(next, { name: "x", more: 1, parts: [{ id: 1, own: 2, fields: { maker: "A", heat: "0.3 W" } }, { id: 2, fields: {} }] });
  assert.equal(next.parts[1], d.parts[1]);
  assert.deepEqual(withHeat(next, 1, null), d);
});
test("small figures are said in milliwatts", () => {
  assert.equal(watts(0.25), "250 mW");
  assert.equal(watts(1.5), "1.5 W");
});
