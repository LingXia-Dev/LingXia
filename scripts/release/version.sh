#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT_DIR="$(realpath "$SCRIPT_DIR/../..")"
WORKSPACE_CARGO_TOML="$ROOT_DIR/Cargo.toml"
CLI_CARGO_TOML="$ROOT_DIR/tools/lingxia-cli/Cargo.toml"
LXDEV_CARGO_TOML="$ROOT_DIR/tools/lingxia-devtools-cli/Cargo.toml"
# Showcase native host crate. Its `lingxia`/`lingxia-control-runtime` deps pin a version
# that the local path crates must satisfy, so a missed bump here breaks every
# example build (the patch is dropped and cargo falls back to the registry).
EXAMPLE_HOST_CARGO_TOML="$ROOT_DIR/examples/lingxia-showcase/native/Cargo.toml"

usage() {
  cat <<'EOF'
Update LingXia release versions in one step.

Usage:
  scripts/release/version.sh <version> [--component all] [--dry-run]

Arguments:
  <version>       Semver to apply (for example: 0.5.0)

Options:
  --component     Version scope: `all`, `cli` or `preview`. `cli` moves only the
                  CLI patch line (and the Runner that tracks it) for a standalone
                  hotfix; the workspace, crates, SDK and npm packages stay put.
                  `preview` takes `<workspace version>-<id>.<n>` (0.31.0-preview.1)
                  and moves the CLI/Runner, the bridge it embeds and
                  every @lingxia/* npm package; crates, SDK and minRuntime stay
                  on the workspace version, which a preview does not publish.
                  With `all`: every Rust crate, SDK,
                  CLI/Runner, and npm package moves to one workspace version.
  --dry-run       Print the files that would change without modifying them.
  -h, --help      Show help.

With --component all (default), this updates:
  - workspace.package.version in Cargo.toml
  - workspace crate dependency versions in Cargo.toml
  - lingxia-cli package version and embedded LingXia component versions
  - LingXia Runner crate versions + macOS Info.plist (tracks the CLI version)
  - example native host LingXia crate dependency versions
  - example native host Cargo.lock LingXia package versions
  - example and built-in lxapp.json minRuntime (raised to the new major.minor line)
  - package versions under packages/*
  - internal @lingxia/* package dependency versions in published package.json files
EOF
}

DRY_RUN=0
COMPONENT="all"
VERSION=""

while [[ $# -gt 0 ]]; do
  case "$1" in
    --dry-run) DRY_RUN=1 ;;
    --component)
      if [[ $# -lt 2 ]]; then
        echo "Missing value for --component" >&2
        exit 2
      fi
      COMPONENT="${2:-}"
      shift 2
      continue
      ;;
    --cli-only)
      echo "CLI-only version bumps are disabled; use --component all." >&2
      exit 2
      ;;
    -h|--help) usage; exit 0 ;;
    *)
      if [[ -n "$VERSION" ]]; then
        echo "Unexpected argument: $1" >&2
        usage
        exit 2
      fi
      VERSION="$1"
      ;;
  esac
  shift
done

if [[ -z "$VERSION" ]]; then
  usage
  exit 2
fi

case "$COMPONENT" in
  all | cli)
    if ! [[ "$VERSION" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
      echo "Invalid version: $VERSION (expected x.y.z)" >&2
      exit 2
    fi
    ;;
  preview)
    if ! [[ "$VERSION" =~ ^([0-9]+\.[0-9]+\.[0-9]+)-[0-9A-Za-z]+(\.[0-9A-Za-z]+)*$ ]]; then
      echo "Invalid preview version: $VERSION (expected x.y.z-<id>.<n>)" >&2
      exit 2
    fi
    workspace_version="$(awk '/^\[workspace.package\]/{f=1;next} f&&/^version/{gsub(/[" ]/,"",$0);sub(/version=/,"");print;exit}' "$WORKSPACE_CARGO_TOML")"
    if [[ "${BASH_REMATCH[1]}" != "$workspace_version" ]]; then
      echo "A preview names the workspace version it precedes: expected $workspace_version-<id>.<n>, got $VERSION" >&2
      exit 2
    fi
    ;;
  *)
    echo "Unknown component: $COMPONENT (expected all, cli or preview)." >&2
    exit 2
    ;;
esac

update_workspace_cargo() {
  python3 - "$WORKSPACE_CARGO_TOML" "$VERSION" "$DRY_RUN" <<'PY'
from pathlib import Path
import re
import sys

path = Path(sys.argv[1])
version = sys.argv[2]
dry_run = sys.argv[3] == "1"
text = path.read_text()

workspace_package_re = re.compile(
    r'(^\[workspace\.package\]\n(?:.*\n)*?^version\s*=\s*")[^"]+(")',
    re.MULTILINE,
)
text, pkg_count = workspace_package_re.subn(rf"\g<1>{version}\2", text, count=1)

in_ws_deps = False
out_lines = []
deps_count = 0
for line in text.splitlines(True):
    stripped = line.strip()
    if stripped == "[workspace.dependencies]":
        in_ws_deps = True
        out_lines.append(line)
        continue
    if in_ws_deps and stripped.startswith("[") and stripped != "[workspace.dependencies]":
        in_ws_deps = False

    if (
        in_ws_deps
        and 'path = "crates/' in line
        and 'version = "' in line
        # Match `lingxia`, `lingxia-foo`, `lingxia_foo`, and the bare `lxapp`
        # alias.
        and re.match(r'^(lingxia(?:[_-][a-z0-9_-]+)?|lxapp)\s*=', line)
    ):
        new_line, n = re.subn(r'version\s*=\s*"[^"]+"', f'version = "{version}"', line, count=1)
        line = new_line
        deps_count += n
    out_lines.append(line)

new_text = "".join(out_lines)

if dry_run:
    print(f"would update {path}")
    print(f"  workspace.package.version -> {version}")
    print(f"  workspace dependency versions updated: {deps_count}")
else:
    path.write_text(new_text)
    print(f"updated {path}")
    print(f"  workspace.package.version -> {version}")
    print(f"  workspace dependency versions updated: {deps_count}")
PY
}

# The CLI keeps an explicit package version but releases in lockstep with the
# workspace and its embedded component metadata.
# lxdev ships beside the CLI in its release, and `@lingxia/test` warns when the two differ.
update_lxdev_cargo() {
  python3 - "$LXDEV_CARGO_TOML" "$VERSION" "$DRY_RUN" "$COMPONENT" <<'PY'
from pathlib import Path
import re
import sys

path = Path(sys.argv[1])
version = sys.argv[2]
dry_run = sys.argv[3] == "1"
# A full release puts lxdev back on the workspace line it shares.
value = "version.workspace = true" if sys.argv[4] == "all" else f'version = "{version}"'
text = path.read_text()
package_re = re.compile(
    r'(^\[package\]\n(?:(?!^\[).*\n)*?)^version(?:\.workspace)?\s*=\s*(?:true|"[^"]+")',
    re.MULTILINE,
)
text, count = package_re.subn(rf"\g<1>{value}", text, count=1)
if count != 1:
    raise SystemExit(f"failed to update [package] version in {path}")
if dry_run:
    print(f"would update {path}")
    print(f"  lxdev package version -> {value}")
else:
    path.write_text(text)
PY
}

update_cli_cargo() {
  local cli_version="$VERSION"
  python3 - "$CLI_CARGO_TOML" "$VERSION" "$DRY_RUN" "$COMPONENT" "$cli_version" <<'PY'
from pathlib import Path
import re
import sys

path = Path(sys.argv[1])
version = sys.argv[2]
dry_run = sys.argv[3] == "1"
component = sys.argv[4]
cli_version = sys.argv[5]
text = path.read_text()

package_re = re.compile(
    r'(^\[package\]\n(?:(?!^\[).*\n)*?)^version(?:\.workspace)?\s*=\s*(?:true|"[^"]+")',
    re.MULTILINE,
)
text, package_count = package_re.subn(rf'\g<1>version = "{cli_version}"', text, count=1)
if package_count != 1:
    raise SystemExit(f"failed to update [package] version in {path}")

metadata_count = 0
embedded_keys = {
    "all": ["bridge-version", "rust-crate-version", "sdk-version"],
    # The crates and SDK a preview builds against are the workspace's own.
    "preview": ["bridge-version"],
}.get(component, [])
if embedded_keys:
    for key in embedded_keys:
        pattern = rf'(^\s*{re.escape(key)}\s*=\s*")[^"]+(")'
        text, changed = re.subn(pattern, rf'\g<1>{version}\2', text, count=1, flags=re.MULTILINE)
        if changed != 1:
            raise SystemExit(f"failed to update package.metadata.lingxia.{key} in {path}")
        metadata_count += changed

if dry_run:
    print(f"would update {path}")
    print(f"  lingxia-cli package version -> {cli_version}")
    if embedded_keys:
        print(f"  embedded component versions -> {version} ({metadata_count} keys)")
else:
    path.write_text(text)
    print(f"updated {path}")
    print(f"  lingxia-cli package version -> {cli_version}")
    if embedded_keys:
        print(f"  embedded component versions -> {version} ({metadata_count} keys)")
PY
}

update_package_json() {
  local package_json="$1"
  local rewrite_deps="${2:-1}"
  node - "$package_json" "$VERSION" "$DRY_RUN" "$rewrite_deps" <<'NODE'
const fs = require("fs");
const path = process.argv[2];
const version = process.argv[3];
const dryRun = process.argv[4] === "1";
const rewriteDeps = process.argv[5] === "1";

const pkg = JSON.parse(fs.readFileSync(path, "utf8"));
const sections = ["dependencies", "peerDependencies", "optionalDependencies", "devDependencies"];

pkg.version = version;

function rewriteLingxiaRange(spec, version) {
  if (typeof spec !== "string") return spec;
  if (spec.startsWith("file:")) return spec;

  const match = spec.match(/^(\^|~|>=|<=|>|<|=)?\s*\d+\.\d+\.\d+(-[0-9A-Za-z.]+)?$/);
  if (match) {
    const prefix = match[1] ?? "";
    // Internal npm deps track the patch being published: a later patch on the
    // same minor still satisfies them, an older one must not. Normalize legacy
    // caret ranges because ^1.2.0 would also admit later minor releases.
    if (prefix === "^" || prefix === "~") {
      return `~${version}`;
    }
    return `${prefix}${version}`;
  }

  return spec;
}

if (rewriteDeps) {
  for (const section of sections) {
    const deps = pkg[section];
    if (!deps) continue;
    for (const [name, value] of Object.entries(deps)) {
      if (!name.startsWith("@lingxia/")) continue;
      deps[name] = rewriteLingxiaRange(value, version);
    }
  }
}

// A committed lockfile mirrors the manifest's own version and root deps; npm.sh
// installs such a package with `npm ci`, which fails once the two drift.
const lockPath = path.replace(/package\.json$/, "package-lock.json");
const lock = fs.existsSync(lockPath) ? JSON.parse(fs.readFileSync(lockPath, "utf8")) : null;
if (lock) {
  lock.version = version;
  const root = lock.packages && lock.packages[""];
  if (root) {
    root.version = version;
    for (const section of sections) {
      if (root[section] && pkg[section]) root[section] = pkg[section];
    }
  }
}

if (dryRun) {
  console.log(`would update ${path}`);
  if (lock) console.log(`would update ${lockPath}`);
} else {
  fs.writeFileSync(path, JSON.stringify(pkg, null, 2) + "\n");
  console.log(`updated ${path}`);
  if (lock) {
    fs.writeFileSync(lockPath, JSON.stringify(lock, null, 2) + "\n");
    console.log(`updated ${lockPath}`);
  }
}
NODE

}

update_example_host_cargo() {
  [[ -f "$EXAMPLE_HOST_CARGO_TOML" ]] || return 0

  python3 - "$EXAMPLE_HOST_CARGO_TOML" "$VERSION" "$DRY_RUN" <<'PY'
from pathlib import Path
import re
import sys

path = Path(sys.argv[1])
version = sys.argv[2]
dry_run = sys.argv[3] == "1"
text = path.read_text()

# Derived from the file, not listed here: the example gained a third
# versioned dependency and a two-entry list silently left it behind, which
# then failed to resolve against the freshly bumped crates.
# Path dependencies carry no `version`, so they are skipped by construction.
# Both the table form and the bare string (`lingxia-native-codegen = "0.31.0"`).
count = 0
for pattern in (
    r'(^(?:lingxia[\w-]*|lxapp)\s*=\s*\{[^}\n]*version\s*=\s*")[^"]+(")',
    r'(^(?:lingxia[\w-]*|lxapp)\s*=\s*")[^"]+(")',
):
    text, n = re.subn(pattern, rf"\g<1>{version}\2", text, flags=re.MULTILINE)
    count += n

if dry_run:
    print(f"would update {path}")
    print(f"  example host dependency versions updated: {count}")
else:
    path.write_text(text)
    print(f"updated {path}")
    print(f"  example host dependency versions updated: {count}")
PY
}

# The example and built-in lxapps resolve @lingxia/* from the workspace, and
# the CLI refuses to build an lxapp whose minRuntime is behind the installed
# packages, so every minor bump has to move their minRuntime with it (same rule as
# `lingxia upgrade`: M.m.0, never lowered).
update_example_min_runtime() {
  python3 - "$ROOT_DIR" "$VERSION" "$DRY_RUN" <<'PY'
from pathlib import Path
import re
import sys

root = Path(sys.argv[1])
major, minor = sys.argv[2].split(".")[:2]
line = f"{major}.{minor}.0"
dry_run = sys.argv[3] == "1"


def key(version):
    parts = version.split(".")
    return (int(parts[0]), int(parts[1]))


manifests = (
    sorted(root.glob("examples/*/lxapp.json"))
    + sorted(root.glob("examples/*/lxapp/lxapp.json"))
    + sorted(root.glob("examples/*/browser/lxapp.json"))
    # The terminal settings lxapp the showcase bundles.
    + [root / "examples/lingxia-showcase/terminal-settings/lxapp.json"]
    + [root / "packages/liuli/gallery/lxapp.json"]
    + [root / "lingxia-sdk/fixtures/hello-view/lxapp.json"]
)
# jinshu-showcase is versioned by its owner.
manifests = [m for m in manifests if "jinshu-showcase" not in m.parts]
pattern = re.compile(r'("minRuntime"\s*:\s*")([^"]+)(")')
for manifest in manifests:
    text = manifest.read_text()
    match = pattern.search(text)
    current = match.group(2) if match else None
    if current is None or key(current) >= key(line):
        continue
    if dry_run:
        print(f"would update {manifest}")
    else:
        # Edit the value in place: the manifests are hand-formatted, and a
        # json dump would rewrite every line.
        manifest.write_text(text[: match.start(2)] + line + text[match.end(2) :])
        print(f"updated {manifest}")
    print(f"  minRuntime {current} -> {line}")
PY
}

update_example_host_lock() {
  [[ -f "$EXAMPLE_HOST_CARGO_TOML" ]] || return 0
  [[ -f "$(dirname "$EXAMPLE_HOST_CARGO_TOML")/Cargo.lock" ]] || return 0

  if [[ "$DRY_RUN" -eq 1 ]]; then
    echo "would update $(dirname "$EXAMPLE_HOST_CARGO_TOML")/Cargo.lock"
    echo "  example host lockfile LingXia packages -> $VERSION"
    return 0
  fi

  cargo update \
    --manifest-path "$EXAMPLE_HOST_CARGO_TOML" \
    -p lingxia \
    -p lingxia-control-runtime
}

# Every lockfile that links a workspace package mirrors that package's version:
# the packages/ workspace lock by member name, an lxapp's lock by relative path.
# Bumping only the package.json files leaves those mirrors behind, and the
# runtime then warns that the linked package does not match the CLI.
update_linked_package_locks() {
  python3 - "$ROOT_DIR" "$VERSION" "$DRY_RUN" <<'PY_LOCK'
from pathlib import Path
import json
import sys

root = Path(sys.argv[1])
version = sys.argv[2]
dry_run = sys.argv[3] == "1"

sources = sorted(root.glob("packages/*/package.json"))
names = set()
dirs = set()
for source in sources:
    if not source.is_file():
        continue
    names.add(json.loads(source.read_text())["name"])
    dirs.add(source.parent.name)


def is_local(key, entry):
    # A linked local package carries a version and no registry `resolved`.
    if "version" not in entry or "resolved" in entry:
        return False
    return entry.get("name") in names or Path(key).name in dirs


locks = [root / "packages/package-lock.json"]
locks += sorted(root.glob("examples/*/package-lock.json"))
locks += sorted(root.glob("examples/*/*/package-lock.json"))
locks = [lock for lock in locks if "jinshu-showcase" not in lock.parts]

for lock in locks:
    if not lock.is_file():
        continue
    data = json.loads(lock.read_text())
    changed = [
        key
        for key, entry in data.get("packages", {}).items()
        if is_local(key, entry) and entry["version"] != version
    ]
    if not changed:
        continue
    if dry_run:
        print(f"would update {lock}")
    else:
        for key in changed:
            data["packages"][key]["version"] = version
        lock.write_text(json.dumps(data, indent=2) + "\n")
        print(f"updated {lock}")
    print(f"  linked workspace packages -> {version} ({len(changed)})")
PY_LOCK
}

update_root_lock() {
  [[ -f "$ROOT_DIR/Cargo.lock" ]] || return 0

  if [[ "$DRY_RUN" -eq 1 ]]; then
    echo "would update workspace package versions in $ROOT_DIR/Cargo.lock"
    return 0
  fi

  cargo update \
    --manifest-path "$ROOT_DIR/Cargo.toml" \
    --workspace
}

# The LingXia Runner ships alongside the CLI: runner.sh names the release zip by
# the CLI version, and the runner crate manifests carry "keep in sync with
# tools/lingxia-cli" comments. So the runner tracks the CLI [package] version
# (not the workspace version). This bumps all three runner crates, the workspace
# dependency entry that points at the runner config crate (which update_workspace
# _cargo skips because its path is under tools/, not crates/), and the macOS
# app's Info.plist CFBundleShortVersionString.
update_runner_version() {
  local v="$1"
  local plist="$ROOT_DIR/tools/lingxia-runner/macos/Info.plist"
  local tomls=(
    "$ROOT_DIR/tools/lingxia-runner/macos/native/Cargo.toml"
    "$ROOT_DIR/tools/lingxia-runner/config/Cargo.toml"
    "$ROOT_DIR/tools/lingxia-runner/windows/Cargo.toml"
  )
  python3 - "$v" "$DRY_RUN" "$WORKSPACE_CARGO_TOML" "$plist" "${tomls[@]}" <<'PY'
import re, sys
from pathlib import Path

version = sys.argv[1]
dry = sys.argv[2] == "1"
workspace = Path(sys.argv[3])
plist = Path(sys.argv[4])
tomls = [Path(p) for p in sys.argv[5:]]

pkg_re = re.compile(r'(^\[package\]\n(?:(?!^\[).*\n)*?^version\s*=\s*")[^"]+(")', re.MULTILINE)
for t in tomls:
    text = t.read_text()
    new, n = pkg_re.subn(rf'\g<1>{version}\2', text, count=1)
    if n != 1:
        raise SystemExit(f"failed to set [package] version in {t}")
    if dry:
        print(f"would update {t} -> {version}")
    else:
        t.write_text(new)
        print(f"updated {t} -> {version}")

wtext = workspace.read_text()
wnew, wn = re.subn(
    r'(^lingxia-runner-config\s*=\s*\{[^}\n]*version\s*=\s*")[^"]+(")',
    rf'\g<1>{version}\2', wtext, count=1, flags=re.MULTILINE)
if wn == 1 and not dry:
    workspace.write_text(wnew)
print(f"{'would update' if dry else 'updated'} workspace dep lingxia-runner-config -> {version}" if wn == 1
      else "warning: lingxia-runner-config workspace dep not found")

ptext = plist.read_text()
pnew, pn = re.subn(
    r'(<key>CFBundleShortVersionString</key>\s*\n\s*<string>)[^<]*(</string>)',
    rf'\g<1>{version}\2', ptext, count=1)
if pn == 1 and not dry:
    plist.write_text(pnew)
print(f"{'would update' if dry else 'updated'} {plist} CFBundleShortVersionString -> {version}" if pn == 1
      else f"warning: CFBundleShortVersionString not found in {plist}")
PY
}

# A CLI-only bump touches the CLI package version and the Runner that tracks
# it. The workspace, the crates, the SDK and every npm package stay where they
# are: the CLI patch line moves on its own, and the versions the CLI embeds
# still name the base release it was built against.
if [[ "$COMPONENT" == "cli" ]]; then
  update_cli_cargo
  update_lxdev_cargo
  update_runner_version "$VERSION"
  update_root_lock
elif [[ "$COMPONENT" == "preview" ]]; then
  update_cli_cargo
  update_lxdev_cargo
  update_runner_version "$VERSION"
  while IFS= read -r package_json; do
    update_package_json "$package_json"
  done < <(find "$ROOT_DIR/packages" -mindepth 2 -maxdepth 2 -name package.json | sort)
  update_linked_package_locks
  update_root_lock
else
  update_workspace_cargo
  update_cli_cargo
  update_lxdev_cargo
  update_runner_version "$VERSION"
  update_example_host_cargo
  update_example_host_lock
  update_example_min_runtime

  while IFS= read -r package_json; do
    update_package_json "$package_json"
  done < <(find "$ROOT_DIR/packages" -mindepth 2 -maxdepth 2 -name package.json | sort)
  update_linked_package_locks
  update_root_lock
fi

if [[ "$DRY_RUN" -eq 1 ]]; then
  echo ""
  echo "Dry run complete."
else
  echo ""
  echo "✅ Version updated to $VERSION ($COMPONENT)"
fi
