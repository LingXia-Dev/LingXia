import { cx, useElement, useId, useView, type Child, type VectorPath } from '@lingxia/view';
import { amount } from '../internal/amount';
import { SpinnerMark } from '../internal/spinner';
import { progressRecipe as r } from './Progress.recipe';
import { dataOf } from '../internal/data';

export type ProgressShape = 'bar' | 'ring';
export type ProgressBarSize = 'sm' | 'md';
export type ProgressRingSize = 'sm' | 'md' | 'lg';
/** What the progress stands for: `success` for a goal met, `warning` for a limit near, `danger` for a limit passed. */
export type ProgressTone = 'accent' | 'success' | 'warning' | 'danger';
export type SpinnerSize = 'sm' | 'md' | 'lg' | 'xl';
/** `muted` beside quiet text; `on-media` over a picture or a video. */
export type SpinnerTone = 'accent' | 'muted' | 'on-media';

/** A transfer's progress as Logic streams it: bytes `loaded` of `total`, and `fraction` from 0 to 1 while the total is known. */
export interface TransferProgress {
  readonly loaded: number;
  readonly total?: number;
  readonly fraction?: number;
}

/** The amount as numbers, or as a transfer's progress; not both. */
export type ProgressAmount =
  | {
      /** The amount done, from 0 to `max`. Leave it out while the amount is unknown. */
      value?: number;
      /** @default 100 */
      max?: number;
      progress?: never;
    }
  | {
      /**
       * A transfer's latest progress, such as a streaming `useAction(...).value`: determinate while it has a `fraction`, unknown while
       * it has none or is `null` before the first value. The accessible value is in bytes when the total is known.
       */
      progress: TransferProgress | null;
      value?: never;
      max?: never;
    };

/** A bar, or a ring where a bar has no room. Marks and a drawn label are the bar's. */
export type ProgressProps = ProgressAmount & ProgressCommonProps & (ProgressBarProps | ProgressRingProps);

/** A fixed point on the bar: a goal, a limit, a quarter. */
export interface ProgressMark {
  /** Where, on the same scale as `value`. */
  value: number;
  /** Drawn under the mark and read after the bar's value: "Goal", "Free tier". */
  label?: string;
}

interface ProgressCommonProps {
  /** The accessible name: what is in progress ("Uploading photos"). A bar draws it above the track; a ring does not. */
  label: string;
  /** The amount as the app words it ("3 of 8 files"): read in place of a percentage, drawn after a bar's label and in a ring's middle at `md` and `lg`. */
  valueLabel?: string;
  /** The fill's colour, for a meter: storage, a quota, a goal. Say the state in `valueLabel` too. @default 'accent' */
  tone?: ProgressTone;
  className?: string;
  /** On the element that reports the progress. */
  'data-testid'?: string;
}

interface ProgressBarProps {
  /** @default 'bar' */
  shape?: 'bar';
  /** Hides the label row; `label` stays the name. @default false */
  isLabelHidden?: boolean;
  /** The track's thickness; a ring is 24, 48 or 80 px. @default 'md' */
  size?: ProgressBarSize;
  /** Fixed points on a bar with a known amount, in increasing order; they show whether the fill has passed them or not. */
  marks?: readonly ProgressMark[];
}

interface ProgressRingProps {
  /** A ring: for a tile, a row or a button where a bar has no room. */
  shape: 'ring';
  isLabelHidden?: never;
  /** 24, 48 or 80 px; `sm` has no room for words. */
  size?: ProgressRingSize;
  marks?: never;
}

// A dash is three track heights, up to 12 dashes; past that they lengthen with the track.
const dashLength = { sm: 12, md: 24 } as const satisfies Record<ProgressBarSize, number>;
const mostDashes = 12;
const keys = (count: number) => Array.from({ length: count }, (_, index) => `dash-${index}`);

/** Whole dashes, half a dash apart, that fill `width` exactly. */
function dashesFor(width: number, size: ProgressBarSize) {
  const count = Math.min(mostDashes, Math.max(1, Math.round((width + dashLength[size] / 2) / (1.5 * dashLength[size]))));
  return { count, dash: (2 * width) / (3 * count - 1) };
}

/** How much of a task is done, as a bar or a ring, or that it is running when the amount is unknown. */
export function Progress(props: ProgressProps) {
  return props.shape === 'ring' ? <Ring {...props} /> : <Bar {...props} />;
}

function Bar({
  label,
  isLabelHidden = false,
  value,
  max: ownMax = 100,
  progress,
  valueLabel,
  size = 'md',
  tone = 'accent',
  marks,
  className,
  'data-testid': testId, shape: _, ...attributes
}: ProgressProps & { shape?: 'bar' }) {
  const marksId = useId();
  const { now, max } = amount(value, ownMax, progress);
  const track = useElement();
  const direction = useView().env.direction === 'rtl' ? 'rtl' : 'ltr';
  // Nothing until the track is measured, so no other pattern shows first.
  const width = now === undefined ? track.box?.width ?? 0 : 0;
  const { count, dash } = dashesFor(width, size as ProgressBarSize);
  const shownMarks = now === undefined ? [] : (marks ?? []).filter(mark => mark.value >= 0 && mark.value <= max);
  const hasMarkLabels = shownMarks.some(mark => mark.label !== undefined);
  // Each mark sits in a zero-width seat after a spacer from the previous one, so it lands on its value in either direction.
  const seats = (draw: (mark: ProgressMark) => Child) => shownMarks.flatMap((mark, index) => {
    const at = (mark.value / max) * 100;
    const before = index === 0 ? 0 : (shownMarks[index - 1].value / max) * 100;
    const edge = mark.value <= 0 ? 'start' : mark.value >= max ? 'end' : 'middle';
    return [
      <view key={`gap-${index}`} style={{ width: `${at - before}%` }} />,
      <view key={`mark-${index}`} className={cx(r.seat.base, r.seat.edge[edge])}>{draw(mark)}</view>,
    ];
  });
  return (
    <view className={cx(r.root.base, className)}>
      {!isLabelHidden && (
        // The bar carries the label and the value, so the row is not read again.
        <view aria-hidden className={r.header.base}>
          <text className={r.label.base}>{label}</text>
          {valueLabel !== undefined && now !== undefined && <text className={r.value.base}>{valueLabel}</text>}
        </view>
      )}
      <view
        role="progressbar"
        aria-label={label}
        aria-valuenow={now}
        aria-valuemin={now === undefined ? undefined : 0}
        aria-valuemax={now === undefined ? undefined : max}
        aria-valuetext={now === undefined ? undefined : valueLabel}
        aria-describedby={hasMarkLabels ? marksId : undefined}
        data-testid={testId} {...dataOf(attributes)}
        ref={track}
        className={cx(r.track.base, r.track.size[size as ProgressBarSize])}
      >
        {now === undefined ? (
          width > 0 && (
            // One period wide, so the march moves one period whatever the dash length. The extra dash
            // enters as it marches; still, it lies past the clipped end.
            <view className={r.dashes.march[direction]} style={{ width: 1.5 * dash }}>
              <view className={r.dashes.row} style={{ width: width + 1.5 * dash, gap: dash / 2 }}>
                {keys(count + 1).map(key => <view key={key} className={cx(r.dashes.dash, r.fill.tone[tone])} style={{ width: dash }} />)}
              </view>
            </view>
          )
        ) : (
          <view className={cx(r.fill.base, r.fill.tone[tone], r.fill.determinate)} style={{ width: `${(now / max) * 100}%` }} />
        )}
        {shownMarks.length > 0 && (
          <view aria-hidden className={r.notches.base}>
            {seats(mark => <view className={cx(r.notch.base, now !== undefined && now >= mark.value ? r.notch.passed : r.notch.ahead)} />)}
          </view>
        )}
      </view>
      {hasMarkLabels && (
        // Read once, after the value, as the bar's description.
        <view id={marksId} aria-hidden className={r.markLabels.base}>
          {seats(mark => mark.label !== undefined && <text className={r.markLabel.base}>{mark.label}</text>)}
        </view>
      )}
    </view>
  );
}

const box = [0, 0, 24, 24] as const;
const side = { sm: 24, md: 48, lg: 80 } as const satisfies Record<ProgressRingSize, number>;
// A thinner stroke on a larger ring keeps the weight even across sizes.
const weight = { sm: 3, md: 2.5, lg: 2 } as const satisfies Record<ProgressRingSize, number>;
const radius = 10;
const stroke = (d: string, width: number): VectorPath[] => [{ d, fill: 'none', stroke: 'currentColor', strokeWidth: width, strokeLinecap: 'round' }];
const circle = `M12 ${12 - radius}a${radius} ${radius} 0 1 1 0 ${2 * radius}a${radius} ${radius} 0 1 1 0 ${-2 * radius}`;

/** An arc from twelve o'clock, clockwise, over `part` of the ring. */
function arc(part: number): string {
  if (part >= 1) return circle;
  const angle = 2 * Math.PI * part;
  const x = 12 + radius * Math.sin(angle);
  const y = 12 - radius * Math.cos(angle);
  return `M12 ${12 - radius}A${radius} ${radius} 0 ${part > 0.5 ? 1 : 0} 1 ${x.toFixed(3)} ${y.toFixed(3)}`;
}

function Ring({ label, value, max: ownMax = 100, progress, valueLabel, size = 'md', tone = 'accent', className, 'data-testid': testId, shape: _, ...attributes }: ProgressProps & { shape: 'ring' }) {
  const { now, max } = amount(value, ownMax, progress);
  const ringSize = size as ProgressRingSize;
  const words = useElement();
  const hasWords = ringSize !== 'sm' && now !== undefined && valueLabel !== undefined;
  // The words stay in the middle while their box fits inside the stroke; at large text they move beside the ring.
  const hole = (side[ringSize] * (2 * radius - weight[ringSize])) / 24;
  const inside = words.box === null || Math.hypot(words.box.width, words.box.height) <= hole;
  const text = hasWords && <text aria-hidden className={cx(r.ringValue.base, r.ringValue.size[ringSize])}>{valueLabel}</text>;
  return (
    <view
      role="progressbar"
      aria-label={label}
      aria-valuenow={now}
      aria-valuemin={now === undefined ? undefined : 0}
      aria-valuemax={now === undefined ? undefined : max}
      aria-valuetext={now === undefined ? undefined : valueLabel}
      data-testid={testId} {...dataOf(attributes)}
      className={cx(r.ring.root, className)}
    >
      <view className={cx(r.ring.base, r.ring.size[ringSize])}>
        {now === undefined ? (
          // The unknown amount is Spinner's mark, over the ring's own track.
          <SpinnerMark ring="line" className={cx(r.ring.spinner, r.ring.tone[tone])} />
        ) : (
          <>
            <vector aria-hidden paths={stroke(circle, weight[ringSize])} viewBox={box} className={r.ring.track} />
            {now > 0 && <vector aria-hidden paths={stroke(arc(now / max), weight[ringSize])} viewBox={box} className={cx(r.ring.fill, r.ring.tone[tone])} />}
          </>
        )}
        {hasWords && <text aria-hidden ref={words} className={cx(r.ringValue.base, r.ringValue.size[ringSize], r.ringValue.ghost)}>{valueLabel}</text>}
        {inside && text}
      </view>
      {!inside && text}
    </view>
  );
}

export interface SpinnerProps {
  /** The accessible name: what is loading, drawn under the ring unless `isLabelHidden`. */
  label: string;
  /** Draws the ring alone, the label read only: for a spinner inside a control or a row. Leave the label shown for a page, a panel or a list that has room to say what. @default false */
  isLabelHidden?: boolean;
  /** 16, 24, 32 or 48 px; `xl` for a whole page or a media frame that is loading. @default 'md' */
  size?: SpinnerSize;
  /** @default 'accent' */
  tone?: SpinnerTone;
  className?: string;
  'data-testid'?: string;
}

/** A spinning arc for a wait whose length is unknown. */
export function Spinner({ label, isLabelHidden = false, size = 'md', tone = 'accent', className, 'data-testid': testId, ...attributes }: SpinnerProps) {
  return (
    <view role="progressbar" aria-label={label} data-testid={testId} {...dataOf(attributes)} className={cx(!isLabelHidden && r.loading.base, className)}>
      <SpinnerMark ring={tone === 'on-media' ? 'on-media/30' : undefined} className={cx(r.spinner.base, r.spinner.tone[tone], r.spinner.size[size])} />
      {/* Read once, as the name; the drawn words are for the eye. */}
      {!isLabelHidden && <text aria-hidden className={cx(r.loading.label, r.loading.tone[tone])}>{label}</text>}
    </view>
  );
}
