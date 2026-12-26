import type { FieldSize } from '../Field/Field';

export const checkboxParts = {
  root: 'view',
  control: 'checkbox',
  row: 'view',
  line: 'view',
  ghost: 'text',
  box: 'view',
  dash: 'view',
  mark: 'vector',
  start: 'view',
  text: 'view',
  top: 'view',
  end: 'view',
  label: 'text',
  description: 'text',
  status: 'view',
  infoRow: 'view',
  infoFill: 'view',
  infoLine: 'view',
  info: 'InfoTip',
} as const;

/**
 * A composed `<checkbox>`: with content of its own the primitive draws no box, so Liuli draws it
 * from the value. The checkbox has no flex direction of its own, so an inner row lays it out.
 */
export const checkboxRecipe = {
  root: {
    base: 'gap-1',
  },
  control: {
    /** A row: keyboard focus rings it, with room past the box and text from the negative margins. */
    base: '-mx-2 px-2 -my-1 py-1 rounded-control transition-colors duration-fast ease-standard focus-visible:ring-2 focus-visible:ring-focus focus-visible:ring-offset-2',
    /** A press would change it: the row lights under a pointer. */
    pressable: 'hover:bg-text/5',
    /** Beside the info button a label longer than the line wraps, so the button stays in it. */
    beside: 'min-w-0',
  },
  /** Centered in the primitive's minimum height when the content is shorter. */
  row: {
    base: 'flex-row items-start gap-3 py-1 my-auto',
  },
  /** The label's first line box, holding the mark centered on it at any text size. */
  line: {
    base: 'shrink-0 flex-row items-center',
  },
  /** An empty run in the label's type: it gives the line its height. */
  ghost: {
    base: '',
  },
  box: {
    // A mark keeps its size and shape beside a label of any length or text size.
    base: 'shrink-0 items-center justify-center border-2 transition-colors duration-fast ease-standard',
    // In the label's type, so the mark grows with the text (the View caps that at 1.5×). The corner scales with
    // the box from md's, so a small box stays a square, never reads as a radio dot.
    size: {
      sm: 'text-footnote size-[1.25em] rounded-[calc(var(--radius-checkbox)*0.8)]',
      md: 'text-body size-[1.33em] rounded-checkbox',
      lg: 'text-callout size-[1.4em] rounded-[calc(var(--radius-checkbox)*1.2)]',
    } satisfies Record<FieldSize, string>,
    state: {
      on: 'bg-accent-solid border-accent-solid text-on-accent-solid',
      off: 'bg-surface border-line-strong shadow-control',
      /** Disabled reads as off-but-checked: a neutral fill and a muted mark, never a faded accent. */
      onDisabled: 'bg-text/20 border-transparent text-muted',
      offDisabled: 'bg-text/4 border-text/12',
      /** Read-only keeps the state at full strength; only the raised edge that invites a press goes. */
      onReadOnly: 'bg-accent-solid border-accent-solid text-on-accent-solid',
      offReadOnly: 'bg-surface border-line-strong',
    } satisfies Record<'on' | 'off' | 'onDisabled' | 'offDisabled' | 'onReadOnly' | 'offReadOnly', string>,
    invalid: 'border-danger',
  },
  mark: {
    base: 'size-[0.93em]',
  },
  /** Partly chosen: a dash on the filled box. */
  dash: {
    base: 'h-0.5 w-[0.66em] rounded-full bg-on-accent-solid',
    disabled: 'bg-muted',
  },
  /** Between the mark and the label, centered on the label's first line. */
  start: {
    base: 'shrink-0 flex-row items-center gap-2 text-muted',
    disabled: 'text-faint',
  },
  text: {
    base: 'grow shrink min-w-0 gap-0.5',
  },
  /** The label's line with `endContent` at its end. */
  top: {
    base: 'flex-row items-start gap-3',
  },
  /** At the end of the label's first line; it never gives way, the label wraps instead. */
  end: {
    base: 'shrink-0 flex-row items-center gap-2 text-muted',
    disabled: 'text-faint',
  },
  label: {
    base: 'min-w-0 text-text break-words',
    /** Beside `endContent`: the label takes the line and wraps. */
    beside: 'grow shrink',
    disabled: 'text-faint',
    size: { sm: 'text-footnote', md: 'text-body', lg: 'text-callout' } satisfies Record<FieldSize, string>,
    hidden: 'sr-only',
  },
  description: {
    base: 'w-0 min-w-full text-footnote text-muted whitespace-pre-line break-words',
  },
  /**
   * The checkbox and its info button. A lone label is centered in the checkbox's height, so the
   * button centers on the row beside it; with a description the checkbox takes the row, so the
   * description wraps at its width, and the button ends the label's first line.
   */
  infoRow: {
    base: 'flex-row gap-1',
    single: 'items-center',
    described: 'relative items-start',
  },
  /** The checkbox with a description, taking the row. */
  infoFill: {
    base: 'grow shrink min-w-0',
  },
  /** The label's first line at the row's end: past the row's padding (the control's cancels out). */
  infoLine: {
    base: 'shrink-0 flex-row items-center pt-1',
    /** A label that fits on one line: the button follows it, as beside a lone label. */
    atLabel: 'absolute top-0',
  },
  info: {
    base: 'shrink-0',
    /** On the first line its 32-point target overhangs it, so the line keeps the label's height. */
    onLine: '-my-2',
  },
  /** The status message starts under the label: the box's width in the label's type, plus the row gap. */
  status: {
    size: { sm: 'text-footnote ps-[calc(1.25em+12px)]', md: 'text-body ps-[calc(1.33em+12px)]', lg: 'text-callout ps-[calc(1.4em+12px)]' } satisfies Record<FieldSize, string>,
  },
} as const;
