# Text

How to show text: sizes, line breaks, links, fonts and selection.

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
        <link
          onClick={() => opened.set(opened.value + 1)}
          className="active:text-accent"
        >
          terms
        </link>{' '}
        before you continue.
      </text>
      <view className="flex-row justify-between">
        <text className="text-sm text-muted">Total</text>
        <text className="text-sm font-semibold tabular-nums">1,204.50</text>
      </view>
      <text className="text-xs text-muted whitespace-pre-line">
        {'Line one\nLine two'}
      </text>
      <text className="text-sm line-clamp-2">
        A long description that stops after two lines and ends with an ellipsis when
        it would run longer than that.
      </text>
      <text className="font-mono text-sm select-all">LX-2024-88412</text>
    </page>
  );
}
```

All text is inside a `<text>`. A `<view>` passes its text classes on, so `text-sm` on a card applies to
every `<text>` in it.

You start with 14 px, regular weight, the system's font and the theme's `text` color, which also has its
dark value.

## Style part of a sentence

Put a `<span>` inside the `<text>`. It can change color, background color, size, weight, font, italic,
letter spacing, line decoration and number style. It has no box, so padding on it fails:

```tsx error VIEW_CLASS_ELEMENT
export function render() {
  return <page><text>Pay <span className="px-2">now</span></text></page>;
}
```

A `<text>` with spans is still one paragraph. It wraps and is selected as a whole.

## Links

A `<link>` goes inside a `<text>`. It has the accent color and an underline until you style it.

```jsx
<text>Read the <link to={{ page: 'terms' }}>terms</link> first.</text>
```

- `to={{ page, params }}` opens a page, `onClick` does something, and `popoverTarget` or `interestFor`
  opens an overlay. A link needs at least one of them (`VIEW_LINK`).
- `active:` styles it while it is pressed. `disabled` turns it off.
- For a whole row or card that opens a page, use `<button to>`
  ([Interaction](interaction.md#composed-controls)).

## Spaces and line breaks

JSX removes the space at the end of a line. When you need it, write `{' '}`, as the first example does.

Spaces and line breaks in a string become one space, as in CSS. To keep a `\n`, use
`whitespace-pre-line`. `whitespace-pre-wrap` and `whitespace-pre` keep every space too.

## Long text

- `truncate` cuts at one line with an ellipsis, `line-clamp-3` at three. A screen reader still reads it all.
- In a row, `truncate` also needs `min-w-0`, or the text pushes its neighbors out ([Layout](layout.md)).
- `max-w-[24ch]` limits a line to the width of 24 zeros in its font.
- `text-balance` gives a title of up to six lines rows of about equal length. `text-pretty` keeps a paragraph from
  ending in one short word or one character. Neither adds a line. `text-wrap` is the default.
- Leave text plain while it is still being written: with `text-pretty` words already read would move. Liuli's
  `<Markdown>` and `<MessageBubble>` take `streaming` for it.
- `text-center`, `text-end` and so on align lines. `start` and `end` follow the reading direction.

## Size and line height

Use `text-xs` to `text-4xl`; each brings its line height. `text-[13px]` sets a size of your own.

People can enlarge text in their system settings, and yours grows with it: size, line height and letter
spacing together. Give a box with text `min-h-*`, not `h-*`, so that it can grow too.

For columns of numbers and counters, add `tabular-nums` so that digits line up.

## Fonts

`font-sans`, `font-serif` and `font-mono` are the system's fonts, unless your [theme](theme.md) or the app
your lxapp runs in names others. The theme is the place for the font of every page: text has it from the first
frame. For one more font, put the file in a static folder such as `public/`, and declare it in the theme's
stylesheet:

```css
@font-face { font-family: "Brand Serif"; src: url("../public/fonts/brand.ttf"); }
@theme { --font-brand: "Brand Serif", serif; }
```

Now `font-brand` uses it.

A file is `.ttf`, `.otf` or `.ttc`, up to 8 MiB. Chinese and Japanese fonts are often larger, so keep only
the characters you need. Text first shows in the fallback font, until yours has loaded.

## Selection

Text cannot be selected until you allow it:

| Class | What a long press does |
| --- | --- |
| `select-text` | selects a word; handles extend it and the system menu copies it |
| `select-all` | selects the whole text, good for an order number |
| `select-none` | nothing; turns off what a parent allowed |

On a container it applies to every `<text>` inside, and a selection can run across them.

## Details

### Runs in a text

- A bare string among elements becomes a `<text>`. `<span>` or `<link>` outside one is refused
  (`VIEW_TEXT`, `VIEW_PROP`).
- One `<text>` holds at most 64 KiB (`textBytes`). Each span counts as one of the page's nodes. Spans can be
  nested.
- Layout, padding and borders on a span are refused.
- A link may contain spans; it stays one target with one name. Links do not nest. Only the link's own letters
  respond to a tap. Its name is its text or its `aria-label`.
- `underline decoration-dotted decoration-accent/50` (or `decoration-dashed`) styles an underline or a
  strike, on the element that draws it. Without a color it follows the text. Thickness, offset and wavy
  lines are refused.

### Spaces and wrapping

- `whitespace-normal` (the default) and `whitespace-nowrap` turn every run of spaces, tabs and line breaks
  into one space. `whitespace-pre-line` keeps the line breaks.
- `break-all`, `break-keep`, `wrap-break-word` and `wrap-anywhere` decide where a long word breaks.
- `wrap-break-word` (or `break-words`) cuts a word only when its box is narrower. In a row the box stays as wide
  as its longest word unless it has `min-w-0`. `wrap-anywhere` lets the box shrink by itself, down to one
  letter.
- Chinese and Japanese stand a little apart from the letters and digits beside them, without a space in the
  text, so type none there, also beside a placeholder in a message. The labels of a `<select>`, canvas text and
  what the system shows, such as a notification, have no gap. `text-no-autospace` turns it off, for a serial number for example. Put it on
  the `<text>` or on a box around it; a `<span>` cannot differ from its text. `text-autospace` turns it on again.
- `text-nowrap` is refused; write `whitespace-nowrap`.
- `uppercase`, `lowercase` and `capitalize` change only what is drawn.

### Units

- `text-[1.5em]` is 1.5 times the parent's size.
- `leading-relaxed` and `leading-[1.4]` multiply each element's own font size. `leading-6` and
  `leading-[24px]` are fixed and passed on in px.
- `tracking-[0.05em]` is worked out where you write it and passed on in px.

### Font properties

- `style={{ font: 'italic 600 15px/1.4 serif' }}` takes the CSS short form and resets everything it covers. A
  canvas `font` takes the same.
- One by one: `fontStyle` (`normal`, `italic`, `oblique 12deg`), `fontVariantCaps` (`small-caps`,
  `all-small-caps`), `fontWeight` (1–1000, `bold`, `bolder`, `lighter`), `fontStretch` (50%–200%, or a name
  such as `condensed`), `fontSize`, `lineHeight` (`normal`, a multiple or a length) and `fontFamily`.
- `em` and `%` sizes are relative to the parent, `rem` is 16 px. All grow with the system text size.
- A theme changes the fonts of `font-sans`, `font-serif` and `font-mono` with `font`, for example
  `{ "sans": "./fonts/brand.ttf" }`. `--font-sans` in your stylesheet comes before it. `system-ui`, `ui-sans-serif`, `ui-serif`,
  `ui-monospace` and `ui-rounded` are always the platform's.
- A family list tries your declared fonts in order and ends at the first generic name.
- A family you did not declare is a `VIEW_FONT` error, because installed fonts differ between devices. One
  chosen at run time is skipped and reported. A file that does not load is a `VIEW_FONT` warning.
- With several files for one family, the weight, style and width stored in each decide which is used.
- The display language decides the form of Han characters: Simplified, Traditional, Japanese or Korean.

### Number styles

`tabular-nums`, `proportional-nums`, `lining-nums`, `oldstyle-nums`, `slashed-zero`, `ordinal`,
`diagonal-fractions` and `stacked-fractions` can be combined, as in CSS. The font must have them.

### Selection rules

There is one selection on a page, and it follows the order of the elements. Text that is cut off by `truncate`
or `line-clamp` cannot be selected. Editors select their own text and refuse `select-*`.
