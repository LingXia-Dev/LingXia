import type { Point } from '../schema/types.ts';
import { type Box, grown } from './box.ts';

/** The side of an element an arrow is attached to, as it stands on the drawing. */
export type ArrowSide = 'top' | 'right' | 'bottom' | 'left';

export const ARROW_SIDES: readonly ArrowSide[] = ['top', 'right', 'bottom', 'left'];

export interface RouteEnd {
  readonly at: Point;
  /** The side of a shape the route leaves or arrives by; free when the end is loose. */
  readonly side?: ArrowSide;
  readonly box?: Box;
}

const STEP: Readonly<Record<ArrowSide, Point>> = { left: [-1, 0], right: [1, 0], top: [0, -1], bottom: [0, 1] };
const FACING: Readonly<Record<ArrowSide, ArrowSide>> = { left: 'right', right: 'left', top: 'bottom', bottom: 'top' };
const CLEARANCE = 24;
/** What a corner costs, in pixels of detour. */
const CORNER = 60;

function crosses(box: Box, a: Point, b: Point): boolean {
  const inner = grown(box, -1);
  if (inner.width <= 0 || inner.height <= 0) return false;
  return (
    Math.min(a[0], b[0]) < inner.x + inner.width && Math.max(a[0], b[0]) > inner.x &&
    Math.min(a[1], b[1]) < inner.y + inner.height && Math.max(a[1], b[1]) > inner.y
  );
}

/** How far apart, across the way between them, two ends on sides that face each other stand; null for any others. */
export function offsetOf(from: RouteEnd, to: RouteEnd): number | null {
  if (!from.side || to.side !== FACING[from.side]) return null;
  const [dx, dy] = STEP[from.side];
  const [x, y] = [to.at[0] - from.at[0], to.at[1] - from.at[1]];
  return x * dx + y * dy > 0 ? Math.abs(dx ? y : x) : null;
}

/** A run in right angles between two ends that keeps clear of the shapes they are on. */
export function elbowRoute(from: RouteEnd, to: RouteEnd): Point[] {
  const offset = offsetOf(from, to);
  if (offset !== null && offset < 0.01) return [from.at, to.at];
  const boxes = [from.box, to.box].filter(box => box !== undefined);
  const exit = ({ at, side }: RouteEnd): Point => (side ? [at[0] + STEP[side][0] * CLEARANCE, at[1] + STEP[side][1] * CLEARANCE] : at);
  const [start, end] = [exit(from), exit(to)];
  const lines = (axis: 0 | 1) => {
    const values = [start[axis], end[axis], (start[axis] + end[axis]) / 2];
    for (const box of boxes) {
      const [low, size] = axis === 0 ? [box.x, box.width] : [box.y, box.height];
      values.push(low - CLEARANCE, low + size + CLEARANCE);
    }
    return [...new Set(values)].sort((a, b) => a - b);
  };
  const [xs, ys] = [lines(0), lines(1)];
  const width = xs.length;
  // Each crossing twice: reached along x (0) and along y (1), as a turn costs.
  const cost = new Array<number>(width * ys.length * 2).fill(Infinity);
  const before = new Array<number>(cost.length).fill(-1);
  const done = new Array<boolean>(cost.length).fill(false);
  const node = (x: number, y: number, along: number) => (y * width + x) * 2 + along;
  const at = (index: number): Point => [xs[(index >> 1) % width], ys[Math.floor((index >> 1) / width)]];
  const alongOf = (side: ArrowSide | undefined) => (side === undefined ? null : side === 'left' || side === 'right' ? 0 : 1);
  const [sx, sy, ex, ey] = [xs.indexOf(start[0]), ys.indexOf(start[1]), xs.indexOf(end[0]), ys.indexOf(end[1])];
  for (const along of [0, 1]) cost[node(sx, sy, along)] = alongOf(from.side) === null || alongOf(from.side) === along ? 0 : CORNER;
  const arrive = (along: number) => cost[node(ex, ey, along)] + (alongOf(to.side) === null || alongOf(to.side) === along ? 0 : CORNER);
  for (;;) {
    let current = -1;
    for (let i = 0; i < cost.length; i++) if (!done[i] && cost[i] < (current < 0 ? Infinity : cost[current])) current = i;
    if (current < 0) break;
    done[current] = true;
    const [x, y, along] = [(current >> 1) % width, Math.floor((current >> 1) / width), current & 1];
    const here = at(current);
    for (const [nx, ny, next] of [[x - 1, y, 0], [x + 1, y, 0], [x, y - 1, 1], [x, y + 1, 1]]) {
      if (nx < 0 || ny < 0 || nx >= width || ny >= ys.length) continue;
      const there: Point = [xs[nx], ys[ny]];
      if (boxes.some(box => crosses(box, here, there))) continue;
      const total = cost[current] + Math.abs(there[0] - here[0]) + Math.abs(there[1] - here[1]) + (along === next ? 0 : CORNER);
      const index = node(nx, ny, next);
      if (total < cost[index]) {
        cost[index] = total;
        before[index] = current;
      }
    }
  }
  const middle: Point[] = [];
  const last = arrive(0) <= arrive(1) ? 0 : 1;
  // Shapes that overlap can leave no way through; a plain corner then reads better than nothing.
  if (arrive(last) === Infinity) middle.push(start, [end[0], start[1]], end);
  else for (let i = node(ex, ey, last); i >= 0; i = before[i]) middle.unshift(at(i));
  return straightened([from.at, ...middle, to.at]);
}

/** The run without repeated points and without points along a straight. */
function straightened(points: readonly Point[]): Point[] {
  const run: Point[] = [];
  for (const point of points) {
    const [a, b] = [run[run.length - 2], run[run.length - 1]];
    if (b && Math.abs(b[0] - point[0]) < 0.01 && Math.abs(b[1] - point[1]) < 0.01) continue;
    const isAlong = a && ((Math.abs(a[0] - b[0]) < 0.01 && Math.abs(b[0] - point[0]) < 0.01) || (Math.abs(a[1] - b[1]) < 0.01 && Math.abs(b[1] - point[1]) < 0.01));
    if (isAlong) run[run.length - 1] = point;
    else run.push(point);
  }
  return run.length > 1 ? run : [points[0], points[points.length - 1]];
}

/** The side of `box` a point lies toward. */
export function sideToward(box: Box, [x, y]: Point): ArrowSide {
  const dx = (x - box.x - box.width / 2) / (box.width || 1);
  const dy = (y - box.y - box.height / 2) / (box.height || 1);
  if (Math.abs(dx) > Math.abs(dy)) return dx < 0 ? 'left' : 'right';
  return dy < 0 ? 'top' : 'bottom';
}

export interface PinnedRoute {
  readonly run: Point[];
  /** The numbers of the points the fixed stretches end at. */
  readonly fixed: number[];
  /** Whether a corner was added by the start or the end to leave its shape the right way. */
  readonly isStartExtra: boolean;
  readonly isEndExtra: boolean;
}

/** How far such a corner stands off the shape. */
const EXTRA = 40;

/** One end of a run whose middle stays: the points between `at` and the first one kept. */
function rejoined({ at, side }: RouteEnd, near: Point, next: Point): Point[] {
  const isLevel = Math.abs(near[1] - next[1]) < Math.abs(near[0] - next[0]);
  const plain: Point = isLevel ? [at[0], near[1]] : [near[0], at[1]];
  if (!side || (side === 'left' || side === 'right') !== isLevel) return [at, plain];
  const out: Point = [at[0] + STEP[side][0] * EXTRA, at[1] + STEP[side][1] * EXTRA];
  return [at, out, isLevel ? [out[0], next[1]] : [next[0], out[1]]];
}

/** The run with its hand-put stretches where they are and only its ends brought along; null when too short for one. */
export function pinnedRoute(
  points: readonly Point[],
  { fixedSegments, startIsSpecial, endIsSpecial }: { readonly fixedSegments?: readonly { readonly index: number }[] | null; readonly startIsSpecial?: boolean | null; readonly endIsSpecial?: boolean | null },
  from: RouteEnd,
  to: RouteEnd,
): PinnedRoute | null {
  const [first, last] = [startIsSpecial ? 2 : 1, points.length - (endIsSpecial ? 3 : 2)];
  if (!fixedSegments?.length || last <= first) return null;
  const head = rejoined(from, points[first], points[first + 1]);
  const tail = rejoined(to, points[last], points[last - 1]);
  const by = head.length - 1 - first;
  const run = [...head, ...points.slice(first + 1, last), ...tail.reverse()];
  return {
    run,
    fixed: fixedSegments.map(({ index }) => (index > 1 ? index + by : index)).filter(index => index > 0 && index < run.length),
    isStartExtra: head.length > 2,
    isEndExtra: tail.length > 2,
  };
}
