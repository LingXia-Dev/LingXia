# Testing

`lxdev test` runs `@lingxia/test` tests inside the running app or Runner, on a
test worker separate from Logic and WebViews. Tests drive the UI through
`t.app.view` (the current page) and `t.app.page()` (one fixed page), and reach
into Logic with `t.app.logic.eval` only for what the UI cannot show. Every
member is documented on its `@lingxia/test` declaration; flags and exit codes:
`lxdev test --help`. Gestures, clock, dialogs, visual baselines, contract
checks, profiles, secrets, presets and tags: [Testing reference](./testing-reference.md).
Pure Logic and View components: [Unit tests in Node](./unit-tests.md).

## First test

```ts
// tests/pages/notes.test.ts
import { test, expect } from '@lingxia/test';

test('saving a note lists it', { start: { page: 'notes' } }, async (t) => {
  await t.app.view.testId('note-title').fill('Groceries');
  await t.app.view.testId('note-save').click();
  await expect(t.app.view.testId('note-list')).toContainText('Groceries');
});
```

```bash
lingxia dev --background
lxdev test tests/pages/notes.test.ts
```

- `testId('x')` matches `[data-testid="x"]` on the current page and must match
  exactly one element (narrow with `.nth(i)`).
- `{ start: { page, params? } }` relaunches the app on that page before the
  body (like `t.app.nav.reset`), ready after its `onReady`. Neither resets app
  or backend data.
- `expect(locator)` and `expect.poll(() => read())` retry until the matcher
  passes; `expect(value)` checks once; `expect(fn)` takes only `toThrow`.
  `await expect(x)` with no matcher fails. Actions and retries wait 5 s
  (`{ timeout }`); a test has 30 s (`test(title, { timeout }, body)`).
- Await every action: a body that returns while one still runs fails.
- `import { pages } from '@lingxia/test'` lists the pages the lxapp declares (`{ name, path }`, entry
  first) while tests register, for one test per page; `t.app.pages()` is what the running app reports.
- Import `test` by that name and call it directly (`test(…)`, `test.skip(…)`):
  an alias, rename or re-export is refused, since reports read test calls from
  the source.
- The test context has `console`, timers and `fetch`; no app `lx.*`, DOM,
  filesystem, Node built-ins or dynamic `import()`. A View lxapp type-checks
  `tests/` in a generated project; a WebView one in `tsconfig.tests.json`.

## Running

```bash
lxdev test                        # everything (lxdev.json test.entry; else tests/)
lxdev test tests/cart.test.ts:42  # the one test at (or enclosing) line 42
lxdev test --grep "empty cart"    # by title (or --id ID)
lxdev test --changed              # tests the uncommitted work can affect
lxdev test --last-failed          # what failed last time
lxdev test report --failures      # reprint the last run, no session needed
```

Iterate with `--changed` or a file path, fix with `--last-failed`, and run
everything once before pushing.

- Reports go to `test-results/<run-id>/` (`report.html`, `report.json`,
  `junit.xml`); `test-results/latest` is the last run. A failed test prints a
  `Rerun:` line.
- `--changed` picks tests that import a changed file or name its page
  (`'home'`); a page reached only by tapping is missed, so name it. A
  project-wide file runs everything; host Rust and `lingxia.yaml` are ignored,
  so after a host change pick tests with `--grep` or `--tag`.
- `lxdev test list` with a session runs the test modules' top-level code and
  holds the session like a run; without one it reads the source.
- `--retries N` needs `test.reset`; `--shard 1/3` needs separate sessions.
- The app runs in `en-US` unless `--language TAG|auto`; a test's
  `lx.control.preferences.language.set` lasts for that run only.
- `--forbid-only` fails a run that still has a `test.only`; use it in CI.
- A run pauses [auto-reload](../cli/dev-reload.md): keep files setup generates
  outside the watched project.
- Rejections carry stable `TestErrorCode`s (`E_TIMEOUT`, `E_NOT_FOUND` with
  `reason` `'elementNotFound'`, `E_EVAL_SCRIPT`, …). Declare the app's own
  codes to expect them:
  `declare module '@lingxia/test' { interface AppErrorCodes { OVER_QUOTA: true } }`.
- Unattended: `lingxia dev --background`, run, always `lingxia dev stop`; name
  sessions (`--name`) when several share a checkout.

## Common tasks

| Task | API |
|---|---|
| Relaunch, navigate | `t.app.nav.reset({ page })`, `t.app.nav.go({ page } \| { tab })`, `.back(n?)`; `.press('back' \| 'home')` goes through the leave guard |
| Find an element | `t.app.view.testId(id)`, `.css(sel)`, `.getByRole(role, { name })`, `.nth(i)`, `.filter({ hasText })`; [Locators](./testing-reference.md#locators-and-actions) |
| Act | `locator.click()` / `.fill(text)` / `.type(text)` / `.press(key)` / `.selectOption(v)`; [Locators](./testing-reference.md#locators-and-actions) |
| Read once | `locator.textContent()` / `.inputValue()` / `.boundingBox()` / `.count()`; no retry, so assert with `expect(locator)` |
| Assert UI | `expect(locator).toBeVisible()` / `.toHaveText()` / `.toBeChecked()` / `.not` …; `toBeVisible` passes below the fold, `toBeInViewport` does not |
| Another page | `t.app.page({ name })`: [Pages](#pages) |
| Logic or DOM eval | `t.app.logic.eval`, `t.app.view.eval`: [Logic eval](#logic-eval) |
| Wait for a value | `t.waitFor(read, { until })` returns it; `expect.poll(read).toBe(x)` asserts it |
| Expect a rejection | `await t.reject(() => op(), { code?, message? })` |
| Fake Logic `fetch` / `lx.network.sse` | `t.app.network.route(pattern, handler)`: [Faking the network](#faking-the-network) |
| OS pickers, share, open external | `t.app.system.answer(kind, { files \| cancel \| denied … })` before the action; `.requests(kind)` reads what the app asked |
| Swipe, drag, pull to refresh, edge back | `t.app.view.swipe` / `.drag` / `.pullToRefresh`, `t.app.gesture.*`: [Gestures](./testing-reference.md#gestures) |
| Toasts, confirm dialogs, action sheets | `t.app.dialogs`: [Dialogs](./testing-reference.md#dialogs) |
| Logic time | `t.app.clock`: [Test clock](./testing-reference.md#test-clock) |
| Appearance, text size, still motion | `t.app.view.environment({ appearance, still })`: [Page look](./testing-reference.md#page-look-and-frames) |
| Runner device, posture | `t.device.set({ preset, posture, orientation })`: [Runner device](./testing-reference.md#runner-device) |
| Tilt, heading, shake | `t.sensors.pose({ pitchDeg, rollDeg, headingDeg })`, `t.sensors.shake()`: [Sensors](./testing-reference.md#sensors) |
| Screen baselines | `t.visual.shot(name)`: [Visual baselines](./testing-reference.md#visual-baselines) |
| Frame pacing | `t.app.metrics()`, `t.app.hud(true)`: [Page look](./testing-reference.md#page-look-and-frames) |
| Inputs | `t.arg('k')` from `--arg` / `--secret-arg`: [Secrets](./testing-reference.md#secrets) |
| Cleanup, reset | `t.defer(fn)` (LIFO, always runs), `test.afterEach`; `test.reset(fn)` before each attempt |
| Skip, expect failure | `test.skip`, `{ skip: cond ? 'why' : undefined }`, `t.skip(reason)`, `{ requires: { args: ['K'] } }`; `test.fail`, `t.fail(reason)` |
| Tags, file defaults | `test(title, { tags }, body)`, `test.configure({ … })`: [Tags](./testing-reference.md#tags-and-coverage) |
| Group, evidence | `t.step(name, fn)` (one at a time), `t.attach(name, data)` |
| Other lxapps, links, external pages | `t.automation.lxapp(appId)`, `t.automation.lxapps.applink({ url })`, `t.automation.browser`: [Beyond the page](./testing-reference.md#beyond-the-page) |
| Fixtures and service results | test-context `fetch` |

Trigger the behaviour under test through the UI; setup, eval and backend calls
do not replace it. Element boxes are where the element is drawn, mid-transition
included: read a box with `expect.poll` until it settles. Restore shell pins or
device settings a test changes; routes, scenarios, clocks, sensor poses and dialog
answers end with the test.

## Pages

`t.app.view` is whichever page is current at each call. `t.app.page()` binds
one live instance (the current one, or `{ name }` / `{ instanceId }`, waiting
up to 5 s for it to open) and never follows navigation: once that instance is
replaced or closed, every call on the handle rejects. Bind again after
navigating.

```ts
import type devicesPage from '../../pages/devices/index';

const devices = await t.app.page<typeof devicesPage>({ name: 'devices' });
const { devices: list } = await t.waitFor(() => devices.data(), { until: (d) => d.devices.length > 0 });
expect(await devices.actions.rename({ id: list[0].id, name: 'Office' })).toBe(true);
await expect(devices.view.testId('device-name').first()).toHaveText('Office');
```

- `data()` is the Logic `data` as the View receives it. `actions.x(payload?)`
  calls a public action through the page's bridge and resolves when Logic
  settles it; streamed actions are for the View.
- `page.invoke('rename', { payload, timeout: 2_000 })` gives one action its
  own timeout. A timed-out action or eval may still run, so the test fails even
  if it catches it, and the next test starts from a relaunched app.
- A name open more than once rejects; select by `{ instanceId }`
  (`t.app.nav.stack()` lists them).
- Type the handle with the page itself (`typeof page`, as above), or
  `PageDefinition<Data, Actions>` from `@lingxia/logic/page` where the test
  cannot see the Logic file. Shared helpers take `TestApp`, `TestPage<C>` or
  `TestView`.

## Logic eval

```ts
const path = await t.app.logic.eval(({ lx }) => lx.fs.userData);
const label = await t.app.view.eval(({ document }) => document.querySelector('#total')?.textContent);
const slow = await t.app.logic.eval({ timeout: 30_000 }, async ({ lx }, key: string) => lx.storage.get(key), 'cache');
```

- `logic.eval` runs in Logic with `{ lx, appInstance, pageStack, getPage,
  currentPage }`; `view.eval` runs in a WebView page with `{ document, window }`.
- `fn` is sent as source: no test variables, imports or helpers (refused).
  Pass values as extra arguments; arguments and results must be JSON.
- An error thrown in `fn` is `E_EVAL_SCRIPT`; an `lx.*` error keeps its own
  `code`. Default timeout 10 s, clamped to what the test has left.
- `t.waitFor` and `expect.poll` retry a page eval's `TypeError` (not rendered
  yet); a Logic `TypeError` fails at once (override with `retryIf`).

## Faking the network

`t.app.network` answers the app's Logic `fetch` and `lx.network.sse`, and a View page's
`fetch` of an http(s) URL, so tests reach error, loading and streaming states through
the real data layer; never add test hooks to product code. A page's `fetch` reads a
body whole: a route's `sse`, or a mock's `sse`, `hang` or `patchJson`, rejects it.
WebView requests and `<image>`/`<video>` sources are not routed, and hosts outside
the app's [network grant](../native/permissions.md) are never faked.

```ts
test('rename shows the not-implemented error', async (t) => {
  const patch = await t.app.network.route(
    { url: '**/v1/devices/*', method: 'PATCH', times: 1 },
    { status: 501, json: { error: 'not_implemented' }, delayMs: 300 },
  );
  await t.app.network.route('**/v1/clients', { abort: 'failed' });
  await t.app.view.testId('rename-input').fill('Office');
  await t.app.view.testId('rename-save').click();
  await expect(t.app.view.testId('rename-error')).toBeVisible();
  expect((await patch.waitForCall()).body).toEqual({ name: 'Office' });
});
```

- Pattern: a glob from the scheme on (`**` any, `*` no `/`, `{a,b}`; the query
  counts only when the glob has a `?`), a `RegExp`, or
  `{ url, method?, times? }`. The newest matching route wins.
- Handler: fulfill (`status`, `headers`, `body` or `json`, `delayMs`),
  `{ abort: 'failed' }`, `{ continue: true, patchJson? }` (the real response,
  merge-patched), `{ hang: true }`, `{ sequence: [a, b, c] }` (call order, the
  last repeats), or `{ sse: [...] }`.
- `{ sse: [{ event?, data, id? }, { delayMs }, { drop: true }] }` plays a
  stream; without `drop` it stays open. After a `drop`, a reconnecting
  `lx.network.sse` sends `Last-Event-ID`, answered by the next item of a
  `sequence`. The route sees the stream's method and body.
- Answer strings expand `{{now}}`, `{{now-2h}}`, `{{nowMs}}` from real time,
  not the test clock.
- `route.waitForCall()` resolves with the next call not yet returned, including
  one made before the wait. Routes last one test; a failed test's report lists
  the app's last 20 Logic network calls.

### Scenarios in tests

A [scenario file](./mock.md#scenarios) serves tests too, on top of the
session's [mock selection](./mock.md):

```ts
import checkout from '../scenarios/checkout.json';   // resolveJsonModule

const scenario = await t.scenario.use(checkout, { variant: 'unknown' });
await t.app.view.testId('pay').click();
expect((await scenario.waitForCall({ function: 'orders.submit' })).answeredBy).toBe('rule');
```

One scenario per test; a second call replaces it, routes take precedence over
its rules, and `{ app: 'other-app' }` installs its `http` rules for that app.
`lxdev test --record-network DIR` records each test's real traffic (secrets
redacted) as a starting point for scenarios.

## Gotchas

- **Tests share app state.** Nothing resets storage or backend between tests:
  seed and clean up with `t.defer` / `test.reset`, or use
  [`restoreProfile`](./testing-reference.md#isolated-app-data).
- **Page health fails the test.** A page failing (View error, WebView crash),
  a shown View page owing a frame over 1 s, or a page revealed blank fails it
  `E_PAGE_HEALTH`; a test that breaks one on purpose declares
  `{ expectPageFailure: { page: /re/ } }` (or `{ pageHealth: { frameGap: false } }`). A test
  ends once its pages show the frames they owe, so a stall in its last step fails it too;
  `lxdev logs --grep 'frame gap'` says where the time went.
- **Logged errors fail the test.** Any error-level log (native, Logic, page
  `console.error`) is `E_UNEXPECTED_ERROR`; declare intended ones with
  `{ expectErrors: [/did not open/] }`.
- **A failed View page fails fast**: locators and actions reject `E_PAGE_FAILED`
  with the error, not a timeout.
- **`fill` sets text without focusing**: no keyboard, no keyboard avoidance.
  To exercise the keyboard, `click()` then `type()`.
- **`click()` is a real press** where the host injects input: it fails
  `covered:` while a dialog, toast mask or chrome takes the touch there.
  `force: true` skips that check but still presses at the element;
  `performAction('click')` acts without a press.
- **Nav waits for `onReady`** and rejects if the app replaces the page first;
  pass `waitUntil: 'commit'`, then assert the landing page.
- **Hooks are file-scoped**: `test.reset`, `beforeEach`, `afterEach`.
- **Tests run on the device**: `fetch('http://127.0.0.1:…')` is the device's
  loopback; pass reachable fixture URLs with `--arg`. `t.arg('k')` throws when
  missing; pass `{ default }`.
- **An abandoned test stops the run**: the rest are skipped. Await all work.
- **A locked screen**: on macOS and Windows a run goes on while its pages are View
  pages. A WebView page stops it; unlock and rerun. The clipboard, system
  dialogs and web content inside a View page need an unlocked screen. A lock
  during a run fires `onHide` on macOS, not on Windows.
- **Mocks follow the session**: a run sees the selection `lxdev mock`
  shows (the header prints it), unless `lxdev test --mock all|none`, a preset
  or `test.mock` in `lxdev.json` picks one.

## Layout

- `tests/pages/` — one page's behaviour and states.
- `tests/flows/` — cross-page, cross-app and external journeys.
- `tests/api/` — deliberate `lx.*` contract checks.
