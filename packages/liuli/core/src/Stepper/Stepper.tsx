import { cx, useElement, type Child, type Local } from '@lingxia/view';
import { liuliText } from '../i18n/text';
import { Glyph } from '../internal/Glyph';
import { stepperRecipe as r } from './Stepper.recipe';
import { dataOf } from '../internal/data';

export type StepperOrientation = 'horizontal' | 'vertical';
type StepState = 'done' | 'current' | 'upcoming' | 'error';

export interface StepperStep {
  /** Identifies the step: its test id is `<testid>-<id>`. */
  id: string;
  label: string;
  /** A second line; vertical only. */
  description?: string;
  /** Marks a step with a problem to fix, such as a rejected payment: a danger mark in place of its number or tick, read as needing attention. @default false */
  invalid?: boolean;
  /** A finished step that cannot be gone back to: it stays a plain step, not a button. @default false */
  disabled?: boolean;
  /** A step that may be skipped: "Optional" under its label, in the page's language, and read with it. @default false */
  optional?: boolean;
  /** Something at the end of the step's row, such as a time estimate or an edit button; vertical only. */
  endContent?: Child;
}

export type StepperBinding =
  | {
      /** A View-local cell the control reads and writes; use it or `value` with `onChange`. */
      bind: Local<number>;
      value?: never;
      onChange?: (index: number) => void;
    }
  | {
      bind?: never;
      /** The index of the step in progress, from 0; `steps.length` when every step is done. */
      value: number;
      /** Makes a finished step a button that goes back to it; runs with its index. */
      onChange?: (index: number) => void;
    };

export type StepperProps = StepperBinding & {
  /** Names the steps for assistive tech: "Checkout steps". */
  label: string;
  /** The steps, in order. */
  steps: readonly StepperStep[];
  /** What a screen reader hears for a finished step. Defaults to "Done" in the page's language. */
  doneLabel?: string;
  /** For a step not yet reached. Defaults to "Not started" in the page's language. */
  upcomingLabel?: string;
  /** For a step with a problem to fix. Defaults to "Needs attention" in the page's language. */
  errorLabel?: string;
  /** `horizontal` suits up to four short labels, and where each step would be narrower than a short label it becomes one line, the step in progress and "2 / 4"; `vertical` any number, with descriptions. @default 'vertical' */
  orientation?: StepperOrientation;
  className?: string;
  'data-testid'?: string;
};

// A horizontal step narrower than this cannot show a short label beside its marker and line.
const stepFrom = 96;

/** Where someone is in a task with a known number of steps. */
export function Stepper({ label, steps, bind, value: own, doneLabel, upcomingLabel, errorLabel, onChange: ownChange, orientation = 'vertical', className, 'data-testid': testId, ...attributes }: StepperProps) {
  const current = bind ? bind.value : own;
  // Bound, a finished step is a button that goes back to it.
  const onStepClick = bind ? (index: number) => { bind.set(index); ownChange?.(index); } : ownChange;
  const isRow = orientation === 'horizontal';
  const box = useElement();
  const stateOf = (index: number): StepState => (steps[index]?.invalid ? 'error' : index < current ? 'done' : index === current ? 'current' : 'upcoming');
  // The step in progress is marked current, which readers say themselves, so it has no word of its own.
  const stateName = (state: StepState) => (state === 'done' ? doneLabel ?? liuliText('@liuli.step.done')
    : state === 'upcoming' ? upcomingLabel ?? liuliText('@liuli.step.upcoming')
      : state === 'error' ? errorLabel ?? liuliText('@liuli.step.error') : undefined);
  const optionalName = liuliText('@liuli.step.optional');
  const width = box.box?.width;
  if (isRow && width !== undefined && width < steps.length * stepFrom) {
    // Past the last step, the last one stays named, ticked.
    const at = Math.min(current, steps.length - 1);
    const step = steps[at];
    const state = stateOf(at);
    const name = [label, liuliText('@liuli.stepOf', { step: at + 1, count: steps.length }), step.label, step.optional && optionalName, stateName(state)].filter(Boolean).join(', ');
    return (
      <view ref={box} aria-label={name} aria-current={at === current ? 'step' : undefined} data-testid={testId} {...dataOf(attributes)} className={cx(r.compact.base, className)}>
        <view className={r.compact.row}>
          <text className={cx(r.label.base, r.label.state[state], r.compact.label)}>{step.label}</text>
          {step.optional && <text className={r.optional.base}>{optionalName}</text>}
          <text className={r.compact.count}>{`${at + 1} / ${steps.length}`}</text>
        </view>
        <view aria-hidden className={r.compact.bar}>
          {steps.map((other, index) => (
            <view key={other.id} className={cx(r.compact.segment, stateOf(index) === 'error' ? r.compact.error : index <= current ? r.line.done : r.line.ahead)} />
          ))}
        </view>
      </view>
    );
  }
  return (
    <view ref={box} role="list" aria-label={label} data-testid={testId} {...dataOf(attributes)} className={cx(r.root.base, r.root.orientation[orientation], className)}>
      {steps.map((step, index) => {
        const progress = index < current ? 'done' : index === current ? 'current' : 'upcoming';
        const state = stateOf(index);
        const canGoBack = progress === 'done' && !step.disabled && onStepClick !== undefined;
        const isLast = index === steps.length - 1;
        const marker = (
          <view aria-hidden className={cx(r.marker.base, r.marker.state[state])}>
            {state === 'error'
              ? <Glyph name="error" className={r.marker.tick} />
              : state === 'done'
                ? <Glyph name="check" weight={2.5} className={r.marker.tick} />
                : <text className={cx(r.number.base, r.number.state[state])}>{String(index + 1)}</text>}
          </view>
        );
        // The line to the next step is filled once this step is done.
        const line = !isLast && <view aria-hidden className={cx(r.line.base, r.line.orientation[orientation], progress === 'done' ? r.line.done : r.line.ahead)} />;
        const text = (
          <view className={cx(r.text.base, r.text.orientation[orientation])}>
            <text className={cx(r.label.base, r.label.state[state], isRow && r.label.row)}>{step.label}</text>
            {step.optional && <text className={cx(r.optional.base, isRow && r.label.row)}>{optionalName}</text>}
            {!isRow && step.description !== undefined && <text className={r.description.base}>{step.description}</text>}
          </view>
        );
        const body = isRow
          ? [<view key="rail" className={r.rail.row}>{marker}{line}</view>, <view key="text">{text}</view>]
          : [<view key="rail" className={r.rail.column}>{marker}{line}</view>, <view key="text" className={cx(r.body.column, !isLast && r.body.gap)}>{text}</view>];
        const name = [step.label, step.optional && optionalName, stateName(state)].filter(Boolean).join(', ');
        const hasEnd = !isRow && step.endContent !== undefined;
        const shape = cx(r.step.base, r.step.orientation[orientation], hasEnd && r.step.beforeEnd);
        return (
          <view key={step.id} role="listitem" aria-label={canGoBack || hasEnd ? undefined : name} aria-current={!hasEnd && progress === 'current' ? 'step' : undefined} className={cx(isRow && !isLast && r.item.grow, isRow && r.item.row, hasEnd && r.item.withEnd)}>
            {canGoBack
              ? <button aria-label={name} onClick={() => onStepClick(index)} data-testid={testId && `${testId}-${step.id}`} className={cx(shape, r.step.pressable)}>{body}</button>
              : <view aria-label={hasEnd ? name : undefined} aria-current={hasEnd && progress === 'current' ? 'step' : undefined} data-testid={testId && `${testId}-${step.id}`} className={shape}>{body}</view>}
            {hasEnd && <view className={r.end.base}>{step.endContent}</view>}
          </view>
        );
      })}
    </view>
  );
}
