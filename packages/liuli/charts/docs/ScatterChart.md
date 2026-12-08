<!-- Generated from the doc file by scripts/generate.mjs; do not edit. -->

# ScatterChart

Points placed by two numbers, to show how one goes with the other. Status: preview.

```ts
import { ScatterChart } from '@liulidesign/charts/ScatterChart';
```

ScatterChart places one point per row by two numeric fields, on round-numbered scales across and up with a hairline at each. Give `groupField` to colour points by group (the legend shows and hides each), or `sizeField` to draw bubbles whose area follows a third number. With `onChange` a tap chooses the nearest point; it is ringed and its numbers read out.

## Examples

### Three groups by colour, a point chosen by a tap

```tsx
import { useLocal } from '@lingxia/view';
import { ScatterChart } from '@liulidesign/charts/ScatterChart';

const people = Array.from({ length: 36 }, (_, index) => {
  const group = ['Rowers', 'Runners', 'Climbers'][index % 3];
  const height = 158 + ((index * 37) % 34) + (group === 'Rowers' ? 8 : 0);
  const weight = Math.round((height - 100) * (group === 'Runners' ? 0.82 : group === 'Rowers' ? 1.02 : 0.92) + ((index * 13) % 9) - 4);
  return { id: `p${index + 1}`, height, weight, group };
});

/** Three groups by colour: tap a point to read it; the legend shows and hides a group. */
export function Groups() {
  const point = useLocal<string | null>(null);
  return (
    <ScatterChart
      rows={people}
      x="height"
      y="weight"
      xLabel="Height (cm)"
      yLabel="Weight (kg)"
      groupField="group"
      keyField="id"
      label="Height and weight by sport"
      title="Height and weight"
      description="36 athletes"
      bind={point}
      defaultHiddenSeries={[]}
      data-testid="people"
    />
  );
}
```

### Bubbles sized by a third number

```tsx
import { ScatterChart } from '@liulidesign/charts/ScatterChart';

const cities = [
  { city: 'Northport', density: 4200, income: 52000, population: 820000 },
  { city: 'Eastfield', density: 1800, income: 61000, population: 240000 },
  { city: 'Lakeside', density: 2600, income: 47000, population: 410000 },
  { city: 'Riverton', density: 6100, income: 68000, population: 1900000 },
  { city: 'Hillcrest', density: 900, income: 39000, population: 95000 },
  { city: 'Bayview', density: 3500, income: 58000, population: 610000 },
  { city: 'Westgate', density: 5200, income: 72000, population: 1300000 },
];

/** Bubbles: each city's size is its population. */
export function Bubbles() {
  return (
    <ScatterChart
      rows={cities}
      x="density"
      y="income"
      sizeField="population"
      keyField="city"
      xLabel="People per km²"
      yLabel="Median income"
      label="Density, income and population by city"
      title="Cities"
      description="Bubble size is population"
      data-testid="cities"
    />
  );
}
```

### A log scale for numbers that span powers of ten

```tsx
import { useLocal } from '@lingxia/view';
import { ScatterChart } from '@liulidesign/charts/ScatterChart';

const animals = [
  { name: 'Bat', kg: 0.02, years: 20 }, { name: 'Mouse', kg: 0.03, years: 2 }, { name: 'Rat', kg: 0.3, years: 3 },
  { name: 'Rabbit', kg: 2, years: 9 }, { name: 'Cat', kg: 4, years: 15 }, { name: 'Dog', kg: 20, years: 13 },
  { name: 'Human', kg: 70, years: 80 }, { name: 'Horse', kg: 500, years: 30 }, { name: 'Elephant', kg: 5000, years: 70 },
  { name: 'Whale', kg: 90000, years: 90 },
];

/** A log scale: x by powers of ten, for numbers that span them. */
export function LogScale() {
  const animal = useLocal<string | null>(null);
  return (
    <ScatterChart rows={animals} x="kg" y="years" keyField="name" xScale="log" xLabel="Body mass (kg)" yLabel="Lifespan (years)"
      label="Lifespan by body mass" title="Lifespan by body mass" bind={animal} data-testid="animals" />
  );
}
```

### A time scale on round days

```tsx
import { ScatterChart } from '@liulidesign/charts/ScatterChart';

const readings = Array.from({ length: 37 }, (_, index) => ({
  at: start + index * 7_200_000,
  celsius: Math.round((12 + 6 * Math.sin(((index % 12) - 3) * Math.PI / 6) + index / 12) * 10) / 10,
}));

/** A time scale: x as instants, marked on round days in the page's time zone. */
export function TimeScale() {
  return (
    <ScatterChart rows={readings} x="at" y="celsius" xScale="time" yLabel="°C" label="Temperature over three days" title="Temperature"
      size="sm" data-testid="readings" />
  );
}
```

## Props

| Prop | Type | Default | Description |
| --- | --- | --- | --- |
| `title` | `string` |  | The heading above the plot, and the chart's accessible name unless `label` says more. |
| `label` | `string` |  | The chart's accessible name: what it shows ("Revenue by month"). Defaults to `title`. |
| `rows` (required) | `readonly Row[]` |  | One row per point. A row without a number on both axes is left out. |
| `x` (required) | `ChartNumberField<Row>` |  | The field read across: "height". |
| `y` (required) | `ChartNumberField<Row>` |  | The field read up: "weight". |
| `xLabel` | `string` |  | What the x axis measures, under it: "Height (cm)". |
| `yLabel` | `string` |  | What the y axis measures, over it: "Weight (kg)". |
| `groupField` | `ChartCategoryField<Row>` |  | The field that puts each point in a group, drawn in its own colour, up to eight; the legend names each and shows or hides it. |
| `sizeField` | `ChartNumberField<Row>` |  | The field that sizes each point by area, as a bubble. |
| `keyField` | `ChartCategoryField<Row>` |  | The field that names a point in its reading and readout, and identifies it in `value`. By default its place in `rows`. |
| `description` | `string` |  |  |
| `formatX` | `((value: number) => string)` |  | Turns an x number into words. By default the number as the page's language writes it, compact on the scale from ten thousand. |
| `formatY` | `((value: number) => string)` |  | Turns a y number into words. By default the number as the page's language writes it, compact on the scale from ten thousand. |
| `formatSize` | `((value: number) => string)` |  | Turns a size number into words in the readout and reading. By default the number as the page's language writes it. |
| `summarize` | `ChartSummarize` |  | Writes the summary a screen reader hears from the chart's facts. By default, sentences in the page's language (`@liulidesign/charts/summary`). |
| `xDomain` | `readonly [number, number]` |  | The x range drawn, so charts that are compared share it. By default round numbers around the data. |
| `yDomain` | `readonly [number, number]` |  | The y range drawn. By default round numbers around the data. |
| `xScale` | `CartesianKind` | `'linear'` | `log` places x by powers of ten, for values that span them; `time` reads x as instants (milliseconds since 1970) and marks round days, months or hours in the page's time zone. |
| `yScale` | `"linear" \| "log"` | `'linear'` | `log` places y by powers of ten. |
| `legendPosition` | `ChartLegendPosition` | `'bottom'` |  |
| `legendLabel` | `string` |  |  |
| `value` | `string \| null` |  | The chosen point's key: it is ringed and read out. |
| `onChange` | `((key: string \| null) => void)` |  | Makes a tap choose the nearest point; runs with its key, or `null` when the chosen one, or nothing near, is tapped. |
| `defaultValue` | `string \| null` |  |  |
| `bind` | `Local<string \| null>` |  |  |
| `hiddenSeries` | `readonly string[]` | `[]` | The groups not drawn; their legend entries stay, struck through. |
| `onHiddenSeriesChange` | `((groups: readonly string[]) => void)` |  |  |
| `defaultHiddenSeries` | `readonly string[]` |  |  |
| `size` | `ChartSize` | `'md'` |  |
| `isLoading` | `boolean` | `false` |  |
| `error` | `string` |  |  |
| `emptyLabel` | `string` |  |  |
| `emptyHint` | `string` |  |  |
| `onRetry` | `(() => void)` |  |  |
| `retryLabel` | `string` |  |  |
| `className` | `string` |  |  |
| `data-testid` | `string` |  | On the chart; the plot is `<id>-plot`, a legend entry `<id>-legend-<group>`, a point's reading `<id>-point-<key>`. |

## Anatomy

| Part | Element | Required | Description |
| --- | --- | --- | --- |
| drawing | `<vector>` | yes | Every point, one path per group and bubble size; the chosen one ringed. Hidden from assistive tech, which reads the points in a list. |
| target | `<view>` | no | With `onChange`: over the plot, it hears the tap that chooses the nearest point. |
| reading | `<view>` | yes | Every point as its name and numbers, for assistive tech only, up to 60; with `onChange` each is a button. |

## What an app may override

- `className`: classes merged after the recipe's, so they win.
- The recipe, `scatterChartRecipe` from `@liulidesign/charts/ScatterChart/recipe`: the classes of each part, to style an element of your own to match. The component does not read a changed copy.
- It reads no Liuli scale token.
- It paints with no colour role of its own.

## Accessibility

- Pattern: none.
- Name: label.
- Description: none.
- States: pressed (from value); busy (from isLoading).
- Tab: Moves through the points in the reading list, and the legend entries when they can be pressed.
- Enter or Space: Chooses the point, or lets it go; shows or hides a group.
- The summary gives the number of points, each axis's range and whether y tends to rise or fall with x.
- Groups are told apart by colour and named in the legend and in each point's reading.
- Points are drawn in one path per group (and per bubble size), so a thousand points cost a handful of paths.

| Contrast | Pair | Minimum | Light | Dark |
| --- | --- | --- | --- | --- |
| first mark colour | `chart-1` on `surface` | 3:1 | 5.62:1 | 6.19:1 |
| scale labels | `text-muted` on `surface` | 4.5:1 | 5.89:1 | 6.64:1 |

Ratios are computed from @lingxia/view/theme and rounded down.

## Guidance

- Do: Use it to show whether two measures go together, or how points spread and cluster.
- Do: Name both axes with `xLabel` and `yLabel`, with their units.
- Do: Give `keyField` a name for each point, so a reading says which it is.
- Don't: Use it for a measure over time; use a LineChart.
- Don't: Colour more than four or five groups; split them into charts side by side.

## Limits

- Up to eight groups; rows in further groups are left out.
- Bubble sizes fall into five steps by the square root of the number, so a bubble's area follows it.

Related: Chart, LineChart, Heatmap.
