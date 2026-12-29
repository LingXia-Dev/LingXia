export const topBarParts = {
  root: 'view',
  start: 'view',
  heading: 'text',
  center: 'view',
  end: 'view',
} as const;

/**
 * Three regions: the start and the end share the room left over equally, so the center stays at the
 * bar's middle while everything fits; past that the bar wraps rather than squeeze the center, and at
 * large text the center takes a row of its own.
 */
export const topBarRecipe = {
  root: {
    base: 'flex-row flex-wrap items-center gap-x-2 min-h-11 px-3 py-1 border-b border-line bg-surface shrink-0',
    glass: 'bg-transparent border-transparent',
    cluster: 'glass-regular flex-row items-center gap-1 rounded-full min-w-0 shrink px-1 py-1',
  },
  start: {
    base: 'grow basis-0 flex-row items-center gap-1',
  },
  heading: {
    glass: 'px-2',
    base: 'shrink min-w-0 text-body font-semibold text-text truncate',
  },
  center: {
    // On a line of its own it gives way rather than run past the bar.
    base: 'shrink min-w-0 flex-row items-center justify-center',
    stacked: 'basis-full min-w-0 pb-1',
  },
  end: {
    base: 'grow basis-0 flex-row items-center justify-end gap-1',
  },
} as const;
