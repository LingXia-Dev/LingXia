<!-- Generated from the doc file by scripts/generate.mjs; do not edit. -->

# ButtonGroup

Buttons that belong together, apart or joined edge to edge, as one keyboard stop. Status: preview.

```ts
import { ButtonGroup, ButtonGroupDivider, ButtonGroupSpacer } from '@liulidesign/core/ButtonGroup';
```

ButtonGroup lays out Buttons and IconButtons that act on the same thing. Apart, they keep a gap; attached, they share edges and read as one shape. Either wraps when it does not fit. The group gives its buttons a size and a variant, can disable them all, and is a toolbar for assistive tech: one Tab stop, with the arrow keys moving among the buttons. `ButtonGroupDivider` sets clusters apart with a hairline, and `ButtonGroupSpacer` sends the buttons after it to the group's end, so a whole toolbar stays one stop.

## Examples

### Actions on one thing

```tsx
import { useLocal } from '@lingxia/view';
import { Button } from '@liulidesign/core/Button';
import { ButtonGroup } from '@liulidesign/core/ButtonGroup';

/** Actions on one thing sit together, the main one last. */
export function Actions() {
  const outcome = useLocal('Draft');
  return (
    <view className="gap-3">
      <ButtonGroup label="Draft actions" data-testid="actions">
        <Button label="Discard" variant="ghost" onClick={() => outcome.set('Discarded')} data-testid="discard" />
        <Button label="Save" onClick={() => outcome.set('Saved')} data-testid="save" />
        <Button label="Publish" variant="primary" onClick={() => outcome.set('Published')} data-testid="publish" />
      </ButtonGroup>
      <text role="status" data-testid="outcome" className="text-footnote text-muted">{outcome.value}</text>
    </view>
  );
}
```

### Attached

```tsx
import { Said } from '../example';
import { Button } from '@liulidesign/core/Button';
import { ButtonGroup } from '@liulidesign/core/ButtonGroup';

/** Attached, for actions of one kind: the buttons share edges and the group is one shape. */
export function Attached() {
  return (
    <Said>
      {say => (
        <ButtonGroup label="History" attached data-testid="history">
          <Button label="Undo" startIcon="undo" onClick={() => say('Undid the last change')} data-testid="undo" />
          <Button label="Redo" startIcon="redo" onClick={() => say('Redid the last change')} data-testid="redo" />
          <Button label="Reset" onClick={() => say('Reset')} data-testid="reset" />
        </ButtonGroup>
      )}
    </Said>
  );
}
```

### Attached icon buttons

```tsx
import { Said } from '../example';
import { IconButton } from '@liulidesign/core/IconButton';
import { ButtonGroup } from '@liulidesign/core/ButtonGroup';

export function IconsAttached() {
  return (
    <Said>
      {say => (
        <ButtonGroup label="Zoom" attached variant="secondary" data-testid="zoom">
          <IconButton label="Zoom out" icon="remove" onClick={() => say('Zoomed out')} data-testid="zoom-out" />
          <IconButton label="Zoom in" icon="add" onClick={() => say('Zoomed in')} />
          <IconButton label="Fit to screen" icon="expand" onClick={() => say('Fitted to the screen')} />
        </ButtonGroup>
      )}
    </Said>
  );
}
```

### Sizes

```tsx
import { Said } from '../example';
import { Button } from '@liulidesign/core/Button';
import { ButtonGroup } from '@liulidesign/core/ButtonGroup';

export function Sizes() {
  return (
    <Said>
      {say => (
        <view className="gap-4">
          <ButtonGroup label="Small" attached size="sm" data-testid="small">
            <Button label="Day" onClick={() => say('Showed the day')} data-testid="small-day" />
            <Button label="Week" onClick={() => say('Showed the week')} />
            <Button label="Month" onClick={() => say('Showed the month')} />
          </ButtonGroup>
          <ButtonGroup label="Large" attached size="lg">
            <Button label="Day" onClick={() => say('Showed the day')} data-testid="large-day" />
            <Button label="Week" onClick={() => say('Showed the week')} />
            <Button label="Month" onClick={() => say('Showed the month')} />
          </ButtonGroup>
        </view>
      )}
    </Said>
  );
}
```

### A toolbar

```tsx
import { Said } from '../example';
import { Button } from '@liulidesign/core/Button';
import { IconButton } from '@liulidesign/core/IconButton';
import { ButtonGroup, ButtonGroupDivider, ButtonGroupSpacer } from '@liulidesign/core/ButtonGroup';

/** A toolbar over a message: clusters split by a hairline, the labeled action in the end lane, all one stop for the keyboard. */
export function Toolbar() {
  return (
    <Said>
      {say => (
        <ButtonGroup label="Message actions" size="sm" data-testid="message">
          <IconButton label="Reply" icon="message" onClick={() => say('Replied')} data-testid="reply" />
          <IconButton label="Forward" icon="send" onClick={() => say('Forwarded')} />
          <ButtonGroupDivider />
          <IconButton label="Delete" icon="delete" onClick={() => say('Deleted the message')} />
          <ButtonGroupSpacer />
          <Button label="Archive" startIcon="folder" onClick={() => say('Archived the message')} data-testid="archive" />
        </ButtonGroup>
      )}
    </Said>
  );
}
```

### One line, the rest in a menu

```tsx
import { Said } from '../example';
import { Button } from '@liulidesign/core/Button';
import { ButtonGroup } from '@liulidesign/core/ButtonGroup';

/** A formatting bar kept to one line: what does not fit moves, from the end, into a More menu. Narrow the window to see it. */
export function Overflow() {
  return (
    <Said>
      {say => (
        <ButtonGroup label="Text style" attached overflow="menu" data-testid="style">
          <Button label="Bold" startIcon="bold" onClick={() => say('Bold')} data-testid="bold" />
          <Button label="Italic" startIcon="italic" onClick={() => say('Italic')} />
          <Button label="Underline" startIcon="underline" onClick={() => say('Underline')} />
          <Button label="Strikethrough" startIcon="strikethrough" onClick={() => say('Strikethrough')} />
          <Button label="Code" startIcon="code" onClick={() => say('Code')} />
          <Button label="Clear formatting" onClick={() => say('Cleared formatting')} data-testid="clear" />
        </ButtonGroup>
      )}
    </Said>
  );
}
```

### Stacked

```tsx
import { Said } from '../example';
import { Button } from '@liulidesign/core/Button';
import { ButtonGroup } from '@liulidesign/core/ButtonGroup';

/** Stacked: a column of actions, each as wide as the widest, attached as one shape. */
export function Vertical() {
  return (
    <Said>
      {say => (
        <ButtonGroup label="Arrange" orientation="vertical" attached data-testid="arrange">
          <Button label="Bring to front" startIcon="arrow-up" onClick={() => say('Brought to front')} data-testid="front" />
          <Button label="Send back" startIcon="arrow-down" onClick={() => say('Sent back')} data-testid="back" />
          <Button label="Group" onClick={() => say('Grouped')} data-testid="group" />
        </ButtonGroup>
      )}
    </Said>
  );
}
```

### Liquid Glass toolbar

```tsx
import { Said } from '../example';
import { Button } from '@liulidesign/core/Button';
import { IconButton } from '@liulidesign/core/IconButton';
import { ButtonGroup } from '@liulidesign/core/ButtonGroup';

/** Floating Liquid Glass toolbar: glass buttons stay apart at rest and run together where a press swells one. */
export function LiquidGlass() {
  return (
    <Said>
      {say => (
        <view className="relative overflow-hidden rounded-container bg-gradient-to-br from-accent/35 via-info/30 to-hue-6/35 p-5">
          <ButtonGroup label="Media actions" variant="glass" data-testid="glass-group">
            <Button label="Play" startIcon="play" onClick={() => say('Playing')} />
            <Button label="Share" startIcon="share" onClick={() => say('Sharing')} />
            <IconButton icon="more" label="More actions" onClick={() => say('More')} />
          </ButtonGroup>
        </view>
      )}
    </Said>
  );
}
```

## Props

| Prop | Type | Default | Description |
| --- | --- | --- | --- |
| `label` (required) | `string` |  | What the buttons have in common, read once as the group's name: "Text style". |
| `children` (required) | `Child` |  | Button, IconButton and ToggleButton elements; in a group that is not attached, ButtonGroupDivider and ButtonGroupSpacer between them. |
| `attached` | `boolean` | `false` | Joins the buttons edge to edge, for actions of one kind. A row too long for one line comes apart and wraps, each button whole, as apart ones do. |
| `size` | `ButtonSize` |  | The size of every button that sets none. |
| `variant` | `ButtonVariant` |  | The variant of every button that sets none. `glass` for controls floating over content; attached, they are one surface. |
| `orientation` | `ButtonGroupOrientation` | `'horizontal'` | `vertical` stacks the buttons, each as wide as the widest; Up and Down move between them as Left and Right do. |
| `overflow` | `ButtonGroupOverflow` | `'wrap'` | What a row too long for one line does. `wrap` breaks it onto more lines, each button whole; `menu` keeps one line and moves buttons, from the end, into a More menu, each a row of it. Not in a vertical group. |
| `disabled` | `boolean` | `false` | Disables every button in the group. |
| `className` | `string` |  |  |
| `data-testid` | `string` |  |  |

## Anatomy

| Part | Element | Required | Description |
| --- | --- | --- | --- |
| root | `<view>` | yes | The row, and the toolbar assistive tech names by `label`. In an attached group each Button rounds only the group's two ends. |
| divider | `<view>` | no | `ButtonGroupDivider`: a hairline between clusters, across the line; hidden from assistive tech. |
| spacer | `<view>` | no | `ButtonGroupSpacer`: the free length, between the start lane and the end lane. |

## What an app may override

- `className`: classes merged after the component's own, so they win.
- Scale tokens it reads, set in the app's stylesheet under `@theme`: `--radius-control`.
- Color roles it paints with, set by the theme: `line`.

## Accessibility

- Pattern: none.
- Name: label.
- Description: none.
- States: disabled (from disabled, on every button).
- Tab: Enters the group on one button and leaves it.
- Left, Right: Move focus between the buttons without pressing them.
- Enter or Space: Presses the focused button.
- Role toolbar, named by `label`; each button keeps its own name and state.
- The shared edge of attached secondary buttons is decorative and below 3:1 by design: each button is told apart by its label or icon, not by the line.
- A group is not a choice among values: for one value use a SegmentedControl. ToggleButtons in a group each keep their own on or off state.

| Contrast | Pair | Minimum | Light | Dark |
| --- | --- | --- | --- | --- |

Ratios are computed from @lingxia/view/theme and rounded down.

## Guidance

- Do: Group actions on the same object, with the main action last.
- Do: Attach buttons of one kind and equal weight: undo and redo, zoom out and in.
- Do: Name the group for what its buttons share: "Text style", "Message actions".
- Do: Set `size` and `variant` on the group, and on a button only to make one stand out.
- Do: At large text, expect a group to wrap onto more lines; an attached group that no longer fits one line comes apart first, each button whole with a gap. Keep it to two or three short labels so it stays one shape at standard sizes.
- Don't: Attach a primary button to others; let it stand apart.
- Don't: Use a group to choose a value or a view; that is a SegmentedControl or Tabs.
- Don't: Put more buttons in an attached group than fit one line; it comes apart and no longer reads as one shape.

Related: Button, IconButton, SegmentedControl.
