import { cx, useEnv, useId, useLocal, type Local, type ElementHandle, type EditorKeys, type EditorKeyEvent } from '@lingxia/view';
import { liuliText } from '../i18n/text';
import { useControlSize } from '../density';
import { Field, type FieldOwnProps } from '../Field/Field';
import { textInputRecipe as t } from '../TextInput/TextInput.recipe';
import { describedBy } from '../internal/describedBy';
import { Glyph } from '../internal/Glyph';
import { numberInputRecipe as r } from './NumberInput.recipe';
import { dataOf } from '../internal/data';

export type NumberInputBinding =
  | {
      /** A View-local cell the control reads and writes; `null` while the field is empty. Use it or `value` with `onChange`. */
      bind: Local<number | null>;
      value?: never;
      onChange?: (value: number | null) => void;
    }
  | {
      bind?: never;
      /** The number, or `null` while the field is empty. */
      value: number | null;
      /** Runs with the new number, or `null` when the field is emptied. */
      onChange: (value: number | null) => void;
    };

export type NumberInputProps = FieldOwnProps & NumberInputBinding & {
  /** A `useElement()` handle on the number field: to focus it from code, as a Popover's `initialFocus`. */
  ref?: ElementHandle;
  /** The lowest number the steppers reach and the field keeps. */
  min?: number;
  /** The highest number the steppers reach and the field keeps. */
  max?: number;
  /** How much a stepper adds or takes away. A typed number keeps its own decimals unless `decimals` says otherwise. @default 1 */
  step?: number;
  /** The places after the point the number keeps: a typed number is rounded to them as the field is left. `0` keeps whole numbers. By default any number is kept as typed. */
  decimals?: number;
  /** The minus stepper's accessible name: "Fewer guests". Defaults to "Decrease" in the page's language. */
  decrementLabel?: string;
  /** The plus stepper's accessible name: "More guests". Defaults to "Increase" in the page's language. */
  incrementLabel?: string;
  /** The minus and plus steppers beside the field; `false` leaves them out, for a number people type and never nudge. @default true */
  hasSteppers?: boolean;
  /** Fixed text before the number: a currency sign. Read with the description. */
  prefix?: string;
  /** Fixed text after the number: a unit. Read with the description. */
  suffix?: string;
  placeholder?: string;
  /**
   * How the number shows while it is not being edited, in the page's language: `{ minimumFractionDigits: 2 }` for money,
   * `{ style: 'percent' }`. Editing shows the plain number; the formatted one is also what is read.
   */
  format?: Intl.NumberFormatOptions;
  onFocus?: () => void;
  /** Runs on leaving the field, after it has settled its number into the range: the place to check it. */
  onBlur?: () => void;
  className?: string;
  /** On the editor; the steppers are `<id>-decrement` and `<id>-increment`. */
  'data-testid'?: string;
};

/** What was typed, as a number; `null` for nothing, `undefined` while it is not a number yet ("-", "1e"). */
function parse(text: string): number | null | undefined {
  const trimmed = text.trim();
  if (trimmed === '') return null;
  const number = Number(trimmed);
  return Number.isFinite(number) ? number : undefined;
}

// How many steps Page Up and Page Down take.
const pageSteps = 10;

// Places after the point, read through scientific notation (`1e-7` has seven); toFixed takes at most 100.
const decimalsOf = (value: number) => {
  const [mantissa, exponent = '0'] = String(value).split('e');
  return Math.min(100, Math.max(0, (mantissa.split('.')[1] ?? '').length - Number(exponent)));
};

/** A number typed or nudged by steps, kept between a minimum and a maximum. */
export function NumberInput(props: NumberInputProps) {
  const {
    label, labelHidden, description, status, required, hasRequiredMark, optionalLabel, info, disabled = false, disabledMessage, size: ownSize,
    min, max, step = 1, decimals, decrementLabel = liuliText('@liuli.decrease'), incrementLabel = liuliText('@liuli.increase'), hasSteppers = true, prefix, suffix, placeholder, format, onFocus, onBlur, className, 'data-testid': testId,
  } = props;
  const env = useEnv();
  const isEditing = useLocal(false);
  const hasLeft = useLocal(false);
  const size = useControlSize(ownSize);
  const current = props.bind ? props.bind.value : props.value;
  const set = (value: number | null) => { props.bind?.set(value); props.onChange?.(value); };
  // The text as typed, and the value it stood for. While they still match, the field shows the
  // text ("1." on the way to "1.5"); once the value changes from outside, it shows the value.
  const typed = useLocal('');
  const typedFor = useLocal<number | null>(null);
  const formatted = current === null || format === undefined ? undefined : new Intl.NumberFormat(env.language, format).format(current);
  const shown = typedFor.value === current && typed.value !== '' ? typed.value : current === null ? '' : !isEditing.value && formatted !== undefined ? formatted : String(current);
  const id = useId();
  const [prefixId, suffixId] = [`${id}-prefix`, `${id}-suffix`];
  const clamp = (value: number) => Math.min(max ?? Infinity, Math.max(min ?? -Infinity, value));
  // Rounded through the exponent, so 2400.555 to two places is 2400.56 as written, not as stored in binary.
  const places = decimals === undefined || !Number.isFinite(decimals) ? undefined : Math.min(20, Math.max(0, Math.floor(decimals)));
  const settleNumber = (value: number) => {
    if (places === undefined || decimalsOf(value) <= places) return clamp(value);
    const [mantissa, exponent = '0'] = String(value).split('e');
    const shifted = Number(`${mantissa}e${Number(exponent) + places}`);
    if (!Number.isSafeInteger(Math.trunc(shifted))) return clamp(value);
    return clamp(Number(`${Math.round(shifted)}e-${places}`));
  };
  const input = (text: string) => {
    const parsed = parse(text);
    // Once left, a value set without focus (an autofill, a test) settles at once: rounded, not shown as typed.
    if (hasLeft.value) {
      const settled = typeof parsed === 'number' ? settleNumber(parsed) : parsed;
      if (settled !== undefined && settled !== current) set(settled);
      return;
    }
    typed.set(text);
    typedFor.set(parsed === undefined ? current : parsed);
    if (parsed !== undefined && parsed !== current) set(parsed);
  };
  const nudge = (steps: number) => {
    // From an empty field the first press lands on the minimum, or on zero.
    // Rounded to the decimals in play, so a tenth added three times is 0.3 and a typed 4.5 keeps its half.
    const next = current === null ? settleNumber(min ?? 0) : settleNumber(Number((current + steps * step).toFixed(Math.max(decimalsOf(step), decimalsOf(current)))));
    typed.set('');
    if (Number.isFinite(next) && next !== current) set(next);
  };
  const jump = (value: number) => { typed.set(''); if (value !== current) set(value); };
  // Leaving the field settles it: a typed number is rounded to `decimals`, one outside the range moves to its nearest end, and the text becomes the value's own.
  const settle = () => {
    typed.set('');
    isEditing.set(false);
    hasLeft.set(true);
    if (current !== null) {
      const next = settleNumber(current);
      if (next !== current) set(next);
    }
    onBlur?.();
  };
  // Up and Down step as the buttons do, Page Up and Page Down by ten steps; Home and End go to an end the range has.
  const taking = (run: () => void) => (event: EditorKeyEvent) => { event.preventDefault(); run(); };
  const keys: EditorKeys = {
    ArrowUp: taking(() => nudge(1)), ArrowDown: taking(() => nudge(-1)),
    PageUp: taking(() => nudge(pageSteps)), PageDown: taking(() => nudge(-pageSteps)),
    ...(min !== undefined ? { Home: taking(() => jump(min)) } : {}),
    ...(max !== undefined ? { End: taking(() => jump(max)) } : {}),
  };
  const spoken = current === null ? undefined : [prefix, formatted ?? String(current), suffix].filter(part => part !== undefined).join(' ');
  return (
    <Field
      label={label}
      labelHidden={labelHidden}
      description={description}
      status={status}
      required={required}
      hasRequiredMark={hasRequiredMark}
      optionalLabel={optionalLabel}
      info={info}
      disabled={disabled}
      disabledMessage={disabledMessage}
      size={size}
      className={className}
    >
      {control => (
        <view className={cx(t.box.base, t.box.size[size], status && t.box.status[status.type], disabled && t.box.disabled, hasSteppers && r.box.base)}>
          {prefix !== undefined && <text id={prefixId} className={cx(t.adornment.base, t.input.size[size])}>{prefix}</text>}
          <input
            ref={props.ref}
            dir="ltr"
            value={shown}
            onChange={input}
            onFocus={() => { isEditing.set(true); hasLeft.set(false); onFocus?.(); }}
            onBlur={settle}
            keys={disabled ? undefined : keys}
            role="spinbutton"
            aria-valuenow={current ?? undefined}
            aria-valuemin={min}
            aria-valuemax={max}
            aria-valuetext={spoken}
            type="number"
            min={min}
            max={max}
            aria-label={control['aria-label']}
            // With a number in it the field's value is read with its unit; empty, the unit is part of the description.
            aria-describedby={describedBy(spoken === undefined && prefix !== undefined && prefixId, spoken === undefined && suffix !== undefined && suffixId, control['aria-describedby'])}
            aria-invalid={control['aria-invalid']}
            aria-required={control['aria-required']}
            placeholder={placeholder}
            disabled={control.disabled}
            data-testid={testId} {...dataOf(props)}
            className={cx(t.input.base, t.input.size[size], r.input.base)}
          />
          {suffix !== undefined && <text id={suffixId} className={cx(t.adornment.base, t.input.size[size])}>{suffix}</text>}
          {hasSteppers && (
            <view className={r.steppers.base}>
              <view aria-hidden className={r.divider.base} />
              <button
                aria-label={decrementLabel}
                disabled={disabled || (current !== null && min !== undefined && current <= min)}
                repeat
                onClick={() => nudge(-1)}
                data-testid={testId && `${testId}-decrement`}
                className={cx(r.stepper.base, r.stepper.size[size])}
              >
                <Glyph name="remove" side={16} className={r.stepperIcon.base} />
              </button>
              <view aria-hidden className={r.divider.base} />
              <button
                aria-label={incrementLabel}
                disabled={disabled || (current !== null && max !== undefined && current >= max)}
                repeat
                onClick={() => nudge(1)}
                data-testid={testId && `${testId}-increment`}
                className={cx(r.stepper.base, r.stepper.size[size], r.stepper.end)}
              >
                <Glyph name="add" side={16} className={r.stepperIcon.base} />
              </button>
            </view>
          )}
        </view>
      )}
    </Field>
  );
}
