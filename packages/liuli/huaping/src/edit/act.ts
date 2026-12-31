import { bindTarget, bindTo, globalPoints, stretched, withRun } from '../geometry/binding.ts';
import { type Box, boundsOf, boxAround, boxOf, centerOf, contains, cornersOf, holds, isElbow, isLinear, middleOf, overlaps, rotated, runOf, turnedCorners, union } from '../geometry/box.ts';
import { isHit, isInside, outlineOf, under, isTransparent } from '../geometry/outline.ts';
import { type TextMeter, labeled, leastWidth, lengthOf, shareAlong } from '../geometry/text.ts';
import { labelIn, nearIn } from '../schema/near.ts';
import type { DrawingOp } from '../schema/ops.ts';
import { LIMITS, NOTE_MIN_SIZE, NOTE_SIZE, canHoldText } from '../schema/defaults.ts';
import { aroundOf } from '../draw/around.ts';
import { shownColor } from '../draw/color.ts';
import type { Drawing, DrawingElement, FreedrawElement, ImageElement, Point, TextElement } from '../schema/types.ts';
import { type ShapeType, type Style, newLinear, newShape, newStroke } from './create.ts';
import { addCopiesOps, addOps, copied, settledCopies, deleteOps, groupOf, isHeld, moveOps, movedElements, pickedWith, pulledBy, pointDropped, pointsMoved, reframed, replaceOps, resizeOps, resizedElements, settled, turnOps, turnedElements, withParts } from './edit.ts';
import { growOps } from './grow.ts';
import { type PictureSize, cropped, isImage, slid } from './crop.ts';
import { type Handle, type Selection, cropHandles, draggedBox, handleAt, handleFor, hasOwnPoints, isOwnPoint, pickedOf, selectionOf } from './handles.ts';
import { type Guide, snapTargets, snapped } from './snap.ts';

export type Tool = 'select' | 'hand' | 'rectangle' | 'diamond' | 'ellipse' | 'arrow' | 'line' | 'pen' | 'text' | 'stickynote' | 'frame' | 'eraser' | 'laser';

/** What a gesture works on, as it was when the pointer went down. */
export interface Board {
  readonly drawing: Drawing;
  readonly selected: ReadonlySet<string>;
  /** The group opened by a double press, whose members are picked one by one. */
  readonly scope: string | null;
  readonly tool: Tool;
  readonly style: Style;
  readonly zoom: number;
  readonly isCoarse: boolean;
  readonly meter: TextMeter;
  /** The part of the drawing on screen, which is what things line up with. */
  readonly view?: Box;
  /** A selected shape offers the next one beside it. */
  readonly isGrowing?: boolean;
  /** Each press adds to the selection or takes from it, and a drag beside it draws a box: Shift for a finger. */
  readonly isAdding?: boolean;
  /** The points picked of the one line that is selected: they are dragged and deleted together. */
  readonly points?: readonly number[];
  /** The picture being cropped, with the size of its own pixels. */
  readonly crop?: { readonly id: string; readonly size: PictureSize } | null;
  /** The width of a cell of the grid, whose lines things go to in place of each other. */
  readonly grid?: number | null;
}

/** The crossing of the grid nearest to a point; the point itself without one. */
export const onGrid = (grid: number | null | undefined, [x, y]: Point): Point => (grid ? [Math.round(x / grid) * grid, Math.round(y / grid) * grid] : [x, y]);

export interface At {
  readonly point: Point;
  readonly pressure?: number;
  readonly shiftKey?: boolean;
  readonly altKey?: boolean;
  /** Ctrl or Command: moves without lining up, and leaves an arrow end loose. */
  readonly isFree?: boolean;
  readonly isPen?: boolean;
  readonly isFinger?: boolean;
}

/** One gesture of a tool, from the pointer going down until it lifts. */
export type Act =
  | { readonly kind: 'press'; readonly start: Point; readonly hitId: string | null; readonly isMulti: boolean; readonly wasSelected: boolean; /** Ctrl or Command, on what is not selected: picks one of a group, or draws a box over whatever is there. */ readonly isDeep: boolean; /** The empty shape a finger is in, which a drag moves as a press picks it. */ readonly insideId?: string }
  | { readonly kind: 'move'; readonly start: Point; readonly dx: number; readonly dy: number; readonly guides: readonly Guide[]; /** Alt: copies move, and what was pressed stays. */ readonly isCopy: boolean }
  | { readonly kind: 'marquee'; readonly start: Point; readonly to: Point; readonly kept: ReadonlySet<string>; /** The way of a pen, of a finger that picks several, or with Alt of a pointer: it may go around what is meant. */ readonly way?: readonly Point[] }
  | { readonly kind: 'size'; readonly start: Point; readonly side: Point; readonly from: Selection; readonly to: Box; readonly guides: readonly Guide[] }
  | { readonly kind: 'turn'; readonly from: Selection; readonly startAngle: number; readonly by: number }
  | { readonly kind: 'point'; readonly start: Point; readonly index: number; readonly line: DrawingElement; /** How many points the drawing has it with: with more or fewer it is another line by now. */ readonly count: number; /** From the finger to the point it moves with others, which keep their places to each other. */ readonly grip?: Point; readonly targetId: string | null; readonly hasMoved: boolean; /** Pressed to be picked or let go, not to be dragged. */ readonly isPick?: boolean; /** The picked points that go along, this one among them. */ readonly along?: readonly number[] }
  | { readonly kind: 'stretch'; readonly index: number; readonly line: DrawingElement; readonly hasMoved: boolean }
  | { readonly kind: 'label'; readonly text: TextElement; readonly arrowId: string; /** Share of the way along the arrow; null is its middle. */ readonly share: number | null }
  | { readonly kind: 'crop'; readonly start: Point; /** Which edges move; null slides the picture under them. */ readonly side: Point | null; readonly from: ImageElement; readonly to: ImageElement }
  | { readonly kind: 'shape'; readonly type: ShapeType; readonly start: Point; readonly shape: DrawingElement | null; readonly guides: readonly Guide[] }
  | { readonly kind: 'grow'; readonly start: Point; readonly side: Point; readonly fromId: string }
  | { readonly kind: 'line'; readonly start: Point; /** The shape it leaves from, when it was drawn out of one. */ readonly from?: Point; readonly line: DrawingElement | null; readonly targetId: string | null }
  | { readonly kind: 'stroke'; readonly points: readonly Point[]; readonly pressures: readonly number[]; readonly shape: FreedrawElement }
  | { readonly kind: 'erase'; /** Where it went down, until it has moved: a tap takes one thing, not also what lies under it. */ readonly start: Point | null; readonly last: Point; readonly ids: ReadonlySet<string> }
  /** Points at things and changes nothing. */
  | { readonly kind: 'laser' }
  | { readonly kind: 'text'; readonly start: Point; /** How far it was dragged, for words that break at a width. */ readonly to: Point };

/** What the page shows over the drawing while a gesture runs. */
export interface Live {
  /** Drawn on the active layer instead of on the drawing below. */
  readonly elements: readonly DrawingElement[];
  readonly stroke?: FreedrawElement;
  /** Many that move as one, as they stood, and how far they have come. */
  readonly carried?: { readonly elements: readonly DrawingElement[]; readonly by: Point; readonly scale?: number; readonly angle?: number };
  readonly hidden: ReadonlySet<string>;
  readonly faded: ReadonlySet<string>;
  readonly guides: readonly Guide[];
  readonly marquee: Box | null;
  /** What is gone around, in place of a box. */
  readonly loop?: readonly Point[];
  /** The box takes what it touches, not only what is wholly in it. */
  readonly isTouching?: boolean;
  /** What is told beside `box` while it changes: its size, or how far it is turned. */
  readonly note?: { readonly box: Box; readonly text: string };
  /** The shape an arrow end would attach to. */
  readonly targetId: string | null;
  /** The frame that would take in what is moved or made. */
  readonly frameId?: string | null;
}

export interface Outcome {
  readonly ops: readonly DrawingOp[];
  readonly selected?: ReadonlySet<string>;
  readonly scope?: string | null;
  /** The tool goes back to select, as after one shape. */
  readonly isToolDone?: boolean;
  /** The points of the selected line that are picked from now on. */
  readonly points?: readonly number[];
  /** Opens the text of this element. */
  readonly editId?: string;
  /** Opens this picture to be cropped. */
  readonly cropId?: string;
  /** The line goes on: the next clicks add its points. */
  readonly pathFrom?: Point;
  /** Starts a new text here. */
  readonly textAt?: Point;
  /** How wide its lines get; without it they do not break. */
  readonly textWidth?: number;
}

const DRAG = { fine: 3, coarse: 8 };
/** Less is a tap that slipped, not a width for words. */
const LEAST_WIDTH = 36;
/** How far an arrow on a shape has to be pulled to come off it. */
const PULL = { fine: 10, coarse: 20 };
const HIT = { fine: 6, coarse: 14 };
const HANDLE = { fine: 10, coarse: 22 };
const SNAP = 6;
const STEP = Math.PI / 12;
/** How far the second point of a dot is from its first. */
const DOT = 0.0001;

const none: ReadonlySet<string> = new Set();
const reach = (board: Board, sizes: { fine: number; coarse: number }) => (board.isCoarse ? sizes.coarse : sizes.fine) / board.zoom;
const isFar = (board: Board, a: Point, b: Point) => Math.hypot(a[0] - b[0], a[1] - b[1]) > reach(board, DRAG);
const isFrame = ({ type }: DrawingElement) => type === 'frame' || type === 'magicframe';
const hasWords = (element: DrawingElement) => element.type === 'text' || canHoldText(element);
const boxFrom = (a: Point, b: Point): Box => boxAround([a, b]);

/** The topmost element under a point, a label counting as its shape. */
export function elementAt(elements: readonly DrawingElement[], point: Point, tolerance: number, withLocked = false, among: Iterable<DrawingElement> = under(elements, point, tolerance)): DrawingElement | null {
  for (const element of among) {
    if ((element.locked && !withLocked) || !isHit(element, point, tolerance, true)) continue;
    if (!isHit(element, point, tolerance) && !labelIn({ elements }, element.id)) continue;
    if (element.type === 'text' && element.containerId) return nearIn({ elements }).find(element.containerId) ?? element;
    return element;
  }
  return null;
}

/** The color that shows at a point: the line, the fill or the words of what is on top there. Null for empty paper and pictures. */
export function colorAt(elements: readonly DrawingElement[], point: Point, tolerance: number): string | null {
  const around = aroundOf(elements);
  for (const element of under(elements, point, tolerance)) {
    if (!isHit(element, point, tolerance)) continue;
    const { frame, isUncut } = around(element);
    if (frame && !isUncut && !contains(frame, { x: point[0], y: point[1], width: 0, height: 0 })) continue;
    if (element.type === 'image') return null;
    const { strokeColor, backgroundColor } = element;
    const isFilled = element.type !== 'text' && !isTransparent(backgroundColor);
    // Beside a fill its line is only as wide as it looks.
    const isOnFill = isFilled && (element.type === 'stickynote' || (isHit(element, point, 0) && !isHit({ ...element, backgroundColor: 'transparent' }, point, tolerance / 3)));
    const color = isOnFill || isTransparent(strokeColor) ? backgroundColor : strokeColor;
    // A file may name a color, and what is written is hex.
    if (!isTransparent(color)) return shownColor(color, false);
  }
  return null;
}

/** The element whose link a press opens where nothing can be picked: also from inside a shape that is not filled. */
export function linkedAt(elements: readonly DrawingElement[], point: Point, tolerance: number): DrawingElement | null {
  const hit = elementAt(elements, point, tolerance, true);
  if (hit) return hit.link ? hit : null;
  for (const element of under(elements, point, tolerance)) if (element.link && isHit(element, point, tolerance, true)) return element;
  return null;
}

/** Whether a point is on the words of an element: a text of its own, or the label of a shape or arrow. */
export const isOnWords = (elements: readonly DrawingElement[], id: string, point: Point): boolean =>
  elements.some(element => element.type === 'text' && !element.isDeleted && (element.containerId ?? element.id) === id && isHit(element, point, 0));

function isInSelection({ drawing: { elements }, selected }: Board, point: Point): boolean {
  const [only] = selected.size === 1 ? elements.filter(({ id }) => selected.has(id)) : [];
  if (only && (isLinear(only) || only.locked)) return false;
  const selection = selectionOf(elements, selected);
  if (!selection) return false;
  const [x, y] = rotated(point, middleOf(selection.box), -selection.angle);
  return contains(selection.box, { x, y, width: 0, height: 0 });
}

/** The empty shapes a point is in, the smallest first. */
const shapesAround = ({ drawing: { elements } }: Board, point: Point): DrawingElement[] =>
  elements
    .filter(element => !element.isDeleted && !element.locked && !isLinear(element) && canHoldText(element) && isInside(outlineOf(element), rotated(point, centerOf(element), -element.angle)))
    .sort((a, b) => a.width * a.height - b.width * b.height);

/** The empty shape a finger holds from inside: all of it in sight, and nothing else in it, which would stay behind. */
function heldFrom(board: Board, point: Point): string | undefined {
  const [shape] = shapesAround(board, point);
  if (!shape || (board.view && !contains(board.view, boundsOf(shape)))) return undefined;
  const box = boundsOf(shape);
  return board.drawing.elements.some(element => element.id !== shape.id && !element.isDeleted && contains(box, boundsOf(element))) ? undefined : shape.id;
}

/** Words that start this near the middle of an empty shape, in pixels, are its label; further out in a large one they stand on their own. */
const LABEL_REACH = 80;

/** The empty shape that words begun at a point are the label of. */
const labeledAt = (board: Board, point: Point): DrawingElement | null =>
  shapesAround(board, point).find(element => {
    const [[x, y], [cx, cy]] = [rotated(point, centerOf(element), -element.angle), centerOf(element)];
    return Math.max(Math.abs(x - cx), Math.abs(y - cy)) * board.zoom <= LABEL_REACH;
  }) ?? null;

function squared(start: Point, to: Point): Point {
  const side = Math.max(Math.abs(to[0] - start[0]), Math.abs(to[1] - start[1]));
  return [start[0] + side * (to[0] < start[0] ? -1 : 1), start[1] + side * (to[1] < start[1] ? -1 : 1)];
}

/** Nearer to an end, words would stand on the shape there. */
const LABEL_ENDS = [0.05, 0.95] as const;

/** The words of an arrow that a drag from this point moves along it. */
function slidingAt({ drawing: { elements } }: Board, id: string, point: Point): Extract<Act, { kind: 'label' }> | null {
  const arrow = elements.find(element => element.id === id);
  const text = arrow?.type === 'arrow' ? labelIn({ elements }, id) : undefined;
  return text && !text.locked && isHit(text, point, 0) ? { kind: 'label', text, arrowId: id, share: text.labelPosition ?? null } : null;
}

const slidAlong = (board: Board, act: Extract<Act, { kind: 'label' }>): DrawingElement[] | null => {
  const [text, arrow] = [act.text.id, act.arrowId].map(id => board.drawing.elements.find(element => element.id === id && !element.isDeleted && !element.locked));
  return text && arrow ? [arrow, { ...text, labelPosition: act.share } as DrawingElement] : null;
};

/** Along the nearest of 24 directions. */
function straightened(start: Point, to: Point): Point {
  const length = Math.hypot(to[0] - start[0], to[1] - start[1]);
  const angle = Math.round(Math.atan2(to[1] - start[1], to[0] - start[0]) / STEP) * STEP;
  return [start[0] + length * Math.cos(angle), start[1] + length * Math.sin(angle)];
}

/** A mouse trembles; a pen or a finger draws what it means. */
const smoothing = (board: Board, pressures: readonly number[]) => (board.isCoarse || pressures.length ? 0.2 : 0.5);

const targetFor = (board: Board, point: Point, lineId: string) => bindTarget(board.drawing.elements, point, reach(board, HIT) * 1.5, ({ id }) => id === lineId);

/** Where a press begins something new. */
const placed = (board: Board, { point, isFree }: At): Point => (isFree ? point : onGrid(board.grid, point));

export function begin(board: Board, at: At): Act {
  const { point } = at;
  switch (board.tool) {
    case 'rectangle':
    case 'diamond':
    case 'ellipse':
    case 'frame':
      return { kind: 'shape', type: board.tool, start: placed(board, at), shape: null, guides: [] };
    case 'stickynote':
      return { kind: 'shape', type: 'stickynote', start: placed(board, at), shape: null, guides: [] };
    case 'arrow':
    case 'line': {
      const target = board.tool === 'arrow' ? targetFor(board, point, '') : null;
      return { kind: 'line', start: target ? point : placed(board, at), line: null, targetId: target?.id ?? null };
    }
    case 'pen': {
      const pressures = at.pressure === undefined ? [] : [at.pressure];
      return { kind: 'stroke', points: [point], pressures, shape: newStroke([point], pressures, board.style, smoothing(board, pressures)) };
    }
    case 'eraser':
      return erased(board, { kind: 'erase', start: point, last: point, ids: none }, point, at.altKey);
    case 'laser':
      return { kind: 'laser' };
    case 'text':
      return { kind: 'text', start: point, to: point };
    default: {
      const { elements } = board.drawing;
      const picture = board.crop ? elements.find(({ id }) => id === board.crop!.id) : undefined;
      if (isImage(picture)) {
        const handle = handleAt(cropHandles(picture), point, reach(board, HANDLE));
        return { kind: 'crop', start: point, side: handle?.kind === 'size' ? handle.side : null, from: picture, to: picture };
      }
      const isMulti = at.shiftKey === true || board.isAdding === true;
      const canPick = isMulti && hasOwnPoints(pickedOf(elements, board.selected));
      // The end of an arrow is close to its shape, which is meant as often while several are picked.
      const isNarrow = board.isAdding && canPick && bindTarget(elements, point, 0, ({ id }) => board.selected.has(id)) !== null;
      const found = board.isAdding && !canPick ? null : handleFor(elements, board.selected, board.zoom, board.isCoarse, point, reach(board, isNarrow ? HIT : HANDLE), board.isGrowing);
      const handle = found && board.isAdding && !isOwnPoint(found) ? null : found;
      const isLesser = handle?.kind === 'stretch' || (handle?.kind === 'point' && handle.isNew);
      // The words of an arrow are held by themselves, however near a place to bend it is.
      if (handle && !(isLesser && [...board.selected].some(id => slidingAt(board, id, point)))) return grabbed(board, handle, point, canPick);
      return pressAt(board, at);
    }
  }
}

/** A press on what is there, or on nothing, whatever handles are near. */
function pressAt(board: Board, at: At): Act {
  const { elements } = board.drawing;
  const { point } = at;
  const isMulti = at.shiftKey === true || board.isAdding === true;
  // A locked element is found last, only to be picked and unlocked.
  const hit = elementAt(elements, point, reach(board, HIT)) ?? elementAt(elements, point, reach(board, HIT), true);
  const picked = hit ? pressed(elements, hit.id, board.scope) : [];
  // All of the selection's box moves it, an empty middle and gaps included.
  const isInBox = !hit && !board.isAdding && isInSelection(board, point);
  const wasSelected = isInBox || (picked.length > 0 && picked.every(id => board.selected.has(id)));
  const insideId = at.isFinger && !hit && !isInBox && !board.isAdding ? heldFrom(board, point) : undefined;
  return { kind: 'press', start: point, ...(insideId ? { insideId } : {}), hitId: hit?.id ?? null, isMulti, wasSelected, isDeep: at.isFree === true && (!wasSelected || (hit !== null && groupOf(hit, board.scope) !== null)) };
}

function grabbed(board: Board, handle: Handle, point: Point, isPick: boolean): Act {
  const { elements } = board.drawing;
  const from = selectionOf(elements, board.selected)!;
  if (handle.kind === 'size') return { kind: 'size', start: point, side: handle.side, from, to: from.box, guides: [] };
  if (handle.kind === 'grow') return { kind: 'grow', start: point, side: handle.side, fromId: [...board.selected].find(id => elements.some(element => element.id === id && !element.isDeleted))! };
  if (handle.kind === 'turn') {
    const [cx, cy] = middleOf(from.box);
    return { kind: 'turn', from, startAngle: Math.atan2(point[1] - cy, point[0] - cx), by: 0 };
  }
  const line = elements.find(({ id }) => board.selected.has(id))!;
  const count = isLinear(line) ? line.points.length : 0;
  if (handle.kind === 'stretch') return { kind: 'stretch', index: handle.index, line, hasMoved: false };
  if (line.type === 'arrow' && isElbow(line)) {
    // Its corners follow from its ends, but for the ones put by hand.
    const run = globalPoints(line);
    const isPinned = Boolean(line.fixedSegments?.length);
    return { kind: 'point', start: point, index: handle.index ? (isPinned ? run.length - 1 : 1) : 0, line: isPinned ? line : withRun(line, [run[0], run[run.length - 1]]), count, targetId: null, hasMoved: false };
  }
  if (!handle.isNew || !isLinear(line)) {
    const along = board.points?.includes(handle.index) ? { along: board.points } : {};
    return { kind: 'point', start: point, index: handle.index, line, count, targetId: null, hasMoved: false, ...(isPick ? { isPick } : {}), ...along };
  }
  const [a, b] = [line.points[handle.index - 1], line.points[handle.index]];
  const middle: Point = [(a[0] + b[0]) / 2, (a[1] + b[1]) / 2];
  const points = [...line.points.slice(0, handle.index), middle, ...line.points.slice(handle.index)];
  return { kind: 'point', start: point, index: handle.index, line: { ...line, points } as DrawingElement, count, targetId: null, hasMoved: false };
}

const COURSE = ['x', 'y', 'width', 'height', 'angle', 'points', 'startBinding', 'endBinding', 'fixedSegments', 'startIsSpecial', 'endIsSpecial'] as const;

/** The line as it is now, going where the gesture took it; null once it is gone or locked. */
function onCurrent({ drawing }: Board, line: DrawingElement): DrawingElement | null {
  const current = drawing.elements.find(({ id }) => id === line.id);
  if (!current || current.isDeleted || current.locked) return null;
  return { ...current, ...Object.fromEntries(COURSE.filter(key => key in line).map(key => [key, line[key as keyof DrawingElement]])) } as DrawingElement;
}

/** What a press on an element picks. What is locked in its group stays out, and pressed itself is picked to unlock it. */
function pressed(elements: readonly DrawingElement[], id: string, scope: string | null | undefined): string[] {
  const near = nearIn({ elements });
  const isLocked = Boolean(near.find(id)?.locked);
  return pickedWith(elements, id, scope).filter(each => Boolean(near.find(each)?.locked) === isLocked);
}

/** What is locked stays as it is, also in a group with what is not. */
export function unlocked(elements: readonly DrawingElement[], ids: Iterable<string>): string[] {
  const near = nearIn({ elements });
  return [...ids].filter(id => !near.find(id)?.locked);
}

/** A point pulled onto an edge or a middle nearby. */
function pulled(board: Board, point: Point, ignored: ReadonlySet<string>, [sx, sy]: Point = [1, 1]): { readonly at: Point; readonly guides: readonly Guide[] } {
  if (board.grid) {
    const [x, y] = onGrid(board.grid, point);
    return { at: [sx ? x : point[0], sy ? y : point[1]], guides: [] };
  }
  const { dx, dy, guides } = snapped({ x: point[0], y: point[1], width: 0, height: 0 }, snapTargets(board.drawing.elements, ignored, board.view), SNAP / board.zoom);
  return { at: [point[0] + (sx ? dx : 0), point[1] + (sy ? dy : 0)], guides: guides.filter(({ axis }) => (axis === 'x' ? sx : sy)) };
}

/** With `isBack` what the eraser goes over again is kept after all. */
function erased(board: Board, act: Extract<Act, { kind: 'erase' }>, to: Point, isBack = false): Act {
  const tolerance = reach(board, HIT);
  const { elements } = board.drawing;
  const candidates = [...under(elements, act.last, tolerance, to)];
  if (!candidates.length) return { ...act, last: to };
  const ids = new Set(act.ids);
  const eligible = (element: DrawingElement) => {
    const id = element.type === 'text' && element.containerId ? element.containerId : element.id;
    return ids.has(id) === isBack;
  };
  const steps = Math.max(1, Math.ceil(Math.hypot(to[0] - act.last[0], to[1] - act.last[1]) / tolerance));
  // A quick stroke skips over thin things unless the way between two events counts.
  for (let i = 1; i <= steps; i++) {
    const point: Point = [act.last[0] + ((to[0] - act.last[0]) * i) / steps, act.last[1] + ((to[1] - act.last[1]) * i) / steps];
    const hit = elementAt(elements, point, tolerance, false, candidates.filter(eligible));
    if (!hit) continue;
    for (const id of unlocked(elements, pickedWith(elements, hit.id)))
      if (isBack) ids.delete(id);
      else ids.add(id);
  }
  return { ...act, last: to, ids };
}

const dragBounds = new WeakMap<readonly DrawingElement[], Box>();

export function advance(board: Board, act: Act, at: At): Act {
  const { point } = at;
  switch (act.kind) {
    case 'press': {
      if (!isFar(board, act.start, point)) return act;
      const isLocked = act.hitId !== null && board.drawing.elements.find(({ id }) => id === act.hitId)?.locked === true;
      const label = act.hitId !== null && !act.isMulti && !act.isDeep && !isLocked ? slidingAt(board, act.hitId, act.start) : null;
      if (label) return advance(board, label, at);
      if (isLocked || (!act.wasSelected && ((act.hitId === null && !act.insideId) || act.isDeep || board.isAdding))) return { kind: 'marquee', start: act.start, to: point, kept: act.isMulti ? board.selected : none, ...(at.isPen || at.altKey || (at.isFinger && board.isAdding) ? { way: [act.start, point] } : {}) };
      return advance(board, { kind: 'move', start: act.start, dx: 0, dy: 0, guides: [], isCopy: false }, at);
    }
    case 'label': {
      const arrow = board.drawing.elements.find(({ id }) => id === act.arrowId);
      if (!arrow || !isLinear(arrow)) return act;
      const [x, y] = rotated(point, centerOf(arrow), -arrow.angle);
      const share = shareAlong(runOf(arrow), [x - arrow.x, y - arrow.y]);
      const isMiddle = !at.isFree && Math.abs(share - 0.5) * lengthOf(runOf(arrow)) <= SNAP / board.zoom;
      return { ...act, share: isMiddle ? null : Math.min(LABEL_ENDS[1], Math.max(LABEL_ENDS[0], share)) };
    }
    case 'grow': {
      if (!isFar(board, act.start, point)) return act;
      const from = board.drawing.elements.find(({ id }) => id === act.fromId);
      return from ? advance({ ...board, tool: 'arrow' }, { kind: 'line', start: act.start, from: centerOf(from), line: null, targetId: null }, at) : act;
    }
    case 'move': {
      let [dx, dy] = [point[0] - act.start[0], point[1] - act.start[1]];
      const picked = pickedOf(board.drawing.elements, board.selected);
      const held = at.altKey ? null : isHeld(picked);
      if (held === 'firmly' || (held && Math.hypot(dx, dy) <= reach(board, PULL))) return { ...act, dx: 0, dy: 0, guides: [], isCopy: false };
      if (at.shiftKey) [dx, dy] = Math.abs(dx) > Math.abs(dy) ? [dx, 0] : [0, dy];
      const isCopy = at.altKey === true;
      if (at.isFree || at.shiftKey || !picked.length) return { ...act, dx, dy, guides: [], isCopy };
      let bounds = dragBounds.get(picked);
      if (!bounds) dragBounds.set(picked, (bounds = union(picked.map(boundsOf))!));
      if (board.grid) {
        const [x, y] = onGrid(board.grid, [bounds.x + dx, bounds.y + dy]);
        return { ...act, dx: x - bounds.x, dy: y - bounds.y, guides: [], isCopy };
      }
      const snap = snapped({ ...bounds, x: bounds.x + dx, y: bounds.y + dy }, snapTargets(board.drawing.elements, isCopy ? none : board.selected, board.view), SNAP / board.zoom);
      return { ...act, dx: dx + snap.dx, dy: dy + snap.dy, guides: snap.guides, isCopy };
    }
    case 'marquee':
      return { ...act, to: point, ...(act.way ? { way: longer(act.way, point, 4 / board.zoom) } : {}) };
    case 'text':
      return { ...act, to: point };
    case 'size': {
      const only = board.selected.size === 1 ? board.drawing.elements.find(({ id }) => board.selected.has(id)) : undefined;
      const isCorner = act.side[0] !== 0 && act.side[1] !== 0;
      const isProportional = at.shiftKey === true || !only || only.type === 'image' || (only.type === 'text' && isCorner);
      let by: Point = [point[0] - act.start[0], point[1] - act.start[1]];
      let guides: readonly Guide[] = [];
      if (!at.isFree && !isProportional && !at.altKey && !act.from.angle) {
        const { box } = act.from;
        const edge: Point = [box.x + (act.side[0] > 0 ? box.width : 0), box.y + (act.side[1] > 0 ? box.height : 0)];
        const pull = pulled(board, [edge[0] + by[0], edge[1] + by[1]], board.selected, act.side);
        by = [pull.at[0] - edge[0], pull.at[1] - edge[1]];
        guides = pull.guides;
      }
      return { ...act, to: draggedBox(act.from, act.side, by, isProportional, at.altKey === true, only && leastOf(board, only)), guides };
    }
    case 'turn': {
      const [cx, cy] = middleOf(act.from.box);
      const by = Math.atan2(point[1] - cy, point[0] - cx) - act.startAngle;
      return { ...act, by: at.shiftKey ? Math.round((act.from.angle + by) / STEP) * STEP - act.from.angle : by };
    }
    case 'point': {
      const { line, index } = act;
      if (!isLinear(line)) return act;
      // A press that trembles still only picks.
      if (!act.hasMoved && (act.isPick || act.along) && !isFar(board, act.start, point)) return act;
      // Going around things may begin beside a point: only one that is picked is dragged then.
      if (!act.hasMoved && act.isPick && !act.along && board.isAdding) return advance(board, pressAt(board, { ...at, point: act.start }), at);
      // Pressed with Shift and dragged at once, it joins the others.
      const along = act.along ?? (act.isPick && board.points?.length ? [...board.points, index] : undefined);
      const run = globalPoints(line);
      const targetAt = (i: number, to: Point) => ((i === 0 || i === run.length - 1) && line.type === 'arrow' && !at.isFree ? targetFor(board, to, line.id) : null);
      const grip: Point = act.grip ?? ((along?.length ?? 1) > 1 ? [run[index][0] - act.start[0], run[index][1] - act.start[1]] : [0, 0]);
      const aim: Point = [point[0] + grip[0], point[1] + grip[1]];
      const target = targetAt(index, aim);
      const to = target || at.isFree ? aim : onGrid(board.grid, aim);
      const by: Point = [to[0] - run[index][0], to[1] - run[index][1]];
      const others = (along ?? []).filter(i => i !== index && i < run.length).map(i => {
        const there: Point = [run[i][0] + by[0], run[i][1] + by[1]];
        return { index: i, to: there, target: targetAt(i, there) };
      });
      const moves = [{ index, to, target }, ...others];
      return { ...act, ...(along ? { along } : {}), grip, line: pointsMoved(line, moves), targetId: moves.find(move => move.target)?.target?.id ?? null, hasMoved: true };
    }
    case 'crop': {
      if (!board.crop || (act.to === act.from && !isFar(board, act.start, point))) return act;
      const by: Point = [point[0] - act.start[0], point[1] - act.start[1]];
      return { ...act, to: act.side ? cropped(act.from, board.crop.size, act.side, by) : slid(act.from, board.crop.size, by) };
    }
    case 'stretch':
      return { ...act, line: act.line.type === 'arrow' ? stretched(act.line, act.index, point) : act.line, hasMoved: true };
    case 'shape': {
      if (!act.shape && !isFar(board, act.start, point)) return act;
      const pull = at.isFree || at.shiftKey ? null : pulled(board, point, none);
      const box = boxFrom(act.start, at.shiftKey ? squared(act.start, point) : (pull?.at ?? point));
      const least = act.type === 'stickynote' ? NOTE_MIN_SIZE : 1;
      const place = { ...box, width: Math.max(least, box.width), height: Math.max(least, box.height) };
      const shape = act.shape ?? newShape(act.type, place, board.style);
      return { ...act, guides: pull?.guides ?? [], shape: { ...shape, ...place, ...(shape.type === 'stickynote' ? { baseHeight: place.height } : {}) } as DrawingElement };
    }
    case 'line': {
      if (!act.line && !isFar(board, act.start, point)) return act;
      const isArrow = board.tool === 'arrow' || act.from !== undefined;
      const start = act.from ?? act.start;
      const target = isArrow && !at.isFree ? targetFor(board, at.shiftKey ? straightened(start, point) : point, '') : null;
      const to = at.shiftKey ? straightened(start, point) : target || at.isFree ? point : onGrid(board.grid, point);
      const made = act.line ?? newLinear(isArrow ? 'arrow' : 'line', [start, to], board.style);
      const first = isArrow && !at.isFree ? targetFor(board, start, '') : null;
      const { points: _points, ...rest } = newLinear(isArrow ? 'arrow' : 'line', [start, to], board.style);
      const line = {
        ...made, x: rest.x, y: rest.y, width: rest.width, height: rest.height, points: [[0, 0], [to[0] - start[0], to[1] - start[1]]],
        startBinding: first ? bindTo(first, start, 'orbit', board.style.elbowed) : null,
        // Inside the shape it started from, the arrow points at a spot of that shape.
        endBinding: target ? bindTo(target, to, target === first ? 'inside' : 'orbit', board.style.elbowed) : null,
      } as unknown as DrawingElement;
      return { ...act, line, targetId: target?.id ?? null };
    }
    case 'stroke':
      return advanceStroke(board, act, [at]);
    case 'erase':
      return act.start && !isFar(board, act.start, point) ? act : erased(board, { ...act, start: null }, point, at.altKey);
    default:
      return act;
  }
}

type Stroke = Extract<Act, { kind: 'stroke' }>;

export function advanceStroke(board: Board, act: Stroke, samples: readonly At[]): Stroke {
  let points = act.points.slice();
  let pressures = act.pressures.slice();
  let changed = false;
  let previous: FreedrawElement | undefined = act.shape;
  for (const { point, pressure } of samples) {
    const last = points[points.length - 1];
    if (Math.hypot(point[0] - last[0], point[1] - last[1]) * board.zoom < 1) continue;
    if (points.length >= LIMITS.strokePoints) {
      previous = undefined;
      const spare = sparePoints(points);
      points = points.filter((_, i) => !spare.has(i));
      pressures = pressures.filter((_, i) => !spare.has(i));
    }
    points.push(point);
    if (pressures.length) pressures.push(pressure ?? pressures[pressures.length - 1]);
    changed = true;
  }
  if (!changed) return act;
  const shape = newStroke(points, pressures, board.style, smoothing(board, pressures), previous);
  return { ...act, points, pressures, shape: previous ? shape : { ...shape, id: act.shape.id, seed: act.shape.seed } };
}

interface TransformLayer {
  readonly kind: 'size' | 'turn';
  readonly count: number;
  readonly elements: readonly DrawingElement[];
  readonly hidden: ReadonlySet<string>;
}

const parts = new WeakMap<readonly DrawingElement[], { readonly ids: ReadonlySet<string>; readonly part: readonly DrawingElement[]; load: Load | null | undefined; layer?: TransformLayer; copies?: readonly DrawingElement[] }>();

/** What a gesture on these elements can change, and what that depends on, in drawing order: the rest of a large drawing need not be gone through with every step. */
function partFor(elements: readonly DrawingElement[], ids: ReadonlySet<string>): readonly DrawingElement[] {
  const last = parts.get(elements);
  if (last?.ids === ids) return last.part;
  const wanted = withParts(elements, ids);
  let hasFrame = false;
  for (const element of elements) {
    if (element.type === 'frame' || element.type === 'magicframe') hasFrame ||= ids.has(element.id);
    if (element.type !== 'arrow') continue;
    const ends = [element.startBinding, element.endBinding].flatMap(end => (end ? [end.elementId] : []));
    if (wanted.has(element.id) || ends.some(id => wanted.has(id))) for (const id of [element.id, ...ends]) wanted.add(id);
  }
  // A frame takes in whatever it comes to stand around.
  const part = hasFrame ? elements : elements.filter(element => wanted.has(element.id) || element.type === 'frame' || element.type === 'magicframe' || (element.type === 'text' && element.containerId !== null && wanted.has(element.containerId)));
  parts.set(elements, { ids, part, load: undefined });
  return part;
}

/** From this many on, what is dragged is painted once and carried along as it is. */
const MANY = 40;

/** Only the selected shapes and their labels scale. A selected frame and its contents stay upright. */
function layerFor(board: Board, kind: TransformLayer['kind']): TransformLayer {
  const { drawing: { elements }, selected } = board;
  const part = partFor(elements, selected);
  const kept = parts.get(elements)!;
  if (kept.layer?.kind === kind) return kept.layer;
  let count = 0;
  const layer = part.filter(element => {
    if (element.isDeleted) return false;
    if (kind === 'turn' && (isFrame(element) || (element.frameId && selected.has(element.frameId)))) return false;
    if (element.type === 'text' && element.containerId) return selected.has(element.containerId) || selected.has(element.id);
    if (!selected.has(element.id)) return false;
    count++;
    return true;
  });
  kept.layer = { kind, count, elements: layer, hidden: new Set(layer.map(element => element.id)) };
  return kept.layer;
}

interface Load {
  readonly elements: readonly DrawingElement[];
  readonly hidden: ReadonlySet<string>;
  /** All that moves. */
  readonly moved: ReadonlySet<string>;
  /** What changes shape with every step, and what that is on. */
  readonly pulled: readonly DrawingElement[];
  readonly pulledIds: ReadonlySet<string>;
  readonly entering: (by: Point) => string | null;
}

/** The shifts that take a center into a stationary frame. Clipping waits until the drop. */
function frameTargets(part: readonly DrawingElement[], moved: ReadonlySet<string>) {
  const frames = part.filter(element => isFrame(element) && !element.isDeleted && !moved.has(element.id)).reverse();
  if (!frames.length) return () => null;
  const centers = part.filter(element => moved.has(element.id) && !element.isDeleted && !isFrame(element) &&
    !(element.frameId && moved.has(element.frameId)) && !(element.type === 'text' && element.containerId));
  const targets = centers.filter(element => frames.length > 1 || element.frameId !== frames[0].id)
    .map(element => ({ center: middleOf(boundsOf(element)), frameId: element.frameId }));
  return ([dx, dy]: Point) => {
    for (const { center, frameId } of targets) {
      const point: Point = [center[0] + dx, center[1] + dy];
      const frame = frames.find(item => holds(item, point));
      if (frame && frame.id !== frameId) return frame.id;
    }
    return null;
  };
}

/** What a drag carries whole. */
function loadOf(elements: readonly DrawingElement[], selected: ReadonlySet<string>): Load | null {
  const part = partFor(elements, selected);
  const kept = parts.get(elements)!;
  let { load } = kept;
  if (load === undefined) {
    const moved = withParts(part, selected);
    if (moved.size < MANY) load = null;
    else {
      const pulled = pulledBy(part, moved);
      const elements = part.filter(element => moved.has(element.id) && !pulled.has(element.id) && !element.isDeleted);
      const ends = new Set(part.flatMap(element => (element.type === 'arrow' && pulled.has(element.id) ? [element.startBinding, element.endBinding].flatMap(end => (end ? [end.elementId] : [])) : [])));
      load = { elements, entering: frameTargets(part, moved), hidden: new Set([...elements.map(({ id }) => id), ...pulled]), moved, pulled: part.filter(({ id }) => pulled.has(id) || ends.has(id)), pulledIds: pulled };
    }
    kept.load = load;
  }
  return load;
}

/** The copies a drag would leave, where the elements themselves are: made once, and arrows that lose a shape take their new way at once. */
function copiesOf(elements: readonly DrawingElement[], selected: ReadonlySet<string>, meter: TextMeter): readonly DrawingElement[] {
  const part = partFor(elements, selected);
  return (parts.get(elements)!.copies ??= settledCopies(copied(part, selected, 0, 0), meter));
}

/** A quarter of a stroke's points, those the line passes closest by without them, and never two in a row. */
function sparePoints(points: readonly Point[]): Set<number> {
  const off = points.slice(1, -1).map(([x, y], i): readonly [number, number] => {
    const [[ax, ay], [bx, by]] = [points[i], points[i + 2]];
    const length = Math.hypot(bx - ax, by - ay);
    return [i + 1, length ? Math.abs((bx - ax) * (ay - y) - (ax - x) * (by - ay)) / length : Math.hypot(x - ax, y - ay)];
  });
  const spare = new Set<number>();
  for (const [i] of off.sort((a, b) => a[1] - b[1])) {
    if (spare.size >= points.length / 4) break;
    if (!spare.has(i - 1) && !spare.has(i + 1)) spare.add(i);
  }
  return spare;
}

/** No gesture under way. */
export const idle: Live = { elements: [], hidden: none, faded: none, guides: [], marquee: null, targetId: null };

/** A line that is drawn or bent, if it is there already, with its words and the shapes it is on. */
function endsAnd(elements: readonly DrawingElement[], line: DrawingElement): readonly DrawingElement[] {
  const ids = new Set([line.id, ...(line.type === 'arrow' ? [line.startBinding, line.endBinding].flatMap(end => (end ? [end.elementId] : [])) : [])]);
  return elements.filter(element => ids.has(element.id) || (element.type === 'text' && element.containerId === line.id));
}

const sizeNote = (box: Box) => ({ box, text: `${Math.round(box.width)} × ${Math.round(box.height)}` });

/** One shape says how it stands, several how far they were turned. */
function turnNote({ from, by }: Extract<Act, { kind: 'turn' }>) {
  const [middle, reach] = [middleOf(from.box), Math.hypot(from.box.width, from.box.height) / 2];
  const degrees = Math.round(((from.angle + by) * 180) / Math.PI);
  return { box: { x: middle[0] - reach, y: middle[1] - reach, width: 2 * reach, height: 2 * reach }, text: `${((degrees % 360) + 360) % 360}°` };
}

/** `isResting`: the pointer stands still, and there is time to show many shapes as they will be, not just carried along. */
export function liveOf(board: Board, act: Act, isResting = false): Live {
  const { drawing, selected, meter } = board;
  const changed = (elements: readonly DrawingElement[], was: readonly DrawingElement[]): Live => {
    const live = elements.filter((element, i) => element !== was[i]);
    return { ...idle, elements: live, hidden: new Set(live.map(({ id }) => id)) };
  };
  switch (act.kind) {
    case 'move': {
      const part = partFor(drawing.elements, selected);
      const load = loadOf(drawing.elements, selected);
      if (load) {
        const by: Point = [act.dx, act.dy];
        const frameId = load.entering(by);
        if (act.isCopy) return { ...idle, carried: { elements: copiesOf(drawing.elements, selected, meter), by }, guides: act.guides, frameId };
        const pulled = load.pulled.length ? movedElements(load.pulled, load.moved, act.dx, act.dy).filter(({ id }) => load.pulledIds.has(id)) : idle.elements;
        return { ...idle, elements: pulled, carried: { elements: load.elements, by }, hidden: load.hidden, guides: act.guides, frameId };
      }
      if (act.isCopy) {
        const copies = copiesOf(drawing.elements, selected, meter);
        const placed = copies.map(element => ({ ...element, x: element.x + act.dx, y: element.y + act.dy }));
        const elements = reframed([...part, ...placed], new Set(copies.map(({ id }) => id))).slice(part.length);
        const entered = elements.find((element, i) => element.frameId !== null && element.frameId !== copies[i].frameId);
        return { ...idle, elements, guides: act.guides, frameId: entered?.frameId ?? null };
      }
      const next = movedElements(part, selected, act.dx, act.dy);
      const entered = next.find((element, i) => element.frameId !== null && element.frameId !== part[i].frameId);
      return { ...changed(next, part), guides: act.guides, frameId: entered?.frameId ?? null };
    }
    case 'size': {
      const { box } = act.from;
      const layer = !isResting && selected.size >= MANY && layerFor(board, act.kind);
      if (layer && layer.count >= MANY && box.width && box.height) {
        const { elements, hidden } = layer;
        const scale = act.to.width / box.width;
        const by: Point = [act.to.x - box.x * scale, act.to.y - box.y * scale];
        return { ...idle, hidden, carried: { elements, by, scale }, guides: act.guides, note: sizeNote(act.to) };
      }
      const part = partFor(drawing.elements, selected);
      return { ...changed(resizedElements(part, selected, act.from.box, act.to, meter), part), guides: act.guides, note: sizeNote(act.to) };
    }
    case 'turn': {
      const layer = !isResting && selected.size >= MANY && layerFor(board, act.kind);
      if (layer && layer.count >= MANY) {
        const { elements, hidden } = layer;
        const by = rotated([0, 0], middleOf(act.from.box), act.by);
        return { ...idle, hidden, carried: { elements, by, angle: act.by }, note: turnNote(act) };
      }
      const part = partFor(drawing.elements, selected);
      return { ...changed(turnedElements(part, selected, act.by, middleOf(act.from.box), meter), part), note: turnNote(act) };
    }
    case 'point':
    case 'stretch': {
      const line = act.hasMoved ? onCurrent(board, act.line) : null;
      if (!line) return idle;
      const part = endsAnd(drawing.elements, line);
      return { ...changed(settled(part.map(element => (element.id === line.id ? line : element)), new Set([line.id]), meter, part), part), targetId: act.kind === 'point' ? act.targetId : null };
    }
    case 'label': {
      const part = slidAlong(board, act);
      return part ? { ...idle, elements: settled(part, new Set([act.text.id]), meter, part), hidden: new Set([act.text.id, act.arrowId]) } : idle;
    }
    case 'crop':
      return act.to === act.from ? idle : { ...idle, elements: [act.to], hidden: new Set([act.to.id]) };
    case 'marquee':
      if (act.way && isLoop(act.way)) return { ...idle, loop: act.way };
      return { ...idle, marquee: boxFrom(act.start, act.to), isTouching: act.to[0] < act.start[0] };
    case 'text':
      return isWidth(board, act) ? { ...idle, marquee: boxFrom(act.start, act.to) } : idle;
    case 'shape': {
      if (!act.shape) return idle;
      const [shape] = reframed([...drawing.elements.filter(({ type }) => type === 'frame' || type === 'magicframe'), act.shape], new Set([act.shape.id])).slice(-1);
      return { ...idle, elements: [shape], guides: act.guides, frameId: shape.frameId, note: sizeNote(boxOf(shape)) };
    }
    case 'line': {
      if (!act.line) return { ...idle, targetId: act.targetId };
      const part = endsAnd(drawing.elements, act.line);
      const [line] = settled([...part, act.line], new Set([act.line.id]), meter, part).slice(-1);
      return { ...idle, elements: [line], targetId: act.targetId };
    }
    case 'stroke':
      return { ...idle, elements: [act.shape], stroke: act.shape };
    case 'erase':
      return { ...idle, faded: act.ids };
    default:
      return idle;
  }
}

/** How small a shape may be dragged: its label still fits. One that is smaller already is not made larger by it. */
function leastOf({ drawing, meter }: Board, shape: DrawingElement) {
  const text = drawing.elements.find((element): element is TextElement => element.type === 'text' && element.containerId === shape.id && !element.isDeleted);
  const narrowest = text && Math.min(shape.width, leastWidth(shape, text, meter));
  if (!text || narrowest === undefined || narrowest <= 1) return undefined;
  return (width: number) => ({ width: narrowest, height: Math.min(shape.height, labeled({ ...shape, width: Math.max(width, narrowest), height: 1 }, text, meter).container.height) });
}

const isWidth = (board: Board, { start, to }: Extract<Act, { kind: 'text' }>) => Math.abs(to[0] - start[0]) * board.zoom >= LEAST_WIDTH;

/** Whether any of an element's edge is in a box: one that only lies within a large shape does not touch it. */
function touches(box: Box, element: DrawingElement): boolean {
  if (!overlaps(box, boundsOf(element))) return false;
  if (contains(box, boundsOf(element))) return true;
  const run = isLinear(element) ? runOf(element) : element.type === 'freedraw' ? element.points : null;
  const isRun = run !== null;
  const middle = centerOf(element);
  const edge = (run ? run.map(([x, y]): Point => [element.x + x, element.y + y]) : outlineOf(element)).map(point => rotated(point, middle, element.angle));
  return edge.some((point, i) => {
    const next = edge[i + 1] ?? (isRun ? undefined : edge[0]);
    return next !== undefined && crosses(box, point, next);
  });
}

function crosses({ x, y, width, height }: Box, [ax, ay]: Point, [bx, by]: Point): boolean {
  let [from, to] = [0, 1];
  for (const [start, by1, least, most] of [[ax, bx - ax, x, x + width], [ay, by - ay, y, y + height]]) {
    if (by1 === 0) {
      if (start < least || start > most) return false;
      continue;
    }
    const [a, b] = [(least - start) / by1, (most - start) / by1];
    from = Math.max(from, Math.min(a, b));
    to = Math.min(to, Math.max(a, b));
  }
  return from <= to;
}

const MOST_WAY = 600;

function longer(way: readonly Point[], point: Point, least: number): readonly Point[] {
  const [x, y] = way[way.length - 1];
  if (Math.hypot(point[0] - x, point[1] - y) < least) return way;
  return [...(way.length < MOST_WAY ? way : way.filter((_, i) => i % 2 === 0)), point];
}

/** Whether a way comes back to where it began with something inside, rather than going across as a box is drawn. */
function isLoop(way: readonly Point[]): boolean {
  const { width, height } = boxAround(way);
  const [first, last] = [way[0], way[way.length - 1]];
  if (Math.hypot(last[0] - first[0], last[1] - first[1]) > 0.5 * Math.hypot(width, height)) return false;
  const area = way.reduce((sum, [x, y], i) => { const [u, v] = way[(i + 1) % way.length]; return sum + x * v - u * y; }, 0) / 2;
  return Math.abs(area) > 0.2 * width * height;
}

/** Points all over an element, to tell how much of it is in a loop. */
function spots(element: DrawingElement): readonly Point[] {
  if (isLinear(element) || element.type === 'freedraw') {
    const points = isLinear(element) ? globalPoints(element) : element.points.map(([x, y]) => rotated([element.x + x, element.y + y], centerOf(element), element.angle));
    const every = Math.ceil(points.length / 24);
    return points.length > 2 ? points.filter((_, i) => i % every === 0) : [...points, middleOf(boxAround(points))];
  }
  const corners = turnedCorners(element);
  return [centerOf(element), ...corners.flatMap(([x, y], i) => { const [u, v] = corners[(i + 1) % 4]; return [[x, y], [(x + u) / 2, (y + v) / 2]] as Point[]; })];
}

/** What is gone around, most of it: nobody draws a loop with care. */
function circled(board: Board, way: readonly Point[]): string[] {
  const box = boxAround(way);
  return together(board, element => {
    if (!overlaps(box, boundsOf(element))) return false;
    const on = spots(element);
    return on.filter(spot => isInside(way, spot)).length * 2 > on.length;
  });
}

/** What a marquee takes: drawn to the right what is wholly inside it, to the left all that it touches. */
export function enclosed(board: Board, box: Box, isTouching = false): string[] {
  return together(board, element => (isTouching ? touches(box, element) : contains(box, boundsOf(element))));
}

/** What can be picked of what is meant, groups as a whole. */
function together(board: Board, isMeant: (element: DrawingElement) => boolean): string[] {
  const { elements } = board.drawing;
  const inside = elements.filter(element => !element.isDeleted && !element.locked && !(element.type === 'text' && element.containerId) && isMeant(element));
  const picked = new Set<string>();
  const groups = new Set<string>();
  for (const element of inside) {
    const group = groupOf(element, board.scope);
    if (group !== null && groups.has(group)) continue;
    if (group === null) picked.add(element.id);
    else for (const id of pickedWith(elements, element.id, board.scope)) picked.add(id);
    if (group !== null) groups.add(group);
  }
  return unlocked(elements, picked);
}

/** Its middle has a handle where its words go: pressed twice, those are meant. */
const wordsOn = ({ id }: DrawingElement): Outcome => ({ ops: [], selected: new Set([id]), editId: id });

export function finish(board: Board, act: Act, taps = 0): Outcome {
  const { drawing, selected, meter } = board;
  switch (act.kind) {
    case 'press': {
      const { elements } = drawing;
      if (act.hitId === null) {
        // A drag from the empty middle of a shape goes through it; a press alone means the shape.
        const around = taps === 2 ? undefined : shapesAround(board, act.start)[0];
        if (around) return finish(board, { ...act, hitId: around.id, wasSelected: pressed(elements, around.id, board.scope).every(id => selected.has(id)) }, taps);
        if (taps === 2) {
          const shape = labeledAt(board, act.start);
          return shape ? { ops: [], selected: new Set([shape.id]), editId: shape.id } : { ops: [], selected: none, scope: null, textAt: act.start };
        }
        // A press in the empty middle of what is selected keeps it: a second one may follow, for its words.
        return act.isMulti || (act.wasSelected && selected.size === 1) ? { ops: [] } : { ops: [], selected: none, scope: null };
      }
      const hit = elements.find(({ id }) => id === act.hitId);
      // Taken away by someone else while it was pressed.
      if (!hit) return { ops: [] };
      if (taps === 2 && !hit.locked) {
        // Into the group first, then into the words.
        const group = groupOf(hit, board.scope);
        if (group) return { ops: [], scope: group, selected: new Set(pressed(elements, hit.id, group)) };
        if (hit.type === 'image') return { ops: [], selected: new Set([hit.id]), cropId: hit.id };
        return hasWords(hit) || isFrame(hit) ? { ops: [], selected: new Set([hit.id]), editId: hit.id } : { ops: [] };
      }
      if (act.isDeep && !act.isMulti) return { ops: [], selected: new Set([hit.id]), scope: hit.groupIds[0] ?? null };
      const isInScope = board.scope !== null && hit.groupIds.includes(board.scope);
      const picked = pressed(elements, hit.id, isInScope ? board.scope : null);
      // Words of what is selected already are pressed to be changed.
      if (!act.isMulti && act.wasSelected && !hit.locked && selected.size === 1 && isOnWords(elements, hit.id, act.start)) return { ops: [], editId: hit.id };
      if (!act.isMulti) return { ops: [], selected: new Set(picked), ...(isInScope ? {} : { scope: null }) };
      // What is locked is picked alone, to unlock it, and never goes along with others.
      if (hit.locked) return { ops: [] };
      const next = new Set(unlocked(elements, selected));
      for (const id of unlocked(elements, picked)) if (act.wasSelected) next.delete(id);
      else next.add(id);
      return { ops: [], selected: next };
    }
    case 'move': {
      if (!act.isCopy) return { ops: moveOps(drawing, selected, act.dx, act.dy) };
      const copies = copied(drawing.elements, selected, act.dx, act.dy);
      return { ops: addCopiesOps(drawing, copies, meter), selected: new Set(copies.filter(element => !(element.type === 'text' && element.containerId)).map(({ id }) => id)) };
    }
    case 'grow': {
      const grown = growOps(drawing, act.fromId, act.side, board.style, meter);
      return grown ? { ops: grown.ops, selected: new Set([grown.madeId]), editId: grown.madeId } : { ops: [] };
    }
    case 'marquee':
      if (act.way && isLoop(act.way)) return { ops: [], selected: new Set([...act.kept, ...circled(board, act.way)]) };
      return { ops: [], selected: new Set([...act.kept, ...enclosed(board, boxFrom(act.start, act.to), act.to[0] < act.start[0])]) };
    case 'size':
      return { ops: resizeOps(drawing, selected, act.from.box, act.to, meter) };
    case 'turn':
      return { ops: act.by ? turnOps(drawing, selected, act.by, middleOf(act.from.box), meter) : [] };
    case 'crop': {
      const now = drawing.elements.find(({ id }) => id === act.to.id);
      if (act.to === act.from || !isImage(now) || now.locked) return { ops: [] };
      const { x, y, width, height, crop } = act.to;
      return { ops: replaceOps(drawing, { ...now, x, y, width, height, crop }, meter) };
    }
    case 'point': {
      if (act.isPick && !act.hasMoved) {
        const { points = [] } = board;
        return { ops: [], points: points.includes(act.index) ? points.filter(i => i !== act.index) : [...points, act.index] };
      }
      const now = drawing.elements.find(({ id }) => id === act.line.id);
      if (!now || !isLinear(now) || now.points.length !== act.count) return { ops: [] };
      const isPressedTwice = !act.hasMoved && taps === 2;
      const isNew = drawing.elements.some(element => element.id === act.line.id && isLinear(element) && isLinear(act.line) && element.points.length < act.line.points.length);
      if (isPressedTwice && isNew && canHoldText(act.line)) return wordsOn(act.line);
      const isWanted = isPressedTwice && !isNew;
      const line = act.hasMoved || isWanted ? onCurrent(board, act.line) : null;
      // Several keep how they stand to each other.
      const dropped = line && (isWanted || (act.along?.length ?? 1) < 2) ? pointDropped(line, act.index, reach(board, HIT), isWanted) : null;
      return { ops: line ? replaceOps(drawing, dropped ?? line, meter) : [], ...(act.hasMoved && act.along ? { points: act.along } : {}) };
    }
    case 'label': {
      const text = slidAlong(board, act)?.[1];
      return { ops: text ? replaceOps(drawing, text, meter) : [], selected: new Set([act.arrowId]) };
    }
    case 'stretch': {
      if (!act.hasMoved && taps === 2 && canHoldText(act.line)) return wordsOn(act.line);
      const line = act.hasMoved ? onCurrent(board, act.line) : null;
      return { ops: line ? replaceOps(drawing, line, meter) : [] };
    }
    case 'shape': {
      let { shape } = act;
      if (!shape) {
        // A tap with a shape tool gives one of a usual size, so nobody has to know to drag.
        const [width, height] = act.type === 'stickynote' ? [NOTE_SIZE * 0.72, NOTE_SIZE * 0.72] : act.type === 'frame' ? [480, 320] : [160, 100];
        shape = newShape(act.type, { x: act.start[0] - width / 2, y: act.start[1] - height / 2, width, height }, board.style);
      }
      return { ops: addOps(drawing, [shape], meter), selected: new Set([shape.id]), isToolDone: true, ...(shape.type === 'stickynote' ? { editId: shape.id } : {}) };
    }
    case 'line':
      // Drawn out and back again: nothing was meant.
      if (act.line && Math.max(act.line.width, act.line.height) <= reach(board, DRAG)) return { ops: [] };
      return act.line ? { ops: addOps(drawing, [act.line], meter), selected: new Set([act.line.id]), isToolDone: true } : { ops: [], pathFrom: act.start };
    case 'stroke': {
      const { shape } = act;
      // A stroke of one point is thrown away by other apps that open the file.
      const dot = act.points.length === 1 && shape.type === 'freedraw' ? { ...shape, points: [[0, 0], [DOT, DOT]], pressures: [...act.pressures, ...act.pressures], width: DOT, height: DOT } as DrawingElement : shape;
      return { ops: addOps(drawing, [dot], meter) };
    }
    case 'erase':
      return { ops: act.ids.size ? deleteOps(drawing, act.ids) : [], selected: new Set([...selected].filter(id => !act.ids.has(id))) };
    case 'text': {
      if (isWidth(board, act)) return { ops: [], isToolDone: true, textAt: [Math.min(act.start[0], act.to[0]), act.start[1]], textWidth: Math.abs(act.to[0] - act.start[0]) };
      const hit = elementAt(drawing.elements, act.start, reach(board, HIT)) ?? shapesAround(board, act.start).find(({ id }) => selected.has(id)) ?? labeledAt(board, act.start);
      return { ops: [], isToolDone: true, ...(hit && hasWords(hit) ? { editId: hit.id, selected: new Set([hit.id]) } : { textAt: act.start }) };
    }
    default:
      return { ops: [] };
  }
}

/** Whether it is only pressed so far, which nothing comes of when it is taken away. */
export const isPress = (act: Act): boolean => act.kind === 'press' || (act.kind === 'point' && !act.hasMoved);

/** The selection a press makes at once, so that a drag right after moves what was pressed. */
export function pressedSelection(board: Board, act: Act): ReadonlySet<string> | null {
  if (act.kind !== 'press' || act.wasSelected || act.isDeep) return null;
  const pressedId = act.hitId ?? act.insideId;
  if (pressedId === undefined || board.drawing.elements.find(({ id }) => id === pressedId)?.locked) return null;
  const picked = pressed(board.drawing.elements, pressedId, board.scope);
  return new Set(act.isMulti ? unlocked(board.drawing.elements, [...board.selected, ...picked]) : picked);
}
