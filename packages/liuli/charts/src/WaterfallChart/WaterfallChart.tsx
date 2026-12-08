import { useLocal, useView, type Local, type PointerInputEvent, type VectorPath } from '@lingxia/view';
import { liuliText } from '@liulidesign/core/internal/text';
import { Chart, ChartReadout, type ChartColor, type ChartCategoryField, type ChartNumberField, type ChartRecord, type ChartRow, type ChartSize, type ChartSummarize } from '../Chart/Chart';
import { CartesianPlot, CartesianXAxis, cartesianAxis, type CartesianLabel } from '../internal/Cartesian';
import { keysOf, numberIn, numberOf, risingRoles, roleOf, scaleFormat, textOf, type ChartRisingTone, type ChartNaming } from '../internal/data';
import { box } from '../internal/geometry';
import { summarize as summarizeFacts } from '../summary';
import { waterfallChartRecipe as r } from './WaterfallChart.recipe';

/** `Row` is the app's own record type, so the fields named are its own and a typo fails to compile. */
export type WaterfallChartProps<Row extends ChartRecord<Row> = ChartRow> = ChartNaming & {
  /** One row per step, in order: a starting amount, each change, and any totals between. */
  rows: readonly Row[];
  /** The field that names each step. */
  x: ChartCategoryField<Row>;
  /** The field of each step's change: up when positive, down when negative. A total with a number sets the running total, a starting amount; without one it shows the total so far. */
  y: ChartNumberField<Row>;
  /** The keys of the rows drawn from zero in the totals' colour: a starting amount, "Gross profit", "Net". @default [] */
  totals?: readonly string[];
  /** The key field for `totals` and `value`. By default `x`. */
  keyField?: ChartCategoryField<Row>;
  description?: string;
  /** Turns an amount into words: a currency, say. By default the number as the page's language writes it. */
  formatValue?: (value: number) => string;
  summarize?: ChartSummarize;
  /** By default red in Chinese, Japanese and Korean pages, green elsewhere; a fall takes the other. */
  risingTone?: ChartRisingTone;
  /** The totals' colour. @default 1 */
  totalColor?: ChartColor;
  /** The chosen step's key: its change and the total after it are read out. */
  value?: string | null;
  /** Makes a tap choose the step under it; runs with its key, or `null` when the chosen one is tapped again. */
  onChange?: (key: string | null) => void;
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
  /** On the chart; the plot is `<id>-plot`, a step's reading `<id>-step-<key>`. */
  'data-testid'?: string;
};

// Steps labelled one by one up to this many; past it, every few.
const maxLabelled = 6;
const round = (value: number) => Math.round(value * 100) / 100;

/** A starting amount, the changes that move it, and the totals they reach, each change a bar floating from the total before it. */
export function WaterfallChart<Row extends ChartRecord<Row>>({
  rows, x, y, totals = [], keyField, label: ownLabel, title, description, formatValue: givenFormat, summarize, risingTone, totalColor = 1,
  value, onChange, defaultValue, bind, size = 'md', isLoading = false, error, emptyLabel, emptyHint, onRetry, retryLabel, className, 'data-testid': testId,
}: WaterfallChartProps<Row>) {
  const label = (ownLabel ?? title) as string;
  const own = useLocal<string | null>(defaultValue ?? null);
  const isOwn = value === undefined && defaultValue !== undefined;
  const selectedKey = bind ? bind.value : isOwn ? own.value : value;
  const onSelect = bind ? (key: string | null) => { bind.set(key); onChange?.(key); } : isOwn ? (key: string | null) => { own.set(key); onChange?.(key); } : onChange;
  const { language } = useView().env;
  const formatValue = givenFormat ?? numberIn(language);
  const signed = (amount: number) => (amount > 0 ? `+${formatValue(amount)}` : formatValue(amount));
  const [upRole, downRole] = risingRoles(language, risingTone);
  const data = rows as readonly ChartRow[];
  const keys = keysOf(data, keyField ?? x);

  // Each step's ends: a change from the total before it to the total after; a total from zero.
  let running = 0;
  const steps = data.map((row, index) => {
    const isTotal = totals.includes(keys[index]);
    const given = numberOf(row, y);
    if (isTotal) {
      if (Number.isFinite(given)) running = given;
      return { isTotal, change: 0, from: 0, to: running, after: running };
    }
    const from = running;
    if (Number.isFinite(given)) running += given;
    return { isTotal, change: given, from, to: running, after: running };
  });
  const count = data.length;
  const axis = cartesianAxis([0, ...steps.flatMap(step => [step.from, step.to])], size === 'sm' || size === 'xs' ? 2 : 4, { pad: 0.04 });
  const scale = { axis, format: scaleFormat(language, axis.ticks, undefined, givenFormat) };
  const slot = count > 0 ? box / count : box;
  const yOf = (amount: number) => round((1 - axis.share(amount)) * box);
  const half = slot * 0.32;
  const centre = (index: number) => (index + 0.5) * slot;
  const chosen = keys.indexOf(selectedKey ?? '');
  const isDimmed = (index: number) => chosen >= 0 && chosen !== index;

  const shape = (index: number) => {
    const { from, to } = steps[index];
    const [top, bottom] = [yOf(Math.max(from, to)), yOf(Math.min(from, to))];
    // A change of nothing still shows its level as a hairline bar.
    const flat = bottom - top < 0.4 ? 0.2 : 0;
    return `M${round(centre(index) - half)} ${round(top - flat)}H${round(centre(index) + half)}V${round(bottom + flat)}H${round(centre(index) - half)}Z`;
  };
  const kindOf = (index: number) => (steps[index].isTotal ? 'total' : steps[index].change >= 0 ? 'up' : 'down');
  const fills = { total: roleOf(totalColor), up: upRole, down: downRole } as const;
  const paths: VectorPath[] = (['total', 'up', 'down'] as const).flatMap(kind => ([false, true] as const).flatMap(back => {
    const d = steps.map((step, index) => ((step.isTotal || Number.isFinite(step.change)) && kindOf(index) === kind && isDimmed(index) === back ? shape(index) : '')).join('');
    return d ? [{ key: `${kind}${back ? '-back' : ''}`, d, fill: back ? `${fills[kind]}/35` : fills[kind] } satisfies VectorPath] : [];
  }));
  // A dashed step from each bar's end to the next bar, at the total between them.
  const joins = steps.slice(0, -1).map((step, index) => `M${round(centre(index) + half)} ${yOf(step.after)}H${round(centre(index + 1) - half)}`).join('');
  if (joins) paths.unshift({ key: 'steps', d: joins, stroke: 'text-muted', strokeWidth: 1, strokeDasharray: [2, 2], fill: 'none', vectorEffect: 'non-scaling-stroke' });

  const pointer = onSelect ? {
    pointerAxis: 'x' as const,
    onPointer: (event: PointerInputEvent) => {
      if (event.phase !== 'up' || !(event.width > 0) || count === 0) return;
      const index = Math.max(0, Math.min(count - 1, Math.floor((event.x / event.width) * count)));
      onSelect(keys[index] === selectedKey ? null : keys[index]);
    },
  } : {};
  const words = (index: number) => (steps[index].isTotal
    ? formatValue(steps[index].after)
    : Number.isFinite(steps[index].change) ? `${signed(steps[index].change)}, ${liuliText('@liuli.chart.totalSoFar', { total: formatValue(steps[index].after) })}` : '–');
  const every = count > maxLabelled ? Math.ceil(count / maxLabelled) : 1;
  const labels: CartesianLabel[] = data.flatMap((row, index) => (index % every === 0 ? [{ share: (index + 0.5) / count, text: textOf(row, x), isCentred: true }] : []));
  const drawn = steps.some(step => step.isTotal ? step.after !== 0 : Number.isFinite(step.change));
  const changes = steps.flatMap((step, index) => (!step.isTotal && Number.isFinite(step.change) ? [{ x: textOf(data[index], x), change: step.change }] : []));
  const rise = changes.reduce<typeof changes[number] | undefined>((best, each) => (each.change > 0 && (!best || each.change > best.change) ? each : best), undefined);
  const fall = changes.reduce<typeof changes[number] | undefined>((best, each) => (each.change < 0 && (!best || each.change < best.change) ? each : best), undefined);
  const picked = chosen >= 0 ? steps[chosen] : undefined;

  return (
    <Chart
      label={label}
      title={title}
      description={description}
      summary={(summarize ?? summarizeFacts)({
        kind: 'waterfall', count, series: [],
        steps: count ? {
          end: formatValue(running),
          rise: rise && { x: rise.x, text: signed(rise.change) },
          fall: fall && { x: fall.x, text: signed(fall.change) },
        } : undefined,
      })}
      size={size}
      isLoading={isLoading}
      plotShape="bars"
      error={error}
      onRetry={onRetry}
      retryLabel={retryLabel}
      emptyHint={emptyHint}
      isEmpty={!drawn}
      emptyLabel={emptyLabel}
      className={className}
      data-testid={testId}
      readout={onSelect && (
        <ChartReadout
          label={picked && textOf(data[chosen], x)}
          values={picked && (picked.isTotal
            ? [{ label: liuliText('@liuli.chart.total'), text: formatValue(picked.after) }]
            : [{ label: liuliText('@liuli.chart.change'), text: signed(picked.change) }, { label: liuliText('@liuli.chart.total'), text: formatValue(picked.after) }])}
        />
      )}
      axis={size !== 'xs' ? <CartesianXAxis y={scale} labels={labels} /> : undefined}
    >
      <CartesianPlot y={scale} hasScales={size !== 'xs'}>
        {paths.length > 0 && <vector aria-hidden paths={paths} viewBox={[0, 0, box, box]} className={r.drawing.base} />}
        {onSelect && <view {...pointer} aria-hidden className={r.target.base} data-testid={testId === undefined ? undefined : `${testId}-plot`} />}
        <view role="list" aria-label={label} className={r.reading.base}>
          {data.map((row, index) => {
            const text = `${textOf(row, x)}: ${words(index)}`;
            if (!onSelect) return <text key={keys[index]} role="listitem">{text}</text>;
            return (
              <view key={keys[index]} role="listitem">
                <button aria-pressed={index === chosen} onClick={() => onSelect(index === chosen ? null : keys[index])}
                  data-testid={testId === undefined ? undefined : `${testId}-step-${keys[index]}`}>{text}</button>
              </view>
            );
          })}
        </view>
      </CartesianPlot>
    </Chart>
  );
}
