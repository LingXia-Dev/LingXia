<!-- Generated from the doc file by scripts/generate.mjs; do not edit. -->

# TreemapChart

Parts of a whole as tiles, each as large as its amount, in groups. Status: preview.

```ts
import { TreemapChart } from '@liulidesign/charts/TreemapChart';
```

TreemapChart shows what makes up a whole when there are too many parts for a pie: what fills a disk, where a budget goes. Each part is a tile as large as its amount, laid out as near square as it can be, largest first. With `groupField` the parts gather in regions of their own colour, each named in its corner. With `onChange` each tile is a button; the chosen one is firmer and the rest step back.

## Examples

### What fills a disk, in groups, a tile chosen by a tap

```tsx
import { useLocal } from '@lingxia/view';
import { TreemapChart } from '@liulidesign/charts/TreemapChart';

const storage = [
  { kind: 'Media', item: 'Photos', gb: 48.2 },
  { kind: 'Media', item: 'Videos', gb: 31.5 },
  { kind: 'Media', item: 'Music', gb: 9.8 },
  { kind: 'Apps', item: 'Games', gb: 22.4 },
  { kind: 'Apps', item: 'Tools', gb: 6.1 },
  { kind: 'Apps', item: 'Social', gb: 4.3 },
  { kind: 'Documents', item: 'Projects', gb: 12.7 },
  { kind: 'Documents', item: 'Mail', gb: 3.9 },
  { kind: 'Documents', item: 'Notes', gb: 1.2 },
  { kind: 'System', item: 'System files', gb: 14.6 },
];
const gb = (value: number) => `${value.toFixed(1)} GB`;

/** What fills the disk, in groups: tap a tile to bring it forward. */
export function Storage() {
  const item = useLocal<string | null>(null);
  return (
    <TreemapChart rows={storage} x="item" y="gb" groupField="kind" formatValue={gb} label="Storage used by kind" title="Storage" description="154.7 GB of 256 GB"
      bind={item} size="lg" data-testid="storage" />
  );
}
```

### Units sold by product, one colour

```tsx
import { TreemapChart } from '@liulidesign/charts/TreemapChart';

const sales = [
  { product: 'Laptops', units: 420 }, { product: 'Phones', units: 380 }, { product: 'Tablets', units: 160 },
  { product: 'Monitors', units: 120 }, { product: 'Headphones', units: 90 }, { product: 'Cables', units: 40 },
];

/** Units sold by product, one colour. */
export function Sales() {
  return <TreemapChart rows={sales} x="product" y="units" color={4} label="Units sold by product" title="Units sold" data-testid="sales" />;
}
```

## Props

| Prop | Type | Default | Description |
| --- | --- | --- | --- |
| `title` | `string` |  | The heading above the plot, and the chart's accessible name unless `label` says more. |
| `label` | `string` |  | The chart's accessible name: what it shows ("Revenue by month"). Defaults to `title`. |
| `rows` (required) | `readonly Row[]` |  | One row per part: a folder's size, a product's sales. |
| `x` (required) | `ChartCategoryField<Row>` |  | The field that names each part. |
| `y` (required) | `ChartNumberField<Row>` |  | The field of each part's amount. |
| `groupField` | `ChartCategoryField<Row>` |  | The field that puts parts in groups: each group a region of its own colour, named in its corner. |
| `keyField` | `ChartCategoryField<Row>` |  | The key field for `value`. By default `x`. |
| `description` | `string` |  |  |
| `formatValue` | `((value: number) => string)` |  | Turns an amount into words: "2.4 GB". By default the number as the page's language writes it. |
| `summarize` | `ChartSummarize` |  |  |
| `color` | `ChartColor` | `1` | Without groups, the tiles' colour. |
| `value` | `string \| null` |  | The chosen part's key: the rest step back. |
| `onChange` | `((key: string \| null) => void)` |  | Makes each tile a button; runs with its key, or `null` when the chosen one is pressed again. |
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
| `data-testid` | `string` |  | On the chart; a tile is `<id>-tile-<key>`. |

## Anatomy

| Part | Element | Required | Description |
| --- | --- | --- | --- |
| plot | `<view>` | yes | The measured area the tiles fill. |
| group | `<view>` | no | With `groupField`: a region per group, its name in the corner. Hidden from assistive tech. |
| tile | `<view>` | yes | A part, as large as its amount: read as its name, amount and share; with `onChange`, a button. |
| name | `<text>` | no | The part's name, once its tile is large enough. |
| amount | `<text>` | no | The part's amount under its name, once its tile is taller. |

## What an app may override

- `className`: classes merged after the recipe's, so they win.
- The recipe, `treemapChartRecipe` from `@liulidesign/charts/TreemapChart/recipe`: the classes of each part, to style an element of your own to match. The component does not read a changed copy.
- Scale tokens it reads, set in the app's stylesheet under `@theme`: `--text-caption`, `--radius-segment`.
- Colour roles it paints with, set by the theme pack: `focus`, `text`, `text-muted`.

## Accessibility

- Pattern: none.
- Name: label.
- Description: none.
- States: pressed (from value); busy (from isLoading).
- Tab: Moves through the tiles, largest first within each group.
- Enter or Space: Chooses the tile, or lets it go.
- Every tile is read with its share of the whole, even when too small to name itself.
- The summary names the largest part and its share.

| Contrast | Pair | Minimum | Light | Dark |
| --- | --- | --- | --- | --- |
| tile names | `text` on `surface` | 4.5:1 | 16.26:1 | 13.87:1 |

Ratios are computed from @lingxia/view/theme and rounded down.

## Guidance

- Do: Use it for many parts of one whole, especially in groups.
- Do: Give amounts that add up: sizes, spend, counts.
- Don't: Use it for a few parts; use a PieChart.
- Don't: Use it to compare parts precisely; use a BarChart, since areas are hard to compare.

## Limits

- Parts of zero or less are left out.
- One level of groups.

Related: Chart, PieChart, BarChart.
