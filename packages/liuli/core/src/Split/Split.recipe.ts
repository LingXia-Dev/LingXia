export const splitParts = {
  root: 'view',
  primary: 'view',
  aside: 'view',
  hingeGap: 'view',
  handle: 'view',
  handleLine: 'view',
} as const;

export const splitRecipe = {
  root: {
    base: 'grow min-h-0',
    row: 'flex-row overflow-hidden',
    column: 'flex-col',
  },
  primary: {
    base: 'grow min-w-0 min-h-0 flex-col',
    reserved: 'shrink-0 max-w-full',
    fill: 'shrink basis-0',
    tabletop: 'border-b border-line',
  },
  aside: {
    base: 'min-w-0 flex-col',
    side: 'relative shrink border-s border-line',
    fold: 'relative shrink-0 border-s border-line',
    stacked: 'grow shrink basis-0 min-h-0 border-t border-line',
    tabletop: 'shrink-0 min-h-0',
  },
  hingeGap: {
    base: 'shrink-0',
    hidden: 'hidden',
  },
  /** A strip over the aside's edge, wider than the rule it lights, so a pointer finds it. */
  handle: {
    base: 'absolute inset-y-0 start-0 w-3 -ms-2 items-center cursor-col-resize',
  },
  /** The edge lights while a pointer is over it, and takes the accent while held. */
  handleLine: {
    base: 'h-full w-0.5 ms-px transition-colors duration-fast ease-standard',
    state: { rest: 'bg-transparent', hover: 'bg-line-strong', held: 'bg-accent' },
  },
} as const;
