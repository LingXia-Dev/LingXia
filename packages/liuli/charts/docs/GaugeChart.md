<!-- Generated from the doc file by scripts/generate.mjs; do not edit. -->

# GaugeChart

How far a measure has come against its scale: a dial, rings or bullet bars. Status: preview.

```ts
import { GaugeChart } from '@liulidesign/charts/GaugeChart';
```

GaugeChart shows progress against a scale: a score out of 100, goals for the day, sales against a target. The `gauge` variant is a half dial for one measure with its figure in the middle; `rings` draws up to four measures round one centre with a key beside them; `bullet` gives each measure a bar on shaded ranges. Each measure is read against its own top of scale (`maxField`) or `max`; a `targetField` draws a tick, and `ranges` split the scale into bands from faint to firm.

## Examples

### A score on a dial over its ranges, with a target

```tsx
import { GaugeChart } from '@liulidesign/charts/GaugeChart';

/** One measure on a half dial, over its ranges, with a target. */
export function Score() {
  return (
    <GaugeChart rows={[{ name: 'Health score', score: 72, goal: 80 }]} x="name" y="score" targetField="goal" ranges={[40, 70, 100]}
      label="Account health score" title="Health score" description="Out of 100" data-testid="score" />
  );
}
```

### Three goals as rings

```tsx
import { GaugeChart } from '@liulidesign/charts/GaugeChart';

const activity = [
  { name: 'Move', value: 420, max: 500 },
  { name: 'Exercise', value: 24, max: 30 },
  { name: 'Stand', value: 9, max: 12 },
];

/** Three goals as rings round one centre, each against its own scale. */
export function Rings() {
  return <GaugeChart variant="rings" rows={activity} x="name" y="value" maxField="max" label="Today's activity against its goals" title="Today" data-testid="rings" />;
}
```

### Sales by region on shaded ranges, each against its goal

```tsx
import { useView } from '@lingxia/view';
import { numberFormat } from '../format';
import { GaugeChart } from '@liulidesign/charts/GaugeChart';

const sales = [
  { region: 'North', sales: 182000, goal: 200000 },
  { region: 'South', sales: 241000, goal: 220000 },
  { region: 'West', sales: 96000, goal: 150000 },
];

/** Each region's sales on shaded ranges, its goal a tick. */
export function Bullets() {
  const { language } = useView().env;
  return (
    <GaugeChart variant="bullet" rows={sales} x="region" y="sales" targetField="goal" max={300000} ranges={[120000, 200000, 300000]}
      formatValue={numberFormat(language, { currency: 'USD', notation: 'compact' })} label="Sales by region against goal" title="Sales" data-testid="bullets" />
  );
}
```

## Props

| Prop | Type | Default | Description |
| --- | --- | --- | --- |
| `title` | `string` |  | The heading above the plot, and the chart's accessible name unless `label` says more. |
| `label` | `string` |  | The chart's accessible name: what it shows ("Revenue by month"). Defaults to `title`. |
| `rows` (required) | `readonly Row[]` |  | One row per measure. A gauge draws the first; rings up to four. |
| `x` (required) | `ChartCategoryField<Row>` |  | The field that names each measure. |
| `y` (required) | `ChartNumberField<Row>` |  | The field of each measure's value. |
| `maxField` | `ChartNumberField<Row>` |  | The field of each measure's own top of scale; without it, `max`. |
| `max` | `number` | `100` | The top of every scale without its own. |
| `targetField` | `ChartNumberField<Row>` |  | The field of each measure's target, drawn as a tick. |
| `ranges` | `readonly number[]` | `[]` | Levels that split the scale into ranges, shaded from faint to firm under the value: "poor", "fair", "good". |
| `variant` | `GaugeChartVariant` | `'gauge'` |  |
| `description` | `string` |  |  |
| `formatValue` | `((value: number) => string)` |  | Turns a value into words: a percent, a currency. By default the number as the page's language writes it. |
| `summarize` | `ChartSummarize` |  |  |
| `color` | `ChartColor` | `1` | The colour of the first measure; the rest take the following ones. |
| `size` | `ChartSize` | `'md'` |  |
| `isLoading` | `boolean` | `false` |  |
| `error` | `string` |  |  |
| `emptyLabel` | `string` |  |  |
| `emptyHint` | `string` |  |  |
| `onRetry` | `(() => void)` |  |  |
| `retryLabel` | `string` |  |  |
| `className` | `string` |  |  |
| `data-testid` | `string` |  |  |

## Anatomy

| Part | Element | Required | Description |
| --- | --- | --- | --- |
| dial | `<view>` | no | The `gauge` variant: the half dial, its figure in the bowl and the scale's ends under it. |
| drawing | `<vector>` | no | The dial's or rings' track, ranges, value and target. Hidden from assistive tech. |
| rings | `<view>` | no | The `rings` variant: the rings and a key with each measure's value against its top. |
| bullet | `<view>` | no | The `bullet` variant: one measure's name and value over its track of ranges, its bar and its target tick. |
| reading | `<view>` | yes | Each measure with its value, top and target, for assistive tech only. |

## What an app may override

- `className`: classes merged after the recipe's, so they win.
- The recipe, `gaugeChartRecipe` from `@liulidesign/charts/GaugeChart/recipe`: the classes of each part, to style an element of your own to match. The component does not read a changed copy.
- Scale tokens it reads, set in the app's stylesheet under `@theme`: `--text-caption`, `--text-footnote`, `--text-callout`, `--text-title`, `--text-display`, `--radius-segment`.
- Colour roles it paints with, set by the theme pack: `surface-sunken`, `text`, `text-muted`.

## Accessibility

- Pattern: none.
- Name: label.
- Description: none.
- States: busy (from isLoading).
- Each measure is read with its value against its top and its target, so no part rests on colour.
- Ranges step from faint to firm, so they read in grey as well as in colour.

| Contrast | Pair | Minimum | Light | Dark |
| --- | --- | --- | --- | --- |
| values | `chart-1` on `surface` | 3:1 | 5.62:1 | 6.19:1 |
| figures and ends | `text-muted` on `surface` | 4.5:1 | 5.89:1 | 6.64:1 |

Ratios are computed from @lingxia/view/theme and rounded down.

## Guidance

- Do: Use `gauge` for one headline measure, `rings` for a few goals of a day, `bullet` for several measures each against a target.
- Do: Give every measure a top of scale that means something: a goal, a limit, a hundred percent.
- Don't: Use it to compare amounts with no shared top; use a BarChart.
- Don't: Draw more than four rings; use `bullet`.

## Limits

- A gauge draws the first measure; rings the first four.
- A value beyond its scale is drawn at the end of it and read as it is.

Related: Chart, Stat, PieChart.
