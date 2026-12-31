import type { PopoverPlacement } from './Popover';

type OpenOn = 'press' | 'interest';

export const popoverParts = {
  trigger: 'button',
  panel: 'view',
  title: 'text',
  header: 'view',
  close: 'button',
} as const;

/**
 * The trigger is the author's own Button, or words. The panel is a raised card beside the trigger, as
 * the Menu's panel is drawn, roomier for content; opened by a press it fades and grows from the
 * trigger's side, shown on interest it is a little narrower and only fades.
 */
export const popoverRecipe = {
  /** Wrapped words that show a preview: the ring around a few words takes the smallest corner role. */
  trigger: {
    hint: 'self-start rounded-checkbox focus-visible:ring-2 focus-visible:ring-focus focus-visible:ring-offset-2',
  },
  panel: {
    base: 'p-4 rounded-container border border-line bg-surface-overlay shadow-raised transition duration-fast ease-standard starting:opacity-0 exit:opacity-0',
    /** Liquid Glass floating panel. */
    glass: 'glass-regular bg-transparent border-transparent shadow-none',
    openOn: { press: 'w-72 gap-3', interest: 'w-64 gap-2' } satisfies Record<OpenOn, string>,
    /** The gap between the trigger and the panel, on the side it opens to. */
    offset: { bottom: 'mt-1.5', top: 'mb-1.5', end: 'ms-1.5', start: 'me-1.5' } satisfies Record<PopoverPlacement, string>,
    /** Opened by a press, it grows from the trigger's side. */
    motion: { bottom: 'motion-safe:starting:-translate-y-1', top: 'motion-safe:starting:translate-y-1', end: 'motion-safe:starting:-translate-x-1 rtl:motion-safe:starting:translate-x-1', start: 'motion-safe:starting:translate-x-1 rtl:motion-safe:starting:-translate-x-1' } satisfies Record<PopoverPlacement, string>,
  },
  title: {
    base: 'text-body font-semibold text-text text-balance break-words',
    beside: 'grow basis-0 min-w-0',
  },
  /** The title and the close button; the button reaches into the panel's padding, so its icon lines up with the title. */
  header: {
    base: 'flex-row items-center gap-2 -my-1',
  },
  close: {
    base: 'shrink-0 -me-2',
  },
} as const;
