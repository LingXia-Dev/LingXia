import type { CanvasContext } from '@lingxia/view';
import type { Look } from '../draw/marks';
import { type Pictures, isTiny, paintElement, paintTiny } from '../draw/paint';
import type { ShapeCache } from '../draw/shape';
import type { Placed } from './tiles';

/** Paints elements in order, in the drawing's own coordinates. */
export function paintPlaced(ctx: CanvasContext, placed: readonly Placed[], zoom: number, look: Look, shapes: ShapeCache, pictures: Pictures): void {
  for (const { element, around, dim } of placed) {
    ctx.save();
    const shown = dim === undefined ? element : { ...element, opacity: element.opacity * dim };
    if (isTiny(element, zoom)) paintTiny(ctx, shown, look, zoom, around);
    else paintElement(ctx, shown, look, shapes, around, pictures);
    ctx.restore();
  }
}
