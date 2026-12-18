import { cx, useElement, type Child, type Local, type ElementHandle } from '@lingxia/view';
import { useControlSize } from '../density';
import { Field, type FieldOwnProps } from '../Field/Field';
import { selectRecipe as r } from './Select.recipe';
import { joinedCorners, joinedPlace, useJoined } from '../internal/joined';
import { ClearButton, useClearDock } from '../internal/ClearButton';
import { Glyph } from '../internal/Glyph';
import { dataOf } from '../internal/data';

/** The chevron's lane at the standard text size, and the room a shown clear button adds before it. */
const chevronLane = 20;
const clearRoom = 36;

export interface SelectOption<V extends string = string> {
  /** What `value` and `onChange` carry. */
  value: V;
  /** The text in the box and in the list. */
  label: string;
  /** @default false */
  disabled?: boolean;
  /** The heading the list shows it under; give the options of one group one after another. */
  group?: string;
}

export type SelectBinding<V extends string = string> =
  | {
      /** A View-local cell the select reads and writes. */
      bind: Local<NoInfer<V> | null>;
      /** Show a clear button when a choice is selected. Clearing writes `null`. @default false */
      hasClear?: boolean;
      value?: never;
      onChange?: (value: V | null) => void;
    }
  | {
      bind: Local<NoInfer<V>>;
      hasClear?: false;
      value?: never;
      onChange?: (value: V) => void;
    }
  | {
      bind?: never;
      /** Show a clear button when a choice is selected. Clearing writes `null`. @default false */
      hasClear?: boolean;
      /** The chosen option's value; `null` shows the placeholder. */
      value: V | null;
      /** Runs with the chosen option's value, or `null` when cleared. */
      onChange: (value: V | null) => void;
    };

export type SelectProps<V extends string = string> = FieldOwnProps & SelectBinding<V> & {
  bind?: { readonly value: V | null };
  /** A `useElement()` handle on the select: to focus it from code, as a Popover's `initialFocus`. */
  ref?: ElementHandle;
  /** The choices in order. Their values infer the union passed to `onChange`. */
  items: readonly SelectOption<V>[];
  /** Shown in the box while nothing is chosen. */
  placeholder?: string;
  /** Accessible name for the clear button; defaults to "Clear <label>". */
  clearLabel?: string;
  /** Runs when a key or assistive tech moves focus to the select; a press does not focus it. */
  onFocus?: () => void;
  /** Runs when that focus leaves it. Check a choice in `onChange`: a tap never focuses or blurs the select. */
  onBlur?: () => void;
  className?: string;
  /** On the select. */
  'data-testid'?: string;
};

/** One choice from a list that opens on demand, with Field's label, help text and status. */
export function Select<const V extends string = string>(props: SelectProps<V>) {
  const {
    label, labelHidden, description, status, required, hasRequiredMark, optionalLabel, info, disabled: ownDisabled = false, disabledMessage, size: ownSize,
    items, placeholder, hasClear = false, clearLabel, onFocus, onBlur, className, 'data-testid': testId,
  } = props;
  const group = useJoined();
  const disabled = ownDisabled || group?.disabled === true;
  const joined = group?.edge ?? null;
  const edgeStatus = status?.type ?? group?.status;
  const size = useControlSize(ownSize ?? group?.size);
  const choices = items.map(option => ({ value: option.value, label: option.label, disabled: option.disabled, group: option.group }));
  const current = props.bind ? props.bind.value : props.value;
  // `ReadonlyData<V>` does not reduce while `V` is open; the values are plain strings at run time.
  const set = (next: V | null) => {
    if (next === null) {
      if (!props.hasClear) return;
      (props.bind?.set as unknown as ((value: null) => void) | undefined)?.(null);
      props.onChange?.(null);
      return;
    }
    if (props.bind) (props.bind.set as unknown as (value: V) => void)(next);
    props.onChange?.(next);
  };
  const showClear = hasClear && current !== null && !disabled;
  const dock = useClearDock(chevronLane);
  // The chevron's lane and the gap before the label grow with the text, as the chevron does.
  const room = dock && { paddingInlineEnd: dock.insetInlineEnd + (showClear ? clearRoom : 0) };
  const own = useElement();
  const field = props.ref ?? own;
  const withChrome = (selectEl: Child) => (
    <view className={r.clear.wrap}>
      {selectEl}
      <view aria-hidden className={r.chevron.lane}>
        <Glyph name="chevron-down" side={chevronLane} className={cx(r.chevron.base, disabled && r.chevron.disabled)} />
      </view>
      {showClear && (
        <view className={cx(r.clear.dock, !dock && r.clear.dockEnd.chevron)} style={dock}>
          <ClearButton label={label} clearLabel={clearLabel} onClear={() => set(null)} field={field} testId={testId} className={r.clear.base} iconClassName={r.clear.icon} />
        </view>
      )}
    </view>
  );
  const controlClass = cx(r.control.base, showClear && r.control.clearRoom, r.control.size[size], joined && joinedCorners[joined], edgeStatus && r.control.status[edgeStatus]);
  return (
    <Field
      label={label}
      labelHidden={labelHidden || (joined !== null && joined !== 'only')}
      description={description}
      status={status}
      required={required}
      hasRequiredMark={hasRequiredMark}
      optionalLabel={optionalLabel}
      info={info}
      disabled={disabled}
      disabledMessage={disabledMessage}
      size={size}
      className={cx(joined && joinedPlace[joined], className)}
    >
      {control =>
        withChrome(
          // The element's own value is text, `''` while nothing is chosen.
          <select
            value={current ?? ''}
            onChange={next => {
              const choice = items.find(option => option.value === next);
              if (choice) set(choice.value);
              else if (next === '') set(null);
            }}
            options={choices}
            placeholder={placeholder}
            style={room}
            ref={field}
            aria-label={control['aria-label']}
            aria-describedby={control['aria-describedby']}
            aria-invalid={control['aria-invalid']}
            aria-required={control['aria-required']}
            disabled={control.disabled}
            onFocus={onFocus && (() => onFocus())}
            onBlur={onBlur && (() => onBlur())}
            data-testid={testId} {...dataOf(props)}
            className={controlClass}
          />
        )
      }
    </Field>
  );
}
