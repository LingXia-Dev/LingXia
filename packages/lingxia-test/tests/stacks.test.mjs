import assert from "node:assert/strict";
import { test } from "node:test";
import { parseFrames, resolveOrigin } from "../dist/ids.js";

const V8 = [
  "Error",
  "    at callerLocation (/repo/packages/lingxia-test/dist/ids.js:44:17)",
  "    at register (/repo/packages/lingxia-test/dist/runtime.js:70:19)",
  "    at file:///repo/app/tests/pages/home.test.js:12:1",
].join("\n");

// JavaScriptCore (macOS/iOS) and ArkJS write `name@file:line:col`.
const JSC = [
  "callerLocation@lxdev-test://tests/entries/macos.test.ts:2538:54",
  "register@lxdev-test://tests/entries/macos.test.ts:2536:35",
  "@lxdev-test://tests/entries/macos.test.ts:2548:3",
  "eval@[native code]",
].join("\n");

test("parses V8 and JavaScriptCore frames alike", () => {
  const v8 = parseFrames(V8);
  assert.deepEqual(v8[0], {
    file: "/repo/packages/lingxia-test/dist/ids.js",
    line: 44,
    column: 17,
  });
  assert.equal(v8.at(-1).file, "/repo/app/tests/pages/home.test.js");

  const jsc = parseFrames(JSC);
  assert.equal(jsc.length, 3, "the [native code] frame carries no position");
  assert.deepEqual(jsc[2], {
    file: "lxdev-test://tests/entries/macos.test.ts",
    line: 2548,
    column: 3,
  });
});

test("resolveOrigin skips this package's own frames", () => {
  const origin = resolveOrigin(parseFrames(V8));
  assert.equal(origin.file, "/repo/app/tests/pages/home.test.js");
  assert.equal(origin.line, 12);
});

test("an unparsable stack degrades to unknown rather than throwing", () => {
  assert.deepEqual(parseFrames(undefined), []);
  assert.deepEqual(resolveOrigin([]), { file: "unknown", line: 0, column: 0 });
});

test("the bundle source map moves a frame back to the authored file", async () => {
  // sources[0] maps generated line 1 col 0 -> tests/pages/home.test.ts line 4.
  globalThis.__LINGXIA_TEST_SOURCE_MAP__ = {
    version: 3,
    sources: ["tests/pages/home.test.ts"],
    mappings: "AAGA",
  };
  try {
    const origin = resolveOrigin([
      { file: "lxdev-test://tests/entries/macos.test.ts", line: 1, column: 1 },
    ]);
    assert.equal(origin.file, "tests/pages/home.test.ts");
    assert.equal(origin.line, 4);
  } finally {
    delete globalThis.__LINGXIA_TEST_SOURCE_MAP__;
  }
});

test('an already-mapped source location is never mapped a second time', () => {
  globalThis.__LINGXIA_TEST_SOURCE_MAP__ = { sources:['wrong.ts'], mappings:'AAGA' };
  try {
    const frame = {file:'/repo/tests/input.test.ts',line:1,column:1};
    assert.deepEqual(resolveOrigin([frame]), frame);
  } finally { delete globalThis.__LINGXIA_TEST_SOURCE_MAP__; }
});

test("a one-field map segment still moves the column", () => {
  // Line 1: an unmapped segment at column 1, then mapped ones at columns 3
  // and 5 (source columns 3 and 4).
  globalThis.__LINGXIA_TEST_SOURCE_MAP__ = { version: 3, sources: ["tests/a.test.ts"], mappings: "C,EAAE,EAAC" };
  try {
    const origin = resolveOrigin([{ file: "lxdev-test://tests", line: 1, column: 5 }]);
    assert.deepEqual(origin, { file: "tests/a.test.ts", line: 1, column: 3 });
  } finally {
    delete globalThis.__LINGXIA_TEST_SOURCE_MAP__;
  }
});

test("indexed maps preserve wrapped lines and deltas when blocks are read out of order", () => {
  const file = "lxdev-test://tests";
  const map = {
    sources: ["a.ts", "b.ts"],
    mappings: ";;ACGE,C;;ADEF,EAAC",
    x_lx: { stride: 2, offset: 2, blocks: [[0, 0, 0, 0], [8, 1, 3, 2]] },
  };
  try {
    globalThis.__LINGXIA_TEST_SOURCE_MAP__ = map;
    const at = (line, column) => resolveOrigin([{ file, line, column }]);
    assert.deepEqual(at(5, 3), { file: "a.ts", line: 6, column: 2 });
    assert.deepEqual(at(3, 1), { file: "b.ts", line: 4, column: 3 });
    assert.deepEqual(at(5, 1), { file: "a.ts", line: 6, column: 1 });
  } finally {
    delete globalThis.__LINGXIA_TEST_SOURCE_MAP__;
  }
});
