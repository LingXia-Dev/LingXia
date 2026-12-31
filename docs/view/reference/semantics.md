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
| `columnheader` | any non-control element | `column-header` |
| `rowheader` | any non-control element | `row-header` |
| `listbox` | any non-control element | `list-box` |
| `option` | any non-control element | `option` |
| `menu` | any non-control element | `menu` |
| `menuitem` | `<button>` | `menu-item` |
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
A `<dialog>` takes only `alertdialog` (`VIEW_PROP`).

`<page>`, `<image>`, `<vector>`, `<textarea>`, `<checkbox>`, `<switch>`, `<slider>`, `<select>`, `<video>`, `<webview>`, `<canvas>`, `<link>` keep their own role and take no `role` (`VIEW_PROP`).

## Props with conditions

A literal combination that breaks one of these fails the build; a computed one fails at render (`VIEW_PROP`).

| Prop | Needs |
| --- | --- |
| `dragSnapPoints` | on `<view>`, `<button>`, `<dialog>`, `<popover>`: `dragSnapPoints belongs to an element with drag; add drag="x" or drag="y"` |
| `snapBind` | on `<view>`, `<button>`, `<dialog>`, `<popover>`: `snapBind belongs to an element with drag; add drag="x" or drag="y"` · on `<view>`, `<button>`, `<dialog>`, `<popover>`, `<scroll>`: `snapBind and snapIndex both set the snap index; pass snapBind with a useLocal cell, or pass snapIndex and update it from onSnapIndexChange` |
| `snapIndex` | on `<view>`, `<button>`, `<dialog>`, `<popover>`: `snapIndex belongs to an element with drag; add drag="x" or drag="y"` · on `<view>`, `<button>`, `<dialog>`, `<popover>`, `<scroll>`: `snapIndex and snapBind both set the snap index; pass snapBind with a useLocal cell, or pass snapIndex and update it from onSnapIndexChange` · on `<view>`, `<button>`, `<dialog>`, `<popover>`, `<scroll>`: `snapIndex controls the position, so it needs onSnapIndexChange to hear where a swipe settled; use snapBind to let the element keep the index itself` |
| `onSnapIndexChange` | on `<view>`, `<button>`, `<dialog>`, `<popover>`: `onSnapIndexChange belongs to an element with drag; add drag="x" or drag="y"` · on `<view>`, `<button>`, `<dialog>`, `<popover>`, `<scroll>`: `onSnapIndexChange reports the snap index you pass in snapIndex; add snapIndex, or pass snapBind instead` |
| `onDragStart` | on `<view>`, `<button>`, `<dialog>`, `<popover>`: `onDragStart belongs to an element with drag; add drag="x" or drag="y"` |
| `onDragEnd` | on `<view>`, `<button>`, `<dialog>`, `<popover>`: `onDragEnd belongs to an element with drag; add drag="x" or drag="y"` |
| `multiPointer` | on `<view>`, `<button>`, `<vector>`, `<canvas>`, `<popover>`: `multiPointer needs onPointer on the same element; add onPointer or remove multiPointer` · `two fingers are either two pointers (multiPointer) or one pinch (onPinch); keep one` |
| `middleButton` | on `<view>`, `<button>`, `<vector>`, `<canvas>`, `<popover>`: `middleButton needs onPointer on the same element; add onPointer or remove middleButton` |
| `pointerHold` | on `<view>`, `<button>`, `<vector>`, `<canvas>`, `<popover>`: `pointerHold needs onPointer on the same element; add onPointer or remove pointerHold` · `a long press is either a hold (pointerHold) or a menu request (onContextMenu); keep one` |
| `src` | on `<video>`: `src and sources both name the video; give src for one file, or sources for a choice of quality` |
| `sources` | on `<video>`: `sources and src both name the video; give src for one file, or sources for a choice of quality` |
| `pointerAxis` | `pointerAxis needs onPointer or onWheel on the same element; add one or remove pointerAxis` |
| `repeat` | `repeat presses onClick again while held; add onClick` · `a held popoverTarget would open and close its popover again and again; repeat belongs on a stepper` · `a long press is either a repeat or a hint (interestFor); keep one` · `a long press is either a repeat or a menu request (onContextMenu); keep one` · `a long press is either a repeat or a hold (pointerHold); keep one` · `a held finger either repeats the press or drags the element; keep one` |
| `aria-actions` | `aria-actions belongs to an element with drag or onPointer, whose gesture the named buttons stand in for` |
| `reorderFixed` | `a reorderFixed child does not move; give the grip to a child that does` |
| `reorderHandle` | `reorderHandle needs aria-label naming the item it moves ("Reorder Lena's tablet"): a grip has no words, and a screen reader offers the move actions on it` · `a reorderHandle's pointer lifts its item; it cannot also report onPointer` · `a reorderHandle moves its item, not itself; keep one of reorderHandle and drag` |
| `onUndo` | `onUndo needs onRedo: who takes undo takes redo` |
| `onRedo` | `onRedo needs onUndo: who takes redo takes undo` |
| `canUndo` | `canUndo needs onUndo; without it the field knows its own steps` |
| `canRedo` | `canRedo needs onRedo; without it the field knows its own steps` |
| `canCopy` | `canCopy needs onCopy or onCut` |
| `onDropOver` | `onDropOver needs onDrop on the same element: only a drop target hears a drag; add onDrop` |
| `onReorder` | `onReorder moves the children, drag moves the element itself; put them on different elements` |
| `onPinch` | `onPinch needs aria-label: a pinch has no visible name, and the label names the zoom actions a screen reader offers` |
| `aria-valuenow` | `role="combobox" takes aria-valuetext only, a string` · `aria-valuenow, -valuemin, -valuemax and -valuetext belong on role="progressbar", "spinbutton" or "combobox", or an onAdjust element` |
| `aria-valuemin` | `role="combobox" takes aria-valuetext only, a string` · `aria-valuenow, -valuemin, -valuemax and -valuetext belong on role="progressbar", "spinbutton" or "combobox", or an onAdjust element` |
| `aria-valuemax` | `role="combobox" takes aria-valuetext only, a string` · `aria-valuenow, -valuemin, -valuemax and -valuetext belong on role="progressbar", "spinbutton" or "combobox", or an onAdjust element` |
| `aria-valuetext` | `aria-valuenow, -valuemin, -valuemax and -valuetext belong on role="progressbar", "spinbutton" or "combobox", or an onAdjust element` |
| `aria-level` | `aria-level belongs on role="heading", "treeitem", or a "row" inside role="grid"` |
| `aria-sort` | `aria-sort belongs on role="columnheader" or "rowheader"` |
| `aria-disabled` | `disabled and aria-disabled both disable it; keep disabled to leave the Tab order, or aria-disabled to keep the control reachable` |
| `interestFor` | on `<text>`, `<view>`: `interestFor on a <text> or <view> needs aria-label: the hint is not read aloud, so the label names what a person hears` |
| `aria-controls` | `aria-controls belongs on role="combobox" or a <textarea> whose keys move through a list` |
| `aria-autocomplete` | `aria-controls and aria-autocomplete belong on role="combobox"` |
| `aria-checked` | `aria-checked="mixed" goes on role="menuitemcheckbox"; a <checkbox> takes indeterminate` · `aria-checked goes on role="radio", "menuitemcheckbox" or "menuitemradio"; a checkbox has its own checked` |
| `aria-modal` | `aria-modal belongs on a <popover role="dialog">` · `a <dialog> is always modal; a non-modal dialog is a <popover role="dialog">` |
| `onPageTurn` | `onPageTurn belongs to a <view role="grid">` |
| `keepOpen` | `keepOpen belongs on a menu item: role="menuitem", "menuitemcheckbox" or "menuitemradio"` |
| `to` | on `<button>`: `a <button to> follows its link and does nothing else: no onClick, popoverTarget, repeat, keepFocus, keepOpen, drag, onPointer, onAdjust or aria-actions` · on `<button>`: `a <button to> is a link: aria-checked, readOnly, aria-controls, aria-valuetext, aria-level and aria-sort describe other controls` · on `<button>`: `a <button to> is a link, or with role="menuitem" a menu's navigation row; it takes no other role` |

## All exposed roles

`button`, `check-box`, `switch`, `radio-group`, `radio-button`, `combo-box`, `text-field`, `scroll-view`, `horizontal-scroll-view`, `image`, `slider`, `text`, `link`, `heading`, `list`, `list-item`, `dialog`, `alert`, `status`, `grid`, `grid-cell`, `list-box`, `option`, `menu`, `menu-item`, `video`, `progress-bar`, `alert-dialog`, `group`, `tooltip`, `tab-list`, `tab`, `tab-panel`, `toolbar`, `tree`, `tree-item`, `row`, `menu-item-check-box`, `menu-item-radio`, `web-view`, `column-header`, `row-header`

## Live regions

`aria-live`: `off`, `polite`, `assertive`. Announced politeness: `polite`, `assertive`.

## Text actions

Selectable text supports `copy`, `cut`, `paste`, `set-selection`.
