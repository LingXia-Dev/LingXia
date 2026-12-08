<!-- Generated from the doc file by scripts/generate.mjs; do not edit. -->

# DateInput

A labelled date field that opens a month picker, with an optional time of day. Status: preview.

```ts
import { DateInput } from '@liulidesign/core/DateInput';
```

DateInput takes one day: a due date, a birthday, the day a trip starts. A tap opens the View's month picker, which marks today, greys days outside `min` and `max`, and starts weeks on the user's first weekday. It has Field's label, help text and status. The value is `YYYY-MM-DD`, or `null` while empty. With `hasTime` a TimeInput sits beside the day under the same label, and the value is `YYYY-MM-DDTHH:mm` once both parts are set, in the user's own time; the app converts it.

## Examples

### A due date

```tsx
import { useLocal } from '@lingxia/view';
import { DateInput } from '@liulidesign/core/DateInput';

/** A due date, bound to a View-local cell. */
export function DueDate() {
  const due = useLocal<string | null>(null);
  return (
    <view className="gap-2">
      <DateInput bind={due} label="Due date" placeholder="Choose a date" data-testid="due" />
      <text className="text-footnote text-muted" data-testid="due-value">{due.value === null ? 'No due date' : `Due ${due.value}`}</text>
    </view>
  );
}
```

### Clearable: the clear button empties the day

```tsx
import { useLocal } from '@lingxia/view';
import { DateInput } from '@liulidesign/core/DateInput';

/** A day that can be taken back: the clear button empties the field. */
export function Clearable() {
  const due = useLocal<string | null>('2026-12-18');
  return <DateInput bind={due} label="Due date" placeholder="No due date" hasClear data-testid="clearable" />;
}
```

### A return tied to its departure

```tsx
import { useLocal } from '@lingxia/view';
import { DateInput } from '@liulidesign/core/DateInput';

/** A trip: the return cannot come before the departure. */
export function Trip() {
  const leave = useLocal<string | null>('2026-12-18');
  const back = useLocal<string | null>('2026-12-27');
  const isBefore = back.value !== null && leave.value !== null && back.value < leave.value;
  return (
    <view className="gap-4">
      <DateInput bind={leave} label="Leave" min="2026-11-12" data-testid="leave" />
      <DateInput
        bind={back}
        label="Return"
        min={leave.value ?? undefined}
        status={isBefore ? { type: 'error', message: 'Return after you leave.' } : undefined}
        data-testid="back"
      />
    </view>
  );
}
```

### With a time: a reminder

```tsx
import { useLocal } from '@lingxia/view';
import { DateInput } from '@liulidesign/core/DateInput';

/** With `hasTime`, when a reminder goes off: one value, two parts. */
export function Reminder() {
  const when = useLocal<string | null>('2026-11-20T09:00');
  return (
    <view className="gap-2">
      <DateInput hasTime bind={when} label="Remind me" dateLabel="Reminder date" timeLabel="Reminder time" description="In your own time zone." data-testid="remind" />
      {when.value !== null && <text role="status" className="text-footnote text-muted">{`Set for ${when.value.replace('T', ' at ')}`}</text>}
    </view>
  );
}
```

### With a time, required, from a first moment

```tsx
import { useLocal } from '@lingxia/view';
import { DateInput } from '@liulidesign/core/DateInput';

/** A day and a time, empty and required, after a send with no time. Nothing before 15 November at 08:00. */
export function Required() {
  const starts = useLocal<string | null>(null);
  return (
    <DateInput
      hasTime
      bind={starts}
      label="Starts"
      dateLabel="Start date"
      timeLabel="Start time"
      isRequired
      min="2026-11-15T08:00"
      status={starts.value === null ? { type: 'error', message: 'Choose a day and a time.' } : undefined}
      data-testid="starts"
    />
  );
}
```

### With a time, in a narrow place

```tsx
import { useLocal } from '@lingxia/view';
import { DateInput } from '@liulidesign/core/DateInput';

/** In a narrow place, such as a side panel, the time goes under the date and both fill the width. */
export function Narrow() {
  const when = useLocal<string | null>('2026-12-01T17:30');
  return (
    <view className="w-56">
      <DateInput hasTime bind={when} label="Due" dateLabel="Due date" timeLabel="Due time" data-testid="due-at" />
    </view>
  );
}
```

### A day and a separate time in one row

```tsx
import { useLocal } from '@lingxia/view';
import { TimeInput } from '@liulidesign/core/TimeInput';
import { DateInput } from '@liulidesign/core/DateInput';

/** A day and a separate time sharing a narrow row: each field keeps room for its whole value. */
export function Meeting() {
  const day = useLocal<string | null>('2026-12-18');
  const at = useLocal<string | null>('14:30');
  return (
    <view className="flex-row gap-3">
      <DateInput bind={day} label="Day" className="grow basis-0" data-testid="meeting-day" />
      <TimeInput bind={at} label="Starts" className="grow basis-0" data-testid="meeting-time" />
    </view>
  );
}
```

### Sizes

```tsx
import { Held } from '../example';
import { DateInput } from '@liulidesign/core/DateInput';

export function Sizes() {
  return (
    <view className="gap-3">
      <Held value={'2026-12-18' as string | null}>{(date, set) => <DateInput label="Small" size="sm" value={date} onChange={set} />}</Held>
      <Held value={'2026-12-18' as string | null}>{(date, set) => <DateInput label="Medium" value={date} onChange={set} />}</Held>
      <Held value={'2026-12-18' as string | null}>{(date, set) => <DateInput label="Large" size="lg" value={date} onChange={set} />}</Held>
    </view>
  );
}
```

### Weekdays only, with a day ruled out

```tsx
import { useLocal } from '@lingxia/view';
import { DateInput } from '@liulidesign/core/DateInput';

/** Deliveries run on weekdays only, and not on Christmas Eve. */
export function Delivery() {
  const day = useLocal<string | null>(null);
  return (
    <DateInput
      bind={day}
      label="Delivery day"
      placeholder="Choose a weekday"
      min="2026-12-01"
      disabledDays={{ weekdays: [6, 7], dates: ['2026-12-24'] }}
      description="We deliver Monday to Friday."
      data-testid="delivery"
    />
  );
}
```

## Props

| Prop | Type | Default | Description |
| --- | --- | --- | --- |
| `label` (required) | `string` |  | The visible label and the control's accessible name. |
| `isLabelHidden` | `boolean` | `false` | Hides the visible label; the control keeps it as its name. |
| `description` | `string` |  | Help text under the control, read as the control's description. |
| `status` | `FieldStatus` |  | An `error` status marks the control invalid; its message is read as the control's description. |
| `isRequired` | `boolean` | `false` | Marks the label with an asterisk and the control as required. Validation is the app's. |
| `hasRequiredMark` | `boolean` | `true` | Draws the asterisk on a required label. In a FormLayout, its `marks` decides. |
| `optionalLabel` | `string` |  | A word after the label for a field that may be left empty, read before the help text. In a FormLayout with `marks="optional"`, "optional" in the page's language unless set. |
| `info` | `FieldInfo` |  | An info button after the label that opens a note. For what most people need, use `description`: it is always in view. |
| `isDisabled` | `boolean` | `false` |  |
| `disabledMessage` | `string` |  | Shown in place of `description` while disabled. |
| `size` | `FieldSize` | `'md'` |  |
| `bind` | `Local<string \| null>` |  | A View-local cell the field reads and writes; use it or `value` with `onChange`. |
| `value` | `string \| null` |  | The app's value; pass `onChange` with it. |
| `onChange` | `((value: string \| null) => void)` |  | Runs with the value picked, or `null` when emptied; the app passes it back as `value`. |
| `hasTime` | `boolean` | `false` | Adds a time of day beside the day: the value becomes `YYYY-MM-DDTHH:mm`, set once both parts are. |
| `placeholder` | `string` |  | Shown while empty, such as "Choose a date"; never a substitute for `label`. |
| `onFocus` | `(() => void) \| (() => void)` |  | Runs when the field takes focus. Runs as a part takes focus, unless focus came straight from the other part. |
| `onBlur` | `(() => void) \| (() => void)` |  | Runs when the field loses focus: the moment to check a day the person has finished with. Runs as a part loses focus, unless focus went straight to the other part. A part holds focus only while its choice is made, so each pick runs `onFocus` then `onBlur`, as on a DateInput without a time. |
| `controlClassName` | `string` |  | Classes for the bordered box. |
| `step` | `number` | `60` | With `hasTime`, seconds between the times offered: 900 offers every quarter hour. |
| `dateLabel` | `string` |  | With `hasTime`, the date part's accessible name: "Start date". Defaults to "Date" in the page's language. |
| `timeLabel` | `string` |  | With `hasTime`, the time part's accessible name: "Start time". Defaults to "Time" in the page's language. |
| `ref` | `ElementHandle` |  | A `useElement()` handle on the date field (with `hasTime`, its date part): to focus it from code, as a Popover's `initialFocus`. |
| `min` | `string` |  | The earliest day offered, `YYYY-MM-DD`, greyed before it in the picker; with `hasTime`, `YYYY-MM-DDTHH:mm`, whose time holds on that day. |
| `disabledDays` | `DisabledDays` |  | Days the picker greys and will not choose: `weekdays` 1 = Monday … 7 = Sunday, and `dates` as `YYYY-MM-DD`; with `hasTime`, on the day part. |
| `max` | `string` |  | The latest day offered, `YYYY-MM-DD`; with `hasTime`, `YYYY-MM-DDTHH:mm`. |
| `hasClear` | `boolean` | `false` | A button at the end that empties the field, shown while it holds a value and is enabled; with `hasTime` it empties both parts. |
| `clearLabel` | `string` |  | Names the clear button. Defaults to "Clear" and the field's label, in the page's language. |
| `className` | `string` |  | Classes for the field column. |
| `data-testid` | `string` |  | On the editor; with `hasTime`, on the group, and the parts get `<testid>-date` and `<testid>-time`. |

- `bind` | `value` + `onChange`: props from one side only.
- `placeholder` + `controlClassName` | `step` + `dateLabel` + `timeLabel`: props from one side only.

## Anatomy

| Part | Element | Required | Description |
| --- | --- | --- | --- |
| box | `<view>` | yes | TextInput's bordered box; it takes the focus colour while the field is focused and the status colour otherwise. |
| input | `<input>` | yes | The date editor; the day shows in the user's language, and a tap opens the picker. |
| icon | `<vector>` | yes | A calendar mark at the start, before the value in either direction, that grows with the text; hidden from assistive tech. |
| group | `<view>` | no | With `hasTime`, the day and the time in a row that wraps: a group named by the label. |
| date | `<?>` | no | With `hasTime`, the day part named by `dateLabel`; it takes the width left. |
| time | `<?>` | no | With `hasTime`, a TimeInput named by `timeLabel`. |

## What an app may override

- `controlClassName`: Classes for the bordered box.
- `className`: Classes for the field column.
- The recipe, `dateInputRecipe` from `@liulidesign/core/DateInput/recipe`: the classes of each part, to style an element of your own to match. The component does not read a changed copy.
- Scale tokens it reads, set in the app's stylesheet under `@theme`: `--spacing-control-sm`, `--spacing-control-md`, `--spacing-control-lg`, `--text-footnote`, `--text-body`, `--text-callout`, `--radius-control`.
- Colour roles it paints with, set by the theme pack: `accent`, `danger`, `focus`, `line-strong`, `surface`, `text`, `text-faint`, `text-muted`, `warning`.

## Accessibility

- Pattern: textbox.
- Name: label.
- Description: description, or disabledMessage while disabled, then the status message.
- States: disabled (from isDisabled); invalid (from status.type === 'error'); required (from isRequired).
- Enter, Space: Opens the picker..
- Escape: Closes the picker without a change..
- Return: In the picker, picks..
- Arrows, Page Up, Page Down: In the picker, a day, a week, a month..
- Press target: sm 32 px, md 40 px, lg 48 px.
- The picker is the View's own, drawn in the theme's roles: a popover under the field with a pointer, a sheet with Cancel and Done on touch.
- Month and day names follow the display language; the week starts on the user's first weekday.
- With `hasTime`, a group named by the label and described by its help and status; each part has its own name, and an error marks both parts invalid but is said once.
- Sizes sm (32) and md (40) are shorter than the 44 pt touch minimum; a finger still reaches them in a 44 pt band around the box, which the host adds without changing what is drawn.

| Contrast | Pair | Minimum | Light | Dark |
| --- | --- | --- | --- | --- |
| value | `text` on `surface` | 4.5:1 | 16.26:1 | 13.87:1 |
| placeholder | `text-muted` on `surface` | 4.5:1 | 5.89:1 | 6.64:1 |
| box boundary | `line-strong` on `surface` | 3:1 | 3.47:1 | 3.53:1 |
| start mark | `text-muted` on `surface` | 3:1 | 5.89:1 | 6.64:1 |

Ratios are computed from @lingxia/view/theme and rounded down.

## Guidance

- Do: Bound the range with `min` and `max` when only some days make sense.
- Do: Tie a second date to the first, as a return to its departure, through `min`.
- Do: Use `hasTime` when the day and the time are one answer: a reminder, a meeting, a deadline. Name the parts in full: "Start date", "Start time".
- Don't: Parse the value as local midnight in Logic without a time zone; it is a calendar day.
- Don't: Use it for a time of day alone; that is TimeInput.
- Don't: Show a time zone inside it; say which zone in the help text.

## Limits

- The picker's week starts on the user's own first weekday and takes no override; for a week that is the app's own, show a Calendar or a DateRangeInput with `firstWeekday`.

Related: TimeInput, DateRangeInput, TextInput, Field.
