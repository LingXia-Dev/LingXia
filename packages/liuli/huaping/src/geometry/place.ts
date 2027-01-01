import { type Box, boundsOf, contains, grown, isLinear, overlaps } from './box.ts';
import { ARROW_SIDES, type ArrowSide } from './route.ts';
import type { DrawingElement } from '../schema/types.ts';

/** On which side of an element another one goes, or inside it. */
export type Side = ArrowSide | 'inside';

export const SIDES: readonly Side[] = [...ARROW_SIDES, 'inside'];

/** How large a shape is that says no size, as `width`, `height`. */
export const usualSize = (type: string): { readonly width: number; readonly height: number } => {
  const [width, height] = ({ frame: [480, 320], stickynote: [180, 180], diamond: [180, 120] } as Readonly<Record<string, readonly [number, number]>>)[type] ?? [180, 80];
  return { width, height };
};

/** What an arrow with a word or two on it needs, which stands in the line of one that runs sideways. */
const GAP_BESIDE = 140;
const GAP_ABOVE = 80;
/** Between two that share a side. */
const APART = 60;
const CLEAR = 16;
const MARGIN = 24;

/** Where a box of this size goes beside or inside `target`, clear of what is there. `gap` is the room between the two, or to the edge inside. */
export function placeBeside(elements: readonly DrawingElement[], target: DrawingElement, side: Side, size: { readonly width: number; readonly height: number }, given?: number, ignored: ReadonlySet<string> = new Set()): { x: number; y: number } {
  const { width, height } = size;
  const at = boundsOf(target);
  const isFree = (box: Box) =>
    !elements.some(element => {
      if (element.isDeleted || element.id === target.id || ignored.has(element.id) || isLinear(element)) return false;
      if (element.type === 'text' && element.containerId) return false;
      const other = boundsOf(element);
      // What the target stands in, a frame say, is not in the way.
      return overlaps(grown(box, CLEAR - 1), other) && !contains(other, at);
    });
  if (side === 'inside') {
    const room = grown(at, -(given ?? MARGIN));
    for (let y = room.y; y + height <= room.y + room.height; y += CLEAR)
      for (let x = room.x; x + width <= room.x + room.width; x += CLEAR) if (isFree({ x, y, width, height })) return { x, y };
    return { x: at.x + (at.width - width) / 2, y: at.y + (at.height - height) / 2 };
  }
  const isRow = side === 'right' || side === 'left';
  const gap = given ?? (isRow ? GAP_BESIDE : GAP_ABOVE);
  const direction = side === 'right' || side === 'bottom' ? 1 : -1;
  const start: Box = isRow
    ? { x: direction > 0 ? at.x + at.width + gap : at.x - gap - width, y: at.y + (at.height - height) / 2, width, height }
    : { x: at.x + (at.width - width) / 2, y: direction > 0 ? at.y + at.height + gap : at.y - gap - height, width, height };
  // A place in line first, then one further along the side, then one further out.
  for (let out = 0; out < 12; out++)
    for (let step = 0; step < 17; step++) {
      const aside = Math.ceil(step / 2) * (step % 2 ? 1 : -1) * ((isRow ? height : width) + APART) * 0.5;
      const away = out * direction * ((isRow ? width : height) + APART) * 0.5;
      const box = { ...start, x: start.x + (isRow ? away : aside), y: start.y + (isRow ? aside : away) };
      if (isFree(box)) return { x: box.x, y: box.y };
    }
  return { x: start.x, y: start.y };
}

/** Under everything, for something with no place given. */
export function placeAnywhere(elements: readonly DrawingElement[]): { x: number; y: number } {
  const boxes = elements.filter(element => !element.isDeleted).map(boundsOf);
  if (!boxes.length) return { x: 0, y: 0 };
  return { x: Math.min(...boxes.map(({ x }) => x)), y: Math.max(...boxes.map(({ y, height }) => y + height)) + APART };
}
