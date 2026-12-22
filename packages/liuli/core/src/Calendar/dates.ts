/** A day as `YYYY-MM-DD`: it sorts as text and carries no time zone. */
export type CalendarDate = string;

const two = (value: number) => String(value).padStart(2, '0');

export const toDate = (year: number, month: number, day: number): CalendarDate => `${String(year).padStart(4, '0')}-${two(month)}-${two(day)}`;
/** `[year, month 1-12, day]`. */
export const parts = (date: CalendarDate): [number, number, number] => [Number(date.slice(0, 4)), Number(date.slice(5, 7)), Number(date.slice(8, 10))];
export const isDate = (text: string | null | undefined): text is CalendarDate => typeof text === 'string' && /^\d{4}-\d{2}-\d{2}$/.test(text);

const isLeap = (year: number) => (year % 4 === 0 && year % 100 !== 0) || year % 400 === 0;
const lengths = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
export const daysIn = (year: number, month: number) => (month === 2 && isLeap(year) ? 29 : lengths[month - 1]);

const offsets = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
/** 0 for Sunday to 6 for Saturday, by arithmetic: a View takes the time as a prop, never from a clock. */
export function weekdayOf(year: number, month: number, day: number): number {
  const y = month < 3 ? year - 1 : year;
  return (y + Math.floor(y / 4) - Math.floor(y / 100) + Math.floor(y / 400) + offsets[month - 1] + day) % 7;
}

/** The month `by` months on from `[year, month]`. */
export function shiftMonth(year: number, month: number, by: number): [number, number] {
  const index = year * 12 + (month - 1) + by;
  return [Math.floor(index / 12), (index % 12 + 12) % 12 + 1];
}

/** A month as weeks of seven days, `null` where a week reaches outside the month. */
export function weeksOf(year: number, month: number, firstDay: number): (number | null)[][] {
  const lead = (weekdayOf(year, month, 1) - firstDay + 7) % 7;
  const cells: (number | null)[] = [...Array<null>(lead).fill(null), ...Array.from({ length: daysIn(year, month) }, (_, index) => index + 1)];
  while (cells.length % 7) cells.push(null);
  return Array.from({ length: cells.length / 7 }, (_, week) => cells.slice(week * 7, week * 7 + 7));
}

/** Days since 1970-01-01, by arithmetic: for the length of a span. */
export function dayNumber(date: CalendarDate): number {
  const [year, month, day] = parts(date);
  const y = month < 3 ? year - 1 : year;
  const era = Math.floor(y / 400);
  const yearOfEra = y - era * 400;
  const dayOfYear = Math.floor((153 * (month + (month > 2 ? -3 : 9)) + 2) / 5) + day - 1;
  return era * 146097 + yearOfEra * 365 + Math.floor(yearOfEra / 4) - Math.floor(yearOfEra / 100) + dayOfYear - 719468;
}

/**
 * The ISO 8601 week of seven days whose Thursday is `thursday` (a `dayNumber`) and falls near `year`:
 * counted from the first Thursday of the Thursday's own year.
 */
export function isoWeekOf(thursday: number, year: number): number {
  const thursdayYear = year + (thursday < dayNumber(toDate(year, 1, 1)) ? -1 : thursday >= dayNumber(toDate(year + 1, 1, 1)) ? 1 : 0);
  return Math.floor((thursday - dayNumber(toDate(thursdayYear, 1, 1))) / 7) + 1;
}

/** The day `dayNumber` counts to: its inverse. */
export function fromDayNumber(count: number): CalendarDate {
  const shifted = count + 719468;
  const era = Math.floor(shifted / 146097);
  const dayOfEra = shifted - era * 146097;
  const yearOfEra = Math.floor((dayOfEra - Math.floor(dayOfEra / 1460) + Math.floor(dayOfEra / 36524) - Math.floor(dayOfEra / 146096)) / 365);
  const dayOfYear = dayOfEra - (365 * yearOfEra + Math.floor(yearOfEra / 4) - Math.floor(yearOfEra / 100));
  const shiftedMonth = Math.floor((5 * dayOfYear + 2) / 153);
  const month = shiftedMonth + (shiftedMonth < 10 ? 3 : -9);
  return toDate(yearOfEra + era * 400 + (month <= 2 ? 1 : 0), month, dayOfYear - Math.floor((153 * shiftedMonth + 2) / 5) + 1);
}

/** The day `by` days on. */
export const addDays = (date: CalendarDate, by: number): CalendarDate => fromDayNumber(dayNumber(date) + by);
