import type { SliderSize, SliderVariant } from './Slider';

export const sliderParts = {
  root: 'view',
  header: 'view',
  label: 'text',
  value: 'text',
  control: 'slider',
  marks: 'view',
  mark: 'view',
  tick: 'view',
  markLabel: 'text',
  description: 'text',
  held: 'view',
  bubbleRow: 'view',
  bubbleSeat: 'view',
  bubble: 'view',
  bubbleText: 'text',
} as const;

/**
 * Label row, slider, help text. The thumb is a white capsule with a hairline, as the system's
 * is, and grows a little under a finger; of glass, it swells into a clear lens. The
 * range uses `accent-solid`, which holds 3:1 against both the surface and the knob. The primitive sets
 * the track ends in by half the thumb; the control's negative margin lines them up with the label.
 */
export const sliderRecipe = {
  root: {
    base: 'gap-1',
    variant: { standalone: '', row: 'self-stretch px-4 pt-2.5 pb-1.5' } satisfies Record<SliderVariant, string>,
  },
  header: {
    base: 'flex-row items-baseline justify-between gap-3',
  },
  label: {
    base: 'text-text',
    variant: { standalone: 'text-footnote font-medium', row: 'text-body' } satisfies Record<SliderVariant, string>,
    disabled: 'text-faint',
    hidden: 'sr-only',
  },
  value: {
    base: 'tabular-nums text-muted transition-opacity duration-fast ease-standard',
    /** The bubble says it while the thumb is held. */
    held: 'opacity-0',
    variant: { standalone: 'text-footnote', row: 'text-body' } satisfies Record<SliderVariant, string>,
  },
  control: {
    base: 'p-0 text-accent track:rounded-full track:bg-line range:rounded-full range:bg-accent-solid secondary:rounded-full secondary:bg-line-strong/50 contrast-more:secondary:bg-line-strong thumb:rounded-full thumb:bg-knob thumb:border thumb:border-line contrast-more:thumb:border-line-strong thumb:shadow-contact focus-visible:thumb:ring-2 focus-visible:thumb:ring-focus focus-visible:thumb:ring-offset-2 disabled:range:bg-accent/40 disabled:thumb:bg-surface disabled:thumb:border-line disabled:thumb:shadow-none',
    motion: 'hover:thumb:scale-105 active:thumb:scale-110',
    size: {
      sm: '-mx-3 h-control-sm track:h-1 range:h-1 secondary:h-1 thumb:w-6 thumb:h-4',
      md: '-mx-4 h-control-md track:h-1.5 range:h-1.5 secondary:h-1.5 thumb:w-8 thumb:h-5.5',
    } satisfies Record<SliderSize, string>,
    /** Up the page, under the label row: a part's height is still the line's thickness. */
    vertical: {
      sm: 'w-control-sm h-32 track:h-1 range:h-1 secondary:h-1 thumb:w-6 thumb:h-4',
      md: 'w-control-md h-40 track:h-1.5 range:h-1.5 secondary:h-1.5 thumb:w-8 thumb:h-5.5',
    } satisfies Record<SliderSize, string>,
    /** A white pill at rest; held, it swells into a clear lens over the track, as the system's does. */
    glass: 'active:thumb:scale-160 active:thumb:glass-clear active:thumb:bg-transparent active:thumb:border-transparent active:thumb:shadow-none',
  },
  /** Ticks under the track, each at its value's share of the width; the thumb's center travels the same span. */
  marks: {
    base: 'flex-row items-start',
    /** Drawn up under the track, into the control's own height. */
    size: { sm: '-mt-2', md: '-mt-2.5' } satisfies Record<SliderSize, string>,
  },
  /** A zero-width seat, so the tick sits on the value and the label spreads to both sides; at the ends the label keeps inside. */
  mark: {
    base: 'w-0 gap-1',
    edge: { start: 'items-start', middle: 'items-center', end: 'items-end' },
  },
  tick: {
    base: 'w-px h-1.5 bg-line-strong',
  },
  markLabel: {
    base: 'text-caption text-muted whitespace-nowrap tabular-nums',
  },
  description: {
    base: 'text-footnote text-muted whitespace-pre-line',
  },
  held: {
    base: 'relative',
  },
  /** Over the thumb while it is held, above the label row, in the tooltip's colors. */
  bubbleRow: {
    base: 'absolute inset-x-0 bottom-full flex-row pointer-events-none',
    // Just over the thumb, which sits in the middle of the control's height.
    size: { sm: '-mb-2', md: '-mb-1.5' } satisfies Record<SliderSize, string>,
  },
  bubbleSeat: {
    base: 'w-0 items-center',
  },
  bubble: {
    base: 'px-2.5 py-1 rounded-full bg-text shadow-raised starting:opacity-0 starting:scale-90 transition duration-fast ease-standard',
  },
  bubbleText: {
    base: 'text-footnote font-medium text-surface tabular-nums whitespace-nowrap',
  },
} as const;
