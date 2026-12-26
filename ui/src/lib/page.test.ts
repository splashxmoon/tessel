import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

// Tauri signs a <style> it finds in the page, and the window then refuses every
// style without a signature: all of components/ui, which adds its own as it runs.
// A browser doesn't show it. Only the packaged app does.
test("the page has no <style> of its own", () => {
  assert.doesNotMatch(readFileSync(new URL("../../index.html", import.meta.url), "utf8"), /<style/);
});
