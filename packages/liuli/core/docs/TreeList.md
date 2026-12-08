<!-- Generated from the doc file by scripts/generate.mjs; do not edit. -->

# TreeList

Things inside things, opened in place. Status: preview.

```ts
import { TreeList } from '@liulidesign/core/TreeList';
```

TreeList shows nested nodes as rows set in by their depth: folders and files, the sections of a document. A branch carries a chevron and opens or closes in place; any row can be the selected one. A row can carry a second line, a count, and content of its own at the end; `hasLineGuides` draws a hairline down from each open branch beside its children. The app keeps the selection, and may keep the open branches too. For one level of destinations in groups, use NavList.

## Examples

### Folders and notes

```tsx
import { useLocal } from '@lingxia/view';
import { TreeList, type TreeNode } from '@liulidesign/core/TreeList';

const folders: TreeNode[] = [
  {
    id: 'notes', label: 'Notes', icon: 'folder', endText: '48',
    children: [
      { id: 'travel', label: 'Travel', icon: 'folder', endText: '12', children: [
        { id: 'coast', label: 'Trip to the coast', icon: 'file' },
        { id: 'lisbon', label: 'Lisbon in March', icon: 'file' },
      ] },
      { id: 'recipes', label: 'Recipes', icon: 'folder', endText: '9', children: [
        { id: 'bread', label: 'Weekend bread', icon: 'file' },
      ] },
      { id: 'reading', label: 'Reading list', icon: 'file' },
    ],
  },
  { id: 'shared', label: 'Shared with me', icon: 'users', endText: '6', children: [
    { id: 'plan', label: 'Q3 plan', icon: 'file' },
  ] },
  { id: 'archive', label: 'Archive', icon: 'folder', isDisabled: true },
];

/** Folders with their notes: a branch opens in place, and the row that was pressed is the current one. */
export function Folders() {
  const current = useLocal<string | null>('coast');
  return (
    <view className="gap-2">
      <TreeList label="Folders" items={folders} bind={current} defaultOpenBranches={['notes', 'travel']} data-testid="folders" />
      <text role="status" className="text-footnote text-muted">{`Current: ${current.value}`}</text>
    </view>
  );
}
```

### An outline, opened from outside

```tsx
import { useLocal } from '@lingxia/view';
import { TreeList, type TreeNode } from '@liulidesign/core/TreeList';

const outline: TreeNode[] = [
  { id: 'intro', label: 'Introduction' },
  { id: 'setup', label: 'Setting up', children: [
    { id: 'install', label: 'Install' },
    { id: 'first', label: 'Your first page', children: [{ id: 'layout', label: 'Layout' }, { id: 'state', label: 'State' }] },
  ] },
  { id: 'publish', label: 'Publishing' },
];

/** An outline without icons, opened from outside. */
export function Outline() {
  const current = useLocal<string | null>('layout');
  const open = useLocal<readonly string[]>(['setup', 'first']);
  return <TreeList label="Contents" items={outline} bind={current} openBranches={open.value} onOpenBranchesChange={next => open.set(next)} data-testid="outline" />;
}
```

### Line guides

```tsx
import { useLocal } from '@lingxia/view';
import { TreeList, type TreeNode } from '@liulidesign/core/TreeList';

const outline: TreeNode[] = [
  { id: 'intro', label: 'Introduction' },
  { id: 'setup', label: 'Setting up', children: [
    { id: 'install', label: 'Install' },
    { id: 'first', label: 'Your first page', children: [{ id: 'layout', label: 'Layout' }, { id: 'state', label: 'State' }] },
  ] },
  { id: 'publish', label: 'Publishing' },
];

/** The outline with guides: a hairline runs down from each open branch beside its children. */
export function Guides() {
  const current = useLocal<string | null>('state');
  return (
    <TreeList
      label="Contents"
      items={outline}
      bind={current}
      defaultOpenBranches={['setup', 'first']}
      hasLineGuides
      data-testid="guides"
    />
  );
}
```

### A second line, and content at the end

```tsx
import { useLocal } from '@lingxia/view';
import { Badge } from '@liulidesign/core/Badge';
import { Said } from '../example';
import { IconButton } from '@liulidesign/core/IconButton';
import { TreeList, type TreeNode } from '@liulidesign/core/TreeList';

/** Rows with a second line, and the row's own content at the end: a status, a button with its own action. */
export function Described() {
  const current = useLocal<string | null>('cart');
  return (
    <Said>
      {say => {
        const project: TreeNode[] = [
          { id: 'src', label: 'src', icon: 'folder', description: 'The app\'s source', children: [
            { id: 'cart', label: 'cart.ts', icon: 'file', description: 'Edited 2 minutes ago', endContent: <Badge label="Changed" tone="warning" size="sm" /> },
            { id: 'pay', label: 'pay.ts', icon: 'file', description: 'Edited yesterday' },
          ] },
          { id: 'tests', label: 'tests', icon: 'folder', description: '14 files', endContent: <IconButton label="Run the tests" icon="play" size="sm" variant="ghost" onClick={() => say('Ran the tests')} data-testid="run" />, children: [] },
        ];
        return (
          <TreeList label="Project" items={project} bind={current} defaultOpenBranches={['src']} hasLineGuides data-testid="project" />
        );
      }}
    </Said>
  );
}
```

### Compact rows with an avatar before each name

```tsx
import { useLocal } from '@lingxia/view';
import { Avatar } from '@liulidesign/core/Avatar';
import { DensityProvider } from '@liulidesign/core/density';
import { TreeList, type TreeNode } from '@liulidesign/core/TreeList';

/** A team sidebar on a desk: compact rows, each person's avatar before their name. Type a letter to jump to the next name with it. */
export function People() {
  const current = useLocal<string | null>('rui');
  const person = (id: string, name: string, status?: 'online' | 'away') => ({ id, label: name, startContent: <Avatar name={name} size="xs" status={status} /> });
  const teams: TreeNode[] = [
    { id: 'design', label: 'Design', icon: 'users', endText: '3', children: [person('ana', 'Ana Lima', 'online'), person('bea', 'Beatriz Costa'), person('rui', 'Rui Sousa', 'away')] },
    { id: 'support', label: 'Support', icon: 'users', endText: '2', children: [person('carla', 'Carla Dias', 'online'), person('duarte', 'Duarte Melo')] },
  ];
  return (
    <DensityProvider value="compact">
      <TreeList label="Teams" items={teams} bind={current} defaultOpenBranches={['design', 'support']} data-testid="people" />
    </DensityProvider>
  );
}
```

## Props

| Prop | Type | Default | Description |
| --- | --- | --- | --- |
| `bind` | `Local<string \| null>` |  | A View-local cell the control reads and writes; use it or `value` with `onChange`. |
| `value` | `string \| null` |  | The selected node's id, or null. |
| `onChange` | `((id: string) => void)` |  | Runs with the id of the row that was pressed; a branch is selected and toggled by the same press. |
| `label` (required) | `string` |  | Names the tree for assistive tech: "Folders". |
| `items` (required) | `readonly TreeNode[]` |  |  |
| `openBranches` | `readonly string[]` |  | The ids of the open branches, to hold them outside; pass `onOpenBranchesChange` with it. |
| `onOpenBranchesChange` | `((ids: readonly string[]) => void)` |  | Runs with the open branches' ids after a press opens or closes one. |
| `defaultOpenBranches` | `readonly string[]` | `[]` | The branches open at first, when `openBranches` is not given. |
| `hasLineGuides` | `boolean` | `false` | Hairlines down from each open branch's chevron beside its children, so deep levels read at a glance. |
| `density` | `Density` | `the screen's density, 'comfortable' unless a DensityProvider says otherwise` | `compact` rows are 28 pt tall, for a long tree on a desk with a pointer. |
| `className` | `string` |  |  |
| `data-testid` | `string` |  |  |

- `bind` | `value` + `onChange`: props from one side only.

## Anatomy

| Part | Element | Required | Description |
| --- | --- | --- | --- |
| root | `<view>` | yes | The tree, named by `label`. |
| row | `<button>` | yes | One node: a tree item set in by its level. |
| chevron | `<vector>` | no | On a branch; it turns when the branch opens. A leaf keeps its width empty. |
| icon | `<vector>` | no | An icon before the label; not read. |
| startContent | `<view>` | no | A node's own content in place of the icon: an Avatar, a StatusDot; not read. |
| label | `<text>` | yes | The node's name, cut short with an ellipsis. |
| description | `<text>` | no | A second line under the label, muted and cut short. |
| end | `<text>` | no | A count or a size at the end of the row. |
| endContent | `<view>` | no | The node's own content after the count: a Badge, an IconButton. The row then carries the fill around it and its button. |
| guide | `<view>` | no | With `hasLineGuides`: a hairline centred under a parent's chevron, down its children. |

## What an app may override

- `className`: classes merged after the recipe's, so they win.
- The recipe, `treeListRecipe` from `@liulidesign/core/TreeList/recipe`: the classes of each part, to style an element of your own to match. The component does not read a changed copy.
- Scale tokens it reads, set in the app's stylesheet under `@theme`: `--text-footnote`, `--text-body`, `--radius-control`.
- Colour roles it paints with, set by the theme pack: `accent`, `accent-soft`, `focus`, `line`, `text`, `text-muted`.

## Accessibility

- Pattern: tree.
- Name: label.
- Description: none.
- States: expanded (from openBranches, or defaultOpenBranches and the rows opened since); selected (from value or bind); disabled (from isDisabled on a node).
- Up and Down: Move between the rows in view.
- Right: Opens a closed branch; on an open one, moves to its first child (Left, right to left).
- Left: Closes an open branch; on any other row, moves to its parent (Right, right to left).
- Enter or Space: Selects the row; on a branch it also opens or closes it.
- A letter: Moves to the next row in view whose label starts with it.
- Press target: md 36 px.
- Each row is a tree item that reports its level, whether it is selected, and on a branch whether it is open.
- A row with `endText` is read as "label, end text"; a `description` is read as its description.
- End content is not part of the row's button: a button in it is its own Tab stop with its own name.
- Guides are drawn only; the level each row reports already says where it sits.
- The selected row is told apart by its fill and its weight.

| Contrast | Pair | Minimum | Light | Dark |
| --- | --- | --- | --- | --- |
| label | `text` on `surface` | 4.5:1 | 16.26:1 | 13.87:1 |
| selected row | `text` on `accent-soft` | 4.5:1 | 14.25:1 | 11.26:1 |
| count | `text-muted` on `surface` | 4.5:1 | 5.89:1 | 6.64:1 |

Ratios are computed from @lingxia/view/theme and rounded down.

## Guidance

- Do: Keep it to a few levels; past six, rows stop stepping in.
- Do: Open the branches that lead to the current row, so it is in view.
- Do: Use `compact` rows (or a compact DensityProvider) for a long tree on a desk with a pointer; keep the comfortable ones for touch.
- Don't: Use a tree for a flat list in groups; that is NavList.
- Don't: Put actions in the rows; a row selects, and a branch also opens.

## Limits

- Rows are not checked, dragged or loaded on demand.

Related: NavList, Details, Breadcrumb.
