# GPU View authoring

The default View (Android, iOS, macOS, HarmonyOS, Windows). Styling, theme and motion:
[styling-motion.md](./styling-motion.md); tests: [testing.md](../testing.md).

A page whose View (`index.tsx`, Logic stays in `index.ts`) exports a named `render` renders natively;
one that exports a default component is a WebView page. All pages of an lxapp must agree, or the
build stops. Add `@lingxia/view` as a dependency.
There is no DOM. The host owns navbar and tabbar. Build controls, rows, fields and sheets from
Liuli (`@liulidesign/core`) before composing primitives: `lingxia ui search <what the user sees>`, then `lingxia ui info <Part>`.
A whole page of a common shape starts from `lingxia ui scaffold <pattern> <page>` (`lingxia ui patterns` lists them); edit what it writes rather than rebuilding it by hand.

```tsx
import { useLocal, useRequest } from '@lingxia/view';
import type { View } from './$types';

export function render({ data, actions }: View) {
  const draft = useLocal('');
  const item = useRequest(actions.load, { params: { id: data.id } });
  return <page className="p-4 gap-3">
    <text className="text-lg font-semibold truncate">{item.value?.title ?? 'Loading…'}</text>
    <input bind={draft} aria-label="Note" className="px-3 py-2 rounded-lg border" />
    <button disabled={!draft.value} onClick={() => draft.set('')} className="rounded-lg bg-accent-solid px-4 py-2 text-on-accent-solid active:opacity-80">Clear</button>
  </page>;
}
```

## Types and build

- `./$types` types `data` and `actions` from the page's Logic (`index.ts`); a page without Logic gets empty ones. `lingxia dev`, `build` and `check` write it under `.lingxia/types` (run `lingxia check` on a fresh checkout or in CI).
- The one `tsconfig.json` lists the Logic, View and tests projects the CLI writes into `.lingxia/`; add your own options under its `compilerOptions` and every project gets them (options that define a project, such as `jsx`, `lib` or `types`, stay the CLI's and are reported). Type-check with `lingxia check` (or `tsc -b` at the project root); `tsc -p` alone cannot build the Logic types the View reads. A `tests/tsconfig.json` makes `tests/` its own project.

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
- In `lingxia dev`, saving View code of GPU pages swaps those pages in place, keeping `useLocal`, scroll
  and focus; Logic or config edits rebuild and reopen. Dev builds' runtime errors name `file:line:col`.
- `console.log`/`info`/`warn`/`error`/`debug` in View code go to the app log tagged with the page (`lxdev logs`); arguments join as text and a call never throws.
- The build reports every problem with `file:line:col`, split into unknown
  utilities, ones the renderer cannot draw, and ones the element ignores.
- JSX evaluated at module scope fails the build (`VIEW_SCOPE`): build it inside the component, or make it a function.
- `VIEW_COMPAT` means the installed host is older than the bundle: update it.
- `VIEW_PERF` build warnings do not stop the build: use `<List>` past 50 literal rows, keep opacity and
  backdrop off repeated rows, and ship bundled images at most 2048 px.

## Layout

- `<page>` is the root: it absorbs safe-area insets and the keyboard. `<view>` is the only layout container: a flex column; `flex-row`/`flex-col` set direction, `flex` alone means row, `grid` makes a grid; `gap`/`items`/`justify` work without `flex`. Overlap children with `grid *:col-start-1 *:row-start-1`.
  A last-child `<scroll>`/`<List>` runs on under the tab bar, its end padded clear; `<dialog>`s cover the bars.
  `fixed` insets and `vh`/`dvh` measure the page's safe box (inside system bars, above the keyboard);
  `hidden` removes a node entirely.
- Layout is flex or CSS Grid (`grid grid-cols-[repeat(auto-fit,minmax(8rem,1fr))] col-span-2`).
  Row items shrink to min-content as in CSS (`min-w-0` to truncate, `shrink-0` to pin). In a `flex flex-wrap`
  row, a `flex-1` (or `grow basis-0`) name beside a `shrink-0` figure keeps the figure on its line until the
  name's longest word no longer fits beside it; adding `min-w-0` breaks the word instead. `<button>` is
  unstyled as after Tailwind's preflight: give it its fill, padding and radius.
  `w-`/`min-w-`/`max-w-[10ch]` measure the element's own `0`; with `tabular-nums` that is ten digits.
- Lay out from the View's `env` (`viewport`, `sizeClass`, `insets`); `page.env.watch` is for Logic that acts
  on a size change itself, never to forward it with `page.update`. `env` also carries `keyboard.height`,
  `capsule` (the floating ··· control's box, or `null`), `reducedMotion`, `hourCycle` and `language`;
  `os` is for shortcut symbols only, never layout.

## State and handlers

- Hooks take no names: the build keys each call by its call site (its variable, else its position), through custom hooks too. A hook under a condition is fine (its state drops while skipped); one in a loop or `.map`/`.forEach` callback fails the build (`VIEW_HOOK`): make each item a keyed component. A hook-holding helper called twice in one render is `VIEW_HOOK`.
- `useLocal(value)` state belongs to the component instance and its call site; it survives hot edits.
- `const el = useElement()` + `ref={el}` on one element: from handlers, `el.focus()`, `el.reveal({ block? })`, `el.box` (last content box or `null`; never renders). Never null; throws `VIEW_RENDER` in render; a call after the element left does nothing. A wrong kind (a `useCanvas()` handle on a `<view>`) is a type error and `VIEW_REF`.
- No effects: a handler acts, also after an `await` — `if (!(await signIn.run(form)).ok) password.focus()` (or `.set`, `reveal`). Its closure keeps the old render's `data`, so let the action's result answer, not `data` read after the await.
- A handler that throws or rejects fails the page in a `lingxia dev` build and under test; a shipped app logs it (`VIEW_HANDLER: onClick of <button data-testid=…> rejected: …`) and the page stays. A sync throw discards that turn's writes; an async handler's writes made before it failed stay. Prefer `useAction(...).run`, which answers `{ ok: false }`; bare `await actions.x()` rejects — handle it or it is reported.
- Every `on*` handler gets one event object carrying `timeStamp`, epoch ms when the host took the event (stamp observations with it, not `Date.now()`); a value rides in it (`onSubmit({ value })`, `onPage({ direction })`). Only a binding's change handler, `onChange`, `onSnapChange` or `onToggle`, gets the new value itself.
- A pointer press on a button or link carries `text: { id, offset }` when it lands on the visible part of a `<text>` with an `id` that shares the control's parent (laid over or under it) or sits inside it: the UTF-16 offset into the shown text (after white-space collapse and `uppercase`) a caret there takes, to open an editor where the tap landed. A key or assistive press has none; a truncated (`ellipsis`) text never reports.
- In render, read the clock through the View's clock hook, never `Date.now()`; View timers count shown time only, and polling stays in Logic. `lingxia api` lists the clock, timer, interval, abort-on-unmount, box-size, channel, Back/leave and key-chord hooks.
- `AbortController`/`AbortSignal` are globals (`any`; `timeout` counts shown time, ≤ 10 min, one timer slot).
- In a component, `useEnv()` (or `useView().env`) re-runs it only when an env field it read changes; reading `useView().data` re-runs it, and every component around it, on each render.
- A text cell (`LocalText`) focuses, selects and edits the editor bound to it, from handlers, never in render (`lingxia api LocalText`). `replaceRange` on a focused editor is one undo step; `set()` while focused starts a new undo history, so a format command goes through `replaceRange`.
  An editor's `<span>` runs style its value and must spell it exactly (`lingxia api textarea`).
  `onPaste={event => …}` hears a paste before anything is inserted: `text` raw, `html` as the source app wrote it (unsanitised; absent for a plain paste or a secure editor). Call `event.preventDefault()` synchronously, then insert your own result with `replaceRange(event.selection.start, event.selection.end, …)`; otherwise the plain text goes in. `files` holds pasted pictures and files (macOS and Android; pictures only on iOS; empty on HarmonyOS and Windows for now) as `{ path, type, name?, size }`, `path` an `lx://temp/…` copy readable with the `lx` file APIs, valid this session only: upload or copy it before saving it in a document. A picture-only paste has `text: ""` and inserts nothing. Test with `screen.paste(node, { text, html, files })` (`files` as names like `'a.png'` or objects).
- **Dropped files**: a `view` with `onDrop={e => …}` takes files and pictures dragged in from the desktop or another app (macOS, iOS and Android today): `e.files` as for paste, `e.omitted` names `"files"` when some were left out (past 64, a folder, over the temp quota). The innermost target under the pointer takes the drag; `onDropOver={e => …}` (needs `onDrop`) hears `over: true`/`false` for a drag-over look. Test with `screen.drop(node, files)` and `screen.dragOver(node, over)`.
- `<button keepFocus>` (a format bar's): its press leaves the focused editor editing, caret and keyboard kept.
- `<button repeat>` (a stepper's minus and plus): held past the long-press time it presses `onClick` every 100 ms until it lifts or slides off, and that release adds no press; a held Enter/Space repeats too. Not with `popoverTarget`, `interestFor`, `onContextMenu` or `pointerHold`.
- `onVisibleChange={({ items, current }) => …}` on `<scroll>`/`<List>` lists the children on screen (`id`'d elements; List rows by key) with `ratio` and `top`; it fires on a set, `current` or quarter-ratio change while moving, and once exactly at rest. Don't derive it from `onPointer`.
- `haptic()` (from `@lingxia/view`, in a handler) plays the host's haptic tap (the long-press one) with the frame the handler's `useLocal` change causes, or right after a handler that changed nothing: a segment chosen, a detent, a swipe that settles. A call after `await` or from a timer plays nothing (a dev build warns); a vibration pulse after a result comes from Logic's `lx.device.haptics()`, through an action. A `<switch>` a finger flips taps on its own.
- `reveal(id)` (from `@lingxia/view`, in a handler) scrolls the element with that `id` into view inside its `<scroll>`s, after the render the handler causes; a `<List>` row uses the list's `anchor`.
- `copy(text)` (from `@lingxia/view`, in a handler) puts text on the system clipboard through the page's Logic (`lx.clipboard.writeText`); it settles once copied. Under test, `screen.clipboard` lists what was copied.
- Resources are unions on `status`: `status === 'done'` makes `value` non-null (a stream's `result`), `'failed'` makes `error` a `{ code, message }`; `pending` is the in-flight shortcut. They take `view.actions` references.
- Actions take `{ signal }` after the payload (`actions.x(p, { signal })`, `actions.y({ signal })`); an abort tells Logic and rejects with the reason. `onClick={actions.refresh}` sends no press event.
- `useAction(actions.x)`: `run`, from handlers, never rejects and resolves `{ ok: true, value }` (`null` for no return) or `{ ok: false, error }`; status `idle|pending|done|failed|canceled`; `cancel()`, and `run(p, { signal })`; unmount cancels. On an `async *` action `run` restarts the stream, `cancel()` stops it, status adds `streaming|canceled`, `value` is the latest item, `result` the return; `{ onData }` takes each item instead and drops `value`, so frequent items (tokens) render nothing by themselves.
- `useRequest(actions.x, { params?, enabled? })` loads after commit and again when `params` (as JSON) change; `enabled: false` holds it; reloads keep `value` and set `stale`; `reload()`. On an `async *` action: `value` latest item, `streaming`, `result`.
- Hardware-keyboard chords bind with the key-chord hook; a focused editor's `keys` listing the chord come first, and a page's own modal does not stop it, so pass `enabled`.
- Lists: `<List items getKey renderItem />`; hooks inside rows need stable keys. Items inserted or removed above a scrolled list leave the row the reader sees in place (load earlier rows above them freely); at the very top, new rows show. `onScrollEdge({ edge, at })`
  on a `<List>` or `<scroll>` pages more items in; return the load's Promise: the edge is asked again once it
  settles if the content changed and the scroll is still there (`reason: 'layout'`). `anchor="end"` starts at the last row (a chat).
  Bound a list's height (fills `<page>`, `flex-1` in a bounded column, `h-*`/`max-h-*`): one grown to its rows never scrolls itself (`VIEW_LIST_UNBOUNDED`).
- `cx(...)` joins class names (the build still checks each class); `useId()` makes the ids `popoverTarget`,
  `anchor` and `aria-actions` name, unique per row; `createContext`/`useContext` pass values down.
- A component taking a child as its trigger: `elementType(child)` tells what it is; `cloneElement(child, props)` adds props in its place (`className` joins; replacing a handler it has needs `{ override: ['onClick'] }`).
- A component re-runs only when its props, the `useLocal` cells it reads or the environment change, so render must read
  nothing else; one that reads `Date`, `Math.random` or a module `let` re-runs every render.

## Pointer and gestures

Drag, swipe rows, sheet detents and scroll snap: [Drag and snap](./styling-motion.md#drag-and-snap).

- `onPointer={e => …}` on `view`, `button`, `vector`, `canvas` reports a pointer over the element: `e.phase` (`down`/`move`/`up`/`cancel`, and `hover`/`leave` for a mouse), `e.x`/`e.y` in points from its content box's top-left (not clamped), `e.width`/`e.height`, plus `e.pointerId`, `e.pointer`, `e.timeStamp`, pen-only `e.pressure`, modifier booleans, `e.taps` and velocity on `up`, coalesced `e.samples` on `move`. One finger per element; `multiPointer` hears every finger. It observes: buttons inside still click. `pointerAxis="x"` leaves vertical movement to the page's scroll (then `cancel`); `"none"` keeps neither axis (down, hold, up only; host back swipe stays). `onAdjust={e => …}` with `aria-valuenow`/`-valuemax`/`-valuetext` makes it a keyboard stop: arrows on its axis and a screen reader's adjust send `e.direction` `increment`/`decrement`.
- `aria-actions="next-1 archive-1"` with `onPointer` (or `drag`) offers those buttons as the element's reader and `performAction` actions.
- `pointerHold` (with `onPointer`, not with `onContextMenu`): a finger resting for the system long-press time sends `phase` `hold` with a haptic; the press under it never clicks and the gesture is the element's on both axes; then `move`s and `up` without `taps`. Give a hold a click toggle too.
- `onPinch={e => zoom.set(zoom.value * e.scale)}` on `view`/`vector`/`canvas` (needs `aria-label`, not with `multiPointer`): fingers, trackpad, Ctrl/Cmd + wheel, `+`/`-` and reader actions; `scale` is per event, `dx`/`dy` the centre's move (add to a pan). Below two fingers it ends; the finger left goes to `onPointer` once it moves.
- `onWheel` takes the wheel from the scroll around it: `dx`/`dy` are scroll distances (subtract from a pan), `end` after the glide; `pointerAxis` picks the axis.
- `onPointerEnter`/`onPointerLeave` on `view`/`button` follow a mouse. There are no swipe handlers and no drag-and-drop between elements.
- `onReorder` on a `view`/`scroll`/`List` reorders its children: apply `e.from`/`e.to` to your data and render the new order, children keyed by data, or the rows snap back after 1 s. Announce the move yourself (a `role="status"` text); don't give the children `transition-layout`. Grips, fixed children and key moves: `lingxia api onReorder`, `reorderHandle`, `reorderFixed`.
- On phones a finger reaches a control smaller than 44 pt (Android 48 dp) within that size around it, never over
  another control; layout, `boundingBox()` and mouse input keep the real box. `touch-target-none` opts out.
- `onContextMenu={e => …}` on `view`/`button`/`link`/`text`: long press, secondary click or `locator.performAction('contextmenu')`; `e = { x, y, pointer }` in page coordinates; an `onPointer` element under that finger hears `cancel`. The engine draws no menu.
- A press that misses every box goes to the nearest small control within the platform touch target (44 pt, 48 dp on Android); `locator.touchTarget()` reads that box.

## Text, links and semantics

- Rich text: `<text>Read <span className="font-bold">this</span> or <link onClick={go}>that</link></text>`;
  runs take text paint only; links are accent + underline by default. `<link to={{ page: 'detail', params }}>`
  navigates without an action: `to` takes `lx.nav.go` targets or `{ back: n }`, type-checked against the page registry (`replace` swaps the current page); a link to the current page does nothing, and a refused target reports like a failed action. `decoration-dotted`/`-dashed` and `decoration-<role>/<alpha>` style an underline or strike. `select-text` lets users
  long-press to select the nearest word and copy; there a long-press on a link selects, elsewhere it presses. A handle or mouse drag carries the selection on into other `select-text` texts, in tree order; it copies as one string, each text on its own line (non-selectable texts between are skipped). Select All (menu or Mod+A) takes every `select-text` text of the page, or of the dialog or popover the selection is in. An end held at a scroll's edge scrolls it, faster nearer the edge.
- Outside `<text>`, `<link>` is a block link: a card of any content with `<button>`'s classes, role link; a button inside keeps its own press, Enter opens it, Space does not. Block links do not nest; every `<link>` needs `to`, `onClick`, `popoverTarget` or `interestFor` (`VIEW_LINK`).
- Semantics: `role="heading" aria-level={2}`, `list`/`listitem`, `menu`/`menuitem`, `alert`/`status`
  (announced), `aria-hidden` for decoration, `role="img" aria-label` on a drawn picture (avatar, rating) speaks only the label. A layout element with a role, or a scroll,
  groups its content for screen readers ("item 2 of 3"); plain wrappers collapse.
  `aria-pressed`, `aria-selected`, `aria-expanded`, `aria-busy` announce states (e.g. `aria-busy={req.pending}`).
- `role="grid"` > `role="row"` > `role="gridcell"`: one Tab stop, arrows by row and column, Home/End to the row's ends, Ctrl+Home/Ctrl+End (Command on Apple) to the grid's first and last cell; `onPage({ direction: "previous" | "next" })` on the grid takes PageUp/PageDown.
- Buttons may contain text, icons and images; their text names them for
  accessibility. Images need `alt` (`""` for decoration).
- The build fails with `VIEW_A11Y` when an editor, slider, select, dialog, `<canvas>` or `<webview>` lacks `aria-label`,
  a button, link, checkbox or switch has neither text nor a label, or an `<image>` lacks `alt`; a placeholder is not a name.
- Under `lingxia dev` the running page logs `VIEW_A11Y <rule>` once for what the build cannot see (an empty computed name,
  a missing `aria-selected`/`aria-checked`, a tablist without one selected tab, an item outside its composite, twin
  sibling names, a composite taking two Tab stops); read them with `lxdev logs --grep VIEW_A11Y`.
- Text follows the system font size, up to 2× by default: lxapp.json `maxTextScale` (1 to 3) sets the cap and a
  page's json may lower it; `env.textScale` reads the applied factor (1 at default) for a layout that must change
  shape. Prefer `min-h-*` over fixed heights. Whitespace
  collapses as in CSS: use `whitespace-pre-line`/`pre-wrap` for authored newlines.

## Dialogs, popovers and overlays

- `<dialog open onClose closedBy aria-label>` is modal, above the page (`backdrop:` styles its scrim;
  `mt-auto mb-0 w-full` makes a sheet). A panel docked to an edge (`mb-0 w-full`, `ms-0 h-full`) runs to the screen's
  edge and its padding grows by that side's inset: never add `env.insets` yourself. `<popover id>` + `<button popoverTarget>` is a light-dismiss
  popover anchored to its invoker (`open`/`onToggle`; `style={{ positionArea: 'top' }}` opens it upward; it closes if that button unmounts; `anchor="<id>"` places one opened from state against any element, e.g. a `<popover mode="manual">` list under a field; `anchor="<editor-id>:caret"` follows that editor's caret each frame, `:selection` the box around its selection, as a mention list or a desktop bubble bar does, falling back to the editor while it is unfocused); `role="dialog"` on a popover is a non-modal dialog (`aria-modal` makes it modal) that takes focus as it opens, unless `autoFocus={false}` (suggestions under a field: focus stays put, Tab reaches it after the page's controls); `role="menu"` + `<button role="menuitem">` closes on click (`keepOpen` leaves it open); a mouse press on its trigger opens it at once (the trigger's `onClick` runs then), so sliding onto an item and releasing runs that item; a non-`manual` popover's `onCloseRequest` returning `false` refuses Escape/back, never a tap outside; `<popover mode="manual" closeAfter={ms}>` is a toast; `backdrop:bg-scrim` dims the page under a light-dismiss popover, as a docked menu sheet does. `spotlight={8}` on an anchored popover dims the page but a hole that far around its anchor (corners follow the anchor's, it follows scrolling); presses inside reach the anchor, the dimmed rest takes them: a tour step. A popover flips to the other side when it does not fit; `side-top:`/`side-bottom:`/`side-start:`/`side-end:` (paint only) style it and its contents by the side it ended on, so a caret inside it can face the anchor; an absolute caret with `start-[anchor(center)]` (or `top-[anchor(center)]`) sits on the anchor's centre line even when the popover is pushed in or aligned to an edge, kept off its rounded corners.
- Leaving a page inside the app (push, tab switch, closing its surface) closes what a tap outside would (the select/date picker, light-dismiss popovers, menus, hints, an action sheet); dialogs and `manual` popovers stay. Going to the background closes nothing.
- `<view inert>` takes no taps, focus or keys and leaves the accessibility tree, subtree included (a panel behind a sheet); `pointer-events-none` only passes taps through to what is beneath (a decorative overlay), and `pointer-events-auto` on a descendant takes them again. `style={{ positionArea: 'bottom', positionTry: 'top, inline-end' }}` tries those areas in order before a popover flips.
- In-page overlays are `<dialog>`/popovers; `lx.nav.open({ page }, { placement: 'float' })` is for a surface that
  stays across pages (a mini player), and it always sits above the page and its dialogs.
- `<webview src aria-label>` embeds a web document in the page; pass one `useWebView()` handle as `ref` to each `<webview>` showing it (inline and in a `<dialog>`) to keep one live document. `onMessage` receives what the web page posts with `window.lingxia.postMessage`. A browser of its own is `lx.nav.go({ url }, { placement: 'main' | 'aside' })`. A host app needs `capabilities.webview` in `lingxia.yaml` for it.
- Keyboard: Tab and arrows follow reading order (no `tabIndex`); an open `<dialog>` keeps focus inside
  and returns it on close; the focus ring shows only after keyboard input. In a menu, arrows wrap,
  Home/End jump, a typed letter finds the next item; `expect(locator).toBeFocused()` checks focus.

## Inputs

- An editor takes `bind={cell}` or `value` + `onInput` (checkbox, switch, select: `value` + `onChange`),
  never both. `onSubmit({ value })` runs on the keyboard's action key; `autoFocus` focuses it on first show.
- A radio group is `<view role="radiogroup">` of `<button role="radio" aria-checked>`. Charts are Liuli's (`@liulidesign/charts`), drawn with `<vector>`.
- Inputs take `type` (`password`, `email`, `number`, `tel`, `search`, `date`, `time`), `inputMode`, `maxLength`, `autoComplete`, `enterKeyHint` (on a textarea, `send`/`go`/`done`/`search` makes Return submit), `autoCapitalize`, `spellCheck`;
  `type="number"` with `min`/`max`/`step` clamps on blur/submit, keeping the typed text otherwise (`7.0` stays);
  typed and pasted text is filtered by keyboard: `inputMode="numeric"` keeps digits, `type="number"`/`inputMode="decimal"`
  also one `.` (a `,` becomes `.`) and a leading `-`; `type="date|time"` opens the
  View's own themed picker (popover with a mouse, sheet on touch) and reports ISO strings;
  a time field shows the user's 12/24-hour clock, and both size to fit any value, so drop `min-w-[…ch]` on them.
  A time `step` under 60 adds a seconds column. `disabledDays={{ weekdays: [6, 7], dates: ['2026-12-25'] }}` (1 = Monday … 7 = Sunday) on a date field greys those days in the picker (typed or page-set text is not checked). With a keyboard, digits typed into the open date picker fill a date in the language's order.
- `<textarea rows={2} maxRows={6}/>` grows with its lines in that range, then scrolls.
- `truncate` on an `<input>` ends its placeholder, and its value while unfocused, in an ellipsis; a focused editor scrolls.
- `onFocus`/`onBlur` on `<input>`, `<textarea>`, `<button>`, `<link>` and `<select>` get `{ focusVisible, timeStamp, relatedId? }`; `relatedId` is the `id` of the element focus went to (blur) or came from (focus) when the engine moved it straight between two editors or two controls (not on Apple Tab, which blurs first), a hint for a field of several parts; a tap never focuses a `<select>`, so validate a choice in `onChange`; `focusVisible` matches `focus-visible:` (always for an editor, for a control only when a key or assistive tool moved focus). A press on a button does not blur the editor. `readOnly` keeps focus and selection, takes no edits and raises no keyboard. `keys={{ ArrowDown: fn, Enter: fn, … }}` gives the page the listed keys (`ArrowUp`/`Down`, `Enter`, `Escape`, `Home`, `End`, `PageUp`/`Down`, `Backspace`, `Tab`, `Shift+Tab`, `Mod+B`/`I`/`K`/`1`–`4`/`0`/`/`, any `Mod+Shift+<A–Z>`, and `Mod+Shift+ArrowUp`/`Down`, `Alt+ArrowUp`/`Down` (arrow chords: Apple keyboards and automation only), where `Mod` is ⌘ on Apple and Ctrl elsewhere; a listed `Mod+Shift+Z` takes redo from the editor) while the caret stays; returning `false` lets native editing handle that press (otherwise listed means consumed). `aria-activedescendant` (with `aria-controls` on a `<textarea>`) on the editor names the option those keys point at; `role="combobox"` (input or button, with `aria-valuetext`) and `role="spinbutton"` (number input with `aria-valuenow`) are accepted, and `inputMode` `numeric`/`decimal` may sit beside `type="number"`.
- `<select options={[{value,label,disabled?,group?}]} bind={cell} placeholder aria-label/>` opens the View's own
  picker (popover with a mouse, sheet on touch); it draws no chevron, so place one in its end padding; arrows change the choice; automation uses `locator.selectOption(valueOrLabel)`.
  Options with a `group` are listed under that heading, read as a named group; a group's options sit next to each other (`VIEW_SELECT` otherwise).
- `<slider values={[lo, hi]} onChange thumbLabels={['From','To']} aria-label>` (or `bind` a `useLocal` `[lo, hi]` cell) has two thumbs that cannot cross; `onChangeEnd` runs when a change is finished (the press lifts, or a key step), on a one-value slider too.
- `<slider orientation="vertical">` runs up its box (`min` at the bottom; unsized 48 wide, at least 120 tall); its parts are styled as the across slider turned a quarter, so `track:h-1` is still the line's thickness. With `values` the bottom thumb is first in focus order.
- `<switch trackPlacement="start">` draws its track before its label (after it by default); the whole row stays the target, so an info button beside a switch goes outside it, next to a bare switch.
- A `<checkbox>`, `<switch>`, `<slider>` or `<select>` with no `value`/`bind` keeps its own state across re-renders and still calls `onChange(next)`; an unbound slider starts at `min`, a select at its placeholder, unless `defaultValue` (a boolean on a checkbox or switch) seeds it once; `has-checked:` and a switch's `checked:track:`/`checked:thumb:` follow the state either way.
- `<checkbox indeterminate>` is partly checked: a dash, announced as mixed, `indeterminate:` variant; a press calls `onChange(true)`. Automation reads `checked: "mixed"`.
- `enterKeyHint="next"|"previous"` moves focus to the adjacent enabled editor in reading order
  (the last one submits).

## Images, vectors and video

- `<canvas paint={(ctx, size) => …} aria-label="…">` records the picture on each render, resize and text-size change, never before the canvas has a size (`size` = `{ width, height }` points); an identical picture changes nothing.
- `onFrame={(ctx, frame) => …}` redraws once per display frame without rendering the page; `frame` = `{ width, height, time, delta }` ms on the canvas's own clock (starts at 0, `delta` ≤ 100). Runs only while the page shows and the canvas is on screen; `frameRate={30}` caps it. Pass `undefined` to stop (the last frame stays), e.g. `onFrame={env.reducedMotion ? undefined : tick}`. With `paint` too, `paint` shows whenever no frame runs; a throw stops it until a render passes a new `onFrame`. Use it only for canvas motion; everything else animates with `animate-*`/transitions.
- `const pad = useCanvas()` + `<canvas ref={pad}>` (a canvas takes no other handle; it also has `focus`, `reveal`, `box`): from handlers, timers and streams, `pad.draw((ctx, size) => …)` replaces the picture and `pad.append(…)` adds only the new calls (ink, live series). Limits bound one append: a long chain is flattened into pixels, which keep their colours through a theme switch and their size through a resize. Both throw in render, and a render with `paint` repaints over what was appended. `await pad.toImage({ scale, type: 'png'|'jpeg', quality })` (handlers only) resolves to a temporary file path once the images it draws have loaded.
- `ctx` is a subset of the standard 2D context: what exists behaves as on the web, what is missing is absent from the types. Content-box points; each callback starts from the default state. Paths incl. `arcTo`/`ellipse`, transforms, `clip`, `clearRect`, dashes, gradients, `fillText`/`strokeText` with a CSS `font` (`em`/`%`/`rem`/keywords follow the `<canvas>` font size and the system text size; `px`/`pt` stay fixed), `drawImage(src, …)` with an image path or URL (draws once loaded). Colours are any CSS colour plus theme roles; roles, `app.*`, `light-dark()` and `color-mix()` of them follow light/dark without a redraw; `currentColor` is the default. A colour or font the canvas cannot take is ignored (the previous one stays) and logged once, which fails a test; calls throw where the web throws (`IndexSizeError`, `SyntaxError`, `TypeError`). `Path2D` (also from SVG path data), `isPointInPath`/`isPointInStroke`, `globalCompositeOperation` (all but `clear`/`plus-darker`), `reset()`, `letterSpacing`/`wordSpacing`/`fontKerning`/`fontStretch`/`fontVariantCaps` and synchronous `measureText` are standard; measure in `paint`, which reruns when a relative size resolves or a font loads (a handle's text reshapes natively). `textRendering` has no visual effect; `fontVariantCaps` needs the font's own caps. Shadows, `createPattern(src, repetition)` (draws once loaded), `createImageData`/`putImageData` (pixels at canvas points, ignoring transform, alpha and clip) and `filter` with `blur()`/`opacity()`/`drop-shadow()` are standard; other filter functions are ignored and logged. No `getImageData`.
- `ctx.points(xy, r)` and `ctx.rects(xywh)` draw thousands of marks as one set; `ctx.lines(xy)` strokes one polyline in one command. A recording past a `canvas*` limit keeps the previous picture and logs `VIEW_CANVAS` once; it never throws into the callback. A frame's drawings past `canvasWork` wait for the next frame.
- `<vector paths gradients>`: paths take SVG `transform`, caps, joins, dash offset and
  `fill`/`stroke: 'url(#id)'` naming a `gradients` entry (linear, radial or conic, ≤8).
- `<image>` `onLoad`/`onError(error)` fire once per `src` (`error.code`: `IMAGE_NOT_FOUND`, `IMAGE_NETWORK`, `IMAGE_FORMAT`, …); changing `retryKey` loads it again after an error.
- While an image loads its background colour shows; `placeholder="tiny.jpg"` paints a small stand-in scaled smooth.
- `object-top`, `object-left-bottom` or `object-[25%_75%]` (`objectPosition`) align a covered or contained image; pixel offsets fail.
- Remote `<image>` sources follow HTTP caching: revalidated, and shown stale while offline.
- `<image src>` decodes PNG, JPEG, WebP, GIF (first frame) and SVG, from a package path, `lx://`, `http(s)` or a `data:image/…` URL under 8 KB. SVG text and embedded images are not drawn.
- `<video>` HLS at quality `auto` never fetches a rendition larger than the picture shows (HarmonyOS: the system player
  chooses); `setQuality(label)` pins past it. No picture 15 s after play fails as `VIDEO_NETWORK`.
- `<video>` `paused`, `muted`, `loop`, `playbackRate` and `volume` apply on mount and when they change, not on
  every render: re-rendering the same value does not undo a handle's `play()`; act through the handle.
- Drive a GPU page's video from Logic with `page.video(id)` (the `page`
  `setup` received), naming the `<video id>` that shows the player:
  `play`, `pause`, `stop`, `seek(ms)`, `setQuality`, `setPlaybackRate`,
  `setMuted`, `setVolume`. Each returns a `Promise<void>` that rejects with a
  `VIDEO_*` code; fullscreen and `setStreamSource` reject `VIDEO_UNSUPPORTED`.
