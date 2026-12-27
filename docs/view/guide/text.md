# Text

```tsx
import { useLocal } from '@lingxia/view';

export function render() {
  const opened = useLocal(0);
  return (
    <page className="p-4 gap-3 text-text">
      <text className="text-2xl font-semibold tracking-tight">Order summary</text>
      <text className="text-sm leading-relaxed">
        Plans renew <span className="font-semibold">monthly</span> unless you{' '}
        <span className="font-mono bg-surface-sunken">cancel</span> first. Read the{' '}
        <link onClick={() => opened.set(opened.value + 1)} className="active:text-accent">terms</link>
        {' '}before you continue.
      </text>
      <view className="flex-row justify-between">
        <text className="text-sm text-muted">Total</text>
        <text className="text-sm font-semibold tabular-nums">1,204.50</text>
      </view>
      <text className="text-xs text-muted whitespace-pre-line">{'Line one\nLine two'}</text>
      <text className="text-sm line-clamp-2">A long description that stops after two lines and ends with an ellipsis when it would run longer than that.</text>
      <text className="font-mono text-sm select-all">LX-2024-88412</text>
    </page>
  );
}
```

All text is in a `<text>`. A bare string among element children becomes one. Containers pass text
style down: `text-*`, `font-*`, `leading-*`, `tracking-*` and the other typography utilities set on a
`<view>` apply to every `<text>` inside it unless overridden.

## Defaults

Text is 14 px, weight 400, in the system sans font, colored with the `text` role. Buttons are unstyled,
editors draw a `surface` without a line, and the page [its floor](styling.md). Roles follow the theme and
appearance, so pages never set dark colors themselves.

## Whitespace

Whitespace collapses as in CSS. Under `whitespace-normal` (the default) and `whitespace-nowrap`, every
run of spaces, tabs and newlines becomes one space. `whitespace-pre-line` keeps newlines and collapses
spaces; `whitespace-pre` and `whitespace-pre-wrap` keep everything.

JSX trims text at line breaks before the View sees it: a space you need between a run and the next
line must be written `{' '}`. A string with `\n` needs `whitespace-pre-line` to show the break.

## Wrapping and truncation

- `truncate` keeps one line and ends it with an ellipsis; `line-clamp-N` keeps N lines.
  Accessibility still reads the full string.
- `break-all`, `break-keep`, `wrap-break-word` and `wrap-anywhere` control where long words break.
  `wrap-break-word` (or `break-words`) cuts a word only where its box is narrower than it, and a box in a row
  stays as wide as its longest word: give it `min-w-0` there. `wrap-anywhere` lets the box shrink by itself,
  down to one letter.
- `text-start`, `text-end`, `text-left`, `text-center`, `text-right`, `text-justify` align lines; `start`/`end`
  follow the text direction.
- `uppercase`, `lowercase`, `capitalize` change only what is painted.
- `max-w-[24ch]` limits a line to 24 advances of "0" in the node's font.

A `<text>` in a row shrinks as in CSS: it wraps down to its longest word. To truncate on one line, give
it `min-w-0 truncate` ([Layout](layout.md)).

## Size, line height and spacing

- `text-sm`, `text-[13px]`: font size in px; `text-[1.5em]` is 1.5 × the parent's size.
- `leading-relaxed`, `leading-[1.4]`: a unitless line height is a multiplier of each node's own font size.
  `leading-6`, `leading-[24px]` are absolute and inherit as px.
- `tracking-wide`, `tracking-[0.05em]`: `em` resolves on the node that sets it; descendants inherit px.

Text follows the system font size setting: font size, line height and letter spacing scale together.
Fixed heights do not, so give text boxes `min-h-*`, not `h-*`.

## Fonts

One font model serves classes, `style` and a canvas `font`: the CSS `font` shorthand
(`style={{ font: 'italic 600 15px/1.4 serif' }}`, which resets the longhands it covers) and its
longhands `fontStyle` (`normal`, `italic`, `oblique 12deg`), `fontVariantCaps` (`small-caps`,
`all-small-caps`), `fontWeight` (1–1000, `bold`, `bolder`, `lighter`), `fontStretch` (50%–200% or
`condensed` …), `fontSize`, `lineHeight` (`normal`, a multiple, a length) and `fontFamily`.
`em` and `%` sizes are the parent's, `rem` is 16 px; all scale with the system text size.

`font-sans` (the default), `font-serif` and `font-mono` are `sans-serif`, `serif` and `monospace`,
which take the faces the theme names in `type.family` (`{ "sans": "Brand Sans", "serif":
"system", "mono": "system" }`, a declared face or `system`), so a theme can re-font every page.
`system-ui`, `ui-sans-serif`, `ui-serif`, `ui-monospace` and `ui-rounded` stay the platform's faces.
A custom family is a face file bundled with the lxapp and declared in the page's theme stylesheet:

```css
@font-face { font-family: "Brand Serif"; src: url("../public/fonts/brand.ttf"); }
@theme { --font-brand: "Brand Serif", serif; }
```

`font-brand` (or `fontFamily: '"Brand Serif", serif'`) then sets it: the declared faces in order,
then the first generic, which ends the list. Redefining `--font-sans` (`--font-sans: "Brand Sans",
sans-serif;`) makes the face the page's default: the root takes it, so every text without its own
family does. Keep face files in a static directory such as `public/`; `src` is one `.ttf`, `.otf`
or `.ttc` of at most 8 MiB, so subset large CJK faces. Faces load after the first frame: text shows
in the fallback until its face arrives. A family the build sees that is not declared (an installed
face differs between platforms) is a `VIEW_FONT` error; one computed at run time is skipped and
reported, and a file that fails to load is a `VIEW_FONT` warning. Each file's own metadata picks it by
weight, style and width. The
display language is the shaping locale, so Han characters pick the Simplified, Traditional,
Japanese or Korean face that language expects.

## Numerals

`tabular-nums`, `proportional-nums`, `lining-nums`, `oldstyle-nums`, `slashed-zero`, `ordinal`,
`diagonal-fractions` and `stacked-fractions` combine across classes into OpenType features, as in CSS.
Use `tabular-nums` for columns of numbers and counters.

## Rich text

A `<text>` may contain strings, `<span>` and `<link>`. Nested spans flatten into styled runs of one
paragraph, so wrapping, alignment and selection treat the whole `<text>` as one block. Its runs together
hold at most 64 KiB of text (`textBytes`); each run is a node of the page's `nodes` bound.

Runs take text paint only: color, size, weight, family, italic, letter spacing, decoration, numeric variants and a
background color. Layout, padding and borders on a run are refused.

```tsx error VIEW_CLASS_ELEMENT
export function render() {
  return <page><text>Pay <span className="px-2">now</span></text></page>;
}
```

`<span>` is valid only inside `<text>` (`VIEW_TEXT` elsewhere); a block that navigates is `<button to>` ([Interaction](interaction.md#composed-controls)), and a `<link>` outside `<text>` is refused (`VIEW_PROP`).

An underline or a strike takes a line style and its own color, on the element that draws the line:
`underline decoration-dotted decoration-accent/50` (`decoration-dashed` too). Without a color the line
follows the text. Thickness, offset and a wavy line are refused.

## Links

`<link onClick>` is a pressable run: the `accent` role and underlined unless you style it, restyled by
`active:` while pressed, and exposed to accessibility as a link named by its text (or
`aria-label`). Only the link's own line pieces respond to taps. `disabled` removes its handler.
A link may contain `<span>` runs (`<link>Read the <span className="font-semibold">terms</span></link>`); the
whole link is one target and one accessible name. Links do not nest. Use `to={{ page, params }}` to navigate through Logic, `onClick` for an action, or `popoverTarget`/`interestFor` for an overlay; a `<link>` needs at least one of them (`VIEW_LINK`).

## Selection

Static text is not selectable unless you opt in:

| Utility | Effect |
| --- | --- |
| `select-text` | long-press selects a word; handles extend it; the system menu copies it |
| `select-all` | long-press selects the whole text |
| `select-none` | stops selection that an ancestor enabled |

The setting inherits, so `select-text` on a container covers every `<text>` inside. One selection exists
per page, and it runs across selectable texts in tree order. Every selectable text
on the page selects, however long the page; truncated or clamped text is never selectable. Editors select their own text and
refuse `select-*`.
