<!-- Generated from the doc file by scripts/generate.mjs; do not edit. -->

# Calendar

A month of days in the page, to choose one day or a span. Status: preview.

```ts
import { Calendar } from '@liulidesign/core/Calendar';
```

Calendar draws a month in the page and lets people press a day, or two days for a span: a due date beside its task, the nights of a stay. Days are `YYYY-MM-DD` text. The chosen day is a filled circle, a span is a soft band between its ends, and today is ringed. Its words follow the page's language and its weeks start on the user's first weekday. For a date typed into a form, DateInput opens the platform's own picker.

## Examples

### One day

```tsx
import { useLocal } from '@lingxia/view';
import { Calendar } from '@liulidesign/core/Calendar';

const today = '2026-11-15';

/** One day: the chosen day is filled, today is ringed. */
export function Day() {
  const day = useLocal<string | null>('2026-11-19');
  return <Calendar label="Due date" bind={day} today={today} data-testid="due" />;
}
```

### A span of days

```tsx
import { useLocal } from '@lingxia/view';
import { Calendar, type CalendarRange } from '@liulidesign/core/Calendar';

const today = '2026-11-15';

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
```

### Days ruled out

```tsx
import { useLocal } from '@lingxia/view';
import { Calendar } from '@liulidesign/core/Calendar';

const today = '2026-11-15';

/** Days the app rules out stay in the grid, dimmed: here the weekends and a holiday. */
export function Weekdays() {
  const day = useLocal<string | null>(null);
  return <Calendar label="Appointment" bind={day} disabledDays={{ weekdays: [6, 7], dates: ['2026-12-25'] }} today={today} month="2026-12" data-testid="appointment" />;
}
```

### The app's own week

```tsx
import { useLocal } from '@lingxia/view';
import { Calendar } from '@liulidesign/core/Calendar';

const today = '2026-11-15';

/** A school timetable: its week runs Monday to Sunday wherever the user lives. */
export function MondayFirst() {
  const day = useLocal<string | null>('2026-11-16');
  return <Calendar label="Timetable" bind={day} firstWeekday={1} today={today} data-testid="timetable" />;
}
```

### Week numbers and a span of two to seven days

```tsx
import { useLocal } from '@lingxia/view';
import { Calendar, type CalendarRange } from '@liulidesign/core/Calendar';

const today = '2026-11-15';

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
```

## Props

| Prop | Type | Default | Description |
| --- | --- | --- | --- |
| `selection` | `"day" \| "range"` | `'day'` | `day` chooses one day; `range` a span of days, from a first press to a second. |
| `bind` | `Local<string \| null> \| Local<CalendarRange>` |  | A View-local cell the control reads and writes; use it or `value` with `onChange`. |
| `value` | `string \| CalendarRange \| null` |  | The chosen day, or `null`. The chosen span. A first press sets `start` and clears `end`; a second sets `end`, the earlier day first. |
| `onChange` | `((value: string) => void) \| ((range: CalendarRange) => void)` |  | Runs with the pressed day. |
| `label` (required) | `string` |  | Names the calendar for assistive tech: "Due date", "Stay". |
| `month` | `string` |  | The month shown, as `YYYY-MM`; pass it with `onMonthChange` to control it. By default the chosen day's month, else today's. |
| `onMonthChange` | `((month: string) => void)` |  |  |
| `min` | `string` |  | The earliest and latest day that can be chosen. |
| `max` | `string` |  |  |
| `disabledDays` | `DisabledDays` |  | Days that cannot be chosen, besides those outside `min` and `max`: closed weekdays (1 = Monday … 7 = Sunday) and up to 366 taken dates, as on `DateInput`. For more, pass the shown months' dates, following `month` and `onMonthChange`. |
| `today` | `string` |  | The day marked as today, and the month shown when nothing is chosen. By default the page's day, in its time zone. |
| `monthButtons` | `"both" \| "next" \| "previous"` | `'both'` | Which month buttons it shows; paired months show previous on the first and next on the second, and both still page by keyboard. |
| `firstWeekday` | `Weekday` | `the user's first weekday` | The week's first day, 1 is Monday to 7 is Sunday, for a week that is the app's own (a school timetable). |
| `hasWeekNumbers` | `boolean` | `false` | Shows each week's ISO 8601 number before it, for plans counted in weeks. |
| `minRangeSpan` | `number` |  | With `selection="range"`: the fewest days a span may cover, both ends counted; once a span is started, days that would make it shorter cannot be chosen. |
| `maxRangeSpan` | `number` |  | With `selection="range"`: the most days a span may cover, both ends counted. |
| `className` | `string` |  |  |
| `data-testid` | `string` |  | On the calendar; a day is `<id>-<YYYY-MM-DD>`, the month buttons `<id>-previous` and `<id>-next`, the title `<id>-title`; choosing a month, a month is `<id>-<YYYY-MM>`. |

- `bind` | `value` + `onChange`: props from one side only.

## CalendarRange props

| Prop | Type | Default | Description |
| --- | --- | --- | --- |
| `start` (required) | `string \| null` |  |  |
| `end` (required) | `string \| null` |  |  |

## Anatomy

| Part | Element | Required | Description |
| --- | --- | --- | --- |
| root | `<view>` | yes | The calendar, a group named by `label`. |
| header | `<view>` | yes | The month's title and the buttons to the previous and next month; while choosing a month, the year's. |
| titleButton | `<button>` | yes | The title as a button: it opens a year of months to jump to, and reports expanded while open. |
| title | `<text>` | yes | The month and year, announced when the month changes; the year while choosing a month. |
| titleChevron | `<vector>` | yes | The chevron after the title, down for the days and up for the months. |
| spacer | `<view>` | yes | Holds the month buttons at the header's end. |
| grid | `<view>` | yes | The weeks, a grid named by the month. |
| weekday | `<text>` | yes | The short weekday names over the columns; hidden from assistive tech, since each day is named in full. |
| slot | `<view>` | yes | A day's seventh of the row; it carries the band of a span. |
| day | `<button>` | yes | A day: a 40 px button, named in full, selected when chosen or inside the span. |
| monthGrid | `<view>` | no | While choosing a month: the year's twelve months, a grid named by the year. |
| monthRow | `<view>` | no | Three months of the year. |
| month | `<button>` | no | A month: a 44 px button named by month and year, selected for the month shown, ringed for this month, disabled when the range leaves it out. |
| monthLabel | `<text>` | no | The month's name. |

## What an app may override

- `className`: classes merged after the recipe's, so they win.
- The recipe, `calendarRecipe` from `@liulidesign/core/Calendar/recipe`: the classes of each part, to style an element of your own to match. The component does not read a changed copy.
- Scale tokens it reads, set in the app's stylesheet under `@theme`: `--text-caption`, `--text-body`, `--radius-control`.
- Colour roles it paints with, set by the theme pack: `accent-soft`, `accent-solid`, `accent-solid-hover`, `accent-solid-pressed`, `focus`, `line-strong`, `on-accent-solid`, `text`, `text-faint`, `text-muted`.

## Accessibility

- Pattern: none.
- Name: label.
- Description: none.
- States: selected (from value or bind, a day or a span); disabled (from min, max, disabledDays).
- Tab: To the title, the month buttons, then into the days as one stop.
- Enter or Space on the title: Opens the year's months; a month shows its days again.
- Arrow keys: A day along the week, a week up and down; days that cannot be chosen are passed over.
- Home and End: To the ends of the week.
- PageUp and PageDown: To the month before and after.
- Enter or Space: Chooses the day.
- Press target: md 40 px.
- Each day is named in full, "Thursday 19 November 2026", with "Today" said where it is today, so the weekday row is not read.
- A chosen day, both ends of a span and the days between them report selected.
- The month's title is a status: moving to another month announces it.
- A day that cannot be chosen stays in the grid, dimmed and disabled, so the weeks keep their shape.
- Today is marked by a ring and named in words; the chosen day by a fill. Neither depends on colour alone.

| Contrast | Pair | Minimum | Light | Dark |
| --- | --- | --- | --- | --- |
| day | `text` on `surface` | 4.5:1 | 16.26:1 | 13.87:1 |
| chosen day | `on-accent-solid` on `accent-solid` | 4.5:1 | 5.62:1 | 4.80:1 |
| day inside a span | `text` on `accent-soft` | 4.5:1 | 14.25:1 | 11.26:1 |
| weekday names | `text-muted` on `surface` | 4.5:1 | 5.89:1 | 6.64:1 |
| ring on today | `line-strong` on `surface` | 3:1 | 3.47:1 | 3.53:1 |

Ratios are computed from @lingxia/view/theme and rounded down.

## Guidance

- Do: Use it where the days themselves matter: seeing a span, weekdays against weekends, what is taken.
- Do: Leave `today` to the clock, in the page's time zone; pass it only to show a day other than the real one.
- Do: Show the chosen span in words beside the calendar.
- Do: Set `firstWeekday` only when the week is the app's own, such as a school timetable that runs Monday to Sunday everywhere.
- Do: At large text, a day's circle widens to hold two digits, up to its seventh of the row; give the calendar the full width.
- Don't: Use it for a birth date or any date far from today; DateInput's picker reaches a year faster.
- Don't: Hide days that cannot be chosen; disable them.
- Don't: Set `firstWeekday` for a personal date such as a due date or a stay; the user's own first weekday is right there.

## Not yet

| Missing | Needs | Meanwhile |
| --- | --- | --- |
| A field that opens the calendar, for a span typed into a form. | nothing from the View | The calendar sits in the page; put it in a Popover or a bottom Dialog. |

Related: DateInput, TimeInput, Popover.
