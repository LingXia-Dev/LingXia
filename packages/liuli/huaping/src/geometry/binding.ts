import type { ArrowElement, Binding, DrawingElement, FixedSegment, LinearElement, Point } from '../schema/types.ts';
import { boundsOf, boxOf, centerOf, contains, distance, grown, isElbow, placedPoints, rotated } from './box.ts';
import { crossings, isInside, nearestOnRun, outlineOf, under } from './outline.ts';
import { type ArrowSide, type RouteEnd, elbowRoute, offsetOf, pinnedRoute, sideToward } from './route.ts';

export type ById = Pick<ReadonlyMap<string, DrawingElement>, 'get'>;

const GAP = 5;
const SHORTEST = 10;
/** Off the exact middle, where the side an arrow leaves by would flip with rounding. */
const MIDDLE = 0.5001;

const BINDABLE: ReadonlySet<string> = new Set(['rectangle', 'diamond', 'ellipse', 'stickynote', 'text', 'image', 'frame', 'magicframe', 'embeddable', 'iframe']);

/** Whether an arrow can be attached to the element; a label is not a target, its shape is. */
export const isBindable = (element: DrawingElement) => BINDABLE.has(element.type) && !(element.type === 'text' && element.containerId);

export const bindingGap = (element: DrawingElement) => GAP + element.strokeWidth / 2;

const share = (value: number) => (Math.abs(value - 0.5) < 1e-4 ? MIDDLE : Math.max(-10, Math.min(10, value)));

/** The share of the element's box at which `point` lies. */
export function fixedPointAt(element: DrawingElement, point: Point): Point {
  const { x, y, width, height } = boxOf(element);
  if (width < 1 || height < 1) return [MIDDLE, MIDDLE];
  const [px, py] = rotated(point, centerOf(element), -element.angle);
  return [share((px - x) / Math.max(width, bindingGap(element))), share((py - y) / Math.max(height, bindingGap(element)))];
}

export function pointAt(element: DrawingElement, [sx, sy]: Point): Point {
  const { x, y, width, height } = boxOf(element);
  return rotated([x + width * sx, y + height * sy], centerOf(element), element.angle);
}

/**
 * A binding to the element for an arrow end let go at `point`; near the middle it aims at the middle. A
 * right-angled arrow (`isSquare`) is held by the spot on the edge where it ends, not by what it aims at.
 */
export function bindTo(element: DrawingElement, point: Point, mode: Binding['mode'] = 'orbit', isSquare = false): Binding {
  const [sx, sy] = fixedPointAt(element, point);
  const isMiddle = mode === 'orbit' && Math.abs(sx - 0.5) < 0.25 && Math.abs(sy - 0.5) < 0.25;
  if (isMiddle) return { elementId: element.id, mode, fixedPoint: [MIDDLE, MIDDLE] };
  const at = isSquare && mode === 'orbit' ? onSide(element, sideToward(boundsOf(element), point), point) : point;
  return { elementId: element.id, mode, fixedPoint: fixedPointAt(element, at) };
}

/** The share of a side, off its middle, that still counts as the middle, and the share kept off its corners. */
const NEAR_MIDDLE = 0.08;
const CORNER = 0.1;

/** Where a right-angled arrow ends on a side of the element, level with `point`. */
function onSide(element: DrawingElement, side: ArrowSide, point: Point): Point {
  const box = boundsOf(element);
  const isLevel = side === 'left' || side === 'right';
  const [low, size] = isLevel ? [box.y, box.height] : [box.x, box.width];
  const share = size ? (point[isLevel ? 1 : 0] - low) / size : 0.5;
  return spotOn(element, side, low + size * (Math.abs(share - 0.5) < NEAR_MIDDLE ? MIDDLE : Math.max(CORNER, Math.min(1 - CORNER, share)))) ?? point;
}

/** Where a side of the element is, a gap further out, at `along` on the other axis. */
function spotOn(element: DrawingElement, side: ArrowSide, along: number): Point | undefined {
  const box = boundsOf(element);
  const isLevel = side === 'left' || side === 'right';
  const [cx, cy] = [box.x + box.width / 2, box.y + box.height / 2];
  const far = Math.max(box.width, box.height) * 2 + 100;
  const from: Point = isLevel ? [cx, along] : [along, cy];
  const across: Point = side === 'left' ? [cx - far, along] : side === 'right' ? [cx + far, along] : side === 'top' ? [along, cy - far] : [along, cy + far];
  return nearestTo(crossings(edgeOf(element, bindingGap(element)), from, across), across);
}

/** The element's edge `gap` further out, as turned. */
function edgeOf(element: DrawingElement, gap: number): readonly Point[] {
  const last = edges.get(element);
  if (last?.gap === gap) return last.edge;
  const center = centerOf(element);
  const edge = outlineOf(element, gap).map(point => rotated(point, center, element.angle));
  edges.set(element, { gap, edge });
  return edge;
}
/** Each shape's edge as last asked for: every arrow on it asks, for both of its ends. */
const edges = new WeakMap<DrawingElement, { readonly gap: number; readonly edge: readonly Point[] }>();

const nearestTo = (points: readonly Point[], to: Point): Point | undefined => [...points].sort((a, b) => distance(a, to) - distance(b, to))[0];

export function globalPoints(element: LinearElement): Point[] {
  const center = centerOf(element);
  return element.points.map(([x, y]) => rotated([x + element.x, y + element.y], center, element.angle));
}

interface End {
  readonly binding: Binding | null;
  readonly target: DrawingElement | undefined;
  /** What the end aims at. */
  readonly focus: Point;
}

/** Where an end stops: at its shape's edge on the way to the other end, or at the point itself. */
function endPoint(end: End, other: End, next: Point, isStraight: boolean, hasHead: boolean, hasAnyHead: boolean): Point {
  const { binding, target, focus } = end;
  if (!binding || !target || binding.mode === 'inside') return focus;
  const from = isStraight ? other.focus : next;
  const onEdge = nearestTo(crossings(edgeOf(target, bindingGap(target)), focus, from), from);
  const plain = !hasAnyHead || hasHead ? focus : (onEdge ?? focus);
  const box = boxOf(target);
  if (other.target) {
    const otherEdge = edgeOf(other.target, bindingGap(other.target));
    const otherBox = boxOf(other.target);
    // One shape over the other: stopping at the edge would turn the arrow around.
    if (onEdge && otherBox.width * otherBox.height < box.width * box.height * 2 && isInside(otherEdge, onEdge)) return plain;
    const otherEnd = nearestTo(crossings(otherEdge, focus, from), focus) ?? other.focus;
    if (distance(otherEnd, onEdge ?? focus) <= SHORTEST) return plain;
    return onEdge ?? focus;
  }
  return distance(next, onEdge ?? focus) <= SHORTEST ? focus : (onEdge ?? focus);
}

interface ElbowEnd extends RouteEnd {
  /** The element it is on, when it has no spot of its own there yet. */
  readonly loose?: DrawingElement;
}

function elbowEnd(end: End, toward: Point): ElbowEnd {
  const { target, focus, binding } = end;
  if (!target || !binding) return { at: focus };
  const box = boundsOf(target);
  if (!isInside(edgeOf(target, 0), focus)) return { at: focus, side: sideToward(box, focus), box };
  if (binding.mode === 'inside') return { at: focus };
  const isMiddle = binding.fixedPoint.every(share => Math.abs(share - 0.5) < 0.01);
  const side = sideToward(box, isMiddle ? toward : focus);
  return { at: onSide(target, side, focus), side, box, ...(isMiddle ? { loose: target } : {}) };
}

/** Two ends that face each other this far apart would be joined by a kink rather than by corners. */
const KINK = 10;

/** The ends, with loose ones moved along their sides where that lets the arrow run straight. */
function leveled(from: ElbowEnd, to: ElbowEnd): [RouteEnd, RouteEnd] {
  const offset = offsetOf(from, to);
  if (!offset || offset > KINK || !(from.loose || to.loose)) return [from, to];
  const across = from.side === 'left' || from.side === 'right' ? 1 : 0;
  const level = !from.loose ? from.at[across] : !to.loose ? to.at[across] : (from.at[across] + to.at[across]) / 2;
  const slid = (end: ElbowEnd): RouteEnd | undefined => {
    if (!end.loose || !end.box) return end;
    const [low, size] = across ? [end.box.y, end.box.height] : [end.box.x, end.box.width];
    const share = (level - low) / (size || 1);
    const at = share >= CORNER && share <= 1 - CORNER ? spotOn(end.loose, end.side!, level) : undefined;
    return at && { ...end, at };
  };
  const [a, b] = [slid(from), slid(to)];
  return a && b ? [a, b] : [from, to];
}

/** One end of a new arrow: on an element, by a side of it when one is given, or free at a point. */
export type NewEnd = { readonly on: DrawingElement; readonly side?: ArrowSide } | { readonly at: Point };

/** The points and bindings a new arrow starts with; `attached` then gives it its run. */
export function joined(from: NewEnd, to: NewEnd, isSquare: boolean): Pick<ArrowElement, 'startBinding' | 'endBinding'> & { readonly points: readonly [Point, Point] } {
  const endOf = (end: NewEnd): ElbowEnd => {
    if ('at' in end) return end;
    const { on, side } = end;
    return side ? { at: onSide(on, side, centerOf(on)), side, box: boundsOf(on), loose: on } : { at: centerOf(on) };
  };
  const [start, last] = isSquare ? leveled(endOf(from), endOf(to)) : [endOf(from), endOf(to)];
  const bindingOf = (end: NewEnd, { at }: RouteEnd): Binding | null => {
    if ('at' in end) return null;
    // A straight arrow aims at what it is bound to, so one that must keep to a side is held by the very spot.
    return end.side ? { elementId: end.on.id, mode: isSquare ? 'orbit' : 'inside', fixedPoint: fixedPointAt(end.on, at) } : bindTo(end.on, at);
  };
  return { points: [start.at, last.at], startBinding: bindingOf(from, start), endBinding: bindingOf(to, last) };
}

/** The end's binding, holding it by where the arrow now ends. */
const heldAt = ({ binding, target }: End, { at, side }: RouteEnd): Binding | null => (binding && target && side ? { ...binding, fixedPoint: fixedPointAt(target, at) } : binding);

const isHeldAlike = (a: Binding | null, b: Binding | null) => a === b || (a !== null && b !== null && distance(a.fixedPoint, b.fixedPoint) < 1e-6);

function squared(arrow: ArrowElement, points: readonly Point[], start: End, end: End): ArrowElement {
  const ends = [elbowEnd(start, end.focus), elbowEnd(end, start.focus)] as const;
  const isPinned = Boolean(arrow.fixedSegments?.length);
  const [from, to] = isPinned ? ends : leveled(...ends);
  const pinned = isPinned ? pinnedRoute(points, arrow, from, to) : null;
  const run = pinned?.run ?? elbowRoute(from, to);
  const [startBinding, endBinding] = [heldAt(start, from), heldAt(end, to)];
  const isHeld = isHeldAlike(startBinding, start.binding) && isHeldAlike(endBinding, end.binding);
  if (isSameRun(run, points)) return isHeld ? arrow : { ...arrow, startBinding, endBinding };
  const next = { ...withRun(arrow, run), startBinding, endBinding };
  if (!arrow.fixedSegments) return next;
  if (!pinned) return { ...next, fixedSegments: null, startIsSpecial: null, endIsSpecial: null };
  return { ...next, fixedSegments: segmentsAt(next.points, pinned.fixed), startIsSpecial: pinned.isStartExtra, endIsSpecial: pinned.isEndExtra };
}

/** The hand-put stretches that end at the given points of a run. */
export const segmentsAt = (points: readonly Point[], fixed: readonly number[]): FixedSegment[] => fixed.map(index => ({ index, start: points[index - 1], end: points[index] }));

/** A right-angled arrow with one stretch put somewhere by hand, where it then stays. */
export function stretched(line: ArrowElement, index: number, [x, y]: Point): ArrowElement {
  const run = globalPoints(line);
  const [from, to] = [run[index - 1], run[index]];
  const isLevel = Math.abs(from[1] - to[1]) < Math.abs(from[0] - to[0]);
  run[index - 1] = isLevel ? [from[0], y] : [x, from[1]];
  run[index] = isLevel ? [to[0], y] : [x, to[1]];
  const next = withRun(line, run);
  const fixed = new Set([...(line.fixedSegments ?? []).map(segment => segment.index), index]);
  return { ...next, fixedSegments: segmentsAt(next.points, [...fixed].sort((a, b) => a - b)), startIsSpecial: line.startIsSpecial ?? false, endIsSpecial: line.endIsSpecial ?? false };
}

/** The arrow's points and place with each attached end where its shape is now, a right-angled one routed anew; the same arrow when nothing moved. */
export function attached(arrow: ArrowElement, byId: ById): ArrowElement {
  const points = globalPoints(arrow);
  if (points.length < 2) return arrow;
  const endOf = (binding: Binding | null, at: Point): End => {
    const target = binding ? byId.get(binding.elementId) : undefined;
    return { binding: target ? binding : null, target, focus: target && binding ? pointAt(target, binding.fixedPoint) : at };
  };
  const last = points.length - 1;
  const start = endOf(arrow.startBinding, points[0]);
  const end = endOf(arrow.endBinding, points[last]);
  if (isElbow(arrow)) return squared(arrow, points, start, end);
  if (!start.target && !end.target) return arrow;
  const isStraight = points.length === 2;
  const hasAny = arrow.startArrowhead !== null || arrow.endArrowhead !== null;
  const run = [...points];
  run[0] = endPoint(start, end, points[1], isStraight, arrow.startArrowhead !== null, hasAny);
  run[last] = endPoint(end, start, points[last - 1], isStraight, arrow.endArrowhead !== null, hasAny);
  return isSameRun(run, points) ? arrow : withRun(arrow, run);
}

const isSameRun = (a: readonly Point[], b: readonly Point[]) => a.length === b.length && a.every((point, i) => distance(point, b[i]) < 0.01);

/** Whether a right-angled arrow has its corners; one just made or turned has not. */
export function isRouted(arrow: ArrowElement): boolean {
  const points = globalPoints(arrow);
  return points.length > 2 && points.slice(1).every(([x, y], i) => Math.abs(x - points[i][0]) < 0.5 || Math.abs(y - points[i][1]) < 0.5);
}

/** The line along `run`, given in the drawing's own coordinates; a turned one is laid out straight. */
export const withRun = <T extends LinearElement>(element: T, run: readonly Point[]): T => ({ ...element, ...placedPoints(run), angle: 0 });

/** The topmost element an arrow end at `point` would attach to. */
export function bindTarget(elements: readonly DrawingElement[], point: Point, reach: number, isTaken: (element: DrawingElement) => boolean): DrawingElement | null {
  let frame: DrawingElement | null = null;
  for (const element of under(elements, point, reach)) {
    if (element.isDeleted || element.locked || !isBindable(element) || isTaken(element)) continue;
    const at = rotated(point, centerOf(element), -element.angle);
    const outline = outlineOf(element);
    const onEdge = nearestOnRun(at, outline, true).distance <= reach;
    if (!onEdge && !isInside(outline, at)) continue;
    if (element.type !== 'frame' && element.type !== 'magicframe') return element;
    // A frame gives way to what stands in it.
    if (onEdge) frame ??= element;
  }
  return frame;
}
