<!-- Generated from the doc file by scripts/generate.mjs; do not edit. -->

# Heatmap

A number for each pair of two categories, or for each day, as shaded cells. Status: preview.

```ts
import { Heatmap } from '@liulidesign/charts/Heatmap';
```

Heatmap draws a grid of square cells, one per row of data, each shaded by its number in one colour sorted into a few steps. Give `x` and `y` to lay out a matrix (hours by weekday), or `dateField` for a calendar of days: one column a week from the user's first weekday. A key under it reads "Less … More". With `onChange` a tap on a cell chooses it and its number is read out.

## Examples

### Hours by weekday, a cell chosen by a tap

```tsx
import { useLocal } from '@lingxia/view';
import { Heatmap } from '@liulidesign/charts/Heatmap';

const hours = ['6', '8', '10', '12', '14', '16', '18', '20', '22'];
const visits = weekdays.flatMap((weekday, row) => hours.map((hour, column) => {
  const weekend = row >= 5;
  const peak = Math.exp(-((column - (weekend ? 4 : 3)) ** 2) / 6) * 80 + Math.exp(-((column - 7) ** 2) / 3) * (weekend ? 30 : 55);
  return { weekday, hour, visits: Math.round(peak + ((row * 7 + column * 3) % 11)) };
}));

/** Visits by hour across each weekday: tap a cell to read it. */
export function Hours() {
  const cell = useLocal<string | null>(null);
  return <Heatmap rows={visits} x="hour" y="weekday" valueField="visits" label="Visits by hour and weekday" title="Visits" description="By hour of day" bind={cell} data-testid="hours" />;
}
```

### A calendar of days, one column a week

```tsx
import { Heatmap } from '@liulidesign/charts/Heatmap';

const days = monthDays.flatMap(([month, from, to]) => Array.from({ length: to - from + 1 }, (_, at) => `2026-${String(month).padStart(2, '0')}-${String(from + at).padStart(2, '0')}`))
  .map((day, index) => {
    const weekday = (index + 3) % 7;
    const count = weekday === 0 || weekday === 6 ? (index % 5 === 0 ? 2 : 0) : (index * 7) % 9;
    return { day, count };
  });

/** A calendar of days, one column a week: the days with nothing are the lightest shade. */
export function Calendar() {
  return <Heatmap rows={days} dateField="day" valueField="count" label="Contributions by day" title="Contributions" description="Last 20 weeks" color={3} steps={4} data-testid="days" />;
}
```

## Props

| Prop | Type | Default | Description |
| --- | --- | --- | --- |
| `title` | `string` |  | The heading above the plot, and the chart's accessible name unless `label` says more. |
| `label` | `string` |  | The chart's accessible name: what it shows ("Revenue by month"). Defaults to `title`. |
| `x` | `ChartCategoryField<Row>` |  | The field that names each column: an hour, a week. Columns run in the order their names first appear. |
| `y` | `ChartCategoryField<Row>` |  | The field that names each row of cells: a weekday, a team. Rows run in the order their names first appear. |
| `dateField` | `ChartCategoryField<Row>` |  | Lays the cells out as a calendar of days: the field holds a day as `YYYY-MM-DD`; each column is a week starting on the user's first weekday, each row a weekday, from the first day given to the last. |
| `rows` (required) | `readonly Row[]` |  | One row per cell; a cell without a row, or without a number, is drawn empty. |
| `valueField` (required) | `ChartNumberField<Row>` |  | The field that holds each cell's number. |
| `description` | `string` |  |  |
| `formatValue` | `((value: number) => string)` |  | Turns a number into the text shown and read. By default the number as the page's language writes it, grouped (`Intl.NumberFormat`). |
| `summarize` | `ChartSummarize` |  | Writes the summary a screen reader hears from the chart's facts. By default, sentences in the page's language (`@liulidesign/charts/summary`). |
| `steps` | `number` | `5` | How many shades the values are sorted into, from the lightest to the full colour. |
| `color` | `ChartColor` | `1` | The colour whose shades the cells take. |
| `legendPosition` | `ChartLegendPosition` | `'bottom'` | Where the key "Less … More", naming each shade's range, goes. |
| `value` | `string \| null` |  | The chosen cell's key: `x\|y` for a matrix, the day for a calendar. It is outlined and read out. |
| `onChange` | `((key: string \| null) => void)` |  | Makes a tap on a cell choose it; runs with its key, or `null` when the chosen one is tapped again. |
| `defaultValue` | `string \| null` |  | Where the choice starts when the chart keeps it itself: give this instead of `value`; `onChange` still hears each choice. |
| `bind` | `Local<string \| null>` |  | A View-local cell holding the chosen key, read and written instead of `value` with `onChange`; `onChange` still hears each choice. |
| `size` | `ChartSize` | `'md'` |  |
| `isLoading` | `boolean` | `false` |  |
| `error` | `string` |  |  |
| `emptyLabel` | `string` |  | What to say when no cell has a number. Defaults to "No data" in the page's language. |
| `emptyHint` | `string` |  | A second, quieter line under `emptyLabel`: what to do next. |
| `onRetry` | `(() => void)` |  | With `error`: tries again. |
| `retryLabel` | `string` |  | The words on the retry button. Defaults to "Try again" in the page's language. |
| `className` | `string` |  |  |
| `data-testid` | `string` |  | On the chart; the cells are `<id>-cells`. |

- `x` + `y` | `dateField`: props from one side only.

## Anatomy

| Part | Element | Required | Description |
| --- | --- | --- | --- |
| grid | `<view>` | yes | The row names and the cells beside them. |
| rowNames | `<view>` | yes | Each row's name at the start; a calendar names every other weekday. |
| columnNames | `<view>` | yes | Each column's name along the top; a calendar names a month over the week it starts. |
| cells | `<view>` | yes | A box with the grid's proportions, as wide as the body. |
| drawing | `<vector>` | yes | Every cell in one drawing, empty ones faint; the chosen one outlined. Hidden from assistive tech, which reads the cells in a list. |
| key | `<view>` | no | The shades from "Less" to "More". |
| reading | `<view>` | yes | Every cell with a number as "name: value", for assistive tech only; with `onChange` each is a button. |

## What an app may override

- `className`: classes merged after the recipe's, so they win.
- The recipe, `heatmapRecipe` from `@liulidesign/charts/Heatmap/recipe`: the classes of each part, to style an element of your own to match. The component does not read a changed copy.
- Scale tokens it reads, set in the app's stylesheet under `@theme`: `--text-caption`.
- Colour roles it paints with, set by the theme pack: `text-muted`.

## Accessibility

- Pattern: none.
- Name: label.
- Description: none.
- States: pressed (from value); busy (from isLoading).
- Tab: Moves through the cells in the reading list when they can be chosen.
- Enter or Space: Chooses the cell, or lets it go.
- Shades alone carry the number on screen; every cell is read with its value, and a summary gives the lowest and highest.
- The cells are one drawing whatever their number, so a year of days costs as much as a week.

| Contrast | Pair | Minimum | Light | Dark |
| --- | --- | --- | --- | --- |
| the darkest shade | `chart-1` on `surface` | 3:1 | 5.62:1 | 6.19:1 |
| names and key | `text-muted` on `surface` | 4.5:1 | 5.89:1 | 6.64:1 |

Ratios are computed from @lingxia/view/theme and rounded down.

## Guidance

- Do: Use it to find when or where something peaks across two dimensions: hours by weekday, days of a year.
- Do: Keep `steps` at four to six; more shades are hard to tell apart.
- Do: Give the rows in the order the names should run; the matrix keeps the order each name first appears in.
- Don't: Use it to compare exact values; use a BarChart.
- Don't: Use it for values below and above zero meaning opposite things; one colour cannot show two directions.

## Limits

- Shades split the range from zero, or from the lowest value when it is below zero, to the highest, evenly.
- A calendar needs days as `YYYY-MM-DD`; other values are left out.

Related: Chart, BarChart.
