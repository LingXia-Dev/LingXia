// MIT License; the notice is in NOTICE.md.
import type { Op } from '../rough/types.ts';
import { distance, isElbow, rotated } from '../geometry/box.ts';
import type { ArrowElement, Arrowhead, LineElement, Point } from '../schema/types.ts';

const SIZES: Partial<Record<Arrowhead, number>> = { arrow: 25, diamond: 12, diamond_outline: 12, cardinality_one: 20 };
const sizeOf = (head: Arrowhead) => SIZES[head] ?? 15;
export const ELBOW_RADIUS = 16;

const degrees = (value: number) => (value * Math.PI) / 180;
const clamp = (value: number, low: number, high: number) => Math.max(low, Math.min(high, value));

/** Half the opening of a head; a small plain one opens wider so it does not close up into the line. */
function openingOf(head: Arrowhead, size: number): number {
  if (head === 'bar') return 90;
  return head === 'arrow' ? 20 + 10 * clamp((25 - size) / 15, 0, 1) : 25;
}

interface Corner {
  readonly length: number;
  readonly before: number;
  /** How far the line turns into its last stretch, in radians. */
  readonly turn: number;
}

function cornerOf(element: ArrowElement | LineElement, end: 'start' | 'end'): Corner | null {
  const { points } = element;
  const [tip, corner, far] = end === 'end' ? [points[points.length - 1], points[points.length - 2], points[points.length - 3]] : points;
  if (!tip || !corner || !far) return null;
  const [length, before] = [distance(tip, corner), distance(corner, far)];
  if (!length || !before) return null;
  // A rounded corner turns halfway through its rounding.
  const rounding = isElbow(element) ? Math.min(ELBOW_RADIUS, length / 2, before / 2) / 2 : 0;
  const along = (tip[0] - corner[0]) * (corner[0] - far[0]) + (tip[1] - corner[1]) * (corner[1] - far[1]);
  return { length: length - rounding, before: before - rounding, turn: Math.acos(clamp(along / ((length - rounding) * (before - rounding)), -1, 1)) };
}

/** The size up to which a head's sides stay clear of the stretch before the last. */
function clearSize({ length, turn }: Corner, opening: number, clearance: number): number {
  const angle = degrees(opening);
  return turn <= angle ? Infinity : (length * Math.sin(turn) - clearance) / Math.sin(turn - angle);
}

function markerScale(marker: Arrowhead, { length, turn }: Corner, strokeWidth: number): number {
  const angle = degrees(25);
  const bar = (offset: number) => length / (20 * (offset + Math.cos(angle) + Math.sin(angle) * Math.tan(turn / 2)));
  const foot = length / 15;
  const circle = (length - ((strokeWidth - 2) * 0.8) / 2 - strokeWidth) / (15 * (1.5 + 0.8 / 2));
  if (marker === 'cardinality_one') return Math.min(1, bar(0));
  if (marker === 'cardinality_many') return Math.min(1, foot);
  if (marker === 'cardinality_one_or_many') return Math.min(1, foot, bar(-0.25));
  if (marker === 'cardinality_exactly_one') return Math.min(1, bar(-0.5), bar(0));
  if (marker === 'cardinality_zero_or_one') return Math.min(1, circle, bar(-0.5));
  return Math.min(1, foot, circle);
}

/** How large a head may be when the last stretch is too short for it. */
function sizeBeyond(element: ArrowElement | LineElement, end: 'start' | 'end', head: Arrowhead): number {
  const corner = cornerOf(element, end);
  if (!corner) return 0;
  const most = (corner.length + corner.before) / 2;
  const isCurved = element.roundness !== null && !isElbow(element);
  const marker = end === 'start' ? element.startArrowhead : element.endArrowhead;
  if (marker?.startsWith('cardinality_')) return isCurved ? 0 : sizeOf(head) * markerScale(marker, corner, element.strokeWidth);
  if (head === 'circle' || head === 'circle_outline') return most;
  if (isCurved) return 0;
  if (head === 'bar') return Math.min(most, corner.length / Math.tan(corner.turn / 2));
  if (head === 'diamond' || head === 'diamond_outline') return corner.length / 2;
  if (head === 'triangle' || head === 'triangle_outline') return Math.min(most, clearSize(corner, 25, 0));
  if (head === 'arrow') return Math.min(12.5, most, clearSize(corner, openingOf(head, 12.5), element.strokeWidth), clearSize(corner, openingOf(head, 0), element.strokeWidth));
  return 0;
}

export interface HeadPlace {
  readonly tip: Point;
  /** The two far ends of the head's sides. */
  readonly sides: readonly [Point, Point];
  /** Opposite the tip, on a diamond. */
  readonly tail: Point;
  readonly diameter: number;
}

/** Where a head goes: it lies along the line as drawn, hand wobble and all. */
export function headPlace(element: ArrowElement | LineElement, run: readonly Op[], end: 'start' | 'end', head: Arrowhead, offset = 0): HeadPlace | null {
  const index = end === 'start' ? 1 : run.length - 1;
  const last = run[index]?.data;
  if (last?.length !== 6) return null;
  const before = run[index - 1].data;
  const p0: Point = [before[before.length - 2], before[before.length - 1]];
  const p3: Point = [last[4], last[5]];
  const t = 0.3;
  const near = (axis: 0 | 1) => (1 - t) ** 3 * p3[axis] + 3 * t * (1 - t) ** 2 * last[2 + axis] + 3 * t ** 2 * (1 - t) * last[axis] + p0[axis] * t ** 3;
  const [x, y] = end === 'start' ? p0 : p3;
  const away = Math.hypot(x - near(0), y - near(1));
  if (!away) return null;
  const [nx, ny] = [(x - near(0)) / away, (y - near(1)) / away];
  const { points } = element;
  const [point, next] = end === 'end' ? [points[points.length - 1], points[points.length - 2]] : points;
  const full = sizeOf(head);
  const isDiamond = head === 'diamond' || head === 'diamond_outline';
  let size = Math.min(full, distance(point, next ?? [0, 0]) * (isDiamond ? 0.25 : 0.5));
  if (size < full) size = Math.min(full, Math.max(size, sizeBeyond(element, end, head)));
  const tip: Point = [x - nx * size * offset, y - ny * size * offset];
  const back: Point = [tip[0] - nx * size, tip[1] - ny * size];
  const opening = degrees(openingOf(head, size));
  if (head === 'cardinality_many') return { tip: back, sides: [rotated(tip, back, -opening), rotated(tip, back, opening)], tail: back, diameter: 0 };
  const [px, py] = next ?? [0, 0];
  const tail =
    end === 'start'
      ? rotated([tip[0] + size * 2, tip[1]], tip, Math.atan2(py - tip[1], px - tip[0]))
      : rotated([tip[0] - size * 2, tip[1]], tip, Math.atan2(tip[1] - py, tip[0] - px));
  return { tip, sides: [rotated(back, tip, -opening), rotated(back, tip, opening)], tail, diameter: distance(back, tip) + element.strokeWidth - 2 };
}
