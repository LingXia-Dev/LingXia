# Overlays

Dialogs, sheets, menus, popovers and toasts: anything that lies over the page.

```tsx
import { useLocal } from '@lingxia/view';

export function render() {
  const open = useLocal(false);
  return (
    <page className="p-4 gap-3">
      <button
        popoverTarget="more"
        aria-label="More"
        className="self-end rounded-full p-2 bg-surface"
      >
        ⋯
      </button>
      <popover
        id="more"
        role="menu"
        aria-label="Actions"
        className="rounded-xl bg-surface-overlay p-1 shadow-lg"
      >
        <button
          role="menuitem"
          onClick={() => open.set(true)}
          className="px-3 py-2 rounded-lg active:bg-surface-sunken"
        >
          Delete…
        </button>
      </popover>
      <dialog
        bind={open}
        closedBy="any"
        aria-label="Delete note?"
        className="mt-auto mb-0 w-full rounded-t-2xl bg-surface-overlay p-4 gap-3
          backdrop:bg-scrim transition-transform duration-300
          starting:translate-y-full exit:translate-y-full"
      >
        <text className="text-lg font-semibold">Delete note?</text>
        <button
          onClick={() => open.set(false)}
          className="rounded-xl bg-danger p-3 text-on-danger"
        >
          Delete
        </button>
      </dialog>
    </page>
  );
}
```

There are two elements. A `<dialog>` takes over: the page behind it cannot be used until it closes. A
`<popover>` is a lighter panel next to something, such as a menu. Both are drawn above the whole page,
wherever you write them.

## Ask or tell with a dialog

Give a `<dialog>` a boolean `useLocal` as `bind` and an `aria-label`. Set the value to true to open it.
When someone closes it, the value becomes false.

`closedBy` says how people can close it:

| `closedBy` | Closes on |
| --- | --- |
| `closerequest`, the default | Escape and Android's back |
| `any` | a tap beside the dialog too |
| `none` | nothing: only your code closes it |

A closed dialog or popover renders nothing. A `useLocal` inside starts again at the next opening, so keep
a draft in one outside.

## Slide up a sheet

A dialog is centered by its margins. `mt-auto mb-0 w-full` puts it at the bottom edge, as in the example
above. `starting:` and `exit:` classes make it slide in and out; see [Motion](motion.md#enter-and-exit).

To let people drag it, add `drag="y"`, `dragSnapPoints` and `snapBind`:
[Dragging an element](interaction.md#dragging-an-element). A dialog that is dragged off the screen asks
to close.

For a sheet that leaves the page usable, such as results over a map, use a
`<popover id="results" mode="manual" role="dialog">` with the same classes.

## Open a menu or a popover

Give the `<popover>` an `id`, and a `<button>` the same name as `popoverTarget`. The button opens and
closes it. No state is needed. A `<link>` inside a text can do it too.

For a menu, add `role="menu"` and use `<button role="menuitem">` for the items. An item closes the menu
after its `onClick`. `keepOpen` leaves it open, for something people press twice, such as a zoom step.

A menu item with a `popoverTarget` of its own opens a submenu.

A popover opens below its button. `positionArea` picks another side:

```jsx
<popover id="more" style={{ positionArea: 'top' }}>
```

A popover never covers its anchor. If it does not fit, it flips to the other side, then scrolls inside.
Near the tab bar, open it upward or use a sheet, because a popover is drawn under the bars.

To open a popover from your code, give it `bind`, and `anchor` with the `id` of the element it belongs
to.

## Show a toast

```jsx
<popover id="saved" bind={saved} mode="manual" closeAfterMs={3000} role="status"
  className="mb-6 rounded-full bg-surface-overlay px-4 py-2 shadow-lg">
  <text>Saved</text>
</popover>
```

`saved` is a boolean `useLocal`: set it to true to show the toast. `mb-6` puts it near the bottom; without it, it is
centered. Every popover needs an `id`.

`mode="manual"` keeps a tap elsewhere from closing it. `closeAfterMs` closes it by itself. The time stops
while a finger, the mouse or the focus is on it, so that people can finish reading.

## Explain on hover

A hint is a `<popover mode="hint" role="tooltip">`. Name it as `interestFor` on what it explains:

```jsx
<button interestFor="why" onClick={share}>Share</button>
<popover id="why" mode="hint" role="tooltip">
  <text>Anyone with the link can read it</text>
</popover>
```

It shows half a second after the mouse rests there, or a key moves the focus there. A finger never sees
the hint of a button or a link. Put what people must read behind something they can tap.

## Keep it open when something is unsaved

`onCloseRequest` runs before a dialog or popover closes. Call `event.preventDefault()`, before any
`await`, to keep it open:

```jsx
<dialog bind={open} aria-label="New note" onCloseRequest={event => {
  if (!draft.value) return;
  event.preventDefault();
  asking.set(true);
}}>
```

`event.reason` says what asked: `escape`, `back`, `dismiss` (a screen reader), `backdrop`, `outside` (a
tap beside an auto popover) or `drag` (a sheet dragged off the screen).

## Point at one thing

`spotlight={8}` on an anchored popover dims the page, except for a hole 8 px around its anchor. Use it
for a step of a tour. A press inside the hole reaches the anchor.

## Something that stays across pages

Dialogs and popovers belong to their page. For a panel that stays while people move on, such as a mini
player, open another page as a float from Logic: `lx.nav.open({ page }, { placement: 'float' })`. A float
or a window is always above the page, its dialogs included.

## Focus and assistive tech

You get this without doing anything:

- A dialog holds the focus: Tab stays inside, and a screen reader reads only the dialog.
- With a hardware keyboard, opening a dialog focuses its first control. Closing it puts the focus back.
  Opened by a finger, it leaves the focus alone.
- A `popoverTarget` button says whether its popover is open (`aria-expanded`).
- Escape and back close only the topmost one.
- In a menu, the arrow keys, Home, End and letters move between items: see
  [Keyboard](interaction.md#keyboard).

A popover with `role="dialog"`, such as a panel of settings, is announced as a dialog, but Tab can leave
it and the page stays readable. Add `aria-modal` to hold the focus as a `<dialog>` does.

For suggestions under a field, add `autoFocus={false}` to such a popover. The focus then stays in the
field, and Tab reaches the panel after the page's controls.

## Details

### Opening and closing

- A dialog takes `bind`, or `open` with `onOpenChange`. With `open`, a request to close calls
  `onOpenChange(false)`, and the dialog stays until you set `open` to false.
- A popover takes `bind`, `open`, or neither, and then its buttons drive it. In all three, `onOpenChange`
  hears every opening and closing that your code did not do.
- `mode="auto"`, the default, closes on a tap outside, on Escape or back, and when another auto popover
  opens. The tap that closes it reaches nothing else.
- `mode="manual"` closes only by its button or your code. `closedBy="closerequest"` lets Escape, back and
  a screen reader close it too. It is refused together with `closeAfterMs`.
- A manual popover without that, and a dialog with `closedBy="none"`, get no requests, so they take no
  `onCloseRequest`.
- A popover closes, with `onOpenChange(false)`, when the button that opened it or its `anchor` leaves the
  page. One opened from state without an anchor stays. The picker of a date, time or select field closes
  with its field.
- At most 16 are open at once ([limits](../reference/limits.md)). Another stays closed with a
  `VIEW_BUDGET` warning and does not call `onOpenChange`.
- A component inside a `<text>` may return its `<link>` and the panel it opens together. The panel takes
  no room in the line. Such a `<text>` cannot be the root of the page.

### Bars and edges

- On phones, a dialog also covers the navigation bar and tab bar while it is open or closing. They take
  no input then, and a screen reader skips them. The tab bar is never shown or hidden by an overlay.
- A dialog docked to an edge of the screen, such as a sheet or a drawer, adds the padding for the system
  bars there by itself. If you need the numbers inside a dialog, read `env.safeArea`, not `env.insets`,
  which includes the bars it covers.
- Overlays keep above the keyboard and are not cut off by what they are written in.
- A dialog reads the page's size class, also inside a `<SizeClassScope>`. A popover keeps that of its
  opener. See [Layout](layout.md).

### Where an anchored popover opens

A popover never covers its anchor. It has the room between the bars and above the keyboard, less 8 px at
each edge.

1. **It opens on its side**, below unless `positionArea` says otherwise, 4 px from the anchor or its own
   margin on that side.
2. **If it does not fit, it flips** to the other side when it fits there. If it fits on neither, one that opens
   above or below takes the side with more room, or its own on a tie. One that opens beside its anchor goes below
   or above it.
3. **If that side is too short, it scrolls inside.** Its height ends halfway down a row, so that people
   see there is more. The focused option, or the one a field names as `aria-activedescendant`, scrolls
   into view. If even the roomier side has less than about two rows, 96 px, the page first scrolls to
   make that room.
4. **When a field has the focus and the keyboard opens**, the page brings the field into view first and
   then places the popover. A list of suggestions never hides the line you type in.




- `positionArea` takes `top` (or `top span-inline-start` and so on), and `inline-end` or `inline-start`
  for beside the anchor, centered on it. Add `span-block-end` or `span-block-start` to line up its top or
  bottom with the anchor's, as for a submenu. 
- A popover within 1 px of fitting is never made shorter.
- The steps are taken again when the page lays out. While the page scrolls, an open popover follows its
  anchor and takes them too.
- Anchored to words inside a `<text>`, it takes the columns of their first line, and the rows from their
  first line to their last, so it covers none of them.
- With `mode="manual"` there is no backdrop, so a field under the popover keeps its taps and its focus.

### Backdrop

`backdrop:` classes style what lies behind a dialog; it is `bg-scrim` unless you change it. With
`starting:` or `exit:` styles on the dialog, it fades with the dialog's own `duration-*` and `ease-*`, or
in 200 ms, and stays until the panel has gone. Without them, both come and go at once.
`backdrop:starting:`, `backdrop:exit:`, `backdrop:duration-*` and `backdrop:ease-*` change that.

### Dragged sheets

- A dialog that comes to rest wholly off the screen asks to close, unless it has `closedBy="none"`. Its
  backdrop fades with how much of it shows. Its `exit:` styles have nothing left to show by then.
- A manual popover has no backdrop. Escape and back leave it open, unless it has
  `closedBy="closerequest"`. Without that, dragging it off closes nothing: hear it from
  `onSnapIndexChange` and set `open` to false there.
- An auto popover with `drag` does ask to close, and its `backdrop:` fades as a dialog's does.

### Submenus

A choice in a submenu closes every menu above it, and Escape only the innermost. Right opens a submenu
and Left closes it, the other way round in a right-to-left page. A submenu has no backdrop of its own, so
a press on another item of its menu reaches that item.

### Toasts

The time of `closeAfterMs` counts only while the page shows and is not frozen by a test (`still`). It pauses
for a press, a resting pointer, and the focus of a keyboard or a screen reader. It is never shorter than
the system's own setting for reading time, on Android and Windows. When it ends, `onOpenChange(false)`
runs. A test moves it on with `advanceTime`.

### Hints

- `interestFor` goes on a `<button>`, a `<link>` inside a text, a `<view>` or a `<text>`.
- When the mouse leaves, the hint waits a moment, so that people can move into it. Escape or a press
  elsewhere hides it.
- A long press shows the hint of a `<view>` or a `<text>`, unless its text can be selected, it has
  `onContextMenu`, or it is inside something that can be pressed. Keys do not reach these two and their
  hint is not read aloud, so they need an `aria-label` that says it in full.
- While the hint of a button or a link shows, a screen reader reads it as the description of what it explains, unless that has its
  own `aria-describedby`.
- A hint closes only other hints. Menus and auto popovers stay open.

### Spotlight

The hole has corners like the anchor's. It follows the anchor when the page lays out or scrolls, but not
a `transform`, `scale-*` or `rotate-*`, and goes away while the anchor is out of view. A press on the
dimmed part does nothing, or closes a `mode="auto"` popover. `backdrop:` classes style the dimming. A
screen reader can still read the page, and Tab keeps its order.

### Messages from Logic on a desktop

On phones, `lx.ui.toast`, `alert`, `confirm` and `actionSheet` are native. On a desktop they are drawn in
the View, above the page. The toast is dark in every theme and is announced politely. The others follow
the theme, are dialogs that hold the keyboard focus, and answer Logic as in a WebView page: a modal with
`confirm` or `cancel`, a sheet with `tapIndex`, which is `-1` for cancel. Their buttons use the theme's
`accent` and `text-muted`, not `confirmColor` and `cancelColor`. Any other call from Logic into the View
is refused with `E_NOT_SUPPORTED`.

### In tests

Find a dialog with `getByRole('dialog', { name })`, and close it as people do with
`locator.performAction('dismiss')`. A screen reader's dismiss works on every dialog and popover that
Escape can close, whatever its role, and `onCloseRequest` is asked first.
