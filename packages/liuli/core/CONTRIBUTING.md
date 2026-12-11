# Adding or changing a component

## The five files

A component `X` is the folder `src/X/` with exactly these files, plus an `./X`
entry in `package.json` `exports` (the recipe stays private):

| File | Holds |
| --- | --- |
| `X.tsx` | The component and its exported `XProps` type. Prop comments become the reference. |
| `X.recipe.ts` | Class maps, `as const`; a map keyed by a prop's values is `satisfies Record<ThatType, string>`. Every leaf is one string literal. |
| `X.doc.ts` | Summary, anatomy, accessibility contract, guidance, gaps (what waits on a capability), limits (what it does not do), and the list of examples. |
| `X.examples.tsx` | One exported function per example named in the doc. The gallery shows them; the tests render them. |
| `X.test.mjs` | Node tests that build and render the examples through `src/testing/harness.mjs`. |

After editing any of them, run `npm run generate`: it rewrites `docs/X.md`, `catalog.json` and the
gallery's pages. Never edit those by hand; `npm run check` fails when they are stale.

Foundations and Patterns pages are hand-written: list each in `../gallery/guides.json` and add its
tile drawing to `../gallery/components/Specimens.tsx`; the generator adds it to the home page.

## Rules `npm run check` enforces

- Import only public `@lingxia/view` exports (in tests, `@lingxia/view/testing/wire`: the wire-level
  host, whose props are wire field names); no relative import leaves the package.
- No engine or browser globals (`globalThis`, `window`, `document`, `navigator`, timers,
  `Date`), no OS or form-factor branching (`Intl` is standard across every View engine).
- Classes come from the recipe and `cx`; no class literals in components, no template or `+`
  assembly. Recipes use logical sides (`ps`, `me`, `start-*`), theme roles and no `dark:`.
- Colors are theme roles only: no hex, color function, named color or `light-dark()` in a style,
  paint, canvas or arbitrary class value (masks excepted). Fonts are type steps and weights: no px/rem
  `text-[…]`, `font-[…]`, inline `fontSize`/`fontFamily`; canvas `font` is in `em` with a generic family.
  A color that must not follow the theme (a QR code's black on white) has `// fixed color: <why>` on
  the line above.
- A neutral state wash has two strengths: `hover:bg-text/5` and `active:bg-text/8` (keyboard focus
  washes as pressed); over a resting `bg-text/6` or `bg-text/8` fill, that fill +4 and +8.
- Layout uses `view` with flex classes, not the `column`/`row`/`grid`/`stack`/`spacer` tags.
- Props: booleans are `is*`/`has*`; no `disabled`, `checked`, `open`, `onPress`, `onClose`,
  `onValueChange`, `style`, or `left*`/`right*` names. `ref` is an `ElementHandle`, attached to the
  element a Tab reaches first (a group's own element for a radio group or tab list) as `props.ref ?? own`.

Not checked but required: every user-facing string either arrives as a prop or comes from
`i18n/liuli/` via `liuliText`; the control looks the same on every OS; no backdrop blur over
moving content; every interactive component takes a `label` as its accessible name.

- Keyboard focus follows the shape. A row takes `focus-visible:bg-text/8` with `rounded-control`
  (pull it out to the row's edges with matching negative margin and padding); a box takes
  `focus-visible:ring-2 focus-visible:ring-focus`. Never both on one control.
- A group of choices is one View composite, a container role over item roles (`radiogroup` ›
  `radio`, `menu` › `menuitemradio`): the group component provides the value through a context, the
  items read it, and the View supplies the arrow keys. Rows read as a list sit in `list` ›
  `listitem` views, which carry the position.

## Running

```sh
npm test            # Node only: compiler + testing renderer
npm run check
npm run typecheck
```

Before a commit, also build the gallery as a device attach does: `npm run build:release` in
`../gallery` (it needs the `lingxia` CLI). The release build minifies every page, which the Node
tests do not, and a page that does not survive it cannot be attached.

Node tests do not prove device behavior. Run the gallery (`../gallery`) with `lingxia dev` before
calling a change verified, and say which platforms it ran on.

Look at what a visual change does: `node ../scripts/visual-diff.mjs capture --into before` before it,
`capture` after it, then `diff --against before` draws the pages that moved, before next to after.
Capture the whole gallery this way for a renderer, theme or token change and before a release, and
look at `sheet`'s contact sheets, light and dark. Clipping, overlap and overflow belong in device specs.
