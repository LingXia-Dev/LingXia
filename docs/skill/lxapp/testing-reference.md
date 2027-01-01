# Testing reference

The less common parts of [`lxdev test`](./testing.md). Signatures and options
are on the `@lingxia/test` declarations.

## Locators and actions

- `click` on content inside a control (a checkbox's label) clicks that control.
  `type` inserts at a focused field's selection (replacing it) and at the end
  of an unfocused one. `press` takes navigation keys (Tab, arrows, Home/End,
  Enter/Space, Escape, PageUp/PageDown) and a select's type-ahead letter; a
  character key in a field is `E_NOT_SUPPORTED`, so type it. An Escape the page
  has no use for closes the float around it, as the real key does.
- View pages: `dblclick()` selects the word at the centre of selectable text or
  an editor (a long press on touch); `blur()` takes focus only from an editor
  that holds it; `selection()` reads a focused editor's `[start, end]` or a selectable text's selected range.
- `fill` on a View page's date or time input takes ISO text, and a value past
  `min`/`max` fails naming the bound. `type` into its number field fails at
  once when its keyboard has no such key (`.` in `inputMode="numeric"`).
  Text the page takes back while you `type` fails at once with `E_EDIT_REFUSED`.
  `E_EDIT_FAILED` / `E_EDIT_REFUSED` are message prefixes, not codes:
  `t.reject(…, { message: /E_EDIT_REFUSED/ })`.
- `locator.getByRole(...)` searches inside every match of an un-narrowed
  locator. A View page's `<List>` rows off screen are attached: actions scroll them in,
  text assertions wait until the row draws.
- `.opacity()` is as drawn, ancestors included (`isVisible()` stays true at 0);
  `.touchTarget()` is the box a finger reaches. `scrollIntoView()` before a
  `swipe` or a box check; actions scroll for themselves. A test's scroll is the
  reader's: `scrollEdgeAction` hears `reason: "scroll"`.
- `locator.hover()` moves a mouse onto it on macOS/Windows only;
  `locator.pin({ hover: true })` holds `hover:` styles on every platform until
  `{ hover: false }` or the test's end, sending no pointer events.
- Text matchers and accessible names compare whitespace-normalised text
  without bidi isolates (U+2066–2069).
- `toBeChecked`, `toBeSelected`, `toBeExpanded`, `toBePressed` fail either way
  on an element without that state.

## Gestures

Gestures are real pointer input (a finger on touch hosts, mouse or trackpad on
desktop) injected into the host window, so page chrome handles them as it
would a user's. Points are `[x, y]` in page CSS pixels or a locator (its
centre).

```ts
test('pulling the list refreshes it once', { start: { page: 'feed' } }, async (t) => {
  const pull = await t.app.view.pullToRefresh();            // distance 160, hold 300 ms, release
  expect(pull.refreshed).toBe(true);
  await t.app.view.fling('up', 4000);                       // finger direction, px/s
  await t.app.view.swipe({ from: [200, 600], to: [200, 200], durationMs: 400 });
  await t.app.view.drag(t.app.view.testId('card'), { dx: 0, dy: 120, durationMs: 500 });
  await t.app.view.scrub(t.app.view.testId('plot'), { from: [10, 40], to: [200, 40] }); // in the element's box
});
```

- `t.app.view.tap(locator | [x, y])` is a real OS tap at a locator's settled
  centre. `t.app.view.pinch(locator, { scale })` and `.wheel(locator, { deltaY })`
  resolve after the page heard `end`.
- `t.app.view.touch(at, { press? })` holds a pointer for mid-gesture checks
  (`.moveTo`, `.hold`, `.up`, `.cancel`). On desktop it defaults to trackpad
  fingers, which press nothing at rest: pass `press: true` to hold a slider.
- `pullToRefresh` rejects `E_NOT_SUPPORTED` on a page without a refresh
  indicator; `t.app.view.refreshIndicator()` reads `{ phase, offset }`.
- `t.app.gesture.swipe` / `.edgeBack()` act on the host window in window
  points; a host that cannot inject the system edge gesture rejects
  `E_NOT_SUPPORTED`.
- Each gesture returns `{ input, delivered, … }`; `delivered: 'view'` means the
  host fell back past its input dispatcher. iOS and HarmonyOS take page
  gestures on View pages only.
- On an Android WebView page a locator `click()` or scroll goes to the WebView
  itself, so page chrome never sees it: drive pull to refresh and edge back
  with gestures.
- Declare what a test needs and it skips, with the reason, where the host
  lacks it: `requires: { input: ['touch', 'trackpad'] }`, `{ pointer: 'coarse' }`,
  `{ chrome: true }`, `{ refreshIndicator: true }`, `{ hostInput: true }`. An
  undeclared `E_NOT_SUPPORTED` fails.

## Page look and frames

`t.app.view.environment({ … })` pins the page's look for this test only
(device settings untouched; `null` clears):

- `appearance: 'dark'`, `textScale: 1.3` (up to the lxapp's `maxTextScale`,
  default 2), `contrast: 'high'`.
- `now: <epoch ms>` pins `useNow` and event `timeStamp`.
- `glass: 'solid'` or `'glass'` asks for that look over the device's choice. High contrast, reduced transparency, a
  `solid` theme and CPU drawing stay solid. Dev builds only.
- `still: true` stills motion and holds `useTimer`, `useEvery` and toasts;
  `t.app.view.advanceTime(ms)` moves them, and a canvas `paintFrame` steps with
  `t.app.view.advanceFrames(count, deltaMs)`. `t.app.view.settled()` waits until
  no frame presents for 500 ms.

`t.app.metrics({ windowMs? })` reports frame pacing (p50/p95/p99,
`dropped`, `jank`, `inputToPresent`, `firstPresentMs`, …); `t.app.hud(true)`
draws it over the page. In View code, `measureFrames(ms)` from `@lingxia/view`
resolves with the same numbers for a window it opens now: for an in-app meter,
not a test. Mark a budget missed in a debug build as expected:
`t.fail(reason)` when `(await t.app.metrics()).profile === 'debug'`.

`t.app.view.loseDevice(canvas?)` loses the page's WebGPU devices, or only the
one a canvas locator draws with, which ends every canvas on that device; each
reopens on the next show. It answers `{ devices, canvases }` (each canvas's
`data-testid`, else `aria-label`, else `null`). `(await t.app.metrics()).webgpu`
is `page frame`'s entry: devices, `allocatedBytes`, `lostTotal`, each canvas's frames.
`t.app.view.refuseWebGPU('adapter' | 'device' | null)` makes `requestAdapter()`
resolve null or `requestDevice()` reject on every page, opened later too, until
`null` or the attempt ends.

- Runs leave the window where it is: a View lxapp keeps rendering when covered.
  With a WebView lxapp open, a run brings a minimized or covered window to the
  front at its start, without focus; keep it uncovered (`lxdev host focus`).
- `holdFirstState: 'page-name'` (or a list) holds that page's first state for
  the test, to see the slow-load recovery panel; pair it with `expectPageFailure`.

## Runner device

```ts
test('lays out for compact and regular', async (t) => {
  await t.device.set({ preset: 'phone' });
  await expect(t.app.view.testId('order-detail')).toHaveCount(0);
  await t.device.set({ preset: 'desktop' });
  await expect(t.app.view.testId('order-detail')).toBeVisible();
});
```

- `t.device.set({ preset, posture, orientation })` picks a Runner device by
  form factor (`phone`, `fold`, `trifold`, `pad`, `desktop`) and posture
  (`outer`, `open`, `dual`, `tabletop`); a posture the device lacks fails.
  `t.automation.device` lists presets and sets one by `id`, `appearance`,
  `textScale` or `contrast`; partial.
- Switching between handheld and desktop restarts Logic: assert that state the
  app persists survived.

## Sensors

```ts
test('the bubble rises to the raised edge', async (t) => {
  await t.sensors.pose({ pitchDeg: 30 });
  await expect(t.app.view.testId('tilt')).toHaveText('30°');
});
```

- `t.sensors.pose({ pitchDeg, rollDeg, headingDeg })` turns the phone in 0.2 s and
  resolves once it is there; an angle left out is 0. Pitch and roll are at most 90
  together, so a phone lying face down cannot be posed. Motion, compass, acceleration
  and turning rate all follow. Assert with `expect`, which retries: smoothing and
  `intervalMs` come on top.
- `t.sensors.shake()` is one shake, heard while the page's window has focus. It takes a
  second, so two in a row count as two with the default `cooldownMs` of 800. Wait longer
  between them for a longer one.
- In the Runner the phone lies flat and faces north at first. On a real phone the pose
  takes the place of its sensors for the test. A host without sensors fails with
  `E_NOT_SUPPORTED`: `if (!(await t.app.logic.eval(({ lx }) => lx.supports('device.sensors.motion')))) t.skip('no sensors')`.

## Test clock

```ts
await t.app.clock.install({ now: '2030-01-01T09:00:00Z' });
await t.app.nav.reset({ page: 'status' });          // start the poll on test time
const { fired } = await t.app.clock.tick(9_000);    // three 3 s polls, in order
```

- Logic `Date`, timers and `performance.now()` follow it. Timers fire only
  from `tick(ms)` or `runAll()`; `setSystemTime(t)` moves `Date` alone.
- Install before opening the page: timers started earlier stay real. WebView,
  native work, real requests and route delays keep real time; wait for real
  I/O with `expect.poll`, then tick again.

## Dialogs

`t.app.dialogs` sees the dialogs and toasts the app's Logic opens:

```ts
await t.app.dialogs.answerNextModal({ confirm: true });  // before the tap
await t.app.view.testId('delete').click();
await expect.poll(() => t.app.dialogs.toasts())
  .toContainEqual(expect.objectContaining({ message: 'Deleted' }));
```

- Toasts are recorded and still drawn; never stub `lx.ui.toast`.
- Dialogs and action sheets are drawn unless an answer is queued, so a test can
  tap them (`t.app.feedback.view.testId('lx-modal-confirm')`,
  `'lx-modal-cancel'`, `'lx-action-sheet-item-<i>'`, `'lx-toast'`).
- `answerNextModal` / `answerNextActionSheet({ index } | { cancel: true })`
  answer the next one only; an unused answer fails the test.
  `setAnswerMode({ modals: 'strict' })` fails on any unanswered dialog.

## OS dialogs on screen

```ts
test('saves', { requires: { systemDialogs: true } }, async (t) => {
  await t.app.system.answer('pick.saveFile', {}, { shown: true });  // the app's suggested name
  const doc = await t.app.system.documents.create('in.md', '# hi');
  await t.app.system.answer('pick.file.readwrite', { files: [doc] }, { shown: true });
});
```

- `{ shown: true }` drives the real picker on Android and HarmonyOS phones on USB; desktop
  pickers return plain paths, so tests there use booked answers and `requires.systemDialogs`
  skips. Without it the answer is booked and no picker appears (`pick.saveFile`,
  `pick.file.readwrite`).
- A shown pick takes a `documents.create` document, never a path; documents and saved files
  are removed when the test ends, so a retry creates its own. Use a fresh save name: saving
  over an existing file makes the picker rename it, which fails the test.
- An unused answer, a dialog left up, or an outcome other than the answer fails the test
  with `E_SYSTEM_DIALOG`; `test.fail` absorbs it only with `expected: { code: 'E_SYSTEM_DIALOG' }`.

## Visual baselines

```ts
await t.app.view.environment({ appearance: 'dark', still: true });
await t.visual.shot('home', { mask: [t.app.view.testId('clock')] });
```

- `lxdev test --visual compare` fails a shot that changed against this
  device's baseline at its screen size; a baseline only at another size fails
  as a size mismatch. `--visual accept` makes each pinned shot the baseline
  (old one kept as `.prev`); an unpinned shot is refused.
- A shot of a page with a `<webview>` waits up to 4 s for it to draw, then
  fails `E_INVALID_STATE` with `reason` `'webviewNotReady'`; one that failed or
  was closed is taken empty.
- Baselines live in `~/.lingxia/visual/<app>/<device>/<WxH>/` (`--baseline-dir`).

## Contract checks

```bash
lxdev test tests/ --tag routed --openapi api/openapi.yaml
```

- A routed, patched or mocked response that breaks its OpenAPI 3.x schema
  fails the test `E_OPENAPI_CONTRACT`; a real server's break is a warning.
  Only JSON responses; `$ref`s must be local.
- `expect(value).toMatchSchema('Device')` checks a value against
  `#/components/schemas/Device`. `test.configure({ requires: { openapi: true } })`
  skips a file run without `--openapi`.

## Isolated app data

```bash
lxdev test tests/ --profile empty                 # start empty
lxdev test tests/ --profile auth --profile-save   # reuse, refresh on pass
```

- `--profile empty|NAME|PATH` runs on a throwaway copy of the app's data; the
  developer's data returns after the run. Keep `*.lxstate` snapshots out of
  git: they hold sign-in tokens.
- `{ restoreProfile: true }` rolls data back after that test and starts it on
  `start`; `{ restoreProfile: { keep: ['auth.*'] } }` keeps rotating tokens.
  `t.app.profile.checkpoint()` / `restore(cp)` do it by hand. Both need
  `--profile` and reopen the app.
- A test that relaunches (`start`, `restoreProfile`) begins once the app's own
  start-up `fetch`es are done (up to 10 s, within the test's timeout; SSE is not
  waited for), so its routes meet every read after them. After a manual
  `checkpoint()`/`restore()`, call `await t.app.network.idle()` before routing.

## Secrets

```bash
lxdev test tests/ --secrets-file .env.test     # dotenv, kept out of git
LXDEV_SECRET_API_TOKEN=… lxdev test tests/     # t.arg('API_TOKEN'), shown as ***
```

The command line wins over the file, the file over the environment;
`lxdev test args` shows each value's source.

## Presets

`lxdev.json` in the project root holds `test.entry`, `test.setup`, `test.mock`
(`all` / `none`, the default `--mock`) and named `test.presets` (argument
lists); its `$schema` is
`./node_modules/@lingxia/test/schemas/lxdev.schema.json`.

```bash
lxdev test --preset ci --grep checkout      # preset args, then the command line's
```

- Repeatable flags add up; other command-line flags win.
- Presets are committed: never put `--secret-arg` in one; name a gitignored
  `--secrets-file`.
- `test.setup` modules run before any test file, so one test run alone with
  `--id` sees the globals its imports read.

## Tags and coverage

```ts
test.configure({ tags: ['routed'] });                                   // the whole file
test('lists devices', { tags: ['smoke'], covers: ['DEV-LIST'] }, async (t) => { /* … */ });
```

```bash
lxdev test tests/ --tag '!live'                                    # all but live
lxdev test tests/ --covers-manifest tests/coverage.yaml            # requirements with no passing test
```

- Tag every file: an untagged test matches no `--tag`. `tags`, `covers` and
  `requires` add to the file's.
- `covers` lists the requirement ids a test proves; `id` is the test's own
  stable id, never a requirement id.

## Beyond the page

- `t.app.window.pointer` / `.key` / `.orient('landscape')` drive the native
  window; `t.app.tabBar.tap(label)` and `t.app.chrome.tap(label)` the host bars
  (`app.chrome` bounds are window points).
- `t.automation.lxapp(appId)` is another running lxapp; `t.automation.lxapps`
  covers lifecycle and `applink({ url })`; `t.automation.shell`, `.terminal`,
  `.desktop` exist where the host has them.
- `t.automation.browser` drives external pages (auth and payment callbacks):
  `snapshot()`, then act on its refs, with the waits and failure codes of
  `lxdev browser`.
- Automation types come from `@lingxia/logic/automation`, with camelCase
  fields (`appId`, `rect.centerX`); CLI JSON keeps its wire names.
- Another lxapp's tests run by importing its test files from your entry;
  `skipTestFiles({ 'x.test.ts': 'why' }, { root? })` from `@lingxia/test/runner`
  skips the ones this app cannot run.
