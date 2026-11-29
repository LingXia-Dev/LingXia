import { packageText, useView } from '@lingxia/view';
import words from './words';

/** Liuli's word `key` in the page's language; an lxapp's catalogue overrides it by naming the key. */
export const liuliText = (key: `@liuli.${string}`, args?: Readonly<Record<string, unknown>>) => packageText(words, key, args);

interface CalendarLocaleNames {
  months: string[];
  weekdays: string[];
  weekdayInitials: string[];
}

const calendarNamesCache = new Map<string, CalendarLocaleNames>();

function calendarNames(language: string | undefined): CalendarLocaleNames {
  const raw = String(language ?? '').trim().replace(/_/g, '-');
  let locale = 'en-US';
  if (raw) {
    try {
      locale = Intl.getCanonicalLocales(raw)[0] || 'en-US';
    } catch {
      locale = 'en-US';
    }
  }
  let cached = calendarNamesCache.get(locale);
  if (cached) return cached;
  // Format with year so locales like zh-CN produce "11月" rather than standalone "十一月".
  const monthFmt = new Intl.DateTimeFormat(locale, { year: 'numeric', month: 'long', timeZone: 'UTC' });
  const weekdayFmt = new Intl.DateTimeFormat(locale, { weekday: 'long', timeZone: 'UTC' });
  const narrowFmt = new Intl.DateTimeFormat(locale, { weekday: 'narrow', timeZone: 'UTC' });
  const months = Array.from({ length: 12 }, (_, m) => {
    const parts = monthFmt.formatToParts(new Date(Date.UTC(2026, m, 15)));
    const index = parts.findIndex(p => p.type === 'month');
    const suffix = index >= 0 && parts[index + 1]?.type === 'literal' ? parts[index + 1].value.trim() : '';
    return (parts[index]?.value ?? '') + (suffix && !/^[,.\-/]$/.test(suffix) ? suffix : '');
  });
  // 2026-03-01 is a Sunday.
  const weekdays = Array.from({ length: 7 }, (_, d) => weekdayFmt.format(new Date(Date.UTC(2026, 2, 1 + d))));
  const weekdayInitials = Array.from({ length: 7 }, (_, d) => narrowFmt.format(new Date(Date.UTC(2026, 2, 1 + d))));
  cached = { months, weekdays, weekdayInitials };
  calendarNamesCache.set(locale, cached);
  return cached;
}

/** `month` from 1, formatted for the page's language via `Intl`. */
export const monthName = (month: number) => calendarNames(useView().env.language).months[month - 1] ?? '';
/** `weekday` 0 for Sunday, formatted for the page's language via `Intl`. */
export const weekdayName = (weekday: number) => calendarNames(useView().env.language).weekdays[weekday] ?? '';
/** `weekday` 0 for Sunday, narrow initial for the page's language via `Intl`. */
export const weekdayInitial = (weekday: number) => calendarNames(useView().env.language).weekdayInitials[weekday] ?? '';
