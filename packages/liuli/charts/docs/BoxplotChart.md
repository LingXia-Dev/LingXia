<!-- Generated from the doc file by scripts/generate.mjs; do not edit. -->

# BoxplotChart

How values spread within each group: median, middle half, range and outliers. Status: preview.

```ts
import { BoxplotChart } from '@liulidesign/charts/BoxplotChart';
```

BoxplotChart compares how values spread across groups: response times by endpoint, days to deliver by courier. It takes the observations themselves, one row each, and works out each group's quartiles: the middle half is a box, the median a line across it, and whiskers reach the furthest values within one and a half boxes of it; anything further is an outlier, drawn as a dot. With `onChange` a tap chooses a group and reads its median, middle half and range.

## Examples

### Response times by endpoint, a group chosen by a tap

```tsx
import { useLocal } from '@lingxia/view';
import { BoxplotChart } from '@liulidesign/charts/BoxplotChart';

const requests = endpoints.flatMap(([endpoint, middle, spread]) => Array.from({ length: 40 }, (_, index) => {
  const wave = Math.sin(index * 1.7) + Math.sin(index * 0.6) / 2;
  const slow = index % 17 === 5 ? spread * 3.2 : 0;
  return { endpoint, ms: Math.round(middle + (wave * spread) / 1.5 + slow) };
}));
const ms = (value: number) => `${Math.round(value)} ms`;

/** How long each endpoint takes: tap a group to read its median, middle half and range. */
export function Latency() {
  const endpoint = useLocal<string | null>(null);
  return (
    <BoxplotChart rows={requests} x="endpoint" y="ms" formatValue={ms} label="Response time by endpoint" title="Response time" description="Last 40 requests each"
      bind={endpoint} data-testid="latency" />
  );
}
```

### Days to deliver by courier, smaller

```tsx
import { BoxplotChart } from '@liulidesign/charts/BoxplotChart';

const deliveries = [
  ...[2, 3, 3, 3, 4, 4, 4, 5, 5, 6, 9].map(days => ({ courier: 'Courier A', days })),
  ...[1, 2, 2, 2, 2, 3, 3, 3, 4].map(days => ({ courier: 'Courier B', days })),
  ...[3, 4, 5, 5, 6, 6, 7, 8, 8, 10].map(days => ({ courier: 'Courier C', days })),
];

/** Days to deliver by courier, smaller, in the third colour. */
export function Delivery() {
  return <BoxplotChart rows={deliveries} x="courier" y="days" color={3} label="Days to deliver by courier" title="Delivery" size="sm" data-testid="delivery" />;
}
```

## Props

| Prop | Type | Default | Description |
| --- | --- | --- | --- |
| `title` | `string` |  | The heading above the plot, and the chart's accessible name unless `label` says more. |
| `label` | `string` |  | The chart's accessible name: what it shows ("Revenue by month"). Defaults to `title`. |
| `rows` (required) | `readonly Row[]` |  | One row per observation: a request's latency, a delivery's days. |
| `x` (required) | `ChartCategoryField<Row>` |  | The field that names each observation's group; groups are drawn in the order they first appear. |
| `y` (required) | `ChartNumberField<Row>` |  | The field of each observation's value. |
| `description` | `string` |  |  |
| `formatValue` | `((value: number) => string)` |  | Turns a value into words: "120 ms". By default the number as the page's language writes it. |
| `summarize` | `ChartSummarize` |  |  |
| `color` | `ChartColor` | `1` |  |
| `value` | `string \| null` |  | The chosen group's name: its median, middle half and range are read out. |
| `onChange` | `((group: string \| null) => void)` |  | Makes a tap choose the group under it; runs with its name, or `null` when the chosen one is tapped again. |
| `defaultValue` | `string \| null` |  |  |
| `bind` | `Local<string \| null>` |  |  |
| `size` | `ChartSize` | `'md'` |  |
| `isLoading` | `boolean` | `false` |  |
| `error` | `string` |  |  |
| `emptyLabel` | `string` |  |  |
| `emptyHint` | `string` |  |  |
| `onRetry` | `(() => void)` |  |  |
| `retryLabel` | `string` |  |  |
| `className` | `string` |  |  |
| `data-testid` | `string` |  | On the chart; the plot is `<id>-plot`, a group's reading `<id>-group-<name>`. |

## Anatomy

| Part | Element | Required | Description |
| --- | --- | --- | --- |
| drawing | `<vector>` | yes | The boxes, whiskers, medians and outliers, and fainter ones for groups that stepped back. Hidden from assistive tech, which reads the groups in a list. |
| target | `<view>` | no | With `onChange`: over the plot, it hears the tap that chooses a group. |
| reading | `<view>` | yes | Every group with its median, middle half, range and outliers, for assistive tech only; with `onChange` each is a button. |

## What an app may override

- `className`: classes merged after the recipe's, so they win.
- The recipe, `boxplotChartRecipe` from `@liulidesign/charts/BoxplotChart/recipe`: the classes of each part, to style an element of your own to match. The component does not read a changed copy.
- It reads no Liuli scale token.
- It paints with no colour role of its own.

## Accessibility

- Pattern: none.
- Name: label.
- Description: none.
- States: pressed (from value); busy (from isLoading).
- Tab: Moves through the groups in the reading list.
- Enter or Space: Chooses the group, or lets it go.
- Each group is read in words, "median, middle half, range", rather than as quartile names.
- The summary names the groups with the highest and lowest median.

| Contrast | Pair | Minimum | Light | Dark |
| --- | --- | --- | --- | --- |
| box outlines and medians | `chart-1` on `surface` | 3:1 | 5.62:1 | 6.19:1 |
| scale labels | `text-muted` on `surface` | 4.5:1 | 5.89:1 | 6.64:1 |

Ratios are computed from @lingxia/view/theme and rounded down.

## Guidance

- Do: Use it when the spread matters as much as the middle: response times, delivery days, test scores.
- Do: Give it the observations, not averages; it needs at least five in a group to say much.
- Don't: Use it for one number per group; use a BarChart.
- Don't: Use it for a handful of values; show them as dots on a ScatterChart.

## Limits

- Quartiles are worked out between neighbouring values, as spreadsheets do.

Related: Chart, ScatterChart, BarChart.
