<!-- Generated from the doc file by scripts/generate.mjs; do not edit. -->

# Stepper

Where someone is in a task with a known number of steps. Status: preview.

```ts
import { Stepper } from '@liulidesign/core/Stepper';
```

Stepper shows the steps of a task that must be done in order: a checkout, a sign-up, an import. Finished steps carry a tick, the step in progress is ringed, and what is ahead is quiet. With `bind` or `onChange` a finished step is a button that goes back to it. The app holds the step and shows its content.

## Examples

### A task in four steps

```tsx
import { useLocal } from '@lingxia/view';
import { Button } from '@liulidesign/core/Button';
import { Stepper } from '@liulidesign/core/Stepper';

const checkout = [
  { id: 'cart', label: 'Cart', description: 'Three items' },
  { id: 'address', label: 'Address', description: 'Where to deliver' },
  { id: 'payment', label: 'Payment', description: 'Card or transfer' },
  { id: 'review', label: 'Review', description: 'Check and place the order' },
];

/** A task in four steps: finished steps go back, the button moves on. */
export function Checkout() {
  const at = useLocal(1);
  return (
    <view className="gap-4">
      <Stepper label="Checkout steps" steps={checkout} bind={at} data-testid="checkout" />
      <Button label={at.value >= checkout.length - 1 ? 'Place order' : 'Continue'} variant="primary" onClick={() => at.set(Math.min(checkout.length, at.value + 1))} data-testid="continue" />
    </view>
  );
}
```

### Across the top of a form

```tsx
import { Stepper } from '@liulidesign/core/Stepper';

/** Across the top of a wide form: up to four short labels. */
export function Across() {
  return <Stepper label="Sign-up steps" orientation="horizontal" steps={[{ id: 'account', label: 'Account' }, { id: 'profile', label: 'Profile' }, { id: 'done', label: 'Done' }]} value={1} data-testid="across" />;
}
```

### A step to fix, a step that cannot go back

```tsx
import { useLocal } from '@lingxia/view';
import { Stepper } from '@liulidesign/core/Stepper';

/** A payment the bank refused: that step is marked to fix, and the address, once sent to the courier, cannot be changed. */
export function NeedsAttention() {
  const at = useLocal(3);
  const steps = [
    { id: 'cart', label: 'Cart', description: 'Three items' },
    { id: 'address', label: 'Address', description: 'Sent to the courier', isDisabled: true },
    { id: 'payment', label: 'Payment', description: 'The bank declined the card', isInvalid: true },
    { id: 'review', label: 'Review', description: 'Check and place the order' },
  ];
  return <Stepper label="Checkout steps" steps={steps} bind={at} data-testid="attention" />;
}
```

### An optional step, and a time at the end of each

```tsx
import { useLocal } from '@lingxia/view';
import { Stepper } from '@liulidesign/core/Stepper';

/** A setup in a side panel: the team step may be skipped, and each step tells how long it takes. */
export function Setup() {
  const at = useLocal(1);
  const minutes = (count: number) => <text className="text-caption text-muted tabular-nums">{`${count} min`}</text>;
  const steps = [
    { id: 'account', label: 'Create the account', endContent: minutes(1) },
    { id: 'bank', label: 'Connect a bank', description: 'Read-only, to match payments', endContent: minutes(3) },
    { id: 'team', label: 'Invite the team', isOptional: true, endContent: minutes(2) },
    { id: 'invoice', label: 'Send a first invoice', endContent: minutes(2) },
  ];
  return <Stepper label="Setup steps" steps={steps} bind={at} data-testid="setup" />;
}
```

### Horizontal steps folded to one line where they do not fit

```tsx
import { useLocal } from '@lingxia/view';
import { Button } from '@liulidesign/core/Button';
import { Stepper } from '@liulidesign/core/Stepper';

/** Four steps across a phone-width card: too narrow for four labels, so it reads as the step in progress and how far along. */
export function Narrow() {
  const at = useLocal(1);
  const steps = [
    { id: 'cart', label: 'Cart' },
    { id: 'address', label: 'Delivery address' },
    { id: 'gift', label: 'Gift wrap', isOptional: true },
    { id: 'payment', label: 'Payment' },
  ];
  return (
    <view className="max-w-80 gap-4">
      <Stepper label="Checkout steps" orientation="horizontal" steps={steps} bind={at} data-testid="narrow" />
      <Button label="Continue" onClick={() => at.set(Math.min(steps.length, at.value + 1))} data-testid="narrow-continue" />
    </view>
  );
}
```

## Props

| Prop | Type | Default | Description |
| --- | --- | --- | --- |
| `bind` | `Local<number>` |  | A View-local cell the control reads and writes; use it or `value` with `onChange`. |
| `value` | `number` |  | The index of the step in progress, from 0; `steps.length` when every step is done. |
| `onChange` | `((index: number) => void)` |  | Makes a finished step a button that goes back to it; runs with its index. |
| `label` (required) | `string` |  | Names the steps for assistive tech: "Checkout steps". |
| `steps` (required) | `readonly StepperStep[]` |  | The steps, in order. |
| `doneLabel` | `string` |  | What a screen reader hears for a finished step. Defaults to "Done" in the page's language. |
| `upcomingLabel` | `string` |  | For a step not yet reached. Defaults to "Not started" in the page's language. |
| `errorLabel` | `string` |  | For a step with a problem to fix. Defaults to "Needs attention" in the page's language. |
| `orientation` | `StepperOrientation` | `'vertical'` | `horizontal` suits up to four short labels, and where each step would be narrower than a short label it becomes one line, the step in progress and "2 / 4"; `vertical` any number, with descriptions. |
| `className` | `string` |  |  |
| `data-testid` | `string` |  |  |

- `bind` | `value` + `onChange`: props from one side only.

## StepperStep props

| Prop | Type | Default | Description |
| --- | --- | --- | --- |
| `id` (required) | `string` |  | Identifies the step: its test id is `<testid>-<id>`. |
| `label` (required) | `string` |  |  |
| `description` | `string` |  | A second line; vertical only. |
| `isInvalid` | `boolean` | `false` | Marks a step with a problem to fix, such as a rejected payment: a danger mark in place of its number or tick, read as needing attention. |
| `isDisabled` | `boolean` | `false` | A finished step that cannot be gone back to: it stays a plain step, not a button. |
| `isOptional` | `boolean` | `false` | A step that may be skipped: "Optional" under its label, in the page's language, and read with it. |
| `endContent` | `Child` |  | Something at the end of the step's row, such as a time estimate or an edit button; vertical only. |

## Anatomy

| Part | Element | Required | Description |
| --- | --- | --- | --- |
| root | `<view>` | yes | The steps, a list named by `label`. |
| step | `<view>` | yes | One step; a `button` when it is finished and `bind` or `onChange` is set. |
| marker | `<view>` | yes | A 24 px circle: a tick when done, the step's number otherwise. |
| line | `<view>` | no | Joins a step to the next; filled once the step is done. |
| label | `<text>` | yes | The step's name; heavier on the step in progress. |
| description | `<text>` | no | A second line under the label; vertical only. |
| optional | `<text>` | no | "Optional" under the label of a step that may be skipped. |
| end | `<view>` | no | A step's `endContent` at the end of its row; vertical only. |
| compact | `<view>` | no | A horizontal stepper too narrow for its labels: the step in progress, "2 / 4" and a segment a step. |

## What an app may override

- `className`: classes merged after the recipe's, so they win.
- The recipe, `stepperRecipe` from `@liulidesign/core/Stepper/recipe`: the classes of each part, to style an element of your own to match. The component does not read a changed copy.
- Scale tokens it reads, set in the app's stylesheet under `@theme`: `--text-caption`, `--text-footnote`, `--radius-control`.
- Colour roles it paints with, set by the theme pack: `accent`, `accent-solid`, `danger`, `danger-solid`, `focus`, `line`, `line-strong`, `on-accent-solid`, `on-danger-solid`, `text`, `text-muted`.

## Accessibility

- Pattern: none.
- Name: label.
- Description: none.
- Tab: Through the finished steps, when they can be pressed.
- Enter or Space: Goes back to the step.
- Press target: .
- The steps are a list, so a screen reader says how many there are and where each stands.
- Each step is read as its name and its state in the app's words: "Address, Current step"; an optional step adds "Optional". The markers and lines are not read.
- Folded to one line, the stepper is read as one phrase: "Checkout steps, 2 of 4, Delivery address, Current step". Steps cannot be gone back to from it, so offer a Back button.
- State is carried by the marker's shape (tick, ring, thin ring) and the label's weight, not by colour alone.
- A vertical step that can be pressed is as tall as its two lines, about 44 px; a horizontal one is smaller, so offer a Back button as well.

| Contrast | Pair | Minimum | Light | Dark |
| --- | --- | --- | --- | --- |
| tick on a finished step | `on-accent-solid` on `accent-solid` | 3:1 | 5.62:1 | 4.80:1 |
| number and ring of the step in progress | `accent` on `surface` | 3:1 | 5.62:1 | 6.19:1 |
| ring of a step ahead | `line-strong` on `surface` | 3:1 | 3.47:1 | 3.53:1 |
| label | `text` on `surface` | 4.5:1 | 16.26:1 | 13.87:1 |
| label of a step ahead, numbers and second lines | `text-muted` on `surface` | 4.5:1 | 5.89:1 | 6.64:1 |

Ratios are computed from @lingxia/view/theme and rounded down.

## Guidance

- Do: Use it when the steps are known up front and done in order.
- Do: Use `vertical` on a phone and wherever steps have descriptions; `horizontal` for up to four short labels on a wide form.
- Do: Name steps by what is done in them: "Address", not "Step 2".
- Do: Mark a step that may be skipped `isOptional`, rather than writing "(optional)" in its label.
- Do: Set `current` to the number of steps when the task is finished, so every step is ticked.
- Don't: Use it to move between pages that can be visited in any order; that is Tabs.
- Don't: Let a step ahead be pressed; validate the current step, then move on.
- Don't: Use it for a single progress value; that is a Progress.

Related: Progress, Tabs, Breadcrumb.
