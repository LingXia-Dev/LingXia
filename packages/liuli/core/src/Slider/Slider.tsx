import { cx, haptics, useContext, useEnv, useId, useLocal, type ElementHandle, type Local } from '@lingxia/view';
import { liuliText } from '../i18n/text';
import { type FieldOwnProps } from '../Field/Field';
import { FormFields } from '../internal/formFields';
import { fieldRecipe } from '../Field/Field.recipe';
import { InfoTip } from '../InfoTip/InfoTip';
import { describedBy } from '../internal/describedBy';
import { hasMessage, StatusRegion } from '../internal/StatusRegion';
import { sliderRecipe as r } from './Slider.recipe';
import { dataOf } from '../internal/data';

export type SliderVariant = 'standalone' | 'row';

export type SliderSize = 'sm' | 'md';

/** A range's two ends, lower first. */
export type SliderRange = readonly [number, number];

export type SliderBinding =
  | {
      /** A View-local cell the slider reads and writes. */
      bind: Local<number>;
      value?: never;
      onChange?: (value: number) => void;
      /** Runs once when a drag ends, with the value it ended on: for work too heavy to do at every step, such as saving. */
      onChangeEnd?: (value: number) => void;
      thumbLabels?: never;
      minStepsBetweenThumbs?: never;
    }
  | {
      bind?: never;
      /** The app's value; pass `onChange` with it. */
      value: number;
      /** Runs with each new value while dragging, snapped to `step`. */
      onChange: (value: number) => void;
      onChangeEnd?: (value: number) => void;
      thumbLabels?: never;
      minStepsBetweenThumbs?: never;
    }
  | {
      /** Two thumbs that cannot cross, for a range such as a price from and to; a cell holding `[lower, upper]`. */
      bind: Local<SliderRange>;
      value?: never;
      onChange?: (value: SliderRange) => void;
      onChangeEnd?: (value: SliderRange) => void;
      /** Each thumb's name, read after the slider's label: `['Minimum', 'Maximum']`. */
      thumbLabels: readonly [string, string];
      /** The fewest steps the thumbs keep apart: the one being moved stops there. @default 0 */
      minStepsBetweenThumbs?: number;
      bufferedValue?: never;
      hasValueBubble?: never;
    }
  | {
      bind?: never;
      /** Two thumbs that cannot cross: `[lower, upper]`. */
      value: SliderRange;
      onChange: (value: SliderRange) => void;
      onChangeEnd?: (value: SliderRange) => void;
      thumbLabels: readonly [string, string];
      minStepsBetweenThumbs?: number;
      bufferedValue?: never;
      hasValueBubble?: never;
    };

/** A named point on the track. */
export interface SliderMark {
  value: number;
  /** Drawn under the tick, as the app writes it: "Small", "0", "100%". */
  label?: string;
}

export type SliderOrientation = 'horizontal' | 'vertical';

export type SliderProps = Omit<FieldOwnProps, 'size'> & SliderBinding & {
  /**
   * The value in words, drawn at the end of the label row and read as the value: "40%",
   * "1:24 of 3:10". Liuli formats no numbers.
   */
  valueLabel?: string;
  /** While the thumb is held, `valueLabel` shows in a bubble over it, where the finger does not cover it. @default false */
  hasValueBubble?: boolean;
  /** A second, quieter range from `min`, such as how much of a recording has loaded. */
  bufferedValue?: number;
  /** @default 0 */
  min?: number;
  /** @default 100 */
  max?: number;
  /** The value snaps to it. @default 1 */
  step?: number;
  /** Ticks under the track, with optional labels, in ascending order: the ends of the scale, or each step of a short one. */
  marks?: readonly SliderMark[];
  /** `sm` for dense rows and media controls. @default 'md' */
  size?: SliderSize;
  /**
   * `vertical` runs up from `min` at the bottom, as a level or a fader: 160 tall (128 at `sm`), with
   * no marks or bubble; a range's bottom thumb comes first. @default 'horizontal'
   */
  orientation?: SliderOrientation;
  /**
   * `row` sits in a list group among `Item` rows: the row's padding, the Item label style, the
   * value at the end in muted. @default 'standalone'
   */
  variant?: SliderVariant;
  /** A `useElement()` handle attached to the slider: to focus it, as a Popover's `initialFocus`. */
  ref?: ElementHandle;
  className?: string;
  /** On the slider. */
  'data-testid'?: string;
};

/** A value, or a range between two thumbs, picked along a track, with a label row that can show it in words. */
export function Slider(props: SliderProps) {
  const {
    label, labelHidden = false, valueLabel, bufferedValue, description, status, required = false, hasRequiredMark: ownRequiredMark, optionalLabel: ownOptionalLabel, info,
    min = 0, max = 100, step = 1, size = 'md', variant = 'standalone', marks, disabled = false, disabledMessage, ref, className, 'data-testid': testId,
    orientation = 'horizontal',
  } = props;
  const { highContrast, reducedMotion, motionScale } = useEnv();
  const motion = !reducedMotion && motionScale !== 0;
  const lens = !highContrast && motion;
  const isVertical = orientation === 'vertical';
  if (isVertical && ((marks?.length ?? 0) > 0 || props.hasValueBubble)) throw Error(`Slider "${label}": marks and the value bubble sit under and over a slider that runs across; leave them off a vertical one`);
  if (isVertical && variant === 'row') throw Error(`Slider "${label}": a list row is a horizontal slider; a vertical one is standalone`);
  const id = useId();
  const held = useLocal(false);
  const form = useContext(FormFields);
  const hasRequiredMark = ownRequiredMark ?? form.marks === 'required';
  const optionalLabel = ownOptionalLabel ?? (form.marks === 'optional' ? liuliText('@liuli.optional') : undefined);
  const [helpId, statusId, optionalId] = [`${id}-help`, `${id}-status`, `${id}-optional`];
  const hasOptional = optionalLabel !== undefined && !required && !labelHidden;
  const hasInfo = info !== undefined && !labelHidden;
  const help = disabled && disabledMessage !== undefined ? disabledMessage : description;
  const shared = {
    'aria-label': label,
    'aria-describedby': describedBy(hasOptional && optionalId, help !== undefined && helpId, hasMessage(status) && statusId),
    'aria-invalid': status?.type === 'error' || undefined,
    'aria-required': required || undefined,
    min,
    max,
    step,
    disabled: disabled,
    ref,
    onPressChange: props.hasValueBubble ? (event: { pressed: boolean }) => held.set(event.pressed) : undefined,
    'data-testid': testId, ...dataOf(props),
    orientation: isVertical ? 'vertical' as const : undefined,
    className: cx(r.control.base, motion && !disabled && r.control.motion, isVertical ? r.control.vertical[size] : r.control.size[size], lens && !disabled && r.control.glass),
  };
  // The thumb being moved stops where it would come closer to the other than the fewest steps allowed.
  const apart = (next: SliderRange, before: SliderRange): SliderRange => {
    const gap = (props.minStepsBetweenThumbs ?? 0) * step;
    if (next[1] - next[0] >= gap) return next;
    return next[0] !== before[0]
      ? [Math.max(min, next[1] - gap), next[1]]
      : [next[0], Math.min(max, next[0] + gap)];
  };
  // A thumb ticks as it reaches or passes a mark, as a native slider with ticks does.
  const crossed = (from: number, to: number) => marks?.some(mark => mark.value !== from && (mark.value - from) * (mark.value - to) <= 0) ?? false;
  const control = props.thumbLabels !== undefined ? (
    // A range takes its values and its end straight from the primitive; its value words stay in the label row.
    <slider
      values={props.bind ? props.bind.value : props.value}
      onChange={next => {
        const before = props.bind ? props.bind.value : props.value;
        const kept = apart(next, before);
        if (crossed(before[0], kept[0]) || crossed(before[1], kept[1])) haptics();
        props.bind?.set(kept);
        props.onChange?.(kept);
      }}
      onChangeEnd={props.onChangeEnd}
      thumbLabels={props.thumbLabels}
      {...shared}
    />
  ) : (() => {
    const single = { ...shared, 'aria-valuetext': valueLabel, bufferedValue, onChangeEnd: props.onChangeEnd };
    if (marks?.length) {
      const current = props.bind ? props.bind.value : props.value;
      const change = (next: number) => {
        if (crossed(current, next)) haptics();
        props.bind?.set(next);
        props.onChange?.(next);
      };
      return <slider value={current} onChange={change} {...single} />;
    }
    return props.bind ? <slider bind={props.bind} onChange={props.onChange} {...single} /> : <slider value={props.value} onChange={props.onChange} {...single} />;
  })();
  return (
    <view className={cx(r.root.base, r.root.variant[variant], className)}>
      {(!labelHidden || valueLabel !== undefined) && (
        <view className={r.header.base}>
          {/* The slider carries the label as its name and the words as its value, so neither is read twice. */}
          <view className={fieldRecipe.labelRow.base}>
            <text aria-hidden className={cx(r.label.base, r.label.variant[variant], disabled && r.label.disabled, labelHidden && r.label.hidden)}>
              {label}
              {required && hasRequiredMark && <span className={fieldRecipe.required.base}>{' *'}</span>}
            </text>
            {hasOptional && <text id={optionalId} className={cx(fieldRecipe.optional.base, fieldRecipe.optional.size.md)}>{optionalLabel}</text>}
            {hasInfo && <InfoTip label={info.label} content={info.content} size="sm" className={cx(fieldRecipe.info.base, fieldRecipe.info.size.md)} />}
          </view>
          {valueLabel !== undefined && <text aria-hidden className={cx(r.value.base, r.value.variant[variant], held.value && props.hasValueBubble && r.value.held)}>{valueLabel}</text>}
        </view>
      )}
      {props.hasValueBubble && valueLabel !== undefined && props.thumbLabels === undefined ? (
        <view className={r.held.base}>
          {control}
          {held.value && (
            // Seated as a mark is, at the value's share of the width the thumb's center travels.
            <view aria-hidden className={cx(r.bubbleRow.base, r.bubbleRow.size[size])} data-testid={testId && `${testId}-bubble`}>
              <view style={{ width: `${Math.min(100, Math.max(0, (((props.bind ? props.bind.value : props.value) as number) - min) / (max - min) * 100))}%` }} />
              <view className={r.bubbleSeat.base}>
                <view className={r.bubble.base}><text className={r.bubbleText.base}>{valueLabel}</text></view>
              </view>
            </view>
          )}
        </view>
      ) : control}
      {marks !== undefined && marks.length > 0 && (
        <view aria-hidden className={cx(r.marks.base, r.marks.size[size])}>
          {marks.map((mark, index) => {
            const at = ((mark.value - min) / (max - min)) * 100;
            const before = index === 0 ? 0 : ((marks[index - 1].value - min) / (max - min)) * 100;
            const edge = mark.value <= min ? 'start' : mark.value >= max ? 'end' : 'middle';
            return [
              <view key={`gap-${mark.value}`} style={{ width: `${at - before}%` }} />,
              <view key={`mark-${mark.value}`} className={cx(r.mark.base, r.mark.edge[edge])}>
                <view className={r.tick.base} />
                {mark.label !== undefined && <text className={r.markLabel.base}>{mark.label}</text>}
              </view>,
            ];
          })}
        </view>
      )}
      {help !== undefined && <text id={helpId} className={r.description.base}>{help}</text>}
      <StatusRegion id={statusId} status={status} />
    </view>
  );
}
