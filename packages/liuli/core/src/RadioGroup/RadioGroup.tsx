import { cx, useId, type Child, type Local, type ElementHandle } from '@lingxia/view';
import { useControlSize } from '../density';
import { Field, type FieldOwnProps } from '../Field/Field';
import { radioGroupRecipe as r } from './RadioGroup.recipe';
import { dataOf } from '../internal/data';
import { describedBy } from '../internal/describedBy';

export type RadioGroupVariant = 'list' | 'divided' | 'card';

export interface RadioOption<V extends string = string> {
  /** What `value` and `onChange` carry. */
  value: V;
  /** The option's text and accessible name. */
  label: string;
  /** A second line, read as the option's description. */
  description?: string;
  /** Before the label, after the mark: an icon, a logo, an avatar. Not read; the label names the option. */
  startContent?: Child;
  /** Trailing content at the end of the label's line: a price, a size, a count. Never shrinks, and is read after the label. */
  endContent?: Child;
  /** @default false */
  disabled?: boolean;
}

export type RadioGroupBinding<V extends string = string> =
  | {
      /** A View-local cell the group reads and writes. */
      bind: Local<NoInfer<V>> | Local<NoInfer<V> | null>;
      value?: never;
      onChange?: (value: V) => void;
    }
  | {
      bind?: never;
      /** The chosen option's value; `null` while none is chosen. */
      value: NoInfer<V> | null;
      /** Runs with the option chosen by a tap or by arrowing onto it. */
      onChange: (value: V) => void;
    };

export type RadioGroupOrientation = 'vertical' | 'horizontal';

export type RadioGroupProps<V extends string = string> = FieldOwnProps & RadioGroupBinding<V> & {
  bind?: { readonly value: V | null };
  /** A `useElement()` handle on the group; focusing it focuses the chosen option, else the first: to focus it from code, as a Popover's `initialFocus`. */
  ref?: ElementHandle;
  /** The choices, in order. Their values are `V`: the union `bind` holds, or that `onChange` names, else any string. */
  items: readonly RadioOption<NoInfer<V>>[];
  /** `list` stacks plain rows; `divided` rules a hairline between rows, for longer lists such as settings; `card` makes each option a bordered card, for choices with a second line or trailing content. @default 'list' */
  variant?: RadioGroupVariant;
  /** `horizontal` sets two or three short options side by side; they wrap when the line is full. Not with `variant="divided"`. @default 'vertical' */
  orientation?: RadioGroupOrientation;
  /** Shows the choice and takes focus, but neither a press nor an arrow changes it. @default false */
  readOnly?: boolean;
  className?: string;
  /** On the group; each option gets `<testid>-<value>`. */
  'data-testid'?: string;
};

/**
 * One choice from a short list, all in view. The Field label names the group; each option is a
 * radio named by its label. One Tab stop: arrows move between options and choose on arrival.
 */
export function RadioGroup<V extends string = string>(props: RadioGroupProps<V>) {
  const { items, variant = 'list', size: ownSize, disabled = false, readOnly = false, status, className, orientation = 'vertical', 'data-testid': testId } = props;
  if (variant === 'divided' && orientation === 'horizontal') throw Error(`RadioGroup "${props.label}": divided rows stack; leave orientation vertical`);
  const size = useControlSize(ownSize);
  const id = useId();
  const chosen = props.bind ? props.bind.value : props.value;
  const label = (option: RadioOption<V>, off: boolean) => (
    <text aria-hidden className={cx(r.label.base, option.endContent !== undefined && r.label.beside, r.label.variant[variant], r.label.size[size], off && r.label.disabled)}>{option.label}</text>
  );
  const choose = (value: V) => {
    if (value === chosen) return;
    // `ReadonlyData<V>` does not reduce while `V` is open; the values are plain strings at run time.
    if (props.bind) (props.bind.set as unknown as (next: V) => void)(value);
    props.onChange?.(value);
  };
  return (
    <Field {...props} className={className} data-testid={undefined}>
      {control => (
        <view
          ref={props.ref}
          role="radiogroup"
          aria-label={control['aria-label']}
          aria-describedby={control['aria-describedby']}
          aria-invalid={control['aria-invalid']}
          aria-required={control['aria-required']}
          data-testid={testId} {...dataOf(props)}
          className={cx(r.group.base, orientation === 'horizontal' ? r.group.horizontal[variant] : r.group.variant[variant])}
        >
          {items.map(option => {
            const isChecked = option.value === chosen;
            const off = disabled || option.disabled === true;
            const helpId = `${id}-${option.value}-help`;
            const endId = `${id}-${option.value}-end`;
            return (
              <button
                key={option.value}
                role="radio"
                aria-checked={isChecked}
                data-state={isChecked ? 'on' : 'off'}
                aria-label={option.label}
                aria-describedby={describedBy(option.endContent !== undefined && endId, option.description !== undefined && helpId)}
                disabled={off}
                readOnly={readOnly || undefined}
                data-testid={testId && `${testId}-${option.value}`}
                onClick={() => { if (!readOnly) choose(option.value); }}
                className={cx(r.option.base, r.option.variant[variant], variant === 'card' && r.option.card[isChecked && !off ? 'on' : 'off'])}
              >
                <view aria-hidden className={r.line.base}>
                  <text className={cx(r.ghost.base, r.label.variant[variant], r.label.size[size])}>{'\u200B'}</text>
                  <view className={cx(r.circle.base, r.circle.size[size], r.circle.state[`${isChecked ? 'on' : 'off'}${off ? 'Disabled' : ''}` as const], !isChecked && status?.type === 'error' && r.circle.invalid)}>
                    {isChecked && <view className={cx(r.dot.base, off && r.dot.disabled)} />}
                  </view>
                </view>
                {option.startContent !== undefined && <view aria-hidden className={cx(r.start.base, off && r.start.disabled)}>{option.startContent}</view>}
                <view className={r.text.base}>
                  {option.endContent === undefined ? label(option, off) : (
                    <view className={r.top.base}>
                      {label(option, off)}
                      <view id={endId} aria-hidden className={cx(r.end.base, off && r.end.disabled)}>{option.endContent}</view>
                    </view>
                  )}
                  {option.description !== undefined && <text id={helpId} className={r.description.base}>{option.description}</text>}
                </view>
              </button>
            );
          })}
        </view>
      )}
    </Field>
  );
}
