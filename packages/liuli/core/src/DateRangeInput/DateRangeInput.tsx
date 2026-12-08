import { cx, useElement, useId, useLocal, useRef, useView, type DisabledDays, type Local, type ElementHandle } from '@lingxia/view';
import { useControlSize } from '../density';
import { Calendar, type CalendarDate, type CalendarRange, type CalendarWeekday } from '../Calendar/Calendar';
import { shiftMonth, toDate } from '../Calendar/dates';
import { comboboxRecipe as c } from '../Combobox/Combobox.recipe';
import { Field, type FieldOwnProps, type FieldControl } from '../Field/Field';
import { liuliText } from '../i18n/text';
import { Glyph } from '../internal/Glyph';
import { LayerContext } from '../internal/layer';
import { dateRangeInputRecipe as r } from './DateRangeInput.recipe';
import { dataOf } from '../internal/data';
import { useToday } from '../internal/clock';
import { ClearButton, useClearDock } from '../internal/ClearButton';

export type DateRangeInputBinding =
  | {
      /** A View-local cell the control reads and writes; use it or `value` with `onChange`. */
      bind: Local<CalendarRange>;
      value?: never;
      onChange?: never;
    }
  | {
      bind?: never;
      /** The chosen span; both ends `null` shows the placeholder. */
      value: CalendarRange;
      /** Runs with each press in the calendar: the first day alone, then the finished span. */
      onChange: (range: CalendarRange) => void;
    };

/** A span offered by name over the calendar: "Last 7 days". The app works out its days. */
export interface DateRangePreset {
  label: string;
  range: CalendarRange;
}

export type DateRangeInputProps = FieldOwnProps & DateRangeInputBinding & {
  /** A `useElement()` handle on the button that opens the calendar: to focus it from code, as a Popover's `initialFocus`. */
  ref?: ElementHandle;
  /** Turns a day into the text the field shows. By default the short month and day in the page's language, "Nov 18", with the year when it is not this one. */
  format?: (date: CalendarDate) => string;
  /** The day marked as today. By default the page's day, in its time zone. */
  today?: CalendarDate;
  /** Shown while no day is chosen. */
  placeholder?: string;
  /** A button at the box's end that empties the span, shown while a day is chosen and the field is enabled. @default false */
  hasClear?: boolean;
  /** Names the clear button. Defaults to "Clear" and the field's label, in the page's language. */
  clearLabel?: string;
  min?: CalendarDate;
  max?: CalendarDate;
  /** Days that cannot be chosen: closed weekdays (1 = Monday … 7 = Sunday) and up to 366 taken dates; keep them within `min` and `max`. */
  disabledDays?: DisabledDays;
  /** The fewest days a span may cover, both ends counted: a two-night stay is 3. */
  minRangeSpan?: number;
  /** The most days a span may cover, both ends counted. */
  maxRangeSpan?: number;
  /** The calendar's first day of the week, as Calendar's `firstWeekday`: 1 is Monday to 7 is Sunday. @default the user's first weekday */
  firstWeekday?: CalendarWeekday;
  /** Shows a close button in the calendar's sheet; without it the sheet closes by a tap outside, a drag or Back. @default false */
  hasCloseButton?: boolean;
  /** Spans offered by name over the calendar; one pressed fills the field and closes it. The one the field holds shows pressed. @default [] */
  presets?: readonly DateRangePreset[];
  /** Names the close button. Defaults to "Close" in the page's language. */
  closeLabel?: string;
  className?: string;
  /** On the field's button; the calendar is `<id>-calendar`. */
  'data-testid'?: string;
};

/** "18 Nov" in the page's language, with the year when it is not today's. */
function shortDay(date: CalendarDate, today: CalendarDate, language: string): string {
  const [year, month, day] = date.split('-').map(Number);
  const withYear = date.slice(0, 4) !== today.slice(0, 4);
  return new Intl.DateTimeFormat(language, { day: 'numeric', month: 'short', ...(withYear ? { year: 'numeric' } : {}), timeZone: 'UTC' }).format(Date.UTC(year, month - 1, day));
}

/** A span of days in a form: a field that opens a calendar and closes once both ends are chosen. */
export function DateRangeInput(props: DateRangeInputProps) {
  const {
    label, isLabelHidden, description, status, isRequired, hasRequiredMark, optionalLabel, info, isDisabled = false, disabledMessage, size: ownSize,
    format: givenFormat, today: givenToday, placeholder, hasClear = false, clearLabel, min, max, disabledDays, minRangeSpan, maxRangeSpan, firstWeekday, hasCloseButton = false, closeLabel = liuliText('@liuli.close'), presets = [], className, 'data-testid': testId,
  } = props;
  const range = props.bind ? props.bind.value : props.value;
  const onRangeChange = (next: CalendarRange) => props.bind ? props.bind.set(next) : props.onChange(next);
  const size = useControlSize(ownSize);
  const { env } = useView();
  const today = givenToday ?? useToday().date;
  const format = givenFormat ?? ((date: CalendarDate) => shortDay(date, today, env.language));
  // A finger gets a sheet; a mouse gets the calendar in a panel under the field.
  const isSheet = env.pointer === 'coarse';
  const open = useLocal(false);
  const id = useId();
  const [panelId, valueId] = [`${id}-panel`, `${id}-value`];
  const isEmpty = range.start === null;
  // A span in progress shows its start and an open end.
  const shown = isEmpty ? placeholder ?? '' : `${format(range.start!)} – ${range.end === null ? '' : format(range.end)}`;
  const choose = (next: CalendarRange) => {
    onRangeChange(next);
    if (next.end !== null) open.set(false);
  };
  // With a mouse and room, two months side by side: a span across a month's end is chosen without paging.
  const isPair = !isSheet && env.sizeClass === 'regular';
  // The months follow the span when it changes from outside or by a preset, not on a day the person picks in them.
  // `sent` is the person's pick until its own render arrives; `undefined` after, so a later value equal to it still counts as outside.
  const seen = useRef<{ start: CalendarDate | null; sent: CalendarDate | null | undefined; outside: number; month: string }>({ start: range.start, sent: undefined, outside: 0, month: (range.start ?? today).slice(0, 7) });
  if (range.start !== seen.current.start) {
    if (range.start !== seen.current.sent && range.start !== null) seen.current = { ...seen.current, outside: seen.current.outside + 1, month: range.start.slice(0, 7) };
    seen.current.start = range.start;
    seen.current.sent = undefined;
  }
  const first = useLocal({ month: seen.current.month, outside: 0 });
  const firstMonth = first.value.outside === seen.current.outside ? first.value.month : seen.current.month;
  const pick = (next: CalendarRange) => { seen.current.sent = next.start; choose(next); };
  const after = (month: string, by: number) => {
    const [year, number] = shiftMonth(Number(month.slice(0, 4)), Number(month.slice(5, 7)), by);
    return toDate(year, number, 1).slice(0, 7);
  };
  const month = (shown: string, offset: number) => ({ month: shown, onMonthChange: (next: string) => first.set({ month: after(next, -offset), outside: seen.current.outside }) });
  const isPreset = (preset: DateRangePreset) => preset.range.start === range.start && preset.range.end === range.end;
  const calendar = (
    <>
      {presets.length > 0 && (
        <view role="group" aria-label={liuliText('@liuli.datePresets')} data-testid={testId && `${testId}-presets`} className={r.presets.base}>
          {presets.map(preset => (
            <button
              key={preset.label}
              aria-pressed={isPreset(preset)}
              onClick={() => choose(preset.range)}
              data-testid={testId && `${testId}-preset-${preset.label}`}
              className={cx(r.preset.base, isPreset(preset) && r.preset.chosen)}
            >
              <text className={r.preset.label}>{preset.label}</text>
            </button>
          ))}
        </view>
      )}
      <LayerContext.Provider value="overlay">
        {isPair ? (
          <view className={r.months.base}>
            {[0, 1].map(offset => (
              <Calendar
                key={String(offset)}
                label={label}
                today={today}
                selection="range"
                value={range}
                onChange={pick}
                min={min}
                max={max}
                disabledDays={disabledDays}
                minRangeSpan={minRangeSpan}
                maxRangeSpan={maxRangeSpan}
                firstWeekday={firstWeekday}
                monthButtons={offset ? 'next' : 'previous'}
                {...month(after(firstMonth, offset), offset)}
                className={r.month.base}
                data-testid={testId && `${testId}-calendar${offset ? '-next' : ''}`}
              />
            ))}
          </view>
        ) : (
          <Calendar
            label={label}
            today={today}
            selection="range"
            value={range}
            onChange={pick}
            min={min}
            max={max}
            disabledDays={disabledDays}
            minRangeSpan={minRangeSpan}
            maxRangeSpan={maxRangeSpan}
            firstWeekday={firstWeekday}
            data-testid={testId && `${testId}-calendar`}
          />
        )}
      </LayerContext.Provider>
    </>
  );
  const dock = useClearDock(16);
  const own = useElement();
  const field = props.ref ?? own;
  const trigger = (control: FieldControl, clearable: boolean) => (
    <button
      popoverTarget={isSheet ? undefined : panelId}
      onClick={isSheet ? () => open.set(true) : undefined}
      aria-label={control['aria-label']}
      // The chosen span is read after the name, as a field's value is, then the help text.
      aria-describedby={control['aria-describedby'] ? `${valueId} ${control['aria-describedby']}` : valueId}
      aria-expanded={isSheet ? open.value : undefined}
      disabled={control.disabled}
      ref={field}
      data-testid={testId} {...dataOf(props)}
      className={cx(c.trigger.base, c.trigger.size[size], c.trigger.pressable, status && c.trigger.status[status.type])}
    >
      <text id={valueId} className={cx(isEmpty ? c.value.placeholder : c.value.base, c.value.size[size], r.value.base, isDisabled && c.value.disabled, clearable && c.clear.lane)}>{shown}</text>
      <Glyph name="calendar" side={16} className={r.icon.base} />
    </button>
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
        <>
          {!hasClear ? trigger(control, false) : (
            <view className={c.clear.wrap}>
              {trigger(control, true)}
              {!isEmpty && !isDisabled && (
                <view className={cx(c.clear.dock, !dock && c.clear.dockEnd.calendar)} style={dock}>
                  <ClearButton label={label} clearLabel={clearLabel} onClear={() => onRangeChange({ start: null, end: null })} field={field} testId={testId} className={c.clear.base} iconClassName={c.clear.icon} />
                </view>
              )}
            </view>
          )}
          {isSheet ? (
            <dialog
              open={open.value}
              onOpenChange={() => open.set(false)}
              closedBy="any"
              aria-label={label}
              data-testid={testId && `${testId}-panel`}
              className={c.sheet.base}
            >
              <view aria-hidden className={c.grabber.base} />
              <view className={c.header.base}>
                <text role="heading" aria-level={2} className={c.title.base}>{label}</text>
                {hasCloseButton && (
                  <button aria-label={closeLabel} onClick={() => open.set(false)} data-testid={testId && `${testId}-close`} className={c.close.base}>
                    <Glyph name="close" className={c.close.icon} />
                  </button>
                )}
              </view>
              {calendar}
            </dialog>
          ) : (
            // A dialog popover takes focus on opening, so the calendar is reached from the keyboard.
            <popover id={panelId} role="dialog" aria-label={label} open={open.value} onOpenChange={open.set} data-testid={testId && `${testId}-panel`} className={cx(r.popover.base, isPair ? r.popover.pair : r.popover.single)}>
              {calendar}
            </popover>
          )}
        </>
      )}
    </Field>
  );
}
