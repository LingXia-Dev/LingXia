import { spawnSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const packageDir = resolve(dirname(fileURLToPath(import.meta.url)), "..");

const generatedPath = resolve(packageDir, "src/generated/logic.ts");
const generatedSource = readFileSync(generatedPath, "utf8");
if (generatedSource.includes("/** *")) {
  console.error("Generated declarations contain malformed single-line JSDoc starting with '/** *'.");
  process.exit(1);
}
// A backslash before a backtick in a Rust raw string reaches hovers verbatim.
if (generatedSource.includes("\\`")) {
  console.error("Generated declarations contain an escaped backtick (\\`); write a plain backtick in the Rust source.");
  process.exit(1);
}
// Every subscription is `watch` (state: the current value, then changes) or
// `on<Event>` (events), returns its unsubscribe, and takes `{ signal }`.
const subscriptions = [...generatedSource.matchAll(/^\s+(watch\w*|on[A-Z]\w*)\((.*)\): \(\) => void;$/gm)];
const noSignal = subscriptions
  .filter(([, , params]) => !params.endsWith("options?: SignalOptions"))
  .map(([line]) => line.trim());
if (subscriptions.length === 0 || noSignal.length > 0) {
  console.error(`Subscriptions without { signal } options:\n  ${noSignal.join("\n  ") || "(none found)"}`);
  process.exit(1);
}
const watchNamed = [...generatedSource.matchAll(/^\s+(\w+)\((?:callback|listener|handler)[^)]*\): \(\) => void;$/gm)]
  .map(([, name]) => name)
  .filter((name) => !/^(watch\w*|on[A-Z]\w*)$/.test(name));
if (watchNamed.length > 0) {
  console.error(`Subscriptions must be named watch or on<Event>: ${watchNamed.join(", ")}`);
  process.exit(1);
}

const profile = readFileSync(resolve(packageDir, "src/generated/logic-web.d.ts"), "utf8");
const runtime = readFileSync(
  resolve(packageDir, "../../crates/lingxia-lxapp/src/appservice/js_runtime.rs"),
  "utf8",
);
const webStandards = [
  ["fetch", "http"],
  ["Request", "http"],
  ["Response", "http"],
  ["Headers", "http"],
  ["URL", "url"],
  ["URLSearchParams", "url"],
  ["TextEncoder", "encoding"],
  ["TextDecoder", "encoding"],
  ["AbortController", "abort"],
  ["AbortSignal", "abort"],
  ["Event", "event"],
  ["EventTarget", "event"],
  ["ReadableStream", "stream"],
  ["WritableStream", "stream"],
  ["CompressionStream", "compression"],
  ["DecompressionStream", "compression"],
  ["setTimeout", "timer"],
  ["console", "console"],
  ["crypto", "crypto"],
  ["SubtleCrypto", "crypto"],
];
const missingStandards = webStandards.filter(
  ([name, module]) =>
    !new RegExp(`\\b(?:interface|class|function|var|const|type)\\s+${name}\\b`).test(profile) ||
    !runtime.includes(`"${module}"`),
);
if (missingStandards.length > 0) {
  console.error(
    `Web-standard types/runtime modules are out of sync: ${missingStandards
      .map(([name, module]) => `${name} (${module})`)
      .join(", ")}`,
  );
  process.exit(1);
}

const tsc = process.platform === "win32" ? "tsc.cmd" : "tsc";
const result = spawnSync(tsc, ["-p", "tests/tsconfig.json"], {
  cwd: packageDir,
  stdio: "inherit",
  // Node >= 18.20/20.12 refuses to spawn .cmd files without a shell (CVE-2024-27980).
  shell: process.platform === "win32",
});
if (result.error) throw result.error;
if (result.status !== 0) process.exit(result.status ?? 1);

console.log(`${subscriptions.length} subscriptions are watch or on<Event> and take { signal }.`);
console.log(`Rong Logic Web profile and runtime modules cover ${webStandards.length} standard APIs.`);
