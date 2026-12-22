import type { ComponentDoc } from '../doc';

export const doc: ComponentDoc = {
  name: 'Timestamp',
  category: 'content',
  status: 'preview',
  since: '2026-11-15',
  summary: 'When something happened, in the words people use',
  description:
    'Timestamp writes a moment as people say it: "12 minutes ago" for today, "Yesterday, 18:30", then the date, with the year only when it is another year. ' +
    'It takes the moment and the present as local date-times from the app, in the page\'s language: Liuli ships English and Chinese, and an lxapp changes a phrase by naming its `@liuli.timestamp.*` key. ' +
    'The time follows the user\'s 12- or 24-hour clock.',
  keywords: ['timestamp', 'time', 'date', 'relative time', 'ago', 'when'],
  propsType: 'TimestampProps',
  recipe: { map: 'timestampRecipe', parts: 'timestampParts' },
  anatomy: [{ part: 'root', required: true, description: 'The text; its size and color come from `className`.' }],
  accessibility: {
    pattern: null,
    name: null,
    description: [],
    states: [],
    keyboard: [],
    target: {},
    contrast: [{ what: 'in the muted color', pair: ['text-muted', 'surface'], minimum: '4.5:1' }],
    notes: [
      'It is read in full, as the date and the time, whatever short form is shown, in a pressable row\'s description too.',
      'Shortened, it shows the full moment in a hint under a resting pointer, and on a long press; in a pressable row a long press is the row\'s, so there only the pointer shows it.',
      'It does not update itself and is not a live region; the app passes a new `now` when it wants the words to move on.',
    ],
  },
  guidance: {
    do: [
      'Use `relative` in lists of recent things; use `date-time` where the exact moment matters, such as a receipt.',
      'Refresh `now` when the screen comes back into view, and about once a minute while it is shown.',
    ],
    dont: [
      'Use it for a length of time; that is Timer.',
      'Pass a time in another zone; convert it to the user\'s own time first.',
    ],
  },
  examples: [
    { name: 'Activity', title: 'An activity list' },
    { name: 'Formats', title: 'The four forms' },
  ],
  gaps: [],
  limits: [
    'When `now` is omitted, reads the host clock via `useNow(\'minute\')` in `env.timeZone`.',
    'Words follow the page\'s language; Liuli ships English and Chinese.',
  ],
  playground: { props: { value: '2026-11-14T09:42', now: '2026-11-14T10:05' } },
  related: ['Timer', 'Calendar', 'DateInput'],
  gallery: {
    specimen: 'Specimen',
    tagline: 'When it happened',
    order: 15,
    page: {
      lead: 'Use a timestamp to say when something happened.',
      hero: 'Activity',
      variants: [
        { name: 'Formats', title: 'Relative, date, time, and date with time' },
      ],
    },
  },
};
