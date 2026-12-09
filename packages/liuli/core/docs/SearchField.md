<!-- Generated from the doc file by scripts/generate.mjs; do not edit. -->

# SearchField

A field for searching what is on the page, with a clear button and a line that says what was found. Status: preview.

```ts
import { SearchField } from '@liulidesign/core/SearchField';
```

SearchField is the field at the top of a list or a catalogue: a magnifier, the text, a button that clears it, and under it a line the app words to say what the search found. That line is announced when it changes, so a person who cannot see the list still learns the result. While a search runs elsewhere, a spinner takes the magnifier's place. With `filters` it narrows by fields as well as text: each filter a token that reads as a sentence, "Status is Open", added from the filter button or by typing a choice's name, and edited in a small panel whose value is chosen as the field's kind asks. Filters are data the app applies itself, in its own time zone and against its own records.

## Examples

### A list that narrows as you type

```tsx
import { useLocal } from '@lingxia/view';
import { Item, ItemList } from '@liulidesign/core/Item';
import { SearchField } from '@liulidesign/core/SearchField';

const notes = ['Budget for Q3', 'Kitchen plans', 'Reading list', 'Recipes to try', 'Trip to Lisbon', 'Weekly review'];

/** The list under the field narrows as you type, and the line between them says how many are left. */
export function Notes() {
  const query = useLocal('');
  const text = query.value.trim().toLowerCase();
  const found = notes.filter(note => note.toLowerCase().includes(text));
  return (
    <view className="gap-3">
      <SearchField
        label="Search notes"
        labelHidden
        placeholder="Search notes"
        bind={query}
        resultsLabel={text === '' ? undefined : found.length === 0 ? 'No notes match' : `${found.length} of ${notes.length} notes`}
        data-testid="notes"
      />
      <ItemList label="Notes">
        {found.map(note => <Item key={note} label={note} />)}
      </ItemList>
    </view>
  );
}
```

### While a search runs

```tsx
import { Held } from '../example';
import { SearchField } from '@liulidesign/core/SearchField';

/** While a search runs elsewhere, the magnifier gives way to a spinner. */
export function Loading() {
  return <Held value="lamp">{(query, set) => <SearchField label="Search the catalogue" labelHidden placeholder="Search the catalogue" value={query} onChange={set} loading resultsLabel="Searching" data-testid="catalogue" />}</Held>;
}
```

### With its label shown

```tsx
import { useLocal } from '@lingxia/view';
import { SearchField } from '@liulidesign/core/SearchField';

/** With a label above, where the field is one of several on a form. */
export function Labelled() {
  const query = useLocal('');
  return <SearchField label="Find an order" placeholder="Order number or name" clearLabel="Clear" bind={query} data-testid="order" />;
}
```

### Sizes

```tsx
import { useLocal } from '@lingxia/view';
import { SearchField } from '@liulidesign/core/SearchField';

export function Sizes() {
  const query = useLocal('');
  return (
    <view className="gap-3">
      <SearchField label="Search, small" labelHidden placeholder="Small" clearLabel="Clear" size="sm" bind={query} data-testid="small" />
      <SearchField label="Search, medium" labelHidden placeholder="Medium" clearLabel="Clear" bind={query} />
      <SearchField label="Search, large" labelHidden placeholder="Large" clearLabel="Clear" size="lg" bind={query} data-testid="large" />
    </view>
  );
}
```

### With filters: orders by status, date and text

```tsx
import { useLocal } from '@lingxia/view';
import { SearchField, type SearchFilter, type SearchFilterField } from '@liulidesign/core/SearchField';

const fields: SearchFilterField[] = [
  { id: 'status', label: 'Status', kind: 'choice', options: [{ value: 'open', label: 'Open' }, { value: 'shipped', label: 'Shipped' }, { value: 'delivered', label: 'Delivered' }, { value: 'cancelled', label: 'Cancelled' }] },
  { id: 'customer', label: 'Customer', kind: 'text' },
  { id: 'total', label: 'Total', kind: 'number' },
  { id: 'placed', label: 'Placed', kind: 'date' },
];
const orders = [
  { id: 'A-1041', customer: 'North Bakery', status: 'open', total: 180, placed: '2026-03-02' },
  { id: 'A-1038', customer: 'Harbor Books', status: 'shipped', total: 64, placed: '2026-02-26' },
  { id: 'A-1032', customer: 'North Bakery', status: 'delivered', total: 420, placed: '2026-02-11' },
  { id: 'A-1027', customer: 'Green Cycles', status: 'open', total: 95, placed: '2026-01-30' },
  { id: 'A-1019', customer: 'Harbor Books', status: 'cancelled', total: 38, placed: '2025-11-20' },
];

/**
 * Orders narrowed by status and date as well as text: tap a filter to change it, or the filter button to add one.
 * Typing a status, "ship", offers it as a filter.
 */
export function Orders() {
  const filters = useLocal<readonly SearchFilter[]>([{ field: 'status', operator: 'is', value: 'open' }, { field: 'placed', operator: 'within', value: '90' }]);
  const query = useLocal('');
  const typed = query.value.trim().toLowerCase();
  const found = orders.filter(order => filters.value.every(filter => matches(order, filter)) && (typed === '' || `${order.id} ${order.customer}`.toLowerCase().includes(typed)));
  return (
    <view className="self-stretch gap-3">
      <SearchField label="Search orders" labelHidden placeholder="Search orders" bind={query} filters={{ fields, bind: filters }}
        resultsLabel={found.length === 0 ? 'No orders match' : `${found.length} of ${orders.length} orders`} resultsLabelHidden data-testid="orders" />
      <view role="list" aria-label="Orders found" className="gap-1">
        {found.map(order => <text key={order.id} role="listitem" className="text-footnote text-text">{`${order.id} · ${order.customer} · ${order.total}`}</text>)}
        {found.length === 0 && <text className="text-footnote text-muted">No orders match</text>}
      </view>
    </view>
  );
}
```

### With filters, none yet: the text and the filter button

```tsx
import { useLocal } from '@lingxia/view';
import { SearchField, type SearchFilter, type SearchFilterField } from '@liulidesign/core/SearchField';

const fields: SearchFilterField[] = [
  { id: 'status', label: 'Status', kind: 'choice', options: [{ value: 'open', label: 'Open' }, { value: 'shipped', label: 'Shipped' }, { value: 'delivered', label: 'Delivered' }, { value: 'cancelled', label: 'Cancelled' }] },
  { id: 'customer', label: 'Customer', kind: 'text' },
  { id: 'total', label: 'Total', kind: 'number' },
  { id: 'placed', label: 'Placed', kind: 'date' },
];

/** No filters yet: the text, and the filter button at the end. */
export function FiltersEmpty() {
  const filters = useLocal<readonly SearchFilter[]>([]);
  const query = useLocal('');
  return <SearchField label="Search people" labelHidden placeholder="Search people" bind={query} filters={{ fields: fields.slice(0, 2), bind: filters }} data-testid="people" />;
}
```

## Props

| Prop | Type | Default | Description |
| --- | --- | --- | --- |
| `bind` | `Local<string>` |  | A text cell (`useLocal('')`) the field reads and writes. Use it or `value` with `onChange`. |
| `value` | `string` |  | The search text; pass `onChange` with it. |
| `onChange` | `((value: string) => void)` |  | Runs with each change of the text. |
| `ref` | `ElementHandle \| Editor` |  | A `useElement()` or `useEditor()` handle on the text field: to focus it, or edit its text, from code, as a Popover's `initialFocus`. |
| `label` (required) | `string` |  | The accessible name: what is searched ("Search notes"), drawn above the field unless `labelHidden`. |
| `labelHidden` | `boolean` | `false` | Reads the label without drawing it: a search field at the top of a list is usually named by its place and placeholder alone. |
| `placeholder` | `string` |  | A hint shown while empty: "Search notes". |
| `description` | `string` |  | Help text under the field, read as its description: what can be searched. |
| `info` | `FieldInfo` |  | An info button after the label that opens a note. |
| `clearLabel` | `string` |  | The clear button's accessible name: "Clear search". The button shows while there is text, or a filter, which it clears too. Defaults to "Clear search" in the page's language. |
| `filters` | `SearchFilters` |  | Narrows by fields as well as text: each filter a token, "Status is Open", added from a menu and edited in a small panel. Typed text that matches a choice offers it as a filter, three to a field. |
| `resultsLabel` | `string` |  | What the search found, as the app words it: "12 notes", "No notes match". Announced when it changes. |
| `resultsLabelHidden` | `boolean` | `false` | Keeps `resultsLabel` for assistive tech only, when the list under the field already shows it. |
| `loading` | `boolean` | `false` | Shows a spinner in place of the magnifier while a search runs. |
| `onSubmit` | `((value: string) => void)` |  | Runs on the keyboard's search key, or Enter. |
| `onSearch` | `((value: string) => void)` |  | Runs once typing pauses for `searchDelayMs`, and at once on submit or clear: the moment to fetch results. Not with `filters`, whose changes come through `onChange`. |
| `searchDelayMs` | `number` | `300` | The pause, in ms, before `onSearch` runs. |
| `autoFocus` | `boolean` | `false` | Focus it when it first appears. |
| `size` | `FieldSize` | `'md'` |  |
| `disabled` | `boolean` | `false` |  |
| `className` | `string` |  |  |
| `data-testid` | `string` |  | On the editor. With `filters`: the box is `<id>-box`, a filter `<id>-filter-<index>`, the menu button `<id>-add`, a field in it `<id>-field-<field>`, the editor `<id>-editor`, its Apply and Remove `<id>-apply` and `<id>-remove`, the matches `<id>-panel`, a match `<id>-match-<field>-<value>` and a field's More row `<id>-more-<field>`. |

- `bind` | `value` + `onChange`: props from one side only.

## SearchFilterField props

| Prop | Type | Default | Description |
| --- | --- | --- | --- |
| `id` (required) | `string` |  | Identifies the field in each filter, as its `field`. |
| `label` (required) | `string` |  | Its name in the menu and in each filter: "Status". |
| `kind` (required) | `SearchFilterKind` |  |  |
| `options` | `readonly { value: string; label: string; }[]` | `[]` | A choice field's values; typed text that matches one offers it as a filter. |
| `spans` | `readonly number[]` | `[7, 30, 90, 365]` | The spans in days a date filter offers, before today. |

## SearchFilter props

| Prop | Type | Default | Description |
| --- | --- | --- | --- |
| `field` (required) | `string` |  |  |
| `operator` (required) | `SearchFilterOperator` |  |  |
| `value` (required) | `string` |  |  |

## Anatomy

| Part | Element | Required | Description |
| --- | --- | --- | --- |
| root | `<view>` | yes | The column: the field, then the results line. It is reported busy while loading. |
| spinner | `<view>` | no | Takes the magnifier's place while `loading`. |
| results | `<text>` | yes | `resultsLabel`: drawn under the field, or kept for assistive tech only; a status region, always mounted. |
| box | `<view>` | no | With `filters`, the search: a group named by `label` holding the filters, the text, the clear button and the filter button. |
| editor | `<input>` | no | With `filters`, the free text; Backspace in it, empty, takes the last filter back. |
| matches | `<view>` | no | With `filters`, the choices the typed text names, three to a field and then a row for the rest, under the box while focus stays in the text. |
| panel | `<view>` | no | With `filters`, a filter's panel: its conditions, its value, Apply, and Remove for one already in the search. |

## What an app may override

- `className`: classes merged after the recipe's, so they win.
- The recipe, `searchFieldRecipe` from `@liulidesign/core/SearchField/recipe`: the classes of each part, to style an element of your own to match. The component does not read a changed copy.
- Scale tokens it reads, set in the app's stylesheet under `@theme`: `--spacing-control-sm`, `--spacing-control-md`, `--spacing-control-lg`, `--text-footnote`, `--text-body`, `--text-callout`, `--shadow-raised`, `--radius-control`, `--radius-container`.
- Colour roles it paints with, set by the theme pack: `accent`, `focus`, `line`, `line-strong`, `surface`, `surface-overlay`, `text`, `text-faint`, `text-muted`.

## Accessibility

- Pattern: textbox.
- Name: label.
- Description: none.
- States: busy (from loading); disabled (from disabled).
- Enter, or the keyboard's search key: Runs `onSubmit` with the text.
- Tab: Moves from the text to the clear button while there is text.
- Up, Down, Enter: With `filters`, moves through the matches and adds one, while focus stays in the text.
- Backspace in the empty text: With `filters`, takes the last filter back.
- Escape: With `filters`, hides the matches, or closes a filter's panel without a change.
- Press target: sm 32 px, md 40 px, lg 48 px.
- A search editor named by `label`; a placeholder is never the name, so `label` is required even when it is not drawn.
- The results line is a status region: each new `resultsLabel` is announced. Word it for the ear: "3 of 6 notes", "No notes match".
- The clear button is named by `clearLabel` and appears only while there is text.
- The on-screen keyboard's action key reads "search".
- With `filters`, each filter is read as its sentence, and its remove button as "Remove" and the sentence.

| Contrast | Pair | Minimum | Light | Dark |
| --- | --- | --- | --- | --- |
| text | `text` on `surface` | 4.5:1 | 16.26:1 | 13.87:1 |
| placeholder, magnifier and results line | `text-muted` on `surface` | 4.5:1 | 5.89:1 | 6.64:1 |
| results line on the page | `text-muted` on `canvas` | 4.5:1 | 5.50:1 | 7.33:1 |
| field edge | `line-strong` on `surface` | 3:1 | 3.47:1 | 3.53:1 |

Ratios are computed from @lingxia/view/theme and rounded down.

## Guidance

- Do: Filter as the person types when the list is on the device; use `onSubmit` when a search costs a request.
- Do: Always pass `resultsLabel` once there is text, including when nothing matches.
- Do: Hide the results line with `resultsLabelHidden` only when the list under the field already shows the count.
- Do: Keep the field where it is while results change, so typing is never interrupted.
- Do: With `filters`, offer the few fields people filter by most; put the rest in a page of its own.
- Do: To move focus to this field from code — after a failed submit, say — give it a `useElement()` or `useEditor()` handle as `ref` and call its `focus()`: `field.focus()`.
- Do: At large text, give the field a line of its own rather than squeezing it beside a button, where it shrinks to its magnifier.
- Do: In a column the field fills the width; in a row, a bar or toolbar, it is about twenty characters wide, as a native search input, and gives way when the row is short. Set a width with `className` only to change that.
- Don't: Use it to choose one value for a form; that is a Combobox.
- Don't: Clear the text when a search finds nothing; let the person edit it.
- Don't: Show a spinner for filtering that happens at once.
- Don't: Give `filters` for one choice of a few, such as a status alone; use a SegmentedControl or Tabs.

## Not yet

| Missing | Needs | Meanwhile |
| --- | --- | --- |
| Recent searches and free suggestions under the field while typing; with `filters`, only the choices the text names show. | a suggestions prop, drawn as the filter matches are | The page shows its own results under the field. |
| A cancel button beside the field that ends the search, as a phone's search bar has. | focus and blur events on an editor | The clear button empties the text; the page decides what an empty search shows. |

## Limits

- A filter takes one value; two values of one field are two filters, all of which must match.

Related: TextInput, Combobox, Token, Popover.
