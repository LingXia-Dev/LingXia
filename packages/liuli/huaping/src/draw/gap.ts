import { boundsOf } from '../geometry/box.ts';
import type { DrawingElement, TextElement } from '../schema/types.ts';
import { boxPath } from './marks.ts';

/** The room a label takes out of its arrow, and all around it, as one path to clip to. */
export function labelGap(arrow: DrawingElement, label: TextElement): string {
  const box = boundsOf(arrow);
  const reach = arrow.strokeWidth + 100;
  const outer = boxPath(Math.min(box.x, label.x) - reach, Math.min(box.y, label.y) - reach, box.width + label.width + reach * 2, box.height + label.height + reach * 2, 0);
  return `${outer}${boxPath(label.x - 5, label.y - 5, label.width + 10, label.height + 10, 0)}`;
}
