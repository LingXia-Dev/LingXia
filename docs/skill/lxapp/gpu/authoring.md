# GPU View authoring

The default View (Android, iOS, macOS, HarmonyOS, Windows). "GPU" names the renderer it prefers, not
something a page needs: the CPU draws the same page, less what [Without a GPU](#without-a-gpu) lists.
Styling, theme and motion: [styling-motion.md](./styling-motion.md); tests: [testing.md](../testing.md).

A page whose View (`index.tsx`, Logic stays in `index.ts`) exports a named `render` renders natively;
one that exports a default component is a WebView page. All pages of an lxapp must agree, or the
build stops. `@lingxia/view` is a dependency on the line of `minRuntime`: for 0.42,
`npm install @lingxia/view@~0.42.0` (`pnpm add` in a pnpm project). For 0.41 run `lingxia build`, which prints the command.
There is no DOM. The host owns navbar and tabbar. Build controls, rows, fields and sheets from
Liuli (`@liulidesign/core`) before composing primitives: `lingxia ui search <what the user sees>`, then `lingxia ui info <Part>`.
To focus a Liuli control from code, pass it `ref={useElement()}` and call `focus()`; a text field also takes `useEditor()` for its selection and edits. Both work on a controlled field too.
A whole page of a common shape starts from `lingxia ui scaffold <pattern> <page>` (`lingxia ui patterns` lists them); edit what it writes rather than rebuilding it by hand.

```tsx
import { useLocal, useRead } from '@lingxia/view';
import type { View } from './$types';

export function render({ data, actions }: View) {
  const draft = useLocal('');
  const item = useRead(actions.item, { params: { id: data.id } });
  return <page className="p-4 gap-3">
    <text className="text-lg font-semibold truncate">{item.value?.title ?? 'Loading…'}</text>
    <input bind={draft} aria-label="Note" className="px-3 py-2 rounded-lg border" />
    <button disabled={!draft.value} onClick={() => draft.set('')} className="rounded-lg bg-accent-solid px-4 py-2 text-on-accent-solid active:opacity-80">Clear</button>
  </page>;
}
```

## Looking things up

This page holds the rules that cut across elements. For one element, prop, hook, type, error code,
style key or class family, ask `lingxia api` instead of guessing or reading `.d.ts` files:

- `lingxia api` lists every element, hook, component and function.
- `lingxia api textarea` (an element: props, binding, styles), `lingxia api textarea.maxLength` (one
  element's prop), `lingxia api onPointer` (a prop: type, elements, event), `lingxia api useAction` (a
  hook), `lingxia api Env` (a type), `lingxia api VIEW_HOOK` (an error: when, fix).
- `lingxia api cursor` (a style key), `lingxia api class rounded` (a class family; refused forms
  listed), or words: `lingxia api pinch zoom`. A miss exits 1 with the nearest names.

## Types and build

- `./$types` types `data` and `actions` from the page's Logic (`index.ts`); a page without Logic gets empty ones.
- A component reading the page takes `useView<typeof page>()` (`import type page from './index'`, or `'../index'` from a folder inside the page; only its own page's); untyped `useView()` has no actions, so a shared component takes the actions it calls as props.
  It also exports `ActionError`, what the actions fail with, for a `catch` or an error component. `lingxia dev`, `build`, `check` and the scaffold's `npm install` (its `prepare` runs `lingxia gen types`) write it under `.lingxia/types`.
- Pages, their Logic and `lxapp.ts` are TypeScript: the build refuses `.jsx` and `.js` there, and a `tsconfig.json` without the references below. A `.js` library you import is fine.
- The one `tsconfig.json` references the projects the CLI writes into `.lingxia/`; your own `compilerOptions` there reach every project (`jsx`, `jsxImportSource`, `lib`, `types` stay the CLI's). JSX types come from `@lingxia/view/jsx-runtime`, not a global: name one as `import type { JSX } from '@lingxia/view'`. Type-check with `lingxia check` or `tsc -b`; `tsc -p` alone cannot build the Logic types the View reads.

  ```json
  {
    "files": [],
    "references": [
      { "path": "./.lingxia/tsconfig.logic.json" },
      { "path": "./.lingxia/tsconfig.view.json" },
      { "path": "./.lingxia/tsconfig.tests.json" }
    ]
  }
  ```
- In `lingxia dev`, saving View code swaps GPU pages in place, keeping component state (`useLocal`, refs, timers), scroll and focus; a component whose hooks changed starts afresh. A save that fails to load or render leaves the page running and shows the error. Logic or config edits rebuild and reopen. `console.*` in View code goes to the app log (`lxdev logs`).
- A component takes the props its type declares, `aria-*` and `data-testid` included: the build refuses any other and names the nearest, unless the component spreads its rest on something that takes it.
- Build problems carry `file:line:col`. JSX evaluated at module scope fails (`VIEW_SCOPE`): build it inside the component. `VIEW_COMPAT` means the host app and the bundle were built by different LingXia versions. `VIEW_PERF` warnings do not stop the build.

## Layout

- `<page>` is the root and absorbs safe-area insets and the keyboard. `<view>` is the only layout container: a flex column (`flex` alone means row; `grid` makes a grid). Overlap children with `grid *:col-start-1 *:row-start-1`.
- A last-child `<scroll>`/`<List>` runs on under the tab bar, its end padded clear; `fixed` insets and `vh`/`dvh` measure the page's safe box, while an `absolute` child of `<page>` runs under the bars. Never add `env.insets` yourself: docked dialogs and the page already pad for them.
- Every length (style, props, event fields, `env`) is in `px`, the same size at any screen density.
- Row items shrink to min-content as in CSS: `min-w-0` to truncate or to cut a long word (`break-words`), `shrink-0` to pin. `<button>` is unstyled as after Tailwind's preflight: give it fill, padding and radius. A field needs `border border-line-strong`: its own `surface` fill shows no edge on a card or sheet.
- Lay out from `useEnv()` (`viewport`, `sizeClass`, `insets`, `textScale`); `page.env.watch` is for Logic acting on a change itself, never to forward it with `page.update`. `env` has no `os`: lay out from `pointer` and `sizeClass`, and show a shortcut with `keyCaps(key)`.
- Text follows the system font size (up to 2× by default; lxapp.json `maxTextScale`): prefer `min-h-*` over fixed heights. Whitespace collapses as in CSS; `whitespace-pre-line` keeps authored newlines.
- `text-balance` on titles, `text-pretty` on paragraphs (Liuli's own already have them); never on text still streaming in, where words would move, nor on a field (build error). Liuli's `<Markdown>` and `<MessageBubble>` take `streaming` meanwhile.
- In text the View draws, messages with placeholders too, type no space between Chinese or Japanese and Latin letters or digits: it draws a gap. `text-no-autospace` turns it off. `<select>` labels, canvas text and what the system shows (a notification, an OS dialog) have none.
- A `<List>` needs a bounded height (fills `<page>`, `flex-1` in a bounded column, `h-*`/`max-h-*`); grown to its rows it never scrolls (`VIEW_LIST_UNBOUNDED`). Use `<List items getKey renderItem>` past 50 rows.
- `<List anchor>` is where it rests. A chat takes `anchor="end"`: at its end it stays there as rows arrive or grow, scrolled away it holds the row in view, back at its end it follows again. `{ index, align }` moves the list each time its value changes, so it is no chat anchor. From a handler, `useList()` on `ref` and `scrollToIndex(index, { align, durationMs })` or `scrollToEnd({ durationMs })`: each moves once and leaves the anchor as it is.

## State and handlers

- Hooks take no names: the build keys each call by its call site. A hook under a condition is fine (its state drops while skipped); one in a loop or `.map` callback, or a hook-holding helper called twice in a render, fails (`VIEW_HOOK`): make each item a keyed component.
- A component re-runs only when its props, the `useLocal` cells it reads or the env fields it reads change, so render reads nothing else; one reading `Date`, `Math.random` or a module `let` re-runs every render, but a change to one draws no frame: keep what is shown in a cell. Read the clock with `useNow`, never `Date.now()`. Reading `useView().data` re-runs every component around it; a component library reads `useEnv()`, never `useView()`.
- A hook's object is the same on every render of its call site, its fields live: capture it in closures and pass it as a prop freely. After the component unmounts its methods do nothing (a dev build warns once) and a Promise they return settles `E_ABORT`; they never throw.
- There are no effects. A handler acts, also after an `await`: `if (!(await signIn.run(form)).ok) passwordField.focus()`, a `useElement()` handle given as `ref`. Its closure keeps the old render's `data`, so let the action's result answer.
- View timers (`useTimer` and its repeating form, `AbortSignal.timeout`) count shown time only; polling belongs in Logic.
- `setTimeout`/`setInterval` are standard: a callback is a task of the page that made it (the 20 s window too, while `onContext` is pending) and ends with that page; one made at module scope outlives pages. Hidden, they run at most once a second. Calling one in a render body warns; state changed by timers or `requestAnimationFrame` over 10 times a second warns `VIEW_PERF` in dev: animate instead.
- Call Logic through `useAction(actions.x).run`, which never rejects and resolves `{ ok, value | error }`; a bare `await actions.x()` rejects and a handler that throws or rejects fails the page under `lingxia dev` and tests (a shipped app logs `VIEW_HANDLER`); an `E_ABORT` rejection is a cancel and is not reported. A sync throw discards that turn's writes. `useRead` loads after commit and again when `params` change. Resources are unions on `status`: narrow on `'done'`/`'failed'` before reading `value`/`error`.
- Element handles (`useElement`, `useEditor`, `useList`, `useCanvas`, `useWebView`) and `haptics()`, `reveal(id)`, `copy(text)` or `copy({ text, html })` act from handlers, never in render (`VIEW_RENDER`). `haptics(kind = 'selection')` after an `await` plays nothing; a haptic for a result comes from Logic's `lx.device.haptics()`.
- Handlers that write a prop back take its value first. On `<input>` and `<textarea>`, `onChange(value, event)` also gets a `TextChangeEvent`. Other handlers take an event such as `SubmitEvent`. Use its `timeStamp` to stamp observations.
- `onClick`'s `ClickEvent` has `shiftKey`/`altKey`/`metaKey`/`ctrlKey`, `detail` (clicks in a row, as the web's: `detail === 2` is a double click) and `source` (`touch`, `mouse`, `pen`, `keyboard`, `assistive`).
- Include every value a control can write in its cell type. Use `useLocal<number | null>(1)` for NumberInput and `useLocal<Plan | null>(null)` for Select with `hasClear`. Pass `cell.value` for display.
- Use `bind={cell}` with an optional `onChange` that runs once after the write (a text field then shows what it left in the cell: set it back to refuse typing), or `value` + `onChange` to control the value externally. An unbound native control keeps its own state. Components forward the forms whole as `TextBindingProps` for inputs and textareas, `RangeBindingProps` for a two-thumb slider, or `BindingProps<T>` otherwise.
- An `<input>`/`<textarea>`'s commands are on `useEditor()` given as `ref`: `setSelection`, `showPicker`, and `replaceRange` for a format command (one undo step, also with `value` + `onChange`); a cell's `set()` while focused starts a new undo history.
- Keyed lists keep the row the reader sees in place when items are inserted above. `scrollEdgeAction` returns the load's Promise; the edge is asked again once it settles. Its `reason` is `"scroll"` only when the reader scrolled (a test's scroll counts); follow-the-latest state should stop only then and resume on any `at: true` at the end.

## Pointer and gestures

Drag, swipe rows, sheet detents and scroll snap: [Drag and snap](./styling-motion.md#drag-and-snap).

- Event `x`/`y` are px in the element's content box; `pageX`/`pageY` are on the page. `onWheel`'s `deltaX`/`deltaY` are the web's (a pan subtracts them); `onPinch`'s `panX`/`panY` are added.
- A pen never pinches. Pen down cancels touch first and ignores new touches until they lift. The same `multiPointer` element reports both by `pointerType`. For pen drawing and two-finger pan and zoom, put `onPointer` and `onPinch` on one canvas without `multiPointer`.
- `onPointer` observes (buttons inside still click) and keeps one finger per element (`multiPointer` for all). `pointerAxis="x"` leaves vertical movement to the page's scroll. There are no swipe handlers; drag between elements is only `onReorder`.
- Add `middleButton` beside `onPointer` to hear mouse drags on both axes without clicks or focus changes. Check `event.button` (`"primary"` or `"middle"`) on every phase.
- Give every gesture a non-gesture path: a hold also gets a click toggle, an `onPointer` surface `aria-actions` buttons, a custom slider `onAdjust` with `aria-value*`.
- On phones a finger reaches a control smaller than 44 px (48 px on Android) within that size around it; layout and automation keep the real box. `touch-target-none` opts out.
- `onReorder`: apply `fromIndex`/`toIndex` to your data and render the new order, children keyed by data, or the rows snap back; don't give the children `transition-layout`.

## Text, links and accessibility

- Rich text is `<text>` with `<span>` and `<link>` runs; runs take text paint only. A `<link>` exists only inside `<text>` and needs `to`, `onClick`, `popoverTarget` or `interestFor` (`VIEW_LINK`). A block that navigates (a card, a menu's navigation row) is `<button to>`: no `onClick` or gestures beside it, role only `menuitem`, and link buttons do not nest. `to={{ page: 'detail', params }}` navigates without an action, type-checked against the page registry.
- `select-text` makes text selectable; a selection carries across `select-text` texts in tree order.
- The build fails with `VIEW_A11Y` when an editor, slider, select, dialog, `<canvas>` or `<webview>` lacks `aria-label`, a control has neither text nor label, or an `<image>` lacks `alt` (`""` for decoration). A placeholder is not a name. Under `lingxia dev` the running page logs what the build cannot see, naming the element and the file, line and component it was written in: `lxdev logs --grep VIEW_A11Y`.
- Use ARIA roles for structure (`heading` + `aria-level`, `list`, `menu`, `radiogroup` of `<button role="radio">`, `grid`, `status`/`alert` to announce) and `aria-pressed`/`-selected`/`-expanded`/`-busy` for state. A layout element with a role groups its content for screen readers; plain wrappers collapse. `role="img" aria-label` on a drawn picture speaks only the label.
- Keyboard: Tab and arrows follow reading order (no `tabIndex`); the focus ring shows only after keyboard input.
- Remotes and media keys: `useKeyCommand` binds `ContextMenu`, digits, color, channel and `Media*` keys alone, and these always reach the page; an unbound media key drives the full-screen or playing video or `lx.audio` player. Only Up/Down move focus; OK held opens `onContextMenu`. Remote keys arrive on Android and HarmonyOS, on Windows only ChannelUp/ChannelDown; Apple delivers no media keys.

## Dialogs, popovers and overlays

- `<dialog bind={local} aria-label>` (or `open` + `onOpenChange`; forward them as `OpenProps`) is modal over the page and keeps focus inside; `mt-auto mb-0 w-full` makes a sheet, and a panel docked to an edge runs to the screen edge, padding itself by that inset.
- A `mode="manual"` popover ignores Escape and back unless it has `closedBy="closerequest"`; a toast (`closeAfterMs`) never takes them.
- On a focused `input` or `textarea`, use `heldKeys={{ Space: ({ held }) => hand.set(held) }}`. Physical Space reports once each way, ends on blur and never repeats or types.
- `onCloseRequest(event)` on a dialog or popover: call `event.preventDefault()` before any `await` to keep it open; `event.reason` says what asked. It returns nothing; `onPaste` takes the paste the same way, and an editor's `keys` handler keeps its key from the editor. `event.edge` (`"start"`/`"end"`) says the field has nothing left for the key: leave a block there. Backspace, Delete, ArrowLeft and ArrowRight are heard only there; read cells, not render values, in the handler.
- For chat, use `<textarea enterKeyHint="send" onSubmit={send}>`. List `Enter` only to give Return another meaning (split a block, take a suggestion) and call `event.preventDefault()`.
- In `onChange(value, event)`, set the text on every call and skip recording undo steps while `event.composing` is true. Finishing a word as typed reports false once with the same text.
- Undo and redo of your own: `onUndo` and `onRedo` on the editor, always both, each calling `event.preventDefault()`, or the field takes back its typing as well; `canUndo`/`canRedo` only gray the menus, so cope with nothing to undo. With no editor taking edits, bind `useKeyCommand('Mod+Z')` and `('Mod+Shift+Z')`.
- Copy and cut of your own: call `copy({ text, html })` in `onCopy`/`onCut` before any `await`; it replaces the selected text, and a cut then removes the selection. Prevent `onCut` only to remove something else yourself, after `copy` settled. `canCopy` offers them in the menus with nothing selected. `onSelectAll` with `event.preventDefault()` selects something wider than the field.
- `<popover id>` + `<button popoverTarget>` is a light-dismiss popover anchored to its invoker; `anchor="<id>"` anchors one opened from state, `anchor="<editor-id>:caret"` follows an editor's caret. `role="menu"` + `<button role="menuitem">` closes on click. It flips sides when it does not fit; `side-top:` etc. style by the side it took. `<popover mode="manual" closeAfterMs={ms}>` is a toast. `useId()` makes ids unique per row.
- Leaving the page inside the app closes light-dismiss popovers, menus and pickers; dialogs and `manual` popovers stay.
- `inert` takes a subtree out of input and accessibility (a panel behind a sheet); `pointer-events-none` only passes taps through.
- In-page overlays are `<dialog>`/popovers; `lx.nav.open({ page }, { placement: 'float' })` is for a surface that stays across pages and sits above the page and its dialogs.
- `<webview>` embeds a web document; one `useWebView()` handle passed as `webView` to each `<webview>` showing it keeps one live document (a `useVideo()` player goes in `<video player>`); `ref` stays the element's own `useElement()` handle. Its `status` says what the box shows: `idle`, `pending`, `done`, `failed` (`error` is set) or `closed` (the web flow ended); the box is empty in all but `done`, so draw the wait and the failure over it, with `reload()` as Try again when `error.recoverable`. `host` names the site, and the page's Back handler goes back in the document first: `web.goBack()` while `web.canGoBack`. A host app needs `capabilities.webview` in `lingxia.yaml`. For an optional embed, call `lx.supports('webview')` directly in the page's Logic file and pass the result to the View to gate mounting.

## Images, vectors and video

- `<canvas paint>` records on each render and resize; `paintFrame` redraws per display frame without rendering the page and is for canvas motion only (pass `undefined` under `env.reducedMotion`). `ctx` is a subset of the web 2D context: what is missing is absent from the types (`lingxia api CanvasContext`). Theme roles in canvas colours follow light/dark without a redraw.
- `new OffscreenCanvas(w, h).getContext('2d')` shares the 2D drawing surface and bitmap limits (≤ 4096 px a side, ≤ 12 MP, counted in the 256 MiB page bitmap budget).
- PixiJS on a WebGPU canvas: create `new WebGPURenderer()` and drive it from your own `requestAnimationFrame` loop with a minimal `DOMAdapter` (`createCanvas` as an `OffscreenCanvas`, `getCanvasRenderingContext2D`, which Text reads, `getNavigator`, `getFontFaceSet`, `fetch`, `getBaseUrl`), and import `pixi.js/unsafe-eval`. `Application` bundles the WebGL and Canvas renderers and `WebWorkerAdapter` bundles an XML parser, which adds about 150 KiB that never runs.
- WebGPU follows the standard less a few listed gaps (no `importExternalTexture`, which `copyExternalImageToTexture` sources, at most 4 devices a page): `lingxia api WebGPUCanvas`.
- three on a WebGPU canvas: `await renderer.compileAsync(scene, camera)` before the first frame builds the scene's pipelines off the page thread; shadow and post pipelines still build at the first render.
- A WebGPU canvas's `ref` is `useElement()` (its `box`); `useCanvas()` is for 2D canvases only.
- `onContext` runs again with a new canvas after a device loss: rebuild GPU objects there and keep game state outside it. Where the CPU draws the page ([Without a GPU](#without-a-gpu)) `requestAdapter()` resolves to null: show a designed "needs a newer device" state with a way back. Test both with `loseDevice` and `refuseWebGPU`.
- Split long loads into steps under ~50 ms with `await scheduler.yield()`, so a frame presents between them. iOS runs page JS without a JIT: time the first frames and step down work when over budget, not by platform name.
- Charts are Liuli's (`@liulidesign/charts`), drawn with `<vector>`.
- `<image>` takes package paths, `lx://`, `http(s)` (HTTP-cached, stale while offline) and small `data:` URLs; its background colour shows while it loads. `<image>` and `<webview>` `onError` hear an `LxError` (`E_*` code, registered `reason`), as a player's `error` is; a `<webview>`'s and a player's say `recoverable`.
- Page code runs as in a Web Worker: `self`, `navigator`, `location` (the package root), `fetch` for resources (package files, granted `http(s)`, `lx://`, `data:`, `blob:`; GET/HEAD, ≤ 64 MiB, the body whole; headers other than `Accept`, `credentials: 'include'` and other methods reject: data with credentials belongs in Logic, read with `useRead`/`useAction`), `Headers`/`Request`/`Response`, `Blob`, `URL.createObjectURL`, `createImageBitmap` (a `Blob`, `ImageData` or `ImageBitmap`; ≤ 4096 px a side, 256 MiB of live bitmaps a page: `close()` one once uploaded), `TextEncoder`/`TextDecoder`, `performance`, `requestAnimationFrame` (the shown page's frames; a hidden page's wait), `EventTarget`, `AudioContext` ([sound](./sound.md)). No DOM. Pages type-check with `lib.webworker`; a worker global View lacks (`WebSocket`, `indexedDB`, …) fails the build with `VIEW_GLOBAL` and its fix.
- `<video>` `autoPlay` and `muted` set only how a source starts; play, pause, seek (seconds), volume and speed go through `useVideo()` (a finished clip that comes back into view starts over with `autoPlay`, else waits at its start), whose calls and `error` use framework codes (`E_NETWORK`, `E_QUOTA` with reason `videoSessionLimit`, `E_NOT_SUPPORTED` [without a GPU](#without-a-gpu), …) with `recoverable` for `retry()`; to play a host-registered Rust pushed stream, call `page.videoStream({ provider, params, credentials })` in Logic and pass the returned `lx-stream://<id>` string to `<video src>` or `sources`.
  With `duration: null`, `live: true` means a live stream (show a badge, no scrubber) and `live: false` means the length is unknown. Disable seeking when `player.canSeek` is false.

## Without a GPU

The CPU draws every page of an app built with [`gpu: false`](../../app/project.md#without-the-gpu-renderer), and of any
app on a device whose GPU is missing or fails. Layout, text, inputs, gestures, motion, images, `<vector>`, 2D `<canvas>`,
sound, dialogs and `<webview>` are the same; these are not:

| | Without a GPU | In the page |
|---|---|---|
| Glass | always solid | nothing; check both looks with `environment({ glass })` |
| WebGPU canvas, PixiJS, three | `requestAdapter()` resolves to null | show a designed state with a way back |
| `<video>` | fails with `E_NOT_SUPPORTED`; Android plays files, not pushed streams | `onError`: show `errorText(event.error)` or a poster |

A build with `gpu: false` names the pages that use the last two. What costs time on the CPU:
[low-end devices](./styling-motion.md#low-end-devices).
