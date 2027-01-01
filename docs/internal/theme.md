# Theme system

How a theme file becomes colors, lengths and timings on screen. Read before changing `lingxia-theme`, the
`roles` / `scales` lists in `contracts/view/schema.json`, scale lowering in the compiler, or the environment's
`palette` / `scales` keys. The file itself is described for people in `docs/view/guide/theme.md`, classes in
[view-styling.md](view-styling.md).

## Path

```text
theme file ──reader──▶ pack ──resolve(preferences)──▶ palette + scales ──▶ page, WebView variables, chrome
```

| Stage | Owner |
| --- | --- |
| Read, merge `extends`, fit, check | `lingxia_theme::reader`, shared by the CLI and the host |
| Resolve a pack for one look | `lingxia_theme::resolve` |
| Decide the host theme in effect | `lxapp/host_theme.rs` |
| Draw | the View renderer, each platform's chrome |

## Invariants

- Slots of `roles` and `scales` are append-only. Their indices are generated into Rust and JS, and reordering one
  breaks every shipped bundle.
- A theme change never re-runs a View. A palette repaints the committed records; scales re-resolve them and lay out.
- A build and `lingxia dev` refuse a pack with any `Problem`. A running host does not: an installed pack may be older
  than the pair it misses, so `installed` logs a `Flaw` once and draws it. Only an `Unusable` pack (does not parse,
  no accent to resolve, a scale out of range) gives way to the default.
- A page may use any CSS color, but only roles, `app.*` and `color-mix()` over them follow the theme. Liuli and kit
  use roles only. A pack color is a fixed CSS color (`parse_color`), never a role or `light-dark()`.
- The wire carries slots, never a design system's names (`text-footnote`, `rounded-control`).
- Edges come only from line roles. A border, divide, ring or outline in another role at an opacity, or a 1 px divider
  filled that way (`h-px bg-text/8`), fails with `VIEW_CLASS_EDGE`. Exempt: disabled edges, `on-media`, a tone's edge
  on its own `-soft` fill, a wide inset ring used as a pressed fill.
- A theme says of glass only whether it is drawn (`"glass": "auto" | "solid"`). The optics are the renderer's
  (`scene/glass.rs`). A pack carries `glass` only when the file says it, since a host that does not know the key
  refuses the pack.

## Whose theme

| Drawn | Theme | Look |
| --- | --- | --- |
| A page, and the chrome of that page: navigation bar, tab bar, separator, window floor | `theme_for(appid)`: the lxapp's own, else the host's, else the default | the page's |
| Product chrome on desktop: window ground, sidebar, rail, gutters, aside | the host's, on `shell` | the host's |
| Product chrome on phones: capsule menu, scrim and grabber of a sheet, side panel bar, browser bars | the host's | the lxapp's under it |
| Dialogs drawn by the host | glass mode and accent of the lxapp | the page's |

- An lxapp's theme is `theme.json` at its root. The host's is `themes/<id>.json` beside `lingxia.yaml`.
  No other config holds a color.
- `theme check` and `dev` report each bundled lxapp that replaces the selected host theme once.
- In an lxapp, `theme check`, `theme preview` and `dev` resolve the same theme unless a session overrides it.
- Only the CLI carries the prebuilt preview lxapp. It has no theme of its own, so the dev host theme watcher supplies every look.
- A page's lease registers the lxapp's pack under the worker before the page's host reads it. The pack stays while any
  page of that worker lives, so a relaunch that replaces pages keeps it.
- `Appearance::host_roles_changed` tells a host that its theme or the contrast changed. Chrome on screen reads its
  roles again.

### A person's own theme

`lx.control.preferences.theme`, for the Control app and control surfaces only.

- The base is the product's theme, the one a dev session puts in its place, or the default. The person's choice extends
  it, and only the choice is stored.
- It is fitted before the first appearance is published. If it no longer fits, it stays stored, `get` still returns it,
  and the base is in effect.
- Writers hold one lock through the push to the pages. A page releases its locks before it calls the View.
- `host_theme_pack()` is the one snapshot for page seeds and chrome. The seed is only a page's start; later revisions
  come through its queue, and attaching takes the last one.
- `check` returns plain data. `repair` moves what does not go together, checks the whole result, and never moves the
  color in `keep`. Its `moved` leaves out colors that look as they did. `withColor` splits a color fitted to both looks
  before it changes one, and completes lists and own colors from the merged theme.

### Appearance and the page pin

Appearance (`auto | light | dark`) and contrast (`auto | more`) are the host's, set through `lx.control.preferences`.
A page reads only the effective values in `env`, never which theme is active.

A page may pin its own `light | dark`, for a scene whose brightness the theme does not decide. It cannot pin contrast.

- `page_appearance(path)` answers for every reader: `env`, palette, bars, capsule, status bar glyphs, floor, WebView
  variables and `prefers-color-scheme`. A reader that asks the lxapp instead shows a mismatched bar.
- The pin holds from the first frame. Chrome switches with the front page, and an interactive back gesture keeps the
  outgoing chrome until it commits.
- A host change does not reach a pinned page but does reach the pages below it, so a pop never shows a stale look.
- What the framework opens from the page follows the pin. System pickers follow where a window can have its own style
  (iOS, not Android). The Android keyboard follows its own theme. In `regular` layouts the status band and side column
  keep the sidebar's color.
- In tests `view.environment({ appearance })` on a pinned page is refused, its other keys apply, and `theme` is always
  refused. `lxdev simulate set --appearance` just does not reach a pinned page.

## File

- One color is enough. A look that is named is used exactly, a look left out is filled in. Grounds, lines and text
  name their look. No key names a high-contrast look.
- A file writes what a person chooses, and the computed roles listed in `COLORS` of `reader/file.rs`. Another role is
  refused with what to write instead. A color of the app's own has `use`, which tells it from a mistyped role.
- `extends` merges files, not packs: color by color and look by look, before anything is computed. Lists and own colors
  are replaced whole. A written color takes along what is computed from it (`accent`: solid, soft, label, focus);
  in that look it is made again, never filled in from the base's other look. A theme with its own `canvas` in a look
  does not take the base's `shell` there.
- `"auto"` clears a color in that look before fitting, as if no file had named it; `"*": "auto"` clears all inherited
  roles and lists before its siblings apply. The merged theme keeps the automatic grounds for later files.
- Names are hyphenated like the classes they set. `duration` carries no `Ms`: its keys are the classes.
- `lingxia.yaml` names a theme (`ocean`), a theme file names a file (`./ocean.json`).
- The CLI's schemas are generated from `contracts/view/theme-file.mjs`; a test keeps their keys equal to the reader's.
- The compiler reads no theme file. The CLI resolves the app's own colors, hands them over, and leaves them in
  `.lingxia/theme/looks.json` for unit tests, which read the names from the theme files.

## Fitting

What nobody wrote gives way to what somebody wrote (`give_way`). A theme is refused only when two written colors, or a
written color and a ground nothing fits, do not go together. `extends` counts as written.

1. **Grounds.** In a look with a written color, the default grounds keep their step from a written one and move off a
   written text or line: further into their look, and only while half the step to each neighbor stays. No other color
   moves them. The sunken ground and the lines take the tint of a changed `surface`.
2. **Lines, texts and states** are fitted to the grounds, in lightness only, the three texts a visible step apart.
3. **One color for both looks** (`fit`) keeps its value where it passes and moves in OKLCH lightness where it does not.
   A hue is fitted to its own tint too. A translucent color cannot be fitted and names both looks.

Automatic grounds take the accent's hue. In light they keep their lightness. In dark, where a near-black shows no hue,
they are lifted (`DARK_LIFT`), and the shell stands over the final canvas (`DARK_SHELL`) instead of a step under it.
They keep clear of written inks; an ink that reads on no ground of the look is reported and does not move them.

A theme that writes nothing in a look ships the defaults untouched. `packs/warm.shipped.json` records what Liuli's warm
ships as, so that a change shows in a diff (`LINGXIA_BLESS=1` on the CLI's theme tests writes it anew).

## Roles

| Tier | Meaning |
| --- | --- |
| authored | Surfaces, lines, text, `danger`, `success`, `warning`: what a pack writes beside an accent |
| fixed | `scrim`, `shadow`, `media`, `on-media`, `knob`, `media-canvas`: written, or from the pack's dark canvas or the default |
| derived | The accent family, status fills and marks, info, hues, charts, `focus`, `selection`, `surface-overlay`, `shell` |

`resolve` computes each derived role a pack does not write, in OKLCH, so that it passes its pairs. A written one is used
as written and held to the same pairs. Add a role only when a component needs a color that no role with a passing pair
carries.

- **`accent-solid`** starts from the accent seed. In light, darken it only until white reads at 4.5:1.
  In dark, use the lightest tone that carries white at 4.8:1. A pale seed keeps its color under near-black text.
- **One `accent-solid` or `danger-solid` for both looks** gets one label. For white and for near-black, find the
  nearest fill in each look that keeps the label at 4.5:1 at rest, on hover and when pressed. A passing fill costs
  zero. Compare each label's larger OKLab distance from the written fill. Choose white unless near-black needs at
  most half the move. A fill named for a look stays exact and gets its own readable label. Refuse it if neither
  direction for the press works. A label written in a pack takes precedence.
- **High contrast** keeps button text at 7:1 in all three states. The fill must stand at least 3:1 off each of
  `surface` and `canvas`, and at least as far as in the normal look. Fall back to the high-contrast `accent`,
  increasing its contrast on the button if needed. Choose the knob against the final fill.
- **Hues** avoid the chart colors and yield to a status color they would read as.
- **`selection`** is 3:1 off `surface` and `canvas`, or as far as `text` still reads on it at 4.5:1; on
  `surface-overlay` 1.5:1 is enough. Under 1.5:1 the check blames `text` or the ground, never the accent. A written
  selection is held to 3:1.
- **Charts** are marks, 3:1. Text in a chart color is painted in the internal `chart-N-text`, through `Palette::ink`
  alone. A vector, a canvas or a `role="img"` box keeps the series.
- **`line`** has a pair with `surface-raised` (1.1:1) for WebView pages, whose CSS has one line for every ground. The
  View draws `line-on-raised` there (1.3:1).
- **Prominent glass** is the accent with `on-accent` ink. Over a node's own `glassTint` only the literal `on-accent`
  becomes black or white, where it misses 4.5:1.

### Grounds

`canvas` is a page's floor, `surface` lies on it, `shell` is what the product draws around pages. `surface-overlay` is
everything that floats: a dialog, a menu, and the floor of a page shown as a float, sheet or drawer (the core tells the
View by `floats`), unless the page covers the window or writes a background.

- On `surface-overlay`, `surface` and `surface-raised` take its color, since in dark both are darker and a card would be
  a hole. What lies there needs `border border-line`. Lines and `danger` have a pair of their own there.
- That rule is one table, `surfaceRoles` in `contracts/view/generate.mjs`, from which `Role::under` and `roleUnder` are
  written. The scene resolves every role under its nearest surface; another ground, such as `surface-sunken`, ends it.
  A component never chooses.
- What shows on `canvas` shows on `surface-overlay` at the same figure. A derived color is fitted to the overlay; from a
  written one the derived overlay backs away, no further than `surface`, and `advise` names the color.
- No host picks a color for what it shows under a page. It asks `theme::floor_of(appid, shown)`, again on every change
  of scheme, theme, contrast or place; `role_of` gives the line and shadow of a card. On macOS WebKit always draws a
  base of its own under a WebView page.

### Shell

`shell` has `scope: "host"`.

- No page can name it: the color grammar and the WebView build refuse it and say what to use, and it is absent from
  `ColorRole`, the classes, `--lx-<role>` and the palette page tests read.
- An lxapp's theme that writes it fails the build. From an installed lxapp it is dropped (`lxapp_pack`).
- Unwritten and not automatic, it is a step under `canvas`, less where a written color could not hold its pair. The
  accent the engine derives is fitted to it, so a page and the shell around it share one accent.
- Rows and dividers on it are steps of the ground itself (`ThemeLooks::on_ground`), not roles, so it may be lighter or
  darker than the page. `line` therefore has no pair with it.
- The hairline round a page card is `line`, absent where the two grounds stand 1.2:1 apart (`page_edge`). High contrast
  always draws it.

## Checks

| Call | Says | Heard in |
| --- | --- | --- |
| `check` | A pair of the schema's `on` lists misses its contrast, in either look or a written high-contrast set; the nearest color that passes | build, `dev`, `lingxia theme`, crate tests |
| `check_high_contrast` | The boost missed a pair: a fault of the derivation, not of the theme | a note of `lingxia theme check` |
| `advise` | Passes but may not be meant: look-alikes, series a color-blind reader confuses, weak accent text, a flat or falling ladder | build and `dev` for written colors, the rest a note |
| `advise_host` | `shell` looks like `canvas` | hosts only |

- High contrast is a boost inside `resolve`, not a second palette: there a written color moves too, and every pair
  holds. Of an app fill and its written text the fill moves first.
- `theme/build.rs` in the CLI turns problems into lines of the file: one per color that has to move, with a value that
  passes all it misses, under `extends` with its file (`Problem::places`), all in one run. Where no value of the blamed
  color passes, the line gives one for the color in its way.
- `shell` pairs are reported only for a pack that wrote it. A pack writes no hover, pressed or internal role, and an app
  color's `on` takes only opaque grounds (`Role::is_ground`).

## Scales

`schema.json` lists the slots in seven families: `type`, `leading`, `radius`, `space`, `duration`, `ease`, `em`. `em` has
no value in a pack: it stays a reference until layout knows the node's font size.

- **Compile.** Every Tailwind scale variable is `scale(<slot>)`, appended after project and package tokens so that
  nobody pins a step to a number. `step`, `n × step` and `n × step + constant` lower to `[slot, times, plus]`; two
  steps, a step times or over a step, or `min`/`max` over steps fail with `VIEW_SCALE`. Literals (`p-[13px]`) do not
  follow the pack. Percentages lower to `widthPercent`.
- **Decode.** Fields in `scaledFields` accept a reference when the page sets `scaleRefs`. The slot's family is checked
  against the field. References resolve once, at commit; the record keeps the number and the slot.
- **Change.** A push re-resolves every record, clears the text cache, drops the retained layout and invalidates list
  measurements, like a change of text scale. The device's text scale applies after the type step. A running
  transition keeps its timing.

## Fonts

- **What a pack says.** `font.sans`, `serif` and `mono` are what `sans-serif`, `serif` and `monospace` draw in: packed
  files (`theme-fonts/<sha256>.ttf`), in the order a character is looked up in before the platform's fonts, or
  `system`. `system-ui` and `ui-*` stay the platform's, and a stylesheet's `--font-sans` comes before the theme.
- **Three kinds of file.** A theme file has a `Source`, a pack a `PackedFont`, a page a path of its device; the types do
  not mix. A pack that names anything but a packed font does not parse: LingXia's theme is worn instead. `Worn` is a
  pack with the files the host looked up beside it, and a View takes files from there alone.
- **Which.** Each key by itself: the theme the page wears, then the host's, then the platform. Colours are not filled in
  this way, since they only work as a set. `system` is an answer, so it opts out. A plugin without a theme wears its
  caller's. The host fills its fonts in (`with_host_fonts`); a page never learns where they are or that they are the
  host's.
- **0.41 packs** write all three keys in `type.family`: `system` there counts as not written, a name is a face the lxapp
  declares with `@font-face`. No build writes `type.family` any more, and an lxapp's `font` needs `minRuntime` 0.42,
  because an earlier host cannot read such a pack.
- **What ships.** The files of the chosen theme, each content once; the others in `themes/` are only checked. A file has
  to lie in the project of its theme, links followed. An lxapp does not carry the files of a theme it extends outside
  its folder: such a key counts as not written, and nothing looks for its files. Fonts have no part in the 8 MB of images.
- **Whole or not at all.** A key with a file that is missing or no font draws wholly in the platform's, and one error
  says so. A key whose file is on its way does too, and every page gets its theme again once it is here.
- **Where a file is.** The host's are mapped from the package where it is a directory (Apple, Windows). Android and
  HarmonyOS copy them once into the app cache, named by content: stored uncompressed, they would grow the download and
  need a change in the host's Gradle files. In a dev session an lxapp's fonts and pushed ones are always copied, since a
  file that is saved over while it is mapped crashes the process. `Page::gpu_fonts_ready` holds a page's session until
  the copy is made, so the first frame has the font. A dialog or toast over a WebView page waits for nothing: on the
  very first launch it may begin in the system's font.
- **Memory.** Each content is mapped once for the whole process. The View keeps it weakly: the last page that draws in
  it frees it. An overlay kept hidden goes back to the default theme, so it holds no font.
- **Lines.** The first font sets the baseline of a line with a written height; without one a taller font makes its line
  taller. Digits come from the first font that has them. `“ ” ‘ ’ … —` against a Chinese or Japanese character are drawn
  in the first file that has that character, and both quotes of a pair when either is; an apostrophe is no quote. Every
  shaping path takes its ranges from `text/marks.rs`, so a caret stands where the glyphs do. How wide an ellipsis is thus
  depends on what it follows, and a longer cut can be the one that fits.
- **What does not take them.** The terminal (`terminal.json` has its own), WebView pages, native bars and sidebars,
  system dialogs and pickers, the camera, and an image preview the platform draws.
- **Left out on purpose.** `.ttc`: it holds several fonts, and a path names one. woff2: it would have to be unpacked on
  the device before it can be mapped. Downloads: the first frame would change, and offline there is none. Fonts a person
  chooses: the font is the product's. `"auto"`, back to the host's over an inherited `system`: no one has needed it.
  Fonts listed in `lingxia.yaml`: a font would be written in two places. Two fonts of one list are not matched in size.

## Delivery

The environment carries two internal keys, taken out before the View sees it: `palette`, one resolved palette for the
current look, and `scales`, `{ revision, values, families }`. The host keeps four palettes (each look, plain and high contrast),
resolved once per pack (`installed_looks`).

- Precedence: the platform's measured environment, then the latest host theme update, then the pack seeded at session
  start. Older revisions are ignored.
- An appearance or contrast change reaches the View through `ViewHost::environment_changed()`.
- WebView pages get the roles a page may name as `--lx-<role>` and the app's colors as `--lx-app-<name>`, from the same
  resolver, before the first paint and again when a load completes. `@lingxia/webview` reads only these.

## Design-system names

Liuli lists its names once, as `var()` aliases in its core `tokens.css`, which the compiler resolves to slots. A
dependency whose `package.json` declares `lingxia.names` adds its own.

- `.lingxia/theme/tokens.css` is written by every build, `lingxia gen types` and a theme save in a dev session, for a
  WebView page's Tailwind entry and editor completion. It does not decide a GPU page's values.
- The GPU compiler injects the lxapp's `theme/index.css` into every page entry. Importing it again fails with
  `VIEW_CSS`. A page may import one stylesheet of its own beside it.
