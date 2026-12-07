import { cx } from '@lingxia/view';
import { tooltipRecipe as r } from '../Tooltip/Tooltip.recipe';

/**
 * A Tooltip's bubble for words the trigger already gives assistive tech (its name or its
 * description), so the bubble itself is not read. The trigger names it with `interestFor`.
 */
export function HoverHint({ id, text }: { id: string; text: string }) {
  return (
    <popover id={id} mode="hint" role="tooltip" style={{ positionArea: 'top' }} className={cx(r.bubble.base, r.bubble.offset.top)}>
      <text aria-hidden className={r.text.base}>{text}</text>
    </popover>
  );
}
