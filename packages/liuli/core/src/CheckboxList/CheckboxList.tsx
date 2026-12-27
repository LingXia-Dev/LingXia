import { cx, useContext, type Child, type Local, type ElementHandle } from '@lingxia/view';
import { liuliText } from '../i18n/text';
import { useControlSize } from '../density';
import { Checkbox } from '../Checkbox/Checkbox';
import { Field, type FieldOwnProps } from '../Field/Field';
import { FormFields } from '../internal/formFields';
import { checkboxListRecipe as r } from './CheckboxList.recipe';
import { dataOf } from '../internal/data';

export interface CheckboxListOption<V extends string = string> {
  /** What `value` and `onChange` carry for this option. */
  value: V;
  label: string;
  /** Help text under the option's label. */
  description?: string;
  /** Before the label, after the mark: an icon, a logo, an avatar. Not read; the label names the option. */
  startContent?: Child;
  /** Trailing content at the end of the label's line: a price, a size, a count. Never shrinks, and is read after the label. */
  endContent?: Child;
  /** @default false */
  disabled?: boolean;
}

/** `list` stacks plain rows; `divided` rules a hairline between rows, for longer lists such as settings. */
export type CheckboxListVariant = 'list' | 'divided';

/** `horizontal` sets two or three short options side by side; they wrap when the line is full. */
export type CheckboxListOrientation = 'vertical' | 'horizontal';

export type CheckboxListBinding<V extends string = string> =
  | {
      /** A View-local cell holding the chosen values. */
      bind: Local<readonly V[]>;
      value?: never;
      onChange?: (value: readonly V[]) => void;
    }
  | {
      bind?: never;
      /** The chosen options' values. */
      value: readonly NoInfer<V>[];
      /** Runs with the chosen values, in the options' order. */
      onChange: (value: readonly V[]) => void;
    };

export type CheckboxListProps<V extends string = string> = FieldOwnProps & CheckboxListBinding<V> & {
  /** A `useElement()` handle on the first checkbox: to focus it from code, as a Popover's `initialFocus`. */
  ref?: ElementHandle;
  /** The choices, in order. Their values are `V`: the union `bind` holds, or that `onChange` names, else any string. */
  items: readonly CheckboxListOption<NoInfer<V>>[];
  /** A first box that chooses or clears every option; it shows a dash while some are chosen. @default false */
  hasSelectAll?: boolean;
  /** Names the box for all: "All folders". Defaults to "Select all" in the page's language. */
  selectAllLabel?: string;
  /** @default 'list' */
  variant?: CheckboxListVariant;
  /** Not with `variant="divided"`. @default 'vertical' */
  orientation?: CheckboxListOrientation;
  /** Every box, the one for all included, shows its state and takes focus, but a press does not change it. @default false */
  readOnly?: boolean;
  className?: string;
  /** On the group; an option's checkbox is `<id>-<value>`. */
  'data-testid'?: string;
};

/** Several on/off choices under one question, any number of which can be chosen. */
export function CheckboxList<V extends string = string>(props: CheckboxListProps<V>) {
  const {
    label, items, hasSelectAll = false, selectAllLabel = liuliText('@liuli.selectAll'), variant = 'list', orientation = 'vertical', disabled = false, readOnly = false, size: ownSize,
    className, 'data-testid': testId,
  } = props;
  if (variant === 'divided' && orientation === 'horizontal') throw Error(`CheckboxList "${label}": divided rows stack; leave orientation vertical`);
  const size = useControlSize(ownSize);
  const form = useContext(FormFields);
  // `ReadonlyData<V>` does not reduce while `V` is open; the values are plain strings at run time.
  const bound = props.bind;
  const chosen: readonly string[] = bound ? bound.value : props.value!;
  // Values no option names (still loading, archived) are kept after the options rather than dropped.
  const elsewhere = [...new Set(chosen.filter(value => !items.some(option => option.value === value)))] as V[];
  const emit = (next: V[]) => {
    const all = [...next, ...elsewhere];
    if (bound) (bound.set as unknown as (next: readonly V[]) => void)(all);
    props.onChange?.(all);
  };
  const toggle = (value: V, isOn: boolean) => {
    // Kept in the options' order, whatever order they were chosen in.
    const next = items.map(option => option.value).filter(each => (each === value ? isOn : chosen.includes(each)));
    emit(next);
  };
  // Options the list may change; a disabled one keeps its state through "all" and "none".
  const free = items.filter(option => !option.disabled).map(option => option.value);
  const on = free.filter(value => chosen.includes(value)).length;
  const setAll = (isOn: boolean) => {
    const next = items.map(option => option.value).filter(each => (free.includes(each) ? isOn : chosen.includes(each)));
    emit(next);
  };
  return (
    <Field {...props} className={className} data-testid={undefined}>
      {control => (
        <view
          role="group"
          aria-label={control['aria-label']}
          aria-describedby={control['aria-describedby']}
          aria-invalid={control['aria-invalid']}
          aria-required={control['aria-required']}
          data-testid={testId} {...dataOf(props)}
          className={r.root.base}
        >
          {/* The group's label carries a FormLayout's marks; its options are choices, not fields, and take none. */}
          <FormFields.Provider value={{ ...form, marks: 'required' }}>
            <view className={variant === 'divided' ? r.options.divided : orientation === 'horizontal' ? r.options.horizontal : r.options.size[size]}>
              {hasSelectAll && (
                <Checkbox
                  ref={props.ref}
                  label={selectAllLabel}
                  value={free.length > 0 && on === free.length}
                  indeterminate={on > 0 && on < free.length}
                  onChange={() => setAll(on < free.length)}
                  disabled={disabled || free.length === 0}
                  readOnly={readOnly}
                  size={size}
                  className={variant === 'divided' ? r.row.divided : r.all.base}
                  data-testid={testId && `${testId}-all`}
                />
              )}
              {items.map((option, index) => (
                <Checkbox
                  key={option.value}
                  ref={index === 0 && !hasSelectAll ? props.ref : undefined}
                  label={option.label}
                  description={option.description}
                  startContent={option.startContent}
                  endContent={option.endContent}
                  value={chosen.includes(option.value)}
                  onChange={isOn => toggle(option.value, isOn)}
                  disabled={disabled || option.disabled}
                  readOnly={readOnly}
                  size={size}
                  className={variant === 'divided' ? r.row.divided : orientation === 'horizontal' ? r.row.horizontal : undefined}
                  data-testid={testId && `${testId}-${option.value}`}
                />
              ))}
            </view>
          </FormFields.Provider>
        </view>
      )}
    </Field>
  );
}
