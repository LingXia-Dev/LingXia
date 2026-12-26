import type { FieldSize, FieldStatusType } from '../Field/Field';

export const tokenizerParts = {
  box: 'view',
  editor: 'input',
  clear: 'button',
  popover: 'view',
  list: 'scroll',
  option: 'button',
  optionLabel: 'text',
  spinner: 'view',
} as const;

/** MultiSelect's box, with the editor after the last token taking the rest of the line and wrapping when it is short. */
export const tokenizerRecipe = {
  box: {
    base: 'flex-row flex-wrap items-center gap-1.5 p-1 ps-1.5 rounded-control border border-line-strong bg-surface transition duration-fast ease-standard hover:border-muted focus-within:border-accent focus-within:inset-ring-1 focus-within:inset-ring-accent',
    size: { sm: 'min-h-control-sm', md: 'min-h-control-md', lg: 'min-h-control-lg' } satisfies Record<FieldSize, string>,
    status: { error: 'border-danger', warning: 'border-warning', success: 'border-line-strong' } satisfies Record<FieldStatusType, string>,
    disabled: 'bg-text/5 border-text/8',
  },
  editor: {
    base: 'grow basis-24 min-w-24 self-stretch px-1.5 bg-transparent text-text placeholder:text-muted disabled:text-faint',
    size: { sm: 'text-footnote', md: 'text-body', lg: 'text-callout' } satisfies Record<FieldSize, string>,
  },
  clear: {
    base: 'size-7 shrink-0 ms-auto items-center justify-center rounded-full text-muted hover:bg-text/5 active:bg-text/8 focus-visible:ring-2 focus-visible:ring-focus',
    icon: 'size-4',
  },
  /** Combobox's list, hung under the box. */
  popover: {
    base: 'w-72 max-w-[90vw] p-1 rounded-container border border-line bg-surface-overlay shadow-raised transition duration-fast ease-standard starting:opacity-0 exit:opacity-0 motion-safe:starting:-translate-y-1',
  },
  list: {
    base: 'max-h-64 shrink min-h-0 overscroll-contain',
    box: 'gap-0.5',
  },
  option: {
    base: 'flex-row items-center px-3 py-2 rounded-control text-start text-text hover:bg-text/5 active:bg-text/8 focus-visible:bg-text/8',
    size: { sm: 'min-h-control-sm', md: 'min-h-control-md', lg: 'min-h-control-lg' } satisfies Record<FieldSize, string>,
    active: 'bg-text/8',
  },
  optionLabel: {
    base: 'min-w-0 text-body break-words',
    create: 'text-accent',
  },
  spinner: {
    base: 'mx-3 my-3 size-4 text-muted motion-safe:animate-spin',
  },
} as const;
