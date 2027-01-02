# Adaptive UI

Change a page's layout by the room it has. Never infer a device from the user agent,
`screen.width`, or a media query.

## Size class

| `sizeClass` | Page width (logical px) |
|---|---:|
| `compact` | less than 600 |
| `regular` | 600 and above |

- Once `regular`, a page stays so until it is below 576, so a width breakpoint
  (`min-[600px]:`) and a `sizeClass` branch disagree there: choose one, `sizeClass`.
- It comes from the lxapp's content area, not the window: an lxapp in a narrow region of a wide
  window is `compact`. Every page of the lxapp shares it, so a page in its own window
  (`placement: 'window'`) reads its lxapp's value; size that page from `env.viewport`.
- `regular` is room, not desktop: an unfolded fold, a tablet and a desktop workspace are all
  `regular`. Do not branch on the device for layout, and do not add a third class.
- What the machine offers is not layout. Logic decides it and puts a flag in `data`: `lx.supports(key)`
  for a feature, `lx.host.info.formFactor` (`mobile` or `desktop`, as tab-bar `showOn`; a tablet is
  `mobile`) for a product rule. The View has no device facts.
- A page whose `config` sets no `orientation` follows the host's orientation. A phone turned
  sideways is `regular` yet keeps the phone's bottom tab bar.
- In a `regular` Android tablet or unfolded window, tabs float at the bottom or, when wider
  than tall, at the leading edge. `<page>` keeps content clear of side insets too.
- `canDock` is whether the window can dock a `placement: 'aside'` beside the main right now. Read it,
  never infer it from width.

## View pages

One View adapts. Read `env.sizeClass` and `env.canDock` from `useEnv()` (in `render` or any
component); they are there before the first frame, and a change re-renders
in place, keeping `data` and `useLocal` state. `env.viewport` follows every resize.

```tsx
export function render({ data }: View) {
  const env = useEnv();
  const regular = env.sizeClass === 'regular';
  return (
    <page className="p-4">
      <view className={regular ? 'grid grid-cols-[18rem_1fr] gap-6' : 'gap-4'}>
        <OrderList orders={data.orders} />
        {regular ? <OrderDetail order={data.selected} /> : null}
      </view>
    </page>
  );
}
```

- Give both classes the same `data-testid`s, so one test covers both by switching the
  [Runner device](./testing-reference.md#runner-device).
- `env.pointer` (`fine` or `coarse`) decides hover and density, independently of size.
- Size-based availability is a product rule, not authorization: Logic still rejects
  unavailable actions.

### Parts and variants

- A list and the detail of the chosen item: `<ListDetail>` from `@liulidesign/core/ListDetail`,
  driven by the selection (`value` with `onChange`, or `bind`). On `compact` it drills into the
  detail and Back returns to the list.
- A main area with a companion pane: `<Split aside={…} asideLabel="Comments">` from
  `@liulidesign/core/Split`; on `compact` the aside stacks below, or opens as a sheet with
  `compact="sheet"` plus `bind` (or `open` and `onOpenChange`). Moving the aside into or out of
  a sheet resets its local state. Keep drafts above `<Split>` in that mode.
- Both components follow the caller's `env.sizeClass` for layout. On `regular` the panes stay
  side by side even in a narrow container. The list or aside shrinks to 240 pt before the
  other pane drops below 360 pt. A smaller `paneWidth` keeps its width. Inline panes stay mounted.
  A placeholder keeps its state across resizes until a row is selected.
- Columns and visibility by class: `grid-cols-1 regular:grid-cols-2`, `regular:hidden`.
  `regular:` follows the nearest `<SizeClassScope value>`, then `env.sizeClass`. The list stays
  `compact`. On a `regular` page the detail becomes `regular` at 600 pt of its own width,
  even with the list hidden. Otherwise it stays `compact`. Below 480 pt it uses 16 pt side padding.
  Side by side or in tabletop layout, each `<Split>` pane becomes `regular` at 600 pt.
  A `<dialog>` takes the page's `env.sizeClass`. Put a scope inside it to change that.
  `<SizeClassScope value="page">` ends any outer scope: a component that chooses a `<dialog>`'s form from the size
  class wraps itself in it, since its own body still runs under the opener's scope.
- `useBackHandler(onBack, { enabled })` takes Back (never Home) while `enabled` (default true), the latest first. On
  the Control app's first page or a root set with `lx.nav.reset`, only it holds Back; a leave guard alone there lets
  Back background the app. A page in a float is asked too, before Back closes the float.

```tsx
<ListDetail value={data.selectedId} onChange={actions.selectOrder} listLabel={t('orders')}>
  <ListDetail.List>
    <OrderList orders={data.orders} onSelect={actions.selectOrder} />
  </ListDetail.List>
  <ListDetail.Detail title={data.current?.title} placeholder={<EmptyState title={t('pickOrder')} />}>
    {data.current && <OrderDetail order={data.current} />}
  </ListDetail.Detail>
</ListDetail>
```

### Title, bleed and folds

- `<page title={…}>` sets the page's navigation bar title and is its only writer: Logic changes it
  through page data; `navigationBar.update({ title })` on a View page rejects.
- `bleed` (`true`, `'top'`, `'bottom'`, `'horizontal'`) on a direct child of `<page>` runs it to
  the screen edge under bars and cutouts (a map, a video, a cover); elsewhere it throws
  `VIEW_BLEED_PARENT`. Only the first in-flow child reaches the top and the last the bottom.
- A custom header row is `<TopBar>` from `@liulidesign/core/TopBar`. The page already keeps
  clear of host chrome: never pad a header by `env.insets`.
- `env.insets` and `env.safeArea` also carry `inlineStart` and `inlineEnd`, which follow the
  page's direction.
- `env.hinge` is a fold's crease in page-local coordinates, clipped to the page (`x`, `y`,
  `width`, `height`, `orientation`, `posture: 'flat' | 'half-opened'`); `null` when it does not
  cross the page. `<ListDetail>` and `<Split>` use a vertical fold only when they span the
  page width and both leaves have at least 240 pt. At a half-open horizontal fold, extend
  `<Split>` to the page bottom for tabletop layout. Side padding is fine.

## Logic and WebView pages

- Logic reads `page.env.get()` (`{ sizeClass, canDock }`) and calls `page.env.watch(cb)` only
  when Logic itself acts on a change; `cb` runs at once, then only when the class or `canDock`
  flips (never on a plain resize), and stops when the page unloads. Never forward the class to the View with `page.update`.
- A WebView page reads `useEnv().sizeClass` and `.canDock`
  ([environment](./webview/guide.md#environment)); size spacing and columns with CSS and container
  queries. Until the host reports, it reads `compact` and `canDock: false`.

## Edge-to-edge windows

`lx.nav.open({ page }, { placement: 'window', chrome: 'full' })` runs the page to
the window edge; the system keeps window controls and the runtime keeps a drag
strip. Where `lx.supports('nav.window.fullChrome')` is false the window keeps its title bar; the default is
`'system'`. A WebView page pads its header by the strip's height:

```css
header {
  padding-top: var(--lx-page-chrome-top-inset);
}
```

Other page-chrome variables: [Page chrome CSS](./webview/guide.md#page-chrome-css).
