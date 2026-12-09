import { useEnv, useLocal } from '@lingxia/view';
import { numberFormat } from '../format';
import { WaterfallChart } from './WaterfallChart';

const quarter = [
  { line: 'Revenue', amount: 48000 }, { line: 'Cost of sales', amount: -19500 }, { line: 'Gross profit', amount: null },
  { line: 'Marketing', amount: -7200 }, { line: 'Salaries', amount: -12400 }, { line: 'Other income', amount: 2100 }, { line: 'Net', amount: null },
];

/** From revenue to net profit: revenue and the totals drawn from zero, each cost a fall. Tap a step to read it. */
export function Profit() {
  const { language } = useEnv();
  const line = useLocal<string | null>(null);
  return (
    <WaterfallChart
      rows={quarter}
      x="line"
      y="amount"
      totals={['Revenue', 'Gross profit', 'Net']}
      label="Revenue to net profit this quarter"
      title="Profit"
      description="This quarter"
      formatValue={numberFormat(language, { currency: 'USD', notation: 'compact', maximumFractionDigits: 1 })}
      bind={line}
      data-testid="profit"
    />
  );
}

const members = [
  { month: 'Start', change: 1200 }, { month: 'Jan', change: 140 }, { month: 'Feb', change: -60 }, { month: 'Mar', change: 210 },
  { month: 'Apr', change: -90 }, { month: 'May', change: 180 }, { month: 'Now', change: null },
];

/** Members won and lost month by month, without a currency, smaller. */
export function Members() {
  return <WaterfallChart rows={members} x="month" y="change" totals={['Start', 'Now']} label="Members gained and lost each month" title="Members" size="sm" data-testid="members" />;
}

export function Specimen() {
  return <WaterfallChart rows={members} x="month" y="change" totals={['Start', 'Now']} label="Members gained and lost each month" size="xs" className="w-28 self-center" />;
}
