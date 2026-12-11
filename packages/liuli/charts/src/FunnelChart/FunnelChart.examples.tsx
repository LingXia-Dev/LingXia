import { useLocal } from '@lingxia/view';
import { FunnelChart } from './FunnelChart';

const checkout = [
  { stage: 'Viewed a product', people: 12400 },
  { stage: 'Added to cart', people: 4300 },
  { stage: 'Started checkout', people: 2600 },
  { stage: 'Paid', people: 1900 },
];

/** From a look to a purchase: each stage's count, and the share kept from one to the next. */
export function Checkout() {
  const stage = useLocal<string | null>(null);
  return <FunnelChart rows={checkout} x="stage" y="people" label="People at each checkout stage" title="Checkout" description="This week" bind={stage} data-testid="checkout" />;
}

const hiring = [
  { stage: 'Applied', people: 320 }, { stage: 'Screened', people: 96 }, { stage: 'Interviewed', people: 31 }, { stage: 'Offered', people: 8 }, { stage: 'Hired', people: 6 },
];

/** A hiring round in the second color, smaller. */
export function Hiring() {
  return <FunnelChart rows={hiring} x="stage" y="people" label="Candidates at each hiring stage" title="Hiring" color={2} size="sm" data-testid="hiring" />;
}

export function Specimen() {
  return <FunnelChart rows={checkout} x="stage" y="people" label="People at each checkout stage" size="xs" className="w-28 self-center" />;
}
