<!-- Generated from the doc file by scripts/generate.mjs; do not edit. -->

# CheckboxList

Several on/off choices under one question, any number of which can be chosen. Status: preview.

```ts
import { CheckboxList } from '@liulidesign/core/CheckboxList';
```

CheckboxList asks one question and offers a short list of answers that can each be on or off: which notifications, which days, which toppings. Its value is the list of chosen values, in the options' order. The question names the group for assistive tech, and help text and a status message speak for the group as a whole, such as "Choose at least one".

## Examples

### Any number of options

```tsx
import { useLocal } from '@lingxia/view';
import { CheckboxList } from '@liulidesign/core/CheckboxList';

const topics = [
  { value: 'mentions', label: 'Mentions', description: 'When someone names you in a note.' },
  { value: 'comments', label: 'Comments', description: 'Replies on notes you wrote.' },
  { value: 'digest', label: 'Weekly digest' },
];

/** Any number of the options can be on; the value is the list of those that are. */
export function Notifications() {
  const chosen = useLocal<readonly string[]>(['mentions']);
  return (
    <view className="gap-3">
      <CheckboxList label="Notify me about" bind={chosen} items={topics} data-testid="topics" />
      {chosen.value.length > 0 && <text role="status" data-testid="chosen" className="text-footnote text-muted">{chosen.value.join(', ')}</text>}
    </view>
  );
}
```

### A rule about the group

```tsx
import { useLocal } from '@lingxia/view';
import { CheckboxList } from '@liulidesign/core/CheckboxList';

const days = ['Mon', 'Tue', 'Wed', 'Thu', 'Fri'].map(day => ({ value: day.toLowerCase(), label: day }));

/** A message about the group as a whole, when the choice so far cannot stand. */
export function AtLeastOne() {
  const chosen = useLocal<readonly string[]>([]);
  return (
    <CheckboxList
      label="Office days"
      description="We book a desk for each day you choose."
      isRequired
      bind={chosen}
      items={days}
      status={chosen.value.length === 0 ? { type: 'error', message: 'Choose at least one day.' } : undefined}
      data-testid="days"
    />
  );
}
```

### An option that cannot be chosen

```tsx
import { useLocal } from '@lingxia/view';
import { CheckboxList } from '@liulidesign/core/CheckboxList';

const toppings = [
  { value: 'olives', label: 'Olives' },
  { value: 'mushrooms', label: 'Mushrooms' },
  { value: 'anchovies', label: 'Anchovies', description: 'Sold out today.', isDisabled: true },
];

export function WithUnavailable() {
  const chosen = useLocal<readonly string[]>(['olives']);
  return <CheckboxList label="Toppings" bind={chosen} items={toppings} data-testid="toppings" />;
}
```

### Sizes

```tsx
import { useLocal } from '@lingxia/view';
import { CheckboxList } from '@liulidesign/core/CheckboxList';

export function Sizes() {
  const chosen = useLocal<readonly string[]>(['a']);
  const two = [{ value: 'a', label: 'First' }, { value: 'b', label: 'Second' }];
  return (
    <view className="grid grid-cols-2 gap-4">
      <CheckboxList label="Small" size="sm" bind={chosen} items={two} data-testid="small" />
      <CheckboxList label="Large" size="lg" bind={chosen} items={two} data-testid="large" />
    </view>
  );
}
```

### With a box for all

```tsx
import { useLocal } from '@lingxia/view';
import { CheckboxList } from '@liulidesign/core/CheckboxList';

/** A box for all of them: checked when all are, a dash when some are. */
export function SelectAll() {
  const chosen = useLocal<readonly string[]>(['travel', 'recipes']);
  return (
    <CheckboxList
      bind={chosen}
      label="Folders to export"
      hasSelectAll
      selectAllLabel="All folders"
      items={[{ value: 'travel', label: 'Travel' }, { value: 'work', label: 'Work' }, { value: 'recipes', label: 'Recipes' }, { value: 'garden', label: 'Garden' }]}
      data-testid="export"
    />
  );
}
```

### With a size on each line

```tsx
import { useLocal } from '@lingxia/view';
import { CheckboxList } from '@liulidesign/core/CheckboxList';

/** A size at the end of each option's line, read after its name. */
export function WithEndContent() {
  const chosen = useLocal<readonly string[]>(['photos']);
  const size = (text: string) => <text className="text-footnote">{text}</text>;
  return (
    <CheckboxList
      bind={chosen}
      label="Include in the backup"
      items={[
        { value: 'photos', label: 'Photos', endContent: size('4.2 GB') },
        { value: 'notes', label: 'Notes', endContent: size('18 MB') },
        { value: 'downloads', label: 'Downloads, including files from shared folders', endContent: size('1.1 GB') },
      ]}
      data-testid="backup"
    />
  );
}
```

### Rows ruled apart

```tsx
import { useLocal } from '@lingxia/view';
import { CheckboxList } from '@liulidesign/core/CheckboxList';

/** A longer list in a settings page: rows ruled apart, the box for all first. */
export function Divided() {
  const chosen = useLocal<readonly string[]>(['sign-in', 'payments']);
  return (
    <CheckboxList
      bind={chosen}
      label="Security alerts"
      hasSelectAll
      selectAllLabel="All alerts"
      variant="divided"
      items={[
        { value: 'sign-in', label: 'New sign-in', description: 'A device you have not used before.' },
        { value: 'password', label: 'Password changed' },
        { value: 'payments', label: 'Payments over €100' },
        { value: 'sharing', label: 'Sharing changed', description: 'Someone gains or loses access to a notebook.' },
      ]}
      data-testid="alerts"
    />
  );
}
```

### Side by side

```tsx
import { useLocal } from '@lingxia/view';
import { CheckboxList } from '@liulidesign/core/CheckboxList';

/** Two or three short options side by side. */
export function Inline() {
  const chosen = useLocal<readonly string[]>(['m']);
  return <CheckboxList bind={chosen} label="Sizes in stock" orientation="horizontal" items={[{ value: 's', label: 'Small' }, { value: 'm', label: 'Medium' }, { value: 'l', label: 'Large' }]} data-testid="sizes" />;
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
| `bind` | `Local<readonly V[]>` |  | A View-local cell holding the chosen values; use it or `value` with `onChange`. |
| `value` | `readonly V[]` |  | The chosen options' values. |
| `onChange` | `((value: readonly V[]) => void)` |  | Runs with the chosen values, in the options' order. |
| `ref` | `ElementHandle` |  | A `useElement()` handle on the first checkbox: to focus it from code, as a Popover's `initialFocus`. |
| `items` (required) | `readonly CheckboxListOption<V>[]` |  | The choices, in order. Their values are `V`: the union `bind` holds, or that `onChange` names, else any string. |
| `hasSelectAll` | `boolean` | `false` | A first box that chooses or clears every option; it shows a dash while some are chosen. |
| `selectAllLabel` | `string` |  | Names the box for all: "All folders". Defaults to "Select all" in the page's language. |
| `variant` | `CheckboxListVariant` | `'list'` |  |
| `orientation` | `CheckboxListOrientation` | `'vertical'` | Not with `variant="divided"`. |
| `isReadOnly` | `boolean` | `false` | Every box, the one for all included, shows its state and takes focus, but a press does not change it. |
| `className` | `string` |  |  |
| `data-testid` | `string` |  | On the group; an option's checkbox is `<id>-<value>`. |

- `bind` | `value` + `onChange`: props from one side only.

## Anatomy

| Part | Element | Required | Description |
| --- | --- | --- | --- |
| root | `<view>` | yes | The group, named by `label`. |
| options | `<view>` | yes | The checkboxes, one Checkbox each. |

## What an app may override

- `className`: classes merged after the recipe's, so they win.
- The recipe, `checkboxListRecipe` from `@liulidesign/core/CheckboxList/recipe`: the classes of each part, to style an element of your own to match. The component does not read a changed copy.
- It reads no Liuli scale token.
- Colour roles it paints with, set by the theme pack: `line`.

## Accessibility

- Pattern: none.
- Name: label.
- Description: description, then status message.
- States: checked (from value, on each option); disabled (from isDisabled, or an option's own); invalid (from status.type === "error", on the group's message).
- Tab: Moves from one checkbox to the next; each is its own stop.
- Space: Turns the focused checkbox on or off.
- A group named by `label`; each option is a checkbox named by its own label and described by its own help text.
- The group's status message is a live region under the options: it is announced when it appears or changes.
- Checkboxes are separate Tab stops, unlike radio buttons: each is its own answer.
- An option that cannot be chosen stays in the list, dimmed, with its reason as help text.

| Contrast | Pair | Minimum | Light | Dark |
| --- | --- | --- | --- | --- |
| question and option labels | `text` on `surface` | 4.5:1 | 16.26:1 | 13.87:1 |
| help text | `text-muted` on `surface` | 4.5:1 | 5.89:1 | 6.64:1 |

Ratios are computed from @lingxia/view/theme and rounded down.

## Guidance

- Do: Word `label` as the question the options answer: "Notify me about".
- Do: Keep it to about seven options; past that, group them or use a searchable list.
- Do: Put a rule about the whole group ("Choose at least one") in `status`, shown once the choice breaks it.
- Do: Keep an unavailable option visible with `isDisabled` and say why in its `description`.
- Don't: Use it when only one answer is allowed; that is a RadioGroup.
- Don't: Use it for a single on/off setting; that is a Checkbox or a Switch.
- Don't: Reorder options when they are chosen.

## Not yet

| Missing | Needs | Meanwhile |
| --- | --- | --- |
| A "select all" checkbox that shows a dash while some options are on. | a mixed checked state on a checkbox | An app adds its own button to choose all or none. |
| Options laid out in a row or in columns. | nothing from the View | One column. |

Related: Checkbox, RadioGroup, Switch.
