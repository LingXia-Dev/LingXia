import { definePage } from '@lingxia/logic';

export type Status = 'active' | 'trial' | 'paused';
export type SortField = 'name' | 'plan' | 'seats' | 'renews';

export interface Customer {
  id: string;
  name: string;
  plan: string;
  seats: number;
  status: Status;
  /** Next renewal, in ms since the epoch. */
  renews: number;
}

export interface Query {
  search: string;
  status: Status | null;
  /** `null`: the service's own order. */
  sort: { field: SortField; direction: 'ascending' | 'descending' } | null;
  /** 1-based. */
  page: number;
  pageSize: number;
}

// Sample records; replace `query` with a call to your service, which filters, sorts and pages them.
const names = ['Northwind', 'Contoso', 'Fabrikam', 'Tailspin', 'Litware', 'Adventure Works', 'Proseware', 'Wingtip', 'Alpine Ski', 'Coho Winery', 'Lucerne', 'Margie Travel'];
const plans = ['Starter', 'Team', 'Business'];
const statuses: Status[] = ['active', 'active', 'trial', 'paused'];
const customers: Customer[] = Array.from({ length: 48 }, (_, index) => ({
  id: `c-${100 + index}`,
  name: `${names[index % names.length]} ${Math.floor(index / names.length) + 1}`,
  plan: plans[index % plans.length],
  seats: 3 + ((index * 7) % 40),
  status: statuses[index % statuses.length],
  renews: Date.UTC(2027, index % 12, 1 + (index % 27)),
}));

function runQuery({ search, status, sort, page, pageSize }: Query): { rows: Customer[]; total: number } {
  const words = search.trim().toLowerCase();
  const matching = customers.filter(customer =>
    (status === null || customer.status === status) && (words === '' || customer.name.toLowerCase().includes(words)));
  const way = sort?.direction === 'ascending' ? 1 : -1;
  const ordered = sort === null ? matching : [...matching].sort((a, b) => {
    const [x, y] = [a[sort.field], b[sort.field]];
    return way * (typeof x === 'number' && typeof y === 'number' ? x - y : String(x).localeCompare(String(y)));
  });
  const start = (page - 1) * pageSize;
  return { rows: ordered.slice(start, start + pageSize), total: matching.length };
}

export default definePage({
  data: {},
  actions: {
    async query(params: Query) {
      return runQuery(params);
    },
  },
});
