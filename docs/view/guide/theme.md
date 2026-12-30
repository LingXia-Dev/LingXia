# Theme

A theme is one file, `theme.json`, beside your `lxapp.json`. One line is a whole theme:

```json
{ "accent": "#2563eb" }
```

`accent` is the color of buttons, links and whatever is selected. LingXia makes the rest from it, in light and in
dark: the text on a button, the ground of a selected row, the colors of charts. Where your color would be hard to
read, it is made a little lighter or darker: `#2563eb` becomes `#2260e7` in light, `#0f766e` stays as it is.
`lingxia theme check` says what became of it.

`lingxia theme new` writes the file. Its first line, `"$schema": "./.lingxia/theme.schema.json"`, gives your editor
the names, a description of each and a swatch beside every color.

## One color, or two

- **One color is enough**: LingXia makes it work in light and in dark.
- **A look you name is used exactly as you wrote it**; a look you leave out, LingXia fills in.
- **Grounds, lines and text name their look**, because what is right in light is wrong in dark.

The other colors stand under `colors`. Write only the ones you want to change, and only the look you want to change:

```json
{
  "accent": "#2563eb",
  "colors": {
    "canvas": { "dark": "#000000" },
    "danger": "#be2440"
  }
}
```

With two colors, each is used as it stands:

```json
{ "accent": { "light": "#0b5fff", "dark": "#6ea8ff" } }
```

Leave a color out and it stays what the file you extend says, or LingXia's. Write `"auto"` and LingXia makes it, as if no
file named the color in that look. The usual rules for a color named only in the other
look apply, including for the accent. The six grounds (`canvas`, `surface`, `surface-raised`,
`surface-sunken`, `surface-overlay`, `shell`) then take a light tint of the accent.
The automatic shell follows the final canvas: a step darker in light, and lighter in dark, where its
hue shows. You can also use `"auto"` for a chart or hue
list, an entry, or a label. A color of your own needs a CSS color.

Write `"*": "auto"` inside `colors` to apply that rule to every built-in color there in
both looks. Only `"auto"` is allowed. A color beside `"*"` wins in each look you name.
The top-level `accent`, your own colors and their labels stay. A file that extends this
one starts with those resets in place.

High contrast is made from light and dark. There one of your colors may get lighter or darker, so that everything
reads; in light and dark it never moves.

## Let a person choose the theme

The Control app and control surfaces can edit the host theme. An accent alone keeps the
grounds and charts the product wrote. To let the whole look follow one accent, use

```ts
import type { ThemeFile } from '@lingxia/logic';

const theme = lx.control.preferences.theme;
const choice: ThemeFile = { accent: '#0f766e', colors: { '*': 'auto' } };
const sample = theme.check(choice);
if (!sample.problems.length) await theme.set(choice);
```

`check` returns plain data you can pass to a page's `set` or `JSON.stringify`.
`colors.light` and `colors.dark` show normal contrast even when the app uses high contrast.
`settings` fills in every step. Read `text-size` as numbers without units, with a slash
between size and line height. A problem names a color and look or a setting such as
`radius.lg`. The `color` to change may be the ground, so describe the pair as
“`canvas` and `text`” when explaining a problem. You can use the preview colors and
`suggested` directly as View colors. Warnings about an accent resembling a status color
never block saving.

Use the same name throughout, such as `accent`, `chart-3`, `coral` or `on-coral`.
`theme.withColor(choice, { color: 'chart-3', look: 'dark' }, '#6ea8ff')` returns a copy.
Omit the look to edit both; one accent or status color is then fitted to each. Pass `null` to remove a change listed in `changed.light` or
`changed.dark`. These lists cover only colors the choice writes itself, excluding colors
computed from them or reset by `"*"` alone. Removing a color beside `"*"` gives it back
to LingXia. Lists and the use and grounds of your own colors stay intact. For another
setting, spread the choice: `{ ...(choice === 'auto' ? {} : choice), radius: 12 }`.

`theme.repair(choice, { keep: { color: 'accent', look: 'light' } })` returns
`{ theme, moved }` or `undefined` if a value is no color or the chosen color cannot be
held exactly. Pass the repaired `theme` to `set`. Each entry in `moved` names a color
or setting the repair changed or took out, as `{ color, look }` or `{ setting }`. Grounds come first, then texts,
accent and the rest. A passing choice comes back unchanged with an empty list.

`set` saves the changes as given (up to 64 KB) and updates open pages in call order.
An lxapp with its own `theme.json` keeps it. `get()` returns what was set without a name
or id. Keep those alongside the choice in app storage.
After a product update, the saved choice from `get()` may fail `set`. The product theme
then shows. Check the choice before offering undo and offer `set('auto')` instead if it
has problems. An empty choice also restores the product and reads back as `'auto'`.

## Colors to choose

These thirteen are yours to choose. Whatever you leave out comes from LingXia's own theme and goes with the grounds,
texts and lines you write: write only a `surface`, and its page, its lines and its text go with it. A state such as
`danger`, a chart color or a color of your own never changes the page.

```json
{
  "accent": "#b6461c",
  "colors": {
    "canvas":         { "light": "#faf6f0", "dark": "#161210" },
    "surface":        { "light": "#fffdf9", "dark": "#201b17" },
    "surface-raised": { "light": "#ffffff", "dark": "#2b2520" },
    "surface-sunken": { "light": "#f2ebe1", "dark": "#110e0c" },
    "line":           { "light": "#e7ddd0", "dark": "#3a322a" },
    "line-strong":    { "light": "#8c7f71", "dark": "#7f7366" },
    "text":           { "light": "#2a211b", "dark": "#f2ece5" },
    "text-muted":     { "light": "#6a5c50", "dark": "#b3a79a" },
    "text-faint":     { "light": "#978877", "dark": "#877b6f" },
    "danger":         { "light": "#c2255a", "dark": "#f45a82" },
    "success":        { "light": "#2f7a48", "dark": "#6fc48c" },
    "warning":        { "light": "#a26000", "dark": "#e6b84a" },
    "info":           { "light": "#1d6fa5", "dark": "#7cc0ea" }
  }
}
```

A page's floor is `canvas`, and what lies on it is a `surface`; a page shown as a sheet has `surface-overlay` in the
place of both. The [color roles](../reference/styles.md#color-roles) say what each is for.

**If your colors have other names**, these are the ones here:

| Elsewhere | Here |
| --- | --- |
| `background` | `canvas` |
| `foreground` | `text` |
| `card` | `surface` |
| `popover` | `surface-overlay` |
| `border` | `line` |
| `ring` | `focus` |
| `destructive` | `danger` |
| `primary` | `accent`, at the top of the file |

**Computed colors.** The others are made from these. Some of them you may still write; your editor lists those
after the thirteen and says what each is made from. The one people want most is the button: `accent` has to read as a
link, so a bright brand color becomes darker in light. A button carries its own text and can keep it:

```json
{
  "accent": "#ff6a00",
  "colors": { "accent-solid": "#ff6a00" }
}
```

## Charts

A list, first series first, up to eight. Write as many as you have; the rest is computed.

```json
{
  "accent": "#2563eb",
  "colors": {
    "chart": ["#2563eb", "#c2410c", "#0f766e"]
  }
}
```

With two looks, each has a list of its own. `hue`, the colors of tags and avatars, is written the same way:

```json
{
  "colors": {
    "chart": { "light": ["#1d4ed8", "#b45309"], "dark": ["#8ab4ff", "#fbbf24"] },
    "hue": ["#2563eb", "#c2410c", "#0f766e"]
  }
}
```

## Colors of your own

Give it a name and say what it is for: a color of your own is always an object with `use`. It becomes a class like any
other: `bg-brand-band`, `text-trend-up`, `border-route`, and `app.route` in a `style`.

```json
{
  "accent": "#2563eb",
  "colors": {
    "brand-band": { "light": "#1d4ed8", "use": "fill" },
    "trend-up":   { "light": "#0f7b3f", "dark": "#5bd28a", "use": "text" },
    "route":      { "light": "#0f766e", "use": "graphic", "on": ["surface", "surface-sunken"] }
  }
}
```

| `use` | For | The build checks |
| --- | --- | --- |
| `text` | words | 4.5:1 on its grounds |
| `graphic` | a line, a dot, a bar | 3:1 on its grounds |
| `fill` | a ground with text on it | that its text, `text-on-brand-band`, reads on it |

`on` names the grounds it is drawn on; left out, they are `canvas` and `surface`. It takes those two, `surface-raised`,
`surface-sunken`, `surface-overlay`, `media-canvas` and every color that ends in `-soft`. `canvas` or `surface` includes
`surface-overlay`, since any page may open as a sheet. For something fainter than 3:1, such as the grid of a chart, use
`line`.

A color that lets its ground through, such as `#0f766ecc`, is used exactly as written, so it names both looks.

The text on a fill is chosen so that it reads. To choose it yourself, write `on-` and the name as one more color:

```json
{
  "colors": {
    "coral":    { "light": "#ff7a59", "use": "fill" },
    "on-coral": "#180805"
  }
}
```

A theme has at most 32 colors of your own. A name is lowercase words with dashes. A name that begins with one of
LingXia's words, such as `accent-` or `text-`, is LingXia's: write `warm-accent`, not `accent-warm`.

## Corners, text and space

`radius` is the corner of buttons and fields, `rounded-lg`, from 0, which is square, to 24; the smaller and larger
corners follow.

```json
{
  "accent": "#2563eb",
  "radius": 16
}
```

The other steps have the names of their classes. A text size is the size and the height of its line, or the size
alone. A font is the family of an `@font-face` in `theme/index.css`, or `"system"`.

```json
{
  "font": { "sans": "Brand Sans", "mono": "system" },
  "text-size": { "sm": "14/20", "base": "16/24", "lg": 18 },
  "radius": { "lg": 12, "xl": 16 },
  "spacing": 4,
  "duration": { "fast": 120 },
  "ease": { "standard": "cubic-bezier(0.2, 0, 0, 1)" }
}
```

| Key | Classes | Default |
| --- | --- | --- |
| `font` | `font-sans`, `font-serif`, `font-mono` | the platform's own |
| `text-size` | `text-xs` … `text-4xl` | `xs` 12/16, `sm` 13/18, `base` 15/22, `lg` 17/24, `xl` 20/28, `2xl` 24/32, `3xl` 28/34, `4xl` 34/40 |
| `radius` | `rounded-sm` … `rounded-3xl` | `sm` 6, `md` 8, `lg` 10, `xl` 14, `2xl` 20, `3xl` 28 |
| `spacing` | `p-1`, `gap-1`, `h-1` … | 4 |
| `duration` | `duration-fast`, `-base`, `-slow` | 150, 200, 300 ms |
| `ease` | `ease-standard`, `-enter`, `-exit` | |
| `glass` | `glass-*`, and what is glass without asking | `"auto"`: the device decides; `"solid"` draws plain fills |

## One theme for several lxapps

Put it in one file and start each theme from it:

```json
{
  "extends": "../shared/brand.json",
  "accent": "#0f766e"
}
```

What a file writes wins, color by color and look by look. A new color takes along what is made from it: a new `accent`
also makes `accent-solid`, `accent-soft`, `on-accent-soft` and `focus` anew, a new `danger` its `danger-solid` and
`danger-soft`. A list and a color of your own are replaced whole.

`accent` may be left out where the shared file has it. The shared file may hold `shell`, for the app that starts from it
too; an lxapp ignores it there.

## The theme of an app

An app that carries lxapps has a theme too, in `themes/` beside `lingxia.yaml`. Every lxapp without a `theme.json` of
its own takes it. It is the same file with one color more, `shell`: what the app draws around its pages, such as the
window and the sidebar. On macOS the system's material shows faintly through the sidebar, and `"glass": "solid"` here
makes it plain `shell`; on Windows the sidebar of an app with a theme is always plain `shell`.

```json
{
  "$schema": "../.lingxia/theme.schema.json",
  "accent": "#0f766e",
  "colors": { "shell": { "light": "#e6f0ee", "dark": "#13211f" } }
}
```

The file's name is the theme's id. An app wears one theme, the one `lingxia.yaml` names, and ships only that; the others
are checked and are there for you to try. One that others start from goes deeper, such as `themes/shared/brand.json`, whose
`$schema` is `../../.lingxia/theme.schema.json`. `lingxia.yaml` names a theme, `ocean`; a theme file names a file,
`./ocean.json`.

```text
themes/ocean.json      theme: ocean      # in lingxia.yaml: the one this app wears
themes/forest.json     lingxia dev --host-theme themes/forest.json      # look at the other
```

## What the check says

`lingxia build`, `lingxia dev` and `lingxia theme check` prove that everything reads in light and dark;
`theme check` proves high contrast too. What does not read is named with its line and what to write:

```text
theme.json:4: text-muted is 2.22:1 on surface-sunken in light and needs 4.5:1; #656f7c is the nearest that reads
```

A build warns when two of your colors look alike, and says which color sets them apart. `lingxia theme check` also says
what became of each color you wrote once, which of LingXia's own moved to go with yours, and what it notes about them.
