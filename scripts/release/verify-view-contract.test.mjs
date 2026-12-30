import assert from "node:assert/strict";
import { execFileSync, spawnSync } from "node:child_process";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";

const script = fileURLToPath(new URL("./verify-view-contract.mjs", import.meta.url));

function repository(t) {
  const root = mkdtempSync(join(tmpdir(), "view-contract-"));
  t.after(() => rmSync(root, { recursive: true, force: true }));
  const git = (...args) =>
    execFileSync("git", ["-c", "user.name=t", "-c", "user.email=t@t", ...args], { cwd: root, stdio: "pipe" });
  git("init", "-q");
  const source = join(root, "crates/lingxia-view/src/protocol/generated.rs");
  mkdirSync(dirname(source), { recursive: true });
  const table = join(root, "tools/lingxia-cli/src/commands/publish/view-lines.json");
  mkdirSync(dirname(table), { recursive: true });
  const targets = (history) => writeFileSync(table, JSON.stringify({ oldest: "0.41", history }));
  targets({});
  const engine = join(root, "crates/lingxia-view/src/engine");
  mkdirSync(engine, { recursive: true });
  writeFileSync(join(engine, "sdk-runtime.exports"), "h");
  writeFileSync(join(engine, "sdk-runtime.js"), "initial");
  return {
    targets,
    contract(hash, abi = 7) {
      writeFileSync(source, `pub const VIEW_ABI: u32 = ${abi};\npub const VIEW_CONTRACT: &str = "${hash}";\n`);
    },
    runtime(names, code) {
      const dir = join(root, "crates/lingxia-view/src/engine");
      mkdirSync(dir, { recursive: true });
      writeFileSync(join(dir, "sdk-runtime.exports"), names);
      writeFileSync(join(dir, "sdk-runtime.js"), code);
    },
    retain(hash, code) {
      const dir = join(root, "crates/lingxia-view/src/engine/sdk-runtimes");
      mkdirSync(dir, { recursive: true });
      writeFileSync(join(dir, hash + ".js"), code);
    },
    reader(pair) {
      const dir = join(root, "crates/lingxia-view/src/engine");
      mkdirSync(dir, { recursive: true });
      writeFileSync(join(dir, "readers.txt"), pair + "\n");
    },
    release(...tags) {
      git("add", "-A");
      git("commit", "-q", "--allow-empty", "-m", "release");
      for (const tag of tags) git("tag", tag);
    },
    verify(version) {
      const run = spawnSync(process.execPath, [script, version], { cwd: root, encoding: "utf8" });
      return { ok: run.status === 0, text: run.stdout + run.stderr };
    },
  };
}

test("a patch whose View contract is not its line's is stopped, and told the version it needs", (t) => {
  const repo = repository(t);
  repo.contract("aaaa");
  repo.release("lingxia-view-v0.40.0");
  repo.release("lingxia-crates-v0.41.0", "lingxia-cli-v0.41.0");
  assert.ok(repo.verify("0.41.1").ok);

  repo.contract("bbbb");
  const changed = repo.verify("0.41.1");
  assert.equal(changed.ok, false);
  assert.match(changed.text, /7\/aaaa in lingxia-crates-v0\.41\.0, 7\/bbbb here/);
  assert.match(changed.text, /Release it as 0\.42\.0/);
  repo.targets({ "0.41": "7/aaaa" });
  assert.equal(repo.verify("0.42.0").ok, false);
  assert.equal(repo.verify("1.0.0").ok, false);
  repo.reader("7/bbbb 7/aaaa");
  repo.retain("7-aaaa", "initial");
  assert.ok(repo.verify("0.42.0").ok);
  repo.release("lingxia-view-v0.42.0");
  assert.equal(repo.verify("1.0.0").ok, false, "a released line needs a historical entry");
  repo.targets({ "0.41": "7/aaaa", "0.42": "7/bbbb" });
  assert.ok(repo.verify("1.0.0").ok);
  assert.equal(repo.verify("0.41.1").ok, false, "old hosts cannot read new modules");
  repo.contract("cccc");
  assert.equal(repo.verify("1.0.0").ok, false, "each decoder needs its own evidence");
});

test("a line is held to its first release, not to its latest", (t) => {
  const repo = repository(t);
  repo.contract("aaaa");
  repo.release("lingxia-view-v0.40.0", "lingxia-view-v0.41.0");
  repo.contract("bbbb");
  repo.release("lingxia-view-v0.41.2", "lingxia-view-v0.41.10");
  assert.equal(repo.verify("0.41.11").ok, false);
  repo.contract("aaaa", 8);
  assert.equal(repo.verify("0.41.11").ok, false, "the ABI is part of it");
  repo.contract("aaaa");
  assert.ok(repo.verify("0.41.11").ok);
});

test("a checkout without the release tags is no proof", (t) => {
  const repo = repository(t);
  repo.contract("aaaa");
  repo.release("lingxia-cli-v0.41.0");
  const run = repo.verify("0.41.1");
  assert.equal(run.ok, false);
  assert.match(run.text, /fetch them/);

  // Some tags, but none of the patch's line: a shallow clone, or a fetch that stopped early.
  repo.release("lingxia-view-v0.40.0");
  const line = repo.verify("0.41.1");
  assert.equal(line.ok, false);
  assert.match(line.text, /no release tag of 0\.41 is here .*fetch them/);
  assert.ok(repo.verify("0.41.0").ok, "a new line has none yet");
});

test("retired lines need no reader, supported lines require the original contract", (t) => {
  const repo = repository(t);
  repo.contract("old");
  repo.release("lingxia-sdk-v0.40.0");
  repo.contract("aaaa");
  assert.ok(repo.verify("0.41.0").ok);
  repo.release("lingxia-sdk-v0.41.1");
  repo.targets({ "0.41": "7/aaaa" });
  assert.equal(repo.verify("0.42.0").ok, false);
  repo.release("lingxia-sdk-v0.41.0");
  assert.ok(repo.verify("0.42.0").ok);
  repo.targets({ "0.41": "7/wrong" });
  assert.equal(repo.verify("0.42.0").ok, false);
});

test("a patch preserves SDK imports and a historical reader retains its runtime", (t) => {
  const repo = repository(t);
  repo.contract("aaaa");
  repo.runtime("h\n", "original");
  repo.release("lingxia-sdk-v0.41.0");
  repo.runtime("h\nnewHook\n", "changed");
  assert.match(repo.verify("0.41.1").text, /changes the SDK View exports/);
  repo.contract("bbbb");
  repo.targets({ "0.41": "7/aaaa" });
  repo.reader("7/bbbb 7/aaaa");
  assert.match(repo.verify("0.42.0").text, /offline reopen/);
  repo.retain("7-aaaa", "original");
  assert.ok(repo.verify("0.42.0").ok);
});

test("shared contracts retain one runtime with the latest patch fixes", (t) => {
  const repo = repository(t);
  repo.contract("aaaa");
  repo.runtime("h", "first");
  repo.release("lingxia-sdk-v0.41.0");
  repo.runtime("h", "second");
  repo.release("lingxia-sdk-v0.42.0", "lingxia-sdk-v0.42.2");
  repo.runtime("h", "fixed");
  repo.release("lingxia-sdk-v0.42.10");
  repo.targets({ "0.41": "7/aaaa", "0.42": "7/aaaa" });
  repo.contract("aaaa", 8);
  assert.match(repo.verify("0.43.0").text, /Ambiguous View ABI/);
  repo.contract("bbbb");
  repo.reader("7/bbbb 7/aaaa");
  repo.retain("7-aaaa", "first");
  assert.match(repo.verify("0.43.0").text, /0.42.10/);
  repo.retain("7-aaaa", "fixed");
  assert.ok(repo.verify("0.43.0").ok);
});
