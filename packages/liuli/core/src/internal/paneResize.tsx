import { cx, useLocal, useView, type AdjustEvent, type Child, type PointerInputEvent } from '@lingxia/view';
import { liuliText } from '../i18n/text';

// The other pane's least width beside a dragged one, and an arrow key's step, in points.
const leastOther = 320;
const keyStep = 16;

export interface PaneResize {
  /** The pane's width now: the dragged one kept within its bounds, or `width` until a drag. */
  width: number;
  /** The edge to place last inside the pane, or `null` when it is not resizable. */
  handle: Child;
}

/**
 * A pane's inner edge that a pointer drags, or the arrow keys step, to widen or narrow it. `side` is
 * where the pane sits; its handle is on the opposite edge. Widths are kept within `min`..`max`, leaving
 * the other pane 320 pt of `total`.
 */
export function usePaneResize(options: {
  isEnabled: boolean;
  width: number;
  min: number;
  max: number;
  total: number | undefined;
  side: 'start' | 'end';
  label: string;
  classes: { handle: string; line: { rest: string; hover: string; held: string } };
  onWidthChange?: (width: number) => void;
  testId?: string;
}): PaneResize {
  const { isEnabled, width, min, max, total, side, label, classes, onWidthChange, testId } = options;
  const { env } = useView();
  const dragged = useLocal<number | null>(null);
  const grab = useLocal<{ x: number; width: number } | null>(null);
  const isOver = useLocal(false);
  const widest = Math.max(min, Math.min(max, (total ?? Infinity) - leastOther));
  const fitted = (next: number) => Math.round(Math.min(widest, Math.max(min, next)));
  if (!isEnabled) return { width, handle: null };
  const current = fitted(dragged.value ?? width);
  // A pane at the end grows as the pointer moves toward the start; in right-to-left the start is on the right.
  const outward = (side === 'end' ? -1 : 1) * (env.direction === 'rtl' ? -1 : 1);
  const onPointer = (event: PointerInputEvent) => {
    const { phase } = event;
    if (phase === 'hover') return isOver.value ? undefined : isOver.set(true);
    if (phase === 'leave') return isOver.set(false);
    if (phase === 'down') return grab.set({ x: event.pageX, width: current });
    const from = grab.value;
    if (!from) return;
    if (phase === 'move') return dragged.set(fitted(from.width + outward * (event.pageX - from.x)));
    grab.set(null);
    // A cancelled drag puts the pane back; a release keeps it where the pointer let go.
    if (phase === 'cancel') return dragged.set(from.width);
    if (phase === 'up') {
      const next = fitted(from.width + outward * (event.pageX - from.x));
      dragged.set(next);
      onWidthChange?.(next);
    }
  };
  const onAdjust = ({ direction }: AdjustEvent) => {
    const next = fitted(current + (direction === 'increment' ? keyStep : -keyStep));
    dragged.set(next);
    onWidthChange?.(next);
  };
  const handle = (
    <view
      onPointer={onPointer}
      onAdjust={onAdjust}
      pointerAxis="x"
      aria-label={liuliText('@liuli.resizePane', { name: label })}
      aria-valuenow={current}
      aria-valuemin={min}
      aria-valuemax={widest}
      data-testid={testId}
      className={classes.handle}
    >
      <view className={cx(classes.line[grab.value ? 'held' : isOver.value ? 'hover' : 'rest'])} />
    </view>
  );
  return { width: current, handle };
}
