# Layout

```tsx
const tiles = ['Calls', 'Data', 'SMS', 'Roaming', 'Top up', 'Bills'];

export function render() {
  return (
    <page className="bg-surface-sunken">
      <scroll className="grow">
        <text className="sticky top-0 px-4 py-2 text-xs font-semibold bg-line">Services</text>
        <view className="grid grid-cols-[repeat(auto-fit,minmax(6rem,1fr))] gap-2 p-4">
          {tiles.map(tile => (
            <view key={tile} className="h-16 items-center justify-center rounded-lg bg-surface">
              <text className="text-sm">{tile}</text>
            </view>
          ))}
        </view>
        <view className="flex-row items-center gap-3 px-4">
          <text className="grow text-sm">Balance</text>
          <text className="text-sm font-semibold tabular-nums">12.40</text>
        </view>
      </scroll>
      <button onClick={() => {}} className="fixed bottom-6 end-6 rounded-full bg-accent-solid text-on-accent-solid px-5 py-3">Top up</button>
    </page>
  );
}
```

Layout is CSS flexbox and CSS Grid, computed natively. There is no block or inline flow: every box is
a flex container unless it is a grid.

## Containers

`<view>` is the one layout container; Tailwind classes choose how it lays out its children.

| Classes | Lays out children |
| --- | --- |
| none | flex column (also `<page>`) |
| `flex-row`, or `flex`/`inline-flex` alone | flex row, as in CSS |
| `grid` | CSS Grid |
| `grid *:col-start-1 *:row-start-1` | every child in one cell, overlapping; place them with `self-*`, `place-self-*` and insets |

`<scroll>` is a flex column that scrolls one axis (see [Lists and scrolling](lists-and-scrolling.md)). An
empty `<view className="grow" />` is a spacer.

`*:` puts grid placement (`col-*`, `row-*`) on every child and nothing else; other classes go on each child.

`justify-self-start` and `justify-self-end` are refused at the moment; use `place-self-*` or
`style={{ justifySelf: 'end' }}`.

`flex-row`/`flex-col` (and their `-reverse` forms) set the direction of a `<view>` or `<page>`.
`flex-wrap`, `items-*`, `justify-*`, `content-*` and `gap-*` behave as in CSS.

## Where native defaults differ from CSS

- Flex items shrink as in CSS, never below their min-content width: a segmented control or a word keeps
  its width and a line too narrow overflows. `min-w-0` lets an item shrink past its content (to truncate);
  a fixed-size box beside long content needs `shrink-0`, as on the web. Images keep their set size.
- `grow` also sets a zero minimum height, so a growing box in a column never pushes past its parent.
  Directly in a vertical `<scroll>` it keeps its content height instead: it fills the viewport, and
  content taller than that scrolls. `shrink min-h-0` bounds it to the viewport.
  `grow` alone means `flex-grow: 1` with an `auto` basis; write `grow basis-0` (or `flex-1`) for equal columns.
- A `<scroll>` or `<List>` directly in `<page>` fills the remaining height unless it has a height, `grow` or a basis.
- A `<button>` is unstyled, as HTML's after Tailwind's preflight: no fill, padding or radius; its text
  inherits the color around it. Editors and toggles carry intrinsic sizes: 12 px padding, a
  44–48 px minimum height, `<textarea>` 120 px height, `<slider>` 120 × 48, `<image>` 64 × 64 and `<vector>`
  24 × 24 until you size them; `self-stretch` makes an image or vector fill the cross axis instead.
- `scale-*` paints only: the box keeps its layout size and scales around its center, so size a miniature
  with `w-*`/`h-*`.
- An item larger than its box, centered or end-aligned (`justify-center`, `items-end`, `self-center`, …),
  overflows past its start edge as in CSS. Inside a `<scroll>` or `<List>` alignment is *safe* instead: content
  that does not fit starts at the top, so it can be scrolled to. Elsewhere, add `-safe` (`justify-center-safe`,
  `items-center-safe`, `self-end-safe`, `content-center-safe`, `place-items-center-safe`, …) where content of
  unknown length must keep its start visible.

## Display

| Utility | Effect |
| --- | --- |
| `flex` | the default |
| `grid` | CSS Grid on any container |
| `hidden` | removed: no layout, paint, hit testing or accessibility |
| `block` | children stack in a stretched column |
| `inline-flex`, `inline-block` | as `flex`/`block`, but the box keeps its content width (`self-start`) |

`inline`, `contents`, `table`, `flow-root` and `list-item` are not supported. `invisible` is not supported;
use `hidden`, or `opacity-0` to keep the space: it draws nothing and costs no layer, but stays
hit-testable and read by assistive technology.

## Grid

`grid-cols-N`, `grid-rows-N`, `col-span-*`, `row-span-*`, `col-start-*`, `grid-flow-*`, `auto-cols-*`,
`auto-rows-*`, `justify-items-*` and `place-*` work as in CSS. Track lists take lengths, `%`, `fr`, `auto`,
`min-content`, `max-content`, `minmax()`, `fit-content()` and `repeat(N | auto-fit | auto-fill, …)`, up to
64 tracks. Named lines, `grid-template-areas`, `subgrid`, masonry and `calc()` in tracks are refused.

```tsx
export function render() {
  return (
    <page className="p-4">
      <view className="grid grid-cols-3 grid-rows-[auto_auto] gap-2">
        <view className="col-span-2 h-12 rounded-lg bg-accent" />
        <view className="row-span-2 rounded-lg bg-danger" />
        <view className="h-12 rounded-lg bg-line" />
        <view className="h-12 rounded-lg bg-line order-first" />
      </view>
    </page>
  );
}
```

`flex-wrap` and `flex-direction` do nothing on a grid and are refused there; grid items wrap into rows on
their own, and `grid-flow-col` fills columns first. `order` changes layout and paint order, not reading or
focus order.

## Positioning

- `relative` (default) offsets a box by its insets without moving its siblings.
- `absolute` takes the box out of flow, positioned against its parent's padding box. Insets are `px` or `%`;
  `inset-auto` and friends are refused. Positioned boxes paint in `z-*` order within their parent.
- `fixed` positions against the root `<page>`: it ignores ancestor scrolling and clipping. Use it for floating
  buttons and toasts.
- `sticky` works only inside a `<scroll>`: the box scrolls normally until it reaches its inset, then holds
  there while its parent is still in view, and paints above its in-flow siblings. Each axis binds to the nearest
  scroll along it: `top` in a sideways table holds against the page's vertical scroll. A sticky box outside a scroll,
  inside a list row, with `%` insets or with a transform fails when the host lays it out (`VIEW_STYLE`)
  and the previous frame stays on screen.
- `static` is not supported; it is the same as the default `relative` without insets.

`overflow-hidden` clips painting and hit testing to the box (and its rounded corners). `overflow-visible`
is the default. `overflow-scroll` is not supported; use `<scroll>`.

## Insets and the keyboard

`<page>` adds the safe-area insets to its padding, and uses the larger of the bottom inset and the
keyboard height for the bottom. Content inside `<page>` therefore never sits under the status bar,
the gesture area or the keyboard. When you need the numbers, `useEnv().insets` and
`useEnv().keyboard.height` are in px, and the page re-renders when they change.
The same holds for `env.viewport` and `env.sizeClass`: lay out from them in the View. Logic's
`page.env.watch` is for Logic that acts on a size change itself; never subscribe there to
pass the size on with `page.update`: the View already has it, and the copy arrives a round trip
later and renders the page again.

`sizeClass` changes 24 px past 600 on either side (compact holds until 624, regular until below
576), so near the edge it can disagree with `min-[600px]:`. Use `sizeClass` for structure and
`min-[…]:` for spacing and type.

`<SizeClassScope value="compact">` gives its subtree another size class: `useEnv().sizeClass` and
`regular:` classes inside it read `value`. A pane narrower than the window, such as the list beside a
detail, lays out as the phone layout it is. A `<dialog>` covers the page, so it reads the page's size
class, not a scope around its opener; a popover is anchored to its opener and keeps the opener's.
`<SizeClassScope value="page">` ends any outer scope: a component that picks a `<dialog>`'s form from
the size class wraps itself in it, since its own body still runs under the opener's scope.

### Bleeding to the screen edge

`bleed` on a direct child of `<page>` runs it under the bars and cutouts to the screen edge: `bleed`
(every side), `bleed="top"`, `"bottom"` or `"horizontal"`. Use it for a map, a cover picture or a video
behind the status bar. Only the first in-flow child can reach the top and the last the bottom, and the
bottom stops at an open keyboard. Its content draws under the bars too, so pad text inside it clear of
`env.insets`. `bleed` deeper in the tree fails with `VIEW_BLEED_PARENT`.

```tsx
export function render() {
  return (
    <page>
      <image bleed="top" src="images/cover.jpg" alt="" className="w-full h-64 object-cover" />
      <view className="p-4 gap-2">
        <text className="text-xl font-semibold">Lisbon</text>
      </view>
    </page>
  );
}
```

The exception is a `<scroll>` or `<List>` that is the page's last child: it runs to the bottom edge,
under the tab bar and the gesture area, so a translucent bar shows the content scrolling beneath it.
The bottom inset becomes its own end padding instead, so its last row still scrolls clear, and a
focused or revealed node stops above it. A keyboard taller than the inset still ends the scroll at
the keyboard.

A `fixed` box measures its insets from the page's safe box, inside the system bars and above the
keyboard: a `fixed bottom-4` box sits 16 px above the bottom inset, or above the keyboard while it is
up, and `fixed inset-0` fills the safe box. Don't add `env.insets` to it. `bleed` on a `fixed` direct child of
`<page>` extends the named edges to the screen.

An `absolute` box measures from its parent's padding box, as in CSS. Under `<page>` that is
the whole page, bars included: `absolute inset-0` there runs under the status bar and the home
indicator, so its top row sits behind the bars. Use `fixed` for a layer that must stay clear of them.

On a page without a nav bar, keep clear of the capsule (the host's ··· and close control):
`env.capsule` is its box in page coordinates (`{ x, y, width, height }`), or `null` when none floats over
the page. Pad a header's top by `capsule.y + capsule.height`, or keep the header's controls out of the box.

## Sizes and units

Every length is in `px`, as in CSS: a unit independent of screen density, drawn at the device's
scale (a point on iOS, a dp on Android), so a 44 px button is the same size on every phone. Style
numbers, `box`, `env` sizes and event coordinates are all px.

| Unit | Meaning |
| --- | --- |
| number, `px` | px (`w-12` = 48) |
| `rem` | 16 px, resolved at build time |
| `%` | of the parent's content box |
| `vw`, `vh` | of the page's safe box (inside the system bars, above the keyboard); `dvh`, `svh`, `lvh` (and `dvw`…) are the same as `vh` (`vw`) |
| `ch` | only in `max-w-[Nch]`: N advances of "0" in the box's font |
| `em` | only in `tracking-*` (letter spacing) |

`w-fit`, `w-min`, `w-max` (and `h-*`, `min-w-*`, `min-h-*`, `max-w-*`, `max-h-*`) are the CSS sizing keywords; `h-auto` keeps an intrinsic height
under `min-h-*`/`max-h-*`. `aspect-*` derives the free axis from the other. `calc()` is folded at build
time when its operands share a unit; `w-[calc(100%-2rem)]` mixes units and is refused (use padding or
`grow`).

Text follows the system font size. Prefer `min-h-*` over fixed heights for boxes that hold text.

## Reading a laid-out size

`const el = useElement()` and `<view ref={el}>` give the element's content size (inside its padding
and border, in px) as `el.box`: `null` until the first layout, then `{ width, height }`. Read in
render it subscribes, so the component re-renders one frame behind each change; read in a handler it
is the latest size and renders nothing. `onLayout={({ width, height }) => …}` is the same report as a
callback. Both work on every element with a box; in a Node test, `screen.layout(node, { width, height })`
delivers a size.
