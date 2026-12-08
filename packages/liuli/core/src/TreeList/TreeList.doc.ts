import type { ComponentDoc } from '../doc';

export const doc: ComponentDoc = {
  name: 'TreeList',
  category: 'navigation',
  status: 'preview',
  since: '2026-11-15',
  summary: 'Things inside things, opened in place',
  description:
    'TreeList shows nested nodes as rows set in by their depth: folders and files, the sections of a document. A branch carries a chevron and opens or closes in place; any row can be the selected one. ' +
    'A row can carry a second line, a count, and content of its own at the end; `hasLineGuides` draws a hairline down from each open branch beside its children. ' +
    'The app keeps the selection, and may keep the open branches too. For one level of destinations in groups, use NavList.',
  keywords: ['tree', 'tree view', 'outline', 'folders', 'hierarchy', 'nested', 'file tree'],
  propsType: 'TreeListProps',
  recipe: { map: 'treeListRecipe', parts: 'treeListParts' },
  anatomy: [
    { part: 'root', required: true, description: 'The tree, named by `label`.' },
    { part: 'row', required: true, description: 'One node: a tree item set in by its level.' },
    { part: 'chevron', required: false, description: 'On a branch; it turns when the branch opens. A leaf keeps its width empty.' },
    { part: 'icon', required: false, description: 'An icon before the label; not read.' },
    { part: 'startContent', required: false, description: 'A node\'s own content in place of the icon: an Avatar, a StatusDot; not read.' },
    { part: 'label', required: true, description: 'The node\'s name, cut short with an ellipsis.' },
    { part: 'description', required: false, description: 'A second line under the label, muted and cut short.' },
    { part: 'end', required: false, description: 'A count or a size at the end of the row.' },
    { part: 'endContent', required: false, description: 'The node\'s own content after the count: a Badge, an IconButton. The row then carries the fill around it and its button.' },
    { part: 'guide', required: false, description: 'With `hasLineGuides`: a hairline centred under a parent\'s chevron, down its children.' },
  ],
  accessibility: {
    pattern: 'tree',
    name: 'label',
    description: [],
    states: [
      { state: 'expanded', from: 'openBranches, or defaultOpenBranches and the rows opened since' },
      { state: 'selected', from: 'value or bind' },
      { state: 'disabled', from: 'isDisabled on a node' },
    ],
    keyboard: [
      { keys: 'Up and Down', effect: 'Move between the rows in view' },
      { keys: 'Right', effect: 'Opens a closed branch; on an open one, moves to its first child (Left, right to left)' },
      { keys: 'Left', effect: 'Closes an open branch; on any other row, moves to its parent (Right, right to left)' },
      { keys: 'Enter or Space', effect: 'Selects the row; on a branch it also opens or closes it' },
      { keys: 'A letter', effect: 'Moves to the next row in view whose label starts with it' },
    ],
    target: { md: 36 },
    contrast: [
      { what: 'label', pair: ['text', 'surface'], minimum: '4.5:1' },
      { what: 'selected row', pair: ['text', 'accent-soft'], minimum: '4.5:1' },
      { what: 'count', pair: ['text-muted', 'surface'], minimum: '4.5:1' },
    ],
    notes: [
      'Each row is a tree item that reports its level, whether it is selected, and on a branch whether it is open.',
      'A row with `endText` is read as "label, end text"; a `description` is read as its description.',
      'End content is not part of the row\'s button: a button in it is its own Tab stop with its own name.',
      'Guides are drawn only; the level each row reports already says where it sits.',
      'The selected row is told apart by its fill and its weight.',
    ],
  },
  guidance: {
    do: [
      'Keep it to a few levels; past six, rows stop stepping in.',
      'Open the branches that lead to the current row, so it is in view.',
      'Use `compact` rows (or a compact DensityProvider) for a long tree on a desk with a pointer; keep the comfortable ones for touch.',
    ],
    dont: [
      'Use a tree for a flat list in groups; that is NavList.',
      'Put actions in the rows; a row selects, and a branch also opens.',
    ],
  },
  examples: [
    { name: 'Folders', title: 'Folders and notes' },
    { name: 'Outline', title: 'An outline, opened from outside' },
    { name: 'Guides', title: 'Line guides' },
    { name: 'Described', title: 'A second line, and content at the end' },
    { name: 'People', title: 'Compact rows with an avatar before each name' },
  ],
  gaps: [],
  limits: [
    'Rows are not checked, dragged or loaded on demand.',
  ],
  playground: { props: { label: 'Folders', value: 'coast' }, fixture: true },
  related: ['NavList', 'Details', 'Breadcrumb'],
  gallery: {
    specimen: 'Specimen',
    tagline: 'Nested, in place',
    order: 8,
    page: {
      lead: 'Use a tree for things inside things: folders, an outline.',
      hero: 'Folders',
      variants: [
        { name: 'Outline', title: 'Without icons, three levels deep' },
        { name: 'Guides', title: 'A hairline down each open branch' },
        { name: 'Described', title: 'A second line, a status and a button at the end' },
        { name: 'People', title: 'Compact, an avatar before each name' },
      ],
    },
  },
};
