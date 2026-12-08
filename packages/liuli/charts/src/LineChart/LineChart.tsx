import { cx, useElement, useLocal, useView, type Child, type AdjustEvent, type PointerInputEvent, type VectorPath, type Local } from '@lingxia/view';
import { Chart, ChartLegend, ChartReadout, type ChartLegendPlacement, type ChartCategoryField, type ChartNumberField, type ChartRecord, type ChartReference, type ChartRow, type ChartSeries, type ChartSize, type ChartSummarize } from '../Chart/Chart';
import { colorOf, errorOf, keysOf, withError, numberOf, numberIn, referenceEnds, scaleFormat, referenceTop, roleOf, seriesFacts, seriesOf, textOf, type ChartColor, type ChartNaming } from '../data';
import { pressed, pressedIndex, pressedKey, scrubbing } from '../internal/gesture';
import { between, box, closed, domain, dot, indexAt, nearestAt, niceTicks, reach, runs, scaleY, thin, traced, type Point } from '../internal/geometry';
import type { ChartCurve } from '../data';
import { resolveReferences, resolveSpans, resolveTrends, ReferenceLabels, ReferenceReading, referencePath, SpanLabels, spanPaths, trendPath, useReferences, zonePath } from '../internal/References';
import { Ticks } from '../internal/Ticks';
import { cartesianAxis } from '../internal/Cartesian';
import { laidOutOnce, remember } from '../internal/memo';
import { lineChartRecipe as r } from './LineChart.recipe';
import { summarize as summarizeFacts } from '../summary';

export type { ChartCurve } from '../data';
export type LineChartLabels = 'fit' | 'ends' | 'none';

export type LineChartYScale = 'linear' | 'log';

/** `Row` is the app's own record type, so `x`, `y` and `keyField` name its fields and a typo fails to compile. */
export type LineChartProps<Row extends ChartRecord<Row> = ChartRow> = ChartNaming & {
  /** The rows, one per point in time, oldest first. */
  rows: readonly Row[];
  /** The field that names each point: "month". */
  x: ChartCategoryField<Row>;
  /** The field that holds the number, or up to five series drawn as separate lines. A row without a number is a gap. */
  y: ChartNumberField<Row> | readonly ChartSeries<Row>[];
  /** The field that identifies a row across updates and in `value`. By default `x`. */
  keyField?: ChartCategoryField<Row>;
  /** The colour of a single `y` field; a series list gives each series its own. @default 1 */
  color?: ChartColor;
  description?: string;
  /** Turns a number into the text shown and read. By default the number as the page's language writes it, grouped (`Intl.NumberFormat`). */
  formatValue?: (value: number) => string;
  /** Turns a number on the scale into words. By default `formatValue` when given, else the number, compact once the values reach ten thousand ("40K"); build one with `numberFormat` from `@liulidesign/charts/format`. */
  formatScale?: (value: number) => string;
  /** Writes the summary a screen reader hears from the chart's facts. By default, sentences in the page's language (`@liulidesign/charts/summary`). */
  summarize?: ChartSummarize;
  /** How the line goes between points: `smooth` rounds it without passing above or below them; `step` holds each value level across its point and changes halfway to the next. @default 'straight' */
  curve?: ChartCurve;
  /** Fills under each line and measures it from zero. @default false */
  hasArea?: boolean;
  /** Shades the range between two fields behind the lines: a day's low and high, a forecast's margin. Each row reads it as `label low–high`. */
  band?: LineChartBand<Row>;
  /** `stacked` lays each series on the ones before it, as filled bands whose top line is the running total; the values read stay each series' own. @default 'overlaid' */
  layout?: LineChartLayout;
  /**
   * Marks each line's latest value with a dot. By default only with the end label, which the dot
   * ties to its line; a lone dot at rest reads as a chosen point. @default hasEndLabel
   */
  hasEndDot?: boolean;
  /**
   * Shows the scale: round numbers at the start edge, each with a hairline across the plot. The
   * range reaches just past the data, so the plot is filled. By default on, except at the `xs` size.
   */
  hasScale?: boolean;
  /** `log` spaces powers of ten evenly, for values that span several of them; values at or below zero leave a gap. A stacked layout stays linear. @default 'linear' */
  yScale?: LineChartYScale;
  /** Writes the latest value at the end of the line. One series only. @default false */
  hasEndLabel?: boolean;
  /**
   * Category labels under the plot: `fit` writes as many as fit side by side, each under its
   * point; `ends` the first and last. By default `fit`, except at the `xs` size.
   */
  xLabels?: LineChartLabels;
  /**
   * A numeric field, a time in milliseconds or a measure, that places each row along the plot by
   * its value rather than one step apart, so uneven gaps show. Rows go in its order. `x` still names them.
   */
  xValueField?: ChartNumberField<Row>;
  /** Shown when there is more than one series. @default 'bottom' */
  legendPlacement?: ChartLegendPlacement;
  /** The legend's accessible name; by default the chart's `label`. */
  legendLabel?: string;
  /** The row to mark with a rule and a dot on each line, and to read out above the plot. */
  value?: string | null;
  /**
   * Makes the plot a scrubber: a finger dragged across it, a tap, a mouse moving over it and the
   * arrow keys choose the nearest row and run this with its key; a mouse leaving runs it with `null`.
   */
  onChange?: (key: string | null) => void;
  /** Where the choice starts when the chart keeps it itself: give this instead of `value`; `onChange` still hears each choice. */
  defaultValue?: string | null;
  /** A View-local cell holding the chosen key, read and written instead of `value` with `onChange`; `onChange` still hears each choice. */
  bind?: Local<string | null>;
  /** Series fields not drawn at present. @default [] */
  hiddenSeries?: readonly string[];
  /** Makes each legend entry a button that shows or hides its series. */
  onHiddenSeriesChange?: (fields: readonly string[]) => void;
  /** The series hidden at first when the chart keeps them itself: give this instead of `hiddenSeries`; the legend entries then toggle them, and `onHiddenSeriesChange` still hears each change. */
  defaultHiddenSeries?: readonly string[];
  /**
   * Marks drawn on the plot, each named: a level across it (a target, or with `auto` a series' highest, lowest or
   * average), with `to` a zone; a place along x (`x`, a row's x value) as a line down it, with `to` a span; or
   * `{ auto: 'trend' }`, the straight line that best fits a series. The range widens to hold them. @default []
   */
  references?: readonly ChartReference[];
  /** Widens the value range downward. A line fits its data; an area starts from zero. */
  domainMin?: number;
  /** Widens the value range upward, so charts that are compared share a scale. */
  domainMax?: number;
  /** The span of rows brushed, by key from the first to the last, shaded across the plot. */
  brush?: LineChartBrush | null;
  /**
   * Makes a sideways drag across the plot brush a span of rows in place of reading them; runs on
   * release with its first and last keys, or `null` from a tap. The app narrows the rows to zoom in.
   */
  onBrushChange?: (brush: LineChartBrush | null) => void;
  /** @default 'md' */
  size?: ChartSize;
  /** @default false */
  loading?: boolean;
  error?: string;
  /** What to say when no row has a number. Defaults to "No data" in the page's language. */
  emptyLabel?: string;
  /** A second, quieter line under `emptyLabel`: what to do next. */
  emptyHint?: string;
  /** With `error`: tries again. */
  onRetry?: () => void;
  /** The words on the retry button. Defaults to "Try again" in the page's language. */
  retryLabel?: string;
  className?: string;
  /** On the chart. */
  'data-testid'?: string;
};

// The second and later lines differ by dash as well as colour, so they survive without colour.
const dashes: readonly (readonly number[])[] = [[], [6, 4], [2, 3], [9, 3, 2, 3], [4, 2]];
const strokeWidth = 2;
const dotWidth = 6;
const selectedWidth = 8;
// Half a marker: the drawing's first and last points sit this far inside the plot.
const edge = 4;
// Kept clear around a line's last point, past its dot: the latest value is what people look at first.
const endClear = dotWidth / 2 + 3;
// The plot's height at each size, until it has been measured.
const heights = { xs: 64, sm: 112, md: 176, lg: 240 } as const;
// Past this many rows a screen reader gets the summary alone; a longer list is not a reading.
const maxRead = 60;
// Error bars are drawn up to this many rows; past it they would crowd into a smear.
const maxErrorBars = 40;
// Half an error bar's cap, in points.
const capHalf = 3;

export type LineChartLayout = 'overlaid' | 'stacked';

/** A span of rows, by the keys of its first and last. */
export interface LineChartBrush {
  from: string;
  to: string;
}

export interface LineChartBand<Row = ChartRow> {
  lowField: ChartNumberField<Row>;
  highField: ChartNumberField<Row>;
  /** What the range is: "Range", "Forecast". */
  label: string;
  /** Its colour; by default the first series'. */
  color?: ChartColor;
}

/** A number over time, as a line that fits its data, or as an area measured from zero. */
export function LineChart<Row extends ChartRecord<Row>>({
  rows, x, y, keyField, label: ownLabel, title, description, formatValue: format, formatScale: givenScale, summarize, curve = 'straight', hasArea = false, band, xValueField, layout = 'overlaid',
  hasScale, yScale = 'linear', hasEndLabel = false, hasEndDot = hasEndLabel, xLabels, legendPlacement = 'bottom', legendLabel, value, onChange, defaultValue, bind, hiddenSeries: givenHidden, onHiddenSeriesChange: onHiddenChange, defaultHiddenSeries,
  references: given = [], color, domainMin, domainMax, brush, onBrushChange, size = 'md', loading = false, error, emptyLabel, emptyHint, onRetry, retryLabel, className, 'data-testid': testId,
}: LineChartProps<Row>) {
  const label = (ownLabel ?? title) as string;
  // Without `value`, a `defaultValue` makes the choice the chart's own.
  const own = useLocal<string | null>(defaultValue ?? null);
  const isOwn = value === undefined && defaultValue !== undefined;
  const selectedKey = bind ? bind.value : isOwn ? own.value : value;
  const onSelect = bind ? (key: string | null) => { bind.set(key); onChange?.(key); } : isOwn ? (key: string | null) => { own.set(key); onChange?.(key); } : onChange;
  const ownHidden = useLocal<readonly string[]>(defaultHiddenSeries ?? []);
  const isOwnHidden = givenHidden === undefined && defaultHiddenSeries !== undefined;
  const hiddenSeries = isOwnHidden ? ownHidden.value : givenHidden ?? [];
  const onHiddenSeriesChange = isOwnHidden ? (fields: readonly string[]) => { ownHidden.set(fields); onHiddenChange?.(fields); } : onHiddenChange;
  // Only the fields named are read, and each of those holds a datum.
  const data = rows as readonly ChartRow[];
  // Without the app's own, values are written as the page's language writes numbers.
  const { language } = useView().env;
  const formatValue = format ?? numberIn(language);
  const ySeries = typeof y === 'string' && color !== undefined ? [{ field: y, label: '', color }] : y;
  const all = seriesOf(ySeries).map((series, index) => ({ ...series, color: colorOf(index, series.color), dash: dashes[index % dashes.length] }));
  const shown = all.filter(series => !hiddenSeries.includes(series.field));
  const references = resolveReferences(given, data, shown);
  const facts = shown.flatMap(series => seriesFacts(data, x, series, formatValue) ?? []);
  const isStacked = layout === 'stacked' && shown.length > 1;
  // Each row's place across the plot by its `xValueField`; placed rows are drawn as they are, not thinned.
  const places = (() => {
    if (!xValueField || data.length < 2) return undefined;
    const at = data.map(row => numberOf(row, xValueField));
    const [first, last] = [at[0], at[at.length - 1]];
    if (!at.every(Number.isFinite) || !(last > first)) return undefined;
    return at.map(value => (value - first) / (last - first));
  })();
  const thinned = (values: readonly number[]) => (places ? values : thin(values));
  // Each row's place across the drawing, 0 to 1; one row sits in the middle.
  const xAt = (index: number) => (places ? places[index] : data.length > 1 ? index / (data.length - 1) : 0.5);
  const spans = resolveSpans(given, data, x);
  // Stacked, each series is drawn at the running total, a gap counting as nothing.
  const columns = shown.map(series => data.map(row => numberOf(row, series.field)));
  const isLog = yScale === 'log' && !isStacked;
  // A straight trend reads only against a linear scale and a series' own values.
  const trends = isLog || isStacked ? [] : resolveTrends(given, data, shown, xAt, formatValue);
  // On a log scale every value is drawn at its power of ten; the drawing's own scale stays linear.
  const place = (value: number) => (isLog ? (value > 0 ? Math.log10(value) : NaN) : value);
  const totals = isStacked
    ? columns.map((_, index) => data.map((__, row) => columns.slice(0, index + 1).reduce((sum, column) => sum + (Number.isFinite(column[row]) ? column[row] : 0), 0)))
    : columns;
  const drawnColumns = isLog ? totals.map(column => column.map(place)) : totals;
  const isArea = hasArea || isStacked;
  // A band is drawn only where both its ends are known.
  const bandColumns = band ? (() => {
    const [low, high] = [band.lowField, band.highField].map(field => data.map(row => numberOf(row, field)));
    const known = (index: number) => Number.isFinite(low[index]) && Number.isFinite(high[index]);
    return [low, high].map(column => column.map((value, index) => (known(index) ? place(value) : NaN)));
  })() : [];
  const isScaled = hasScale ?? size !== 'xs';
  // Error bars are drawn on lines read on their own, never on a stack's running totals.
  const hasErrors = !isStacked && data.length <= maxErrorBars && shown.some(series => series.lowField && series.highField);
  const errors = hasErrors ? shown.flatMap(series => data.flatMap(row => errorOf(row, series) ?? [])) : [];
  const bounds = [domainMin, domainMax].map(each => (each === undefined ? undefined : place(each)));
  const fitted = domain([...drawnColumns.flat(), ...bandColumns.flat(), ...errors.map(place), ...references.flatMap(referenceEnds).map(place), ...trends.flatMap(each => [each.start, each.end])], isArea && !isLog, bounds[0], bounds[1]);
  // With the scale written out, the plot's lines sit on round numbers: fewer of them in a short plot. On a log scale, powers of ten.
  const scaled = !isScaled || !facts.length ? undefined : isLog ? (() => {
    const axis = cartesianAxis([10 ** fitted[0], 10 ** fitted[1]], 0, { kind: 'log', pad: 0 });
    return { ticks: axis.ticks, range: [Math.log10(axis.range[0]), Math.log10(axis.range[1])] as const };
  })() : niceTicks(fitted, size === 'sm' ? 2 : 4);
  const range = scaled?.range ?? fitted;
  const latest = shown.length === 1 && hasEndLabel ? facts[0]?.last : undefined;
  const labels = data.length > 1 ? xLabels ?? (size === 'xs' ? 'none' : 'fit') : 'none';
  // The scale from the top down. A label that says what the end figure says, on the same line, is left to the end figure.
  const formatScale = scaleFormat(language, scaled?.ticks ?? [], givenScale, format);
  const scale = scaled && [...scaled.ticks].reverse().map(value => ({ value: place(value), text: formatScale(value) === latest?.text ? '' : formatScale(value) }));
  // A label's place: the value's height on the drawing's own scale, as a share of a box as tall as
  // the plot. The box moves on the lines' timing, so a label stays level with what it names.
  const level = (value: number): { translate: readonly [number, `${number}%`] } => ({ translate: [0, `${(scaleY(value, range) / box) * 100}%`] });
  const rungs = (mark: (tick: { value: number; text: string }) => Child) => scale && (
    <view className={r.track.base}>
      {/* Keyed by value: a tick that stays when the range changes moves to its new place. */}
      {scale.map(tick => <view key={`tick-${tick.value}`} className={cx(r.mover.base, r.mover.tick)} style={level(tick.value)}><view className={r.tick.base}>{mark(tick)}</view></view>)}
    </view>
  );
  const keys = keysOf(data, keyField ?? x);
  const chosen = selectedKey == null ? -1 : keys.indexOf(selectedKey);
  const picked = chosen >= 0 ? data[chosen] : undefined;

  // The lines depend on the data and the encoding, never on the theme or the chosen row, so a scrub redraws only the marker.
  const paths = remember(data, 'lines', JSON.stringify([shown.map(series => [series.field, series.color, series.dash]), range, isLog, curve, isArea, isStacked, hasEndDot, xValueField, band && [band.lowField, band.highField, band.color ?? all[0]?.color]]), () => {
    const paths: VectorPath[] = [];
    const trace = (points: readonly Point[]) => traced(points, curve);
    const round = { fill: 'none', strokeLinecap: 'round', strokeLinejoin: 'round', vectorEffect: 'non-scaling-stroke' } as const;
    if (band) {
      const [lows, highs] = bandColumns.map(column => runs(thinned(column), range, places));
      const d = highs.map((top, index) => (top.length > 1 ? between(top, lows[index], curve) : '')).join('');
      if (d) paths.push({ key: 'band-area', d, fill: `${roleOf(band.color ?? all[0]?.color ?? 1)}/16` });
    }
    shown.forEach((series, index) => {
      const stroke = roleOf(series.color);
      const lines = runs(thinned(drawnColumns[index]), range, places);
      const joined = lines.filter(points => points.length > 1);
      // A stacked band lies between this total and the one under it, a shade firmer so neighbours part.
      const floor = index > 0 && isStacked ? runs(thinned(drawnColumns[index - 1]), range, places)[0] : undefined;
      if (isArea && joined.length) paths.push({
        key: `${series.field}-area`,
        d: floor ? joined.map(points => between(points, floor, curve)).join('') : joined.map(points => closed(trace(points), points, scaleY(isLog ? range[0] : 0, range))).join(''),
        fill: `${stroke}/${isStacked ? 24 : 16}`,
      });
      if (joined.length) paths.push({
        key: `${series.field}-line`, d: joined.map(trace).join(''), stroke, strokeWidth, ...round,
        ...(series.dash.length ? { strokeDasharray: series.dash, strokeLinecap: 'butt' } : {}),
      });
      const alone = lines.filter(points => points.length === 1);
      if (alone.length) paths.push({ key: `${series.field}-alone`, d: alone.map(points => dot(points[0])).join(''), stroke, strokeWidth: strokeWidth * 2, ...round });
      const latest = lines[lines.length - 1];
      if (hasEndDot && latest) paths.push({ key: `${series.field}-end`, d: dot(latest[latest.length - 1]), stroke, strokeWidth: dotWidth, ...round });
    });
    return paths;
  });

  // The chosen row: a rule down the plot and a dot on each line.
  const marker: VectorPath[] = [];
  if (picked) {
    // One row sits in the middle, where its point is drawn.
    const at = places ? places[chosen] * box : data.length > 1 ? (chosen / (data.length - 1)) * box : box / 2;
    const round = { fill: 'none', strokeLinecap: 'round', vectorEffect: 'non-scaling-stroke' } as const;
    // Keyed by the row: another row is a new marker, drawn at once; new data under the same row moves it with the lines.
    marker.push({ key: `rule-${chosen}`, d: `M${at} 0V${box}`, stroke: 'text/20', strokeWidth: 1, fill: 'none', vectorEffect: 'non-scaling-stroke' });
    shown.forEach((series, index) => {
      const value = numberOf(picked, series.field);
      if (Number.isFinite(value)) marker.push({ key: `${series.field}-${chosen}`, d: dot([at, scaleY(drawnColumns[index][chosen], range)]), stroke: roleOf(series.color), strokeWidth: selectedWidth, ...round });
    });
  }

  // A drawing is cut at its viewBox, so the viewBox reaches half a marker past the data on each
  // side that has one: a dot on the first, last, highest or lowest value is whole.
  const plot = useElement();
  const frame = reach(plot.box?.width ?? 300, plot.box?.height ?? heights[size], edge, isArea ? 0 : edge);
  const foot = isArea ? 0 : edge;
  const height = (value: number) => edge + (scaleY(value, range) / box) * ((plot.box?.height ?? 0) - edge - foot);
  // What a reference label keeps clear of: each line's last point, and the box of every segment it draws,
  // so a label never sits on the line it names, as a highest or lowest mark's would.
  const laid = plot.box;
  const across = (index: number) => (data.length > 1 ? edge + (places ? places[index] : index / (data.length - 1)) * (laid!.width - edge * 2) : laid!.width / 2);
  const taken = laid ? drawnColumns.flatMap(column => {
    const last = column.reduce((found, value, index) => (Number.isFinite(value) ? index : found), -1);
    if (last < 0) return [];
    const [x, y] = [across(last), height(column[last])];
    const segments = column.flatMap((value, index) => {
      const next = column[index + 1];
      if (!Number.isFinite(value) || next === undefined || !Number.isFinite(next)) return [];
      // Cut into short pieces, each boxed, so the boxes follow a sloping segment instead of filling its whole corner.
      const [x0, x1, y0, y1] = [across(index), across(index + 1), height(value), height(next)];
      const pieces = Math.max(1, Math.ceil(Math.max(x1 - x0, Math.abs(y1 - y0)) / 4));
      return Array.from({ length: pieces }, (_, at) => {
        const [ya, yb] = [y0 + ((y1 - y0) * at) / pieces, y0 + ((y1 - y0) * (at + 1)) / pieces];
        return { start: x0 + ((x1 - x0) * at) / pieces, end: x0 + ((x1 - x0) * (at + 1)) / pieces, top: Math.min(ya, yb), bottom: Math.max(ya, yb) };
      });
    });
    return [{ start: x - endClear, end: x + endClear, top: y - endClear, bottom: y + endClear }, ...segments];
  }) : [];
  // A trend is named where it ends, as a level is.
  const labelled = [...references, ...trends.map(each => each.level)];
  // A trend's label stands on its slope; a place's beside its line down the plot.
  const pointAt = (index: number) => (laid ? edge + xAt(index) * (laid.width - edge * 2) : 0);
  const slopes = [...references.map(() => undefined), ...trends.map(each => ({ from: [pointAt(0), height(each.start)] as const, to: [pointAt(data.length - 1), height(each.end)] as const }))];
  const refs = useReferences(labelled, formatValue, value => height(place(value)), laid, taken, { slopes, spans: spans.map(each => ({ texts: each.texts, x: pointAt(each.from) })) });
  const readings = refs.texts.map((text, index) => (index >= references.length && index < labelled.length ? { ...text, spoken: trends[index - references.length].spoken } : text));
  // A label's height as a share of the inset box the levels are drawn in.
  const levelShare = (each: (typeof labelled)[number], index: number) => {
    const at = refs.places[index]?.at;
    return at !== undefined && laid ? ((at - edge) / Math.max(1, laid.height - edge - foot)) * 100 : (scaleY(place(referenceTop(each)), range) / box) * 100;
  };
  // A whisker from each value's low to its high, capped at both ends, under the line's own colour.
  const errorBars: VectorPath[] = hasErrors ? shown.flatMap(series => {
    const cap = (capHalf * frame[2]) / Math.max(1, laid?.width ?? 300);
    const d = data.map((row, index) => {
      const error = errorOf(row, series);
      if (!error) return '';
      const at = places ? places[index] * box : data.length > 1 ? (index / (data.length - 1)) * box : box / 2;
      const [top, bottom] = [scaleY(place(error[1]), range), scaleY(place(error[0]), range)];
      return `M${at} ${top}V${bottom}M${at - cap} ${top}H${at + cap}M${at - cap} ${bottom}H${at + cap}`;
    }).join('');
    return d ? [{ key: `${series.field}-error`, d, stroke: roleOf(series.color), strokeWidth: 1.5, fill: 'none', strokeLinecap: 'round', vectorEffect: 'non-scaling-stroke' } satisfies VectorPath] : [];
  }) : [];
  const referenceLines = references.flatMap((each, index) => referenceEnds(each).map((end, at) => referencePath(at ? index + references.length : index, scaleY(place(end), range), frame[0], frame[0] + frame[2])));
  // A zone's shade lies under the lines; its edges, like a level, over them.
  const zones = [
    ...references.flatMap((each, index) => (referenceEnds(each).length > 1 ? [zonePath(index, scaleY(place(each.value), range), scaleY(place(each.to!), range), frame[0], frame[0] + frame[2])] : [])),
    ...spans.flatMap((each, index) => spanPaths(index, xAt(each.from) * box, xAt(each.to) * box, frame[1], frame[1] + frame[3])),
  ];
  const trendLines = trends.map((each, index) => trendPath(index, 0, scaleY(each.start, range), box, scaleY(each.end, range)));
  // A place's label sits at its line: the plot keeps `edge` clear at each side.
  const spanShares = spans.map(each => (laid && laid.width > 0 ? (pointAt(each.from) / laid.width) * 100 : xAt(each.from) * 100));

  // A line draws in along its length; a fill cannot follow it, so fills, and the dots that end the
  // lines, wait in their own layers and fade in as the line arrives.
  const drawn = laidOutOnce(data, `line:${label}`, plot.box !== null);
  const under = paths.filter(path => path.key?.endsWith('-area'));
  const lines = paths.filter(path => path.key?.endsWith('-line'));
  const over = [...errorBars, ...paths.filter(path => path.key?.endsWith('-alone') || path.key?.endsWith('-end'))];
  const layer = (list: VectorPath[], key: string) => list.length > 0 && (
    <view key={key} aria-hidden className={cx(r.layer.base, !drawn && lines.length > 0 && r.layer.waiting)}>
      <vector paths={list} viewBox={frame} className={cx(r.drawing.base, r.drawing.moves)} />
    </view>
  );

  const reading = (row: ChartRow) => [
    ...shown
      .filter(series => Number.isFinite(numberOf(row, series.field)))
      .map(series => withError(series.label ? `${series.label} ${formatValue(numberOf(row, series.field))}` : formatValue(numberOf(row, series.field)), row, series, formatValue)),
    ...(band && Number.isFinite(numberOf(row, band.lowField)) && Number.isFinite(numberOf(row, band.highField))
      ? [`${band.label} ${formatValue(numberOf(row, band.lowField))}–${formatValue(numberOf(row, band.highField))}`] : []),
  ].join(', ');

  const named = (row: ChartRow) => (reading(row) === '' ? textOf(row, x) : `${textOf(row, x)}: ${reading(row)}`);
  // With nothing chosen the scrubber rests on the latest row, which is what the line's end shows.
  const rest = chosen >= 0 ? chosen : data.length - 1;
  // One row has nowhere to scrub to; the readout still names it.
  const scrub = onSelect && facts.length > 0 && data.length > 1 ? (event: PointerInputEvent) => {
    const { phase } = event;
    if (phase === 'leave') return chosen >= 0 ? onSelect(null) : undefined;
    const current = chosen >= 0 ? keys[chosen] : null;
    if (phase === 'down') pressed(event, -1, current);
    // The page took the press for a scroll: what it chose on the way is put back.
    if (phase === 'cancel') return pressedKey() === current ? undefined : onSelect(pressedKey());
    // A finger chooses once it moves sideways or lifts, never as it lands.
    if ((phase === 'down' && event.pointer === 'touch') || (phase === 'move' && !scrubbing(event))) return undefined;
    const index = places ? nearestAt(event.x, event.width, places, edge) : indexAt(event.x, event.width, data.length, 'points', edge);
    return index === chosen ? undefined : onSelect(keys[index]);
  } : undefined;
  // The span being dragged, by row, until release hands it to the app.
  const brushing = useLocal<readonly [number, number] | null>(null);
  const indexOf = (event: PointerInputEvent) => (places ? nearestAt(event.x, event.width, places, edge) : indexAt(event.x, event.width, data.length, 'points', edge));
  const brushPointer = onBrushChange && data.length > 1 ? (event: PointerInputEvent) => {
    const { phase } = event;
    if (phase === 'down') return pressed(event, indexOf(event), null);
    if (phase === 'cancel' || phase === 'leave') return brushing.value && brushing.set(null);
    if (phase === 'move') return scrubbing(event) ? brushing.set([pressedIndex(), indexOf(event)]) : undefined;
    if (phase !== 'up') return undefined;
    // The span ends where the pointer lifts.
    const span = brushing.value && [brushing.value[0], indexOf(event)];
    brushing.set(null);
    // A drag that ends where it began is a tap: it clears the brush.
    if (!span || span[0] === span[1]) return onBrushChange(null);
    const [first, last] = [Math.min(...span), Math.max(...span)];
    return onBrushChange({ from: keys[first], to: keys[last] });
  } : undefined;
  const brushed = brushing.value ?? (brush ? [keys.indexOf(brush.from), keys.indexOf(brush.to)] as const : null);
  const brushPath: VectorPath[] = brushed && brushed[0] >= 0 && brushed[1] >= 0 ? (() => {
    const at = (index: number) => (places ? places[index] * box : (index / (data.length - 1)) * box);
    const [a, b] = [at(Math.min(...brushed)), at(Math.max(...brushed))];
    return [{ key: 'brush', d: `M${a} ${frame[1]}H${b}V${frame[1] + frame[3]}H${a}Z`, fill: 'accent/12', stroke: 'accent', strokeWidth: 1, vectorEffect: 'non-scaling-stroke' }];
  })() : [];
  const step = ({ direction }: AdjustEvent) => {
    const index = direction === 'increment' ? Math.min(data.length - 1, rest + 1) : Math.max(0, rest - 1);
    return index === chosen ? undefined : onSelect?.(keys[index]);
  };

  const ends = (className: string) => (
    <view className={className}>
      <text className={r.label.base}>{textOf(data[0], x)}</text>
      <text className={r.label.base}>{textOf(data[data.length - 1], x)}</text>
    </view>
  );

  return (
    <Chart
      label={label}
      title={title}
      description={description}
      summary={(summarize ?? summarizeFacts)({ kind: 'line', count: data.length, series: facts })}
      size={size}
      loading={loading}
      plotShape="line"
      error={error}
      onRetry={onRetry}
      retryLabel={retryLabel}
      emptyHint={emptyHint}
      empty={!facts.length}
      emptyLabel={emptyLabel}
      className={className}
      data-testid={testId}
      // A chart that can be scrubbed keeps the readout's line, so choosing a row moves nothing.
      readout={(picked || scrub) && (
        <ChartReadout
          label={picked && textOf(picked, x)}
          values={picked && shown.filter(series => Number.isFinite(numberOf(picked, series.field))).map(series => ({
            text: withError(formatValue(numberOf(picked, series.field)), picked, series, formatValue), ...(shown.length > 1 ? { label: series.label, color: series.color } : {}),
          }))}
        />
      )}
      legendPlacement={legendPlacement}
      legend={all.length > 1 && (
        <ChartLegend
          label={legendLabel ?? label}
          mark="line"
          items={all.map(series => ({ key: series.field, label: series.label, color: series.color, dash: series.dash, hidden: hiddenSeries.includes(series.field) }))}
          pressedState="shown"
          onItemClick={onHiddenSeriesChange && (field => onHiddenSeriesChange(hiddenSeries.includes(field) ? hiddenSeries.filter(each => each !== field) : [...hiddenSeries, field]))}
          data-testid={testId === undefined ? undefined : `${testId}-legend`}
        />
      )}
      axis={labels !== 'none' ? (
        <view className={r.labels.base}>
          {/* The plot is narrower than the chart by the scale and the end figure; the same text, unseen, insets these labels as much. */}
          {scale && <view className={cx(r.scale.base, r.ghost.base)}>{scale.map((tick, index) => <text key={String(index)} className={r.scaleLabel.base}>{tick.text}</text>)}</view>}
          {labels === 'fit' ? <Ticks texts={data.map(row => textOf(row, x))} layout="points" inset={edge} places={places}>{ends(r.labels.cover)}</Ticks> : ends(r.labels.ends)}
          {latest && <view className={cx(r.end.base, r.ghost.base)}><text className={r.endLabel.base}>{latest.text}</text></view>}
        </view>
      ) : undefined}
    >
      <view className={r.frame.base}>
        {scale && (
          <view aria-hidden className={cx(r.scale.base, r.inset.base, !isArea && r.inset.open)}>
            {/* The labels, unseen, give the column its width: the moving ones are out of the flow. */}
            <view className={r.ghost.base}>{scale.map(tick => <text key={`tick-${tick.value}`} className={r.scaleLabel.base}>{tick.text}</text>)}</view>
            {rungs(tick => <text className={cx(r.scaleLabel.base, r.scaleLabel.level)}>{tick.text}</text>)}
          </view>
        )}
        <view ref={plot} className={r.plot.base}>
          {scale
            // A hairline on each tick; the one the values stand on is firmer.
            ? <view aria-hidden className={cx(r.grid.base, r.inset.base, !isArea && r.inset.open)}>{rungs(tick => <view className={tick.value === range[0] ? r.rule.foot : r.rule.line} />)}</view>
            : <view aria-hidden className={cx(r.rule.bottom, !isArea && r.rule.open)} />}
          {brushPath.length > 0 && <vector aria-hidden paths={brushPath} viewBox={frame} className={cx(r.drawing.base, r.drawing.over)} />}
          {zones.length > 0 && <vector aria-hidden paths={zones} viewBox={frame} className={cx(r.drawing.base, r.drawing.moves, r.drawing.over)} />}
          {referenceLines.length > 0 && <vector aria-hidden paths={referenceLines} viewBox={frame} className={cx(r.drawing.base, r.drawing.moves, r.drawing.over)} />}
          {trendLines.length > 0 && <vector aria-hidden paths={trendLines} viewBox={frame} className={cx(r.drawing.base, r.drawing.moves, r.drawing.over)} />}
          {layer(under, 'under')}
          {lines.length > 0 && <vector aria-hidden paths={drawIn(lines, drawn)} viewBox={frame} className={cx(r.drawing.base, r.drawing.moves)} />}
          {layer(over, 'over')}
          {marker.length > 0 && <vector aria-hidden paths={marker} viewBox={frame} className={cx(r.drawing.base, r.drawing.moves, r.drawing.over)} />}
          {refs.ghost}
          <ReferenceLabels texts={refs.texts} places={refs.places} shares={labelled.map(levelShare)} frame={cx(r.grid.base, r.inset.base, !isArea && r.inset.open)} />
          <SpanLabels texts={refs.texts.slice(labelled.length)} places={refs.places.slice(labelled.length)} shares={spanShares} />
          {/* Over the marks: it hears the pointer, and is the stop the arrow keys and a screen reader step. */}
          {brushPointer && !scrub && <view onPointer={brushPointer} pointerAxis="x" aria-hidden data-testid={testId === undefined ? undefined : `${testId}-plot`} className={r.scrubber.base} />}
          {scrub && (
            <view
              onPointer={brushPointer ?? scrub}
              onAdjust={step}
              pointerAxis="x"
              aria-label={label}
              aria-valuenow={rest}
              aria-valuemin={0}
              aria-valuemax={data.length - 1}
              aria-valuetext={named(data[rest])}
              data-testid={testId === undefined ? undefined : `${testId}-plot`}
              className={r.scrubber.base}
            />
          )}
          {data.length <= maxRead && (
            <view role="list" aria-label={label} className={r.reading.base}>
              {data.map((row, index) => reading(row) !== '' && <text key={keys[index]} role="listitem">{named(row)}</text>)}
            </view>
          )}
          <ReferenceReading texts={readings} />
        </view>
        {latest && (
          // It arrives with the dot that ends the line, and moves with it.
          <view aria-hidden className={cx(r.end.base, r.end.arrives, r.inset.base, !isArea && r.inset.open, !drawn && lines.length > 0 && r.layer.waiting)}>
            <view className={cx(r.mover.base, r.mover.end)} style={level(place(latest.value))}>
              <view className={r.endAnchor.base}><text className={cx(r.endLabel.base, r.endLabel.level)}>{latest.text}</text></view>
            </view>
          </view>
        )}
      </view>
    </Chart>
  );
}

/**
 * Before the first layout a solid line is hidden along its length, after it whole, so
 * `transition-[d]` draws it in. A dashed line has its own dashes and appears whole.
 */
function drawIn(paths: readonly VectorPath[], drawn: boolean): VectorPath[] {
  return paths.map(path => (path.strokeDasharray ? path : {
    ...path, pathLength: 1, strokeDasharray: [1], strokeDashoffset: drawn ? 0 : 1, ...(drawn ? {} : { strokeLinecap: 'butt' as const }),
  }));
}
