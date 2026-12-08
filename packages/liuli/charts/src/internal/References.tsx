import { cx, type VectorPath } from '@lingxia/view';
import { useBoxes } from '@liulidesign/core/internal/boxes';
import { liuliText } from '@liulidesign/core/internal/text';
import { chartRecipe as r } from '../Chart/Chart.recipe';
import { numberOf, referenceEnds, referenceTop, textOf, type ChartAutoMark, type ChartLevel, type ChartReference, type ChartRow } from '../data';
import { placeReferences, type Extent, type ReferenceLine, type ReferencePlace } from './geometry';

// The space between a label and its line, in points: `pb-0.5` and `pt-0.5`.
const gap = 2;

/**
 * The levels `marks` asks for, worked out from `series` over the rows that have a value; none without one.
 * With `isNamed` (more than one series shown) each label names the series.
 */
function autoReferences(rows: readonly ChartRow[], series: { field: string; label: string } | undefined, marks: readonly Exclude<ChartAutoMark, 'trend'>[], isNamed: boolean): ChartLevel[] {
  if (!series || marks.length === 0) return [];
  const values = rows.map(row => numberOf(row, series.field)).filter(Number.isFinite);
  if (values.length === 0) return [];
  const mean = values.reduce((sum, value) => sum + value, 0) / values.length;
  const level = { max: Math.max(...values), min: Math.min(...values), average: keptTo(values)(mean) };
  return marks.map(mark => ({
    value: level[mark],
    label: isNamed ? liuliText('@liuli.chart.markOf', { mark, series: series.label }) : liuliText('@liuli.chart.mark', { mark }),
  }));
}

// A worked-out value keeps the data's own decimals: whole counts average to a whole count.
const keptTo = (values: readonly number[]) => {
  const places = Math.min(3, Math.max(...values.map(value => (String(value).split('.')[1] ?? '').length)));
  return (value: number) => Math.round(value * 10 ** places) / 10 ** places;
};

const markName = (mark: ChartAutoMark, series: { label: string }, isNamed: boolean) =>
  (isNamed ? liuliText('@liuli.chart.markOf', { mark, series: series.label }) : liuliText('@liuli.chart.mark', { mark }));

/** The levels to draw: each given one, and each `auto` level worked out from its series among those `shown`. */
export function resolveReferences(given: readonly ChartReference[], rows: readonly ChartRow[], shown: readonly { field: string; label: string }[]): ChartLevel[] {
  return given.flatMap(each => {
    if (each.x !== undefined || each.auto === 'trend') return [];
    if (each.auto === undefined) return [each];
    const series = shown.find(one => one.field === (each.series ?? shown[0]?.field));
    return autoReferences(rows, series, [each.auto], shown.length > 1);
  }).filter(each => Number.isFinite(each.value));
}

/** A place or span along x, by row: `from` and `to` are row indices, the same for a place. */
export interface SpanMark { from: number; to: number; texts: ReferenceTexts }

/** The places and spans given by x, each found among the rows; one whose row is missing is left out. */
export function resolveSpans(given: readonly ChartReference[], rows: readonly ChartRow[], x: string): SpanMark[] {
  const names = rows.map(row => textOf(row, x));
  return given.flatMap(each => {
    if (each.x === undefined) return [];
    const ends = [names.indexOf(each.x), names.indexOf(each.to ?? each.x)];
    if (ends.some(end => end < 0)) return [];
    const [from, to] = [Math.min(...ends), Math.max(...ends)];
    const where = from === to ? names[from] : `${names[from]}–${names[to]}`;
    return [{ from, to, texts: { full: `${each.label} ${where}`, short: where, spoken: `${each.label}, ${where}` } }];
  });
}

/** A straight line fitted to a series: its value at the first row and at the last. */
export interface TrendMark { start: number; end: number; level: ChartLevel; spoken: string }

/**
 * Each `auto: 'trend'`, fitted by least squares to its series over the rows' places across the plot (0 to 1).
 * Its label sits where it ends, as a level's does there.
 */
export function resolveTrends(given: readonly ChartReference[], rows: readonly ChartRow[], shown: readonly { field: string; label: string }[], at: (index: number) => number, format: (value: number) => string): TrendMark[] {
  return given.flatMap(each => {
    if (each.auto !== 'trend') return [];
    const series = shown.find(one => one.field === (each.series ?? shown[0]?.field));
    if (!series) return [];
    const points = rows.map((row, index) => [at(index), numberOf(row, series.field)] as const).filter(([, value]) => Number.isFinite(value));
    if (points.length < 2) return [];
    const n = points.length;
    const [mx, my] = [points.reduce((sum, [t]) => sum + t, 0) / n, points.reduce((sum, [, v]) => sum + v, 0) / n];
    const spread = points.reduce((sum, [t]) => sum + (t - mx) ** 2, 0);
    const slope = spread > 0 ? points.reduce((sum, [t, v]) => sum + (t - mx) * (v - my), 0) / spread : 0;
    const kept = keptTo(points.map(([, value]) => value));
    const [start, end] = [kept(my + slope * (at(0) - mx)), kept(my + slope * (at(rows.length - 1) - mx))];
    const label = markName('trend', series, shown.length > 1);
    return [{ start, end, level: { value: end, label }, spoken: liuliText('@liuli.chart.trendReading', { label, from: format(start), to: format(end) }) }];
  });
}

/** A dashed line from (`x0`, `y0`) to (`x1`, `y1`) in the drawing's units. */
export const trendPath = (index: number, x0: number, y0: number, x1: number, y1: number): VectorPath => ({
  key: `trend-${index}`, d: `M${round(x0)} ${round(y0)}L${round(x1)} ${round(y1)}`, stroke: 'text-muted', strokeWidth: 1.5, strokeDasharray: [6, 4], fill: 'none', vectorEffect: 'non-scaling-stroke',
});

/** A place's dashed line down the plot at `x`, or a span's shade and edges from `x` to `to`, in the drawing's units. */
export const spanPaths = (index: number, x: number, to: number, top: number, bottom: number): VectorPath[] => [
  ...(to > x ? [{ key: `span-zone-${index}`, d: `M${round(x)} ${top}H${round(to)}V${bottom}H${round(x)}Z`, fill: 'text/6' } satisfies VectorPath] : []),
  ...(to > x ? [x, to] : [x]).map((at, edge) => ({
    key: `span-${index}-${edge}`, d: `M${round(at)} ${top}V${bottom}`, stroke: 'text-muted', strokeWidth: 1, strokeDasharray: [4, 3], fill: 'none', vectorEffect: 'non-scaling-stroke',
  } satisfies VectorPath)),
];

/** Each place's or span's label beside its start line where the placer put it; `shares` are those lines' places as percentages across. */
export function SpanLabels({ texts, places, shares }: { texts: readonly ReferenceTexts[]; places: readonly ReferencePlace[]; shares: readonly number[] }) {
  if (!texts.length) return null;
  return (
    <view aria-hidden className={r.references.frame}>
      {texts.map((text, index) => (
        <view key={`span-${index}`} className={r.spanLabel.anchor} style={{ left: `${shares[index]}%` }}>
          <text className={cx(r.spanLabel.base, places[index].side === 'before' ? r.spanLabel.before : r.spanLabel.after)} style={{ top: places[index].inset }}>
            {places[index].isShort ? text.short : text.full}
          </text>
        </view>
      ))}
    </view>
  );
}

export interface ReferenceTexts { full: string; short: string; spoken: string }

/**
 * Reference labels' texts and measured sizes, and their places once measured: each clear of the
 * others, of `taken`, and of the plot's edges. Before the first layout every label sits above its line.
 * `slopes[i]`, in points, makes the i-th level a sloped line its label follows (a trend); `spans`, after the
 * levels, are lines down the plot at `x` points across, named at their tops.
 */
export function useReferences(
  references: readonly ChartLevel[], format: (value: number) => string, lines: (value: number) => number,
  plot: { width: number; height: number } | null, taken: readonly Extent[] = [],
  { slopes = [], spans = [] }: { slopes?: readonly (Exclude<ReferenceLine, number | { x: number }> | undefined)[]; spans?: readonly { texts: ReferenceTexts; x: number }[] } = {},
) {
  const texts: ReferenceTexts[] = [...references.map(each => {
    const value = referenceEnds(each).sort((a, b) => a - b).map(format).join('–');
    return { full: `${each.label} ${value}`, short: value, spoken: `${each.label}, ${value}` };
  }), ...spans.map(each => each.texts)];
  const measured = useBoxes();
  const boxes = texts.map((_, index) => [measured.of(`full-${index}`), measured.of(`short-${index}`)] as const);
  const height = boxes[0]?.[0].value?.height ?? 0;
  const places: ReferencePlace[] = plot && height > 0
    ? placeReferences([...references.map((each, index) => slopes[index] ?? lines(referenceTop(each))), ...spans.map(each => ({ x: each.x }))], plot, {
      full: boxes.map(([full]) => full.value?.width ?? 0), short: boxes.map(([, short]) => short.value?.width ?? 0), height,
    }, taken, gap)
    : texts.map((_, index) => ({ side: index < references.length ? 'above' : 'after', inset: 0, isShort: false }));
  const ghost = texts.length > 0 && (
    <view aria-hidden className={r.references.ghost}>
      {texts.flatMap((text, index) => [
        <text key={`full-${index}`} onLayout={boxes[index][0].report} className={r.referenceLabel.measure}>{text.full}</text>,
        <text key={`short-${index}`} onLayout={boxes[index][1].report} className={r.referenceLabel.measure}>{text.short}</text>,
      ])}
    </view>
  );
  return { texts, places, ghost };
}

/** Each label at its line: `shares` are the lines' heights as percentages of the box they sit in. */
export function ReferenceLabels({ texts, places, shares, frame }: {
  texts: readonly ReferenceTexts[]; places: readonly ReferencePlace[]; shares: readonly number[];
  /** The box the shares are of, over the plot. @default the whole box it is in */
  frame?: string;
}) {
  if (!texts.length) return null;
  return (
    <view aria-hidden className={frame ?? r.references.frame}>
      <view className={r.references.base}>
      {texts.map((text, index) => {
        const { side, inset, isShort } = places[index];
        return (side === 'above' || side === 'below') && (
          <view key={`reference-${index}`} className={r.referenceMover.base} style={{ translate: [0, `${shares[index]}%`] }}>
            <view className={r.referenceAnchor.base}>
              <text className={cx(r.referenceLabel.base, r.referenceLabel[side])} style={{ insetInlineEnd: inset }}>{isShort ? text.short : text.full}</text>
            </view>
          </view>
        );
      })}
      </view>
    </view>
  );
}

/** What each reference says, for assistive tech, after the values. */
export function ReferenceReading({ texts }: { texts: readonly ReferenceTexts[] }) {
  if (!texts.length) return null;
  return <view className={r.referenceReading.base}>{texts.map((text, index) => <text key={`reference-${index}`}>{text.spoken}</text>)}</view>;
}

/** A zone's shade between heights `y` and `bottom`, from `from` to `to` in the drawing's units. */
export const zonePath = (index: number, y: number, bottom: number, from: number, to: number): VectorPath => ({
  key: `zone-${index}`, d: `M${from} ${round(Math.min(y, bottom))}H${to}V${round(Math.max(y, bottom))}H${from}Z`, fill: 'text/6',
});

/** A dashed hairline across the drawing at height `y`, from `from` to `to` in its units, broken at each of `gaps` (in order). */
export const referencePath = (index: number, y: number, from: number, to: number, gaps: ReadonlyArray<readonly [number, number]> = []): VectorPath => ({
  key: `reference-${index}`, d: segments(y, from, to, gaps), stroke: 'text-muted', strokeWidth: 1, strokeDasharray: [4, 3], fill: 'none', vectorEffect: 'non-scaling-stroke',
});

const round = (value: number) => Math.round(value * 100) / 100;
// Every gap is drawn, an empty one too, so the path's commands depend only on how many there are.
const segments = (y: number, from: number, to: number, gaps: ReadonlyArray<readonly [number, number]>) => {
  const clamp = (at: number) => round(Math.min(to, Math.max(from, at)));
  return `M${from} ${y}${gaps.map(([start, end]) => `H${clamp(start)}M${clamp(end)} ${y}`).join('')}H${to}`;
};
