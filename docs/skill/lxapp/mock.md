# Mocks: who answers the app's calls

The app calls `fetch` (Logic's, or a GPU page's of an http(s) URL), a native
route (`native.notes.list()`), or a Worker Function. In development, for each call:

```text
test route  >  scenario rule  >  selection → mock handler (mocks/) | real backend
```

The first layer that answers wins. Product code never branches on mocks and
never imports them; release builds contain none.

## Where to set it

| Where | Scope |
|---|---|
| `mocks/config.json` | the project default |
| `lingxia dev --mock all\|none` | this session, from its first request; also CI |
| `lxdev mock all\|none [TARGET…]` | live, temporary; `lxdev mock reset` returns to the session's start |

With none of them, everything is real. Tests see the session's selection as it
stands, live changes included; `lxdev test --mock all|none` overrides it for one
run (`--mock session` keeps it when `lxdev.json` sets `test.mock`). Specs add
scenario states with [`t.scenario.use`](#in-tests).

## `mocks/index.ts`: the handlers

The complete set of mock handlers, one per call the app makes, kept for good
so any call can switch to a mock. Split it freely with relative imports inside
`mocks/`.

```ts
import { defineMocks } from '@lingxia/logic/mocks';
import { DEVICES, ME } from './fixtures';

let signedIn = true; // module state

export default defineMocks({
  'POST **/auth/sessions': async (req) => {
    const { email } = await req.json<{ email: string }>();
    if (!email.includes('@')) return { status: 401, json: { reason: 'Check your email.' }, delayMs: 600 };
    signedIn = true;
    return { json: ME };
  },
  'DELETE **/auth/sessions/current': () => { signedIn = false; return { status: 204 }; },
  'GET **/locations/*/clients': () => (signedIn ? { json: DEVICES } : { status: 401 }),
  'GET **/legal-documents': { json: [] },
  'GET **/ai/runs/*/events': { sse: [{ data: { state: 'done' } }, { drop: true }] },
  'GET **/qoe/summary': { continue: true }, // real even under `all`
  'native notes.list': () => [{ id: 1, title: 'Groceries' }],
  'native notes.delete': ({ id }, ctx) => {
    if (id === 7) throw ctx.error('LOCKED');
    return null;
  },
  'native notes.import': async function* () { yield { done: 1, total: 1 }; return { imported: 1 }; },
  'native account.signIn': async function* (_input, ctx) {
    const web = ctx.grantWebDocument('https://id.example/', { callbackUrl: 'my-app://signed-in' });
    yield { source: web.source }; // for the page's <webview>
    return { callback: await web.result };
  },
});
```

- **Keys** are HTTP targets, `'METHOD url-glob'` (`*` for any method; `**` any
  text, `*` no `/`; or `/regex/flags`). A glob without `?` matches any query;
  with one it covers the query too (`/a?page=1`; `/a?` is `/a` without a
  query). They are written out in the default export: no spreads or computed
  keys. The first key that matches answers; `lxdev mock` names a key an
  earlier one hides.
- **Values** are an answer or a handler `(req, ctx) => answer`. An answer is
  a [scenario](#scenarios) `http` answer without `sequence`, `times`,
  `match` or `bodyBase64`: code handles those. `defineMocks` rejects an
  unknown answer key (`delay` for `delayMs`), also in a handler's return. `req` is
  `{ method, url: URL, headers, text(), json() }`; `ctx.fetch` is the
  original `fetch`, so a handler can proxy without being intercepted again.
- **Native keys** are `'native route-glob'` (`*` within a dotted segment, `**`
  across them). The value is the result, or `(input, ctx) => result`; a
  stream route's handler is a generator that yields events and returns the
  result. `throw ctx.error(code, data)` fails the call with the route's own
  error; `ctx.call(input)` reaches the real route. Logic, View and WebView
  calls all pass through these, and the generated native client types them
  per route.
  `ctx.grantWebDocument` gives the page that calls a stream route a web document; `result` is the
  callback URL. A Cancel does not end it: the page taking its `<webview>` away does, or leaving.
  Where no route was called, use `plugin.grantWebDocument`
  ([plugins.md](./plugins.md#mocks-in-the-playground)).
- **Reload.** A dev session follows `mocks/` live, without rebuilding or
  restarting: saves anywhere under it, a `mocks/` created after the start,
  and deleting it (the app then has no mocks). An invalid save keeps the last
  valid handlers; `lxdev mock` then says what is wrong.
- **State.** Module state lives until a save under `mocks/`,
  `lxdev mock reset`, an app restart, or the next test. `lxdev mock` counts
  handler hits since the last of these, and says since when.
- **Errors fail the call, loudly**: a handler that throws or returns no valid
  answer rejects the `fetch` with `TypeError: fetch failed`
  (`error.cause.data.detail` names the handler, and the file and line it threw at). A call sent to mocks with no
  matching key fails the same way, naming the key to add; nothing falls
  through to real. A selected native route with no key fails `E_NOT_FOUND`.
- **Never shipped.** Any build fails when product code imports `mocks/`.
- A GPU lxapp's Logic project includes `mocks/`; a WebView one lists `"mocks/**/*.ts"` in `tsconfig.logic.json` (`lingxia new` does).

## `mocks/config.json`: the project default

```json
{ "$schema": "../node_modules/@lingxia/test/schemas/mock-config.schema.json",
  "mock": "all", "overrides": ["GET **/qoe/*"] }
```

- `all`: mocks answer, `overrides` go real. `none` (the default): real
  answers, `overrides` go to mocks (each must be a key of `mocks/index.ts`).
- HTTP and native targets; a Worker project selects its Functions itself.
- **Native routes under `all`** use the native mocks that exist and fall through to the host's
  route otherwise; a named native target (`'native notes.*'`) is strict, like HTTP.
- **A whole value replaces the layers below entirely**: `--mock none` means
  everything real, whatever the config says, overrides included; a live
  `lxdev mock all` (no targets) likewise. A live change with targets changes
  only those targets, on top of the rest.

## Commands

`lxdev mock --help` lists them (`all`, `none`, `use NAME[:VARIANT]`, `clear`,
`list`, `reset`). A target is `'GET **/qoe/*'`, `'native notes.*'`, or a Worker
Function name (`orders.submit`, switched by the companion).

- A change applies to later calls: pages already loaded keep their data;
  `--restart` on the same command (or `lxdev app restart`) reloads them.
- The Runner's Inspector switches the same things on its Mock tab.
- Nothing can be switched while a test run is active.
- `lingxia dev` and `lxdev mock` print the effective selection and which layer
  set it; `lxdev network status` names who answered each call (route, rule,
  mock or real).

## In tests

- A test answers from the session's selection as it stands, `lxdev mock`
  changes included. To run a whole suite against mocks: `lxdev test --mock all`,
  or `test.mock: "all"` in `lxdev.json`. Functions follow when the companion
  switches mocks.
- Each test starts with fresh handler state. A test adds a scenario with
  `t.scenario.use`: [Scenarios in tests](./testing.md#scenarios-in-tests).
- With `lxdev test --openapi`, a handler's answer is checked like a routed
  one: off the contract, it fails the test with `E_OPENAPI_CONTRACT`.

## Scenarios

A scenario puts the app into a named product state — "gateway offline",
"payment result unknown" — on top of the selection. One file per business
scenario under `tests/scenarios/`. Its name is the path without `.json`.
Use `name` for a display title and `description` for what to check in the app.
Both are optional on a file or a variant. Keep the variant key stable for scripts.
Optional `"entries": [{"label":"Cart","page":"cart"}]` adds Inspector shortcuts.
A variant can replace the list or clear it with `[]`. A shortcut switches to a
tab or opens a page on click. Applying rules never navigates.

The Inspector keeps installed answers until **Apply changes**. For automatic
reinstallation use `lxdev mock use cart:empty --watch`. Changes to other
variants leave the current sequence and limited-use rules alone. **Reset state**
restarts those rules. Match counts track calls, including ones passed through.

```json
{
  "$schema": "../../node_modules/@lingxia/test/schemas/scenario.schema.json",
  "name": "Checkout",
  "rules": [
    { "http": "GET **/cart", "json": { "items": [{ "sku": "A1", "qty": 2 }] } },
    { "http": "PATCH **/devices/*", "match": { "json": { "name": "Office" } },
      "status": 409, "json": { "error": "conflict" } },
    { "native": "notes.delete", "match": { "input": { "id": 7 } },
      "error": { "code": "LOCKED" } },
    { "function": "coupons.apply", "match": { "args": { "code": "SPRING" } },
      "error": { "code": "COUPON_EXPIRED" } }
  ],
  "variants": {
    "paid":    { "rules": [{ "function": "orders.status", "result": { "state": "paid", "paidAt": "{{now-1m}}" } }] },
    "unknown": { "rules": [{ "function": "orders.submit", "fault": "unknown" },
                           { "function": "orders.status", "sequence": [
                               { "result": { "state": "pending" } }, { "result": { "state": "paid" } } ] }] },
    "offline": { "rules": [{ "http": "* **/cart", "abort": "failed" }] }
  }
}
```

Rules are tried in file order (a variant's first); the first that matches
answers, and a call none matches goes to the selection.

| | `http` rule | `native` rule | `function` rule |
|---|---|---|---|
| Target | `"http": "METHOD url-glob"` | `"native": "notes.*"` | `"function": "orders.submit"` |
| Narrow | `match.json`: the request's JSON body | `match.input`: the route's input | `match.args`: the call's arguments |
| Answer | `status`, `statusText`, `headers`, `json` \| `body` \| `bodyBase64`, `contentType`, `delayMs`; or `abort: "failed"`, `hang: true`, `sse: [...]`, `continue: true` (the next layer answers; with `patchJson`, patched) | `result` (with `events: [...]` first, for a stream route) or `error: { code, message?, data? }`; `delayMs` | `result`, `error: { code, … }`, or `fault: "notRun"` / `"unknown"`; `delayMs` |

Every rule also takes `sequence: [answer, …]` (call order, the last repeats),
`times: n` and `note`; an `http` answer's strings expand `{{now}}` / `{{now-2h}}` / `{{nowMs}}`.

- `match` is a deep subset: listed keys must match, arrays match element by
  element, a `"/regex/flags"` string matches a scalar's text.
- Unknown fields are errors, named by path (`variants.paid.rules[0]: …`).
  `use` validates the whole file first; an invalid file leaves the active
  scenario answering.
- A Worker project's CLI may generate a scenario schema with its Functions,
  arguments and error codes; point `$schema` at that file to complete them.
- `function` rules and Function targets need the dev session's companion to
  support them; otherwise nothing of the scenario is installed and the
  message says why.
- To start a scenario from real traffic, run a test with
  `lxdev test --record-network DIR` ([Testing](testing.md)); only `fetch`
  answers become rules.
