import { cx, useEnv, useLocal, useRef, type DisabledDays, type Local, type Weekday } from '@lingxia/view';
import { liuliText, monthName, weekdayInitial, weekdayName } from '../i18n/text';
import { Icon } from '../Icon/Icon';
import { IconButton } from '../IconButton/IconButton';
import { calendarRecipe as r } from './Calendar.recipe';
import { dayNumber, isDate, isoWeekOf, parts, shiftMonth, toDate, weekdayOf, weeksOf, type CalendarDate } from './dates';
import { commitChoice } from '../internal/commitChoice';
import { dataOf } from '../internal/data';
import { useToday } from '../internal/clock';

export type { CalendarDate } from './dates';

/** A day of the week, 1 for Monday to 7 for Sunday, as the environment's `firstWeekday` counts it. */
export type CalendarWeekday = Weekday;

export interface CalendarRange {
  start: CalendarDate | null;
  end: CalendarDate | null;
}

export type CalendarSelection =
  | {
      /** `day` chooses one day; `range` a span of days, from a first press to a second. @default 'day' */
      selection?: 'day';
      /** A View-local cell the control reads and writes. */
      bind: Local<CalendarDate> | Local<CalendarDate | null>;
      value?: never;
      onChange?: (value: CalendarDate) => void;
    }
  | {
      selection?: 'day';
      bind?: never;
      /** The chosen day, or `null`. */
      value: CalendarDate | null;
      /** Runs with the pressed day. */
      onChange: (value: CalendarDate) => void;
    }
  | {
      selection: 'range';
      bind: Local<CalendarRange>;
      value?: never;
      onChange?: (range: CalendarRange) => void;
    }
  | {
      selection: 'range';
      bind?: never;
      /** The chosen span. A first press sets `start` and clears `end`; a second sets `end`, the earlier day first. */
      value: CalendarRange;
      onChange: (range: CalendarRange) => void;
    };

export type CalendarMonthButtons = 'both' | 'previous' | 'next';

export type CalendarProps = CalendarSelection & {
  /** Names the calendar for assistive tech: "Due date", "Stay". */
  label: string;
  /** The month shown, as `YYYY-MM`; pass it with `onMonthChange` to control it. By default the chosen day's month, else today's. */
  month?: string;
  onMonthChange?: (month: string) => void;
  /** The earliest and latest day that can be chosen. */
  min?: CalendarDate;
  max?: CalendarDate;
  /** Days that cannot be chosen, besides those outside `min` and `max`: closed weekdays (1 = Monday … 7 = Sunday) and up to 366 taken dates, as on `DateInput`. For more, pass the shown months' dates, following `month` and `onMonthChange`. */
  disabledDays?: DisabledDays;
  /** The day marked as today, and the month shown when nothing is chosen. By default the page's day, in its time zone. */
  today?: CalendarDate;
  /** Which month buttons it shows; paired months show previous on the first and next on the second, and both still page by keyboard. @default 'both' */
  monthButtons?: CalendarMonthButtons;
  /** The week's first day, 1 is Monday to 7 is Sunday, for a week that is the app's own (a school timetable). @default the user's first weekday */
  firstWeekday?: CalendarWeekday;
  /** Shows each week's ISO 8601 number before it, for plans counted in weeks. @default false */
  hasWeekNumbers?: boolean;
  /** With `selection="range"`: the fewest days a span may cover, both ends counted; once a span is started, days that would make it shorter cannot be chosen. */
  minRangeSpan?: number;
  /** With `selection="range"`: the most days a span may cover, both ends counted. */
  maxRangeSpan?: number;
  className?: string;
  /** On the calendar; a day is `<id>-<YYYY-MM-DD>`, the month buttons `<id>-previous` and `<id>-next`, the title `<id>-title`; choosing a month, a month is `<id>-<YYYY-MM>`. */
  'data-testid'?: string;
};

/**
 * A month of days to choose one day or a span from, drawn in the page. Its words follow the page's
 * language and its weeks start on the user's first weekday.
 */
export function Calendar(props: CalendarProps) {
  const { label, min, max, disabledDays, hasWeekNumbers = false, minRangeSpan, maxRangeSpan, className, monthButtons: buttons = 'both', 'data-testid': testId } = props;
  const userFirst = useEnv().firstWeekday;
  // `weekdayOf` counts 0 = Sunday.
  const firstDay = (props.firstWeekday ?? userFirst ?? 7) % 7;
  const now = props.today ?? useToday().date;
  const span = props.selection === 'range' ? (props.bind ? props.bind.value : props.value) : undefined;
  const day = props.selection === 'range' ? null : props.bind ? props.bind.value : props.value;
  const anchor = span ? span.start : day;
  // The month follows the value when it changes from outside (a preset, a late load), not on the person's own choice.
  // `sent` is the person's pick until its own render arrives; `undefined` after, so a later value equal to it still counts as outside.
  const seen = useRef<{ anchor: CalendarDate | null; sent: CalendarDate | null | undefined; outside: number; month: string }>({ anchor, sent: undefined, outside: 0, month: (isDate(anchor) ? anchor : now).slice(0, 7) });
  if (anchor !== seen.current.anchor) {
    if (anchor !== seen.current.sent && isDate(anchor)) seen.current = { ...seen.current, outside: seen.current.outside + 1, month: anchor.slice(0, 7) };
    seen.current.anchor = anchor;
    seen.current.sent = undefined;
  }
  const chooseDay = (next: CalendarDate) => {
    if (props.selection === 'range') return;
    seen.current.sent = next;
    commitChoice(props.bind, next, props.onChange);
  };
  const chooseSpan = (next: CalendarRange) => {
    if (props.selection !== 'range') return;
    seen.current.sent = next.start;
    if (props.bind) props.bind.set(next);
    props.onChange?.(next);
  };
  const own = useLocal({ month: seen.current.month, outside: 0 });
  const shown = props.month ?? (own.value.outside === seen.current.outside ? own.value.month : seen.current.month);
  const [year, month] = [Number(shown.slice(0, 4)), Number(shown.slice(5, 7))];
  const show = (next: string) => {
    own.set({ month: next, outside: seen.current.outside });
    props.onMonthChange?.(next);
  };
  const go = (by: number) => {
    const [nextYear, nextMonth] = shiftMonth(year, month, by);
    show(toDate(nextYear, nextMonth, 1).slice(0, 7));
  };
  // The title opens a year of months to jump to; choosing one shows its days again.
  const picking = useLocal(false);
  const pickYear = useLocal(year);
  const [start, end] = span ? [span.start, span.end] : [day, day];
  const press = (date: CalendarDate) => {
    if (!span) return chooseDay(date);
    const { start: from, end: to } = span;
    // A span in progress is finished, the earlier day first; a finished or empty one starts over.
    if (from !== null && to === null) return chooseSpan(date < from ? { start: date, end: from } : { start: from, end: date });
    return chooseSpan({ start: date, end: null });
  };
  // A row's week is the week of its Thursday, found from any day in the row by its column.
  const weekNumber = (week: (number | null)[]) => {
    const column = week.findIndex(each => each !== null);
    const thursdayColumn = (4 - firstDay + 7) % 7;
    return isoWeekOf(dayNumber(toDate(year, month, week[column] as number)) + thursdayColumn - column, year);
  };
  const ordered = Array.from({ length: 7 }, (_, index) => weekdayInitial((firstDay + index) % 7));
  const title = liuliText('@liuli.calendar.title', { monthName: monthName(month), year: String(year) });
  // While a span is started, the days that would end it too short or too long.
  const pending = span && span.start !== null && span.end === null ? dayNumber(span.start) : null;
  if ((disabledDays?.dates?.length ?? 0) > 366) throw Error('Calendar: disabledDays takes up to 366 dates; pass the shown months\' dates');
  const isRuledOut = (date: CalendarDate) => disabledDays !== undefined
    && ((disabledDays.weekdays?.includes((weekdayOf(...parts(date)) || 7) as Weekday) ?? false) || (disabledDays.dates?.includes(date) ?? false));
  const isTooShortOrLong = (date: CalendarDate) => {
    if (pending === null) return false;
    const days = Math.abs(dayNumber(date) - pending) + 1;
    return (minRangeSpan !== undefined && days < minRangeSpan) || (maxRangeSpan !== undefined && days > maxRangeSpan);
  };
  const hidden = (date: CalendarDate) => (min !== undefined && date < min) || (max !== undefined && date > max) || isRuledOut(date) || isTooShortOrLong(date);
  const [previous, following] = [shiftMonth(year, month, -1), shiftMonth(year, month, 1)];
  // A month wholly outside the range is not paged to, by the buttons or by a swipe or key on the grid.
  const [hasPrevious, hasNext] = [min === undefined || toDate(previous[0], previous[1], 31) >= min, max === undefined || toDate(following[0], following[1], 1) <= max];
  const isMonthOff = (y: number, m: number) => (min !== undefined && toDate(y, m, 31) < min) || (max !== undefined && toDate(y, m, 1) > max);
  const shownYear = pickYear.value;
  const [hasPreviousYear, hasNextYear] = [min === undefined || String(shownYear - 1) >= min.slice(0, 4), max === undefined || String(shownYear + 1) <= max.slice(0, 4)];
  const titleButton = (
    <button
      aria-expanded={picking.value}
      onClick={() => { pickYear.set(year); picking.set(!picking.value); }}
      data-testid={testId && `${testId}-title`}
      className={r.titleButton.base}
    >
      <text role="status" className={r.title.base}>{picking.value ? String(shownYear) : title}</text>
      <Icon name={picking.value ? 'chevron-up' : 'chevron-down'} size="sm" className={r.titleChevron.base} />
    </button>
  );
  if (picking.value) {
    const months = Array.from({ length: 12 }, (_, index) => index + 1);
    const thisMonth = now.slice(0, 7);
    return (
      <view role="group" aria-label={label} data-testid={testId} {...dataOf(props)} className={cx(r.root.base, className)}>
        <view className={r.header.base}>
          {titleButton}
          <view className={r.spacer.base} />
          <IconButton label={liuliText('@liuli.calendar.previousYear')} icon="chevron-start" size="sm" disabled={!hasPreviousYear} onClick={() => pickYear.set(shownYear - 1)} data-testid={testId && `${testId}-previous`} />
          <IconButton label={liuliText('@liuli.calendar.nextYear')} icon="chevron-end" size="sm" disabled={!hasNextYear} onClick={() => pickYear.set(shownYear + 1)} data-testid={testId && `${testId}-next`} />
        </view>
        <view role="grid" aria-label={String(shownYear)} onPageTurn={({ direction }) => { if (direction === 'next' ? hasNextYear : hasPreviousYear) pickYear.set(shownYear + (direction === 'next' ? 1 : -1)); }} className={r.monthGrid.base}>
          {[0, 1, 2, 3].map(row => (
            <view key={String(row)} role="row" className={r.monthRow.base}>
              {months.slice(row * 3, row * 3 + 3).map(m => {
                const key = toDate(shownYear, m, 1).slice(0, 7);
                const selected = key === shown;
                return (
                  <button
                    key={key}
                    role="gridcell"
                    aria-label={liuliText('@liuli.calendar.title', { monthName: monthName(m), year: String(shownYear) })}
                    aria-selected={selected}
                    disabled={isMonthOff(shownYear, m)}
                    onClick={() => { show(key); picking.set(false); }}
                    data-testid={testId && `${testId}-${key}`}
                    className={cx(r.month.base, selected ? r.month.selected : r.month.idle, !selected && key === thisMonth && r.month.current)}
                  >
                    <text className={cx(r.monthLabel.base, selected && r.monthLabel.selected)}>{monthName(m)}</text>
                  </button>
                );
              })}
            </view>
          ))}
        </view>
      </view>
    );
  }
  const previousButton = (
    <IconButton
      label={liuliText('@liuli.calendar.previousMonth')}
      icon="chevron-start"
      size="sm"
      disabled={!hasPrevious}
      onClick={() => go(-1)}
      data-testid={testId && `${testId}-previous`}
    />
  );
  return (
    <view role="group" aria-label={label} data-testid={testId} {...dataOf(props)} className={cx(r.root.base, className)}>
      <view className={r.header.base}>
        {/* The first of a pair pages back from its start edge, so the pair's two buttons sit at its outer edges. */}
        {buttons === 'previous' && previousButton}
        {titleButton}
        <view className={r.spacer.base} />
        {buttons === 'both' && previousButton}
        {buttons !== 'previous' && (
          <IconButton
            label={liuliText('@liuli.calendar.nextMonth')}
            icon="chevron-end"
            size="sm"
            disabled={!hasNext}
            onClick={() => go(1)}
            data-testid={testId && `${testId}-next`}
          />
        )}
      </view>
      <view role="grid" aria-label={title} onPageTurn={({ direction }) => { if (direction === 'next' ? hasNext : hasPrevious) go(direction === 'next' ? 1 : -1); }} className={r.grid.base}>
        <view aria-hidden className={r.week.base}>
          {hasWeekNumbers && <view className={r.weekNumber.base} />}
          {ordered.map((name, index) => <text key={String(index)} className={r.weekday.base}>{name}</text>)}
        </view>
        {weeksOf(year, month, firstDay).map((week, row) => (
          <view key={String(row)} role="row" className={r.week.base}>
            {hasWeekNumbers && <text aria-hidden className={r.weekNumber.base}>{String(weekNumber(week))}</text>}
            {week.map((day, column) => {
              if (day === null) return <view key={`blank-${column}`} className={r.slot.base} />;
              const date = toDate(year, month, day);
              const isStart = date === start;
              const isEnd = date === end;
              const selected = isStart || isEnd;
              const isSpan = start !== null && end !== null && start !== end;
              const isBetween = isSpan && date > start && date < end;
              return (
                <view key={date} className={cx(r.slot.base, isBetween && r.slot.between)}>
                  {isSpan && selected && <view aria-hidden className={cx(r.band.base, isStart ? r.band.start : r.band.end)} />}
                  <button
                    role="gridcell"
                    aria-label={liuliText('@liuli.calendar.day', {
                      weekdayName: weekdayName(weekdayOf(year, month, day)), day, monthName: monthName(month), year: String(year),
                    })}
                    aria-current={date === now ? 'date' : undefined}
                    aria-selected={selected || isBetween}
                    disabled={hidden(date)}
                    onClick={() => press(date)}
                    data-testid={testId && `${testId}-${date}`}
                    className={cx(r.day.base, selected ? r.day.selected : r.day.idle, !selected && date === now && r.day.today)}
                  >
                    <text className={cx(r.dayLabel.base, selected && r.dayLabel.selected)}>{String(day)}</text>
                  </button>
                </view>
              );
            })}
          </view>
        ))}
      </view>
    </view>
  );
}
