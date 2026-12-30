# theme.json

The look of an lxapp (`theme.json` beside `lxapp.json`) or a host (`themes/<id>.json`). One line is enough; everything
left out is computed or LingXia's. Run `lingxia theme check` after every edit: it names each problem with its line and
what to write.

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

- One color is enough: it is fitted to light and dark. A look you name (`{ "light": … }`, `{ "dark": … }` or both) is used
  exactly; a look left out is filled in; high contrast is made from both and may move it.
- Grounds, lines and text always name their look: `canvas`, `surface`, `surface-raised`, `surface-sunken`, `line`,
  `line-strong`, `text`, `text-muted`, `text-faint`. States take one color: `danger`, `success`, `warning`, `info`.
- Computed, and may still be written: `accent-solid` (buttons; write it to keep a bright brand color there),
  `accent-soft`, `on-accent-soft`, `focus`, `surface-overlay`, `danger-solid`, `danger-soft`, `success-soft`,
  `warning-soft`, `info-soft`, `shadow`, `scrim`. Everything else is computed and refused.
- `chart` and `hue` are lists of up to 8, in order, or one list for each look:
  `"chart": { "light": ["#1d4ed8", "#b45309"], "dark": ["#8ab4ff", "#fbbf24"] }`. Chart colors are for marks; a `<text>`
  in one is moved until it reads.
- Your own colors (≤32) need `use`: `text` (4.5:1), `graphic` (3:1) or `fill`, and may name the grounds they are `on`
  (left out: canvas and surface; either includes `surface-overlay`, for a page that opens as a sheet). One with
  transparency names both looks. A fill's text is chosen to read; `"on-<name>": "#fff"` sets it. A name must not begin with a word of
  LingXia's (`accent-`, `text-`, …) or make a class Tailwind has.
- `radius` 0–24 sets every corner, `{ "lg": 12 }` single ones. `text-size` `{ "base": "16/24" }`, `font`
  `{ "sans": "Brand Sans" }` (a declared `@font-face` or `"system"`), `spacing`, `duration` `{ "fast": 120 }` in ms,
  `ease` `{ "enter": "ease-out" }`. `"glass": "solid"` turns glass off for the whole lxapp.
- `"extends": "../shared/brand.json"` starts from a file; what this one writes wins, and a new color takes along what is
  computed from it.
- `shell`, the ground around pages, is for a host's theme only.
