<!-- Generated from the doc file by scripts/generate.mjs; do not edit. -->

# Field

Label, help text and validation status around one form control. Status: preview.

```ts
import { Field } from '@liulidesign/core/Field';
```

Field lays out the parts every form control shares: a label, the control, help text and a status message. Liuli form controls use it inside; wrap a raw primitive in it only when Liuli has no component for that control yet.

## Examples

### Wrapping a primitive select

```tsx
import { useLocal } from '@lingxia/view';
import { Field } from '@liulidesign/core/Field';

const periods = [
  { value: 'monthly', label: 'Monthly' },
  { value: 'yearly', label: 'Yearly' },
] as const;

/** A raw select takes Field's label, help and status until Liuli has its own. */
export function WrappedSelect() {
  const period = useLocal('');
  return (
    <Field
      label="Billing period"
      description="You can change it later."
      status={period.value ? undefined : { type: 'warning', message: 'Choose a period to see the price.' }}
      required
      data-testid="field"
    >
      {control => (
        <select
          bind={period}
          aria-label={control['aria-label']}
          aria-describedby={control['aria-describedby']}
          aria-invalid={control['aria-invalid']}
          aria-required={control['aria-required']}
          disabled={control.disabled}
          placeholder="Choose…"
          options={periods}
          data-testid="period"
          className="min-h-control-md px-3 rounded-control border border-line-strong bg-surface text-body text-text"
        />
      )}
    </Field>
  );
}
```

### A note behind an info button

```tsx
import { useLocal } from '@lingxia/view';
import { TextInput } from '@liulidesign/core/TextInput';

/** A note behind an info button, for what only some people need to know. */
export function Info() {
  const number = useLocal('');
  return (
    <TextInput
      bind={number}
      label="VAT number"
      optionalLabel="optional"
      info={{ label: 'About the VAT number', content: 'Businesses in the EU can add it to have VAT left off their invoices.' }}
      placeholder="PT123456789"
      data-testid="vat"
    />
  );
}
```

## Props

| Prop | Type | Default | Description |
| --- | --- | --- | --- |
| `children` (required) | `(control: FieldControl) => Child` |  | Renders the control from the props Field gives it; pass each one on to the control element. |
| `className` | `string` |  |  |
| `data-testid` | `string` |  |  |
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

## Anatomy

| Part | Element | Required | Description |
| --- | --- | --- | --- |
| label | `<text>` | yes | The visible label; hidden from assistive tech because the control carries the same text as its name. |
| required | `<span>` | no | An asterisk after the label when `required`. |
| description | `<text>` | no | Help text, or `disabledMessage` while disabled. |
| status | `<view>` | yes | A polite live region, always mounted; it shows an icon and the message when `status` has one. |

## What an app may override

- `className`: classes merged after the recipe's, so they win.
- The recipe, `fieldRecipe` from `@liulidesign/core/Field/recipe`: the classes of each part, to style an element of your own to match. The component does not read a changed copy.
- Scale tokens it reads, set in the app's stylesheet under `@theme`: `--spacing-control-sm`, `--spacing-control-md`, `--spacing-control-lg`, `--text-caption`, `--text-footnote`, `--text-body`.
- Colour roles it paints with, set by the theme pack: `danger`, `success`, `text`, `text-faint`, `text-muted`, `warning`.

## Accessibility

- Pattern: none.
- Name: label.
- Description: description, or disabledMessage while disabled, then the status message.
- States: disabled (from disabled); invalid (from status.type === 'error'); required (from required).
- Field hands its control the name, the description ids and the states; pass each one on to the control element.
- The status region also announces a message politely when it appears or changes.

| Contrast | Pair | Minimum | Light | Dark |
| --- | --- | --- | --- | --- |
| label | `text` on `canvas` | 4.5:1 | 15.19:1 | 15.31:1 |
| help text | `text-muted` on `canvas` | 4.5:1 | 5.50:1 | 7.33:1 |
| status icon | `danger` on `canvas` | 3:1 | 4.87:1 | 5.98:1 |

Ratios are computed from @lingxia/view/theme and rounded down.

## Guidance

- Do: On a dense desktop screen wrap the form in a DensityProvider with `compact` (from `@liulidesign/core/density`): every control built on Field defaults to its small size, and one that sets `size` keeps it.
- Do: Pass every prop Field hands the control on to the control element.
- Do: Say what to fix in a status message, not only that something is wrong.
- Do: To move focus to this field from code — after a failed submit, say — give it a `useElement()` or `useEditor()` handle as `ref` and call its `focus()`: `const ok = await actions.signIn(); if (!ok) password.focus();`.
- Do: At large text, a long label wraps with the optional mark and info button on its first line; keep the label to a few words.
- Don't: Use the placeholder as the label; it disappears as soon as someone types.
- Don't: Wrap a Liuli form control in a Field; it already has one.

## Not yet

| Missing | Needs | Meanwhile |
| --- | --- | --- |
| Validation when the user leaves a field, for editors other than TextInput. | focus and blur events passed through by every editor | TextInput takes `onBlur`; validate the others on change or on submit. |

Related: TextInput, Checkbox.
