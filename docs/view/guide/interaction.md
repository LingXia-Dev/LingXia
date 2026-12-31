# Interaction

This chapter is about taps, gestures and keys: how to make something react, and how to follow a finger
across the screen.

```tsx
import { useLocal } from '@lingxia/view';

export function render() {
  const liked = useLocal(false);
  return (
    <page className="p-4 gap-3">
      <button
        onClick={() => liked.set(!liked.value)}
        aria-label={liked.value ? 'Unlike' : 'Like'}
        className={
          liked.value
            ? 'self-start rounded-full bg-danger p-3 text-on-danger active:scale-95'
            : 'self-start rounded-full bg-line p-3 text-text active:scale-95'
        }
      >
        {liked.value ? '♥' : '♡'}
      </button>
    </page>
  );
}
```

## Make something tappable

Put it in a `<button onClick>`. A button can hold a whole row, a card or a picture, not only text. Only
controls can be clicked: `<button>`, `<link>`, `<checkbox>`, `<switch>`, `<slider>` and the text fields.
A `<view>`, a `<text>` or an `<image>` has no `onClick`:

```tsx error VIEW_PROP
export function render() {
  return <page><view onClick={() => {}}><text>Not a control</text></view></page>;
}
```

A button has no look of its own. Give it a fill, padding and corners with classes.

## Show that it is pressed

`active:` classes apply while a finger is on the control. They change paint only, and that includes
transforms, so `active:scale-95` works. Without any, the control gets the platform's own pressed overlay.

`disabled` stops a control from being pressed. Its `disabled:` classes go on top of its other classes and may
change anything, size and spacing too: `disabled:bg-line disabled:text-muted`.

`hover:` applies only with a mouse or trackpad, when `useEnv().pointer` is `fine`. A finger never hovers.

## Composed controls

A button that holds more than text is a *composed control*. It stacks its content in a column unless you
say otherwise, with `flex-row` or `grid`.

```tsx
import { useLocal, type VectorPath } from '@lingxia/view';

const chevron: VectorPath[] = [
  { d: 'M9 6l6 6-6 6', fill: 'none', stroke: 'currentColor', strokeWidth: 2 },
];

export function render() {
  const opened = useLocal(0);
  return (
    <page className="p-4 gap-3">
      <button
        onClick={() => opened.set(opened.value + 1)}
        className="flex-row items-center gap-3 p-3 rounded-xl bg-surface
          active:bg-surface-sunken"
      >
        <image src="images/album.png" alt="" className="w-12 h-12 rounded-lg" />
        <view className="grow basis-0 gap-0.5">
          <text className="text-sm font-semibold">Morning Mix</text>
          <text className="text-xs text-muted">32 songs</text>
        </view>
        <vector
          aria-hidden
          paths={chevron}
          className="w-5 h-5 text-faint rtl:-scale-x-100"
        />
      </button>
      <text className="text-xs text-muted">Opened {opened.value} times</text>
    </page>
  );
}
```

It may also hold other controls. This row can open a page, and the switch in it still works alone:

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

The press goes to the innermost control under the finger, and only that one looks pressed. The row reacts
when you press the rest of it.

A screen reader calls the control by its `aria-label`, or else by the text and image `alt` inside it, in
order. The inner controls are read as controls of their own, and their text is left out of the row's
name.

To make the whole card a link to another page, write `<button to={…}>`. A `<link>` only works as a few
words inside a `<text>`.

## Follow a finger

`onPointer` tells you where a finger, a pen or the mouse is on the element. Use it to scrub a chart,
place a tooltip or draw:

```tsx
import { useLocal } from '@lingxia/view';

export function render() {
  const at = useLocal(50);
  return (
    <page className="p-4 gap-2">
      <view pointerAxis="x" className="h-24 rounded-xl bg-surface-sunken"
        onPointer={event => {
          if (event.phase !== 'down' && event.phase !== 'move') return;
          at.set(Math.round(100 * event.x / event.width));
        }} />
      <text className="tabular-nums">{`${at.value}%`}</text>
    </page>
  );
}
```

It works on a `view`, `button`, `vector` or `canvas`. `x` and `y` are px from the top-left of the
element's content box, the part inside its padding and border. `width` and `height` are the size of that
box.

| `phase` | When |
| --- | --- |
| `down` | a finger, pen or mouse button goes down on the element, at once |
| `move` | it moves |
| `up` | it lifts: with `taps` after a tap, with `velocityX` and `velocityY` after a drag or a hold |
| `hold` | with `pointerHold`: it has rested for about half a second |
| `cancel` | something else took the gesture, such as a scroll, a dragged element, a long press for a menu or a pen that landed, or the page lost it |
| `hover`, `leave` | a mouse moves over the element with no button down, then leaves it |

`onPointer` only watches. A button inside the element still gets its click, and the element hears that
press too.

**Inside a page that scrolls**, say which direction is yours. `pointerAxis="x"` keeps sideways movement
and leaves up and down to the scroll. The default, `"both"`, keeps everything.

**For several fingers at once**, as on a piano, add `multiPointer` and tell them apart by `pointerId`.

**With a pen**, a resting palm does not disturb the stroke: the pen takes over from the fingers when it
lands. For a drawing surface see [Fingers and pens](canvas.md#fingers-and-pens).

For tap, double tap, hold, pan and swipe callbacks on one element, use Liuli's `useGesture`. Its
`usePanZoom` does pinch, pan and wheel zoom with limits.

### Press and hold

With `pointerHold`, resting on the element sends `hold` with a small vibration, and the button under it
does not click. From then on the element has the whole gesture: `move`s, then `up` or `cancel`. Always
give another way that takes one press, such as letting the same `<button>` toggle on click.

## Dragging an element

`drag="x"` or `drag="y"` lets a finger move an element along one line, with everything in it. When
released, it springs to the nearest of its `dragSnapPoints`. Use it for sheets, swipe rows and drawers.
It works on a `<view>`, `<button>`, `<dialog>` or `<popover>`.

```tsx
import { useLocal } from '@lingxia/view';

export function render() {
  const at = useLocal(0);
  const heading = useLocal(-1);
  return (
    <page className="p-4 gap-3">
      <view
        drag="x"
        dragSnapPoints={[0, 120, 240]}
        snapBind={at}
        aria-label="Card"
        onDragStart={() => heading.set(-1)}
        onDragEnd={({ index }) => heading.set(index)}
        className="w-20 h-16 rounded-lg bg-accent transition-transform duration-300
          ease-spring"
      />
      <text className="text-sm text-muted">
        {`at ${at.value}, heading for ${heading.value}`}
      </text>
      <button onClick={() => at.set(0)}>Back to start</button>
    </page>
  );
}
```

- `dragSnapPoints` are up to 8 distances from where layout put the element, in px or in `%` of its own
  size. The first and last are also the limits.
- `snapBind` holds the index of the point it rests on. Set it, and the element springs there.
- It needs an `aria-label`, because keys and a screen reader can move it too. A `<button>` is named by
  its content.

### Swipe a row for actions

Put the actions behind the row and let the row slide:

```jsx
<button
  drag="x"
  dragSnapPoints={[0, -144, '-100%']}
  aria-actions="archive-1 delete-1"
>
```

The row lies over a row of `<button id="archive-1">` and so on. `aria-actions` names those buttons, so
that a screen reader offers them on the row itself while they are covered.

## Swipe between pages

There are no swipe handlers. A pager is a `<scroll>` that stops on each page:

```jsx
<scroll snapBind={page} className="overflow-x-auto snap-x snap-always">
```

Give each page `snap-start`. However fast the flick, it stops on the next page. `page` is a `useLocal`
number: the page it rests on. Set it to spring to another. For a feed of full-screen pages, use `snap-y`
the same way.

Tell a screen reader what it is: `role="list"` and an `aria-label` on the row of pages, `role="listitem"`
on each page. It then says "2 of 3". Its scroll action moves one page.

## Double clicks and modifier keys

`onClick` gets an event that says how it was clicked:

| Field | Meaning |
| --- | --- |
| `detail` | clicks in a row: 1, then 2, 3 and so on |
| `shiftKey`, `altKey`, `metaKey`, `ctrlKey` | the keys held; `metaKey` is Command on Apple |
| `source` | `touch`, `mouse`, `pen`, `keyboard` or `assistive` (a screen reader) |

Every click arrives. A double click is therefore a click with `detail` 1 and then one with `detail` 2:

```tsx
import { useLocal, type ClickEvent } from '@lingxia/view';

const files = ['Notes.md', 'Plan.md', 'Budget.md'];

export function render() {
  const anchor = useLocal(0);
  const picked = useLocal<number[]>([0]);
  const opened = useLocal('');
  const click = (i: number, e: ClickEvent) => {
    if (e.detail === 2) {
      opened.set(files[i]);
      return;
    }
    if (e.shiftKey) {
      const from = Math.min(anchor.value, i),
        to = Math.max(anchor.value, i);
      picked.set(files.map((_, j) => j).filter(j => j >= from && j <= to));
    } else {
      anchor.set(i);
      picked.set([i]);
    }
  };
  return (
    <page className="p-4 gap-1">
      {files.map((name, i) => (
        <button
          key={name}
          onClick={e => click(i, e)}
          className={
            picked.value.includes(i)
              ? 'p-2 rounded bg-accent text-on-accent'
              : 'p-2 rounded'
          }
        >
          {name}
        </button>
      ))}
      <text className="text-xs text-muted">{opened.value}</text>
    </page>
  );
}
```

## Reordering children

Put `onReorder` on a `<view>`, `<scroll>` or `<List>`, and people can put its children in another order.
You get the old place and the new one; change your data to match.

```tsx
import { useLocal } from '@lingxia/view';

export function render() {
  const items = useLocal([
    { id: 'm', label: 'Milk' },
    { id: 'b', label: 'Bread' },
    { id: 'e', label: 'Eggs' },
  ]);
  return (
    <page className="p-4">
      <view
        onReorder={({ fromIndex, toIndex }) => {
          const next = items.value.slice();
          next.splice(toIndex, 0, ...next.splice(fromIndex, 1));
          items.set(next);
        }}
      >
        {items.value.map(item => (
          <view key={item.id} className="flex-row items-center h-12">
            <text className="grow">{item.label}</text>
            <view
              reorderHandle
              aria-label={`Move ${item.label}`}
              className="w-10 self-stretch"
            />
          </view>
        ))}
      </view>
    </page>
  );
}
```

- With a finger, a long press on a child lifts it. The others make room.
- A `reorderHandle` inside a child is its grip. Moving it lifts the child at once. A mouse or pen can
  lift only by a grip, so give each child one.
- Key the children by your data, and render the new order when `onReorder` runs. Otherwise they slide
  back.

## Zooming and the wheel

`onPinch` makes an element zoomable. Two fingers, a trackpad pinch, Ctrl + wheel, the `+` and `-` keys
and a screen reader's zoom actions all arrive as the same event:

```tsx
import { useLocal } from '@lingxia/view';

// A range of a chart: `start` is the first fraction shown,
// `zoom` how much is magnified.
export function render() {
  const zoom = useLocal(1),
    start = useLocal(0),
    cursor = useLocal(0);
  return (
    <page>
      <view
        aria-label="Sales"
        pointerAxis="x"
        className="h-40"
        onPointer={e => {
          if (e.phase === 'move') cursor.set(e.x / e.width);
        }}
        onPinch={e => {
          if (e.phase !== 'move') return;
          const next = Math.min(20, Math.max(1, zoom.value * e.scale));
          // The point that was under the fingers stays under them.
          const under = start.value + (e.x - e.panX) / e.width / zoom.value;
          start.set(
            Math.min(1 - 1 / next, Math.max(0, under - e.x / e.width / next)),
          );
          zoom.set(next);
        }}
      />
      <text>{`${Math.round(cursor.value * 100)}% · ${zoom.value.toFixed(1)}x`}</text>
    </page>
  );
}
```

`event.scale` is the change since the last event, so the new zoom is `zoom * event.scale`. Above 1 zooms
in. `event.x` and `event.y` are the center in the content box, and `event.panX` and `event.panY` say how
far it moved.

`onPinch` works on a `view`, `vector` or `canvas` and needs an `aria-label`. Show zoom buttons as well:
people who use a switch, their voice or one hand need them.

`onWheel` takes the mouse wheel and a trackpad's two-finger scroll over the element, in px, instead of
the scroll around it. Pass `undefined` to give the wheel back, for example while a picture is not zoomed.

When you pan, mind the sign:

| Event | In a pan |
| --- | --- |
| `PinchEvent` | `x += e.panX` |
| `WheelInputEvent` | `x -= e.deltaX` |

## Open a menu on a long press

`onContextMenu` runs when someone asks for an element's menu: a [long press](#holding), or a right
click. Nothing is drawn for you, so open your own menu:

```tsx
import { useLocal } from '@lingxia/view';

export function render() {
  const menu = useLocal(false);
  return (
    <page className="p-4">
      <button
        id="note"
        onClick={() => {}}
        onContextMenu={() => menu.set(true)}
        className="rounded-xl bg-surface p-3"
      >
        Shopping list
      </button>
      <popover
        id="note-menu"
        bind={menu}
        anchor="note"
        role="menu"
        aria-label="Note"
        className="rounded-xl bg-surface-overlay p-1 shadow-lg"
      >
        <button role="menuitem" onClick={() => {}} className="px-3 py-2">
          Rename
        </button>
      </popover>
    </page>
  );
}
```

It works on a `<view>`, `<button>`, `<link>` or `<text>`. The event has the point, so that you can open
the menu there: `x` and `y` in the element's content box, `pageX` and `pageY` on the page. `source` is
`"touch"`, `"mouse"` or `"keyboard"`. More about menus in [Overlays](overlays.md).

## React to hover

`hover:` classes change the look. To do something, such as load a preview, use `onPointerEnter` and
`onPointerLeave` on a `<view>`, `<button>` or popover. They hear a mouse, a pen or a trackpad. A finger
never hovers, so what hover reveals needs a press too.

## Drop files

On a desktop, `onDrop` makes an element a target for files:

```jsx
<view
  onDrop={({ files }) => actions.upload({ paths: files.map(file => file.path) })}
  onDropOver={({ over }) => inside.set(over)}
  className={inside.value ? 'bg-accent-soft' : ''}
>
```

Each file has `path`, `type`, `name` and `size`. The path is a copy in the lxapp's temp storage
(`lx://temp/…`). Pass it to a Logic action, which can read it with `lx.fs` or upload it. To keep the
file, copy it to `lx://userdata/…`, which stays. `onDropOver` says when a drag enters and leaves, so you can highlight the
target.

## Vibrate, or copy text

Both are called from a handler.

- `haptics()` plays a small tick, for a value that snapped into place. It comes with the frame your
  change draws.
- `copy(text)` puts text on the clipboard. `copy({ text, html })` adds formatting for apps that take it.

## Keyboard

With a hardware keyboard, Tab moves through the controls in the order they are written, and the focused
one gets a ring. You do not have to do anything for it.

- Enter and Space press a button, toggle a checkbox or switch, and choose a radio option.
- A link opens with Enter only, as on the web. In a text field, Space is a space.
- A radio group is one stop: its selected option, or its first enabled one.
- In a `role="menu"`, up and down move between the items and wrap around. Home and End go to the first
  and last. A letter goes to the next item that starts with it.

### Hold Space

Use `heldKeys` on an `input` or `textarea`. Focus the field and hold Space to switch tools.

```tsx
import { useLocal } from '@lingxia/view';

export function render() {
  const name = useLocal(''), hand = useLocal(false);
  return (
    <page className="p-4 gap-2">
      <input aria-label="Name" bind={name}
        heldKeys={{ Space: ({ held }) => hand.set(held) }} />
      <text>{hand.value ? 'Hand' : 'Pencil'}</text>
    </page>
  );
}
```

You get one `true` and one `false`. Space never repeats or types in this field. Shift is fine.
Ctrl, Cmd or Alt with Space does not start a hold. Pressing a modifier later leaves it alone.
An on-screen keyboard types as usual. Space used by an input method stays with it.

Letting go ends the hold. So does losing field or window focus, hiding the page, opening a system
menu or dialog, or removing the field or its Space handler. The last handler that listed Space gets
`false`. A closed page runs no handler. Let go before starting again. A drag already under way
can finish on its own. See [Pan a canvas](canvas.md#pan-a-canvas).

### Key commands

`useKeyCommand` runs a function when a key is pressed, while the component is on the page. `Mod` is ⌘ on
Apple and Ctrl elsewhere. `keyCaps(key)` tells you how to write the key on this platform:

```tsx
import { keyCaps, useKeyCommand, useLocal } from '@lingxia/view';

export function render() {
  const search = useLocal(false);
  useKeyCommand('Mod+K', () => search.set(true), { enabled: !search.value });
  const caps = keyCaps('Mod+K');
  return (
    <page className="p-4 gap-3">
      <button onClick={() => search.set(true)}
        className="flex-row gap-2 rounded-lg bg-surface-sunken px-4 py-2">
        <text>Search</text>
        <text aria-label={caps.label} className="text-xs text-muted">
          {caps.keys.join(' ')}
        </text>
      </button>
      {search.value && <text>Search is open</text>}
    </page>
  );
}
```

Its `keys` are `["⌘", "K"]` or `["Ctrl", "K"]`, and a remote's key is `["CH+"]`. Its `label` is what to
say aloud, "Command K".

You can bind one key or a list, also from a TV remote:

```tsx
import { DIGIT_KEYS, useKeyCommand, useLocal } from '@lingxia/view';

export function render() {
  const channel = useLocal(1);
  const typed = useLocal('');
  useKeyCommand(
    ['ChannelUp', 'ChannelDown'],
    key => channel.set(channel.value + (key === 'ChannelUp' ? 1 : -1)),
    { repeat: true },
  );
  useKeyCommand(DIGIT_KEYS, digit => typed.set(typed.value + digit));
  return (
    <page className="p-4 gap-2">
      <text>{`Channel ${channel.value}`}</text>
      <text className="text-muted">{typed.value || 'Type a number'}</text>
    </page>
  );
}
```

A command runs once per press, however long the key is held. With `{ repeat: true }` it runs again while
held. `{ enabled: false }` turns it off for a while.

A finger alone can never run a command, so every command also needs a control.

## Details

### Presses

- A finger may miss a small control by a little. A press that hits nothing goes to the nearest control
  whose box, grown around its center to 44 px on iOS and HarmonyOS or 48 px on Android, reaches the
  point. A press inside another control's box always belongs to that control. A mouse gets no such
  growth. `touch-target-none` turns it off for a control. Tests read the grown box as `targetRect`.
- A click plays the platform's click feedback.
- A press belongs to its control, not to the frame it began on. If the control changes under the finger,
  releasing still runs its newest handler. Only a control that went away cancels the press.
- A tap that arrives after its control changed still counts when only the handler changed. If the control
  moved or its content changed, the tap is dropped rather than given to the wrong target.
- Clicks count as one series (`detail`) when each lands on the same element within 300 ms. A key or a
  screen reader is always 1.

### What a tap hits

- A tap goes to the topmost control under the finger, as drawn, `z-*` and `order` included.
- A box that is no control does not block it: a decoration over a button lets taps through.
- Outside an ancestor's `overflow-hidden` box, nothing in it is hit.
- A transformed control is hit in its transformed shape. A `<link>` reacts only on its own pieces of
  text, a `<button to>` on its whole box.
- `opacity-0` content is still hit. Use `hidden` to remove a control.
- `pointer-events-none` lets taps through a box and all in it, except a part with `pointer-events-auto`.
- `inert` also takes everything in the box out of focus, keys and assistive tech, as for a panel behind a
  sheet.

### What a composed control may not hold

These fail with `VIEW_BUTTON`:

- a `<scroll>` or `<List>`, since a drag in it would both scroll and press;
- a `<dialog>`, or an auto or manual `<popover>`: put it beside the control;
- nothing but another control: put the action on that one instead.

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

A `mode="hint"` popover may stay inside, for example under a short time in a row to show the full one. It
opens under a resting mouse and never under a finger, which is pressing the row. So give the short time
an `aria-label` with the full form.

A `<checkbox>` may hold layout, text, images and vectors too.

### A button that is a link

- `<button to>` looks pressed, hovered and focused as a whole, and is announced as a link. Enter opens it
  and Space does not. With `role="menuitem"` it is a row in a menu that navigates, and Space works too.
- It may hold a button that does its own thing.
- It takes no `onClick`, `popoverTarget`, gesture or other role. `aria-current`, `interestFor` and
  `disabled` still work.

### Pointer events

- Every phase has `button`. Touch, pen, hover, leave and the left button give `"primary"`.
  Add `middleButton` beside `onPointer` for `"middle"`. The innermost element that asks gets it,
  even over a button, field or other observer. A `webview` keeps it for the web page.
  If nobody asks, nothing happens. Right click still opens `onContextMenu`.
- Middle reports both axes at once, whatever `pointerAxis` says. It never clicks, moves focus,
  gives `taps` or starts a hold or other gesture. While it is down the wheel works, other mouse
  buttons and hover do nothing. A left press also blocks middle. A pen can land without canceling
  middle. Use `multiPointer` to hear fingers too. An interruption sends `cancel`.
- `x` and `y` can fall outside the box, and are not mirrored in a right-to-left page.
- `pageX` and `pageY` are the point on the page, as the web's `clientX` and `clientY`. The page itself
  never scrolls. Use them when the drag moves the element, such as a column's edge: `x` would shift with
  it.
- When the page is slower than the finger, you get the latest `move`, and `samples` has every position
  since the last one.
- Every event also has `pointerId` (0 to 9), `pointerType` (`touch`, `pen` or `mouse`), a pen's
  `pressure`, the modifier keys, and `timeStamp`, when the input happened.
- A tap is an `up` without real movement or a long press. `taps` is 1, or 2 for a second tap at the same
  place within 300 ms; a third starts again at 1. The first `up` is never held back. If a single tap must
  not fire on a double tap, start a 300 ms `useTimer()` on `taps === 1` and cancel it on `taps === 2`.
- With `pointerAxis` on one axis, `down` comes at once and moves wait until the direction is clear. Then
  you get the moves, or one `cancel`, but never moves followed by `cancel`. The other axis goes to the
  page's scroll, as with CSS `touch-action: pan-y`.
- `pointerAxis="none"` keeps nothing: you hear `down`, `hold` and `up`, and no move before a hold. Any
  scroll or drag around it takes the finger, and then `cancel` comes. The back swipe and pull to refresh
  still work over it. Use it for the pages of a pager that want taps and holds.
- An element hears one pointer at a time; a second finger goes to whatever else it lands on. With
  `multiPointer`, it hears all. Each element follows its own finger, so two game buttons can be held at
  once. Let those act on `down`, since `onClick` is one press at a time:
  `onPointer={e => e.phase === 'down' && jump()}`.
- At the edge of the screen, the system's own gestures win.

### Holding

- `hold` waits half a second, or on Android the system's long-press time, and comes at the point of the
  `down`.
- After it, the element has both axes, whatever `pointerAxis` says. No scroll, drag, pull to refresh or
  back swipe starts. The `up` has no `taps`.
- Moving away or a second finger before that time cancels the hold.
- It works with touch, a pen and the mouse's primary button.
- It cannot sit on the same element as `onContextMenu`. On different elements, the innermost under the
  finger takes the long press.

### An element that keys can adjust

A chart you scrub with a finger should also work with keys and a screen reader. Give it `onAdjust`,
`aria-valuenow`, `aria-valuemin`, `aria-valuemax` and an `aria-valuetext` such as "March: 42". It becomes
a keyboard stop. Left and Right, or Up and Down with `pointerAxis="y"`, and the reader's own actions call
`onAdjust` with `direction` `increment` or `decrement`. `onPointer` does not hear them.

### Which gesture wins

| Gesture | What happens |
| --- | --- |
| tap | the control's handler runs, or a text field takes focus |
| drag, fling | moves a `drag` element on its axis, or drags a `<slider>`, or else scrolls the innermost `<scroll>` or `<List>` on that axis |
| long press | `hold`, or `onContextMenu`, or selects text where `select-text` is set; a text field shows its text menu |

Nothing can be dragged from one element to another, except to put a container's
[children in order](#reordering-children).

### Pen and fingers

- When a pen lands, every touch on the page ends with `cancel`: a scroll stops in place, a pull closes
  without refreshing, a pressed button does not click. The `cancel` has the touch's own `pointerType`
  and the same `timeStamp` as the pen's `down`.
- A finger that lands while the pen is down is ignored until it lifts, even if the pen lifts first. A pen
  that only hovers changes nothing.
- A `multiPointer` element under the pen is the exception: it hears the pen and its fingers together.
- A pen used alone scrolls, pulls to refresh, swipes back, presses and selects text as a finger does. It
  never takes part in a pinch.

### Pinch and wheel

- A pinch sends `start`, `move`s, then `end` or `cancel`. `source` is `touch`, `trackpad`, `mouse` (the
  wheel with Ctrl, or with Cmd on Apple) or `keyboard`. After fingers, `end` has the release speed.
- The wheel sends `start`, `move`s and `end`, after the glide or shortly after the last notch.
  `pointerAxis` says which axis it keeps; the other stays with the page and reads 0.
- `deltaX` and `deltaY` are the web's: how far a scroll would move, positive to the bottom and the right.
  `panX` and `panY` are the opposite: how far the content under the fingers moved.
- A scroll, sheet, slider or long press already under way keeps its finger, and a second is ignored. Two
  fingers that land on an `onPinch` element before anything moves, or within 150 ms of each other, are
  its pinch, even if a scroll had begun. A finger that an `onPointer` element inside is already following
  stays with it.
- With fewer than two fingers left, the pinch ends. The remaining finger goes to the element's
  `onPointer` with a fresh `down` once it moves. If it lifts first, nothing is reported.
- An `onPinch` element is a keyboard stop. `+`, `=` and `-` zoom it from anywhere inside. With `onWheel`
  too, the arrows and Page Up and Page Down pan it, and a screen reader pans with its scroll actions.
- `onPinch` cannot sit with `multiPointer`.

### Rules for `drag`

- Past the first or last point, the element follows only part of the finger. A flick moves at least one
  point on. In a right-to-left page, `x` distances are mirrored.
- The release is a spring of 300 ms without bounce. `transition-transform` with a `duration-*` and
  `ease-*` changes it: `transition-transform duration-500 ease-spring-bouncy`. Without
  `transition-transform`, those two time only the release and animate no class change.
- `snapBind` changes when the element lands, not while it moves. A value you set while a finger holds it
  waits, and then the finger's point wins.
- `onDragStart()` runs once the finger has really moved on the axis; a press inside is canceled then.
  `onDragEnd({ index, velocity })` runs on release, with the point it heads for and the speed in px per
  second.
- A finger on a moving element catches it where it is.
- While a swipe row is closed, the buttons behind it are not in a screen reader's order. The row offers
  them as its actions, named by their text.
- A scroll inside on the same axis shares the gesture. The element first moves toward its lowest offset,
  which opens a sheet, then the scroll scrolls. On the way back, the scroll returns to its start before
  the element closes. The release flicks whichever moved last. `overscroll-contain` on the inner scroll
  keeps the gesture there.
- Movement past the element's points goes to a scroll around it on the same axis. A finger across the
  axis scrolls as if the element were not there.
- On a desktop, a two-finger trackpad swipe drags it, and its momentum is the flick. A scroll inside that
  can still move that way, or an `onWheel` element inside, takes the swipe first. A mouse wheel never
  drags it.
- A screen reader hears an adjustable with a value from 1 to the number of snap points, and can step it.
  So can the arrow keys on its axis, Home and End.

### Rules for `onReorder`

- Children move along the main axis: sideways in a row or a horizontal scroll, else up and down. In
  `row-reverse`, `column-reverse` and right-to-left, places still count in the children's own order.
- The lift comes with a vibration, and the child is drawn above the others. Near the edge of the scroll
  around it, that scroll moves.
- A child with `onContextMenu` keeps the long press for its menu and lifts only by its grip. So does a
  press on a text field, a `<button repeat>`, selectable text or a hint inside a child.
- A `reorderHandle` needs an `aria-label` and cannot have `onPointer` or `drag`.
- `reorderFixed` on a child keeps it in place, and no child can be dropped across it. `fromIndex` and
  `toIndex` still count it.
- On release the child slides into its place, and only then does `onReorder` run. A drop where it started
  reports nothing.
- The children keep their dragged places until you render the new order. After a second without it, they
  slide back.
- Do not give the children `transition-layout`: the drop has already put them where they go.
- With the grip focused, the arrow keys on the axis move the child one place, and Home and End to the
  ends. A screen reader finds a button with "move earlier" and "move later"; on HarmonyOS and Windows it
  uses the keys. The child is scrolled into view, and focus stays on its grip. Nothing is said aloud for
  you, so announce the new place in a `role="status"` text.
- In a `<List>`, places are item indices. At the edge, the list scrolls on past rows that are not built
  yet, and End moves a row after the last item. Rows that load meanwhile do not end the drag. A drop
  counts only while the moved row's key is still at `fromIndex`.

### Menus on a long press

- The innermost element with `onContextMenu` is asked, once per gesture. The Menu key asks too.
- After a long press, the same finger no longer clicks, scrolls or drags. An `onPointer` element under it
  hears `cancel`.

### Dropped files

At most 64 files arrive in one drop. `omitted` holds `"files"` when some could not be copied. When
targets lie in each other, the innermost under the pointer takes the drop.

### Haptics and the clipboard

- `haptics(kind)` takes `'selection'`, the default, or `'short'` and `'long'`, which are the vibrations
  of Logic's `lx.device.haptics(kind)`. After an `await` or from a timer it plays nothing, and a
  development build reports `VIEW_HAPTIC`. For the result of an action, call `lx.device.haptics()` in
  Logic.
- `copy` takes up to 2 MiB of text and 2 MiB of `html`. Its promise settles once the text is on the
  clipboard. It rejects with `E_INVALID_ARG` when both are empty, `E_QUOTA` over the limit, and
  `E_INTERNAL` when the system refuses. `lx.clipboard` is what Logic calls; its mocks do not see `copy`.

### Who hears a key first

The newest component on the page that binds a key wins. `run(key, details)` has `details.repeat` true for
a repeat. There is no key-up.

**Keyboard keys go to the focus first**, and the page gets what is left:

- These are chords (`Mod+K`, `Mod+Shift+…`, `Alt+Arrow…`), a plain `ArrowLeft` or `ArrowRight`, digits,
  and `ContextMenu`, which is the Menu key or Shift+F10.
- A text field hears the chords in its `keys` first, and keeps digits and the Menu key. A slider, menu,
  list or tree keeps its arrows, and the last three take a digit as the start of a name. `ContextMenu`
  first opens an `onContextMenu` at or around the focus.
- Nothing runs while an input method composes, or while the picker is open. A dialog of your own does not
  stop a command; use `enabled` for that.
- Plain ⌘A, C, V, X and Y stay with editing. The host keeps its own shortcuts, such as ⌘Q.
- In a field, undo belongs to the field; use its `onUndo`. `useKeyCommand('Mod+Shift+Z')` is redo, and
  outside Apple Ctrl+Y runs it too. `enabled: false` grays the entry in the Edit menu.

**Remote and media keys always reach the page.** They are `ColorF0Red` to `ColorF3Blue`, `ChannelUp`,
`ChannelDown`, `Info`, `Guide` and `Subtitle`, and `MediaPlayPause`, `MediaPlay`, `MediaPause`,
`MediaStop`, `MediaTrackNext`, `MediaTrackPrevious`, `MediaFastForward`, `MediaRewind` and `MediaRecord`.

- Android, HarmonyOS and Windows deliver them while the page is in front, from a remote, a keyboard or a
  wired headset. Of the remote keys, Windows has only `ChannelUp` and `ChannelDown`. On Apple platforms
  media keys go to a Now Playing session, so they never arrive.
- A media key that no component binds goes to the full-screen video. Without one, it goes to the video or
  `lx.audio` player that is playing with sound, or else to the last one that did. It can play or pause
  (from the start once ended), play, pause and stop. Fast forward and rewind move 10 s, again while held,
  but not in a video that cannot seek.
- A video takes such a key only while its page shows and its box is in view. Otherwise the key goes to
  the `lx.audio` player that last sounded, which also takes next and previous track. With no player at
  all, the key stays the system's.
- On Android a wired headset's button is `MediaPlayPause` only where the page binds it. Otherwise its
  double and long press stay the system's.

### TV remotes

Only Up and Down move the focus between controls. Left and Right do so inside a list, grid or menu;
elsewhere they are the page's `ArrowLeft` and `ArrowRight`. OK presses the focused control. Where there
is an `onContextMenu` at or around the focus, OK presses on release, and holding it opens the menu. Back
belongs to `useBackHandler`.

### In tests

In a Node test:

- a pointer: `screen.pointer(node, { phase, x, y, width, height, pointerId?, pointerType?, button? })`; a hold is the
  same with `phase: 'hold'`
- one step: `screen.adjust(node, direction)`
- a pinch: `screen.pinch(element, { x, y, width, height, scale })`
- the wheel: `screen.wheel(element, { x, y, width, height, deltaY })`
- Hold Space with `screen.holdKey(field, 'Space', () => screen.pointer(pad, down))`.
- a key command: `screen.command('Mod+K')`

On a device:

- Drag with `await t.app.view.drag(pad, { dx: 40, dy: 20, button: 'middle' })`.
- Hold Space on a focused field with `await field.holdKey('Space', async () => { await t.app.view.drag(pad, { dx: 40, dy: 20 }) })`.
  Both test helpers release Space even if the callback fails.
- a pointer: `t.app.view.scrub(locator, { from, to })`
- a hold: `(await t.app.view.touch(at, { press: true })).hold(ms)`
- a pinch: `t.app.view.pinch(locator, { scale })`
- the wheel: `t.app.view.wheel(locator, { deltaY, ctrlKey? })`

About these:

- The points of `scrub` are from the element's outer box, padding and border included.
- `pinch` and `wheel` resolve after the page has heard `end`.
- `locator.performAction('contextmenu')` asks for a menu, and `performAction('Delete')` runs a row's
  action. `increment`, `decrement` and, on a dialog, `dismiss` work the same way.
- A dragged element's value is its point, `toHaveValue('2')`, and the accessibility tree shows
  `drag: { axis, index, count }`.
- `toBeFocused()` checks focus.
