# Accessibility

Some people hear your page, move through it with a keyboard, or read it at twice the size. Most of that
works by itself: the system's screen reader gets a description of every page you draw. This chapter is
about the parts only you can say. Your tests find elements by the same names and roles.

```tsx
import { useLocal } from '@lingxia/view';

const bills = ['Water', 'Power', 'Internet'];

export function render() {
  const paid = useLocal<string[]>([]);
  const status = paid.value.length
    ? `${paid.value.length} of ${bills.length} paid`
    : 'Nothing paid yet';
  return (
    <page className="p-4 gap-3">
      <text role="heading" aria-level={1} className="text-2xl font-semibold">
        Bills
      </text>
      <view role="list" aria-label="Bills due" className="gap-2">
        {bills.map(bill => (
          <view
            key={bill}
            role="listitem"
            className="flex-row items-center justify-between"
          >
            <text className="text-sm">{bill}</text>
            <button
              disabled={paid.value.includes(bill)}
              onClick={() => paid.set([...paid.value, bill])}
              aria-label={`Pay ${bill}`}
              className="rounded-lg bg-accent-solid px-3 py-1 text-sm
                text-on-accent-solid"
            >
              Pay
            </button>
          </view>
        ))}
      </view>
      <text role="status" className="text-sm text-muted">
        {status}
      </text>
    </page>
  );
}
```

## Give things a name

A button with text is named by its text. You add a name where there is none:

- A button with only an icon: `aria-label="Close"`.
- A field: `aria-label`. A placeholder is only a hint.
- `<slider>`, `<select>`, `<dialog>` and `<webview>`: `aria-label` is required.
- A picture: `alt`, or `alt=""` for decoration.
- The same button in every row: say which row, as `Pay ${bill}` does above.

To check, run `lxdev page snapshot`. It prints what a screen reader gets, one element to a line.

## Say what is what

Mark the parts a listener would want to jump to or count:

- `role="heading"` on a title, with `aria-level` 1 to 6 (2 if you leave it out).
- `role="list"` on a list and `role="listitem"` on each item.

Buttons, fields, pictures and text have their roles already. Tabs, menus, trees and other composed controls
need more; [Liuli's components](https://www.npmjs.com/package/@liulidesign/core) do it for you. To build one
yourself, see [the roles below](#roles).

## Say when something changed

After "Saved" appears somewhere on the page, a listener does not know. Put it in an element that speaks when
its text changes:

- `role="status"` waits for a pause: "Saved", "3 results".
- `role="alert"` interrupts: "Payment failed".

Keep a status on the page all the time and change its text; one that appears together with its message is
not read. An alert is also read when it appears on a page that is already open.

## Hide decoration

`aria-hidden` hides an element, and what is in it, from the screen reader. Use it for decoration and for icons
beside a label. It is still drawn and can still be pressed.

## Do not depend on a gesture

Not everyone can swipe, hold or pinch:

- For each swipe, have a visible control that does the same.
- For a hold, let one press do it too: the same button switches on and off, with `aria-pressed`.
- A double tap is only a shortcut for a control, such as zoom or skip.

## Let text grow

Text follows the system's text size, up to very large ([Text](text.md)). Use `min-h-*` for boxes with text, and
look at your pages once at the largest size.

## Keep the order right

Screen readers and the Tab key follow the order in your code. `order-*` and `flex-*-reverse` change only the
picture, so write elements in reading order.

A control without a handler, such as a `<select>` with no `onChange`, is still read and focused but does
nothing. Disable it or give it one.

## Details

### Names

| Element | Named by |
| --- | --- |
| `<button>`, `<checkbox>` | `aria-label`, else the text, labels and `alt` inside, in order |
| `<switch>`, `<link>` | `aria-label`, else its text |
| `<input>`, `<textarea>` | `aria-label`; the placeholder is a hint and the text is the value |
| `<slider>`, `<select>`, `<dialog>`, `<webview>` | `aria-label`, required |
| `<image>` | `alt` |
| `<text>` | its text |

- A label is not empty and at most 1 KiB. It does not change what is drawn.
- `aria-describedby` reads the label or else the text of each element it names, joined by `, `, or by a
  space after one that ends in `. ! ? : ;` (or `。！？：；`).
- A `<select>` gives its chosen label as its value, or its placeholder before a choice.
- An editor's selection offers copy, cut and paste. A `type="password"` one offers none of them.

### Roles

Write a role on a `<view>`, `<text>` or other element that has none. On a control it is ignored, with these exceptions: `tab`,
`radio`, `option`, `menuitem`, `menuitemcheckbox`, `menuitemradio`, `treeitem`, `gridcell` and `combobox` on
a `<button>`; `combobox` and `spinbutton` on an `<input>`.

| `role` | Use |
| --- | --- |
| `heading` | a title; `aria-level` 1–6 |
| `list`, `listitem` | items; each reports its place in the nearest `list` |
| `alert`, `status` | a message; a status is read when it changes, an alert also when it appears |
| `menu`, `menuitem` | a popover of actions and its buttons |
| `menuitemcheckbox`, `menuitemradio` | menu items that are on or off (`aria-checked`); in a `menuitemradio` set only one is on |
| `listbox`, `option` | choices to pick one from; `aria-selected` on the chosen one |
| `tablist`, `tab`, `tabpanel` | tabs and what they show; `aria-selected` on the current tab |
| `radiogroup`, `radio` | one choice is on; `aria-checked` |
| `toolbar` | a row of controls |
| `grid`, `row`, `gridcell` | cells in rows, such as the days of a month; name each cell in full |
| `tree`, `treeitem` | nested items; `aria-level` 1–32 for the depth, `aria-expanded` for open or shut |
| `progressbar` | `aria-valuenow` between `aria-valuemin` (0) and `aria-valuemax` (100), read as a percentage unless you give `aria-valuetext`; leave the value out when you do not know it |
| `combobox` | on a `<button>` that opens a list, or an `<input>` that filters one |
| `spinbutton` | on a number `<input>`: `aria-valuenow`, `-valuemin`, `-valuemax`, and `aria-valuetext` with the unit |

- A `combobox` button takes `aria-expanded`, `aria-controls` and an `aria-valuetext` that names the choice. An
  input also takes `aria-autocomplete="list"`, and `aria-activedescendant` for the option its arrow `keys` point
  at, which is read while focus stays in the text. `aria-controls` takes 1 to 8 ids; one that is not on the
  page yet is left out.
- A screen reader's increment and decrement on a `spinbutton` call the `ArrowUp` and `ArrowDown` handlers of
  its `keys`.
- A dialog that blocks the page is a `<dialog>`, or a popover with `role="dialog"` and `aria-modal`. It keeps
  focus inside and hides the page ([Overlays](overlays.md#focus-and-assistive-tech)). A popover with only
  `role="dialog"` does not block.

The full list is in [semantics](../reference/semantics.md).

### Keys inside a group

Tab reaches a `tablist`, `radiogroup`, `toolbar`, `listbox`, `tree` or `grid` once: at its chosen item, else
the one focused last, else the first. The next Tab leaves it. Inside, arrow keys move, and Home and End go to
the first and last item (not in a radio group). A `menu` takes the same arrow keys.

| In a | Keys |
| --- | --- |
| `tablist` | Left and Right choose the tab before or after |
| `radiogroup` | arrows move to the choice before or after and turn it on |
| `toolbar` | Left and Right move without pressing |
| `tree` | Right opens a closed item, or goes into an open one. Left shuts an open item, or goes to the one above it. The item's `onClick` changes `aria-expanded` |
| `grid` | Left and Right along the row, Up and Down in the column, Home and End to the ends of the row, Ctrl+Home and Ctrl+End (Command on Apple) to the first and last cell |

- In a right-to-left page, Left and Right change places in tabs and trees.
- In a grid, cells that take no focus are passed over, and focus stays when there is none further on. Page Up
  and Page Down call the grid's `onPageTurn({ direction: "previous" | "next" })`, or go to the first and last
  cell of the column if it has none.

### Gestures and zoom

- An `onPinch` element needs `aria-label`. It is read as a group (or as your `role`) with the actions "Zoom
  in" and "Zoom out", never as an adjustable. With a keyboard, `+`, `=` and `-` zoom it from anywhere inside. With `onWheel`, the arrows
  and Page Up and Page Down move it, and a reader's scroll actions move it by a page. Keep visible zoom buttons
  as well, for switch, voice and one-handed use.
- For something people swipe through, such as cards, give it `onAdjust`, `aria-valuenow`, `aria-valuemin`,
  `aria-valuemax` and `aria-valuetext` ("Card 3 of 8"). It can then be focused, and the arrows or a screen reader
  call `onAdjust` with `increment` or `decrement`.
- If a swipe stands for buttons, such as Archive, name them in `aria-actions`. A reader offers them, and
  `locator.performAction('Next')` presses one in a test.

### Live regions

`aria-live="polite"` and `"assertive"` make any element behave as a status or an alert. `"off"` silences one. It
reads its own text, or the visible text inside it in order.

### Ways to hide

| Use | Drawn | Takes space | Can be pressed | Read aloud |
| --- | --- | --- | --- | --- |
| `aria-hidden` | yes | yes | yes | no |
| `inert` on a `<view>`: no taps, focus or keys, for the page behind a panel | yes | yes | no | no |
| `opacity-0` | no | yes | yes | yes |
| `hidden` | no | no | no | no |

### Snapshot lines

`lxdev page snapshot` prints `role "name" [ref=eN] [state]`. A ref stays with its element while the page lives,
so `lxdev page click --ref eN` presses exactly that one.
