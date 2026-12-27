import type { FieldSize, FieldStatusType } from './Field';

export const fieldParts = {
  root: 'view',
  beside: 'view',
  besideLabel: 'view',
  besideControl: 'view',
  labelRow: 'view',
  info: 'InfoTip',
  label: 'text',
  required: 'span',
  optional: 'text',
  description: 'text',
  status: 'view',
  statusLine: 'view',
  statusGhost: 'text',
  statusIcon: 'vector',
  statusText: 'text',
} as const;

/**
 * Field chrome around one control. Status text stays in the text role: status roles reach 3:1,
 * enough for the icon but not for small text, so the icon carries the color.
 */
export const fieldRecipe = {
  /** 8 from label to control (gap plus the label's own bottom space), 6 from control to help. */
  root: {
    base: 'gap-1.5',
  },
  /** Labels beside: a third of the row for the label, at most 192 pt so a wide form keeps label and control together, centered on a one-line control's height; the rest for the control, its help and status. */
  beside: {
    base: 'flex-row items-start gap-4',
  },
  besideLabel: {
    base: 'basis-1/3 max-w-48 shrink-0 justify-center',
    size: { sm: 'min-h-control-sm', md: 'min-h-control-md', lg: 'min-h-control-lg' } satisfies Record<FieldSize, string>,
  },
  besideControl: {
    base: 'grow basis-0 min-w-0 gap-1.5',
  },
  label: {
    base: 'min-w-0 max-w-full pb-0.5 font-medium text-text break-words',
    size: { sm: 'text-caption', md: 'text-footnote', lg: 'text-body' } satisfies Record<FieldSize, string>,
    disabled: 'text-faint',
  },
  labelRow: {
    base: 'flex-row items-baseline gap-1.5',
    /** Beside, the optional word goes under the label rather than squeezing it. */
    beside: 'flex-col items-start gap-0',
  },
  /** The 32 px info button, centered on the label's first line and no taller than it, so a wrapped label keeps it at its start. */
  info: {
    base: 'self-start',
    size: { sm: '-my-2', md: '-my-[7px]', lg: '-my-[5px]' } satisfies Record<FieldSize, string>,
  },
  required: {
    base: 'text-danger',
  },
  optional: {
    base: 'pb-0.5 text-muted',
    size: { sm: 'text-caption', md: 'text-footnote', lg: 'text-footnote' } satisfies Record<FieldSize, string>,
  },
  /** A sentence: it wraps at the field's width and never widens the field (`w-0 min-w-full`), so a field is as wide as its label and control. */
  description: {
    base: 'w-0 min-w-full text-footnote text-muted whitespace-pre-line break-words',
  },
  status: {
    empty: 'sr-only',
    /** Like the description, a message never widens the field. */
    shown: 'w-0 min-w-full flex-row items-start gap-1.5',
  },
  /** The message's first line box, holding the icon centered on it at any text size. */
  statusLine: {
    base: 'shrink-0 flex-row items-center text-footnote',
  },
  /** An empty run in the message's type: it gives the line its height. */
  statusGhost: {
    base: '',
  },
  statusIcon: {
    // In the message's type (its line box sets it), so the icon grows with the text, capped by the View at 1.5×.
    base: 'size-[1.23em] shrink-0',
    type: { error: 'text-danger', warning: 'text-warning', success: 'text-success' } satisfies Record<FieldStatusType, string>,
  },
  /** A word too long for a narrow column breaks inside, so the message never leaves its card. */
  statusText: {
    base: 'grow basis-0 min-w-0 break-words text-footnote text-text whitespace-pre-line',
  },
} as const;
