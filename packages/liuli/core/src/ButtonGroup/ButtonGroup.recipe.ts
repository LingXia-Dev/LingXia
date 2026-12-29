export const buttonGroupParts = { root: 'view', divider: 'view', spacer: 'view' } as const;

/**
 * A row of buttons. Apart, they keep a gap; attached, they touch and share edges, and each
 * button rounds only the group's two ends (that part is in Button's recipe).
 */
export const buttonGroupRecipe = {
  root: {
    base: 'flex-row flex-wrap items-center self-start max-w-full',
    apart: 'gap-2',
    // A line that no longer fits wraps rather than run past its card; the rows keep a gap between them.
    attached: 'gap-x-0 gap-y-2',
    /** A column as wide as its widest button. */
    vertical: 'flex-col items-stretch self-start',
    attachedVertical: 'gap-0',
    /** With a spacer: as long as its row, so the end lane reaches the row's end. */
    lanes: 'self-stretch',
    /** Overflowing into a menu: one line, whatever its length. */
    oneLine: 'flex-nowrap',
    /** Apart, at rest too: they join only where a press swells one to within 4 px of its neighbor. */
    glassGroup: 'glass-merge-1',
    /** Attached: one continuous Liquid Glass capsule so joined segments share an unbroken bevel. */
    attachedGlass: {
      glass: 'glass-regular rounded-full',
      'glass-prominent': 'glass-prominent rounded-full',
    },
    /** Stacked, its rows are wider than a capsule's ends allow. */
    attachedGlassVertical: 'rounded-control',
  },
  divider: {
    base: 'w-px self-stretch my-1 bg-line',
    vertical: 'h-px self-stretch mx-1 bg-line',
  },
  spacer: {
    base: 'grow',
  },
} as const;
