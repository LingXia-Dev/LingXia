import { useLocal } from '@lingxia/view';
import { SankeyChart } from './SankeyChart';

const visits = [
  { from: 'Search', to: 'Home page', visits: 4200 }, { from: 'Search', to: 'Product page', visits: 2600 },
  { from: 'Social', to: 'Home page', visits: 1800 }, { from: 'Social', to: 'Product page', visits: 900 },
  { from: 'Email', to: 'Product page', visits: 1500 }, { from: 'Direct', to: 'Home page', visits: 2100 },
  { from: 'Home page', to: 'Signed up', visits: 1900 }, { from: 'Home page', to: 'Left', visits: 6200 },
  { from: 'Product page', to: 'Signed up', visits: 2400 }, { from: 'Product page', to: 'Left', visits: 2600 },
];

/** Where visits come from and where they end; tap a stage to follow its flows. */
export function Visits() {
  const stage = useLocal<string | null>(null);
  return (
    <SankeyChart
      rows={visits}
      sourceField="from"
      targetField="to"
      valueField="visits"
      label="Visits from each source through the site to sign-up"
      title="Visits"
      description="Last 30 days"
      bind={stage}
      data-testid="visits"
    />
  );
}

const budget = [
  { from: 'Salary', to: 'Budget', amount: 4200 }, { from: 'Side work', to: 'Budget', amount: 800 },
  { from: 'Budget', to: 'Rent', amount: 1600 }, { from: 'Budget', to: 'Savings', amount: 1500 },
  { from: 'Budget', to: 'Other', amount: 900 }, { from: 'Budget', to: 'Food', amount: 700 },
  { from: 'Budget', to: 'Transport', amount: 300 },
];

/** A month's money in and out through one budget. */
export function Budget() {
  return <SankeyChart rows={budget} sourceField="from" targetField="to" valueField="amount" label="A month's income and spending" title="Budget" size="sm" data-testid="budget" />;
}

export function Specimen() {
  return <SankeyChart rows={budget} sourceField="from" targetField="to" valueField="amount" label="A month's income and spending" size="xs" className="w-28 self-center" />;
}
