import type { FieldSize, FieldStatusType } from '../Field/Field';

export const multiSelectParts = {
  box: 'view',
  placeholder: 'text',
  more: 'text',
  none: 'text',
  add: 'Menu',
} as const;

/** The same box as TextInput, grown to hold tokens that wrap; the menu that adds sits after the last one. */
export const multiSelectRecipe = {
  box: {
    base: 'flex-row flex-wrap items-center gap-1.5 p-1 ps-1.5 rounded-control border border-line-strong bg-surface',
    size: { sm: 'min-h-control-sm', md: 'min-h-control-md', lg: 'min-h-control-lg' } satisfies Record<FieldSize, string>,
    status: { error: 'border-danger', warning: 'border-warning', success: 'border-line-strong' } satisfies Record<FieldStatusType, string>,
    disabled: 'bg-text/5 border-text/8',
  },
  placeholder: {
    base: 'grow basis-0 min-w-0 truncate ps-1.5 text-body text-muted',
  },
  add: {
    base: 'ms-auto',
  },
  /** The tokens past `maxTokens`, counted: as quiet as a token, without its pill. */
  more: {
    base: 'px-1.5 text-footnote font-medium text-muted tabular-nums',
    disabled: 'text-faint',
  },
  /** Under the search field when it finds nothing, at the rows' inset. */
  none: {
    base: 'px-2.5 py-2 text-footnote text-muted',
  },
} as const;
