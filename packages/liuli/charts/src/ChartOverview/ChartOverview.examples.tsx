import { useLocal } from '@lingxia/view';
import { LineChart, type LineChartBrush } from '../LineChart/LineChart';
import { ChartOverview } from './ChartOverview';

// A fixed series, so the picture is the same each time: 120 days of visits with a weekly rhythm.
const day = new Intl.DateTimeFormat('en-US', { month: 'short', day: 'numeric', timeZone: 'UTC' });
const visits = Array.from({ length: 120 }, (_, index) => ({
  day: day.format(Date.UTC(2026, 0, 1 + index)),
  visits: Math.round(1200 + 260 * Math.sin((index / 7) * Math.PI * 2) + index * 6 + ((index * 37) % 11) * 18),
}));

/** Drag across the chart to zoom into the days brushed; drag the range under it to pan, or its ends to zoom out. */
export function Zoom() {
  const shown = useLocal<readonly [number, number]>([60, 119]);
  const [from, to] = shown.value;
  const zoom = (brush: LineChartBrush | null) => {
    if (!brush) return;
    const first = visits.findIndex(row => row.day === brush.from);
    const last = visits.findIndex(row => row.day === brush.to);
    if (first >= 0 && last > first) shown.set([first, last]);
  };
  return (
    <view className="self-stretch gap-3">
      <LineChart rows={visits.slice(from, to + 1)} x="day" y="visits" label="Visits by day" title="Visits" description="Daily"
        onBrushChange={zoom} data-testid="visits" />
      <ChartOverview rows={visits} x="day" y="visits" label="Days shown" value={shown.value} onChange={shown.set} minRows={7} data-testid="overview" />
    </view>
  );
}

export function Specimen() {
  const shown = useLocal<readonly [number, number]>([60, 119]);
  return <ChartOverview rows={visits} x="day" y="visits" label="Days shown" value={shown.value} onChange={shown.set} />;
}
