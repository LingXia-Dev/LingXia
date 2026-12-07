# GPU View styling and motion

## Colours and steps

- Style with complete Tailwind classes. `style` (CSS-named: `backgroundColor`, `marginTop`,
  `gridTemplateColumns`) is only for values computed at render time; a `style` object of fixed values
  warns `VIEW_STYLE_STATIC`. Unitless `lineHeight` is a multiplier. Each element accepts only styles it renders.
- RTL: use `ps`/`ms`/`start-`/`text-start` etc.; they mirror with `env.direction` (from the
  display language) or a `dir` prop. Mirror icons with `rtl:-scale-x-100`.
- One colour grammar everywhere (classes, `style`, shadows, gradients, vector paints, plot, canvas, theme): any CSS colour,
  `light-dark()`, `color-mix()` (over roles it stays live), a role (`accent/12`) or `app.<name>`; `rgb(from …)` is refused.
  A bad literal fails the build (`VIEW_COLOR`); a bad run-time value is dropped and logged, which fails `lxdev test`.
- Prefer theme roles to fixed colours: `bg-surface`, `text-muted`, `border-line` (decorative) or
  `border-line-strong` (editors, controls; a border, divide, ring or 1 px divider fill (`h-px bg-text/8`) in another role at an opacity fails `VIEW_CLASS_EDGE`; a divider fill is `bg-line`), `bg-accent-solid text-on-accent-solid` (pressed or switched controls; badges and labels keep `bg-accent text-on-accent`, `accent` text and rings), `bg-text/8`; plot series
  `chart-1`..`chart-8`; controls over video `bg-media text-on-media` (tracks `on-media/25`). Roles follow appearance, so `dark:` on a role fails (`VIEW_COLOR`). Inside `bg-surface-raised` or `bg-surface-overlay`, `line` and `line-strong` draw with that surface's own pair, so keep writing `border-line`.
- Type, radius, spacing and motion are theme steps: `text-sm`, `rounded-lg`, `p-4`, `duration-fast|base|slow`,
  `ease-standard|enter|exit|spring` (not milliseconds). Liuli's names come from the same ramps:
  `text-caption|footnote|body|callout|title|display`, `rounded-checkbox|segment|control|container|dialog`, `*-control-sm|md|lg`.
  Arbitrary values (`p-[13px]`) stay fixed and do not follow the theme; `text-[1.5em]` is the parent's size × 1.5.
- Fonts: `style.font` takes the CSS shorthand; `fontStyle` (incl. `oblique 12deg`), `fontVariantCaps`, `fontStretch` too.
  `sans-serif`/`serif`/`monospace` take the theme's `type.family` faces; `system-ui`/`ui-*` stay the platform's. Undeclared families fail (`VIEW_FONT`).

## Theme

- `theme.json` at the lxapp root gives the lxapp its own look: `{"name":"…","version":1,"accent":{"seed":"#…","derive":true}}`
  derives every accent role from one colour; `appearance` may also set surfaces, lines, text and status colours
  for light and dark, and `type`, `shape.radius`, `space.unit` and `motion` retune the steps (`type.family` `{sans, serif, mono}`: a declared face or `"system"`). Every other role
  is derived to pass its contrast pairs.
- Without a `theme.json`, pages use the host's theme ([`theme`](../../app/project.md#theme)), else the
  LingXia default. `"extends": "<id>"` starts from a theme file beside it.
- An app for another product's host ships no `theme.json`: its own replaces the host's whole theme.
  `lingxia dev` takes the host's from the [template](../../cli/lingxia.md#template-host).
- `lingxia build` checks every role pair in light, dark and high contrast and fails listing each pair that misses.
- App-owned colours go in `colors` (≤32): `{"trend-up":{"light":"#…","dark":"#…","use":"text|graphic|fill","on":["surface"]}}`;
  classes are role-shaped (`text-trend-up`, a fill's label `text-on-<name>`), and style values `app.<name>`.
- A palette the host pushes wins over the pack. `env.highContrast` picks the high-contrast palette;
  `shadow-*` layers use the `shadow` role. Host chrome around the page (bars, window floor) takes the page's palette.

## Classes

- Supported variants: `dark:`, `rtl:`/`ltr:`, `regular:`, `motion-safe:`/`motion-reduce:`, `first:`/`last:`/`odd:`/`even:`/`only:`/`empty:`, `sm:`–`2xl:`, `focus:` (editors), `focus-visible:` (keyboard focus; replaces the ring), `active:`
  (controls), `hover:` (mouse, stylus or trackpad), `disabled:`, `indeterminate:`, `placeholder:`, `backdrop:` (a dialog's scrim), slider parts `track:`/`range:`/`secondary:`/`thumb:`
  (a state goes first: `active:thumb:size-4`; the touch target stays the slider's box), switch parts `track:`/`thumb:`
  (`checked:track:bg-success`, `track:w-11 track:h-6`; `checked:` works only before a part),
  `data-*`, `has-checked:`/`has-[:disabled]:`/`has-focus:`, `focus-within:`, `group-active:`. `space-*`/`divide-*` are utilities styling every child but the last. `*:` only places grid children; `**:`, `in-*:`, other `group-*:`, `peer-*:` fail naming the TS-side form.
- `translate`/`rotate`/`scale`/`origin` are static and state variants may set them; skew and 3D fail.
  `transition-*`/`animate-*` animate paint and transforms only; gradients and `scale-0` jump. A box that is or
  holds an editor/scroll/slider may only translate (build error; on `starting:`/`exit:` a warning). `starting:`/`exit:` animate enter and removal; `transition-layout` animates position; `transition-[d]` morphs a `<vector>`'s paths, stroke width, dashes and solid colours between sources with the same commands (pair by `key`); draw a line in with `pathLength: 1`, `strokeDasharray: [1]`, `strokeDashoffset` 1 → 0.
  `ease-spring`, `ease-spring-bouncy` or `ease-[spring(0.4)]` time a transition by a spring; `duration-*` stays the knob.
- Utilities that would draw nothing (filters but `blur-*`, radial masks, text shadows, outlines) fail naming what to use.
- `cursor-default|pointer|text|grab|grabbing|crosshair|col-resize|row-resize` (inherited; `active:cursor-*` while held): editors and `select-text` default to the beam, links to the hand, `reorderHandle` to grab; buttons keep the arrow.

## Drag and snap

- Scroll snap: `snap-x`/`snap-y` on a `<scroll>` or `<List>`, `snap-start|center|end` on children; every snap is mandatory.
  Pager: `<scroll snapBind={page} className="overflow-x-auto snap-x snap-always">`; a flick stops one page on, `snapBind` is the resting page, two-way.
- `drag="x|y" dragSnapPoints={[0, 120, '50%']}` (≤8, px or % of its own size; `x` mirrors in RTL) lets the
  finger move an element; it springs (its `transition-transform duration-* ease-spring*`) to the nearest point, a flick one on.
  `snapBind={cell}` is the point's index (setting it springs there), `onDragStart()`, `onDragEnd({ index, velocity })`.
  Needs `aria-label` (it throws `VIEW_A11Y` without): screen readers and arrow keys step it; tests read the point as `toHaveValue('1')`.
  A same-axis scroll inside it scrolls only once it is fully open (lowest offset) and returns to its top before it closes.
- Swipe row: `<button drag="x" dragSnapPoints={[0, -144, '-100%']} aria-actions="archive-1 delete-1">` over `<button id="archive-1">`s;
  screen readers get those as the row's actions; tests call `locator.performAction('Delete')` (or `increment`/`decrement`/`dismiss`).
- Sheet detents: `<dialog drag="y" dragSnapPoints={[0, '50%', '100%']} snapBind={detent}>`; resting wholly off screen calls `onClose`, the scrim fades with it.
- Non-modal sheet: `<popover mode="manual" role="dialog" drag="y" …>`, no scrim, the page stays usable; resting off screen closes nothing, so close it from `onSnapChange`.
