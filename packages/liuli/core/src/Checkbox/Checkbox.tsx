import { cx, useContext, useElement, useId, type Child, type Local, type ElementHandle } from '@lingxia/view';
import { useControlSize } from '../density';
import { type FieldOwnProps } from '../Field/Field';
import { FormFields } from '../internal/formFields';
import { liuliText } from '../i18n/text';
import { InfoTip } from '../InfoTip/InfoTip';
import { fieldRecipe } from '../Field/Field.recipe';
import { describedBy } from '../internal/describedBy';
import { Glyph } from '../internal/Glyph';
import { hasMessage, StatusRegion } from '../internal/StatusRegion';
import { checkboxRecipe as r } from './Checkbox.recipe';
import { dataOf } from '../internal/data';
import { useChangeAction } from '../internal/changeAction';

export type CheckboxBinding =
  | {
      /** A View-local cell the control reads and writes. */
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

export type CheckboxProps = FieldOwnProps & CheckboxBinding & {
  /** A `useElement()` handle on the checkbox: to focus it from code, as a Popover's `initialFocus`. */
  ref?: ElementHandle;
  /**
   * A change action, such as a Logic action. The box changes at once and reports busy to assistive tech while it runs, with no spinner;
   * if it fails, it changes back and says so in its status line. A rejection is logged with the label.
   */
  changeAction?: (value: boolean) => void | Promise<unknown>;
  /** Said in the status line when `changeAction` fails. Defaults to a short "try again", in the page's language. */
  failedMessage?: string;
  /** Before the label, after the mark: an icon, a logo, an avatar. Not read; the label names the option. */
  startContent?: Child;
  /** Trailing content at the end of the label's line: a price, a size, a count. Never shrinks, and is read after the label. */
  endContent?: Child;
  /** Stands for a set that is partly chosen: draws a dash and is read as mixed. A press asks for all; the app clears it when the set is all or none. @default false */
  indeterminate?: boolean;
  /** Shows its state and takes focus, but a press does not change it: a setting the person may see but not change here. @default false */
  readOnly?: boolean;
  className?: string;
  /** On the checkbox. */
  'data-testid'?: string;
};

/**
 * One on/off choice with a label and optional help text. The box, label and help text are one
 * control: a tap anywhere on them toggles it. It is named by the label and described by the help
 * text and status.
 */
/** The info row's `gap-1`. */
const infoGap = 4;

export function Checkbox(props: CheckboxProps) {
  const {
    label, labelHidden = false, description, status, required = false, hasRequiredMark: ownRequiredMark, optionalLabel: ownOptionalLabel, info,
    disabled = false, disabledMessage, size: ownSize, indeterminate = false, readOnly = false, changeAction, failedMessage, startContent, endContent, className, 'data-testid': testId,
  } = props;
  const size = useControlSize(ownSize);
  const id = useId();
  const helpId = `${id}-help`;
  const statusId = `${id}-status`;
  const endId = `${id}-end`;
  const optionalId = `${id}-optional`;
  // The marks follow a FormLayout's `marks` as a Field's do.
  const form = useContext(FormFields);
  const hasRequiredMark = ownRequiredMark ?? form.marks === 'required';
  const optionalLabel = ownOptionalLabel ?? (form.marks === 'optional' ? liuliText('@liuli.optional') : undefined);
  const hasOptional = optionalLabel !== undefined && !required && !labelHidden;
  const hasInfo = info !== undefined && !labelHidden;
  const checked = props.bind ? props.bind.value : props.value;
  const apply = (next: boolean) => { props.bind?.set(next); props.onChange?.(next); };
  const { isPending, failure, change } = useChangeAction('Checkbox', label, apply, changeAction, failedMessage);
  // A failed action is said where the field's own status goes, until the next change.
  const shownStatus = failure !== undefined ? { type: 'error' as const, message: failure } : status;
  const isMixed = indeterminate && !checked;
  const state = checked ? 'on' : isMixed ? 'mixed' : 'off';
  const help = disabled && disabledMessage ? disabledMessage : description;
  // With a description the checkbox takes the row and the info button holds the row's end, so a long
  // label wraps before it. A label that fits on one line with the button after it has the button
  // brought back to the label's end, as a lone label's is.
  const infoRow = useElement();
  const infoFill = useElement();
  const textColumn = useElement();
  const labelBox = useElement();
  const infoLine = useElement();
  const [rowBox, fillBox, textBox, labelSize, lineBox] = hasInfo && help !== undefined && endContent === undefined
    ? [infoRow.box, infoFill.box, textColumn.box, labelBox.box, infoLine.box] : [];
  const lead = fillBox && textBox ? fillBox.width - textBox.width : 0;
  const atLabel = rowBox && labelSize && lineBox && lead + labelSize.maxContentWidth + infoGap + lineBox.width <= rowBox.width + 0.5
    ? lead + labelSize.maxContentWidth + infoGap : undefined;
  const semantics = {
    'aria-label': label,
    'aria-describedby': describedBy(endContent !== undefined && endId, hasOptional && optionalId, help !== undefined && helpId, hasMessage(shownStatus) && statusId),
    'aria-invalid': status?.type === 'error' || undefined,
    'aria-required': required || undefined,
  };
  const labelOnly = (
    <text ref={hasOptional ? undefined : labelBox} className={cx(r.label.base, endContent !== undefined && !hasOptional && r.label.beside, r.label.size[size], disabled && r.label.disabled, labelHidden && r.label.hidden)}>
      {label}
      {required && hasRequiredMark && <span className={fieldRecipe.required.base}>{' *'}</span>}
    </text>
  );
  const labelText = !hasOptional ? labelOnly : (
    <view ref={labelBox} className={cx(fieldRecipe.labelRow.base, endContent !== undefined && r.label.beside)}>
      {labelOnly}
      <text id={optionalId} className={cx(fieldRecipe.optional.base, fieldRecipe.optional.size[size])}>{optionalLabel}</text>
    </view>
  );
  const content = (
    <view className={r.row.base}>
      <view aria-hidden className={r.line.base}>
        <text className={cx(r.ghost.base, r.label.size[size])}>{'\u200B'}</text>
        <view className={cx(r.box.base, r.box.size[size], r.box.state[`${checked || isMixed ? 'on' : 'off'}${disabled ? 'Disabled' : readOnly ? 'ReadOnly' : ''}` as const], !checked && !isMixed && status?.type === 'error' && r.box.invalid)}>
          {checked && <Glyph name="check" weight={2.5} className={r.mark.base} />}
          {isMixed && <view className={cx(r.dash.base, disabled && r.dash.disabled)} />}
        </view>
      </view>
      {startContent !== undefined && <view aria-hidden className={cx(r.start.base, disabled && r.start.disabled)}>{startContent}</view>}
      <view ref={textColumn} className={r.text.base}>
        {endContent === undefined ? labelText : (
          <view className={r.top.base}>
            {labelText}
            <view id={endId} aria-hidden className={cx(r.end.base, disabled && r.end.disabled)}>{endContent}</view>
          </view>
        )}
        {help !== undefined && <text id={helpId} className={r.description.base}>{help}</text>}
      </view>
    </view>
  );
  // With an action the box goes through `change`, which holds off a second change while one runs.
  const box = props.bind && !changeAction ? (
    <checkbox
      ref={props.ref}
      bind={props.bind} onChange={props.onChange}
      aria-label={semantics['aria-label']}
      aria-describedby={semantics['aria-describedby']}
      aria-invalid={semantics['aria-invalid']}
      aria-required={semantics['aria-required']}
      indeterminate={isMixed || undefined}
      disabled={disabled}
      readOnly={readOnly || undefined}
      data-testid={testId} {...dataOf(props)}
      data-state={state}
      className={cx(r.control.base, !readOnly && r.control.pressable, hasInfo && help === undefined && r.control.beside)}
    >
      {content}
    </checkbox>
  ) : (
    <checkbox
      ref={props.ref}
      value={checked}
      onChange={next => void change(next)}
      aria-busy={isPending || undefined}
      aria-label={semantics['aria-label']}
      aria-describedby={semantics['aria-describedby']}
      aria-invalid={semantics['aria-invalid']}
      aria-required={semantics['aria-required']}
      indeterminate={isMixed || undefined}
      disabled={disabled}
      readOnly={readOnly || undefined}
      data-testid={testId} {...dataOf(props)}
      data-state={state}
      className={cx(r.control.base, !readOnly && r.control.pressable, hasInfo && help === undefined && r.control.beside)}
    >
      {content}
    </checkbox>
  );
  return (
    <view className={cx(r.root.base, className)}>
      {/* The info button is a control of its own, so it sits beside the checkbox, never inside it. */}
      {hasInfo ? (
        help === undefined ? (
          <view className={cx(r.infoRow.base, r.infoRow.single)}>{box}<InfoTip label={info.label} content={info.content} size="sm" className={r.info.base} /></view>
        ) : (
          <view ref={infoRow} className={cx(r.infoRow.base, r.infoRow.described)}>
            <view ref={infoFill} className={r.infoFill.base}>{box}</view>
            <view ref={infoLine} className={cx(r.infoLine.base, atLabel !== undefined && r.infoLine.atLabel)} style={atLabel !== undefined ? { insetInlineStart: atLabel } : undefined}>
              <text aria-hidden className={cx(r.ghost.base, r.label.size[size])}>{'\u200B'}</text>
              <InfoTip label={info.label} content={info.content} size="sm" className={cx(r.info.base, r.info.onLine)} />
            </view>
          </view>
        )
      ) : box}
      <StatusRegion id={statusId} status={shownStatus} className={r.status.size[size]} />
    </view>
  );
}
