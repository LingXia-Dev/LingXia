import type { DrawingElement, Point, Roundness } from '../schema/types.ts';
import { type Box, boundsOf, boxOf, centerOf, distance, isLinear, middleOf, rotated, runOf, sliceOf } from './box.ts';
import { roughMeter } from './text.ts';

const ROUND_SHARE = 0.25;
const ROUND_FIXED = 32;

/** The corner radius for a side of `side`. */
export function cornerRadius(side: number, roundness: Roundness | null): number {
  if (!roundness) return 0;
  if (roundness.type !== 3) return side * ROUND_SHARE;
  return Math.min(side * ROUND_SHARE, roundness.value ?? ROUND_FIXED);
}

function arc(points: Point[], [x, y]: Point, radius: number, from: number) {
  for (let i = 0; i <= 6; i++) {
    const angle = from + (i / 6) * (Math.PI / 2);
    points.push([x + radius * Math.cos(angle), y + radius * Math.sin(angle)]);
  }
}

/**
 * The edge of a shape as a polygon in place but not turned, `gap` further out. Lines, which have no
 * inside, have none.
 */
export function outlineOf(element: DrawingElement, gap = 0): Point[] {
  const box = boxOf(element);
  const [cx, cy] = middleOf(box);
  if (element.type === 'ellipse') {
    const [rx, ry] = [box.width / 2 + gap, box.height / 2 + gap];
    const at = (angle: number): Point => [cx + rx * Math.cos(angle), cy + ry * Math.sin(angle)];
    const slice = sliceOf(element);
    if (slice) {
      const { start, sweep } = slice;
      const steps = Math.max(2, Math.ceil(Math.abs(sweep) / (Math.PI / 32)));
      return [[cx, cy], ...Array.from({ length: steps + 1 }, (_, i) => at(start + (sweep * i) / steps))];
    }
    return Array.from({ length: 64 }, (_, i) => at((i / 64) * Math.PI * 2));
  }
  if (element.type === 'diamond') {
    // The tips move further than the sides, which stay `gap` away.
    const [hw, hh] = [box.width / 2, box.height / 2];
    const side = Math.hypot(hw, hh);
    const [w, h] = hw && hh ? [hw + (gap * side) / hh, hh + (gap * side) / hw] : [hw + gap, hh + gap];
    const tips: Point[] = [[cx, cy - h], [cx + w, cy], [cx, cy + h], [cx - w, cy]];
    if (!element.roundness) return tips;
    const [rx, ry] = [cornerRadius(hw, element.roundness), cornerRadius(hh, element.roundness)];
    return tips.flatMap((tip, i): Point[] => {
      const toward = (to: Point): Point => [tip[0] + (Math.sign(to[0] - tip[0]) || 0) * rx, tip[1] + (Math.sign(to[1] - tip[1]) || 0) * ry];
      const [from, to] = [toward(tips[(i + 3) % 4]), toward(tips[(i + 1) % 4])];
      const between: Point = [(from[0] + to[0] + tip[0] * 2) / 4, (from[1] + to[1] + tip[1] * 2) / 4];
      return [from, between, to];
    });
  }
  if (isLinear(element) || element.type === 'freedraw') return [];
  const [x, y, w, h] = [box.x - gap, box.y - gap, box.width + gap * 2, box.height + gap * 2];
  const radius = (element.type === 'rectangle' || element.type === 'image' ? cornerRadius(Math.min(box.width, box.height), element.roundness) : 0) + gap;
  if (radius <= 0) return [[x, y], [x + w, y], [x + w, y + h], [x, y + h]];
  const points: Point[] = [];
  arc(points, [x + radius, y + radius], radius, Math.PI);
  arc(points, [x + w - radius, y + radius], radius, -Math.PI / 2);
  arc(points, [x + w - radius, y + h - radius], radius, 0);
  arc(points, [x + radius, y + h - radius], radius, Math.PI / 2);
  return points;
}

export function isInside(polygon: readonly Point[], [x, y]: Point): boolean {
  let inside = false;
  for (let i = 0, j = polygon.length - 1; i < polygon.length; j = i++) {
    const [[ax, ay], [bx, by]] = [polygon[i], polygon[j]];
    if (ay > y !== by > y && x < ((bx - ax) * (y - ay)) / (by - ay) + ax) inside = !inside;
  }
  return inside;
}

export function nearestOnSegment(point: Point, a: Point, b: Point): Point {
  const [dx, dy] = [b[0] - a[0], b[1] - a[1]];
  const length = dx * dx + dy * dy;
  const t = length ? Math.max(0, Math.min(1, ((point[0] - a[0]) * dx + (point[1] - a[1]) * dy) / length)) : 0;
  return [a[0] + dx * t, a[1] + dy * t];
}

export function nearestOnRun(point: Point, run: readonly Point[], isClosed = false): { at: Point; distance: number } {
  let at = run[0] ?? point;
  let nearest = run.length ? distance(point, at) : Infinity;
  for (let i = 1; i < run.length + (isClosed ? 1 : 0); i++) {
    const on = nearestOnSegment(point, run[i - 1], run[i % run.length]);
    const away = distance(point, on);
    if (away < nearest) [at, nearest] = [on, away];
  }
  return { at, distance: nearest };
}

/** Where the segment crosses the polygon. */
export function crossings(polygon: readonly Point[], a: Point, b: Point): Point[] {
  const found: Point[] = [];
  const [dx, dy] = [b[0] - a[0], b[1] - a[1]];
  // Which side of the line a corner is on: only an edge between two sides can cross it.
  const sideOf = (point: Point) => dx * (point[1] - a[1]) - dy * (point[0] - a[0]);
  let q = polygon[0];
  let next = polygon.length ? sideOf(q) : 0;
  for (let i = 0; i < polygon.length; i++) {
    const [p, side] = [q, next];
    q = polygon[(i + 1) % polygon.length];
    next = sideOf(q);
    if ((side > 1e-6 && next > 1e-6) || (side < -1e-6 && next < -1e-6)) continue;
    const [ex, ey] = [q[0] - p[0], q[1] - p[1]];
    const cross = dx * ey - dy * ex;
    if (Math.abs(cross) < 1e-9) continue;
    const t = ((p[0] - a[0]) * ey - (p[1] - a[1]) * ex) / cross;
    const u = ((p[0] - a[0]) * dy - (p[1] - a[1]) * dx) / cross;
    if (t >= 0 && t <= 1 && u >= 0 && u <= 1) found.push([a[0] + dx * t, a[1] + dy * t]);
  }
  return found;
}

export const isClosedRun = (run: readonly Point[]) => run.length >= 3 && distance(run[0], run[run.length - 1]) <= 8;
export const isTransparent = (color: string) => color === 'transparent' || ((color.length === 5 || color.length === 9) && /^#(?:.{3}0|.{6}00)$/.test(color));

export const FRAME_NAME = { size: 14, above: 3 };
/** Where the name of a frame stands, above its corner. */
function frameNameBox({ x, y, width, ...frame }: DrawingElement): Box {
  const { size, above } = FRAME_NAME;
  const name = (frame as { name?: string | null }).name ?? 'Frame';
  return { x, y: y - above - size * 1.2, width: name ? Math.min(Math.max(24, width), roughMeter(name, size, 'sans')) : 0, height: size * 1.2 };
}

const reachOf = (element: DrawingElement, tolerance: number) => Math.max(tolerance, element.strokeWidth / 2 + 0.5);
/** What is looked at of each of thousands of elements, so nothing is made for it. */
const roughBox = (element: DrawingElement): Box => (element.angle || isLinear(element) || element.type === 'freedraw' ? boundsOf(element) : element);

const edges = new WeakMap<readonly DrawingElement[], Float64Array>();

/** What may be under a point or a stroke to `end`, from the top down. */
export function* under(elements: readonly DrawingElement[], start: Point, tolerance: number, end: Point = start): Generator<DrawingElement> {
  let sides = edges.get(elements);
  if (!sides) {
    sides = new Float64Array(elements.length * 4);
    for (let i = 0; i < elements.length; i++) {
      const element = elements[i];
      const isFrame = element.type === 'frame' || element.type === 'magicframe';
      const box = roughBox(element);
      const room = element.strokeWidth * 1.5 + 0.5;
      // The name of a frame stands over its box.
      sides[i * 4] = element.isDeleted ? Infinity : box.x - room;
      sides[i * 4 + 1] = box.y - room - (isFrame ? FRAME_NAME.above + FRAME_NAME.size * 1.2 : 0);
      sides[i * 4 + 2] = box.x + (isFrame ? Math.max(24, box.width) : box.width) + room;
      sides[i * 4 + 3] = box.y + box.height + room;
    }
    edges.set(elements, sides);
  }
  const left = Math.min(start[0], end[0]) - tolerance;
  const right = Math.max(start[0], end[0]) + tolerance;
  const above = Math.min(start[1], end[1]) - tolerance;
  const below = Math.max(start[1], end[1]) + tolerance;
  for (let i = elements.length - 1, at = i * 4; i >= 0; i--, at -= 4)
    if (sides[at] <= right && sides[at + 2] >= left && sides[at + 1] <= below && sides[at + 3] >= above) yield elements[i];
}

/**
 * Whether a point is on what the element shows, give or take `tolerance`. An empty shape is hit on its
 * edge only, unless it `isLabeled`: what lies inside it stays reachable.
 */
export function isHit(element: DrawingElement, point: Point, tolerance: number, isLabeled = false): boolean {
  const reach = reachOf(element, tolerance);
  if (element.type === 'frame' || element.type === 'magicframe') {
    const name = frameNameBox(element);
    if (name.width && point[0] >= name.x && point[1] >= name.y && point[0] <= name.x + name.width && point[1] <= name.y + name.height + FRAME_NAME.above) return true;
  }
  const box = roughBox(element);
  const room = reach + element.strokeWidth;
  if (point[0] < box.x - room || point[1] < box.y - room || point[0] > box.x + box.width + room || point[1] > box.y + box.height + room) return false;
  const at = rotated(point, centerOf(element), -element.angle);
  if (isLinear(element) || element.type === 'freedraw') {
    const local: Point = [at[0] - element.x, at[1] - element.y];
    const run = element.type === 'freedraw' ? element.points : runOf(element);
    if (nearestOnRun(local, run).distance <= reach + (element.type === 'freedraw' ? element.strokeWidth : 0)) return true;
    return element.type !== 'arrow' && !isTransparent(element.backgroundColor) && isClosedRun(run) && isInside(run, local);
  }
  const outline = outlineOf(element);
  if (nearestOnRun(at, outline, true).distance <= reach) return true;
  const isOpen =
    element.type === 'frame' ||
    element.type === 'magicframe' ||
    ((element.type === 'rectangle' || element.type === 'diamond' || element.type === 'ellipse') && isTransparent(element.backgroundColor) && !isLabeled);
  return !isOpen && isInside(outline, at);
}
