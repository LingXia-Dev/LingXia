# Liuli

Liuli (琉璃) is LingXia's design system for GPU pages. Its components are `@lingxia/view` TSX and
Tailwind classes, compiled with your pages and drawn natively on iOS, Android, HarmonyOS, macOS and
Windows: the same component is the same pixels and the same accessibility tree everywhere, with no
browser underneath.

Status: 0.x. A minor release may change a contract; its notes say so.

## Packages

| Package | What it holds |
| --- | --- |
| [`core`](core) · `@liulidesign/core` | Actions, fields, selection, overlays, navigation, lists and tables, feedback, media, conversation |
| [`charts`](charts) · `@liulidesign/charts` | Stat, Sparkline and fourteen charts (line, bar, pie, scatter, heatmap, radar, Sankey, treemap, funnel, gauge, boxplot, candlestick, waterfall, overview), each with a spoken summary |
| [`jinshu`](jinshu) · `@liulidesign/jinshu` | Jinshu (锦书), a block document that people and agents edit together |
| [`huaping`](huaping) · `@liulidesign/huaping` | Huaping (画屏), a hand-drawn whiteboard that people and agents draw on together |
| [`huaping-font`](huaping-font) · `@liulidesign/huaping-font` | A handwriting font for Huaping's boards, for Latin and Chinese |
| [`gallery`](gallery) | The lxapp with a page per component; its `zz-tests` are the device specs |
| [`themes`](themes) | Theme packs beyond the default, such as `warm` |

Each package is source: no build step, no stylesheet import, no provider. Colors come from the app's
theme roles, and every visible or spoken string is a prop or a catalogue word the app can override.

## Working on it

```sh
# in packages/liuli/core (charts, jinshu and huaping are the same)
npm test                  # every component's unit tests, in Node
npm run check             # icons, conventions, generated docs, types, gallery pages
npm run generate          # after a .doc.ts change: catalog.json, docs/, gallery pages

# words live in i18n/liuli/{en,zh}.json; from the repository root
lingxia gen i18n --no-rust --no-android --no-ios --no-harmony --no-view

# the gallery in the desktop Runner, then drive it
cd packages/liuli/gallery && lingxia dev -p macos
lxdev test zz-tests/gallery.test.ts

# typesetting with and without each of its parts, side by side; --blind hides which is which
node packages/liuli/scripts/typesetting.mjs
```

A component lives in one folder: `X.tsx`, the recipe (`X.recipe.ts`, every class it draws), the doc
(`X.doc.ts`, read by people, the gallery and agents), examples and tests. A class change also
refreshes the View's real-app class snapshot in the same commit.

## Astryx

Liuli started from [Astryx](https://github.com/meta/astryx), Meta's open-source React design system,
and still measures itself against it: every part Astryx offers, Liuli offers too, unless the host
shell, Tailwind on `<view>` / `<text>`, or a View mechanism already covers it. From Astryx it takes
its range of components, the `is*` / `has*` prop vocabulary, and the idea that each component's doc
(anatomy, keyboard, contrast, guidance) is data that agents read as well as people.

Where Liuli differs, on purpose:

- One renderer on five platforms, not the DOM: native popovers, dialogs, sheets and virtualized lists
  come from the View, and touch and pointer get their own presentation of the same part.
- State in the View: `bind` to a local cell, `clickAction` / `changeAction` for a Logic call that
  shows busy and failure without app code.
- Fewer, sharper concepts: one Combobox for searching and complex pickers, one card group for
  single and multiple choice, a composed Tooltip rather than a `tooltip` prop on every part.
- App chrome (tab bar, navigation stack, pull to refresh) belongs to the host shell, not to the page.
