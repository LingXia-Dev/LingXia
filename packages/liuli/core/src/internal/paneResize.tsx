import { cx, useEnv, useLocal, type AdjustEvent, type BoxSize, type Child, type PointerInputEvent } from '@lingxia/view';
import { contentHinge } from './hinge';
import { liuliText } from '../i18n/text';

const mainTarget = 360;
const sideFloor = 240;
const keyStep = 16;

export function paneSize(width: number) {
  return width >= 600 ? 'regular' : 'compact';
}

// A full-page layout already knows its new width before the previous frame's box catches up.
export function usePaneFrame() {
  const { width: pageWidth, height, hinge } = contentHinge(useEnv());
  const constrained = useLocal<number | null>(null);
  const onLayout = ({ width }: BoxSize) => {
    const next = Math.abs(width - pageWidth) <= 0.5 ? null : width;
    if (next !== constrained.value) constrained.set(next);
  };
  // Only a vertical seam depends on spanning the page width.
  const fits = hinge?.orientation !== 'vertical' ||
    (constrained.value === null && hinge.x >= sideFloor && pageWidth - hinge.x - Math.max(0, hinge.width) >= sideFloor);
  return { total: constrained.value ?? pageWidth, height, onLayout, hinge: fits ? hinge : null };
}

export interface PaneResize {
  width: number;
  minWidth: number;
  mainBasis: number;
  fittedWidth: number;
  /** The edge to place last inside the pane, or `null` when it is not resizable. */
  handle: Child;
}

/** Drag or step the inner edge of the list or aside. */
export function usePaneResize(options: {
  isEnabled: boolean;
  width: number;
  min?: number;
  max: number;
  total: number;
  side: 'start' | 'end';
  label: string;
  classes: { handle: string; line: { rest: string; hover: string; held: string } };
  onWidthChange?: (width: number) => void;
  testId?: string;
}): PaneResize {
  const { isEnabled, width, min, max, total, side, label, classes, onWidthChange, testId } = options;
  const env = useEnv();
  const dragged = useLocal<number | null>(null);
  const grab = useLocal<{ x: number; width: number; previous: number | null } | null>(null);
  const isOver = useLocal(false);
  const narrowest = min ?? Math.min(sideFloor, width);
  const preferred = isEnabled ? Math.min(max, Math.max(narrowest, dragged.value ?? width)) : width;
  // The side pane shrinks to its floor before the main pane gives up any of its 360 pt.
  const minWidth = Math.min(sideFloor, preferred);
  const mainBasis = Math.min(mainTarget, Math.max(0, total - minWidth));
  const current = Math.min(preferred, total - mainBasis);
  const pane = { width: preferred, minWidth, mainBasis, fittedWidth: current };
  const widest = Math.floor(Math.min(max, total - mainTarget));
  if (!isEnabled || widest <= narrowest) return { ...pane, handle: null };
  const fitted = (next: number) => Math.min(widest, Math.max(Math.ceil(narrowest), Math.round(next)));
  // A pane at the end grows as the pointer moves toward the start; in right-to-left the start is on the right.
  const outward = (side === 'end' ? -1 : 1) * (env.direction === 'rtl' ? -1 : 1);
  const onPointer = (event: PointerInputEvent) => {
    const { phase } = event;
    if (phase === 'hover') return isOver.value ? undefined : isOver.set(true);
    if (phase === 'leave') return isOver.set(false);
    if (phase === 'down') return grab.set({ x: event.pageX, width: current, previous: dragged.value });
    const from = grab.value;
    if (!from || phase === 'hold') return;
    if (phase !== 'move') grab.set(null);
    // A press at a squeezed edge must leave the preferred width intact.
    if (phase === 'cancel' || event.pageX === from.x) return dragged.set(from.previous);
    const next = fitted(from.width + outward * (event.pageX - from.x));
    dragged.set(next);
    if (phase === 'up') onWidthChange?.(next);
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
      aria-valuenow={Math.min(current, widest)}
      aria-valuemin={narrowest}
      aria-valuemax={widest}
      data-testid={testId}
      className={classes.handle}
    >
      <view className={cx(classes.line[grab.value ? 'held' : isOver.value ? 'hover' : 'rest'])} />
    </view>
  );
  return { ...pane, handle };
}
