export const commentThreadParts = {
  root: 'view',
  comments: 'view',
  comment: 'view',
  body: 'view',
  meta: 'view',
  author: 'text',
  time: 'text',
  spacer: 'view',
  text: 'text',
  folded: 'view',
  summary: 'view',
  summaryText: 'text',
  status: 'view',
  count: 'text',
  layer: 'view',
  target: 'view',
  pin: 'button',
} as const;

export const commentThreadRecipe = {
  root: {
    base: 'self-stretch gap-3 rounded-container border border-line bg-surface p-3',
    resolved: 'bg-surface-sunken',
  },
  comments: {
    base: 'self-stretch gap-3',
  },
  comment: {
    base: 'self-stretch flex-row items-start gap-2',
  },
  body: {
    base: 'grow basis-0 min-w-0 gap-0.5',
  },
  meta: {
    base: 'self-stretch flex-row items-center gap-1.5 min-h-6',
  },
  author: {
    base: 'shrink text-footnote font-semibold text-text truncate',
  },
  time: {
    base: 'shrink-0 text-caption text-muted',
  },
  spacer: {
    base: 'grow',
  },
  text: {
    base: 'self-stretch text-body text-text text-start break-words',
  },
  folded: {
    base: 'self-stretch flex-row items-center gap-2',
  },
  summary: {
    base: 'grow basis-0 min-w-0 gap-1',
  },
  summaryText: {
    base: 'self-stretch text-footnote text-text truncate',
  },
  status: {
    base: 'flex-row items-center gap-2',
  },
  count: {
    base: 'text-caption text-muted',
  },
  layer: {
    base: 'relative self-stretch',
  },
  target: {
    base: 'absolute inset-0',
  },
  pin: {
    // The author's face centered on its point, on a rim that stands it off any picture.
    base: 'absolute -translate-x-1/2 -translate-y-1/2 rounded-full bg-surface p-0.5 shadow-raised focus-visible:ring-2 focus-visible:ring-focus',
    selected: 'ring-2 ring-accent-solid',
    resolved: 'bg-success',
  },
} as const;
