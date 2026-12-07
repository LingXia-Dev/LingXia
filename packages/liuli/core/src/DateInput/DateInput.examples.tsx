import { useLocal } from '@lingxia/view';
import { Held, unused } from '../example';
import { TimeInput } from '../TimeInput/TimeInput';
import { DateInput } from './DateInput';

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

export function Sizes() {
  return (
    <view className="gap-3">
      <Held value={'2026-12-18' as string | null}>{(date, set) => <DateInput label="Small" size="sm" value={date} onChange={set} />}</Held>
      <Held value={'2026-12-18' as string | null}>{(date, set) => <DateInput label="Medium" value={date} onChange={set} />}</Held>
      <Held value={'2026-12-18' as string | null}>{(date, set) => <DateInput label="Large" size="lg" value={date} onChange={set} />}</Held>
    </view>
  );
}

export function StateEmpty() {
  return <Held value={null as string | null}>{(date, set) => <DateInput label="Birthday" placeholder="Add a date" value={date} onChange={set} />}</Held>;
}

export function StateFilled() {
  return <Held value={'1990-04-21' as string | null}>{(date, set) => <DateInput label="Birthday" value={date} onChange={set} />}</Held>;
}

export function StateInvalid() {
  return <Held value={'2026-01-04' as string | null}>{(date, set) => <DateInput label="Start" value={date} onChange={set} status={{ type: 'error', message: 'Choose a day this year.' }} />}</Held>;
}

export function StateDisabled() {
  return <DateInput label="Start" value="2026-01-04" onChange={unused} isDisabled />;
}

/** A day that can be taken back: the clear button empties the field. */
export function Clearable() {
  const due = useLocal<string | null>('2026-12-18');
  return <DateInput bind={due} label="Due date" placeholder="No due date" hasClear data-testid="clearable" />;
}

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

export function StateDisabledWithTime() {
  return <DateInput hasTime value="2026-11-20T09:00" onChange={unused} label="Published" dateLabel="Publish date" timeLabel="Publish time" isDisabled disabledMessage="Set when it was published." />;
}

/** In a narrow place, such as a side panel, the time goes under the date and both fill the width. */
export function Narrow() {
  const when = useLocal<string | null>('2026-12-01T17:30');
  return (
    <view className="w-56">
      <DateInput hasTime bind={when} label="Due" dateLabel="Due date" timeLabel="Due time" data-testid="due-at" />
    </view>
  );
}

/** A moment that can be taken back: the clear button empties both parts. */
export function ClearableWithTime() {
  const when = useLocal<string | null>('2026-11-20T09:00');
  return <DateInput hasTime bind={when} label="Remind me" dateLabel="Reminder date" timeLabel="Reminder time" hasClear data-testid="clearable-when" />;
}

/** The home tile. */
export function Specimen() {
  return <DateInput label="Due date" isLabelHidden value="2026-12-18" onChange={unused} size="sm" className="w-32" />;
}
