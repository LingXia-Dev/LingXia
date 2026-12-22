import { cx, useId, useLocal, type Child } from '@lingxia/view';
import { PASSED_WIRING, wired, registerTriggerWrapper, type TriggerWiring } from '../internal/trigger';
import { tooltipRecipe as r } from './Tooltip.recipe';
import { dataOf } from '../internal/data';

export type TooltipPlacement = 'top' | 'bottom' | 'end' | 'start';

export interface TooltipProps {
  /** The trigger; any element but a Liuli button is wrapped in a plain button. An IconButton shows its label as a hint by itself. */
  children: Child;
  /** The hint: the trigger's own name in words, a few at most. It never says what the trigger's label lacks. */
  content: string;
  /** Which side of the trigger the hint opens on. @default 'top' */
  placement?: TooltipPlacement;
  /** Shows the hint from code; with `onOpenChange` to follow interest coming and going. Unset, interest shows and hides it. */
  open?: boolean;
  /** Runs when interest shows or hides the hint. */
  onOpenChange?: (open: boolean) => void;
  /** Leaves the trigger as it is, with no hint: a hint that says nothing new in this state. @default false */
  disabled?: boolean;
  /** Milliseconds interest must rest before the hint opens; 500 unless set. */
  openDelayMs?: number;
  /** Milliseconds after interest leaves before the hint closes; 250 unless set. The pointer may cross into the hint within `closeDelayMs`. */
  closeDelayMs?: number;
  /** On the trigger: the wrapper, or a Button or Link child without a test id of its own. The hint gets `<testid>-panel`. */
  'data-testid'?: string;
}

const areas = { top: 'top', bottom: 'bottom', end: 'inline-end', start: 'inline-start' } as const satisfies Record<TooltipPlacement, string>;

/**
 * A short hint shown while a pointer rests on its trigger or keyboard focus is on it, and on a
 * long press on a phone; never on a tap. It goes away by itself and describes the trigger while shown.
 */
export function Tooltip({ children, content, placement = 'top', open, onOpenChange, disabled = false, openDelayMs, closeDelayMs, 'data-testid': testId, ...attributes }: TooltipProps) {
  const id = useId();
  const textId = `${id}-text`;
  const held = useLocal(false);
  // Set when this tooltip is the trigger of a Popover or a menu: its button opens that one too.
  const passed = (attributes as Record<string, unknown>)[PASSED_WIRING] as TriggerWiring | undefined;
  // Off, the trigger stays as it is; as another overlay's trigger it still opens that one.
  if (disabled) return passed ? wired({ wiring: {}, passed, 'data-testid': testId, ...dataOf(attributes), children }) : <>{children}</>;
  const shown = open ?? held.value;
  return (
    <>
      {wired({ wiring: { interestFor: id, describedBy: shown ? textId : undefined }, passed, 'data-testid': testId, ...dataOf(attributes), children })}
      <popover
        id={id} mode="hint" openDelayMs={openDelayMs} closeDelayMs={closeDelayMs}
        role="tooltip"
        open={open}
        onOpenChange={next => { held.set(next); onOpenChange?.(next); }}
        data-testid={testId && `${testId}-panel`}
        style={{ positionArea: areas[placement] }}
        className={cx(r.bubble.base, r.bubble.offset[placement])}
      >
        <text id={textId} className={r.text.base}>{content}</text>
      </popover>
    </>
  );
}
registerTriggerWrapper(Tooltip);
