import type { ProgressBarSize, ProgressRingSize, ProgressTone, SpinnerSize, SpinnerTone } from './Progress';

export const progressParts = {
  root: 'view',
  header: 'view',
  label: 'text',
  value: 'text',
  track: 'view',
  fill: 'view',
  dashes: 'view',
  notches: 'view',
  seat: 'view',
  notch: 'view',
  markLabels: 'view',
  markLabel: 'text',
  ring: 'view',
  ringValue: 'text',
  spinner: 'view',
  loading: 'view',
} as const;

/** Progress and Spinner classes by part. A bar's fill width is the one value set inline. */
export const progressRecipe = {
  root: {
    base: 'gap-1.5',
  },
  header: {
    base: 'flex-row flex-wrap items-baseline justify-between gap-x-3 gap-y-0.5',
  },
  label: {
    // From nothing, but never under its longest word: that is what puts a long value under it.
    base: 'grow basis-0 max-w-full text-footnote font-medium text-text break-words',
  },
  value: {
    base: 'text-footnote text-muted tabular-nums',
  },
  track: {
    base: 'relative self-stretch overflow-hidden rounded-full bg-line',
    size: { sm: 'h-1', md: 'h-2' } satisfies Record<ProgressBarSize, string>,
  },
  fill: {
    base: 'h-full rounded-full',
    tone: { accent: 'bg-accent', success: 'bg-success-mark', warning: 'bg-warning-mark', danger: 'bg-danger-mark' } satisfies Record<ProgressTone, string>,
    determinate: 'transition-layout duration-base ease-standard',
  },
  /**
   * An unknown amount: dashes with half a dash between, a pattern no value draws, starting and ending
   * on a whole dash. With motion, a box one period wide marches the row in the reading direction.
   */
  dashes: {
    row: 'h-full flex-row',
    march: { ltr: 'h-full motion-safe:animate-progress-march', rtl: 'h-full motion-safe:animate-progress-march-rtl' },
    dash: 'h-full shrink-0 rounded-full',
  },
  /** Over the track, the full height of it; each notch on its value. */
  notches: {
    base: 'absolute inset-0 flex-row',
  },
  /** A zero-width seat: the notch and its label center on the value; at an end they keep inside. */
  seat: {
    base: 'w-0 h-full',
    edge: { start: 'items-start', middle: 'items-center', end: 'items-end' },
  },
  /** A cut through the fill where it has passed the mark, a stroke on the bare track ahead of it. */
  notch: {
    base: 'w-0.5 h-full shrink-0',
    passed: 'bg-surface-raised',
    ahead: 'bg-muted',
  },
  markLabels: {
    base: 'flex-row -mt-0.5',
  },
  markLabel: {
    base: 'text-caption text-muted whitespace-nowrap tabular-nums',
  },
  /** A ring: the track in the line role, as the bar's, the arc in the tone. */
  ring: {
    /** The ring, and the words beside it when they outgrow its middle. */
    root: 'shrink-0 flex-row items-center gap-2',
    base: 'relative shrink-0 items-center justify-center',
    size: { sm: 'size-6', md: 'size-12', lg: 'size-20' } satisfies Record<ProgressRingSize, string>,
    track: 'absolute inset-0 size-full text-line',
    fill: 'absolute inset-0 size-full',
    spinner: 'absolute inset-0 size-full motion-safe:animate-spin',
    tone: { accent: 'text-accent', success: 'text-success-mark', warning: 'text-warning-mark', danger: 'text-danger-mark' } satisfies Record<ProgressTone, string>,
  },
  /** The app's words in a ring's middle. */
  ringValue: {
    base: 'font-semibold text-text tabular-nums',
    size: { sm: '', md: 'text-caption', lg: 'text-callout' } satisfies Record<ProgressRingSize, string>,
    /** An unseen copy on one line, measured against the ring's middle. */
    ghost: 'absolute text-transparent whitespace-nowrap',
  },
  spinner: {
    base: 'motion-safe:animate-spin',
    tone: { accent: 'text-accent', neutral: 'text-muted', 'on-media': 'text-on-media' } satisfies Record<SpinnerTone, string>,
    size: { sm: 'size-4', md: 'size-6', lg: 'size-8', xl: 'size-12' } satisfies Record<SpinnerSize, string>,
  },
  /** A Spinner that shows its label: the ring over the words, centered. */
  loading: {
    base: 'max-w-full items-center gap-2',
    label: 'max-w-full text-footnote text-center break-words',
    tone: { accent: 'text-muted', neutral: 'text-muted', 'on-media': 'text-on-media' } satisfies Record<SpinnerTone, string>,
  },
} as const;
