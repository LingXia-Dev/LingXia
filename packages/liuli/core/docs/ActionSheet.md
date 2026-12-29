<!-- Generated from the doc file by scripts/generate.mjs; do not edit. -->

# ActionSheet

A short list of actions about one thing, with Cancel apart from them. Status: preview.

```ts
import { ActionSheet } from '@liulidesign/core/ActionSheet';
```

ActionSheet asks what to do with one thing: a photo, a draft, a message. Its rows are the answers, each a verb, a destructive one in the danger color; Cancel stands apart under a hairline. On a phone it is a sheet on the bottom edge, in reach of a thumb, that drags off to cancel; on a wide window it is a small panel in the middle. Choosing a row closes the sheet and runs its action. The window feedback layer draws `lx.ui.actionSheet` with it.

## Examples

### Actions on a photo, with icons, the destructive one last

```tsx
import { useLocal } from '@lingxia/view';
import { Button } from '@liulidesign/core/Button';
import { ActionSheet } from '@liulidesign/core/ActionSheet';

/** What to do with a photo: a few actions with icons, the destructive one last, Cancel apart. */
export function Basic() {
  const open = useLocal(false);
  const done = useLocal('Nothing yet');
  const act = (what: string) => () => done.set(what);
  return (
    <view className="gap-3">
      <Button label="Photo options" width="content" onClick={() => open.set(true)} data-testid="photo-open" />
      <text role="status" className="text-footnote text-muted" data-testid="photo-done">{done.value}</text>
      <ActionSheet open={open.value} onOpenChange={next => open.set(next)} label="This photo"
        items={[
          { label: 'Share', icon: 'share', onClick: act('Shared'), 'data-testid': 'photo-share' },
          { label: 'Duplicate', icon: 'copy', onClick: act('Duplicated'), 'data-testid': 'photo-duplicate' },
          { label: 'Add to album', icon: 'folder', onClick: act('Added to an album'), 'data-testid': 'photo-album' },
          { label: 'Delete', icon: 'delete', variant: 'destructive', onClick: act('Deleted'), 'data-testid': 'photo-delete' },
        ]}
        data-testid="photo"
      />
    </view>
  );
}
```

### A question with its consequence under the title

```tsx
import { useLocal } from '@lingxia/view';
import { Button } from '@liulidesign/core/Button';
import { ActionSheet } from '@liulidesign/core/ActionSheet';

/** A question with its consequence spelled out under the title; the rows are its answers. */
export function WithMessage() {
  const open = useLocal(false);
  const done = useLocal('Draft open');
  return (
    <view className="gap-3">
      <Button label="Close draft" width="content" onClick={() => open.set(true)} data-testid="draft-open" />
      <text role="status" className="text-footnote text-muted" data-testid="draft-done">{done.value}</text>
      <ActionSheet open={open.value} onOpenChange={next => open.set(next)} label="Close this draft?"
        description="Unsaved changes are lost if you discard it."
        items={[
          { label: 'Save draft', onClick: () => done.set('Draft saved'), 'data-testid': 'draft-save' },
          { label: 'Discard', variant: 'destructive', onClick: () => done.set('Draft discarded'), 'data-testid': 'draft-discard' },
        ]}
        data-testid="draft"
      />
    </view>
  );
}
```

### No drawn title: the rows speak for themselves

```tsx
import { useLocal } from '@lingxia/view';
import { Button } from '@liulidesign/core/Button';
import { ActionSheet } from '@liulidesign/core/ActionSheet';

/** No title to draw: the sheet keeps it as its name, and the rows speak for themselves. */
export function Untitled() {
  const open = useLocal(false);
  const sort = useLocal('Newest first');
  return (
    <view className="gap-3">
      <Button label={sort.value} endIcon="chevron-down" width="content" onClick={() => open.set(true)} data-testid="order-open" />
      <ActionSheet open={open.value} onOpenChange={next => open.set(next)} label="Order" labelHidden
        items={['Newest first', 'Oldest first', 'By name'].map(name => ({ label: name, onClick: () => sort.set(name), 'data-testid': `order-${name}` }))}
        data-testid="order"
      />
    </view>
  );
}
```

## Props

| Prop | Type | Default | Description |
| --- | --- | --- | --- |
| `open` (required) | `boolean` |  | Whether it is shown. |
| `onOpenChange` (required) | `(open: boolean) => void` |  | Called with `false` on Cancel, Escape, back, a tap outside or a drag off, and when an action is chosen. |
| `label` (required) | `string` |  | The title, and the sheet's accessible name: what the actions act on ("This photo"). |
| `labelHidden` | `boolean` | `false` | Keeps `label` as the name without drawing it. |
| `description` | `string` |  | One or two sentences under the title, read as the sheet's description. |
| `items` (required) | `readonly ActionSheetItem[]` |  | The actions, in order. |
| `cancelLabel` | `string` |  | Names the cancel row. Defaults to "Cancel" in the page's language. |
| `data-testid` | `string` |  |  |

## Anatomy

| Part | Element | Required | Description |
| --- | --- | --- | --- |
| panel | `<dialog>` | yes | The dialog: on the bottom edge on a phone, rounded at the top; in the middle when wider. |
| grabber | `<view>` | no | On a phone, the handle at the top edge; decoration, hidden from assistive tech. |
| header | `<view>` | no | The title, `label` in footnote type above the rows, unless `labelHidden`. |
| message | `<scroll>` | no | The description's scroll: in a sheet too low for everything it gives way before the rows, with a hairline where more of it lies. |
| description | `<text>` | no | `description`, in footnote type under the title. |
| body | `<scroll>` | yes | The rows' scroll, for more rows than fit; the title and Cancel stay put. |
| actions | `<view>` | yes | The rows, in order; each a button with an optional icon. With any icon, every row keeps the icon's space, so the labels line up. |
| cancel | `<view>` | yes | Cancel, apart from the actions by space alone. |

## What an app may override

- No class props: it takes its look from its props, the tokens and the roles below.
- Scale tokens it reads, set in the app's stylesheet under `@theme`: `--spacing-control-md`, `--spacing-control-lg`, `--text-footnote`, `--text-body`, `--radius-control`, `--radius-dialog`.
- Color roles it paints with, set by the theme: `danger`, `line-strong`, `text`, `text-muted`.

## Accessibility

- Pattern: dialog.
- Name: label.
- Description: description.
- States: modal (from open); disabled (from items[].disabled).
- Tab, Shift+Tab: Moves between the rows and Cancel; focus stays in the sheet..
- Enter, Space: Chooses the focused row: the sheet closes and its action runs..
- Escape: onOpenChange(false): cancels..
- The panel is glass by itself, and solid where the device or a setting asks for it; `"glass": "solid"` in the theme turns it off.
- Android back, the screen reader dismiss gesture, a tap outside and, on a phone, a drag off screen all cancel, like Escape.
- The sheet pads its bottom by the safe area, so Cancel clears the home indicator.

| Contrast | Pair | Minimum | Light | Dark |
| --- | --- | --- | --- | --- |
| row label | `text` on `surface-overlay` | 4.5:1 | 16.26:1 | 10.11:1 |
| destructive row label | `danger` on `surface-overlay` | 4.5:1 | 5.21:1 | 5.43:1 |
| description | `text-muted` on `surface-overlay` | 4.5:1 | 5.89:1 | 4.84:1 |

Ratios are computed from @lingxia/view/theme and rounded down.

## Guidance

- Do: Name each row by what it does: "Delete", "Save draft".
- Do: Put the destructive action last among the actions, in the `destructive` variant.
- Do: Say the consequence in `description` when an action cannot be undone.
- Don't: Use it for a long list or a choice of values; use `Select` or a bottom `Dialog` with a list.
- Don't: Put the only way forward in it; an action sheet is always safe to cancel.
- Don't: Repeat Cancel as an item; the sheet has one.

Related: Dialog, Menu, AlertDialog.
