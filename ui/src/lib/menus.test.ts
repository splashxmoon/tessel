import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

// Placing a menu lifts its height cap to measure it, which sends its list back to
// the top. Done on the menu's own scroll, it could never be scrolled at all.
for (const name of ["dropdown-menu", "popover"]) test(`${name} is not placed again by its own scrolling`, () => {
  const src = readFileSync(new URL(`../components/ui/${name}.tsx`, import.meta.url), "utf8");
  assert.doesNotMatch(src, /addEventListener\("scroll", update/);
  assert.match(src, /const follow = \(e: Event\) => !el\.contains\(e\.target as Node\) && update\(\)/);
});
