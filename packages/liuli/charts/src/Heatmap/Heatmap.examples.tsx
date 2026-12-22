import { useLocal } from '@lingxia/view';
import { Heatmap } from './Heatmap';

const weekdays = ['Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat', 'Sun'];
const hours = ['6', '8', '10', '12', '14', '16', '18', '20', '22'];
// A busy midday and evening on weekdays, a late start at the weekend.
const visits = weekdays.flatMap((weekday, row) => hours.map((hour, column) => {
  const weekend = row >= 5;
  const peak = Math.exp(-((column - (weekend ? 4 : 3)) ** 2) / 6) * 80 + Math.exp(-((column - 7) ** 2) / 3) * (weekend ? 30 : 55);
  return { weekday, hour, visits: Math.round(peak + ((row * 7 + column * 3) % 11)) };
}));

/** Visits by hour across each weekday: tap a cell to read it. */
export function Hours() {
  const cell = useLocal<string | null>(null);
  return <Heatmap rows={visits} x="hour" y="weekday" valueField="visits" label="Visits by hour and weekday" title="Visits" description="By hour of day" bind={cell} data-testid="hours" />;
}

// Twenty weeks of daily counts, 11 Feb to 30 Jun 2026, so the picture is the same each time; 11 Feb is a Wednesday.
const monthDays = [[2, 11, 28], [3, 1, 31], [4, 1, 30], [5, 1, 31], [6, 1, 30]];
const days = monthDays.flatMap(([month, from, to]) => Array.from({ length: to - from + 1 }, (_, at) => `2026-${String(month).padStart(2, '0')}-${String(from + at).padStart(2, '0')}`))
  .map((day, index) => {
    const weekday = (index + 3) % 7;
    const count = weekday === 0 || weekday === 6 ? (index % 5 === 0 ? 2 : 0) : (index * 7) % 9;
    return { day, count };
  });

/** A calendar of days, one column a week: the days with nothing are the lightest shade. */
export function Calendar() {
  return <Heatmap rows={days} dateField="day" valueField="count" label="Contributions by day" title="Contributions" description="Last 20 weeks" color={3} steps={4} data-testid="days" />;
}

export function Specimen() {
  return <Heatmap rows={visits.filter(each => weekdays.indexOf(each.weekday) < 3 && Number(each.hour) <= 14)} x="hour" y="weekday" valueField="visits" label="Visits by hour and weekday" legendPlacement="none" size="xs" className="w-32" />;
}
