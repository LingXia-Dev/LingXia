import { type Box, boundsOf, boxOf, centerOf, contains, cornersOf, grown, isClosedLine, isElbow, isLinear, middleOf, rotated, union } from '../geometry/box.ts';
import { labelIn } from '../schema/near.ts';
import type { DrawingElement, Point } from '../schema/types.ts';
import { canGrow } from './grow.ts';

export interface Selection {
  readonly box: Box;
  /** A single element's box is turned with it; a box around several is upright. */
  readonly angle: number;
}

export type Handle =
  | { readonly kind: 'size'; /** -1, 0 or 1: which edge it moves on each axis. */ readonly side: Point }
  | { readonly kind: 'turn' }
  /** Beside a shape: a press makes the next one, joined to it; a drag draws an arrow from it. */
  | { readonly kind: 'grow'; readonly side: Point }
  /** A point of a line; `isNew` adds one in the middle of a stretch. */
  | { readonly kind: 'point'; readonly index: number; readonly isNew: boolean }
  /** The middle of a right-angled arrow's stretch that ends at a point, moved sideways. */
  | { readonly kind: 'stretch'; readonly index: number };

export interface PlacedHandle {
  readonly handle: Handle;
  /** On the drawing. */
  readonly at: Point;
}

const TURN_ABOVE = 28;
const GROW_AWAY = { fine: 26, coarse: 38 };
/** A smaller shape has no room for them, on screen. */
const GROW_FROM = 44;
/** Between the element and its selection box, on screen. */
export const SELECTION_GAP = 6;

const SIDES: readonly Point[] = [[-1, -1], [1, -1], [1, 1], [-1, 1], [0, -1], [1, 0], [0, 1], [-1, 0]];

const lastPicked = new WeakMap<readonly DrawingElement[], { readonly ids: ReadonlySet<string>; readonly picked: readonly DrawingElement[] }>();

/** The elements with these ids, in drawing order: asked for again and again while neither changes. */
export function pickedOf(elements: readonly DrawingElement[], ids: ReadonlySet<string>): readonly DrawingElement[] {
  const last = lastPicked.get(elements);
  if (last?.ids === ids) return last.picked;
  const picked = ids.size ? elements.filter(element => ids.has(element.id) && !element.isDeleted) : [];
  lastPicked.set(elements, { ids, picked });
  return picked;
}

export function selectionOf(elements: readonly DrawingElement[], ids: ReadonlySet<string>): Selection | null {
  const picked = pickedOf(elements, ids);
  if (!picked.length) return null;
  if (picked.length === 1) return { box: boxOf(picked[0]), angle: picked[0].angle };
  return { box: union(picked.map(boundsOf))!, angle: 0 };
}

/** A lone line is shaped by its points, not by a box. */
export const isByPoints = (picked: readonly DrawingElement[]) => picked.length === 1 && isLinear(picked[0]);

/** A lone line whose points can be picked one by one: those of a right-angled one follow from its ends. */
export const hasOwnPoints = (picked: readonly DrawingElement[]) => isByPoints(picked) && !isElbow(picked[0]) && !picked[0].locked;

/** A point the line has, not a place to add one. */
export const isOwnPoint = (handle: Handle) => handle.kind === 'point' && !handle.isNew;

const between = ([ax, ay]: Point, [bx, by]: Point, share: number): Point => [ax + (bx - ax) * share, ay + (by - ay) * share];

/** Where a stretch of a line is held: its middle, or beside the words that stand there. Null where they leave no room. */
function heldAt(from: Point, to: Point, words: Box | null, room: number): Point | null {
  const middle = between(from, to, 0.5);
  if (!words || !contains(words, { x: middle[0], y: middle[1], width: 0, height: 0 })) return middle;
  const way = [to[0] - from[0], to[1] - from[1]];
  const least = [words.x, words.y];
  const most = [words.x + words.width, words.y + words.height];
  const shares = [0, 1].filter(axis => way[axis]).map(axis => [(least[axis] - from[axis]) / way[axis], (most[axis] - from[axis]) / way[axis]].sort((a, b) => a - b));
  const [into, out] = [Math.max(0, ...shares.map(([low]) => low)), Math.min(1, ...shares.map(([, high]) => high))];
  const isBefore = into > 1 - out;
  if ((isBefore ? into : 1 - out) * Math.hypot(way[0], way[1]) < room) return null;
  return between(from, to, isBefore ? into / 2 : (1 + out) / 2);
}

/** The handles of a selection, sized for the screen: `zoom` keeps them a finger's or a pointer's size. */
export function handlesOf(elements: readonly DrawingElement[], ids: ReadonlySet<string>, zoom: number, isCoarse: boolean, isGrowing = false): PlacedHandle[] {
  const picked = pickedOf(elements, ids);
  if (!picked.length || picked.some(({ locked }) => locked)) return [];
  const [only] = picked;
  if (isByPoints(picked) && isLinear(only)) {
    const center = centerOf(only);
    const run = only.points.map(([x, y]) => rotated([x + only.x, y + only.y], center, only.angle));
    const placed = run.map((at, index): PlacedHandle => ({ handle: { kind: 'point', index, isNew: false }, at }));
    const label = labelIn({ elements }, only.id);
    const words = label ? grown(boundsOf(label), 4 / zoom) : null;
    const least = (isCoarse ? 48 : 24) / zoom;
    if (isElbow(only)) {
      // The first and the last stretch follow from where the ends stand.
      const inner = run.slice(2, -1).flatMap((to, i): PlacedHandle[] => {
        const from = run[i + 1];
        const at = Math.hypot(to[0] - from[0], to[1] - from[1]) > least ? heldAt(from, to, words, least) : null;
        return at ? [{ handle: { kind: 'stretch', index: i + 2 }, at }] : [];
      });
      return [placed[0], placed[placed.length - 1], ...inner];
    }
    const added = run.slice(1).flatMap((to, i): PlacedHandle[] => {
      const from = run[i];
      const at = Math.hypot(to[0] - from[0], to[1] - from[1]) > 2 * least ? heldAt(from, to, words, least) : null;
      return at ? [{ handle: { kind: 'point', index: i + 1, isNew: true }, at }] : [];
    });
    return [...(isClosedLine(only) ? placed.slice(0, -1) : placed), ...added];
  }
  const { box, angle } = selectionOf(elements, ids)!;
  const center = middleOf(box);
  const gap = SELECTION_GAP / zoom;
  const at = ([sx, sy]: Point): Point => rotated([center[0] + sx * (box.width / 2 + gap), center[1] + sy * (box.height / 2 + gap)], center, angle);
  const canStretch = !(picked.length > 1 || only.type === 'image');
  const sides = SIDES.filter(([sx, sy]) => {
    if (sx && sy) return true;
    // Text wraps to a width; its height follows. A side handle needs room beside the corners.
    if (!canStretch || (only.type === 'text' && sy)) return false;
    return (sx ? box.height : box.width) * zoom > (isCoarse ? 72 : 40);
  });
  const grows = isGrowing && picked.length === 1 && canGrow(only) && Math.min(box.width, box.height) * zoom >= GROW_FROM;
  const away = (isCoarse ? GROW_AWAY.coarse : GROW_AWAY.fine) / zoom;
  const beside = (grows ? SIDES.filter(([sx, sy]) => !sx || !sy) : []).map((side): PlacedHandle => ({ handle: { kind: 'grow', side }, at: rotated([center[0] + side[0] * (box.width / 2 + gap + away), center[1] + side[1] * (box.height / 2 + gap + away)], center, angle) }));
  // The way up is for growing then, so turning moves to the corner.
  const turnAt: Point = grows ? [box.x + box.width + gap + away * 0.8, box.y - gap - away * 0.8] : [center[0], box.y - gap - TURN_ABOVE / zoom];
  const turn: PlacedHandle[] = picked.every(({ type }) => type === 'frame' || type === 'magicframe') ? [] : [{ handle: { kind: 'turn' }, at: rotated(turnAt, center, angle) }];
  return [...turn, ...beside, ...sides.map((side): PlacedHandle => ({ handle: { kind: 'size', side }, at: at(side) }))];
}

/** The edges and corners of a picture that is being cropped. */
export function cropHandles(element: DrawingElement): PlacedHandle[] {
  const center = middleOf(element);
  return SIDES.map(side => ({ handle: { kind: 'size', side }, at: rotated([center[0] + (side[0] * element.width) / 2, center[1] + (side[1] * element.height) / 2], center, element.angle) }));
}

/** The handle under a point, corners before sides and points before the places to add one. */
export function handleAt(handles: readonly PlacedHandle[], point: Point, reach: number): Handle | null {
  let nearest: PlacedHandle | null = null;
  let best = reach;
  for (const placed of handles) {
    const isLesser = placed.handle.kind === 'stretch' || (placed.handle.kind === 'point' && placed.handle.isNew);
    const away = Math.hypot(placed.at[0] - point[0], placed.at[1] - point[1]) * (isLesser ? 1.5 : 1);
    if (away < best) [nearest, best] = [placed, away];
  }
  return nearest?.handle ?? null;
}

/** How far a size handle reaches into what it is on: a share of its shorter side, so that a small thing can still be moved. */
const INWARD = 0.15;

/** The handle a press at `point` takes. Inside the selection, moving comes first. */
export function handleFor(elements: readonly DrawingElement[], ids: ReadonlySet<string>, zoom: number, isCoarse: boolean, point: Point, reach: number, isGrowing = false): Handle | null {
  const handles = handlesOf(elements, ids, zoom, isCoarse, isGrowing);
  if (!handles.some(({ handle }) => handle.kind === 'size')) return handleAt(handles, point, reach);
  const { box, angle } = selectionOf(elements, ids)!;
  const [x, y] = rotated(point, middleOf(box), -angle);
  const inward = Math.min(reach, Math.min(box.width, box.height) * INWARD);
  const depth = (side: number, low: number, size: number, value: number) => (side < 0 ? value - low : side > 0 ? low + size - value : 0);
  return handleAt(handles.filter(({ handle }) => handle.kind !== 'size' || Math.max(depth(handle.side[0], box.x, box.width, x), depth(handle.side[1], box.y, box.height, y)) <= inward), point, reach);
}

/** The corners of the selection box as shown, clockwise from the top left. */
export function selectionCorners({ box, angle }: Selection, zoom: number): Point[] {
  const gap = SELECTION_GAP / zoom;
  return cornersOf({ x: box.x - gap, y: box.y - gap, width: box.width + gap * 2, height: box.height + gap * 2 }, middleOf(box), angle);
}

/** The box a drag of one of its handles makes, the opposite side staying where it is; `leastFor` a width, no smaller than that. */
export function draggedBox({ box, angle }: Selection, [sx, sy]: Point, by: Point, isProportional: boolean, isFromMiddle: boolean, leastFor?: (width: number) => { readonly width: number; readonly height: number }): Box {
  const [dx, dy] = rotated(by, [0, 0], -angle);
  const share = isFromMiddle ? 2 : 1;
  let width = Math.max(1, box.width + dx * sx * share);
  let height = Math.max(1, box.height + dy * sy * share);
  if (isProportional && box.width && box.height) {
    const [wide, high] = [width / box.width, height / box.height];
    const scale = sx && sy ? Math.max(wide, high) : sx ? wide : high;
    [width, height] = [box.width * scale, box.height * scale];
  }
  if (leastFor) {
    const { width: wide } = leastFor(width);
    if (isProportional) height *= Math.max(1, wide / width);
    width = Math.max(width, wide);
    const { height: high } = leastFor(width);
    if (isProportional) width *= Math.max(1, high / height);
    height = Math.max(height, high);
  }
  const [cx, cy] = middleOf(box);
  const shift: Point = isFromMiddle ? [0, 0] : rotated([((width - box.width) * sx) / 2, ((height - box.height) * sy) / 2], [0, 0], angle);
  return { x: cx + shift[0] - width / 2, y: cy + shift[1] - height / 2, width, height };
}
