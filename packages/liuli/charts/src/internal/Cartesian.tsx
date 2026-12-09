import { cx, dateParts, fromDateParts, useElement, type Child } from '@lingxia/view';
import { niceTicks } from './geometry';

import type { ChartScale } from '../data';

/** A numeric axis: round ticks over the range that holds `values`, or over `bounds` when given. */
export interface CartesianAxis {
  ticks: readonly number[];
  range: readonly [number, number];
  /** A value's place along the axis, 0 at the start (or the bottom) to 1, inside the pad. */
  share: (value: number) => number;
  /** A time axis's calendar unit, which says how its ticks are written. */
  unit?: CartesianTimeUnit;
}

export type CartesianTimeUnit = 'second' | 'minute' | 'hour' | 'day' | 'week' | 'month' | 'year';

export interface CartesianAxisOptions {
  /** The range to show instead of the data's. */
  bounds?: readonly [number, number];
  /** The share of the plot left on either side of the data, so a mark on the edge of the range is drawn whole. @default 0.04 */
  pad?: number;
  /** @default 'linear' */
  kind?: ChartScale;
  /** A time axis's zone: its days and months start at midnight there. */
  timeZone?: string;
}

const lg = Math.log10;
const power = (exponent: number) => Number(`1e${exponent}`);

/** Powers of ten over the decades that hold the values; over two decades or fewer, 2 and 5 of each as well. */
function logTicks(low: number, high: number): { ticks: number[]; range: [number, number] } {
  let [first, last] = [Math.floor(lg(low) + 1e-9), Math.ceil(lg(high) - 1e-9)];
  if (last === first) last++;
  const steps = last - first <= 2 ? [1, 2, 5] : [1];
  const ticks = Array.from({ length: last - first + 1 }, (_, index) => first + index)
    .flatMap(exponent => steps.map(step => step * power(exponent)))
    .filter(tick => tick <= power(last) * (1 + 1e-9));
  return { ticks, range: [power(first), power(last)] };
}

const day = 86_400_000;
// Each unit's rough length and the steps of it a scale may take, smallest first.
const units: readonly [CartesianTimeUnit, number, readonly number[]][] = [
  ['second', 1000, [1, 5, 15, 30]], ['minute', 60_000, [1, 5, 15, 30]], ['hour', 3_600_000, [1, 3, 6, 12]],
  ['day', day, [1, 2]], ['week', day * 7, [1, 2]], ['month', day * 30.44, [1, 3, 6]], ['year', day * 365.25, [1, 2, 5, 10, 20, 50, 100]],
];

/** Instants on round calendar units in `timeZone`, about `target` of them between `low` and `high`. */
function timeTicks(low: number, high: number, target: number, timeZone: string): { ticks: number[]; unit: CartesianTimeUnit } {
  const span = Math.max(1000, high - low);
  const [unit, , step] = units.flatMap(([name, length, steps]) => steps.map(each => [name, length * each, each] as const))
    .find(([, length]) => span / length <= target) ?? ['year', 0, Math.ceil(span / (day * 365.25 * target))];
  const at = dateParts(low, { timeZone });
  const floor = (value: number) => Math.floor(value / step) * step;
  // The first round instant at or before `low`; the k-th tick rolls its unit on by k steps.
  const start = {
    second: { year: at.year, month: at.month, day: at.day, hour: at.hour, minute: at.minute, second: floor(at.second) },
    minute: { year: at.year, month: at.month, day: at.day, hour: at.hour, minute: floor(at.minute) },
    hour: { year: at.year, month: at.month, day: at.day, hour: floor(at.hour) },
    day: { year: at.year, month: at.month, day: at.day },
    week: { year: at.year, month: at.month, day: at.day - (at.dayOfWeek - 1) },
    month: { year: at.year, month: floor(at.month - 1) + 1, day: 1 },
    year: { year: floor(at.year), month: 1, day: 1 },
  }[unit];
  const field = ({ second: 'second', minute: 'minute', hour: 'hour', day: 'day', week: 'day', month: 'month', year: 'year' } as const)[unit];
  const by = unit === 'week' ? step * 7 : step;
  const ticks: number[] = [];
  for (let index = 0; index < 400; index++) {
    const tick = fromDateParts({ ...start, [field]: (start[field as keyof typeof start] ?? 0) + index * by }, { timeZone });
    if (tick > high) break;
    if (tick >= low) ticks.push(tick);
  }
  return { ticks, unit };
}

export function cartesianAxis(values: readonly number[], target: number, { bounds, pad = 0.04, kind = 'linear', timeZone = 'UTC' }: CartesianAxisOptions = {}): CartesianAxis {
  const finite = values.filter(value => Number.isFinite(value) && (kind !== 'log' || value > 0));
  const low = bounds?.[0] ?? (finite.length ? Math.min(...finite) : kind === 'log' ? 1 : 0);
  const high = bounds?.[1] ?? (finite.length ? Math.max(...finite) : kind === 'log' ? 10 : 1);
  const within = (ticks: readonly number[], [from, to]: readonly [number, number]) => ticks.filter(tick => tick >= from - Math.abs(from) * 1e-9 - 1e-9 && tick <= to + Math.abs(to) * 1e-9 + 1e-9);
  const along = (from: number, to: number, place: (value: number) => number) => (value: number) => pad + (1 - 2 * pad) * (to > from ? (place(value) - place(from)) / (place(to) - place(from)) : 0.5);
  if (kind === 'log') {
    const { ticks, range } = logTicks(low, Math.max(high, low));
    const [from, to] = bounds ?? range;
    // Nothing at or below zero has a place on a log scale: it sits at the start.
    return { ticks: within(ticks, [from, to]), range: [from, to], share: along(from, to, value => lg(value > 0 ? value : from)) };
  }
  if (kind === 'time') {
    const [from, to] = [low, Math.max(high, low)];
    const { ticks, unit } = timeTicks(from, to, target, timeZone);
    return { ticks, range: [from, to], share: along(from, to, value => value), unit };
  }
  const { ticks, range } = niceTicks([low, high], target);
  const [from, to] = bounds ?? range;
  return { ticks: within(ticks, [from, to]), range: [from, to], share: along(from, to, value => value) };
}

const timeFormats = new Map<string, Intl.DateTimeFormat>();
/** An instant in full for a readout: its date, and its time when the scale runs in hours or less. */
export function timeValueFormat(language: string, unit: CartesianTimeUnit, timeZone: string): (value: number) => string {
  const hasTime = unit === 'second' || unit === 'minute' || unit === 'hour';
  const key = `${language}|full-${hasTime}|${timeZone}`;
  if (!timeFormats.has(key)) timeFormats.set(key, new Intl.DateTimeFormat(language, { dateStyle: 'medium', ...(hasTime ? { timeStyle: 'short' as const } : {}), timeZone }));
  const intl = timeFormats.get(key)!;
  return value => intl.format(value);
}

/** A time axis's tick in the page's language: "14:30", "Mar 4", "Mar", and the year where a year turns. */
export function timeTickFormat(language: string, unit: CartesianTimeUnit, timeZone: string): (value: number) => string {
  const options: Record<CartesianTimeUnit, Intl.DateTimeFormatOptions> = {
    second: { hour: 'numeric', minute: '2-digit', second: '2-digit' },
    minute: { hour: 'numeric', minute: '2-digit' },
    hour: { hour: 'numeric', minute: '2-digit' },
    day: { month: 'short', day: 'numeric' },
    week: { month: 'short', day: 'numeric' },
    month: { month: 'short' },
    year: { year: 'numeric' },
  };
  const intl = (kind: CartesianTimeUnit | 'turn') => {
    const key = `${language}|${kind}|${timeZone}`;
    if (!timeFormats.has(key)) timeFormats.set(key, new Intl.DateTimeFormat(language, { ...(kind === 'turn' ? { year: 'numeric' } : options[kind]), timeZone }));
    return timeFormats.get(key)!;
  };
  // January's tick names its year, so a scale of months says which year each is in.
  return value => (unit === 'month' && dateParts(value, { timeZone }).month === 1 ? intl('turn') : intl(unit)).format(value);
}

const percent = (share: number) => `${Math.round(share * 10000) / 100}%` as const;

export const cartesianRecipe = {
  column: 'grow',
  titles: 'flex-row justify-between gap-4 pb-1',
  frame: 'grow flex-row items-stretch',
  yScale: 'relative shrink-0 pe-2',
  endScale: 'relative shrink-0 ps-2',
  ghost: 'h-0 overflow-hidden items-end',
  endGhost: 'h-0 overflow-hidden items-start',
  tick: 'text-footnote text-muted tabular-nums whitespace-nowrap',
  yTick: 'absolute end-2 -translate-y-1/2',
  endTick: 'absolute start-2 -translate-y-1/2',
  plot: 'relative grow basis-0 min-w-0',
  grid: 'absolute inset-0',
  hairline: 'absolute start-0 end-0 h-px bg-line',
  upright: 'absolute top-0 bottom-0 w-px bg-line',
  xRow: 'flex-row pt-2',
  xTrack: 'relative grow basis-0 min-w-0 h-5',
  xTick: 'absolute top-0',
  // The longest category name, unseen: its width sets how many names fit side by side.
  xGhost: 'absolute top-0 opacity-0',
  title: 'text-caption text-muted',
  xTitle: 'self-end pt-1',
} as const;

/** A scale's ticks, how it writes them and what it measures. */
export interface CartesianScale {
  axis: CartesianAxis;
  format: (value: number) => string;
  title?: string;
}

/** A label along the x axis at a share of the plot's width. */
export interface CartesianLabel {
  share: number;
  text: string;
  /** A category's name, centered under its slot; a tick's label leans in at the plot's ends. */
  isCentered?: boolean;
}

// More x labels than this crowd a phone's width; past it every second or third is written, each line still drawn.
const maxXLabels = 5;

/** The x labels for a numeric axis: one at each tick, or at every few once there are many. */
export function numericLabels(axis: CartesianAxis, format: (value: number) => string): CartesianLabel[] {
  const every = Math.ceil(axis.ticks.length / maxXLabels);
  return axis.ticks.flatMap((tick, index) => (index % every === 0 ? [{ share: axis.share(tick), text: format(tick) }] : []));
}

/** A scale's labels, unseen, giving its column the width of the widest; the column adds the gap to the plot. */
function Ghost({ scale, side }: { scale: CartesianScale; side: 'start' | 'end' }) {
  const r = cartesianRecipe;
  return (
    <view className={side === 'start' ? r.ghost : r.endGhost}>
      {scale.axis.ticks.map(tick => <text key={`g${tick}`} className={r.tick}>{scale.format(tick)}</text>)}
    </view>
  );
}

function Scale({ scale, side }: { scale: CartesianScale; side: 'start' | 'end' }) {
  const r = cartesianRecipe;
  return (
    <view aria-hidden className={side === 'start' ? r.yScale : r.endScale}>
      {/* The labels, unseen, give the column its width; the placed ones are out of the flow. */}
      <Ghost scale={scale} side={side} />
      {scale.axis.ticks.map(tick => (
        <text key={`y${tick}`} className={cx(r.tick, side === 'start' ? r.yTick : r.endTick)} style={{ top: percent(1 - scale.axis.share(tick)) }}>{scale.format(tick)}</text>
      ))}
    </view>
  );
}

interface CartesianPlotProps {
  /** The scale down the start; its ticks draw the hairlines across. */
  y: CartesianScale;
  /** A second scale down the end, for marks measured in another unit. */
  end?: CartesianScale;
  /** With a numeric x axis: a hairline up from each of its ticks. */
  x?: CartesianAxis;
  hasScales?: boolean;
  /** The drawing and anything over it, each filling the plot. */
  children: Child | readonly Child[];
}

/** The y scales down the sides, hairlines at the ticks, and the plot between. */
export function CartesianPlot({ y, end, x, hasScales = true, children }: CartesianPlotProps) {
  const r = cartesianRecipe;
  const hasTitles = hasScales && (y.title !== undefined || end?.title !== undefined);
  return (
    <view className={r.column}>
      {hasTitles && (
        <view aria-hidden className={r.titles}>
          <text className={r.title}>{y.title ?? ''}</text>
          {end?.title !== undefined && <text className={r.title}>{end.title}</text>}
        </view>
      )}
      <view className={r.frame}>
        {hasScales && <Scale scale={y} side="start" />}
        <view className={r.plot}>
          <view aria-hidden className={r.grid}>
            {y.axis.ticks.map(tick => <view key={`h${tick}`} className={r.hairline} style={{ top: percent(1 - y.axis.share(tick)) }} />)}
            {x?.ticks.map(tick => <view key={`v${tick}`} className={r.upright} style={{ left: percent(x.share(tick)) }} />)}
          </view>
          {children}
        </view>
        {hasScales && end && <Scale scale={end} side="end" />}
      </view>
    </view>
  );
}

// The least space between two category names.
const categoryGap = 8;
// Category names written before the track is measured, at most this many.
const unmeasured = 6;

/**
 * The x labels under the plot, inset by the scales' widths so each sits under its place. Category names
 * (every label centered in its slot, given for every slot) are written one by one while the longest fits its
 * slot, and every second, third and so on once measured that it does not.
 */
export function CartesianXAxis({ y, end, labels, title }: { y: CartesianScale; end?: CartesianScale; labels: readonly CartesianLabel[]; title?: string }) {
  const r = cartesianRecipe;
  const track = useElement();
  const widest = useElement();
  const isCategory = labels.length > 1 && labels.every(label => label.isCentered);
  const longest = isCategory ? labels.reduce((a, b) => (b.text.length > a.text.length ? b : a)).text : '';
  const [width, tick] = [track.box?.width ?? 0, widest.box?.width ?? 0];
  const pitch = isCategory ? Math.abs(labels[1].share - labels[0].share) * width : 0;
  const every = !isCategory ? 1
    : width > 0 && tick > 0 ? Math.max(1, Math.ceil((tick + categoryGap) / Math.max(1, pitch)))
      : Math.ceil(labels.length / unmeasured);
  return (
    <view aria-hidden>
      <view className={r.xRow}>
        <view className={r.yScale}><Ghost scale={y} side="start" /></view>
        <view ref={track} className={r.xTrack}>
          {isCategory && <text ref={widest} className={cx(r.tick, r.xGhost)}>{longest}</text>}
          {labels.filter((_, index) => index % every === 0).map((label, index) => {
            // Centered under its place; one near an end of the plot starts or ends there instead.
            const lean = label.isCentered ? '-50%' : label.share < 0.08 ? '0%' : label.share > 0.92 ? '-100%' : '-50%';
            return <text key={`x${index}`} className={cx(r.tick, r.xTick)} style={{ left: percent(label.share), translate: [lean, 0] }}>{label.text}</text>;
          })}
        </view>
        {end && <view className={r.endScale}><Ghost scale={end} side="end" /></view>}
      </view>
      {title !== undefined && <text className={cx(r.title, r.xTitle)}>{title}</text>}
    </view>
  );
}
