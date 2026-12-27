# Interaction

```tsx
import { useLocal, type VectorPath } from '@lingxia/view';

const chevron: VectorPath[] = [{ d: 'M9 6l6 6-6 6', fill: 'none', stroke: 'currentColor', strokeWidth: 2 }];

export function render() {
  const liked = useLocal(false);
  const opened = useLocal(0);
  return (
    <page className="p-4 gap-3">
      <button onClick={() => opened.set(opened.value + 1)} className="p-3 rounded-xl bg-surface text-text active:bg-surface-sunken">
        <view className="flex-row items-center gap-3">
          <image src="images/album.png" alt="" className="w-12 h-12 rounded-lg" />
          <view className="grow basis-0 gap-0.5">
            <text className="text-sm font-semibold">Morning Mix</text>
            <text className="text-xs text-muted">32 songs</text>
          </view>
          <vector aria-hidden paths={chevron} className="w-5 h-5 text-faint rtl:-scale-x-100" />
        </view>
      </button>
      <button onClick={() => liked.set(!liked.value)} aria-label={liked.value ? 'Unlike' : 'Like'}
        className={liked.value ? 'self-start rounded-full bg-danger p-3 text-on-danger' : 'self-start rounded-full bg-line p-3 text-text'}>
        {liked.value ? '♥' : '♡'}
      </button>
      <text className="text-xs text-muted">Opened {opened.value} times</text>
    </page>
  );
}
```

## What responds to touch

Only controls receive input: `<button onClick>`, `<link onClick>`, `<checkbox>`, `<switch>`,
the editors and `<slider>`. Containers, text and images have no `onClick`
(`VIEW_PROP`). To make a row, card or image tappable, make it the content of a `<button>`.

```tsx error VIEW_PROP
export function render() {
  return <page><view onClick={() => {}}><text>Not a control</text></view></page>;
}
```

A finger does not need to land inside a small control. A press that misses every box goes to the
nearest control whose box, grown around its center to the platform's touch target (44 px on iOS and
HarmonyOS, 48 px on Android), reaches the point; a press inside another control's box always belongs
to that control. A mouse gets no such growth. `touch-target-none` keeps a control to its own box.
Automation reports the grown box as `targetRect`.

## Composed controls

`<button>` and `<checkbox>` may contain layout, text, images and vectors. A button stacks its content
in a column unless its classes say otherwise (`flex-row`, `grid`). The control
is named by its `aria-label` or else by its descendants' text and image `alt`, in order.

A composed control may also hold controls of its own: a row that opens a page can carry a switch and a
delete button. A press goes to the innermost control under the finger, and only that control shows it
pressed; the row activates when the press lands on its other content. Assistive technology sees the row
and each inner control as separate nodes, and the row's name leaves the inner controls' text out.

A `<button to={…}>` is a link, composed the same way: a card that navigates, holding a button that
does its own thing. It shows pressed, hover and the focus ring on the whole card, is announced as a
link, and Enter opens it (Space does not, as on the web; with `role="menuitem"` it is a menu's
navigation row, and Space presses it as any menu item). It takes no `onClick`, `popoverTarget`, gesture
or other role; `aria-current`, `interestFor` and `disabled` stay. A `<link>` is only a run inside `<text>`.

```tsx
import { useLocal } from '@lingxia/view';

export function render() {
  const on = useLocal(true);
  return (
    <page>
      <button onClick={() => {}} className="rounded-xl bg-surface px-4 py-3">
        <view className="flex-row items-center gap-3">
          <text className="grow">Wi-Fi</text>
          <switch bind={on} aria-label="Wi-Fi" />
        </view>
      </button>
    </page>
  );
}
```

A `<scroll>` or `<List>` inside a composed control fails (`VIEW_BUTTON`): a drag in it would both scroll
and press. So does a `<dialog>` or an auto or manual popover: put it beside the control. A
`mode="hint"` popover may stay inside, as a row's short time hinting the full one: it shows under a
resting pointer and never on a held finger, which is the row's press, so the time's `aria-label`
carries the full form. A control whose only content is another control fails too; put the action on
that control:

```tsx error VIEW_BUTTON
export function render() {
  return (
    <page>
      <button onClick={() => {}}>
        <button onClick={() => {}}>Delete</button>
      </button>
    </page>
  );
}
```

## Press states

While a control is pressed, its `active:` styles apply (paint only, transforms included, so
`active:scale-95` works). A control without `active:` styles
gets the platform's pressed overlay over its shape instead. `disabled` removes the control's handler; its
`disabled:` styles replace its whole class cascade. A click plays the platform's click feedback.

A press belongs to its control, not to the frame it started on. If the View re-renders under the
finger (a toggle's label flips), releasing still runs that control's current handler; only a control
that went away cancels the press.

`hover:` applies only when `env.pointer` is `fine` (a mouse or trackpad). Touch devices never hover.

## The click event

`onClick` receives a `ClickEvent`: the modifier keys held (`shiftKey`, `altKey`, `metaKey`, which is
Command on Apple, and `ctrlKey`); `detail`, the clicks in a row, as the web's `UIEvent.detail` (1, then
2, 3… while each lands on the same element within 300 ms; a key or screen-reader press is always 1);
and `source`: `touch`, `mouse`, `pen`, `keyboard` or `assistive`. Every click arrives, so a double
click is a click with `detail` 1 and then one with `detail` 2:

```tsx
import { useLocal, type ClickEvent } from '@lingxia/view';

const files = ['Notes.md', 'Plan.md', 'Budget.md'];

export function render() {
  const anchor = useLocal(0);
  const picked = useLocal<number[]>([0]);
  const opened = useLocal('');
  const click = (i: number, e: ClickEvent) => {
    if (e.detail === 2) { opened.set(files[i]); return; }
    if (e.shiftKey) {
      const from = Math.min(anchor.value, i), to = Math.max(anchor.value, i);
      picked.set(files.map((_, j) => j).filter(j => j >= from && j <= to));
    } else {
      anchor.set(i);
      picked.set([i]);
    }
  };
  return (
    <page className="p-4 gap-1">
      {files.map((name, i) => (
        <button key={name} onClick={e => click(i, e)}
          className={picked.value.includes(i) ? 'p-2 rounded bg-accent text-on-accent' : 'p-2 rounded'}>
          {name}
        </button>
      ))}
      <text className="text-xs text-muted">{opened.value}</text>
    </page>
  );
}
```

## Where the pointer is

`onPointer={event => …}` on a `view`, `button`, `vector` or `canvas` reports a pointer over the
element, for scrubbing a chart or placing a tooltip. `event.x` and `event.y` are px from the top-left of the
element's content box (inside its padding and border), not clamped to it and not mirrored in a
right-to-left layout; `event.width` and `event.height` are that box, so `x / width` is a fraction.
`event.pageX` and `event.pageY` are the point on the page, as the web's `clientX`/`clientY` (the page
never scrolls; only a `<scroll>` does). Drag a handle that moves the element itself, such as a column
resizer, by `pageX`: the content-box `x` shifts with every frame the element moves.

| `phase` | When |
| --- | --- |
| `down` | a finger or mouse button goes down on the element, at once |
| `move` | it moves; a page slower than the pointer hears the latest move, with every position since the last in `samples` |
| `up` | it lifts: `taps` after a tap, `velocityX`/`velocityY` after a drag or a hold |
| `hold` | with `pointerHold`: it rested for the system's long-press time, at the `down` point |
| `cancel` | a scroll, a drag element or a long press for a menu took the gesture, or the page lost it |
| `hover`, `leave` | a mouse moves over the element with no button down, then leaves it |

The handler observes: a button inside still gets its click, and the element still hears that press.
`pointerAxis="x"` keeps horizontal movement and leaves vertical movement to the page's scroll, as
`touch-action: pan-y` does; `"y"` is the reverse and `"both"` (the default) keeps the whole gesture.
On one axis, `down` comes at once and moves wait until the direction is clear: then come the moves,
or one `cancel`, never moves and then `cancel`. `"none"` keeps neither: the element hears `down`,
`hold` and `up` but no move before a hold, any scroll or drag around it takes the finger (then
`cancel`), and the host's back swipe and pull to refresh still work over it. Pages of a pager that
want taps and holds use it.

`pointerHold` makes a pointer resting on the element for the system's long-press time (the
accessibility hold-delay setting included) send `hold`, with a haptic tick. The press under it is
canceled, so a `<button>` does not click on release, and from there the gesture is the element's
on both axes whatever `pointerAxis` says: no scroll, drag element, pull to refresh or back swipe
starts. Then come `move`s and one `up` (no `taps`) or `cancel`. Movement past the slop or a second
finger before the time cancels the hold. It works for touch, pen and a mouse's primary button, and
cannot sit with `onContextMenu` on the same element; on different elements the innermost under the
finger takes the long press. A hold needs a press-once alternative: let the same `<button>`
toggle on click.
Give the element `onAdjust` and `aria-valuenow` (with `aria-valuemin`, `aria-valuemax` and an
`aria-valuetext` that reads the point, such as "March: 42") and it becomes a keyboard stop a screen
reader can adjust: Left and Right (Up and Down with `pointerAxis="y"`) and the reader's increment and
decrement call `onAdjust` with `direction` `increment` or `decrement`; `onPointer` never hears them. Move your selection there, as a
pointer's `x` does.

Every event says which pointer (`pointerId`, 0 to 9), what it is (`pointerType`: `touch`, `pen`,
`mouse`), a pen's `pressure`, the modifier keys held (`shiftKey`, `altKey`, `metaKey`, `ctrlKey`),
and `timeStamp`, when the input happened. A tap is an `up` with no movement past the slop and no long press: `taps` is 1, or 2
for a second tap at the same place within 300 ms; a third starts again at 1. The first `up` is
never delayed, so a single tap that must not fire on a double tap waits for it: start a 300 ms
`useTimer()` wait on `taps === 1` and cancel it on `taps === 2`.

An element hears one pointer at a time; a second finger on it goes to whatever else it lands on.
`multiPointer` makes it hear every finger, told apart by `pointerId`: a piano, a game's thumbs,
a drawing pad. Each element follows its own finger, so two `onPointer` buttons can be held at
once; a game button acts on `down` (`onPointer={e => e.phase === 'down' && jump()}`), since
`onClick` stays one press at a time. Controls at the screen edge lose to the system's edge
gestures.

In a Node test, `screen.pointer(node, { phase, x, y, width, height, pointerId?, pointerType? })` delivers a pointer and
`screen.adjust(node, direction)` a step; a device spec drives one with `t.app.view.scrub(locator, { from, to })`, whose
points are from the element's bounding box (the same point when the element has no padding or
border), and a hold with `(await t.app.view.touch(at, { press: true })).hold(ms)`.

## Gestures

The host recognizes the gestures; the View receives their outcome:

| Gesture | Outcome |
| --- | --- |
| tap | the control's handler (`onClick`, `onChange`, focus for editors) |
| drag, fling | moves a `drag` element on its axis; else scrolls the innermost `<scroll>`/`<List>` on that axis; drags a `<slider>` |
| long press | `hold` to a `pointerHold` element; `onContextMenu`; selects text where `select-text` is set; editors show their text menu |

There are no swipe handlers and no drag-and-drop between elements (reordering a container's children is [`onReorder`](#reordering-children)): `onPointer` reports a release with its speed, and
`pointerHold` a hold. Liuli's `useGesture` turns them into tap, double tap, hold, pan and swipe
callbacks on one element, and `usePanZoom` into a pinch, pan and wheel zoom with limits.
Build carousels from a horizontal `<scroll>`. A pager is one with `snap-x snap-always` and `snap-start`
pages: a flick stops on the next page however fast, and `snapBind={page}` (a `useLocal` number) is the
page it rests on, two-way: setting it springs there. Assistive scrolling steps one page. A vertical feed of
full-screen pages is the same with `snap-y`, not a swipe: the page follows the finger. Its pages
take taps and holds with `pointerAxis="none"`. Give the
row of pages `role="list"` with an `aria-label` and each page `role="listitem"`, and a screen reader
reads "2 of 3".

## Zooming and the wheel

`onPinch={event => …}` on a `view`, `vector` or `canvas` makes the element zoomable. Two or more
fingers, a trackpad pinch, Ctrl + wheel (Cmd + wheel on Apple), the `+` and `-` keys and a screen
reader's "Zoom in" and "Zoom out" all arrive the same way: `start`, `move`s, then `end` or
`cancel`. `event.scale` is the factor since the previous event, so `zoom * event.scale` is the
new zoom and nothing is lost along the way; above 1 zooms in. `event.x`/`event.y` is the center in
the content box and `event.panX`/`event.panY` how far it moved; `event.source` is `touch`,
`trackpad`, `mouse` (Ctrl + wheel) or `keyboard`. `end` after fingers carries the
release velocity.

```tsx
import { useLocal } from '@lingxia/view';

// A range of a chart: `start` is the first fraction shown, `zoom` how much is magnified.
export function render() {
  const zoom = useLocal(1), start = useLocal(0), cursor = useLocal(0);
  return (
    <page>
      <view aria-label="Sales" pointerAxis="x" className="h-40"
        onPointer={e => { if (e.phase === 'move') cursor.set(e.x / e.width); }}
        onPinch={e => {
          if (e.phase !== 'move') return;
          const next = Math.min(20, Math.max(1, zoom.value * e.scale));
          // The point that was under the fingers stays under them.
          const under = start.value + (e.x - e.panX) / e.width / zoom.value;
          start.set(Math.min(1 - 1 / next, Math.max(0, under - e.x / e.width / next)));
          zoom.set(next);
        }} />
      <text>{`${Math.round(cursor.value * 100)}% · ${zoom.value.toFixed(1)}x`}</text>
    </page>
  );
}
```

`onWheel={event => …}` takes the mouse wheel and a trackpad's two-finger scroll over the element
instead of the scroll around it, in px: `start`, `move`s, `end` (after the glide, or shortly
after the last notch). `pointerAxis` says which wheel axis it keeps; the other stays with the
page and reads 0. Pass `undefined` to give the wheel back, such as while a picture is not zoomed.

`event.deltaX`/`event.deltaY` are the web's wheel deltas: how far a scroll would move, positive
toward the bottom and the right, so content panned by the wheel moves by minus them. A pinch's
`panX`/`panY` is the opposite: how far the content under the fingers moved, so a pan adds it.

| Event | In a pan |
| --- | --- |
| `PinchEvent` | `x += e.panX` |
| `WheelInputEvent` | `x -= e.deltaX` |

Who gets a finger is decided before the page hears anything: a scroll, sheet, slider or long
press already under way keeps its finger and a second is ignored; two fingers on an `onPinch`
element that land before anything moves (or within 150 ms of each other, even if a scroll began)
are its pinch. A finger inside it that a reporting `onPointer` element already owns keeps it.
When fewer than two fingers remain the pinch ends. The finger left reports to the element's
`onPointer` with a fresh `down` once it moves; one that lifts first reports nothing. `onPinch` needs `aria-label`, and can't sit with `multiPointer`.

An `onPinch` element is a keyboard stop: `+`, `=` and `-` zoom it, from anywhere inside it, and
with `onWheel` the arrows and Page Up/Down pan it. Screen readers get the two zoom actions and
pan with their scroll actions. Switch, voice and one-handed users still need visible zoom
buttons: always show them.

In a Node test, `screen.pinch(element, { x, y, width, height, scale })` and
`screen.wheel(element, { x, y, width, height, deltaY })` deliver events; a device spec drives
`t.app.view.pinch(locator, { scale })` and `t.app.view.wheel(locator, { deltaY, ctrlKey? })`, which
resolve after the page heard `end`.

## Dragging an element

`drag="x"` or `drag="y"` lets the finger move a `<view>`, `<button>`, `<dialog>` or `<popover>` along one axis, its whole subtree with it, between its `dragSnapPoints`: up to 8 offsets from
where layout put it, in px or `%` of its own size (`x` offsets mirror in RTL, like `start`/`end`). The
points are also its bounds: past the first or last it follows only part of the finger. On release it
springs to the nearest point, carried on by the finger's speed; a flick moves at least one point on.
The spring takes the element's transition timing (`transition-transform duration-500 ease-spring-bouncy`);
without one it is 300 ms with no bounce.

```tsx
import { useLocal } from '@lingxia/view';

export function render() {
  const at = useLocal(0);
  const heading = useLocal(-1);
  return (
    <page className="p-4 gap-3">
      <view drag="x" dragSnapPoints={[0, 120, 240]} snapBind={at} aria-label="Card"
        onDragStart={() => heading.set(-1)} onDragEnd={({ index }) => heading.set(index)}
        className="w-20 h-16 rounded-lg bg-accent transition-transform duration-300 ease-spring" />
      <text className="text-sm text-muted">{`at ${at.value}, heading for ${heading.value}`}</text>
      <button onClick={() => at.set(0)}>Back to start</button>
    </page>
  );
}
```

- `snapBind` takes a `useLocal` number: the index of the point the element rests on. It changes when the
  element lands, not while it moves; setting it springs the element there. While a finger holds the
  element, a value set from code waits for the release, and the finger's point wins.
- `onDragStart()` runs once the finger has moved past slop on the element's axis (a press inside it is
  canceled then); `onDragEnd({ index, velocity })` on release, with the point it heads for and px/s.
- A finger on a moving element catches it where it is.
- The release springs with the element's `transition-transform` timing; bare `duration-*`/`ease-*`
  time the release alone and, as in Tailwind, animate no class change. Without either: 300 ms, no bounce.
- Swipe rows: a `<button drag="x" dragSnapPoints={[0, -144, '-100%']} aria-actions="archive-1 delete-1">`
  over a row of `<button id="archive-1">`… behind it. While the row rests closed, those controls leave
  screen-reader navigation and the row offers them as its own actions, named by their text; specs reach
  them with `locator.performAction('Delete')` (also `increment`, `decrement`, and `dismiss` on a dialog).
- With a scroll inside on the same axis, a drag from inside it moves toward the element's lowest
  offset (opening a sheet) before the scroll scrolls, and back toward the scroll's start before the
  element closes, all in one gesture; the release flicks whichever moved last. `overscroll-contain`
  on the inner scroll keeps the gesture to the scroll. Distance past the element's points passes to a
  scroll around it on the same axis; a finger across the axis scrolls as if the element were not there.
- On desktop a two-finger trackpad swipe on its axis drags it and the swipe's momentum is the flick;
  a scroll inside that can still move that way, or an `onWheel` element inside, takes the swipe first.
  A mouse wheel never drags it.
- It needs `aria-label` (a `<button>` is named by its content). Screen readers announce it as an
  adjustable whose value is its point, 1 to the number of snap points; increment and decrement step it.
  Focused, the arrow keys on its axis, Home and End do the same. Automation reads the point as the
  locator's value (`toHaveValue('2')`) and `drag: { axis, index, count }` in the accessibility tree.

## Reordering children

`onReorder` on a `<view>`, `<scroll>` or `<List>` lets the person put its children in order along its main axis
(a row's or a horizontal scroll's x, else y; `row-reverse`, `column-reverse` and right-to-left count
places in the children's own order):

```tsx
import { useLocal } from '@lingxia/view';

export function render() {
  const items = useLocal([{ id: 'm', label: 'Milk' }, { id: 'b', label: 'Bread' }, { id: 'e', label: 'Eggs' }]);
  return (
    <page className="p-4">
      <view onReorder={({ fromIndex, toIndex }) => {
        const next = items.value.slice();
        next.splice(toIndex, 0, ...next.splice(fromIndex, 1));
        items.set(next);
      }}>
        {items.value.map(item => (
          <view key={item.id} className="flex-row items-center h-12">
            <text className="grow">{item.label}</text>
            <view reorderHandle aria-label={`Move ${item.label}`} className="w-10 self-stretch" />
          </view>
        ))}
      </view>
    </page>
  );
}
```

- On touch a long press on a child lifts it (with a haptic); it follows the finger above its siblings,
  which slide to make room. Near the edge of the scroll around it the scroll scrolls. A child that
  holds an `onContextMenu` keeps its long press for the menu and lifts only by its grip, and so does a
  press held on an editor, a repeating button, selectable text or a hint inside a child.
- A `reorderHandle` inside a child is its grip: any pointer that moves on it lifts the child at once,
  and a mouse or pen lifts only by a grip. It needs `aria-label`; it cannot carry `onPointer` or `drag`.
- `reorderFixed` on a child keeps it in place: it never lifts, and no child is dropped across it, by
  pointer, key or reader. `fromIndex` and `toIndex` still count it.
- On release the child slides into its place, and only then does `onReorder` hear `{ fromIndex, toIndex }`,
  places among the container's children. A drop where it started reports nothing.
- Apply the move and render the new order with the children keyed by data: the engine keeps its
  offsets until the children it sees change order, then lets the layout place them. A page that does
  not answer within a second sees them slide back. Don't give the children `transition-layout`: the
  drop has already put them where they go.
- Focused, a grip moves its child a place with the arrow keys on the container's axis, to the ends
  with Home and End. A screen reader meets it as a button with "move earlier" and "move later"
  actions (HarmonyOS and Windows readers use the keys). The moved child is scrolled into view and
  focus stays on its grip. The engine says
  nothing: announce the new place in a `role="status"` text.
- On a `<List>` the places are item indices: a row dragged to the list's edge scrolls it past rows
  not yet built and stays under the finger, and a grip's End moves its row after the last item.
  Rows loaded meanwhile don't end the drag. A drop counts only while the moved row's key is still at
  `fromIndex`; otherwise it is dropped.

## Asking for an element's menu

`onContextMenu={(event) => …}` on a `<view>`, `<button>`, `<link>` or `<text>` is called when the
user asks for that element's menu: a finger held for half a second without moving, a secondary
mouse click, or `locator.performAction('contextmenu')` in a spec. `event` has `x`/`y` in the element's
content box, `pageX`/`pageY` on the page, and `source`: `"touch"`, `"mouse"` or `"keyboard"`. The innermost element with
a handler is asked, once per gesture. After a long press the same finger neither clicks, scrolls
nor drags, and an `onPointer` element under it hears `cancel`. The engine draws nothing: open your own menu at the point.

## Hover

`hover:` styles a hovered element. To act on hover (load a preview, show a cursor readout),
`onPointerEnter` and `onPointerLeave` on a `<view>`, `<button>` or popover hear a mouse, pen or
trackpad pointer arrive and leave. Touch never hovers, so whatever hover reveals needs a press too.

## Dropping files

`onDrop={({ files, omitted }) => …}` makes an element a target for files dragged in from the desktop.
Each file is a copy in the lxapp's temp storage (`lx://temp/…`), with its `type`, `name` and `size`:
hand the path to a Logic action to read it with `lx.fs` or upload it, and copy it into userdata to keep
it. At most 64 arrive in a drop; `omitted` holds `"files"` when some could not be copied. The innermost
target under the pointer takes the drop. `onDropOver({ over })` says when a drag enters and leaves, to
highlight the target.

## Haptics and the clipboard

From a handler, `haptics(kind = 'selection')` plays a pulse with the frame the handler's change draws.
`'selection'` is the platform's tick for a value that snapped: a segment chosen, a detent, a swipe that
came to rest; `'short'` and `'long'` are vibrations, as Logic's `lx.device.haptics(kind)` names them.
After an `await` or from a timer it plays nothing (`VIEW_HAPTIC` in a dev build); a pulse for a result is
Logic's `lx.device.haptics()`.
`copy(text)` puts text on the system clipboard, and `copy({ text, html })` also `html` for apps that take
formatting (HarmonyOS leaves it out), up to 2 MiB each. It settles once it is there, and rejects with
`E_INVALID_ARG` when both are empty, `E_QUOTA` over the limit and `E_INTERNAL` when the system refuses.
`lx.clipboard` is what Logic calls; its mocks do not see `copy`.

## Dialogs, popovers and menus

See [Overlays](overlays.md): where they draw against the host bars, closing, sheets, focus.

## Hit testing

A tap goes to the topmost control under the finger, in paint order (`z-*` and `order` included).
Non-interactive boxes do not block it: a decoration drawn over a button lets taps through to the button.
A point outside an ancestor's `overflow-hidden` clip hits nothing in that subtree. Transformed controls
hit-test their transformed shape; a `<link>` in text responds only on its own line pieces, a `<button to>` on its whole box. `opacity-0` content is
still hit; use `hidden` to remove a control. `pointer-events-none` lets taps through a box and its subtree
(a descendant with `pointer-events-auto` still takes them); `inert` also takes the subtree out of focus,
keys and assistive tech, as for a panel behind a sheet.

A tap on a control that changed between frames still reaches it when only its handler changed; if its
geometry or content changed, the tap is dropped rather than delivered to the wrong target.

## Keyboard

A hardware keyboard moves focus between controls in tree order and draws a focus ring. Enter and
Space press the focused control, toggle a checkbox or switch, and choose a radio option; on a link only
Enter does, as on the web, and in a text field Space is a space. A radio group
is one stop: its selected option, or its first enabled one. Inside a `role="menu"`, the up and down
arrows move between its items and wrap, Home and End go to the first and last, and a typed letter
moves to the next item whose name starts with it. Specs check focus with `toBeFocused()`.

### Key commands

`useKeyCommand(key, run, { enabled?, repeat? })` binds a key for as long as its component is
mounted, and a list binds several keys to one `run`. `run(key, details)` runs once per press, held or
not, unless `repeat` runs it again at the key-repeat rate with `details.repeat` true; there is no
key-up, as a command is a press. The newest mounted binding of a key wins. Two rules decide who hears
a key first:

- **Keyboard keys go to the focus first.** A chord (`Mod+K`, where `Mod` is ⌘ on Apple and Ctrl
  elsewhere, `Mod+Shift+…`, an `Alt+Arrow…` chord), a plain `ArrowLeft` or `ArrowRight` (a viewer's
  previous and next), a digit and `ContextMenu` (the Menu key or Shift+F10). An editor whose `keys`
  list a chord hears it first, and an editor keeps digits and the Menu key as its own; a slider, menu,
  list or tree keeps its arrows, and a menu, list or tree takes a digit as type-ahead; `ContextMenu`
  opens an `onContextMenu` at or around the focus first. The page gets what focus leaves. Nothing
  runs while an input method composes or the picker is open; your own modal dialog does not stop
  it, so pass `enabled`. Plain ⌘A, C, V, X and Y stay with editing, and the host keeps its own
  shortcuts (⌘Q). In a field, undo is the field's; use its `onUndo`. `useKeyCommand('Mod+Shift+Z')`
  is redo: outside Apple, Ctrl+Y runs it too. `enabled: false` grays the Edit menu entry.
- **Remote and media keys always reach the page**, as they mean nothing to focus: `ColorF0Red` …
  `ColorF3Blue`, `ChannelUp`, `ChannelDown`, `Info`, `Guide`, `Subtitle`, and `MediaPlayPause`,
  `MediaPlay`, `MediaPause`, `MediaStop`, `MediaTrackNext`, `MediaTrackPrevious`,
  `MediaFastForward`, `MediaRewind`, `MediaRecord`. Android, HarmonyOS and Windows deliver them while
  the page is in front, from a remote, a keyboard or a wired headset button, Windows only
  `ChannelUp` and `ChannelDown` of the remote keys; Apple platforms give media keys only to a Now
  Playing session, so there they never arrive.

A media key no binding takes goes to the full-screen video, else to whichever video or `lx.audio`
player is playing with sound, else to the one that last did: play/pause (from the start once
ended), play, pause, stop, and fast forward and rewind seek 10 s, stepping again while held (not in a
video that cannot seek). A video takes it only while its page shows and its box is in view; otherwise
the key goes to the `lx.audio` player that last sounded. An `lx.audio` player also takes next and
previous track. With no such player the key stays the system's. A wired headset's button on
Android is `MediaPlayPause` only where the page binds it; otherwise its double and long press stay
the system's.

On a TV remote only Up and Down move focus between controls; Left and Right do so inside a list,
grid or menu and are otherwise the page's `ArrowLeft` and `ArrowRight`. OK presses the focused
control. Where an `onContextMenu` is at or around the focus, there a press lands on release and a
held OK opens that menu, for remotes without a Menu key. Back stays with `useBackHandler`.

```tsx
import { DIGIT_KEYS, useKeyCommand, useLocal } from '@lingxia/view';

export function render() {
  const channel = useLocal(1);
  const typed = useLocal('');
  useKeyCommand(['ChannelUp', 'ChannelDown'], key => channel.set(channel.value + (key === 'ChannelUp' ? 1 : -1)), { repeat: true });
  useKeyCommand(DIGIT_KEYS, digit => typed.set(typed.value + digit));
  return (
    <page className="p-4 gap-2">
      <text>{`Channel ${channel.value}`}</text>
      <text className="text-muted">{typed.value || 'Type a number'}</text>
    </page>
  );
}
```

`keyCaps(key)` is how this platform writes the key, to show it beside the command: `keys`
(`["⌘", "K"]` or `["Ctrl", "K"]`, a remote's `["CH+"]`) and a spoken `label` ("Command K").

```tsx
import { keyCaps, useKeyCommand, useLocal } from '@lingxia/view';

export function render() {
  const search = useLocal(false);
  useKeyCommand('Mod+K', () => search.set(true), { enabled: !search.value });
  const caps = keyCaps('Mod+K');
  return (
    <page className="p-4 gap-3">
      <button onClick={() => search.set(true)} className="flex-row gap-2 rounded-lg bg-surface-sunken px-4 py-2">
        <text>Search</text>
        <text aria-label={caps.label} className="text-xs text-muted">{caps.keys.join(' ')}</text>
      </button>
      {search.value && <text>Search is open</text>}
    </page>
  );
}
```

Touch alone never runs a command, so every command also needs a control. In a Node
test, `screen.command('Mod+K')` runs it.

## Feedback from Logic

On desktop, `lx.ui.toast`, `alert`, `confirm` and `actionSheet` draw above the page
in the View itself. The toast is a polite live region and a dark HUD in every theme, as on the phones;
the modal and the action sheet take the theme's roles and are dialogs that hold keyboard focus, and each answers Logic as a WebView page would (the modal
with `confirm`/`cancel`, the sheet with `tapIndex`, `-1` for cancel). Button colors follow the roles
(`accent`, `text-muted`), not `confirmColor`/`cancelColor`. Any other call Logic makes into the View is
refused at once with `E_NOT_SUPPORTED`. On phones these APIs stay native.
