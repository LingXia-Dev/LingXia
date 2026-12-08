import { cx, useElement, useLocal, useView, type Local } from '@lingxia/view';
import { liuliText } from '@liulidesign/core/internal/text';
import { Chart, type ChartColor, type ChartCategoryField, type ChartNumberField, type ChartRecord, type ChartRow, type ChartSize, type ChartSummarize } from '../Chart/Chart';
import { keysOf, numberFormat, numberIn, numberOf, roleOf, textOf, type ChartNaming } from '../internal/data';
import { summarize as summarizeFacts } from '../summary';
import { funnelChartRecipe as r } from './FunnelChart.recipe';

/** `Row` is the app's own record type, so the fields named are its own and a typo fails to compile. */
export type FunnelChartProps<Row extends ChartRecord<Row> = ChartRow> = ChartNaming & {
  /** One row per stage, in order: visits, sign-ups, purchases. */
  rows: readonly Row[];
  /** The field that names each stage. */
  x: ChartCategoryField<Row>;
  /** The field of each stage's count. */
  y: ChartNumberField<Row>;
  /** The key field for `value`. By default `x`. */
  keyField?: ChartCategoryField<Row>;
  description?: string;
  /** Turns a count into words. By default the number as the page's language writes it. */
  formatValue?: (value: number) => string;
  summarize?: ChartSummarize;
  /** @default 1 */
  color?: ChartColor;
  /** The chosen stage's key: the rest step back. */
  value?: string | null;
  /** Makes each stage a button; runs with its key, or `null` when the chosen one is pressed again. */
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
  /** On the chart; a stage is `<id>-stage-<key>`. */
  'data-testid'?: string;
};

// The neck's height between two stages, in points: the recipe's `h-6`.
const neckTall = 24;

/** Stages that narrow in order, each bar as wide as its count against the first, the share kept from one to the next between them. */
export function FunnelChart<Row extends ChartRecord<Row>>({
  rows, x, y, keyField, label: ownLabel, title, description, formatValue: givenFormat, summarize, color = 1,
  value, onChange, defaultValue, bind, size = 'md', isLoading = false, error, emptyLabel, emptyHint, onRetry, retryLabel, className, 'data-testid': testId,
}: FunnelChartProps<Row>) {
  const label = (ownLabel ?? title) as string;
  const own = useLocal<string | null>(defaultValue ?? null);
  const isOwn = value === undefined && defaultValue !== undefined;
  const selected = bind ? bind.value : isOwn ? own.value : value;
  const onSelect = bind ? (key: string | null) => { bind.set(key); onChange?.(key); } : isOwn ? (key: string | null) => { own.set(key); onChange?.(key); } : onChange;
  const { language } = useView().env;
  const formatValue = givenFormat ?? numberIn(language);
  const percent = { format: numberFormat(language, { isPercent: true, maximumFractionDigits: 0 }) };
  // A missing count (NaN) keeps its place as a gap; a negative one is left out.
  const data = (rows as readonly ChartRow[]).filter(row => !(numberOf(row, y) < 0));
  const keys = keysOf(data, keyField ?? x);
  const counts = data.map(row => numberOf(row, y));
  const first = counts[0] ?? 0;
  const known = counts.flatMap((count, index) => (Number.isFinite(count) ? [index] : []));
  const widest = Math.max(0, ...known.map(index => counts[index]));
  const role = roleOf(color);
  const chosen = keys.indexOf(selected ?? '');
  const kept = (index: number) => (index > 0 && counts[index - 1] > 0 && Number.isFinite(counts[index]) ? counts[index] / counts[index - 1] : undefined);
  // The largest share lost between two stages; none when no stage falls.
  const drop = counts.reduce<{ at: number; share: number } | undefined>((most, _, index) => {
    const share = kept(index);
    return share === undefined || share >= 1 || (most && 1 - share <= most.share) ? most : { at: index, share: 1 - share };
  }, undefined);
  const [head, tail] = [known[0], known[known.length - 1]];
  const isCompact = size === 'xs';
  // A drawing keeps its viewBox's shape, so the necks are drawn in points across the measured width.
  const list = useElement();
  const wide = list.box?.width ?? 0;

  const stages = data.map((row, index) => {
    const share = widest > 0 ? counts[index] / widest : 0;
    const isBack = chosen >= 0 && chosen !== index;
    const step = kept(index);
    const isGap = !Number.isFinite(counts[index]);
    const words = [
      isGap ? textOf(row, x) : `${textOf(row, x)}: ${formatValue(counts[index])}`,
      ...(step !== undefined ? [liuliText('@liuli.chart.ofPrevious', { share: percent.format(step) })] : []),
      ...(index > 1 && first > 0 ? [liuliText('@liuli.chart.ofFirst', { share: percent.format(counts[index] / first) })] : []),
    ].join(', ');
    const next = counts[index + 1];
    const half = wide / 2;
    const body = [
      !isCompact && (
        <view key="head" aria-hidden className={r.head.base}>
          <text className={cx(r.name.base, chosen === index && r.name.chosen)}>{textOf(row, x)}</text>
          <text className={r.count.base}>{isGap ? '' : formatValue(counts[index])}</text>
        </view>
      ),
      <view key="track" aria-hidden className={cx(r.track.base, r.track.size[size])}>
        {!isGap && <view className={cx(r.bar.base, r.motion.base)} style={{ width: `${Math.max(share * 100, 0.5)}%`, backgroundColor: isBack ? `${role}/30` : role }} />}
      </view>,
      !isGap && next !== undefined && Number.isFinite(next) && widest > 0 && !isCompact && wide > 0 && (
        <view key="step" aria-hidden className={r.step.base}>
          <vector
            paths={[{ key: 'neck', d: `M${half * (1 - share)} 0H${half * (1 + share)}L${half * (1 + next / widest)} ${neckTall}H${half * (1 - next / widest)}Z`, fill: `${role}/12` }]}
            viewBox={[0, 0, wide, neckTall]}
            className={r.neck.base}
          />
          {kept(index + 1) !== undefined && <text className={r.kept.base}>{percent.format(kept(index + 1)!)}</text>}
        </view>
      ),
    ];
    if (!onSelect) return <view key={keys[index]} role="listitem" aria-label={words} className={r.stage.base}>{body}</view>;
    return (
      <button key={keys[index]} aria-label={words} aria-pressed={chosen === index} onClick={() => onSelect(chosen === index ? null : keys[index])}
        data-testid={testId === undefined ? undefined : `${testId}-stage-${keys[index]}`} className={cx(r.stage.base, r.stage.pressable)}>
        {body}
      </button>
    );
  });

  return (
    <Chart
      label={label}
      title={title}
      description={description}
      summary={(summarize ?? summarizeFacts)({
        kind: 'funnel', count: data.length, series: [],
        stages: known.length > 1 && counts[head] > 0 ? {
          first: textOf(data[head], x), last: textOf(data[tail], x), kept: percent.format(counts[tail] / counts[head]),
          drop: drop && { after: textOf(data[drop.at - 1], x), share: percent.format(drop.share) },
        } : undefined,
      })}
      size={isLoading || error !== undefined || !data.length ? size : 'fit'}
      isLoading={isLoading}
      plotShape="bars"
      error={error}
      onRetry={onRetry}
      retryLabel={retryLabel}
      emptyHint={emptyHint}
      isEmpty={!data.length || widest === 0}
      emptyLabel={emptyLabel}
      className={className}
      data-testid={testId}
    >
      <view ref={list} role={onSelect ? undefined : 'list'} aria-label={onSelect ? undefined : label} className={r.stages.base}>{stages}</view>
    </Chart>
  );
}
