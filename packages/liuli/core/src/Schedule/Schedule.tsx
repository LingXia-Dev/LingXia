import { cx, useEnv, useLocal, type Child, type PointerInputEvent, type ViewStyle } from '@lingxia/view';
import { Button } from '../Button/Button';
import { IconButton } from '../IconButton/IconButton';
import { SegmentedControl } from '../SegmentedControl/SegmentedControl';
import { addDays, dayNumber, parts, toDate, weekdayOf, weeksOf, type CalendarDate } from '../Calendar/dates';
import type { CalendarWeekday } from '../Calendar/Calendar';
import type { Hue } from '../hue';
import { liuliText, monthName } from '../i18n/text';
import { dataOf } from '../internal/data';
import { useToday } from '../internal/clock';
import { scheduleRecipe as r } from './Schedule.recipe';

/** An event on the schedule, in wall time: it carries no time zone, as the page shows it. */
export interface ScheduleEntry {
  /** Unique among the events; `onEventClick` runs with it. */
  id: string;
  title: string;
  /** `YYYY-MM-DDTHH:mm`, or `YYYY-MM-DD` for an event that takes whole days. */
  start: string;
  /** In the same form: the minute it is over, or a whole-day event's last day. */
  end: string;
  /** Its color, one of the eight hues; events of one kind share one. @default 1 */
  hue?: Hue;
  /** A second line: a place, a room. */
  detail?: string;
}

/** `list` is an agenda: the week's events under their days, for a narrow screen. */
export type ScheduleView = 'day' | 'week' | 'month' | 'list';

export interface ScheduleProps {
  /** Names the schedule for assistive tech: "Team calendar". */
  label: string;
  events: readonly ScheduleEntry[];
  /** The day marked as today, and the one shown first. By default the page's day, in its time zone, renewed as it turns. */
  today?: CalendarDate;
  /** Today's minute now, 0 to 1439, for the line across today. By default the page's, renewed each minute, unless `today` is given. */
  now?: number;
  /** The view shown; pass it with `onViewChange` to control it. */
  view?: ScheduleView;
  onViewChange?: (view: ScheduleView) => void;
  /** By default `list` on a compact screen, else `week`. */
  defaultView?: ScheduleView;
  /** The views offered; one hides the switch. @default ['day', 'week', 'month', 'list'] */
  views?: readonly ScheduleView[];
  /** A day in the span shown; pass it with `onDateChange` to control it. By default today. */
  date?: CalendarDate;
  onDateChange?: (date: CalendarDate) => void;
  /** The hours a day or week shows, from the first to the last; it grows to hold any event outside them. @default [8, 20] */
  hours?: readonly [number, number];
  /** The week's first day, 1 is Monday to 7 is Sunday. @default the user's first weekday */
  firstWeekday?: CalendarWeekday;
  /** Makes each event a button; runs with its id. */
  onEventClick?: (id: string) => void;
  /** Makes empty time a place to start an event: runs with the half hour tapped, `YYYY-MM-DDTHH:mm`, or in a month with the day. */
  onCreate?: (start: string) => void;
  className?: string;
  /** On the schedule; an event is `<id>-event-<event id>`, a day's column `<id>-day-<YYYY-MM-DD>`, the buttons `<id>-previous`, `<id>-next`, `<id>-today`. */
  'data-testid'?: string;
}

interface Placed {
  event: ScheduleEntry;
  /** Minutes from the day's midnight, clipped to the day. */
  from: number;
  to: number;
  column: number;
  columns: number;
}

// An event shows its time from this long: two lines fit in the recipe's `h-12` hour from fifty minutes.
const timedFrom = 50;
// A month cell lists this many events, then how many more.
const listed = 2;

const dayOf = (text: string) => text.slice(0, 10);
const isTimed = (event: ScheduleEntry) => event.start.length > 10;
const minuteOf = (text: string) => (text.length > 10 ? Number(text.slice(11, 13)) * 60 + Number(text.slice(14, 16)) : 0);
/** Minutes from `day`'s midnight to `text`. */
const minutesFrom = (day: CalendarDate, text: string) => (dayNumber(dayOf(text)) - dayNumber(day)) * 1440 + minuteOf(text);
const two = (value: number) => String(value).padStart(2, '0');

/** A day's timed events with their minutes on it, side by side where they overlap: each takes a column of its cluster. */
function placeOn(day: CalendarDate, events: readonly ScheduleEntry[]): Placed[] {
  const on = events.filter(isTimed).flatMap(event => {
    const [from, to] = [Math.max(0, minutesFrom(day, event.start)), Math.min(1440, minutesFrom(day, event.end))];
    // Drawn at least half an hour tall, so a short event can still be read and pressed.
    return to > from || (from === to && dayOf(event.start) === day) ? [{ event, from, to: Math.max(to, from + 30), column: 0, columns: 1 }] : [];
  }).sort((a, b) => a.from - b.from || b.to - a.to);
  let cluster: Placed[] = [];
  let ends: number[] = [];
  let reach = -1;
  const close = () => { for (const each of cluster) each.columns = ends.length; };
  for (const each of on) {
    if (each.from >= reach) { close(); cluster = []; ends = []; }
    const free = ends.findIndex(end => end <= each.from);
    each.column = free >= 0 ? free : ends.length;
    ends[each.column] = each.to;
    cluster.push(each);
    reach = Math.max(reach, each.to);
  }
  close();
  return on;
}

const formats = new Map<string, Intl.DateTimeFormat>();
/** A day or a time of day written in `language`; days and times are wall time, so they are written in UTC. */
function writer(language: string, options: Intl.DateTimeFormatOptions) {
  const key = `${language}|${JSON.stringify(options)}`;
  if (!formats.has(key)) formats.set(key, new Intl.DateTimeFormat(language, { ...options, timeZone: 'UTC' }));
  const format = formats.get(key)!;
  return (date: CalendarDate, minute = 0) => {
    const [year, month, day] = parts(date);
    return format.format(Date.UTC(year, month - 1, day, Math.floor(minute / 60), minute % 60));
  };
}

/** A day, a week or a month of events: hours down the start and days across, or the month's weeks. */
export function Schedule(props: ScheduleProps) {
  const {
    label, events, today: givenToday, now: givenNow, defaultView: givenDefault, views = ['day', 'week', 'month', 'list'], hours = [8, 20], onEventClick, onCreate, className, 'data-testid': testId,
  } = props;
  const { language, firstWeekday: userFirst, sizeClass } = useEnv();
  const defaultView = givenDefault ?? (sizeClass === 'compact' ? 'list' : 'week');
  const clock = givenToday === undefined ? useToday() : undefined;
  const today = givenToday ?? clock!.date;
  const now = givenNow ?? clock?.minute;
  const ownView = useLocal<ScheduleView>(defaultView);
  const view = props.view ?? ownView.value;
  const setView = (next: ScheduleView) => { ownView.set(next); props.onViewChange?.(next); };
  const ownDate = useLocal<CalendarDate>(today);
  const date = props.date ?? ownDate.value;
  const setDate = (next: CalendarDate) => { ownDate.set(next); props.onDateChange?.(next); };
  // `weekdayOf` counts 0 = Sunday.
  const firstDay = (props.firstWeekday ?? userFirst ?? 7) % 7;
  const [year, month, dayOfMonth] = parts(date);
  const weekStart = addDays(date, -((weekdayOf(year, month, dayOfMonth) - firstDay + 7) % 7));
  const days = view === 'day' ? [date] : Array.from({ length: 7 }, (_, index) => addDays(weekStart, index));

  const shortDay = writer(language, { weekday: 'short' });
  const longDay = writer(language, { weekday: 'long', month: 'long', day: 'numeric' });
  const monthDay = writer(language, { month: 'short', day: 'numeric' });
  const timeOf = writer(language, { hour: 'numeric', minute: '2-digit' });
  const hourOf = writer(language, { hour: 'numeric' });
  const when = (event: ScheduleEntry) => {
    if (!isTimed(event)) return dayOf(event.end) > dayOf(event.start) ? `${longDay(dayOf(event.start))} – ${longDay(dayOf(event.end))}` : longDay(dayOf(event.start));
    const sameDay = dayOf(event.end) === dayOf(event.start);
    return `${longDay(dayOf(event.start))}, ${timeOf(dayOf(event.start), minuteOf(event.start))} – ${sameDay ? '' : `${longDay(dayOf(event.end))}, `}${timeOf(dayOf(event.end), minuteOf(event.end))}`;
  };
  const nameOf = (event: ScheduleEntry) => [event.title, when(event), event.detail].filter(Boolean).join(', ');

  const step = (by: number) => setDate(view === 'month'
    ? toDate(...(() => { const index = year * 12 + month - 1 + by; return [Math.floor(index / 12), (index % 12) + 1] as const; })(), 1)
    : addDays(date, by * (view === 'day' ? 1 : 7)));
  const title = view === 'month'
    ? liuliText('@liuli.calendar.title', { monthName: monthName(month), year: String(year) })
    : view === 'day' ? longDay(date) : `${monthDay(days[0])} – ${monthDay(days[6])}`;
  const [previousLabel, nextLabel] = ({
    day: ['@liuli.schedule.previousDay', '@liuli.schedule.nextDay'],
    week: ['@liuli.schedule.previousWeek', '@liuli.schedule.nextWeek'],
    month: ['@liuli.calendar.previousMonth', '@liuli.calendar.nextMonth'],
    list: ['@liuli.schedule.previousWeek', '@liuli.schedule.nextWeek'],
  } as const)[view];

  const header = (
    <view className={r.header.base}>
      <text role="heading" aria-level={2} className={r.title.base}>{title}</text>
      <IconButton label={liuliText(previousLabel)} icon="chevron-start" size="sm" onClick={() => step(-1)} data-testid={testId && `${testId}-previous`} />
      <IconButton label={liuliText(nextLabel)} icon="chevron-end" size="sm" onClick={() => step(1)} data-testid={testId && `${testId}-next`} />
    </view>
  );
  const controls = (
    <view className={r.controls.base}>
      {views.length > 1 && (
        <SegmentedControl label={liuliText('@liuli.schedule.view')} size="sm" width="content" value={view} onChange={next => setView(next as ScheduleView)}
          items={views.map(each => ({ value: each, label: liuliText(`@liuli.schedule.${each}`) }))} />
      )}
      <Button label={liuliText('@liuli.schedule.today')} size="sm" variant="ghost" onClick={() => setDate(today)} data-testid={testId && `${testId}-today`} />
    </view>
  );

  // An event over several days shown carries its test id on the first of them.
  const weeks = weeksOf(year, month, firstDay);
  const firstCell = addDays(toDate(year, month, 1), -weeks[0].findIndex(each => each !== null));
  const firstShown = view === 'month' ? firstCell : days[0];
  const eventButton = (event: ScheduleEntry, day: CalendarDate, className: string, style?: ViewStyle, body?: Child) => {
    const hue = event.hue ?? 1;
    const look = cx(className, r.event.bar[hue], r.event.tint[hue]);
    const content = body ?? <text className={r.eventTitle.base}>{event.title}</text>;
    const id = testId && day === (dayOf(event.start) > firstShown ? dayOf(event.start) : firstShown) ? `${testId}-event-${event.id}` : undefined;
    return onEventClick
      ? <button key={event.id} aria-label={nameOf(event)} onClick={() => onEventClick(event.id)} data-testid={id} className={cx(look, r.event.pressable)} style={style}>{content}</button>
      : <view key={event.id} role="listitem" aria-label={nameOf(event)} data-testid={id} className={look} style={style}>{content}</view>;
  };

  if (view === 'month') {
    const ordered = Array.from({ length: 7 }, (_, index) => (firstDay + index) % 7);
    const onDay = (day: CalendarDate) => events.filter(event => dayOf(event.start) <= day && (isTimed(event) ? dayOf(event.end) >= day && !(dayOf(event.end) === day && minuteOf(event.end) === 0 && dayOf(event.start) !== day) : dayOf(event.end) >= day))
      .sort((a, b) => Number(isTimed(a)) - Number(isTimed(b)) || a.start.localeCompare(b.start));
    return (
      <view role="group" aria-label={label} data-testid={testId} {...dataOf(props)} className={cx(r.root.base, className)}>
        {header}
        {controls}
        <view aria-hidden className={r.weekdays.base}>
          {ordered.map(weekday => <text key={String(weekday)} className={r.weekday.base}>{shortDay(addDays('2026-01-04', weekday))}</text>)}
        </view>
        <view role={onEventClick ? undefined : 'list'} aria-label={onEventClick ? undefined : title}>
          {weeks.map((_, week) => (
            <view key={String(week)} className={r.week.base}>
              {Array.from({ length: 7 }, (__, column) => {
                const day = addDays(firstCell, week * 7 + column);
                const isOutside = day.slice(0, 7) !== date.slice(0, 7);
                const isToday = day === today;
                const dayEvents = onDay(day);
                const number = <text className={cx(r.cellNumber.base, isOutside && r.cellNumber.outside, isToday && r.cellNumber.today)}>{String(parts(day)[2])}</text>;
                return (
                  <view key={day} data-testid={testId && `${testId}-day-${day}`} className={cx(r.cell.base, isOutside && r.cell.outside)}>
                    {onCreate
                      ? <button aria-label={liuliText('@liuli.schedule.newOn', { day: longDay(day) })} onClick={() => onCreate(day)} className={cx(r.cellDay.base, r.cellDay.pressable, isToday && r.cellDay.today)}>{number}</button>
                      : <view aria-hidden className={cx(r.cellDay.base, isToday && r.cellDay.today)}>{number}</view>}
                    {dayEvents.slice(0, listed).map(event => eventButton(event, day, r.chip.base, undefined, <text className={r.chipTitle.base}>{event.title}</text>))}
                    {dayEvents.length > listed && <text aria-label={liuliText('@liuli.schedule.more', { count: dayEvents.length - listed })} className={r.more.base}>{`+${dayEvents.length - listed}`}</text>}
                  </view>
                );
              })}
            </view>
          ))}
        </view>
      </view>
    );
  }

  if (view === 'list') {
    // The week's days that hold events, each under its heading: whole-day events first, then by start.
    const onDay = (day: CalendarDate) => events.filter(event => dayOf(event.start) <= day && dayOf(event.end) >= day
      && !(isTimed(event) && dayOf(event.end) === day && minuteOf(event.end) === 0 && dayOf(event.start) !== day))
      .sort((a, b) => Number(isTimed(a)) - Number(isTimed(b)) || a.start.localeCompare(b.start));
    const listedDays = days.map(day => ({ day, list: onDay(day) })).filter(each => each.list.length > 0);
    // The start over the end; an event from an earlier day says when it ends, one running on shows its start alone.
    const span = (event: ScheduleEntry, day: CalendarDate): [string, string?] => {
      const [starts, ends] = [dayOf(event.start) === day, dayOf(event.end) === day];
      if (!isTimed(event) || (!starts && !ends)) return [liuliText('@liuli.schedule.allDay')];
      if (!starts) return [liuliText('@liuli.schedule.until', { time: timeOf(day, minuteOf(event.end)) })];
      return ends ? [timeOf(day, minuteOf(event.start)), timeOf(day, minuteOf(event.end))] : [timeOf(day, minuteOf(event.start))];
    };
    return (
      <view role="group" aria-label={label} data-testid={testId} {...dataOf(props)} className={cx(r.root.base, className)}>
        {header}
        {controls}
        {listedDays.length === 0 && <text className={r.agendaEmpty.base}>{liuliText('@liuli.schedule.noEvents')}</text>}
        {listedDays.map(({ day, list }) => (
          <view key={day} data-testid={testId && `${testId}-day-${day}`} className={r.agendaDay.base}>
            <text role="heading" aria-level={3} className={cx(r.agendaHead.base, day === today && r.agendaHead.today)}>{longDay(day)}</text>
            <view role={onEventClick ? undefined : 'list'} aria-label={onEventClick ? undefined : longDay(day)} className={r.agendaList.base}>
              {list.map(event => eventButton(event, day, r.agendaItem.base, undefined, [
                <view key="time" className={r.agendaTime.base}>
                  {span(event, day).map((line, index) => line !== undefined && <text key={String(index)} className={index ? r.agendaTime.end : r.agendaTime.start}>{line}</text>)}
                </view>,
                <view key="words" className={r.agendaWords.base}>
                  <text className={r.agendaTitle.base}>{event.title}</text>
                  {event.detail !== undefined && <text className={r.agendaDetail.base}>{event.detail}</text>}
                </view>,
              ]))}
            </view>
          </view>
        ))}
      </view>
    );
  }

  // The hours shown: those asked, widened to hold every event on the days shown.
  const placed = days.map(day => placeOn(day, events));
  const spans = placed.flat();
  const first = Math.min(hours[0], ...spans.map(each => Math.floor(each.from / 60)));
  const last = Math.max(hours[1], ...spans.map(each => Math.ceil(each.to / 60)));
  const [rangeFrom, rangeTo] = [first * 60, last * 60];
  const share = (minute: number) => `${((minute - rangeFrom) / (rangeTo - rangeFrom)) * 100}%` as const;
  const nowShown = now !== undefined && now >= rangeFrom && now <= rangeTo ? now : undefined;
  const allDay = days.map(day => events.filter(event => !isTimed(event) && dayOf(event.start) <= day && dayOf(event.end) >= day));
  const hasAllDay = allDay.some(list => list.length > 0);
  const create = (day: CalendarDate) => onCreate && {
    onPointer: (event: PointerInputEvent) => {
      if (event.phase !== 'up' || !(event.height > 0)) return;
      const minute = Math.max(rangeFrom, Math.min(rangeTo - 30, Math.floor((rangeFrom + (event.y / event.height) * (rangeTo - rangeFrom)) / 30) * 30));
      onCreate(`${day}T${two(Math.floor(minute / 60))}:${two(minute % 60)}`);
    },
  };

  return (
    <view role="group" aria-label={label} data-testid={testId} {...dataOf(props)} className={cx(r.root.base, className)}>
      {header}
      {controls}
      <view aria-hidden className={r.heads.base}>
        <view className={r.gutter.base} />
        {days.map(day => (
          <view key={day} className={r.head.base}>
            <text className={r.headDay.base}>{shortDay(day)}</text>
            <text className={cx(r.headNumber.base, day === today && r.headNumber.today)}>{String(parts(day)[2])}</text>
          </view>
        ))}
      </view>
      <view role={onEventClick ? undefined : 'list'} aria-label={onEventClick ? undefined : title} className={r.body.base}>
        {hasAllDay && (
          <view className={r.allDay.base}>
            <view className={r.gutter.base}><text aria-hidden className={r.gutterLabel.allDay}>{liuliText('@liuli.schedule.allDay')}</text></view>
            {days.map((day, index) => (
              <view key={day} className={r.column.allDay}>{allDay[index].map(event => eventButton(event, day, r.chip.base))}</view>
            ))}
          </view>
        )}
        <view className={r.frame.base}>
          <view aria-hidden className={r.gutter.base}>
            {Array.from({ length: last - first - 1 }, (_, index) => first + index + 1).map(hour => (
              <text key={String(hour)} className={r.gutterLabel.base} style={{ top: share(hour * 60) }}>{hourOf(today, hour * 60)}</text>
            ))}
          </view>
          <view className={r.grid.base}>
            {/* An hour row each, a theme step tall, gives the grid its height; the days lie over them. */}
            {Array.from({ length: last - first }, (_, index) => <view key={`h${first + index}`} aria-hidden className={r.hour.base} />)}
            <view className={r.days.base}>
              {days.map((day, index) => (
                <view key={day} {...create(day)} data-testid={testId && `${testId}-day-${day}`} className={r.column.base}>
                  {/* Under the events, so it never runs through a title; the dot over them still marks now. */}
                  {day === today && nowShown !== undefined && <view aria-hidden className={r.now.base} style={{ top: share(nowShown) }} />}
                  {placed[index].map(({ event, from, to, column, columns }) => {
                    // A week's columns are too narrow for the time; the day view has room.
                    const isTall = days.length === 1 && to - from >= timedFrom;
                    const body = [
                      <text key="title" className={r.eventTitle.base}>{event.title}</text>,
                      isTall && <text key="time" className={r.eventTime.base}>{timeOf(day, from)}</text>,
                    ];
                    return eventButton(event, day, r.event.base, {
                      top: share(Math.max(from, rangeFrom)), height: `${((Math.min(to, rangeTo) - Math.max(from, rangeFrom)) / (rangeTo - rangeFrom)) * 100}%` as const,
                      left: `${(column / columns) * 100}%` as const, width: `${100 / columns}%` as const,
                    }, body);
                  })}
                  {day === today && nowShown !== undefined && <view aria-hidden className={r.now.dot} style={{ top: share(nowShown) }} />}
                </view>
              ))}
            </view>
          </view>
        </view>
      </view>
    </view>
  );
}
