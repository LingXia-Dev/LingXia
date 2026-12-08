<!-- Generated from the doc file by scripts/generate.mjs; do not edit. -->

# RadarChart

Several measures of one thing, or a few things compared, as shapes on a web. Status: preview.

```ts
import { RadarChart } from '@liulidesign/charts/RadarChart';
```

RadarChart lays one spoke per row clockwise from the top and draws each series as a tinted shape whose corners sit at its values, over rings at round numbers. Up to four series overlap, each with its own outline; the legend shows and hides them. With `onChange` a tap near a spoke chooses it and its values are read out over the web. Give `domainMax` when scores share a scale, such as out of ten.

## Examples

### Two players compared, a spoke chosen by a tap

```tsx
import { useLocal } from '@lingxia/view';
import type { ChartSeries } from '@liulidesign/charts/Chart';
import { RadarChart } from '@liulidesign/charts/RadarChart';

const skills = [
  { skill: 'Speed', ana: 8, ben: 6 }, { skill: 'Accuracy', ana: 6, ben: 9 }, { skill: 'Stamina', ana: 7, ben: 5 },
  { skill: 'Teamwork', ana: 9, ben: 7 }, { skill: 'Strategy', ana: 5, ben: 8 }, { skill: 'Defence', ana: 6, ben: 6 },
];
const players: readonly ChartSeries<(typeof skills)[number]>[] = [{ field: 'ana', label: 'Ana' }, { field: 'ben', label: 'Ben' }];

/** Two players' scores out of ten over each other: tap near a spoke to read both; the legend shows and hides each. */
export function Players() {
  const skill = useLocal<string | null>(null);
  return (
    <RadarChart
      rows={skills}
      x="skill"
      y={players}
      label="Scores by skill"
      title="Scores"
      description="Out of 10"
      domainMax={10}
      bind={skill}
      defaultHiddenSeries={[]}
      data-testid="players"
    />
  );
}
```

### One series, its rim a round number

```tsx
import { RadarChart } from '@liulidesign/charts/RadarChart';

const coffee = [
  { note: 'Acidity', score: 7.5 }, { note: 'Body', score: 6 }, { note: 'Sweetness', score: 8 }, { note: 'Bitterness', score: 3.5 }, { note: 'Aroma', score: 8.5 },
];

/** One series, its rim a round number above the largest score. */
export function Single() {
  return <RadarChart rows={coffee} x="note" y="score" label="Tasting notes" title="Tasting notes" description="House blend" size="sm" data-testid="coffee" />;
}
```

## Props

| Prop | Type | Default | Description |
| --- | --- | --- | --- |
| `title` | `string` |  | The heading above the plot, and the chart's accessible name unless `label` says more. |
| `label` | `string` |  | The chart's accessible name: what it shows ("Revenue by month"). Defaults to `title`. |
| `rows` (required) | `readonly Row[]` |  | The rows, one per spoke, laid clockwise from the top: three to twelve read well. |
| `x` (required) | `ChartCategoryField<Row>` |  | The field that names each spoke: "skill". Keep the names short; they sit round the web. |
| `y` (required) | `ChartNumberField<Row> \| readonly ChartSeries<Row>[]` |  | The field that holds each spoke's number, or up to four series drawn as shapes over each other. |
| `keyField` | `ChartCategoryField<Row>` |  | The field that identifies a row in `value`. By default `x`. |
| `description` | `string` |  |  |
| `formatValue` | `((value: number) => string)` |  | Turns a number into the text shown and read. By default the number as the page's language writes it, grouped (`Intl.NumberFormat`). |
| `summarize` | `ChartSummarize` |  | Writes the summary a screen reader hears from the chart's facts. By default, sentences in the page's language (`@liulidesign/charts/summary`). |
| `domainMax` | `number` |  | The value at the web's rim, so charts that are compared share a scale: a score out of 10. By default a round number at or above the largest value. |
| `legendPosition` | `ChartLegendPosition` | `'bottom'` | With several series, the legend names each and shows or hides it. |
| `legendLabel` | `string` |  | The legend's accessible name; by default the chart's `label`. |
| `value` | `string \| null` |  | The chosen spoke's key; its values are read out over the web and its points marked. |
| `onChange` | `((key: string \| null) => void)` |  | Makes a tap near a spoke choose it; runs with its key, or `null` when the chosen one is tapped again. |
| `defaultValue` | `string \| null` |  | Where the choice starts when the chart keeps it itself: give this instead of `value`; `onChange` still hears each choice. |
| `bind` | `Local<string \| null>` |  | A View-local cell holding the chosen key, read and written instead of `value` with `onChange`; `onChange` still hears each choice. |
| `hiddenSeries` | `readonly string[]` | `[]` | The series fields not drawn; their legend entries stay, struck through. |
| `onHiddenSeriesChange` | `((fields: readonly string[]) => void)` |  | Makes each legend entry a button that shows or hides its series. |
| `defaultHiddenSeries` | `readonly string[]` |  | The series hidden at first when the chart keeps them itself: give this instead of `hiddenSeries`; the legend entries then toggle them. |
| `size` | `ChartSize` | `'md'` |  |
| `isLoading` | `boolean` | `false` |  |
| `error` | `string` |  |  |
| `emptyLabel` | `string` |  | What to say when no spoke has a number. Defaults to "No data" in the page's language. |
| `emptyHint` | `string` |  | A second, quieter line under `emptyLabel`: what to do next. |
| `onRetry` | `(() => void)` |  | With `error`: tries again. |
| `retryLabel` | `string` |  | The words on the retry button. Defaults to "Try again" in the page's language. |
| `className` | `string` |  |  |
| `data-testid` | `string` |  | On the chart; the web is `<id>-web`, a legend entry `<id>-legend-<field>`. |

## Anatomy

| Part | Element | Required | Description |
| --- | --- | --- | --- |
| plot | `<view>` | yes | The box that centres the web. |
| web | `<view>` | yes | A square holding the drawing and the spoke names. |
| drawing | `<vector>` | yes | The rings, the spokes and one shape per series; with `onChange` a tap chooses the nearest spoke. Hidden from assistive tech, which reads the spokes in a list. |
| axisLabel | `<text>` | no | Each spoke's name outside the rim, leaning away from it; the chosen one in the text colour. Not at `xs`. |
| reading | `<view>` | yes | Every spoke as "name: values", for assistive tech only; with `onChange` each is a button. |

## What an app may override

- `className`: classes merged after the recipe's, so they win.
- The recipe, `radarChartRecipe` from `@liulidesign/charts/RadarChart/recipe`: the classes of each part, to style an element of your own to match. The component does not read a changed copy.
- Scale tokens it reads, set in the app's stylesheet under `@theme`: `--text-caption`.
- Colour roles it paints with, set by the theme pack: `text`, `text-muted`.

## Accessibility

- Pattern: none.
- Name: label.
- Description: none.
- States: pressed (from value); busy (from isLoading).
- Tab: Moves through the spokes in the reading list, and the legend entries when they can be pressed.
- Enter or Space: Chooses the spoke, or lets it go; shows or hides a series.
- The spokes are read in order as a list, each with every series' value; a spoke without a number reads as a dash.
- Series are told apart by their outlines and the legend as well as by colour; their fills are light enough to see the others through.

| Contrast | Pair | Minimum | Light | Dark |
| --- | --- | --- | --- | --- |
| first mark colour | `chart-1` on `surface` | 3:1 | 5.62:1 | 6.19:1 |
| second mark colour | `chart-2` on `surface` | 3:1 | 4.30:1 | 7.21:1 |
| spoke names | `text-muted` on `surface` | 4.5:1 | 5.89:1 | 6.64:1 |

Ratios are computed from @lingxia/view/theme and rounded down.

## Guidance

- Do: Use it for three to twelve measures on one scale: skills, tasting notes, a product's ratings.
- Do: Keep spoke names to a word or two; they sit round the web.
- Do: Give `domainMax` when the scores have a fixed top, so a shape is read against the full scale.
- Don't: Compare more than four things; use a grouped BarChart.
- Don't: Mix measures on different scales; the shape would mean nothing.
- Don't: Use it for a series over time; use a LineChart.

## Limits

- A spoke without a number is drawn at the centre.
- Values below zero are drawn at the centre; the web starts at zero.

Related: Chart, BarChart, LineChart.
