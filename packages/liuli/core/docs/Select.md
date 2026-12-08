<!-- Generated from the doc file by scripts/generate.mjs; do not edit. -->

# Select

One choice from a list that opens on demand. Status: preview.

```ts
import { Select } from '@liulidesign/core/Select';
```

Select picks one option from a list too long to show in place: a country, a role, a sort order. It is a Field around the select primitive, which opens the View's own list: under the box with a mouse or trackpad, as a sheet with Cancel and Done on touch.

## Examples

### With a placeholder and help text

```tsx
import { useLocal } from '@lingxia/view';
import { Select } from '@liulidesign/core/Select';

const countries = [
  { value: 'de', label: 'Germany' },
  { value: 'fr', label: 'France' },
  { value: 'it', label: 'Italy' },
  { value: 'nl', label: 'Netherlands' },
  { value: 'es', label: 'Spain' },
];

/** A label, a placeholder until chosen, and help text. */
export function Country() {
  const country = useLocal<string | null>(null);
  return (
    <Select
      bind={country}
      label="Country"
      placeholder="Choose a country"
      description="Sets the currency and the tax on your invoices."
      items={countries}
      data-testid="country"
    />
  );
}
```

### Required, with an error and a disabled option

```tsx
import { useLocal } from '@lingxia/view';
import { Select } from '@liulidesign/core/Select';

/** Required: an error after a send with nothing chosen, cleared by a choice. */
export function Required() {
  const role = useLocal<string | null>(null);
  const tried = useLocal(true);
  return (
    <Select
      bind={role}
      label="Role"
      isRequired
      placeholder="Choose a role"
      items={[{ value: 'viewer', label: 'Can view' }, { value: 'editor', label: 'Can edit' }, { value: 'owner', label: 'Owner', isDisabled: true }]}
      status={tried.value && role.value === null ? { type: 'error', message: 'Choose a role for the invite.' } : undefined}
      description="Only an owner can add another owner."
      data-testid="role"
    />
  );
}
```

### Sizes

```tsx
import { useLocal } from '@lingxia/view';
import { Select } from '@liulidesign/core/Select';

export function Sizes() {
  const zone = useLocal<string | null>('cet');
  const options = [{ value: 'cet', label: 'Central European Time' }, { value: 'utc', label: 'Coordinated Universal Time' }];
  return (
    <view className="gap-4">
      <Select bind={zone} label="Small" size="sm" items={options} />
      <Select bind={zone} label="Medium" items={options} />
      <Select bind={zone} label="Large" size="lg" items={options} />
    </view>
  );
}
```

### Options under group headings

```tsx
import { useLocal } from '@lingxia/view';
import { Select } from '@liulidesign/core/Select';

/** Time zones under their regions; UTC stands before the groups. */
export function Grouped() {
  const zone = useLocal<string | null>('Europe/Berlin');
  return (
    <Select
      bind={zone}
      label="Time zone"
      items={[
        { value: 'UTC', label: 'Coordinated Universal Time' },
        { value: 'Europe/Berlin', label: 'Berlin', group: 'Europe' },
        { value: 'Europe/London', label: 'London', group: 'Europe' },
        { value: 'Europe/Paris', label: 'Paris', group: 'Europe' },
        { value: 'Asia/Shanghai', label: 'Shanghai', group: 'Asia' },
        { value: 'Asia/Tokyo', label: 'Tokyo', group: 'Asia' },
        { value: 'America/New_York', label: 'New York', group: 'Americas' },
      ]}
      data-testid="zone"
    />
  );
}
```

## Props

| Prop | Type | Default | Description |
| --- | --- | --- | --- |
| `label` (required) | `string` |  | The visible label and the control's accessible name. |
| `isLabelHidden` | `boolean` | `false` | Hides the visible label; the control keeps it as its name. |
| `description` | `string` |  | Help text under the control, read as the control's description. |
| `status` | `FieldStatus` |  | An `error` status marks the control invalid; its message is read as the control's description. |
| `isRequired` | `boolean` | `false` | Marks the label with an asterisk and the control as required. Validation is the app's. |
| `hasRequiredMark` | `boolean` | `true` | Draws the asterisk on a required label. In a FormLayout, its `marks` decides. |
| `optionalLabel` | `string` |  | A word after the label for a field that may be left empty, read before the help text. In a FormLayout with `marks="optional"`, "optional" in the page's language unless set. |
| `info` | `FieldInfo` |  | An info button after the label that opens a note. For what most people need, use `description`: it is always in view. |
| `isDisabled` | `boolean` | `false` |  |
| `disabledMessage` | `string` |  | Shown in place of `description` while disabled. |
| `size` | `FieldSize` | `'md'` |  |
| `bind` | `Local<V \| null>` |  | A View-local cell the select reads and writes; use it or `value` with `onChange`. |
| `value` | `V \| null` |  | The chosen option's value; `null` shows the placeholder. |
| `onChange` | `((value: V \| null) => void)` |  | Runs with the chosen option's value, or `null` when cleared. |
| `ref` | `ElementHandle` |  | A `useElement()` handle on the select: to focus it from code, as a Popover's `initialFocus`. |
| `items` (required) | `readonly SelectOption<V>[]` |  | The choices, in order; the platform shows them as a list or a menu. Their values are `V`: the union `bind` holds, or that `onChange` names, else any string. |
| `placeholder` | `string` |  | Shown in the box while nothing is chosen. |
| `hasClear` | `boolean` | `false` | Show a clear button before the chevron when a choice is selected. |
| `clearLabel` | `string` |  | Accessible name for the clear button; defaults to "Clear <label>". |
| `onFocus` | `(() => void)` |  | Runs when a key or assistive tech moves focus to the select; a press does not focus it. |
| `onBlur` | `(() => void)` |  | Runs when that focus leaves it. Check a choice in `onChange`: a tap never focuses or blurs the select. |
| `className` | `string` |  |  |
| `data-testid` | `string` |  | On the select. |

- `bind` | `value` + `onChange`: props from one side only.

## Anatomy

| Part | Element | Required | Description |
| --- | --- | --- | --- |
| field | `<Field>` | yes | Field: the label, help text and status. |
| control | `<select>` | yes | The select primitive: the box, the chosen label or placeholder, and the list it opens. |
| chevron | `<vector>` | yes | The muted chevron at the box's end, which says it opens a list. |

## What an app may override

- `className`: classes merged after the recipe's, so they win.
- The recipe, `selectRecipe` from `@liulidesign/core/Select/recipe`: the classes of each part, to style an element of your own to match. The component does not read a changed copy.
- Scale tokens it reads, set in the app's stylesheet under `@theme`: `--spacing-control-sm`, `--spacing-control-md`, `--spacing-control-lg`, `--text-footnote`, `--text-body`, `--text-callout`, `--radius-control`.
- Colour roles it paints with, set by the theme pack: `danger`, `focus`, `line-strong`, `surface`, `text`, `text-faint`, `text-muted`, `warning`.

## Accessibility

- Pattern: select.
- Name: label.
- Description: description, or disabledMessage while disabled, then the status message.
- States: disabled (from isDisabled); invalid (from status.type === 'error'); required (from isRequired).
- Enter, Space: Opens the list..
- Up, Down: Moves through the open list; Enter chooses, Escape closes..
- Press target: sm 32 px, md 40 px, lg 48 px.
- The placeholder is never the name: the label is, and it stays when the label is hidden.
- The open list is a listbox of options: a popover under the box with a fine pointer, a modal sheet on touch, where a tap picks and Done commits.
- Options with a `group` are listed under its heading, which is read as the name of a group around them.

| Contrast | Pair | Minimum | Light | Dark |
| --- | --- | --- | --- | --- |
| box boundary | `line-strong` on `surface` | 3:1 | 3.47:1 | 3.53:1 |
| chosen label | `text` on `surface` | 4.5:1 | 16.26:1 | 13.87:1 |
| placeholder | `text-muted` on `surface` | 4.5:1 | 5.89:1 | 6.64:1 |

Ratios are computed from @lingxia/view/theme and rounded down.

## Guidance

- Do: Use a select for seven or more options, or when the options matter less than the space.
- Do: Write the placeholder as an instruction ("Choose a country"), not as an option.
- Don't: Use a select for two to six options that fit; use a RadioGroup so they can be compared.
- Don't: Use a select to run an action; use a Menu.
- Don't: Ask a select to search; that is a Combobox.

Related: Combobox, RadioGroup, Menu, Field.
