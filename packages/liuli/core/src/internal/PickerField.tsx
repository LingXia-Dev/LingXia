import { cx, useElement, type DisabledDays, type ElementHandle, type FocusChangeEvent, type Local } from '@lingxia/view';
import { useControlSize } from '../density';
import { Field, type FieldOwnProps, type FieldSize, type FieldStatusType } from '../Field/Field';
import type { IconRef } from '../Icon/Icon';
import { Glyph } from './Glyph';
import { dataOf } from './data';
import { ClearButton } from './ClearButton';

/** Controlled by the app (`value` + `onChange`), or bound to a View-local cell (`bind`); ISO text, `null` while empty. */
export type PickerBinding =
  | {
      /** A View-local cell the field reads and writes. */
      bind: Local<string | null>;
      value?: never;
      onChange?: (value: string | null) => void;
    }
  | {
      bind?: never;
      /** The app's value; pass `onChange` with it. */
      value: string | null;
      /** Runs with the value picked, or `null` when emptied; the app passes it back as `value`. */
      onChange: (value: string | null) => void;
    };

interface PickerRecipe {
  box: { base: string; size: Record<FieldSize, string>; status: Record<FieldStatusType, string>; disabled: string };
  input: { base: string; size: Record<FieldSize, string> };
  icon: { base: string; disabled: string };
  clear: { base: string; icon: string };
}

export type PickerFieldProps = FieldOwnProps & PickerBinding & {
  ref?: ElementHandle;
  type: 'date' | 'time';
  icon: IconRef;
  recipe: PickerRecipe;
  placeholder?: string;
  min?: string;
  max?: string;
  step?: number;
  disabledDays?: DisabledDays;
  onFocus?: (event: FocusChangeEvent) => void;
  onBlur?: (event: FocusChangeEvent) => void;
  /** The editor's `id`, which a focus event names when focus moves straight to or from it. */
  id?: string;
  hasClear?: boolean;
  clearLabel?: string;
  /** A clear button that empties more than this field: a DateInput's with a time, in its time part. Replaces `hasClear`. */
  clearsGroup?: { isShown: boolean; label: string; onClear: () => void; testId?: string };
  className?: string;
  controlClassName?: string;
  'data-testid'?: string;
};

/** The picker's mark, in px at the standard text size; it grows with the text as the value does. */
export const pickerMark = 16;

/** A Field around the View's date or time input, which opens the View's own picker. */
export function PickerField(props: PickerFieldProps) {
  const {
    label, labelHidden, description, status, required, hasRequiredMark, optionalLabel, info, disabled = false, disabledMessage, size: ownSize,
    type, icon, recipe: r, placeholder, min, max, step, disabledDays, onFocus, onBlur, id, hasClear = false, clearLabel, clearsGroup, className, controlClassName, 'data-testid': testId,
  } = props;
  const value = props.bind ? props.bind.value : props.value;
  const set = (next: string | null) => { props.bind?.set(next); props.onChange?.(next); };
  const size = useControlSize(ownSize);
  const own = useElement();
  const field = props.ref ?? own;
  const inputClass = cx(r.input.base, r.input.size[size]);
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
      {control => {
        const shared = {
          type,
          // By the text shown: a date is written in the page's language, a placeholder in any.
          dir: 'auto' as const,
          'aria-label': control['aria-label'],
          'aria-describedby': control['aria-describedby'],
          'aria-invalid': control['aria-invalid'],
          'aria-required': control['aria-required'],
          'data-testid': testId, ...dataOf(props),
          placeholder,
          min,
          disabledDays,
          max,
          step,
          disabled: control.disabled,
          onFocus,
          onBlur,
          id,
          ref: field,
          className: inputClass,
        };
        return (
          <view className={cx(r.box.base, r.box.size[size], status && r.box.status[status.type], disabled && r.box.disabled, controlClassName)}>
            <Glyph name={icon} side={pickerMark} className={cx(r.icon.base, control.disabled && r.icon.disabled)} />
            <input value={value ?? ''} onChange={next => set(next === '' ? null : next)} {...shared} />
            {clearsGroup ? clearsGroup.isShown && (
              <ClearButton label={clearsGroup.label} clearLabel={clearLabel} onClear={clearsGroup.onClear} field={field} testId={clearsGroup.testId} className={r.clear.base} iconClassName={r.clear.icon} />
            ) : hasClear && value !== null && !disabled && (
              <ClearButton label={label} clearLabel={clearLabel} onClear={() => set(null)} field={field} testId={testId} className={r.clear.base} iconClassName={r.clear.icon} />
            )}
          </view>
        );
      }}
    </Field>
  );
}
