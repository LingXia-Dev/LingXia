import { cx, useView, type VectorPath } from '@lingxia/view';
import { liuliText } from '@liulidesign/core/internal/text';
import { Chart, type ChartColor, type ChartCategoryField, type ChartNumberField, type ChartRecord, type ChartRow, type ChartSize, type ChartSummarize } from '../Chart/Chart';
import { colorOf, keysOf, numberIn, numberOf, roleOf, textOf, type ChartNaming } from '../internal/data';
import { summarize as summarizeFacts } from '../summary';
import { gaugeChartRecipe as r } from './GaugeChart.recipe';

/** A half dial for one measure, concentric rings for up to four, or a bar per measure against its ranges. */
export type GaugeChartVariant = 'gauge' | 'rings' | 'bullet';

/** `Row` is the app's own record type, so the fields named are its own and a typo fails to compile. */
export type GaugeChartProps<Row extends ChartRecord<Row> = ChartRow> = ChartNaming & {
  /** One row per measure. A gauge draws the first; rings up to four. */
  rows: readonly Row[];
  /** The field that names each measure. */
  x: ChartCategoryField<Row>;
  /** The field of each measure's value. */
  y: ChartNumberField<Row>;
  /** The field of each measure's own top of scale; without it, `max`. */
  maxField?: ChartNumberField<Row>;
  /** The top of every scale without its own. @default 100 */
  max?: number;
  /** The field of each measure's target, drawn as a tick. */
  targetField?: ChartNumberField<Row>;
  /** Levels that split the scale into ranges, shaded from faint to firm under the value: "poor", "fair", "good". @default [] */
  ranges?: readonly number[];
  /** @default 'gauge' */
  variant?: GaugeChartVariant;
  description?: string;
  /** Turns a value into words: a percent, a currency. By default the number as the page's language writes it. */
  formatValue?: (value: number) => string;
  summarize?: ChartSummarize;
  /** The colour of the first measure; the rest take the following ones. @default 1 */
  color?: ChartColor;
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
  'data-testid'?: string;
};

interface Measure {
  key: string;
  name: string;
  value: number;
  max: number;
  target: number;
  color: ChartColor;
  /** The value's share of its scale, held to 0 to 1. */
  share: number;
}

const maxRings = 4;
const round = (value: number) => Math.round(value * 100) / 100;
const clamp = (share: number) => Math.max(0, Math.min(1, Number.isFinite(share) ? share : 0));

/** A circle's point at an angle, 0 to the right, clockwise with y down. */
const at = (cx: number, cy: number, radius: number, angle: number) => `${round(cx + radius * Math.cos(angle))} ${round(cy + radius * Math.sin(angle))}`;

/** An arc from one angle to another, clockwise; a whole turn is drawn as two halves. */
function arc(cx: number, cy: number, radius: number, from: number, to: number): string {
  if (to - from >= Math.PI * 2 - 1e-6) return `${arc(cx, cy, radius, from, from + Math.PI)}${arc(cx, cy, radius, from + Math.PI, to)}`;
  return `M${at(cx, cy, radius, from)}A${radius} ${radius} 0 ${to - from > Math.PI ? 1 : 0} 1 ${at(cx, cy, radius, to)}`;
}

/** How far each measure has come against its scale: a dial, rings, or bullet bars with their ranges and targets. */
export function GaugeChart<Row extends ChartRecord<Row>>({
  rows, x, y, maxField, max = 100, targetField, ranges = [], variant = 'gauge', label: ownLabel, title, description, formatValue: givenFormat, summarize, color = 1,
  size = 'md', isLoading = false, error, emptyLabel, emptyHint, onRetry, retryLabel, className, 'data-testid': testId,
}: GaugeChartProps<Row>) {
  const label = (ownLabel ?? title) as string;
  const { language } = useView().env;
  const formatValue = givenFormat ?? numberIn(language);
  const data = rows as readonly ChartRow[];
  const keys = keysOf(data, x);
  const measures: Measure[] = data.flatMap((row, index) => {
    const value = numberOf(row, y);
    if (!Number.isFinite(value)) return [];
    const top = maxField ? numberOf(row, maxField) : max;
    const scale = Number.isFinite(top) && top > 0 ? top : max;
    return [{ key: keys[index], name: textOf(row, x), value, max: scale, target: targetField ? numberOf(row, targetField) : NaN, color: colorOf(color - 1 + index), share: clamp(value / scale) }];
  });
  const shown = variant === 'gauge' ? measures.slice(0, 1) : variant === 'rings' ? measures.slice(0, maxRings) : measures;
  const words = (measure: Measure) => [
    `${measure.name}: ${liuliText('@liuli.chart.ofMax', { value: formatValue(measure.value), max: formatValue(measure.max) })}`,
    ...(Number.isFinite(measure.target) ? [liuliText('@liuli.chart.target', { target: formatValue(measure.target) })] : []),
  ].join(', ');
  // Ranges as shares of a scale, in order, each band from the level before it.
  const bands = (measure: Measure) => [...ranges].filter(Number.isFinite).sort((a, b) => a - b).map(level => clamp(level / measure.max));
  const shade = (index: number, count: number) => `text-muted/${Math.round(8 + (32 * (index + 1)) / Math.max(1, count))}` as const;

  const reading = (
    <view role="list" aria-label={label} className={r.reading.base}>
      {shown.map(measure => <text key={measure.key} role="listitem">{words(measure)}</text>)}
    </view>
  );

  const dial = (measure: Measure) => {
    // A half circle over its centre, from the left end to the right.
    const [mx, my, radius, wide] = [50, 46, 38, 10];
    const angle = (share: number) => Math.PI + share * Math.PI;
    const levels = bands(measure);
    const paths: VectorPath[] = [
      // Ranges cover the whole track; without them, a plain one.
      ...(levels.length && levels[levels.length - 1] >= 1 ? [] : [{ key: 'track', d: arc(mx, my, radius, Math.PI, Math.PI * 2), stroke: 'line', strokeWidth: wide, fill: 'none' } satisfies VectorPath]),
      ...levels.map((level, index) => ({
        key: `range-${index}`, d: arc(mx, my, radius, angle(index ? levels[index - 1] : 0), angle(level)), stroke: shade(index, levels.length), strokeWidth: wide, fill: 'none',
      }) satisfies VectorPath),
      ...(measure.share > 0 ? [{ key: 'value', d: arc(mx, my, radius, Math.PI, angle(measure.share)), stroke: roleOf(measure.color), strokeWidth: levels.length ? wide / 2 : wide, strokeLinecap: 'round', fill: 'none' } satisfies VectorPath] : []),
      ...(Number.isFinite(measure.target) ? [{
        key: 'target', d: `M${at(mx, my, radius - wide / 2 - 2, angle(clamp(measure.target / measure.max)))}L${at(mx, my, radius + wide / 2 + 2, angle(clamp(measure.target / measure.max)))}`,
        stroke: 'text', strokeWidth: 2, strokeLinecap: 'round', fill: 'none',
      } satisfies VectorPath] : []),
    ];
    return (
      <view className={cx(r.dial.base, r.dial.size[size])}>
        <view className={r.dialArt.base} style={{ aspectRatio: 100 / 56 }}>
          <vector aria-hidden paths={paths} viewBox={[0, 0, 100, 56]} className={r.drawing.base} />
          {size !== 'xs' && (
            <view aria-hidden className={r.figure.base}>
              <text className={cx(r.value.base, r.value.size[size])}>{formatValue(measure.value)}</text>
              <text className={r.of.base}>{liuliText('@liuli.chart.ofMaxShort', { max: formatValue(measure.max) })}</text>
            </view>
          )}
        </view>
        {size !== 'xs' && (
          <view aria-hidden className={r.ends.base}>
            {/* Each centred under its end of the dial, which lies 12% in from the drawing's sides. */}
            <text className={r.end.base} style={{ left: '12%', translate: ['-50%', 0] }}>{formatValue(0)}</text>
            <text className={r.end.base} style={{ left: '88%', translate: ['-50%', 0] }}>{formatValue(measure.max)}</text>
          </view>
        )}
      </view>
    );
  };

  const rings = () => {
    const [centre, wide, gap] = [50, 9, 2.5];
    const paths: VectorPath[] = shown.flatMap((measure, index) => {
      const radius = centre - wide / 2 - 1 - index * (wide + gap);
      const top = -Math.PI / 2;
      return [
        { key: `${measure.key}-track`, d: arc(centre, centre, radius, top, top + Math.PI * 2), stroke: `${roleOf(measure.color)}/15`, strokeWidth: wide, fill: 'none' } satisfies VectorPath,
        ...(measure.share > 0 ? [{ key: `${measure.key}-value`, d: arc(centre, centre, radius, top, top + Math.PI * 2 * Math.min(measure.share, 0.9999)), stroke: roleOf(measure.color), strokeWidth: wide, strokeLinecap: 'round', fill: 'none' } satisfies VectorPath] : []),
      ];
    });
    return (
      <view className={r.rings.base}>
        <view className={cx(r.ringArt.base, r.ringArt.size[size])}>
          <vector aria-hidden paths={paths} viewBox={[0, 0, 100, 100]} className={r.drawing.base} />
        </view>
        {size !== 'xs' && (
          <view aria-hidden className={r.key.base}>
            {shown.map(measure => (
              <view key={measure.key} className={r.keyItem.base}>
                <view className={r.swatch.base} style={{ backgroundColor: roleOf(measure.color) }} />
                <view className={r.keyWords.base}>
                  <text className={r.keyName.base}>{measure.name}</text>
                  <text className={r.keyValue.base}>{liuliText('@liuli.chart.ofMax', { value: formatValue(measure.value), max: formatValue(measure.max) })}</text>
                </view>
              </view>
            ))}
          </view>
        )}
      </view>
    );
  };

  const bullets = () => (
    <view className={r.bullets.base}>
      {shown.map(measure => {
        const levels = bands(measure);
        const target = Number.isFinite(measure.target) ? clamp(measure.target / measure.max) : undefined;
        return (
          <view key={measure.key} aria-hidden className={r.bullet.base}>
            {size !== 'xs' && (
              <view className={r.head.base}>
                <text className={r.keyName.base}>{measure.name}</text>
                <text className={r.keyValue.base}>{formatValue(measure.value)}</text>
              </view>
            )}
            <view className={cx(r.track.base, r.track.size[size])}>
              {levels.map((level, index) => (
                <view key={`range-${index}`} className={r.range.base}
                  style={{ left: `${(index ? levels[index - 1] : 0) * 100}%`, width: `${(level - (index ? levels[index - 1] : 0)) * 100}%`, backgroundColor: shade(index, levels.length) }} />
              ))}
              <view className={cx(r.measure.base, r.motion.base)} style={{ width: `${measure.share * 100}%`, backgroundColor: roleOf(measure.color) }} />
              {target !== undefined && <view className={r.target.base} style={{ left: `${target * 100}%` }} />}
            </view>
          </view>
        );
      })}
    </view>
  );

  return (
    <Chart
      label={label}
      title={title}
      description={description}
      summary={(summarize ?? summarizeFacts)({ kind: 'gauge', count: shown.length, series: [], readings: shown.map(words) })}
      size={isLoading || error !== undefined || !shown.length ? size : 'fit'}
      isLoading={isLoading}
      plotShape={variant === 'bullet' ? 'bars' : 'ring'}
      error={error}
      onRetry={onRetry}
      retryLabel={retryLabel}
      emptyHint={emptyHint}
      isEmpty={!shown.length}
      emptyLabel={emptyLabel}
      className={className}
      data-testid={testId}
    >
      <view className={r.plot.base}>
        {variant === 'gauge' && shown[0] && dial(shown[0])}
        {variant === 'rings' && rings()}
        {variant === 'bullet' && bullets()}
        {reading}
      </view>
    </Chart>
  );
}
