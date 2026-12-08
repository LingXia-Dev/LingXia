export const calendarParts = {
  root: 'view',
  header: 'view',
  titleButton: 'button',
  title: 'text',
  titleChevron: 'vector',
  spacer: 'view',
  grid: 'view',
  week: 'view',
  weekday: 'text',
  weekNumber: 'text',
  slot: 'view',
  band: 'view',
  day: 'button',
  dayLabel: 'text',
  monthGrid: 'view',
  monthRow: 'view',
  month: 'button',
  monthLabel: 'text',
} as const;

/**
 * A month as seven equal columns of 40 px days. The chosen day is a filled circle; a span is a
 * soft band between two of them; today is a ring. Nothing else is coloured.
 */
export const calendarRecipe = {
  root: {
    base: 'self-stretch gap-2',
  },
  header: {
    base: 'flex-row items-center gap-1',
  },
  // The title is the button that opens a year of months; it keeps the title's place and weight.
  titleButton: {
    base: 'shrink min-w-0 flex-row items-center gap-1 min-h-8 px-2 rounded-control transition-colors duration-fast ease-standard hover:bg-text/6 active:bg-text/10 focus-visible:ring-2 focus-visible:ring-focus focus-visible:ring-offset-2',
  },
  title: {
    base: 'shrink text-body font-semibold text-text',
  },
  titleChevron: {
    base: 'text-muted',
  },
  spacer: {
    base: 'grow',
  },
  grid: {
    base: 'self-stretch gap-0.5',
  },
  week: {
    base: 'flex-row self-stretch',
  },
  weekday: {
    base: 'grow basis-0 py-1 text-caption font-medium text-muted text-center',
  },
  // A day's seventh of the row: the band of a span fills it, so the band runs unbroken along a week.
  /** A narrow column before the days, quieter than the weekday names. */
  weekNumber: {
    base: 'w-7 shrink-0 self-center text-caption text-faint text-center tabular-nums',
  },
  slot: {
    base: 'grow basis-0 min-w-0 min-h-10 items-center justify-center',
    between: 'bg-accent-soft',
  },
  // The band's half from a span's first or last day onward, so it meets the filled day at its centre however wide the slot.
  band: {
    base: 'absolute inset-y-0 w-1/2 bg-accent-soft',
    start: 'end-0',
    end: 'start-0',
  },
  day: {
    // At least 40 px; at large text a two-digit day widens it and it stays square, up to its seventh of the row.
    base: 'min-w-10 min-h-10 max-w-full aspect-square px-1 items-center justify-center rounded-full transition-colors duration-fast ease-standard disabled:opacity-40 focus-visible:ring-2 focus-visible:ring-focus focus-visible:ring-offset-2',
    idle: 'hover:bg-text/6 active:bg-text/10',
    selected: 'bg-accent-solid hover:bg-accent-solid-hover active:bg-accent-solid-pressed',
    today: 'inset-ring-1 inset-ring-line-strong',
  },
  dayLabel: {
    base: 'text-body text-text tabular-nums',
    selected: 'font-semibold text-on-accent-solid',
  },
  // A year as three columns of months, the shown one filled like a chosen day, this month ringed like today.
  monthGrid: {
    base: 'self-stretch gap-1',
  },
  monthRow: {
    base: 'flex-row self-stretch gap-1',
  },
  month: {
    base: 'grow basis-0 min-w-0 min-h-11 px-2 items-center justify-center rounded-control transition-colors duration-fast ease-standard disabled:opacity-40 focus-visible:ring-2 focus-visible:ring-focus focus-visible:ring-offset-2',
    idle: 'hover:bg-text/6 active:bg-text/10',
    selected: 'bg-accent-solid hover:bg-accent-solid-hover active:bg-accent-solid-pressed',
    current: 'inset-ring-1 inset-ring-line-strong',
  },
  monthLabel: {
    base: 'text-body text-text text-center',
    selected: 'font-semibold text-on-accent-solid',
  },
} as const;
