import { cx, useElement, useEnv, useLocal, type Color, type Local } from '@lingxia/view';
import { Chart, type ChartColor, type ChartCategoryField, type ChartNumberField, type ChartRecord, type ChartRow, type ChartSize, type ChartSummarize } from '../Chart/Chart';
import { colorOf, keysOf, numberFormat, numberIn, numberOf, roleOf, seriesFacts, textOf, type ChartNaming } from '../data';
import { summarize as summarizeFacts } from '../summary';
import { treemapChartRecipe as r } from './TreemapChart.recipe';

/** `Row` is the app's own record type, so the fields named are its own and a typo fails to compile. */
export type TreemapChartProps<Row extends ChartRecord<Row> = ChartRow> = ChartNaming & {
  /** One row per part: a folder's size, a product's sales. */
  rows: readonly Row[];
  /** The field that names each part. */
  x: ChartCategoryField<Row>;
  /** The field of each part's amount. */
  y: ChartNumberField<Row>;
  /** The field that puts parts in groups: each group a region of its own color, named in its corner. */
  groupField?: ChartCategoryField<Row>;
  /** The key field for `value`. By default `x`. */
  keyField?: ChartCategoryField<Row>;
  description?: string;
  /** Turns an amount into words: "2.4 GB". By default the number as the page's language writes it. */
  formatValue?: (value: number) => string;
  summarize?: ChartSummarize;
  /** Without groups, the tiles' color. @default 1 */
  color?: ChartColor;
  /** The chosen part's key: the rest step back. */
  value?: string | null;
  /** Makes each tile a button; runs with its key, or `null` when the chosen one is pressed again. */
  onChange?: (key: string | null) => void;
  defaultValue?: string | null;
  bind?: Local<string | null>;
  /** @default 'md' */
  size?: ChartSize;
  /** @default false */
  loading?: boolean;
  error?: string;
  emptyLabel?: string;
  emptyHint?: string;
  onRetry?: () => void;
  retryLabel?: string;
  className?: string;
  /** On the chart; a tile is `<id>-tile-<key>`. */
  'data-testid'?: string;
};

interface Rect { x: number; y: number; w: number; h: number }
interface Item { index: number; amount: number }

// A tile's name is written from this tall, its amount from a line taller; a group's name needs this much head room.
const namedFrom = { w: 44, h: 26 };
const amountFrom = 42;
const groupHead = 20;
const gap = 2;
// A tile's padding and outline down, round its caption lines.
const tilePadHeight = 10;

/** Until a tile's captions are laid out: about how wide one is, wide script twice as wide as Latin, with the tile's padding and outline. */
const fits = (text: string, width: number) => [...text].reduce((sum, char) => sum + (char.codePointAt(0)! >= 0x2e80 ? 12 : 6.8), 14) <= width;

/** A tile's captions as laid out: whether each is cut, and its line's height. */
interface Laid { truncated: boolean; height: number }

/** The worst ratio of long side to short among tiles laid in one row along `side`. */
function worst(row: readonly Item[], side: number, scale: number): number {
  const sum = row.reduce((total, item) => total + item.amount * scale, 0);
  const [most, least] = [Math.max(...row.map(item => item.amount * scale)), Math.min(...row.map(item => item.amount * scale))];
  return Math.max((side * side * most) / (sum * sum), (sum * sum) / (side * side * least));
}

/** Tiles as near square as can be, largest first, filling the rectangle: rows laid along its shorter side. */
function squarify(items: readonly Item[], rect: Rect): Map<number, Rect> {
  const out = new Map<number, Rect>();
  const total = items.reduce((sum, item) => sum + item.amount, 0);
  if (total <= 0 || rect.w <= 0 || rect.h <= 0) return out;
  const scale = (rect.w * rect.h) / total;
  let rest = [...items].sort((a, b) => b.amount - a.amount);
  let free = { ...rect };
  while (rest.length) {
    const side = Math.min(free.w, free.h);
    let row = [rest[0]];
    let at = 1;
    while (at < rest.length && worst([...row, rest[at]], side, scale) <= worst(row, side, scale)) row = [...row, rest[at++]];
    rest = rest.slice(at);
    const area = row.reduce((sum, item) => sum + item.amount * scale, 0);
    const thick = area / side;
    let along = 0;
    for (const item of row) {
      const length = (item.amount * scale) / thick;
      out.set(item.index, free.w >= free.h
        ? { x: free.x, y: free.y + along, w: thick, h: length }
        : { x: free.x + along, y: free.y, w: length, h: thick });
      along += length;
    }
    free = free.w >= free.h ? { x: free.x + thick, y: free.y, w: free.w - thick, h: free.h } : { x: free.x, y: free.y + thick, w: free.w, h: free.h - thick };
  }
  return out;
}

/** Parts of a whole as tiles, each as large as its amount, in groups when there are groups. */
export function TreemapChart<Row extends ChartRecord<Row>>({
  rows, x, y, groupField, keyField, label: ownLabel, title, description, formatValue: givenFormat, summarize, color = 1,
  value, onChange, defaultValue, bind, size = 'md', loading = false, error, emptyLabel, emptyHint, onRetry, retryLabel, className, 'data-testid': testId,
}: TreemapChartProps<Row>) {
  const label = (ownLabel ?? title) as string;
  const own = useLocal<string | null>(defaultValue ?? null);
  const isOwn = value === undefined && defaultValue !== undefined;
  const selected = bind ? bind.value : isOwn ? own.value : value;
  const onSelect = bind ? (key: string | null) => { bind.set(key); onChange?.(key); } : isOwn ? (key: string | null) => { own.set(key); onChange?.(key); } : onChange;
  const { language } = useEnv();
  const formatValue = givenFormat ?? numberIn(language);
  const percent = numberFormat(language, { percent: true, maximumFractionDigits: 0 });
  const plot = useElement();
  // Each tile's name and amount as drawn, so a larger text size or another font hides what no longer fits.
  const laid = useLocal<Readonly<Record<string, Laid>>>({});
  const report = (slot: string) => (box: { height: number; truncated: boolean }) => {
    const was = laid.value[slot];
    if (was?.truncated !== box.truncated || was.height !== box.height) laid.set(latest => ({ ...latest, [slot]: { truncated: box.truncated, height: box.height } }));
  };
  const data = (rows as readonly ChartRow[]).filter(row => numberOf(row, y) > 0);
  const keys = keysOf(data, keyField ?? x);
  const total = data.reduce((sum, row) => sum + numberOf(row, y), 0);
  const groups = groupField ? [...new Set(data.map(row => textOf(row, groupField)))] : [];
  const [wide, tall] = [plot.box?.width ?? 0, plot.box?.height ?? 0];

  // The groups first, then each group's parts inside it below its name; without groups, the parts alone.
  const tiles = new Map<number, Rect>();
  const regions = new Map<string, Rect>();
  if (wide > 0 && tall > 0) {
    if (groupField) {
      const sums = groups.map((group, index) => ({ index, amount: data.filter(row => textOf(row, groupField) === group).reduce((sum, row) => sum + numberOf(row, y), 0) }));
      squarify(sums, { x: 0, y: 0, w: wide, h: tall }).forEach((rect, index) => {
        regions.set(groups[index], rect);
        const head = rect.h > groupHead * 2 && rect.w >= namedFrom.w ? groupHead : 0;
        const padded = { x: rect.x + gap, y: rect.y + head + gap, w: rect.w - gap * 2, h: rect.h - head - gap * 2 };
        // A group too small for its padding lays its tiles edge to edge instead of losing them.
        const inner = padded.w > 0 && padded.h > 0 ? padded : rect;
        const items = data.flatMap((row, at) => (textOf(row, groupField) === groups[index] ? [{ index: at, amount: numberOf(row, y) }] : []));
        squarify(items, inner).forEach((tile, at) => tiles.set(at, tile));
      });
    } else squarify(data.map((row, index) => ({ index, amount: numberOf(row, y) })), { x: 0, y: 0, w: wide, h: tall }).forEach((tile, at) => tiles.set(at, tile));
  }
  const colorFor = (index: number) => (groupField ? colorOf(groups.indexOf(textOf(data[index], groupField))) : color);
  const chosen = keys.indexOf(selected ?? '');
  const words = (index: number) => `${textOf(data[index], x)}: ${formatValue(numberOf(data[index], y))}, ${percent(numberOf(data[index], y) / total)}`;
  const facts = seriesFacts(data.map(row => ({ name: textOf(row, x), amount: numberOf(row, y) })), 'name', { field: 'amount', label: '' }, formatValue, true);

  const tileViews = data.map((row, index) => {
    // A tile with no room to draw (before the plot is measured, or too small) is still read in the list.
    const region = groupField ? regions.get(textOf(row, groupField)) : undefined;
    const rect = tiles.get(index) ?? { x: region?.x ?? 0, y: region?.y ?? 0, w: 0, h: 0 };
    // The hairline gap never pushes a sliver of a tile past its own edge.
    const [padX, padY] = [Math.min(gap / 2, rect.w / 2), Math.min(gap / 2, rect.h / 2)];
    const inset = { left: rect.x + padX, top: rect.y + padY, width: rect.w - padX * 2, height: rect.h - padY * 2 };
    const role = roleOf(colorFor(index));
    const isBack = chosen >= 0 && chosen !== index;
    // Written only where it fits whole: a cut name says less than none. A caption that does not fit stays
    // laid out, unseen, so it shows again once it fits.
    const [name, amount] = [textOf(row, x), formatValue(numberOf(row, y))];
    const [nameAt, amountAt] = [laid.value[`${keys[index]}:name`], laid.value[`${keys[index]}:amount`]];
    const isNamed = size !== 'xs' && rect.w > 0 && (nameAt
      ? !nameAt.truncated && inset.height >= nameAt.height + tilePadHeight
      : inset.height >= namedFrom.h && fits(name, inset.width));
    const isAmount = isNamed && (amountAt && nameAt
      ? !amountAt.truncated && inset.height >= nameAt.height + amountAt.height + tilePadHeight
      : inset.height >= amountFrom && fits(amount, inset.width));
    const body = size !== 'xs' && rect.w > 0 && [
      <text key="name" onLayout={report(`${keys[index]}:name`)} className={cx(r.name.base, chosen === index && r.name.selected, !isNamed && r.name.unfit)}>{name}</text>,
      <text key="amount" onLayout={report(`${keys[index]}:amount`)} className={cx(r.amount.base, !isAmount && r.amount.unfit)}>{amount}</text>,
    ];
    const fill: Color = isBack ? `${role}/10` : chosen === index ? `${role}/45` : `${role}/25`;
    // A sliver takes no outline: two edges would be wider than the tile.
    const outline = Math.min(inset.width, inset.height) > 2 ? { borderWidth: 1, borderColor: (isBack ? `${role}/30` : role) as Color } : {};
    const style = { ...inset, ...outline, backgroundColor: fill };
    const tileId = testId === undefined ? undefined : `${testId}-tile-${keys[index]}`;
    if (!onSelect) return <view key={keys[index]} role="listitem" aria-label={words(index)} data-testid={tileId} className={r.tile.base} style={style}>{body}</view>;
    return (
      <button key={keys[index]} aria-label={words(index)} aria-pressed={chosen === index} onClick={() => onSelect(chosen === index ? null : keys[index])}
        data-testid={tileId} className={cx(r.tile.base, r.tile.pressable)} style={style}>
        {body}
      </button>
    );
  });

  return (
    <Chart
      label={label}
      title={title}
      description={description}
      summary={(summarize ?? summarizeFacts)({ kind: 'pie', count: data.length, series: facts ? [facts] : [] })}
      size={size}
      loading={loading}
      plotShape="block"
      error={error}
      onRetry={onRetry}
      retryLabel={retryLabel}
      emptyHint={emptyHint}
      empty={!data.length}
      emptyLabel={emptyLabel}
      className={className}
      data-testid={testId}
    >
      <view ref={plot} role={onSelect ? undefined : 'list'} aria-label={onSelect ? undefined : label} className={r.plot.base}>
        {[...regions].map(([group, rect]) => (
          <view key={`group-${group}`} aria-hidden className={r.group.base} style={{ left: rect.x, top: rect.y, width: rect.w, height: rect.h }}>
            {rect.h > groupHead * 2 && rect.w >= namedFrom.w && <text className={r.groupName.base}>{group}</text>}
          </view>
        ))}
        {tileViews}
      </view>
    </Chart>
  );
}
