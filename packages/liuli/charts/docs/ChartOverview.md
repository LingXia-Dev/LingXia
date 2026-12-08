<!-- Generated from the doc file by scripts/generate.mjs; do not edit. -->

# ChartOverview

A whole series small, with a range that sets the part a chart shows. Status: preview.

```ts
import { ChartOverview } from '@liulidesign/charts/ChartOverview';
```

ChartOverview sits under a chart that shows part of a long series: a year of days, a day of minutes. It draws every row small, veils the rows outside the window, and holds a range whose ends zoom and whose middle pans. The app owns the window and gives the chart `rows.slice(from, to + 1)`; with LineChart's `onBrushChange`, a drag across the chart zooms into the rows brushed.

## Examples

### Brush the chart to zoom in; drag the range to pan or zoom out

```tsx
import { useLocal } from '@lingxia/view';
import { LineChart, type LineChartBrush } from '@liulidesign/charts/LineChart';
import { ChartOverview } from '@liulidesign/charts/ChartOverview';

const day = new Intl.DateTimeFormat('en-US', { month: 'short', day: 'numeric', timeZone: 'UTC' });
const visits = Array.from({ length: 120 }, (_, index) => ({
  day: day.format(Date.UTC(2026, 0, 1 + index)),
  visits: Math.round(1200 + 260 * Math.sin((index / 7) * Math.PI * 2) + index * 6 + ((index * 37) % 11) * 18),
}));

/** Drag across the chart to zoom into the days brushed; drag the range under it to pan, or its ends to zoom out. */
export function Zoom() {
  const shown = useLocal<readonly [number, number]>([60, 119]);
  const [from, to] = shown.value;
  const zoom = (brush: LineChartBrush | null) => {
    if (!brush) return;
    const first = visits.findIndex(row => row.day === brush.from);
    const last = visits.findIndex(row => row.day === brush.to);
    if (first >= 0 && last > first) shown.set([first, last]);
  };
  return (
    <view className="self-stretch gap-3">
      <LineChart rows={visits.slice(from, to + 1)} x="day" y="visits" label="Visits by day" title="Visits" description="Daily"
        onBrushChange={zoom} data-testid="visits" />
      <ChartOverview rows={visits} x="day" y="visits" label="Days shown" value={shown.value} onChange={shown.set} minRows={7} data-testid="overview" />
    </view>
  );
}
```

## Props

| Prop | Type | Default | Description |
| --- | --- | --- | --- |
| `rows` (required) | `readonly Row[]` |  | Every row, of which the chart beside it shows a window. |
| `x` (required) | `ChartCategoryField<Row>` |  | The field that names each row; the window's ends are read by it. |
| `y` (required) | `ChartNumberField<Row>` |  | The field drawn small. |
| `label` (required) | `string` |  | Names the range for assistive tech: "Days shown". |
| `value` (required) | `readonly [number, number]` |  | The first and last row the chart shows, by index. |
| `onChange` (required) | `(value: readonly [number, number]) => void` |  | Runs as the window is dragged; the app shows `rows.slice(from, to + 1)`. |
| `minRows` | `number` | `2` | The fewest rows the window keeps. |
| `className` | `string` |  |  |
| `data-testid` | `string` |  | On the range; its strip is `<id>-strip`. |

## Anatomy

| Part | Element | Required | Description |
| --- | --- | --- | --- |
| strip | `<view>` | yes | Every row as a small area, the rows outside the window veiled; hidden from assistive tech. |
| frame | `<view>` | yes | The outline of the rows the chart shows. |

## What an app may override

- `className`: classes merged after the recipe's, so they win.
- The recipe, `chartOverviewRecipe` from `@liulidesign/charts/ChartOverview/recipe`: the classes of each part, to style an element of your own to match. The component does not read a changed copy.
- Scale tokens it reads, set in the app's stylesheet under `@theme`: `--radius-segment`.
- Colour roles it paints with, set by the theme pack: `accent`, `surface`.

## Accessibility

- Pattern: none.
- Name: label.
- Description: none.
- Arrow keys on a thumb: Moves that end of the window a row at a time.
- Each thumb is read as its name and the window in words: "First shown, Mar 2 – Apr 30".

| Contrast | Pair | Minimum | Light | Dark |
| --- | --- | --- | --- | --- |
| window outline | `accent` on `surface` | 3:1 | 5.62:1 | 6.19:1 |

Ratios are computed from @lingxia/view/theme and rounded down.

## Guidance

- Do: Start with the latest part shown, and the window wide enough to read its shape.
- Don't: Use it for a series that fits the chart whole.

## Limits

- Wheel and pinch zoom on the chart need wheel and pinch input from the View.

Related: LineChart, Sparkline, Slider.
