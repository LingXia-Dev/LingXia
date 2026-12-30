import type { SegmentedControlWidth, SegmentedControlSize } from './SegmentedControl';

export const segmentedControlParts = {
  root: 'view',
  track: 'view',
  thumb: 'view',
  segment: 'button',
  content: 'view',
  icon: 'vector',
  label: 'text',
} as const;

/**
 * A sunken track of segments, equal or hugging their labels, with one raised thumb that slides to the chosen segment; the
 * pieces are the segmented Tabs' too. A label never shrinks below its width: a long one widens its
 * segment, and a row that cannot hold them all stacks. Reduced motion lands the thumb at once.
 */
export const segmentedControlRecipe = {
  root: {
    // Dark `surface-sunken` sits a hair under the canvas; an inset hairline draws the track's edge on any surface.
    base: 'relative p-0.5 rounded-control bg-surface-sunken inset-ring inset-ring-line',
    /** A capsule tinting whatever is under it, as the system's does; on a plain page it still shows. */
    overGlass: 'bg-text/8 inset-ring-0 rounded-full',
    /** In a row inside a padded glass capsule: every corner a capsule, so each stays concentric with the one around it. */
    clustered: 'rounded-full',
    row: 'flex-row',
    stacked: 'flex-col',
    width: { fill: '', content: 'self-start' } satisfies Record<SegmentedControlWidth, string>,
  },
  /** Inside the padding, so a segment is exactly a share of the row; mirrors in right-to-left. */
  track: {
    base: 'absolute inset-0.5 rtl:-scale-x-100',
    inner: 'absolute inset-0',
  },
  thumb: {
    /** The hairline carries the lift in dark, where the contact shadow does not show. */
    base: 'absolute start-0 rounded-segment border border-line bg-surface-raised shadow-contact transition-transform duration-base ease-spring',
    /** A solid capsule at rest, as the system's is. */
    overGlass: 'rounded-full border-transparent ease-spring-bouncy',
    row: 'inset-y-0',
    stacked: 'top-0 end-0',
    /** With icon-only segments the thumb is the only cue for the choice, so its edge reaches 3:1 on the track. */
    edged: 'border-line-strong',
  },
  segment: {
    base: 'flex-row items-center-safe justify-center rounded-segment transition-colors duration-fast ease-standard focus-visible:ring-2 focus-visible:ring-focus focus-visible:ring-offset-2 disabled:opacity-40',
    /** With the root's padding, the row is control-sm or control-md tall, level with a Button or field of that size. */
    size: { sm: 'min-h-7', md: 'min-h-9' } satisfies Record<SegmentedControlSize, string>,
    row: '',
    stacked: '',
    /** Filled: equal shares, but never narrower than the label. Hugged: as wide as the label. */
    width: { fill: 'grow basis-0', content: 'shrink-0' } satisfies Record<SegmentedControlWidth, string>,
  },
  /** The icon and the label, measured together: a segment never gets narrower than both. */
  content: {
    base: 'flex-row items-center gap-1.5',
    /** On the content, not the segment, so the segment's measured box is all of it and the label's box is the label alone. */
    pad: { sm: 'px-2', md: 'px-3' } satisfies Record<SegmentedControlSize, string>,
    row: 'shrink-0',
    stacked: 'min-w-0',
  },
  /** Leading, as tall as the label's line; the thumb, not the color, shows which is chosen. */
  icon: {
    size: { sm: 'size-4 shrink-0', md: 'size-5 shrink-0' } satisfies Record<SegmentedControlSize, string>,
    selected: 'text-text',
    other: 'text-muted',
  },
  /** Whole in a row; cut short only when a stacked segment, the full width, cannot hold it. */
  label: {
    base: 'font-medium',
    row: 'whitespace-nowrap',
    stacked: 'truncate',
    size: { sm: 'text-footnote', md: 'text-body' } satisfies Record<SegmentedControlSize, string>,
    selected: 'text-text',
    other: 'text-muted',
  },
} as const;
