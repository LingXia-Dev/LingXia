# `lxdev` CLI

`lxdev` works on a session started by [`lingxia dev`](./lingxia.md#lingxia-dev):
it connects, runs one command, prints the result, and exits (except
`logs -f`). It never starts or stops a session.

`lxdev --help` and `lxdev <family> <cmd> --help` are the source of truth for
commands, flags and defaults. This file holds only what they do not say.

## Session selection

Start a session for automation with `lingxia dev --background` and end it with
`lingxia dev stop`. A session lives as long as its `lingxia dev` process;
closing the Runner or quitting a desktop host ends it, while hiding a host to
the tray or closing a mobile app does not.

`lxdev` works from any directory. Inside a project it never falls back to
another project's session; with several candidates it refuses to guess and
prints them for `--session` (or `LXDEV_SESSION`). Only sessions of the same user
on the same machine are reachable. `lxdev status` lists sessions and always
exits 0 (`--json`: `{ "sessions": [...] }`); `lxdev status --check [SESSION]`
probes the session, host and lxapp runtime and exits nonzero unless all are
ready. The host version ends with its View contract (`view 6/3f2a…`): View pages
run only on the identical contract.

## `lxdev app` and `lxdev page`

`lxdev app` is lxapp lifecycle, Logic eval and navigation by page name;
`lxdev page` inspects and drives a View page or a WebView page. Both default to
the current lxapp (`--app`), and `lxdev page` to the current page (`--page`
takes a name or an `instance_id` from `page list`). A native-opened plugin page
(cover, sheet, drawer) is in front of every page, so without `--page` it is the target.

- Destructive actions (`app uninstall`) need `--allow-destructive` or
  `LXDEV_ALLOW_DESTRUCTIVE=1`.
- `page snapshot` prints the page as `browser snapshot` does, a ref per node to act on;
  `--role`/`--name` narrow it, `--since-last` prints what changed. Every page action
  (`click`, `fill`, `type`, `press`, `scroll-to`, `select-option`, `hover`, `check`,
  `uncheck`, `drag`) takes `--ref eN` instead of a selector; `fill --ref e3 TEXT`.
- A ref names a node of that page instance only: after a reload or navigation it answers
  `E_STALE_REF`, take a new snapshot. On a View page a selector matches test ids, roles,
  labels and `data-*` props.
- `page drag` presses with real pointer input and moves onto `--to-ref`/`--to-css` or
  `--by dx,dy`; `page hover` holds until the next hover.
- `page scroll --dy 240` scrolls a WebView down 240 CSS pixels (`--dx` scrolls right).
  On a View page use `page scroll-to SELECTOR` or `page scroll-to --ref eN` to reveal a
  target, or `host gesture swipe` starting inside the scroll region.
- A View page has no DOM: `page eval` is for WebView pages, Logic state is
  `app eval`. `page frame` and `page hud` are for View pages only.
- `page frame`'s `webgpu` is `null` until the page requests a device, then its live
  devices, `allocatedBytes`, `lostTotal` and each canvas's frames in the window.
- On a Runner a View page's `page screenshot` is the simulated device's pixels,
  viewport × the preset's pixel ratio, on any Mac screen.

## `lxdev simulate`

The simulated device and display language, Runner sessions only.

- `--language` shadows the product's display language until the session ends
  and is not saved.
- Switching between desktop and handheld presets restarts Logic, so app state
  resets.
- The capsule follows the host: none on its Control app, always on every other.
- Folding devices are on the macOS and Windows Runners.

## `lxdev sensors`

Moves the phone for what an app reads with `page.sensors`, `useMotion` and `useCompass`. In the
Runner it is the only phone there is: flat and facing north until posed. A real phone's own
sensors are silent from the first `pose` or `shake` to `reset`. A test run resets it too.

```bash
lxdev sensors pose --pitch 30 --roll -10 --heading 90   # top edge raised, right edge raised, facing east
lxdev sensors shake
lxdev sensors reset
```

Refused while a test holds the phone, and on a host without sensors, as most desktops.
A shake reaches a page only while its window has focus: `lxdev host focus && lxdev sensors shake`.

## `lxdev host`

The session's native host windows, chrome, feedback overlay (toasts and
dialogs) and real OS gestures.

- `host focus` brings the window forward without an Accessibility grant.
  On Windows it fails if the system keeps another window in front.
- `host pointer scroll --dy` scrolls down for positive values and up for negative ones.
- Use `host key press h --modifier meta` for Command+H and `host key press tab --modifier shift` for Shift+Tab.
- In the app’s macOS Open and Save panels, `host key press escape` or `desktop key press escape` cancels. Other keys and text fail. Use `lxdev desktop ax invoke` for buttons.
- `host gesture swipe --window` takes window content coordinates. Start over the view to scroll.
- Screenshot JSON returns `window_id`, content size and pixel scale. Pointer
  coordinates are content pixels on Windows and content points on macOS;
  divide Retina screenshot positions by the scale.
- `host applink <url>`: [App links](../app/applinks.md#testing).
- `host system answer <KIND> [--file PATH | --cancel | --deny | --text T]` books the
  app's next dialog of that kind: it answers without showing and starts nothing on the
  phone. Pickers take `--file`; `pick.saveFile` takes one, the path the app then
  writes (an existing file is replaced). Refused while a test run holds the operator.
- `host system snapshot | click --ref eN | fill --ref eN TEXT | dismiss` drive the
  app's OS dialog on screen: Android phones on USB, API 29+ (verified on 31), and
  HarmonyOS phones on USB (file pickers; `fill` is unsupported, since its input goes
  through the clipboard). A ref is never reused; one from an older snapshot is
  `stale`. A permission prompt or share sheet only dismisses; with TalkBack on, taps
  are refused. A locked phone is `unavailable`.
- On an iPhone on USB they answer the app's camera and microphone prompts: `snapshot`,
  then `click` the button's ref. Other prompts are answered on the phone. The first use
  builds the operator with the app's signing team; `host doctor` names a setting to change.
- On Android these verbs hold the phone's one UiAutomation client until 60 s after the last
  one: `uiautomator dump` fails meanwhile. `host doctor` row `system` shows it.

## `lxdev browser`

The host app's browser tabs, including URL surfaces.

```bash
lxdev browser snapshot                          # roles, names, states, a ref (e12) per element
lxdev browser fill --ref e3 --text ada@example.com
lxdev browser click --ref e9 --snapshot diff    # prints what the click changed
```

Actions wait until the element is visible, enabled, stable and uncovered
(`--timeout-ms`). Failures carry a `code`: `not_found`, `stale_ref`,
`not_visible`, `disabled`, `covered` (names the cover's ref), `not_editable`,
`timeout`. A ref dies with its document: snapshot again after navigating.
`browser wait` takes one condition: `--loaded`, a selector, `--js`, `--url`,
`--url-contains`, or `--navigation` (with `--loaded`, until the new document
loads).
On macOS, `hover` fires the events but cannot apply `:hover` styles.

## `lxdev mock` and `lxdev network`

`lxdev mock` sets who answers the running app's calls for the whole session:
[Mocks → Commands](../lxapp/mock.md#commands).

```bash
lxdev network status              # who answered each call; what reached the network
lxdev network capture start       # then: capture stop r.json | r.har
```

`capture stop` writes HAR to a `.har` path and the request JSON to any other.
Read the JSON: bodies are parsed and secrets redacted. Page WebViews do not
reach the network (`connect-src 'none'`).

## `lxdev test`

Runs the project's tests in the session: [Testing](../lxapp/testing.md).

## `lxdev logs`

An `--app` filter matches the recorded app id, not the current live app.
Following ends with this session; it never attaches to a later one.

## `lxdev desktop`

Local desktop inspection and input, independent of a dev session. Destructive
actions need `--allow-destructive`. On Windows, input goes to the foreground
window (a `--window` target is activated first). Prefer `browser` or `page`
for web content, `host` for the session's native host, and `desktop` for other
OS chrome.

## JS contexts

| Command | Runs in | Sees |
|---|---|---|
| `app eval` | Logic runtime | app state, `lx.*` — no DOM |
| `page eval` | page WebView | rendered DOM, `window` — no app state |
| `browser eval` | a browser tab | that tab's DOM |

A script is an expression or a function body using `return` / `await`; return
a serializable value. Navigate with `app nav`, and trigger user behaviour with
`page click`. `app eval` names the lxapp it ran in on stderr and warns when
several are live; pass `--app` then.

## Output

Eval and query return JSON; eval emits nothing for `null`. Structured failures
keep the host error in `error.domain`. A nonzero exit can mean partial
completion: read the result before retrying a mutation.

## Symptoms

| Symptom | Fix |
|---|---|
| `No running app session for this project` | Start one with `lingxia dev` in the project. |
| `Several dev sessions could be meant` | Add `--session <name\|target\|target@dir\|#>` from the printed table. |
| `minRuntime` / `host SDK` / `dev protocol` outside what this lxdev speaks | Run the printed fix. See [compatibility](./lingxia.md#lingxia-dev). |
| `eval` returns nothing / wrong scope | Wrong JS context — see [JS contexts](#js-contexts). |
| Commands connect but hang | `lingxia dev stop` from the project, then `lingxia dev` again. |
| `lxdev desktop window focus` asks for Accessibility again after `lxdev` was rebuilt | For the session's own window use `lxdev host focus`, which needs no grant. |
