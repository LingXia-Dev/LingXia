import assert from "node:assert/strict";
import { installPageChromeRuntime, shouldApplyPageChromeRevision } from "../dist/runtime/page-chrome.js";

assert.equal(shouldApplyPageChromeRevision(4, 3), false);
assert.equal(shouldApplyPageChromeRevision(4, 4), true);
assert.equal(shouldApplyPageChromeRevision(4, 5), true);

// A page without a host: compact becomes regular at 600, regular holds until below 576.
const seen = [];
let resize;
globalThis.document = { documentElement: { style: { setProperty() {} }, setAttribute(_, value) { seen.push(value); } } };
globalThis.window = { innerWidth: 599, addEventListener(_, listener) { resize = listener; } };
installPageChromeRuntime();
for (const width of [600, 576, 575, 599, 600]) {
  window.innerWidth = width;
  resize();
}
assert.deepEqual(seen, ["compact", "regular", "regular", "compact", "compact", "regular"]);
