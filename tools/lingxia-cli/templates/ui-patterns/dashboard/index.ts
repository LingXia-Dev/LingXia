import { definePage } from '@lingxia/logic';

export type Period = 'week' | 'month';
export type Stock = 'in' | 'low' | 'out';

export interface Report {
  /** One point per day: midnight UTC in ms, and that day's figures. */
  days: { day: number; revenue: number; orders: number }[];
  /** The same totals for the period before, to show the change. */
  previous: { revenue: number; orders: number };
  top: { product: string; stock: Stock; sold: number; revenue: number }[];
}

const DAY = 86_400_000;
const today = Math.floor(Date.UTC(2026, 10, 30) / DAY) * DAY;

// Sample figures; replace `load` with a call to your service. A period's report is a pure function of
// the period, so the View loads it with useRequest and reloads when the period changes.
function report(period: Period): Report {
  const length = period === 'week' ? 7 : 30;
  const days = Array.from({ length }, (_, index) => {
    const revenue = 4000 + ((index * 937) % 2300);
    return { day: today - (length - 1 - index) * DAY, revenue, orders: Math.round(revenue / 68) };
  });
  const scale = length / 7;
  return {
    days,
    previous: { revenue: Math.round(30_800 * scale), orders: Math.round(452 * scale) },
    top: [
      { product: 'Linen shirt', stock: 'in', sold: Math.round(64 * scale), revenue: Math.round(3_776 * scale) },
      { product: 'Canvas tote', stock: 'in', sold: Math.round(58 * scale), revenue: Math.round(1_392 * scale) },
      { product: 'Wool beanie', stock: 'low', sold: Math.round(41 * scale), revenue: Math.round(1_107 * scale) },
      { product: 'Rain jacket', stock: 'out', sold: Math.round(19 * scale), revenue: Math.round(2_261 * scale) },
    ],
  };
}

export default definePage({
  data: {},
  actions: {
    async load({ period }: { period: Period }): Promise<Report> {
      return report(period);
    },
  },
});
