import { useLocal } from '@lingxia/view';
import { Held, unused } from '../example';
import { Item, ItemList } from '../Item/Item';
import { SearchField, type SearchFilter, type SearchFilterField } from './SearchField';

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
        isLabelHidden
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

/** While a search runs elsewhere, the magnifier gives way to a spinner. */
export function Loading() {
  return <Held value="lamp">{(query, set) => <SearchField label="Search the catalogue" isLabelHidden placeholder="Search the catalogue" value={query} onChange={set} isLoading resultsLabel="Searching" data-testid="catalogue" />}</Held>;
}

/** With a label above, where the field is one of several on a form. */
export function Labelled() {
  const query = useLocal('');
  return <SearchField label="Find an order" placeholder="Order number or name" clearLabel="Clear" bind={query} data-testid="order" />;
}

export function Sizes() {
  const query = useLocal('');
  return (
    <view className="gap-3">
      <SearchField label="Search, small" isLabelHidden placeholder="Small" clearLabel="Clear" size="sm" bind={query} data-testid="small" />
      <SearchField label="Search, medium" isLabelHidden placeholder="Medium" clearLabel="Clear" bind={query} />
      <SearchField label="Search, large" isLabelHidden placeholder="Large" clearLabel="Clear" size="lg" bind={query} data-testid="large" />
    </view>
  );
}

export function StateEmpty() {
  return <Held value="">{(query, set) => <SearchField label="Search notes" isLabelHidden placeholder="Search notes" value={query} onChange={set} />}</Held>;
}

export function StateFilled() {
  return <Held value="lisbon">{(query, set) => <SearchField label="Search notes" isLabelHidden placeholder="Search notes" value={query} onChange={set} resultsLabel={query === 'lisbon' ? '1 of 6 notes' : undefined} data-testid="filled" />}</Held>;
}

export function StateNothing() {
  return <Held value="zebra">{(query, set) => <SearchField label="Search notes" isLabelHidden placeholder="Search notes" value={query} onChange={set} resultsLabel={query === 'zebra' ? 'No notes match' : undefined} />}</Held>;
}

export function StateDisabled() {
  return <SearchField label="Search notes" isLabelHidden placeholder="Search notes" value="" onChange={unused} isDisabled data-testid="disabled" />;
}

const fields: SearchFilterField[] = [
  { id: 'status', label: 'Status', kind: 'choice', options: [{ value: 'open', label: 'Open' }, { value: 'shipped', label: 'Shipped' }, { value: 'delivered', label: 'Delivered' }, { value: 'cancelled', label: 'Cancelled' }] },
  { id: 'customer', label: 'Customer', kind: 'text' },
  { id: 'total', label: 'Total', kind: 'number' },
  { id: 'placed', label: 'Placed', kind: 'date' },
];

// A fixed day, so the spans match the same orders each time: today is 4 March 2026.
const today = Date.UTC(2026, 2, 4);
const orders = [
  { id: 'A-1041', customer: 'North Bakery', status: 'open', total: 180, placed: '2026-03-02' },
  { id: 'A-1038', customer: 'Harbor Books', status: 'shipped', total: 64, placed: '2026-02-26' },
  { id: 'A-1032', customer: 'North Bakery', status: 'delivered', total: 420, placed: '2026-02-11' },
  { id: 'A-1027', customer: 'Green Cycles', status: 'open', total: 95, placed: '2026-01-30' },
  { id: 'A-1019', customer: 'Harbor Books', status: 'cancelled', total: 38, placed: '2025-11-20' },
];
const dayOf = (text: string) => Date.UTC(Number(text.slice(0, 4)), Number(text.slice(5, 7)) - 1, Number(text.slice(8, 10)));

/** What each filter means for one order: the app decides, here over a fixed list. */
function matches(order: (typeof orders)[number], filter: SearchFilter): boolean {
  const have = String(order[filter.field as keyof typeof order]).toLowerCase();
  const want = filter.value.toLowerCase();
  switch (filter.operator) {
    case 'contains': return have.includes(want);
    case 'is': return filter.field === 'total' ? order.total === Number(filter.value) : have === want;
    case 'isNot': return have !== want;
    case 'greater': return order.total > Number(filter.value);
    case 'less': return order.total < Number(filter.value);
    case 'within': return today - dayOf(order.placed) <= Number(filter.value) * 86_400_000;
    case 'after': return dayOf(order.placed) > dayOf(filter.value);
    case 'before': return dayOf(order.placed) < dayOf(filter.value);
  }
}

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
      <SearchField label="Search orders" isLabelHidden placeholder="Search orders" bind={query} filters={{ fields, bind: filters }}
        resultsLabel={found.length === 0 ? 'No orders match' : `${found.length} of ${orders.length} orders`} isResultsLabelHidden data-testid="orders" />
      <view role="list" aria-label="Orders found" className="gap-1">
        {found.map(order => <text key={order.id} role="listitem" className="text-footnote text-text">{`${order.id} · ${order.customer} · ${order.total}`}</text>)}
        {found.length === 0 && <text className="text-footnote text-muted">No orders match</text>}
      </view>
    </view>
  );
}

/** No filters yet: the text, and the filter button at the end. */
export function FiltersEmpty() {
  const filters = useLocal<readonly SearchFilter[]>([]);
  const query = useLocal('');
  return <SearchField label="Search people" isLabelHidden placeholder="Search people" bind={query} filters={{ fields: fields.slice(0, 2), bind: filters }} data-testid="people" />;
}

/** The home tile. */
export function Specimen() {
  return <SearchField label="Search" isLabelHidden placeholder="Search" clearLabel="Clear" value="" onChange={unused} size="sm" className="w-32" />;
}
