# Overlays

`<dialog>` and `<popover>` draw in the top layer: above the
whole page whatever their place in the tree, unclipped by their ancestors, under the system bars and above
the keyboard.

```tsx
import { useLocal } from '@lingxia/view';

export function render() {
  const open = useLocal(false);
  return (
    <page className="p-4 gap-3">
      <button popoverTarget="more" aria-label="More" className="self-end rounded-full p-2 bg-surface">⋯</button>
      <popover id="more" role="menu" aria-label="Actions" className="rounded-xl bg-surface-overlay p-1 shadow-lg">
        <button role="menuitem" onClick={() => open.set(true)} className="px-3 py-2 rounded-lg active:bg-surface-sunken">Delete…</button>
      </popover>
      <dialog bind={open} closedBy="any" aria-label="Delete note?"
        className="mt-auto mb-0 w-full rounded-t-2xl bg-surface-overlay p-4 gap-3 backdrop:bg-scrim transition-transform duration-300 starting:translate-y-full exit:translate-y-full">
        <text className="text-lg font-semibold">Delete note?</text>
        <button onClick={() => open.set(false)} className="rounded-xl bg-danger p-3 text-on-danger">Delete</button>
      </dialog>
    </page>
  );
}
```

## Above or below the bars

- **A dialog covers the host's navigation and tab bars** on phones while it is open or playing its exit.
  The bars take no input and assistive tech skips them meanwhile. Pad the dialog's content by
  `env.safeArea` (the system bars alone), not `env.insets`, or it leaves a gap where the bars were.
- **A dialog reads the page's size class.** A `<SizeClassScope>` around its opener stops at it; a popover
  keeps its opener's ([Layout](layout.md)).
- **A popover stays under the bars.** One that opens near the tab bar is drawn beneath it: open it
  upward with `style={{ positionArea: 'top' }}` (or `top span-inline-start`, …) or use a sheet (a dialog) there.
- **Beside the anchor.** `positionArea: 'inline-end'` (or `inline-start`) puts an anchored popover at the anchor's
  side, centered on it; add `span-block-end` or `span-block-start` to line up its top or bottom with the
  anchor's (a submenu). With no room it flips to the other side, and with room on neither it opens below
  or above the anchor rather than over it ([below](#where-an-anchored-popover-opens)).
- Opening either never shows or hides the tab bar.

## Where an anchored popover opens

An anchored popover never covers its anchor. The space it measures is the surface less the bars and
an open keyboard, 8 px in from each edge.

1. **Placement.** It opens on its `positionArea` side (below by default), 4 px off the anchor, or its
   margin on that side.
2. **Flip.** If its content does not fit there, it takes the other side when that fits, and otherwise
   the roomier side (the authored one on a tie).
3. **Cap.** On a side too short for it, its height is capped to the room there and its content
   scrolls inside it; a focused option or the editor's `aria-activedescendant` scrolls into view.
   The cap ends halfway down a row, so the cut row shows the list goes on. A popover within 1 px
   of fitting is never capped. If even the roomier side leaves less than about two rows
   (96 px), the page first scrolls the anchor to make that room.
4. **Reveal.** When the anchor is a focused field and the keyboard opens, the page reveals the field
   first, then places the popover in what is left; a suggestion list never hides the caret line.

A popover anchored to a run inside `<text>` sits at the run: its first line's columns, the rows from
its first line to its last, so it never covers any line of a run that wraps. The cap applies again
whenever the page lays out; while the page scrolls under an open popover it follows the anchor and
takes the same steps.

## Opening and closing

- **A dialog takes `bind` or `open`, one of the two.** `bind={local}` with a boolean `useLocal`: a
  user's request to close it (Escape, Android back, a backdrop tap, a sheet dragged off screen) sets
  the local to false. With `open`, the request calls `onOpenChange(false)` and it stays open until you
  set `open` to false there. `closedBy` picks the requests it takes: `closerequest` (default) Escape
  and back, `any` also a backdrop tap, `none` none, so only your code closes it.
- **A popover** is a `<popover id>`, and `<button popoverTarget="id">` toggles it (a `<link>` inside text takes it
  too). The default `mode="auto"` closes on a tap outside (that tap reaches nothing else), on Escape or back, and when another auto popover opens;
  `mode="manual"` closes only from its button or code, unless `closedBy="closerequest"` lets Escape, back and
  a screen reader's dismiss close it too (never on a toast). With neither `bind` nor `open` its invokers
  drive it; `bind={local}` or `open` with `onOpenChange(open)` drives it from state instead.
  `onOpenChange` hears every open and close that is not your own, in all three forms.
- A component inside `<text>` may return its `<link>` trigger and its popover or `<dialog>` together, so
  the trigger sits mid-sentence: the panel takes no space in the line. A `<text>` holding one cannot be the page root.
- `anchor="<element id>"` places a popover against that element, as against the button that opens one, even when it opens from `open`. With `mode="manual"` it has no backdrop, so a field under it keeps its taps and its focus: a list of suggestions under an editor. It closes if its anchor unmounts.
- `spotlight={8}` on an anchored popover dims the page but a hole that many px around its anchor, with
  corners that follow the anchor's own: a tour step. The hole follows the anchor as layout moves and scrolls it (not through a
  `transform` or `scale-*`/`rotate-*`), and
  goes while the anchor is scrolled out of view. A press inside it reaches the anchor; a press on the dimmed
  rest does nothing (or closes a `mode="auto"` popover). `backdrop:` classes style the dimming. The page stays
  readable to assistive tech and keeps its Tab order.
- A popover closes, with `onOpenChange(false)`, when the button that opened it unmounts; one opened from
  state stays. A date, time or select picker closes with its field the same way.
- Escape and back close only the topmost dialog or popover.
- `closeAfterMs={ms}` on a `mode="manual"` popover makes a toast that closes itself, with `onOpenChange(false)`. It counts only while the page shows and is not `still`, pauses while a press, a resting pointer, or keyboard or screen-reader focus is on or inside it, and never closes sooner than the system's reading-time setting (Android, Windows). A test steps it with `advanceTime`.
- `onCloseRequest(event)` on a dialog or popover is called when a close request comes, before it
  closes: `event.reason` is `escape`, `back`, `dismiss` (a screen reader), `backdrop`, `outside` (a tap
  outside an auto popover) or `drag` (a sheet dragged off screen). Call `event.preventDefault()` in the
  handler, before any `await`, to keep it open, for a draft the reader has not saved.
  A manual popover without `closedBy="closerequest"` and a `closedBy="none"` dialog take no close
  request, so they cannot have one.
- **A closed one renders nothing**, so `useLocal` state inside it starts over at the next open. Keep what
  must survive (a draft, a scroll position) in state declared outside it.
- `starting:` and `exit:` styles animate the open and close, as in [Motion](motion.md#enter-and-exit).
  A dialog's backdrop is styled with `backdrop:` (`bg-scrim` by default). It fades in and out when
  the dialog has `starting:`/`exit:` styles, over the dialog's own `duration-*` and `ease-*` (200 ms
  otherwise), so it stays until the panel's exit ends; without them both come and go at once. `backdrop:starting:`, `backdrop:exit:` and `backdrop:duration-*`/`ease-*`
  change how it enters and leaves.
- At most 16 are open at once ([limits](../reference/limits.md)); another stays closed with a
  `VIEW_BUDGET` warning and calls no `onOpenChange`.

## Hints

- `<popover mode="hint">` is a hint, and `interestFor="id"` on a `<button>`, a `<link>` inside
  text, a `<view>` or a `<text>` is its trigger. Give the hint `role="tooltip"`.
- It shows half a second after a mouse rests on the trigger or a key moves focus onto it, against the
  trigger. Leaving hides it after a short grace, so the mouse can cross into
  the hint. Escape or a press anywhere else hides it.
- A finger shows the hint of a `<view>` or `<text>` with a long press (unless it is selectable text, has
  `onContextMenu` or sits inside a pressable control, where a held finger is the control's), never a button's or a link's. A `<view>` or `<text>` trigger is no Tab stop,
  so its hint only repeats what is shown at more length. What must be read goes behind a control the
  user taps: a `popoverTarget` button or link.
- While it shows, assistive tech reads the hint as the trigger's description (`aria-describedby`),
  unless the trigger has its own.
- A hint closes other hints only; menus and auto popovers stay open.

## Floats and windows

Use `<dialog>` and popovers for anything that belongs to the page. `lx.nav.open({ page }, {
placement: 'float' })` opens another page as a surface of its own, outside the page that opened it: keep it for
content that must stay on screen across pages, like a mini player. A float or window always sits
above the page and its top layer, so a page's dialog never covers it. The page you open as a float sets its own
floor, `<page className="bg-surface-overlay">`; without it, it keeps the `bg-canvas` of any page.

## Sheets

A dialog is centered by auto margins; `mt-auto mb-0 w-full` sits it on the bottom edge as a sheet. Add
`drag="y"`, `dragSnapPoints` and `snapBind` for detents ([Dragging an element](interaction.md#dragging-an-element)): a sheet that
comes to rest wholly off screen is a close request (unless `closedBy="none"`), and its backdrop fades with
how much of it shows. Its `exit:` styles have nothing left to show by then.

A sheet that leaves the page in use, as results over a map do, is a `<popover mode="manual" role="dialog">`
with the same classes and `drag`: no backdrop, so taps beside it reach the page, and Escape and back leave
it open (add `closedBy="closerequest"` to let them close it). Coming to rest off screen closes nothing for a manual popover that did not opt in; hear it from `onSnapIndexChange` and set
`open` to false there. A `mode="auto"` popover with `drag` asks to close instead, and its `backdrop:` fades
as a dialog's does.

## Focus and assistive tech

- A dialog is modal: taps outside reach only its backdrop, Tab stays inside, and assistive tech reads
  only the dialog. It needs `aria-label`.
- A popover with `role="dialog"` (a panel of settings, say) is announced as a dialog but is not modal:
  Tab can leave it and the page stays readable. `aria-modal` makes it modal like a `<dialog>`.
- With a hardware keyboard, opening a dialog moves focus to its first control and closing it returns
  focus to what had it before. Opened by touch, it leaves focus and the focus ring alone.
- `autoFocus={false}` on a non-modal dialog popover leaves focus where it is as it opens, for
  suggestions under a field the person is still typing in. Tab reaches it after the page's controls.
- The `popoverTarget` button or link reports `aria-expanded`.
- `role="menu"` names a popover of actions; a `<button role="menuitem">` closes its popover after its
  `onClick`. Inside a menu the arrow keys, Home, End and a typed letter move between items
  ([Keyboard](interaction.md#keyboard)).
- `keepOpen` on a menu item runs its `onClick` and leaves the menu open: a zoom step, or a setting
  the reader may change twice.
- A menu item with `popoverTarget` opens a submenu and keeps its menu open. A choice in the submenu
  closes every menu above it, Escape closes the innermost, and Right opens and Left closes the
  submenu (swapped in a right-to-left page). A submenu has no backdrop of its own: a press on
  another item of its menu reaches that item.
- Specs find a dialog with `getByRole('dialog', { name })` and close it as a user would with
  `locator.performAction('dismiss')`. A screen reader's dismiss gesture is offered on every dialog and
  popover that Escape can close, whatever its role, and asks `onCloseRequest` first.
