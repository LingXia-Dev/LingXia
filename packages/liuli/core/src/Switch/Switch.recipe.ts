import type { SwitchSize, SwitchVariant } from './Switch';

export const switchParts = {
  root: 'view',
  control: 'switch',
  text: 'view',
  labelRow: 'view',
  label: 'text',
  description: 'text',
  failure: 'view',
  failureMark: 'view',
  alert: 'view',
} as const;

/**
 * The switch primitive holds the label and help text as its content and draws the track and thumb
 * at its end, so the whole block is the press target. The thumb is one white knob in every state;
 * on, the track is accent-solid, the fill a primary Button has.
 */
export const switchRecipe = {
  root: {
    base: '',
    variant: { standalone: '', row: 'self-stretch px-4 py-2.5 min-h-control-lg justify-center' } satisfies Record<SwitchVariant, string>,
    /** Label hidden, with an action: a failure's mark sits before the track. */
    hidden: 'flex-row items-center gap-2',
    /** With an info button: the words, then the track, side by side. */
    beside: 'flex-row items-center gap-3',
  },
  control: {
    /** Read-only, the knob lies flat: the state stays at full strength, only the lift that invites a press goes. */
    base: 'min-h-8 track:rounded-full track:bg-line-strong/45 contrast-more:track:bg-line-strong checked:track:bg-accent-solid thumb:rounded-full thumb:bg-knob contrast-more:thumb:border contrast-more:thumb:border-line-strong thumb:shadow-contact disabled:track:bg-text/12 disabled:checked:track:bg-text/20 read-only:thumb:shadow-none',
    /** With the label hidden: the track alone, as wide as it is. */
    bare: 'self-start',
    /** Beside its words with an info button: the track, centered on them. */
    beside: 'shrink-0',
    size: {
      sm: 'track:w-12 track:h-5.5 thumb:w-7 thumb:h-4.5',
      md: 'track:w-16 track:h-7 thumb:w-9.5 thumb:h-6',
    } satisfies Record<SwitchSize, string>,
    /** Pressed, the white pill swells into a clear lens past the track, whose edges are all it has to refract. */
    glass: {
      sm: 'active:thumb:scale-160 active:thumb:glass-clear active:thumb:bg-transparent active:thumb:border-transparent active:thumb:shadow-none',
      md: 'active:thumb:scale-160 active:thumb:glass-clear active:thumb:bg-transparent active:thumb:border-transparent active:thumb:shadow-none',
    } satisfies Record<SwitchSize, string>,
    /** Alone, keyboard focus rings the thumb; as a row it rings the row inside its edges, which run to the list's. */
    variant: {
      standalone: 'p-0 focus-visible:thumb:ring-2 focus-visible:thumb:ring-focus focus-visible:thumb:ring-offset-2',
      row: '-mx-4 px-4 -my-2.5 py-2.5 transition-colors duration-fast ease-standard focus-visible:inset-ring-2 focus-visible:inset-ring-focus',
    } satisfies Record<SwitchVariant, string>,
    /** A row a press would change lights under a pointer; a read-only one does not. */
    pressableRow: 'hover:bg-text/5',
  },
  /** Centered against the track; the primitive lays it out beside the track. */
  text: {
    base: 'min-w-0 gap-0.5 self-stretch my-auto',
    /** Beside the track rather than inside the switch: it takes the room the track leaves. */
    beside: 'grow',
  },
  /** The label and its info button. */
  labelRow: {
    base: 'flex-row items-center gap-1',
  },
  label: {
    base: 'min-w-0 text-body text-text break-words',
    disabled: 'text-faint',
  },
  description: {
    base: 'text-footnote text-muted whitespace-pre-line break-words',
  },
  /** A failed `changeAction`, under the label, until the next change. */
  failure: {
    base: 'text-footnote',
  },
  /** Label hidden: a failure marked before the track, named by its words, until the next change. */
  failureMark: {
    base: 'shrink-0',
    icon: 'text-danger',
  },
  /** Label hidden: the failure's words, read at once and as the switch's description, never drawn. */
  alert: {
    base: 'sr-only',
  },
} as const;
