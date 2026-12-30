<!-- Generated from the doc file by scripts/generate.mjs; do not edit. -->

# IconButton

A button that shows only an icon, with a name that is always read. Status: preview.

```ts
import { IconButton } from '@liulidesign/core/IconButton';
```

IconButton is a Button drawn as a square with its icon alone, for actions people know by sight: like, share, close, more. It has no visible text, so `label` is required and is what a screen reader says. It takes Button's variants, sizes, loading and disabled states, and is quiet by default. Its label shows as a hint while a pointer rests on it or keyboard focus is on it.

## Examples

### A row of actions

```tsx
import { useLocal } from '@lingxia/view';
import { Said } from '../example';
import { IconButton } from '@liulidesign/core/IconButton';

/** The label is never drawn and always read: name what the press does. */
export function Toolbar() {
  const liked = useLocal(0);
  return (
    <Said>
      {say => (
        <view className="flex-row items-center gap-1">
          <IconButton label="Like" icon="heart" onClick={() => liked.set(liked.value + 1)} data-testid="like" />
          <IconButton label="Share" icon="share" onClick={() => say('Shared')} data-testid="share" />
          <IconButton label="Bookmark" icon="bookmark" onClick={() => say('Bookmarked')} />
          <IconButton label="More actions" icon="more" onClick={() => say('Opened More actions')} />
          <text role="status" data-testid="likes" className="ps-2 text-footnote text-muted tabular-nums">{`${liked.value} likes`}</text>
        </view>
      )}
    </Said>
  );
}
```

### Variants

```tsx
import { Said } from '../example';
import { IconButton } from '@liulidesign/core/IconButton';

export function Variants() {
  return (
    <Said>
      {say => (
        <view className="flex-row items-center gap-3">
          <IconButton label="Add" icon="add" variant="primary" onClick={() => say('Added')} data-testid="add" />
          <IconButton label="Edit" icon="edit" variant="secondary" onClick={() => say('Opened Edit')} />
          <IconButton label="Settings" icon="settings" onClick={() => say('Opened Settings')} data-testid="quiet" />
          <IconButton label="Delete" icon="delete" variant="destructive" onClick={() => say('Deleted')} />
        </view>
      )}
    </Said>
  );
}
```

### Sizes

```tsx
import { Said } from '../example';
import { IconButton } from '@liulidesign/core/IconButton';

export function Sizes() {
  return (
    <Said>
      {say => (
        <view className="flex-row items-center gap-3">
          <IconButton label="Search, small" icon="search" size="sm" variant="secondary" onClick={() => say('Searched, small')} data-testid="small" />
          <IconButton label="Search, medium" icon="search" variant="secondary" onClick={() => say('Searched, medium')} data-testid="medium" />
          <IconButton label="Search, large" icon="search" size="lg" variant="secondary" onClick={() => say('Searched, large')} data-testid="large" />
        </view>
      )}
    </Said>
  );
}
```

### At the end of a row

```tsx
import { useLocal } from '@lingxia/view';
import { Item } from '@liulidesign/core/Item';
import { IconButton } from '@liulidesign/core/IconButton';

/** At the end of a row, an icon button acts on that row alone. */
export function InRows() {
  const removed = useLocal<readonly string[]>([]);
  const files = ['Budget.xlsx', 'Notes.txt', 'Plan.pdf'].filter(name => !removed.value.includes(name));
  return (
    <view role="list" aria-label="Attachments" className="divide-y divide-line">
      {files.map(name => (
        <view key={name} role="listitem">
          <Item
            label={name}
            endContent={<IconButton label={`Remove ${name}`} icon="close" size="sm" onClick={() => removed.set([...removed.value, name])} data-testid={`remove-${name}`} />}
          />
        </view>
      ))}
    </view>
  );
}
```

## Props

| Prop | Type | Default | Description |
| --- | --- | --- | --- |
| `label` (required) | `string` |  | The accessible name: what pressing it does ("Delete note"). Not drawn, so it is never optional. |
| `icon` (required) | `IconRef` |  | The icon, by name or as a definition. |
| `variant` | `ButtonVariant` | `'ghost'` | In a ButtonGroup the group's variant, unless set here. Quiet by default: an icon button is rarely the main action. `glass` for a control floating over content, `glass-prominent` for the one primary action there. |
| `size` | `ButtonSize` | `'md'` | 32, 40 or 48 points square. In a ButtonGroup the group's size, unless set here. |
| `edge` | `ButtonEdge` |  | At the edge of a row: the square's inset hangs past that side, so the icon's drawing lines up with the content edge. |
| `keepFocus` | `boolean` | `false` | A press leaves the focused editor editing, its caret, selection and keyboard kept: for a format bar. |
| `ref` | `ElementHandle` |  | A `useElement()` handle attached to the button: to bring focus back to it after an action. |
| `disabled` | `boolean` | `false` |  |
| `disabledMessage` | `string` |  | Why it is disabled: read as its description while disabled; not drawn. |
| `loading` | `boolean` | `false` | Shows a spinner in place of the icon and ignores presses. |
| `hasTooltip` | `boolean` | `true` | Shows `label` as a hint while a pointer rests on it or keyboard focus is on it. |
| `className` | `string` |  |  |
| `data-testid` | `string` |  |  |
| `glassId` | `string` |  | Ties this button to the glass control that replaces it under the same direct parent, so one moves into the other: both take the same `useId()`, and one is rendered at a time. |
| `glassTint` | `Color` |  | Tints the glass with a theme or CSS color. Not alone in saying what the button does: a solid look may drop it. |
| `onClick` | `((event: ClickEvent) => void)` |  | Runs on press, before `clickAction`; `event.timeStamp` is when the press arrived. |
| `clickAction` | `(() => void \| Promise<unknown>)` |  | An action, such as a Logic action. A returned promise shows the button loading until it settles; a rejection is logged with the label. |
| `expanded` | `boolean` |  | Whether what the button shows and hides in place is open: read as expanded or collapsed, never drawn. Unset, the button is read as opening nothing. Not for the trigger of a Menu or a Popover, which reports it by itself. |
| `to` | `LinkTarget` |  | Makes it a link that goes there on press: `{ page, params }`, `{ tab }`, `{ back: 1 }`. Read as a link; Enter opens it and Space does not. |

- `onClick` + `clickAction` + `expanded` | `to`: props from one side only.

## Anatomy

| Part | Element | Required | Description |
| --- | --- | --- | --- |
| root | `<button>` | yes | The button: a square of 32, 40 or 48 points with the icon centered, in Button's variant; the spinner takes the icon's place while loading. |

## What an app may override

- `className`: classes merged after the component's own, so they win.
- It reads no Liuli scale token.
- It paints with no color role of its own.

## Accessibility

- Pattern: button.
- Name: label.
- Description: disabledMessage, while disabled.
- States: disabled (from disabled); busy (from loading, or a pending clickAction); expanded (from expanded).
- Press target: sm 32 px, md 40 px, lg 48 px.
- Role button, named by `label`; the icon is hidden. The name stays the same while loading.
- The label shows as a Tooltip on hover and keyboard focus; `hasTooltip={false}` turns it off where the name is drawn beside it. A Tooltip around it, or a Menu it opens, keeps the one hint.
- On touch, a finger reaches a 32 or 40 point button within 44 points around it, never over a neighbor; the drawn square stays its size.
- The quiet variant has no edge at rest, so it relies on its place (a toolbar, the end of a row) to read as a control.

| Contrast | Pair | Minimum | Light | Dark |
| --- | --- | --- | --- | --- |
| quiet icon on a card | `text` on `surface` | 3:1 | 16.26:1 | 13.87:1 |
| quiet icon under the pointer | `text` on `text/5` over `surface` | 3:1 | 14.76:1 | 12.27:1 |
| primary icon | `on-accent-solid` on `accent-solid` | 3:1 | 5.62:1 | 4.80:1 |
| destructive icon | `on-danger-solid` on `danger-solid` | 3:1 | 5.21:1 | 4.82:1 |
| disabled icon | `text-muted` on `text/6` over `surface` | 3:1 | 5.24:1 | 5.72:1 |

Ratios are computed from @lingxia/view/theme and rounded down.

## Guidance

- Do: Name the action in `label`, with its object when rows repeat: "Remove Budget.xlsx".
- Do: Use it for actions with an icon people already know; otherwise use a Button with text.
- Do: Keep it quiet in a toolbar or a row; use `secondary` or `primary` when it stands alone.
- Do: Group related icon buttons in a ButtonGroup, so arrow keys move among them.
- Don't: Use an icon button as the only way to a destructive action without a confirmation.
- Don't: Put two icon buttons with the same icon and different meanings on one screen.
- Don't: Shrink it with a class; use `size`.

## Not yet

| Missing | Needs | Meanwhile |
| --- | --- | --- |
| The label shown as a tooltip on hover and keyboard focus. | a hint that opens from any control | The label is read by assistive tech only. |

Related: Button, ButtonGroup, Icon.
