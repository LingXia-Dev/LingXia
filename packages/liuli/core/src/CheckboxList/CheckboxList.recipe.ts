import type { FieldSize } from '../Field/Field';

export const checkboxListParts = {
  root: 'view',
  options: 'view',
  all: 'Checkbox',
  row: 'Checkbox',
} as const;

/** The checkboxes under a Field's question: Checkbox rows, closer to each other than to the question. */
export const checkboxListRecipe = {
  root: {
    base: 'gap-2',
  },
  /** The box for all sits over a hairline, apart from the options it stands for. */
  all: {
    base: 'pb-2.5 border-b border-line',
  },
  options: {
    size: { sm: 'gap-2', md: 'gap-2.5', lg: 'gap-3' } satisfies Record<FieldSize, string>,
    /** Side by side: a wide gap keeps each label with its own box. */
    horizontal: 'flex-row flex-wrap gap-x-6 gap-y-2',
    /** Rows ruled apart; the box for all is the first row. */
    divided: 'divide-y divide-line',
  },
  row: {
    divided: 'py-2.5',
    /** A label longer than the line wraps in it. */
    horizontal: 'min-w-0',
  },
} as const;
