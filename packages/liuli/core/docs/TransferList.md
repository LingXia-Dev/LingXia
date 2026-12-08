<!-- Generated from the doc file by scripts/generate.mjs; do not edit. -->

# TransferList

Two lists, available and chosen, with checked items moved between them. Status: preview.

```ts
import { TransferList } from '@liulidesign/core/TransferList';
```

TransferList sets the items not chosen beside the chosen ones, each pane with its count, a search with `hasSearch`, and a box that checks every item shown. Check items in either pane and the arrow between moves them across; both panes keep the items' order. Side by side on a wide screen, stacked on a phone. Checks on items a search hides are kept and move too. A disabled item stays on its side.

## Examples

### Who works on a project

```tsx
import { useLocal } from '@lingxia/view';
import { TransferList, type TransferListItem } from '@liulidesign/core/TransferList';

const people: TransferListItem[] = [
  { value: 'ana', label: 'Ana Silva', description: 'Design' },
  { value: 'ben', label: 'Ben Okafor', description: 'Engineering' },
  { value: 'chen', label: 'Chen Wei', description: 'Engineering' },
  { value: 'dara', label: 'Dara Novak', description: 'Research' },
  { value: 'eli', label: 'Eli Haddad', description: 'Support' },
  { value: 'fay', label: 'Fay Moreau', description: 'Design' },
  { value: 'gus', label: 'Gus Larsen', description: 'Owner, always on the project', disabled: true },
  { value: 'hana', label: 'Hana Sato', description: 'Marketing' },
];

/** Who works on a project: check people on either side and move them across; each pane searches on its own. */
export function Members() {
  const members = useLocal<readonly string[]>(['chen', 'gus']);
  return (
    <view className="gap-2">
      <TransferList label="Project members" targetLabel="On the project" items={people} bind={members} hasSearch data-testid="members" />
      <text className="text-footnote text-muted" data-testid="said">{`On the project: ${members.value.join(', ')}`}</text>
    </view>
  );
}
```

### A short list without the searches

```tsx
import { useLocal } from '@lingxia/view';
import { TransferList } from '@liulidesign/core/TransferList';

/** A short list without the searches. */
export function Columns() {
  const columns = useLocal<readonly string[]>(['name', 'status']);
  const items = ['Name', 'Status', 'Owner', 'Due date', 'Priority'].map(label => ({ value: label.toLowerCase().replace(' ', '-'), label }));
  return <TransferList label="Table columns" sourceLabel="Hidden" targetLabel="Shown" items={items} bind={columns} data-testid="columns" />;
}
```

## Props

| Prop | Type | Default | Description |
| --- | --- | --- | --- |
| `bind` | `Local<readonly string[]>` |  | A View-local cell holding the chosen values; use it or `value` with `onChange`. |
| `value` | `readonly string[]` |  | The chosen items' values. |
| `onChange` | `((value: readonly string[]) => void)` |  | Runs with the chosen values after a move, in the items' order. |
| `label` (required) | `string` |  | Names the whole for assistive tech: "Team members". |
| `items` (required) | `readonly TransferListItem[]` |  | Every item, chosen or not, in the order both panes list them. |
| `sourceLabel` | `string` |  | The pane of items not chosen. Defaults to "Available" in the page's language. |
| `targetLabel` | `string` |  | The pane of chosen items. Defaults to "Chosen" in the page's language. |
| `hasSearch` | `boolean` | `false` | A search over each pane's labels, for long lists. |
| `disabled` | `boolean` | `false` | Disables both panes and the moves. |
| `className` | `string` |  |  |
| `data-testid` | `string` |  | On the root; the panes' lists are `<testid>-source` and `<testid>-target` (a box `<testid>-source-<value>`), their searches `-source-search` and `-target-search`, the moves `-add` and `-remove`. |

- `bind` | `value` + `onChange`: props from one side only.

## TransferListItem props

| Prop | Type | Default | Description |
| --- | --- | --- | --- |
| `value` (required) | `string` |  | What `value` and `onChange` carry. |
| `label` (required) | `string` |  |  |
| `description` | `string` |  | A second line under the label. |
| `disabled` | `boolean` | `false` | Stays on its side, checked or not. |

## Anatomy

| Part | Element | Required | Description |
| --- | --- | --- | --- |
| root | `<view>` | yes | A group named by `label`: the two panes and the moves between them. |
| pane | `<view>` | yes | An outlined box per side. |
| header | `<view>` | yes | The pane's title and count. |
| title | `<text>` | yes | "Available" or "Chosen" in the page's language unless `sourceLabel` or `targetLabel` is set; a heading. |
| count | `<text>` | yes | How many items the pane holds, or how many of them are checked. |
| search | `<SearchField>` | no | With `hasSearch`: narrows the pane to the items whose label contains its text. |
| scroll | `<scroll>` | yes | Holds the list at a fixed height, so both panes stay in reach. |
| list | `<CheckboxList>` | yes | A divided CheckboxList, its first box checking every item shown. |
| empty | `<text>` | no | "Nothing here", or "No matches" when the search hides every item. |
| moves | `<view>` | yes | The two arrows: in a column between the panes on a wide screen, in a row between them on a phone. |
| move | `<IconButton>` | yes | Moves the checked items to the other pane; disabled while none are checked. |

## What an app may override

- `className`: classes merged after the recipe's, so they win.
- The recipe, `transferListRecipe` from `@liulidesign/core/TransferList/recipe`: the classes of each part, to style an element of your own to match. The component does not read a changed copy.
- Scale tokens it reads, set in the app's stylesheet under `@theme`: `--text-footnote`, `--text-callout`, `--radius-container`.
- Colour roles it paints with, set by the theme pack: `line`, `surface`, `text`, `text-muted`.

## Accessibility

- Pattern: none.
- Name: label.
- Description: none.
- Space: Checks or clears the focused item.
- Enter or Space: On an arrow: moves the checked items.
- Press target: sm 32 px.
- Each arrow is named by where it moves to and how many items are checked: "Move 2 items to Chosen".
- Each pane's title is a heading, so a screen reader can jump between the panes.

| Contrast | Pair | Minimum | Light | Dark |
| --- | --- | --- | --- | --- |
| count | `text-muted` on `surface` | 4.5:1 | 5.89:1 | 6.64:1 |

Ratios are computed from @lingxia/view/theme and rounded down.

## Guidance

- Do: Use it when people choose many items from a long list and want to see both what they chose and what they left.
- Do: Name the panes for what they mean: "On the project", "Shown".
- Don't: Use it for a short list; a CheckboxList shows the same choice in one place.

## Not yet

| Missing | Needs | Meanwhile |
| --- | --- | --- |
| Dragging items between the panes, and reordering the chosen ones. | drag between two lists with a drop indicator | Items move by checking them and pressing an arrow; the chosen pane keeps the items' order. |

## Limits

- Search matches labels, case ignored; descriptions are not searched.

Related: CheckboxList, MultiSelect, Tokenizer.
