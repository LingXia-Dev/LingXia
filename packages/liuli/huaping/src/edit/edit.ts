import { inkOn } from '../draw/color.ts';
import { attached, bindTo, globalPoints, isRouted, pointAt, segmentsAt, withRun } from '../geometry/binding.ts';
import { type Box, boundsOf, boxOf, centerOf, contains, distance, isClosedLine, isElbow, isLinear, middleOf, placedPoints, rotated, sliceOf, union } from '../geometry/box.ts';
import { type TextMeter, labelPlace, labeled, laidOut, leastWidth, roughMeter } from '../geometry/text.ts';
import { type FontRole, INK, NOTE_MIN_SIZE, ROLE_FONTS, canHoldText } from '../schema/defaults.ts';
import { holdersOf, narrowed, nearIn } from '../schema/near.ts';
import { applyOps, type DrawingOp, type PlainShape, bumped, isPlainShape, isSameValue, opsBetween } from '../schema/ops.ts';
import type { ArrowElement, Binding, Drawing, DrawingElement, Point, TextElement } from '../schema/types.ts';
import { DEFAULT_STYLE, type Style, newId, newSeed, newShape, newText, roundnessFor, styleProblem } from './create.ts';

const isFrame = (element: DrawingElement) => element.type === 'frame' || element.type === 'magicframe';

/** The elements with everything that goes where they go: labels, and what stands in their frames. */
export function withParts(elements: readonly DrawingElement[], ids: Iterable<string>): Set<string> {
  const all = new Set(ids);
  for (const element of elements) if (element.frameId && !element.isDeleted && all.has(element.frameId)) all.add(element.id);
  for (const element of elements) if (element.type === 'text' && !element.isDeleted && element.containerId && all.has(element.containerId)) all.add(element.id);
  return all;
}

/** The outermost group an element is in, within `scope` when that is an open group of its own. */
export function groupOf(element: DrawingElement, scope: string | null = null): string | null {
  const { groupIds } = element;
  const open = scope === null ? -1 : groupIds.indexOf(scope);
  const at = open < 0 ? groupIds.length : open;
  return at > 0 ? groupIds[at - 1] : null;
}

/** What picking an element picks: its label's shape, and all of its group. */
export function pickedWith(elements: readonly DrawingElement[], id: string, scope: string | null = null): string[] {
  const near = nearIn({ elements });
  const element = near.find(id);
  if (!element) return [];
  const picked = element.type === 'text' && element.containerId ? (near.find(element.containerId) ?? element) : element;
  const group = groupOf(picked, scope);
  if (!group) return [picked.id];
  return near.inGroup(group).filter(item => !(item.type === 'text' && item.containerId)).map(item => item.id);
}

/**
 * Brings what hangs on changed elements in line with them: labels are wrapped and placed, and arrows
 * follow the shapes they are attached to. `was` is how the elements stood before: a right-angled arrow is
 * routed anew only when its shapes moved, so corners put by hand outlive a change of color. Arrows that are `rigid`
 * turned together with their shapes and meet them as before.
 */
export function settled(elements: readonly DrawingElement[], changed: ReadonlySet<string>, meter: TextMeter, was: readonly DrawingElement[], rigid?: ReadonlySet<string>): DrawingElement[] {
  const old = new Map(was.map(element => [element.id, element]));
  const before: ReadonlyMap<string, DrawingElement> = new Map(elements.map(element => [element.id, element]));
  const byId = new Map(before);
  const labels = new Map<string, TextElement>();
  for (const element of elements) if (element.type === 'text' && element.containerId && !element.isDeleted) labels.set(element.containerId, element);
  const label = (container: DrawingElement) => {
    const text = labels.get(container.id);
    if (!text || !(changed.has(container.id) || changed.has(text.id))) return;
    const next = labeled(container, text, meter);
    byId.set(container.id, next.container);
    byId.set(text.id, next.text);
  };
  for (const element of elements) if (!isLinear(element) && !element.isDeleted) label(element);
  for (const element of elements) {
    if (element.type !== 'arrow' || element.isDeleted) continue;
    const ends = [element.startBinding?.elementId, element.endBinding?.elementId];
    const isPulled = changed.has(element.id) || ends.some(id => id !== undefined && (changed.has(id) || byId.get(id) !== before.get(id)));
    const previous = old.get(element.id);
    const sameEnds = previous?.type !== 'arrow' || (previous.startBinding?.elementId === ends[0] && previous.endBinding?.elementId === ends[1]);
    const keepsRun = isElbow(element) && sameEnds && isRouted(element) && ends.every(id => id === undefined || isPlacedAlike(old.get(id), byId.get(id)));
    const next = isPulled && !keepsRun && !rigid?.has(element.id) ? attached(byId.get(element.id) as ArrowElement, byId) : element;
    byId.set(element.id, next);
    const text = labels.get(element.id);
    if (!text) continue;
    if (changed.has(element.id) || changed.has(text.id)) label(next);
    else if (next !== element) byId.set(text.id, { ...text, ...labelPlace(next, text) });
  }
  for (const element of elements) if (element.type === 'line' && !element.isDeleted) label(element);
  return elements.map(element => byId.get(element.id) ?? element);
}

const isPlacedAlike = (a: DrawingElement | undefined, b: DrawingElement | undefined) =>
  a !== undefined && b !== undefined && a.x === b.x && a.y === b.y && a.width === b.width && a.height === b.height && a.angle === b.angle;

/** `ids` changed by `change`, with labels and arrows brought along. */
function edited(whole: Drawing, wanted: Iterable<string>, change: (element: DrawingElement) => DrawingElement, meter: TextMeter): DrawingOp[] {
  const ids = new Set(wanted);
  const drawing = narrowed(whole, ids);
  const elements = drawing.elements.map(element => (ids.has(element.id) && !element.isDeleted ? change(element) : element));
  return opsBetween(drawing, settled(elements, ids, meter, drawing.elements));
}

/** An arrow lets go of its shapes only when it is taken away from all of them; along with one of them, or with its frame, it stays on both. */
function loosened(element: DrawingElement, moved: { has(id: string): boolean }): DrawingElement {
  if (element.type !== 'arrow') return element;
  const holders = holdersOf(element);
  if (!holders.length || holders.some(id => moved.has(id)) || (element.frameId !== null && moved.has(element.frameId))) return element;
  return { ...element, startBinding: null, endBinding: null };
}

/** Whether what is picked is one arrow that is on a shape: to move it is to take it off, which has to be meant. */
export function isHeld(picked: readonly DrawingElement[]): 'loosely' | 'firmly' | null {
  const [only] = picked.length === 1 ? picked : [];
  return only?.type !== 'arrow' || !holdersOf(only).length ? null : isElbow(only) ? 'firmly' : 'loosely';
}

/** New elements that name the arrows and labels on them. The drawing keeps those names for all others itself. */
function relinked(elements: readonly DrawingElement[], isNew: (id: string) => boolean): readonly DrawingElement[] {
  const links = new Map<string, { id: string; type: 'arrow' | 'text' }[]>();
  for (const element of elements) {
    if (element.isDeleted) continue;
    for (const to of holdersOf(element)) {
      if (!isNew(to)) continue;
      const list = links.get(to) ?? [];
      if (!list.some(({ id }) => id === element.id)) list.push({ id: element.id, type: element.type === 'arrow' ? 'arrow' : 'text' });
      links.set(to, list);
    }
  }
  return elements.map(element => (isNew(element.id) ? { ...element, boundElements: links.get(element.id) ?? [] } : element));
}

/** The frame an element stands in, by where its middle is. */
export function reframed(elements: readonly DrawingElement[], ids: ReadonlySet<string>): DrawingElement[] {
  const frames = elements.filter(element => isFrame(element) && !element.isDeleted && !ids.has(element.id));
  if (!frames.length && elements.every(({ id, frameId }) => frameId === null || !ids.has(id))) return [...elements];
  const byId = new Map(elements.map(element => [element.id, element]));
  const frameFor = (element: DrawingElement): string | null => {
    if (element.frameId && ids.has(element.frameId)) return element.frameId;
    const [x, y] = middleOf(boundsOf(element));
    const frame = [...frames].reverse().find(item => contains(boundsOf(item), { x, y, width: 0, height: 0 }));
    return frame?.id ?? null;
  };
  return elements.map(element => {
    if (!ids.has(element.id) || isFrame(element) || element.isDeleted) return element;
    const container = element.type === 'text' && element.containerId ? byId.get(element.containerId) : undefined;
    const frameId = frameFor(container ?? element);
    return frameId === element.frameId ? element : { ...element, frameId };
  });
}

/**
 * Frames that changed size hold what they now stand around: what is no longer in one leaves it, and what one
 * newly covers whole goes in. Anything else resized is in the frame its middle is in. The rest is left as it is.
 */
function reheld(was: readonly DrawingElement[], elements: readonly DrawingElement[], ids: ReadonlySet<string>): DrawingElement[] {
  const frames = elements.filter(element => isFrame(element) && !element.isDeleted).reverse();
  if (!frames.length) return [...elements];
  const old = new Map(was.map(element => [element.id, element]));
  const boxesWere = new Map(frames.filter(({ id }) => ids.has(id)).map(({ id }) => [id, boundsOf(old.get(id)!)]));
  /** Undefined for what has nothing to do with the change. */
  const frameFor = (element: DrawingElement): string | null | undefined => {
    if (!ids.has(element.id) && !boxesWere.size) return undefined;
    const box = boundsOf(element);
    if (!ids.has(element.id) && !boxesWere.has(element.frameId ?? '')) {
      const isCovered = (frame: DrawingElement) => boxesWere.has(frame.id) && contains(boundsOf(frame), box) && !contains(boxesWere.get(frame.id)!, box);
      return element.frameId ? undefined : frames.find(isCovered)?.id;
    }
    const own = frames.find(({ id }) => id === element.frameId);
    const [x, y] = middleOf(box);
    const isIn = (frame: DrawingElement) => contains(boundsOf(frame), { x, y, width: 0, height: 0 });
    return own && isIn(own) ? own.id : (frames.find(isIn)?.id ?? null);
  };
  const isLabel = (element: DrawingElement) => element.type === 'text' && element.containerId !== null;
  const held = new Map(elements.filter(element => !element.isDeleted && !isFrame(element) && !isLabel(element)).map(element => [element.id, frameFor(element)]));
  return elements.map(element => {
    const frameId = held.get(isLabel(element) ? (element as TextElement).containerId! : element.id);
    return frameId === undefined || frameId === element.frameId || element.isDeleted ? element : { ...element, frameId };
  });
}

/** Each element moved by its own way in `shifts`, labels and what stands in frames being in there too, with arrows brought along. */
function shiftedElements(elements: readonly DrawingElement[], shifts: ReadonlyMap<string, Point>): DrawingElement[] {
  const shifted = elements.map((element): DrawingElement => {
    const by = element.isDeleted ? undefined : shifts.get(element.id);
    return by ? { ...loosened(element, shifts), x: element.x + by[0], y: element.y + by[1] } : element;
  });
  const byId = new Map(shifted.map(element => [element.id, element]));
  const pulled = new Set<string>();
  for (const element of shifted) {
    if (element.type !== 'arrow' || element.isDeleted) continue;
    const ends = holdersOf(element).map(id => shifts.get(id));
    const own = shifts.get(element.id);
    // Only an arrow whose ends went different ways changes shape; the rest are carried whole.
    if ((!own && !ends.some(Boolean)) || ends.every(by => by && own && by[0] === own[0] && by[1] === own[1])) continue;
    const [by, other] = ends;
    // One with both ends on what moves is carried by it, or its bends would stay behind.
    const isCarried = !own && by && other && by[0] === other[0] && by[1] === other[1];
    byId.set(element.id, isCarried ? { ...element, x: element.x + by[0], y: element.y + by[1] } : attached(element, byId));
    pulled.add(element.id);
  }
  return shifted.map(element => {
    if (element.type !== 'text' || !element.containerId || !pulled.has(element.containerId)) return byId.get(element.id) ?? element;
    return { ...element, ...labelPlace(byId.get(element.containerId)!, element) };
  });
}

/** Of elements that move together, the arrows that change shape because an end of theirs stays, or that stay with an end that goes; with their labels. */
export function pulledBy(elements: readonly DrawingElement[], moved: ReadonlySet<string>): Set<string> {
  const pulled = new Set<string>();
  for (const element of elements) {
    if (element.type !== 'arrow' || element.isDeleted) continue;
    const ends = holdersOf(loosened(element, moved) as ArrowElement);
    if (moved.has(element.id) ? !ends.every(id => moved.has(id)) : ends.some(id => moved.has(id))) pulled.add(element.id);
  }
  for (const element of elements) if (element.type === 'text' && element.containerId && pulled.has(element.containerId)) pulled.add(element.id);
  return pulled;
}

/** Elements moved by `dx`, `dy`, as they are drawn while a drag is under way. */
export function movedElements(elements: readonly DrawingElement[], ids: Iterable<string>, dx: number, dy: number): DrawingElement[] {
  const moved = withParts(elements, ids);
  return reframed(shiftedElements(elements, new Map([...moved].map(id => [id, [dx, dy]]))), moved);
}

/** What steps of the arrow keys move: arrows on a shape that stays are left to it. */
export function steppedOnly({ elements }: Drawing, ids: Iterable<string>): string[] {
  const moved = withParts(elements, ids);
  const stays = new Set(elements.filter(element => element.type === 'arrow' && !(element.frameId !== null && moved.has(element.frameId)) && holdersOf(element).some(id => !moved.has(id))).map(({ id }) => id));
  return [...ids].filter(id => !stays.has(id));
}

export function moveOps(drawing: Drawing, ids: Iterable<string>, dx: number, dy: number): DrawingOp[] {
  if (!dx && !dy) return [];
  const all = [...ids];
  const near = narrowed(drawing, all);
  return opsBetween(near, movedElements(near.elements, all, dx, dy));
}

const LEAST = 1;
/** Full precision would more than double what a long stroke takes in the file and on the way to it. */
const rounded = (value: number) => Math.round(value * 100) / 100;

/** One element scaled about the group's box; what is turned keeps its angle and scales by its own size. */
function scaled(element: DrawingElement, from: Box, to: Box, isAlone: boolean, narrowest = LEAST): DrawingElement {
  const [sx, sy] = [from.width ? to.width / from.width : 1, from.height ? to.height / from.height : 1];
  const box = boxOf(element);
  const [cx, cy] = middleOf(box);
  const center: Point = isAlone ? middleOf(to) : [to.x + (cx - from.x) * sx, to.y + (cy - from.y) * sy];
  const isNote = element.type === 'stickynote';
  const least = isNote ? NOTE_MIN_SIZE : LEAST;
  // A line that lies flat has no height to scale.
  const width = box.width ? Math.max(least, narrowest, isAlone ? Math.abs(to.width) : box.width * Math.abs(sx)) : 0;
  const height = box.height ? Math.max(least, isAlone ? Math.abs(to.height) : box.height * Math.abs(sy)) : 0;
  const place = { x: center[0] - width / 2, y: center[1] - height / 2, width, height };
  if (isLinear(element) || element.type === 'freedraw') {
    const points = element.points.map(([x, y]): Point => [
      rounded(place.x + (element.x + x - box.x) * (box.width ? width / box.width : 1)),
      rounded(place.y + (element.y + y - box.y) * (box.height ? height / box.height : 1)),
    ]);
    const placed = placedPoints(points);
    const run = placed.points.map(([x, y]): Point => [rounded(x), rounded(y)]);
    const fixed = element.type === 'arrow' ? element.fixedSegments : undefined;
    return { ...element, ...placed, points: run, ...(fixed ? { fixedSegments: segmentsAt(run, fixed.map(({ index }) => index)) } : {}) } as DrawingElement;
  }
  if (element.type === 'text') {
    if (element.containerId) return element;
    if (sx !== sy && isAlone && Math.abs(sy - 1) < 1e-6) return { ...element, ...place, autoResize: false };
    const size = element.fontSize * Math.abs(sy);
    return { ...element, ...place, fontSize: Math.max(4, isAlone ? Math.round(size * 10) / 10 : size) };
  }
  if (isNote) return { ...element, ...place, baseHeight: height };
  return { ...element, ...place } as DrawingElement;
}

/** Elements scaled so that `from`, the box around them, becomes `to`. A single one is given in its own turned box. */
export function resizedElements(elements: readonly DrawingElement[], ids: ReadonlySet<string>, from: Box, to: Box, meter: TextMeter): DrawingElement[] {
  const all = new Set(ids);
  for (const element of elements) if (element.type === 'text' && element.containerId && ids.has(element.containerId)) all.add(element.id);
  const isAlone = ids.size === 1;
  const uniform = !isAlone && Math.abs(from.width * to.height - from.height * to.width) < 1e-6;
  const labels = new Map(elements.flatMap(element => (element.type === 'text' && element.containerId && !element.isDeleted ? [[element.containerId, element] as const] : [])));
  // One that is narrower already is left to be.
  const narrowest = (element: DrawingElement) => {
    const text = labels.get(element.id);
    return text && Math.min(element.width, leastWidth(element, text, meter));
  };
  const next = elements.map(element => {
    if (!all.has(element.id) || element.isDeleted) return element;
    const result = scaled(loosened(element, all), from, to, isAlone, narrowest(element));
    // Uniform scaling keeps line breaks and the measured box, even with a different meter.
    return result.type === 'text' && !result.containerId && !uniform ? laidOut(result, meter) : result;
  });
  return reheld(elements, settled(next, all, meter, elements), ids);
}

export function resizeOps(drawing: Drawing, ids: Iterable<string>, from: Box, to: Box, meter: TextMeter = roughMeter): DrawingOp[] {
  const all = new Set(ids);
  // A frame of another size may take in anything.
  const near = drawing.elements.some(element => all.has(element.id) && isFrame(element)) ? drawing : narrowed(drawing, all);
  return opsBetween(near, resizedElements(near.elements, all, from, to, meter));
}

export function turnedElements(elements: readonly DrawingElement[], ids: Iterable<string>, by: number, about: Point, meter: TextMeter): DrawingElement[] {
  const all = withParts(elements, ids);
  // A frame stays upright and where it is, and so does what is in it.
  const upright = new Set(elements.filter(element => all.has(element.id) && isFrame(element)).map(({ id }) => id));
  const turning = new Set(elements.filter(element => all.has(element.id) && !upright.has(element.id) && !upright.has(element.frameId ?? '')).map(({ id }) => id));
  const rigid = new Set<string>();
  const next = elements.map(element => {
    if (!turning.has(element.id) || element.isDeleted) return element;
    const loose = loosened(element, turning);
    if (loose.type === 'arrow' && isElbow(loose)) return loose;
    if (loose.type === 'arrow' && holdersOf(loose).every(id => turning.has(id))) rigid.add(loose.id);
    const [cx, cy] = centerOf(loose);
    const [x, y] = rotated([cx, cy], about, by);
    const turn = Math.PI * 2;
    return { ...loose, x: loose.x + x - cx, y: loose.y + y - cy, angle: (((loose.angle + by) % turn) + turn) % turn };
  });
  return reframed(settled(next, turning, meter, elements, rigid), turning);
}

export function turnOps(drawing: Drawing, ids: Iterable<string>, by: number, about: Point, meter: TextMeter = roughMeter): DrawingOp[] {
  const all = [...ids];
  const near = narrowed(drawing, all);
  return opsBetween(near, turnedElements(near.elements, all, by, about, meter));
}

const mirroredShare = (share: number) => (Math.abs(share - 0.5) < 1e-3 ? share : 1 - share);
const mirroredBinding = (binding: Binding | null, axis: 'x' | 'y'): Binding | null =>
  binding && { ...binding, fixedPoint: axis === 'x' ? [mirroredShare(binding.fixedPoint[0]), binding.fixedPoint[1]] : [binding.fixedPoint[0], mirroredShare(binding.fixedPoint[1])] };

/** One element mirrored about the line where `axis` is `at`, together with `all`. */
function mirrored(element: DrawingElement, axis: 'x' | 'y', at: number, all: ReadonlySet<string>): DrawingElement {
  const turn = Math.PI * 2;
  const angle = element.angle ? (turn - (element.angle % turn)) % turn : 0;
  if (isLinear(element) || element.type === 'freedraw') {
    const points = element.points.map(([x, y]): Point => (axis === 'x' ? [x && -x, y] : [x, y && -y]));
    const next = { ...element, [axis]: 2 * at - element[axis], angle, points } as DrawingElement;
    if (next.type !== 'arrow') return next;
    // An end on a shape that stays keeps its side of it.
    const along = (binding: Binding | null) => (binding && all.has(binding.elementId) ? mirroredBinding(binding, axis) : binding);
    return {
      ...next, startBinding: along(next.startBinding), endBinding: along(next.endBinding),
      ...(next.fixedSegments ? { fixedSegments: segmentsAt(points, next.fixedSegments.map(({ index }) => index)) } : {}),
    };
  }
  const next = { ...element, [axis]: 2 * at - element[axis] - element[axis === 'x' ? 'width' : 'height'], angle } as DrawingElement;
  if (next.type === 'image') return { ...next, scale: axis === 'x' ? [-next.scale[0], next.scale[1]] : [next.scale[0], -next.scale[1]] };
  if (next.type === 'ellipse' && next.arc) {
    const { start, sweep } = next.arc;
    // Mirrored, the slice begins where it ended.
    const from = (axis === 'x' ? Math.PI : 0) - start - sweep;
    return { ...next, arc: { start: ((from % turn) + turn) % turn, sweep } };
  }
  return next;
}

const isBound = (element: DrawingElement) => element.type === 'arrow' && (element.startBinding !== null || element.endBinding !== null);

/** Elements mirrored about the middle of the box around them: `x` swaps left and right, `y` top and bottom. Words stay readable. */
export function flipOps(whole: Drawing, ids: Iterable<string>, axis: 'x' | 'y', meter: TextMeter = roughMeter): DrawingOp[] {
  const wanted = [...ids];
  const drawing = narrowed(whole, wanted);
  const { elements } = drawing;
  const all = withParts(elements, wanted);
  const picked = elements.filter(element => all.has(element.id) && !element.isDeleted && !(element.type === 'text' && element.containerId));
  if (!picked.length) return [];
  // Arrows alone stay on their shapes, so what turns around is their heads.
  if (picked.every(isBound)) return edited(drawing, picked.map(({ id }) => id), element => (element.type === 'arrow' ? { ...element, startArrowhead: element.endArrowhead, endArrowhead: element.startArrowhead } : element), meter);
  const at = middleOf(union(picked.map(boundsOf))!)[axis === 'x' ? 0 : 1];
  const wedges = new Set(picked.filter(sliceOf).map(({ id }) => id));
  const next = elements.map(element => {
    if (element.isDeleted) return element;
    if (all.has(element.id)) return mirrored(loosened(element, all), axis, at, all);
    if (element.type !== 'arrow') return element;
    // An arrow left behind keeps its side of a shape, but a slice takes its edge along.
    const follows = (binding: Binding | null) => (binding && wedges.has(binding.elementId) ? mirroredBinding(binding, axis) : binding);
    return { ...element, startBinding: follows(element.startBinding), endBinding: follows(element.endBinding) };
  });
  return opsBetween(drawing, reframed(settled(next, all, meter, elements), all));
}

/** How `style` changes elements and their labels. */
export interface ElementLook extends Partial<Omit<Style, 'textColor'>> {
  /** Null makes a label follow the outline again. Standalone text needs a color. */
  readonly textColor?: string | null;
  /** Null takes the link away. */
  readonly link?: string | null;
  /** Where the words of a shape stand in it. */
  readonly verticalAlign?: 'top' | 'middle' | 'bottom';
}

const LOOK_FIELDS: ReadonlySet<string> = new Set([...Object.keys(DEFAULT_STYLE), 'link', 'verticalAlign']);
/** What moves nothing, so that nothing is laid out for it. */
const PAINT: ReadonlySet<string> = new Set(['strokeColor', 'textColor', 'backgroundColor', 'fillStyle', 'strokeStyle', 'roughness', 'opacity', 'link']);
/** What the color of words nobody chose one for goes by. */
const INKED: ReadonlySet<string> = new Set(['strokeColor', 'backgroundColor', 'fillStyle']);
const hasCorners = (element: DrawingElement) => ['rectangle', 'diamond', 'line', 'image'].includes(element.type) || (element.type === 'arrow' && !element.elbowed);

/** Fields set on elements where they apply; font fields also reach the labels of shapes. A field that is none of them throws. */
export function styleOps(whole: Drawing, wanted: Iterable<string>, set: ElementLook, meter: TextMeter = roughMeter): DrawingOp[] {
  const wrong = Object.keys(set).find(key => !LOOK_FIELDS.has(key));
  if (wrong) throw new TypeError(`styleOps cannot set "${wrong}". It sets: ${[...LOOK_FIELDS].join(', ')}.`);
  for (const [key, value] of Object.entries(set)) {
    const problem = value === undefined || key === 'link' || (key === 'textColor' && value === null) ? null : styleProblem(key, value);
    if (problem) throw new TypeError(`styleOps: ${problem}`);
  }
  const ids = new Set(wanted);
  const drawing = narrowed(whole, ids);
  const all = new Set(drawing.elements.filter(element => ids.has(element.id) || (element.type === 'text' && element.containerId !== null && ids.has(element.containerId))).map(({ id }) => id));
  const change = (element: DrawingElement): DrawingElement => {
    const isLabel = element.type === 'text' && element.containerId !== null && ids.has(element.containerId);
    const next: Record<string, unknown> = { ...element };
    for (const [key, value] of Object.entries(set)) {
      if (key === 'rounded' || key === 'textColor' || value === undefined) continue;
      const isText = key === 'fontSize' || key === 'fontFamily' || key === 'textAlign';
      const isLineOnly = key === 'startArrowhead' || key === 'endArrowhead' || key === 'elbowed';
      if (key === 'verticalAlign' ? !isLabel && !(element.type === 'text' && element.containerId) : isText ? element.type !== 'text' : isLineOnly ? element.type !== 'arrow' : isLabel && key !== 'opacity') continue;
      if (key === 'fontSize' && element.type === 'text' && element.baseFontSize) next.baseFontSize = value;
      next[key] = key === 'fontFamily' ? ROLE_FONTS[value as FontRole] : value;
    }
    if (element.type === 'text') {
      if (typeof set.textColor === 'string') next.strokeColor = set.textColor;
      else if (isLabel || set.textColor === null) {
        const on = drawing.elements.find(({ id }) => id === element.containerId);
        if (on && (set.textColor === null || element.strokeColor === inkOn(on))) {
          const paint = isLabel ? Object.fromEntries(Object.entries(set).filter(([key, value]) => INKED.has(key) && value !== undefined)) : {};
          next.strokeColor = inkOn({ ...on, ...paint });
        }
      }
    }
    const styled = next as unknown as DrawingElement;
    const { rounded } = set;
    // Last, as an arrow gets corners only once it leaves right angles.
    const cornered = (made: DrawingElement): DrawingElement => (rounded !== undefined && !isLabel && hasCorners(made) ? { ...made, roundness: roundnessFor(made.type, rounded) } : made);
    if (styled.type === 'text' && !styled.containerId && !isSameValue(styled, element)) return laidOut(styled, meter);
    // Leaving right angles starts over as a straight arrow; the old corners mean nothing to it.
    if (styled.type === 'arrow' && element.type === 'arrow' && styled.elbowed !== element.elbowed) {
      const run = globalPoints(element);
      return cornered({ ...withRun(styled, [run[0], run[run.length - 1]]), roundness: styled.elbowed ? null : { type: 2 }, ...(styled.fixedSegments ? { fixedSegments: null, startIsSpecial: null, endIsSpecial: null } : {}) });
    }
    return cornered(styled);
  };
  if (Object.keys(set).every(key => PAINT.has(key))) return opsBetween(drawing, drawing.elements.map(element => (all.has(element.id) && !element.isDeleted ? change(element) : element)));
  return edited(drawing, all, change, meter);
}

const LEAST_WORDS = 4;
const MOST_WORDS = 400;

/** Makes the words of elements a step larger, or smaller, each from its own size. A step back gives the size it was. */
export function wordSizeOps(whole: Drawing, wanted: Iterable<string>, isLarger: boolean, meter: TextMeter = roughMeter): DrawingOp[] {
  const ids = new Set(wanted);
  const bySize = new Map<number, string[]>();
  for (const element of whole.elements) {
    if (element.type !== 'text' || element.isDeleted || element.locked || !(ids.has(element.id) || (element.containerId !== null && ids.has(element.containerId)))) continue;
    const size = element.baseFontSize ?? element.fontSize;
    bySize.set(size, [...(bySize.get(size) ?? []), element.id]);
  }
  const stepOf = (size: number) => {
    const next = isLarger ? size * 1.1 : size / 1.1;
    const even = Math.round(next * 100) / 100;
    return Math.abs(even - next) < 1e-6 ? even : next;
  };
  // At either end all stay, and so keep their sizes to each other.
  if ([...bySize.keys()].some(size => stepOf(size) < LEAST_WORDS || stepOf(size) > MOST_WORDS)) return [];
  let drawing = whole;
  return [...bySize].flatMap(([size, texts]) => {
    const ops = styleOps(drawing, texts, { fontSize: stepOf(size) }, meter);
    ({ drawing } = applyOps(drawing, ops));
    return ops;
  });
}

export function lockOps(whole: Drawing, ids: Iterable<string>, isLocked: boolean): DrawingOp[] {
  const wanted = [...ids];
  const drawing = narrowed(whole, wanted);
  const all = withParts(drawing.elements, wanted);
  return opsBetween(drawing, drawing.elements.map(element => (all.has(element.id) && !element.isDeleted ? { ...element, locked: isLocked } : element)));
}

/** Words for a shape or an arrow that has none. */
const plainLabel = (container: DrawingElement) => newText('', { x: 0, y: 0 }, container.type === 'arrow' ? { ...DEFAULT_STYLE, fontSize: 16 } : DEFAULT_STYLE, container);

/** An element's text: a text's own, a frame's name, or a shape's label, made when there is none and gone when empty. */
export function textOps(whole: Drawing, id: string, value: string, meter: TextMeter = roughMeter, make: (container: DrawingElement) => TextElement = plainLabel): DrawingOp[] {
  const drawing = narrowed(whole, [id]);
  const target = drawing.elements.find(element => element.id === id && !element.isDeleted);
  if (!target) return [];
  if (isFrame(target)) return replaceOps(drawing, { ...target, name: value.trim() || null } as DrawingElement, meter);
  const text = target.type === 'text' ? target : drawing.elements.find((element): element is TextElement => element.type === 'text' && element.containerId === id && !element.isDeleted);
  if (!value.trim()) return text ? takenOffOps(drawing, [text.id]) : [];
  if (text) {
    if (text.originalText === value) return [];
    const next = { ...text, originalText: value, text: value };
    const elements = drawing.elements.map(element => (element.id === text.id ? (text.containerId ? next : laidOut(next, meter)) : element));
    return opsBetween(drawing, settled(elements, new Set([text.id]), meter, drawing.elements));
  }
  if (!canHoldText(target)) return [];
  const label = { ...make(target), originalText: value, text: value };
  const at = drawing.elements.indexOf(target) + 1;
  const elements = [...drawing.elements.slice(0, at), label, ...drawing.elements.slice(at)];
  return opsBetween(drawing, settled(elements, new Set([label.id]), meter, drawing.elements));
}

/**
 * Elements put on the drawing, on top, in the frame they stand in, with arrows attached where they say.
 * A new frame takes in what stands wholly inside it.
 */
export const addOps = (drawing: Drawing, added: readonly DrawingElement[], meter: TextMeter = roughMeter): DrawingOp[] => putOps(drawing, added, meter, added.filter(isFrame));

/** As `addOps` for copies: a frame among them holds what was copied with it, not what stands where it lands. */
export const addCopiesOps = (drawing: Drawing, copies: readonly DrawingElement[], meter: TextMeter = roughMeter): DrawingOp[] => putOps(drawing, copies, meter, []);

function putOps(whole: Drawing, added: readonly DrawingElement[], meter: TextMeter, frames: readonly DrawingElement[]): DrawingOp[] {
  const ids = new Set(added.map(({ id }) => id));
  // Applied, it is refused: what has the id already is not to be written over.
  const near = nearIn(whole);
  if (added.some(({ id }) => near.place(id) >= 0)) return [{ op: 'add', elements: added }];
  const drawing = frames.length ? whole : narrowed(whole, added.flatMap(holdersOf));
  // Text nobody has measured yet; what was copied keeps the size it came with.
  const sized = added.map(element => (element.type === 'text' && !element.containerId && !element.width ? laidOut(element, meter) : element));
  let elements = reframed(settled([...drawing.elements, ...sized], ids, meter, drawing.elements), ids);
  for (const frame of frames) {
    const box = boundsOf(frame);
    const isLabel = (element: DrawingElement): element is TextElement => element.type === 'text' && element.containerId !== null;
    const taken = new Set(elements.filter(element => !element.isDeleted && !element.frameId && !isFrame(element) && !isLabel(element) && contains(box, boundsOf(element))).map(({ id }) => id));
    // Words go where their shape or arrow goes.
    elements = elements.map(element => (taken.has(isLabel(element) ? element.containerId! : element.id) ? { ...element, frameId: frame.id } : element));
  }
  return opsBetween(drawing, relinked(elements, id => ids.has(id)));
}

/** Elements taken off, with their labels; a frame leaves what stood in it, and a locked element stays. */
export function deleteOps(drawing: Drawing, ids: Iterable<string>): DrawingOp[] {
  const near = nearIn(drawing);
  return takenOffOps(drawing, [...ids].filter(id => !near.find(id)?.locked));
}

/** A selection taken off: frames alone leave what stood in them; picked together with anything else they take it along. */
export function deletePickedOps(drawing: Drawing, ids: Iterable<string>): DrawingOp[] {
  const near = nearIn(drawing);
  const free = [...ids].filter(id => near.find(id)?.locked === false);
  return deleteOps(drawing, free.every(id => isFrame(near.find(id)!)) ? free : withParts(drawing.elements, free));
}

/** As `deleteOps`, locked ones too: for taking back what put them there. */
export function takenOffOps(whole: Drawing, ids: Iterable<string>): DrawingOp[] {
  const gone = new Set(ids);
  const drawing = narrowed(whole, gone);
  for (const element of drawing.elements) if (element.type === 'text' && element.containerId && gone.has(element.containerId)) gone.add(element.id);
  const left = drawing.elements
    .filter(({ id }) => !gone.has(id))
    .map((element): DrawingElement => {
      let next = element;
      if (next.frameId && gone.has(next.frameId)) next = { ...next, frameId: null };
      if (next.type === 'arrow') {
        if (next.startBinding && gone.has(next.startBinding.elementId)) next = { ...next, startBinding: null };
        if (next.type === 'arrow' && next.endBinding && gone.has(next.endBinding.elementId)) next = { ...next, endBinding: null };
      }
      return next;
    });
  return opsBetween(drawing, left);
}

/** What `addCopiesOps` makes of copies, each frame aside. */
export const settledCopies = (copies: readonly DrawingElement[], meter: TextMeter): DrawingElement[] => settled(copies, new Set(copies.map(({ id }) => id)), meter, []);

/** Copies of elements, with new ids and the bonds between them kept. */
export function copied(elements: readonly DrawingElement[], ids: Iterable<string>, dx: number, dy: number, prefix?: string): DrawingElement[] {
  const all = withParts(elements, ids);
  const source = elements.filter(element => all.has(element.id) && !element.isDeleted);
  const renamed = new Map(source.map(({ id }) => [id, prefix === undefined ? newId() : prefix + id]));
  const groups = new Map<string, string>();
  const groupFor = (id: string) => groups.get(id) ?? groups.set(id, prefix === undefined ? newId() : prefix + id).get(id)!;
  // A group only partly copied stays the original's. What is locked in it was not picked with it.
  const partly = new Set(elements.flatMap(element => (element.isDeleted || element.locked || all.has(element.id) ? [] : element.groupIds)));
  const sizes = new Map<string, number>();
  for (const { groupIds } of source) for (const group of new Set(groupIds)) sizes.set(group, (sizes.get(group) ?? 0) + 1);
  const whole = (group: string) => !partly.has(group) && sizes.get(group)! > 1;
  return source.map(element => {
    const next: Record<string, unknown> = {
      ...bumped(element, {}),
      id: renamed.get(element.id),
      seed: newSeed(),
      version: 1,
      index: null,
      x: element.x + dx,
      y: element.y + dy,
      groupIds: element.groupIds.filter(whole).map(groupFor),
      frameId: element.frameId ? (renamed.get(element.frameId) ?? element.frameId) : null,
      boundElements: (element.boundElements ?? []).flatMap(bound => (renamed.has(bound.id) ? [{ ...bound, id: renamed.get(bound.id) }] : [])),
    };
    if (element.type === 'stickynote') next.created = null;
    if (element.type === 'text') next.containerId = element.containerId ? (renamed.get(element.containerId) ?? null) : null;
    if (isLinear(element))
      for (const end of ['startBinding', 'endBinding'] as const) {
        const binding = element[end];
        next[end] = binding && renamed.has(binding.elementId) ? { ...binding, elementId: renamed.get(binding.elementId) } : null;
      }
    return next as unknown as DrawingElement;
  });
}

export function groupOps(whole: Drawing, ids: Iterable<string>, meter: TextMeter = roughMeter, scope: string | null = null): DrawingOp[] {
  const wanted = [...ids];
  const drawing = narrowed(whole, wanted);
  const all = withParts(drawing.elements, wanted);
  const group = newId();
  return edited(drawing, all, element => {
    const at = scope === null ? element.groupIds.length : Math.max(0, element.groupIds.indexOf(scope));
    return { ...element, groupIds: [...element.groupIds.slice(0, at), group, ...element.groupIds.slice(at)] };
  }, meter);
}

/** A new frame around elements, a little larger than they are. */
export function frameAround(drawing: Drawing, ids: Iterable<string>, style: Style): DrawingElement | null {
  const all = withParts(drawing.elements, ids);
  const box = union(drawing.elements.filter(({ id, isDeleted }) => all.has(id) && !isDeleted).map(boundsOf));
  const room = 20;
  return box && newShape('frame', { x: box.x - room, y: box.y - room, width: box.width + room * 2, height: box.height + room * 2 }, style);
}

/** Every element that is of the same kind and colors as one of these. */
export function alikeTo(elements: readonly DrawingElement[], ids: ReadonlySet<string>): string[] {
  const looks = (element: DrawingElement) => [element.type, element.strokeColor.toLowerCase(), element.backgroundColor.toLowerCase()].join();
  const wanted = new Set(elements.filter(({ id }) => ids.has(id)).map(looks));
  return elements.filter(element => !element.isDeleted && !element.locked && !(element.type === 'text' && element.containerId) && wanted.has(looks(element))).map(({ id }) => id);
}

const labelsIn = (elements: readonly DrawingElement[], ids: ReadonlySet<string>) =>
  elements.filter((element): element is TextElement => element.type === 'text' && !element.isDeleted && element.containerId !== null && ids.has(element.containerId));

/** The words of shapes made texts of their own, right where they stand. */
export function wordsOutOps(whole: Drawing, wanted: Iterable<string>, meter: TextMeter = roughMeter): { readonly ops: DrawingOp[]; readonly ids: string[] } {
  const holders = new Set(wanted);
  const drawing = narrowed(whole, holders);
  const ids = labelsIn(drawing.elements, holders).map(({ id }) => id);
  const near = nearIn(drawing);
  const ops = edited(drawing, ids, element => {
    if (element.type !== 'text' || !element.containerId) return element;
    const holder = near.get(element.containerId);
    const strokeColor = holder && element.strokeColor === inkOn(holder) ? inkOn({ ...holder, backgroundColor: 'transparent' }) : element.strokeColor;
    return { ...element, strokeColor, containerId: null, autoResize: false };
  }, meter);
  return { ops, ids };
}

function inside(text: TextElement, holder: DrawingElement): TextElement {
  const strokeColor = text.strokeColor === INK ? inkOn(holder) : text.strokeColor;
  const { frameId, groupIds } = holder;
  return { ...text, strokeColor, containerId: holder.id, textAlign: 'center', verticalAlign: 'middle', angle: holder.type === 'arrow' ? 0 : holder.angle, frameId, groupIds };
}

/** Arrows follow the new shape around the words. An arrow cannot follow its own label. */
function withLabels(elements: readonly DrawingElement[], holders: ReadonlyMap<string, DrawingElement>): DrawingElement[] {
  return elements.map(element => {
    if (element.type === 'text') {
      const holder = holders.get(element.id);
      return holder ? inside(element, holder) : element;
    }
    if (element.type !== 'arrow') return element;
    const held = (binding: Binding | null) => {
      if (!binding) return null;
      const holder = holders.get(binding.elementId);
      if (!holder) return binding;
      if (holder.type === 'arrow') return holder.id === element.id ? null : binding;
      // A right-angled arrow's old point includes the gap outside the words.
      if (element.elbowed && binding.mode === 'orbit') return bindTo(holder, centerOf(holder));
      return { ...binding, elementId: holder.id };
    };
    const startBinding = held(element.startBinding);
    const endBinding = held(element.endBinding);
    return startBinding === element.startBinding && endBinding === element.endBinding ? element : { ...element, startBinding, endBinding };
  });
}

/** A shape around each text that stands alone, which takes its words in. */
export function shapesAroundOps(whole: Drawing, wanted: Iterable<string>, style: Style, meter: TextMeter = roughMeter): { readonly ops: DrawingOp[]; readonly ids: string[] } {
  const ids = new Set(wanted);
  const drawing = narrowed(whole, ids);
  const made: string[] = [];
  const holders = new Map<string, DrawingElement>();
  const elements = drawing.elements.flatMap((element): DrawingElement[] => {
    if (element.type !== 'text' || element.containerId !== null || element.isDeleted || element.locked || !ids.has(element.id)) return [element];
    const room = 20;
    const shape = { ...newShape('rectangle', { x: element.x - room, y: element.y - room, width: element.width + room * 2, height: element.height + room * 2 }, style), angle: element.angle, frameId: element.frameId, groupIds: element.groupIds };
    made.push(shape.id);
    holders.set(element.id, shape);
    return [shape, element];
  });
  const joined = withLabels(elements, holders);
  const changed = new Set([...made, ...ids]);
  return { ops: opsBetween(drawing, settled(joined, changed, meter, drawing.elements)), ids: made };
}

/** A text that stands alone and the one shape or arrow without words that is picked with it; null when it is not just these two. */
export function wordsAndShape(picked: readonly DrawingElement[]): { readonly text: TextElement; readonly holder: DrawingElement } | null {
  if (picked.length !== 2 || picked.some(({ locked }) => locked)) return null;
  const text = picked.find((element): element is TextElement => element.type === 'text' && element.containerId === null);
  const holder = picked.find(element => element.type === 'arrow' || isPlainShape(element));
  return text && holder ? { text, holder } : null;
}

/** Puts a text into a shape, or on an arrow, that has no words. */
export function wordsInOps(whole: Drawing, { text, holder }: NonNullable<ReturnType<typeof wordsAndShape>>, meter: TextMeter = roughMeter): DrawingOp[] {
  if (labelsIn(whole.elements, new Set([holder.id])).length) return [];
  const at = whole.elements.findIndex(({ id }) => id === holder.id);
  const isNext = whole.elements[at + 1]?.id === text.id;
  const elements = whole.elements.filter(({ id }) => id !== text.id);
  elements.splice(elements.findIndex(({ id }) => id === holder.id) + 1, 0, text);
  const drawing = { ...whole, elements };
  const joined = withLabels(elements, new Map([[text.id, holder]]));
  const put = settled(joined, new Set([holder.id, text.id]), meter, elements);
  return [...(isNext ? [] : [{ op: 'reorder', ids: [text.id], after: holder.id } as const]), ...opsBetween(drawing, put)];
}

export function ungroupOps(whole: Drawing, ids: Iterable<string>, meter: TextMeter = roughMeter, scope: string | null = null): DrawingOp[] {
  const wanted = [...ids];
  const drawing = narrowed(whole, wanted);
  const all = withParts(drawing.elements, wanted);
  const open = new Set(drawing.elements.filter(({ id }) => all.has(id)).map(element => groupOf(element, scope)));
  return edited(drawing, all, element => (element.groupIds.some(id => open.has(id)) ? { ...element, groupIds: element.groupIds.filter(id => !open.has(id)) } : element), meter);
}

/** The edge or the middle `align` lines up. */
export type AlignTo = 'left' | 'center' | 'right' | 'top' | 'middle' | 'bottom';

/** What moves as one when things are lined up: a group, or a thing of its own. An attached arrow follows its shapes. */
function unitsOf(elements: readonly DrawingElement[], ids: ReadonlySet<string>, scope: string | null): { readonly ids: string[]; readonly box: Box }[] {
  const units = new Map<string, DrawingElement[]>();
  for (const element of elements) {
    if (!ids.has(element.id) || element.isDeleted || (element.type === 'text' && element.containerId)) continue;
    if (element.type === 'arrow' && (element.startBinding || element.endBinding)) continue;
    const unit = groupOf(element, scope) ?? element.id;
    const members = units.get(unit);
    if (members) members.push(element);
    else units.set(unit, [element]);
  }
  return [...units.values()].map(members => ({ ids: members.map(({ id }) => id), box: union(members.map(boundsOf))! }));
}

function shiftedOps({ elements, ...drawing }: Drawing, units: readonly { readonly ids: readonly string[]; readonly dx: number; readonly dy: number }[]): DrawingOp[] {
  const shifts = new Map(units.flatMap(({ ids, dx, dy }) => ids.map(id => [id, [Math.abs(dx) < 1e-6 ? 0 : dx, Math.abs(dy) < 1e-6 ? 0 : dy] as Point] as const)));
  const goesWith = (element: DrawingElement, id: string | null) => {
    const by = id === null ? undefined : shifts.get(id);
    if (by) shifts.set(element.id, by);
  };
  for (const element of elements) if (!shifts.has(element.id)) goesWith(element, element.frameId);
  for (const element of elements) if (element.type === 'text' && element.containerId) goesWith(element, element.containerId);
  const moved = new Set([...shifts].filter(([, [dx, dy]]) => dx || dy).map(([id]) => id));
  return moved.size ? opsBetween({ ...drawing, elements }, reframed(shiftedElements(elements, shifts), moved)) : [];
}

/** Lines things up along an edge or the middle of the box around them; a group moves as one. */
export function alignOps(whole: Drawing, ids: Iterable<string>, to: AlignTo, meter: TextMeter = roughMeter, scope: string | null = null): DrawingOp[] {
  const wanted = new Set(ids);
  const drawing = narrowed(whole, wanted);
  const units = unitsOf(drawing.elements, wanted, scope);
  const all = union(units.map(({ box }) => box));
  if (!all || units.length < 2) return [];
  const share = to === 'left' || to === 'top' ? 0 : to === 'center' || to === 'middle' ? 0.5 : 1;
  const isAcross = to === 'left' || to === 'center' || to === 'right';
  return shiftedOps(drawing, units.map(({ ids: members, box }) => ({
    ids: members,
    dx: isAcross ? all.x + (all.width - box.width) * share - box.x : 0,
    dy: isAcross ? 0 : all.y + (all.height - box.height) * share - box.y,
  })));
}

/** Leaves the same space between things, side by side or one under another, the outer two staying. */
export function distributeOps(whole: Drawing, ids: Iterable<string>, axis: 'x' | 'y', meter: TextMeter = roughMeter, scope: string | null = null): DrawingOp[] {
  const size = axis === 'x' ? 'width' : 'height';
  const wanted = new Set(ids);
  const drawing = narrowed(whole, wanted);
  const units = unitsOf(drawing.elements, wanted, scope).sort((a, b) => a.box[axis] + a.box[size] / 2 - b.box[axis] - b.box[size] / 2);
  if (units.length < 3) return [];
  const all = union(units.map(({ box }) => box))!;
  const space = (all[size] - units.reduce((sum, { box }) => sum + box[size], 0)) / (units.length - 1);
  let at = all[axis];
  return shiftedOps(drawing, units.map(({ ids: members, box }) => {
    const by = at - box[axis];
    at += box[size] + space;
    return { ids: members, dx: axis === 'x' ? by : 0, dy: axis === 'y' ? by : 0 };
  }));
}

/** Where `order` moves elements in the drawing order. */
export type OrderMove = 'front' | 'forward' | 'backward' | 'back';

export function orderOps(drawing: Drawing, ids: Iterable<string>, move: OrderMove): DrawingOp[] {
  const { elements } = drawing;
  const all = new Set(ids);
  for (const element of elements) if (element.type === 'text' && element.containerId && all.has(element.containerId)) all.add(element.id);
  const moved = elements.filter(({ id }) => all.has(id)).map(({ id }) => id);
  if (!moved.length) return [];
  const rest = elements.filter(({ id }) => !all.has(id));
  const places = elements.map(({ id }, i) => (all.has(id) ? i : -1)).filter(i => i >= 0);
  // How many of the others are under the moved ones now.
  const [under, underTop] = [places[0], places[places.length - 1] - moved.length + 1];
  const bounds = union(elements.filter(({ id }) => all.has(id)).map(boundsOf))!;
  // One step passes the next thing in the way, not one the eye cannot tell from the rest.
  const touches = (element: DrawingElement) => {
    const other = boundsOf(element);
    return !element.isDeleted && other.x < bounds.x + bounds.width && bounds.x < other.x + other.width && other.y < bounds.y + bounds.height && bounds.y < other.y + other.height;
  };
  let at = rest.length;
  if (move === 'back') at = 0;
  else if (move === 'forward') {
    const next = rest.findIndex((element, i) => i >= underTop && touches(element));
    at = next < 0 ? Math.max(under, underTop) : next + 1;
    while (next >= 0 && at < rest.length && (rest[at] as TextElement).containerId === rest[at - 1].id) at++;
  } else if (move === 'backward') {
    at = under;
    for (let i = under - 1; i >= 0; i--)
      if (touches(rest[i])) {
        at = i;
        break;
      }
    // Below a label is below its shape too.
    while (at > 0 && (rest[at] as TextElement | undefined)?.containerId === rest[at - 1].id) at--;
  }
  const after = at > 0 ? rest[at - 1].id : null;
  const next = [...rest.slice(0, at).map(({ id }) => id), ...moved, ...rest.slice(at).map(({ id }) => id)];
  return next.every((id, i) => elements[i].id === id) ? [] : [{ op: 'reorder', ids: moved, after }];
}

export interface PointMove {
  readonly index: number;
  readonly to: Point;
  /** What an arrow's end is attached to there; null leaves it loose. */
  readonly target: DrawingElement | null;
}

/** Ends of an arrow or line, or points between, put somewhere else. */
export function pointsMoved(element: DrawingElement, moves: readonly PointMove[]): DrawingElement {
  if (!isLinear(element)) return element;
  const run = globalPoints(element);
  const last = run.length - 1;
  const isLoop = isClosedLine(element);
  for (const { index, to } of moves) {
    run[index] = to;
    if (isLoop && (index === 0 || index === last)) run[0] = run[last] = to;
  }
  let next = { ...element, ...placedPoints(run), angle: 0 };
  if (next.type !== 'arrow') return next;
  for (const { index, to, target } of moves)
    if (index === 0 || index === last) next = { ...next, [index === 0 ? 'startBinding' : 'endBinding']: target ? bindTo(target, to, 'orbit', isElbow(next)) : null };
  return next;
}

/** The line without these of its points; null when fewer than two would be left. */
export function withoutPoints(element: DrawingElement, gone: readonly number[]): DrawingElement | null {
  if (!isLinear(element) || isElbow(element)) return null;
  const isLoop = isClosedLine(element);
  const run = globalPoints(element).slice(0, isLoop ? -1 : undefined);
  const left = run.filter((_, i) => !gone.includes(i));
  if (left.length < 2) return null;
  // Two corners enclose nothing.
  const isOpened = isLoop && left.length < 3;
  const next = { ...element, ...placedPoints(isLoop && !isOpened ? [...left, left[0]] : left), angle: 0 };
  if (next.type === 'arrow') return { ...next, startBinding: gone.includes(0) ? null : next.startBinding, endBinding: gone.includes(run.length - 1) ? null : next.endBinding };
  return isOpened && next.polygon ? { ...next, polygon: false } : next;
}

/**
 * A line without a point that shapes nothing: `index` given up on purpose, or let go on its neighbor or on the
 * straight way between the two beside it. Null when every point is needed.
 */
export function pointDropped(element: DrawingElement, index: number, reach: number, isWanted = false): DrawingElement | null {
  if (!isLinear(element) || isElbow(element)) return null;
  const { points } = element;
  const last = points.length - 1;
  const isLoop = isClosedLine(element);
  if (points.length <= (isLoop ? 4 : 2)) return null;
  const isEnd = index === 0 || index === last;
  let gone = index;
  if (isEnd) {
    if (isLoop || isWanted) return null;
    // An end keeps its place, and what it is attached to.
    gone = index === 0 ? 1 : last - 1;
    if (distance(points[index], points[gone]) > reach) return null;
  } else if (!isWanted) {
    const [before, at, after] = [points[index - 1], points[index], points[index + 1]];
    const length = distance(before, after);
    const isBetween = distance(before, at) + distance(at, after) - length < length;
    const off = length ? Math.abs((after[0] - before[0]) * (before[1] - at[1]) - (before[0] - at[0]) * (after[1] - before[1])) / length : Infinity;
    if (distance(before, at) > reach && distance(at, after) > reach && !(isBetween && off < reach / 2)) return null;
  }
  const center = centerOf(element);
  const run = points.filter((_, i) => i !== gone).map(([x, y]) => rotated([x + element.x, y + element.y], center, element.angle));
  return { ...element, ...placedPoints(run), angle: 0 } as DrawingElement;
}

/** Rectangles, diamonds and ellipses turned into one another; their words, look and arrows stay. */
export function reshapeOps(whole: Drawing, ids: Iterable<string>, type: PlainShape, meter: TextMeter = roughMeter): DrawingOp[] {
  const wanted = new Set(ids);
  const drawing = narrowed(whole, wanted);
  return edited(drawing, drawing.elements.filter(element => wanted.has(element.id) && isPlainShape(element) && element.type !== type).map(({ id }) => id), element => ({
    ...element, type, roundness: type === 'ellipse' ? null : element.type === 'ellipse' ? roundnessFor(type, DEFAULT_STYLE.rounded) : roundnessFor(type, element.roundness !== null),
  }) as DrawingElement, meter);
}

/** Puts a changed copy of one element in place, with what hangs on it. */
export function replaceOps(whole: Drawing, element: DrawingElement, meter: TextMeter): DrawingOp[] {
  const drawing = narrowed(whole, [element.id, ...holdersOf(element)]);
  const elements = drawing.elements.map(item => (item.id === element.id ? element : item));
  return opsBetween(drawing, settled(elements, new Set([element.id]), meter, drawing.elements));
}

export { pointAt };
