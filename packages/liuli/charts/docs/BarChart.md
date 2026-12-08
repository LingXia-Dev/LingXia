<!-- Generated from the doc file by scripts/generate.mjs; do not edit. -->

# BarChart

Amounts by category, as bars on a zero line, with selection and grouped series. Status: preview.

```ts
import { BarChart } from '@liulidesign/charts/BarChart';
```

BarChart compares amounts across a few categories: orders by weekday, sales by quarter. It takes rows and the names of the fields to draw, so the same rows can feed another chart or a table; the names are fields of the rows' own type (`Row`), so a misspelt one fails to compile. Each category can be pressed to read its value, several series stand side by side, and values below zero hang from the same line. A target or an average can be drawn across the bars as a named reference line. With `lines`, up to two lines ride over standing bars: by default on their own scale at the end, so an amount and a rate share one chart, or with `linesScale="shared"` on the bars' scale, as a target does; each scale is titled by `barsLabel` and `linesLabel`. A series that names `lowField` and `highField` stands an error bar over each of its bars, on standing bars side by side; bars with error bars carry no figures. Bars grow from zero once the plot is laid out and move to new values, their figures with them; with reduced motion they are drawn at once.

## Examples

### One series, with selection

```tsx
import { useLocal } from '@lingxia/view';
import { BarChart } from '@liulidesign/charts/BarChart';

const week = [
  { day: 'Mon', orders: 132 }, { day: 'Tue', orders: 148 }, { day: 'Wed', orders: 121 }, { day: 'Thu', orders: 163 },
  { day: 'Fri', orders: 187 }, { day: 'Sat', orders: 96 }, { day: 'Sun', orders: 74 },
];

/** Tap a bar to choose it, or drag across the bars; tap the chosen bar again to let go. */
export function Orders() {
  const day = useLocal<string | null>(null);
  return (
    <BarChart
      rows={week}
      x="day"
      y="orders"
      label="Orders by weekday"
      title="Orders"
      description="This week"
      bind={day}
      data-testid="orders"
    />
  );
}
```

### Two series, with a legend that hides them

```tsx
import { useLocal } from '@lingxia/view';
import { BarChart } from '@liulidesign/charts/BarChart';

const channels = [
  { quarter: 'Q1', online: 42, store: 31 }, { quarter: 'Q2', online: 48, store: 29 },
  { quarter: 'Q3', online: 55, store: 33 }, { quarter: 'Q4', online: 67, store: 38 },
];
const thousands = (value: number) => `${value < 0 ? '-' : ''}$${Math.abs(value)}k`;

/** Two series side by side; the legend shows and hides each. */
export function Grouped() {
  const hidden = useLocal<readonly string[]>([]);
  return (
    <BarChart
      rows={channels}
      x="quarter"
      y={[{ field: 'online', label: 'Online' }, { field: 'store', label: 'In store' }]}
      label="Sales by quarter and channel"
      title="Sales by channel"
      formatValue={thousands}
      hiddenSeries={hidden.value}
      onHiddenSeriesChange={hidden.set}
      data-testid="channels"
    />
  );
}
```

### Two series as one bar, its total

```tsx
import { BarChart } from '@liulidesign/charts/BarChart';

const channels = [
  { quarter: 'Q1', online: 42, store: 31 }, { quarter: 'Q2', online: 48, store: 29 },
  { quarter: 'Q3', online: 55, store: 33 }, { quarter: 'Q4', online: 67, store: 38 },
];
const thousands = (value: number) => `${value < 0 ? '-' : ''}$${Math.abs(value)}k`;

/** The same two channels as one bar per quarter: the bar is the quarter's total, each channel a piece of it. */
export function Stacked() {
  return (
    <BarChart
      rows={channels}
      x="quarter"
      y={[{ field: 'online', label: 'Online' }, { field: 'store', label: 'In store' }]}
      layout="stacked"
      label="Sales by quarter, online and in store"
      title="Sales"
      formatValue={thousands}
      data-testid="stacked"
    />
  );
}
```

### A ranked list, each name over its bar

```tsx
import { useLocal } from '@lingxia/view';
import { BarChart } from '@liulidesign/charts/BarChart';

const apps = [
  { app: 'Messages', minutes: 94 }, { app: 'Maps and navigation', minutes: 61 }, { app: 'Photos', minutes: 38 },
  { app: 'Music', minutes: 27 }, { app: 'Calendar', minutes: 12 },
];
const minutes = (value: number) => `${Math.floor(value / 60) ? `${Math.floor(value / 60)} h ` : ''}${value % 60} min`;

/** A ranked list: each name over its bar, with room for long names; tap a line to choose it. */
export function Horizontal() {
  const app = useLocal<string | null>(null);
  return (
    <BarChart rows={apps} x="app" y="minutes" orientation="horizontal" label="Screen time by app" title="Screen time" description="Today" formatValue={minutes} bind={app} data-testid="apps" />
  );
}
```

### Stacked and lying down

```tsx
import { BarChart } from '@liulidesign/charts/BarChart';

const channels = [
  { quarter: 'Q1', online: 42, store: 31 }, { quarter: 'Q2', online: 48, store: 29 },
  { quarter: 'Q3', online: 55, store: 33 }, { quarter: 'Q4', online: 67, store: 38 },
];
const thousands = (value: number) => `${value < 0 ? '-' : ''}$${Math.abs(value)}k`;

/** Stacked and lying down: each quarter's total at the end of its line, the channels as pieces of its bar. */
export function HorizontalStacked() {
  return (
    <BarChart
      rows={channels}
      x="quarter"
      y={[{ field: 'online', label: 'Online' }, { field: 'store', label: 'In store' }]}
      layout="stacked"
      orientation="horizontal"
      label="Sales by quarter, online and in store"
      title="Sales"
      formatValue={thousands}
      data-testid="lying-stacked"
    />
  );
}
```

### Grouped lying bars against a scale

```tsx
import { BarChart } from '@liulidesign/charts/BarChart';

const channels = [
  { quarter: 'Q1', online: 42, store: 31 }, { quarter: 'Q2', online: 48, store: 29 },
  { quarter: 'Q3', online: 55, store: 33 }, { quarter: 'Q4', online: 67, store: 38 },
];
const thousands = (value: number) => `${value < 0 ? '-' : ''}$${Math.abs(value)}k`;

/** Grouped and lying down: with no figure on each line, the bars read against a scale under them. */
export function HorizontalGrouped() {
  return (
    <BarChart
      rows={channels}
      x="quarter"
      y={[{ field: 'online', label: 'Online' }, { field: 'store', label: 'In store' }]}
      orientation="horizontal"
      label="Sales by quarter, online and in store"
      title="Sales"
      formatValue={thousands}
      data-testid="lying-grouped"
    />
  );
}
```

### A limit marked through lying bars

```tsx
import { BarChart } from '@liulidesign/charts/BarChart';

const apps = [
  { app: 'Messages', minutes: 94 }, { app: 'Maps and navigation', minutes: 61 }, { app: 'Photos', minutes: 38 },
  { app: 'Music', minutes: 27 }, { app: 'Calendar', minutes: 12 },
];
const minutes = (value: number) => `${Math.floor(value / 60) ? `${Math.floor(value / 60)} h ` : ''}${value % 60} min`;

/** A limit across lying bars: a mark through each bar it crosses, named once under the lines. */
export function HorizontalLimit() {
  return (
    <BarChart
      rows={apps}
      x="app"
      y="minutes"
      orientation="horizontal"
      references={[{ value: 60, label: 'Daily limit' }]}
      label="Screen time by app, against a daily limit"
      title="Screen time"
      description="Today"
      formatValue={minutes}
      data-testid="apps-limit"
    />
  );
}
```

### Values above and below zero

```tsx
import { BarChart } from '@liulidesign/charts/BarChart';

const thousands = (value: number) => `${value < 0 ? '-' : ''}$${Math.abs(value)}k`;
const cash = [
  { month: 'Jan', net: 12 }, { month: 'Feb', net: -5 }, { month: 'Mar', net: 8 }, { month: 'Apr', net: -11 },
  { month: 'May', net: 3 }, { month: 'Jun', net: 15 },
];

/** Values on both sides of zero stand on one line. */
export function Signed() {
  return <BarChart rows={cash} x="month" y="net" label="Net cash flow by month" title="Net cash flow" formatValue={thousands} data-testid="cash" />;
}
```

### A target and an average across the bars

```tsx
import { BarChart } from '@liulidesign/charts/BarChart';

const week = [
  { day: 'Mon', orders: 132 }, { day: 'Tue', orders: 148 }, { day: 'Wed', orders: 121 }, { day: 'Thu', orders: 163 },
  { day: 'Fri', orders: 187 }, { day: 'Sat', orders: 96 }, { day: 'Sun', orders: 74 },
];

/** A target and the week's average, worked out from the bars; each label keeps clear of the other and of the figures. */
export function Target() {
  return (
    <BarChart
      rows={week}
      x="day"
      y="orders"
      label="Orders by weekday"
      title="Orders"
      description="This week"
      references={[{ value: 160, label: 'Target' }, { auto: 'average' }]}
      data-testid="target"
    />
  );
}
```

### A range to stay in, behind the bars

```tsx
import { BarChart } from '@liulidesign/charts/BarChart';

const week = [
  { day: 'Mon', orders: 132 }, { day: 'Tue', orders: 148 }, { day: 'Wed', orders: 121 }, { day: 'Thu', orders: 163 },
  { day: 'Fri', orders: 187 }, { day: 'Sat', orders: 96 }, { day: 'Sun', orders: 74 },
];
const sleep = [
  { night: 'Mon', hours: 6.4 }, { night: 'Tue', hours: 7.2 }, { night: 'Wed', hours: 7.8 }, { night: 'Thu', hours: 5.9 },
  { night: 'Fri', hours: 8.3 }, { night: 'Sat', hours: 9.1 }, { night: 'Sun', hours: 7.5 },
];

/** A zone behind the bars: the range to stay in, named with both ends. */
export function Zone() {
  return (
    <BarChart
      rows={sleep}
      x="night"
      y="hours"
      label="Hours slept by night"
      title="Sleep"
      description="This week, hours"
      formatValue={value => value.toFixed(1)}
      references={[{ value: 7, to: 9, label: 'Goal' }]}
      data-testid="sleep"
    />
  );
}
```

### A span of days and the trend over them all

```tsx
import { BarChart } from '@liulidesign/charts/BarChart';

const week = [
  { day: 'Mon', orders: 132 }, { day: 'Tue', orders: 148 }, { day: 'Wed', orders: 121 }, { day: 'Thu', orders: 163 },
  { day: 'Fri', orders: 187 }, { day: 'Sat', orders: 96 }, { day: 'Sun', orders: 74 },
];
const days = Array.from({ length: 30 }, (_, index) => ({ day: `${index + 1} Jun`, steps: 4200 + ((index * 37) % 11) * 610 + (index % 7 === 5 ? 3800 : 0) }));

/** The month's trend over its days, and the week a step challenge ran. */
export function Trend() {
  return (
    <BarChart rows={days} x="day" y="steps" label="Steps by day in June" title="Steps" description="June"
      references={[{ x: '8 Jun', to: '14 Jun', label: 'Challenge' }, { auto: 'trend' }]} data-testid="trend" />
  );
}
```

### Gains and losses in their own tones

```tsx
import { BarChart } from '@liulidesign/charts/BarChart';

const thousands = (value: number) => `${value < 0 ? '-' : ''}$${Math.abs(value)}k`;
const cash = [
  { month: 'Jan', net: 12 }, { month: 'Feb', net: -5 }, { month: 'Mar', net: 8 }, { month: 'Apr', net: -11 },
  { month: 'May', net: 3 }, { month: 'Jun', net: 15 },
];

/** Each bar takes the tone of what its value means: a gain, a loss. The figures keep their signs, so colour is not the only cue. */
export function Tones() {
  return (
    <BarChart
      rows={cash}
      x="month"
      y="net"
      toneOf={row => (row.net < 0 ? 'negative' : 'positive')}
      label="Net cash flow by month"
      title="Net cash flow"
      formatValue={thousands}
      data-testid="tones"
    />
  );
}
```

### One bar picked out, the rest stepped back

```tsx
import { BarChart } from '@liulidesign/charts/BarChart';

const week = [
  { day: 'Mon', orders: 132 }, { day: 'Tue', orders: 148 }, { day: 'Wed', orders: 121 }, { day: 'Thu', orders: 163 },
  { day: 'Fri', orders: 187 }, { day: 'Sat', orders: 96 }, { day: 'Sun', orders: 74 },
];

/** One bar picked out in another colour, the rest stepped back: the latest week. */
export function Highlight() {
  return (
    <BarChart
      rows={week}
      x="day"
      y="orders"
      toneOf={(_, index) => (index === week.length - 1 ? 1 : 'neutral')}
      label="Orders by weekday, today picked out"
      title="Orders"
      description="Today against the week"
      data-testid="highlight"
    />
  );
}
```

### Thirty bars

```tsx
import { useLocal } from '@lingxia/view';
import { BarChart } from '@liulidesign/charts/BarChart';

const days = Array.from({ length: 30 }, (_, index) => ({ day: `${index + 1} Jun`, steps: 4200 + ((index * 37) % 11) * 610 + (index % 7 === 5 ? 3800 : 0) }));

/** Thirty bars at phone width: the bars narrow, and only the first and last are labelled. */
export function Month() {
  const day = useLocal<string | null>('14 Jun');
  return <BarChart rows={days} x="day" y="steps" label="Steps by day in June" title="Steps" description="June" bind={day} data-testid="steps" />;
}
```

### Money, the scale written short

```tsx
import { useView } from '@lingxia/view';
import { numberFormat } from '../format';
import { BarChart } from '@liulidesign/charts/BarChart';

const revenue = months.map((month, index) => ({ month, revenue: 1180000 + index * 74300 + ((index * 5) % 7) * 41900 }));

/** Money: the scale written short, "$2M"; the readout to the dollar. */
export function Revenue() {
  const { language } = useView().env;
  return (
    <BarChart rows={revenue} x="month" y="revenue" label="Revenue by month" title="Revenue" description="2026"
      formatValue={numberFormat(language, { currency: 'USD', maximumFractionDigits: 0 })}
      formatScale={numberFormat(language, { currency: 'USD', notation: 'compact' })} data-testid="revenue" />
  );
}
```

### With lines: an amount and a rate, each on its own scale

```tsx
import { useLocal, useView } from '@lingxia/view';
import { numberFormat } from '../format';
import { BarChart } from '@liulidesign/charts/BarChart';

const halfYear = [
  { month: 'Jan', orders: 1240, rate: 0.031 }, { month: 'Feb', orders: 1380, rate: 0.034 }, { month: 'Mar', orders: 1610, rate: 0.029 },
  { month: 'Apr', orders: 1490, rate: 0.036 }, { month: 'May', orders: 1820, rate: 0.041 }, { month: 'Jun', orders: 2050, rate: 0.044 },
];

/** With `lines`: orders as bars on their scale, the conversion rate as a line on its own: tap a month to read both. */
export function WithLines() {
  const { language } = useView().env;
  const month = useLocal<string | null>('May');
  return (
    <BarChart
      rows={halfYear}
      x="month"
      y={[{ field: 'orders', label: 'Orders' }]}
      lines={[{ field: 'rate', label: 'Conversion' }]}
      barsLabel="Orders"
      linesLabel="Conversion"
      formatLines={numberFormat(language, { isPercent: true, maximumFractionDigits: 1 })}
      label="Orders and conversion by month"
      title="Orders"
      description="First half"
      bind={month}
      defaultHiddenSeries={[]}
      data-testid="combo"
    />
  );
}
```

### With lines: two bar series and a target on one scale

```tsx
import { BarChart } from '@liulidesign/charts/BarChart';

const week = [
  { day: 'Mon', orders: 132 }, { day: 'Tue', orders: 148 }, { day: 'Wed', orders: 121 }, { day: 'Thu', orders: 163 },
  { day: 'Fri', orders: 187 }, { day: 'Sat', orders: 96 }, { day: 'Sun', orders: 74 },
];
const weeks = Array.from({ length: 12 }, (_, index) => ({
  week: `W${index + 1}`, online: 300 + ((index * 53) % 140), store: 220 + ((index * 31) % 90), target: 560 + index * 6,
}));

/** With `lines` on the bars' scale: two bar series and a target. */
export function WithLinesShared() {
  return (
    <BarChart
      rows={weeks}
      x="week"
      y={[{ field: 'online', label: 'Online' }, { field: 'store', label: 'In store' }]}
      lines={[{ field: 'target', label: 'Target' }]}
      linesScale="shared"
      barsLabel="Sales"
      label="Sales by week against target"
      title="Weekly sales"
      data-testid="weeks"
    />
  );
}
```

## Props

| Prop | Type | Default | Description |
| --- | --- | --- | --- |
| `title` | `string` |  | The heading above the plot, and the chart's accessible name unless `label` says more. |
| `label` | `string` |  | The chart's accessible name: what it shows ("Revenue by month"). Defaults to `title`. |
| `rows` (required) | `readonly Row[]` |  | The rows, one per category, in the order drawn. |
| `x` (required) | `ChartCategoryField<Row>` |  | The field that names each category: "month". |
| `y` (required) | `readonly ChartSeries<Row>[] \| ChartNumberField<Row>` |  | The field that holds the number, or several series to draw side by side in each category. |
| `keyField` | `ChartCategoryField<Row>` |  | The field that identifies a row across updates and in `value`. By default `x`. |
| `color` | `ChartColor` | `1` | The colour of a single `y` field; a series list gives each series its own. |
| `description` | `string` |  |  |
| `formatValue` | `((value: number) => string)` |  | Turns a number into the text shown and read: units, separators, the locale. By default the number as the page's language writes it, grouped (`Intl.NumberFormat`). |
| `formatScale` | `((value: number) => string)` |  | Turns a number on the scale into words. By default `formatValue` when given, else the number, compact once the values reach ten thousand ("40K"); build one with `numberFormat` from `@liulidesign/charts/format`. |
| `summarize` | `ChartSummarize` |  | Writes the summary a screen reader hears from the chart's facts. By default, sentences in the page's language (`@liulidesign/charts/summary`). |
| `xLabels` | `BarChartLabels` | `'fit'` | Category labels under the bars: `fit` writes as many as fit side by side, each under its bar; `all` every one, cut short where it is too long; `ends` the first and last. |
| `valueLabels` | `BarChartValueLabels` | `'auto'` | How the chart shows its scale. `auto` writes each value over its bar up to eight bars of one series, and otherwise the top of the scale, a round number, above the plot; `always` writes every value of one series; `none` shows neither. |
| `legendPosition` | `ChartLegendPosition` | `'bottom'` | Shown when there is more than one series. |
| `legendLabel` | `string` |  | The legend's accessible name; by default the chart's `label`. |
| `value` | `string \| null` |  | The chosen row's key; its bars keep their colour and the rest step back. |
| `onChange` | `((key: string \| null) => void)` |  | Makes each category a button, up to 36 of them; runs with its key, or `null` when the chosen one is pressed again. A drag across the bars chooses each it passes. |
| `defaultValue` | `string \| null` |  | Where the choice starts when the chart keeps it itself: give this instead of `value`; `onChange` still hears each choice. |
| `bind` | `Local<string \| null>` |  | A View-local cell holding the chosen key, read and written instead of `value` with `onChange`; `onChange` still hears each choice. |
| `toneOf` | `((row: Row, index: number) => BarChartTone \| undefined)` |  | Colours each bar by its row: `positive` and `negative` for a gain and a loss, `neutral` to step one back, or a series colour to pick one out. Undefined keeps the series colour. One series only; say the meaning in the label or the values too, as a colour alone is not read. |
| `layout` | `BarChartLayout` | `'grouped'` | `stacked` piles a category's series into one bar, each on the one before, so the bar is their total; the scale reaches the largest. |
| `orientation` | `BarChartOrientation` | `'vertical'` | `horizontal` lays each category on its own line, its name and value over a bar that runs from the start: for long names and ranked lists. It draws no scale, axis labels or references. |
| `hiddenSeries` | `readonly string[]` | `[]` | Series fields not drawn at present. |
| `onHiddenSeriesChange` | `((fields: readonly string[]) => void)` |  | Makes each legend entry a button that shows or hides its series. |
| `defaultHiddenSeries` | `readonly string[]` |  | The series hidden at first when the chart keeps them itself: give this instead of `hiddenSeries`; the legend entries then toggle them, and `onHiddenSeriesChange` still hears each change. |
| `references` | `readonly ChartReference[]` | `[]` | Marks drawn on the plot, each named: a level across it (a target, or with `auto` a series' highest, lowest or average), with `to` a zone; a place along x (`x`, a row's x value) as a line down its bar, with `to` a span of bars; standing bars only; or `{ auto: 'trend' }`, the straight line that best fits a series. The range widens to hold them. |
| `domainMin` | `number` |  | Widens the value range downward; zero is always in range. |
| `domainMax` | `number` |  | Widens the value range upward, so charts that are compared share a scale. |
| `size` | `ChartSize` | `'md'` |  |
| `isLoading` | `boolean` | `false` |  |
| `error` | `string` |  |  |
| `emptyLabel` | `string` |  | What to say when no row has a number. Defaults to "No data" in the page's language. |
| `emptyHint` | `string` |  | A second, quieter line under `emptyLabel`: what to do next. |
| `onRetry` | `(() => void)` |  | With `error`: tries again. |
| `retryLabel` | `string` |  | The words on the retry button. Defaults to "Try again" in the page's language. |
| `className` | `string` |  |  |
| `data-testid` | `string` |  | On the chart; a bar's button is `<id>-<key>`. With `lines`, the plot is `<id>-plot` and a category's reading `<id>-category-<key>`. |
| `lines` | `ChartNumberField<Row> \| readonly ChartSeries<Row>[]` |  | Lines over the bars: a field, or up to two series. The bars then take up to three series, standing and side by side. |
| `linesScale` | `"own" \| "shared"` | `'own'` | Whether the lines read against their own scale at the end, or the bars' one, as a target does. |
| `barsLabel` | `string` |  | With `lines`, what the bars measure, over their scale at the start: "Orders". |
| `linesLabel` | `string` |  | With `lines`, what the lines measure, over their scale at the end: "Conversion". |
| `formatLines` | `((value: number) => string)` |  | Turns a line's number into words: a rate as a percent, say. By default the number as the page's language writes it. |

- `formatScale` + `xLabels` + `valueLabels` + `toneOf` | `lines` + `linesScale` + `barsLabel` + `linesLabel` + `formatLines`: props from one side only.

## Anatomy

| Part | Element | Required | Description |
| --- | --- | --- | --- |
| scale | `<text>` | no | The top of the scale, a round number, above a hairline; shown when the bars carry no figures. |
| value | `<text>` | no | A bar's value, written over it (under it, below zero). |
| plot | `<view>` | yes | The box the marks and the slots share. |
| drawing | `<vector>` | yes | The bars: every bar of a series is one outline, rounded on its free end; both sides of zero in one drawing, and a fainter one for bars that stepped back. Hidden from assistive tech. |
| baseline | `<view>` | yes | The zero line, the chart's only rule; it moves with the bars when new data shifts zero. |
| slots | `<view>` | yes | The row of categories over the drawing; a list for assistive tech when the bars cannot be pressed. |
| slot | `<button>` | yes | One category at full height: its name and values for assistive tech, its press target, and its figure when bars carry them. |
| labels | `<view>` | no | Category names under the bars: as many as fit side by side, each under its bar. |

## What an app may override

- `className`: classes merged after the recipe's, so they win.
- The recipe, `barChartRecipe` from `@liulidesign/charts/BarChart/recipe`: the classes of each part, to style an element of your own to match. The component does not read a changed copy.
- Scale tokens it reads, set in the app's stylesheet under `@theme`: `--text-caption`, `--text-footnote`.
- Colour roles it paints with, set by the theme pack: `line`, `line-strong`, `text`, `text-muted`.

## Accessibility

- Pattern: none.
- Name: label.
- Description: none.
- States: pressed (from value); busy (from isLoading).
- Tab: Moves through the categories when they can be pressed.
- Enter or Space: Chooses the category, or lets it go.
- Left and Right: Past 36 categories, with `onChange`, on the plot: chooses the previous or next category.
- Each category is read as its name and values: "Thu: 163", or "Q3: Online $55k, In store $33k". With `onChange` each is a button that reports pressed; without it the plot is a list.
- With `summarize`, a sentence with the range, the lowest and highest values and the trend is read before the bars.
- Choosing a category is reported as pressed on its button. Where the bars carry no figures (grouped bars, more than eight bars) a readout line above the plot shows the chosen category and announces it; where every bar carries its value there is no readout line.
- A reference (`references`) is a dashed line across the plot, named at the end edge with its value, and read after the values as "Target, 160". Its label sits above the line at the end edge, below it when that is taken, slid along the line toward the start when both are, and shows the value alone only when it cannot slide; it never covers another label, a figure or the plot's edge. The line lies under the bars and breaks around each figure it would cross. It takes no press or focus.
- A place (`{ x }`) is a dashed line down the plot, a span (`{ x, to }`) shades between two, each named at its top and read after the values as "Release, 12 Sep". A trend (`{ auto: 'trend' }`) is a dashed line from the first point to the last, named where it ends and read as "Trend, 2,100 to 3,050".
- Figures over the bars and the scale label are hidden from assistive tech: each category already reads its values.
- The chosen category keeps its colour and the others step back to 30%, which is not a contrast claim: the pressed state and the readout say which is chosen.
- A category's press target is its full-height slot, as wide as the plot divided by the number of categories: 41 px for seven bars at 360 pt, under 10 px for thirty. Past 36 categories the bars are not buttons.
- With `onChange`, a finger dragged across the bars chooses each it passes, and a vertical drag that starts on the chart still scrolls the page. Past 36 categories the plot is one keyboard stop instead: a tap chooses the bar it lifts on, and Left and Right or a screen reader's adjust step through the categories.
- The zero line is a quiet rule with no contrast minimum: the bars' own feet show where zero is.
- A chart is one element per category and about a dozen more, whatever the number of bars; the bars themselves are one or two drawings.
- Series in a group differ by colour and by position, and the legend lists them in the order drawn.

| Contrast | Pair | Minimum | Light | Dark |
| --- | --- | --- | --- | --- |
| a reference's label | `text-muted` on `surface` | 4.5:1 | 5.89:1 | 6.64:1 |
| a reference's dashed line | `text-muted` on `surface` | 3:1 | 5.89:1 | 6.64:1 |
| first series, as a bar | `chart-1/85` on `surface` | 3:1 | 4.20:1 | 4.85:1 |
| second series, as a bar | `chart-2/85` on `surface` | 3:1 | 3.51:1 | 5.54:1 |
| third series, as a bar | `chart-3/85` on `surface` | 3:1 | 3.39:1 | 5.85:1 |
| fourth series, as a bar | `chart-4/85` on `surface` | 3:1 | 4.40:1 | 5.49:1 |
| fifth series, as a bar | `chart-5/85` on `surface` | 3:1 | 4.20:1 | 6.36:1 |
| sixth series, as a bar | `chart-6/85` on `surface` | 3:1 | 5.29:1 | 4.19:1 |
| seventh series, as a bar | `chart-7/85` on `surface` | 3:1 | 6.51:1 | 6.25:1 |
| eighth series, as a bar | `chart-8/85` on `surface` | 3:1 | 3.67:1 | 7.91:1 |
| second series, straight on the page | `chart-2/85` on `canvas` | 3:1 | 3.33:1 | 6.01:1 |
| third series, straight on the page | `chart-3/85` on `canvas` | 3:1 | 3.22:1 | 6.34:1 |
| title and figures | `text` on `surface` | 4.5:1 | 16.26:1 | 13.87:1 |
| description, labels and legend | `text-muted` on `surface` | 4.5:1 | 5.89:1 | 6.64:1 |

Ratios are computed from @lingxia/view/theme and rounded down.

## Guidance

- Do: Pass rows as they are and name the fields: `x="day" y="orders"`. Pass a new array when the data changes; the bars are rebuilt only then.
- Do: Format values with `formatValue`, in the person's locale and units, and keep them short: a figure over a bar has the bar's width.
- Do: Pass `summarize` so a screen reader gets the finding first.
- Do: Keep to about twelve categories on a phone when each should be pressed.
- Do: Give charts that are compared the same `domainMax`.
- Do: With `lines`, title both scales with `barsLabel` and `linesLabel`; use `linesScale="shared"` for a line in the bars' own unit, such as a target.
- Do: At large text, figures that would touch give way to the top of the scale, unless `valueLabels="always"`; their line grows with them.
- Don't: Use bars for a trend over many points in time; use LineChart.
- Don't: Draw more than three series side by side on a phone.
- Don't: Colour single-series bars differently from each other; colour says which series.
- Don't: Start a bar anywhere but zero; the chart does not let you.
- Don't: Put two unrelated measures on two scales to suggest they move together.

## Not yet

| Missing | Needs | Meanwhile |
| --- | --- | --- |
| Ticks between zero and the top of the scale. | nothing from the View | Each value over its bar up to eight bars, the top of the scale beyond; category labels are fitted. |
| A tooltip by the bar. | nothing from the View | The value is over the bar, or in the readout above the plot, where a finger does not cover it. |
| Fitted labels and scrubbing on a host built before `useElement().box` and `onPointer`. | a newer host | All category labels up to seven bars, the first and last beyond; a press on a bar. |
| Series told apart without colour. | pattern fills | Position within the group, the legend's order, and each bar's spoken name. |

## Limits

- With `lines`, up to three bar series and two lines, standing and side by side; a line's own scale fits its values.
- Places, spans and trends are drawn on standing bars without `lines`; a trend is not drawn on stacked bars.

Related: Chart, LineChart, PieChart, Sparkline.
