# GPU View styling and motion

Classes, style keys and what each refuses: `lingxia api class <family>` (`lingxia api class bg`),
`lingxia api <style key>` (`lingxia api cursor`). This page holds what a lookup cannot show.

## Colours and steps

- Style with complete Tailwind classes. `style` (CSS-named: `backgroundColor`) is only for values computed at
  render time; a `style` of fixed values warns `VIEW_STYLE_STATIC`. Each element accepts only styles it renders.
- RTL: use `ps`/`ms`/`start-`/`text-start`; they mirror with `env.direction` or a `dir` prop. Mirror icons with `rtl:-scale-x-100`.
- One colour grammar everywhere (classes, `style`, gradients, vectors, canvas, theme): any CSS colour,
  `light-dark()`, `color-mix()`, a role (`accent/12`) or `app.<name>`; `rgb(from …)` is refused.
  A bad literal fails the build (`VIEW_COLOR`); a bad run-time value is dropped and logged, which fails `lxdev test`.
- Prefer theme roles to fixed colours; roles follow appearance, so `dark:` on a role fails (`VIEW_COLOR`):
  - grounds: leave a `<page>`'s own background out: its floor is `canvas`. Cards and fields on it `bg-surface` with
    `border-line`, lifted `bg-surface-raised`, floating `bg-surface-overlay`. On `surface-overlay`, `surface` and
    `surface-raised` have its color, so give what lies there a `border border-line`. It is the floor of a page shown
    as a float, sheet or drawer, unless the page covers the whole window or writes a background. Text `text-muted`, tints `bg-text/8`.
  - edges: `border-line` (decorative), `border-line-strong` (editors, controls), dividers `bg-line`. An edge in
    another role at an opacity fails `VIEW_CLASS_EDGE`. Inside a raised or overlay surface keep writing `border-line`.
  - `bg-accent-solid text-on-accent-solid` for pressed or switched controls; badges and labels keep `bg-accent text-on-accent`.
  - plot series `chart-1`..`chart-8`; controls over video `bg-media text-on-media`.
    Color alone is not enough to tell series apart: Liuli's `LineChart` also dashes each line, its other charts
    go by position, legend order and the readout; in your own drawing add a dash or a label. In light
    high contrast two series can look alike to a colour-blind reader.
- Type, radius, spacing and motion are theme steps: `text-sm`, `rounded-lg`, `p-4`, `duration-fast|base|slow`,
  `ease-standard|enter|exit|spring` (not milliseconds). Liuli's names come from the same ramps:
  `text-caption|footnote|body|callout|title|display`, `rounded-checkbox|segment|control|container|dialog`, `*-control-sm|md|lg`.
  Arbitrary values (`p-[13px]`) stay fixed and do not follow the theme.
- `sans-serif`/`serif`/`monospace` take the theme's faces; `system-ui`/`ui-*` stay the platform's. Undeclared families fail (`VIEW_FONT`).

## Glass

- What the framework opens and fills is glass by itself: menus, pickers, action sheets, alerts. What you place, or fill
  with your own content, is solid until you ask. Keep lists, forms and cards solid.
- Your own element: `glass-regular text-text` on a floating control, `glass-clear` over media, `glass-prominent
  text-on-accent` for the one primary action. Add no `bg-*`: it covers the glass (`VIEW_GLASS`).
- Liuli: `variant="glass"` or `"glass-prominent"` on `Button`, `IconButton`, `ButtonGroup`; `glass` on `TopBar`, `Dialog`,
  `Popover`, `SearchField`. In a glass `TopBar` leave out the buttons' `variant`.
- `glass-merge` on a parent `<view>` without glass or a background of its own joins neighboring glass controls. The device may draw any glass solid, and a page drawn on the CPU always does: check labels,
  focus and selection in both looks (`environment({ glass })` in a test).

## Theme

- `theme.json` at the lxapp root gives the lxapp its own look; `{ "accent": "#2563eb" }` is a whole theme. The
  format: [theme.md](./theme.md).
- Without a `theme.json`, pages use the host's theme ([`theme`](../../app/project.md#theme)), else the
  LingXia default.
- An app for another product's host ships no `theme.json`: its own replaces the host's whole theme.
  `lingxia dev` takes the host's from the [template](../../cli/lingxia.md#template-host).
- A colour of the app's own in the theme gives role-shaped classes (`text-trend-up`, a fill's label
  `text-on-<name>`) and style values `app.<name>`.
- `theme/index.css` (optional) holds the lxapp's own `@theme`, `@utility` and `@font-face`; the build applies it
  to every page, and a page that imports it fails (`VIEW_CSS`). The build writes the theme's steps to
  `.lingxia/theme/tokens.css`; an lxapp that depends on `@liulidesign/core` gets Liuli's names there too, and
  `@import "../.lingxia/theme/tokens.css";` in `theme/index.css` gives the editor their completion.
- A palette the host pushes wins over the theme. Host chrome around the page (bars, window floor) takes the page's palette.

## Variants and motion

- Variants: `dark:`, `rtl:`/`ltr:`, `regular:`, `motion-safe:`/`motion-reduce:`, `first:`/`last:`/`odd:`/`even:`/`only:`/`empty:`,
  `sm:`–`2xl:`, `focus:`, `focus-visible:`, `active:`, `hover:`, `disabled:`, `indeterminate:`, `placeholder:`, `backdrop:`,
  `starting:`/`exit:`, `data-*`, `has-checked:`/`has-[:disabled]:`/`has-focus:`, `focus-within:`, `group-active:`, `side-*:` on popovers.
  `*:` only places grid children; `**:`, `in-*:`, other `group-*:` and `peer-*:` fail.
- Part variants style a control's pieces: slider `track:`/`range:`/`thumb:`, switch `track:`/`thumb:`; a state goes first
  (`active:thumb:size-4`); `checked:` works only before a part (`checked:track:bg-success`).
- `translate`/`rotate`/`scale` are static and state variants may set them; skew and 3D fail.
- `transition-*`/`animate-*` animate paint and transforms only; gradients and `scale-0` jump. A box that is or holds an
  editor, scroll or slider may only translate. `starting:`/`exit:` animate enter and removal; `transition-layout` animates
  position; `transition-[d]` morphs a `<vector>`'s paths between sources with the same commands (pair by `key`).
- `ease-spring`/`ease-spring-bouncy` time a transition by a spring; `duration-*` stays the knob.
- Utilities that would draw nothing (filters but `blur-*`, text shadows, outlines) fail naming what to use.

## Low-end devices

[Without a GPU](./authoring.md#without-a-gpu), as on TV boxes, old 32-bit phones and any `gpu: false` build, the CPU draws every pixel that changes: a frame at
60 fps has 16 ms. Only what moves, or lies over or under it, is drawn again, so cost counts while scrolling
and animating. Measured on a 1 GHz Cortex-A53 TV, ms a frame for a box covering most of a 1080p screen:

| Use | ms |
|---|---|
| Freely: solid and translucent colours, rounded corners, `shadow-*`, upright photos, any linear gradient | 2–6 |
| Sparingly: a screen of text; `opacity-*` on a box with children | 11; 17 |
| Not under or in anything that moves: `mask-*`; `backdrop-blur-*` | 25; 27–34 |
| Small or never: `blur-*`; a photo at an angle (`rotate-*`) | 60; 190 |

- For glass over a photo, put a translucent colour (`bg-surface/80`) without the blur; for a dimmed box, give its
  colours an alpha instead of `opacity-*`; for a faded scroll edge, lay a gradient of the page's colour over it.
- Ship photos at the size they are shown: a 3840×2160 JPEG takes 1.4 s to decode there, whatever its box.

## Drag and snap

- Scroll snap: `snap-x`/`snap-y` on a `<scroll>` or `<List>`, `snap-start|center|end` on children; every snap is mandatory.
  Pager: `<scroll snapBind={page} className="overflow-x-auto snap-x snap-always">`; `snapBind` is the resting page, two-way.
- `drag="x|y" dragSnapPoints={[0, 120, '50%']}` lets the finger move an element; it springs (its
  `transition-transform duration-* ease-spring`) to the nearest point, a flick one on. `snapBind={cell}` is the point's
  index (setting it springs there). Needs `aria-label`: screen readers and arrow keys step it. A same-axis scroll inside
  it scrolls only once it is fully open. On desktop a two-finger trackpad swipe drags it too (momentum = flick); a mouse wheel never does.
- Swipe row: `<button drag="x" dragSnapPoints={[0, -144, '-100%']} aria-actions="archive-1 delete-1">` over `<button id="archive-1">`s;
  screen readers get those as the row's actions; tests call `locator.performAction('Delete')`.
- Sheet detents: `<dialog drag="y" dragSnapPoints={[0, '50%', '100%']} snapBind={detent}>`; resting wholly off screen is a close request (`reason: 'drag'`).
- Non-modal sheet: `<popover mode="manual" role="dialog" drag="y" …>`, no scrim; resting off screen closes nothing, so close it from `onSnapIndexChange`.
