import type { ComponentDoc } from '../doc';

export const doc: ComponentDoc = {
  name: 'ListDetail',
  category: 'content',
  status: 'preview',
  since: '2026-11-18',
  summary: 'A list and the detail of the row chosen in it: side by side on a wide screen, one over the other on a phone',
  description:
    'ListDetail lays out a list and the record chosen in it from one tree, driven by one value: the chosen row\'s id. ' +
    'The panes sit side by side whenever the caller reads `regular`, even in a narrower container. The list starts at `paneWidth` (360 pt by default) and shrinks to 240 pt before the detail drops below 360 pt. At 576 pt the default list takes 240 pt and the detail takes 336 pt. A `paneWidth` below 240 pt stays as set. ' +
    'The list stays `compact`. The detail stays `compact` on a compact page. Otherwise it becomes `regular` at 600 pt of its own width, even with the list hidden. Below 480 pt it uses 16 pt side padding. ' +
    'ListDetail starts with the page width and uses its own width once measured. A vertical fold sets the seam only when ListDetail spans the page and both leaves are at least 240 pt wide. ' +
    'On a phone the list fills the screen; choosing a row opens its detail over it, under a way back, and Back returns to the list where it was scrolled. ' +
    'The list and selected record keep edits and scroll positions across resizes and folds. The placeholder does too until a row is selected. Choosing a different row starts the detail at the top. A deep link that sets the value opens the record directly. ' +
    'With `resizable` the list\'s edge drags, or steps with the arrow keys, between `minPaneWidth` and `maxPaneWidth`, and `onPaneWidthChange` reports where it ended.',
  keywords: ['list detail', 'master detail', 'two pane', 'split view', 'sidebar layout', 'workspace', 'adaptive', 'foldable'],
  propsType: 'ListDetailProps',
  otherPropsTypes: ['ListDetailListProps', 'ListDetailDetailProps'],
  recipe: { map: 'listDetailRecipe', parts: 'listDetailParts' },
  anatomy: [
    { part: 'root', required: true, description: 'Fills its page: the two panes side by side, or the one a phone shows.' },
    { part: 'list', required: true, description: 'The list pane, a group named by `listLabel`, with a hairline at its end. On a phone it stays mounted while the detail covers it, so its scroll survives.' },
    { part: 'detail', required: true, description: 'The detail pane, a group named by `title`; on a phone it slides in from the end edge and out again, unless motion is reduced.' },
    { part: 'back', required: false, description: 'Phone: the back button, named by `listLabel`, alone in its row outside the detail\'s scroll.' },
    { part: 'scroll', required: true, description: 'In each pane, so the two scroll apart.' },
    { part: 'listInner', required: true, description: 'The list\'s padding.' },
    { part: 'detailInner', required: true, description: 'The detail\'s padding and cap, held to the start of its pane.' },
    { part: 'placeholder', required: false, description: 'Wide screen, nothing chosen: what choosing a row will show.' },
    { part: 'actions', required: false, description: 'With `actions`: a row under the detail\'s scroll, behind a hairline, that stays in view.' },
    { part: 'handle', required: false, description: 'With `resizable`: a strip over the list\'s hairline, named "Resize" and the list, that a drag or the arrow keys move.' },
    { part: 'handleLine', required: false, description: 'The edge drawn while a pointer is over the strip, in the accent while held.' },
  ],
  accessibility: {
    pattern: null,
    name: 'listLabel',
    description: [],
    states: [],
    keyboard: [
      { keys: 'Arrow keys on the edge', effect: 'Widen or narrow the list by 16 pt' },
    ],
    contrast: [],
    notes: [
      'Each pane is a group named by its label, so a screen reader can move between them; the detail\'s name follows the chosen record.',
      'The chosen row says so itself: pass `selected` to its Item.',
      'On a phone Back leaves the detail for the list, as the back button does; it is taken only with `bind`, or `value` with `onChange`.',
    ],
  },
  guidance: {
    do: [
      'Hold the choice in Logic with `value` and `onChange` when a deep link can open a record; use `bind` when the page alone knows it.',
      'Give `<ListDetail.Detail>` a `placeholder`, so a wide screen says what choosing a row will show.',
      'Put the actions on the chosen record in `actions`, so a long record never hides them.',
      'Start the detail with the record\'s own heading: the bar carries only Back, on a phone as on a wide screen, so the title shows once.',
      'Put it straight in a `<page>`: it sizes the panes to the page, and at a fold to its leaves.',
      'Use `contentWidth="prose"` for reading and `wide` for tables or examples.',
    ],
    dont: [
      'Build a phone page and a wide page apart just to switch between one pane and two.',
      'Put it inside a `<scroll>`, or a scroll inside its panes; each pane scrolls itself.',
    ],
  },
  examples: [
    { name: 'Orders', title: 'Orders, with an action on the chosen one' },
    { name: 'Workspace', title: 'A mail workspace held by the caller' },
  ],
  gaps: [],
  limits: [
    'On a phone the detail slides over the list, so both stay `canvas`, also in a page shown as a sheet or drawer, whose floor is `surface-overlay`; side by side they take the page\'s floor.',
  ],
  related: ['Split', 'Item', 'NavList'],
  gallery: {
    specimen: 'Specimen',
    tagline: 'List and detail',
    order: 17,
    page: {
      lead: 'Use ListDetail when choosing a row in a list opens its record: side by side on a wide or unfolded screen, one over the other on a phone, with Back.',
      stage: 'bare',
      hero: 'Orders',
    },
  },
};
