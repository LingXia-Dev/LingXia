# The dev companion protocol

`lingxia dev` may start one **companion** per session: the `companion`
lifecycle of the template the session root's `.lingxia/template.json` names
(managed by `lingxia-cli`), a process that serves
the app's Worker Functions during development. LingXia knows nothing about
Workers — it never parses Function Definitions, a Worker project's files, or
its mock configuration. It reaches the companion only through the messages
below, so a Worker platform can change without a LingXia release. This note is
the contract a companion implements; it has two optional parts, each behind a
capability:

- `scenario.function`: scenario `function` rules (`scenario.*`).
- `mock`: the Function half of the mock selection (`mock.*`, and the
  `session.prepare` `mock` param).

Invariants:

- Nothing of a part is sent without its capability, and nothing is claimed
  partially: a request LingXia cannot carry out in full is refused.
- Rule and selection semantics are exactly those of LingXia's HTTP half, so
  one scenario file or mock command means the same thing for both halves.
- A test owner always sits above `dev`, so a dev scenario never steers a test.
  A run sees the `dev` mock selection like the session does, unless its owner
  has entries of its own (`lxdev test --mock`).
- A failed change leaves the previous rules answering, or keeps Logic network
  admission closed when the outcome is unknown; it never leaves a half-applied
  scenario serving calls.

## Capabilities

A companion lists what it implements in its `hello` `capabilities`, or in
its `session.prepare` result's `capabilities` (the two are merged):
`scenario.function` and `mock`. Nothing of a part is sent without its
capability:

- Without `scenario.function`, every scenario with a `function` rule is
  refused as a whole — by `lxdev mock use` and by `t.scenario.use()` —
  before anything is installed, with a message naming the rules and the
  reason (no companion, or a companion without the capability).
- Without `mock`, the HTTP half of a whole selection applies and one line
  says the Function half was not switched
  (`functions: not switched — this dev session has no companion` /
  `… — the companion does not switch mocks (no 'mock' capability)`).
  A command that named a Function target switches nothing and exits 1.

## Transport

After `session.prepare` the dev server writes `request` frames to the
companion's stdin and reads `response` frames (same `id`) from its stdout,
interleaved with its `event_batch` frames. Frames are the dev-session wire
messages, one JSON object per line. The companion keeps a
request loop running after `session.prepare`; stdin EOF is the shutdown
signal. The server waits up to 15 s for an answer, 60 s for the `dev` owner's
`mock.set`, which may rebuild handlers; a late answer is dropped.

Clients never talk to the companion directly. They send
`session.companion.<method>` to the dev server, which strips the prefix and
forwards the `scenario.*` and `mock.*` methods below (anything else is
`unknown_method`):

- `lxdev mock …` and the Runner's Inspector send `session.mock.*` instead: the
  dev server itself makes each change on both sides (below). A client's own
  request for one side of a change is refused (`one_sided_change`), here and
  under `session.network.*`; it may read, as `lxdev network status` does.
- A host test run (`t.scenario.use()`) sends them up the runtime's dev bridge
  (`lingxia-control-runtime`); the dev server answers
  on the same connection. A host without a dev bridge refuses `function`
  rules and Function targets.
- `session.companion.capabilities` is answered by the server itself:
  `{ companion: bool, capabilities: [..] }`.

A missing companion or capability answers `companion_unsupported`; a
companion error is passed through unchanged (code, message, data).

## `session.prepare`

The first request, after a companion `hello` with `version` 3 (the companion
protocol version; runtimes and clients keep speaking the dev-session protocol
version). A companion with any other version is stopped at its hello. Params:

```json
{ "env": "prod", "mock": "all" }
```

`env` (required) is the app env the session runs (`lingxia dev --env`,
`dev` by default). A companion that serves a local backend for `dev` stays
out of any other env: it answers `{ "active": false }`, starts nothing, and
sets no `runtime_env`, so the runtime calls that env's deployed backend.
LingXia hardcodes no provider: the companion decides. `lingxia dev --mock
all` needs `--env dev`, since mocked Functions live in the local companion.

`mock` (`"all"` or `"none"`) is the session's mock baseline (`lingxia dev
--mock`): it replaces the companion's own configured selection as a whole
for the session, exactly as the companion's own command-line switch would.
Absent means the companion's own default.

The result carries `active`, and when active, the
`runtime_env` LingXia sets for the runtime it starts and restores when the
session ends. `active: false` sets nothing and stops the companion.

## Scenario methods (`scenario.function`)

Types are in `lingxia-control-protocol`.

### `scenario.use`

```json
{ "owner": "test:5b0c…", "scenario": { "name": "Checkout", "variant": "unknown", "source": "checkout" },
  "rules": [ { "function": "orders.submit", "fault": "unknown" },
             { "function": "orders.status", "sequence": [ { "result": { "state": "pending" } },
                                                          { "result": { "state": "paid" } } ] } ] }
```

Install `rules` for `owner`, replacing everything that owner had. `rules` are
the file's `function` rules verbatim, in precedence order (a variant's rules
first); LingXia has already checked their shape. The
companion validates them against its Function Definitions — unknown Function,
`result` not matching the declared type, undeclared `error.code`, an invalid
`match` regex — and either installs all or none: on an error the owner's
previous rules keep answering.

Result: `{ "installed": <count> }`. Rejection: code `invalid_rules`, `data`
`{ "errors": [ { "rule": <0-based position in rules>, "message": "…" } ] }`.
LingXia turns positions into the file's rule numbers and paths
(`rule 3 (variants.unknown.rules[0]) function orders.submit: …`).

A platform that wants editors to complete its Functions generates a schema in
its own project: `allOf` of a `$ref` to the app's installed
`@lingxia/test/schemas/scenario.schema.json` and its own constraints on
`function` rules. LingXia never reads it.

### `scenario.clear`

`{ "owner": "dev" }` → `{ "cleared": bool }`. Clearing an owner with nothing
installed succeeds with `false`.

### `scenario.status`

`{}` → `{ "owners": [ { "owner": "dev", "active": true, "rules": [ { "hits": 2 } ] } ] }`.
`rules` follow the owner's `scenario.use` order; `hits` counts calls a rule
answered. `active` is false while a test owner sits above `dev`.

### `scenario.calls`

`{ "since": <epoch ms>, "owner"?: "test:…", "after"?: <seq> }` →

```json
{ "calls": [
  { "seq": 41, "time": 1727260000000, "function": "orders.submit", "args": { "cart": "c1" },
    "owner": "test:5b0c…", "rule": 0, "outcome": "fault" },
  { "seq": 42, "time": 1727260000200, "function": "orders.status", "outcome": "default",
    "handler": "mock", "noMatch": "rule 1 match.args.id: missing" } ],
  "droppedThrough": 0 }
```

Every Function call since `since` (all owners when `owner` is absent) whose
`seq` is above `after` (default 0), oldest first, bounded by the companion.
`seq` (required) numbers the companion's log from 1, increasing and never
reused, so calls in one millisecond differ. `droppedThrough` (required) is
the highest `seq` the bounded log dropped among calls that started at or
after `since`, whatever their owner or Function; 0 when it dropped none of
them. A test's `waitForCall` resumes by `after` and fails, naming the gap,
when `droppedThrough` passes its cursor. `owner`/`rule` name the rule that answered;
both are absent when the project's own handler did (`outcome: "default"`),
and then `handler` says which one answered, `"mock"` or `"real"` (omit it
without the `mock` capability). `outcome` is `result`, `error`, `fault` or
`default`. `noMatch` explains a call whose Function had rules but none
matched, in the form LingXia uses for HTTP (`rule <position> <path>: <reason>`).

### Rule semantics

Exactly as for `http` rules:

- Rules are tried in order; the first whose `function` equals the call's
  name and whose `match.args` matches answers. None: the mock selection
  below decides (mock or real handler).
- `match.args` is a deep subset: listed object keys must be present and
  match, arrays match element by element with equal length, a
  `"/regex/flags"` string (flags among `imsu`) matches a scalar's text, other
  values by equality. The scenario matcher in `lingxia-control-protocol`
  (feature `scenario-match`) implements exactly this and may be reused.
- Answers: `result` (the Function's return value), `error: { code, … }` (a
  declared business error, delivered as the Function would), `fault:
  "notRun"` (the call fails before the Function runs) or `"unknown"` (the
  call's outcome is lost to the client after it ran), each with an optional
  `delayMs` (≤ 30000).
- `sequence` answers in call order per rule, the last repeating; `times: n`
  retires a rule after n answers.
- Strings may hold `{{now}}`, `{{now±N<unit>}}` (ISO-8601 UTC) and
  `{{nowMs}}`, rendered when the answer is served (units `ms s m h d`).

### Scenario owners

- `dev`: installed by `lxdev mock use`. The dev server clears it when the
  runtime connection drops (a dev scenario fails closed, like its HTTP half),
  and `lxdev mock use` of a file without `function` rules clears it.
- `test:<run id>`: the host installs an empty owner and waits for its
  acknowledgement before evaluating test JavaScript. `t.scenario.use()`
  replaces its rules; the spec's end empties them. The dev server clears the
  owner when it sees the run reach a terminal state, including when startup
  acknowledgement was lost. Cleanup failure stops later test starts.
- A test owner sits above `dev`, even when empty: while one exists, `dev`
  rules stand aside (only the test owner's rules answer; a call they do not
  match goes to the mock selection), and `dev` answers again once the test
  owner is cleared. So a dev scenario never steers a test, and `lxdev test`
  never refuses to start because of one.

## Mock methods (`mock`)

Types are in `lingxia-control-protocol`. The companion
keeps its mock handlers and its configured selection in the Worker project,
in whatever form it likes, and keeps them complete (one mock per Function);
LingXia only switches between them.

### Selection semantics

The same as LingXia's HTTP half (the mock selection type in
`lingxia-control-protocol` implements it and may be reused):

- An *entry* is a whole (`all` or `none` for every Function) or targets
  (`all` or `none` for the named Functions).
- Owners, lowest first: the companion's own configured selection (replaced
  as a whole by the `session.prepare` baseline, when one is set), `dev`,
  `test:<run id>`.
- `mock.set` without `targets` replaces the owner's entries with one whole
  entry; with `targets` it appends a targets entry.
- For one call: take the highest owner that has entries; walk its entries
  newest first; the first
  targets entry naming the Function, or the first whole entry, decides. When
  none of that owner's entries decides, fall to the next owner down; below
  every owner, the configured selection decides.
- A scenario rule answers before any of this; a rule's `continue`-style
  fallthrough (no rule matched) reaches the selection.

### `mock.set`

```json
{ "owner": "dev", "mode": "none", "targets": ["orders.submit"] }
```

`mode` is `all`, `none`, or `default`; `targets` are Function names (absent
for a whole entry; not allowed with `default`). `default` drops the owner's
entries, so the owners below decide — down to the companion's configured
selection. Unknown names reject the whole call, applying nothing: code
`invalid_targets`, `data` `{ "unknown": ["orders.submitt"] }`. Any other error
answer also means the selection is as it was. The call may take seconds (the
companion may rebuild to switch handlers).

`session.mock.select` sends this before it switches HTTP: a refusal leaves
both halves as they were, and an answer that never comes is reported as an
unknown Function state with HTTP unchanged; no test starts until a whole
selection or a reset is confirmed.

Result: `{ "mocked": 7, "total": 12 }` — Functions whose mock handler
answers now, and Functions the project defines.

### `mock.status`

`{}` →

```json
{ "mocked": 7, "total": 12,
  "owners": [ { "owner": "dev", "active": true, "entries": [ { "mode": "none", "targets": ["orders.submit"] } ] } ],
  "handlers": [ { "function": "orders.submit", "mock": false, "hits": 3 } ],
  "reset": "fresh" }
```

`owners` lists the owners that have entries (`active` is false for an owner a
higher one's whole entry hides); `handlers` (optional) says per Function which
handler answers now and how many calls it answered; `reset` says whether
`mock.reset` can start handler memory over (`fresh`) or not (`shared`).
`lxdev mock` prints `functions: 7/12 mocked (orders.submit 3×) — live (lxdev mock all)`:
the layer is the highest active owner with entries (`test:…`, `dev`,
`baseline`, `config`), else the companion's configured selection.

### `mock.reset`

`{ "owner"?: "test:5b0c…" }` → `{ "reset": true }` or
`{ "reset": false, "reason": "…" }`.

Start mock handler memory over (a fresh module instance), for the owner's
calls when one is named. Sent before a test run's code starts and at each of its spec starts
(`owner: "test:<run id>"`) and by `lxdev mock reset` (`owner: "dev"`). A
companion that cannot do it cheaply answers `false` with a reason; LingXia
prints it once per run and goes on.

A `mock.reset` or `mock.set` for a `test:<run id>` owner creates that
owner; while it has no entries, `dev` and the owners below decide as usual.

### Mock owners

- `dev`: set by `session.mock.select`. The dev server drops it
  (`mock.set { owner: "dev", mode: "default" }`) on `session.mock.reset` and
  when the runtime connection drops, like a dev scenario.
- `test:<run id>`: the host creates it (`mock.reset`) before any test code
  runs, sets it whole (`mock.set { owner, mode }`) right after when the run was
  started with `lxdev test --mock`, and drops it (`mock.set { owner, mode:
  "default" }`) at run end. The dev server repeats the drop
  when it sees the run reach a terminal state.
- Handler memory is not preserved across a run: after a run the dev
  handlers may start fresh.

## Lifetime

- The project's `lingxia:prepare` script runs once before the companion
  starts. The companion then keeps generated inputs current, the only project
  files it writes; dev rebuilds never rerun the script.
- The companion keeps overlays and selections in memory.
- It hot-reloads its own mock handlers when their files change.
- When the session ends the companion process ends with it.

## Coordinated scenario changes

A scenario has an HTTP half (in the host) and a Function half (in the
companion), and they must switch together. A change runs in four steps:

1. The dev server has the host validate the file (a dry run).
2. It pauses new Logic network calls with a host-issued scenario generation.
3. It updates the companion.
4. It commits the HTTP rules with that generation. A clear invalidates the
   generation.

| Companion outcome | Meaning | Effect |
| --- | --- | --- |
| `invalid_rules`, `companion_unsupported`, `companion_not_sent` | The previous rules still answer | The change fails, the previous scenario stays whole, admission reopens (`session.network.scenario.resume` with the generation; in test runs without revoking the context). |
| Anything else (`connection_lost`, a timeout, `unavailable`) | The request may have applied | Admission stays closed; a host run revokes the context. |

- `session.mock.clear` asks the companion first, then always clears the host,
  reopening admission. A companion that did not confirm makes the clear
  partial (`partial_clear`, nonzero exit, per-phase results).
- Clearing the rules of a scenario that is being removed still needs an
  acknowledgement: `companion_not_sent` there is a failure. An absent
  companion is `companion_unsupported`, for which clearing is a no-op.
- `session.mock.*` changes run one at a time in the dev server (another gets
  `mock_busy`), never during a test run (`test_run_active`); a test start waits
  up to a minute for the one in progress. A run counts from its start until its
  teardown is through (`session.test.active`), not only while its routes answer.
- A change belongs to the runtime connection it began on. The `dev` owner's
  cleanup is owed from the moment that connection is out: it precedes the next
  change, and a new connection's mocks are loaded after it, or after 20 s.
- `session.mock.status` reads the two sides one after the other: a change in
  between makes it read again, or say `changing`. `functionRulesLeft` tells of
  Function rules whose clear the companion did not confirm.
- Host-run scenario changes and attempt reclamation serialize per run on its
  scenario lock; reclamation reopens only the admission it closed itself.
- There is one product scenario per run, not one Function owner per app;
  replacing its HTTP target replaces the previous app's rules too.
- This covers new Logic fetch/SSE calls. It cannot undo requests already sent.

`lxdev mock reset` requires every participating phase to succeed. A refused
handler reset returns a nonzero exit code and per-phase results; absence of the
mock capability is reported as not applicable, not a successful reset.
