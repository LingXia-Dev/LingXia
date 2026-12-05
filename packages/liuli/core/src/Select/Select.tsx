import { cx, useElement, type Child, type Local } from '@lingxia/view';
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

export interface SelectOption {
  /** What `value` and `onChange` carry. */
  value: string;
  /** The text in the box and in the list. */
  label: string;
  /** @default false */
  isDisabled?: boolean;
}

export type SelectBinding =
  | {
      /** A View-local cell the select reads and writes; use it or `value` with `onChange`. */
      bind: Local<string>;
      value?: never;
      onChange?: never;
    }
  | {
      bind?: never;
      /** The chosen option's value; `''` shows the placeholder. */
      value: string;
      /** Runs with the chosen option's value. */
      onChange: (value: string) => void;
    };

export type SelectProps = FieldOwnProps & SelectBinding & {
  /** The choices, in order; the platform shows them as a list or a menu. */
  items: readonly SelectOption[];
  /** Shown in the box while nothing is chosen. */
  placeholder?: string;
  /** Show a clear button before the chevron when a choice is selected. @default false */
  hasClear?: boolean;
  /** Accessible name for the clear button; defaults to "Clear <label>". */
  clearLabel?: string;
  className?: string;
  /** On the select. */
  'data-testid'?: string;
};

/** One choice from a list that opens on demand, with Field's label, help text and status. */
export function Select(props: SelectProps) {
  const {
    label, isLabelHidden, description, status, isRequired, hasRequiredMark, optionalLabel, info, isDisabled = false, disabledMessage, size: ownSize,
    items, placeholder, hasClear = false, clearLabel, className, 'data-testid': testId,
  } = props;
  const group = useJoined();
  const joined = group?.edge ?? null;
  const size = useControlSize(ownSize ?? group?.size);
  const choices = items.map(option => ({ value: option.value, label: option.label, disabled: option.isDisabled }));
  const current = props.bind ? props.bind.value : props.value;
  const showClear = hasClear && current !== '' && !isDisabled;
  const dock = useClearDock(chevronLane);
  // The chevron's lane and the gap before the label grow with the text, as the chevron does.
  const room = dock && { paddingInlineEnd: dock.insetInlineEnd + (showClear ? clearRoom : 0) };
  const field = useElement();
  const clear = () => {
    if (props.bind) props.bind.set('');
    else props.onChange('');
  };
  const withChrome = (selectEl: Child) => (
    <view className={r.clear.wrap}>
      {selectEl}
      <view aria-hidden className={r.chevron.lane}>
        <Glyph name="chevron-down" side={chevronLane} className={cx(r.chevron.base, isDisabled && r.chevron.disabled)} />
      </view>
      {showClear && (
        <view className={cx(r.clear.dock, !dock && r.clear.dockEnd.chevron)} style={dock}>
          <ClearButton label={label} clearLabel={clearLabel} onClear={clear} field={field} testId={testId} className={r.clear.base} iconClassName={r.clear.icon} />
        </view>
      )}
    </view>
  );
  const controlClass = cx(r.control.base, showClear && r.control.clearRoom, r.control.size[size], joined && joinedCorners[joined], status && r.control.status[status.type]);
  return (
    <Field
      label={label}
      isLabelHidden={isLabelHidden || (joined !== null && joined !== 'only')}
      description={description}
      status={status}
      isRequired={isRequired}
      hasRequiredMark={hasRequiredMark}
      optionalLabel={optionalLabel}
      info={info}
      isDisabled={isDisabled}
      disabledMessage={disabledMessage}
      size={size}
      className={cx(joined && joinedPlace[joined], className)}
    >
      {control =>
        withChrome(props.bind ? (
          <select
            bind={props.bind}
            options={choices}
            placeholder={placeholder}
            style={room}
            ref={field}
            aria-label={control['aria-label']}
            aria-describedby={control['aria-describedby']}
            aria-invalid={control['aria-invalid']}
            aria-required={control['aria-required']}
            disabled={control.disabled}
            data-testid={testId} {...dataOf(props)}
            className={controlClass}
          />
        ) : (
          <select
            value={props.value}
            onChange={props.onChange}
            options={choices}
            placeholder={placeholder}
            style={room}
            ref={field}
            aria-label={control['aria-label']}
            aria-describedby={control['aria-describedby']}
            aria-invalid={control['aria-invalid']}
            aria-required={control['aria-required']}
            disabled={control.disabled}
            data-testid={testId} {...dataOf(props)}
            className={controlClass}
          />
        ))
      }
    </Field>
  );
}
