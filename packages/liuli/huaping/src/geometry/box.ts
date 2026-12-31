import { curveOps, penFor } from '../rough/strokes.ts';
import { pointsOnBezierCurves } from '../rough/curves.ts';
import type { DrawingElement, LinearElement, Point } from '../schema/types.ts';

/** A place and a size, in the drawing's own units. */
export interface Box {
  readonly x: number;
  readonly y: number;
  readonly width: number;
  readonly height: number;
}

export const distance = (a: Point, b: Point) => Math.hypot(a[0] - b[0], a[1] - b[1]);

export function rotated([x, y]: Point, [cx, cy]: Point, angle: number): Point {
  if (!angle) return [x, y];
  const [sin, cos] = [Math.sin(angle), Math.cos(angle)];
  return [(x - cx) * cos - (y - cy) * sin + cx, (x - cx) * sin + (y - cy) * cos + cy];
}

export const middleOf = ({ x, y, width, height }: Box): Point => [x + width / 2, y + height / 2];

export function boxAround(points: readonly Point[]): Box {
  let [left, top, right, bottom] = [Infinity, Infinity, -Infinity, -Infinity];
  for (const [x, y] of points) {
    if (x < left) left = x;
    if (y < top) top = y;
    if (x > right) right = x;
    if (y > bottom) bottom = y;
  }
  return points.length ? { x: left, y: top, width: right - left, height: bottom - top } : { x: 0, y: 0, width: 0, height: 0 };
}

export function union(boxes: readonly Box[]): Box | null {
  if (!boxes.length) return null;
  let [left, top, right, bottom] = [Infinity, Infinity, -Infinity, -Infinity];
  for (const { x, y, width, height } of boxes) {
    if (x < left) left = x;
    if (y < top) top = y;
    if (x + width > right) right = x + width;
    if (y + height > bottom) bottom = y + height;
  }
  return { x: left, y: top, width: right - left, height: bottom - top };
}

export const grown = ({ x, y, width, height }: Box, by: number): Box => ({ x: x - by, y: y - by, width: width + by * 2, height: height + by * 2 });

export const overlaps = (a: Box, b: Box) => a.x < b.x + b.width && b.x < a.x + a.width && a.y < b.y + b.height && b.y < a.y + a.height;

export const contains = (outer: Box, inner: Box) =>
  inner.x >= outer.x && inner.y >= outer.y && inner.x + inner.width <= outer.x + outer.width && inner.y + inner.height <= outer.y + outer.height;

export const holds = ({ x, y, width, height }: Box, [px, py]: Point) => px >= x && px <= x + width && py >= y && py <= y + height;

export const isLinear = (element: DrawingElement): element is LinearElement => element.type === 'line' || element.type === 'arrow';
/** The part of an ellipse that is there, or null when all of it is: a file may say so with a whole turn. */
export const sliceOf = (element: DrawingElement) => (element.type === 'ellipse' && element.arc && element.arc.sweep < Math.PI * 2 - 1e-6 ? element.arc : null);
export const isElbow = (element: DrawingElement) => element.type === 'arrow' && element.elbowed;
/** A line whose two ends are one corner. */
export const isClosedLine = ({ type, points }: LinearElement) => type === 'line' && points.length > 3 && distance(points[0], points[points.length - 1]) < 0.01;

const pointsMemo = new WeakMap<readonly Point[], Map<boolean, readonly Point[]>>();

/** The run of a line as drawn, from its `x`, `y`: a rounded one's curve as short straight pieces. */
export function runOf(element: LinearElement): readonly Point[] {
  const isCurved = element.roundness !== null && !isElbow(element) && element.points.length > 2;
  if (!isCurved) return element.points;
  const memo = pointsMemo.get(element.points) ?? new Map<boolean, readonly Point[]>();
  pointsMemo.set(element.points, memo);
  let run = memo.get(true);
  if (!run) {
    const bezier: Point[] = [];
    for (const { data } of curveOps(element.points, penFor({ seed: 1, roughness: 0, singleStroke: true })))
      for (let i = 0; i < data.length; i += 2) bezier.push([data[i], data[i + 1]]);
    run = pointsOnBezierCurves(bezier, 0.5);
    memo.set(true, run);
  }
  return run;
}

const boxMemo = new WeakMap<DrawingElement, Box>();

/** The element's box before it is turned. */
export function boxOf(element: DrawingElement): Box {
  if (!isLinear(element) && element.type !== 'freedraw') {
    const { x, y, width, height } = element;
    return { x, y, width, height };
  }
  let box = boxMemo.get(element);
  if (!box) {
    const run = boxAround(element.type === 'freedraw' ? element.points : runOf(element));
    box = { ...run, x: run.x + element.x, y: run.y + element.y };
    boxMemo.set(element, box);
  }
  return box;
}

export const centerOf = (element: DrawingElement): Point => middleOf(boxOf(element));

export const cornersOf = ({ x, y, width, height }: Box, center: Point = [0, 0], angle = 0): Point[] =>
  ([[x, y], [x + width, y], [x + width, y + height], [x, y + height]] as Point[]).map(corner => rotated(corner, center, angle));

/** The corners of the element's own box, as turned. A line and a stroke may start anywhere in theirs. */
export const turnedCorners = (element: DrawingElement): Point[] => cornersOf(boxOf(element), centerOf(element), element.angle);

const boundsMemo = new WeakMap<DrawingElement, Box>();

/** The upright box around the element as turned, without the width of its stroke. */
export function boundsOf(element: DrawingElement): Box {
  if (!element.angle) return boxOf(element);
  let bounds = boundsMemo.get(element);
  if (!bounds) {
    const center = centerOf(element);
    if (isLinear(element) || element.type === 'freedraw') {
      const run = element.type === 'freedraw' ? element.points : runOf(element);
      bounds = boxAround(run.map(([x, y]) => rotated([x + element.x, y + element.y], center, element.angle)));
    } else if (element.type === 'ellipse') {
      const [sin, cos] = [Math.sin(element.angle), Math.cos(element.angle)];
      const width = 2 * Math.hypot((element.width / 2) * cos, (element.height / 2) * sin);
      const height = 2 * Math.hypot((element.width / 2) * sin, (element.height / 2) * cos);
      bounds = { x: center[0] - width / 2, y: center[1] - height / 2, width, height };
    } else if (element.type === 'diamond') {
      const { x, y, width, height } = element;
      const tips: Point[] = [[x + width / 2, y], [x + width, y + height / 2], [x + width / 2, y + height], [x, y + height / 2]];
      bounds = boxAround(tips.map(tip => rotated(tip, center, element.angle)));
    } else bounds = boxAround(turnedCorners(element));
    boundsMemo.set(element, bounds);
  }
  return bounds;
}

/** `points` moved so that the first is the origin, with the box they take. */
export function placedPoints(points: readonly Point[]): { x: number; y: number; width: number; height: number; points: Point[] } {
  const [x, y] = points[0];
  const { width, height } = boxAround(points);
  return { x, y, width, height, points: points.map(([px, py]): Point => [px - x, py - y]) };
}
