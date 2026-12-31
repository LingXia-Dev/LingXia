# Layout

Layout works as flexbox and grid do in CSS. If you have used Tailwind, you know most of this chapter
already.

```tsx
const tiles = ['Calls', 'Data', 'SMS', 'Roaming', 'Top up', 'Bills'];

export function render() {
  return (
    <page className="bg-surface-sunken">
      <scroll className="grow">
        <text className="sticky top-0 px-4 py-2 text-xs font-semibold bg-line">
          Services
        </text>
        <view className="grid grid-cols-[repeat(auto-fit,minmax(6rem,1fr))] gap-2
          p-4">
          {tiles.map(tile => (
            <view
              key={tile}
              className="h-16 items-center justify-center rounded-lg bg-surface"
            >
              <text className="text-sm">{tile}</text>
            </view>
          ))}
        </view>
        <view className="flex-row items-center gap-3 px-4">
          <text className="grow text-sm">Balance</text>
          <text className="text-sm font-semibold tabular-nums">12.40</text>
        </view>
      </scroll>
      <button
        onClick={() => {}}
        className="fixed bottom-6 end-6 rounded-full bg-accent-solid
          text-on-accent-solid px-5 py-3"
      >
        Top up
      </button>
    </page>
  );
}
```

## Rows, columns and grids

`<view>` is the only box you need. Its classes decide how it arranges what is inside:

| Classes | Arranges children |
| --- | --- |
| none | in a column (`<page>` too) |
| `flex-row`, or `flex` / `inline-flex` | in a row |
| `grid` | in a grid |
| `grid *:col-start-1 *:row-start-1` | on top of each other, in one cell |

`gap-*`, `items-*`, `justify-*`, `content-*` and `flex-wrap` do what they do in CSS. An empty
`<view className="grow" />` pushes its neighbors apart.

To make children equal in width, give each `flex-1`. `grow` alone shares out only what is left over.

### Grids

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

Use `repeat(auto-fit, minmax(6rem, 1fr))`, as in the first example, to fit as many columns as there is
room for. `grid-cols-N`, `grid-rows-N`, `col-span-*`, `row-span-*`, `col-start-*`, `auto-cols-*`,
`auto-rows-*`, `justify-items-*` and `place-*` work as in CSS.

## When text does not fit

Text in a row wraps, but its box never gets narrower than its longest word. With `truncate` the whole line
counts as one word, so it pushes past the edge. Two classes solve almost every case:

- `min-w-0` on the text lets it get narrower, so that it can be cut off.
- `shrink-0` on the icon or picture beside it keeps that at its size.

People can make their system text larger. Give a box with text `min-h-*`, not a fixed height.

## Put something on top or in place

| Class | Use it for |
| --- | --- |
| `absolute` | Something placed inside its parent, such as a badge on a picture |
| `fixed` | Something that stays while the page scrolls, such as a floating button or a toast |
| `sticky` | A heading that stops at the top while its section scrolls by; only inside a `<scroll>` |

A `fixed` box already keeps clear of the bars and of the keyboard, so `fixed bottom-4` needs no extra
padding. `overflow-hidden` cuts off what sticks out of the box, following its rounded corners.

## Insets and the keyboard

`<page>` adds padding for the status bar, the gesture area and the keyboard, so you rarely think about
them. If you need the numbers, read `useEnv().insets` and `useEnv().keyboard.height`; the page follows
when they change.

A `<scroll>` or `<List>` that is last on the page runs to the very bottom, so its content slides under
a translucent tab bar. Its last row still scrolls clear of the bar.

### Bleeding to the screen edge

For a cover picture or a map behind the status bar, put `bleed` on a direct child of `<page>`:

```tsx
export function render() {
  return (
    <page>
      <image
        bleed="top"
        src="images/cover.jpg"
        alt=""
        className="w-full h-64 object-cover"
      />
      <view className="p-4 gap-2">
        <text className="text-xl font-semibold">Lisbon</text>
      </view>
    </page>
  );
}
```

`bleed` alone means every side; `bleed="top"`, `"bottom"` and `"horizontal"` choose. What is inside goes under the bars too,
so keep text clear of them with `env.insets`.

### The capsule

A page without a navigation bar shares its top corner with the capsule, the small `···` and close
control. `env.capsule` is its box on the page, `{ x, y, width, height }`, or `null`. Keep your own
buttons out of it, or start your header below `capsule.y + capsule.height`.

## Phone and desktop

`useEnv().sizeClass` is `compact` under 600 px and `regular` above, measured on the room your lxapp has,
not on the screen. The class prefix `regular:` does the same in a class.

Use the size class to change the structure, and `min-[…px]:` to adjust spacing and type.

## Sizes and units

Everything is in `px`, as in CSS. A 44 px button is about the same size on every phone.

| Unit | Meaning |
| --- | --- |
| number, `px` | px (`w-12` = 48) |
| `rem` | 16 px |
| `%` | of the parent's content box |
| `vw`, `vh` | of the page inside the bars and above the keyboard; `dvh`, `svh`, `lvh` are the same |
| `ch` | widths only: N widths of "0" in the box's font |
| `em` | of the element's own font size; in `text-*`, of the parent's |

`w-fit`, `w-min`, `w-max`, `h-auto` and `aspect-*` work as in CSS.

## Reading a laid-out size

When code needs to know how large something came out, such as a chart that draws itself:

- `const el = useElement()` and `<view ref={el}>`, then `el.box` is `{ width, height }`, or `null` before
  the first layout. It is the size inside padding and border.
- `onLayout={({ width, height }) => …}` tells you the same on every change.

If `render` reads `el.box`, the component runs again one frame after each change. In a handler you get
the latest size and nothing runs again. In a Node test, `screen.layout(node, { width, height })`
supplies one.

## Details

### Different from CSS

- There is no inline or block flow: every box is a flex container or a grid.
- `grow` in a column also allows the box to become as small as needed, so it does not push past its
  parent. Directly in a vertical `<scroll>` it fills the view and keeps the height of its content, which
  then scrolls; `shrink min-h-0` limits it to the view.
- A `<scroll>` or `<List>` directly in `<page>` fills the height that is left, unless it has a height,
  `grow` or a basis.
- A `<button>` has no look of its own: no fill, padding or corners, and its text takes the color
  around it.
- Some elements have a size until you give one: editors and toggles are 44–48 px high with 12 px of
  padding, a `<textarea>` is 120 px high, a `<slider>` 120 × 48 and a `<vector>`
  24 × 24. `self-stretch` lets an image or vector fill the other direction.
- `scale-*` changes only the drawing. For a smaller box use `w-*` and `h-*`.
- Content larger than its box, centered or aligned to the end, sticks out at the start, as in CSS.
  Inside a `<scroll>` or `<List>` it begins at the top instead, so that people can reach it. Elsewhere,
  add `-safe` for the same: `justify-center-safe`, `items-center-safe`, `self-end-safe`,
  `content-center-safe`, `place-items-center-safe`.

### Display

| Class | Effect |
| --- | --- |
| `flex` | children in a row; without it, a column |
| `grid` | a grid |
| `hidden` | gone: not laid out, drawn, pressed or read |
| `block` | children in a stretched column |
| `inline-flex`, `inline-block` | like `flex` and `block`, as wide as the content |
| `contents` | no box of its own, on a `<view>` that has only text styles |

`opacity-0` keeps the space, but the box can still be pressed and is still read aloud.

### Not supported

| Instead of | Use |
| --- | --- |
| `invisible` | `hidden`, or `opacity-0` to keep the space |
| `overflow-scroll` | `<scroll>` |
| `static` | nothing: the default `relative` is the same |
| `w-[calc(100%-2rem)]`, and other mixed units | padding or `grow`; `calc()` works when the units match |
| `inset-auto` | leave the inset out |
| `inline`, `table`, `flow-root`, `list-item` | a `<view>` with flex or grid |

In a grid, named lines, `grid-template-areas`, `subgrid`, masonry and `calc()` are refused. Tracks take
lengths, `%`, `fr`, `auto`, `min-content`, `max-content`, `minmax()`, `fit-content()` and `repeat()`, up
to 64. `flex-wrap` and `flex-direction` are refused on a grid: items wrap by themselves, and
`grid-flow-col` fills columns first.

`*:` puts grid placement (`col-*`, `row-*`) on every child, and nothing else. `order` changes what is
drawn where, not the order in which it is read or focused.

### Positioning rules

- `relative` insets move a box without moving its siblings.
- `absolute` measures from the padding box of its parent, in `px` or `%`. Directly under `<page>` that
  is the whole page, so `absolute inset-0` runs under the bars; use `fixed` to stay clear of them.
- Placed boxes are drawn in `z-*` order within their parent.
- `fixed` ignores the scrolling and clipping of what is around it. Do not add `env.insets` to it.
  With `bleed`, a `fixed` direct child of `<page>` runs to the edges you name.
- `sticky` holds while its parent is in view, above its siblings, and follows the nearest scroll in each
  direction: `top` in a table that scrolls sideways holds against the page. Outside a scroll, in a list
  row, with `%` insets or with a transform it fails with `VIEW_STYLE`, and the last good picture stays.

### Bleed rules

- Only the first child can reach the top and only the last the bottom. The bottom stops at an open
  keyboard.
- Deeper than a direct child of `<page>`, `bleed` fails with `VIEW_BLEED_PARENT`.
- In the last `<scroll>` or `<List>`, something you focus or reveal stops above the bottom bar. A
  keyboard that is taller than the bar ends the scroll at the keyboard.

### Size class rules

- The size becomes `regular` at 600 and stays so until the width falls below 576. Between the two it can
  therefore disagree with `min-[600px]:`.
- `<SizeClassScope value="compact">` gives everything inside it another size, for a pane narrower than
  the window. A `<dialog>` covers the page and reads the page's size; a popover keeps that of its opener.
  `<SizeClassScope value="page">` returns to the page's size, for a component that picks the form of its
  dialog.
- Read sizes in the View. Do not send them from Logic with `page.update`: that arrives late and renders
  the page a second time. `page.env.watch` is for Logic that acts on a change itself.
