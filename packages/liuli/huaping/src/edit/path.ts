import { bindTarget, bindTo } from '../geometry/binding.ts';
import type { Drawing, DrawingElement, Point } from '../schema/types.ts';
import type { TextMeter } from '../geometry/text.ts';
import { type Style, newLinear } from './create.ts';
import { holdersOf, nearIn } from '../schema/near.ts';
import { onGrid } from './act.ts';
import { settled } from './edit.ts';

/** A line or an arrow made by clicking: every click adds a point, until it is ended. */
export interface Path {
  readonly type: 'line' | 'arrow';
  readonly points: readonly Point[];
  /** Its id and seed stay the same while it grows, so it does not flicker. */
  readonly made: DrawingElement;
}

export interface Ground {
  readonly drawing: Drawing;
  readonly style: Style;
  /** How near an edge attaches, on the drawing. */
  readonly reach: number;
  readonly meter: TextMeter;
  readonly grid?: number | null;
}

export const newPath = (type: 'line' | 'arrow', start: Point, style: Style): Path => ({ type, points: [start], made: newLinear(type, [start, start], style) });

const targetAt = ({ drawing, reach }: Ground, { type, made }: Path, point: Point) => (type === 'arrow' ? bindTarget(drawing.elements, point, reach, ({ id }) => id === made.id) : null);

/** The line through the points, attached to what its ends stand on. */
function lineThrough(ground: Ground, path: Path, points: readonly Point[]): DrawingElement {
  const { style } = ground;
  const [start, end] = [points[0], points[points.length - 1]];
  const [first, last] = [targetAt(ground, path, start), targetAt(ground, path, end)];
  const { id, seed, versionNonce } = path.made;
  return {
    ...newLinear(path.type, points, style), id, seed, versionNonce,
    ...(path.type === 'arrow'
      ? { startBinding: first && bindTo(first, start, 'orbit', style.elbowed), endBinding: last && bindTo(last, end, last === first ? 'inside' : 'orbit', style.elbowed) }
      : {}),
  } as DrawingElement;
}

/** A click on a shape stays there; any other goes to the grid. */
const placedOn = (ground: Ground, path: Path, point: Point) => (targetAt(ground, path, point) ? point : onGrid(ground.grid, point));

/** What to show while the next point follows the pointer; null before there is any length to it. */
export function pathLine(ground: Ground, path: Path, to: Point | null): { readonly line: DrawingElement | null; readonly targetId: string | null } {
  const points = to ? [...path.points, placedOn(ground, path, to)] : path.points;
  const targetId = targetAt(ground, path, points[points.length - 1])?.id ?? null;
  if (points.length < 2) return { line: null, targetId };
  const line = lineThrough(ground, path, points);
  const near = holdersOf(line).flatMap(id => nearIn(ground.drawing).get(id) ?? []);
  const [shown] = settled([...near, line], new Set([line.id]), ground.meter, near).slice(-1);
  return { line: shown, targetId };
}

/** Adds a click. The path is done when it reaches another shape, comes back to its last point, or closes on its first. */
export function withPoint(ground: Ground, path: Path, point: Point): { readonly path: Path; readonly isDone: boolean } {
  const [start, last] = [path.points[0], path.points[path.points.length - 1]];
  const isNear = (at: Point) => Math.hypot(at[0] - point[0], at[1] - point[1]) <= ground.reach;
  if (isNear(last)) return { path, isDone: path.points.length > 1 };
  if (path.type === 'line' && path.points.length > 2 && isNear(start)) return { path: { ...path, points: [...path.points, start] }, isDone: true };
  const at = placedOn(ground, path, point);
  if (at[0] === last[0] && at[1] === last[1]) return { path, isDone: path.points.length > 1 };
  const target = targetAt(ground, path, point);
  const next = { ...path, points: [...path.points, at] };
  // Right angles need no corners of the person's.
  return { path: next, isDone: (target !== null && target !== targetAt(ground, path, start)) || (path.type === 'arrow' && ground.style.elbowed) };
}

/** Takes back the last click; null when it was the only one. */
export const withoutPoint = (path: Path): Path | null => (path.points.length > 1 ? { ...path, points: path.points.slice(0, -1) } : null);

/** The finished line; null when there was only one click. */
export function lineOf(ground: Ground, path: Path): DrawingElement | null {
  const { points, type } = path;
  if (points.length < 2) return null;
  const isClosed = type === 'line' && points.length > 3 && points[0] === points[points.length - 1];
  return { ...lineThrough(ground, path, points), ...(isClosed ? { polygon: true } : {}) } as DrawingElement;
}
