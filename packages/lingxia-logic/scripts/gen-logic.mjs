import { spawnSync } from "node:child_process";
import { existsSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

import { themeFileTypes } from "../../../contracts/view/theme-file.mjs";
import { refineWebProfile } from "./refine-web-profile.mjs";

const packageDir = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const workspaceDir = resolve(packageDir, "../..");
// The generator reads the binding attributes the build's rong defines, so it is the
// `rong_typegen` Cargo.lock resolves (a crates.io release), or the rev rong is pinned to.
const manifest = readFileSync(join(workspaceDir, "Cargo.toml"), "utf8");
const lock = readFileSync(join(workspaceDir, "Cargo.lock"), "utf8");
const RONG_REV = /rong_core\s*=\s*\{[^}]*rev\s*=\s*"([0-9a-f]{40})"/.exec(manifest)?.[1];
const TYPEGEN_VERSION = /name = "rong_typegen"\nversion = "([^"]+)"\nsource = "registry/.exec(lock)?.[1];
if (!RONG_REV && !TYPEGEN_VERSION) throw new Error("neither a rong rev pin nor a locked rong_typegen release");
const installRoot = join(workspaceDir, "target", "rong-typegen", RONG_REV ?? TYPEGEN_VERSION);
const binary = process.env.RONG_TYPEGEN_BIN || join(installRoot, "bin", process.platform === "win32" ? "rong-typegen.exe" : "rong-typegen");

const outputs = [
  join(packageDir, "src", "generated", "logic.ts"),
  join(packageDir, "src", "generated", "logic-web.d.ts"),
];
// rong-typegen hard-codes a regeneration hint naming a package this
// workspace does not have; rewrite it to the real command.
const UPSTREAM_HINT = "// Do not edit by hand — run `cargo run -p rong_typegen` to regenerate.";
const REGEN_HINT = "// Do not edit by hand — run `npm run gen:logic` in packages/lingxia-logic to regenerate.";
// The `JS*` binding classes are how Rong names the native handles internally.
// Nothing in the public surface refers to them — `lx.media.preview()` and
// friends return the TS-only shapes — so they are dropped rather than kept as
// unreferenced declarations.
const BINDING_CLASS_BLOCK =
  /^export declare class (?:JSMessagePort|JSSurface|JSUpdateManager)\b[^]*?^}\n\n?/gm;

function featureDeclaration() {
  const entries = JSON.parse(readFileSync(join(workspaceDir, "crates/lingxia-logic/src/features.json"), "utf8"));
  const sorted = [...entries].sort((a, b) => a.key.localeCompare(b.key));
  for (const entry of sorted) {
    if (!entry.description) throw new Error(`features.json: ${entry.key} has no description`);
  }
  // A map, not a bare union, so each key carries its description into the editor.
  const members = sorted.map((entry) => `  /** ${entry.description} */\n  '${entry.key}': true;`).join("\n");
  return `/** What \`lx.supports\` answers, one key per capability, rooted at the member it guards. */\nexport interface LxFeatureMap {\n${members}\n}\n\n/** A key \`lx.supports\` answers. */\nexport type LxFeature = keyof LxFeatureMap;\n`;
}

function dropBindingClasses(source) {
  const next = source.replace(BINDING_CLASS_BLOCK, "");
  if (next === source) {
    throw new Error(
      "expected JSMessagePort/JSSurface/JSUpdateManager class exports in generated logic.ts",
    );
  }
  return next;
}

function run(command, args) {
  const result = spawnSync(command, args, { cwd: workspaceDir, stdio: "inherit" });
  if (result.error) throw result.error;
  if (result.status !== 0) process.exit(result.status ?? 1);
}

if (!existsSync(binary)) {
  if (process.env.RONG_TYPEGEN_BIN || process.argv.includes("--no-install")) {
    throw new Error(`type generator is not installed: ${binary}`);
  }
  const source = RONG_REV
    ? ["--git", "https://github.com/LingXia-Dev/Rong.git", "--rev", RONG_REV]
    : ["--version", `=${TYPEGEN_VERSION}`];
  run("cargo", ["install", "rong_typegen", ...source, "--locked", "--root", installRoot]);
}

// The prelude declares the correlated `lx.network.download` and `lx.pick.file` overloads; drop
// the placeholder signatures emitted from the Rust bindings so IDEs never surface `never`.
function dropPreludeOverloadPlaceholders(source) {
  const placeholder = "  download(url: never): never;\n";
  if (source.split(placeholder).length !== 2) {
    throw new Error("gen-logic: expected one `download(url: never): never` placeholder on NetworkApi");
  }
  const pickPlaceholder = "  file(options: never): Promise<never>;\n";
  if (source.split(pickPlaceholder).length !== 2) {
    throw new Error("gen-logic: expected one `file(options: never): Promise<never>` placeholder on PickApi");
  }
  return source.replace(placeholder, "").replace(pickPlaceholder, "");
}

// A `js_method` cannot declare a type parameter, so `LxFile.json` gets its one here.
function jsonGeneric(source) {
  const plain = "  json(): Promise<unknown>;";
  if (source.split(plain).length !== 2) throw new Error("gen-logic: expected one `json(): Promise<unknown>` on LxFile");
  return source.replace(plain, "  json<T = unknown>(): Promise<T>;");
}

// --check is implemented here rather than passed to the binary: the committed
// outputs carry the rewritten hint, which the binary's internal comparison
// would always flag as drift.
const check = process.argv.slice(2).includes("--check");
const before = outputs.map((path) => (existsSync(path) ? readFileSync(path, "utf8") : null));

try {
  run(binary, ["--config", join(packageDir, "typegen.json")]);
  for (const path of outputs) {
    let source = readFileSync(path, "utf8").replace(UPSTREAM_HINT, REGEN_HINT);
    if (path.endsWith("logic.ts")) {
      source = dropPreludeOverloadPlaceholders(jsonGeneric(dropBindingClasses(source)
        .replace(/export declare class (DirEntry|LxFile|FileHandle) \{\n  private constructor\(\);/g, 'export interface $1 {')))
        + themeFileTypes(
          JSON.parse(readFileSync(join(workspaceDir, "contracts/view/schema.json"), "utf8")),
          JSON.parse(readFileSync(join(workspaceDir, "crates/lingxia-theme/packs/default.json"), "utf8")),
        )
        + "\n" + featureDeclaration();
    }
    if (path.endsWith("logic-web.d.ts")) source = refineWebProfile(source);
    writeFileSync(path, source);
  }
} catch (error) {
  outputs.forEach((path, i) => {
    if (before[i] !== null) writeFileSync(path, before[i]);
  });
  throw error;
}

if (check) {
  const stale = outputs.filter((path, i) => readFileSync(path, "utf8") !== before[i]);
  outputs.forEach((path, i) => {
    if (before[i] !== null) writeFileSync(path, before[i]);
  });
  if (stale.length > 0) {
    console.error(
      `generated types are out of date; run \`npm run gen:logic\`:${stale.map((path) => `\n  ${path}`).join("")}`,
    );
    process.exit(1);
  }
  for (const path of outputs) {
    console.log(`${path} is up to date.`);
  }
}

// The declarations are the docs: a member or field without its summary or required tags fails here.
const docRules = ["summary", "type-summary", "throws", "tag-vocabulary", "error-code", "supports-key"];
const docs = spawnSync(process.execPath, [join(packageDir, "scripts/check-api-style.mjs"), `--only=${docRules.join(",")}`], { stdio: "inherit" });
if (docs.status !== 0) process.exit(docs.status ?? 1);
