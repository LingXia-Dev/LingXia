import assert from "node:assert/strict";
import test from "node:test";
import { checkLayers } from "./check-crate-layers.mjs";

function pkg(name, deps = [], dir = "crates") {
  return {
    name,
    manifest_path: `/repo/${dir}/${name}/Cargo.toml`,
    dependencies: deps.map((dep) => ({ name: dep, kind: null })),
  };
}

test("a crate may depend on its own layer and below", () => {
  const metadata = {
    workspace_root: "/repo",
    packages: [
      pkg("lingxia-lxapp", ["lingxia-service", "lingxia-webview", "lingxia-host-config"]),
      pkg("lingxia", ["lingxia-lxapp", "lingxia-native-macros"]),
    ],
  };
  assert.deepEqual(checkLayers(metadata), []);
});

test("a dependency on a higher layer is reported", () => {
  const metadata = { workspace_root: "/repo", packages: [pkg("lingxia-lxapp", ["lingxia-automation"])] };
  assert.deepEqual(checkLayers(metadata), [
    "lingxia-lxapp (layer 3) depends on lingxia-automation (layer 4), a layer above it",
  ]);
});

test("nothing below the facade may depend on it", () => {
  const metadata = { workspace_root: "/repo", packages: [pkg("lingxia-automation", ["lingxia"])] };
  assert.equal(checkLayers(metadata).length, 1);
});

test("a crate with no layer is reported, tools are not checked", () => {
  const metadata = {
    workspace_root: "/repo",
    packages: [pkg("lingxia-new-thing"), pkg("lingxia-cli", ["lingxia"], "tools")],
  };
  assert.match(checkLayers(metadata)[0], /lingxia-new-thing has no layer/);
  assert.equal(checkLayers(metadata).length, 1);
});

test("dev and build dependencies do not count", () => {
  const lxapp = pkg("lingxia-lxapp");
  lxapp.dependencies.push({ name: "lingxia-automation", kind: "dev" });
  assert.deepEqual(checkLayers({ workspace_root: "/repo", packages: [lxapp] }), []);
});

test("View and the app runtime do not depend on each other", () => {
  const metadata = {
    workspace_root: "/repo",
    packages: [
      pkg("lingxia-view", ["lingxia-lxapp", "lingxia-theme"]),
      pkg("lingxia-view-apple", ["lingxia-view", "lingxia-terminal-config"]),
      pkg("lingxia-logic", ["lingxia-view-android"]),
    ],
  };
  assert.deepEqual(checkLayers(metadata), [
    "lingxia-view depends on lingxia-lxapp, an edge docs/internal/crate-layout.md forbids",
    "lingxia-view-apple depends on lingxia-terminal-config, an edge docs/internal/crate-layout.md forbids",
    "lingxia-logic depends on lingxia-view-android, an edge docs/internal/crate-layout.md forbids",
  ]);
});

test("the fake platform is enabled only from dev-dependencies", () => {
  const fake = (kind) => ({ name: "lingxia-platform", kind, features: ["fake"] });
  const metadata = {
    workspace_root: "/repo",
    packages: [
      { ...pkg("lingxia-lxapp"), dependencies: [fake("dev")] },
      { ...pkg("lingxia-cli", [], "tools"), dependencies: [fake(null)] },
    ],
  };
  assert.deepEqual(checkLayers(metadata), [
    "lingxia-cli enables lingxia-platform/fake outside [dev-dependencies]",
  ]);
});

test("an example's crates/ is not the repository's", () => {
  const metadata = {
    workspace_root: "/repo",
    packages: [pkg("lingxia-example-echo", ["lingxia"], "examples/showcase/crates")],
  };
  assert.deepEqual(checkLayers(metadata), []);
});

test("only lingxia's testing feature turns the fake platform on", () => {
  const metadata = {
    workspace_root: "/repo",
    packages: [
      { ...pkg("lingxia"), features: { testing: ["lingxia-platform/fake"] } },
      { ...pkg("lingxia-lxapp"), features: { testing: ["lingxia-platform?/fake"] } },
    ],
  };
  assert.deepEqual(checkLayers(metadata), [
    "lingxia-lxapp's feature testing enables lingxia-platform/fake; only lingxia/testing may",
  ]);
});
