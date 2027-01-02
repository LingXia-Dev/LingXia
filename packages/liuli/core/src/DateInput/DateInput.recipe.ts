import type { FieldSize, FieldStatusType } from '../Field/Field';

export const dateInputParts = { box: 'view', input: 'input', icon: 'vector', clear: 'button', group: 'view', measure: 'view', sample: 'text' } as const;

/**
 * TextInput's box: a 3:1 boundary that takes the focus color, the editor borderless inside it. The
 * mark at the start says a tap opens a picker, not a keyboard.
 */
export const dateInputRecipe = {
  box: {
    base: 'flex-row items-center gap-2 px-3 rounded-control border border-line-strong bg-surface transition duration-fast ease-standard focus-within:border-accent focus-within:inset-ring-1 focus-within:inset-ring-accent',
    size: { sm: 'min-h-control-sm', md: 'min-h-control-md', lg: 'min-h-control-lg' } satisfies Record<FieldSize, string>,
    status: { error: 'border-danger', warning: 'border-warning', success: 'border-line-strong' } satisfies Record<FieldStatusType, string>,
    disabled: 'bg-text/5 border-text/8',
  },
  input: {
    /** A long placeholder ends in an ellipsis, the same as TextInput's. */
    base: 'grow basis-0 truncate self-stretch px-0 bg-transparent text-text tabular-nums placeholder:text-muted disabled:text-faint [text-align:match-parent]',
    /** The View keeps a date field as wide as its widest value, so it needs no minimum of its own. */
    size: { sm: 'text-footnote', md: 'text-body', lg: 'text-callout' } satisfies Record<FieldSize, string>,
  },
  icon: {
    base: 'size-4 shrink-0 text-muted',
    /** Grays with the value, so a disabled field reads as one piece. */
    disabled: 'text-faint',
  },
  /** `hasClear`: TextInput's clear button, at the box's end. */
  clear: {
    base: 'size-8 -me-1.5 shrink-0 items-center justify-center rounded-full text-muted hover:bg-text/5 active:bg-text/8 focus-visible:ring-2 focus-visible:ring-focus focus-visible:ring-offset-2',
    icon: 'size-4',
  },
  /**
   * `hasTime`: the date and the time side by side under one label while both fit; in a narrow place, or at a
   * text size where their values no longer fit beside each other, the time goes under the date and both take the whole width.
   */
  group: {
    base: 'flex-row flex-wrap items-start gap-2',
  },
  date: {
    base: 'grow-[2] basis-40',
  },
  time: {
    base: 'grow basis-28',
  },
  /**
   * `hasClear`: the time part holds the clear button, so it starts wider and the date narrower; the two
   * still start at the plain pair's width, so the pair wraps where a plain one does unless the values need more.
   */
  clearable: {
    date: 'grow-[2] basis-32',
    time: 'grow basis-36',
  },
  /** Measured as wide as their values: each part on its own line. */
  stacked: 'basis-full',
  /** A long date and time in the editor's type, measured and never seen. */
  measure: {
    base: 'absolute size-0 overflow-hidden flex-row',
    sample: 'shrink-0 whitespace-nowrap tabular-nums',
    size: { sm: 'text-footnote', md: 'text-body', lg: 'text-callout' } satisfies Record<FieldSize, string>,
  },
} as const;
