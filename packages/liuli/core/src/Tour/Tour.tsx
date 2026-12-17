import { cx, reveal, useId, useLocal, type Local } from '@lingxia/view';
import { liuliText } from '../i18n/text';
import { Button } from '../Button/Button';
import { tourRecipe as r } from './Tour.recipe';
import { dataOf } from '../internal/data';

export type TourPlacement = 'bottom' | 'top' | 'end' | 'start';

export interface TourStep {
  /** The `id` of the element this step points at. A step whose element is not on the page is passed over. */
  target: string;
  /** What the target is called, for assistive tech: "The New note button". */
  targetLabel: string;
  title: string;
  /** One or two sentences under the title. */
  description: string;
  /** Which side of the target the callout sits on; beside it, it flips for room. @default 'bottom' */
  placement?: TourPlacement;
}

export type TourBinding =
  | {
      /** A View-local cell the control reads and writes; use it or `value` with `onChange`. */
      bind: Local<number | null>;
      value?: never;
      onChange?: (step: number | null) => void;
    }
  | {
      bind?: never;
      /** The step in view, from 0, or null while the tour is not running. The app holds it. */
      value: number | null;
      /** Runs with the next step to show, and with null when the tour ends: finished, or skipped. */
      onChange: (step: number | null) => void;
    };

export type TourProps = TourBinding & {
  steps: readonly TourStep[];
  /** Runs when the last step\'s button is pressed, before the tour ends. */
  onFinish?: () => void;
  /** "Next". Defaults to "Next" in the page's language. */
  nextLabel?: string;
  /** "Back". Defaults to "Back" in the page's language. */
  backLabel?: string;
  /** "Skip": ends the tour from any step but the last. Defaults to "Skip" in the page's language. */
  skipLabel?: string;
  /** "Done": on the last step. Defaults to "Done" in the page's language. */
  doneLabel?: string;
  /** Where the tour is, written by the app: `(index, count) => \`${index + 1} of ${count}\``, `index` counting from 0. Defaults to "2 of 5" in the page's language. */
  stepLabel?: (index: number, count: number) => string;
  /**
   * Dims the page but a hole around the target, which follows it as it moves or scrolls; presses inside the hole
   * still reach the target, presses on the dimmed rest do nothing. For a step that must be seen before anything else is touched. @default false
   */
  hasSpotlight?: boolean;
  /** On the callout. */
  'data-testid'?: string;
};

const areas = { bottom: 'bottom', top: 'top', end: 'inline-end', start: 'inline-start' } as const satisfies Record<TourPlacement, string>;
const sides = ['bottom', 'top', 'end', 'start'] as const satisfies readonly TourPlacement[];
// Points of page between the target's edge and the dimming.
const spotlightPadding = 6;

/** A few callouts, one at a time, each pointing at something on the page. */
export function Tour({ steps, bind, value: own, onChange: ownChange, onFinish, nextLabel = liuliText('@liuli.next'), backLabel = liuliText('@liuli.back'), skipLabel = liuliText('@liuli.skip'), doneLabel = liuliText('@liuli.done'), stepLabel = (index: number, count: number) => liuliText('@liuli.stepOf', { step: index + 1, count }), hasSpotlight = false, 'data-testid': testId, ...attributes }: TourProps) {
  const step = bind ? bind.value : own;
  const onStepChange = (next: number | null) => { bind?.set(next); ownChange?.(next); };
  const id = useId();
  const at = step === null ? null : Math.min(Math.max(0, step), steps.length - 1);
  const current = at === null ? undefined : steps[at];
  const placement = current?.placement ?? 'bottom';
  // Which way the person last moved, so a step whose target is missing is passed over that way.
  const heading = useLocal<1 | -1>(1);
  // The target is brought into view before its callout is shown beside it.
  const go = (next: number | null) => {
    if (next !== null) { heading.set(at !== null && next < at ? -1 : 1); reveal(steps[next].target); }
    onStepChange(next);
  };
  // Nothing but its target leaving closes a manual popover: the target is not on the page.
  const passOver = () => {
    const next = at === null ? null : at + heading.value;
    if (next === null || next < 0 || next >= steps.length) onStepChange(null);
    else { reveal(steps[next].target); onStepChange(next); }
  };
  const isLast = at !== null && at === steps.length - 1;
  return (
    <popover
      id={id} mode="manual"
      anchor={current?.target ?? steps[0]?.target}
      spotlight={hasSpotlight ? spotlightPadding : undefined}
      open={current !== undefined}
      onOpenChange={open => { if (!open) passOver(); }}
      // Escape, back or a screen reader's dismiss ends the tour, as Skip does.
      closedBy="closerequest"
      onCloseRequest={event => { event.preventDefault(); go(null); }}
      // A dialog popover moves keyboard focus into the callout as it opens, so its buttons are reachable.
      role="dialog"
      aria-label={current === undefined ? undefined : `${current.targetLabel}: ${current.title}`}
      data-testid={testId} {...dataOf(attributes)}
      style={{ positionArea: areas[placement] }}
      className={r.callout.base}
    >
      {/* One caret per edge, on the target's center line; each shows only on the side the callout ended on. */}
      {sides.map(side => <view key={side} aria-hidden className={cx(r.caret.base, r.caret.side[side])} data-testid={testId && `${testId}-caret-${side}`} />)}
      {current !== undefined && at !== null && (
        <>
          <text role="heading" aria-level={2} className={r.title.base}>{current.title}</text>
          <text className={r.description.base}>{current.description}</text>
          <view className={r.footer.base}>
            <text className={r.count.base}>{stepLabel(at, steps.length)}</text>
            <view className={r.actions.base}>
              {!isLast && <Button label={skipLabel} variant="ghost" size="sm" onClick={() => go(null)} className={r.quiet.base} data-testid={testId && `${testId}-skip`} />}
              {at > 0 && <Button label={backLabel} variant="ghost" size="sm" onClick={() => go(at - 1)} className={r.quiet.base} data-testid={testId && `${testId}-back`} />}
              <Button
                label={isLast ? doneLabel : nextLabel}
                size="sm"
                onClick={() => { if (isLast) { onFinish?.(); go(null); } else go(at + 1); }}
                data-testid={testId && `${testId}-next`}
              />
            </view>
          </view>
        </>
      )}
    </popover>
  );
}
