import type { ComponentDoc } from '../doc';

export const doc: ComponentDoc = {
  name: 'TransferList',
  category: 'selection',
  status: 'preview',
  since: '2026-12-03',
  summary: 'Two lists, available and chosen, with checked items moved between them',
  description:
    'TransferList sets the items not chosen beside the chosen ones, each pane with its count, a search with `hasSearch`, and a box that checks every item shown. ' +
    'Check items in either pane and the arrow between moves them across; both panes keep the items\' order. Side by side on a wide screen, stacked on a phone. ' +
    'Checks on items a search hides are kept and move too. A disabled item stays on its side.',
  keywords: ['transfer list', 'dual list', 'shuttle', 'picklist', 'move items', 'assign', 'members', 'columns'],
  propsType: 'TransferListProps',
  otherPropsTypes: ['TransferListItem'],
  recipe: { map: 'transferListRecipe', parts: 'transferListParts' },
  anatomy: [
    { part: 'root', required: true, description: 'A group named by `label`: the two panes and the moves between them.' },
    { part: 'pane', required: true, description: 'An outlined box per side.' },
    { part: 'header', required: true, description: 'The pane\'s title and count.' },
    { part: 'title', required: true, description: '"Available" or "Chosen" in the page\'s language unless `sourceLabel` or `targetLabel` is set; a heading.' },
    { part: 'count', required: true, description: 'How many items the pane holds, or how many of them are checked.' },
    { part: 'search', required: false, description: 'With `hasSearch`: narrows the pane to the items whose label contains its text.' },
    { part: 'scroll', required: true, description: 'Holds the list at a fixed height, so both panes stay in reach.' },
    { part: 'list', required: true, description: 'A divided CheckboxList, its first box checking every item shown.' },
    { part: 'empty', required: false, description: '"Nothing here", or "No matches" when the search hides every item.' },
    { part: 'moves', required: true, description: 'The two arrows: in a column between the panes on a wide screen, in a row between them on a phone.' },
    { part: 'move', required: true, description: 'Moves the checked items to the other pane; disabled while none are checked.' },
  ],
  accessibility: {
    pattern: null,
    name: 'label',
    description: [],
    states: [],
    keyboard: [{ keys: 'Space', effect: 'Checks or clears the focused item' }, { keys: 'Enter or Space', effect: 'On an arrow: moves the checked items' }],
    target: { sm: 32 },
    contrast: [
      { what: 'count', pair: ['text-muted', 'surface'], minimum: '4.5:1' },
    ],
    notes: [
      'Each arrow is named by where it moves to and how many items are checked: "Move 2 items to Chosen".',
      'Each pane\'s title is a heading, so a screen reader can jump between the panes.',
    ],
  },
  guidance: {
    do: [
      'Use it when people choose many items from a long list and want to see both what they chose and what they left.',
      'Name the panes for what they mean: "On the project", "Shown".',
    ],
    dont: [
      'Use it for a short list; a CheckboxList shows the same choice in one place.',
    ],
  },
  examples: [
    { name: 'Members', title: 'Who works on a project' },
    { name: 'Columns', title: 'A short list without the searches' },
  ],
  gaps: [
    {
      missing: 'Dragging items between the panes, and reordering the chosen ones.',
      needs: 'drag between two lists with a drop indicator',
      today: 'Items move by checking them and pressing an arrow; the chosen pane keeps the items\' order.',
    },
  ],
  limits: [
    'Search matches labels, case ignored; descriptions are not searched.',
  ],
  related: ['CheckboxList', 'MultiSelect', 'Tokenizer'],
  gallery: {
    specimen: 'Specimen',
    tagline: 'Move between lists',
    order: 10,
    page: {
      lead: 'Use a transfer list when people pick many items and need to see both sides.',
      hero: 'Members',
      variants: [{ name: 'Columns', title: 'A short list without the searches' }],
    },
  },
};
