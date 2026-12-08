import { useLocal, useView, type Color, type Local, type PointerInputEvent, type VectorPath } from '@lingxia/view';
import { liuliText } from '@liulidesign/core/internal/text';
import { Chart, ChartReadout, type ChartColor, type ChartCategoryField, type ChartNumberField, type ChartRecord, type ChartRow, type ChartSize, type ChartSummarize } from '../Chart/Chart';
import { CartesianPlot, CartesianXAxis, cartesianAxis, type CartesianLabel } from '../internal/Cartesian';
import { numberIn, numberOf, roleOf, scaleFormat, textOf, type ChartNaming } from '../internal/data';
import { box as unit, dot } from '../internal/geometry';
import { summarize as summarizeFacts } from '../summary';
import { boxplotChartRecipe as r } from './BoxplotChart.recipe';

/** `Row` is the app's own record type, so the fields named are its own and a typo fails to compile. */
export type BoxplotChartProps<Row extends ChartRecord<Row> = ChartRow> = ChartNaming & {
  /** One row per observation: a request's latency, a delivery's days. */
  rows: readonly Row[];
  /** The field that names each observation's group; groups are drawn in the order they first appear. */
  x: ChartCategoryField<Row>;
  /** The field of each observation's value. */
  y: ChartNumberField<Row>;
  description?: string;
  /** Turns a value into words: "120 ms". By default the number as the page's language writes it. */
  formatValue?: (value: number) => string;
  summarize?: ChartSummarize;
  /** @default 1 */
  color?: ChartColor;
  /** The chosen group's name: its median, middle half and range are read out. */
  value?: string | null;
  /** Makes a tap choose the group under it; runs with its name, or `null` when the chosen one is tapped again. */
  onChange?: (group: string | null) => void;
  defaultValue?: string | null;
  bind?: Local<string | null>;
  /** @default 'md' */
  size?: ChartSize;
  /** @default false */
  isLoading?: boolean;
  error?: string;
  emptyLabel?: string;
  emptyHint?: string;
  onRetry?: () => void;
  retryLabel?: string;
  className?: string;
  /** On the chart; the plot is `<id>-plot`, a group's reading `<id>-group-<name>`. */
  'data-testid'?: string;
};

interface Box {
  name: string;
  count: number;
  q1: number;
  median: number;
  q3: number;
  /** The whiskers' ends: the furthest values within one and a half middle halves of the box. */
  low: number;
  high: number;
  outliers: number[];
}

const maxLabelled = 6;
const round = (value: number) => Math.round(value * 100) / 100;

/** A sorted list's value at a share of the way along, between neighbours. */
function quantile(sorted: readonly number[], share: number): number {
  const at = (sorted.length - 1) * share;
  const [below, above] = [Math.floor(at), Math.ceil(at)];
  return sorted[below] + (sorted[above] - sorted[below]) * (at - below);
}

function boxesOf(rows: readonly ChartRow[], group: string, field: string): Box[] {
  const groups = new Map<string, number[]>();
  for (const row of rows) {
    const value = numberOf(row, field);
    if (!Number.isFinite(value)) continue;
    const name = textOf(row, group);
    if (!groups.has(name)) groups.set(name, []);
    groups.get(name)!.push(value);
  }
  return [...groups].map(([name, values]) => {
    const sorted = [...values].sort((a, b) => a - b);
    const [q1, median, q3] = [0.25, 0.5, 0.75].map(share => quantile(sorted, share));
    const reach = (q3 - q1) * 1.5;
    const inside = sorted.filter(value => value >= q1 - reach && value <= q3 + reach);
    return { name, count: sorted.length, q1, median, q3, low: inside[0], high: inside[inside.length - 1], outliers: sorted.filter(value => value < q1 - reach || value > q3 + reach) };
  });
}

/** How values spread within each group: the middle half as a box, the median across it, whiskers to the rest, and outliers as dots. */
export function BoxplotChart<Row extends ChartRecord<Row>>({
  rows, x, y, label: ownLabel, title, description, formatValue: givenFormat, summarize, color = 1,
  value, onChange, defaultValue, bind, size = 'md', isLoading = false, error, emptyLabel, emptyHint, onRetry, retryLabel, className, 'data-testid': testId,
}: BoxplotChartProps<Row>) {
  const label = (ownLabel ?? title) as string;
  const own = useLocal<string | null>(defaultValue ?? null);
  const isOwn = value === undefined && defaultValue !== undefined;
  const selected = bind ? bind.value : isOwn ? own.value : value;
  const onSelect = bind ? (name: string | null) => { bind.set(name); onChange?.(name); } : isOwn ? (name: string | null) => { own.set(name); onChange?.(name); } : onChange;
  const { language } = useView().env;
  const formatValue = givenFormat ?? numberIn(language);
  const boxes = boxesOf(rows as readonly ChartRow[], x, y);
  const count = boxes.length;
  const axis = cartesianAxis(boxes.flatMap(each => [each.low, each.high, ...each.outliers]), size === 'sm' || size === 'xs' ? 2 : 4);
  const scale = { axis, format: scaleFormat(language, axis.ticks, undefined, givenFormat) };
  const slot = count > 0 ? unit / count : unit;
  const centre = (index: number) => (index + 0.5) * slot;
  const half = slot * 0.26;
  const yOf = (amount: number) => round((1 - axis.share(amount)) * unit);
  const chosen = boxes.findIndex(each => each.name === selected);
  const role = roleOf(color);

  const paths: VectorPath[] = ([false, true] as const).flatMap(back => {
    const at = boxes.flatMap((each, index) => ((chosen >= 0 && chosen !== index) === back ? [index] : []));
    if (!at.length) return [];
    const tone = (alpha: number): Color => (back ? `${role}/${Math.round(alpha * 0.4)}` : alpha === 100 ? role : `${role}/${alpha}`);
    const suffix = back ? '-back' : '';
    const boxPath = (index: number) => {
      const { q1, q3 } = boxes[index];
      const [left, right] = [round(centre(index) - half), round(centre(index) + half)];
      return `M${left} ${yOf(q3)}H${right}V${yOf(q1)}H${left}Z`;
    };
    const whiskers = (index: number) => {
      const { q1, q3, low, high } = boxes[index];
      const [c, cap] = [round(centre(index)), half / 2];
      return `M${c} ${yOf(q3)}V${yOf(high)}M${round(c - cap)} ${yOf(high)}H${round(c + cap)}M${c} ${yOf(q1)}V${yOf(low)}M${round(c - cap)} ${yOf(low)}H${round(c + cap)}`;
    };
    const medians = at.map(index => `M${round(centre(index) - half)} ${yOf(boxes[index].median)}H${round(centre(index) + half)}`).join('');
    const dots = at.flatMap(index => boxes[index].outliers.map(each => dot([round(centre(index)), yOf(each)]))).join('');
    return [
      { key: `boxes${suffix}`, d: at.map(boxPath).join(''), fill: tone(18), stroke: tone(100), strokeWidth: 1.5, vectorEffect: 'non-scaling-stroke' } satisfies VectorPath,
      { key: `whiskers${suffix}`, d: at.map(whiskers).join(''), stroke: tone(100), strokeWidth: 1.5, strokeLinecap: 'round', fill: 'none', vectorEffect: 'non-scaling-stroke' } satisfies VectorPath,
      { key: `medians${suffix}`, d: medians, stroke: tone(100), strokeWidth: 3, fill: 'none', vectorEffect: 'non-scaling-stroke' } satisfies VectorPath,
      ...(dots ? [{ key: `outliers${suffix}`, d: dots, stroke: tone(100), strokeWidth: 5, strokeLinecap: 'round', fill: 'none', vectorEffect: 'non-scaling-stroke' } satisfies VectorPath] : []),
    ];
  });

  const pointer = onSelect ? {
    pointerAxis: 'x' as const,
    onPointer: (event: PointerInputEvent) => {
      if (event.phase !== 'up' || !(event.width > 0) || count === 0) return;
      const index = Math.max(0, Math.min(count - 1, Math.floor((event.x / event.width) * count)));
      onSelect(boxes[index].name === selected ? null : boxes[index].name);
    },
  } : {};
  const words = (each: Box) => [
    liuliText('@liuli.chart.boxReading', {
      median: formatValue(each.median), q1: formatValue(each.q1), q3: formatValue(each.q3), low: formatValue(each.low), high: formatValue(each.high),
    }),
    ...(each.outliers.length ? [liuliText('@liuli.chart.outliers', { count: each.outliers.length })] : []),
  ].join(', ');
  const every = count > maxLabelled ? Math.ceil(count / maxLabelled) : 1;
  const labels: CartesianLabel[] = boxes.flatMap((each, index) => (index % every === 0 ? [{ share: (index + 0.5) / count, text: each.name, isCentred: true }] : []));
  const byMedian = [...boxes].sort((a, b) => a.median - b.median);
  const picked = chosen >= 0 ? boxes[chosen] : undefined;

  return (
    <Chart
      label={label}
      title={title}
      description={description}
      summary={(summarize ?? summarizeFacts)({
        kind: 'box', count, series: [],
        medians: count > 1 ? {
          high: { x: byMedian[count - 1].name, text: formatValue(byMedian[count - 1].median) },
          low: { x: byMedian[0].name, text: formatValue(byMedian[0].median) },
        } : undefined,
      })}
      size={size}
      isLoading={isLoading}
      plotShape="bars"
      error={error}
      onRetry={onRetry}
      retryLabel={retryLabel}
      emptyHint={emptyHint}
      isEmpty={!count}
      emptyLabel={emptyLabel}
      className={className}
      data-testid={testId}
      readout={onSelect && (
        <ChartReadout
          label={picked?.name}
          values={picked && [
            { label: liuliText('@liuli.chart.median'), text: formatValue(picked.median) },
            { label: liuliText('@liuli.chart.middleHalf'), text: `${formatValue(picked.q1)}–${formatValue(picked.q3)}` },
            { label: liuliText('@liuli.chart.range'), text: `${formatValue(picked.low)}–${formatValue(picked.high)}` },
          ]}
        />
      )}
      axis={size !== 'xs' ? <CartesianXAxis y={scale} labels={labels} /> : undefined}
    >
      <CartesianPlot y={scale} hasScales={size !== 'xs'}>
        {paths.length > 0 && <vector aria-hidden paths={paths} viewBox={[0, 0, unit, unit]} className={r.drawing.base} />}
        {onSelect && <view {...pointer} aria-hidden className={r.target.base} data-testid={testId === undefined ? undefined : `${testId}-plot`} />}
        <view role="list" aria-label={label} className={r.reading.base}>
          {boxes.map((each, index) => {
            const text = `${each.name}: ${words(each)}`;
            if (!onSelect) return <text key={each.name} role="listitem">{text}</text>;
            return (
              <view key={each.name} role="listitem">
                <button aria-pressed={index === chosen} onClick={() => onSelect(index === chosen ? null : each.name)}
                  data-testid={testId === undefined ? undefined : `${testId}-group-${each.name}`}>{text}</button>
              </view>
            );
          })}
        </view>
      </CartesianPlot>
    </Chart>
  );
}
