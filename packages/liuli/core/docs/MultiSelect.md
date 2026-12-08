<!-- Generated from the doc file by scripts/generate.mjs; do not edit. -->

# MultiSelect

Several choices from a list, shown as tokens. Status: preview.

```ts
import { MultiSelect } from '@liulidesign/core/MultiSelect';
```

MultiSelect shows what is chosen as Tokens inside a field box and opens the whole list from a button at its end, each option with a check. A token's own button removes it without opening the list. It carries Field's label, help text and status. For a handful of options that fit on the page, a CheckboxList keeps them all in view.

## Examples

### Labels for a note

```tsx
import { useLocal } from '@lingxia/view';
import { MultiSelect } from '@liulidesign/core/MultiSelect';

const labels = [
  { value: 'travel', label: 'Travel' },
  { value: 'work', label: 'Work' },
  { value: 'recipes', label: 'Recipes' },
  { value: 'garden', label: 'Garden' },
  { value: 'money', label: 'Money' },
  { value: 'archive', label: 'Archive', isDisabled: true },
];

/** Labels for a note: the chosen ones are tokens in the field, the list opens from its end. */
export function Labels() {
  const chosen = useLocal<readonly string[]>(['travel', 'recipes']);
  return (
    <MultiSelect
      bind={chosen}
      label="Labels"
      items={labels}
      addLabel="Add a label"
      description="A note can carry several."
      data-testid="labels"
    />
  );
}
```

### Nothing chosen, with an error

```tsx
import { useLocal } from '@lingxia/view';
import { MultiSelect } from '@liulidesign/core/MultiSelect';

/** Nothing chosen yet, on a required field after a failed send. */
export function Empty() {
  const chosen = useLocal<readonly string[]>([]);
  return (
    <MultiSelect
      bind={chosen}
      label="Share with teams"
      items={[{ value: 'design', label: 'Design' }, { value: 'eng', label: 'Engineering' }, { value: 'support', label: 'Support' }]}
      placeholder="No teams yet"
      addLabel="Add a team"
      isRequired
      status={chosen.value.length === 0 ? { type: 'error', message: 'Choose at least one team.' } : undefined}
      data-testid="teams"
    />
  );
}
```

### Options with an icon and a second line

```tsx
import { useLocal } from '@lingxia/view';
import { MultiSelect } from '@liulidesign/core/MultiSelect';

/** Channels with an icon and a second line each in the list; the tokens keep only the name. */
export function WithIconsAndDescriptions() {
  const chosen = useLocal<readonly string[]>(['mail']);
  return (
    <MultiSelect
      bind={chosen}
      label="Notify by"
      items={[
        { value: 'mail', label: 'Email', description: 'A summary each morning', icon: 'mail' },
        { value: 'push', label: 'Push', description: 'As it happens', icon: 'notifications' },
        { value: 'sms', label: 'Text message', description: 'Urgent only', icon: 'phone' },
      ]}
      addLabel="Add a channel"
      data-testid="channels"
    />
  );
}
```

### Searched, with select all, and a count past three

```tsx
import { useLocal } from '@lingxia/view';
import { MultiSelect } from '@liulidesign/core/MultiSelect';

/** A long list: searched by name, chosen all at once, and past three tokens the rest counted. */
export function Team() {
  const people = [
    { value: 'ana', label: 'Ana Lima' }, { value: 'ben', label: 'Ben Ortiz' }, { value: 'chen', label: 'Chen Wei' },
    { value: 'dara', label: 'Dara Singh' }, { value: 'eli', label: 'Eli Novak' }, { value: 'fay', label: 'Fay Adams' },
    { value: 'gus', label: 'Gus Moreau' }, { value: 'hana', label: 'Hana Ito' },
  ];
  const chosen = useLocal<readonly string[]>(['ana', 'chen', 'eli', 'gus', 'hana']);
  return (
    <MultiSelect
      bind={chosen}
      label="Reviewers"
      items={people}
      addLabel="Add a reviewer"
      hasSearch
      hasSelectAll
      maxTokens={3}
      data-testid="team"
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
| `bind` | `Local<readonly string[]>` |  | A View-local cell holding the chosen values; use it or `value` with `onChange`. |
| `value` | `readonly string[]` |  | The chosen options' values. |
| `onChange` | `((value: readonly string[]) => void)` |  | Runs with the chosen values, in the options' order. |
| `ref` | `ElementHandle` |  | A `useElement()` handle on the button that opens the options: to focus it from code, as a Popover's `initialFocus`. |
| `items` (required) | `readonly MultiSelectOption[]` |  | The choices, in order. |
| `placeholder` | `string` |  | Shown in the box while nothing is chosen. |
| `addLabel` | `string` |  | The name of the button that opens the list: "Add a label". Defaults to "Add" in the page's language. |
| `removeLabel` | `((label: string) => string)` |  | Each token's remove button, named with what it removes: `label => \`Remove ${label}\``. Defaults to "Remove <label>" in the page's language. |
| `hasSearch` | `boolean` | `false` | A search field over the list that narrows it by label, for a long list. |
| `hasSelectAll` | `boolean` | `false` | A first row that chooses every option the list shows, or clears them, half-checked while some are chosen. |
| `selectAllLabel` | `string` |  | Names the row for all. Defaults to "Select all" in the page's language. |
| `maxTokens` | `number` |  | Past this many tokens the rest are counted, "+3", in place of their tokens. |
| `className` | `string` |  |  |
| `data-testid` | `string` |  | On the box; the add button gets `<testid>-add`, each option `<testid>-<value>`. |

- `bind` | `value` + `onChange`: props from one side only.

## Anatomy

| Part | Element | Required | Description |
| --- | --- | --- | --- |
| box | `<view>` | yes | The field box: a group named by the label, holding the tokens. |
| placeholder | `<text>` | no | Shown while nothing is chosen. |
| add | `<Menu>` | yes | A Menu at the end of the box, named by `addLabel`, with a checkbox row per option. |

## What an app may override

- `className`: classes merged after the recipe's, so they win.
- The recipe, `multiSelectRecipe` from `@liulidesign/core/MultiSelect/recipe`: the classes of each part, to style an element of your own to match. The component does not read a changed copy.
- Scale tokens it reads, set in the app's stylesheet under `@theme`: `--spacing-control-sm`, `--spacing-control-md`, `--spacing-control-lg`, `--text-footnote`, `--text-body`, `--radius-control`.
- Colour roles it paints with, set by the theme pack: `danger`, `line-strong`, `surface`, `text`, `text-faint`, `text-muted`, `warning`.

## Accessibility

- Pattern: none.
- Name: label.
- Description: description, then status.
- States: disabled (from isDisabled, or isDisabled on an option).
- Tab: To each token's remove button, then to the add button.
- Enter or Space on the add button: Opens the list.
- Enter or Space on an option: Checks or unchecks it; the list stays open.
- Escape: Closes the list.
- Press target: sm 24 px.
- The box is a group named by the field's label and described by its help and status.
- Each option is a menu item that reports checked; each token's remove button says what it removes.
- The chosen values keep the options' order, so the tokens do not jump as more are added.

| Contrast | Pair | Minimum | Light | Dark |
| --- | --- | --- | --- | --- |
| boundary | `line-strong` on `surface` | 3:1 | 3.47:1 | 3.53:1 |
| placeholder | `text-muted` on `surface` | 4.5:1 | 5.89:1 | 6.64:1 |

Ratios are computed from @lingxia/view/theme and rounded down.

## Guidance

- Do: Use it when the list is too long to leave open, or the field must stay one line tall when little is chosen.
- Do: Name the add button for what is added: "Add a label".
- Don't: Use it for two to six options that fit; a CheckboxList shows them all.
- Don't: Use it for one choice; that is a Select or a Combobox.

## Limits

- The error state colours the boundary but is not reported as invalid on the group.

Related: Token, CheckboxList, Combobox, Select.
