_Generated from the View schema (`schema.json`) and the compiler; do not edit._

# Semantics

The accessibility tree the platform adapter exposes. Elements get their role from what they are;
the `role` prop sets one of the authored roles on any non-control element.

## Authored roles

| `role` | Goes on | Exposed as |
| --- | --- | --- |
| `heading` | any non-control element | `heading` |
| `list` | any non-control element | `list` |
| `listitem` | any non-control element | `list-item` |
| `dialog` | `<popover>` | `dialog` |
| `alert` | any non-control element | `alert` |
| `status` | any non-control element | `status` |
| `grid` | any non-control element | `grid` |
| `gridcell` | any non-control element | `grid-cell` |
| `columnheader` | any non-control element | `undefined` |
| `rowheader` | any non-control element | `undefined` |
| `listbox` | any non-control element | `list-box` |
| `option` | any non-control element | `option` |
| `menu` | any non-control element | `menu` |
| `menuitem` | `<button>` or `<link>` | `menu-item` |
| `progressbar` | any non-control element | `progress-bar` |
| `alertdialog` | `<dialog>` | `alert-dialog` |
| `group` | any non-control element | `group` |
| `tooltip` | any non-control element | `tooltip` |
| `tablist` | `<view>` | `tab-list` |
| `tab` | `<button>` | `tab` |
| `tabpanel` | `<view>` | `tab-panel` |
| `radiogroup` | `<view>` | `radio-group` |
| `radio` | `<button>` | `undefined` |
| `toolbar` | `<view>` | `toolbar` |
| `tree` | `<view>` or `<scroll>` or `<list>` | `tree` |
| `treeitem` | `<button>` | `tree-item` |
| `row` | `<view>` | `row` |
| `menuitemcheckbox` | `<button>` | `menu-item-check-box` |
| `menuitemradio` | `<button>` | `menu-item-radio` |
| `img` | `<view>` or `<text>` with `aria-label` | `image` |
| `combobox` | `<input>` or `<button>` | `combo-box` |
| `spinbutton` | `<input>` | `undefined` |

A `<popover>` takes only `dialog`, `menu`, `listbox`, `tooltip`, `alert`, `status`, `group`, `grid`, `tree` (`VIEW_PROP`).
A `<text>` takes only `heading`, `listitem`, `alert`, `status`, `tooltip`, `gridcell`, `columnheader`, `rowheader`, `option`, `img` (`VIEW_PROP`).
A `<button>` takes only `tab`, `radio`, `option`, `gridcell`, `columnheader`, `rowheader`, `treeitem`, `menuitem`, `menuitemcheckbox`, `menuitemradio`, `combobox` (`VIEW_PROP`).
A `<scroll>` takes only `list`, `listbox`, `grid`, `menu`, `group`, `tree` (`VIEW_PROP`).
A `<List>` takes only `list`, `listbox`, `grid`, `menu`, `group`, `tree` (`VIEW_PROP`).
A `<input>` takes only `combobox`, `spinbutton` (`VIEW_PROP`).
A block `<link>` takes only `menuitem` (`VIEW_PROP`).
A `<dialog>` takes only `alertdialog` (`VIEW_PROP`).

`<page>`, `<image>`, `<vector>`, `<plot>`, `<textarea>`, `<checkbox>`, `<switch>`, `<slider>`, `<select>`, `<video>`, `<webview>`, `<canvas>`, `<link>` keep their own role and take no `role` (`VIEW_PROP`).

## Props with conditions

A literal combination that breaks one of these fails the build; a computed one fails at render (`VIEW_PROP`).

| Prop | Needs |
| --- | --- |
| `dragSnapPoints` | on `<view>`, `<button>`, `<dialog>`: `dragSnapPoints belongs to an element with drag; add drag="x" or drag="y"` |
| `snapBind` | on `<view>`, `<button>`, `<dialog>`: `snapBind belongs to an element with drag; add drag="x" or drag="y"` · on `<view>`, `<button>`, `<dialog>`, `<scroll>`: `snapBind and snapIndex both set the snap index; pass snapBind with a useLocal cell, or pass snapIndex and update it from onSnapChange` |
| `snapIndex` | on `<view>`, `<button>`, `<dialog>`: `snapIndex belongs to an element with drag; add drag="x" or drag="y"` · on `<view>`, `<button>`, `<dialog>`, `<scroll>`: `snapIndex and snapBind both set the snap index; pass snapBind with a useLocal cell, or pass snapIndex and update it from onSnapChange` · on `<view>`, `<button>`, `<dialog>`, `<scroll>`: `snapIndex controls the position, so it needs onSnapChange to hear where a swipe settled; use snapBind to let the element keep the index itself` |
| `onSnapChange` | on `<view>`, `<button>`, `<dialog>`: `onSnapChange belongs to an element with drag; add drag="x" or drag="y"` · on `<view>`, `<button>`, `<dialog>`, `<scroll>`: `onSnapChange reports the snap index you pass in snapIndex; add snapIndex, or pass snapBind instead` |
| `onDragStart` | on `<view>`, `<button>`, `<dialog>`: `onDragStart belongs to an element with drag; add drag="x" or drag="y"` |
| `onDragEnd` | on `<view>`, `<button>`, `<dialog>`: `onDragEnd belongs to an element with drag; add drag="x" or drag="y"` |
| `aria-actions` | on `<view>`, `<button>`, `<dialog>`: `aria-actions belongs to an element with drag; add drag="x" or drag="y"` |
| `multiPointer` | on `<view>`, `<button>`, `<vector>`, `<canvas>`, `<popover>`: `multiPointer needs onPointer on the same element; add onPointer or remove {prop}` · `two fingers are either two pointers (multiPointer) or one pinch (onPinch); keep one` |
| `pointerHold` | on `<view>`, `<button>`, `<vector>`, `<canvas>`, `<popover>`: `pointerHold needs onPointer on the same element; add onPointer or remove {prop}` · `a long press is either a hold (pointerHold) or a menu request (onContextMenu); keep one` |
| `src` | on `<video>`: `src and sources both name the video; give src for one file, or sources for a choice of quality` |
| `sources` | on `<video>`: `sources and src both name the video; give src for one file, or sources for a choice of quality` |
| `pointerAxis` | `pointerAxis needs onPointer or onWheel on the same element; add one or remove pointerAxis` |
| `onPinch` | `onPinch needs aria-label: a pinch has no visible name, and the label names the zoom actions a screen reader offers` |
| `aria-valuenow` | `role="combobox" takes aria-valuetext only, a string` · `aria-valuenow, -valuemin, -valuemax and -valuetext belong on role="progressbar", "spinbutton" or "combobox", or an onPointer element` |
| `aria-valuemin` | `role="combobox" takes aria-valuetext only, a string` · `aria-valuenow, -valuemin, -valuemax and -valuetext belong on role="progressbar", "spinbutton" or "combobox", or an onPointer element` |
| `aria-valuemax` | `role="combobox" takes aria-valuetext only, a string` · `aria-valuenow, -valuemin, -valuemax and -valuetext belong on role="progressbar", "spinbutton" or "combobox", or an onPointer element` |
| `aria-valuetext` | `aria-valuenow, -valuemin, -valuemax and -valuetext belong on role="progressbar", "spinbutton" or "combobox", or an onPointer element` |
| `headingLevel` | `headingLevel belongs on role="heading"` |
| `aria-level` | `aria-level belongs on role="treeitem"` |
| `aria-controls` | `aria-controls belongs on role="combobox" or a <textarea> whose keys move through a list` |
| `aria-autocomplete` | `aria-controls and aria-autocomplete belong on role="combobox"` |
| `aria-checked` | `aria-checked="mixed" goes on role="menuitemcheckbox"; a <checkbox> takes indeterminate` · `aria-checked goes on role="radio", "menuitemcheckbox" or "menuitemradio"; a checkbox has its own checked` |
| `aria-modal` | `aria-modal belongs on a <popover role="dialog">` · `a <dialog> is always modal; a non-modal dialog is a <popover role="dialog">` |
| `onPage` | `onPage belongs to a <view role="grid">` |
| `keepOpen` | `keepOpen belongs on a menu item: role="menuitem", "menuitemcheckbox" or "menuitemradio"` |

## All exposed roles

`button`, `check-box`, `switch`, `radio-group`, `radio-button`, `combo-box`, `text-field`, `scroll-view`, `horizontal-scroll-view`, `image`, `slider`, `text`, `link`, `heading`, `list`, `list-item`, `dialog`, `alert`, `status`, `grid`, `grid-cell`, `list-box`, `option`, `menu`, `menu-item`, `video`, `progress-bar`, `alert-dialog`, `group`, `tooltip`, `tab-list`, `tab`, `tab-panel`, `toolbar`, `tree`, `tree-item`, `row`, `menu-item-check-box`, `menu-item-radio`, `web-view`

## Live regions

`aria-live`: `off`, `polite`, `assertive`. Announced politeness: `polite`, `assertive`.

## Text actions

Selectable text supports `copy`, `cut`, `paste`, `set-selection`.
