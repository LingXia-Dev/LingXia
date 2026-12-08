import { useLocal, useRef, useTimer } from '@lingxia/view';
import { reorder } from '../reorder';
import { Badge } from '../Badge/Badge';
import { Table, type TableColumn, type TableField, type TableRow, type TableProps, type TableSort } from './Table';

const invoices = [
  { id: 'INV-1042', customer: 'Northwind', due: '3 Nov', amount: 1280, status: 'Paid' },
  { id: 'INV-1043', customer: 'Blue Harbor', due: '9 Nov', amount: 420.5, status: 'Due' },
  { id: 'INV-1044', customer: 'Kestrel & Co', due: '12 Nov', amount: 96, status: 'Overdue' },
  { id: 'INV-1045', customer: 'Lumen Studio', due: '20 Nov', amount: 3150, status: 'Due' },
];
const grouped = (value: unknown, decimals: number) => Number(value).toFixed(decimals).replace(/\B(?=(\d{3})+(?!\d))/g, ',');
const money = (value: unknown) => `$${grouped(value, 2)}`;
const status = (row: TableRow) => (row.status === 'Paid' ? <Badge label="Paid" tone="success" size="sm" />
  : row.status === 'Overdue' ? <Badge label="Overdue" tone="danger" size="sm" /> : <Badge label={String(row.status)} size="sm" />);

const columns: TableColumn[] = [
  { field: 'customer', header: 'Customer', width: '2fr' },
  { field: 'due', header: 'Due' },
  { field: 'amount', header: 'Amount', align: 'end', format: money },
];

/** Records in rows, with the number column at the end edge so its digits line up. */
export function Invoices() {
  return <Table label="Invoices" columns={columns} rows={invoices} keyField="id" data-testid="invoices" />;
}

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

/** The same table held in columns, as a wide screen shows it. */
export function MembersColumns() {
  return <Table label="Members" columns={memberColumns} rows={members} keyField="name" layout="columns" data-testid="members-columns" />;
}

const cities = [
  ['Lagos', 'Nigeria', 15.4], ['Cairo', 'Egypt', 10.0], ['Kinshasa', 'DR Congo', 9.5], ['Johannesburg', 'South Africa', 5.6], ['Nairobi', 'Kenya', 4.4],
  ['Addis Ababa', 'Ethiopia', 3.9], ['Casablanca', 'Morocco', 3.7], ['Accra', 'Ghana', 2.6], ['Dakar', 'Senegal', 1.3], ['Kigali', 'Rwanda', 1.2],
].map(([city, country, people]) => ({ city, country, people }));

const months = ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec'];
const day = (value: unknown) => { const [, m, d] = String(value).split('-').map(Number); return `${d} ${months[m - 1]}`; };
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

/** Headings that order the rows: a press sorts by that column, a second press the other way. A row without an amount stays last. */
export function Sortable() {
  return <Table label="Invoices" columns={sortableColumns} rows={bills} keyField="id" data-testid="sortable" />;
}

/** The order held by the page, here starting with the latest due date, so it can be kept or sent to a server. */
export function SortControlled() {
  const sort = useLocal<TableSort | null>({ field: 'dueOn', direction: 'descending' });
  return <Table label="Invoices" columns={sortableColumns} rows={bills} keyField="id" sort={sort.value} onSortChange={sort.set} data-testid="sort-controlled" />;
}

/** On a phone the records stack, and the order is set from one menu above them. */
export function SortStacked() {
  return <Table label="Invoices" columns={sortableColumns} rows={bills} keyField="id" layout="stacked" data-testid="sort-stacked" />;
}

/** While the rows load: placeholder bars under the headings, the table already its final shape. */
export function Loading() {
  return <Table label="Invoices" columns={sortableColumns} rows={[]} keyField="id" isLoading emptyLabel="No invoices yet" data-testid="loading" />;
}

/** Loading stacked records, each checkbox already in its place. */
export function LoadingStacked() {
  const picked = useLocal<string[]>([]);
  return <Table label="Invoices" columns={sortableColumns} rows={[]} keyField="id" layout="stacked" isLoading checkedRows={picked.value} onCheckedRowsChange={picked.set} data-testid="loading-stacked" />;
}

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

/** Stacked, the checkbox for all sits beside the sort menu, and each record's at its start. */
export function SelectableStacked() {
  const picked = useLocal<string[]>([]);
  return <Table label="Invoices" columns={sortableColumns} rows={bills} keyField="id" layout="stacked" checkedRows={picked.value} onCheckedRowsChange={picked.set} data-testid="selectable-stacked" />;
}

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

interface Spend { name: string; owner: string; spend: number; teams?: readonly Spend[] }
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

interface Unit { name: string; owner: string; spend: number; hasTeams: boolean }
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

/** The invoices under a heading for each status; sorting orders the rows inside each group. */
export function Grouped() {
  return <Table label="Invoices" columns={sortableColumns} rows={bills.map((bill, at) => ({ ...bill, status: invoices[at]?.status ?? 'Draft' }))} keyField="id" groupBy={bill => String(bill.status)} data-testid="grouped" />;
}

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

export function StateEmpty() {
  return <Table label="Invoices" columns={columns} rows={[]} keyField="id" emptyLabel="No invoices yet" emptyHint="Invoices you send appear here." data-testid="empty" />;
}

export function StateFailed() {
  const tries = useLocal(0);
  return <Table label="Invoices" columns={columns} rows={[]} keyField="id" error="The invoices could not load." onRetry={() => tries.set(tries.value + 1)} data-testid="failed" />;
}

/** The home tile. */
export function Specimen() {
  // Short values: a tile is too narrow for a name beside a price, and a table wraps its text rather than cutting it.
  return <Table label="Cities by population" columns={[{ field: 'city', header: 'City' }, { field: 'people', header: 'Millions', align: 'end', format: value => Number(value).toFixed(1) }]} rows={cities.slice(0, 1)} keyField="city" density="compact" className="w-full" />;
}

/** The playground's props that are not plain values. */
export function playground() {
  return { value: null, columns, rows: invoices, keyField: 'id' } satisfies Partial<TableProps>;
}
