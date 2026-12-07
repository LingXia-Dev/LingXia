import type { ComponentDoc } from '../doc';

export const doc: ComponentDoc = {
  name: 'LogStream',
  category: 'content',
  status: 'preview',
  since: '2026-12-03',
  summary: 'A live log that follows new lines, filters by level and searches',
  description:
    'LogStream shows log lines in the fixed-width face, one row each with its time to the millisecond, its level and its source; warnings and errors tint their rows. ' +
    'ANSI colour codes in a line are drawn in the theme\'s colours. At the end it follows new lines; read further up and it holds still, with a button back to the latest. ' +
    'Above it, toggles filter by level, a search keeps the lines that match and marks the match, and pause holds new lines back until it is released. ' +
    'Append to `items` to grow it; it draws only the rows in view.',
  keywords: ['log', 'logs', 'console', 'terminal output', 'build output', 'tail', 'follow', 'ansi', 'stream'],
  propsType: 'LogStreamProps',
  otherPropsTypes: ['LogEntry'],
  recipe: { map: 'logStreamRecipe', parts: 'logStreamParts' },
  anatomy: [
    { part: 'root', required: true, description: 'The toolbar over the log.' },
    { part: 'toolbar', required: false, description: 'With `hasToolbar`: the level toggles, the search and pause.' },
    { part: 'search', required: false, description: 'Keeps the lines that contain its text; takes the toolbar\'s spare width.' },
    { part: 'frame', required: true, description: 'A sunken well holding the list and the button back to the latest line.' },
    { part: 'list', required: true, description: 'The lines, drawn only while in view.' },
    { part: 'row', required: true, description: 'One line; a warning or an error tints it.' },
    { part: 'time', required: false, description: 'With `hasTimestamps`: the time of day to the millisecond, on the 24-hour clock.' },
    { part: 'level', required: true, description: 'DEBUG, INFO, WARN or ERROR, in the level\'s colour.' },
    { part: 'source', required: false, description: 'What wrote the line, in brackets.' },
    { part: 'text', required: true, description: 'The line, in the colours its ANSI codes ask for.' },
    { part: 'match', required: false, description: 'Where the search matches, on the accent tint.' },
    { part: 'empty', required: false, description: '"Nothing logged yet", or "No lines match" when the filters hide every line.' },
  ],
  accessibility: {
    pattern: null,
    name: 'label',
    description: [],
    states: [],
    keyboard: [],
    contrast: [
      { what: 'line', pair: ['text', 'canvas'], minimum: '4.5:1' },
      { what: 'time', pair: ['text-muted', 'canvas'], minimum: '4.5:1' },
      { what: 'error level', pair: ['danger', 'danger-soft'], minimum: '4.5:1' },
      { what: 'warning level', pair: ['warning', 'warning-soft'], minimum: '4.5:1' },
    ],
    notes: [
      'Each line is named by its level in words, its time, its source and its text, so the colours are not the only sign of a level.',
      'The pause button\'s name says how many lines are waiting.',
    ],
  },
  guidance: {
    do: [
      'Give each entry an `id` that stays the same as lines are appended.',
      'Cap a log that runs for hours: drop the oldest entries past a few thousand.',
    ],
    dont: [
      'Use it for a conversation or a feed; a log is for lines a program writes.',
    ],
  },
  examples: [
    { name: 'Live', title: 'A build that keeps writing' },
    { name: 'Plain', title: 'Without the toolbar or times' },
    { name: 'Empty', title: 'Nothing logged yet' },
  ],
  gaps: [],
  limits: [
    'Search matches plain text, case ignored; it takes no patterns.',
    'ANSI background colours, underline and 256-colour codes draw in the default look.',
    'A line wraps at the box\'s width; it never scrolls sideways.',
  ],
  related: ['Code', 'JumpToLatest', 'SearchField'],
  gallery: {
    specimen: 'Specimen',
    tagline: 'Live logs',
    order: 24,
    page: {
      lead: 'Use a log stream to show what a program writes while it runs.',
      hero: 'Live',
      variants: [{ name: 'Plain', title: 'Without the toolbar or times' }, { name: 'Empty', title: 'Nothing logged yet' }],
    },
  },
};
