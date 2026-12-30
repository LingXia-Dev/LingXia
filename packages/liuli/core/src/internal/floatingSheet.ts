import { useEnv } from '@lingxia/view';

/** What a glass sheet keeps from the screen's edges. */
const gap = 8;

/**
 * A glass sheet floats clear of the screen's edges, as the system's does. Its classes keep `gap` under
 * it and its own padding (`foot`); over a home indicator these stand in for them, so the gap is still
 * from the screen's edge and the content clears the indicator. `undefined` for a sheet on the edge.
 */
export function useFloatingSheet(isFloating: boolean, foot: number): { width: number; marginBottom?: number; paddingBottom?: number } | undefined {
  const { viewport, safeArea, keyboard } = useEnv();
  if (!isFloating) return undefined;
  const width = viewport.width - safeArea.left - safeArea.right - 2 * gap;
  // The layer already keeps a panel off the edge by this much.
  const clear = Math.max(0, safeArea.bottom - (keyboard?.height ?? 0));
  if (clear === 0) return { width };
  return { width, marginBottom: gap - clear, paddingBottom: foot + Math.max(0, clear - gap) };
}
