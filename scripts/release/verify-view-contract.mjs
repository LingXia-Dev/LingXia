#!/usr/bin/env node
// Usage: verify-view-contract.mjs <x.y.z>, from the repository root with the release tags fetched.
// Every patch must supply the wire and JS imports the first SDK of the line understood.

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
const engine = "crates/lingxia-view/src/engine";
const exportsFile = engine + "/sdk-runtime.exports";
function verifyRuntime(tag, wire) {
  if (!git("ls-tree", "--name-only", tag, "--", exportsFile).trim()) {
    stop(`${tag} has no SDK View export list`);
  }
  if (wire === here) {
    if (git("show", tag + ":" + exportsFile) !== readFileSync(exportsFile, "utf8")) {
      stop(`${version} changes the SDK View exports of ${tag}; give the new runtime a distinct View contract and retain the previous reader`);
    }
  } else {
    const file = `${engine}/sdk-runtimes/${wire.replace("/", "-")}.js`;
    if (!existsSync(file) || git("show", tag + ":" + engine + "/sdk-runtime.js") !== readFileSync(file, "utf8")) {
      stop(`${version} needs the SDK View runtime of ${tag} at ${file} for offline reopen`);
    }
  }
}
if (first) {
  const released = contract(git("show", `${first[0]}:${SOURCE}`), first[0]);
  if (released !== here) {
    stop(
      `${version} changes the View contract of ${major}.${minor}: ${released} in ${first[0]}, ${here} here.\n` +
        `A host of one opens no GPU page built with the other. Release it as ${major}.${Number(minor) + 1}.0 with a compatible reader, or take the change of contracts/view/ out.`,
    );
  }
  verifyRuntime(first[0], released);
}
// Every supported release must retain its reader, including on major bumps.
// The build window may move independently of this execution baseline.
const readerFile = "crates/lingxia-view/src/engine/readers.txt";
const readers = new Set(existsSync(readerFile) ? readFileSync(readerFile, "utf8").split(/\r?\n/) : []);
const { oldest, history: targets } = JSON.parse(readFileSync("tools/lingxia-cli/src/commands/publish/view-lines.json", "utf8"));
const targetLine = major + "." + minor;
if (!/^\d+\.\d+$/.test(oldest)) stop("Missing oldest supported View line");
const [minMajor, minMinor] = oldest.split(".").map(Number);
const lines = new Map();
const latest = new Map();
// Ascending, so each shared wire retains just its newest compatible implementation.
releases.sort((a, b) => a[1] - b[1] || a[2] - b[2] || a[3] - b[3]);
for (const release of releases) {
  const [, ma, mi] = release;
  if (+ma < minMajor || (+ma === minMajor && +mi < minMinor)) continue;
  if (+ma > +major || (+ma === +major && +mi >= +minor)) continue;
  const line = ma + "." + mi;
  if (!lines.has(line)) lines.set(line, release);
  latest.set(line, release[0]);
}
for (const line of new Set([oldest, ...Object.keys(targets)])) {
  const [ma, mi] = line.split(".").map(Number);
  if (ma > +major || (ma === +major && mi >= +minor)) continue;
  if (lines.get(line)?.[3] !== "0") stop(`Missing first release of ${line}, fetch them (git fetch --tags)`);
}
const archived = new Map();
const byHash = new Map([[here.split("/")[1], here]]);
for (const [line, [tag]] of lines) {
  const prior = contract(git("show", `${tag}:${SOURCE}`), tag);
  if (targets[line] !== prior) stop(`CLI target ${line} must match ${tag} (${prior})`);
  const hash = prior.split("/")[1];
  if (byHash.has(hash) && byHash.get(hash) !== prior) stop(`Ambiguous View ABI for contract ${hash}`);
  byHash.set(hash, prior);
  if (prior === here) verifyRuntime(tag, prior);
  else archived.set(prior, latest.get(line));
  if (prior !== here && !readers.has(`${here} ${prior}`)) {
    stop(`${version} drops the View reader for ${tag} (${prior}). Provide an adapter and render its published runtime in CI.`);
  }
}
for (const [wire, tag] of archived) {
  if (contract(git("show", `${tag}:${SOURCE}`), tag) !== wire) stop(`${tag} changed its line's View contract`);
  verifyRuntime(tag, wire);
}
if (first && first[3] !== "0") stop(`Missing first release of ${targetLine}, fetch them (git fetch --tags)`);
if (!first) {
  console.log(`${version} is the first release of ${major}.${minor}: its View contract is the line's`);
  process.exit(0);
}

console.log(`${version} keeps the View contract of ${first[0]}: ${here}`);
