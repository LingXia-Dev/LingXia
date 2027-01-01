# theme.json

The look of an lxapp (`theme.json` beside `lxapp.json`) or a host (`themes/<id>.json`). One line is enough; everything
left out is computed or LingXia's. Run `lingxia theme check` after every edit: it names each problem with its line and
what to write.

- `lingxia theme preview [FILE] [--shots DIR]` shows a sample in the desktop Runner. Without FILE it uses the app or lxapp
  theme here, a plugin's or lone `theme.json`, or LingXia's own. Pick a phone for the narrow layout.
  Only the app's window uses `shell`. Save the theme or a file it extends to update the sample.
  A failed check leaves the last good theme visible. Use `lingxia dev` for your pages.
- Pages follow the app's theme by default. Run `lingxia theme new` in the lxapp to replace it with `theme.json`.
- In an lxapp, `lingxia dev` takes the host theme from `--host-theme FILE`, then the template, then the enclosing app,
  then the default. The log names a file you or the template supplied.

```json
{
  "$schema": "./.lingxia/theme.schema.json",
  "accent": "#2563eb",
  "colors": {
    "canvas": { "light": "#f7f8fa", "dark": "#0c0e12" },
    "danger": "#be2440",
    "chart": ["#2563eb", "#c2410c", "#0f766e"],
    "brand-band": { "light": "#1d4ed8", "use": "fill" }
  },
  "radius": 12
}
```

Leave a color out and it stays what the file you extend says, or LingXia's. Write `"auto"` and LingXia makes it, as if no
file named the color in that look. The usual rules for a color named only in the other
look apply, including for the accent. The six grounds (`canvas`, `surface`, `surface-raised`,
`surface-sunken`, `surface-overlay`, `shell`) then take a light tint of the accent.
Use `"auto"` on a list or an entry too. A color of your own needs a CSS color.
To follow one accent throughout, write `{ "accent": "#0f766e", "colors": { "*": "auto" } }`.
`"*"` takes only `"auto"` and resets every built-in color under `colors` in both looks.
A color beside it wins in each look you name. The accent, your own colors and their labels
stay. A file extending this one starts from that result.

- One color is enough: it is fitted to light and dark. A look you name (`{ "light": … }`, `{ "dark": … }` or both) is used
  exactly; a look left out is filled in; high contrast is made from both and may move it.
- Grounds, lines and text always name their look: `canvas`, `surface`, `surface-raised`, `surface-sunken`, `line`,
  `line-strong`, `text`, `text-muted`, `text-faint`. States take one color: `danger`, `success`, `warning`, `info`.
- Buttons use `accent-solid`. In light, the accent darkens only enough for white text. Pale accents keep dark text.
- A single `accent-solid` or `danger-solid` gets one label in both looks. White wins unless the largest fill
  adjustment for near-black is at most half the largest for white. `lingxia theme check` shows `accent-solid` and its text.
- You may also set `accent-soft`, `on-accent-soft`, `focus`, `surface-overlay`, `danger-soft`, `success-soft`,
  `warning-soft`, `info-soft`, `shadow` and `scrim`. Other computed roles are refused.
- `chart` and `hue` are lists of up to 8, in order, or one list for each look:
  `"chart": { "light": ["#1d4ed8", "#b45309"], "dark": ["#8ab4ff", "#fbbf24"] }`. Chart colors are for marks; a `<text>`
  in one is moved until it reads.
- Your own colors (≤32) need `use`: `text` (4.5:1), `graphic` (3:1) or `fill`, and may name the grounds they are `on`
  (left out: canvas and surface; either includes `surface-overlay`, for a page that opens as a sheet). One with
  transparency names both looks. A fill's text is chosen to read; `"on-<name>": "#fff"` sets it. A name must not begin with a word of
  LingXia's (`accent-`, `text-`, …) or make a class Tailwind has.
- `radius` 0–24 sets every corner, `{ "lg": 12 }` single ones. `text-size` `{ "base": "16/24" }`, `spacing`,
  `duration` `{ "fast": 120 }` in ms, `ease` `{ "enter": "ease-out" }`. `"glass": "solid"` turns glass off for the whole
  lxapp.
- `font`: `{ "sans": ["./fonts/Latin.ttf", "./fonts/Han.otf"], "mono": "system" }`, files relative to this one and tried
  in order for each character. Latin first, because Chinese fonts contain Latin letters; give both the same weights. A key
  left out is the host's font in an lxapp, whose `font` needs `minRuntime` 0.42, and the system's in a host, which needs
  none.
- `"extends": "../shared/brand.json"` starts from a file; what this one writes wins, and a new color takes along what is
  computed from it.
- `shell`, the ground around pages, is for a host's theme only.
