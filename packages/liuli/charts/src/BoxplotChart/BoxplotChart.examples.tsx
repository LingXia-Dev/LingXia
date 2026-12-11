import { useLocal } from '@lingxia/view';
import { BoxplotChart } from './BoxplotChart';

// Forty requests to each endpoint, spread by a fixed rule so the picture is the same each time, with a few slow ones.
const endpoints = [['Search', 120, 40], ['Checkout', 210, 60], ['Profile', 80, 20], ['Feed', 160, 90]] as const;
const requests = endpoints.flatMap(([endpoint, middle, spread]) => Array.from({ length: 40 }, (_, index) => {
  const wave = Math.sin(index * 1.7) + Math.sin(index * 0.6) / 2;
  const slow = index % 17 === 5 ? spread * 3.2 : 0;
  return { endpoint, ms: Math.round(middle + (wave * spread) / 1.5 + slow) };
}));
const ms = (value: number) => `${Math.round(value)} ms`;

/** How long each endpoint takes: tap a group to read its median, middle half and range. */
export function Latency() {
  const endpoint = useLocal<string | null>(null);
  return (
    <BoxplotChart rows={requests} x="endpoint" y="ms" formatValue={ms} label="Response time by endpoint" title="Response time" description="Last 40 requests each"
      bind={endpoint} data-testid="latency" />
  );
}

const deliveries = [
  ...[2, 3, 3, 3, 4, 4, 4, 5, 5, 6, 9].map(days => ({ courier: 'Courier A', days })),
  ...[1, 2, 2, 2, 2, 3, 3, 3, 4].map(days => ({ courier: 'Courier B', days })),
  ...[3, 4, 5, 5, 6, 6, 7, 8, 8, 10].map(days => ({ courier: 'Courier C', days })),
];

/** Days to deliver by courier, smaller, in the third color. */
export function Delivery() {
  return <BoxplotChart rows={deliveries} x="courier" y="days" color={3} label="Days to deliver by courier" title="Delivery" size="sm" data-testid="delivery" />;
}

export function Specimen() {
  return <BoxplotChart rows={deliveries} x="courier" y="days" label="Days to deliver by courier" size="xs" className="w-28 self-center" />;
}
