<!-- Generated from the doc file by scripts/generate.mjs; do not edit. -->

# ListInput

A field of rows the user adds and removes. Status: preview.

```ts
import { ListInput } from '@liulidesign/core/ListInput';
```

ListInput is one field whose value is a list: phone numbers, links, line items. Each row holds the app's own controls with a remove button at its end, and a button under the rows adds one. The app owns the rows and draws each one; ListInput gives them a shared label, help text and status, reads them as a list, and keeps the count between `min` and `max`.

## Examples

### Rows of two controls, between one and four

```tsx
import { useLocal } from '@lingxia/view';
import { Select } from '@liulidesign/core/Select';
import { TextInput } from '@liulidesign/core/TextInput';
import { ListInput } from '@liulidesign/core/ListInput';

const kinds = [{ value: 'mobile', label: 'Mobile' }, { value: 'home', label: 'Home' }, { value: 'work', label: 'Work' }];

/** Phone numbers: each row is a kind and a number; one row always stays, and four is the most. */
export function Phones() {
  const phones = useLocal<readonly Phone[]>([
    { id: 'p1', kind: 'mobile', number: '912 345 678' },
    { id: 'p2', kind: 'work', number: '' },
  ]);
  const next = useLocal(3);
  const change = (index: number, patch: Partial<Phone>) => phones.set(phones.value.map((phone, at) => (at === index ? { ...phone, ...patch } : phone)));
  return (
    <ListInput
      label="Phone numbers"
      description="We call only about a delivery."
      rowKeys={phones.value.map(phone => phone.id)}
      renderRow={index => (
        // At large text the kind keeps its words whole and the number wraps under it.
        <view className="flex-row flex-wrap gap-2">
          <Select label={`Kind of phone ${index + 1}`} isLabelHidden items={kinds} value={phones.value[index].kind} onChange={kind => change(index, { kind: kind ?? undefined })} className="min-w-28" />
          <TextInput label={`Phone ${index + 1}`} isLabelHidden type="tel" placeholder="Number" value={phones.value[index].number} onChange={number => change(index, { number })} className="grow basis-32" data-testid={`phone-${index + 1}`} />
        </view>
      )}
      onAdd={() => { phones.set([...phones.value, { id: `p${next.value}`, kind: 'mobile', number: '' }]); next.set(next.value + 1); }}
      addLabel="Add a phone number"
      onRemove={index => phones.set(phones.value.filter((_, at) => at !== index))}
      removeLabel={index => `Remove phone ${index + 1}`}
      min={1}
      max={4}
      data-testid="phones"
    />
  );
}
```

### Rows of three fields in headed columns

```tsx
import { useLocal } from '@lingxia/view';
import { TextInput } from '@liulidesign/core/TextInput';
import { ListInput } from '@liulidesign/core/ListInput';

/** Line items: an item, a quantity and a price in every row, each headed once and lined up down the rows. */
export function LineItems() {
  const lines = useLocal<readonly Line[]>([
    { id: 'i1', item: 'Oak shelf', quantity: '2', price: '48.00' },
    { id: 'i2', item: 'Wall brackets', quantity: '4', price: '6.50' },
  ]);
  const next = useLocal(3);
  const change = (index: number, patch: Partial<Line>) => lines.set(lines.value.map((line, at) => (at === index ? { ...line, ...patch } : line)));
  return (
    <ListInput
      label="Items"
      columns={[{ label: 'Item', grow: 3 }, { label: 'Qty' }, { label: 'Price', grow: 1.5 }]}
      rowKeys={lines.value.map(line => line.id)}
      renderRow={index => [
        <TextInput key="item" label={`Item ${index + 1}`} isLabelHidden value={lines.value[index].item} onChange={item => change(index, { item })} data-testid={`item-${index + 1}`} />,
        <TextInput key="quantity" label={`Quantity ${index + 1}`} isLabelHidden type="number" value={lines.value[index].quantity} onChange={quantity => change(index, { quantity })} />,
        <TextInput key="price" label={`Price ${index + 1}`} isLabelHidden type="number" value={lines.value[index].price} onChange={price => change(index, { price })} />,
      ]}
      onAdd={() => { lines.set([...lines.value, { id: `i${next.value}`, item: '', quantity: '1', price: '' }]); next.set(next.value + 1); }}
      addLabel="Add an item"
      onRemove={index => lines.set(lines.value.filter((_, at) => at !== index))}
      removeLabel={index => `Remove item ${index + 1}`}
      min={1}
      data-testid="lines"
    />
  );
}
```

### Empty and required

```tsx
import { useLocal } from '@lingxia/view';
import { TextInput } from '@liulidesign/core/TextInput';
import { ListInput } from '@liulidesign/core/ListInput';

/** Nothing yet, and required: the error says what to add. */
export function Links() {
  const links = useLocal<readonly { id: string; url: string }[]>([]);
  const next = useLocal(1);
  return (
    <ListInput
      label="Links"
      isRequired
      status={links.value.length === 0 ? { type: 'error', message: 'Add at least one link.' } : undefined}
      rowKeys={links.value.map(link => link.id)}
      renderRow={index => (
        <TextInput label={`Link ${index + 1}`} isLabelHidden type="text" autoCapitalize="none" placeholder="https://" value={links.value[index].url} onChange={url => links.set(links.value.map((link, at) => (at === index ? { ...link, url } : link)))} />
      )}
      onAdd={() => { links.set([...links.value, { id: `l${next.value}`, url: '' }]); next.set(next.value + 1); }}
      addLabel="Add a link"
      onRemove={index => links.set(links.value.filter((_, at) => at !== index))}
      removeLabel={index => `Remove link ${index + 1}`}
      data-testid="links"
    />
  );
}
```

### Rows a person puts in order

```tsx
import { useLocal } from '@lingxia/view';
import { reorder } from '@liulidesign/core/reorder';
import { TextInput } from '@liulidesign/core/TextInput';
import { ListInput } from '@liulidesign/core/ListInput';

/** Stops on a route, in the order they are driven: each row's grip moves it. */
export function Ordered() {
  const stops = useLocal<readonly { id: string; place: string }[]>([
    { id: 's1', place: 'Depot' },
    { id: 's2', place: 'Market Street' },
    { id: 's3', place: 'Harbour' },
  ]);
  const next = useLocal(4);
  return (
    <ListInput
      label="Stops"
      description="Drag a stop by its grip, or use the arrow keys on it."
      rowKeys={stops.value.map(stop => stop.id)}
      renderRow={index => (
        <TextInput label={`Stop ${index + 1}`} isLabelHidden value={stops.value[index].place} onChange={place => stops.set(stops.value.map((stop, at) => (at === index ? { ...stop, place } : stop)))} data-testid={`stop-${stops.value[index].id}`} />
      )}
      onAdd={() => { stops.set([...stops.value, { id: `s${next.value}`, place: '' }]); next.set(next.value + 1); }}
      addLabel="Add a stop"
      onRemove={index => stops.set(stops.value.filter((_, at) => at !== index))}
      removeLabel={index => `Remove stop ${index + 1}`}
      onReorder={event => stops.set(reorder(stops.value, event))}
      reorderLabel={index => `Move stop ${index + 1}`}
      min={2}
      data-testid="stops"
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
| `ref` | `ElementHandle` |  | A `useElement()` handle on the add button; a row's own control takes the row's: to focus it from code, as a Popover's `initialFocus`. |
| `rowKeys` (required) | `readonly string[]` |  | One stable key per row, in order: an id, never the row's place. The app owns the rows. |
| `renderRow` (required) | `(index: number) => Child` |  | A row's controls, by its place from 0. Give each control its own label, hidden: "Phone 2". With `columns`, an array of one control per column. |
| `columns` | `readonly ListInputColumn[]` |  | Fields side by side in every row, lined up down the rows under one heading each: line items, a name and a role. |
| `onAdd` (required) | `() => void` |  | Adds a row at the end. |
| `addLabel` | `string` |  | The words on the add button: "Add a phone number". Defaults to "Add" in the page's language. |
| `onRemove` (required) | `(index: number) => void` |  | Takes the row at this place away. |
| `removeLabel` | `((index: number) => string)` |  | Each remove button, named with what it removes: `index => \`Remove phone ${index + 1}\``. Defaults to "Remove item 2" in the page's language. |
| `max` | `number` |  | The add button is disabled once there are this many rows. |
| `min` | `number` | `0` | Rows cannot be removed at or below this many. |
| `onReorder` | `((event: ReorderEvent) => void)` |  | Makes the rows reorderable by a grip at each row's start: a long press or a drag moves a row, and arrows on the grip move it a place. Apply the move to your rows, `rowKeys` included. |
| `reorderLabel` | `((index: number) => string)` |  | Names each grip for assistive input. Defaults to "Reorder item 2" in the page's language. |
| `className` | `string` |  |  |
| `data-testid` | `string` |  | On the list; the add button gets `<testid>-add`, each remove button `<testid>-remove-<key>`, each grip `<testid>-grip-<key>`. |

## Anatomy

| Part | Element | Required | Description |
| --- | --- | --- | --- |
| list | `<view>` | no | The rows: a list named by the label; absent while there are none. |
| rows | `<view>` | no | With `onReorder`: the rows that move, apart from the column headings. |
| row | `<view>` | no | One row: the app's controls, then its remove button. |
| controls | `<view>` | no | What `renderRow` returns; it takes the row's width. |
| headings | `<view>` | no | With `columns`: each column's heading, once over the rows; not read, since each control names itself. |
| cell | `<view>` | no | With `columns`: one control, its column's share of the row. |
| add | `<view>` | yes | The button that adds a row, under the rows. |

## What an app may override

- `className`: classes merged after the recipe's, so they win.
- The recipe, `listInputRecipe` from `@liulidesign/core/ListInput/recipe`: the classes of each part, to style an element of your own to match. The component does not read a changed copy.
- Scale tokens it reads, set in the app's stylesheet under `@theme`: `--text-footnote`.
- Colour roles it paints with, set by the theme pack: `text-muted`.

## Accessibility

- Pattern: none.
- Name: label.
- Description: description, then status.
- States: disabled (from isDisabled; the add button at `max`, the remove buttons at `min`).
- Tab: Through each row's controls and its remove button, then to the add button.
- Enter or Space: Removes the row, or adds one.
- Arrow Up or Down, Home, End: On a row's grip, with `onReorder`: moves the row a place, or to the first or last.
- Press target: md 40 px.
- The rows are a list named by the label and described by the help text and status.
- Each control in a row needs its own name with the row's number, hidden: "Phone 2". The field's label names the list, not the controls.
- Each remove button says which row it removes.
- With `onReorder` each row ends in a grip read as a button named by `reorderLabel`; a reader moves the row with its move actions, a keyboard with the arrows, Home and End on the grip, and each move is announced with the row's new place.

| Contrast | Pair | Minimum | Light | Dark |
| --- | --- | --- | --- | --- |
| remove icon | `text` on `surface` | 3:1 | 16.26:1 | 13.87:1 |

Ratios are computed from @lingxia/view/theme and rounded down.

## Guidance

- Do: Start with one empty row when at least one is needed, and set `min` to 1.
- Do: Key rows by an id the app makes when a row is added, so a row keeps its text when another is removed.
- Do: At large text, let a row of controls wrap (`flex-wrap`, least widths, no fixed widths) so each keeps its words whole.
- Don't: Use it for choosing among known options; that is MultiSelect or CheckboxList.
- Don't: Put more than two or three controls in a row on a phone; open the row in a sheet when it needs more.

## Limits

- It does not move focus to a new row; the app's controls can ask for it.

Related: Field, MultiSelect, FormLayout.
