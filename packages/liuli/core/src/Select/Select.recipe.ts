import type { FieldSize, FieldStatusType } from '../Field/Field';

export const selectParts = { field: 'Field', control: 'select', chevron: 'vector', clear: 'button' } as const;

/**
 * The select primitive is the box: border, focus ring and padding sit on it, and it cuts a long
 * label short on one line. Its end padding keeps the label out of the chevron's lane, a muted
 * chevron laid over the box inside its end padding.
 */
export const selectRecipe = {
  control: {
    base: 'ps-3 pe-10 rounded-control border border-line-strong bg-surface text-text placeholder:text-muted transition duration-fast ease-standard hover:border-muted focus-visible:ring-2 focus-visible:ring-focus focus-visible:ring-offset-2 disabled:bg-text/5 disabled:border-text/8 disabled:text-faint',
    size: {
      sm: 'min-h-control-sm text-footnote',
      md: 'min-h-control-md text-body',
      lg: 'min-h-control-lg text-callout',
    } satisfies Record<FieldSize, string>,
    status: { error: 'border-danger', warning: 'border-warning', success: 'border-line-strong' } satisfies Record<FieldStatusType, string>,
    /** Room for a shown clear button before the chevron. */
    clearRoom: 'pe-19',
  },
  chevron: {
    lane: 'absolute inset-y-0 end-3 flex-row items-center pointer-events-none',
    base: 'size-5 text-muted',
    disabled: 'text-faint',
  },
  clear: {
    base: 'size-8 shrink-0 items-center justify-center rounded-full text-muted hover:bg-text/5 active:bg-text/8 focus-visible:ring-2 focus-visible:ring-focus focus-visible:ring-offset-2',
    icon: 'size-4',
    wrap: 'relative',
    dock: 'absolute inset-y-0 flex-row items-center',
    dockEnd: { chevron: 'end-10' },
  },
} as const;
