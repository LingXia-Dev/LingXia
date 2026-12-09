<!-- Generated from the doc file by scripts/generate.mjs; do not edit. -->

# Checkbox

One on/off choice with a label, help text and status. Status: preview.

```ts
import { Checkbox } from '@liulidesign/core/Checkbox';
```

Checkbox is a single yes/no choice: opt-ins, terms, settings that take effect on save. The box, label and help text form one control, so a tap anywhere on them toggles it.

## Examples

### With help text

```tsx
import { useLocal } from '@lingxia/view';
import { Checkbox } from '@liulidesign/core/Checkbox';

export function Basic() {
  const digest = useLocal(true);
  return <Checkbox bind={digest} label="Weekly digest" description="A summary of your notes every Monday." data-testid="digest" />;
}
```

### Owned by the app, with an error

```tsx
import { useLocal } from '@lingxia/view';
import { Checkbox } from '@liulidesign/core/Checkbox';

/** Owned by the app: the checkbox reports, the app decides. */
export function Controlled() {
  const accepted = useLocal(false);
  return (
    <Checkbox
      value={accepted.value}
      onChange={next => accepted.set(next)}
      label="I accept the terms of service"
      required
      status={accepted.value ? undefined : { type: 'error', message: 'Accept the terms to create the account.' }}
      data-testid="terms"
    />
  );
}
```

### Sizes

```tsx
import { useLocal } from '@lingxia/view';
import { Checkbox } from '@liulidesign/core/Checkbox';

export function Sizes() {
  const small = useLocal(false);
  const medium = useLocal(true);
  const large = useLocal(false);
  return (
    <view className="gap-2">
      <Checkbox bind={small} label="Small" size="sm" />
      <Checkbox bind={medium} label="Medium" />
      <Checkbox bind={large} label="Large" size="lg" />
    </view>
  );
}
```

### With an info button

```tsx
import { useLocal } from '@lingxia/view';
import { Checkbox } from '@liulidesign/core/Checkbox';

/** The home tile. */
/** With an info button beside it, for what the label and help text cannot hold. */
export function WithInfo() {
  const sync = useLocal(true);
  const backup = useLocal(false);
  return (
    <view className="gap-4">
      <Checkbox bind={sync} label="Sync over mobile data" info={{ label: 'About mobile data', content: 'Notes and settings sync at once; photos wait for Wi-Fi.' }} data-testid="sync" />
      <Checkbox bind={backup} label="Back up originals" description="Full-size photos and videos, not the smaller copies." info={{ label: 'About originals', content: 'Originals take about four times the space.' }} data-testid="backup" />
    </view>
  );
}
```

### Partly chosen

```tsx
import { Held } from '../example';
import { Checkbox } from '@liulidesign/core/Checkbox';

/** Partly chosen: one box that stands for a set of which some are on. */
export function StateMixed() {
  return (
    // A press on a mixed box chooses the whole set; after that it is an ordinary checkbox.
    <Held value="mixed">
      {(state, set) => (
        <Checkbox
          value={state === 'on'}
          onChange={next => set(next ? 'on' : 'off')}
          indeterminate={state === 'mixed'}
          label="All folders"
          description={state === 'mixed' ? '3 of 8 chosen' : state === 'on' ? '8 of 8 chosen' : '0 of 8 chosen'}
          data-testid="mixed"
        />
      )}
    </Held>
  );
}
```

### Saved by an action, undone if it fails

```tsx
import { useLocal, useView, type View } from '@lingxia/view';
import { Checkbox } from '@liulidesign/core/Checkbox';

type Actions = { publish(): Promise<void> };

/** `changeAction` saves the change elsewhere: the box changes at once and is busy meanwhile; a failure changes it back and says so. */
export function Saved() {
  const { actions } = useView() as View<Actions>;
  const reminders = useLocal(false);
  const fail = useLocal(true);
  return (
    <view className="gap-4">
      <Checkbox label="Fail the request" bind={fail} data-testid="saved-fail" />
      <Checkbox
        label="Email me reminders"
        description="Saved to your account."
        bind={reminders}
        changeAction={async () => {
          await actions.publish();
          if (fail.value) throw Error('offline');
        }}
        data-testid="saved"
      />
    </view>
  );
}
```

## Props

| Prop | Type | Default | Description |
| --- | --- | --- | --- |
| `label` (required) | `string` |  | The visible label and the control's accessible name. |
| `labelHidden` | `boolean` | `false` | Hides the visible label; the control keeps it as its name. |
| `description` | `string` |  | Help text under the control, read as the control's description. |
| `status` | `FieldStatus` |  | An `error` status marks the control invalid; its message is read as the control's description. |
| `required` | `boolean` | `false` | Marks the label with an asterisk and the control as required. Validation is the app's. |
| `hasRequiredMark` | `boolean` | `true` | Draws the asterisk on a required label. In a FormLayout, its `marks` decides. |
| `optionalLabel` | `string` |  | A word after the label for a field that may be left empty, read before the help text. In a FormLayout with `marks="optional"`, "optional" in the page's language unless set. |
| `info` | `FieldInfo` |  | An info button after the label that opens a note. For what most people need, use `description`: it is always in view. |
| `disabled` | `boolean` | `false` |  |
| `disabledMessage` | `string` |  | Shown in place of `description` while disabled. |
| `size` | `FieldSize` | `'md'` |  |
| `bind` | `Local<boolean>` |  | A View-local cell the control reads and writes; use it or `value` with `onChange`. |
| `value` | `boolean` |  | The app's value; pass `onChange` with it. |
| `onChange` | `((value: boolean) => void)` |  | Runs with the new value; the app passes it back as `value`. |
| `ref` | `ElementHandle` |  | A `useElement()` handle on the checkbox: to focus it from code, as a Popover's `initialFocus`. |
| `changeAction` | `((value: boolean) => void \| Promise<unknown>)` |  | A change action, such as a Logic action. The box changes at once and reports busy to assistive tech while it runs, with no spinner; if it fails, it changes back and says so in its status line. A rejection is logged with the label. |
| `failedMessage` | `string` |  | Said in the status line when `changeAction` fails. Defaults to a short "try again", in the page's language. |
| `startContent` | `Child` |  | Before the label, after the mark: an icon, a logo, an avatar. Not read; the label names the option. |
| `endContent` | `Child` |  | Trailing content at the end of the label's line: a price, a size, a count. Never shrinks, and is read after the label. |
| `indeterminate` | `boolean` | `false` | Stands for a set that is partly chosen: draws a dash and is read as mixed. A press asks for all; the app clears it when the set is all or none. |
| `readOnly` | `boolean` | `false` | Shows its state and takes focus, but a press does not change it: a setting the person may see but not change here. |
| `className` | `string` |  |  |
| `data-testid` | `string` |  | On the checkbox. |

- `bind` | `value` + `onChange`: props from one side only.

## Anatomy

| Part | Element | Required | Description |
| --- | --- | --- | --- |
| control | `<checkbox>` | yes | The checkbox primitive; the press target and the accessible node. |
| box | `<view>` | yes | The square Liuli draws from the value; the primitive draws none when it has content. |
| mark | `<vector>` | no | The check, shown while checked. |
| label | `<text>` | yes | The choice; visually hidden with `labelHidden`. |
| description | `<text>` | no | Help text, or `disabledMessage` while disabled. |

## What an app may override

- `className`: classes merged after the recipe's, so they win.
- The recipe, `checkboxRecipe` from `@liulidesign/core/Checkbox/recipe`: the classes of each part, to style an element of your own to match. The component does not read a changed copy.
- Scale tokens it reads, set in the app's stylesheet under `@theme`: `--text-footnote`, `--text-body`, `--text-callout`, `--shadow-control`, `--radius-control`, `--radius-checkbox`.
- Color roles it paints with, set by the theme pack: `accent-solid`, `danger`, `focus`, `line-strong`, `on-accent-solid`, `surface`, `text`, `text-faint`, `text-muted`.

## Accessibility

- Pattern: checkbox.
- Name: label.
- Description: description, or disabledMessage while disabled, then the status message.
- States: checked (from value or bind); disabled (from disabled); invalid (from status.type === 'error'); required (from required).
- The help text sits inside the control so a tap on it toggles, but it is read as the description, not the name.
- The status message sits outside the control in a polite live region and is also read as the description.
- The box is 16 to 24 px, but the press target is the whole row, label and help text included.

| Contrast | Pair | Minimum | Light | Dark |
| --- | --- | --- | --- | --- |
| box boundary, unchecked | `line-strong` on `surface` | 3:1 | 3.47:1 | 3.53:1 |
| box fill, checked | `accent-solid` on `surface` | 3:1 | 5.62:1 | 3.50:1 |
| check mark | `on-accent-solid` on `accent-solid` | 3:1 | 5.62:1 | 4.80:1 |
| label | `text` on `surface` | 4.5:1 | 16.26:1 | 13.87:1 |

Ratios are computed from @lingxia/view/theme and rounded down.

## Guidance

- Do: At large text, expect the box to keep its size, centered on the label's first line as that line grows; the label wraps, the mark is never squeezed.
- Do: Phrase the label so that checked means yes.
- Do: Use the help text for the consequence, not for a second question.
- Don't: Act on the change at once when the screen has a Save button; apply on save.
- Don't: Put another control inside the label.

## Not yet

| Missing | Needs | Meanwhile |
| --- | --- | --- |
| A mixed state for a select-all box. | a mixed checked state on the checkbox primitive | Two states only. |

Related: Field.
