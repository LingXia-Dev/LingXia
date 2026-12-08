import { useView } from '@lingxia/view';
import { numberFormat } from '../format';
import { GaugeChart } from './GaugeChart';

/** One measure on a half dial, over its ranges, with a target. */
export function Score() {
  return (
    <GaugeChart rows={[{ name: 'Health score', score: 72, goal: 80 }]} x="name" y="score" targetField="goal" ranges={[40, 70, 100]}
      label="Account health score" title="Health score" description="Out of 100" data-testid="score" />
  );
}

const activity = [
  { name: 'Move', value: 420, max: 500 },
  { name: 'Exercise', value: 24, max: 30 },
  { name: 'Stand', value: 9, max: 12 },
];

/** Three goals as rings round one centre, each against its own scale. */
export function Rings() {
  return <GaugeChart variant="rings" rows={activity} x="name" y="value" maxField="max" label="Today's activity against its goals" title="Today" data-testid="rings" />;
}

const sales = [
  { region: 'North', sales: 182000, goal: 200000 },
  { region: 'South', sales: 241000, goal: 220000 },
  { region: 'West', sales: 96000, goal: 150000 },
];

/** Each region's sales on shaded ranges, its goal a tick. */
export function Bullets() {
  const { language } = useView().env;
  return (
    <GaugeChart variant="bullet" rows={sales} x="region" y="sales" targetField="goal" max={300000} ranges={[120000, 200000, 300000]}
      formatValue={numberFormat(language, { currency: 'USD', notation: 'compact' })} label="Sales by region against goal" title="Sales" data-testid="bullets" />
  );
}

export function Specimen() {
  return <GaugeChart rows={[{ name: 'Score', score: 72 }]} x="name" y="score" ranges={[40, 70, 100]} label="Score" size="sm" />;
}
