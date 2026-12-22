import { cx, useEnv, useLocal, type Local, type PointerInputEvent, type VectorPath } from '@lingxia/view';
import { Chart, ChartLegend, ChartReadout, type ChartCategoryField, type ChartNumberField, type ChartLegendPlacement, type ChartRecord, type ChartRow, type ChartSeries, type ChartSize, type ChartSummarize } from '../Chart/Chart';
import { colorOf, keysOf, numberOf, numberIn, roleOf, seriesFacts, seriesOf, textOf, type ChartNaming } from '../data';
import { box, niceTicks } from '../internal/geometry';
import { remember } from '../internal/memo';
import { summarize as summarizeFacts } from '../summary';
import { radarChartRecipe as r } from './RadarChart.recipe';

/** `Row` is the app's own record type, so the fields named are its own and a typo fails to compile. */
export type RadarChartProps<Row extends ChartRecord<Row> = ChartRow> = ChartNaming & {
  /** The rows, one per spoke, laid clockwise from the top: three to twelve read well. */
  rows: readonly Row[];
  /** The field that names each spoke: "skill". Keep the names short; they sit round the web. */
  x: ChartCategoryField<Row>;
  /** The field that holds each spoke's number, or up to four series drawn as shapes over each other. */
  y: ChartNumberField<Row> | readonly ChartSeries<Row>[];
  /** The field that identifies a row in `value`. By default `x`. */
  keyField?: ChartCategoryField<Row>;
  description?: string;
  /** Turns a number into the text shown and read. By default the number as the page's language writes it, grouped (`Intl.NumberFormat`). */
  formatValue?: (value: number) => string;
  /** Writes the summary a screen reader hears from the chart's facts. By default, sentences in the page's language (`@liulidesign/charts/summary`). */
  summarize?: ChartSummarize;
  /** The value at the web's rim, so charts that are compared share a scale: a score out of 10. By default a round number at or above the largest value. */
  maxDomain?: number;
  /** With several series, the legend names each and shows or hides it. @default 'bottom' */
  legendPlacement?: ChartLegendPlacement;
  /** The legend's accessible name; by default the chart's `label`. */
  legendLabel?: string;
  /** The chosen spoke's key; its values are read out over the web and its points marked. */
  value?: string | null;
  /** Makes a tap near a spoke choose it; runs with its key, or `null` when the chosen one is tapped again. */
  onChange?: (key: string | null) => void;
  /** Where the choice starts when the chart keeps it itself: give this instead of `value`; `onChange` still hears each choice. */
  defaultValue?: string | null;
  /** A View-local cell holding the chosen key, read and written instead of `value` with `onChange`; `onChange` still hears each choice. */
  bind?: Local<string | null>;
  /** The series fields not drawn; their legend entries stay, struck through. @default [] */
  hiddenSeries?: readonly string[];
  /** Makes each legend entry a button that shows or hides its series. */
  onHiddenSeriesChange?: (fields: readonly string[]) => void;
  /** The series hidden at first when the chart keeps them itself: give this instead of `hiddenSeries`; the legend entries then toggle them. */
  defaultHiddenSeries?: readonly string[];
  /** @default 'md' */
  size?: ChartSize;
  /** @default false */
  loading?: boolean;
  error?: string;
  /** What to say when no spoke has a number. Defaults to "No data" in the page's language. */
  emptyLabel?: string;
  /** A second, quieter line under `emptyLabel`: what to do next. */
  emptyHint?: string;
  /** With `error`: tries again. */
  onRetry?: () => void;
  /** The words on the retry button. Defaults to "Try again" in the page's language. */
  retryLabel?: string;
  className?: string;
  /** On the chart; the web is `<id>-web`, a legend entry `<id>-legend-<field>`. */
  'data-testid'?: string;
};

// In the drawing's 100-unit box: the web's rim, and the ring its spoke names sit on outside it.
const rim = 37;
const named = 42;
// One path per series, plus the rings, the spokes and the chosen spoke's points: a vector holds 32.
const maxSeries = 4;

/** Where spoke `index` of `count` points at `radius`, clockwise from the top. */
const pointAt = (index: number, count: number, radius: number): [number, number] => {
  const turn = (index / count) * 2 * Math.PI;
  return [50 + Math.sin(turn) * radius, 50 - Math.cos(turn) * radius];
};
const round = (value: number) => Math.round(value * 100) / 100;
const shape = (points: readonly (readonly [number, number])[]) => `M${points.map(([x, y]) => `${round(x)} ${round(y)}`).join('L')}Z`;

/** Several measures of one thing, or of a few things compared, as shapes on a web of spokes. */
export function RadarChart<Row extends ChartRecord<Row>>({
  rows, x: axis, y, keyField, label: ownLabel, title, description, formatValue: format, summarize, maxDomain, legendPlacement = 'bottom', legendLabel,
  value, onChange, defaultValue, bind, hiddenSeries: givenHidden, onHiddenSeriesChange: onHiddenChange, defaultHiddenSeries, size = 'md',
  loading = false, error, emptyLabel, emptyHint, onRetry, retryLabel, className, 'data-testid': testId,
}: RadarChartProps<Row>) {
  const label = (ownLabel ?? title) as string;
  const own = useLocal<string | null>(defaultValue ?? null);
  const isOwn = value === undefined && defaultValue !== undefined;
  const selectedKey = bind ? bind.value : isOwn ? own.value : value;
  const onSelect = bind ? (key: string | null) => { bind.set(key); onChange?.(key); } : isOwn ? (key: string | null) => { own.set(key); onChange?.(key); } : onChange;
  const ownHidden = useLocal<readonly string[]>(defaultHiddenSeries ?? []);
  const isOwnHidden = givenHidden === undefined && defaultHiddenSeries !== undefined;
  const hiddenSeries = isOwnHidden ? ownHidden.value : givenHidden ?? [];
  const onHiddenSeriesChange = isOwnHidden ? (fields: readonly string[]) => { ownHidden.set(fields); onHiddenChange?.(fields); } : onHiddenChange;
  const data = rows as readonly ChartRow[];
  const formatValue = format ?? numberIn(useEnv().language);
  const keys = keysOf(data, keyField ?? axis);
  const all = seriesOf(y).slice(0, maxSeries).map((series, index) => ({ ...series, color: colorOf(index, series.color) }));
  const shown = all.filter(series => !hiddenSeries.includes(series.field));
  const facts = shown.flatMap(series => seriesFacts(data, axis, series, formatValue) ?? []);
  const count = data.length;
  const largest = Math.max(0, ...shown.flatMap(series => data.map(row => numberOf(row, series.field))).filter(Number.isFinite));
  // Rings at a round step; the rim is the first step that holds the data, or the app's own top, kept exactly.
  const { ticks } = niceTicks([0, maxDomain !== undefined && maxDomain > 0 ? maxDomain : largest], 4);
  const step = ticks.length > 1 ? ticks[1] - ticks[0] : 0;
  const top = maxDomain !== undefined && maxDomain > 0 ? maxDomain : step > 0 ? Math.max(1, Math.ceil(largest / step - 1e-9)) * step : largest || 1;
  const rings = [...(step > 0 ? Array.from({ length: Math.ceil(top / step - 1e-9) }, (_, index) => (index + 1) * step).filter(ring => ring < top - 1e-9) : []), top];
  const chosen = keys.indexOf(selectedKey ?? '');

  // The web and the shapes depend on the data, the encoding and the hidden series, never on the theme.
  const web = remember(data, 'web', JSON.stringify([axis, top, count]), () => (count < 3 ? [] : [
    ...rings.map((ring, index): VectorPath => ({
      key: `ring-${index}`, d: shape(data.map((_, at) => pointAt(at, count, (ring / top) * rim))), fill: 'none', stroke: 'line', strokeWidth: 1, vectorEffect: 'non-scaling-stroke',
    })),
    { key: 'spokes', d: data.map((_, at) => `M50 50L${pointAt(at, count, rim).map(round).join(' ')}`).join(''), stroke: 'line', strokeWidth: 1, fill: 'none', vectorEffect: 'non-scaling-stroke' } satisfies VectorPath,
  ]));
  const shapes = remember(data, 'shapes', JSON.stringify([axis, y, top, hiddenSeries]), () => (count < 3 ? [] : shown.map((series): VectorPath => {
    const role = roleOf(series.color);
    // A spoke without a number is drawn at the center; its reading says it has none.
    const points = data.map((row, at) => pointAt(at, count, Math.max(0, Math.min(1, (numberOf(row, series.field) || 0) / top)) * rim));
    return { key: series.field, d: shape(points), fill: `${role}/16`, stroke: role, strokeWidth: 2, strokeLinejoin: 'round', vectorEffect: 'non-scaling-stroke' };
  })));
  const marks: VectorPath[] = chosen >= 0 && count >= 3 ? [
    { key: 'chosen-spoke', d: `M50 50L${pointAt(chosen, count, rim).map(round).join(' ')}`, stroke: 'text-muted', strokeWidth: 1.5, fill: 'none', vectorEffect: 'non-scaling-stroke' },
    ...shown.flatMap(series => {
      const amount = numberOf(data[chosen], series.field);
      if (!Number.isFinite(amount)) return [];
      const [x, at] = pointAt(chosen, count, Math.max(0, Math.min(1, amount / top)) * rim);
      const dot: VectorPath = { key: `dot-${series.field}`, d: `M${round(x)} ${round(at)}h0.01`, stroke: roleOf(series.color), strokeWidth: 8, strokeLinecap: 'round', fill: 'none', vectorEffect: 'non-scaling-stroke' };
      return [dot];
    }),
  ] : [];

  // A tap picks the spoke nearest its angle, anywhere on the web; past the rim and its names it is not on the chart.
  const spokeAt = (event: PointerInputEvent) => {
    const side = Math.min(event.width, event.height);
    if (!(side > 0) || count < 3) return -1;
    const [dx, dy] = [(event.x - event.width / 2) * (box / side), (event.y - event.height / 2) * (box / side)];
    if (Math.hypot(dx, dy) > named + 8) return -1;
    const turn = (Math.atan2(dx, -dy) + 2 * Math.PI) % (2 * Math.PI);
    return Math.round((turn / (2 * Math.PI)) * count) % count;
  };
  const pointer = onSelect ? {
    pointerAxis: 'x' as const,
    onPointer: (event: PointerInputEvent) => {
      if (event.phase !== 'up') return;
      const at = spokeAt(event);
      if (at >= 0) onSelect(keys[at] === selectedKey ? null : keys[at]);
    },
  } : {};
  const picked = chosen >= 0 ? data[chosen] : undefined;
  const reading = (row: ChartRow) => shown.map(series => {
    const amount = numberOf(row, series.field);
    const text = Number.isFinite(amount) ? formatValue(amount) : '–';
    return shown.length > 1 ? `${series.label} ${text}` : text;
  }).join(', ');
  return (
    <Chart
      label={label}
      title={title}
      description={description}
      summary={(summarize ?? summarizeFacts)({ kind: 'radar', count, series: facts })}
      // The web is a square as wide as its size asks; the plot grows to hold it and its names.
      size={loading || error !== undefined ? size : 'content'}
      loading={loading}
      plotShape="disc"
      error={error}
      onRetry={onRetry}
      retryLabel={retryLabel}
      emptyHint={emptyHint}
      empty={count < 3 || !facts.length}
      emptyLabel={emptyLabel}
      className={className}
      data-testid={testId}
      readout={onSelect && (
        <ChartReadout
          label={picked && textOf(picked, axis)}
          values={picked && shown.filter(series => Number.isFinite(numberOf(picked, series.field))).map(series => ({
            text: formatValue(numberOf(picked, series.field)), ...(shown.length > 1 ? { label: series.label, color: series.color } : {}),
          }))}
        />
      )}
      legendPlacement={legendPlacement}
      legend={all.length > 1 && (
        <ChartLegend
          label={legendLabel ?? label}
          items={all.map(series => ({ key: series.field, label: series.label, color: series.color, hidden: hiddenSeries.includes(series.field) }))}
          pressedState="shown"
          className={r.legend.base}
          onItemClick={onHiddenSeriesChange && (field => onHiddenSeriesChange(hiddenSeries.includes(field) ? hiddenSeries.filter(each => each !== field) : [...hiddenSeries, field]))}
          data-testid={testId === undefined ? undefined : `${testId}-legend`}
        />
      )}
    >
      <view className={r.plot.base}>
        <view className={cx(r.web.base, r.web.size[size])}>
          <vector aria-hidden {...pointer} paths={[...web, ...shapes, ...marks]} viewBox={[0, 0, box, box]} className={r.drawing.base}
            data-testid={testId === undefined ? undefined : `${testId}-web`} />
          {size !== 'xs' && data.map((row, at) => {
            const [x, down] = pointAt(at, count, named);
            const turn = (at / count) * 2 * Math.PI;
            // Each name leans away from the web: centered over a spoke at the top or bottom, beside one at the sides.
            const lean: [`${number}%`, `${number}%`] = [`${round(-50 + Math.sin(turn) * 50)}%`, `${round(-50 - Math.cos(turn) * 50)}%`];
            return (
              <text key={keys[at]} aria-hidden className={cx(r.axisLabel.base, at === chosen && r.axisLabel.selected)} style={{ left: `${round(x)}%`, top: `${round(down)}%`, translate: lean }}>
                {textOf(row, axis)}
              </text>
            );
          })}
        </view>
      </view>
      {/* The spokes and their values, read in order; with a choice to make, each is a button. */}
      <view role="list" aria-label={label} className={r.reading.base}>
        {data.map((row, at) => {
          const words = `${textOf(row, axis)}: ${reading(row)}`;
          if (!onSelect) return <text key={keys[at]} role="listitem">{words}</text>;
          return (
            <view key={keys[at]} role="listitem">
              <button aria-pressed={keys[at] === selectedKey} onClick={() => onSelect(keys[at] === selectedKey ? null : keys[at])}
                data-testid={testId === undefined ? undefined : `${testId}-spoke-${keys[at]}`}>{words}</button>
            </view>
          );
        })}
      </view>
    </Chart>
  );
}
