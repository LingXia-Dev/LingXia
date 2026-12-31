import { type CanvasContext, Path2D } from '@lingxia/view';
import { type Box, boundsOf, boxAround, cornersOf, distance, grown, isLinear, middleOf, overlaps, rotated, union } from '../geometry/box';
import { outlineOf } from '../geometry/outline';
import type { Camera } from '../internal/camera';
import { nearIn } from '../schema/near';
import type { Drawing, DrawingElement, Point } from '../schema/types';
import type { Ghost } from '../source/ghost';

/** More outlines than this say less than one around them all. */
export const MOST_OUTLINES = 200;

interface Outline {
  readonly box: Box;
  readonly element?: DrawingElement;
  readonly line?: readonly [Point, Point];
  path?: Path2D;
  zoom?: number;
}

const paths = new WeakMap<DrawingElement, Outline>();

function outlines(list: readonly DrawingElement[]): Outline[] {
  if (list.length > MOST_OUTLINES) return [{ box: union(list.map(boundsOf))! }];
  return list.map(element => {
    let item = paths.get(element);
    if (!item) paths.set(element, (item = { element, box: boundsOf(element) }));
    return item;
  });
}

/** Where the way from a point to the middle of a box meets it. */
function entry([x, y]: Point, box: Box): Point {
  const [cx, cy] = middleOf(box);
  const share = Math.min(1, Math.min(box.width / 2 / (Math.abs(cx - x) || 1e-9), box.height / 2 / (Math.abs(cy - y) || 1e-9)));
  return [cx + (x - cx) * share, cy + (y - cy) * share];
}

export function suggestionOutlines(drawing: Drawing, ghost: Ghost) {
  const own = (element: DrawingElement) => !(element.type === 'text' && element.containerId);
  const fresh = ghost.put.filter(element => own(element) && !ghost.replaced.has(element.id));
  const forms = nearIn({ elements: ghost.put });
  const altered = drawing.elements.filter(element => ghost.altered.has(element.id)).map(element => forms.find(element.id) ?? element);
  const lines: Outline[] = [];
  if (altered.length <= MOST_OUTLINES) {
    const was = nearIn(drawing);
    for (const element of altered) {
      if (isLinear(element)) continue;
      const start = middleOf(boundsOf(was.find(element.id)!));
      const end = entry(start, boundsOf(element));
      if (distance(start, end)) lines.push({ line: [start, end], box: boxAround([start, end]) });
    }
  }
  return { fresh: outlines(fresh), altered: outlines(altered), gone: outlines(ghost.gone.filter(own)), lines };
}

export class MarkedOutlines {
  private from?: Drawing['elements'];
  private marked?: readonly string[];
  private list: Outline[] = [];

  forDrawing({ elements }: Drawing, marked: readonly string[]) {
    if (this.from !== elements || this.marked !== marked) {
      const ids = new Set(marked);
      this.list = outlines(ids.size ? elements.filter(({ id, isDeleted }) => !isDeleted && ids.has(id)) : []);
      this.from = elements;
      this.marked = marked;
    }
    return this.list;
  }
}

export function outlinePath(element: DrawingElement, zoom: number) {
  return pathOf(outlines([element])[0], zoom);
}

function pathOf(item: Outline, zoom: number): Path2D {
  if (item.path && item.zoom === zoom) return item.path;
  const { element, line, box } = item;
  const path = new Path2D();
  const center = middleOf(box);
  const points = line ?? (element && !isLinear(element) && element.type !== 'freedraw'
    ? outlineOf(element, 3 / zoom).map(point => rotated(point, center, element.angle))
    : cornersOf(box));
  points.forEach(([x, y], i) => (i ? path.lineTo(x, y) : path.moveTo(x, y)));
  if (!line) path.closePath();
  item.zoom = zoom;
  item.path = path;
  return path;
}

export function paintOutlines(ctx: CanvasContext, at: Camera, seen: Box, suggestion: ReturnType<typeof suggestionOutlines> | null, marked: Outline[], focus?: DrawingElement) {
  const { zoom } = at;
  const view = grown(seen, 6 / zoom);
  const draw = (items: Outline[]) => {
    for (const item of items) {
      const { element, line, box } = item;
      if (line && distance(...line) * zoom < 12) continue;
      // A diamond's tips extend farther than the gap at its sides.
      if (!overlaps(view, box)) {
        if (element?.type !== 'diamond' || !element.width || !element.height) continue;
        const extra = 3 * Math.hypot(element.width, element.height) / Math.min(element.width, element.height);
        if (!overlaps(view, grown(box, extra / zoom))) continue;
      }
      ctx.stroke(pathOf(item, zoom));
    }
  };
  ctx.save();
  ctx.translate(at.x, at.y);
  ctx.scale(zoom, zoom);
  ctx.lineWidth = 1.5 / zoom;
  ctx.setLineDash([5 / zoom, 4 / zoom]);
  if (suggestion) {
    ctx.strokeStyle = 'accent';
    draw(suggestion.fresh);
    ctx.strokeStyle = 'warning';
    draw(suggestion.altered);
    ctx.strokeStyle = 'danger';
    draw(suggestion.gone);
  }
  ctx.strokeStyle = 'accent';
  draw(marked);
  if (suggestion) {
    ctx.strokeStyle = 'warning';
    draw(suggestion.lines);
  }
  if (focus) {
    ctx.setLineDash([]);
    ctx.strokeStyle = 'focus';
    ctx.lineWidth = 3 / zoom;
    draw(outlines([focus]));
  }
  ctx.restore();
}
