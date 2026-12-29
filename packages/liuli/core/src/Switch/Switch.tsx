import { cx, useContext, useEnv, useId, type Local } from '@lingxia/view';
import { describedBy } from '../internal/describedBy';
import { StatusRegion } from '../internal/StatusRegion';
import { Glyph } from '../internal/Glyph';
import { ItemStatusContext } from '../internal/itemStatus';
import { switchRecipe as r } from './Switch.recipe';
import { dataOf } from '../internal/data';
import { useChangeAction } from '../internal/changeAction';
import { registerControl } from '../internal/trigger';
import { useControlSize } from '../density';
import { InfoTip } from '../InfoTip/InfoTip';
import type { FieldInfo } from '../Field/Field';

export type SwitchVariant = 'standalone' | 'row';

export type SwitchSize = 'sm' | 'md';

export type SwitchBinding =
  | {
      /** A View-local cell the switch reads and writes. */
      bind: Local<boolean>;
      value?: never;
      onChange?: (value: boolean) => void;
    }
  | {
      bind?: never;
      /** The app's value; pass `onChange` with it. */
      value: boolean;
      /** Runs with the new value; the app passes it back as `value`. */
      onChange: (value: boolean) => void;
    };

export type SwitchProps = SwitchBinding & {
  /** The visible label and the switch's name. Say what is on, not the action: "Wi-Fi", "Sync over mobile data". */
  label: string;
  /** Help text under the label, read as the switch's description. */
  description?: string;
  /**
   * An info button after the label that opens a note. The words then sit beside the track as their
   * own part: the track alone flips the switch, so the button can be pressed. A `row` keeps its padding
   * but neither lights nor rings as one target. Ignored with `labelHidden`.
   */
  info?: FieldInfo;
  /** Keeps `label` as the name and draws only the track, for a switch whose row already says what it sets. Help text is not drawn either. @default false */
  labelHidden?: boolean;
  /** @default false */
  disabled?: boolean;
  /** Why it is disabled: shown in place of `description` while disabled, and read as the description. */
  disabledMessage?: string;
  /** Shows its state and takes focus, but a press does not change it: a setting the person may see but not change here. @default false */
  readOnly?: boolean;
  /**
   * A change action, such as a Logic action. The switch flips at once and reports busy to assistive tech while it runs, with no spinner;
   * if it fails, the switch flips back and says so under its label. A rejection is logged with the label.
   */
  changeAction?: (value: boolean) => void | Promise<unknown>;
  /** Said under the label when `changeAction` fails. Defaults to a short "try again", in the page's language. */
  failedMessage?: string;
  /** `sm` for dense rows. By default `sm` inside a compact `DensityProvider`, else `md`. */
  size?: SwitchSize;
  /** `row` sits in a list group among `Item` rows, with the row's padding and height. @default 'standalone' */
  variant?: SwitchVariant;
  className?: string;
  /** On the switch. */
  'data-testid'?: string;
};

/** A setting that takes effect at once: on or off, label at the start, track at the end. */
export function Switch(props: SwitchProps) {
  const { label, description: own, info, labelHidden = false, disabled = false, disabledMessage, readOnly = false, changeAction, failedMessage, size: ownSize, variant = 'standalone', className, 'data-testid': testId } = props;
  const { highContrast, reducedMotion, motionScale } = useEnv();
  const lens = !highContrast && !reducedMotion && motionScale !== 0;
  const size = useControlSize(ownSize);
  const description = disabled && disabledMessage !== undefined ? disabledMessage : own;
  const id = useId();
  const helpId = `${id}-help`;
  const failureId = `${id}-failure`;
  const value = props.bind ? props.bind.value : props.value;
  const apply = (next: boolean) => { props.bind?.set(next); props.onChange?.(next); };
  // Label-hidden inside an Item, the row draws the failure under its own words.
  const toRow = useContext(ItemStatusContext);
  const inRow = labelHidden && toRow !== undefined;
  const { isPending, failure, change } = useChangeAction('Switch', label, apply, changeAction, failedMessage, inRow ? toRow : undefined);
  // With an info button the label is drawn beside the switch, which carries it as its name.
  const hasInfo = info !== undefined && !labelHidden;
  const semantics = {
    'aria-label': label,
    'aria-describedby': describedBy(description !== undefined && !labelHidden && helpId, failure !== undefined && failureId),
    disabled: disabled,
    readOnly: readOnly || undefined,
    // An action's wait is silent, like the platform switches: busy to assistive tech, no spinner, no reflow.
    'aria-busy': isPending || undefined,
    'data-testid': testId, ...dataOf(props),
    'data-state': value ? 'on' : 'off',
    className: cx(r.control.base, r.control.size[size], lens && !disabled && !readOnly && r.control.glass[size], r.control.variant[hasInfo ? 'standalone' : variant], variant === 'row' && !hasInfo && !readOnly && r.control.pressableRow, labelHidden && r.control.bare, hasInfo && r.control.beside),
  };
  const words = (
    <view className={cx(r.text.base, hasInfo && r.text.beside)}>
      {hasInfo ? (
        <view className={r.labelRow.base}>
          <text aria-hidden className={cx(r.label.base, disabled && r.label.disabled)}>{label}</text>
          <InfoTip label={info.label} content={info.content} size="sm" />
        </view>
      ) : <text className={cx(r.label.base, disabled && r.label.disabled)}>{label}</text>}
      {description !== undefined && <text id={helpId} aria-hidden={hasInfo || undefined} className={r.description.base}>{description}</text>}
      {changeAction && <StatusRegion id={failureId} status={failure === undefined ? undefined : { type: 'error', message: failure }} className={r.failure.base} />}
    </view>
  );
  const content = labelHidden || hasInfo ? undefined : words;
  const control = props.bind && !changeAction ? (
    <switch key="control" bind={props.bind} onChange={props.onChange} {...semantics}>{content}</switch>
  ) : (
    <switch key="control" value={value} onChange={next => void change(next)} {...semantics}>{content}</switch>
  );
  if (hasInfo) {
    return <view className={cx(r.root.base, r.root.variant[variant], r.root.beside, className)}>{words}{control}</view>;
  }
  if (!labelHidden || !changeAction) {
    // With an action the switch goes through `change`, which holds off a second flip while one runs.
    return <view className={cx(r.root.base, r.root.variant[variant], className)}>{control}</view>;
  }
  // No words to put a failure under: it is announced, describes the switch, and is marked beside it (or in the Item's row).
  return (
    <view className={cx(r.root.base, r.root.variant[variant], r.root.hidden, className)}>
      {failure !== undefined && !inRow && (
        <view key="mark" role="img" aria-label={failure} data-testid={testId && `${testId}-failure`} className={r.failureMark.base}>
          <Glyph name="error" side={18} className={r.failureMark.icon} />
        </view>
      )}
      {control}
      <view key="alert" id={failureId} role="alert" className={r.alert.base}>{failure !== undefined && <text>{failure}</text>}</view>
    </view>
  );
}
registerControl(Switch);
