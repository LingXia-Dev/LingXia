<!-- Generated from the doc file by scripts/generate.mjs; do not edit. -->

# Table

Records in rows and fields in columns, under headings that stay in view. Status: preview.

```ts
import { Table } from '@liulidesign/core/Table';
```

Table shows a set of records that share the same fields: invoices, members, files. Pass the records as `rows` and say which fields to show as `columns`; a column formats its value, sets its width and aligns numbers to the end edge so their digits line up. With `onChange` each row is one button that opens its record. With `maxHeight` the rows scroll under the headings. Where the columns would be too narrow to read, as with four of them on a phone, the table stacks: each record becomes a block with its first field and its number on one line and the other fields, each beside its heading, under them. With `layout="scroll"` the columns keep their width instead and scroll sideways under the first, which stays. A row can open in place: `renderRowDetail` draws its details under it, `rowChildren` its own rows a level in, each behind a disclosure at the row's start; rows fetched on open return `'loading'` until they arrive, and `onRowChildrenNeeded` says when to fetch. `groupBy` puts the rows under group headings. Columns marked `isHideable` are listed in a Columns menu over the headings, and `isResizable` ones have an edge to drag. With `bulkActions`, checking rows shows a bar over the headings with how many are checked and what to do with them.

## Examples

### Records with a number column

```tsx
import { Table, type TableColumn } from '@liulidesign/core/Table';

const invoices = [
  { id: 'INV-1042', customer: 'Northwind', due: '3 Nov', amount: 1280, status: 'Paid' },
  { id: 'INV-1043', customer: 'Blue Harbor', due: '9 Nov', amount: 420.5, status: 'Due' },
  { id: 'INV-1044', customer: 'Kestrel & Co', due: '12 Nov', amount: 96, status: 'Overdue' },
  { id: 'INV-1045', customer: 'Lumen Studio', due: '20 Nov', amount: 3150, status: 'Due' },
];
const columns: TableColumn[] = [
  { field: 'customer', header: 'Customer', width: '2fr' },
  { field: 'due', header: 'Due' },
  { field: 'amount', header: 'Amount', align: 'end', format: money },
];

/** Records in rows, with the number column at the end edge so its digits line up. */
export function Invoices() {
  return <Table label="Invoices" columns={columns} rows={invoices} keyField="id" data-testid="invoices" />;
}
```

### Rows that open a record

```tsx
import { useLocal } from '@lingxia/view';
import { Badge } from '@liulidesign/core/Badge';
import { Table, type TableColumn, type TableRow } from '@liulidesign/core/Table';

const invoices = [
  { id: 'INV-1042', customer: 'Northwind', due: '3 Nov', amount: 1280, status: 'Paid' },
  { id: 'INV-1043', customer: 'Blue Harbor', due: '9 Nov', amount: 420.5, status: 'Due' },
  { id: 'INV-1044', customer: 'Kestrel & Co', due: '12 Nov', amount: 96, status: 'Overdue' },
  { id: 'INV-1045', customer: 'Lumen Studio', due: '20 Nov', amount: 3150, status: 'Due' },
];
const money = (value: unknown) => `$${grouped(value, 2)}`;
const status = (row: TableRow) => (row.status === 'Paid' ? <Badge label="Paid" tone="success" size="sm" />
  : row.status === 'Overdue' ? <Badge label="Overdue" tone="danger" size="sm" /> : <Badge label={String(row.status)} size="sm" />);
const columns: TableColumn[] = [
  { field: 'customer', header: 'Customer', width: '2fr' },
  { field: 'due', header: 'Due' },
  { field: 'amount', header: 'Amount', align: 'end', format: money },
];

/** Each row is one button that opens its record; the open one is selected. A cell can draw a badge. */
export function Pressable() {
  const open = useLocal<string | null>('INV-1043');
  return (
    <Table
      label="Invoices"
      columns={[{ field: 'customer', header: 'Customer', width: '2fr' }, { field: 'status', header: 'Status', renderCell: status }, { field: 'amount', header: 'Amount', align: 'end', format: money }]}
      rows={invoices}
      keyField="id"
      bind={open}
      data-testid="pressable"
    />
  );
}
```

### A total under a column's heading

```tsx
import { Table, type TableColumn } from '@liulidesign/core/Table';

const invoices = [
  { id: 'INV-1042', customer: 'Northwind', due: '3 Nov', amount: 1280, status: 'Paid' },
  { id: 'INV-1043', customer: 'Blue Harbor', due: '9 Nov', amount: 420.5, status: 'Due' },
  { id: 'INV-1044', customer: 'Kestrel & Co', due: '12 Nov', amount: 96, status: 'Overdue' },
  { id: 'INV-1045', customer: 'Lumen Studio', due: '20 Nov', amount: 3150, status: 'Due' },
];
const money = (value: unknown) => `$${grouped(value, 2)}`;
const columns: TableColumn[] = [
  { field: 'customer', header: 'Customer', width: '2fr' },
  { field: 'due', header: 'Due' },
  { field: 'amount', header: 'Amount', align: 'end', format: money },
];

/** A summary under a column's heading that stays with it: the invoices' total, and how many there are. */
export function Totals() {
  return (
    <Table
      label="Invoices"
      columns={[
        { ...columns[0], summary: list => `${list.length} invoices` },
        columns[1],
        { ...columns[2], summary: list => money(list.reduce((sum, row) => sum + Number(row.amount), 0)) },
      ]}
      rows={invoices}
      keyField="id"
      data-testid="totals"
    />
  );
}
```

### Headings that sort the rows

```tsx
import { Table, type TableColumn } from '@liulidesign/core/Table';

const columns: TableColumn[] = [
  { field: 'customer', header: 'Customer', width: '2fr' },
  { field: 'due', header: 'Due' },
  { field: 'amount', header: 'Amount', align: 'end', format: money },
];
const bills = [
  { id: 'INV-1042', customer: 'Northwind', dueOn: '2026-11-03', amount: 1280 },
  { id: 'INV-1043', customer: 'Blue Harbor', dueOn: '2026-11-09', amount: 420.5 },
  { id: 'INV-1044', customer: 'Kestrel & Co', dueOn: '2026-10-28', amount: 96 },
  { id: 'INV-1045', customer: 'Lumen Studio', dueOn: '2026-11-20', amount: 3150 },
  { id: 'INV-1046', customer: 'Atlas Freight', dueOn: '2026-11-14', amount: null },
];
const sortableColumns: TableColumn[] = [
  { field: 'customer', header: 'Customer', width: '2fr', isSortable: true },
  { field: 'dueOn', header: 'Due', format: day, isSortable: true },
  { field: 'amount', header: 'Amount', align: 'end', format: value => (value === null ? '—' : money(value)), isSortable: true },
];

/** Headings that order the rows: a press sorts by that column, a second press the other way. A row without an amount stays last. */
export function Sortable() {
  return <Table label="Invoices" columns={sortableColumns} rows={bills} keyField="id" data-testid="sortable" />;
}
```

### The order held by the page

```tsx
import { useLocal } from '@lingxia/view';
import { Table, type TableColumn, type TableSort } from '@liulidesign/core/Table';

const columns: TableColumn[] = [
  { field: 'customer', header: 'Customer', width: '2fr' },
  { field: 'due', header: 'Due' },
  { field: 'amount', header: 'Amount', align: 'end', format: money },
];
const bills = [
  { id: 'INV-1042', customer: 'Northwind', dueOn: '2026-11-03', amount: 1280 },
  { id: 'INV-1043', customer: 'Blue Harbor', dueOn: '2026-11-09', amount: 420.5 },
  { id: 'INV-1044', customer: 'Kestrel & Co', dueOn: '2026-10-28', amount: 96 },
  { id: 'INV-1045', customer: 'Lumen Studio', dueOn: '2026-11-20', amount: 3150 },
  { id: 'INV-1046', customer: 'Atlas Freight', dueOn: '2026-11-14', amount: null },
];
const sortableColumns: TableColumn[] = [
  { field: 'customer', header: 'Customer', width: '2fr', isSortable: true },
  { field: 'dueOn', header: 'Due', format: day, isSortable: true },
  { field: 'amount', header: 'Amount', align: 'end', format: value => (value === null ? '—' : money(value)), isSortable: true },
];

/** The order held by the page, here starting with the latest due date, so it can be kept or sent to a server. */
export function SortControlled() {
  const sort = useLocal<TableSort | null>({ field: 'dueOn', direction: 'descending' });
  return <Table label="Invoices" columns={sortableColumns} rows={bills} keyField="id" sort={sort.value} onSortChange={sort.set} data-testid="sort-controlled" />;
}
```

### Sorting stacked records from a menu

```tsx
import { Table, type TableColumn } from '@liulidesign/core/Table';

const columns: TableColumn[] = [
  { field: 'customer', header: 'Customer', width: '2fr' },
  { field: 'due', header: 'Due' },
  { field: 'amount', header: 'Amount', align: 'end', format: money },
];
const bills = [
  { id: 'INV-1042', customer: 'Northwind', dueOn: '2026-11-03', amount: 1280 },
  { id: 'INV-1043', customer: 'Blue Harbor', dueOn: '2026-11-09', amount: 420.5 },
  { id: 'INV-1044', customer: 'Kestrel & Co', dueOn: '2026-10-28', amount: 96 },
  { id: 'INV-1045', customer: 'Lumen Studio', dueOn: '2026-11-20', amount: 3150 },
  { id: 'INV-1046', customer: 'Atlas Freight', dueOn: '2026-11-14', amount: null },
];
const sortableColumns: TableColumn[] = [
  { field: 'customer', header: 'Customer', width: '2fr', isSortable: true },
  { field: 'dueOn', header: 'Due', format: day, isSortable: true },
  { field: 'amount', header: 'Amount', align: 'end', format: value => (value === null ? '—' : money(value)), isSortable: true },
];

/** On a phone the records stack, and the order is set from one menu above them. */
export function SortStacked() {
  return <Table label="Invoices" columns={sortableColumns} rows={bills} keyField="id" layout="stacked" data-testid="sort-stacked" />;
}
```

### Rows checked for a bulk action

```tsx
import { useLocal } from '@lingxia/view';
import { Badge } from '@liulidesign/core/Badge';
import { Table, type TableColumn, type TableRow } from '@liulidesign/core/Table';

const status = (row: TableRow) => (row.status === 'Paid' ? <Badge label="Paid" tone="success" size="sm" />
  : row.status === 'Overdue' ? <Badge label="Overdue" tone="danger" size="sm" /> : <Badge label={String(row.status)} size="sm" />);
const columns: TableColumn[] = [
  { field: 'customer', header: 'Customer', width: '2fr' },
  { field: 'due', header: 'Due' },
  { field: 'amount', header: 'Amount', align: 'end', format: money },
];
const bills = [
  { id: 'INV-1042', customer: 'Northwind', dueOn: '2026-11-03', amount: 1280 },
  { id: 'INV-1043', customer: 'Blue Harbor', dueOn: '2026-11-09', amount: 420.5 },
  { id: 'INV-1044', customer: 'Kestrel & Co', dueOn: '2026-10-28', amount: 96 },
  { id: 'INV-1045', customer: 'Lumen Studio', dueOn: '2026-11-20', amount: 3150 },
  { id: 'INV-1046', customer: 'Atlas Freight', dueOn: '2026-11-14', amount: null },
];
const sortableColumns: TableColumn[] = [
  { field: 'customer', header: 'Customer', width: '2fr', isSortable: true },
  { field: 'dueOn', header: 'Due', format: day, isSortable: true },
  { field: 'amount', header: 'Amount', align: 'end', format: value => (value === null ? '—' : money(value)), isSortable: true },
];

/** A checkbox on each row and one for all; the rows checked are the page's, here counted above the table. */
export function Selectable() {
  const picked = useLocal<string[]>(['INV-1043']);
  return (
    <view className="self-stretch gap-2">
      <text role="status" className="text-footnote text-muted">{picked.value.length === 0 ? 'None selected' : `${picked.value.length} selected`}</text>
      <Table label="Invoices" columns={[sortableColumns[0], sortableColumns[2]]} rows={bills} keyField="id" checkedRows={picked.value} onCheckedRowsChange={picked.set} data-testid="selectable" />
    </view>
  );
}
```

### A menu of each row's actions

```tsx
import { useLocal } from '@lingxia/view';
import { Badge } from '@liulidesign/core/Badge';
import { Table, type TableColumn, type TableRow } from '@liulidesign/core/Table';

const invoices = [
  { id: 'INV-1042', customer: 'Northwind', due: '3 Nov', amount: 1280, status: 'Paid' },
  { id: 'INV-1043', customer: 'Blue Harbor', due: '9 Nov', amount: 420.5, status: 'Due' },
  { id: 'INV-1044', customer: 'Kestrel & Co', due: '12 Nov', amount: 96, status: 'Overdue' },
  { id: 'INV-1045', customer: 'Lumen Studio', due: '20 Nov', amount: 3150, status: 'Due' },
];
const status = (row: TableRow) => (row.status === 'Paid' ? <Badge label="Paid" tone="success" size="sm" />
  : row.status === 'Overdue' ? <Badge label="Overdue" tone="danger" size="sm" /> : <Badge label={String(row.status)} size="sm" />);
const columns: TableColumn[] = [
  { field: 'customer', header: 'Customer', width: '2fr' },
  { field: 'due', header: 'Due' },
  { field: 'amount', header: 'Amount', align: 'end', format: money },
];

/** Each row's actions in a menu: a button at each row's end; a long press or secondary click opens the same menu. */
export function RowMenu() {
  const said = useLocal('');
  return (
    <view className="gap-2">
      <Table
        label="Invoices"
        columns={columns}
        rows={invoices}
        keyField="id"
        rowMenu={invoice => [
          { label: 'Send reminder', isDisabled: invoice.status === 'Paid', onClick: () => said.set(`Reminded ${invoice.customer}`) },
          { label: 'Download PDF', onClick: () => said.set(`Downloaded ${invoice.id}`) },
          { type: 'divider' },
          { label: 'Void', variant: 'destructive', onClick: () => said.set(`Voided ${invoice.id}`) },
        ]}
        data-testid="row-menu"
      />
      {said.value !== '' && <text role="status" className="text-footnote text-muted">{said.value}</text>}
    </view>
  );
}
```

### Stacked records checked

```tsx
import { useLocal } from '@lingxia/view';
import { Table, type TableColumn } from '@liulidesign/core/Table';

const columns: TableColumn[] = [
  { field: 'customer', header: 'Customer', width: '2fr' },
  { field: 'due', header: 'Due' },
  { field: 'amount', header: 'Amount', align: 'end', format: money },
];
const bills = [
  { id: 'INV-1042', customer: 'Northwind', dueOn: '2026-11-03', amount: 1280 },
  { id: 'INV-1043', customer: 'Blue Harbor', dueOn: '2026-11-09', amount: 420.5 },
  { id: 'INV-1044', customer: 'Kestrel & Co', dueOn: '2026-10-28', amount: 96 },
  { id: 'INV-1045', customer: 'Lumen Studio', dueOn: '2026-11-20', amount: 3150 },
  { id: 'INV-1046', customer: 'Atlas Freight', dueOn: '2026-11-14', amount: null },
];
const sortableColumns: TableColumn[] = [
  { field: 'customer', header: 'Customer', width: '2fr', isSortable: true },
  { field: 'dueOn', header: 'Due', format: day, isSortable: true },
  { field: 'amount', header: 'Amount', align: 'end', format: value => (value === null ? '—' : money(value)), isSortable: true },
];

/** Stacked, the checkbox for all sits beside the sort menu, and each record's at its start. */
export function SelectableStacked() {
  const picked = useLocal<string[]>([]);
  return <Table label="Invoices" columns={sortableColumns} rows={bills} keyField="id" layout="stacked" checkedRows={picked.value} onCheckedRowsChange={picked.set} data-testid="selectable-stacked" />;
}
```

### Rows still loading

```tsx
import { Table, type TableColumn } from '@liulidesign/core/Table';

const invoices = [
  { id: 'INV-1042', customer: 'Northwind', due: '3 Nov', amount: 1280, status: 'Paid' },
  { id: 'INV-1043', customer: 'Blue Harbor', due: '9 Nov', amount: 420.5, status: 'Due' },
  { id: 'INV-1044', customer: 'Kestrel & Co', due: '12 Nov', amount: 96, status: 'Overdue' },
  { id: 'INV-1045', customer: 'Lumen Studio', due: '20 Nov', amount: 3150, status: 'Due' },
];
const columns: TableColumn[] = [
  { field: 'customer', header: 'Customer', width: '2fr' },
  { field: 'due', header: 'Due' },
  { field: 'amount', header: 'Amount', align: 'end', format: money },
];
const sortableColumns: TableColumn[] = [
  { field: 'customer', header: 'Customer', width: '2fr', isSortable: true },
  { field: 'dueOn', header: 'Due', format: day, isSortable: true },
  { field: 'amount', header: 'Amount', align: 'end', format: value => (value === null ? '—' : money(value)), isSortable: true },
];

/** While the rows load: placeholder bars under the headings, the table already its final shape. */
export function Loading() {
  return <Table label="Invoices" columns={sortableColumns} rows={[]} keyField="id" isLoading emptyLabel="No invoices yet" data-testid="loading" />;
}
```

### Stacked records still loading

```tsx
import { useLocal } from '@lingxia/view';
import { Table, type TableColumn } from '@liulidesign/core/Table';

const columns: TableColumn[] = [
  { field: 'customer', header: 'Customer', width: '2fr' },
  { field: 'due', header: 'Due' },
  { field: 'amount', header: 'Amount', align: 'end', format: money },
];
const sortableColumns: TableColumn[] = [
  { field: 'customer', header: 'Customer', width: '2fr', isSortable: true },
  { field: 'dueOn', header: 'Due', format: day, isSortable: true },
  { field: 'amount', header: 'Amount', align: 'end', format: value => (value === null ? '—' : money(value)), isSortable: true },
];

/** Loading stacked records, each checkbox already in its place. */
export function LoadingStacked() {
  const picked = useLocal<string[]>([]);
  return <Table label="Invoices" columns={sortableColumns} rows={[]} keyField="id" layout="stacked" isLoading checkedRows={picked.value} onCheckedRowsChange={picked.set} data-testid="loading-stacked" />;
}
```

### Compact rows under a heading that stays

```tsx
import { Table, type TableColumn } from '@liulidesign/core/Table';

const columns: TableColumn[] = [
  { field: 'customer', header: 'Customer', width: '2fr' },
  { field: 'due', header: 'Due' },
  { field: 'amount', header: 'Amount', align: 'end', format: money },
];
const cities = [
  ['Lagos', 'Nigeria', 15.4], ['Cairo', 'Egypt', 10.0], ['Kinshasa', 'DR Congo', 9.5], ['Johannesburg', 'South Africa', 5.6], ['Nairobi', 'Kenya', 4.4],
  ['Addis Ababa', 'Ethiopia', 3.9], ['Casablanca', 'Morocco', 3.7], ['Accra', 'Ghana', 2.6], ['Dakar', 'Senegal', 1.3], ['Kigali', 'Rwanda', 1.2],
].map(([city, country, people]) => ({ city, country, people }));

/** Compact rows that scroll under a heading that stays. */
export function Scrolling() {
  return (
    <Table
      label="Cities by population"
      columns={[{ field: 'city', header: 'City' }, { field: 'country', header: 'Country' }, { field: 'people', header: 'Millions', align: 'end', width: 72, format: value => Number(value).toFixed(1) }]}
      rows={cities}
      keyField="city"
      density="compact"
      maxHeight={216}
      data-testid="cities"
    />
  );
}
```

### Two thousand rows, built as they come into view

```tsx
import { Table, type TableColumn } from '@liulidesign/core/Table';

const columns: TableColumn[] = [
  { field: 'customer', header: 'Customer', width: '2fr' },
  { field: 'due', header: 'Due' },
  { field: 'amount', header: 'Amount', align: 'end', format: money },
];
const orders = Array.from({ length: 2000 }, (_, index) => ({
  id: `ORD-${String(index + 1).padStart(4, '0')}`,
  customer: ['Kestrel & Co', 'Northwind', 'Blue Harbour', 'Atlas Supply', 'Juniper Ltd'][index % 5],
  total: ((index * 7919) % 50000) / 100 + 12,
}));

/** Two thousand rows under a cap: only the rows near the screen are built, so it scrolls as lightly as ten. */
export function Long() {
  return (
    <Table
      label="Orders"
      columns={[{ field: 'id', header: 'Order', width: 96 }, { field: 'customer', header: 'Customer' }, { field: 'total', header: 'Total', align: 'end', format: value => `$${Number(value).toFixed(2)}` }]}
      rows={orders}
      keyField="id"
      density="compact"
      maxHeight={288}
      data-testid="orders"
    />
  );
}
```

### Rows loaded as the reader reaches the end

```tsx
import { useLocal } from '@lingxia/view';
import { Table, type TableColumn } from '@liulidesign/core/Table';

const columns: TableColumn[] = [
  { field: 'customer', header: 'Customer', width: '2fr' },
  { field: 'due', header: 'Due' },
  { field: 'amount', header: 'Amount', align: 'end', format: money },
];
const activity = Array.from({ length: 90 }, (_, index) => ({
  id: `EV-${String(index + 1).padStart(3, '0')}`,
  event: ['Signed in', 'Exported a report', 'Changed a password', 'Invited a member', 'Paid an invoice'][index % 5],
  person: ['Ana Lima', 'Kai Chen', 'Noor Haddad'][index % 3],
}));

/** A log without a known end: the next 30 rows load as the reader reaches the last, until there are none. */
export function LoadMore() {
  const shown = useLocal(30);
  return (
    <Table
      label="Activity"
      columns={[{ field: 'id', header: 'Event', width: 72 }, { field: 'event', header: 'What' }, { field: 'person', header: 'Who' }]}
      rows={activity.slice(0, shown.value)}
      keyField="id"
      density="compact"
      maxHeight={288}
      hasMore={shown.value < activity.length}
      // An app's loader fetches the next page; here the next thirty are at hand.
      loadMoreAction={async () => shown.set(Math.min(activity.length, shown.value + 30))}
      data-testid="activity"
    />
  );
}
```

### Four columns, stacked where they do not fit

```tsx
import { Table, type TableColumn } from '@liulidesign/core/Table';

const columns: TableColumn[] = [
  { field: 'customer', header: 'Customer', width: '2fr' },
  { field: 'due', header: 'Due' },
  { field: 'amount', header: 'Amount', align: 'end', format: money },
];
const members = [
  { name: 'Alexandra Papadopoulou-Vandersteen', role: 'Engineering manager', joined: '12 Jan 2021', hours: 1642.5 },
  { name: 'Ben Okafor', role: 'Designer', joined: '3 Mar 2023', hours: 918 },
  { name: 'Chloé Martin', role: 'Support', joined: '28 Oct 2024', hours: 86.25 },
];
const memberColumns: TableColumn[] = [
  { field: 'name', header: 'Name', width: '2fr' },
  { field: 'role', header: 'Role', width: '1.5fr' },
  { field: 'joined', header: 'Joined', width: 84 },
  { field: 'hours', header: 'Hours', align: 'end', width: 64, format: value => grouped(value, 1) },
];

/** Four columns do not fit a phone, so each record is stacked: its name and number on one line, the rest under them. */
export function Members() {
  return <Table label="Members" columns={memberColumns} rows={members} keyField="name" data-testid="members" />;
}
```

### The same table held in columns

```tsx
import { Table, type TableColumn } from '@liulidesign/core/Table';

const columns: TableColumn[] = [
  { field: 'customer', header: 'Customer', width: '2fr' },
  { field: 'due', header: 'Due' },
  { field: 'amount', header: 'Amount', align: 'end', format: money },
];
const members = [
  { name: 'Alexandra Papadopoulou-Vandersteen', role: 'Engineering manager', joined: '12 Jan 2021', hours: 1642.5 },
  { name: 'Ben Okafor', role: 'Designer', joined: '3 Mar 2023', hours: 918 },
  { name: 'Chloé Martin', role: 'Support', joined: '28 Oct 2024', hours: 86.25 },
];
const memberColumns: TableColumn[] = [
  { field: 'name', header: 'Name', width: '2fr' },
  { field: 'role', header: 'Role', width: '1.5fr' },
  { field: 'joined', header: 'Joined', width: 84 },
  { field: 'hours', header: 'Hours', align: 'end', width: 64, format: value => grouped(value, 1) },
];

/** The same table held in columns, as a wide screen shows it. */
export function MembersColumns() {
  return <Table label="Members" columns={memberColumns} rows={members} keyField="name" layout="columns" data-testid="members-columns" />;
}
```

### Rows a person puts in order

```tsx
import { useLocal } from '@lingxia/view';
import { reorder } from '@liulidesign/core/reorder';
import { Table, type TableColumn } from '@liulidesign/core/Table';

const columns: TableColumn[] = [
  { field: 'customer', header: 'Customer', width: '2fr' },
  { field: 'due', header: 'Due' },
  { field: 'amount', header: 'Amount', align: 'end', format: money },
];
const members = [
  { name: 'Alexandra Papadopoulou-Vandersteen', role: 'Engineering manager', joined: '12 Jan 2021', hours: 1642.5 },
  { name: 'Ben Okafor', role: 'Designer', joined: '3 Mar 2023', hours: 918 },
  { name: 'Chloé Martin', role: 'Support', joined: '28 Oct 2024', hours: 86.25 },
];
const memberColumns: TableColumn[] = [
  { field: 'name', header: 'Name', width: '2fr' },
  { field: 'role', header: 'Role', width: '1.5fr' },
  { field: 'joined', header: 'Joined', width: 84 },
  { field: 'hours', header: 'Hours', align: 'end', width: 64, format: value => grouped(value, 1) },
];

/** A priority order the reader sets: each row's grip moves it; the page keeps the rows in the new order. */
export function Reorder() {
  const order = useLocal<readonly (typeof members)[number][]>(members);
  return (
    <Table
      label="Escalation order"
      columns={memberColumns.slice(0, 2)}
      rows={order.value}
      keyField="name"
      onReorder={event => order.set(reorder(order.value, event))}
      reorderLabel={index => `Move ${order.value[index]?.name ?? ''}`}
      data-testid="escalation"
    />
  );
}
```

### Seven columns scrolled sideways under a held first column

```tsx
import { useLocal } from '@lingxia/view';
import { Table, type TableColumn } from '@liulidesign/core/Table';

const columns: TableColumn[] = [
  { field: 'customer', header: 'Customer', width: '2fr' },
  { field: 'due', header: 'Due' },
  { field: 'amount', header: 'Amount', align: 'end', format: money },
];
const plans = [
  { plan: 'Starter', price: 0, seats: 3, storage: '5 GB', support: 'Community forum', uptime: '99.5%', history: '30 days' },
  { plan: 'Team', price: 12, seats: 25, storage: '100 GB', support: 'Email, next working day', uptime: '99.9%', history: '1 year' },
  { plan: 'Business', price: 29, seats: 250, storage: '1 TB', support: 'Chat and phone, any hour', uptime: '99.95%', history: 'Unlimited' },
  { plan: 'Enterprise', price: 59, seats: 5000, storage: 'Unlimited', support: 'A named account manager', uptime: '99.99%', history: 'Unlimited' },
];

/** Plans compared across seven columns: on a phone the columns scroll sideways under the plan's name, which stays. */
export function Wide() {
  const picked = useLocal<string[]>([]);
  return (
    <Table
      label="Plans"
      layout="scroll"
      columns={[
        { field: 'plan', header: 'Plan', isSortable: true },
        { field: 'price', header: 'Per seat', align: 'end', isSortable: true, format: value => (value === 0 ? 'Free' : `$${value}`) },
        { field: 'seats', header: 'Seats', align: 'end', format: value => Number(value).toLocaleString('en') },
        { field: 'storage', header: 'Storage' },
        { field: 'support', header: 'Support', width: '2fr' },
        { field: 'uptime', header: 'Uptime', align: 'end' },
        { field: 'history', header: 'History' },
      ]}
      rows={plans}
      keyField="plan"
      checkedRows={picked.value}
      onCheckedRowsChange={picked.set}
      data-testid="plans"
    />
  );
}
```

### Rows that open in place to show their details

```tsx
import { Table, type TableColumn } from '@liulidesign/core/Table';

const invoices = [
  { id: 'INV-1042', customer: 'Northwind', due: '3 Nov', amount: 1280, status: 'Paid' },
  { id: 'INV-1043', customer: 'Blue Harbor', due: '9 Nov', amount: 420.5, status: 'Due' },
  { id: 'INV-1044', customer: 'Kestrel & Co', due: '12 Nov', amount: 96, status: 'Overdue' },
  { id: 'INV-1045', customer: 'Lumen Studio', due: '20 Nov', amount: 3150, status: 'Due' },
];
const columns: TableColumn[] = [
  { field: 'customer', header: 'Customer', width: '2fr' },
  { field: 'due', header: 'Due' },
  { field: 'amount', header: 'Amount', align: 'end', format: money },
];
const lines: Readonly<Record<string, readonly string[]>> = {
  'INV-1042': ['Brand workshop, 2 days', 'Travel'],
  'INV-1043': ['Logo refresh'],
  'INV-1045': ['Website build', 'Hosting, 12 months', 'Training session'],
};

/** A row that opens in place: its disclosure shows the invoice's lines under it. An invoice with no lines has nothing to open. */
export function Expandable() {
  return (
    <Table
      label="Invoices"
      columns={columns}
      rows={invoices}
      keyField="id"
      renderRowDetail={invoice => {
        const items = lines[String(invoice.id)];
        return items ? <view className="gap-1">{items.map(item => <text key={item} className="text-footnote text-muted">{item}</text>)}</view> : null;
      }}
      data-testid="expandable"
    />
  );
}
```

### Rows with their own rows, a level in

```tsx
import { Table, type TableColumn } from '@liulidesign/core/Table';

const grouped = (value: unknown, decimals: number) => Number(value).toFixed(decimals).replace(/\B(?=(\d{3})+(?!\d))/g, ',');
const columns: TableColumn[] = [
  { field: 'customer', header: 'Customer', width: '2fr' },
  { field: 'due', header: 'Due' },
  { field: 'amount', header: 'Amount', align: 'end', format: money },
];
const orders = Array.from({ length: 2000 }, (_, index) => ({
  id: `ORD-${String(index + 1).padStart(4, '0')}`,
  customer: ['Kestrel & Co', 'Northwind', 'Blue Harbour', 'Atlas Supply', 'Juniper Ltd'][index % 5],
  total: ((index * 7919) % 50000) / 100 + 12,
}));
const spend: readonly Spend[] = [
  { name: 'Engineering', owner: 'Ana Lima', spend: 48200, teams: [
    { name: 'Platform', owner: 'Kai Chen', spend: 30100, teams: [{ name: 'Build tools', owner: 'Ravi Patel', spend: 9100 }, { name: 'Runtime', owner: 'Kai Chen', spend: 21000 }] },
    { name: 'Apps', owner: 'Noor Haddad', spend: 18100 },
  ] },
  { name: 'Design', owner: 'Ben Okafor', spend: 12400, teams: [{ name: 'Brand', owner: 'Chloé Martin', spend: 5200 }, { name: 'Product design', owner: 'Ben Okafor', spend: 7200 }] },
  { name: 'Support', owner: 'Sam Ito', spend: 6300 },
];

/** Things inside things: each department's teams under it, a level in. Sorting orders each level on its own. */
export function Tree() {
  return (
    <Table
      label="Spend by team"
      columns={[
        { field: 'name', header: 'Team', width: '2fr', isSortable: true },
        { field: 'owner', header: 'Owner' },
        { field: 'spend', header: 'Spend', align: 'end', isSortable: true, format: value => `$${grouped(value, 0)}` },
      ]}
      rows={spend}
      keyField="name"
      rowChildren={team => team.teams}
      data-testid="tree"
    />
  );
}
```

### Rows whose own rows load as they open

```tsx
import { useLocal, useRef, useTimer } from '@lingxia/view';
import { Table, type TableColumn } from '@liulidesign/core/Table';

const grouped = (value: unknown, decimals: number) => Number(value).toFixed(decimals).replace(/\B(?=(\d{3})+(?!\d))/g, ',');
const columns: TableColumn[] = [
  { field: 'customer', header: 'Customer', width: '2fr' },
  { field: 'due', header: 'Due' },
  { field: 'amount', header: 'Amount', align: 'end', format: money },
];
const spend: readonly Spend[] = [
  { name: 'Engineering', owner: 'Ana Lima', spend: 48200, teams: [
    { name: 'Platform', owner: 'Kai Chen', spend: 30100, teams: [{ name: 'Build tools', owner: 'Ravi Patel', spend: 9100 }, { name: 'Runtime', owner: 'Kai Chen', spend: 21000 }] },
    { name: 'Apps', owner: 'Noor Haddad', spend: 18100 },
  ] },
  { name: 'Design', owner: 'Ben Okafor', spend: 12400, teams: [{ name: 'Brand', owner: 'Chloé Martin', spend: 5200 }, { name: 'Product design', owner: 'Ben Okafor', spend: 7200 }] },
  { name: 'Support', owner: 'Sam Ito', spend: 6300 },
];
const unitOf = ({ teams, ...team }: Spend): Unit => ({ ...team, hasTeams: teams !== undefined });
const teamsOf = (name: string, list: readonly Spend[] = spend): readonly Spend[] | undefined =>
  list.reduce<readonly Spend[] | undefined>((found, team) => found ?? (team.name === name ? team.teams : teamsOf(name, team.teams ?? [])), undefined);

/** A tree that fetches a branch's rows as it opens; a loading line stands in until they arrive. Design fails once, to show the retry. */
export function LazyTree() {
  const loaded = useLocal<Readonly<Record<string, readonly Unit[]>>>({});
  // The app keeps a failure as text; rowChildren turns it into the line with a retry.
  const errors = useLocal<Readonly<Record<string, string>>>({});
  const waiting = useRef<string[]>([]);
  const hasFailed = useRef(false);
  const wait = useTimer();
  // Stands in for a request: the rows of every branch asked for arrive together.
  const fetchTeams = (name: string) => {
    waiting.current.push(name);
    wait.after(800, () => {
      const failing: string[] = hasFailed.current ? [] : waiting.current.filter(each => each === 'Design');
      if (failing.length > 0) hasFailed.current = true;
      const arrived = Object.fromEntries(waiting.current.filter(each => !failing.includes(each)).map(each => [each, (teamsOf(each) ?? []).map(unitOf)]));
      waiting.current = [];
      loaded.set({ ...loaded.value, ...arrived });
      errors.set({ ...errors.value, ...Object.fromEntries(failing.map(each => [each, 'Could not reach the server'])) });
    });
  };
  return (
    <Table
      label="Spend by team"
      columns={[
        { field: 'name', header: 'Team', width: '2fr' },
        { field: 'owner', header: 'Owner' },
        { field: 'spend', header: 'Spend', align: 'end', format: value => `$${grouped(value, 0)}` },
      ]}
      rows={spend.map(unitOf)}
      keyField="name"
      rowChildren={team => {
        if (!team.hasTeams) return undefined;
        const error = errors.value[team.name];
        // Clearing the error brings the loading line back, which asks for the rows again.
        return error
          ? { error, onRetry: () => errors.set(Object.fromEntries(Object.entries(errors.value).filter(([name]) => name !== team.name))) }
          : loaded.value[team.name] ?? 'loading';
      }}
      onRowChildrenNeeded={team => fetchTeams(team.name)}
      data-testid="lazy-tree"
    />
  );
}
```

### Rows under group headings

```tsx
import { Badge } from '@liulidesign/core/Badge';
import { Table, type TableColumn, type TableRow } from '@liulidesign/core/Table';

const invoices = [
  { id: 'INV-1042', customer: 'Northwind', due: '3 Nov', amount: 1280, status: 'Paid' },
  { id: 'INV-1043', customer: 'Blue Harbor', due: '9 Nov', amount: 420.5, status: 'Due' },
  { id: 'INV-1044', customer: 'Kestrel & Co', due: '12 Nov', amount: 96, status: 'Overdue' },
  { id: 'INV-1045', customer: 'Lumen Studio', due: '20 Nov', amount: 3150, status: 'Due' },
];
const grouped = (value: unknown, decimals: number) => Number(value).toFixed(decimals).replace(/\B(?=(\d{3})+(?!\d))/g, ',');
const status = (row: TableRow) => (row.status === 'Paid' ? <Badge label="Paid" tone="success" size="sm" />
  : row.status === 'Overdue' ? <Badge label="Overdue" tone="danger" size="sm" /> : <Badge label={String(row.status)} size="sm" />);
const columns: TableColumn[] = [
  { field: 'customer', header: 'Customer', width: '2fr' },
  { field: 'due', header: 'Due' },
  { field: 'amount', header: 'Amount', align: 'end', format: money },
];
const bills = [
  { id: 'INV-1042', customer: 'Northwind', dueOn: '2026-11-03', amount: 1280 },
  { id: 'INV-1043', customer: 'Blue Harbor', dueOn: '2026-11-09', amount: 420.5 },
  { id: 'INV-1044', customer: 'Kestrel & Co', dueOn: '2026-10-28', amount: 96 },
  { id: 'INV-1045', customer: 'Lumen Studio', dueOn: '2026-11-20', amount: 3150 },
  { id: 'INV-1046', customer: 'Atlas Freight', dueOn: '2026-11-14', amount: null },
];
const sortableColumns: TableColumn[] = [
  { field: 'customer', header: 'Customer', width: '2fr', isSortable: true },
  { field: 'dueOn', header: 'Due', format: day, isSortable: true },
  { field: 'amount', header: 'Amount', align: 'end', format: value => (value === null ? '—' : money(value)), isSortable: true },
];
const orders = Array.from({ length: 2000 }, (_, index) => ({
  id: `ORD-${String(index + 1).padStart(4, '0')}`,
  customer: ['Kestrel & Co', 'Northwind', 'Blue Harbour', 'Atlas Supply', 'Juniper Ltd'][index % 5],
  total: ((index * 7919) % 50000) / 100 + 12,
}));

/** The invoices under a heading for each status; sorting orders the rows inside each group. */
export function Grouped() {
  return <Table label="Invoices" columns={sortableColumns} rows={bills.map((bill, at) => ({ ...bill, status: invoices[at]?.status ?? 'Draft' }))} keyField="id" groupBy={bill => String(bill.status)} data-testid="grouped" />;
}
```

### Columns the reader shows or hides

```tsx
import { useLocal } from '@lingxia/view';
import { Table, type TableColumn, type TableField } from '@liulidesign/core/Table';

const columns: TableColumn[] = [
  { field: 'customer', header: 'Customer', width: '2fr' },
  { field: 'due', header: 'Due' },
  { field: 'amount', header: 'Amount', align: 'end', format: money },
];
const plans = [
  { plan: 'Starter', price: 0, seats: 3, storage: '5 GB', support: 'Community forum', uptime: '99.5%', history: '30 days' },
  { plan: 'Team', price: 12, seats: 25, storage: '100 GB', support: 'Email, next working day', uptime: '99.9%', history: '1 year' },
  { plan: 'Business', price: 29, seats: 250, storage: '1 TB', support: 'Chat and phone, any hour', uptime: '99.95%', history: 'Unlimited' },
  { plan: 'Enterprise', price: 59, seats: 5000, storage: 'Unlimited', support: 'A named account manager', uptime: '99.99%', history: 'Unlimited' },
];

/** The reader picks which columns to compare: the Columns menu over the headings shows or hides those that can go. */
export function ColumnVisibility() {
  const hidden = useLocal<TableField<(typeof plans)[number]>[]>(['history']);
  return (
    <Table
      label="Plans"
      layout="columns"
      columns={[
        { field: 'plan', header: 'Plan' },
        { field: 'price', header: 'Per seat', align: 'end', isHideable: true, format: value => (value === 0 ? 'Free' : `$${value}`) },
        { field: 'storage', header: 'Storage', isHideable: true },
        { field: 'uptime', header: 'Uptime', align: 'end', isHideable: true },
        { field: 'history', header: 'History', isHideable: true },
      ]}
      rows={plans}
      keyField="plan"
      hiddenColumns={hidden.value}
      onHiddenColumnsChange={hidden.set}
      data-testid="column-visibility"
    />
  );
}
```

### Actions on the checked rows

```tsx
import { useLocal } from '@lingxia/view';
import { Table, type TableColumn } from '@liulidesign/core/Table';

const invoices = [
  { id: 'INV-1042', customer: 'Northwind', due: '3 Nov', amount: 1280, status: 'Paid' },
  { id: 'INV-1043', customer: 'Blue Harbor', due: '9 Nov', amount: 420.5, status: 'Due' },
  { id: 'INV-1044', customer: 'Kestrel & Co', due: '12 Nov', amount: 96, status: 'Overdue' },
  { id: 'INV-1045', customer: 'Lumen Studio', due: '20 Nov', amount: 3150, status: 'Due' },
];
const columns: TableColumn[] = [
  { field: 'customer', header: 'Customer', width: '2fr' },
  { field: 'due', header: 'Due' },
  { field: 'amount', header: 'Amount', align: 'end', format: money },
];
const bills = [
  { id: 'INV-1042', customer: 'Northwind', dueOn: '2026-11-03', amount: 1280 },
  { id: 'INV-1043', customer: 'Blue Harbor', dueOn: '2026-11-09', amount: 420.5 },
  { id: 'INV-1044', customer: 'Kestrel & Co', dueOn: '2026-10-28', amount: 96 },
  { id: 'INV-1045', customer: 'Lumen Studio', dueOn: '2026-11-20', amount: 3150 },
  { id: 'INV-1046', customer: 'Atlas Freight', dueOn: '2026-11-14', amount: null },
];
const sortableColumns: TableColumn[] = [
  { field: 'customer', header: 'Customer', width: '2fr', isSortable: true },
  { field: 'dueOn', header: 'Due', format: day, isSortable: true },
  { field: 'amount', header: 'Amount', align: 'end', format: value => (value === null ? '—' : money(value)), isSortable: true },
];

/** Check rows, then act on them all: a bar over the headings counts them and holds the actions. */
export function BulkActions() {
  const shown = useLocal<readonly (typeof bills)[number][]>(bills);
  const picked = useLocal<string[]>([]);
  const said = useLocal('');
  const discard = (keys: readonly string[]) => { shown.set(shown.value.filter(bill => !keys.includes(bill.id))); picked.set([]); };
  return (
    <view className="self-stretch gap-2">
      <Table
        label="Invoices"
        columns={[sortableColumns[0], sortableColumns[2]]}
        rows={shown.value}
        keyField="id"
        checkedRows={picked.value}
        onCheckedRowsChange={picked.set}
        bulkActions={[
          { label: 'Send reminders', icon: 'mail', onClick: keys => said.set(`Reminded ${keys.length}`) },
          { label: 'Delete', icon: 'delete', variant: 'destructive', onClick: discard },
        ]}
        emptyLabel="No invoices"
        data-testid="bulk"
      />
      {said.value !== '' && <text className="text-footnote text-muted">{said.value}</text>}
    </view>
  );
}
```

### Columns widened by dragging their edge

```tsx
import { useLocal } from '@lingxia/view';
import { Table, type TableColumn } from '@liulidesign/core/Table';

const columns: TableColumn[] = [
  { field: 'customer', header: 'Customer', width: '2fr' },
  { field: 'due', header: 'Due' },
  { field: 'amount', header: 'Amount', align: 'end', format: money },
];
const members = [
  { name: 'Alexandra Papadopoulou-Vandersteen', role: 'Engineering manager', joined: '12 Jan 2021', hours: 1642.5 },
  { name: 'Ben Okafor', role: 'Designer', joined: '3 Mar 2023', hours: 918 },
  { name: 'Chloé Martin', role: 'Support', joined: '28 Oct 2024', hours: 86.25 },
];

/** Headings whose end edge a drag, or the arrow keys, moves: the reader widens the column they read. */
export function Resizable() {
  const kept = useLocal('');
  return (
    <view className="self-stretch gap-2">
      <Table
        label="Members"
        layout="columns"
        columns={[
          { field: 'name', header: 'Name', isResizable: true },
          { field: 'role', header: 'Role', isResizable: true },
          { field: 'joined', header: 'Joined', width: 112, isResizable: true },
        ]}
        rows={members}
        keyField="name"
        onColumnWidthChange={({ field, width }) => kept.set(`${field}: ${width} pt`)}
        data-testid="resizable"
      />
      {kept.value !== '' && <text className="text-footnote text-muted">{kept.value}</text>}
    </view>
  );
}
```

## Props

| Prop | Type | Default | Description |
| --- | --- | --- | --- |
| `bind` | `Local<string \| null>` |  | A View-local cell the control reads and writes; use it or `value` with `onChange`. |
| `value` | `string \| null` |  | The row drawn and read as selected. |
| `onChange` | `((key: string) => void)` |  | Makes each row one button; runs with its key. |
| `loadMoreAction` | `((event: LoadMoreEvent) => Promise<unknown>)` |  | Loads the next rows; a row at the end says it is loading, or that it failed with a retry. A rejection, or a resolved `{ ok: false, error }` as `useAction`'s `run` gives, is a failure; `E_ABORT` is not. |
| `hasMore` | `boolean` | `false` | There are rows still to load, as Pagination's. |
| `maxHeight` | `number` |  | Caps the rows' height in points, so the end can be reached by scrolling: the rows scroll under a heading that stays. Caps the rows' height in points: the rows scroll under a heading that stays. |
| `renderRowDetail` | `((row: Row) => Child)` |  | A row's details, drawn under it while it is expanded; a disclosure at the row's start shows and hides them. A row given `null` has none. |
| `rowChildren` | `((row: Row) => TableRowChildren<Row>)` |  | A row's own rows: a row given any value but `undefined` is a branch with a disclosure at its start, its rows under it while expanded, set in a level; `[]` is a branch with none. `'loading'` stands for rows on their way and an `{ error, onRetry }` for rows that failed: open, a line under the row says so. Sorting orders each level. Not with `onReorder`. |
| `onRowChildrenNeeded` | `((row: Row) => void)` |  | Runs once each time an open row's loading line appears, to fetch its rows. |
| `label` (required) | `string` |  | The table's accessible name: "Invoices". |
| `columns` (required) | `readonly TableColumn<Row>[]` |  |  |
| `rows` (required) | `readonly Row[]` |  |  |
| `keyField` (required) | `TableField<Row>` |  | The field that identifies a row across updates: in `value`, `onChange`, `checkedRows` and `openRows`. Its values must differ between rows. |
| `layout` | `TableLayout` | `'auto'` |  |
| `density` | `Density` |  | `compact` is for long tables read with a mouse: rows 36 px tall. By default the screen's density. |
| `emptyLabel` | `string` |  | Shown in place of the rows when there are none: "No invoices yet". |
| `emptyHint` | `string` |  | A second, quieter line under `emptyLabel`: what to do next. |
| `error` | `string` |  | Why the rows could not be shown; drawn in their place with an error mark, and announced. |
| `onRetry` | `(() => void)` |  | With `error`: tries again. |
| `retryLabel` | `string` |  | The words on the retry button. Defaults to "Try again" in the page's language. |
| `isLoading` | `boolean` | `false` | Draws placeholder rows under the headings, in place of `rows`, while they load. |
| `sort` | `NoInfer<TableSort<Row>> \| null` |  | The order the rows are shown in, `null` for `rows` as given; the table sorts `rows` by it unless `isPresorted`. Leave it out to let the headings own it, starting from `defaultSort`. |
| `defaultSort` | `NoInfer<TableSort<Row>> \| null` | `null` | The order the headings start from while they own it. |
| `onSortChange` | `((sort: NoInfer<TableSort<Row>> \| null) => void)` |  | Runs when a heading asks for another order: ascending, descending, then `null`, as given. |
| `isPresorted` | `boolean` | `false` | `rows` arrive already in `sort`'s order (a server sorted them): the headings show the order and the table keeps the rows as given. |
| `checkedRows` | `readonly string[]` | `[]` | The rows checked, by key. |
| `onCheckedRowsChange` | `((keys: readonly string[]) => void)` |  | Puts a checkbox at each row's start and one for all shown rows above them; runs with the keys checked: keys of rows not shown (another page) kept first, then the shown rows' in order. A row can still open its record with `onChange` or `bind`. |
| `rowMenu` | `((row: Row) => readonly MenuEntry[])` |  | A row's actions, from a button at each row's end; a long press or secondary click on the row opens the same menu. A row given no entries has none. |
| `onReorder` | `((event: ReorderEvent) => void)` |  | Makes the rows reorderable by a grip at each row's end: a long press or a drag moves a row, and arrows on the grip move it a place. `from` and `to` are places in `rows`; apply the move and pass the rows in the new order. Only while nothing sorts the rows; with `maxHeight` a dragged row scrolls the rows on. |
| `reorderLabel` | `((index: number) => string)` |  | Names each row's grip for assistive input. Defaults to "Reorder item 2" in the page's language. |
| `openRows` | `readonly string[]` |  | The rows open, by key: their details or their own rows show. Leave it out to let the disclosures own it. |
| `defaultOpenRows` | `readonly string[]` | `[]` | The rows open at first, when `openRows` is not given. |
| `onOpenRowsChange` | `((keys: readonly string[]) => void)` |  | Runs with the keys open, in the rows' order, when a disclosure is pressed. |
| `groupBy` | `((row: Row) => string)` |  | Puts the rows under group headings: the group a row is in, by its name. Groups keep the order of their first row in `rows`; a sort orders the rows inside each. Not with `onReorder`. |
| `hiddenColumns` | `readonly NoInfer<TableField<Row>>[]` |  | The fields of the columns not shown. Leave it out to let the Columns menu own it, starting with every column shown. |
| `onHiddenColumnsChange` | `((fields: readonly NoInfer<TableField<Row>>[]) => void)` |  | Runs with the hidden fields, in the columns' order, when the Columns menu shows or hides one. |
| `bulkActions` | `readonly TableBulkAction[]` |  | With `onCheckedRowsChange`: what to do with the checked rows, in a bar over the headings that says how many there are, while any are. |
| `onColumnWidthChange` | `((change: { field: string; width: number; }) => void)` |  | Runs with a resizable column's width in points when a drag or an arrow key on its edge ends: to keep it for the next visit. |
| `className` | `string` |  |  |
| `data-testid` | `string` |  | On the table; a row is `<id>-<key>`. |

- `bind` | `value` + `onChange`: props from one side only.
- `renderRowDetail` | `rowChildren` + `onRowChildrenNeeded`: props from one side only.

## TableColumn props

| Prop | Type | Default | Description |
| --- | --- | --- | --- |
| `field` (required) | `TableField<Row>` |  | The row field this column shows. |
| `header` (required) | `string` |  | The column's heading, and what each of its cells is read with: "Amount". |
| `align` | `TableAlign` | `'start'` | `end` for numbers, so their digits line up. |
| `width` | `number \| `${number}fr`` | `'1fr'` | The column's width in points, or its share of what is left: `'2fr'`. |
| `minWidth` | `number` |  | With `layout="scroll"`, the narrowest an `fr` column gets before the table scrolls; by default its text's, or its widest figure. Set it for a column drawn by `renderCell`. |
| `format` | `((value: TableValue, row: Row) => string)` |  | Turns the field's value into the text shown and read. By default the value as written. |
| `renderCell` | `((row: Row) => Child)` |  | Draws the cell in place of its text: a Badge, an Avatar. The text is still what is read. |
| `isSortable` | `boolean` | `false` | Its heading orders the rows by it, ascending, then descending on a second press. |
| `compare` | `((a: Row, b: Row) => number)` |  | Orders two rows for this column, ascending; by default numbers by value and text as the reader's language sorts it, numbers inside text by value, with empty values last either way. |
| `summary` | `((rows: readonly Row[]) => string)` |  | A line for the whole column under its heading, staying with it: a total, an average. Runs with every row. |
| `isHideable` | `boolean` | `false` | Listed in the Columns menu over the headings, which shows or hides it. |
| `isResizable` | `boolean` | `false` | Its heading's end edge is dragged, or stepped with the arrow keys, to widen or narrow it; a share becomes points. Not stacked. |

## TableBulkAction props

| Prop | Type | Default | Description |
| --- | --- | --- | --- |
| `label` (required) | `string` |  | The button's words and name: "Archive". |
| `icon` | `IconRef` |  |  |
| `variant` | `"default" \| "destructive"` | `'default'` | `destructive` for an action that loses data. |
| `onClick` (required) | `(keys: readonly string[]) => void` |  | Runs with the keys checked, in the rows' order. |
| `isDisabled` | `boolean` | `false` |  |

## Anatomy

| Part | Element | Required | Description |
| --- | --- | --- | --- |
| root | `<view>` | yes | The bordered table, a grid named by `label`. |
| header | `<view>` | yes | The row of headings; it sticks to the top of the page's scroll, or stays above the rows `maxHeight` scrolls. |
| summary | `<view>` | no | With a column `summary`: a line under the headings that stays with them, each read with its heading; stacked, a line of pairs. |
| toolbar | `<view>` | no | Over the headings: with `bulkActions`, while rows are checked, a toolbar with their count, the actions and a button that clears them; with an `isHideable` column, the Columns menu at the end. |
| disclosure | `<button>` | no | With `renderRowDetail` or `rowChildren`: a button at the row's start, before its checkbox, whose chevron turns as the row expands. A row with nothing to show keeps its room. |
| detail | `<view>` | no | An expanded row's details, under it and inside the same divider, set in to where its fields start. |
| group | `<view>` | no | With `groupBy`: a group's heading row, its name and how many rows it holds, on a quiet band. |
| resize | `<view>` | no | An `isResizable` heading's end edge, over the gap to the next column; it lights under a pointer and takes the accent while dragged. |
| grip | `<view>` | no | With `onReorder`: the room of the grip at each row's end, kept under the headings; the grip moves its row. |
| more | `<view>` | no | With `rowMenu`: a button at each row's end that opens its actions, and its room under the headings; a long press or secondary click opens the same menu. |
| heading | `<text>` | yes | One column's heading, in muted footnote type; it wraps when its column is narrower. |
| body | `<view>` | no | The rows, divided by hairlines; a scroll when `maxHeight` is set. |
| row | `<view>` | no | One record: a grid of the same tracks as the headings. A `button` with `onChange`. |
| cell | `<view>` | no | One field of one record; it wraps rather than truncating, except numbers. |
| empty | `<view>` | no | `emptyLabel`, and `emptyHint` under it, in place of the rows. |
| moreRow | `<view>` | no | With `loadMoreAction`: the row after the last while more load, a spinner and words, or what failed and a retry. |
| failed | `<view>` | no | `error` with an error mark, announced, and a retry button with `onRetry`, in place of the rows. |
| block | `<view>` | no | Stacked: one record, in place of a row of cells. |
| lead | `<view>` | no | Stacked: the first column's value in medium weight and, at the end edge, the last number column's, so numbers still line up down the table. |
| pairs | `<view>` | no | Stacked: the other fields, each a heading and its value in footnote type, wrapping by whole pairs. |

## What an app may override

- `className`: classes merged after the recipe's, so they win.
- The recipe, `tableRecipe` from `@liulidesign/core/Table/recipe`: the classes of each part, to style an element of your own to match. The component does not read a changed copy.
- Scale tokens it reads, set in the app's stylesheet under `@theme`: `--spacing-control-sm`, `--spacing-control-md`, `--text-footnote`, `--text-body`, `--radius-control`, `--radius-container`, `--radius-checkbox`.
- Colour roles it paints with, set by the theme pack: `accent`, `accent-soft`, `danger`, `focus`, `line`, `line-strong`, `surface`, `surface-overlay`, `surface-sunken`, `text`, `text-faint`, `text-muted`.

## Accessibility

- Pattern: none.
- Name: label.
- Description: none.
- States: selected (from value, on a pressable row); expanded (from openRows, on a row's disclosure).
- Tab: With `onChange`: moves through the rows.
- Enter or Space: With `onChange`: opens the row.
- Arrow Up or Down, Home, End: On a row's grip, with `onReorder`: moves the row a place, or to the first or last.
- Enter or Space: On a row's disclosure: shows or hides its details or its own rows.
- Arrow Left or Right: On a resizable heading's edge: narrows or widens the column by 16 points.
- Press target: sm 36 px, md 44 px.
- The table is a grid named by `label`. Each cell is read with its column's heading, "Amount: $420.50", so the row of headings is not read on its own.
- With `onChange` a row is one button read as all its cells in order, and reports selected when its key is `value`.
- With `onReorder` each row ends in a grip read as a button named by `reorderLabel`; a reader moves the row with its move actions, a keyboard with the arrows, Home and End on the grip, and each move is announced with the row's new place. With `rowMenu` a long press opens the menu, so on touch the grip moves the row.
- A cell drawn by `renderCell` is still read as its text, so a badge's meaning must be in the field's value or `format`.
- Stacked or in columns, a record is read the same way: each field with its heading. Stacked, the heading row is not drawn, since every field is beside its own heading or leads the record.
- `auto` stacks when a text column would be narrower than 11 characters, or than its longest value where that is shorter, or a number column narrower than its widest value. Characters and numbers are measured at the reader's text size, so larger text stacks sooner.
- A comfortable row is at least 44 px tall; a `compact` row is 36 px, for tables read with a mouse.
- The hairlines between rows are decoration with no contrast minimum.
- A disclosure is named for its row, "Details for Northwind" or "Rows under Engineering", and read expanded or collapsed. A tree row is read at its level; its first field is set in 20 points a level, while its disclosure stays in the lead cell, since a pressable row cannot hold a button.
- A group heading is a row header read with its count, "Due, 2 rows". The count in the bar over the headings is a status, so checking a row is announced.
- A resizable heading's edge is a keyboard stop read with its width in points; a screen reader adjusts it as it would a slider.

| Contrast | Pair | Minimum | Light | Dark |
| --- | --- | --- | --- | --- |
| cell text | `text` on `surface` | 4.5:1 | 16.26:1 | 13.87:1 |
| headings and the empty line | `text-muted` on `surface` | 4.5:1 | 5.89:1 | 6.64:1 |
| cell text, selected row | `text` on `accent-soft` | 4.5:1 | 14.25:1 | 11.26:1 |

Ratios are computed from @lingxia/view/theme and rounded down.

## Guidance

- Do: For a dense screen set `density`, or wrap the screen in a DensityProvider with `compact`.
- Do: Show the few columns a person compares; put the rest on the page a row opens.
- Do: Align numbers to the end edge and format them alike, with the same number of decimals.
- Do: Give a narrow, fixed-content column (a date, a count) a width in points and let the text columns share the rest.
- Do: Put the field that names the record first and its most compared number last: stacked, those two share the first line.
- Do: Leave `layout` on `auto`: a table whose text columns fit stays in columns on a phone, and one whose do not stacks.
- Do: For a table compared across many columns, set `layout` to `scroll`: the first column stays while the others scroll sideways. Give a column drawn by `renderCell` a `minWidth`.
- Do: At large text, leave `layout` on `auto`: the table stacks before a word breaks or a number is cut; `columns` holds and breaks words instead.
- Do: Keep a row's details short, a few lines that belong to it; open a page or a Dialog for a whole record.
- Do: Mark as `isHideable` only the columns a reader may not need; leave the one that names the record always shown.
- Do: Keep the widths people drag to with `onColumnWidthChange` and pass them back as each column's `width` on the next visit.
- Don't: Use a table for layout, or for a list whose rows have one field; that is an ItemList.
- Don't: Pass thousands of rows; page them, or filter first.
- Don't: Give both `renderRowDetail` and `rowChildren`; a row opens one way. Use `rowChildren` for a hierarchy and `groupBy` for a flat list sorted into kinds.
- Don't: Leave a table uncapped under a sticky bar of the page's own: its headings stick to the top of the scroll, behind the bar. Set `maxHeight` there.

## Not yet

| Missing | Needs | Meanwhile |
| --- | --- | --- |
| Columns as wide as their content. | text measurement before layout | A width in points or a share of the table; rows are separate grids, so a track sized by content would not line up. |
| A pressable row's hover tint and focus ring across its held first column. | a hover state taken from the row, or an opaque tint role | With `layout="scroll"` the held cell keeps the row's resting background. |
| Headings of columns that do not sort read as headers by a screen reader. | a column header role on a heading that is not a button | A sortable heading is a column header with `aria-sort`; each cell is named with its heading. |

Related: Item, Card, Badge.
