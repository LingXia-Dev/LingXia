import { cx, useElement, useLocal, useView, type AdjustEvent, type PointerInputEvent, type VectorPath, type Local, type ColorRole } from '@lingxia/view';
import { Chart, ChartLegend, ChartReadout, type ChartLegendPlacement, type ChartCategoryField, type ChartNumberField, type ChartRecord, type ChartReference, type ChartRow, type ChartSeries, type ChartSize, type ChartSummarize } from '../Chart/Chart';
import { colorOf, errorOf, keysOf, withError, numberOf, numberIn, referenceEnds, scaleFormat, referenceTop, roleOf, seriesFacts, seriesOf, textOf, type ChartColor, type ChartNaming } from '../data';
import { leftPressed, pressed, pressedIndex, pressedKey, scrubbing } from '../internal/gesture';
import { box, indexAt, knockOuts, niceTicks, roundUp } from '../internal/geometry';
import { resolveReferences, resolveSpans, resolveTrends, ReferenceLabels, ReferenceReading, referencePath, SpanLabels, spanPaths, trendPath, useReferences, zonePath } from '../internal/References';
import { Ticks } from '../internal/Ticks';
import { laidOutOnce, remember } from '../internal/memo';
import { BarsAndLines } from '../internal/BarsAndLines';
import { barChartRecipe as r } from './BarChart.recipe';
import { summarize as summarizeFacts } from '../summary';
import { useBoxes } from '@liulidesign/core/internal/boxes';

export type BarChartLabels = 'fit' | 'all' | 'ends' | 'none';
export type BarChartValueLabels = 'auto' | 'always' | 'none';
export type BarChartLayout = 'grouped' | 'stacked';
/** A bar's own colour: a series colour, or what its value means. */
export type BarChartTone = ChartColor | 'positive' | 'negative' | 'neutral';

const toneRoles = { positive: 'success-mark', negative: 'danger-mark', neutral: 'line' } as const;
const toneRole = (tone: BarChartTone): ColorRole => (typeof tone === 'number' ? roleOf(tone) : toneRoles[tone]);
export type BarChartOrientation = 'vertical' | 'horizontal';

/** `Row` is the app's own record type, so `x`, `y` and `keyField` name its fields and a typo fails to compile. */
export type BarChartProps<Row extends ChartRecord<Row> = ChartRow> = ChartNaming & {
  /** The rows, one per category, in the order drawn. */
  rows: readonly Row[];
  /** The field that names each category: "month". */
  x: ChartCategoryField<Row>;
  /** The field that holds the number, or several series to draw side by side in each category. */
  y: ChartNumberField<Row> | readonly ChartSeries<Row>[];
  /** The field that identifies a row across updates and in `value`. By default `x`. */
  keyField?: ChartCategoryField<Row>;
  /** The colour of a single `y` field; a series list gives each series its own. @default 1 */
  color?: ChartColor;
  description?: string;
  /** Turns a number into the text shown and read: units, separators, the locale. By default the number as the page's language writes it, grouped (`Intl.NumberFormat`). */
  formatValue?: (value: number) => string;
  /** Turns a number on the scale into words. By default `formatValue` when given, else the number, compact once the values reach ten thousand ("40K"); build one with `numberFormat` from `@liulidesign/charts/format`. */
  formatScale?: (value: number) => string;
  /** Writes the summary a screen reader hears from the chart's facts. By default, sentences in the page's language (`@liulidesign/charts/summary`). */
  summarize?: ChartSummarize;
  /**
   * Category labels under the bars: `fit` writes as many as fit side by side, each under its
   * bar; `all` every one, cut short where it is too long; `ends` the first and last. @default 'fit'
   */
  xLabels?: BarChartLabels;
  /**
   * How the chart shows its scale. `auto` writes each value over its bar up to eight bars of one
   * series, and otherwise the top of the scale, a round number, above the plot; `always` writes
   * every value of one series; `none` shows neither. @default 'auto'
   */
  valueLabels?: BarChartValueLabels;
  /** Shown when there is more than one series. @default 'bottom' */
  legendPlacement?: ChartLegendPlacement;
  /** The legend's accessible name; by default the chart's `label`. */
  legendLabel?: string;
  /** The chosen row's key; its bars keep their colour and the rest step back. */
  value?: string | null;
  /**
   * Makes each category a button, up to 36 of them; runs with its key, or `null` when the chosen
   * one is pressed again. A drag across the bars chooses each it passes.
   */
  onChange?: (key: string | null) => void;
  /** Where the choice starts when the chart keeps it itself: give this instead of `value`; `onChange` still hears each choice. */
  defaultValue?: string | null;
  /** A View-local cell holding the chosen key, read and written instead of `value` with `onChange`; `onChange` still hears each choice. */
  bind?: Local<string | null>;
  /**
   * Colours each bar by its row: `positive` and `negative` for a gain and a loss, `neutral` to step
   * one back, or a series colour to pick one out. Undefined keeps the series colour. One series
   * only; say the meaning in the label or the values too, as a colour alone is not read.
   */
  toneOf?: (row: Row, index: number) => BarChartTone | undefined;
  /** `stacked` piles a category's series into one bar, each on the one before, so the bar is their total; the scale reaches the largest. @default 'grouped' */
  layout?: BarChartLayout;
  /**
   * `horizontal` lays each category on its own line, its name and value over a bar that runs from
   * the start: for long names and ranked lists. It draws no scale, axis labels or references. @default 'vertical'
   */
  orientation?: BarChartOrientation;
  /** Series fields not drawn at present. @default [] */
  hiddenSeries?: readonly string[];
  /** Makes each legend entry a button that shows or hides its series. */
  onHiddenSeriesChange?: (fields: readonly string[]) => void;
  /** The series hidden at first when the chart keeps them itself: give this instead of `hiddenSeries`; the legend entries then toggle them, and `onHiddenSeriesChange` still hears each change. */
  defaultHiddenSeries?: readonly string[];
  /**
   * Marks drawn on the plot, each named: a level across it (a target, or with `auto` a series' highest, lowest or
   * average), with `to` a zone; a place along x (`x`, a row's x value) as a line down its bar, with `to` a span of bars; standing bars only; or
   * `{ auto: 'trend' }`, the straight line that best fits a series. The range widens to hold them. @default []
   */
  references?: readonly ChartReference[];
  /** Widens the value range downward; zero is always in range. */
  domainMin?: number;
  /** Widens the value range upward, so charts that are compared share a scale. */
  domainMax?: number;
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
  /** On the chart; a bar's button is `<id>-<key>`. With `lines`, the plot is `<id>-plot` and a category's reading `<id>-category-<key>`. */
  'data-testid'?: string;
} & BarChartLines<Row>;

export type BarChartLinesScale = 'own' | 'shared';

/** Lines over standing, side-by-side bars: a rate or a second measure on its own scale at the end, or a target on the bars'. */
export type BarChartLines<Row extends ChartRecord<Row> = ChartRow> =
  | {
      lines?: undefined;
      linesScale?: never;
      barsLabel?: never;
      linesLabel?: never;
      formatLines?: never;
    }
  | {
      /** Lines over the bars: a field, or up to two series. The bars then take up to three series, standing and side by side. */
      lines: ChartNumberField<Row> | readonly ChartSeries<Row>[];
      /** Whether the lines read against their own scale at the end, or the bars' one, as a target does. @default 'own' */
      linesScale?: BarChartLinesScale;
      /** With `lines`, what the bars measure, over their scale at the start: "Orders". */
      barsLabel?: string;
      /** With `lines`, what the lines measure, over their scale at the end: "Conversion". */
      linesLabel?: string;
      /** Turns a line's number into words: a rate as a percent, say. By default the number as the page's language writes it. */
      formatLines?: (value: number) => string;
      orientation?: 'vertical';
      layout?: 'grouped';
      toneOf?: never;
      xLabels?: never;
      valueLabels?: never;
      formatScale?: never;
    };

// Past this many categories a bar is too narrow to press; selection then comes from outside.
const maxPressable = 36;
const maxLabelled = 7;
const denseFrom = 16;
const maxValued = 8;
// The least space between two figures, and the figures' line before one is measured.
const figureGap = 4;
const figureLine = 20;
// A line's gap is this much wider than the figure on each side.
const knockOutPad = 2;
// The part of a category's width its bars' outlines take, and the gap between two bars of a group,
// as parts of the slot. The stroke that rounds a bar adds its width on each side.
const share = { solo: 0.5, group: 0.62, gap: 0.1 };
// The corner radius in points; narrow bars get a smaller one.
const radius = { regular: 3, dense: 1 };

interface BarPaths { full: VectorPath[]; dimmed: VectorPath[] }

// The clear space between two pieces of a stacked bar, in points.
const seamGap = 2;
/** A category's stacked reach: the sum of its positive values above zero and of its negative ones below. */
function piled(row: ChartRow, series: readonly { field: string }[]): [number, number] {
  let [up, down] = [0, 0];
  for (const each of series) {
    const value = numberOf(row, each.field);
    if (!Number.isFinite(value)) continue;
    if (value > 0) up += value;
    else down += value;
  }
  return [up, down];
}

const at = (value: number) => String(Math.round(value * 100) / 100);

// A horizontal bar's thickness in points, and the gap between the bars of a group.
const thickness = { xs: 6, sm: 8, md: 12, lg: 14 } satisfies Record<ChartSize, number>;
const groupGap = 2;

/**
 * A bar lying from `from` to `to` in points, rounded at its free end only; the base stays square, on
 * zero or against the piece before it. Every bar has the same commands, so a change of value or of
 * side morphs under `transition-[d]`.
 */
function lying(from: number, to: number, top: number, bottom: number, corner: number): string {
  const sign = to >= from ? 1 : -1;
  const c = Math.min(corner, Math.abs(to - from), (bottom - top) / 2);
  const sweep = sign > 0 ? 1 : 0;
  return `M${at(from)} ${at(top)}H${at(to - sign * c)}A${at(c)} ${at(c)} 0 0 ${sweep} ${at(to)} ${at(top + c)}V${at(bottom - c)}A${at(c)} ${at(c)} 0 0 ${sweep} ${at(to - sign * c)} ${at(bottom)}H${at(from)}Z`;
}

/**
 * One category's bars in points along its line, from zero: grouped, each series takes its own band
 * down the line; stacked, the pieces follow one another, a seam clear between them, and only the end
 * of the pile is rounded. Chosen elsewhere, the bars step back to a faint fill.
 */
function lyingPaths(
  row: ChartRow, series: readonly { field: string; color: ChartColor }[], high: number, depth: number, corner: number, grown: boolean,
  isStacked: boolean, barTall: number, wide: number, isDimmed: boolean, tone?: ColorRole,
): VectorPath[] {
  const span = high + depth > 0 ? high + depth : 1;
  const along = (value: number) => ((depth + value) / span) * wide;
  const paths: VectorPath[] = [];
  const add = (field: string, color: ChartColor, d: string) => paths.push({ key: field, d, fill: `${tone ?? roleOf(color)}/${isDimmed ? 30 : 85}` });
  if (isStacked) {
    const tops = piled(row, series);
    const bases = [0, 0];
    for (const each of series) {
      const value = numberOf(row, each.field);
      if (!Number.isFinite(value) || value === 0) continue;
      const side = value > 0 ? 0 : 1;
      const from = bases[side];
      const to = from + value;
      bases[side] = to;
      const [a, b] = grown ? [from, to] : [0, 0];
      const sign = value > 0 ? 1 : -1;
      const isEnd = to === tops[side];
      let [x0, x1] = [along(a) + (a === 0 ? 0 : sign * seamGap / 2), along(b) - (isEnd ? 0 : sign * seamGap / 2)];
      if (sign * (x1 - x0) < 0) x0 = x1 = (x0 + x1) / 2;
      add(each.field, each.color, lying(x0, x1, 0, barTall, isEnd ? corner : 0));
    }
    return paths;
  }
  series.forEach((each, index) => {
    const value = numberOf(row, each.field);
    if (!Number.isFinite(value) || value === 0) return;
    const top = index * (barTall + groupGap);
    add(each.field, each.color, lying(along(0), along(grown ? value : 0), top, top + barTall, corner));
  });
  return paths;
}

/**
 * Every bar of a series as one outline in one box that runs from the top of the scale down to its
 * foot, so the zero line is a point in the outlines and moves with them. Each bar is left open
 * at zero: the fill closes it along the line, and a round-joined stroke of twice the radius, drawn
 * at a constant width however the box stretches, rounds the free end and stops flat at zero.
 */
function barPaths(
  rows: readonly ChartRow[], series: readonly { field: string; color: ChartColor; lowField?: string; highField?: string }[], high: number, depth: number, chosen: number, corner: number, grown: boolean,
  stack?: { pointsTall: number }, tones?: ReadonlyArray<ColorRole | undefined>,
): BarPaths {
  const out: BarPaths = { full: [], dimmed: [] };
  const errorBars: BarPaths = { full: [], dimmed: [] };
  const slot = box / rows.length;
  if (stack) return stackedPaths(rows, series, high, depth, chosen, corner, grown, slot, stack.pointsTall);
  const isSolo = series.length === 1;
  const inner = slot * (isSolo ? share.solo : share.group);
  // The gaps take at most a third of the group, so many series still leave every bar a width.
  const gap = isSolo ? 0 : Math.min(slot * share.gap, inner / 3 / (series.length - 1));
  const width = (inner - (series.length - 1) * gap) / series.length;
  const span = high + depth > 0 ? high + depth : 1;
  const level = (value: number) => at(((high - value) / span) * box);
  series.forEach((each, column) => {
    // One outline per colour: the series' own, and each tone its bars take.
    const own = roleOf(each.color);
    const outlines = new Map<ColorRole, { full: string; dimmed: string }>([[own, { full: '', dimmed: '' }]]);
    rows.forEach((row, index) => {
      const value = numberOf(row, each.field);
      if (!Number.isFinite(value) || value === 0) return;
      // Before the first layout every bar stands at zero, so the bars grow to their values.
      const reach = grown ? value : 0;
      const x0 = slot * index + (slot - inner) / 2 + column * (width + gap);
      const role = (isSolo && tones?.[index]) || own;
      if (!outlines.has(role)) outlines.set(role, { full: '', dimmed: '' });
      outlines.get(role)![chosen >= 0 && chosen !== index ? 'dimmed' : 'full'] += `M${at(x0)} ${level(0)}V${level(reach)}h${at(width)}V${level(0)}`;
    });
    outlines.forEach((d, role) => {
      for (const side of ['full', 'dimmed'] as const)
        if (d[side]) out[side].push({ key: role === own ? each.field : `${each.field}-${role}`, d: d[side], fill: role, stroke: role, strokeWidth: corner * 2, strokeLinejoin: 'round', vectorEffect: 'non-scaling-stroke' });
    });
    // A whisker over each bar from its low to its high, capped at half the bar's width; it stands once the bars have grown.
    const whiskers = { full: '', dimmed: '' };
    if (grown) rows.forEach((row, index) => {
      const error = errorOf(row, each);
      if (!error) return;
      const middle = slot * index + (slot - inner) / 2 + column * (width + gap) + width / 2;
      const cap = width / 4;
      const [top, bottom] = [level(error[1]), level(error[0])];
      whiskers[chosen >= 0 && chosen !== index ? 'dimmed' : 'full'] += `M${at(middle)} ${top}V${bottom}M${at(middle - cap)} ${top}H${at(middle + cap)}M${at(middle - cap)} ${bottom}H${at(middle + cap)}`;
    });
    for (const side of ['full', 'dimmed'] as const)
      if (whiskers[side]) errorBars[side].push({ key: `${each.field}-error`, d: whiskers[side], stroke: 'text/70', strokeWidth: 1.5, strokeLinecap: 'round', fill: 'none', vectorEffect: 'non-scaling-stroke' });
  });
  // Whiskers over every bar, so a neighbour's bar never covers one.
  out.full.push(...errorBars.full);
  out.dimmed.push(...errorBars.dimmed);
  return out;
}

/**
 * One bar per category, its series piled from zero in order: positives up, negatives down. Like a
 * bar, a piece's outline is open along its base, so the base is flat and its far end is rounded by
 * the stroke, which reaches past it by the corner. A seam draws the far end back by the corner and
 * half the gap, and the next base back by half the gap, in plot units, leaving the gap clear.
 */
function stackedPaths(
  rows: readonly ChartRow[], series: readonly { field: string; color: ChartColor }[], high: number, depth: number, chosen: number, corner: number, grown: boolean, slot: number, pointsTall: number,
): BarPaths {
  const out: BarPaths = { full: [], dimmed: [] };
  const width = slot * share.solo;
  const span = high + depth > 0 ? high + depth : 1;
  const unit = box / span;
  const points = (value: number) => (pointsTall > 0 ? (value * box) / pointsTall : 0);
  const [baseInset, endInset] = [points(seamGap / 2), points(corner + seamGap / 2)];
  const level = (value: number) => (high - value) * unit;
  const bases = rows.map(() => [0, 0]);
  const tops = rows.map(row => piled(row, series));
  series.forEach(each => {
    const d = { full: '', dimmed: '' };
    rows.forEach((row, index) => {
      const value = numberOf(row, each.field);
      if (!Number.isFinite(value) || value === 0) return;
      const side = value > 0 ? 0 : 1;
      const from = bases[index][side];
      const to = from + value;
      bases[index][side] = to;
      const [a, b] = grown ? [from, to] : [0, 0];
      // Zero and the pile's far end keep their place; a seam with another piece is drawn back.
      const atZero = a === 0;
      const atEnd = to === tops[index][side];
      const sign = value > 0 ? 1 : -1;
      let [y0, y1] = [level(a) - (atZero ? 0 : sign * baseInset), level(b) + (atEnd ? 0 : sign * endInset)];
      if (sign * (y0 - y1) < 0) y0 = y1 = (y0 + y1) / 2;
      const x0 = slot * index + (slot - width) / 2;
      d[chosen >= 0 && chosen !== index ? 'dimmed' : 'full'] += `M${at(x0)} ${at(y0)}V${at(y1)}h${at(width)}V${at(y0)}`;
    });
    const role = roleOf(each.color);
    for (const side of ['full', 'dimmed'] as const)
      if (d[side]) out[side].push({ key: each.field, d: d[side], fill: role, stroke: role, strokeWidth: corner * 2, strokeLinejoin: 'round', vectorEffect: 'non-scaling-stroke' });
  });
  return out;
}

/** Amounts by category, as bars that stand on a zero line. */
export function BarChart<Row extends ChartRecord<Row>>({
  rows, x, y, lines, linesScale, barsLabel, linesLabel, formatLines, keyField, label: ownLabel, title, description, formatValue: format, formatScale: givenScale, summarize, xLabels, valueLabels = 'auto', legendPlacement = 'bottom', legendLabel,
  value, onChange, defaultValue, bind, toneOf, layout = 'grouped', orientation = 'vertical', hiddenSeries: givenHidden, onHiddenSeriesChange: onHiddenChange, defaultHiddenSeries, references: given = [], color, domainMin, domainMax, size = 'md',
  loading = false, error, emptyLabel, emptyHint, onRetry, retryLabel, className, 'data-testid': testId,
}: BarChartProps<Row>) {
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
  const ySeries = typeof y === 'string' && color !== undefined ? [{ field: y, label: '', color }] : y;
  // Without the app's own, values are written as the page's language writes numbers.
  const { env } = useView();
  const formatValue = format ?? numberIn(env.language);
  const all = seriesOf(ySeries).map((series, index) => ({ ...series, color: colorOf(index, series.color) }));
  const shown = all.filter(series => !hiddenSeries.includes(series.field));
  const references = resolveReferences(given, data, shown);
  if (lines !== undefined) {
    return (
      <BarsAndLines
        rows={data} x={x} y={ySeries as string | readonly ChartSeries[]} lines={lines as string | readonly ChartSeries[]} linesScale={linesScale} barsLabel={barsLabel} linesLabel={linesLabel}
        keyField={keyField} label={label} title={title} description={description} formatValue={format} formatLines={formatLines} summarize={summarize}
        legendPlacement={legendPlacement} legendLabel={legendLabel} references={references} domainMin={domainMin} domainMax={domainMax}
        selectedKey={selectedKey} onSelect={onSelect} hiddenSeries={hiddenSeries} onHiddenSeriesChange={onHiddenSeriesChange}
        size={size} loading={loading} error={error} emptyLabel={emptyLabel} emptyHint={emptyHint} onRetry={onRetry} retryLabel={retryLabel} className={className} data-testid={testId}
      />
    );
  }
  const facts = shown.flatMap(series => seriesFacts(data, x, series, formatValue) ?? []);
  const isStacked = layout === 'stacked' && shown.length > 1;
  const values = isStacked ? data.flatMap(row => piled(row, shown)) : data.flatMap(row => shown.map(series => numberOf(row, series.field))).filter(Number.isFinite);
  // Error bars stand on standing bars side by side; a pile or a lying bar has none.
  const hasErrors = !isStacked && orientation === 'vertical' && shown.some(series => series.lowField && series.highField);
  const errors = hasErrors ? shown.flatMap(series => data.flatMap(row => errorOf(row, series) ?? [])) : [];
  const plot = useElement();
  const widest = useElement();
  const figureBoxes = useBoxes();
  // The smallest plot holds nothing but the marks.
  const isNone = valueLabels === 'none' || (valueLabels === 'auto' && size === 'xs');
  // Figures stand over the bars of one series only; a group has its readout instead.
  const isFigured = !isNone && !hasErrors && shown.length === 1 && (valueLabels === 'always' || data.length <= maxValued);
  const longest = isFigured ? data.map(row => numberOf(row, shown[0].field)).filter(Number.isFinite).map(formatValue).reduce((a, b) => (b.length > a.length ? b : a), '') : '';
  const [plotWidth, figureWidth] = [plot.box?.width ?? 0, widest.box?.width ?? 0];
  // Figures that would touch, as at large text, give way to the scale at the ends unless asked for.
  const isCrowded = valueLabels === 'auto' && plotWidth > 0 && figureWidth + figureGap > plotWidth / Math.max(1, data.length);
  const scale = isNone ? 'none' : isFigured && !isCrowded ? 'each' : 'ends';
  // The figures' line is as tall as a figure, so a large one still sits on its bar.
  const lane = Math.max(figureLine, Math.ceil(widest.box?.height ?? 0));
  // Places, spans and a trend stand on the bars' middles; a lying bar or a pile has none.
  const isAcross = orientation === 'vertical';
  const middleAt = (index: number) => (index + 0.5) / Math.max(1, data.length);
  const spans = isAcross ? resolveSpans(given, data, x) : [];
  const trends = isAcross && !isStacked ? resolveTrends(given, data, shown, middleAt, formatValue) : [];
  const levels = [...references.flatMap(referenceEnds), ...trends.flatMap(each => [each.start, each.end])];
  const [upTo, downTo] = [domainMax, domainMin].map(each => (each !== undefined && Number.isFinite(each) ? each : 0));
  const reach = [Math.max(0, upTo, ...values, ...errors, ...levels), Math.max(0, -downTo, ...[...values, ...errors, ...levels].map(value => -value))];
  // With the ends of the scale written out, the plot's edges are round numbers. All zeros still
  // stand on a scale of one, so zero is at the foot with everything that marks it.
  const [high, depth] = reach[0] + reach[1] > 0 ? (scale === 'ends' ? reach.map(roundUp) : reach) : [1, 0];
  const formatScale = scaleFormat(env.language, [high, depth, ...values], givenScale, format);
  const isSigned = depth > 0;
  // How far down the plot zero lies, as a percentage of its height.
  const zero = high + depth > 0 ? (high / (high + depth)) * 100 : 100;
  const isPressable = onSelect !== undefined && data.length <= maxPressable;
  const labels = xLabels ?? 'fit';
  const keys = keysOf(data, keyField ?? x);
  const chosen = selectedKey == null ? -1 : keys.indexOf(selectedKey);
  // Narrow bars take the small corner: many bars, counting each of a group, or the smallest plot, where a bar is a few points wide.
  const density = data.length * (isStacked ? 1 : Math.max(1, shown.length)) >= denseFrom || size === 'xs' ? 'dense' : 'regular';
  // Colours are role names, so the outlines outlive a theme change; they are rebuilt only for new data, encoding or choice.
  // Until the plot is first laid out the bars stand at zero; a chart that comes back does not grow them again.
  const grown = laidOutOnce(data, `bar:${label}`, plot.box !== null);
  const corner = radius[density];
  // The marks' height, which the plot units span: the plot less the corner kept at each free end.
  const pointsTall = Math.max(0, Math.round((plot.box?.height ?? 0) - corner - (isSigned ? corner : 0)));
  const tones = toneOf && shown.length === 1 ? data.map((row, index) => { const tone = toneOf(row as Row, index); return tone === undefined ? undefined : toneRole(tone); }) : undefined;
  const paths = remember(data, 'bars', JSON.stringify([shown.map(series => [series.field, series.color, hasErrors && series.lowField, hasErrors && series.highField]), high, depth, chosen, density, grown, isStacked && pointsTall, tones]),
    () => barPaths(data, hasErrors ? shown : shown.map(({ lowField: _, highField: __, ...series }) => series), high, depth, chosen, corner, grown, isStacked ? { pointsTall } : undefined, tones));

  const reading = (row: ChartRow) => shown
    .filter(series => Number.isFinite(numberOf(row, series.field)))
    .map(series => withError(series.label ? `${series.label} ${formatValue(numberOf(row, series.field))}` : formatValue(numberOf(row, series.field)), row, series, formatValue))
    .join(', ');

  const keyAt = (index: number) => keys[index];
  // With nothing chosen a plot too dense for buttons rests on its last category.
  const rest = chosen >= 0 ? chosen : data.length - 1;
  const scrub = onSelect && data.length > 0 ? (event: PointerInputEvent) => {
    const { phase } = event;
    const current = chosen >= 0 ? keyAt(chosen) : null;
    // The page took the press for a scroll: what it chose on the way is put back.
    if (phase === 'cancel') return pressedKey() === current ? undefined : onSelect(pressedKey());
    const index = indexAt(event.x, event.width, data.length, 'slots');
    if (phase === 'down') pressed(event, index, current);
    // A press that stays on its bar is the button's; one that lifts on a plot without buttons chooses there.
    if (phase === 'move' ? !scrubbing(event) || index === pressedIndex() : !(phase === 'up' && !isPressable)) return undefined;
    leftPressed();
    return index === chosen ? undefined : onSelect(keyAt(index));
  } : undefined;
  const step = onSelect && data.length > 0 ? ({ direction }: AdjustEvent) => {
    const index = Math.min(data.length - 1, Math.max(0, rest + (direction === 'increment' ? 1 : -1)));
    return index === chosen ? undefined : onSelect(keyAt(index));
  } : undefined;
  // The plot scrubs only with a handler, so its axis travels with it.
  const plotPointer: { onPointer: (event: PointerInputEvent) => void; onAdjust?: (event: AdjustEvent) => void; pointerAxis: 'x'; 'data-testid'?: string } | { onPointer?: undefined; pointerAxis?: undefined } =
    scrub ? { onPointer: scrub, ...(isPressable ? {} : { onAdjust: step }), pointerAxis: 'x', 'data-testid': testId === undefined ? undefined : `${testId}-plot` } : {};

  // One element per category: its name and values for assistive tech, and its press target.
  // With figures over the bars it also holds the figure, level with its bar's free end.
  const slots = data.map((row, index) => {
    const key = keys[index];
    const name = `${textOf(row, x)}: ${reading(row)}`;
    const value = numberOf(row, shown[0]?.field ?? '');
    // The figure's place: the bar's free end, as a share of a box as tall as the plot less the
    // figure's line. The box moves on the bars' timing, so the figure rises and moves with its bar.
    const end = grown ? value : 0;
    const down = high + depth > 0 ? ((high - end) / (high + depth)) * 100 : 0;
    const figure = scale === 'each' && shown.length === 1 && Number.isFinite(value) && [
      <view key="mover" className={cx(r.mover.base, r.motion.base)} style={{ translate: [0, `${down}%`] }}>
        <view aria-hidden className={r.valueSlot.base} style={{ height: lane }}><text onLayout={figureBoxes.of(index).report} className={r.value.base}>{formatValue(value)}</text></view>
      </view>,
      <view key="lane" className={r.lane.base} style={{ height: lane }} />,
    ];
    const slot = r.slot.base;
    const lanes = scale === 'each' && isSigned ? (value < 0 ? { paddingTop: lane } : { paddingBottom: lane }) : undefined;
    if (!isPressable) return <view key={key} role="listitem" aria-label={name} className={slot} style={lanes}>{figure}</view>;
    return (
      <button
        key={key}
        aria-label={name}
        aria-pressed={chosen === index}
        onClick={() => onSelect(chosen === index ? null : key)}
        data-testid={testId === undefined ? undefined : `${testId}-${key}`}
        className={cx(slot, r.slot.pressable)}
        style={lanes}
      >
        {figure}
      </button>
    );
  });

  // The marks are the scale's box: the corner's stroke stands past it at the bars' free ends, and the figures' lines lie outside it.
  const clear = scale === 'each' ? lane : 0;
  const markBox = { top: clear + corner, bottom: isSigned ? clear + corner : 0 };
  // A drawing paints only inside its own box, so it reaches a corner past each free end, its viewBox with it.
  const marksTall = (plot.box?.height ?? 0) - markBox.top - markBox.bottom;
  const reachUnits = marksTall > 0 ? (corner * box) / marksTall : 0;
  const [reachUp, reachDown] = [reachUnits, isSigned ? reachUnits : 0];
  const drawing = (list: VectorPath[], isDimmed: boolean) => list.length > 0 && (
    <vector
      paths={list}
      viewBox={[0, -reachUp, box, box + reachUp + reachDown]}
      style={{ top: -corner, bottom: isSigned ? -corner : 0 }}
      className={cx(r.drawing.base, r.motion.base, isDimmed ? r.drawing.dimmed : r.drawing.full)}
    />
  );
  const span = high + depth > 0 ? high + depth : 1;
  const fall = (value: number) => (high - value) / span;
  const plotSize = plot.box;
  const down = (value: number) => markBox.top + fall(value) * ((plotSize?.height ?? 0) - markBox.top - markBox.bottom);
  // The figures over the bars are taken; a reference label goes round them.
  const figures = scale === 'each' && shown.length === 1 && plotSize ? data.flatMap((each, index) => {
    const value = numberOf(each, shown[0].field);
    if (!Number.isFinite(value)) return [];
    const [middle, y] = [(index + 0.5) * (plotSize.width / data.length), down(grown ? value : 0)];
    const [top, bottom] = value < 0 ? [y, y + lane + corner] : [y - lane - corner, y];
    return [{ start: middle - figureWidth / 2, end: middle + figureWidth / 2, top, bottom }];
  }) : [];
  const labelled = [...references, ...trends.map(each => each.level)];
  const spanAt = (each: (typeof spans)[number]) => (each.from === each.to ? middleAt(each.from) : each.from / data.length);
  const refs = useReferences(labelled, formatValue, down, plotSize, figures, { spans: spans.map(each => ({ texts: each.texts, x: spanAt(each) * (plotSize?.width ?? 0) })) });
  const readings = refs.texts.map((text, index) => (index >= references.length && index < labelled.length ? { ...text, spoken: trends[index - references.length].spoken } : text));
  // Each figure's own text box, where a reference line breaks so it never crosses digits.
  const slotWidth = (plotSize?.width ?? 0) / Math.max(1, data.length);
  const middles = data.map((_, index) => (index + 0.5) * slotWidth);
  const figureTexts = data.map((each, index) => {
    const value = numberOf(each, shown[0]?.field ?? '');
    const size = figureBoxes.of(index).value;
    if (figures.length === 0 || !Number.isFinite(value) || !size) return undefined;
    const y = down(grown ? value : 0);
    const top = (value < 0 ? y + corner : y - corner - lane) + (lane - size.height) / 2;
    return { start: middles[index] - size.width / 2, end: middles[index] + size.width / 2, top, bottom: top + size.height };
  });
  const toBox = (at: number) => (at / (plotSize?.width || 1)) * box;
  // One gap per bar, empty where no figure is crossed, so the line morphs with the bars.
  const level = (value: number) => Math.round(fall(value) * box * 100) / 100;
  const referenceLines = [
    ...references.flatMap((each, index) => (referenceEnds(each).length > 1 ? [zonePath(index, level(each.value), level(each.to!), 0, box)] : [])),
    ...references.flatMap((each, index) => referenceEnds(each).map((end, at) => referencePath(at ? index + references.length : index, level(end), 0, box,
      knockOuts(down(end), figureTexts, middles, knockOutPad).map(([start, end]) => [toBox(start), toBox(end)] as const)))),
    // A place is a line down a bar's middle; a span shades its bars whole.
    ...spans.flatMap((each, index) => (each.from === each.to
      ? spanPaths(index, middleAt(each.from) * box, middleAt(each.from) * box, 0, box)
      : spanPaths(index, (each.from / data.length) * box, ((each.to + 1) / data.length) * box, 0, box))),
  ];
  // Over the bars, so it reads across them.
  const trendLines = trends.map((each, index) => trendPath(index, middleAt(0) * box, level(each.start), middleAt(data.length - 1) * box, level(each.end)));

  const row = (which: 'all' | 'ends', className: string) => (which === 'all' ? (
    <view className={cx(className, r.labels.all)}>
      {data.map((each, index) => <text key={keyAt(index)} className={cx(r.label.base, r.label.cell)}>{textOf(each, x)}</text>)}
    </view>
  ) : (
    <view className={cx(className, r.labels.ends)}>
      <text className={r.label.base}>{textOf(data[0], x)}</text>
      <text className={r.label.base}>{textOf(data[data.length - 1], x)}</text>
    </view>
  ));

  const picked = chosen >= 0 ? data[chosen] : undefined;
  const legend = all.length > 1 && (
    <ChartLegend
      label={legendLabel ?? label}
      items={all.map(series => ({ key: series.field, label: series.label, color: series.color, hidden: hiddenSeries.includes(series.field) }))}
      pressedState="shown"
      onItemClick={onHiddenSeriesChange && (field => onHiddenSeriesChange(hiddenSeries.includes(field) ? hiddenSeries.filter(each => each !== field) : [...hiddenSeries, field]))}
      data-testid={testId === undefined ? undefined : `${testId}-legend`}
    />
  );
  const frame = {
    label, title, description, size, loading, error, onRetry, retryLabel, emptyHint, emptyLabel, className, legendPlacement,
    summary: (summarize ?? summarizeFacts)({ kind: 'bar', count: data.length, series: facts }),
    plotShape: 'bars' as const,
    empty: !values.length,
    'data-testid': testId,
  };

  if (orientation === 'horizontal') {
    const barTall = thickness[size];
    const rowTall = isStacked ? barTall : shown.length * barTall + Math.max(0, shown.length - 1) * groupGap;
    const [dataHigh, dataDepth] = reach[0] + reach[1] > 0 ? reach : [1, 0];
    // Lines without a figure each, a group's, read against a scale: the bars run to round numbers under it.
    const scaled = !isNone && shown.length > 1 && !isStacked ? niceTicks([-dataDepth, dataHigh], 4) : undefined;
    const [rawHigh, rawDepth] = scaled ? [scaled.range[1], -scaled.range[0]] : [dataHigh, dataDepth];
    const across = (value: number) => `${((rawDepth + value) / (rawHigh + rawDepth)) * 100}%` as const;
    const grid = scaled?.ticks.filter(value => value !== 0 || rawDepth === 0) ?? [];
    const marks = references.flatMap(referenceEnds);
    // The bars are drawn in points across the measured line; before that they wait at zero width.
    const wide = plot.box?.width ?? 0;
    const figureOf = (row: ChartRow) => {
      if (isNone || shown.length === 0) return undefined;
      if (shown.length === 1) return Number.isFinite(numberOf(row, shown[0].field)) ? formatValue(numberOf(row, shown[0].field)) : undefined;
      if (!isStacked) return undefined;
      const parts = shown.map(series => numberOf(row, series.field)).filter(Number.isFinite);
      return parts.length ? formatValue(parts.reduce((sum, each) => sum + each, 0)) : undefined;
    };
    const lines = data.map((row, index) => {
      const key = keys[index];
      const figure = figureOf(row);
      const isDimmed = chosen >= 0 && chosen !== index;
      const body = [
        <view key="head" aria-hidden className={r.lying.head}>
          <text className={cx(r.lying.name, chosen === index && r.lying.selected)}>{textOf(row, x)}</text>
          {figure !== undefined && <text className={r.lying.figure}>{figure}</text>}
        </view>,
        <view key="track" aria-hidden className={r.lying.track} style={{ height: rowTall }}>
          {grid.map(value => <view key={`grid-${value}`} className={r.lying.grid} style={{ insetInlineStart: across(value) }} />)}
          {wide > 0 && (
            <vector
              paths={lyingPaths(row, shown, rawHigh, rawDepth, corner, grown, isStacked, barTall, wide, isDimmed, tones?.[index])}
              viewBox={[0, 0, wide, rowTall]}
              className={cx(r.lying.drawing, r.motion.base)}
            />
          )}
          {rawDepth > 0 && <view className={r.lying.zero} style={{ insetInlineStart: across(0) }} />}
          {marks.map((value, at) => <view key={`reference-${at}`} className={r.lying.reference} style={{ insetInlineStart: across(value) }} />)}
        </view>,
      ];
      const name = `${textOf(row, x)}: ${reading(row)}`;
      if (!isPressable) return <view key={key} role="listitem" aria-label={name} className={r.lying.line}>{body}</view>;
      return (
        <button
          key={key}
          aria-label={name}
          aria-pressed={chosen === index}
          onClick={() => onSelect(chosen === index ? null : key)}
          data-testid={testId === undefined ? undefined : `${testId}-${key}`}
          className={cx(r.lying.line, r.lying.pressable)}
        >
          {body}
        </button>
      );
    });
    return (
      <Chart {...frame} size={loading || error !== undefined || !values.length ? size : 'content'} legend={legend}>
        {/* The frame keeps drawn data left to right; lying bars are lines of text, so they follow the page. */}
        <view ref={plot} dir={env.direction} role={isPressable ? undefined : 'list'} aria-label={isPressable ? undefined : label} className={r.lying.lines}>{lines}</view>
        {scaled && (
          <view aria-hidden dir={env.direction} className={r.lying.scale}>
            {/* Each label centred on its line; one at an edge of the plot starts or ends there. */}
            {scaled.ticks.map(value => {
              const share = parseFloat(across(value));
              const lean = share <= 0 ? '0%' : share >= 100 ? '-100%' : '-50%';
              return <text key={`tick-${value}`} className={r.lying.tick} style={{ insetInlineStart: across(value), translate: [lean as `${number}%`, 0] }}>{formatScale(value)}</text>;
            })}
          </view>
        )}
        {refs.texts.length > 0 && (
          <view aria-hidden dir={env.direction} className={r.lying.key}>
            {refs.texts.map((text, index) => (
              <view key={`reference-${index}`} className={r.lying.keyItem}><view className={r.lying.keyMark} /><text className={r.lying.keyText}>{text.full}</text></view>
            ))}
          </view>
        )}
        <ReferenceReading texts={refs.texts} />
      </Chart>
    );
  }

  return (
    <Chart
      {...frame}
      // Bars that carry their values need no readout, and keep no line for one.
      readout={scale !== 'each' && (onSelect !== undefined || picked !== undefined) && (
        <ChartReadout
          label={picked && textOf(picked, x)}
          values={picked && shown.filter(series => Number.isFinite(numberOf(picked, series.field))).map(series => ({
            text: withError(formatValue(numberOf(picked, series.field)), picked, series, formatValue), ...(shown.length > 1 ? { label: series.label, color: series.color } : {}),
          }))}
        />
      )}
      legend={legend}
      axis={labels === 'none' || !data.length ? undefined : labels === 'fit' ? (
        <view className={r.labels.fit}>
          <Ticks texts={data.map(row => textOf(row, x))} layout="slots">{row(data.length <= maxLabelled ? 'all' : 'ends', r.labels.cover)}</Ticks>
        </view>
      ) : row(labels === 'ends' && data.length < 2 ? 'all' : labels, r.labels.row)}
    >
      {scale === 'ends' && <text aria-hidden className={r.scale.base}>{formatScale(high)}</text>}
      <view ref={plot} className={cx(r.plot.base, scale === 'ends' && r.plot.ruled, scale === 'ends' && isSigned && r.plot.floored)}>
        {isFigured && <text aria-hidden ref={widest} className={cx(r.value.base, r.value.ghost)}>{longest}</text>}
        {/* Under everything the reference lines, then the marks: one drawing, a second, fainter one for bars that stepped back, and the zero line, moved on the bars' timing. */}
        <view aria-hidden className={r.marks.base} style={markBox}>
          {referenceLines.length > 0 && <vector paths={referenceLines} viewBox={[0, 0, box, box]} className={cx(r.drawing.base, r.motion.base)} />}
          {drawing(paths.full, false)}
          {drawing(paths.dimmed, true)}
          {trendLines.length > 0 && <vector paths={trendLines} viewBox={[0, 0, box, box]} className={cx(r.drawing.base, r.motion.base)} />}
          <view className={cx(r.zero.base, r.motion.base)} style={{ translate: [0, `${zero}%`] }}><view className={r.baseline.base} /></view>
          <ReferenceLabels texts={refs.texts} places={refs.places} shares={labelled.map(each => fall(referenceTop(each)) * 100)} />
          <SpanLabels texts={refs.texts.slice(labelled.length)} places={refs.places.slice(labelled.length)} shares={spans.map(each => spanAt(each) * 100)} />
        </view>
        {refs.ghost}
        <view
          role={isPressable ? undefined : 'list'}
          aria-label={isPressable ? undefined : label}
          className={r.slots.base}
          {...plotPointer}
          {...(scrub && !isPressable ? { 'aria-valuenow': rest, 'aria-valuemin': 0, 'aria-valuemax': data.length - 1, 'aria-valuetext': `${textOf(data[rest], x)}: ${reading(data[rest])}` } : {})}
        >
          {slots}
        </view>
        <ReferenceReading texts={readings} />
      </view>
      {scale === 'ends' && isSigned && <text aria-hidden className={r.scale.base}>{formatScale(-depth)}</text>}
    </Chart>
  );
}
