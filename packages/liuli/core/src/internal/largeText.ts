import { useElement, useView, type ElementHandle } from '@lingxia/view';

/** From this text scale a row that would squeeze its text stacks it instead, as iOS's accessibility sizes do. */
const stackScale = 1.5;

/** Past this share of its row, an action beside text leaves the text a word a line: German and Finnish labels run long. */
const actionShare = 0.4;

export function useLargeText(): boolean {
  return (useView().env.textScale ?? 1) >= stackScale;
}

/**
 * Whether a row's action goes under its text: at large text, or when the action's label on one line
 * takes more than two fifths of the row. `row` goes on the row, `action` on the action's own box; the
 * action's one-line width is the same beside or under, so the choice does not flip back.
 */
export function useStackedAction(hasAction: boolean): { row: ElementHandle; action: ElementHandle; isStacked: boolean } {
  const isLarge = useLargeText();
  const row = useElement();
  const action = useElement();
  const isWide = row.box !== null && action.box !== null && action.box.maxContentWidth > row.box.width * actionShare;
  return { row, action, isStacked: hasAction && (isLarge || isWide) };
}
