import assert from "node:assert/strict";
import { afterEach, test } from "node:test";
import { warnVersionSkew } from "../dist/host.js";
import { VERSION } from "../dist/version.js";

const [major, minor, patch] = VERSION.split(".").map(part => Number.parseInt(part, 10));

function warningsFor(cli) {
  globalThis.__LINGXIA_CLI_VERSION__ = cli;
  const warned = [];
  const original = console.warn;
  console.warn = message => warned.push(message);
  try {
    warnVersionSkew();
  } finally {
    console.warn = original;
  }
  return warned;
}

afterEach(() => {
  delete globalThis.__LINGXIA_CLI_VERSION__;
});

test("a CLI on another patch of the same line is not skew", () => {
  assert.deepEqual(warningsFor(`${major}.${minor}.${patch + 3}`), []);
  assert.deepEqual(warningsFor(VERSION), []);
});

test("a CLI on another major.minor warns, naming both versions", () => {
  const [warning, ...rest] = warningsFor(`${major}.${minor + 1}.0`);
  assert.equal(rest.length, 0);
  assert.match(warning, new RegExp(`@${VERSION.replaceAll(".", "\\.")} does not match lxdev ${major}\\.${minor + 1}\\.0`));
  assert.equal(warningsFor(`${major + 1}.${minor}.${patch}`).length, 1);
});
