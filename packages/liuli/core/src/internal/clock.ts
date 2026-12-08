import { dateParts, useNow, useView } from '@lingxia/view';

const two = (n: number) => String(n).padStart(2, '0');

/** Today as `YYYY-MM-DD` and the minute of the day, in the page's time zone (`env.timeZone`), renewed each minute. During render only. */
export function useToday(): { date: string; minute: number } {
  const { env } = useView();
  const parts = dateParts(useNow('minute'), { timeZone: env.timeZone || 'UTC' });
  return { date: `${String(parts.year).padStart(4, '0')}-${two(parts.month)}-${two(parts.day)}`, minute: parts.minuteOfDay };
}
