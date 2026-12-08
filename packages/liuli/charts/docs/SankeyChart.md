<!-- Generated from the doc file by scripts/generate.mjs; do not edit. -->

# SankeyChart

Amounts flowing between stages, each flow a band as wide as its amount. Status: preview.

```ts
import { SankeyChart } from '@liulidesign/charts/SankeyChart';
```

SankeyChart draws where an amount goes: visits from their sources to sign-up, a budget from income to spending. Each row is one flow, its source, its target and its amount; stages fall into columns by their flows, the first sources at the start and the final ends together at the end. Each stage is a bar as tall as what passes through it, in its own colour, and each flow a band in its source's colour; a flow that would loop back is left out. With `onChange` a tap chooses a stage: its flows stay full while the rest step back, and they are read out.

## Examples

### Visits through a site, a stage chosen by a tap

```tsx
import { useLocal } from '@lingxia/view';
import { SankeyChart } from '@liulidesign/charts/SankeyChart';

const visits = [
  { from: 'Search', to: 'Home page', visits: 4200 }, { from: 'Search', to: 'Product page', visits: 2600 },
  { from: 'Social', to: 'Home page', visits: 1800 }, { from: 'Social', to: 'Product page', visits: 900 },
  { from: 'Email', to: 'Product page', visits: 1500 }, { from: 'Direct', to: 'Home page', visits: 2100 },
  { from: 'Home page', to: 'Signed up', visits: 1900 }, { from: 'Home page', to: 'Left', visits: 6200 },
  { from: 'Product page', to: 'Signed up', visits: 2400 }, { from: 'Product page', to: 'Left', visits: 2600 },
];

/** Where visits come from and where they end; tap a stage to follow its flows. */
export function Visits() {
  const stage = useLocal<string | null>(null);
  return (
    <SankeyChart
      rows={visits}
      sourceField="from"
      targetField="to"
      valueField="visits"
      label="Visits from each source through the site to sign-up"
      title="Visits"
      description="Last 30 days"
      bind={stage}
      data-testid="visits"
    />
  );
}
```

### Income and spending through one budget

```tsx
import { SankeyChart } from '@liulidesign/charts/SankeyChart';

const budget = [
  { from: 'Salary', to: 'Budget', amount: 4200 }, { from: 'Side work', to: 'Budget', amount: 800 },
  { from: 'Budget', to: 'Rent', amount: 1600 }, { from: 'Budget', to: 'Savings', amount: 1500 },
  { from: 'Budget', to: 'Other', amount: 900 }, { from: 'Budget', to: 'Food', amount: 700 },
  { from: 'Budget', to: 'Transport', amount: 300 },
];

/** A month's money in and out through one budget. */
export function Budget() {
  return <SankeyChart rows={budget} sourceField="from" targetField="to" valueField="amount" label="A month's income and spending" title="Budget" size="sm" data-testid="budget" />;
}
```

## Props

| Prop | Type | Default | Description |
| --- | --- | --- | --- |
| `title` | `string` |  | The heading above the plot, and the chart's accessible name unless `label` says more. |
| `label` | `string` |  | The chart's accessible name: what it shows ("Revenue by month"). Defaults to `title`. |
| `rows` (required) | `readonly Row[]` |  | One row per flow: where it comes from, where it goes, and how much. |
| `sourceField` (required) | `ChartCategoryField<Row>` |  |  |
| `targetField` (required) | `ChartCategoryField<Row>` |  |  |
| `valueField` (required) | `ChartNumberField<Row>` |  |  |
| `description` | `string` |  |  |
| `formatValue` | `((value: number) => string)` |  | Turns an amount into words: a currency, say. By default the number as the page's language writes it. |
| `summarize` | `ChartSummarize` |  |  |
| `colorOf` | `((name: string) => ChartColor \| undefined)` |  | A stage's colour by its name; by default stages take the eight series colours in the order they first appear. |
| `value` | `string \| null` |  | The chosen stage's name: its flows stay full while the rest step back, and they are read out. |
| `onChange` | `((name: string \| null) => void)` |  | Makes a tap choose the stage under it; runs with its name, or `null` when the chosen one is tapped again. |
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
| `data-testid` | `string` |  | On the chart; the plot is `<id>-plot`, a stage's reading `<id>-stage-<name>`. |

## Anatomy

| Part | Element | Required | Description |
| --- | --- | --- | --- |
| plot | `<view>` | yes | The box the drawing and the names share, taller than other charts' plots. |
| drawing | `<vector>` | yes | The bands, one path per stage and weight, then the bars. Hidden from assistive tech, which reads the stages in a list. |
| name | `<view>` | no | A stage's name and amount beside its bar, when the stage is tall enough; at the end of the last column. |
| target | `<view>` | no | With `onChange`: over the plot, it hears the tap that chooses a stage. |
| reading | `<view>` | yes | Every stage with its amount and its flows, for assistive tech only; with `onChange` each is a button. |

## What an app may override

- `className`: classes merged after the recipe's, so they win.
- The recipe, `sankeyChartRecipe` from `@liulidesign/charts/SankeyChart/recipe`: the classes of each part, to style an element of your own to match. The component does not read a changed copy.
- Scale tokens it reads, set in the app's stylesheet under `@theme`: `--text-caption`.
- Colour roles it paints with, set by the theme pack: `text`, `text-muted`.

## Accessibility

- Pattern: none.
- Name: label.
- Description: none.
- States: pressed (from value); busy (from isLoading).
- Tab: Moves through the stages in the reading list.
- Enter or Space: Chooses the stage, or lets it go.
- Each stage is read with its amount and where it flows, or for a final stage where it came from.
- The summary reads the number of stages and flows, all that enters, and the largest flow.

| Contrast | Pair | Minimum | Light | Dark |
| --- | --- | --- | --- | --- |
| stage bars | `chart-1` on `surface` | 3:1 | 5.62:1 | 6.19:1 |
| names | `text` on `surface` | 4.5:1 | 16.26:1 | 13.87:1 |

Ratios are computed from @lingxia/view/theme and rounded down.

## Guidance

- Do: Use it when where an amount goes matters more than its size alone: traffic, money, energy, a funnel with branches.
- Do: Keep it to a few columns and up to a dozen stages in each.
- Do: Pass `formatValue` with the unit or currency.
- Don't: Use it for a single path that only narrows; a BarChart reads a plain funnel better.
- Don't: Feed it flows that loop back; a loop is left out of the drawing.

## Limits

- A stage shorter than about 14 points has no name beside it; the reading list still names it.
- Flows run start to end in every language.

Related: Chart, BarChart, PieChart.
