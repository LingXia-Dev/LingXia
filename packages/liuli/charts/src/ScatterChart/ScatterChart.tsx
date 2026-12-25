import { useEnv, useLocal, type Color, type Local, type PointerInputEvent, type VectorPath } from '@lingxia/view';
import { Chart, ChartLegend, ChartReadout, type ChartColor, type ChartCategoryField, type ChartNumberField, type ChartLegendPlacement, type ChartRecord, type ChartRow, type ChartSize, type ChartSummarize } from '../Chart/Chart';
import { CartesianPlot, CartesianXAxis, cartesianAxis, numericLabels, timeTickFormat, timeValueFormat } from '../internal/Cartesian';
import type { ChartScale } from '../data';
import { colorOf, keysOf, numberIn, numberOf, roleOf, scaleFormat, textOf, type ChartNaming } from '../data';
import { box } from '../internal/geometry';
import { remember } from '../internal/memo';
import { summarize as summarizeFacts } from '../summary';
import { scatterChartRecipe as r } from './ScatterChart.recipe';

export type ScatterChartXScale = ChartScale;
export type ScatterChartYScale = 'linear' | 'log';

/** `Row` is the app's own record type, so the fields named are its own and a typo fails to compile. */
export type ScatterChartProps<Row extends ChartRecord<Row> = ChartRow> = ChartNaming & {
  /** One row per point. A row without a number on both axes is left out. */
  rows: readonly Row[];
  /** The field read across: "height". */
  x: ChartNumberField<Row>;
  /** The field read up: "weight". */
  y: ChartNumberField<Row>;
  /** What the x axis measures, under it: "Height (cm)". */
  xLabel?: string;
  /** What the y axis measures, over it: "Weight (kg)". */
  yLabel?: string;
  /** The field that puts each point in a group, drawn in its own color, up to eight; the legend names each and shows or hides it. */
  groupField?: ChartCategoryField<Row>;
  /** The field that sizes each point by area, as a bubble. */
  sizeField?: ChartNumberField<Row>;
  /** The field that names a point in its reading and readout, and identifies it in `value`. By default its place in `rows`. */
  keyField?: ChartCategoryField<Row>;
  description?: string;
  /** Turns an x number into words. By default the number as the page's language writes it, compact on the scale from ten thousand. */
  formatX?: (value: number) => string;
  /** Turns a y number into words. By default the number as the page's language writes it, compact on the scale from ten thousand. */
  formatY?: (value: number) => string;
  /** Turns a size number into words in the readout and reading. By default the number as the page's language writes it. */
  formatSize?: (value: number) => string;
  /** Writes the summary a screen reader hears from the chart's facts. By default, sentences in the page's language (`@liulidesign/charts/summary`). */
  summarize?: ChartSummarize;
  /** The x range drawn, so charts that are compared share it. By default round numbers around the data. */
  xDomain?: readonly [number, number];
  /** The y range drawn. By default round numbers around the data. */
  yDomain?: readonly [number, number];
  /** `log` places x by powers of ten, for values that span them; `time` reads x as instants (milliseconds since 1970) and marks round days, months or hours in the page's time zone. @default 'linear' */
  xScale?: ScatterChartXScale;
  /** `log` places y by powers of ten. @default 'linear' */
  yScale?: ScatterChartYScale;
  /** @default 'bottom' */
  legendPlacement?: ChartLegendPlacement;
  legendLabel?: string;
  /** The chosen point's key: it is ringed and read out. */
  value?: string | null;
  /** Makes a tap choose the nearest point; runs with its key, or `null` when the chosen one, or nothing near, is tapped. */
  onChange?: (key: string | null) => void;
  defaultValue?: string | null;
  bind?: Local<string | null>;
  /** The groups not drawn; their legend entries stay, struck through. @default [] */
  hiddenSeries?: readonly string[];
  onHiddenSeriesChange?: (groups: readonly string[]) => void;
  defaultHiddenSeries?: readonly string[];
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
  /** On the chart; the plot is `<id>-plot`, a legend entry `<id>-legend-<group>`, a point's reading `<id>-point-<key>`. */
  'data-testid'?: string;
};

interface Dot { key: string; x: number; y: number; size: number; group: string; row: ChartRow }

const maxGroups = 8;
// Bubbles fall into this many sizes, so a group stays a few paths whatever its count.
const sizeSteps = 5;
const dotWidth: Record<ChartSize, number> = { xs: 4, sm: 6, md: 8, lg: 10 };
const bubbleWidths = [8, 13, 19, 26, 34];
// Points read one by one up to this many; past it the summary speaks for them.
const maxRead = 60;
const round = (value: number) => Math.round(value * 100) / 100;

/** Points placed by two numbers, to show how one goes with the other; in groups by color, or as bubbles sized by a third. */
export function ScatterChart<Row extends ChartRecord<Row>>({
  rows, x, y, xLabel, yLabel, groupField, sizeField, keyField, label: ownLabel, title, description, formatX: givenX, formatY: givenY, formatSize: givenSize, summarize,
  xDomain, yDomain, xScale = 'linear', yScale = 'linear', legendPlacement = 'bottom', legendLabel, value, onChange, defaultValue, bind, hiddenSeries: givenHidden, onHiddenSeriesChange: onHiddenChange,
  defaultHiddenSeries, size = 'md', loading = false, error, emptyLabel, emptyHint, onRetry, retryLabel, className, 'data-testid': testId,
}: ScatterChartProps<Row>) {
  const label = (ownLabel ?? title) as string;
  const own = useLocal<string | null>(defaultValue ?? null);
  const isOwn = value === undefined && defaultValue !== undefined;
  const selectedKey = bind ? bind.value : isOwn ? own.value : value;
  const onSelect = bind ? (key: string | null) => { bind.set(key); onChange?.(key); } : isOwn ? (key: string | null) => { own.set(key); onChange?.(key); } : onChange;
  const ownHidden = useLocal<readonly string[]>(defaultHiddenSeries ?? []);
  const isOwnHidden = givenHidden === undefined && defaultHiddenSeries !== undefined;
  const hiddenSeries = isOwnHidden ? ownHidden.value : givenHidden ?? [];
  const onHiddenSeriesChange = isOwnHidden ? (groups: readonly string[]) => { ownHidden.set(groups); onHiddenChange?.(groups); } : onHiddenChange;
  const { language, timeZone: zone } = useEnv();
  const timeZone = zone || 'UTC';
  const data = rows as readonly ChartRow[];
  const keys = keyField ? keysOf(data, keyField) : data.map((_, index) => String(index));

  const all: Dot[] = data.flatMap((row, index) => {
    const [across, up] = [numberOf(row, x), numberOf(row, y)];
    if (!Number.isFinite(across) || !Number.isFinite(up)) return [];
    return [{ key: keys[index], x: across, y: up, size: sizeField ? numberOf(row, sizeField) : NaN, group: groupField ? textOf(row, groupField) : '', row }];
  });
  const groups = [...new Set(all.map(dot => dot.group))].slice(0, maxGroups);
  const colors = new Map(groups.map((group, index) => [group, colorOf(index)] as const));
  const shown = all.filter(dot => colors.has(dot.group) && !hiddenSeries.includes(dot.group));
  // The axes hold every point, hidden or not, so showing a group does not move the others.
  // Bubbles stand further in from the edges than dots: the largest is 34 points across.
  const inset = sizeField ? 0.1 : 0.04;
  const across = cartesianAxis(all.map(dot => dot.x), 4, { bounds: xDomain, pad: inset, kind: xScale, timeZone });
  const up = cartesianAxis(all.map(dot => dot.y), size === 'sm' || size === 'xs' ? 2 : 4, { bounds: yDomain, pad: inset, kind: yScale });
  const formatX = givenX ?? (across.unit ? timeValueFormat(language, across.unit, timeZone) : numberIn(language));
  const formatY = givenY ?? numberIn(language);
  const formatSize = givenSize ?? numberIn(language);
  const scaleX = across.unit ? timeTickFormat(language, across.unit, timeZone) : scaleFormat(language, across.ticks, undefined, givenX);
  const scaleY = scaleFormat(language, up.ticks, undefined, givenY);
  const sizes = all.map(dot => dot.size).filter(Number.isFinite);
  const largest = Math.max(0, ...sizes);
  // A bubble's area follows its number: its width by the square root, in a few steps.
  const stepOf = (amount: number) => (largest > 0 && amount > 0 ? Math.min(sizeSteps - 1, Math.floor(Math.sqrt(amount / largest) * sizeSteps - 1e-9)) : 0);
  const at = (dot: Dot): [number, number] => [round(across.share(dot.x) * box), round((1 - up.share(dot.y)) * box)];

  const points = remember(data, 'points', JSON.stringify([x, y, groupField, sizeField, xDomain, yDomain, hiddenSeries, size]), () => {
    const discs = (key: string, dots: readonly Dot[], stroke: Color, strokeWidth: number): VectorPath[] => (dots.length
      ? [{ key, d: dots.map(dot => `M${at(dot).join(' ')}h0.01`).join(''), stroke, strokeWidth, strokeLinecap: 'round', fill: 'none', vectorEffect: 'non-scaling-stroke' }]
      : []);
    if (!sizeField) return groups.flatMap((group, index) => discs(`g${index}`, shown.filter(dot => dot.group === group), roleOf(colorOf(index)), dotWidth[size]));
    // The largest first and each edged in the surface, so a bubble never hides a smaller one.
    return bubbleWidths.map((width, step) => ({ width, step })).reverse().flatMap(({ width, step }) => groups.flatMap((group, index) => {
      const these = shown.filter(dot => dot.group === group && stepOf(dot.size) === step);
      return [...discs(`edge${index}-s${step}`, these, 'surface', width + 2), ...discs(`g${index}-s${step}`, these, roleOf(colorOf(index)), width)];
    }));
  });
  const chosen = shown.find(dot => dot.key === selectedKey);
  const ring: VectorPath[] = chosen ? [
    { key: 'ring', d: `M${at(chosen).join(' ')}h0.01`, stroke: 'text', strokeWidth: (sizeField ? bubbleWidths[stepOf(chosen.size)] : dotWidth[size]) + 6, strokeLinecap: 'round', fill: 'none', vectorEffect: 'non-scaling-stroke' },
    { key: 'ring-inner', d: `M${at(chosen).join(' ')}h0.01`, stroke: 'surface', strokeWidth: (sizeField ? bubbleWidths[stepOf(chosen.size)] : dotWidth[size]) + 3, strokeLinecap: 'round', fill: 'none', vectorEffect: 'non-scaling-stroke' },
    { key: 'chosen', d: `M${at(chosen).join(' ')}h0.01`, stroke: roleOf(colors.get(chosen.group) ?? 1), strokeWidth: sizeField ? bubbleWidths[stepOf(chosen.size)] : dotWidth[size], strokeLinecap: 'round', fill: 'none', vectorEffect: 'non-scaling-stroke' },
  ] : [];

  // A tap chooses the point nearest it within a finger's reach; elsewhere it lets the choice go.
  const pointer = onSelect ? {
    pointerAxis: 'x' as const,
    onPointer: (event: PointerInputEvent) => {
      if (event.phase !== 'up' || !(event.width > 0) || !(event.height > 0)) return;
      let [best, distance] = [undefined as Dot | undefined, 24];
      for (const dot of shown) {
        const [px, py] = at(dot);
        const gap = Math.hypot((px / box) * event.width - event.x, (py / box) * event.height - event.y);
        if (gap <= distance) [best, distance] = [dot, gap];
      }
      onSelect(best && best.key !== selectedKey ? best.key : null);
    },
  } : {};
  const named = (dot: Dot) => (keyField ? textOf(dot.row, keyField) : '');
  const words = (dot: Dot) => [
    `${xLabel ?? x} ${formatX(dot.x)}`, `${yLabel ?? y} ${formatY(dot.y)}`,
    ...(sizeField && Number.isFinite(dot.size) ? [formatSize(dot.size)] : []),
    ...(groupField ? [dot.group] : []),
  ].join(', ');
  const reading = (dot: Dot) => (named(dot) ? `${named(dot)}: ${words(dot)}` : words(dot));
  const range = (values: number[], format: (value: number) => string) => (values.length ? { min: format(Math.min(...values)), max: format(Math.max(...values)) } : { min: '', max: '' });
  const trendOf = (dots: readonly Dot[]): 'up' | 'down' | 'flat' => {
    if (dots.length < 3) return 'flat';
    const [mx, my] = [dots.reduce((sum, dot) => sum + dot.x, 0) / dots.length, dots.reduce((sum, dot) => sum + dot.y, 0) / dots.length];
    const [sxy, sxx, syy] = dots.reduce(([a, b, c], dot) => [a + (dot.x - mx) * (dot.y - my), b + (dot.x - mx) ** 2, c + (dot.y - my) ** 2], [0, 0, 0]);
    const r2 = sxx > 0 && syy > 0 ? sxy / Math.sqrt(sxx * syy) : 0;
    // A clear correlation, as a reader would see it at a glance.
    return r2 >= 0.5 ? 'up' : r2 <= -0.5 ? 'down' : 'flat';
  };
  const xRange = range(shown.map(dot => dot.x), formatX);
  const yRange = range(shown.map(dot => dot.y), formatY);
  const summary = (summarize ?? summarizeFacts)({
    kind: 'scatter', count: shown.length, series: [],
    axes: { x: { label: xLabel ?? x, ...xRange }, y: { label: yLabel ?? y, ...yRange }, trend: trendOf(shown) },
  });

  return (
    <Chart
      label={label}
      title={title}
      description={description}
      summary={summary}
      size={size}
      loading={loading}
      plotShape="block"
      error={error}
      onRetry={onRetry}
      retryLabel={retryLabel}
      emptyHint={emptyHint}
      empty={all.length === 0}
      emptyLabel={emptyLabel}
      className={className}
      data-testid={testId}
      readout={onSelect && (
        <ChartReadout
          label={chosen && (named(chosen) || (groupField ? chosen.group : formatX(chosen.x)))}
          values={chosen ? [
            { label: xLabel ?? x, text: formatX(chosen.x) }, { label: yLabel ?? y, text: formatY(chosen.y) },
            ...(sizeField && Number.isFinite(chosen.size) ? [{ text: formatSize(chosen.size) }] : []),
          ] : []}
        />
      )}
      legendPlacement={legendPlacement}
      legend={groups.length > 1 && (
        <ChartLegend
          label={legendLabel ?? label}
          items={groups.map(group => ({ key: group, label: group, color: colors.get(group) as ChartColor, hidden: hiddenSeries.includes(group) }))}
          pressedState="shown"
          onItemClick={onHiddenSeriesChange && (group => onHiddenSeriesChange(hiddenSeries.includes(group) ? hiddenSeries.filter(each => each !== group) : [...hiddenSeries, group]))}
          data-testid={testId === undefined ? undefined : `${testId}-legend`}
        />
      )}
      axis={size !== 'xs' ? <CartesianXAxis y={{ axis: up, format: scaleY }} labels={numericLabels(across, scaleX)} title={xLabel} /> : undefined}
    >
      <CartesianPlot x={across} y={{ axis: up, format: scaleY, title: yLabel }} hasScales={size !== 'xs'}>
        {points.length > 0 && <vector aria-hidden paths={[...points, ...ring]} viewBox={[0, 0, box, box]} className={r.drawing.base} />}
        {onSelect && <view {...pointer} aria-hidden className={r.target.base} data-testid={testId === undefined ? undefined : `${testId}-plot`} />}
        {shown.length <= maxRead && (
          <view role="list" aria-label={label} className={r.reading.base}>
            {shown.map(dot => {
              if (!onSelect) return <text key={dot.key} role="listitem">{reading(dot)}</text>;
              return (
                <view key={dot.key} role="listitem">
                  <button aria-pressed={dot.key === selectedKey} onClick={() => onSelect(dot.key === selectedKey ? null : dot.key)}
                    data-testid={testId === undefined ? undefined : `${testId}-point-${dot.key}`}>{reading(dot)}</button>
                </view>
              );
            })}
          </view>
        )}
      </CartesianPlot>
    </Chart>
  );
}
