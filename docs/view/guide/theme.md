# Theme

A theme gives your lxapp its colors, corners and text sizes. It is one file, `theme.json`, beside your
`lxapp.json`, and one line is enough:

```json
{ "accent": "#2563eb" }
```

`accent` is the color of buttons, links and whatever is selected. LingXia makes the rest from it, in
light and in dark: the text on a button, the ground of a selected row, the colors of charts. Where your
color would be hard to read, it is made a little lighter or darker: `#2563eb` becomes `#2260e7` in light,
and `#0f766e` stays as it is.

Start with these commands.

- `lingxia theme new` writes the file. Its first line, `"$schema": "./.lingxia/theme.schema.json"`, lets
  your editor suggest names, explain each and show the colors.
- `lingxia theme check` checks the theme your lxapp uses. In a host project it checks every theme in
  `themes/` and the `theme.json` of each local lxapp listed in `resources.bundles`.

## Preview a theme

On macOS or Windows, open a sample print workspace in the Runner without building an app.
Use `lingxia dev` to see your own pages.

```sh
lingxia theme preview
lingxia theme preview themes/ink.json
lingxia theme preview --shots out/
```

Without a file, it shows the theme of the app or lxapp you are in, or LingXia's own.
It also picks up `theme.json` in a plugin or a folder without a project.
Pick a phone in the Runner to see the narrow layout.
The sample does not show `shell`, which only the app's window uses.

A file you name takes precedence. The command checks it before opening the window.
Save the file or any theme it extends to see the change. If a save fails validation,
the terminal names the problem file and the sample keeps the last good theme.

Press 1 for light, 2 for dark, 3 for high-contrast light or 4 for high-contrast dark. Space and Enter
advance to the next look. Press q to quit.

`--shots DIR` waits until each look has settled, writes `light.png`, `dark.png`, `high-contrast-light.png` and
`high-contrast-dark.png`, then closes the Runner. It replaces only those files and exits with an error
if a capture fails. It needs a desktop session but takes no terminal input.

## Change more colors

Put them under `colors`. Write only those you want to change:

```json
{
  "accent": "#2563eb",
  "colors": {
    "canvas": { "dark": "#000000" },
    "danger": "#be2440"
  }
}
```

A *look* is light or dark. How many colors you write decides what happens:

- **One color**: LingXia makes it work in light and in dark.
- **A look you name** is used exactly as you wrote it. A look you leave out is filled in.
- **Grounds, lines and text always name their look**, because what is right in light is wrong in dark.

The accent can name both looks too:

```json
{ "accent": { "light": "#0b5fff", "dark": "#6ea8ff" } }
```

These thirteen are yours to choose:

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

`canvas` is the floor of a page, and what lies on it is a `surface`. On a page shown as a sheet, both are
`surface-overlay`. The [color roles](../reference/styles.md#color-roles) say what each is for.

What you leave out comes from LingXia's own theme and goes with what you write. If you write only a
`surface`, the page, its lines and its text go with it. A state such as `danger`, a chart color or a
color of your own never changes the page.

## Use a bright color on buttons

A bright accent darkens in light so links stay readable. To keep buttons closer to the color you chose,
set `accent-solid` too.

```json
{
  "accent": "#ff6a00",
  "colors": { "accent-solid": "#ff6a00" }
}
```

With one `accent-solid`, buttons use the same text color in light and dark. The fill may darken slightly
so white text reads even when you hover or press. When near-black text needs at most half as much change,
the buttons use it instead. Here the fill stays `#ff6a00` with near-black text in both looks.

The same rule applies to `danger-solid`. Your editor lists the other computed colors you can set.

## Color your charts

`chart` is a list of up to eight, the first series first. LingXia adds what is missing:

```json
{
  "accent": "#2563eb",
  "colors": {
    "chart": ["#2563eb", "#c2410c", "#0f766e"]
  }
}
```

`hue`, the colors of tags and avatars, is written the same way. With two looks, each has its own list:

```json
{
  "colors": {
    "chart": { "light": ["#1d4ed8", "#b45309"], "dark": ["#8ab4ff", "#fbbf24"] },
    "hue": ["#2563eb", "#c2410c", "#0f766e"]
  }
}
```

## Add a color of your own

Give it a name and say what it is for with `use`:

```json
{
  "accent": "#2563eb",
  "colors": {
    "brand-band": { "light": "#1d4ed8", "use": "fill" },
    "trend-up":   { "light": "#0f7b3f", "dark": "#5bd28a", "use": "text" },
    "route": {
      "light": "#0f766e", "use": "graphic", "on": ["surface", "surface-sunken"]
    }
  }
}
```

It is then a class like any other: `bg-brand-band`, `text-trend-up`, `border-route`. In a `style`, it is
`app.route`.

| `use` | For | The build checks |
| --- | --- | --- |
| `text` | words | 4.5:1 on its grounds |
| `graphic` | a line, a dot, a bar | 3:1 on its grounds |
| `fill` | a ground with text on it | that its text, `text-on-brand-band`, reads on it |

These numbers are the contrast between the color and what is behind it. `on` names the grounds you draw
it on. Without it, they are `canvas` and `surface`.

The text on a fill is chosen so that it can be read. To choose it yourself, add `on-` and the name as one
more color:

```json
{
  "colors": {
    "coral":    { "light": "#ff7a59", "use": "fill" },
    "on-coral": "#180805"
  }
}
```

## Corners, text and space

`radius` is the corner of buttons and fields (`rounded-lg`), from 0, which is square, to 24. The smaller
and larger corners follow it:

```json
{
  "accent": "#2563eb",
  "radius": 16
}
```

The other sizes have the names of their classes:

```json
{
  "font": { "sans": "./fonts/brand.ttf", "mono": "system" },
  "text-size": { "sm": "14/20", "base": "16/24", "lg": 18 },
  "radius": { "lg": 12, "xl": 16 },
  "spacing": 4,
  "duration": { "fast": 120 },
  "ease": { "standard": "cubic-bezier(0.2, 0, 0, 1)" }
}
```

| Key | Classes | Default |
| --- | --- | --- |
| `font` | `font-sans`, `font-serif`, `font-mono` | the font of the app, then the system's |
| `text-size` | `text-xs` … `text-4xl` | `xs` 12/16, `sm` 13/18, `base` 15/22, `lg` 17/24, `xl` 20/28, `2xl` 24/32, `3xl` 28/34, `4xl` 34/40 |
| `radius` | `rounded-sm` … `rounded-3xl` | `sm` 6, `md` 8, `lg` 10, `xl` 14, `2xl` 20, `3xl` 28 |
| `spacing` | `p-1`, `gap-1`, `h-1` … | 4 |
| `duration` | `duration-fast`, `-base`, `-slow` | 150, 200, 300 ms |
| `ease` | `ease-standard`, `-enter`, `-exit` | |
| `glass` | `glass-*`, and what is glass without asking | `"auto"`: the device decides; `"solid"` draws plain fills |

A text size is the size and the height of its line, or the size alone.

`font` has a [part of its own](#use-your-own-font).

## Use your own font

Put the file into your project and name it in the theme:

```json
{ "font": { "sans": "./fonts/brand.ttf" } }
```

All text is now drawn in it, unless a class asks for another: `serif` is the font of `font-serif`, and `mono`
that of `font-mono`. A font is a `.ttf` or `.otf` file. Its path starts from the theme file, with `./` or `../`.
In the `theme.json` of an lxapp, `font` needs `minRuntime` 0.42.

**Latin and Chinese together.** List both, the Latin font first:

```json
{ "font": { "sans": ["./fonts/brand.ttf", "./fonts/brand-chinese.otf"] } }
```

Each character is drawn in the first file that has it, and in the system's font when none does. Chinese fonts
have Latin letters too: with the Chinese font first, the other one would never be used. Quotes, ellipses and
dashes beside Chinese are drawn in the Chinese font all the same.

**Weights.** Most files hold one weight. List one file for each weight you use, or a single variable font,
which holds them all:

```json
{ "font": { "sans": ["./fonts/brand-regular.ttf", "./fonts/brand-medium.ttf", "./fonts/brand-bold.ttf"] } }
```

Give a Latin and a Chinese font the same weights. Otherwise half of a line looks bolder than the rest, and the
build warns you.

**The system's font.** A font you leave out is that of the app your lxapp runs in, when it has one. To keep
the system's, say so:

```json
{ "font": { "sans": "system" } }
```

**Size.** The files are added to your app as they are, and the build says how much that is:

```text
theme fonts add 12.3 MB
```

A Chinese font is often over 10 MB, so keep only the characters you need. A font in the theme of an app is
there once for all its lxapps.

**License.** Putting a font into an app gives it to everyone who installs the app, so its license must allow
that. The fonts of a system, such as PingFang or Microsoft YaHei, may not be packed. Many open fonts ask for
their license text to come with them.

**What stays the same.** Your pages change, and so do the dialogs and toasts over them. The terminal, WebView
pages, the title and tab bars, and what the system shows, such as its photo picker, keep their fonts.

**Widths.** The same text is wider in one app and narrower in another. Let it wrap or shorten, and do not set a
width that fits only one font.

## Fix what cannot be read

`lingxia dev`, `lingxia build` and `lingxia theme check` test whether everything can be read in light and
dark. A problem comes with its line and what to write instead:

```text
theme.json:4: text-muted is 2.22:1 on surface-sunken in light and needs 4.5:1; #656f7c is the nearest that reads
```

## Share a theme between lxapps

Put it in one file, and start each theme from it with `extends`:

```json
{
  "extends": "../shared/brand.json",
  "accent": "#0f766e"
}
```

What a file writes wins, color by color and look by look. You may leave out `accent` when the shared file
has it.

## Give a whole app its theme

An app that carries lxapps has a theme too, in `themes/` beside `lingxia.yaml`. Every lxapp without a
`theme.json` of its own takes it. It has one color more, `shell`: what the app draws around its pages,
such as the window and the sidebar.

```json
{
  "$schema": "../.lingxia/theme.schema.json",
  "accent": "#0f766e",
  "colors": { "shell": { "light": "#e6f0ee", "dark": "#13211f" } },
  "font": { "sans": "../fonts/brand.ttf" }
}
```

The font here lies in `fonts/`, beside `themes/`. It reaches the lxapps with a `theme.json` too, unless they
choose a font themselves.

The name of the file is the name of the theme. `lingxia.yaml` says which one the app wears:

```text
themes/ocean.json      theme: ocean      # in lingxia.yaml: the one this app wears
themes/forest.json     lingxia dev --host-theme themes/forest.json   # the other
```

### See an lxapp in the theme of its app

A new lxapp follows the app's theme, including its fonts. Run `lingxia theme new` in the lxapp to give its
pages their own colors.

Without an lxapp theme, `lingxia dev`, `lingxia theme preview` and `lingxia theme check` use the first
available host theme from this list.

1. the theme of the template that the lxapp was created from,
2. the theme of the app project that the lxapp lies in,
3. LingXia's own.

A template names its theme in `lingxia-template.json`, and the font files lie beside that theme:

```json
{ "host": { "theme": "host/theme.json" } }
```

In the installed app, the host supplies the theme. To try another file for one session, use
`lingxia dev --host-theme brand.json`. The terminal says when it uses the template's file or yours.

## Let people choose the theme

The [Control app](https://www.lingxia.app/guide/control-app/) can change the theme of the whole app. To let everything follow one color, set the
accent and turn the rest to `"auto"`:

```ts
import type { ThemeFile } from '@lingxia/logic';

const theme = lx.control.preferences.theme;
const choice: ThemeFile = { accent: '#0f766e', colors: { '*': 'auto' } };
const sample = theme.check(choice);
if (!sample.problems.length) await theme.set(choice);
```

`check` says what the colors would be and whether they can be read, without changing anything. `set`
saves the choice and updates the open pages. `set('auto')` goes back to the theme of the product. The
details are [below](#the-theme-api).

## Details

### `"auto"`

- A color you leave out stays what the file you extend says, or LingXia's. `"auto"` makes it anew, as if
  no file named it in that look. The rules for a color that is named only in the other look still apply,
  also for the accent.
- With `"auto"`, the six grounds (`canvas`, `surface`, `surface-raised`, `surface-sunken`,
  `surface-overlay` and `shell`) take a light tint of the accent. `shell` then follows the final canvas:
  a step darker in light, and lighter in dark, where its hue shows.
- It also works for a `chart` or `hue` list, one entry of it, or a label. A color of your own needs a
  real color.
- `"*": "auto"` inside `colors` does this for every built-in color there, in both looks. `"*"` takes
  nothing else. A color beside it wins in each look you name. The `accent`, your own colors and their
  labels stay. A file that extends this one starts from the result.

### High contrast

It is made from light and dark. There, one of your colors may get lighter or darker so that everything
can be read. In light and dark, a look you named never moves. `lingxia theme check` tests high contrast
too.

### Names you may know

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

### Rules for your own colors

- A theme has at most 32. A name is lowercase words with dashes. It cannot begin with one of LingXia's
  words, such as `accent-` or `text-`: write `warm-accent`, not `accent-warm`.
- `on` takes `canvas`, `surface`, `surface-raised`, `surface-sunken`, `surface-overlay`, `media-canvas`
  and every color that ends in `-soft`. `canvas` and `surface` include `surface-overlay`, since any page
  may open as a sheet.
- For something fainter than 3:1, such as the grid of a chart, use `line`.
- A color that lets its ground through, such as `#0f766ecc`, is used exactly as written, so it must name
  both looks.

### `extends`

- A new color takes along what is made from it. A new `accent` also makes `accent-solid`, `accent-soft`,
  `on-accent-soft` and `focus` anew. A new `danger` makes `danger-solid` and `danger-soft`.
- A list and a color of your own are replaced whole.
- A shared file may hold `shell` for an app that starts from it. An lxapp ignores it there.

### Themes of an app

- An app ships only the theme it wears. The others in `themes/` are checked, and you can try them with
  `--host-theme`.
- A theme that others start from goes one folder deeper, such as `themes/shared/brand.json`. Its
  `$schema` is `../../.lingxia/theme.schema.json`.
- `lingxia.yaml` names a theme, `ocean`. A theme file names a file, `./ocean.json`.
- On macOS, the system's material shows faintly through the sidebar, and `"glass": "solid"` makes it plain
  `shell`. On Windows, the sidebar of an app with a theme is always plain `shell`.

### What the check also says

A build warns when two of your colors look alike, and says which color sets them apart.
`lingxia theme check` also says what became of each color you wrote once, which of LingXia's own moved to
go with yours, and what it notes about them.

### The theme API

`lx.control.preferences.theme` works in the Control app and in control surfaces. An accent alone keeps
the grounds and charts of the product; that is why the example adds `"*": "auto"`.

**`check(choice)`** returns plain data, which you can pass to a page's `set` or to `JSON.stringify`:

- `colors.light` and `colors.dark` show normal contrast, also when the app uses high contrast. You can
  use them, and `suggested`, directly as colors in a View.
- `settings` has every size. Read `text-size` as numbers without units, with a slash between size and
  line height.
- `problems` name a color and a look, or a setting such as `radius.lg`. The color to change may be the
  ground, so tell people about the pair: "`canvas` and `text`".
- A warning that the accent looks like a state color never stops you from saving.

**`withColor(choice, { color, look }, value)`** returns a copy with one color changed:

```ts
theme.withColor(choice, { color: 'chart-3', look: 'dark' }, '#6ea8ff');
```

- Use the same names everywhere, such as `accent`, `chart-3`, `coral` or `on-coral`.
- Without `look`, it changes both. One accent or state color is then fitted to each.
- `null` removes a change. `changed.light` and `changed.dark` list what can be removed: the colors that
  the choice itself writes, not those computed from them or reset by `"*"` alone. A color removed beside
  `"*"` goes back to LingXia.
- Lists, and the `use` and grounds of your own colors, stay as they are.
- For another setting, spread the choice: `{ ...(choice === 'auto' ? {} : choice), radius: 12 }`.

**`repair(choice, { keep })`** changes what cannot be read and keeps one color:

```ts
theme.repair(choice, { keep: { color: 'accent', look: 'light' } });
```

- It returns `{ theme, moved }`. Pass `theme` to `set`. It returns `undefined` if a value is no color or
  the kept color cannot stay exactly as it is.
- `moved` lists what it changed or took out, as `{ color, look }` or `{ setting }`: grounds first, then
  texts, the accent and the rest. A choice without problems comes back unchanged, with an empty list.

**`set(choice)`** takes up to 64 KB, saves it as given and updates open pages in the order of the calls.
An lxapp with its own `theme.json` keeps that. An empty choice also goes back to the product's theme, and
reads as `'auto'`.

**`get()`** returns what was set, without a name or an id. Keep those yourself, in the app's storage.
After an update of the product, a saved choice may no longer pass `set`, and the product's theme then
shows. So check a choice before you offer to undo to it, and offer `set('auto')` if it has problems.
