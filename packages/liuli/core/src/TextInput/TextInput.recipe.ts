import type { FieldSize, FieldStatusType } from '../Field/Field';

export const textInputParts = { box: 'view', icon: 'view', searchIcon: 'vector', adornment: 'text', input: 'input', end: 'view', clear: 'button', clearIcon: 'vector' } as const;

/**
 * An editor keeps a 3:1 boundary (`line-strong`) so it never reads as a button. The box draws the border, so a leading icon and the clear button sit inside it, and on any focus
 * turns a 2 px accent edge, the second pixel an inset ring so nothing shifts. The editor is borderless and fills the box height, so a tap
 * anywhere but the icon lands in it.
 */
export const textInputRecipe = {
  box: {
    base: 'flex-row items-center gap-2 px-3 rounded-control border border-line-strong bg-surface transition duration-fast ease-standard focus-within:border-accent focus-within:inset-ring-1 focus-within:inset-ring-accent',
    size: { sm: 'min-h-control-sm', md: 'min-h-control-md', lg: 'min-h-control-lg' } satisfies Record<FieldSize, string>,
    status: { error: 'border-danger', warning: 'border-warning', success: 'border-line-strong' } satisfies Record<FieldStatusType, string>,
    disabled: 'bg-text/5 border-text/8',
    /** Read-only keeps the text at full strength on a sunken box with a quiet edge: there to read, not to fill in. */
    readOnly: 'bg-surface-sunken border-line focus-within:border-line-strong focus-within:inset-ring-0',
    /** Internal Liquid Glass capsule look used by floating SearchField. */
    glass: 'glass-regular rounded-full bg-transparent border-transparent shadow-none',
    /** Inside a padded glass capsule: concentric with it. */
    clustered: 'rounded-full',
  },
  spinner: {
    base: 'size-4 shrink-0 text-muted motion-safe:animate-spin',
  },
  icon: {
    base: 'size-4 items-center justify-center text-muted',
  },
  searchIcon: {
    base: 'size-4',
  },
  /** Fixed text beside the value: quieter than the value, and never cut short. */
  adornment: {
    base: 'shrink-0 text-muted tabular-nums whitespace-nowrap',
  },
  input: {
    /**
     * The box owns the inset, so the editor's own padding is zeroed. A placeholder too long for the
     * box ends in an ellipsis; so does a value, until the editor takes focus.
     */
    base: 'grow basis-0 min-w-0 truncate self-stretch px-0 bg-transparent text-text placeholder:text-muted disabled:text-faint',
    /** A phone number, which has a direction of its own. */
    tel: '[text-align:match-parent]',
    /** Matches the Button label at each size. */
    size: { sm: 'text-footnote', md: 'text-body', lg: 'text-callout' } satisfies Record<FieldSize, string>,
  },
  /** `endContent`: its own size, centered in the box. */
  end: {
    base: 'shrink-0 flex-row items-center gap-1',
  },
  /** The clear and show-password buttons. */
  clear: {
    base: 'size-8 -me-1.5 items-center justify-center rounded-full text-muted hover:bg-text/5 active:bg-text/8 focus-visible:ring-2 focus-visible:ring-focus focus-visible:ring-offset-2',
  },
  clearIcon: {
    base: 'size-4',
  },
} as const;
