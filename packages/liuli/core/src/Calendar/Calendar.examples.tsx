import { useLocal } from '@lingxia/view';
import { unused } from '../example';
import { Calendar, type CalendarRange } from './Calendar';

const today = '2026-11-15';

/** One day: the chosen day is filled, today is ringed. */
export function Day() {
  const day = useLocal<string | null>('2026-11-19');
  return <Calendar label="Due date" bind={day} today={today} data-testid="due" />;
}

/** A span: the first press starts it, the second ends it. Days before today cannot be chosen. */
export function Stay() {
  const stay = useLocal<CalendarRange>({ start: '2026-11-18', end: '2026-11-24' });
  return (
    <view className="gap-2">
      <Calendar label="Stay" selection="range" bind={stay} min={today} today={today} data-testid="stay" />
      <text role="status" className="px-2 text-footnote text-muted tabular-nums">{`${stay.value.start ?? ''} – ${stay.value.end ?? ''}`}</text>
    </view>
  );
}

/** A booking of two to seven days, planned by week number: once a start is chosen, days too near or too far are out. */
export function Booking() {
  const booking = useLocal<CalendarRange>({ start: null, end: null });
  return (
    <view className="gap-2">
      <Calendar label="Booking" selection="range" bind={booking} minRangeSpan={2} maxRangeSpan={7} hasWeekNumbers firstWeekday={1} today={today} data-testid="booking" />
      <text role="status" className="px-2 text-footnote text-muted">Two to seven days.</text>
    </view>
  );
}

/** Days the app rules out stay in the grid, dimmed: here the weekends and a holiday. */
export function Weekdays() {
  const day = useLocal<string | null>(null);
  return <Calendar label="Appointment" bind={day} disabledDays={{ weekdays: [6, 7], dates: ['2026-12-25'] }} today={today} month="2026-12" data-testid="appointment" />;
}

/** A school timetable: its week runs Monday to Sunday wherever the user lives. */
export function MondayFirst() {
  const day = useLocal<string | null>('2026-11-16');
  return <Calendar label="Timetable" bind={day} firstWeekday={1} today={today} data-testid="timetable" />;
}

/** The home tile. */
export function Specimen() {
  // A month at half size does not fit a tile: its head and first weeks, fading out where the tile cuts them.
  return (
    <view className="w-32.5 h-22 overflow-hidden mask-b-from-50%">
      <Calendar label="Calendar" value="2026-11-05" onChange={unused} today={today} className="w-65 scale-50 ltr:origin-top-left rtl:origin-top-right" />
    </view>
  );
}
