// Calendar arithmetic and locale-aware names for the View's own date and time pickers,
// backed by `Intl.DateTimeFormat`. The UI words (Cancel, Done, …) are `@view.*`.
import { word } from './words.js';

const localeCache = new Map();
const dateFormatCache = new Map();
const periodCache = new Map();
const dateSizeCache = new Map();

export function normalizeLocale(language) {
  const tag = String(language ?? '').trim().replace(/_/g, '-');
  if (!tag) return 'en-US';
  try {
    return Intl.getCanonicalLocales(tag)[0] || 'en-US';
  } catch {
    return 'en-US';
  }
}

function localeTable(language) {
  const locale = normalizeLocale(language);
  let table = localeCache.get(locale);
  if (table) return table;
  const titleFmt = new Intl.DateTimeFormat(locale, { month: 'long', year: 'numeric', timeZone: 'UTC' });
  const fullFmt = new Intl.DateTimeFormat(locale, { weekday: 'long', year: 'numeric', month: 'long', day: 'numeric', timeZone: 'UTC' });
  const shortDayFmt = new Intl.DateTimeFormat(locale, { weekday: 'short', timeZone: 'UTC' });
  const longDayFmt = new Intl.DateTimeFormat(locale, { weekday: 'long', timeZone: 'UTC' });
  const months = Array.from({ length: 12 }, (_, m) =>
    titleFmt.formatToParts(new Date(Date.UTC(2026, m, 15))).find(p => p.type === 'month')?.value ?? '');
  // 2026-03-01 is a Sunday.
  const days = Array.from({ length: 7 }, (_, d) => shortDayFmt.format(new Date(Date.UTC(2026, 2, 1 + d))));
  const longDays = Array.from({ length: 7 }, (_, d) => longDayFmt.format(new Date(Date.UTC(2026, 2, 1 + d))));
  const { am, pm, periodFirst, periodGap } = periods(locale);
  table = {
    months,
    days,
    longDays,
    am,
    pm,
    periodFirst,
    periodGap,
    title: (month, year) => {
      const idx = months.indexOf(month);
      return idx >= 0 ? titleFmt.format(new Date(Date.UTC(year, idx, 15))) : `${month} ${year}`;
    },
    full: (day, month, year, weekdayName) => {
      const idx = months.indexOf(month);
      return idx >= 0 ? fullFmt.format(new Date(Date.UTC(year, idx, day))) : `${weekdayName}, ${month} ${day}, ${year}`;
    },
  };
  localeCache.set(locale, table);
  return table;
}

// AM and PM and where the language puts them: a time field needs only these, not the whole calendar table.
// `periodFirst` and `periodGap` come from Intl's own 12-hour time: "9:00 AM", "上午9:00", "오전 9:00".
function periods(locale) {
  let found = periodCache.get(locale);
  if (found) return found;
  const fmt = new Intl.DateTimeFormat(locale, { hour: 'numeric', minute: '2-digit', hour12: true, timeZone: 'UTC' });
  const partsAt = hour => fmt.formatToParts(new Date(Date.UTC(2026, 0, 1, hour)));
  const period = hour => partsAt(hour).find(p => p.type === 'dayPeriod')?.value;
  const parts = partsAt(9);
  const at = parts.findIndex(p => p.type === 'dayPeriod');
  const periodFirst = at >= 0 && at < parts.findIndex(p => p.type === 'hour');
  const beside = parts[periodFirst ? at + 1 : at - 1];
  // A gap is a space of any width, or nothing: the numerals stay the field's own.
  const periodGap = at < 0 || (beside?.type === 'literal' && /\s/.test(beside.value)) ? ' ' : '';
  found = { am: period(9) || 'AM', pm: period(21) || 'PM', periodFirst, periodGap };
  periodCache.set(locale, found);
  return found;
}

/** A time as the user's clock shows it: `21:30` (h23), or in h12 with the day period where the language puts it, `9:30 PM` or `上午9:30`; seconds when given. */
export function clockText({ hour, minute, second }, words, hourCycle) {
  const rest = `:${pad(minute)}${second === undefined ? '' : `:${pad(second)}`}`;
  if (hourCycle !== 'h12') return `${pad(hour)}${rest}`;
  const clock = `${hour % 12 || 12}${rest}`;
  const period = hour < 12 ? words.am : words.pm;
  return words.periodFirst ? `${period}${words.periodGap}${clock}` : `${clock}${words.periodGap}${period}`;
}

/**
 * What a date or time field shows for its ISO value, and the widest text it can show in this
 * format, one candidate per line; digits in `sizeText` stand for any digit.
 */
export function fieldText(kind, value, { seconds, language, hourCycle }) {
  if (kind === 'date') {
    const format = dateFormat(language);
    const date = parseDate(value);
    // Every month's name with the widest day and year: the field is as wide as its widest value.
    const locale = normalizeLocale(language);
    let sizeText = dateSizeCache.get(locale);
    if (sizeText === undefined) {
      sizeText = [...new Set(Array.from({ length: 12 }, (_, month) =>
        format({ year: 2000, month: month + 1, day: 10 }).replace(/\d/g, '0')))].join('\n');
      dateSizeCache.set(locale, sizeText);
    }
    return { displayValue: date ? format(date) : value, sizeText };
  }
  const words = periods(normalizeLocale(language));
  const shown = parseTime(value);
  const widest = second => [words.am, words.pm].map(period =>
    clockText({ hour: 12, minute: 0, second }, { ...words, am: period, pm: period }, hourCycle).replace(/\d/g, '0'));
  const sizeText = [...new Set(widest(seconds || shown?.second !== undefined ? 0 : undefined))].join('\n');
  return { displayValue: shown ? clockText(shown, words, hourCycle) : value, sizeText };
}

/**
 * A date as a field shows it in a BCP 47 language via `Intl.DateTimeFormat` (`dateStyle: 'medium'`).
 */
export function dateFormat(language) {
  const locale = normalizeLocale(language);
  let fn = dateFormatCache.get(locale);
  if (fn) return fn;
  const fmt = new Intl.DateTimeFormat(locale, { dateStyle: 'medium', timeZone: 'UTC' });
  fn = ({ year, month, day }) => fmt.format(new Date(Date.UTC(year, month - 1, day)));
  dateFormatCache.set(locale, fn);
  return fn;
}

/** Picker names and words for a BCP 47 language. */
export function wordsFor(language) {
  const table = localeTable(language);
  const w = key => word(`@view.${key}`, language);
  return { ...table, cancel: w('cancel'), done: w('done'), clear: w('clear'), today: w('today'), now: w('now'),
    previous: w('previousMonth'), next: w('nextMonth'),
    hour: w('hour'), minute: w('minute'), second: w('second'), period: w('period'), options: w('options') };
}

const pad = (value, width = 2) => String(value).padStart(width, '0');
const isLeap = year => year % 4 === 0 && (year % 100 !== 0 || year % 400 === 0);
export const daysIn = (year, month) => [31, isLeap(year) ? 29 : 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31][month - 1];

/** 0 = Sunday for a proleptic Gregorian date. */
export function weekday(year, month, day) {
  const t = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
  const y = month < 3 ? year - 1 : year;
  return (y + Math.floor(y / 4) - Math.floor(y / 100) + Math.floor(y / 400) + t[month - 1] + day) % 7;
}

export const iso = ({ year, month, day }) => `${pad(year, 4)}-${pad(month)}-${pad(day)}`;
export function parseDate(value) {
  const match = /^(\d{4})-(\d{2})-(\d{2})$/.exec(value ?? '');
  if (!match) return null;
  const [year, month, day] = match.slice(1).map(Number);
  return month >= 1 && month <= 12 && day >= 1 && day <= daysIn(year, month) ? { year, month, day } : null;
}
/** `HH:MM` or `HH:MM:SS`; `second` only when the text has one. */
export function parseTime(value) {
  const match = /^(\d{2}):(\d{2})(?::(\d{2}))?$/.exec(value ?? '');
  if (!match) return null;
  const [hour, minute] = match.slice(1, 3).map(Number);
  if (hour > 23 || minute > 59) return null;
  if (match[3] === undefined) return { hour, minute };
  const second = Number(match[3]);
  return second < 60 ? { hour, minute, second } : null;
}

/** The date `days` after `date` (negative before). */
export function addDays({ year, month, day }, days) {
  let ordinal = toOrdinal(year, month, day) + days;
  return fromOrdinal(ordinal);
}
/** The same day `months` later, clamped to the month's length. */
export function addMonths({ year, month, day }, months) {
  const index = year * 12 + (month - 1) + months;
  const y = Math.floor(index / 12), m = index - y * 12 + 1;
  return { year: y, month: m, day: Math.min(day, daysIn(y, m)) };
}
function toOrdinal(year, month, day) {
  // Days since 0000-03-01, for whole-day arithmetic without Date.
  const y = month <= 2 ? year - 1 : year, m = month <= 2 ? month + 9 : month - 3;
  return 365 * y + Math.floor(y / 4) - Math.floor(y / 100) + Math.floor(y / 400) + Math.floor((153 * m + 2) / 5) + day - 1;
}
function fromOrdinal(ordinal) {
  let y = Math.floor((10000 * ordinal + 14780) / 3652425);
  let rest = ordinal - (365 * y + Math.floor(y / 4) - Math.floor(y / 100) + Math.floor(y / 400));
  if (rest < 0) { y -= 1; rest = ordinal - (365 * y + Math.floor(y / 4) - Math.floor(y / 100) + Math.floor(y / 400)); }
  const mi = Math.floor((100 * rest + 52) / 3060);
  const month = (mi + 2) % 12 + 1, year = y + Math.floor((mi + 2) / 12), day = rest - Math.floor((mi * 306 + 5) / 10) + 1;
  return { year, month, day };
}
export const compare = (a, b) => (a.year - b.year) || (a.month - b.month) || (a.day - b.day);

/**
 * Six weeks of cells for the month of `view`, starting on `firstWeekday` (1 = Monday … 7 = Sunday):
 * `{date, inMonth}` each, so every month draws the same grid height.
 */
export function monthGrid({ year, month }, firstWeekday = 7) {
  const lead = (weekday(year, month, 1) - firstWeekday % 7 + 7) % 7;
  const start = addDays({ year, month, day: 1 }, -lead);
  return Array.from({ length: 42 }, (_, index) => {
    const date = addDays(start, index);
    return { date, inMonth: date.month === month && date.year === year };
  });
}

/** Weekday indexes (0 = Sunday) in column order, from `firstWeekday` (1 = Monday … 7 = Sunday). */
export const weekdayOrder = firstWeekday => Array.from({ length: 7 }, (_, index) => (firstWeekday + index) % 7);

/** The date a key moves `date` to, or null for a key the grid does not use. */
export function moveDate(date, key, rtl = false) {
  switch (key) {
    case 'ArrowLeft': return addDays(date, rtl ? 1 : -1);
    case 'ArrowRight': return addDays(date, rtl ? -1 : 1);
    case 'ArrowUp': return addDays(date, -7);
    case 'ArrowDown': return addDays(date, 7);
    case 'PageUp': return addMonths(date, -1);
    case 'PageDown': return addMonths(date, 1);
    default: return null;
  }
}

export const within = (date, min, max) => (!min || compare(date, min) >= 0) && (!max || compare(date, max) <= 0);
export const clampDate = (date, min, max) => min && compare(date, min) < 0 ? min : max && compare(date, max) > 0 ? max : date;

/** Hour labels and values for a column: 0–23, or 1–12 with the day period separate. */
export function hourValues(cycle) {
  return cycle === 'h12' ? [12, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11] : Array.from({ length: 24 }, (_, hour) => hour);
}
/** Minutes a `step` (seconds) allows; at least one minute apart. */
export function minuteValues(step) {
  const every = Number.isFinite(step) && step >= 60 ? Math.max(1, Math.round(step / 60)) : 1;
  return Array.from({ length: Math.ceil(60 / every) }, (_, index) => index * every).filter(minute => minute < 60);
}
/** Seconds a `step` under a minute allows, or null when the step is whole minutes. */
export function secondValues(step) {
  if (!Number.isFinite(step) || step <= 0 || step >= 60) return null;
  const every = Math.max(1, Math.round(step));
  return Array.from({ length: Math.ceil(60 / every) }, (_, index) => index * every).filter(second => second < 60);
}
export const timeIso = ({ hour, minute, second }) => `${pad(hour)}:${pad(minute)}${second === undefined ? '' : `:${pad(second)}`}`;
