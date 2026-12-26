# Theme system

How a theme pack becomes colours, lengths and timings on a GPU page. Read before changing
`lingxia-theme`, the `roles` / `scales` lists in `contracts/view/schema.json`, scale lowering
in the compiler, or the environment's `palette` / `scales` keys. Authoring rules for classes are in
[view-styling.md](view-styling.md).

## Invariants

- A page may name any CSS colour; only roles, `app.*` and `color-mix()` over them follow the theme.
  Liuli and kit stay roles-only (their own `check.mjs`). A pack colour is any fixed CSS colour,
  parsed by `parse_color`; a role or `light-dark()` in a pack is refused.
- `roles` and `scales` in the schema are append-only slot lists. Slot indices are generated into
  Rust and JS; reordering one breaks every shipped bundle.
- Every pack that ships passes the `lingxia-theme` check: a build and `lingxia dev` refuse any
  `Problem` before the pack reaches an app.
- An installed pack may be older than the pair it misses, and a running host may be handed it again (a
  dev session whose `theme.json` was deleted), so `installed` logs a `Flaw` once and draws it; only
  an `Unusable` pack (does not parse, no accent to resolve, a scale out of range) gives way to the
  default.
- A theme change never re-runs a View. Palette changes repaint committed records; scale changes
  re-resolve them and relayout.
- Edges come only from line roles (`line`, `line-strong`). A border, divide, ring or outline
  coloured from another role at an opacity, or the fill of a 1 px divider (`h-px bg-text/8`), fails
  `VIEW_CLASS_EDGE` at build time. Exempt: disabled edges, `on-media`, a tone's edge on its own
  `-soft` fill, a wide inset ring used as a pressed fill.
- The wire never carries a design system's names (`text-footnote`, `rounded-control`); the compiler
  resolves them to slots.

## Pack

One JSON document: `appearance` (role colours for light and dark), `accent` (seed, derive), `type`
(scale, leading, family `{sans, serif, mono}`: a face the lxapp declares with `@font-face`, or
`system`; it is what `sans-serif`/`serif`/`monospace` draw in, pushed with the scales, while
`system-ui`/`ui-*` stay the platform's), `shape.radius`, `space.unit`, `motion` (fast, base, slow, easing, enter,
exit). Completion fills what a pack leaves out from the default pack built into
`lingxia-theme`.

## Roles

Each role carries a `tier`, generated into Rust and JS:

| Tier | Count | Meaning |
| --- | --- | --- |
| authored | 12 | surfaces, lines, text, `danger`/`success`/`warning`; what a pack writes with an accent seed |
| fixed | 6 | `scrim`, `shadow`, `media`, `on-media`, `knob`, `media-canvas`; written or taken from the pack's dark canvas / the default |
| derived | 53 | accent family incl. `*-solid` and its hover/pressed steps, `focus`, status on/soft/solid/mark, info, `hue-1..8` and their soft forms, `chart-1..8`, `selection`, `surface-overlay`, `shell` |

`resolve` computes every derived role a pack does not write, in OKLCH, so each passes its pairs; a
derived hue avoids the chart colours and yields to a status colour it would read as. A role a pack
writes explicitly is used as written and held to the same pairs.

A chart colour is a mark, 3:1. Where one colours text the engine paints its internal `chart-N-text`,
moved until it reads on a code block's wash and line tints. `Palette::ink` alone resolves a node's
text colour. A vector, a canvas or a `role="img"` box that names the colour itself keeps the series.

Add a role only when a component needs a colour no existing role carries with a passing pair.

### Grounds

`shell` is what the product draws around pages, `canvas` a page's floor and the native floor under
it, `surface` what lies on the floor, `surface-overlay` everything that floats: a dialog, a menu, and
the floor of a page shown as a float, sheet or drawer, unless the page covers the whole window or
writes a background. The core tells the View that it floats (`floats`).

On `surface-overlay`, `surface` and `surface-raised` have its color, so what lies there needs a
`border border-line`. In the dark both are darker than it, and a card would be a hole. The rule is one
table, `surfaceRoles` in `contracts/view/generate.mjs`, which also gives the lines and `danger` their
pair on a lifted surface; `Role::under` and `roleUnder` are written from it. The scene resolves every
role a node names (a fill, a gradient, a mark cut out in the ground's colour) under its nearest
surface. Another one, such as `surface-sunken` under a raised thumb, ends it. A component never
chooses between the two. A move between places repaints the committed records; the View does not run.

What a host shows under a page, before it draws and where it draws nothing (the band under a sheet),
is the core's answer to `theme::floor_of(appid, shown)`: the floor of that one page, with its own
theme, pin and place. No host picks a role or a colour for it. It asks again when the scheme, theme,
contrast or place changes. `role_of` gives the line and shadow of a card in the same look. A WebView
page gets the same ground, except on macOS, where WebKit always draws a base of its own under it.

`shell` has `scope: "host"` in the schema: a role only a host's theme sets.

- No page can name it. It is absent from `ColorRole`, the classes, `colors.*.on`, `--lx-<role>` and
  the palette page tests read; the colour grammar and the WebView build refuse it by name and say
  what to use. It keeps its slot in the resolved palette, for native code.
- An lxapp's own theme that writes it fails the build (`check_lxapp`); from an installed lxapp it is
  dropped before the pack is checked (`lxapp_pack`).
- Unwritten, it is a step under `canvas`, less where a written colour could not hold its pair on
  the full step. The accent the engine derives is fitted to the shell instead, so the accent of
  a page and of the shell around it are one colour.
- `check` reports its pairs only for a pack that wrote it. A pack with its own `canvas` in a look does
  not take the `shell` of the pack it is completed from, or `extends`, there.
- Rows and dividers drawn on it are not roles but steps of the ground itself (`ThemeLooks::on_ground`),
  tinted like it, so a shell may be lighter or darker than the page. A page role on it
  (`surface-raised`, `line`) vanishes on some hosts' shells. `line` therefore has no pair with `shell`.
- The hairline round a page card is `line`, and absent where `shell` and `canvas` stand 1.2:1 apart by
  themselves (`page_edge`): between two such grounds it would read as a third colour. High contrast
  always draws it.

## Resolution and proof

- `resolve(pack, prefs)`: the preferences are appearance (auto already resolved by the host),
  high contrast, optional accent (replaces the seed), text scale. High contrast is a boost applied
  here, not a second palette.
- `check(pack)`: every pair in the schema's `on` lists meets its minimum contrast, in both
  appearances and both contrast levels. Runs in `lingxia build` and `lingxia theme check`, `new`
  and `tokens` (all through the same pack loader) and the crate tests. A missed pair names the nearest
  passing value of the colour to move: the foreground, or the ground when either is derived. A role
  the pack writes is not derived any more, so its author is given a value for it. A pack does not
  write a hover or pressed fill or an internal role; an app colour's `on` takes only opaque grounds
  (`Role::is_ground`).
- A pack that does not parse says where: `light.line: #fffff is not a hex color`.
- Under `extends` the CLI names the file to edit: a value that does not parse is blamed on the file
  that wrote it, and each missed check ends with the file of every colour in it (`Problem::places`),
  a derived one with the file of the colour or seed it starts from.
- `advise(pack)`: non-failing warnings (status colour reading as a hue or the accent, written chart
  colours a red- or green-blind reader takes for one series, accent text
  below 4.5:1 on common surfaces, solid fill below 3:1, `canvas` and `surface` that look the same, a
  dark ladder that steps down, an overlay `text-faint` flattened). `advise_host` adds a `shell` that
  looks like `canvas`; an lxapp never hears of it.

## Scales

`schema.json` `scales` lists 31 slots in seven families: `type`, `leading`, `radius`, `space`,
`duration`, `ease`, and `em`; each names its pack field. `em` has no pack field and no value: it
stays a reference until layout, which knows the node's font size.

**Compiler.** The `@lingxia/view` compiler's scale theme defines every Tailwind scale variable as
`scale(<slot>)` and is appended after the project and package tokens, so it always wins: a project
or package cannot pin a step to a number. A length that is `step`, `n × step` or `n × step + constant`
lowers to `[slot, times, plus]` (`plus` in points); same-step terms fold. Two steps, a step times or
over a step, or `min`/`max` over steps fail with `VIEW_SCALE`. Literals (`p-[13px]`, inline numbers)
stay numbers and do not follow the pack. Percentages lower to `widthPercent`.

**Decode.** Fields listed in the schema's `scaledFields` accept a reference when the page sets
`scaleRefs`. The reader checks the slot's family against the field (`VIEW_SCALE: paddingTop does not take radius.lg`)
and refuses a resolved value below zero where the field forbids it (`VIEW_STYLE`). References resolve
once at commit in `lingxia-view`; the record keeps the number for layout, paint and hit-testing
and the slot beside it.

**Change.** A new `scales` push re-resolves every committed record, clears the text
cache, drops the retained layout and invalidates list measurements: the same work as a text-scale
change. The device text scale applies after the type step. Transition and animation steps resolve when they
start, so a running one keeps its timing.

## Delivery

The environment carries two internal keys, taken out before the View sees the snapshot:

- `palette`: one resolved palette for the current look. The host keeps four (light, dark and their
  high-contrast forms) and pushes the one matching `appearance` and `highContrast`.
- `scales`: `{ revision, values }`, one value per slot. Without a push, the built-in scale values.

Precedence: a value the platform's measured environment carries wins;
else the host theme update (a revision and a pack, `installed`, then resolved); else the lxapp's
pack seeded at session start. Older revisions are ignored.

An appearance or contrast change reaches the View through `ViewHost::environment_changed()` on
every platform; it repaints, never rebuilds the View.

## Preferences

The host owns appearance (`auto | light | dark`) and contrast (`auto | more`) as product
preferences, set only through `lx.control.preferences.appearance` / `lx.control.preferences.contrast` on the
Control app. Pages read only the effective values in `env` (`appearance`, `highContrast`, text
scale), never which theme is active. The environment is a struct generated from `schema.json`.
Runner: `lxdev simulate set --appearance`; tests: `view.environment({ appearance })`, which refuses
`theme`.

### Page pin

The one exception to host ownership: a page may pin its own `light | dark` (for a scene whose
brightness the theme does not decide). It cannot read or change the preference, and cannot pin
contrast: the user's contrast still picks the plain or high-contrast form of the pinned palette.

- One resolver, `page_appearance(path)` (the pin, else the lxapp's resolved appearance), feeds every
  reader of "is this page dark": `env.appearance` and the palette, navigation bar, capsule, tab bar,
  status-bar glyphs, window floor, WebView `--lx-<role>` variables and `prefers-color-scheme`. A
  reader that goes to the lxapp level instead shows a mismatched bar.
- The pin is static: chrome, floor and the first View frame are in the pinned look from the first
  frame, never one frame in the user's appearance.
- Chrome switches with the front page, at the moment it takes its other per-page values; an
  interactive back gesture keeps the outgoing page's chrome until it commits.
- A host appearance change does not reach a pinned page (no `environment_changed`), but does reach
  the pages below, so popping it never reveals a stale look.
- Framework-drawn surfaces opened from the page (capsule menu, modal, action sheet) follow the pin;
  system pickers follow where the platform allows a per-window style (iOS yes; Android's night mode
  is activity-wide). The Android keyboard never does: the IME follows its own theme.
- In `regular` layouts the status band and side column keep the sidebar colour.
- Tests: `view.environment({ appearance })` on a pinned page is refused
  (`VIEW_ENVIRONMENT: page pins appearance "dark"`) while its other keys apply, and the read-back
  exposes the pin so light/dark matrices skip. `lxdev simulate set --appearance` is not refused; it
  just does not reach the pinned page.

## Ownership

The pack belongs to the lxapp. Its root `theme.json` is completed and checked by `lingxia build`;
opening a page's lease registers it under the app session's worker before the
page's host reads it. Leases count per worker: the pack stays registered while any page of that
worker is live and is cleared when the last lease is disposed, so a relaunch that replaces pages
keeps it. An lxapp without one
uses the host pack, else the default pack.

`themes/<id>.json` beside `lingxia.yaml` is the host pack. `theme_for(appid)` is the lxapp's own
pack, else the host's, else the default. There are no colour keys in `lingxia.yaml`, `lxapp.json`
or page config.

Host chrome around a page (navigation bar, tab bar, separator, window floor) takes `surface`,
`line`, `text`, `text-muted`, `accent` and `canvas` from `theme_for(appid)` in the page's
appearance, the same way on every host. Product chrome (the desktop window ground, sidebar, rail,
gutters, aside) takes the host pack's roles, its ground `shell`, in the host's appearance: a page that pins
its own look changes the floor, not the shell around it. On phones it is the capsule's menu, a sheet's
scrim and grabber, the side panel's bar and the browser's bars, in the look of the lxapp under them.
`Appearance::host_roles_changed` tells a host that its theme or the contrast changed; chrome on
screen reads its roles again. WebView pages get the roles a page may name as
`--lx-<role>`, and the pack's app colours as
`--lx-app-<name>`, from the same resolver before first paint; `@lingxia/webview`'s canvas and
Tailwind preset read only these variables.

## Design-system names

Liuli states its names once in its core token-names list and as `var()` aliases in its core
`tokens.css` (`--text-footnote: var(--text-sm)`), which the compiler resolves to slots.
Every build (and `lingxia gen types`, and a dev session's theme save) writes
`.lingxia/theme/tokens.css` from the lxapp's `theme.json`, else the built-in pack, for a WebView
page's Tailwind entry and editor completion. `theme.json`'s `names` (a names-map file, or a package
whose `package.json` declares `lingxia.names`) adds that design system's names as `var()` aliases of
the steps. The file does not decide a GPU page's values: `scaleTheme` comes after the app's
stylesheet, so the steps stay symbolic.

The GPU compiler injects the lxapp's `theme/index.css` into every page entry. A module that imports
it again is a `VIEW_CSS` error at the importing line, and so is a page stylesheet that `@import`s it.
Beside the entry a page may import one stylesheet of its own, as before the entry was injected; a
second one fails. Each page's inputs record
holds the entry and its imports, `theme.json` and the `i18n/` files.
