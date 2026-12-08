<!-- Generated from the doc file by scripts/generate.mjs; do not edit. -->

# WaterfallChart

A starting amount, the changes that move it, and the totals they reach. Status: preview.

```ts
import { WaterfallChart } from '@liulidesign/charts/WaterfallChart';
```

WaterfallChart breaks a total into the steps that make it: revenue less costs down to profit, members won and lost by month. Each change is a bar floating from the total before it, up in one mark colour and down in the other; a dashed step joins it to the next bar at the total between them. Rows whose keys are in `totals` are drawn from zero in the totals' colour: one with a number sets the running total, a starting amount; one without shows the total so far. Rises are green and falls red by default, the other way round in Chinese, Japanese and Korean pages; `risingTone` sets it. With `onChange` a tap chooses a step and reads its change and the total after it.

## Examples

### Revenue to net profit, a step chosen by a tap

```tsx
import { useLocal, useView } from '@lingxia/view';
import { numberFormat } from '../format';
import { WaterfallChart } from '@liulidesign/charts/WaterfallChart';

const quarter = [
  { line: 'Revenue', amount: 48000 }, { line: 'Cost of sales', amount: -19500 }, { line: 'Gross profit', amount: null },
  { line: 'Marketing', amount: -7200 }, { line: 'Salaries', amount: -12400 }, { line: 'Other income', amount: 2100 }, { line: 'Net', amount: null },
];

/** From revenue to net profit: revenue and the totals drawn from zero, each cost a fall. Tap a step to read it. */
export function Profit() {
  const { language } = useView().env;
  const line = useLocal<string | null>(null);
  return (
    <WaterfallChart
      rows={quarter}
      x="line"
      y="amount"
      totals={['Revenue', 'Gross profit', 'Net']}
      label="Revenue to net profit this quarter"
      title="Profit"
      description="This quarter"
      formatValue={numberFormat(language, { currency: 'USD', notation: 'compact', maximumFractionDigits: 1 })}
      bind={line}
      data-testid="profit"
    />
  );
}
```

### Members won and lost from a starting count

```tsx
import { WaterfallChart } from '@liulidesign/charts/WaterfallChart';

const members = [
  { month: 'Start', change: 1200 }, { month: 'Jan', change: 140 }, { month: 'Feb', change: -60 }, { month: 'Mar', change: 210 },
  { month: 'Apr', change: -90 }, { month: 'May', change: 180 }, { month: 'Now', change: null },
];

/** Members won and lost month by month, without a currency, smaller. */
export function Members() {
  return <WaterfallChart rows={members} x="month" y="change" totals={['Start', 'Now']} label="Members gained and lost each month" title="Members" size="sm" data-testid="members" />;
}
```

## Props

| Prop | Type | Default | Description |
| --- | --- | --- | --- |
| `title` | `string` |  | The heading above the plot, and the chart's accessible name unless `label` says more. |
| `label` | `string` |  | The chart's accessible name: what it shows ("Revenue by month"). Defaults to `title`. |
| `rows` (required) | `readonly Row[]` |  | One row per step, in order: a starting amount, each change, and any totals between. |
| `x` (required) | `ChartCategoryField<Row>` |  | The field that names each step. |
| `y` (required) | `ChartNumberField<Row>` |  | The field of each step's change: up when positive, down when negative. A total with a number sets the running total, a starting amount; without one it shows the total so far. |
| `totals` | `readonly string[]` | `[]` | The keys of the rows drawn from zero in the totals' colour: a starting amount, "Gross profit", "Net". |
| `keyField` | `ChartCategoryField<Row>` |  | The key field for `totals` and `value`. By default `x`. |
| `description` | `string` |  |  |
| `formatValue` | `((value: number) => string)` |  | Turns an amount into words: a currency, say. By default the number as the page's language writes it. |
| `summarize` | `ChartSummarize` |  |  |
| `risingTone` | `ChartRisingTone` |  | By default red in Chinese, Japanese and Korean pages, green elsewhere; a fall takes the other. |
| `totalColor` | `ChartColor` | `1` | The totals' colour. |
| `value` | `string \| null` |  | The chosen step's key: its change and the total after it are read out. |
| `onChange` | `((key: string \| null) => void)` |  | Makes a tap choose the step under it; runs with its key, or `null` when the chosen one is tapped again. |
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
| `data-testid` | `string` |  | On the chart; the plot is `<id>-plot`, a step's reading `<id>-step-<key>`. |

## Anatomy

| Part | Element | Required | Description |
| --- | --- | --- | --- |
| drawing | `<vector>` | yes | The dashed steps, then the bars: one path each for totals, rises and falls, and a fainter one for those stepped back. Hidden from assistive tech, which reads the steps in a list. |
| target | `<view>` | no | With `onChange`: over the plot, it hears the tap that chooses a step. |
| reading | `<view>` | yes | Every step with its change and the total after it, for assistive tech only; with `onChange` each is a button. |

## What an app may override

- `className`: classes merged after the recipe's, so they win.
- The recipe, `waterfallChartRecipe` from `@liulidesign/charts/WaterfallChart/recipe`: the classes of each part, to style an element of your own to match. The component does not read a changed copy.
- It reads no Liuli scale token.
- It paints with no colour role of its own.

## Accessibility

- Pattern: none.
- Name: label.
- Description: none.
- States: pressed (from value); busy (from isLoading).
- Tab: Moves through the steps in the reading list.
- Enter or Space: Chooses the step, or lets it go.
- Each change is read signed, with the total after it, so rising and falling do not rest on colour.
- The summary reads the steps, the end, and the largest rise and fall.

| Contrast | Pair | Minimum | Light | Dark |
| --- | --- | --- | --- | --- |
| rises | `success-mark` on `surface` | 3:1 | 3.71:1 | 7.61:1 |
| falls | `danger-mark` on `surface` | 3:1 | 3.70:1 | 5.42:1 |
| scale labels | `text-muted` on `surface` | 4.5:1 | 5.89:1 | 6.64:1 |

Ratios are computed from @lingxia/view/theme and rounded down.

## Guidance

- Do: Use it to show how a total is built or lost step by step: a profit bridge, a budget against its actual.
- Do: Mark the starting amount and the subtotals with `totals`.
- Do: Pass `formatValue` with the currency.
- Don't: Use it for amounts that do not add up to one another; use a BarChart.
- Don't: Use it for a total over time; use a LineChart.

## Limits

- Up to six step names are written along the bottom; past that, every few.

Related: Chart, BarChart, CandlestickChart.
