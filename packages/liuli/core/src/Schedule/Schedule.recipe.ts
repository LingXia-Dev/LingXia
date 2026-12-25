import type { Hue } from '../hue';

export const scheduleParts = {
  root: 'view',
  header: 'view',
  title: 'text',
  controls: 'view',
  heads: 'view',
  head: 'view',
  headDay: 'text',
  headNumber: 'text',
  body: 'view',
  allDay: 'view',
  frame: 'view',
  gutter: 'view',
  gutterLabel: 'text',
  grid: 'view',
  hour: 'view',
  days: 'view',
  column: 'view',
  event: 'button',
  eventTitle: 'text',
  eventTime: 'text',
  now: 'view',
  weekdays: 'view',
  weekday: 'text',
  week: 'view',
  cell: 'view',
  cellDay: 'button',
  cellNumber: 'text',
  chip: 'button',
  chipTitle: 'text',
  more: 'text',
  agendaDay: 'view',
  agendaHead: 'text',
  agendaList: 'view',
  agendaItem: 'button',
  agendaTime: 'view',
  agendaWords: 'view',
  agendaTitle: 'text',
  agendaDetail: 'text',
  agendaEmpty: 'text',
} as const;

/**
 * Hours down the start, days across: an event is a soft tint of its hue with a firm bar at its start,
 * placed by its time, side by side with those it overlaps. Today's number is filled; now is a line
 * across today under the events, with a dot over them at its start. A month is weeks of day cells,
 * each listing its first events and how many more.
 */
export const scheduleRecipe = {
  root: {
    base: 'self-stretch gap-3',
  },
  header: {
    base: 'flex-row items-center gap-1',
  },
  title: {
    base: 'grow shrink min-w-0 text-body font-semibold text-text truncate',
  },
  controls: {
    base: 'flex-row items-center gap-2',
  },
  heads: {
    base: 'flex-row self-stretch',
  },
  head: {
    base: 'grow basis-0 min-w-0 items-center gap-0.5 py-1',
  },
  headDay: {
    base: 'text-caption font-medium text-muted',
  },
  headNumber: {
    base: 'min-w-7 h-7 px-1 rounded-full text-callout text-text text-center tabular-nums leading-7',
    today: 'bg-accent-solid text-on-accent-solid font-semibold',
  },
  body: {
    base: 'self-stretch gap-1',
  },
  frame: {
    base: 'flex-row self-stretch',
  },
  allDay: {
    base: 'flex-row self-stretch border-b border-line pb-1',
  },
  gutter: {
    base: 'relative w-12 shrink-0',
  },
  gutterLabel: {
    base: 'absolute end-2 -translate-y-1/2 text-caption text-muted tabular-nums whitespace-nowrap',
    allDay: 'self-end pe-2 pt-1 text-caption text-muted',
  },
  grid: {
    base: 'relative grow basis-0 min-w-0 border-b border-line',
  },
  hour: {
    base: 'h-12 border-t border-line',
  },
  days: {
    base: 'absolute inset-0 flex-row',
  },
  column: {
    base: 'relative grow basis-0 min-w-0 border-s border-line',
    allDay: 'grow basis-0 min-w-0 gap-0.5 px-0.5',
  },
  event: {
    // A straight bar at the start, the end corners rounded.
    base: 'absolute overflow-hidden rounded-e-segment border-s-3 px-1 py-0.5 items-start justify-start',
    pressable: 'focus-visible:ring-2 focus-visible:ring-focus',
    bar: { 1: 'border-hue-1', 2: 'border-hue-2', 3: 'border-hue-3', 4: 'border-hue-4', 5: 'border-hue-5', 6: 'border-hue-6', 7: 'border-hue-7', 8: 'border-hue-8' } satisfies Record<Hue, string>,
    tint: { 1: 'bg-hue-1-soft', 2: 'bg-hue-2-soft', 3: 'bg-hue-3-soft', 4: 'bg-hue-4-soft', 5: 'bg-hue-5-soft', 6: 'bg-hue-6-soft', 7: 'bg-hue-7-soft', 8: 'bg-hue-8-soft' } satisfies Record<Hue, string>,
  },
  eventTitle: {
    // A word wider than a narrow week column breaks rather than being cut at its edge.
    base: 'self-stretch text-caption font-semibold text-text text-start leading-tight break-words',
  },
  eventTime: {
    base: 'self-stretch text-caption text-muted text-start tabular-nums truncate',
  },
  now: {
    base: 'absolute start-0 end-0 h-0.5 bg-danger -translate-y-1/2',
    dot: 'absolute -start-1 size-2.5 rounded-full bg-danger -translate-y-1/2',
  },
  weekdays: {
    base: 'flex-row self-stretch',
  },
  weekday: {
    base: 'grow basis-0 py-1 text-caption font-medium text-muted text-center',
  },
  week: {
    base: 'flex-row self-stretch border-t border-line',
  },
  cell: {
    base: 'grow basis-0 min-w-0 min-h-24 gap-0.5 p-0.5 border-s border-line first:border-s-0',
    outside: 'bg-text/3',
  },
  cellDay: {
    base: 'self-center min-w-6 h-6 px-1 rounded-full items-center justify-center',
    pressable: 'hover:bg-text/5 active:bg-text/8 focus-visible:ring-2 focus-visible:ring-focus',
    today: 'bg-accent-solid',
  },
  cellNumber: {
    base: 'text-caption text-text tabular-nums',
    outside: 'text-faint',
    today: 'font-semibold text-on-accent-solid',
  },
  chip: {
    base: 'self-stretch min-w-0 overflow-hidden rounded-e-segment border-s-2 px-1 items-start',
  },
  chipTitle: {
    base: 'self-stretch text-caption font-medium text-text text-start truncate',
  },
  more: {
    base: 'self-stretch px-1 text-caption text-muted text-start',
  },
  /** The list view: a day's heading, then its events as rows, each a tint of its hue with its bar at the start. */
  agendaDay: {
    base: 'self-stretch gap-1.5',
  },
  agendaHead: {
    base: 'text-footnote font-semibold text-muted',
    today: 'text-accent',
  },
  agendaList: {
    base: 'self-stretch gap-1',
  },
  agendaItem: {
    base: 'self-stretch flex-row items-start gap-3 rounded-e-segment border-s-3 px-3 py-2 min-h-11',
  },
  /** The start over the end, each a line that never wraps; wide enough for the longest time. */
  agendaTime: {
    base: 'min-w-20 shrink-0 gap-0.5',
    start: 'text-footnote text-text text-start tabular-nums whitespace-nowrap',
    end: 'text-footnote text-muted text-start tabular-nums whitespace-nowrap',
  },
  agendaWords: {
    base: 'grow basis-0 min-w-0 gap-0.5',
  },
  agendaTitle: {
    base: 'self-stretch text-body font-medium text-text text-start break-words',
  },
  agendaDetail: {
    base: 'self-stretch text-footnote text-muted text-start break-words',
  },
  agendaEmpty: {
    base: 'self-stretch py-6 text-body text-muted text-center',
  },
} as const;
