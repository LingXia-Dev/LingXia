<!-- Generated from the doc file by scripts/generate.mjs; do not edit. -->

# Schedule

A day, a week or a month of events, placed by their time. Status: preview.

```ts
import { Schedule } from '@liulidesign/core/Schedule';
```

Schedule shows events across time: a team's week, a room's bookings, a month of shifts. A day or a week puts hours down the start and days across; each event is a tinted block from its start to its end, side by side with those it overlaps, and whole-day events sit in a row above. A month lists each day's first events and how many more. Events are wall time, `YYYY-MM-DDTHH:mm` or `YYYY-MM-DD`, as the page shows them. Today and the minute now are the page's, in its time zone, renewed as the clock turns, unless the page passes `today`. With `onEventClick` each event is a button; with `onCreate`, empty time is a place to start one.

## Examples

### A list on a phone, the week on a wider screen: tap an event to open it, or empty time to start one

```tsx
import { Said } from '../example';
import { Schedule, type ScheduleEntry } from '@liulidesign/core/Schedule';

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
```

### A month: each day's first two events and how many more

```tsx
import { useLocal } from '@lingxia/view';
import { Said } from '../example';
import { Schedule, type ScheduleEntry, type ScheduleView } from '@liulidesign/core/Schedule';

const today = '2026-03-04';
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
```

### The week as a list, the view a phone opens on

```tsx
import { Said } from '../example';
import { Schedule, type ScheduleEntry } from '@liulidesign/core/Schedule';

const today = '2026-03-04';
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
```

### One day, read only

```tsx
import { Schedule, type ScheduleEntry } from '@liulidesign/core/Schedule';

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

/** One day, read only. */
export function Day() {
  return <Schedule label="Wednesday" events={events} today={today} now={now} defaultView="day" views={['day']} hours={[9, 17]} data-testid="day" />;
}
```

## Props

| Prop | Type | Default | Description |
| --- | --- | --- | --- |
| `label` (required) | `string` |  | Names the schedule for assistive tech: "Team calendar". |
| `events` (required) | `readonly ScheduleEntry[]` |  |  |
| `today` | `string` |  | The day marked as today, and the one shown first. By default the page's day, in its time zone, renewed as it turns. |
| `now` | `number` |  | Today's minute now, 0 to 1439, for the line across today. By default the page's, renewed each minute, unless `today` is given. |
| `view` | `ScheduleView` |  | The view shown; pass it with `onViewChange` to control it. |
| `onViewChange` | `((view: ScheduleView) => void)` |  |  |
| `defaultView` | `ScheduleView` |  | By default `list` on a compact screen, else `week`. |
| `views` | `readonly ScheduleView[]` | `['day', 'week', 'month', 'list']` | The views offered; one hides the switch. |
| `date` | `string` |  | A day in the span shown; pass it with `onDateChange` to control it. By default today. |
| `onDateChange` | `((date: string) => void)` |  |  |
| `hours` | `readonly [number, number]` | `[8, 20]` | The hours a day or week shows, from the first to the last; it grows to hold any event outside them. |
| `firstWeekday` | `Weekday` | `the user's first weekday` | The week's first day, 1 is Monday to 7 is Sunday. |
| `onEventClick` | `((id: string) => void)` |  | Makes each event a button; runs with its id. |
| `onCreate` | `((start: string) => void)` |  | Makes empty time a place to start an event: runs with the half hour tapped, `YYYY-MM-DDTHH:mm`, or in a month with the day. |
| `className` | `string` |  |  |
| `data-testid` | `string` |  | On the schedule; an event is `<id>-event-<event id>`, a day's column `<id>-day-<YYYY-MM-DD>`, the buttons `<id>-previous`, `<id>-next`, `<id>-today`. |

## ScheduleEntry props

| Prop | Type | Default | Description |
| --- | --- | --- | --- |
| `id` (required) | `string` |  | Unique among the events; `onEventClick` runs with it. |
| `title` (required) | `string` |  |  |
| `start` (required) | `string` |  | `YYYY-MM-DDTHH:mm`, or `YYYY-MM-DD` for an event that takes whole days. |
| `end` (required) | `string` |  | In the same form: the minute it is over, or a whole-day event's last day. |
| `hue` | `Hue` | `1` | Its colour, one of the eight hues; events of one kind share one. |
| `detail` | `string` |  | A second line: a place, a room. |

## Anatomy

| Part | Element | Required | Description |
| --- | --- | --- | --- |
| root | `<view>` | yes | The schedule, a group named by `label`. |
| header | `<view>` | yes | The span shown, as a heading, and the buttons to the span before and after. |
| controls | `<view>` | yes | The switch between the views offered, and the button back to today. |
| heads | `<view>` | no | In a day or a week: each day's short name and number, today's filled. Hidden from assistive tech, since each event names its day. |
| allDay | `<view>` | no | The row of whole-day events above the hours, when there are any. |
| gutter | `<view>` | no | The hours down the start. |
| column | `<view>` | no | A day's column of hours; with `onCreate`, a tap on empty time starts an event at that half hour. |
| event | `<button>` | yes | An event: its title, and its start once it is tall enough. Named by its title, day, times and detail. |
| now | `<view>` | no | A line across today at the minute now. |
| cell | `<view>` | no | In a month: a day, its number and its first events; with `onCreate`, the number is a button that starts one. |
| more | `<text>` | no | How many more events a month's day has than it lists. |
| agendaDay | `<view>` | no | In a list: a day that has events, under its heading; today's in the accent. |
| agendaItem | `<button>` | no | In a list: an event as a row, its start over its end (or "All day") at the start, its title and detail after. |
| agendaEmpty | `<text>` | no | In a list: what a week without events says. |

## What an app may override

- `className`: classes merged after the recipe's, so they win.
- The recipe, `scheduleRecipe` from `@liulidesign/core/Schedule/recipe`: the classes of each part, to style an element of your own to match. The component does not read a changed copy.
- Scale tokens it reads, set in the app's stylesheet under `@theme`: `--text-caption`, `--text-footnote`, `--text-body`, `--text-callout`, `--radius-segment`.
- Colour roles it paints with, set by the theme pack: `accent`, `accent-solid`, `danger`, `focus`, `hue-1`, `hue-1-soft`, `hue-2`, `hue-2-soft`, `hue-3`, `hue-3-soft`, `hue-4`, `hue-4-soft`, `hue-5`, `hue-5-soft`, `hue-6`, `hue-6-soft`, `hue-7`, `hue-7-soft`, `hue-8`, `hue-8-soft`, `line`, `on-accent-solid`, `text`, `text-faint`, `text-muted`.

## Accessibility

- Pattern: none.
- Name: label.
- Description: none.
- Tab: To the previous and next buttons, the views, Today, then each event in order of time.
- Enter or Space on an event: Runs onEventClick.
- Enter or Space on a month's day: With onCreate: starts an event on that day.
- Each event is read as its title, its day and times in the page's language, and its detail.
- Starting an event at a time of day is by pointer; by keyboard, a month's day starts one on that day.

| Contrast | Pair | Minimum | Light | Dark |
| --- | --- | --- | --- | --- |
| event title | `text` on `hue-1-soft` | 4.5:1 | 14.25:1 | 11.24:1 |
| hour labels | `text-muted` on `surface` | 4.5:1 | 5.89:1 | 6.64:1 |
| today's number | `on-accent-solid` on `accent-solid` | 4.5:1 | 5.62:1 | 4.80:1 |

Ratios are computed from @lingxia/view/theme and rounded down.

## Guidance

- Do: Leave `today` and `now` to the clock, in the page's time zone; pass `today` only to show a day other than the real one.
- Do: Give events of one kind one hue, so the week reads at a glance.
- Don't: Use it to choose a date; use a Calendar or a DateInput.
- Don't: Pass instants: convert them to the page's wall time first, with `dateParts`.

## Limits

- An event that crosses midnight is drawn on each day it touches.
- Whole-day events take a row each in their days; they are not drawn as one bar across the week.
- At a phone's width a week's columns are narrow, and titles break inside words; a phone opens on the list unless `view` or `defaultView` says otherwise.

Related: Calendar, DateInput, Timestamp.
