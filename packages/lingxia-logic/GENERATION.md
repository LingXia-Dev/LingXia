# Type generation

`@lingxia/logic` generates its Logic runtime declarations from the Rust bindings
in `crates/lingxia-logic` with the `rong-typegen` release `Cargo.lock` resolves.

```sh
npm run gen:logic
npm run check:logic
npm run check:quality
```

`gen:logic` installs the pinned generator under the workspace `target/`
directory on first use, then writes `src/generated/logic.ts` and the DOM-free
`src/generated/logic-web.d.ts` runtime profile. Both outputs are committed so
package consumers never need Rust.

The generated module is the only domain declaration file; there are no
per-domain package subpaths. Import reusable shapes from `@lingxia/logic`, and
automation types from `@lingxia/logic/automation`.

Runtime-backed structs/classes come directly from their Rust bindings;
semantic unions, callbacks, handles, and lifecycle contracts live as TS-only
`js_api!` metadata in `crates/lingxia-logic/src/public_types.rs`. Binding-layer
`JS*` class names stay unexported so they do not leak into the public contract.

Rong typegen cannot yet express generic TS-only declaration names or correlated
overloads. The generation prelude therefore holds generic page/storage
contracts plus the `lx.network.download` overloads. It is generator
input, not a second public declaration tree.

`check:quality` verifies the generated JSDoc, subscription shapes, branded
paths, overload resolution, and representative complex return types; a type the
generator drops shows as an `api.json` diff, which `emit-api-json --check` fails on.

The runtime inventory the showcase and `@lingxia/test` walk lives in
`@lingxia/test` (`src/catalogue.ts`, exported from `@lingxia/test/runner`): each
surface's members plus what `api.json` does not know (layer, members injected
only where they apply, fixtures, factories). Its member lists are hand-written
but pinned to these generated types by `Exact` assertions in that package's
`tests/catalogue-gate.ts`, so tsc fails when they drift.

`npm run gen:api` writes the API style baseline and `api.json`: every member of the Logic API (`lx.*`,
`App`, `definePage` and `page.*`, the error helpers) and every named type, with
signatures, docs, tags and a source line. `lingxia api` reads it; the build
copies it to `dist/api.json`, and `check:quality` fails when it is stale.
`check:quality` also fails when `docs/skill` or `docs/view` names a member that
is not in it, or one doc names more than 25 members; `test:types` type-checks
every code example in the doc comments. Names guessed from other runtimes
(`showModal`) map to members in `typegen/api-aliases.json`.

The same check also ties the generated Logic Web declarations (`fetch`, URL,
encoding, abort, streams, timers, console, and related types) to the explicit
`rong_modules::init` array used by the LingXia Logic runtime.

`DirEntry` and `LxFile` are native handles, emitted as interfaces rather than
JavaScript constructor exports. `scripts/refine-web-profile.mjs` refines the
pinned Rong stream declarations with typed controllers and a discriminated
reader result; remove the refinement when the upstream generator covers them.
