# View authoring contract

What a View page may contain and how the build checks it before native code
runs it. Renderer internals: [view-renderer.md](view-renderer.md); styling:
[view-styling.md](view-styling.md); motion: [view-animation.md](view-animation.md);
wire bounds: [view-engine-limits.md](view-engine-limits.md).

Invariants:

- `contracts/view/schema.json` is the single admission contract. The compiler
  audit, the runtime, the native decoder and every platform adapter read
  generated copies of it; none keeps its own list of tags, props or styles.
- A page that fails the audit produces no module.
- Native validates a module's banner before running any author code.

## Contract package

`contracts/view/` holds `schema.json` (tags, fields, CSS-named style,
elements, limits, roles), the TypeScript hook and data type declarations, and
the code and reference generator (Rust, JS, Java, Swift and ArkTS outputs, plus
`docs/view/reference` and [view-engine-limits.md](view-engine-limits.md)).
The contract generator's `--check` mode and the contract tests fail on drift
in either direction.
`check-style.mjs` holds the published contract (`api.json`, the declarations,
the hints, the View docs) to the house rules of the View API review: summaries,
one doc comment per declaration, `px` as the only length word, `…Ms`
durations, `void` handlers, hint targets that exist. Findings that
predate a rule sit in `style-baseline.json`; CI fails on a new one and on a
baseline entry that no longer fires.

Handler naming, checked there: `onChange`, `onChangeEnd` and `on<Prop>Change`,
where `<prop>` is a prop of the same element, take the value. Text fields also
pass a `TextChangeEvent` to `onChange`. Every other
`on<X>` takes one exported `<X>Event` (or `<Element><X>Event`, as
`ImageLoadEvent`) extending `TimeStamped`. Shared types are the exceptions:
`FocusChangeEvent`, `EditorCommandEvent`, `VideoEvent`, `VideoTimeEvent`, and `PointerInputEvent` and
`WheelInputEvent`, which keep their names because the web's `PointerEvent` and
`WheelEvent` have other shapes. A callback the element waits on is
`<x>Action` (`scrollEdgeAction`): it takes the same one `<X>Event` and may
return a Promise the element holds off for; an `on<X>` never does. The suffix
is reserved for such callbacks. Event fields take the web's names where the web
has the field (`shiftKey`, `detail`, `pointerType`, `deltaX`).

The `@lingxia/view` package:

| Area | Owns |
| --- | --- |
| Compiler | TSX audit, JSX source annotation, Tailwind lowering, stylesheet loading, the module banner |
| Runtime | render state, JSX arena, hooks, the action bridge, element resolution, wire encoding |
| Style | class cascade and author-style lowering |
| `@lingxia/view` | the public entry |
| `@lingxia/view/jsx-runtime`, `jsx-dev-runtime` | the automatic JSX runtime and the `JSX` types |
| `src/internal.js` | the host protocol the native session bundles and the package tests import; not an export |

The compiler injects only the JSX factory into a page and emits classic `h` calls, whatever
tsconfig a file sits under. Authors type-check with `jsxImportSource: "@lingxia/view"`, whose
`jsx-runtime` carries the `JSX` namespace (never a global). A package shipped already compiled
may import `@lingxia/view/jsx-runtime`; the compiler resolves it, like `@lingxia/view`, to its own
copy or the shared chunk, so every node comes from one arena.

### Compiler hosts

The compiler runs in two hosts, and its modules reach either only through
`compiler/host.mjs` (files, paths, hashing, parsing, resolving, bundling):

- **Node** runs `compiler/` as published: the package tests, `lxappPages`, the
  feedback and fixture build scripts.
- **The `lingxia` CLI** runs `engine/engine.js` in its embedded JS engine, with
  no Node. `scripts/build-engine.mjs` builds it on `npm install` (`prepare`)
  and `npm pack`, swapping in `compiler/host-engine.mjs`, whose calls the CLI
  serves as `globalThis.__lxHost`. The CLI loads the engine of the project's
  own `@lingxia/view`, so the compiler, its contract and the runtime it bundles
  are always one release, whichever CLI builds them.

`engine/manifest.json` carries `ENGINE_ABI` and a fingerprint of the package
files the engine took in. The CLI refuses an ABI outside the set it serves and
an engine whose fingerprint no longer matches the sources beside it: after
editing the compiler in a checkout, `npm run prepare` rebuilds it.
`ENGINE_ABI` versions both directions, the `__lxHost` calls and the CLI's
`buildPages` call. A minor line freezes it; a patch may add only a call the
engine can do without, so a CLI serves every patch of a line it serves.

## Elements and props

Each entry in the schema's `elements` table lists its children kind (`any`,
`content`, `runs`, `none`), its props, an optional binding (`bind`, or `value`
plus `onChange`, the `BindingProps` forms; the overlays' `open`/`bind` are `OpenProps`) and the style groups it renders. Beside `bind`, the
event handler hears each change after the cell has taken it, and may rewrite the
cell. An editor's commands (`focus`, `setSelection`, `replaceRange`,
`showPicker`) live on its `useEditor()` handle, attached with `ref`, and work
with all three binding forms: a controlled `replaceRange` writes through
`onChange` and its caret request rides the render that brings the value back. `view` is a
column. Controls take `disabled`; there is no `enabled`. Grid tracks, line
clamps and image fit are style (`gridTemplateColumns`, `lineClamp`,
`objectFit`), not props.

Empty strings, booleans and nullish children render nothing, so
`{text && <x/>}` is safe. Composed buttons and checkboxes may contain
noninteractive content; inline text among element children becomes text
nodes. A button or checkbox holding only another control fails with
`VIEW_BUTTON`: it would be a second target for one action.

A `<dialog>` and an auto or manual popover never sit inside a pressable
control (button, checkbox, switch), open or closed (`VIEW_BUTTON`): their
panels hold controls and take focus. A `mode="hint"` popover may. A top-layer
box sits outside the control it is written in: it is not owned by it (name,
content digest, press), takes none of its `group-active:` paint or its
opacity and transform, and a press on it is not on the control. Inside a
control a hint opens under a resting pointer on its trigger; a held finger is
the control's press or menu, so it never opens on touch; a key reaches it only
through a nested control that names it, which it then describes; a text or
view trigger's hint is not read, its `aria-label` is. Names and descriptions
built from content read a descendant's `aria-label` (or image `alt`) in place
of its subtree, skip author-hidden and top-layer subtrees, and still read
nodes merged into a control. `lingxia check` reports such overlays written
inside a control in the same JSX; what a component renders is caught at run
time.

Input props carry schema rules enforced by the runtime and the compiler alike:
`middleButton` needs `onPointer`. `multiPointer` needs `onPointer` and never sits with `onPinch`; `pointerHold` needs `onPointer`
and never sits with `onContextMenu`; `pointerAxis` needs `onPointer`
or `onWheel`; `onPinch` needs `aria-label`; `onPinch` and `onWheel` only on `view`, `vector` and
`canvas` (elsewhere `VIEW_PROP` says to wrap it in a `<view>`), and inside a composed button
`VIEW_BUTTON`.

### No `<audio>`

The View has `<video>` and no `<audio>`, on purpose. A video is a picture the
page lays out, so it is an element. Audio has no picture: what the View would
own is only *when sound plays*, and that is app behaviour, which lives in
Logic. `lx.audio` covers it: a player, a queue, sounds, focus, route, earpiece
and proximity, with one `state` the View `follow`s to draw a player.

An element would be a second control path to the same coordinator, with its
own units (seconds against `positionMs`), errors (`AUDIO_*` against `E_*`) and
lifetime (resuming when the page shows, which `lx.audio` never does), so every
author would first have to choose between them. It also could not serve the
common cases: one voice message at a time with earpiece and proximity, a
queue that outlives a page, a sound that mixes with the user's music. A tried
`<audio>` derived its events from status polled on frames, which kept every
GPU page drawing while anything played and still lost `ended`.

Game sound is the exception, and it is not an element: Web Audio's
`AudioContext` in page code, mixed natively in time with the frame. Its
lifetime is the page's, not Logic's, and the two differ on purpose: an
`AudioContext` made in any task of its page (a handler, `onContext`, a timer,
after an `await`) stops while its page is hidden and resumes when the page
shows; an `lx.audio` player never resumes on its own. At module scope, where no
page task runs, the constructor throws `InvalidStateError`. All
of an lxapp's contexts are one participant in the coordinator: `auto` and
`ambient` mix and obey the silent switch, a playing `<video>` takes the device
from them, and a `playback` session takes it from others and, after losing it,
asks again when its page shows. Long or cross-page music stays with
`lx.audio`.

A reusable View component that shows audio (a document's audio block, a
voice message) takes the player's state and play/pause actions as props from
the page; it does not play by itself. Revisit only for a component that must
play with no Logic of its own behind it, and design it from that case.

### Rich text

`<text>`, `<span>` and `<link>` take runs: strings, `<span>` and
`<link onClick>`. Nested spans flatten into styled runs of one paragraph.

- Runs accept only text paint: color, size, weight, family, italic,
  decoration, numeric variants, background.
- Links default to the accent color with an underline, take `active:` paint
  and hit-test only their line pieces. A link may hold spans; its pieces share
  one handle, press together and read as one link. Links do not nest.
- Rich text selects as one paragraph.
- A popover or dialog a run's component returns is lifted out of the
  paragraph and drawn in the top layer.
- `<textarea>` and a text-like `<input>` (`text`, `search`, `email`, `tel`)
  take the same runs over their value: strings and `<span>`s whose text, in
  order, is exactly `value` (`VIEW_PROP` at the first differing offset
  otherwise). They need `value` or `bind`, take no `<link>` (a tap places the
  caret), and a password, number, date or time input takes none. Runs only
  paint: events, offsets, `maxLength`, undo and the accessible value stay the
  source string, and whitespace and `textTransform` are never applied to it.
  `<span shorthand>` (editor runs only, never nested) hides while the
  selection does not touch its group: the `<span>` directly holding it, else
  the run itself, edges included; a blurred editor hides every group. The
  runtime sends each run's group as `shorthandGroup` `[start, end]` in UTF-16
  of the value.
  The page derives them in render from the same value; the engine parses
  nothing.

### Semantics

Any element may set `role` (the schema's `options.role`, listed in
`docs/view/reference/semantics.md`; `heading` takes `headingLevel`),
`aria-hidden` (removes the subtree from semantics, not paint) and `aria-live`.
Controls keep their own role. A row's `aria-level` needs a `role="grid"`
ancestor (a `<List role="grid">` passes it to its rows), which only the runtime
sees. `aria-disabled` and a read-only checkbox or switch keep their Tab stop
and drop their press handlers in the runtime; `disabled:` and `read-only:`
resolve there too. `interestFor` on a `<text>` or `<view>` is hover-only: no
focus stop, no `aria-describedby`, and the hint it opens is `aria-hidden`, so
it needs an `aria-label`. `alert` announces assertively and `status`
politely by default; an alert also speaks when it appears, a status only when
it changes. A composed control's accessible name comes from descendant text
unless `aria-label` is given.

The projection nests published nodes under their nearest published layout
ancestor (a role, or a scroll); unpublished wrappers collapse and reading
order is source order. The Android adapter reads role and key names from
generated Java constants. Android's `findAccessibilityNodeInfosByViewId`
does not search node providers, so accessibility-service automation must walk
the tree by test id; `lx.automation` queries the projection directly.

### Editors

Editors enforce `maxLength` natively (insertions are cut, existing text kept),
clamp and snap `min`/`max`/`step` on blur or submit and report the result as
input, and hold only ISO values with `type="date|time"`. The Android adapter
maps the attributes through generated Java constants.

`replaceRange` on a focused editor is one undo step, a `setSelection` in the
same handler included: the runtime marks its `selectionRequest` with a fourth
`1`, and the engine applies the value as `Edit::PageValue` instead of
`Edit::Value`. A `set()` of the bound cell in that handler, before or after,
drops the mark, so a value from elsewhere still starts a new history; a
controlled editor's value always comes back through `onChange`, so it keeps it.

Every input and textarea passes a time-stamped `TextChangeEvent` after the value.
`composing` follows `preedit_changed()` except on number and picker fields, which
report only changes in value. Marking a word for suggestions alone is silent.
Finishing as typed reports once more, before `onBlur` if leaving the field.
A page replacement, disabling or removal ends composition silently.

A bound editor is answered in the turn of its input: `dispatch` returns the text
`onChange` left in the cell when the page set another, and `Editor::answered` puts
it in place of the input before the platform's reply is made. The text from before
the input restores the history from before it; any other one ends the input's own
step. During composition `owed` identifies the cell's answer so its echo
leaves the input method alone. The final change offers the text on screen again.
The platform learns of it with the reply it takes, the one to its newest request, so
until then its offsets count in its own text. The editor keeps that text beside its
own (`host`) and carries a range over to the same characters. Any other wrong offset
is logged and its request dropped, as is a text too long for the editor. A platform
sends its delete keys as a count beside the caret, never as offsets.

When an insertion's `onChange` moves focus, typing in flight follows each move until
the platform connects the new editor. A candidate arrives as plain text. Keep the
prefix already heard before the move and replace only the carried suffix. Drop a
candidate with a different prefix. Backspace can remove only carried text. A tap,
Tab or named edit ends the transfer. Once any editor in the chain is secure
(masked, `current-password` or `new-password`), typing can reach only secure editors.
Ordinary typing never waits for a frame. Extra renders to check focus use at most
a quarter of the time.

Caret keys are one table in the core (`text/caret.rs`), read on the layout the
editor is drawn with; an adapter only names its keys (`move`: unit, direction,
move/extend/delete) and never works out a word or a line itself. Only the core
knows where the caret then is, so an adapter's mirror holds or batches what follows.

Offer physical Space before text, except when the input method uses it. A soft keyboard sends text.
Queue both edges behind earlier input. On up discard queued repeats and their text, keeping the
original down and the up in order. `heldKeys` owns both edges independently of `keys`.

A key the page took (`keys`, a `useKeyCommand` chord, Escape on an overlay, Tab)
may give another editor the focus. From then until the frame with the handler's
result is shown and its editor reconciled, the platform keeps typed input as it
came (`InputMethod::hold_input`): while the handler runs and its frame is built,
at most two seconds for a frame that never comes, one waiting repeat per held key,
gone with the page or when it leaves the screen. Return also holds input where a
submit can move focus or earlier typing may have changed editors.

A Return reaches an adapter only after the input method let it pass: one that
committed a word is never sent on. Every keyboard ends a Return batch with `returnKey`. The worker finishes the word,
resolves any focus move from `onChange` and offers a listed `Enter` once to the
receiving editor. Automation follows the same path. `preventDefault()` stops the
default. A textarea breaks the line unless `enterKeyHint` is `send`, `go`, `done`
or `search`. Other fields submit. A request with `submit: true` also offers
`Enter` before submitting. On submit, `next` and `previous` move focus if possible,
otherwise `onSubmit` runs. Shift+Return has its own key and breaks a textarea line.
Pasted newlines stay replacements.

A platform sends Backspace, Delete, Left, Right and Shift with Up
or Down as their edits even where they change nothing, and the worker, which alone knows
the text and its lines by then, gives a listed one to `keys` with its `edge`. A listed key let pass is finished in three places in this order: the
editor (session), the View (command, overlay, scroll, focus), the platform
(`editor_key_left`).

## Hooks

Signatures live in the `contracts/view/` TypeScript declarations; these are the rules the types
cannot state.

- `useView()` returns the page View (`data`, `actions`, `channels`); its
  default action table is `{}`, so only `useView<typeof page>()` (or an
  explicit table) can name an action and a typo is a tsc error, not
  `VIEW_ACTION` at run time.
  `useEnv()` is the only way to read the environment. A component reading
  only `useEnv()` re-runs when a field it read changes, not on data changes;
  reading the View (`data`, `actions`, its keys) re-runs the component, and
  the components around it, on every render. Memo records keep the environment fields their subtree read,
  by page code or by class lowering; a component nothing reads env in survives
  any environment change. Components that need typed page data take it through props.
- A component returning a fragment resolves each child where its parent will place it (same identity,
  slot or composed key, same parent context), inside the component's own memo frame and provider scope:
  it is remembered like a one-node result, and a `Provider` around it scopes every child. Where nothing
  places a fragment (the page root, a `<List>` row) it comes back unresolved and is refused.
- Hook keys are compiler-stamped call sites: each keyed hook call runs inside
  `__lxIn(key)`/`__lxOut(…)`, `key` being its assigned variable, or a destructuring
  pattern's names (`{pending,run}`, sorted), when unique in the function, else `#<ordinal>`. Keys compose, so a custom hook's calls nest
  under its own site. Keyless hooks (`useContext`, `useView`, `useEnv`,
  `useNow`) are not stamped. Call order is never read for compiled code;
  uncompiled code (the runtime's own tests) falls back to call order in the
  scope. A site claimed twice in one scope and render throws `VIEW_HOOK`; a keyed
  hook in a loop body or an iteration callback (`map`, `forEach`, …) is a build
  error `VIEW_HOOK`. A site skipped by a render drops its state at commit. No hook
  takes a name.
- A component's scope carries its `key`, also when another component returns it
  as its root (no sibling slot holds the key there), so a new key starts fresh state.
- `useLocal(initial)` holds JSON state. `set` on a prepared candidate's cell
  applies when that candidate commits; `set` on an unmounted cell does nothing
  (no reader is left), while `focus` and the selection calls throw `VIEW_LOCAL`.
- `useRef(initial)` is a sealed `{ current }` on a site cell: writes never
  render, and a recalled subtree keeps it; a hot swap keeps it by reference.
- `ref` attaches a handle (`useElement`, `useCanvas`) to one element of its kind
  (`VIEW_REF`, `VIEW_CANVAS` on a `<canvas>`; a second element is refused too). The
  attachment is recorded in the candidate and in every open component frame, so
  a recalled subtree keeps it; commit records the attached set, and a member
  call on an unattached handle does nothing (dev builds warn once). The
  element's id is the author's `id`, else one derived from the handle's site.
  Members throw `VIEW_RENDER` in render.
- A `useList` handle's `scrollToIndex` and `scrollToEnd` are requests the list takes as it resolves
  (`listState`). The `anchor` prop always goes as `listAnchor`: it is where the list rests, and only it
  decides native's hold at the end. A request goes beside it as `listScroll`, `{ seq, index, align }` or
  `{ seq, end: true }` with an optional `durationMs` and a page-wide `seq`, in the one render that takes
  it (a window pass over the committed page and a recalled subtree drop it); native moves once per new
  `seq`. What moves the list is whichever changed last, a new prop value or a request (a request wins a
  tie); the moved value goes to `movedAnchors`. A mounting list takes only a request made while the
  handle was detached. `<List>` refuses `seq` and `durationMs` on its prop; the internal list element
  (the picker) still takes them.
- A `<canvas>` cell is its `ref` handle's or a local one. `paint` runs when its
  component renders (a recalled subtree keeps its canvases through the memo frame)
  and from the element's layout event; `pad.draw`/`append` throw in render and, once the element
  left, do nothing and warn once. Commit tells native which canvases have `paintFrame`.
  The context parses colours and fonts with the shared CSS parsers: a value it cannot
  take is ignored and reported once per distinct value through `__lingxiaCanvasFailed`
  (an error log, so a test fails); errors the standard throws carry its name and
  `code: 'VIEW_CANVAS'`. `isPointInPath`/`isPointInStroke` answer in JS by flattening
  the recorded path ops (`canvas-path.js`), with no native round trip. `filter` parses
  in `canvas-filter.js`. A recording past a limit never throws into `paint`, `paintFrame`,
  `draw` or `append`: it keeps the picture and reports once per canvas and message.
  The queue hands native a prefix within `canvasWork` per take (at least one); the rest
  waits for the next frame, and only eight frames' worth waiting refuses a drawing.
- `useTimer` and `useEvery` are committed resources on kinded cells (`running` is
  the `useTimer` cell's value). One list per isolate, ordered by due time then
  start; times are the page's shown time, read from the host
  (`__lingxiaShownTime`), never `Date.now()`. A turn
  (`__lingxiaRunTimers(t)`) runs every entry due by `t`, removing each before its
  callback, all at time `t`; an `after` from a callback waits at least `everyMs`,
  so a chain cannot spin inside one turn. The list reports its earliest due to the
  host (`__lingxiaTimersDue`, -1 for none) whenever it changes outside a turn, and
  once at a turn's end. `useEvery` keeps its wait across renders unless `ms`
  changes or `enabled` turns true. A callback is a handler turn: a throw restores
  the writes made before it and goes through `failHandler`. Reset (load, park)
  drops the list and the shown time; an in-place hot swap keeps it.
- `useRead(action, { params?, enabled? })` starts after commit and repeats
  on new params (as JSON) or a new action catalog. A reload keeps the previous
  `value` and sets `stale`.
- `useRead`, `useAction` on a stream, `useChannel` and `useConfirmLeave` own
  committed resources: nothing starts for a candidate render that is discarded,
  and unmounting disposes them.
- Resources are unions keyed by their own `status` (request: `idle|pending|done|failed`,
  plus `streaming` on a stream; action adds `canceled` on a stream; channel:
  `closed|connecting|connected|failed`); unary `done` carries a non-null `value`
  (a stream's `done` a non-null `result`),
  `failed` a `{ code, message }` error. `useAction` on a stream with `onData`
  never sets resource state per item, so items render nothing by themselves.
- Actions are references from `view.actions`; string action names are not
  accepted. Reading an action before the catalog arrives yields `undefined`
  and the hook waits; once the catalog is present, an unknown name fails.
- Hooks called directly in a keyed list row factory require `itemKeys`;
  otherwise move them into a keyed component (`VIEW_LIST`), because row state
  is matched to rows by those keys.

## Compiler diagnostics

The compiler reports every problem in a page at once, as
`file:line:col: CODE: message`, and writes no module when any exist. A problem in a file several
pages share is under the first of them; the CLI drops the type error at a place named here:

| Code | Meaning |
| --- | --- |
| `VIEW_TAG`, `VIEW_PROP`, `VIEW_STYLE` | element, prop or inline style property not admitted on that element |
| `VIEW_PROP` on a component | a prop the component's type does not declare, written on it, in an object literal spread on it, or in a `const` of the same file that only that spread reads; the lxapp's own files only. A cast on the component is its type, and a cast of the spread to a type is not looked behind. Declared props are read from the installed package. A component of the lxapp or of a plain package may also hand its undeclared props on: what the elements and components they are spread on take is taken, as is a name its code takes out of its props, whatever their type says, and a rest that goes anywhere else, or a type that cannot be read for certain, leaves the use unreported. A package with a `lingxia.catalog` is held to its declared props, `data-*` aside, and to the declared keys of a list prop's entries when the list is a `const` array only that prop reads |
| `VIEW_CLASS_UNKNOWN` | not a Tailwind utility; names the nearest supported utility when one is a few edits away |
| `VIEW_CLASS_UNSUPPORTED` | Tailwind CSS the native renderer cannot draw (for example skew or 3D transforms, unsupported selectors) |
| `VIEW_CLASS_ELEMENT` | a supported utility on an element that ignores it, or a state variant on an element that never enters that state |
| `VIEW_LINK` | a `<link>` with nothing to do; or, in an lxapp whose `lxapp.json` sets `"logic": false`, a literal `to` naming `{ app }`, `{ url }` or `{ declared }`, which only Logic can open (the build reads `lxapp.json`; a target it cannot see is refused when pressed) |

### Worker scope

A page is a Web Worker scope with no `window` or `document`. The generated View tsconfig uses
`lib.webworker`; `packages/lingxia-view/compiler/worker-scope.json` lists that lib's globals
(`webworker`, from TypeScript) and the ones a View isolate lacks (`denied`, read from a real isolate
by lingxia-view's `worker_scope` test). `scripts/worker-scope.mjs` regenerates both; the Rust test
and `tests/worker-scope.test.mjs` fail when either is stale. Using a denied global in View code is
`VIEW_GLOBAL`, with its fix from `compiler/denied-hints.mjs`; `typeof` tests and types are not uses.
`window`, `document`, `localStorage` and `HTMLElement` are `VIEW_DOM`. Both apply to the lxapp's code
and to packages written for the View (`@lingxia/view` in any dependency field, peers included, or
imported); other packages' plain JS is not audited. In a dev build, a run-time `ReferenceError` for
`document` or `window` logs a `VIEW_DOM` warning naming the package; the error is unchanged.

Class analysis follows literals, conditional branches, const aliases and
imported maps to their defining module, without executing author code.
Runtime errors carry the JSX chain (`at <tag> (file:line:col)`,
`at Component`).

## Module compatibility

Every compiled file (page, shared chunk `_view/<id>.js`, catalogue
`_view/<id>/<lang>.js`) is a classic script, not an ES module, because
JavaScriptCore's C API and JSVM cannot load modules:

```js
// LingXia View module; {"viewAbi":7,"contract":"3f2a…","compiler":"…","checkpoints":26,…}
(function (require, module, exports, __lx_abort) {"use strict"; {/* compatibility check */}
/* esbuild format:'cjs' output; lx:view/* imports are require("lx:view/…") */
})
```

The host evaluates it, calls the function with `(require, module,
module.exports, abort)` and caches each `lx:view/*` chunk's `module.exports`
per page context. The manifest line declares `viewAbi`, `contract` and the
compiler version. `contract` is a hash of `schema.json` without its docs and
diagnostics, generated into the runtime (`viewContract`) and the crate
(`VIEW_CONTRACT`). A module needs the native ABI and hash or an explicit
host/module pair in `crates/lingxia-view/src/engine/readers.txt`. Register
a pair only when the decoder and runtime hooks support that wire format.

For a release targeting Runtime 0.41 or newer, the shared chunk imports
`lx:sdk-view/1`. The SDK resolves that exact name in the page context using
the page's View contract. The compiler leaves Liuli and shared application
dependencies in the lxapp. Dev sessions and bare single-file
pages keep their own JS runtime. Keep the SDK runtime for each supported
[historical reader](release-versioning.md#minruntime-is-a-build-target).

The SDK checks headers before activation. Chunks, catalogues, warm contexts
and hot swaps must match the page contract. Never rewrite a signed module.

- `__lx_abort` is the page's abort flag (`Uint32Array(1)`). Module boot declares
  the realm-global `let`s `__lx_b`, a countdown, and `__lx_cp`, which reads the flag
  with the `Atomics.load` captured before guest code runs (a JIT cannot hoist it
  out of a loop) and refills the countdown to 1000, or empties it for good once
  the flag is set. After esbuild (minification included) the compiler splices
  `if(--__lx_b<0&&__lx_cp())throw __lx_abort;` at the top of every loop body, the
  entry of every function body (an arrow expression body becomes a block), the
  first line of every `catch`/`finally` block and every class static block.
  It re-parses the script and fails the build unless it holds exactly
  `checkpoints` of them. Anything that rewrites the script afterwards (a
  release minifier) voids that count, so it must not.
- The countdown keeps the flag read off nearly every checkpoint: JIT code paid
  about twice its own time for a read at each. A set flag is seen within 1000
  checkpoints, microseconds on every engine. No View code can name `__lx_b` or
  `__lx_cp` (`VIEW_RESERVED`), and with `eval` and `Function` gone none can
  reach them by name at run time; a lexical global is no property of
  `globalThis`. A page failed by a native interrupt has its countdown emptied, so
  work it left queued stops at its first checkpoint.
- Dev source maps are shifted for the inserted text, so runtime errors still
  name the author's column.

Bump `viewAbi` for a runtime↔host change the schema does not describe (a hook's
arguments, a payload shape); any schema change moves `contract` by itself. Either
change needs both JS banner tests and native rejection tests.
