import type { ComponentDoc } from '../doc';

export const doc: ComponentDoc = {
  name: 'Outline',
  category: 'navigation',
  status: 'preview',
  since: '2026-12-03',
  summary: 'A page\'s headings as a contents list that moves the reader and shows each section\'s progress',
  description:
    'Outline lists a page\'s headings, indented by level. Pressing one scrolls its element, found by `id`, to the top of its scroll; ' +
    'pass the scroll\'s `onVisibleChange` `current` as `value` and the tint follows the reading. An app can mark each section done, in progress or locked, as a course does. ' +
    'A Jinshu reader feeds it with `extractOutline(doc)` and its nav handle.',
  keywords: ['outline', 'table of contents', 'toc', 'contents', 'headings', 'on this page', 'sections', 'progress'],
  propsType: 'OutlineProps',
  recipe: { map: 'outlineRecipe', parts: 'outlineParts' },
  anatomy: [
    { part: 'root', required: true, description: 'A group named by `title`.' },
    { part: 'title', required: true, description: 'The list\'s heading: "Contents" in the page\'s language unless `title` is set.' },
    { part: 'item', required: true, description: 'A heading, indented by its level; the one being read is tinted in accent.' },
    { part: 'itemText', required: true, description: 'The heading\'s text on one line, or "(Untitled)" for an empty heading.' },
    { part: 'status', required: false, description: 'With `status`: a tick for done, a dot for in progress, a ring for locked.' },
  ],
  accessibility: {
    pattern: null,
    name: 'title',
    description: [],
    states: [],
    keyboard: [],
    contrast: [
      { what: 'heading', pair: ['text', 'canvas'], minimum: '4.5:1' },
      { what: 'nested heading', pair: ['text-muted', 'canvas'], minimum: '4.5:1' },
      { what: 'heading being read', pair: ['accent', 'accent-soft'], minimum: '4.5:1' },
      { what: 'done', pair: ['success', 'canvas'], minimum: '3:1' },
      { what: 'locked', pair: ['text-muted', 'canvas'], minimum: '3:1' },
    ],
    notes: [
      'Each heading is a button named by its text, followed by its status in words when it has one; the status mark itself is hidden.',
    ],
  },
  guidance: {
    do: [
      'Give each heading on the page the `id` its item names, and pass the scroll\'s `onVisibleChange` `current` as `value`.',
      'Put it in a side column on a wide screen, and behind a Contents button on a phone.',
    ],
    dont: [
      'Use it for a page with one or two headings; there is nothing to move between.',
    ],
  },
  examples: [
    { name: 'OnThisPage', title: 'Beside the page it moves' },
    { name: 'Progress', title: 'With each section\'s progress' },
  ],
  gaps: [],
  limits: [
    'A heading inside a `<List>` row that is not rendered has no element to scroll to; move the list with its `anchor` in `onChange`.',
    'A locked section stays pressable; the app decides what opening it does.',
  ],
  related: ['NavList', 'Popover', 'JinshuView'],
  gallery: {
    specimen: 'Specimen',
    tagline: 'Contents, progress',
    order: 10,
    page: {
      lead: 'Use an outline to let people see a long page\'s sections and move between them.',
      stage: 'bare',
      hero: 'OnThisPage',
      variants: [{ name: 'Progress', title: 'Each section done, in progress or locked' }],
    },
  },
};
