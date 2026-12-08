<!-- Generated from the doc file by scripts/generate.mjs; do not edit. -->

# CandlestickChart

Prices over time as candles: open, high, low and close. Status: preview.

```ts
import { CandlestickChart } from '@liulidesign/charts/CandlestickChart';
```

CandlestickChart draws one candle per period: a body between its open and close on a wick from its low to its high, in one colour when it closed higher and the other when lower. Rising periods are green and falling ones red by default, the other way round in Chinese, Japanese and Korean pages; `risingColor` sets it. Give `volumeField` for quiet bars along the foot on their own scale. With `onChange` a tap chooses a period and its four prices are read out.

## Examples

### Daily prices with volume, a day chosen by a tap

```tsx
import { useLocal, useView } from '@lingxia/view';
import { numberFormat } from '../format';
import { CandlestickChart } from '@liulidesign/charts/CandlestickChart';

const days = Array.from({ length: 20 }, (_, index) => {
  const drift = 40 + index * 0.6 + Math.sin(index / 2) * 2.4;
  const open = Math.round((drift + ((index * 7) % 5) * 0.3 - 0.6) * 100) / 100;
  const close = Math.round((drift + ((index * 3) % 7) * 0.35 - 1) * 100) / 100;
  const high = Math.round((Math.max(open, close) + 0.4 + ((index * 5) % 4) * 0.25) * 100) / 100;
  const low = Math.round((Math.min(open, close) - 0.35 - ((index * 11) % 4) * 0.2) * 100) / 100;
  return { day: `${index + 1} Jun`, open, high, low, close, volume: 1200000 + ((index * 37) % 13) * 180000 };
});

/** A month of daily prices with volume: tap a day to read its open, high, low and close. */
export function Prices() {
  const { language } = useView().env;
  const day = useLocal<string | null>(null);
  return (
    <CandlestickChart
      rows={days}
      x="day"
      openField="open"
      highField="high"
      lowField="low"
      closeField="close"
      volumeField="volume"
      label="Daily share price in June"
      title="Share price"
      description="June, with volume"
      formatValue={numberFormat(language, { currency: 'USD' })}
      bind={day}
      data-testid="prices"
    />
  );
}
```

### Rising periods in red

```tsx
import { CandlestickChart } from '@liulidesign/charts/CandlestickChart';

const days = Array.from({ length: 20 }, (_, index) => {
  const drift = 40 + index * 0.6 + Math.sin(index / 2) * 2.4;
  const open = Math.round((drift + ((index * 7) % 5) * 0.3 - 0.6) * 100) / 100;
  const close = Math.round((drift + ((index * 3) % 7) * 0.35 - 1) * 100) / 100;
  const high = Math.round((Math.max(open, close) + 0.4 + ((index * 5) % 4) * 0.25) * 100) / 100;
  const low = Math.round((Math.min(open, close) - 0.35 - ((index * 11) % 4) * 0.2) * 100) / 100;
  return { day: `${index + 1} Jun`, open, high, low, close, volume: 1200000 + ((index * 37) % 13) * 180000 };
});

/** Rising periods in red, as markets in China, Japan and Korea show them. */
export function RedUp() {
  return <CandlestickChart rows={days.slice(0, 12)} x="day" openField="open" highField="high" lowField="low" closeField="close" risingColor="red" label="Daily price" title="Price" size="sm" data-testid="redup" />;
}
```

## Props

| Prop | Type | Default | Description |
| --- | --- | --- | --- |
| `title` | `string` |  | The heading above the plot, and the chart's accessible name unless `label` says more. |
| `label` | `string` |  | The chart's accessible name: what it shows ("Revenue by month"). Defaults to `title`. |
| `rows` (required) | `readonly Row[]` |  | One row per period, oldest first. |
| `x` (required) | `ChartCategoryField<Row>` |  | The field that names each period, along the bottom: a date. |
| `openField` (required) | `ChartNumberField<Row>` |  |  |
| `highField` (required) | `ChartNumberField<Row>` |  |  |
| `lowField` (required) | `ChartNumberField<Row>` |  |  |
| `closeField` (required) | `ChartNumberField<Row>` |  |  |
| `volumeField` | `ChartNumberField<Row>` |  | The field of each period's volume, drawn as bars along the bottom on their own scale. |
| `keyField` | `ChartCategoryField<Row>` |  | The key field for `value`. By default `x`. |
| `description` | `string` |  |  |
| `formatValue` | `((value: number) => string)` |  | Turns a price into words: a currency, say. By default the number as the page's language writes it. |
| `formatVolume` | `((value: number) => string)` |  | Turns a volume into words. By default the number, compact. |
| `summarize` | `ChartSummarize` |  |  |
| `risingColor` | `ChartRisingColor` |  | By default red in Chinese, Japanese and Korean pages, green elsewhere; a falling period takes the other. |
| `value` | `string \| null` |  | The chosen period's key: its open, high, low and close are read out. |
| `onChange` | `((key: string \| null) => void)` |  | Makes a tap choose the period under it; runs with its key, or `null` when the chosen one is tapped again. |
| `defaultValue` | `string \| null` |  |  |
| `bind` | `Local<string \| null>` |  |  |
| `size` | `ChartSize` | `'md'` |  |
| `loading` | `boolean` | `false` |  |
| `error` | `string` |  |  |
| `emptyLabel` | `string` |  |  |
| `emptyHint` | `string` |  |  |
| `onRetry` | `(() => void)` |  |  |
| `retryLabel` | `string` |  |  |
| `className` | `string` |  |  |
| `data-testid` | `string` |  | On the chart; the plot is `<id>-plot`, a period's reading `<id>-period-<key>`. |

## Anatomy

| Part | Element | Required | Description |
| --- | --- | --- | --- |
| drawing | `<vector>` | yes | The volume bars, then the wicks and bodies, one path each for rising and falling periods. Hidden from assistive tech, which reads the periods in a list. |
| target | `<view>` | no | With `onChange`: over the plot, it hears the tap that chooses a period. |
| reading | `<view>` | yes | Every period with its open, high, low, close and volume, for assistive tech only; with `onChange` each is a button. |

## What an app may override

- `className`: classes merged after the recipe's, so they win.
- The recipe, `candlestickChartRecipe` from `@liulidesign/charts/CandlestickChart/recipe`: the classes of each part, to style an element of your own to match. The component does not read a changed copy.
- It reads no Liuli scale token.
- It paints with no colour role of its own.

## Accessibility

- Pattern: none.
- Name: label.
- Description: none.
- States: pressed (from value); busy (from loading).
- Tab: Moves through the periods in the reading list.
- Enter or Space: Chooses the period, or lets it go.
- Each period is read with its four prices in words, so rising and falling do not rest on colour.
- The summary reads the closing prices: their range, first and last, and whether they rose or fell.

| Contrast | Pair | Minimum | Light | Dark |
| --- | --- | --- | --- | --- |
| rising candles | `success-mark` on `surface` | 3:1 | 3.71:1 | 7.61:1 |
| falling candles | `danger-mark` on `surface` | 3:1 | 3.70:1 | 5.42:1 |
| scale labels | `text-muted` on `surface` | 4.5:1 | 5.89:1 | 6.64:1 |

Ratios are computed from @lingxia/view/theme and rounded down.

## Guidance

- Do: Use it for a price over periods where the spread within each period matters: shares, currencies, commodities.
- Do: Pass `formatValue` with the currency.
- Do: Leave `risingColor` to the page's language unless the market the app serves has its own convention.
- Don't: Use it for a single value per period; use a LineChart.
- Don't: Draw more periods than the plot is wide in candles; show a coarser period instead.

## Limits

- A period missing any of its four prices is left out of the drawing and read as a dash.
- Volume takes the bottom fifth of the plot, on its own scale with no labels.

Related: Chart, LineChart, BarChart.
