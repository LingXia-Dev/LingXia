import { cx, useElement, useId, useLocal, useRef, useView, type DisabledDays, type FocusChangeEvent, type ElementHandle } from '@lingxia/view';
import { liuliText } from '../i18n/text';
import { useControlSize } from '../density';
import { Field, type FieldOwnProps } from '../Field/Field';
import { timeInputRecipe } from '../TimeInput/TimeInput.recipe';
import { dateInputRecipe as r } from './DateInput.recipe';
import { dataOf } from '../internal/data';
import { glyphGrowth, useTextGrowth } from '../internal/Glyph';
import { PickerField, pickerMark, type PickerBinding } from '../internal/PickerField';

/** A day alone, or with `hasTime` a day and a time of day as one value. */
export type DateInputShape =
  | {
      /** Adds a time of day beside the day: the value becomes `YYYY-MM-DDTHH:mm`, set once both parts are. @default false */
      hasTime?: false;
      /** Shown while empty, such as "Choose a date"; never a substitute for `label`. */
      placeholder?: string;
      /** Runs when the field takes focus. */
      onFocus?: () => void;
      /** Runs when the field loses focus: the moment to check a day the person has finished with. */
      onBlur?: () => void;
      /** Classes for the bordered box. */
      controlClassName?: string;
      step?: never;
      dateLabel?: never;
      timeLabel?: never;
    }
  | {
      hasTime: true;
      /** With `hasTime`, seconds between the times offered: 900 offers every quarter hour. @default 60 */
      step?: number;
      /** With `hasTime`, the date part's accessible name: "Start date". Defaults to "Date" in the page's language. */
      dateLabel?: string;
      /** With `hasTime`, the time part's accessible name: "Start time". Defaults to "Time" in the page's language. */
      timeLabel?: string;
      /** Runs as a part takes focus, unless focus came straight from the other part. */
      onFocus?: () => void;
      /**
       * Runs as a part loses focus, unless focus went straight to the other part. A part holds focus only
       * while its choice is made, so each pick runs `onFocus` then `onBlur`, as on a DateInput without a time.
       */
      onBlur?: () => void;
      placeholder?: never;
      controlClassName?: never;
    };

export type DateInputProps = FieldOwnProps & PickerBinding & DateInputShape & {
  /** A `useElement()` handle on the date field (with `hasTime`, its date part): to focus it from code, as a Popover's `initialFocus`. */
  ref?: ElementHandle;
  /** The earliest day offered, `YYYY-MM-DD`, greyed before it in the picker; with `hasTime`, `YYYY-MM-DDTHH:mm`, whose time holds on that day. */
  min?: string;
  /** Days the picker greys and will not choose: `weekdays` 1 = Monday … 7 = Sunday, and `dates` as `YYYY-MM-DD`; with `hasTime`, on the day part. */
  disabledDays?: DisabledDays;
  /** The latest day offered, `YYYY-MM-DD`; with `hasTime`, `YYYY-MM-DDTHH:mm`. */
  max?: string;
  /** A button at the end that empties the field, shown while it holds a value and is enabled; with `hasTime` it empties both parts. @default false */
  hasClear?: boolean;
  /** Names the clear button. Defaults to "Clear" and the field's label, in the page's language. */
  clearLabel?: string;
  /** Classes for the field column. */
  className?: string;
  /** On the editor; with `hasTime`, on the group, and the parts get `<testid>-date` and `<testid>-time`. */
  'data-testid'?: string;
};

/**
 * A labelled date field. A tap opens the View's month picker: a popover with a pointer, a sheet
 * on touch. The value is `YYYY-MM-DD`, or `null` while empty; with `hasTime`, `YYYY-MM-DDTHH:mm`.
 */
export function DateInput(props: DateInputProps) {
  if (props.hasTime) return <DateAndTime {...props} />;
  return <PickerField {...props} type="date" icon="calendar" recipe={r} />;
}

// A long date and time as the editors set them; a part needs its value's width plus its padding, border, gap and mark.
const longDate = 'Sep 30, 2026';
const longTime = { h12: '12:00 PM', h23: '23:59' } as const;
const [partFrame, partGap] = [34, 8];
// The clear button inside the time part, less the end padding it overlaps, and its gap.
const clearRoom = 32 - 6 + 8;

/** `hasTime`: a day and a time of day as one value, under one label. */
function DateAndTime(props: DateInputProps & { hasTime: true }) {
  const {
    label, isLabelHidden, description, status, isRequired, hasRequiredMark, optionalLabel, info, isDisabled = false, disabledMessage, size: ownSize,
    dateLabel = liuliText('@liuli.date'), timeLabel = liuliText('@liuli.time'), min, max, step, hasClear = false, clearLabel, className, 'data-testid': testId,
    onFocus, onBlur, disabledDays,
  } = props;
  const id = useId();
  const [dateId, timeId] = [`${id}-date`, `${id}-time`];
  // Focus moving between the parts stays inside the pair: neither edge runs.
  const inside = (event: FocusChangeEvent) => event.relatedId === dateId || event.relatedId === timeId;
  const entered = onFocus && ((event: FocusChangeEvent) => { if (!inside(event)) onFocus(); });
  const left = onBlur && ((event: FocusChangeEvent) => { if (!inside(event)) onBlur(); });
  const size = useControlSize(ownSize);
  const { env } = useView();
  const [groupBox, dateBox, timeBox] = [useElement(), useElement(), useElement()];
  // Each part's mark grows with the text, so the room it takes does too.
  const partChrome = partFrame + (useTextGrowth(pickerMark, glyphGrowth)?.width ?? pickerMark);
  const whole = props.bind ? props.bind.value : props.value;
  const [wholeDate = null, wholeTime = null] = whole?.split('T') ?? [];
  const [minDay, minTime] = min?.split('T') ?? [];
  const [maxDay, maxTime] = max?.split('T') ?? [];
  // One part can be set before the other; the whole value exists only once both are. A draft holds only
  // until the value changes from outside (anything but what it sent), so a reset never brings back an old part.
  const draft = useLocal<{ date: string | null; time: string | null; sent: string | null; outside: number }>({ date: wholeDate, time: wholeTime, sent: whole, outside: 0 });
  const seen = useRef({ whole, outside: 0 });
  if (whole !== seen.current.whole) {
    if (whole !== draft.value.sent) seen.current.outside += 1;
    seen.current.whole = whole;
  }
  const isDraft = whole === null && draft.value.sent === null && draft.value.outside === seen.current.outside;
  const shownDate = isDraft ? draft.value.date : wholeDate;
  const shownTime = isDraft ? draft.value.time : wholeTime;
  const showClear = hasClear && (shownDate !== null || shownTime !== null) && !isDisabled;
  const isStacked = groupBox.box !== null && dateBox.box !== null && timeBox.box !== null
    && dateBox.box.width + timeBox.box.width + partChrome * 2 + partGap + (showClear ? clearRoom : 0) > groupBox.box.width;
  const emit = (nextDate: string | null, nextTime: string | null) => {
    const next = nextDate !== null && nextTime !== null ? `${nextDate}T${nextTime}` : null;
    draft.set({ date: nextDate, time: nextTime, sent: next, outside: seen.current.outside });
    if (props.bind) props.bind.set(next);
    else props.onChange(next);
  };
  // The parts take the status colour; the message is said once, under the pair.
  const partStatus = status === undefined ? undefined : { type: status.type };
  // The time part is TimeInput's field, holding the clear button that empties both parts.
  const timePart = (className: string) => (
    <PickerField
      type="time"
      icon="clock"
      recipe={timeInputRecipe}
      label={timeLabel}
      isLabelHidden
      value={shownTime}
      onChange={next => emit(shownDate, next)}
      // The earliest and latest times hold on their own day only.
      min={shownDate !== null && shownDate === minDay ? minTime : undefined}
      max={shownDate !== null && shownDate === maxDay ? maxTime : undefined}
      step={step}
      id={timeId}
      onFocus={entered}
      onBlur={left}
      status={partStatus}
      isRequired={isRequired}
      isDisabled={isDisabled}
      size={size}
      clearLabel={clearLabel}
      clearsGroup={hasClear ? { isShown: showClear, label, onClear: () => emit(null, null), testId } : undefined}
      className={className}
      data-testid={testId && `${testId}-time`}
    />
  );
  return (
    <Field
      label={label}
      isLabelHidden={isLabelHidden}
      description={description}
      status={status}
      isRequired={isRequired}
      hasRequiredMark={hasRequiredMark}
      optionalLabel={optionalLabel}
      info={info}
      isDisabled={isDisabled}
      disabledMessage={disabledMessage}
      size={size}
      className={className}
    >
      {control => (
        <view ref={groupBox} role="group" aria-label={control['aria-label']} aria-describedby={control['aria-describedby']} data-testid={testId} {...dataOf(props)} className={r.group.base}>
          <PickerField
            ref={props.ref}
            type="date"
            icon="calendar"
            recipe={r}
            id={dateId}
            onFocus={entered}
            onBlur={left}
            label={dateLabel}
            isLabelHidden
            value={shownDate}
            onChange={next => emit(next, shownTime)}
            min={minDay}
            max={maxDay}
            disabledDays={disabledDays}
            status={partStatus}
            isRequired={isRequired}
            isDisabled={isDisabled}
            size={size}
            className={cx(hasClear ? r.clearable.date : r.date.base, isStacked && r.stacked)}
            data-testid={testId && `${testId}-date`}
          />
          {timePart(cx(hasClear ? r.clearable.time : r.time.base, isStacked && r.stacked))}
          <view aria-hidden className={r.measure.base}>
            <text ref={dateBox} className={cx(r.measure.sample, r.measure.size[size])}>{longDate}</text>
            <text ref={timeBox} className={cx(r.measure.sample, r.measure.size[size])}>{longTime[env.hourCycle]}</text>
          </view>
        </view>
      )}
    </Field>
  );
}
