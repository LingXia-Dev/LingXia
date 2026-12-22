import { cx, useLocal } from '@lingxia/view';
import { Said } from '../example';
import { Schedule, type ScheduleEntry, type ScheduleView } from './Schedule';
import { scheduleRecipe } from './Schedule.recipe';

// A fixed week, so the picture is the same each time: today is Wednesday 4 March 2026, a quarter past two.
const today = '2026-03-04';
const now = 14 * 60 + 15;
const events: ScheduleEntry[] = [
  { id: 'standup-2', title: 'Stand-up', start: '2026-03-02T09:30', end: '2026-03-02T09:45', hue: 1 },
  { id: 'review', title: 'Design review', start: '2026-03-02T11:00', end: '2026-03-02T12:30', hue: 2, detail: 'Room 4' },
  { id: 'lunch', title: 'Team lunch', start: '2026-03-03T12:30', end: '2026-03-03T13:30', hue: 5 },
  { id: 'standup-4', title: 'Stand-up', start: '2026-03-04T09:30', end: '2026-03-04T09:45', hue: 1 },
  { id: 'planning', title: 'Sprint planning', start: '2026-03-04T10:00', end: '2026-03-04T12:00', hue: 3 },
  { id: 'interview', title: 'Interview', start: '2026-03-04T11:00', end: '2026-03-04T12:00', hue: 4 },
  { id: 'focus', title: 'Focus time', start: '2026-03-04T14:00', end: '2026-03-04T16:30', hue: 6 },
  { id: 'call', title: 'Supplier call', start: '2026-03-05T15:00', end: '2026-03-05T15:30', hue: 2 },
  { id: 'offsite', title: 'Team offsite', start: '2026-03-06', end: '2026-03-06', hue: 7 },
  { id: 'trip', title: 'Conference', start: '2026-03-11', end: '2026-03-13', hue: 8 },
  { id: 'demo', title: 'Demo day', start: '2026-03-19T16:00', end: '2026-03-19T17:00', hue: 3 },
];

/** The team's events: a list on a phone, the week on a wider screen. Tap an event to open it, or empty time in the week to start one. */
export function Week() {
  return (
    <Said>
      {say => (
        <Schedule label="Team calendar" events={events} today={today} now={now} hours={[9, 18]}
          onEventClick={id => say(`Opened ${events.find(event => event.id === id)?.title}`)} onCreate={start => say(`New event at ${start}`)} data-testid="team" />
      )}
    </Said>
  );
}

/** The same events as a month: each day lists its first two and how many more. */
export function Month() {
  const view = useLocal<ScheduleView>('month');
  return (
    <Said>
      {say => (
        <Schedule label="Team calendar" events={events} today={today} view={view.value} onViewChange={view.set}
          onEventClick={id => say(`Opened ${events.find(event => event.id === id)?.title}`)} onCreate={day => say(`New event on ${day}`)} data-testid="month" />
      )}
    </Said>
  );
}

/** The week as a list, under each day that has events: the view a phone opens on. */
export function Agenda() {
  return (
    <Said>
      {say => (
        <Schedule label="Team calendar" events={events} today={today} defaultView="list"
          onEventClick={id => say(`Opened ${events.find(event => event.id === id)?.title}`)} data-testid="agenda" />
      )}
    </Said>
  );
}

/** One day, read only. */
export function Day() {
  return <Schedule label="Wednesday" events={events} today={today} now={now} defaultView="day" views={['day']} hours={[9, 17]} data-testid="day" />;
}

export function Specimen() {
  // A day's hours are taller than a tile: two events against the hour rail, in the schedule's own event marks.
  const r = scheduleRecipe.event;
  return (
    <view className="w-36 flex-row gap-1.5">
      <view className="justify-between">
        {['9', '10', '11'].map(hour => <text key={hour} className="text-caption text-muted tabular-nums leading-none">{hour}</text>)}
      </view>
      <view className="grow basis-0 gap-1 border-s border-line ps-1">
        <view className={cx('h-7 justify-center rounded-e-segment border-s-3 px-1.5', r.bar[1], r.tint[1])}>
          <text className="text-caption font-semibold text-text truncate">Stand-up</text>
        </view>
        <view className={cx('h-11 justify-center rounded-e-segment border-s-3 px-1.5', r.bar[2], r.tint[2])}>
          <text className="text-caption font-semibold text-text truncate">Design review</text>
        </view>
      </view>
    </view>
  );
}
