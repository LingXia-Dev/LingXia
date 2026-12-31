_Generated from the View schema (`schema.json`) and the compiler; do not edit._

# Elements

Every intrinsic element of the View language: its children, props and binding.
Styles each element accepts are in [styles.md](styles.md).

## Props every element takes

| Prop | Type | Notes |
| --- | --- | --- |
| `className` | `string` | Tailwind utilities; join conditional ones with `cx`. |
| `key` | `string \| number` | Tells siblings apart across renders, so a moved child keeps its state. |
| `"data-testid"` | `string` | The id a test finds the element by; the page never reads it. |
| `dir` | `"ltr" \| "rtl" \| "auto"` | The inline direction of a subtree; otherwise it follows `env.direction`. `"auto"` takes the first strong character. |
| `translate` | `"no"` | The text in this subtree, its own labels included, reads the same in every language (a name, code, a specimen), so `lingxia check` asks for no catalog key. Build-time only: the page never receives it. |
| `id` | `string` | Unique on the page (`VIEW_ID`); what `popoverTarget` and `aria-actions` name. Build one with `useId()`. |
| `role` | `"heading" \| "list" \| "listitem" \| "dialog" \| "alert" \| "status" \| "grid" \| "gridcell" \| "columnheader" \| "rowheader" \| "listbox" \| "option" \| "menu" \| "menuitem" \| "progressbar" \| "alertdialog" \| "group" \| "tooltip" \| "tablist" \| "tab" \| "tabpanel" \| "radiogroup" \| "radio" \| "toolbar" \| "tree" \| "treeitem" \| "row" \| "menuitemcheckbox" \| "menuitemradio" \| "img" \| "combobox" \| "spinbutton"` | Semantic role; controls keep their own. Headings take `aria-level` 1..6; `alertdialog` goes on a `<dialog>` that interrupts. Composites move focus among their items with the arrow keys and take one Tab stop: `tablist` › `tab`, `radiogroup` › `radio`, `toolbar` › any control, `listbox` › `option`, `menu` › `menuitem`/`menuitemcheckbox`/`menuitemradio`, `tree` › `treeitem`. Item roles go on a `<button>`. `img` on a `<view>` or `<text>` with an `aria-label` speaks that label in place of its content. `dialog` goes on a popover `<view>` (with `aria-modal` for a modal one); a `<dialog>` has it already. |
| `"aria-hidden"` | `boolean` | Removes the node and its subtree from accessibility. |
| `"aria-live"` | `"off" \| "polite" \| "assertive"` | Announce changes; `alert` is assertive and `status` polite unless set. |
| `"aria-pressed"` | `boolean` | A toggle button's state; leave it out on a button that does not toggle. |
| `"aria-selected"` | `boolean` | The selected item of a tab list, list box or grid; leave it out where nothing selects. |
| `"aria-expanded"` | `boolean` | Whether what this control opens or discloses shows; leave it out on a control that opens nothing. |
| `"aria-busy"` | `boolean` | The element is still loading or updating; assistive tech waits to read it. |
| `"aria-invalid"` | `boolean` | A field's error state; the error text belongs in `aria-describedby`. |
| `"aria-required"` | `boolean` | A field that must be filled in. |
| `"aria-describedby"` | `string` | Ids of elements (1..8, space-separated) whose label, else text, is read after the name, as a hint or error. |
| `tabIndex` | `-1` | `-1` makes a non-interactive element programmatically focusable without entering the Tab order. |
| `ref` | `ElementHandle` | A `useElement()` handle to attach: its `focus()`, `reveal()` and `box` then reach this element; an `<input>` or `<textarea>` also takes `useEditor()`, a `<List>` `useList()`. One handle per element; a component forwards its caller's with `ref={props.ref ?? own}`. |

`style` takes the element's own style subset; `className` takes complete Tailwind utilities.

## `<view>`

Children: any elements and text. `dragSnapPoints`, `snapBind`, `snapIndex`, `onSnapIndexChange`, `onDragStart`, `onDragEnd` need `drag`: tsc and the build refuse them otherwise (`VIEW_PROP`). `multiPointer`, `middleButton`, `pointerHold` need `onPointer`: the build refuses them otherwise (`VIEW_PROP`). At most one of `snapBind` or `snapIndex` (and its `onSnapIndexChange`) (`VIEW_PROP`).

| Prop | Type | Required | Notes |
| --- | --- | --- | --- |
| `inert` | `boolean` |  | The box and everything inside it take no taps, focus or keys and are hidden from assistive tech, as a dimmed panel behind a sheet. |
| `aria-valuenow` | `number` |  | The value of a `progressbar`, a `spinbutton` or an `onAdjust` element, between `aria-valuemin` and `aria-valuemax`; leave it out while a progressbar's amount is unknown. On an `onAdjust` element it is the value arrows and a screen reader step. |
| `aria-valuemin` | `number` |  | The lowest value; 0 unless set. |
| `aria-valuemax` | `number` |  | The highest value; 100 unless set. |
| `aria-valuetext` | `string` |  | Spoken in place of the number, such as "1:20 of 3:05". |
| `bleed` | `BleedEdge` |  | On a direct child of `<page>`: extend under the safe-area insets to the screen edge, on every side or the named ones. |
| `onPageTurn` | `(event: PageTurnEvent) => void` |  | Called for PageUp and PageDown on a `role="grid"`. |
| `onContextMenu` | `(event: ContextMenuEvent) => void` |  | Called for a long press or a secondary click, with where it happened. |
| `onPointer` | `(event: PointerInputEvent) => void` |  | Reports down, move, up, hold, hover, leave and cancel with `pointerId`, `pointerType` and `button`; one pointer at a time unless `multiPointer` is set. A pen that lands cancels every touch on the page, and touches that land while it is down are ignored until they lift; a `multiPointer` element under the pen keeps hearing both. |
| `pointerAxis` | `"x" \| "y" \| "both" \| "none"` |  | The axis the element keeps, for `onPointer` drags and for `onWheel` alike; the other is left to the page's scroll. `none` keeps neither: the element hears down, hold and up. |
| `multiPointer` | `boolean` |  | Reports every pointer on this element through `onPointer`, including a pen and fingers together. Use `pointerId` and `pointerType` to tell them apart. Cannot be combined with `onPinch`. |
| `middleButton` | `boolean` |  | With `onPointer`: the mouse's middle button reports too, as `button: "middle"`. @default false |
| `pointerHold` | `boolean` |  | With `onPointer`: a pointer resting on the element for the system's long-press time sends `hold`; the press under it does not click, and the gesture is the element's on both axes. Cannot be combined with `onContextMenu`. |
| `onPinch` | `(event: PinchEvent) => void` |  | Takes zoom gestures: two or more fingers, a trackpad pinch, Ctrl + wheel, the `+` and `-` keys and a screen reader's zoom actions, all as one `PinchEvent`. A pen never joins a pinch. `scale` is the factor since the previous event. Needs `aria-label`. |
| `onWheel` | `(event: WheelInputEvent) => void` |  | Takes a mouse wheel and a trackpad's two-finger scroll over the element instead of the scroll around it, in px. `undefined` gives the wheel back to the page. |
| `onLayout` | `(event: LayoutEvent) => void` |  | Called with its laid-out size after each change, one render behind. |
| `aria-label` | `string` |  | The accessible name, spoken in place of its text, and in the name or description of what contains it. |
| `drag` | `"x" \| "y"` |  | Lets the finger move it and its subtree along one axis, between its `dragSnapPoints`. |
| `dragSnapPoints` | `` readonly (number \| `${number}%`)[] `` |  | Up to 8 offsets, in px or percents of its size, a drag comes to rest at. |
| `snapBind` | `Local<number>` |  | A number `useLocal` cell holding the index of the snap point it rests on. |
| `snapIndex` | `number` |  | The index of the snap point it rests on, with `onSnapIndexChange`; not with `snapBind`. |
| `onSnapIndexChange` | `(index: number) => void` |  | Called with the snap point index it came to rest at after a drag or swipe. |
| `onDragStart` | `(event: DragStartEvent) => void` |  | Called when a drag starts. |
| `onDragEnd` | `(event: DragEndEvent) => void` |  | Called when a drag is released, with the snap index it heads for and its velocity. |
| `aria-actions` | `string` |  | Ids of buttons (space-separated) a screen reader offers as this element's actions: a swipe row's, or an onPointer surface's. |
| `onPointerEnter` | `(event: PointerEnterEvent) => void` |  | Called when a mouse, stylus or trackpad pointer enters it. |
| `onPointerLeave` | `(event: PointerLeaveEvent) => void` |  | Called when that pointer leaves it. |
| `aria-level` | `number` |  | A heading's level, 1..6; a `treeitem`'s or a grid `row`'s depth, 1..32. Left and Right walk levels on a `treeitem` only. |
| `onAdjust` | `(event: AdjustEvent) => void` |  | Takes one step, up or down, from an arrow key on the element's axis or a screen reader's adjust; with `aria-valuenow`, the element is a keyboard stop. |
| `aria-current` | `"page" \| "step" \| "location" \| "date" \| boolean` |  | The current item of a set: `"page"` in navigation, `"step"` in a progress of steps, `"location"` where you are in a path (a breadcrumb's last level), `"date"` today in a calendar, `true` otherwise; `false` or absent for the rest. |
| `interestFor` | `string` |  | The id of a `<popover mode="hint">` shown while the pointer rests on it, or on a long press unless it is selectable text, has `onContextMenu` or sits inside a pressable control, where a held finger is the control's. A longer form of what is already shown; a keyboard cannot reach it, so anything a person needs goes on a `<button>`. |
| `onReorder` | `(event: ReorderEvent) => void` |  | Makes its children (each keyed by its data) reorderable along its main axis: a long press lifts one on touch, a `reorderHandle` lifts it with any pointer, and it follows the pointer while the others move aside and an edge of the scroll around them scrolls. Called on drop with the child's place `fromIndex` and the place `toIndex` it was dropped at; reorder the data to match. On a `<List>` they are item indices: a dragged row scrolls the list past rows not yet built. |
| `reorderHandle` | `boolean` |  | On a view inside a child of an `onReorder` element: its grip. Pressing and moving it lifts the child with any pointer; it is a Tab stop whose arrow keys (Home and End too) move the child, and a screen reader offers Move earlier and Move later on it. |
| `reorderFixed` | `boolean` |  | On a child of an `onReorder` element: it never lifts, and no child is dropped across it. `fromIndex` and `toIndex` still count it. |
| `onDrop` | `(event: DropEvent) => void` |  | Makes it a drop target for files dragged in from the desktop: `files` are copies in the lxapp's temp storage (`lx://temp/…`, read them with `lx.fs` or upload them by path; copy one into userdata to keep it), at most 64 a drop; `omitted` names `files` when some could not be copied. The innermost target under the pointer takes the drop. |
| `onDropOver` | `(event: DropOverEvent) => void` |  | With `onDrop`: called with `over: true` when a file drag enters it and `over: false` when it leaves or drops, so the page can style the target. A drop target nested in another takes the drag from it. |
| `glassId` | `string` |  | Ties this glass to the glass that replaces it under the same direct parent: give both the same glassId, render one at a time, and one moves into the other. Unique in the page, as `useId()` is. It adds no glass. |

## `<popover>`

Children: any elements and text. Renders as `view`. `dragSnapPoints`, `snapBind`, `snapIndex`, `onSnapIndexChange`, `onDragStart`, `onDragEnd` need `drag`: tsc and the build refuse them otherwise (`VIEW_PROP`). `multiPointer`, `middleButton`, `pointerHold` need `onPointer`: the build refuses them otherwise (`VIEW_PROP`). At most one of `snapBind` or `snapIndex` (and its `onSnapIndexChange`) (`VIEW_PROP`). Inside a pressable control only a `mode="hint"` popover may sit (`VIEW_BUTTON`): it shows under a resting pointer, or on focus of a control nested there that names it, never on a held finger, and stays out of the control's name and press.

Open: `open` with `onOpenChange`, or `bind={local}` with a boolean `useLocal`; with neither, its invokers open and close it and `onOpenChange` still follows.

| Prop | Type | Required | Notes |
| --- | --- | --- | --- |
| `mode` | `"auto" \| "manual" \| "hint"` |  | Popover dismissal mode: `auto` (default) light-dismisses, `manual` closes only when told, `hint` for a hover hint. |
| `open` | `boolean` |  | Whether it is shown, with `onOpenChange` to follow it; or `bind` a boolean local. With neither, its invokers (`popoverTarget`, `interestFor`) open and close it. |
| `onOpenChange` | `(open: boolean) => void` |  | Called with the new state when it opens or closes on its own: an invoker, a close request, a light dismiss, `closeAfterMs`, or its anchor leaving. Not called when you set `open` or the bound local yourself. |
| `closeAfterMs` | `number` |  | On a `<popover mode="manual">`: close it this many milliseconds (1..60000) after it opens, as a toast. It counts only while the page shows and is not `still`, and stops while a press, a resting pointer, or keyboard or screen-reader focus is on or inside it; it is never shorter than the system's reading-time setting where the platform has one (Android, Windows). |
| `openDelayMs` | `number` |  | On a `<popover mode="hint">`: milliseconds (0..10000) interest must rest before the hint opens; 500 unless set. |
| `closeDelayMs` | `number` |  | On a `<popover mode="hint">`: milliseconds (0..10000) after interest leaves before the hint closes; 250 unless set. The pointer may cross into the hint within `closeDelayMs`. |
| `autoFocus` | `boolean` |  | `false` on a `role="dialog"` popover: opening it leaves keyboard focus where it is, for a panel that follows typing or a pointer. Tab reaches the panel after the page's own controls, and closing it returns focus to its invoker only when focus was inside it. Otherwise a popover with role `dialog` or `menu` moves focus to its first control as it opens, and any other takes none. Refused on a modal popover, a menu and a hint. |
| `anchor` | `string` |  | The id of the element a popover is placed against; `<id>:caret` or `<id>:selection` follows an editor's caret or selection each frame. While that element is not on the page the popover closes, and `onOpenChange(false)` hears it. |
| `spotlight` | `number` |  | Dims the page behind the popover except a hole this many px (0..64) around its anchor, with corners that follow the anchor's own. The hole follows the anchor as layout moves and scrolls it (not through a transform), and presses inside it reach the page; presses on the dimmed rest do not. `backdrop:` classes style the dimming. |
| `onCloseRequest` | `(event: CloseRequestEvent) => void` |  | Called when Escape, back, a screen reader, a tap outside or a backdrop, or a sheet dragged off asks it to close, before it does; `event.reason` says which, and `event.preventDefault()` keeps it open. |
| `closedBy` | `"closerequest" \| "none"` |  | On a `mode="manual"` popover: `closerequest` lets Escape, back and a screen reader's dismiss close it, through `onCloseRequest`; `none` (default) leaves it to your code. A toast (`closeAfterMs`) never takes them. |
| `aria-modal` | `boolean` |  | On a popover with `role="dialog"`: modal like a `<dialog>`. Tab stays inside, the rest of the page leaves accessibility, and the page shows over the host's bars; without it the popover dialog is non-modal. |
| `aria-label` | `string` |  | The accessible name, spoken in place of its text, and in the name or description of what contains it. |
| `onLayout` | `(event: LayoutEvent) => void` |  | Called with its laid-out size after each change, one render behind. |
| `onContextMenu` | `(event: ContextMenuEvent) => void` |  | Called for a long press or a secondary click, with where it happened. |
| `onPointer` | `(event: PointerInputEvent) => void` |  | Reports down, move, up, hold, hover, leave and cancel with `pointerId`, `pointerType` and `button`; one pointer at a time unless `multiPointer` is set. A pen that lands cancels every touch on the page, and touches that land while it is down are ignored until they lift; a `multiPointer` element under the pen keeps hearing both. |
| `pointerAxis` | `"x" \| "y" \| "both" \| "none"` |  | The axis the element keeps, for `onPointer` drags and for `onWheel` alike; the other is left to the page's scroll. `none` keeps neither: the element hears down, hold and up. |
| `multiPointer` | `boolean` |  | Reports every pointer on this element through `onPointer`, including a pen and fingers together. Use `pointerId` and `pointerType` to tell them apart. Cannot be combined with `onPinch`. |
| `middleButton` | `boolean` |  | With `onPointer`: the mouse's middle button reports too, as `button: "middle"`. @default false |
| `pointerHold` | `boolean` |  | With `onPointer`: a pointer resting on the element for the system's long-press time sends `hold`; the press under it does not click, and the gesture is the element's on both axes. Cannot be combined with `onContextMenu`. |
| `onPointerEnter` | `(event: PointerEnterEvent) => void` |  | Called when a mouse, stylus or trackpad pointer enters it. |
| `onPointerLeave` | `(event: PointerLeaveEvent) => void` |  | Called when that pointer leaves it. |
| `onAdjust` | `(event: AdjustEvent) => void` |  | Takes one step, up or down, from an arrow key on the element's axis or a screen reader's adjust; with `aria-valuenow`, the element is a keyboard stop. |
| `drag` | `"x" \| "y"` |  | Lets the finger move it and its subtree along one axis, between its `dragSnapPoints`. |
| `dragSnapPoints` | `` readonly (number \| `${number}%`)[] `` |  | Up to 8 offsets, in px or percents of its size, a drag comes to rest at. |
| `snapBind` | `Local<number>` |  | A number `useLocal` cell holding the index of the snap point it rests on. |
| `snapIndex` | `number` |  | The index of the snap point it rests on, with `onSnapIndexChange`; not with `snapBind`. |
| `onSnapIndexChange` | `(index: number) => void` |  | Called with the snap point index it came to rest at after a drag or swipe. |
| `onDragStart` | `(event: DragStartEvent) => void` |  | Called when a drag starts. |
| `onDragEnd` | `(event: DragEndEvent) => void` |  | Called when a drag is released, with the snap index it heads for and its velocity. |

## `<page>`

Children: any elements and text. The page root.

| Prop | Type | Required | Notes |
| --- | --- | --- | --- |
| `title` | `string` |  | The title the host navigation bar shows for the page; the page's only title writer, so Logic changes it through page data, not `navigationBar.update`. |
| `aria-label` | `string` |  | The accessible name, spoken in place of its text, and in the name or description of what contains it. |

## `<text>`

Children: text, `<span>` and `<link>` runs.

| Prop | Type | Required | Notes |
| --- | --- | --- | --- |
| `aria-level` | `1 \| 2 \| 3 \| 4 \| 5 \| 6` |  | A heading's level, 1..6; a `treeitem`'s or a grid `row`'s depth, 1..32. Left and Right walk levels on a `treeitem` only. |
| `onContextMenu` | `(event: ContextMenuEvent) => void` |  | Called for a long press or a secondary click, with where it happened. |
| `onLayout` | `(event: LayoutEvent) => void` |  | Called with its laid-out size after each change, one render behind. |
| `aria-label` | `string` |  | The accessible name, spoken in place of its text, and in the name or description of what contains it. |
| `aria-sort` | `"ascending" \| "descending"` |  | With `role="columnheader"` or `"rowheader"`: the order its column or row is sorted in; leave it out while unsorted. |
| `aria-current` | `"page" \| "step" \| "location" \| "date" \| boolean` |  | The current item of a set: `"page"` in navigation, `"step"` in a progress of steps, `"location"` where you are in a path (a breadcrumb's last level), `"date"` today in a calendar, `true` otherwise; `false` or absent for the rest. |
| `interestFor` | `string` |  | The id of a `<popover mode="hint">` shown while the pointer rests on it, or on a long press unless it is selectable text, has `onContextMenu` or sits inside a pressable control, where a held finger is the control's. A longer form of what is already shown; a keyboard cannot reach it, so anything a person needs goes on a `<button>`. |

## `<button>`

Children: text, or noninteractive content elements (a composed control). `dragSnapPoints`, `snapBind`, `snapIndex`, `onSnapIndexChange`, `onDragStart`, `onDragEnd` need `drag`: tsc and the build refuse them otherwise (`VIEW_PROP`). `multiPointer`, `middleButton`, `pointerHold` need `onPointer`: the build refuses them otherwise (`VIEW_PROP`). At most one of `snapBind` or `snapIndex` (and its `onSnapIndexChange`) (`VIEW_PROP`).

| Prop | Type | Required | Notes |
| --- | --- | --- | --- |
| `to` | `LinkTarget` |  | Makes it a link: a press follows `to`, as `lx.nav.go` does, and assistive tech reads it as a link (a menu item with `role="menuitem"`). It takes no action or gesture of its own: no `onClick`, `popoverTarget`, `repeat`, `drag` or `onPointer`. |
| `aria-level` | `number` |  | A heading's level, 1..6; a `treeitem`'s or a grid `row`'s depth, 1..32. Left and Right walk levels on a `treeitem` only. |
| `aria-controls` | `string` |  | On a `role="combobox"` or an editor whose keys move through a list: the ids (1..8, space-separated) of the list it opens. Assistive tech and automation read them; an id that names no element is left out. |
| `aria-valuetext` | `string` |  | With `role="combobox"`: what is chosen, spoken after the name. |
| `aria-checked` | `boolean \| "mixed"` |  | Checked state of a `radio`, `menuitemcheckbox` or `menuitemradio` item; `"mixed"` on a `menuitemcheckbox` that is partly checked. |
| `readOnly` | `boolean` |  | On `role="radio"` only: shows its state and takes focus, but a press does not choose it. |
| `onContextMenu` | `(event: ContextMenuEvent) => void` |  | Called for a long press or a secondary click, with where it happened. |
| `onLayout` | `(event: LayoutEvent) => void` |  | Called with its laid-out size after each change, one render behind. |
| `onPointer` | `(event: PointerInputEvent) => void` |  | Reports down, move, up, hold, hover, leave and cancel with `pointerId`, `pointerType` and `button`; one pointer at a time unless `multiPointer` is set. A pen that lands cancels every touch on the page, and touches that land while it is down are ignored until they lift; a `multiPointer` element under the pen keeps hearing both. |
| `pointerAxis` | `"x" \| "y" \| "both" \| "none"` |  | The axis the element keeps, for `onPointer` drags and for `onWheel` alike; the other is left to the page's scroll. `none` keeps neither: the element hears down, hold and up. |
| `multiPointer` | `boolean` |  | Reports every pointer on this element through `onPointer`, including a pen and fingers together. Use `pointerId` and `pointerType` to tell them apart. Cannot be combined with `onPinch`. |
| `middleButton` | `boolean` |  | With `onPointer`: the mouse's middle button reports too, as `button: "middle"`. @default false |
| `pointerHold` | `boolean` |  | With `onPointer`: a pointer resting on the element for the system's long-press time sends `hold`; the press under it does not click, and the gesture is the element's on both axes. Cannot be combined with `onContextMenu`. |
| `onClick` | `(event: ClickEvent) => void` |  | Called when it is pressed: a tap, a click, Enter or Space, or a screen reader's activation; `event.source` says which, `event.detail` counts quick repeated clicks and the `…Key` fields are the modifier keys held. |
| `onFocus` | `(event: FocusChangeEvent) => void` |  | Called when it takes focus, from a key, a press or code. `focusVisible` says whether focus shows, as the `focus-visible:` variant: always for an editor, for a control only when a key, switch or assistive tool moved it. |
| `onBlur` | `(event: FocusChangeEvent) => void` |  | Called when focus leaves it; `focusVisible` is how it showed while it was there. |
| `disabled` | `boolean` |  | Refuses input, shows the disabled style and leaves the Tab order; it stays in accessibility, marked unavailable. A control that must stay reachable to explain itself takes `aria-disabled` instead. |
| `aria-label` | `string` |  | The accessible name, spoken in place of its text, and in the name or description of what contains it. |
| `popoverTarget` | `string` |  | The id of a popover a press opens or closes. |
| `interestFor` | `string` |  | The id of a `<popover mode="hint">` shown while the pointer rests on it or it has focus. |
| `aria-current` | `"page" \| "step" \| "location" \| "date" \| boolean` |  | The current item of a set: `"page"` in navigation, `"step"` in a progress of steps, `"location"` where you are in a path (a breadcrumb's last level), `"date"` today in a calendar, `true` otherwise; `false` or absent for the rest. |
| `aria-sort` | `"ascending" \| "descending"` |  | With `role="columnheader"` or `"rowheader"`: the order its column or row is sorted in; leave it out while unsorted. |
| `aria-disabled` | `boolean` |  | Looks and reads disabled and ignores presses (`onClick`, `to`, `popoverTarget`, `onContextMenu`), but keeps its Tab stop, `onFocus`/`onBlur` and `interestFor`; for a disabled control that explains itself. |
| `keepOpen` | `boolean` |  | On a menu item: run `onClick` and leave the menu open. |
| `drag` | `"x" \| "y"` |  | Lets the finger move it and its subtree along one axis, between its `dragSnapPoints`. |
| `dragSnapPoints` | `` readonly (number \| `${number}%`)[] `` |  | Up to 8 offsets, in px or percents of its size, a drag comes to rest at. |
| `snapBind` | `Local<number>` |  | A number `useLocal` cell holding the index of the snap point it rests on. |
| `snapIndex` | `number` |  | The index of the snap point it rests on, with `onSnapIndexChange`; not with `snapBind`. |
| `onSnapIndexChange` | `(index: number) => void` |  | Called with the snap point index it came to rest at after a drag or swipe. |
| `onDragStart` | `(event: DragStartEvent) => void` |  | Called when a drag starts. |
| `onDragEnd` | `(event: DragEndEvent) => void` |  | Called when a drag is released, with the snap index it heads for and its velocity. |
| `aria-actions` | `string` |  | Ids of buttons (space-separated) a screen reader offers as this element's actions: a swipe row's, or an onPointer surface's. |
| `onPointerEnter` | `(event: PointerEnterEvent) => void` |  | Called when a mouse, stylus or trackpad pointer enters it. |
| `onPointerLeave` | `(event: PointerLeaveEvent) => void` |  | Called when that pointer leaves it. |
| `onAdjust` | `(event: AdjustEvent) => void` |  | Takes one step, up or down, from an arrow key on the element's axis or a screen reader's adjust; with `aria-valuenow`, the element is a keyboard stop. |
| `keepFocus` | `boolean` |  | A press leaves the focused editor editing: its caret, selection and keyboard stay, as a format bar above the keyboard needs. |
| `repeat` | `boolean` |  | Held, it presses again and again, as a held key repeats: once the press is held for the system's long-press time, then every 100 ms until it lifts or slides off, and that release presses nothing more. A held Enter or Space repeats at the keyboard's own rate. For a stepper's minus and plus. |
| `glassId` | `string` |  | Ties this glass to the glass that replaces it under the same direct parent: give both the same glassId, render one at a time, and one moves into the other. Unique in the page, as `useId()` is. It adds no glass. |

## `<scroll>`

Children: any elements and text. At most one of `snapBind` or `snapIndex` (and its `onSnapIndexChange`) (`VIEW_PROP`). Not allowed inside a pressable control (`VIEW_BUTTON`).

| Prop | Type | Required | Notes |
| --- | --- | --- | --- |
| `bleed` | `BleedEdge` |  | On a direct child of `<page>`: extend under the safe-area insets to the screen edge, on every side or the named ones. |
| `onLayout` | `(event: LayoutEvent) => void` |  | Called with its laid-out size after each change, one render behind. |
| `scrollEdgeAction` | `(event: ScrollEdgeEvent) => void \| Promise<unknown>` |  | Edges as state: called once on mount with both edges, then when the scroll reaches or leaves either. When the content's extent changes (rows added, removed or resized) and the scroll is still at an edge, that edge is reported again, at most once a frame, with `reason: "layout"`; an unchanged extent reports nothing, so a load that brings no rows cannot loop. A handler may return a Promise: while it is pending, its edge is not reported again, and when it settles the edge is reported once if the extent changed meanwhile and the scroll is still there. `reason` is "scroll" only for a change the reader's scrolling made. |
| `onVisibleChange` | `(event: VisibleChangeEvent) => void` |  | Called with the children on screen (an element with an `id`, or a `List` row by its key) when that set, a child's ratio by a quarter step, or the current child changes, and once with exact values when the scroll comes to rest. |
| `snapBind` | `Local<number>` |  | A number `useLocal` cell holding the index of the snap point a `scrollSnapType` scroll rests on. |
| `snapIndex` | `number` |  | The index of the snap point a `scrollSnapType` scroll rests on, with `onSnapIndexChange`; not with `snapBind`. |
| `onSnapIndexChange` | `(index: number) => void` |  | Called with the snap point index it came to rest at after a drag or swipe. |
| `onReorder` | `(event: ReorderEvent) => void` |  | Makes its children (each keyed by its data) reorderable along its main axis: a long press lifts one on touch, a `reorderHandle` lifts it with any pointer, and it follows the pointer while the others move aside and an edge of the scroll around them scrolls. Called on drop with the child's place `fromIndex` and the place `toIndex` it was dropped at; reorder the data to match. On a `<List>` they are item indices: a dragged row scrolls the list past rows not yet built. |

`snapBind` and `snapIndex` are the index of the snap point a `scrollSnapType` scroll rests on, not its offset: `snapBind={local}` with a number `useLocal` cell, or `snapIndex={n}` with `onSnapIndexChange(index)` to follow it from the page's or Logic's state. Not both (`VIEW_PROP`). After a swipe the element waits for the page's answer; if the page keeps its index, the element returns to it. The answer may come through a Logic action `onSnapIndexChange` starts; the wait ends at 400 ms. Only actions the handler calls directly count: one started after an `await` or in a timer is not waited for, and the page is taken to keep its index after the next frame. The same holds on a dragged element.

## `<List>`

Children: none. Not allowed inside a pressable control (`VIEW_BUTTON`).

A component from `@lingxia/view`, rendered as the `list` element.

| Prop | Type | Required | Notes |
| --- | --- | --- | --- |
| `onLayout` | `(event: LayoutEvent) => void` |  | Called with its laid-out size after each change, one render behind. |
| `items` | `readonly T[]` | yes | The items, one row each; only rows near the screen are rendered. |
| `getKey` | `(item: T, index: number) => string` | yes | A stable, short key for an item, so state and position follow it when items move. |
| `renderItem` | `(item: T, index: number) => JSX.Element` | yes | Renders the row for an item. |
| `getItemHeight` | `(item: T, index: number) => number` |  | The height of an item's row, when rows differ; rows are measured otherwise. |
| `bleed` | `BleedEdge` |  | On a direct child of `<page>`: extend under the safe-area insets to the screen edge, on every side or the named ones. |
| `anchor` | `"end" \| { index: number; align: "start" \| "end" }` |  | Where the list rests. `"end"`: it opens at its end and, while at its end, stays there as rows arrive, grow or are measured; scrolled away from it, by the reader or by `scrollToIndex`, it holds the row in view, and follows again once it is back at its end. `{ index, align }`: it opens with that row at the top or bottom and moves there again each time the value changes. A `useList()` handle moves it from a handler without changing where it rests. |
| `ref` | `ElementHandle \| ListHandle` |  | The `useElement()` handle this element attaches, for `focus`, `reveal` and `box`; a 2D `<canvas>` takes `useCanvas()` (a `context="webgpu"` one keeps `useElement()`), an `<input>` or `<textarea>` also `useEditor()`, and a `<List>` also `useList()`. One handle per element: a component forwards its caller's with `ref={props.ref ?? own}`. |
| `scrollEdgeAction` | `(event: ScrollEdgeEvent) => void \| Promise<unknown>` |  | Edges as state: called once on mount with both edges, then when the scroll reaches or leaves either. When the content's extent changes (rows added, removed or resized) and the scroll is still at an edge, that edge is reported again, at most once a frame, with `reason: "layout"`; an unchanged extent reports nothing, so a load that brings no rows cannot loop. A handler may return a Promise: while it is pending, its edge is not reported again, and when it settles the edge is reported once if the extent changed meanwhile and the scroll is still there. `reason` is "scroll" only for a change the reader's scrolling made. |
| `onVisibleChange` | `(event: VisibleChangeEvent) => void` |  | Called with the children on screen (an element with an `id`, or a `List` row by its key) when that set, a child's ratio by a quarter step, or the current child changes, and once with exact values when the scroll comes to rest. |
| `aria-label` | `string` |  | The accessible name, spoken in place of its text, and in the name or description of what contains it. |
| `onReorder` | `(event: ReorderEvent) => void` |  | Makes its children (each keyed by its data) reorderable along its main axis: a long press lifts one on touch, a `reorderHandle` lifts it with any pointer, and it follows the pointer while the others move aside and an edge of the scroll around them scrolls. Called on drop with the child's place `fromIndex` and the place `toIndex` it was dropped at; reorder the data to match. On a `<List>` they are item indices: a dragged row scrolls the list past rows not yet built. |

## `<image>`

Children: none.

| Prop | Type | Required | Notes |
| --- | --- | --- | --- |
| `onLayout` | `(event: LayoutEvent) => void` |  | Called with its laid-out size after each change, one render behind. |
| `bleed` | `BleedEdge` |  | On a direct child of `<page>`: extend under the safe-area insets to the screen edge, on every side or the named ones. |
| `src` | `string` | yes | The picture: a package path, an `lx://` file, or a URL on an allowed host; PNG, JPEG, WebP, GIF or SVG. Unsized on an axis, the image takes the picture's size there, one picture pixel per px (size a 2× asset yourself); sized on one axis, the other keeps the picture's shape. An axis held by both insets is sized by them, so `absolute inset-0` fills its box. With one axis sized and `aspect-*` set, the box is final before the picture loads. Until then an unsized image is its placeholder's size, or empty; a failed one is empty. Unlike CSS, a column does not stretch it across: it keeps its picture's width unless it is `self-stretch`. |
| `placeholder` | `string` |  | A picture shown until `src` has loaded, and if it fails. An unsized image takes its size only until `src` settles: a failed one is then empty, so size the image to keep the placeholder showing. |
| `alt` | `string` |  | What the image shows, spoken by a screen reader; empty for a decorative image. |
| `retryKey` | `string` |  | Change it to load the same `src` again after an error. |
| `onLoad` | `(event: ImageLoadEvent) => void` |  | Called once per `src` and `retryKey`, when the picture has loaded. |
| `onError` | `(event: ImageErrorEvent) => void` |  | Called once per `src` and `retryKey`, when the picture fails to load, with why; a picture past the size limit fails before it decodes. |

## `<input>`

Children: text and `<span>` runs. As `<textarea>`'s; only on `type` text, search, email and tel (a mask or a display form replaces the text runs would describe). A line break draws as one space; its offsets still count it.

Binding: `bind={local}` with a `useLocal<string>` cell, `value` plus `onChange(value: string, event: TextChangeEvent)`, or `defaultValue` to start it and let it keep its own value; never two of them. Beside `bind`, `onChange` hears each change after the cell took it and may rewrite the cell.

`event.composing` is true while an input method composes in the value. The last `onChange` reports false even if the text stays the same.

| Prop | Type | Required | Notes |
| --- | --- | --- | --- |
| `ref` | `ElementHandle \| Editor` |  | The `useElement()` handle this element attaches, for `focus`, `reveal` and `box`; a 2D `<canvas>` takes `useCanvas()` (a `context="webgpu"` one keeps `useElement()`), an `<input>` or `<textarea>` also `useEditor()`, and a `<List>` also `useList()`. One handle per element: a component forwards its caller's with `ref={props.ref ?? own}`. |
| `onLayout` | `(event: LayoutEvent) => void` |  | Called with its laid-out size after each change, one render behind. |
| `aria-valuenow` | `number` |  | The value of a `progressbar`, a `spinbutton` or an `onAdjust` element, between `aria-valuemin` and `aria-valuemax`; leave it out while a progressbar's amount is unknown. On an `onAdjust` element it is the value arrows and a screen reader step. |
| `aria-valuemin` | `number` |  | The lowest value; 0 unless set. |
| `aria-valuemax` | `number` |  | The highest value; 100 unless set. |
| `aria-valuetext` | `string` |  | Spoken in place of the number, such as "1:20 of 3:05". |
| `aria-activedescendant` | `string` |  | The id of the option the editor's keys point at while focus stays in the text; a screen reader hears that option as it changes. |
| `aria-controls` | `string` |  | On a `role="combobox"` or an editor whose keys move through a list: the ids (1..8, space-separated) of the list it opens. Assistive tech and automation read them; an id that names no element is left out. |
| `aria-autocomplete` | `"list" \| "none"` |  | With `role="combobox"`: `"list"` when typing filters the list it opens. |
| `keys` | `EditorKeys` |  | Keys the page hears before the editor: a map from key name to a handler. Unless the handler calls `event.preventDefault()`, a listed key does exactly what it does when it is not listed: the caret moves, Tab moves on, Escape closes the topmost overlay, a chord goes on to `useKeyCommand`. Read cells in the handler, not values from the render: several keys can arrive before one render. |
| `heldKeys` | `HeldKeys` |  | Physical keys the focused field takes until release. Space reports held once on press and once on release or loss of focus. It never repeats or types a space. |
| `readOnly` | `boolean` |  | The text can be selected and copied but not changed. |
| `onFocus` | `(event: FocusChangeEvent) => void` |  | Called when it takes focus, from a key, a press or code. `focusVisible` says whether focus shows, as the `focus-visible:` variant: always for an editor, for a control only when a key, switch or assistive tool moved it. |
| `onBlur` | `(event: FocusChangeEvent) => void` |  | Called when focus leaves it; `focusVisible` is how it showed while it was there. |
| `onSelectionChange` | `(event: SelectionChangeEvent) => void` |  | Called at most once a frame when the caret moves, the selection changes or where it shows changes: `start` and `end` are UTF-16 offsets, as `value.slice(start, end)` reads them; `caret` and `rects` are in page px. To place a menu at the caret, anchor a popover to `<id>:caret` instead. |
| `onPaste` | `(event: PasteEvent) => void` |  | Called when the user pastes, before anything is inserted: `text` raw, `html` as the source app wrote it (unsanitised; absent for a plain paste or a secure editor). Call `event.preventDefault()` synchronously to insert your own result, usually with a `useEditor()` handle's `replaceRange(selection.start, selection.end, …)`; otherwise the plain text is inserted, a single-line editor taking newlines as spaces. A pasted picture or copied files arrive in `files`, copies in the lxapp's temp storage (`lx://temp/…`); a plain paste and a secure editor carry none. |
| `canUndo` | `boolean` |  | Whether the menus offer Undo, grayed or left out (default: true with `onUndo`). A key press always reaches the handler, so the handler copes with nothing to undo. |
| `canRedo` | `boolean` |  | Whether the menus offer Redo, grayed or left out (default: true with `onRedo`). A key press always reaches the handler, so the handler copes with nothing to redo. |
| `canCopy` | `boolean` |  | Whether the menus offer the Copy and Cut you handle, grayed or left out (default: whether something is selected). A key press always reaches the handler, so the handler copes with nothing to copy. Goes with `onCopy` or `onCut`. |
| `onUndo` | `(event: EditorCommandEvent) => void` |  | Undo was asked for in this field, from a key, a menu, the selection bar or a gesture; unprevented, the field takes back its own typing. Take every undo, or say exactly which you leave to the field. While an input method composes, the field takes back the composition and the handler is not called. If the handler throws, the field does nothing. Goes with `onRedo`. |
| `onRedo` | `(event: EditorCommandEvent) => void` |  | Redo was asked for in this field; unprevented, the field redoes its own typing. If the handler throws, the field does nothing. Goes with `onUndo`. |
| `onCopy` | `(event: EditorCommandEvent) => void` |  | Copy was asked for in this field, from a key, a menu or the selection bar; `copy()` in the handler takes the place of the selected text. A password field hears no copy. |
| `onCut` | `(event: EditorCommandEvent) => void` |  | Cut was asked for; as `onCopy`, and unprevented the field then removes the selected text. A cut removes exactly the text it copied, once the clipboard has it. Input that arrives meanwhile waits behind it. If the clipboard refuses, nothing is removed. Once prevented, the cut is yours: input goes on while you await `copy`, so remove only what you copied. If the handler throws, the field does nothing. A password or read-only field hears no cut. |
| `onSelectAll` | `(event: EditorCommandEvent) => void` |  | Select all was asked for, from a key, a menu or the selection bar; unprevented, the field selects its text. |
| `aria-label` | `string` |  | The accessible name, spoken in place of its text, and in the name or description of what contains it. |
| `placeholder` | `string` |  | Shown while the value is empty. |
| `type` | `"text" \| "password" \| "email" \| "number" \| "tel" \| "search" \| "date" \| "time"` |  | The kind of value: picks the keyboard, masking, and the date or time picker. |
| `inputMode` | `"text" \| "numeric" \| "decimal" \| "tel" \| "email"` |  | The on-screen keyboard to show, without changing what is accepted. |
| `autoFocus` | `boolean` |  | Focus the editor when it first appears. |
| `disabled` | `boolean` |  | Refuses input, shows the disabled style and leaves the Tab order; it stays in accessibility, marked unavailable. A control that must stay reachable to explain itself takes `aria-disabled` instead. |
| `onSubmit` | `(event: SubmitEvent) => void` |  | Called with the text when Return submits the field. |
| `maxLength` | `number` |  | The most characters it holds; typing stops there. |
| `autoComplete` | `AutoComplete` |  | What the value is, so the system can offer saved or received values, such as a one-time code. |
| `enterKeyHint` | `"enter" \| "done" \| "go" \| "next" \| "previous" \| "search" \| "send"` |  | The label of the keyboard's action key. In a `<textarea>`, `send`, `go`, `done` and `search` make Return call `onSubmit`. Shift+Return breaks the line. |
| `autoCapitalize` | `"none" \| "sentences" \| "words" \| "characters" \| "off" \| "on"` |  | Which letters the keyboard capitalizes on its own. |
| `spellCheck` | `boolean` |  | Whether misspellings are marked and corrected. |
| `min` | `number \| string` |  | The lowest value: a number for `type="number"`, a date or time string for a picker. |
| `max` | `number \| string` |  | The highest value: a number for `type="number"`, a date or time string for a picker. |
| `step` | `number` |  | The interval a number snaps to. |
| `disabledDays` | `DisabledDays` |  | On `type="date"`: days the picker grays and will not choose, by `Weekday` (1 = Monday … 7 = Sunday) or by date, besides those outside `min` and `max`. Text typed or set by the page is not checked. |

## `<textarea>`

Children: text and `<span>` runs. Styled runs over the value: strings and `<span>`s whose text, in order, is exactly `value`. They change how the value is drawn, never what it is: events, offsets and undo stay in `value`. Needs `value` or `bind`; derive them in render from the same value, since runs from an older value throw `VIEW_PROP`. No `<link>`: a tap in an editor places the caret. A `<span shorthand>` run hides away from the caret.

Binding: `bind={local}` with a `useLocal<string>` cell, `value` plus `onChange(value: string, event: TextChangeEvent)`, or `defaultValue` to start it and let it keep its own value; never two of them. Beside `bind`, `onChange` hears each change after the cell took it and may rewrite the cell.

`event.composing` is true while an input method composes in the value. The last `onChange` reports false even if the text stays the same.

| Prop | Type | Required | Notes |
| --- | --- | --- | --- |
| `ref` | `ElementHandle \| Editor` |  | The `useElement()` handle this element attaches, for `focus`, `reveal` and `box`; a 2D `<canvas>` takes `useCanvas()` (a `context="webgpu"` one keeps `useElement()`), an `<input>` or `<textarea>` also `useEditor()`, and a `<List>` also `useList()`. One handle per element: a component forwards its caller's with `ref={props.ref ?? own}`. |
| `onLayout` | `(event: LayoutEvent) => void` |  | Called with its laid-out size after each change, one render behind. |
| `aria-activedescendant` | `string` |  | The id of the option the editor's keys point at while focus stays in the text; a screen reader hears that option as it changes. |
| `aria-controls` | `string` |  | On a `role="combobox"` or an editor whose keys move through a list: the ids (1..8, space-separated) of the list it opens. Assistive tech and automation read them; an id that names no element is left out. |
| `keys` | `EditorKeys` |  | Keys the page hears before the editor: a map from key name to a handler. Unless the handler calls `event.preventDefault()`, a listed key does exactly what it does when it is not listed: the caret moves, Tab moves on, Escape closes the topmost overlay, a chord goes on to `useKeyCommand`. Read cells in the handler, not values from the render: several keys can arrive before one render. |
| `heldKeys` | `HeldKeys` |  | Physical keys the focused field takes until release. Space reports held once on press and once on release or loss of focus. It never repeats or types a space. |
| `readOnly` | `boolean` |  | The text can be selected and copied but not changed. |
| `onFocus` | `(event: FocusChangeEvent) => void` |  | Called when it takes focus, from a key, a press or code. `focusVisible` says whether focus shows, as the `focus-visible:` variant: always for an editor, for a control only when a key, switch or assistive tool moved it. |
| `onBlur` | `(event: FocusChangeEvent) => void` |  | Called when focus leaves it; `focusVisible` is how it showed while it was there. |
| `onSelectionChange` | `(event: SelectionChangeEvent) => void` |  | Called at most once a frame when the caret moves, the selection changes or where it shows changes: `start` and `end` are UTF-16 offsets, as `value.slice(start, end)` reads them; `caret` and `rects` are in page px. To place a menu at the caret, anchor a popover to `<id>:caret` instead. |
| `onPaste` | `(event: PasteEvent) => void` |  | Called when the user pastes, before anything is inserted: `text` raw, `html` as the source app wrote it (unsanitised; absent for a plain paste or a secure editor). Call `event.preventDefault()` synchronously to insert your own result, usually with a `useEditor()` handle's `replaceRange(selection.start, selection.end, …)`; otherwise the plain text is inserted, a single-line editor taking newlines as spaces. A pasted picture or copied files arrive in `files`, copies in the lxapp's temp storage (`lx://temp/…`); a plain paste and a secure editor carry none. |
| `canUndo` | `boolean` |  | Whether the menus offer Undo, grayed or left out (default: true with `onUndo`). A key press always reaches the handler, so the handler copes with nothing to undo. |
| `canRedo` | `boolean` |  | Whether the menus offer Redo, grayed or left out (default: true with `onRedo`). A key press always reaches the handler, so the handler copes with nothing to redo. |
| `canCopy` | `boolean` |  | Whether the menus offer the Copy and Cut you handle, grayed or left out (default: whether something is selected). A key press always reaches the handler, so the handler copes with nothing to copy. Goes with `onCopy` or `onCut`. |
| `onUndo` | `(event: EditorCommandEvent) => void` |  | Undo was asked for in this field, from a key, a menu, the selection bar or a gesture; unprevented, the field takes back its own typing. Take every undo, or say exactly which you leave to the field. While an input method composes, the field takes back the composition and the handler is not called. If the handler throws, the field does nothing. Goes with `onRedo`. |
| `onRedo` | `(event: EditorCommandEvent) => void` |  | Redo was asked for in this field; unprevented, the field redoes its own typing. If the handler throws, the field does nothing. Goes with `onUndo`. |
| `onCopy` | `(event: EditorCommandEvent) => void` |  | Copy was asked for in this field, from a key, a menu or the selection bar; `copy()` in the handler takes the place of the selected text. A password field hears no copy. |
| `onCut` | `(event: EditorCommandEvent) => void` |  | Cut was asked for; as `onCopy`, and unprevented the field then removes the selected text. A cut removes exactly the text it copied, once the clipboard has it. Input that arrives meanwhile waits behind it. If the clipboard refuses, nothing is removed. Once prevented, the cut is yours: input goes on while you await `copy`, so remove only what you copied. If the handler throws, the field does nothing. A password or read-only field hears no cut. |
| `onSelectAll` | `(event: EditorCommandEvent) => void` |  | Select all was asked for, from a key, a menu or the selection bar; unprevented, the field selects its text. |
| `rows` | `number` |  | Lines it shows when empty; it grows with its text up to `maxRows`. |
| `maxRows` | `number` |  | Lines it grows to before it scrolls. |
| `aria-label` | `string` |  | The accessible name, spoken in place of its text, and in the name or description of what contains it. |
| `placeholder` | `string` |  | Shown while the value is empty. |
| `inputMode` | `"text" \| "numeric" \| "decimal" \| "tel" \| "email"` |  | The on-screen keyboard to show, without changing what is accepted. |
| `autoFocus` | `boolean` |  | Focus the editor when it first appears. |
| `disabled` | `boolean` |  | Refuses input, shows the disabled style and leaves the Tab order; it stays in accessibility, marked unavailable. A control that must stay reachable to explain itself takes `aria-disabled` instead. |
| `onSubmit` | `(event: SubmitEvent) => void` |  | Called with the text when Return submits the field. |
| `maxLength` | `number` |  | The most characters it holds; typing stops there. |
| `autoComplete` | `AutoComplete` |  | What the value is, so the system can offer saved or received values, such as a one-time code. |
| `enterKeyHint` | `"enter" \| "done" \| "go" \| "next" \| "previous" \| "search" \| "send"` |  | The label of the keyboard's action key. In a `<textarea>`, `send`, `go`, `done` and `search` make Return call `onSubmit`. Shift+Return breaks the line. |
| `autoCapitalize` | `"none" \| "sentences" \| "words" \| "characters" \| "off" \| "on"` |  | Which letters the keyboard capitalizes on its own. |
| `spellCheck` | `boolean` |  | Whether misspellings are marked and corrected. |

## `<checkbox>`

Children: text, or noninteractive content elements (a composed control).

Binding: `bind={local}` with a `useLocal<boolean>` cell, `value` plus `onChange(value: boolean)`, or `defaultValue` to start it and let it keep its own value; never two of them. Beside `bind`, `onChange` hears each change after the cell took it and may rewrite the cell.

| Prop | Type | Required | Notes |
| --- | --- | --- | --- |
| `onLayout` | `(event: LayoutEvent) => void` |  | Called with its laid-out size after each change, one render behind. |
| `indeterminate` | `boolean` |  | Shows a mixed state, as for a parent of partly checked items; a press clears it. |
| `aria-label` | `string` |  | The accessible name, spoken in place of its text, and in the name or description of what contains it. |
| `disabled` | `boolean` |  | Refuses input, shows the disabled style and leaves the Tab order; it stays in accessibility, marked unavailable. A control that must stay reachable to explain itself takes `aria-disabled` instead. |
| `readOnly` | `boolean` |  | Shows its state and takes focus, but a press does not change it. |

Its box sits at the start of the line, before the label: the right edge in a right-to-left layout. The check glyph does not mirror. `defaultValue`: where a checkbox without `value` or `bind` starts; it applies once, and a later change does nothing.

## `<switch>`

Children: text, or noninteractive content elements (a composed control).

Binding: `bind={local}` with a `useLocal<boolean>` cell, `value` plus `onChange(value: boolean)`, or `defaultValue` to start it and let it keep its own value; never two of them. Beside `bind`, `onChange` hears each change after the cell took it and may rewrite the cell.

| Prop | Type | Required | Notes |
| --- | --- | --- | --- |
| `onLayout` | `(event: LayoutEvent) => void` |  | Called with its laid-out size after each change, one render behind. |
| `aria-label` | `string` |  | The accessible name, spoken in place of its text, and in the name or description of what contains it. |
| `disabled` | `boolean` |  | Refuses input, shows the disabled style and leaves the Tab order; it stays in accessibility, marked unavailable. A control that must stay reachable to explain itself takes `aria-disabled` instead. |
| `readOnly` | `boolean` |  | Shows its state and takes focus, but a press does not change it. |
| `trackPlacement` | `"start" \| "end"` |  | `start` puts the track before its label; by default it comes after. The whole row stays one target either way. `start` and `end` follow the reading direction: in a right-to-left layout the start is the right edge. |

On moves the thumb toward the end of the track in the reading direction: the left in a right-to-left layout. `defaultValue`: where a switch without `value` or `bind` starts; it applies once, and a later change does nothing.

## `<slider>`

Children: none.

Binding: `bind={local}` with a `useLocal<number>` cell, `value` plus `onChange(value: number)`, or `defaultValue` to start it and let it keep its own value; never two of them. Beside `bind`, `onChange` hears each change after the cell took it and may rewrite the cell.

`onChangeEnd(value)` runs once a change is finished: when the press that made it lifts, or at once for a key or assistive step.

Two values: `values={[lower, upper]}` with `thumbLabels={[name, name]}` makes a control with two thumbs that cannot cross; `onChange` and `onChangeEnd` then take `[lower, upper]`.

| Prop | Type | Required | Notes |
| --- | --- | --- | --- |
| `onLayout` | `(event: LayoutEvent) => void` |  | Called with its laid-out size after each change, one render behind. |
| `min` | `number` |  | The lowest value it accepts. |
| `max` | `number` |  | The highest value it accepts. |
| `step` | `number` |  | The interval values snap to. |
| `bufferedValue` | `number` |  | A second range drawn behind the value, such as buffered media. |
| `aria-label` | `string` | yes | The accessible name, spoken in place of its text, and in the name or description of what contains it. |
| `aria-valuetext` | `string` |  | Spoken in place of the number, such as "1:20 of 3:05". |
| `disabled` | `boolean` |  | Refuses input, shows the disabled style and leaves the Tab order; it stays in accessibility, marked unavailable. A control that must stay reachable to explain itself takes `aria-disabled` instead. |
| `onPressChange` | `(event: PressChangeEvent) => void` |  | Called with `true` when a finger or pointer takes the thumb and `false` when it lets go. |
| `orientation` | `"horizontal" \| "vertical"` |  | `vertical`: the track runs up the box, `min` at the bottom, and a vertical drag moves the thumb while a sideways one scrolls the page. Its parts are drawn as the horizontal slider turned a quarter: a line part's height is its thickness, and the thumb's width and x-scale run along the track. Unsized, it is 48 wide and at least 120 tall. With `values`, the lower (bottom) thumb comes first in focus and reading order. |

`defaultValue`: where a slider without `value` or `bind` starts, snapped to `step`; it applies once, and a later change does nothing.

## `<dialog>`

Children: any elements and text. Renders as `view`. `dragSnapPoints`, `snapBind`, `snapIndex`, `onSnapIndexChange`, `onDragStart`, `onDragEnd` need `drag`: tsc and the build refuse them otherwise (`VIEW_PROP`). At most one of `snapBind` or `snapIndex` (and its `onSnapIndexChange`) (`VIEW_PROP`). Not allowed inside a pressable control (`VIEW_BUTTON`).

Open: `open` with `onOpenChange`, or `bind={local}` with a boolean `useLocal`; it needs one of the two.

| Prop | Type | Required | Notes |
| --- | --- | --- | --- |
| `onLayout` | `(event: LayoutEvent) => void` |  | Called with its laid-out size after each change, one render behind. |
| `aria-modal` | `boolean` |  | Always true for a `<dialog>`; `false` is refused. |
| `open` | `boolean` |  | Whether the dialog is shown, with `onOpenChange` to follow a close request; or `bind` a boolean local. It needs one of the two. |
| `onOpenChange` | `(open: boolean) => void` |  | Called with the new state when it opens or closes on its own: an invoker, a close request, a light dismiss, `closeAfterMs`, or its anchor leaving. Not called when you set `open` or the bound local yourself. |
| `onCloseRequest` | `(event: CloseRequestEvent) => void` |  | Called when Escape, back, a screen reader, a tap outside or a backdrop, or a sheet dragged off asks it to close, before it does; `event.reason` says which, and `event.preventDefault()` keeps it open. |
| `closedBy` | `"any" \| "closerequest" \| "none"` |  | The close requests it takes: `closerequest` (default) Escape and back, `any` also a backdrop tap, `none` none. |
| `aria-label` | `string` | yes | The accessible name, spoken in place of its text, and in the name or description of what contains it. |
| `drag` | `"x" \| "y"` |  | Lets the finger move it and its subtree along one axis, between its `dragSnapPoints`. |
| `dragSnapPoints` | `` readonly (number \| `${number}%`)[] `` |  | Up to 8 offsets, in px or percents of its size, a drag comes to rest at. |
| `snapBind` | `Local<number>` |  | A number `useLocal` cell holding the index of the snap point it rests on. |
| `snapIndex` | `number` |  | The index of the snap point it rests on, with `onSnapIndexChange`; not with `snapBind`. |
| `onSnapIndexChange` | `(index: number) => void` |  | Called with the snap point index it came to rest at after a drag or swipe. |
| `onDragStart` | `(event: DragStartEvent) => void` |  | Called when a drag starts. |
| `onDragEnd` | `(event: DragEndEvent) => void` |  | Called when a drag is released, with the snap index it heads for and its velocity. |

## `<vector>`

Children: none. `multiPointer`, `middleButton`, `pointerHold` need `onPointer`: the build refuses them otherwise (`VIEW_PROP`).

| Prop | Type | Required | Notes |
| --- | --- | --- | --- |
| `bleed` | `BleedEdge` |  | On a direct child of `<page>`: extend under the safe-area insets to the screen edge, on every side or the named ones. |
| `onPointer` | `(event: PointerInputEvent) => void` |  | Reports down, move, up, hold, hover, leave and cancel with `pointerId`, `pointerType` and `button`; one pointer at a time unless `multiPointer` is set. A pen that lands cancels every touch on the page, and touches that land while it is down are ignored until they lift; a `multiPointer` element under the pen keeps hearing both. |
| `pointerAxis` | `"x" \| "y" \| "both" \| "none"` |  | The axis the element keeps, for `onPointer` drags and for `onWheel` alike; the other is left to the page's scroll. `none` keeps neither: the element hears down, hold and up. |
| `multiPointer` | `boolean` |  | Reports every pointer on this element through `onPointer`, including a pen and fingers together. Use `pointerId` and `pointerType` to tell them apart. Cannot be combined with `onPinch`. |
| `middleButton` | `boolean` |  | With `onPointer`: the mouse's middle button reports too, as `button: "middle"`. @default false |
| `pointerHold` | `boolean` |  | With `onPointer`: a pointer resting on the element for the system's long-press time sends `hold`; the press under it does not click, and the gesture is the element's on both axes. Cannot be combined with `onContextMenu`. |
| `onPinch` | `(event: PinchEvent) => void` |  | Takes zoom gestures: two or more fingers, a trackpad pinch, Ctrl + wheel, the `+` and `-` keys and a screen reader's zoom actions, all as one `PinchEvent`. A pen never joins a pinch. `scale` is the factor since the previous event. Needs `aria-label`. |
| `onWheel` | `(event: WheelInputEvent) => void` |  | Takes a mouse wheel and a trackpad's two-finger scroll over the element instead of the scroll around it, in px. `undefined` gives the wheel back to the page. |
| `onLayout` | `(event: LayoutEvent) => void` |  | Called with its laid-out size after each change, one render behind. |
| `paths` | `ReadonlyArray<VectorPath>` | yes | The shapes to draw: SVG path data with a fill and a stroke each. |
| `gradients` | `Readonly<Record<string, VectorGradient>>` |  | Up to 8 named gradients the paths use as `fill: 'url(#id)'`. |
| `viewBox` | `readonly [number, number, number, number]` |  | The drawing's coordinate box, `[x, y, width, height]`, scaled to fit the element. |
| `onAdjust` | `(event: AdjustEvent) => void` |  | Takes one step, up or down, from an arrow key on the element's axis or a screen reader's adjust; with `aria-valuenow`, the element is a keyboard stop. |

## `<span>`

Children: text, `<span>` and `<link>` runs. Only inside `<text>`, `<textarea>` or `<input>`. It takes, of the props every element takes, only `style`, `className`, `key`, `data-testid`, `dir`, `aria-hidden`, `translate`; the rest go on its `<text>` (`VIEW_PROP`). Its `data-testid` finds the run itself: its rect is the run's own words, so a tap lands on them.

| Prop | Type | Required | Notes |
| --- | --- | --- | --- |
| `shorthand` | `boolean` |  | Inside an editor's runs only: drawn while the selection touches its group (the `<span>` that directly holds it, or the run itself at top level), edges included, and hidden otherwise; a blurred editor hides it. A group inside another reveals with it: the caret in the inner group touches both. In `<span><span shorthand>**</span>bold<span shorthand>**</span></span>` both ends show together. Style the shorthand span itself: wrapping it in another `<span>` makes that wrapper its group. Text beside the caret shifts as a group shows, so a box measured with `onLayout` can change on a caret move. |

## `<link>`

Children: text and `<span>` runs; links do not nest. Only inside `<text>`. It takes, of the props every element takes, only `style`, `className`, `key`, `data-testid`, `dir`, `translate`, `aria-describedby`; the rest go on its `<text>` (`VIEW_PROP`). Its `data-testid` finds the run itself: its rect is the run's own words, so a tap lands on them. Needs `to`, `onClick`, `popoverTarget` or `interestFor`, disabled or not: `disabled` only stops the press (`VIEW_LINK`). Enter activates it; Space does not.

| Prop | Type | Required | Notes |
| --- | --- | --- | --- |
| `onContextMenu` | `(event: ContextMenuEvent) => void` |  | Called for a long press or a secondary click, with where it happened. |
| `onClick` | `(event: ClickEvent) => void` |  | An action run inside text, pressed as a button is. A `<link>` takes `to`, `onClick` or `popoverTarget`; it is only ever a run, and a block that navigates is `<button to>`. |
| `onFocus` | `(event: FocusChangeEvent) => void` |  | Called when it takes focus, from a key, a press or code. `focusVisible` says whether focus shows, as the `focus-visible:` variant: always for an editor, for a control only when a key, switch or assistive tool moved it. |
| `onBlur` | `(event: FocusChangeEvent) => void` |  | Called when focus leaves it; `focusVisible` is how it showed while it was there. |
| `to` | `LinkTarget` |  | The page a press navigates to, with its params. On a `<link>`, a run inside `<text>`; a block that navigates is `<button to>`. |
| `aria-label` | `string` |  | The accessible name, spoken in place of its text, and in the name or description of what contains it. |
| `disabled` | `boolean` |  | Refuses input, shows the disabled style and leaves the Tab order; it stays in accessibility, marked unavailable. A control that must stay reachable to explain itself takes `aria-disabled` instead. |
| `popoverTarget` | `string` |  | The id of a popover a press opens or closes. |
| `interestFor` | `string` |  | The id of a `<popover mode="hint">` shown while the pointer rests on it or it has focus. |
| `aria-current` | `"page" \| "step" \| "location" \| "date" \| boolean` |  | The current item of a set: `"page"` in navigation, `"step"` in a progress of steps, `"location"` where you are in a path (a breadcrumb's last level), `"date"` today in a calendar, `true` otherwise; `false` or absent for the rest. |
| `aria-disabled` | `boolean` |  | Looks and reads disabled and ignores presses (`onClick`, `to`, `popoverTarget`, `onContextMenu`), but keeps its Tab stop, `onFocus`/`onBlur` and `interestFor`; for a disabled control that explains itself. |

## `<select>`

Children: none.

Binding: `bind={local}` with a `useLocal<string>` cell, `value` plus `onChange(value: string)`, or `defaultValue` to start it and let it keep its own value; never two of them. Beside `bind`, `onChange` hears each change after the cell took it and may rewrite the cell.

| Prop | Type | Required | Notes |
| --- | --- | --- | --- |
| `onLayout` | `(event: LayoutEvent) => void` |  | Called with its laid-out size after each change, one render behind. |
| `options` | `readonly ChoiceOption[]` | yes | The choices, each a value and a label. |
| `placeholder` | `string` |  | Shown while the value is empty. |
| `aria-label` | `string` |  | The accessible name, spoken in place of its text, and in the name or description of what contains it. |
| `disabled` | `boolean` |  | Refuses input, shows the disabled style and leaves the Tab order; it stays in accessibility, marked unavailable. A control that must stay reachable to explain itself takes `aria-disabled` instead. |
| `onFocus` | `(event: FocusChangeEvent) => void` |  | Called when it takes focus, from a key, a press or code. `focusVisible` says whether focus shows, as the `focus-visible:` variant: always for an editor, for a control only when a key, switch or assistive tool moved it. |
| `onBlur` | `(event: FocusChangeEvent) => void` |  | Called when focus leaves it; `focusVisible` is how it showed while it was there. |

`defaultValue`: the option a select without `value` or `bind` starts on; it applies once, and a later change does nothing.

## `<video>`

Children: none. At most one of `src` or `sources` (`VIEW_PROP`).

| Prop | Type | Required | Notes |
| --- | --- | --- | --- |
| `onLayout` | `(event: LayoutEvent) => void` |  | Called with its laid-out size after each change, one render behind. |
| `bleed` | `BleedEdge` |  | On a direct child of `<page>`: extend under the safe-area insets to the screen edge, on every side or the named ones. |
| `src` | `string` |  | The video to play; not with `sources`. |
| `sources` | `readonly VideoSource[]` |  | The same video at several qualities; not with `src`. |
| `player` | `Video` |  | The `useVideo()` player it shows, to drive it from code or show it again elsewhere; `ref` stays the element's own handle. |
| `poster` | `string` |  | An image shown until the first frame. |
| `autoPlay` | `boolean` |  | Start playing once it can. |
| `muted` | `boolean` |  | Start muted; read and change it later through the player (`player.muted`, `setMuted`). |
| `loop` | `boolean` |  | Start over at the end. |
| `aria-label` | `string` |  | The accessible name, spoken in place of its text, and in the name or description of what contains it. |
| `onLoadedMetadata` | `(event: LoadedMetadataEvent) => void` |  | Called once per source when its length is known or the player identifies a live stream, and again after `retry()`. Before the first picture, `videoWidth` and `videoHeight` are both 0. |
| `onPlay` | `(event: VideoEvent) => void` |  | Called when playback is asked to start. |
| `onPlaying` | `(event: VideoEvent) => void` |  | Called when frames start moving, after a start or a stall. |
| `onPause` | `(event: VideoPauseEvent) => void` |  | Called when playback pauses, with why. |
| `onWaiting` | `(event: VideoEvent) => void` |  | Called when playback stalls for data. |
| `onSeeked` | `(event: VideoTimeEvent) => void` |  | Called once for each seek the page or the person asked for, when it has landed, with that place. Not for a seek a later one overtook or one that failed, nor when `loop` or `play()` starts an ended video over. |
| `onTimeUpdate` | `(event: VideoTimeEvent) => void` |  | Called as the playback time moves, a few times a second. Also right before each `onSeeked`, and not while a seek is on its way. |
| `onEnded` | `(event: VideoEvent) => void` |  | Called when playback reaches the end, also by a seek; not with `loop`. |
| `onError` | `(event: VideoErrorEvent) => void` |  | Called when the video fails to load or play. |
| `onRateChange` | `(event: RateChangeEvent) => void` |  | Called when the playback speed changes. |
| `onVolumeChange` | `(event: VolumeChangeEvent) => void` |  | Called when the volume or mute changes. |
| `onQualityChange` | `(event: VideoQualityChangeEvent) => void` |  | Called when a new quality is on screen. |
| `onFullscreenChange` | `(event: FullscreenChangeEvent) => void` |  | Called when it enters or leaves full screen. |

`src` plays one file; `sources` offers the same video at several qualities; not both (`VIEW_PROP`). A new `src` or `sources` starts over from the beginning, showing the last frame until the new first one. `autoPlay` and `muted` set how a source starts, as HTML's attributes do, and `loop` follows its prop; pausing, seeking, volume and speed go through the player handle (`useVideo()`), whose fields read the current state. A named player is the advanced case: `player={useVideo()}` on the `<video>` that gives the source makes it the page's player, and another `<video player>` with that player and no source, such as a full-screen one, shows that same player. A component that forwards a source types it with `VideoSourceProps` and spreads it whole.

## `<webview>`

Children: none. Not allowed inside a pressable control (`VIEW_BUTTON`). Moves live with a translation. Under opacity, a mask, a blur, a scale or a rotation it shows a still picture of the page and takes no input until the effect ends. Scaling or rotating it outside entering and leaving fails the build (`VIEW_TRANSFORM`); a scale or rotation applied at run time shows the still picture. Its page's `prefers-color-scheme` follows the View page's appearance, live.

| Prop | Type | Required | Notes |
| --- | --- | --- | --- |
| `onLayout` | `(event: LayoutEvent) => void` |  | Called with its laid-out size after each change, one render behind. |
| `bleed` | `BleedEdge` |  | On a direct child of `<page>`: extend under the safe-area insets to the screen edge, on every side or the named ones. |
| `src` | `string` |  | The page to load. |
| `webView` | `WebView` |  | The `useWebView()` page it shows, so another `<webview>` can take the same live page; `ref` stays the element's own handle. |
| `aria-label` | `string` | yes | The accessible name, spoken in place of its text, and in the name or description of what contains it. |
| `handlesDrags` | `boolean` |  | The web page handles its own drags (a map, a canvas); a drag starting on it never passes to the page. |
| `onFullscreenChange` | `(event: FullscreenChangeEvent) => void` |  | Called when it enters or leaves full screen. |
| `onLoad` | `(event: WebViewLoadEvent) => void` |  | Called when a page has loaded, with its address and title. |
| `onMessage` | `(event: WebViewMessageEvent) => void` |  | Called with what the web page posts through `window.lingxia.postMessage`. |
| `onBlocked` | `(event: WebViewBlockedEvent) => void` |  | Called with a navigation the host canceled: outside the hosts granted to the lxapp, or not https. |
| `onError` | `(event: WebViewErrorEvent) => void` |  | Called when a page fails to load. |

`handlesDrags`: the web page handles its own drags (a map, a canvas); a drag starting on it never passes to the page. Off by default. When the screen takes a drag the page had started, the page gets `pointercancel` and `touchcancel`; on HarmonyOS they are synthetic (`isTrusted` false), and the page's own overflow scrolling, fixed when the finger lands, keeps scrolling.

## `<canvas>`

Children: none. `multiPointer`, `middleButton`, `pointerHold` need `onPointer`: the build refuses them otherwise (`VIEW_PROP`).

| Prop | Type | Required | Notes |
| --- | --- | --- | --- |
| `bleed` | `BleedEdge` |  | On a direct child of `<page>`: extend under the safe-area insets to the screen edge, on every side or the named ones. |
| `onPointer` | `(event: PointerInputEvent) => void` |  | Reports down, move, up, hold, hover, leave and cancel with `pointerId`, `pointerType` and `button`; one pointer at a time unless `multiPointer` is set. A pen that lands cancels every touch on the page, and touches that land while it is down are ignored until they lift; a `multiPointer` element under the pen keeps hearing both. |
| `pointerAxis` | `"x" \| "y" \| "both" \| "none"` |  | The axis the element keeps, for `onPointer` drags and for `onWheel` alike; the other is left to the page's scroll. `none` keeps neither: the element hears down, hold and up. |
| `multiPointer` | `boolean` |  | Reports every pointer on this element through `onPointer`, including a pen and fingers together. Use `pointerId` and `pointerType` to tell them apart. Cannot be combined with `onPinch`. |
| `middleButton` | `boolean` |  | With `onPointer`: the mouse's middle button reports too, as `button: "middle"`. @default false |
| `pointerHold` | `boolean` |  | With `onPointer`: a pointer resting on the element for the system's long-press time sends `hold`; the press under it does not click, and the gesture is the element's on both axes. Cannot be combined with `onContextMenu`. |
| `onPinch` | `(event: PinchEvent) => void` |  | Takes zoom gestures: two or more fingers, a trackpad pinch, Ctrl + wheel, the `+` and `-` keys and a screen reader's zoom actions, all as one `PinchEvent`. A pen never joins a pinch. `scale` is the factor since the previous event. Needs `aria-label`. |
| `onWheel` | `(event: WheelInputEvent) => void` |  | Takes a mouse wheel and a trackpad's two-finger scroll over the element instead of the scroll around it, in px. `undefined` gives the wheel back to the page. |
| `onLayout` | `(event: LayoutEvent) => void` |  | Called with its laid-out size after each change, one render behind. |
| `paint` | `(ctx: CanvasContext, size: CanvasSize) => void` |  | Records the picture: on each render, a resize and a text-size change, once laid out; an identical recording changes nothing. |
| `paintFrame` | `(ctx: CanvasContext, frame: CanvasFrame) => void` |  | Records a whole picture each presented frame while the page is shown and the canvas is on screen; removing it keeps the last frame. |
| `frameRate` | `number` |  | The most frames a second `paintFrame` runs at; default the display's rate. |
| `ref` | `Canvas` |  | The `useElement()` handle this element attaches, for `focus`, `reveal` and `box`; a 2D `<canvas>` takes `useCanvas()` (a `context="webgpu"` one keeps `useElement()`), an `<input>` or `<textarea>` also `useEditor()`, and a `<List>` also `useList()`. One handle per element: a component forwards its caller's with `ref={props.ref ?? own}`. |
| `aria-label` | `string` | yes | The accessible name, spoken in place of its text, and in the name or description of what contains it. |
