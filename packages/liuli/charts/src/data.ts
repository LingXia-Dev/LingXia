import type { ColorRole } from '@lingxia/view';

// The data model every chart shares: rows of fields, an encoding that names fields, and the
// facts a summary is written from.

export type ChartDatum = string | number | null | undefined;
/** One record: a day, a product, a region. Charts read the fields their encoding names. */
export type ChartRow = Readonly<Record<string, ChartDatum>>;
/** An app's own record type, interfaces included; only the fields a chart names must hold datums. */
export type ChartRecord<Row> = { readonly [K in keyof Row]: unknown };
/** A field of `Row` that names a category, a label or a key: text or a number, by name, so a misspelt column, or one holding a date or a list, fails to compile. */
export type ChartCategoryField<Row> = [Row] extends [never]
  // No rows to read, as `rows={[]}` while loading: any name will do.
  ? string
  : { [K in keyof Row]-?: Row[K] extends ChartDatum ? K : never }[keyof Row] & string;
/** A field of `Row` that holds a number to plot, by name, so a column of text fails to compile. */
export type ChartNumberField<Row> = [Row] extends [never]
  ? string
  // Rows typed as plain records (`ChartRow`) name their fields only at run time.
  : string extends keyof Row ? string
  : { [K in keyof Row]-?: Row[K] extends number | null | undefined ? K : never }[keyof Row] & string;
/** A series color: the theme's `chart-1` to `chart-8`. */
export type ChartColor = 1 | 2 | 3 | 4 | 5 | 6 | 7 | 8;

export interface ChartSeries<Row = ChartRow> {
  /** The row field that holds this series' number. */
  field: ChartNumberField<Row>;
  /** Its name in the legend and in readings: "Online". */
  label: string;
  /** Its color; by default series take the eight in order. */
  color?: ChartColor;
  /** With `highField`, the low end of an error bar round each value: a measurement's uncertainty, an estimate's interval. */
  lowField?: ChartNumberField<Row>;
  highField?: ChartNumberField<Row>;
}

/** A row's error bar on a series, when the series names one and both ends are numbers. */
export function errorOf(row: ChartRow, series: { lowField?: string; highField?: string }): readonly [number, number] | undefined {
  if (!series.lowField || !series.highField) return undefined;
  const [low, high] = [numberOf(row, series.lowField), numberOf(row, series.highField)];
  return Number.isFinite(low) && Number.isFinite(high) ? [Math.min(low, high), Math.max(low, high)] : undefined;
}

/** A value as read, with its error bar's ends after it: "42 (39–45)". */
export function withError(text: string, row: ChartRow, series: { lowField?: string; highField?: string }, format: (value: number) => string): string {
  const error = errorOf(row, series);
  return error ? `${text} (${format(error[0])}–${format(error[1])})` : text;
}

/**
 * A mark the chart works out from a series' values: the highest, the lowest or the average of those it has, each a
 * level; or `trend`, the straight line that best fits them, from the first point to the last.
 */
/** How a line goes from one point to the next. */
export type ChartCurve = 'straight' | 'smooth' | 'step';

/** How values map to a scale: evenly, by powers of ten, or as instants on round calendar units. */
export type ChartScale = 'linear' | 'log' | 'time';

export type ChartAutoMark = 'max' | 'min' | 'average' | 'trend';

/** A level drawn across the plot and named. */
export interface ChartLevel {
  value: number;
  /** What the level is: "Target". The chart writes its value after it. */
  label: string;
  /** Makes the reference a zone from `value` to `to`, shaded between its two edges: a healthy range, a target band. */
  to?: number;
}

/**
 * A level drawn across the plot and named: a target or a limit the app gives, or with `auto` one worked out
 * from a series, its highest, lowest or average value (an average keeps the data's decimals), named in the
 * page's language; it follows the data and a series hidden from the legend.
 */
export type ChartReference =
  | (ChartLevel & { auto?: never; series?: never; x?: never })
  | (ChartSpan & { value?: never; auto?: never; series?: never })
  | {
      auto: ChartAutoMark;
      /** The series `auto` reads. @default the first series shown */
      series?: string;
      value?: never;
      label?: never;
      to?: never;
      x?: never;
    };

/** A place along the x axis, named, as a line down the plot: a release, an outage; with `to`, the span between them shaded. */
export interface ChartSpan {
  /** The row whose x it marks, by its x value. */
  x: string;
  /** Makes it a span from `x` to this row's x. */
  to?: string;
  /** What happened there: "Release 2.0". */
  label: string;
}

/** A reference's ends: one value for a level, both for a zone. */
export const referenceEnds = (each: ChartLevel): number[] => (each.to !== undefined && Number.isFinite(each.to) ? [each.value, each.to] : [each.value]);

/** Where a reference's label sits: on a level, or on a zone's upper edge. */
export const referenceTop = (each: ChartLevel): number => Math.max(...referenceEnds(each));

export interface ChartPointFact {
  /** The row's category or slice name. */
  x: string;
  value: number;
  /** `value` as the chart formats it. */
  text: string;
  /** A pie slice's part of the whole, 0 to 1. */
  share?: number;
}

export type ChartTrend = 'up' | 'down' | 'flat';

export interface ChartSeriesFacts {
  /** Empty for a chart with one unnamed series. */
  label: string;
  /** Rows with a finite value. */
  count: number;
  first: ChartPointFact;
  last: ChartPointFact;
  min: ChartPointFact;
  max: ChartPointFact;
  total: number;
  totalText: string;
  /** The last value against the first. */
  trend: ChartTrend;
}

/** What a chart knows about its data, for a `summarize` function to put into words. */
export interface ChartAxisFacts {
  /** What the axis measures. */
  label: string;
  /** The lowest and highest value drawn, formatted. */
  min: string;
  max: string;
}

export type ChartKind = 'bar' | 'line' | 'pie' | 'radar' | 'heatmap' | 'scatter' | 'flow' | 'funnel' | 'waterfall' | 'gauge' | 'box';

export interface ChartFacts {
  kind: ChartKind;
  /** Rows drawn. */
  count: number;
  /** Series with at least one finite value. */
  series: readonly ChartSeriesFacts[];
  /** A scatter's two axes, and which way the points lean: up when y grows with x. */
  axes?: { x: ChartAxisFacts; y: ChartAxisFacts; trend: ChartTrend };
  /** A flow chart's flows: how many, all that enters, and the largest. `count` is its stages. No total when some flows run in a loop that nothing enters. */
  flows?: { links: number; total?: string; largest: { from: string; to: string; text: string } };
  /** A funnel's ends, the share of the first that reaches the last, and the largest drop between two stages. */
  stages?: { first: string; last: string; kept: string; drop?: { after: string; share: string } };
  /** A waterfall's end, and its largest rise and fall. `count` is its steps. */
  steps?: { end: string; rise?: { x: string; text: string }; fall?: { x: string; text: string } };
  /** A gauge's measures, each as read: "Storage: 64 of 100, target 80". */
  readings?: readonly string[];
  /** A box plot's highest and lowest median. `count` is its groups. */
  medians?: { high: { x: string; text: string }; low: { x: string; text: string } };
}

export type ChartSummarize = (facts: ChartFacts) => string;

export const colorCount = 8;
export const colorOf = (index: number, color?: ChartColor): ChartColor => color ?? (((index % colorCount) + 1) as ChartColor);
const roles = { 1: 'chart-1', 2: 'chart-2', 3: 'chart-3', 4: 'chart-4', 5: 'chart-5', 6: 'chart-6', 7: 'chart-7', 8: 'chart-8' } as const satisfies Record<ChartColor, ColorRole>;
export const roleOf = (color: ChartColor) => roles[color];

/** The field as a number; anything that is not a finite number is a gap. */
export function numberOf(row: ChartRow, field: string): number {
  const value = row[field];
  return typeof value === 'number' && Number.isFinite(value) ? value : NaN;
}

export const textOf = (row: ChartRow, field: string): string => String(row[field] ?? '');

/**
 * Each row's identity across updates: its key field, or its position when the field is empty. A key
 * met before or `taken` gains its position, so two rows never share one; a choice finds the first.
 */
export function keysOf(rows: readonly ChartRow[], field: string, taken: readonly string[] = []): string[] {
  const seen = new Set(taken);
  return rows.map((row, index) => {
    const own = row[field] === undefined || row[field] === null || row[field] === '' ? String(index) : String(row[field]);
    let key = own;
    for (let n = 0; seen.has(key); n += 1) key = `${own}#${index}${n ? `.${n}` : ''}`;
    seen.add(key);
    return key;
  });
}

// A series of any row type, its field a plain name; `ChartSeries<ChartRow>` would refuse one typed to a narrower row.
type AnySeries = Omit<ChartSeries, 'field' | 'lowField' | 'highField'> & { field: string; lowField?: string; highField?: string };
export const seriesOf = (y: string | readonly AnySeries[]): readonly ChartSeries[] => (typeof y === 'string' ? [{ field: y, label: '' }] : y);

export interface ChartNumberFormat {
  /** `compact` writes 12,400 as "12K" in English and "1.2万" in Chinese. @default 'standard' */
  notation?: 'standard' | 'compact';
  /** An ISO 4217 code: the number is money in that currency, "$1,200" or "€1.200". */
  currency?: string;
  /** A share of one: 0.25 is "25%". @default false */
  percent?: boolean;
  /** The most digits after the decimal mark. By default `Intl`'s: up to three, one when compact, the currency's own for money. A compact number drops trailing zeros. */
  maximumFractionDigits?: number;
}

const numberFormats = new Map<string, (value: number) => string>();
/** A formatter for chart numbers in the page's language, by the standard `Intl.NumberFormat`; pass it as `formatValue` or `formatScale`. */
export function numberFormat(language: string, options: ChartNumberFormat = {}): (value: number) => string {
  const key = `${language}|${JSON.stringify(options)}`;
  let format = numberFormats.get(key);
  if (!format) {
    const { notation = 'standard', currency, percent = false, maximumFractionDigits } = options;
    const intl = new Intl.NumberFormat(language, {
      ...(notation === 'compact' ? { notation: 'compact' as const } : {}),
      ...(currency ? { style: 'currency' as const, currency } : percent ? { style: 'percent' as const } : {}),
      ...(maximumFractionDigits !== undefined ? { maximumFractionDigits } : {}),
      // A short number never pads: money's two-place floor, cut to the most, wrote "$20.0K".
      ...(notation === 'compact' ? { minimumFractionDigits: 0 } : {}),
    });
    format = value => intl.format(value);
    numberFormats.set(key, format);
  }
  return format;
}

/** A number as the page's language writes it, with its own grouping and decimal marks. */
export const numberIn = (language: string) => numberFormat(language);

/** A scale's words: the app's own, else compact once its numbers reach ten thousand, so "40K" stands where "40,000" would crowd. */
export function scaleFormat(language: string, values: readonly number[], given: ((value: number) => string) | undefined, formatValue: ((value: number) => string) | undefined) {
  if (given) return given;
  if (formatValue) return formatValue;
  return Math.max(0, ...values.map(Math.abs).filter(Number.isFinite)) >= 10000 ? numberFormat(language, { notation: 'compact' }) : numberIn(language);
}

export function seriesFacts(
  rows: readonly ChartRow[], x: string, series: ChartSeries, format: (value: number) => string, hasShares = false,
): ChartSeriesFacts | undefined {
  const points = rows.map(row => ({ x: textOf(row, x), value: numberOf(row, series.field) })).filter(point => Number.isFinite(point.value));
  if (!points.length) return undefined;
  const total = points.reduce((sum, point) => sum + point.value, 0);
  const fact = (point: { x: string; value: number }): ChartPointFact => ({
    ...point, text: format(point.value), ...(hasShares && total > 0 ? { share: point.value / total } : {}),
  });
  const [first, last] = [points[0], points[points.length - 1]];
  const by = (pick: (a: number, b: number) => boolean) => points.reduce((best, point) => (pick(point.value, best.value) ? point : best));
  return {
    label: series.label,
    count: points.length,
    first: fact(first),
    last: fact(last),
    min: fact(by((a, b) => a < b)),
    max: fact(by((a, b) => a > b)),
    total,
    totalText: format(total),
    trend: last.value > first.value ? 'up' : last.value < first.value ? 'down' : 'flat',
  };
}

/** Which color a rise takes: green, as in most markets, or red, as in China, Japan and Korea. */
export type ChartRisingColor = 'green' | 'red';

const redUp = new Set(['zh', 'ja', 'ko']);

/** The mark colors for a rise and a fall: by default red rises in Chinese, Japanese and Korean pages. */
export function risingRoles(language: string, tone?: ChartRisingColor): readonly ['success-mark' | 'danger-mark', 'success-mark' | 'danger-mark'] {
  return (tone ?? (redUp.has(language.split('-')[0]) ? 'red' : 'green')) === 'red' ? ['danger-mark', 'success-mark'] : ['success-mark', 'danger-mark'];
}

/** A chart with a heading is named by it; one without names itself with `label`. */
export type ChartNaming =
  | {
      /** The heading above the plot, and the chart's accessible name unless `label` says more. */
      title: string;
      /** The chart's accessible name: what it shows ("Revenue by month"). Defaults to `title`. */
      label?: string;
    }
  | {
      title?: string;
      label: string;
    };
