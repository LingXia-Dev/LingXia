# Styling

You style with Tailwind classes in `className`. If you know Tailwind, most of what you know works here.
What is different: colors come from a theme that already has a dark side, and a class that cannot be drawn
is an error when you build, not a surprise on the phone.

This page uses a corner size of its own. It is a *token*, defined in a small stylesheet, `theme.css`:

```css
@theme {
  --radius-card: 14px;
}
```

The page imports that file and uses `rounded-card` like any other class:

```tsx
import { useLocal } from '@lingxia/view';
import './theme.css';

const tone = {
  neutral: 'bg-surface-raised text-text',
  accent: 'bg-accent-solid text-on-accent-solid',
} as const;

export function render() {
  const selected = useLocal<'neutral' | 'accent'>('neutral');
  return (
    <page className="p-4 gap-3">
      <view className={`rounded-card p-4 gap-1 shadow-md ${tone[selected.value]}`}>
        <text className="text-lg font-semibold">Plan</text>
        <text className="text-sm opacity-80">Renews monthly</text>
      </view>
      <button
        onClick={() =>
          selected.set(selected.value === 'neutral' ? 'accent' : 'neutral')
        }
        className="rounded-full border border-accent p-3 text-accent
          active:bg-accent/10 md:self-start"
      >
        Switch tone
      </button>
      <view className="h-1 rounded-sm bg-linear-to-r from-accent to-chart-4" />
    </page>
  );
}
```

## Write whole class names

The build finds classes by reading your code, so it must see each name complete. This does not work:

```tsx error VIEW_CLASS
import { useLocal } from '@lingxia/view';

export function render() {
  const size = useLocal(4);
  return <page className={`p-${size.value}`} />;
}
```

Choose between complete names instead: `size.value === 4 ? 'p-4' : 'p-8'`.

To join classes, use `cx` from `@lingxia/view`. It works as `clsx` does:

```ts
cx('p-4', on && 'font-bold', { 'opacity-50': off })
```

When two classes set the same thing, the later one wins. A component can therefore let its caller
override it: `cx('rounded-md px-4', className)`.

## Colors

Use names that say what a color is for. Each has a light and a dark value, so you write no `dark:` for
them:

| For | Classes |
| --- | --- |
| Text | `text-text`, `text-muted`, `text-faint` |
| A card on the page | `bg-surface border border-line` |
| Something lifted, something floating | `bg-surface-raised`, `bg-surface-overlay` |
| The main button | `bg-accent-solid text-on-accent-solid` |
| A small filled label | `bg-accent text-on-accent` |
| Errors | `text-danger`, `bg-danger-soft` |

These names are called *roles*. Add an opacity as usual: `bg-text/8`. The full list is in
[styles](../reference/styles.md#color-roles). Leave the background of `<page>` out; the theme gives it one.

A fixed color such as `bg-white` or `#1d4ed8` also works. It stays the same in dark mode, so pair it:
`bg-white dark:bg-gray-900`. On a role, `dark:` is refused:

```tsx error VIEW_COLOR
export function render() {
  return (
    <page className="bg-surface dark:bg-surface-sunken">
      <text className="text-[#12345]">Neither builds</text>
    </page>
  );
}
```

The accent color and the rest come from `theme.json`; one line is enough. You can also add a color of your
own, such as `brand-band`, and use it as `bg-brand-band text-on-brand-band`. See [Theme](theme.md).

## The `style` prop

Use `style` for a value you only know while rendering, such as a width that follows data. For a fixed
value use a class; the build reminds you (`VIEW_STYLE_STATIC`).

```jsx
<view style={{ width: `${percent}%` }} />
```

Names are CSS names in camelCase. Numbers are px. `style` wins over classes.

## Light, dark, size and state

Put a prefix before a class to use it only sometimes:

| Prefix | When |
| --- | --- |
| `dark:` | dark mode; for fixed colors and things that are not colors |
| `sm:`, `md:`, `lg:`, `xl:`, `min-[…]:`, `max-*:` | the page is at least (or at most) this wide: 640, 768, 1024, 1280 px |
| `rtl:`, `ltr:` | the direction of the text here ([RTL and i18n](rtl-and-i18n.md)) |
| `active:` | it is pressed: `<button>`, `<checkbox>`, `<switch>`, `<slider>`, `<link>` |
| `hover:` | a mouse is over it (`env.pointer` is `fine`) |
| `focus:` | a focused `<input>`, `<textarea>` or `<select>` |
| `focus-visible:` | a focused editor, or a control reached by key, switch or assistive input; replaces the default ring |
| `disabled:` | it has `disabled` |
| `placeholder:` | an editor's placeholder; `text-*` color only |
| `motion-reduce:`, `motion-safe:` | the person asked for less motion, or did not |
| `first:` `last:` `only:` `odd:` `even:` `empty:` | its place among its siblings; `empty:` has no children |
| `data-active:`, `data-[state=open]:` | its own `data-*` prop |
| `has-checked:`, `has-disabled:` | something inside is checked or disabled |
| `focus-within:`, `has-focus:` | it or something inside has focus |
| `group-active:` | the control around it, marked `group`, is pressed |

Prefixes for a press, a pointer or focus, and `has-*`, change only colors, opacity, shadow and transforms, not
size or spacing. The others can change anything, except `placeholder:`, which takes only a text color. For the
rest, decide in TypeScript and choose the class.

## Move, turn and scale

```tsx
export function render() {
  return (
    <page className="p-4">
      <view className="relative w-16 h-10 rounded-lg bg-line">
        <view className="absolute top-0 right-0 w-4 h-4 rounded-full bg-danger
          translate-x-1/2 -translate-y-1/2" />
      </view>
      <button
        onClick={() => {}}
        className="self-start rounded-xl bg-accent-solid p-3 text-on-accent-solid
          active:scale-95 active:opacity-90"
      >
        Press
      </button>
    </page>
  );
}
```

These change only the drawing. Siblings stay where they were, and taps land where the element is drawn.

- `translate-*` moves, in px or `%` of the box.
- `rotate-*` and `scale-*` turn and scale around the center, or around `origin-*`.

## Glass

To let the content behind a floating bar or button shine through, add `glass-regular` and no background. See
[Glass](glass.md).

## Cursor

For a mouse or pen: `cursor-default`, `cursor-pointer`, `cursor-text`, `cursor-grab`, `cursor-grabbing`,
`cursor-crosshair`, `cursor-col-resize`, `cursor-row-resize` and `cursor-auto`.

```tsx
export function render() {
  return (
    <page>
      <view
        className="h-40 cursor-grab active:cursor-grabbing bg-surface"
        onPointer={() => {}}
      />
    </page>
  );
}
```

You rarely need one. Text fields and selectable text show the text beam, links the hand, and buttons keep
the arrow, as desktop apps do.

## Themes and tokens

A page may import one stylesheet of its own, as in the first example. Tokens that every page should have go
in the lxapp's stylesheet, `theme/index.css`, which needs no import. Both hold only tokens:

- `@theme { … }` and `@theme inline { … }` define Tailwind tokens: `--radius-*`, `--text-*`, `--shadow-*`
  and so on.
- `:root { … }` and `[data-theme='light' | 'dark'] { … }` define custom properties.
- `@utility name { … }` makes a class of your own from plain declarations.
- `@font-face` adds a font ([text](text.md#fonts)).

Selectors, rules and `@apply` are refused (`VIEW_CSS`).

## Details

### Each element renders its own styles

An element accepts only the styles it draws. Anything else fails, rather than doing nothing:

```tsx error VIEW_CLASS_ELEMENT
export function render() {
  return <page><text className="gap-2">Text has no gap</text></page>;
}
```

```tsx error VIEW_STYLE
export function render() {
  return (
    <page>
      <text style={{ alignItems: 'center' }}>Text is not a flex container</text>
    </page>
  );
}
```

[Styles](../reference/styles.md) lists what each element takes. `<span>` and `<link>` take only text color
and type.

### Refused, and why

Tailwind classes that cannot be drawn as CSS would draw them fail with `VIEW_CLASS_UNSUPPORTED`:

- Filters other than `blur-*`, such as `brightness-*` and `drop-shadow-*`. `backdrop-blur-*` and
  `backdrop-saturate-*` work.
- Inset shadows, outlines, `text-shadow-*`, radial and conic masks, blend modes.
- Skew and 3D transforms: `skew-*`, `rotate-x-*`, `perspective-*`, `translate-z-*`, `scale-z-*`.
- A color or style for one edge of a border, such as `border-t-red-500`. A border has one color and style.
- Other cursors, such as `cursor-wait`, `cursor-move` and diagonals. For `cursor-ew-resize` use
  `cursor-col-resize`.
- Floats, columns, tables, `visibility`, `static`, scroll margins and `snap-proximity`: every snap is
  mandatory ([Lists and scrolling](lists-and-scrolling.md)).
- Transitions of padding, margin, gap or font size. Size animates with `transition-size` and position with
  `transition-layout` ([Motion](motion.md)).

```tsx error VIEW_CLASS_UNSUPPORTED
export function render() {
  return <page><view className="h-10 sepia bg-line" /></page>;
}
```

A name that is no Tailwind class is `VIEW_CLASS_UNKNOWN`. The message names the nearest one that works:

```tsx error VIEW_CLASS_UNKNOWN
export function render() {
  return <page><view className="flex-center" /></page>;
}
```

[Utilities](../reference/utilities.md) lists every class as supported or refused.

### How classes are read and resolved

- The build reads string literals, both sides of a condition, `&&`, `||`, `??`, `const` aliases, object maps
  (imported ones too), whole words in template literals and the arguments of `cx`. It does not run your
  code. The Tailwind compiler runs then, and no CSS runs on the device.
- It warns (`VIEW_CLASS`) where a name is put together at run time. With
  `"lingxia": { "strictClasses": true }` in `package.json` it also warns where it cannot follow a class name
  to its text.
- "The later one wins" holds under the same prefixes. Between prefixes, Tailwind's order holds: `md:p-8`
  beats a later `p-2` once the page is that wide.
- `disabled:` may change anything, size and spacing too. The element's other classes stay. `active:cursor-*` works on any element that holds a press or a drag.
- State prefixes may change color, background color and image, opacity, border color, shadow, placeholder
  color and static transforms (`VIEW_CLASS_ELEMENT` otherwise). A `data-*` prefix may change anything. The
  change is immediate unless a `transition-*` class animates it.
- A `data-*` prefix matches a string, a number or `true`.
- Refused prefixes: other `group-*`, `peer-*`, other `has-[…]` and `has-*` joined with another state,
  `aria-*`, `checked:`, `nth-*`, `before:`, `after:` and container queries (`@md:`). The full list is in
  [variants](../reference/variants.md).

### Colors in full

- Every place that takes a color takes the same ones: any CSS Color 4 or 5 color (`#f00`, `rgb()`, `hsl()`,
  `oklch()`, `color()`, a name, `transparent`), `light-dark(a, b)`, `color-mix()`, `currentColor` (not in
  gradient stops), a role (`surface`, `accent/12`, `role(accent)`), your own color (`app.brand-band/40`) and
  the CSS system colors, which are roles (`Canvas` is `canvas`). Relative colors, `rgb(from …)`, are
  refused.
- A wrong color that the build can see fails it (`VIEW_COLOR`). One made at run time is dropped and the rest
  of the style stays; development rings the element and logs it once, which fails an `lxdev test` that does
  not expect it. A release build only logs.
- `accent-solid` and `danger-solid` are for filled controls that are pressed or switched: buttons, checked
  marks, switch tracks, a selected day. In dark mode they are deeper than `accent` and `danger`, which are
  for text, icons, rings and filled labels.
- On `surface-overlay`, `surface` and `surface-raised` have the same color as the ground, so give what lies there a
  `border border-line`. A page shown as a float, sheet or drawer has `surface-overlay` as its floor, unless
  it covers the whole window; any other page has `canvas`. A background you give the page is used as it is.
- `chart-1` to `chart-8` stand out at least 3:1 on `canvas`, `surface` and `surface-overlay`. Those a theme
  derives also stay apart for people who confuse red and green, except in light high contrast, where two can
  look alike. Always label a series or dash its line too. If a theme writes them itself, a `<text>` in such
  a color takes a readable step of it.
- When the system asks for more contrast (`env.highContrast`), roles use the theme's high-contrast colors.
- `shadow-*` takes the `shadow` role, so a theme can tint shadows. A black layer in a shadow token does the
  same; `--alpha(var(--color-shadow) / 10%)` says so openly. Other colors in a layer stay.
- Your own color works in every form: `border-brand-band/40`, `from-brand-band`, and `app.brand-band` in
  `style`. Text on a gradient that contains one uses the pair of one of its stops, and is checked against
  every stop in each look.

### Gradient text, masks and blur

- `bg-clip-text text-transparent bg-linear-to-r from-accent to-danger` on a `<text>` fills the letters with
  the background. Each such text costs two layers.
- `mask-t-from-*`, `mask-b-to-*`, `-l-`, `-r-` and `mask-[linear-gradient(to_bottom,transparent_0,#000_1rem)]`
  fade an element and what is in it toward an edge. Several edges combine. It costs a layer, and one more
  per edge.
- `blur-*` and `[filter:blur(…)]` blur an element and what is in it, up to 64px, past its box. That makes a soft
  halo: `absolute inset-0 rounded-full bg-accent/30 blur-xl`. A frame draws at most 8 (`blurLayers`); more
  are drawn sharp.

### Values in `style`

- Strings carry a unit: `'50%'`, `'100vw'`, `'24px'` for a line height, `'0.05em'` for letter spacing.
- In one object, `paddingTop` beats `padding` whatever their order. Between classes and `style`, a later
  short form resets earlier long ones, as in CSS.
- `backgroundImage` takes `{ kind, stops, … }` (linear, radial or conic), `boxShadow` a list of
  `{ offsetX, offsetY, blur, spread, color }`, `translate` and `scale` a number or a pair, `rotate` degrees,
  `transformOrigin` a pair of fractions of the box, and `font` the CSS short form
  ([text](text.md#fonts)).

### Arbitrary values

`w-[72px]`, `text-[13px]`, `grid-cols-[1fr_auto]`, `bg-(--brand-image)` and `bg-text/50` work wherever the
class works. `calc()`, `min()` and `max()` work when their units match. `env(safe-area-inset-*)` is 0,
because `<page>` already pads by the insets: `pb-[max(1.5rem,env(safe-area-inset-bottom))]` is 24 px on top of that. `url()` backgrounds, `!important` and
a `var()` that cannot be resolved are refused.

### Scale steps

These classes name a step of the theme. The device looks the step up, so a new theme changes the page
without a new build:

| Steps | Classes | Follow the theme in |
| --- | --- | --- |
| type | `text-xs` to `text-4xl` (each sets size and line height) | font size, line height, letter spacing |
| radius | `rounded`, `rounded-sm` to `rounded-3xl`, and corner forms | corners |
| spacing | `p-*`, `m-*` (negative too), `gap-*`, `inset-*`, `top-*`…, `w-*`, `h-*`, `size-*`, `min-*`, `max-*`, `basis-*`, `leading-<n>` | padding, margins, gaps, insets, sizes, flex basis, line height |
| motion | `duration-fast\|base\|slow`, `ease-standard\|enter\|exit` | transitions |

- Translations, border widths, shadows, rings, mask edges and slider parts use the default theme's step,
  fixed when you build.
- `calc(var(--spacing) * 4 + 1px)` remains a step. Adding two steps, multiplying or dividing by one, or
  `min()` and `max()` over one fail with `VIEW_SCALE`.
- Literal values (`p-[13px]`, `text-[15px]`, `style`) and your own tokens do not follow the theme.
- A `text-*` step has a fixed line height. A child with a larger literal size inherits it, so give that child
  its own `leading-*`.
- A token that redefines a step (`--radius-xl`, `--text-sm`, `--spacing`) is ignored; choose a new name. The
  default values are the default theme's: `text-sm` is 13/18 and `rounded-lg` 10.
- `size-[1em]` makes an icon as large as its own font size, and grows with the system text size up to 1.5
  times.

### Stylesheet rules

- Importing `theme/index.css` in a page fails with `VIEW_CSS`. It may `@import` token files by relative path,
  such as `../.lingxia/theme/tokens.css`, which the build writes from `theme.json` so that your editor
  can complete names.
- A page may import one stylesheet of its own. It applies after the shared one.
- A color token cannot override a role. A token that differs between the light and the dark block follows
  the appearance.
- In `@utility`, `background: <gradient> [<position> / <size>], <color>` and `border: 1px solid <color>`
  work; the gradient's position and size are percentages. Nested rules are refused. An empty
  `@utility name {}` makes a class that sets nothing here, for one that only matters on the web.
- A font stack becomes its declared font, or the generic one of a system stack (`system-ui, …, sans-serif`,
  `ui-serif, …, serif`).
- A component package can ship scale tokens: `"lingxia": { "tokens": "./tokens.css" }` in its `package.json`
  names a file of `@theme` and `@utility` blocks. It applies below the app's own, so the app can override
  it. Colors and fonts stay the app's. Two packages that give one token different values fail the build.

### Transform and cursor rules

- Editors, scrolls and sliders may be moved, but not rotated or scaled.
- A cursor is inherited: a card's `cursor-pointer` covers what is in it. Something disabled shows the arrow,
  and a `reorderHandle` an open hand.
- During a press or drag the cursor stays that of the element, or its `active:cursor-*`. A lifted row or a
  moving `drag` element shows `grabbing`. Touch shows none, and a `<webview>` shows the web page's own. An
  older app host shows the arrow.

