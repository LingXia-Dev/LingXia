#!/usr/bin/env node
// Usage: verify-view-contract.mjs <x.y.z>, from the repository root with the release tags fetched.
// A host opens only pages of exactly its own View contract, and npm gives an lxapp the newest
// patch of its line: a patch that changed the contract would close every page across the two.

import { execFileSync } from "node:child_process";
import { existsSync, readFileSync } from "node:fs";

const SOURCE = "crates/lingxia-view/src/protocol/generated.rs";

function stop(message) {
  console.error(message);
  process.exit(1);
}

const git = (...args) => execFileSync("git", args, { encoding: "utf8", maxBuffer: 1 << 26 });

function contract(source, where) {
  const read = (name) => new RegExp(`pub const ${name}: [^=]+= "?([^";]+)"?;`).exec(source)?.[1];
  const abi = read("VIEW_ABI");
  const hash = read("VIEW_CONTRACT");
  if (!abi || !hash) stop(`${where}: no VIEW_ABI and VIEW_CONTRACT in ${SOURCE}`);
  return `${abi}/${hash}`;
}

const version = process.argv[2] ?? "";
const parsed = /^(\d+)\.(\d+)\.(\d+)$/.exec(version);
if (!parsed) stop("Usage: verify-view-contract.mjs <x.y.z>");
const [, major, minor, patch] = parsed;

const releases = git("tag", "-l", "lingxia-*")
  .split("\n")
  .map((tag) => /^lingxia-(?:crates|sdk|view)-v(\d+)\.(\d+)\.(\d+)$/.exec(tag))
  .filter(Boolean);
if (releases.length === 0) stop("No release tags here; fetch them (git fetch --tags)");

const [first] = releases
  .filter((release) => release[1] === major && release[2] === minor)
  .sort((a, b) => a[3] - b[3]);
if (!first && patch !== "0") {
  stop(`${version} is a patch, and no release tag of ${major}.${minor} is here to hold it to; fetch them (git fetch --tags)`);
}
const here = contract(readFileSync(SOURCE, "utf8"), "this checkout");
if (first) {
  const released = contract(git("show", `${first[0]}:${SOURCE}`), first[0]);
  if (released !== here) {
    stop(
      `${version} changes the View contract of ${major}.${minor}: ${released} in ${first[0]}, ${here} here.\n` +
        `A host of one opens no GPU page built with the other. Release it as ${major}.${Number(minor) + 1}.0 with a compatible reader, or take the change of contracts/view/ out.`,
    );
  }
}
// Every supported release must retain its reader, including on major bumps.
// The build window may move independently of this execution baseline.
const readerFile = "crates/lingxia-view/src/engine/readers.txt";
const readers = new Set(existsSync(readerFile) ? readFileSync(readerFile, "utf8").split(/\r?\n/) : []);
const targets = JSON.parse(readFileSync("tools/lingxia-cli/src/commands/publish/view-lines.json", "utf8"));
const targetLine = major + "." + minor;
const supported = Object.keys(targets).map(line => line.split(".").map(Number));
const lines = new Map();
for (const release of releases) {
  const [, ma, mi, pa] = release;
  if (!supported.some(([m, n]) => +ma > m || (+ma === m && +mi >= n))) continue;
  if (+ma > +major || (+ma === +major && +mi >= +minor)) continue;
  const line = ma + "." + mi;
  if (!lines.has(line) || +pa < +lines.get(line)[3]) lines.set(line, release);
}
for (const line of Object.keys(targets)) {
  const [ma, mi] = line.split(".").map(Number);
  if (ma > +major || (ma === +major && mi >= +minor)) continue;
  if (lines.get(line)?.[3] !== "0") stop(`Missing first release of ${line}, fetch them (git fetch --tags)`);
}
for (const [line, [tag]] of lines) {
  const prior = contract(git("show", `${tag}:${SOURCE}`), tag);
  if (targets[line] !== prior) stop(`CLI target ${line} must match ${tag} (${prior})`);
  if (prior !== here && !readers.has(`${here} ${prior}`)) {
    stop(`${version} drops the View reader for ${tag} (${prior}). Provide an adapter and render its published runtime in CI.`);
  }
}
if (first && first[3] !== "0") stop(`Missing first release of ${targetLine}, fetch them (git fetch --tags)`);
if (!first) {
  if (targets[targetLine] !== here) stop(`Register ${targetLine} as ${here} in publish/view-lines.json before release`);
  console.log(`${version} is the first release of ${major}.${minor}: its View contract is the line's`);
  process.exit(0);
}

if (targets[targetLine] !== here) stop(`CLI target ${targetLine} must match ${here}`);
console.log(`${version} keeps the View contract of ${first[0]}: ${here}`);
