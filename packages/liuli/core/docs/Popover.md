<!-- Generated from the doc file by scripts/generate.mjs; do not edit. -->

# Popover

A panel of content beside its trigger, opened by a press or shown on interest. Status: preview.

```ts
import { Popover } from '@liulidesign/core/Popover';
```

Popover shows a small panel, its `content`, beside the trigger that opened it: view options, a share link, a short form. Its children are the trigger, a Button or IconButton, or any element, which is wrapped in a plain button. The panel is a non-modal dialog: Tab can leave it, and a tap outside, Escape or back closes it and focus goes back to the trigger. With `openOn="interest"` it is a preview of what the trigger names, a person, a term, shown while a pointer rests on the trigger or focus is on it, and on a tap where there is no pointer; it goes away by itself, so it holds nothing people must reach. For a list of actions use Menu; for a note about something use InfoTip; for a decision use Dialog.

## Examples

### View options under the trigger

```tsx
import { useLocal } from '@lingxia/view';
import { Button } from '@liulidesign/core/Button';
import { Switch } from '@liulidesign/core/Switch';
import { Popover } from '@liulidesign/core/Popover';

/** View options for a list: switches that apply at once, in a panel under the trigger. */
export function ViewOptions() {
  const previews = useLocal(true);
  const dates = useLocal(false);
  return (
    <view className="gap-3">
      <Popover
        title="Show in the list"
        content={<>
          <Switch bind={previews} label="Previews" size="sm" data-testid="previews" />
          <Switch bind={dates} label="Dates" size="sm" data-testid="dates" />
        </>}
        data-testid="options"
      >
        <Button label="View options" data-testid="options" />
      </Popover>
      <text className="text-footnote text-muted" data-testid="summary">
        {[previews.value && 'Previews', dates.value && 'Dates'].filter(Boolean).join(' and ') || 'Titles only'}
      </text>
    </view>
  );
}
```

### A share link above the trigger

```tsx
import { useLocal } from '@lingxia/view';
import { Button } from '@liulidesign/core/Button';
import { Popover } from '@liulidesign/core/Popover';

/** Sharing a note: the link and one action, opening above a trigger that sits low on the page. */
export function Share() {
  const copied = useLocal(false);
  return (
    <view className="items-end">
      <Popover
        title="Anyone with the link can view"
        placement="top"
        alignment="end"
        content={<>
          <text className="text-footnote text-muted select-text">notes.example.com/s/q3-plan</text>
          <Button label={copied.value ? 'Copied' : 'Copy link'} size="sm" width="content" onClick={() => copied.set(true)} data-testid="copy" />
        </>}
        data-testid="share"
      >
        <Button label="Share" variant="primary" data-testid="share" />
      </Popover>
    </view>
  );
}
```

### Beside the trigger

```tsx
import { Button } from '@liulidesign/core/Button';
import { Popover } from '@liulidesign/core/Popover';

/** Beside its trigger: a tool at the edge of a canvas opens its options at its side. */
export function Beside() {
  return (
    <view className="items-start gap-2">
      <Popover title="Line" placement="end" content={<text className="text-footnote text-muted">Weight and style for the shapes you draw next.</text>} data-testid="beside">
        <Button label="Line" data-testid="beside" />
      </Popover>
    </view>
  );
}
```

### Against an element that is not its trigger

```tsx
import { useLocal } from '@lingxia/view';
import { Button } from '@liulidesign/core/Button';
import { Popover } from '@liulidesign/core/Popover';

/** Against something that is not its trigger: a row's count opens its detail from a button at the foot of the list. */
export function Anchored() {
  const isOpen = useLocal(false);
  return (
    <view className="gap-3">
      <view className="flex-row items-center justify-between gap-3">
        <text className="text-body text-text">Shared albums</text>
        <view id="album-conflicts" className="rounded-full bg-warning-soft px-2 py-0.5"><text className="text-footnote font-medium text-text">3 conflicts</text></view>
      </view>
      <Button label="Explain conflicts" width="content" onClick={() => isOpen.set(true)} data-testid="explain" />
      <Popover
        anchor="album-conflicts"
        isOpen={isOpen.value}
        onOpenChange={isOpen.set}
        title="3 photos changed in two places"
        content={<text className="text-footnote text-muted">Pick which copy to keep from each photo's page.</text>}
        data-testid="conflicts"
      />
    </view>
  );
}
```

### On a link in a sentence

```tsx
import { Popover } from '@liulidesign/core/Popover';
import { Link } from '@liulidesign/core/Link';

/** On a link in a sentence: the panel opens from the linked words, which stay in their line. */
export function InSentence() {
  return (
    <text className="text-body text-text">
      Your parcel arrives{' '}
      <Popover label="Delivery window" content={<text className="text-footnote text-text">Sunday between 18:00 and 20:00. Someone needs to be in to sign.</text>} data-testid="window">
        <Link label="on Sunday" data-testid="window-link" />
      </Popover>
      , at the front door.
    </text>
  );
}
```

### Focus on the control the panel is for, not its first

```tsx
import { useElement, useLocal } from '@lingxia/view';
import { Button } from '@liulidesign/core/Button';
import { Slider } from '@liulidesign/core/Slider';
import { Popover } from '@liulidesign/core/Popover';

/** Text size: the panel is for its slider, which takes focus on opening though a reset button comes first, so arrow keys change the size at once. */
export function TextSize() {
  const size = useLocal(100);
  const slider = useElement();
  return (
    <Popover
      title="Text size"
      initialFocus={slider}
      content={<>
        <Button label="Reset" size="sm" variant="ghost" width="content" edge="start" isDisabled={size.value === 100} onClick={() => size.set(100)} data-testid="text-size-reset" />
        <Slider bind={size} label="Size" valueLabel={`${size.value}%`} min={80} max={160} step={10} ref={slider} data-testid="text-size-slider" />
      </>}
      data-testid="text-size"
    >
      <Button label={`Text size ${size.value}%`} data-testid="text-size" />
    </Popover>
  );
}
```

### A short modal form with a close button

```tsx
import { useLocal } from '@lingxia/view';
import { Button } from '@liulidesign/core/Button';
import { TextInput } from '@liulidesign/core/TextInput';
import { Popover } from '@liulidesign/core/Popover';

/** Renaming a list in place: a short form that is finished or left, so focus stays in the panel, with a close button. */
export function Rename() {
  const name = useLocal('Groceries');
  const draft = useLocal('Groceries');
  const isOpen = useLocal(false);
  const save = () => { name.set(draft.value.trim() || name.value); isOpen.set(false); };
  return (
    <view className="flex-row items-center gap-2">
      <text className="text-body font-semibold text-text" data-testid="list-name">{name.value}</text>
      <Popover
        title="Rename the list"
        isOpen={isOpen.value}
        onOpenChange={open => { isOpen.set(open); if (open) draft.set(name.value); }}
        hasCloseButton
        isModal
        content={<>
          <TextInput label="Name" isLabelHidden bind={draft} enterKeyHint="done" onSubmit={save} data-testid="rename-input" />
          <Button label="Save" variant="primary" size="sm" width="content" onClick={save} data-testid="rename-save" />
        </>}
        data-testid="rename"
      >
        <Button label="Rename" size="sm" variant="ghost" />
      </Popover>
    </view>
  );
}
```

### Shown on interest: a person, from their name

```tsx
import { Popover } from '@liulidesign/core/Popover';
import { Avatar } from '@liulidesign/core/Avatar';
import { StatusDot } from '@liulidesign/core/StatusDot';

/** Shown on interest: resting on a name in a line of activity shows who that is. The dotted underline sets it apart from a link. */
export function Person() {
  return (
    <view className="flex-row flex-wrap items-baseline gap-1">
      <Popover
        openOn="interest"
        label="About Ana Lima"
        content={<>
          <view className="flex-row items-center gap-3">
            <Avatar name="Ana Lima" isDecorative />
            <view className="gap-0.5">
              <text className="text-body font-medium text-text">Ana Lima</text>
              <text className="text-footnote text-muted">Design lead · Lisbon</text>
            </view>
          </view>
          <StatusDot label="Online" tone="success" size="sm" />
        </>}
        data-testid="ana"
      >
        <text className="text-body font-medium text-text">Ana Lima</text>
      </Popover>
      <text className="text-body text-text">commented on Trip to the coast</text>
    </view>
  );
}
```

### Shown on interest: a term, beside it

```tsx
import { Popover } from '@liulidesign/core/Popover';

/** A term explained where it is used, shown on interest beside it. */
export function Term() {
  return (
    <view className="flex-row flex-wrap items-baseline gap-1">
      <text className="text-footnote text-muted">Billed per</text>
      <Popover openOn="interest" label="Seat" placement="end" content={<text className="text-footnote text-text">A seat is one person who can edit. People who only read are free.</text>} data-testid="seat">
        <text className="text-footnote text-text">seat</text>
      </Popover>
    </view>
  );
}
```

## Props

| Prop | Type | Default | Description |
| --- | --- | --- | --- |
| `children` | `Child` |  | The trigger: a Button, an IconButton or any element, which is then wrapped in a plain button. With `openOn="interest"`, often words: the name of what the panel previews. |
| `anchor` | `string` |  | The id of an element elsewhere on the page to open against, in place of a trigger: a chart mark, a row's badge. |
| `isOpen` | `boolean` |  | Controls whether it is open; leave it out to let the trigger own it. Whether it is open: with `anchor` there is no trigger, so the caller opens it. |
| `onOpenChange` | `((isOpen: boolean) => void) \| ((isOpen: boolean) => void) \| ((isOpen: boolean) => void)` |  | Runs when the panel opens or closes: a press, a tap outside, Escape, or interest coming and going. Runs when a tap outside, Escape or back closes it; set `isOpen` from it, or the panel cannot be closed. |
| `openOn` | `"interest" \| "press"` | `'press'` | What opens it: `press`, a panel people work in; `interest`, a preview shown while a pointer rests on the trigger or focus is on it, and on a tap where there is no pointer. It goes away by itself, so it holds nothing to reach. |
| `hasCloseButton` | `boolean` | `false` | A close button at the top end, beside the title: for a panel people work in, where a tap outside is not an obvious way out. |
| `initialFocus` | `ElementHandle` |  | Where focus lands on opening, when the control the panel is for is not its first: a `useElement()` handle on a slider under a heading's button. Without it the first control takes focus. |
| `hasAutoFocus` | `boolean` | `true` | Moves focus into the panel as it opens. Turn it off for a panel that follows typing or a pointer elsewhere, such as suggestions under a field. Off, Tab reaches the panel after the page's own controls, and `initialFocus` goes unused. A modal panel always takes focus. |
| `isModal` | `boolean` | `false` | Keeps focus and assistive tech inside the panel until it closes, for a short task that must be finished or left: a form to fill in. A tap outside still closes it. |
| `isDisabled` | `boolean` | `false` | With `openOn="interest"`, leaves the trigger as it is, with no panel. |
| `openDelay` | `number` |  | Milliseconds interest must rest before the hint opens; 500 unless set. |
| `closeDelay` | `number` |  | Milliseconds after interest leaves before the hint closes; 250 unless set. The pointer may cross into the hint within `closeDelay`. |
| `title` | `string` |  | A heading at the top of the panel, and its accessible name. |
| `label` | `string` |  | The panel's accessible name, where the heading alone does not say it. Defaults to `title`. |
| `content` (required) | `Child` |  | The panel's content: a few lines, a short form, a handful of controls. |
| `placement` | `PopoverPlacement` | `'bottom'` | Which side of the trigger the panel opens on. Beside the trigger it flips to the other side for room, and falls back to below or above. |
| `alignment` | `PopoverAlignment` | `'start'` | Which edge of the trigger the panel lines up with: for `end` and `start`, `start` is the top of the trigger and `end` its bottom. |
| `panelClassName` | `string` |  | Classes for the panel. |
| `data-testid` | `string` |  | On the trigger (the wrapper, or a Button or Link child without a test id of its own), and on the panel as `<testid>-panel`. |

- `children` | `anchor`: props from one side only.
- `hasCloseButton` + `initialFocus` + `hasAutoFocus` + `isModal` | `isDisabled` + `openDelay` + `closeDelay`: props from one side only.

## Anatomy

| Part | Element | Required | Description |
| --- | --- | --- | --- |
| trigger | `<button>` | no | With `openOn="interest"` and words as the trigger: a plain button around them, under a dotted line that says there is more and is not a link. |
| panel | `<view>` | yes | The raised card above or below the trigger, named by `title` or else `label`. |
| title | `<text>` | no | `title`, drawn as a heading at the top of the panel. |
| header | `<view>` | no | With `hasCloseButton`: the title and the close button on one line. |
| close | `<button>` | no | With `hasCloseButton`: an icon button named "Close" in the page's language at the top end. |

## What an app may override

- `panelClassName`: Classes for the panel.
- The recipe, `popoverRecipe` from `@liulidesign/core/Popover/recipe`: the classes of each part, to style an element of your own to match. The component does not read a changed copy.
- Scale tokens it reads, set in the app's stylesheet under `@theme`: `--text-body`, `--shadow-raised`, `--radius-container`, `--radius-checkbox`.
- Colour roles it paints with, set by the theme pack: `focus`, `line`, `surface-overlay`, `text`.

## Accessibility

- Pattern: none.
- Name: label.
- Description: none.
- States: expanded (from whether the panel is open).
- Enter, Space: On the trigger, opens or closes the panel..
- Tab: Moves through the panel's controls and on past it; the panel stays open..
- Escape: Closes the panel; focus returns to the trigger..
- Tab: With `openOn="interest"`, onto the trigger shows the panel and off it hides it..
- Press target: sm 32 px, md 40 px, lg 48 px.
- The panel is a dialog named by `title`, else `label`; it is not modal, so the page stays readable around it. With `isModal`, Tab and a screen reader stay inside it until it closes.
- The trigger reports expanded while the panel is open.
- With `openOn="interest"` focus does not move into the panel, so it holds nothing that needs focus.
- A tap outside closes the panel and reaches nothing else, as with any light-dismiss popover.
- It opens below the trigger or above it only; near the bottom of the screen open it above, as it stays under the tab bar.

| Contrast | Pair | Minimum | Light | Dark |
| --- | --- | --- | --- | --- |
| title | `text` on `surface-overlay` | 4.5:1 | 16.26:1 | 10.11:1 |
| panel edge | `line-strong` on `surface` | 3:1 | 3.47:1 | 3.53:1 |

Ratios are computed from @lingxia/view/theme and rounded down.

## Guidance

- Do: Use a `Link` as the trigger for words in a sentence: put the overlay in the `<text>`, around the Link, and the panel opens from the linked words.
- Do: Keep the panel short: a title and a few controls or lines.
- Do: Apply its controls at once; it has no Save.
- Do: Open it upward when the trigger sits near the bottom of the screen.
- Do: Use `openOn="interest"` to preview what a name or term stands for, in a few lines; make sure all of it can be reached another way, such as the page the trigger stands for.
- Don't: Put a task that must be finished in a popover; use a Dialog.
- Don't: Use it for a list of actions; that is a Menu.
- Don't: Open a popover from a popover.
- Don't: Put buttons, links or fields in a panel shown on interest; it goes away when the pointer leaves. Help about a control is an InfoTip.
- Don't: Reach for `anchor` when a trigger cannot hold it, such as a chart mark; the caller then opens and closes it.

## Not yet

| Missing | Needs | Meanwhile |
| --- | --- | --- |
| A panel beside its trigger, at the start or end side. | side values for a popover's `positionArea` (`inline-end`, `inline-start`), flipping to the other side where there is no room | Above or below the trigger, lined up with its start, centre or end. |

Related: Menu, InfoTip, Tooltip, Dialog.
