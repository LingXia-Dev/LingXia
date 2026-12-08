<!-- Generated from the doc file by scripts/generate.mjs; do not edit. -->

# SegmentedControl

One value from a few, as a row of segments with a thumb on the chosen one. Status: preview.

```ts
import { SegmentedControl } from '@liulidesign/core/SegmentedControl';
```

SegmentedControl sets one value from two to five short choices that fit a row: a unit, a theme, a sort order. It is a radio group drawn as equal segments, with a raised thumb that slides to the chosen one. A label is never cut: a long one widens its segment, and when the row cannot hold them the segments stack. It sets a value or switches one view between modes, such as a filter over a list; to switch between sections of a page, use Tabs.

## Examples

### A unit for the numbers below it

```tsx
import { useLocal } from '@lingxia/view';
import { SegmentedControl } from '@liulidesign/core/SegmentedControl';

/** A unit for the numbers below it, bound to a View-local cell. */
export function Units() {
  const unit = useLocal('km');
  const distance = unit.value === 'km' ? '12.4 km' : '7.7 mi';
  return (
    <view className="gap-3">
      <SegmentedControl
        label="Units"
        items={[{ value: 'km', label: 'Kilometres' }, { value: 'mi', label: 'Miles' }]}
        bind={unit}
        data-testid="units"
      />
      <view className="gap-0.5">
        <text className="text-footnote text-muted">This week</text>
        <text className="text-title font-semibold text-text tabular-nums" data-testid="distance">{distance}</text>
      </view>
    </view>
  );
}
```

### A setting row

```tsx
import { useLocal } from '@lingxia/view';
import { SegmentedControl } from '@liulidesign/core/SegmentedControl';

const themes = [
  { value: 'system', label: 'System' },
  { value: 'light', label: 'Light' },
  { value: 'dark', label: 'Dark' },
] as const;
type Theme = (typeof themes)[number]['value'];

/** A setting row: the control sits at the end, sized to its segments. `onChange` hears a `Theme`. */
export function Appearance() {
  const theme = useLocal<Theme>('system');
  return (
    <view className="flex-row items-center gap-4">
      <text className="grow basis-0 text-body text-text">Appearance</text>
      <SegmentedControl label="Appearance" items={themes} value={theme.value} onChange={theme.set} size="sm" className="w-56" data-testid="appearance" />
    </view>
  );
}
```

### Icons, alone or beside labels

```tsx
import { useLocal } from '@lingxia/view';
import { SegmentedControl } from '@liulidesign/core/SegmentedControl';

const views = [
  { value: 'list', label: 'List', icon: 'list', isLabelHidden: true },
  { value: 'grid', label: 'Grid', icon: 'grid', isLabelHidden: true },
  { value: 'rows', label: 'Compact', icon: 'rows', isLabelHidden: true },
] as const;
const chartKinds = [
  { value: 'chart', label: 'Chart', icon: 'chart' },
  { value: 'table', label: 'Table', icon: 'list' },
] as const;

/** A view switcher: icons alone, each still named by its label, and icons beside labels. */
export function Icons() {
  const view = useLocal('grid');
  const shown = useLocal('chart');
  return (
    <view className="flex-row flex-wrap items-center gap-4">
      <SegmentedControl label="View" items={views} bind={view} size="sm" data-testid="view" />
      <SegmentedControl label="Show as" items={chartKinds} bind={shown} data-testid="show-as" />
    </view>
  );
}
```

### Sizes

```tsx
import { Held } from '../example';
import { SegmentedControl } from '@liulidesign/core/SegmentedControl';

const themes = [
  { value: 'system', label: 'System' },
  { value: 'light', label: 'Light' },
  { value: 'dark', label: 'Dark' },
] as const;

export function Sizes() {
  return (
    <view className="gap-3">
      <Held value="light">{(theme, set) => <SegmentedControl label="Small" items={themes} value={theme} onChange={set} size="sm" />}</Held>
      <Held value="light">{(theme, set) => <SegmentedControl label="Medium" items={themes} value={theme} onChange={set} />}</Held>
    </view>
  );
}
```

### A filter over a list

```tsx
import { useLocal } from '@lingxia/view';
import { Item, ItemList } from '@liulidesign/core/Item';
import { SegmentedControl } from '@liulidesign/core/SegmentedControl';

const notes = {
  all: ['Q3 plan', 'Reading list', 'Interview notes'],
  pinned: ['Q3 plan'],
  shared: ['Interview notes'],
};

/** Modes of one view: the control filters the list under it. */
export function Filter() {
  const filter = useLocal('all');
  return (
    <view className="gap-3">
      <SegmentedControl
        label="Show"
        items={[{ value: 'all', label: 'All' }, { value: 'pinned', label: 'Pinned' }, { value: 'shared', label: 'Shared' }]}
        bind={filter}
        data-testid="filter"
      />
      <ItemList label="Notes">
        {notes[filter.value as keyof typeof notes].map(note => <Item key={note} label={note} />)}
      </ItemList>
    </view>
  );
}
```

## Props

| Prop | Type | Default | Description |
| --- | --- | --- | --- |
| `bind` | `Local<V>` |  | A View-local cell the control reads and writes; use it or `value` with `onChange`. |
| `value` | `V` |  | The chosen segment's value. |
| `onChange` | `((value: V) => void)` |  | Runs with the segment chosen by a tap or by arrowing onto it, typed as the items' values. |
| `ref` | `ElementHandle` |  | A `useElement()` handle on the control; focusing it focuses the chosen segment: to focus it from code, as a Popover's `initialFocus`. |
| `label` (required) | `string` |  | Names the group for assistive tech: "Units", "Sort". |
| `items` (required) | `readonly SegmentedOption<V>[]` |  | Two to five choices, in order; they stack when the row cannot hold them. |
| `size` | `SegmentedControlSize` | `'md'` |  |
| `layout` | `SegmentedControlLayout` | `'fill'` |  |
| `className` | `string` |  |  |
| `data-testid` | `string` |  | On the group; each segment gets `<testid>-<value>`. |

- `bind` | `value` + `onChange`: props from one side only.

## Anatomy

| Part | Element | Required | Description |
| --- | --- | --- | --- |
| root | `<view>` | yes | The sunken track and the radio group, named by `label`. |
| track | `<view>` | yes | Holds the thumb; mirrors in right-to-left so it slides toward the end. |
| thumb | `<view>` | yes | The raised box, one segment wide, under the chosen segment. |
| segment | `<button>` | yes | A radio per option, named by its label. |
| label | `<text>` | yes | The option's text, whole; cut short only if a stacked segment cannot hold it. |

## What an app may override

- `className`: classes merged after the recipe's, so they win.
- The recipe, `segmentedControlRecipe` from `@liulidesign/core/SegmentedControl/recipe`: the classes of each part, to style an element of your own to match. The component does not read a changed copy.
- Scale tokens it reads, set in the app's stylesheet under `@theme`: `--text-footnote`, `--text-body`, `--shadow-contact`, `--radius-control`, `--radius-segment`.
- Colour roles it paints with, set by the theme pack: `focus`, `line`, `line-strong`, `surface-raised`, `surface-sunken`, `text`, `text-muted`.

## Accessibility

- Pattern: radioGroup.
- Name: label.
- Description: none.
- States: checked (from value, or bind); disabled (from options[].isDisabled).
- Tab: Into the row, on the chosen segment; again, out of it..
- Left, Right: The previous or next segment, chosen on arrival..
- Press target: sm 28 px, md 36 px.
- The chosen segment is in the raised thumb and the label's colour together, and is read as checked. With icon-only segments the thumb alone shows it, so its edge is drawn in `line-strong`.
- Segments are 28 and 36 px tall, below the 44 pt touch minimum; keep it to pointer layouts and compact rows with room around them.
- The thumb's edge is decorative and has no contrast minimum: the chosen segment is carried by its label and the raised thumb.

| Contrast | Pair | Minimum | Light | Dark |
| --- | --- | --- | --- | --- |
| chosen label | `text` on `surface-raised` | 4.5:1 | 16.26:1 | 11.83:1 |
| other labels | `text-muted` on `surface-sunken` | 4.5:1 | 5.20:1 | 7.45:1 |
| thumb edge, with icon-only segments | `line-strong` on `surface-sunken` | 3:1 | 3.06:1 | 3.96:1 |

Ratios are computed from @lingxia/view/theme and rounded down.

## Guidance

- Do: Keep to two to five labels short enough to fit their share of the row.
- Do: At large text, let it stack: a column of segments keeps every choice in view, where a scrolling row would hide some.
- Do: Apply the choice at once, where people can see what it changed.
- Don't: Use it to switch between sections of a page; that is Tabs.
- Don't: Use it for more than five choices or long labels; use a Select or a RadioGroup.
- Don't: Use it for an action; each segment is a value, not a command.

Related: Tabs, RadioGroup, ToggleButton.
