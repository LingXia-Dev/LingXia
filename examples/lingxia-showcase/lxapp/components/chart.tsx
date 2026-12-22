import type { ReadonlyData } from '@lingxia/view';
import { BarChart } from '@liulidesign/charts/BarChart';
import { LineChart } from '@liulidesign/charts/LineChart';
import { PieChart } from '@liulidesign/charts/PieChart';
import type { ChartData } from '../shared/stream-types';

/** The chart a streamed reply carries, drawn by Liuli's chart parts. */
export function Chart({ data }: { data: ReadonlyData<ChartData> }) {
  const rows = data.series;
  const common = { rows, label: `${data.title}, ${data.kind} chart`, title: data.title, size: 'sm', 'data-testid': `chart-${data.kind}` } as const;
  if (data.kind === 'pie') return <PieChart {...common} x="label" y="value" variant="donut" />;
  if (data.kind === 'line') return <LineChart {...common} x="label" y="value" curve="smooth" hasArea />;
  return <BarChart {...common} x="label" y="value" />;
}
