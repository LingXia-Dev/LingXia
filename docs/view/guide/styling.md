# Styling

Tailwind classes in `className` are the styling dialect. `style` is for values computed at render time;
a `style` object whose every value is fixed builds with a `VIEW_STYLE_STATIC` warning.

```css
@theme {
  --radius-card: 14px;
}
```

```tsx
import { useLocal } from '@lingxia/view';
import './theme.css';

const tone = { neutral: 'bg-surface-raised text-text', accent: 'bg-accent-solid text-on-accent-solid' } as const;

export function render() {
  const selected = useLocal<'neutral' | 'accent'>('neutral');
  return (
    <page className="p-4 gap-3">
      <view className={`rounded-card p-4 gap-1 shadow-md ${tone[selected.value]}`}>
        <text className="text-lg font-semibold">Plan</text>
        <text className="text-sm opacity-80">Renews monthly</text>
      </view>
      <button
        onClick={() => selected.set(selected.value === 'neutral' ? 'accent' : 'neutral')}
        className="rounded-full border border-accent p-3 text-accent active:bg-accent/10 md:self-start"
      >
        Switch tone
      </button>
      <view style={{ height: 4, borderRadius: 2, backgroundImage: { kind: 'linear', direction: 'right', stops: [{ offset: 0, color: 'accent' }, { offset: 1, color: 'chart-4' }] } }} />
    </page>
  );
}
```

Style with Tailwind utilities in `className`, or with CSS-named properties in `style`. The official
Tailwind compiler runs at build time; each utility is lowered to native style or refused. Nothing
CSS-related runs on the device.

## Utilities

Write complete utility names as string literals. The build reads class names from literals, both
branches of conditionals, `&&`/`||`/`??`, `const` aliases, object maps (also imported ones), the
whole words of template literals, and the arguments of `cx` from `@lingxia/view`, without running your
code. `cx('p-4', on && 'font-bold', { 'opacity-50': off })` joins class text as `clsx` does. A name
assembled at runtime is not compiled and fails when it renders:

```tsx error VIEW_CLASS
import { useLocal } from '@lingxia/view';

export function render() {
  const size = useLocal(4);
  return <page className={`p-${size.value}`} />;
}
```

Choose between complete names instead: `size.value === 4 ? 'p-4' : 'p-8'`.
The build warns (`VIEW_CLASS`) where a className is assembled at run time; `"lingxia": { "strictClasses": true }`
in the app's `package.json` also warns wherever it cannot follow a className to literals.

When two classes set the same property under the same variants, the one written later wins, as with
tailwind-merge, so a caller's `className` overrides a component's: `cx('rounded-md px-4', 'rounded-full')`
is round. Classes under different variants keep Tailwind's order (`md:p-8` beats a later `p-2` at `md`). Every utility
the default theme defines is listed in [utilities](../reference/utilities.md) as supported or refused.

## Colors

Every slot that takes a color (a class, a `style` value, a shadow, a gradient stop, a vector
paint, a canvas `fillStyle`, a theme color) takes one grammar: any CSS Color 4/5
color (`#f00`, `rgb()`, `hsl()`, `oklch()`, `color()`, a named color, `transparent`),
`light-dark(a, b)`, `color-mix()`, `currentColor` outside gradient stops, plus a theme role
(`surface`, `accent/12`, `role(accent)`), an app color (`app.brand-band/40`) and the CSS system
colors, which are roles (`Canvas` is `canvas`). A fixed color is the same in both appearances; a
role follows the theme, and `color-mix()` over roles is mixed again whenever the palette changes.
Relative color syntax (`rgb(from …)`) is valid CSS that the View does not take.

A color the build can see that the grammar refuses fails it with `VIEW_COLOR`. A color computed at
run time that it refuses is dropped, as the web drops it: the rest of the style stays, the node is
ringed in development, and the error is logged once, which fails an `lxdev test` that does not
expect it. A release build only logs.

Prefer roles: `bg-surface`, `text-muted`, `border-line`,
`bg-accent-solid text-on-accent-solid`, with opacity modifiers (`bg-text/8`). A filled control that is
pressed or switched (a primary or destructive button, a checked mark, a switch track, a selected day, a
stepper, a floating button) takes `accent-solid` or `danger-solid`: in dark they are a deeper fill than
`accent` and `danger`, which stay for text, icons, rings and filled labels such as a badge (`bg-accent text-on-accent`). The theme resolves roles per
appearance, so `dark:` on a role fails with `VIEW_COLOR`; on a fixed color (`bg-white dark:bg-gray-900`)
it picks one per appearance. The roles are listed in [styles](../reference/styles.md#color-roles).

Grounds go from the floor up. Leave the background of a `<page>` out: its floor is `canvas`, and what
lies on it is `bg-surface border border-line`. `bg-surface-raised` is lifted, `bg-surface-overlay` floats over the
page. On `surface-overlay`, `surface` and `surface-raised` have its color, so give what lies there a
`border border-line`. It is the floor of a page shown as a float, sheet or drawer, unless the page covers the
whole window. A background the page writes itself is taken as written.

`chart-1` to `chart-8` are at least 3:1 on `canvas`, `surface` and `surface-overlay`, and the ones a theme
derives stay apart for red- and green-blind readers, except in light high contrast, where two of them can
look alike. Color alone is never enough: label the series, or dash its line. A theme that writes them
chooses them for marks: a `<text>` in a series color takes a step of it that reads, by itself.

On `<text>`, `bg-clip-text` draws its background (color or gradient) through the glyphs instead of
behind the box: `bg-clip-text text-transparent bg-linear-to-r from-accent to-danger`. Each such text costs
two layers.

`mask-t-from-*`, `mask-b-to-*` (and `-l-`, `-r-`) fade an element and everything inside it toward an
edge, as does a `mask-[linear-gradient(to_bottom,transparent_0,#000_1rem)]` to a side; several edges
intersect. Radial and conic masks are refused. A masked element draws in its own layer, plus one per
edge.

`blur-*` and `[filter:blur(…)]` blur an element and its subtree, up to 64px, so a soft halo can sit
behind a control: `absolute inset-0 rounded-full bg-accent/30 blur-xl`. The blur spreads past the box.
Other filter functions (`brightness-*`, `grayscale` …) are refused. A frame draws at most 8 blurred
elements (`blurLayers`); past that they draw sharp.

The system's increased-contrast setting (`env.highContrast`) resolves the theme's high-contrast palette.
`shadow-*` elevation layers take the `shadow` role at their alpha, so a theme can tint shadows.
A black layer in a shadow token does the same; write `--alpha(var(--color-shadow) / 10%)` to say so explicitly.
Any other literal color in a layer stays as written.

The colors, corners, text sizes and timings come from the lxapp's `theme.json`, or the host's theme where it has none;
one line is enough. [Theme](theme.md) describes the file.

A color of your own in it (`"brand-band": { "light": "#1d4ed8", "use": "fill" }`) becomes role-shaped classes
(`bg-brand-band`, `text-on-brand-band`, `border-brand-band/40`, `from-brand-band`) and `app.<name>` in `style` values.
Text on a gradient that has one among its stops names a stop's pair and is measured against every stop in each look.

```tsx error VIEW_COLOR
export function render() {
  return <page className="bg-surface dark:bg-surface-sunken"><text className="text-[#12345]">Neither builds</text></page>;
}
```

## Glass on floating controls

Glass separates navigation and actions from the content scrolling behind them. Keep reading
surfaces, lists, forms and ordinary cards solid.

What the framework opens and fills is glass without asking, as the system's is: menus, pickers, action sheets
and alerts, both Liuli's and `lx.ui`'s, and the panel of a `<select>` or a date or time `<input>`, whose field
stays solid. So may be the pressed thumb of a `Switch` or `Slider` and an `immersive` tab bar over a GPU page. Everything else is solid until you ask for glass, a toast, a tooltip and a command palette included, in one of two ways.

**On your own `<view>`, `<button>`, `<popover>` or `<dialog>`**, add one class and no background; an opaque `bg-*` would cover the glass, and
the build warns where it can tell (`VIEW_GLASS`):

| Class | For | Labels |
| --- | --- | --- |
| `glass-regular` | navigation, toolbars, floating controls | `text-text` |
| `glass-clear` | controls over photos or video; over bright media lay a dim layer of your own under it | bold; `text-on-media` over a dim layer, else `text-text` |
| `glass-prominent` | the one primary action, filled with the accent | `text-on-accent` |

```tsx
import { useLocal } from '@lingxia/view';

export function render() {
  const saved = useLocal(false);
  return (
    <view className="absolute bottom-4 self-center flex-row gap-2 rounded-full glass-regular p-2">
      <button className="rounded-full bg-transparent px-4 py-2 text-text" onClick={() => saved.set(false)}>Cancel</button>
      <button className="rounded-full bg-transparent px-4 py-2 text-text" onClick={() => saved.set(true)}>Save</button>
    </view>
  );
}
```

A joined toolbar like this is one glass surface with transparent buttons; with Liuli's, give each `variant="ghost"`.

**On a Liuli component**, use its own prop, since a component paints its own background:
`variant="glass"` or `variant="glass-prominent"` on `Button`, `IconButton` and `ButtonGroup`;
`variant="glass"` on `ToggleButton`, which fills with the accent while on; and the `glass` prop on `TopBar`,
`SearchField`, `Dialog`, `Popover`, `ToastRegion`, `CommandPalette` and `JumpToLatest`. A `full` dialog and an inline `CommandPalette` stay solid. In a glass dialog the main action stays `variant="primary"`.

A `Menu` with a `header` or `footer` is solid, because glass may not keep your own content readable; `glass`
keeps it glass when that content is plain `text-text`, and `glass={false}` makes any `Menu` solid.

### Turning it off

`glass` in `theme.json` turns glass off for the whole lxapp, `lx.ui`'s dialogs included:

```json
{ "glass": "solid" }
```

An lxapp without a `theme.json` uses the host's theme. Adding one replaces it, so set your accent there too.

### Glass or solid

`glass` asks for glass; the device draws glass or a solid fill. A component's `glass={false}`, a theme's
`"glass": "solid"`, high contrast and, where the system reports it, reduced transparency are always solid.
A page cannot ask which it got, so check that every label, focus ring and selected state reads in both.
In a test, `t.app.view.environment({ glass: 'solid' })` or `'glass'` asks for that look in place of the device's own
choice. High contrast, reduced transparency, a `solid` theme and a page drawn without a GPU stay solid even then.

What a variant is for is the API; how glass looks is not. Its blur, light and shadow, its answer to a press, how
it opens, joins and nests, its solid fill, how far it guards contrast and the devices that draw it may change in
any release. Do not compare its pixels.

### Color and shape

`glass-tint-info`, with any role or color, colors the glass of the element it is on:
`className="glass-prominent glass-tint-info text-on-accent"`, or in Liuli
`<Button variant="glass-prominent" glassTint="info" label="Share" />`. `glass-tint-info/40` lays a lighter tint.
The solid fill keeps a prominent tint and drops one on `regular` or `clear`, so never let the tint alone carry
meaning. Where `on-accent` would not read on the tint, it becomes black or white.

Glass adapts to keep opaque text and icons on it readable, which is a help and no guarantee: give small labels
`text-text` and medium weight or more. Check translucent ink, gradients and images yourself over bright and dark content, and give labels that need opposite
backgrounds separate surfaces.

Corners look right when they share a center: give an inner control the outer radius less the space between
the two edges, or `rounded-full` inside a capsule.

In a rotated or unevenly scaled box glass is a plain fill, and `glass` takes the place of a `backdrop-blur-*` on the
same element.

Glass over a `<webview>` shows the page behind the web view, not the web content, which the system draws.

Do not put glass on other glass: it is drawn as a plain fill. In a glass `TopBar`, buttons that name no variant are
`ghost`, and a `SegmentedControl` tints the glass by itself.

### Controls that join

Put `glass-merge` on the parent of separate glass controls, beside its `gap-*`. Direct children of one variant
and tint, their labels all light or all dark, join wherever the gap between them is under three spacing steps
(12px unless the theme says otherwise), and part again as it grows. `glass-merge-<n>` sets another distance in the same steps as `gap-<n>`, up to `glass-merge-8`;
at `glass-merge-0` only those that touch join. The parent is a `<view>` that holds only what joins:
it takes no glass, background or backdrop filter of its own. Other mixes stay separate,
and so does a group of more than eight. An attached Liuli `ButtonGroup` is
already one surface; use separate buttons when each needs its own tint.

When one glass control replaces another under the same parent, give both the same `glassId`, and one moves
into the other: position, size and corners. The new action is available immediately.

```tsx
import { useId, useLocal } from '@lingxia/view';

export function render() {
  const player = useId();
  const playing = useLocal(false);
  return (
    <view className="items-center">
      {playing.value
        ? <button glassId={player} className="rounded-full glass-regular px-6 py-3 text-text" onClick={() => playing.set(false)}>Pause playback</button>
        : <button glassId={player} className="rounded-full glass-regular p-3 text-text" onClick={() => playing.set(true)}>Play</button>}
    </view>
  );
}
```

The same prop works on `<view>`, `<button>` and Liuli's `Button` and `IconButton`. It takes up to 256 bytes without spaces. Render only one owner per
ID on the page; in a list, call `useId()` inside each row component. Keep linked controls in the same layer,
and omit `exit:` on the outgoing one. Reduced motion skips the handoff.

### Bars over a scroll

The host tab bar, Liuli's glass `TopBar` and a horizontal glass `ButtonGroup` soften content scrolling
behind them; `scrollEdgeEffect="none"` on the last two leaves it out if the page already masks its scroll. A `TopBar` floats only where you put it: after the
scroll, in `<view className="absolute inset-x-2 top-2">`. For a bar of your own, add `scroll-edge-auto` to its
`<view>`, make the bar and the scroll siblings, and paint the bar last. Pad the scroll so its first and last rows
clear the bar.

## Scale steps

These classes name a step of the theme and are resolved on the device, like color roles, so
a theme change restyles the page without a rebuild:

| Steps | Classes | Follow the theme in |
| --- | --- | --- |
| type | `text-xs` … `text-4xl` (each sets size and line height) | font size, line height, letter spacing |
| radius | `rounded`, `rounded-sm` … `rounded-3xl`, and the corner forms | corner radii |
| spacing unit | `p-*`, `m-*` (negatives too), `gap-*`, `inset-*`/`top-*`…, `w-*`/`h-*`/`size-*`/`min-*`/`max-*`, `basis-*`, `leading-<n>` | padding, margins, gaps, insets, sizes, flex basis, line height |
| motion | `duration-fast\|base\|slow`, `ease-standard\|enter\|exit` | transitions |

A step is frozen at the default theme's value at build time in translations (`translate-*`), border widths,
shadows and rings, mask edge positions and slider part sizes. `calc(var(--spacing) * 4 + 1px)` stays a step;
a value that adds two steps, multiplies or divides by one, or takes `min()`/`max()` over one fails with
`VIEW_SCALE`. Literals (`p-[13px]`, `text-[15px]`, inline `style`) and your own tokens are fixed.

Two consequences of the theme deciding:

- A `text-*` step's line height is the theme's fixed height, not a ratio: a child with a larger literal size
  inherits it, so set its `leading-*` too.
- `@theme` tokens that redefine a step (`--radius-xl`, `--text-sm`, `--spacing`) are ignored, and the
  default values are the default theme's (`text-sm` 13/18, `rounded-lg` 10); name your own tokens instead.

`size-[1em]` sizes an element (an icon) to its own font size as the device's text size scales it, growing
up to 1.5× and no further.

## Arbitrary values

`w-[72px]`, `text-[13px]`, `grid-cols-[1fr_auto]`, `bg-(--brand-image)` and opacity modifiers
(`bg-text/50`) work wherever the family works. `calc()`, `min()` and `max()` fold when their operands
share a unit. `env(safe-area-inset-*)` is 0, because `<page>` already pads by the insets, so
`pb-[max(1.5rem,env(safe-area-inset-bottom))]` is 24 px on top of the page's inset.
`url()` backgrounds, `!important` and unresolved `var()` are refused.

## Themes and tokens

The lxapp's stylesheet is `theme/index.css`. The build applies it to every page, so no page imports
it; an import of it fails with `VIEW_CSS` at that line. It may `@import` relative token files, such as
`../.lingxia/theme/tokens.css`, which the build writes from `theme.json` for editor completion. A page may
also import one stylesheet of its own, which applies after the entry. A stylesheet holds only tokens:

- `@theme { … }` and `@theme inline { … }` define Tailwind tokens (`--radius-*`, `--text-*`, `--shadow-*`, …);
  color tokens never override a role, and scale tokens never override a step (below).
- `:root { … }` and `[data-theme='light' | 'dark'] { … }` define custom properties, such as shadow tints.
- `@utility name { … }` defines a theme-owned class from plain declarations, where CSS would write
  `.brand-gradient { … }`. `background: <gradient> [<position> / <size>], <color>` and
  `border: 1px solid <color>` work there; the position and size of the gradient layer are percentages.
  An empty `@utility name {}` declares a class that sets nothing here (such as a web density scope).
- `@font-face` declares a bundled face ([text](text.md#fonts)).

Rules, selectors, nested rules in `@utility` and `@apply` are refused (`VIEW_CSS`). A token that differs
between the two blocks compiles into a light and a dark rule; the View picks one from `env.appearance`. A font
stack lowers to its declared face, or to the generic of a system stack (`system-ui, …, sans-serif`,
`ui-serif, …, serif`).

A component package can ship its own scale tokens: `"lingxia": { "tokens": "./tokens.css" }` in its
`package.json` names a stylesheet of `@theme` and `@utility` blocks. Every page that bundles one of the
package's files compiles with those tokens below its own stylesheet, so the app overrides any of them.
Colors and faces stay the app's; two packages giving one token different values fail the build.

## Variants

| Variant | Matches |
| --- | --- |
| `dark:` | `env.appearance === 'dark'`; not on colors, which follow appearance |
| `sm:` … `xl:`, `min-[…]:`, `max-*:` | the View viewport width (`sm` = 640 px, `md` = 768, `lg` = 1024, `xl` = 1280) |
| `rtl:`, `ltr:` | the node's inline direction ([RTL and i18n](rtl-and-i18n.md)) |
| `first:` `last:` `only:` `odd:` `even:` `empty:` | the node's position among its rendered siblings; `empty:` a node with no children |
| `active:` | a pressed `<button>`, `<checkbox>`, `<switch>`, `<slider>` or `<link>`; `active:cursor-*` any element holding a press or drag |
| `focus:` | a focused `<input>` or `<textarea>` |
| `focus-visible:` | a focused editor, or a control focused by key, switch or assistive input; it replaces the default focus ring |
| `hover:` | a hovered element, only when `env.pointer` is `fine` |
| `disabled:` | an element with `disabled` set; it replaces the whole class cascade |
| `placeholder:` | an editor's placeholder; `text-*` color only |
| `motion-reduce:`, `motion-safe:` | `env.reducedMotion` |
| `data-active:`, `data-[state=open]:` | the element's own `data-active` / `data-state="open"` prop (a string, number or `true`) |
| `has-checked:`, `has-disabled:` | a checked checkbox or switch, or a disabled element, anywhere below it |
| `focus-within:`, `has-focus:` | it or an element below it has focus |
| `group-active:` | the control the element sits in is pressed (mark it `group`) |

`data-*` resolves at render, so it may set any utility. `active:`, `focus:`, `focus-visible:`, `hover:`,
`has-*`, `group-active:` and `focus-within:` may change paint only: color, background color and image, opacity,
border color, box shadow, placeholder color and the static transforms (`active:scale-95`). They cannot
change size or spacing (`VIEW_CLASS_ELEMENT`). The change is immediate unless a `transition-*` utility
animates it ([motion](motion.md)).

Variants that test DOM state are refused with the alternative named in the message: other `group-*`, `peer-*`,
other `has-[…]` selectors and `has-*` combined with another state, `aria-*`, `checked:`,
`nth-*`, `before:`, `after:` and container queries (`@md:`). Compute the condition in TypeScript and pick the class.
The full list is in [variants](../reference/variants.md).

## Cursor

A mouse or pen shows the cursor of the element it rests on: `cursor-default`, `cursor-pointer`, `cursor-text`,
`cursor-grab`, `cursor-grabbing`, `cursor-crosshair`, `cursor-col-resize`, `cursor-row-resize`, or `cursor-auto`.
It inherits, so a card's `cursor-pointer` covers its children. With no class an editor and `select-text` text
show the text beam, a `<link>` the pointing hand and a `reorderHandle` an open hand; a disabled one shows
the arrow. Buttons keep the arrow, as desktop platforms do; links alone take the hand.

A press or drag keeps its element's cursor wherever the pointer goes, `active:cursor-*` when it sets one,
and a lifted reorder row or a moving `drag` element shows `grabbing`. Touch shows none. Over an embedded
`<webview>` the web page's own cursor stands. An older app host shows the arrow.

```tsx
export function render() {
  return <page>
    <view className="h-40 cursor-grab active:cursor-grabbing bg-surface" onPointer={() => {}} />
  </page>;
}
```

## Transforms

Transforms are static paint: they never change layout.

- `translate-*` (px or `%` of the box) moves the box after layout; siblings stay where they were and
  taps land where the box is drawn.
- `rotate-*`, `scale-*`, `-scale-x-100` and `origin-*` transform the box and its subtree about the origin
  (the center by default); hit testing follows the transformed shape.
- Editors, scrolls and sliders may translate, but not rotate or scale.
- Skew, `rotate-x-*`, `perspective-*` and other 3D transforms are refused; `translate-z-*` and `scale-z-*` have
  no effect.

```tsx
export function render() {
  return (
    <page className="p-4">
      <view className="relative w-16 h-10 rounded-lg bg-line">
        <view className="absolute top-0 right-0 w-4 h-4 rounded-full bg-danger translate-x-1/2 -translate-y-1/2" />
      </view>
      <button onClick={() => {}} className="self-start rounded-xl bg-accent-solid p-3 text-on-accent-solid active:scale-95 active:opacity-90">Press</button>
    </page>
  );
}
```

## Each element renders its own styles

Every element accepts only the style properties it draws. A utility on an element that ignores it is
a build error, not a silent no-op:

```tsx error VIEW_CLASS_ELEMENT
export function render() {
  return <page><text className="gap-2">Text has no gap</text></page>;
}
```

The accepted properties per element are in [styles](../reference/styles.md). `<span>` and `<link>`
take only text paint.

## The `style` prop

`style` takes CSS property names in camelCase. Numbers are px; strings carry units
(`'50%'`, `'100vw'`, `'24px'` line height, `'0.05em'` letter spacing). Inline style overrides classes.
Within one object, longhands beat shorthands whatever their order; across layers a later shorthand
resets earlier longhands, as in CSS.

Structured values have object forms: `backgroundImage` takes `{ kind, stops, … }` (linear, radial,
conic), `boxShadow` an array of `{ offsetX, offsetY, blur, spread, color }`, `translate`/`scale` a
number or a pair, `rotate` degrees, `transformOrigin` a pair of box fractions. Colors in `style` take the
grammar above; `font` takes the CSS shorthand ([text](text.md#fonts)).

```tsx error VIEW_STYLE
export function render() {
  return <page><text style={{ alignItems: 'center' }}>Text is not a flex container</text></page>;
}
```

## Refused, and why

Each of these fails the build with `VIEW_CLASS_UNSUPPORTED` rather than rendering differently from CSS:

- Filters other than `blur-*` (`brightness-*`, `drop-shadow-*`, …); `backdrop-blur-*` and `backdrop-saturate-*` work.
- Inset shadows, outlines, `text-shadow-*`, radial and conic masks, blend modes.
- Skew and 3D transforms (`skew-*`, `rotate-x-*`, `perspective-*`).
- Per-edge border colors and styles (`border-t-red-500`); borders share one color and style.
- Cursors outside the set in [Cursor](#cursor) (`cursor-wait`, `cursor-move`, diagonals); `cursor-ew-resize` names `cursor-col-resize`.
- Floats, columns, tables, `visibility`, `static` and scroll margins. `snap-proximity` too: every snap is mandatory ([Lists and scrolling](lists-and-scrolling.md)).
- Transitions of padding, margin, gap or font size ([Motion](motion.md)); a box's size animates with `transition-size` and its position with `transition-layout`.

```tsx error VIEW_CLASS_UNSUPPORTED
export function render() {
  return <page><view className="h-10 sepia bg-line" /></page>;
}
```

A misspelled or invented utility is `VIEW_CLASS_UNKNOWN`; the message names the nearest supported one.

```tsx error VIEW_CLASS_UNKNOWN
export function render() {
  return <page><view className="flex-center" /></page>;
}
```
