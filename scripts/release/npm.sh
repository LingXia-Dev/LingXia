#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT_DIR="$(cd "$SCRIPT_DIR/../.." && pwd)"

usage() {
  cat <<'EOF'
Release LingXia npm packages.

Usage:
  scripts/release/npm.sh [--package webview|logic|test|all|liuli] [--publish] [--dry-run]

Options:
  --package <name>  Package set to process (default: all). `liuli` is Liuli's
                    published parts (core, charts, jinshu, huaping, huaping-font), released on their own
                    version line (the Liuli release workflow), after their View SDK; `all` never includes them.
                    A prerelease version publishes under its first identifier
                    as the dist-tag (0.31.0-preview.1 -> `preview`), never `latest`.
  --publish         Publish to npm registry.
  --dry-run         Build, pack and install in a clean project without publishing.
  -h, --help        Show help.
EOF
}

if [[ $# -eq 0 ]]; then
  usage
  exit 2
fi

PACKAGE_SET="all"
PUBLISH=0
DRY_RUN=0
VERIFY_ONLY=0

while [[ $# -gt 0 ]]; do
  case "$1" in
    --package) PACKAGE_SET="${2:-}"; shift ;;
    --publish) PUBLISH=1 ;;
    --dry-run) DRY_RUN=1 ;;
    --verify-inventory) VERIFY_ONLY=1 ;;
    -h|--help) usage; exit 0 ;;
    *) echo "Unknown option: $1" >&2; usage; exit 2 ;;
  esac
  shift
done

if [[ "$PUBLISH" -eq 0 && "$DRY_RUN" -eq 0 ]]; then
  DRY_RUN=1
fi

ALL_TARGETS=("logic" "test" "webview")
LIULI_TARGETS=("liuli-core" "liuli-charts" "liuli-jinshu" "liuli-huaping" "liuli-huaping-font")

case "$PACKAGE_SET" in
  webview) targets=("webview") ;;
  logic) targets=("logic") ;;
  test) targets=("test") ;;
  all) targets=("${ALL_TARGETS[@]}") ;;
  liuli) targets=("${LIULI_TARGETS[@]}") ;;
  *) echo "Unknown package set: $PACKAGE_SET" >&2; exit 2 ;;
esac

pkg_dir() {
  case "$1" in
    webview) echo "$ROOT_DIR/packages/lingxia-webview" ;;
    logic) echo "$ROOT_DIR/packages/lingxia-logic" ;;
    test) echo "$ROOT_DIR/packages/lingxia-test" ;;
    liuli-core) echo "$ROOT_DIR/packages/liuli/core" ;;
    liuli-charts) echo "$ROOT_DIR/packages/liuli/charts" ;;
    liuli-jinshu) echo "$ROOT_DIR/packages/liuli/jinshu" ;;
    liuli-huaping) echo "$ROOT_DIR/packages/liuli/huaping" ;;
    liuli-huaping-font) echo "$ROOT_DIR/packages/liuli/huaping-font" ;;
    *) return 1 ;;
  esac
}

verify_package_inventory() {
  local unmapped=() unreleased=()
  local dir name target
  for dir in "$ROOT_DIR"/packages/lingxia-*/; do
    [[ -f "${dir}package.json" ]] || continue
    name="$(node -p "require('${dir}package.json').name")"
    # View is distributed as the SDK release's development tarball.
    [[ "$name" == "@lingxia/view" ]] && continue
    if ! target="$(pkg_target_for_name "$name")"; then
      unmapped+=("$name")
    elif ! printf '%s\n' "${ALL_TARGETS[@]}" | grep -qx "$target"; then
      unreleased+=("$name")
    fi
  done
  if [[ "${#unmapped[@]}" -gt 0 ]]; then
    echo "Workspace package(s) missing from the npm release inventory: ${unmapped[*]}" >&2
    echo "Add each package to pkg_dir / pkg_target_for_name." >&2
    exit 1
  fi
  if [[ "${#unreleased[@]}" -gt 0 ]]; then
    echo "Workspace package(s) missing from the --package all list: ${unreleased[*]}" >&2
    echo "Add each package to ALL_TARGETS in dependency order." >&2
    exit 1
  fi
}

# The release workflows carry their own NPM_PACKAGES list, used to verify
# versions and to create each package's git tag. A package missing there is
# published untagged and unverified, so hold the two lists to each other.
verify_workflow_inventory() {
  local expected workflow actual
  expected="$(
    for target in "${ALL_TARGETS[@]}"; do
      echo "lingxia-$target"
    done | sort
  )"
  for workflow in "$ROOT_DIR/.github/workflows/npm-release.yml" \
                  "$ROOT_DIR/.github/workflows/create-release-tag.yml"; do
    [[ -f "$workflow" ]] || continue
    actual="$(awk '/^  NPM_PACKAGES:/{f=1; next} f && /^    [a-z]/{print $1; next} f{exit}' "$workflow" | sort)"
    if [[ "$expected" != "$actual" ]]; then
      echo "NPM_PACKAGES in $(basename "$workflow") is out of sync with ALL_TARGETS:" >&2
      diff <(echo "$expected") <(echo "$actual") >&2 || true
      exit 1
    fi
  done
}

pkg_target_for_name() {
  case "$1" in
    @lingxia/logic) echo "logic" ;;
    @lingxia/test) echo "test" ;;
    @lingxia/webview) echo "webview" ;;
    *) return 1 ;;
  esac
}

verify_publish_order() {
  node - "$ROOT_DIR" "${targets[@]}" <<'NODE'
const fs = require("fs");
const path = require("path");
const root = process.argv[2];
const targets = process.argv.slice(3);
const dirOf = {
  logic: "packages/lingxia-logic",
  test: "packages/lingxia-test",
  webview: "packages/lingxia-webview",
};
const nameOf = {};
for (const target of targets) {
  const pkg = JSON.parse(fs.readFileSync(path.join(root, dirOf[target], "package.json"), "utf8"));
  nameOf[pkg.name] = target;
}
const index = Object.fromEntries(targets.map((t, i) => [t, i]));
const problems = [];
for (const target of targets) {
  const pkg = JSON.parse(fs.readFileSync(path.join(root, dirOf[target], "package.json"), "utf8"));
  for (const section of ["dependencies", "peerDependencies", "optionalDependencies"]) {
    const deps = pkg[section];
    if (!deps) continue;
    for (const [dep, spec] of Object.entries(deps)) {
      if (!dep.startsWith("@lingxia/") || typeof spec !== "string" || spec.startsWith("file:")) {
        continue;
      }
      const depTarget = nameOf[dep];
      if (depTarget === undefined) {
        problems.push(`${target} ${section} lists ${dep}, which is not in this release set`);
      } else if (index[depTarget] > index[target]) {
        problems.push(`${target} depends on ${depTarget}, published later`);
      }
    }
  }
}
if (problems.length > 0) {
  console.error("npm publish order is not a valid dependency order:");
  for (const problem of problems) console.error(`  - ${problem}`);
  process.exit(1);
}
NODE
}

npm_package_published() {
  local name="$1"
  local version="$2"
  npm view "$name@$version" version >/dev/null 2>&1
}

# npm checks a package's provenance against `repository.url`, and refuses it only at the real
# publish: a dry run passes without one.
verify_repository() {
  local target dir url
  for target in "${ALL_TARGETS[@]}" "${LIULI_TARGETS[@]}"; do
    dir="$(pkg_dir "$target")"
    url="$(node -p "require('$dir/package.json').repository?.url ?? ''")"
    if [[ "$url" != "https://github.com/LingXia-Dev/LingXia.git" ]]; then
      echo "$dir/package.json: repository.url is \"$url\", expected https://github.com/LingXia-Dev/LingXia.git" >&2
      exit 1
    fi
  done
}

verify_internal_lingxia_versions() {
  local dir="$1"
  node - "$dir" <<'NODE'
const fs = require("fs");
const path = process.argv[2];
const pkg = JSON.parse(fs.readFileSync(`${path}/package.json`, "utf8"));
const sections = ["dependencies", "peerDependencies", "optionalDependencies"];
const mismatches = [];
// Liuli is on its own line: its own packages pin each other with a tilde on
// that line, and it peers @lingxia/* on one minor line, the View contract's.
if (pkg.name.startsWith("@liulidesign/")) {
  for (const section of sections) {
    for (const [name, spec] of Object.entries(pkg[section] ?? {})) {
      const lingxia = /^>=(\d+)\.(\d+)\.0 <(\d+)\.(\d+)\.0$/.exec(spec);
      if (name.startsWith("@liulidesign/") && spec !== `~${pkg.version}`) {
        mismatches.push(`${section}.${name}=${spec} (expected ~${pkg.version})`);
      } else if (
        name.startsWith("@lingxia/") &&
        !(lingxia && lingxia[1] === lingxia[3] && Number(lingxia[2]) + 1 === Number(lingxia[4]))
      ) {
        mismatches.push(`${section}.${name}=${spec} (expected >=M.m.0 <M.m+1.0)`);
      }
    }
  }
  if (mismatches.length > 0) {
    console.error(`ERROR: ${pkg.name}@${pkg.version} internal ranges:`);
    for (const item of mismatches) console.error(`  - ${item}`);
    process.exit(1);
  }
  process.exit(0);
}
if (!pkg.name.startsWith("@lingxia/")) process.exit(0);

// Internal deps must be tilde ranges on the same major.minor line as the
// publishing package: major.minor stays in lockstep across @lingxia/*,
// patch versions may drift per package.
const [major, minor] = pkg.version.split(".");
const expected = new RegExp(`^~${major}\\.${minor}\\.\\d+(-[0-9A-Za-z.]+)?$`);

for (const section of sections) {
  const deps = pkg[section];
  if (!deps) continue;
  for (const [name, spec] of Object.entries(deps)) {
    if (!name.startsWith("@lingxia/")) continue;
    if (name === pkg.name) continue;
    if (!expected.test(spec)) {
      mismatches.push(`${section}.${name}=${spec}`);
    }
  }
}

if (mismatches.length > 0) {
  console.error(`ERROR: ${pkg.name}@${pkg.version} expects internal @lingxia dependencies as tilde ranges on the ${major}.${minor}.x line:`);
  for (const item of mismatches) {
    console.error(`  - ${item}`);
  }
  console.error("Run `scripts/release/version.sh <version>` to resync package versions before publishing.");
  process.exit(1);
}
NODE
}

verify_package_inventory
verify_workflow_inventory
verify_repository

if [[ "$PACKAGE_SET" == "all" ]]; then
  verify_publish_order
fi

if [[ "$VERIFY_ONLY" -eq 1 ]]; then
  echo "npm release inventory is in sync"
  exit 0
fi

# Install the packages/ workspace before building any member. Members carry no
# lockfile of their own: their dev tooling is hoisted to packages/node_modules,
# and the in-repo @lingxia/* links live there too.
install_packages_workspace() {
  local workspace="$ROOT_DIR/packages"
  [[ -f "$workspace/package.json" ]] || return 0
  echo "==> npm install (packages/ workspace)"
  if [[ -f "$workspace/package-lock.json" ]]; then
    (cd "$workspace" && npm ci)
  else
    (cd "$workspace" && npm install)
  fi
}

install_packages_workspace
packed_dir=$(mktemp -d)
trap 'rm -rf "$packed_dir"' EXIT

for target in "${targets[@]}"; do
  dir="$(pkg_dir "$target")"
  name="$(node -p "require('$dir/package.json').name")"
  version="$(node -p "require('$dir/package.json').version")"

  echo ""
  echo "=========================================="
  echo "Processing $name@$version ($target)"
  echo "=========================================="

  if [[ "$PUBLISH" -eq 1 && "$DRY_RUN" -eq 0 ]] && npm_package_published "$name" "$version"; then
    echo "✓ $name@$version already published, skipping"
    continue
  fi

  verify_internal_lingxia_versions "$dir"

  if [[ -f "$dir/package-lock.json" ]]; then
    (cd "$dir" && npm ci)
  else
    (cd "$dir" && npm install)
  fi

  # A bundled lxapp builds through the CLI under `build:lxapp`, kept out of
  # `build` so the workspace-wide `npm run build` never compiles Rust.
  build_script="$(node -p "const s=require('$dir/package.json').scripts||{}; s['build:lxapp']?'build:lxapp':(s.build?'build':'')")"
  if [[ -n "$build_script" ]]; then
    (cd "$dir" && npm run "$build_script")
  fi

  # Publishing the checked tarball bypasses the directory's prepublishOnly hook.
  (cd "$dir" && npm run prepublishOnly --if-present)
  archive=$(node "$ROOT_DIR/scripts/automation/pack-consumer.mjs" "$dir" "$packed_dir")
  if [[ "$DRY_RUN" -eq 1 ]]; then continue; fi

  publish_args=(--access public)
  dist_tag=""
  if [[ "$version" == *-* ]]; then
    dist_tag="${version#*-}"
    dist_tag="${dist_tag%%.*}"
    publish_args+=(--tag "$dist_tag")
  fi
  (cd "$dir" && npm publish "$archive" "${publish_args[@]}")
  echo "✓ Published $name@$version ${dist_tag:+(dist-tag $dist_tag)}"
done

echo ""
echo "✅ npm release script completed."
