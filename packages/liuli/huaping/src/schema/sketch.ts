import { DEFAULT_STYLE, type Style, newImage, newLinear, newShape, newStroke, newText, styleProblem } from '../edit/create.ts';
import { connected } from '../edit/connect.ts';
import { clipOf, copyInto } from '../edit/clipboard.ts';
import { selectionOf } from '../edit/handles.ts';
import { type AlignTo, type ElementLook, type OrderMove, addOps, alignOps, distributeOps, flipOps, groupOps, lockOps, moveOps, orderOps, resizeOps, styleOps, takenOffOps, textOps, turnOps, ungroupOps, withParts } from '../edit/edit.ts';
import { type ElementIds, idsOf } from '../edit/public.ts';
import { type NewEnd, isBindable } from '../geometry/binding.ts';
import { type Box, boundsOf, contains, grown, middleOf, runOf, union } from '../geometry/box.ts';
import { type Aim, withAims } from '../edit/aim.ts';
import { SIDES, type Side, placeBeside, usualSize } from '../geometry/place.ts';
import { ARROW_SIDES, type ArrowSide } from '../geometry/route.ts';
import { alongRun, laidOut, roughMeter } from '../geometry/text.ts';
import { canHoldText, isKnownElement } from './defaults.ts';
import { isPoint, shown } from './fields.ts';
import { type ApplyOptions, type DrawingOp, applyOps, opsBetween } from './ops.ts';
import { emptyDrawing } from './parse.ts';
import type { Drawing, DrawingElement, PickedImage, Point, ProblemCode } from './types.ts';

const PAINT = ['strokeColor', 'strokeWidth', 'strokeStyle', 'roughness', 'opacity'] as const;
const FILL = ['backgroundColor', 'fillStyle'] as const;
const LETTERS = ['fontFamily', 'fontSize', 'textColor', 'textAlign'] as const;
const LABEL = [...LETTERS, 'verticalAlign'] as const;
type SketchStyle = Style & Pick<ElementLook, 'verticalAlign'>;

/** What `sketch().shape` draws. */
export type SketchShape = 'rectangle' | 'diamond' | 'ellipse' | 'stickynote';

/** What a sketch can draw, with `pen` for a freehand stroke. */
export type SketchKind = SketchShape | 'frame' | 'text' | 'arrow' | 'line' | 'pen' | 'image';

/** What shows on each kind of element. Letters are those of its label. */
const LOOKS = {
  rectangle: [...PAINT, ...FILL, 'rounded', ...LABEL],
  diamond: [...PAINT, ...FILL, 'rounded', ...LABEL],
  ellipse: [...PAINT, ...FILL, ...LABEL],
  stickynote: ['strokeColor', 'backgroundColor', 'roughness', 'opacity', ...LABEL],
  frame: ['opacity'],
  text: ['strokeColor', 'opacity', ...LETTERS, 'width'],
  arrow: [...PAINT, 'startArrowhead', 'endArrowhead', 'elbowed', ...LABEL],
  line: [...PAINT, ...FILL, 'rounded'],
  pen: ['strokeColor', 'strokeWidth', 'opacity', ...FILL],
  image: ['opacity'],
} as const satisfies Readonly<Record<SketchKind, readonly (keyof SketchStyle | 'width')[]>>;

const SHAPES: readonly SketchShape[] = ['rectangle', 'diamond', 'ellipse', 'stickynote'];
const LOOK_FIELDS: readonly string[] = [...Object.keys(DEFAULT_STYLE), 'link', 'verticalAlign'];

/** What can be set on an element, its label included; null for a type nobody knows. */
function looksOf(element: DrawingElement): readonly string[] | null {
  const looks: readonly string[] | undefined = LOOKS[(element.type === 'freedraw' ? 'pen' : element.type === 'magicframe' ? 'frame' : element.type) as SketchKind];
  if (!looks) return null;
  return [...looks, ...(element.type === 'text' && element.containerId ? ['verticalAlign'] : []), ...(element.type === 'image' ? ['rounded'] : []), 'link'];
}

/** The options you can give when drawing an element of this kind. */
export type SketchOptions<Kind extends SketchKind> = Partial<Pick<SketchStyle & { readonly width?: number }, (typeof LOOKS)[Kind][number]>> & SketchExtras;

/** What anything drawn can carry beside its look. */
export interface SketchExtras {
  /** An address, opened by the board's `onLinkClick`. */
  readonly link?: string;
  /** The app's own JSON values. They go into the file, including copies you share. */
  readonly customData?: Readonly<Record<string, unknown>>;
}

/** The words on a shape or an arrow. */
export interface SketchLabel {
  /** Words on it. */
  readonly text?: string;
}

/** Where an arrow ends: on an element, by the nearest side or by a given one, or free at a point. */
export type SketchEnd = string | Point | { readonly id: string; readonly side: ArrowSide };

/** `x`, `y`, `width`, `height`. */
export type SketchBox = readonly [number, number, number, number];

/** Beside or inside an existing element. Where nothing fits inside, it goes in the middle. */
export interface SketchPlace {
  /** `gap` is the room between the two, or to the edge inside. By default an arrow with a word or two on it fits: 140 beside, 80 above and below. */
  readonly place: { readonly side: Side; readonly of: string; readonly gap?: number };
  readonly width?: number;
  readonly height?: number;
}

/**
 * A drawing written out in code: shapes by name, then arrows between the names, and changes to what is there.
 * A mistake, such as an id nobody has, throws a `SketchError` that names it.
 */
export interface Sketch {
  /** A shape with words in it. */
  shape<Type extends SketchShape>(id: string, type: Type, box: SketchBox | SketchPlace, options?: SketchOptions<Type> & SketchLabel): Sketch;
  /** Words on their own, at a point or by another element. Give `width` to wrap the words. */
  text(id: string, text: string, at: Point | (SketchPlace & { readonly height?: undefined }), options?: SketchOptions<'text'>): Sketch;
  /** A frame with a name, at a box or around elements that are already there, which it then holds. */
  frame(id: string, name: string, box: SketchBox | SketchPlace | { readonly around: ElementIds }, options?: SketchOptions<'frame'>): Sketch;
  /** An arrow, attached where an end names an element that is already there: `arrow('no', { id: 'ok', side: 'bottom' }, 'login')`. Its words are 16 high unless `fontSize` says otherwise. */
  arrow(id: string, from: SketchEnd, to: SketchEnd, options?: SketchOptions<'arrow'> & SketchLabel): Sketch;
  /** A line through the points, attached to nothing and without heads. One that ends where it began can be filled. */
  line(id: string, points: readonly Point[], options?: SketchOptions<'line'>): Sketch;
  /** A pen stroke through the points, smooth between them. One that ends where it began can be filled. */
  pen(id: string, points: readonly Point[], options?: SketchOptions<'pen'>): Sketch;
  /** A picture, with its bytes, as `readImage` gives it. Without a size of its own it is at most 320 on its longer side. */
  image(id: string, picture: PickedImage, box: SketchBox | SketchPlace, options?: SketchOptions<'image'>): Sketch;
  /** Moves elements, with their labels and what stands in their frames; attached arrows follow, and one moved without any of its shapes comes off them. */
  move(ids: ElementIds, dx: number, dy: number): Sketch;
  /** Lines up edges or centers. `center` gives items the same middle from left to right, `middle` from top to bottom. A group moves as one item. One item alone stays put. */
  align(ids: ElementIds, to: AlignTo): Sketch;
  /** Leaves equal gaps along the axis, keeping the outer two items in place. */
  distribute(ids: ElementIds, axis: 'x' | 'y'): Sketch;
  /** Mirrors the selection left to right for `x` or top to bottom for `y`, keeping words readable. */
  flip(ids: ElementIds, axis: 'x' | 'y'): Sketch;
  /** Moves elements up or down in the drawing order. */
  order(ids: ElementIds, to: OrderMove): Sketch;
  /** Makes elements one group that moves together. */
  group(ids: ElementIds): Sketch;
  /** Takes the outermost group apart. */
  ungroup(ids: ElementIds): Sketch;
  /** Agents cannot change a locked element and `remove` refuses it. A press can select it to unlock it. The app can still move and style it. */
  lock(ids: ElementIds): Sketch;
  /** Lets agents and the person edit the elements again. */
  unlock(ids: ElementIds): Sketch;
  /** Changes the box around the elements, keeping the coordinates and sizes left out. */
  resize(ids: ElementIds, to: Partial<Box>): Sketch;
  /** Turns elements clockwise in radians around `about` or the center of their box. */
  turn(ids: ElementIds, radians: number, about?: Point): Sketch;
  /** Copies live elements and their pictures. Give `at` for a new top left corner and `prefix` for predictable ids in place of fresh ones. */
  insert(from: Drawing, options?: { readonly at?: Point; readonly prefix?: string }): Sketch;
  /** Replaces the element's own JSON data or clears it with null. */
  setCustomData(id: string, data: Readonly<Record<string, unknown>> | null): Sketch;
  /** Sets the paper color of the drawing. */
  background(color: string): Sketch;
  /** The words of an element: a text's own, a frame's name, or a label. Empty takes a label away. */
  setText(id: string, words: string): Sketch;
  /** Changes how elements look, including their labels, which follow the outline unless given a `textColor`. */
  style(ids: ElementIds, look: ElementLook): Sketch;
  /** Takes elements off, with their labels. A locked one is refused. */
  remove(ids: ElementIds): Sketch;
  /** The drawing as it is now. */
  drawing(): Drawing;
  /** What changed since the drawing it started from, for `source.apply` or `applyOps`. */
  ops(): DrawingOp[];
}

/** What `sketch()` throws: `code` says what is wrong and `elementId` with which element. */
export class SketchError extends Error {
  readonly code: ProblemCode;
  readonly elementId?: string;

  constructor(code: ProblemCode, message: string, elementId?: string) {
    super(`sketch: ${message}`);
    this.name = 'SketchError';
    this.code = code;
    this.elementId = elementId;
  }
}

/** From the id, so that a sketch looks the same each time it is made. */
function seedOf(id: string): number {
  let seed = 7;
  for (const letter of id) seed = (Math.imul(seed, 31) + letter.codePointAt(0)!) >>> 0;
  return (seed % (2 ** 31 - 1)) + 1;
}

const PEN_STEP = 6;
/** Words on an arrow, smaller than those on a shape to leave some of it in sight. */
const ARROW_FONT_SIZE = 16;

/** Points as close together as a hand gives them. */
function penPath(points: readonly Point[]): Point[] {
  const run = runOf(newLinear('line', points));
  const [x, y] = points[0];
  const length = run.reduce((sum, [ax, ay], i) => (i ? sum + Math.hypot(ax - run[i - 1][0], ay - run[i - 1][1]) : 0), 0);
  const count = Math.max(1, Math.ceil(length / PEN_STEP));
  return Array.from({ length: count + 1 }, (_, i) => alongRun(run, i / count)).map(([dx, dy]): Point => [x + dx, y + dy]);
}

const MOST_PICTURE = 320;
const FRAME_MARGIN = 24;

const isFrame = (element: DrawingElement) => element.type === 'frame' || element.type === 'magicframe';
const boundIds = (element: DrawingElement) => new Set((element.boundElements ?? []).map(({ id }) => id));

/**
 * A drawing changed one call at a time. `applyOps` goes over all it is given, so a call gives it only the elements
 * it can read or touch, and what comes of them goes back in place.
 */
function changing(start: Drawing, options: ApplyOptions) {
  let made = start;
  let isStale = false;
  /** Once a change has gone over the whole drawing, references agree and `index` goes up. */
  let isInOrder = false;
  let elements = [...start.elements];
  let byId = new Map(elements.map(element => [element.id, element]));

  const placeOf = (index: string | null): number => {
    let [low, high] = [0, elements.length];
    while (low < high) {
      const middle = (low + high) >> 1;
      if (elements[middle].index! < index!) low = middle + 1;
      else high = middle;
    }
    return low;
  };

  /** `ids` and what follows them: labels, arrows, what stands in a frame. Then `beside`, every frame, and what any of these is attached to. */
  const partOf = (ids: ReadonlySet<string>, beside: Iterable<string>): DrawingElement[] => {
    const part = new Map<string, DrawingElement>();
    const add = (id: string | null | undefined) => {
      const element = byId.get(id!);
      if (!element || part.has(element.id)) return;
      part.set(element.id, element);
      add(element.frameId);
      if (element.type === 'text') add(element.containerId);
      if (element.type === 'arrow') for (const binding of [element.startBinding, element.endBinding]) add(binding?.elementId);
    };
    const followed = new Set(ids);
    // The walk goes on to what it adds itself.
    for (const id of followed) {
      const element = byId.get(id);
      if (!element) continue;
      add(id);
      if (isFrame(element)) for (const each of elements) if (each.frameId === id) followed.add(each.id);
      if (element.type === 'text' && element.containerId) followed.add(element.containerId);
      for (const bound of boundIds(element)) followed.add(bound);
    }
    for (const id of beside) add(id);
    for (const element of elements) if (isFrame(element)) add(element.id);
    // Something new gets its `index` from its neighbors: a label goes right above its shape, the rest on top.
    for (const id of ids) add(elements[placeOf(byId.get(id)?.index ?? null) + 1]?.id);
    add(elements[elements.length - 1]?.id);
    return [...part.values()]
      .sort((a, b) => (a.index! < b.index! ? -1 : 1))
      // The rest of a shape's list would be taken off, as naming what is not there.
      .map(element => (element.boundElements?.some(({ id }) => !part.has(id)) ? { ...element, boundElements: element.boundElements.filter(({ id }) => part.has(id)) } : element));
  };

  const putBack = (was: readonly DrawingElement[], now: readonly DrawingElement[]) => {
    const left = new Map(now.map(element => [element.id, element]));
    for (const before of was) {
      const after = left.get(before.id);
      left.delete(before.id);
      if (after === before) continue;
      const at = placeOf(before.index);
      if (!after) {
        elements.splice(at, 1);
        byId.delete(before.id);
        continue;
      }
      const [had, has] = [boundIds(before), boundIds(after)];
      const kept = (elements[at].boundElements ?? []).filter(({ id }) => !had.has(id) || has.has(id));
      elements[at] = elements[at] === before ? after : { ...after, boundElements: [...kept, ...(after.boundElements ?? []).filter(({ id }) => !had.has(id))] };
      byId.set(before.id, elements[at]);
    }
    for (const element of left.values()) {
      elements.splice(placeOf(element.index), 0, element);
      byId.set(element.id, element);
    }
  };

  const drawing = (): Drawing => {
    if (isStale) made = { ...made, elements: [...elements] };
    isStale = false;
    return made;
  };

  return {
    drawing,
    elements: (): readonly DrawingElement[] => elements,
    get: (id: string) => byId.get(id),
    /** `opsFor` changes `ids`, and reads what is `beside` them. */
    change(ids: ReadonlySet<string> | null, opsFor: (part: Drawing) => readonly DrawingOp[], beside: Iterable<string> = []) {
      // Nobody knows what hangs on an element of a later version.
      const isWhole = ids === null || !isInOrder || [...ids].some(id => byId.has(id) && !isKnownElement(byId.get(id)!));
      const part = isWhole ? drawing() : { ...made, elements: partOf(ids, beside) };
      const { drawing: next, problems: [problem] } = applyOps(part, opsFor(part), options);
      if (problem) throw new SketchError(problem.code, problem.message, problem.elementId);
      if (next === part) return;
      made = next;
      isStale = !isWhole;
      isInOrder = true;
      if (!isWhole) return putBack(part.elements, next.elements);
      elements = [...next.elements];
      byId = new Map(elements.map(element => [element.id, element]));
    },
  };
}

function checked<T extends string>(call: string, value: T, known: readonly T[]): T {
  if (!known.includes(value)) throw new SketchError('BAD_OP', `${call}: ${shown(value)} is not one of ${known.join(', ')}`);
  return value;
}

const NONE: ReadonlySet<string> = new Set();

/** A sketch from nothing, or one that goes on from `from`. */
export function sketch(from?: Drawing): Sketch {
  if (from !== undefined && !Array.isArray(from?.elements)) throw new SketchError('BAD_OP', 'it goes on from a drawing, such as `parseDrawing(text).drawing`');
  const start = from ?? emptyDrawing();
  const made = changing(start, from ? {} : { at: 0 });
  const find = (id: string, why = 'add it first', call = '') => {
    const element = made.get(id);
    if (!element || element.isDeleted) throw new SketchError('NO_ELEMENT', `${call}there is no "${id}"; ${why}`, id);
    return element;
  };
  const aims: Aim[] = [];
  const listed = (ids: ElementIds, call = '') => {
    if (typeof ids !== 'string' && typeof ids?.[Symbol.iterator] !== 'function') throw new SketchError('BAD_OP', `${call}elements are given by an id or a list of ids, not ${shown(ids)}`);
    return idsOf(ids);
  };
  const all = (ids: ElementIds, call = '') => {
    const found = listed(ids, call);
    for (const id of found) find(id, 'it may have been deleted', call);
    return found;
  };
  const checkWords = (id: string, words: unknown) => {
    if (typeof words !== 'string') throw new SketchError('BAD_OP', `the words of "${id}" must be text, "" for none, not ${shown(words)}`, id);
  };
  const arePoints = (points: readonly Point[], least: number) => Array.isArray(points) && points.length >= least && points.every(isPoint);
  const named = <T extends DrawingElement>(element: T, id: string): T => ({ ...element, id, seed: seedOf(id), versionNonce: seedOf(id) });
  const put = (id: string, element: DrawingElement, { link, customData }: SketchExtras, beside?: Iterable<string>) => {
    if (typeof id !== 'string' || !id) throw new SketchError('BAD_ELEMENT', `an id is text of your own, such as "pay", not ${shown(id)}`);
    if (made.get(id)) throw new SketchError('BAD_ELEMENT', `"${id}" is there already; give each thing an id of its own`, id);
    made.change(NONE, part => addOps(part, [{ ...named(element, id), ...(link ? { link } : {}), ...(customData ? { customData } : {}) }], roughMeter), beside);
  };
  const styleFrom = (id: string, kind: SketchKind, options: object, more: Partial<Style> = {}): SketchStyle => {
    const takes: readonly string[] = [...LOOKS[kind], 'link', 'customData'];
    const given = Object.entries(options).filter(([, value]) => value !== undefined);
    for (const [key, value] of given) {
      if (!takes.includes(key)) throw new SketchError('BAD_OP', `"${key}" does nothing on the ${kind} "${id}"; it takes ${takes.join(', ')}`, id);
      const wrong = styleProblem(key, value);
      if (wrong) throw new SketchError('BAD_OP', `"${id}" cannot be drawn: ${wrong}`, id);
    }
    return { ...DEFAULT_STYLE, ...more, ...Object.fromEntries(given) };
  };
  const boxFor = (id: string, box: SketchBox | SketchPlace, usual: { readonly width: number; readonly height: number }): Box => {
    if (typeof box !== 'object' || box === null || !('place' in box)) {
      const [x, y, width, height] = Array.isArray(box) ? (box as SketchBox) : [];
      if (![x, y, width, height].every(Number.isFinite) || width! < 0 || height! < 0) throw new SketchError('BAD_OP', `"${id}" needs a box of [x, y, width, height], or { place: { side, of } }`, id);
      return { x: x!, y: y!, width: width!, height: height! };
    }
    const { side, of, gap } = box.place ?? {};
    if (!SIDES.includes(side)) throw new SketchError('BAD_OP', `"${id}" cannot be placed ${JSON.stringify(side)}; "side" is one of ${SIDES.join(', ')}`, id);
    if (gap !== undefined && !(Number.isFinite(gap) && gap >= 0)) throw new SketchError('BAD_OP', `"${id}" cannot be placed: "gap" is a number from 0`, id);
    const size = { width: box.width ?? usual.width, height: box.height ?? usual.height };
    if (![size.width, size.height].every(value => Number.isFinite(value) && value >= 0)) throw new SketchError('BAD_OP', `"${id}" cannot be placed: "width" and "height" are numbers from 0`, id);
    const target = find(of);
    aims.push({ id, of: [of], side });
    return { ...size, ...placeBeside(made.elements(), target, side, size, gap) };
  };
  const write = (id: string, words: string, style?: SketchStyle) => {
    let labelId = `${id}-text`;
    for (let n = 2; made.get(labelId); n++) labelId = `${id}-text-${n}`;
    made.change(new Set([id]), part => textOps(part, id, words, roughMeter, container => {
      const label = newText(words, { x: 0, y: 0 }, style ?? { ...DEFAULT_STYLE, ...(container.type === 'arrow' ? { fontSize: ARROW_FONT_SIZE } : {}) }, container);
      return named({ ...label, textAlign: style?.textAlign ?? label.textAlign, verticalAlign: style?.verticalAlign ?? label.verticalAlign }, labelId);
    }));
  };
  const endFor = (id: string, end: SketchEnd): NewEnd => {
    if (isPoint(end)) return { at: end };
    const { id: on, side } = typeof end === 'string' ? { id: end, side: undefined } : ((end ?? {}) as { id: string; side: ArrowSide });
    if (typeof on !== 'string') throw new SketchError('BAD_OP', `the arrow "${id}" ends at an id, at { id, side } or at a point [x, y]`, id);
    const element = find(on);
    if (!isBindable(element)) throw new SketchError('BAD_OP', `an arrow cannot attach to "${on}"`, on);
    if (typeof end !== 'string' && !ARROW_SIDES.includes(side!)) throw new SketchError('BAD_OP', `the arrow "${id}" cannot leave "${on}" by ${JSON.stringify(side)}; "side" is one of ${ARROW_SIDES.join(', ')}`, id);
    return { on: element, side };
  };
  const arrange = (call: string, ids: ElementIds, edit: (drawing: Drawing, ids: ReadonlySet<string>) => DrawingOp[]) => {
    const wanted = all(ids, `${call}: `);
    // The order of the other layers matters even when only one element moves.
    made.change(null, drawing => edit(drawing, wanted));
    return self;
  };
  const self: Sketch = {
    shape(id, type, box, { text, ...options } = {}) {
      if (!SHAPES.includes(type)) throw new SketchError('BAD_OP', `there is no shape "${type}" for "${id}"; it is one of ${SHAPES.join(', ')}${(type as string) === 'frame' ? '; a frame is `frame(id, name, box)`' : ''}`, id);
      if (text !== undefined) checkWords(id, text);
      const style = styleFrom(id, type, options, { textAlign: 'center' });
      if (style.textColor !== undefined && !text) throw new SketchError('BAD_OP', `"${id}" has no "text" for "textColor" to color`, id);
      put(id, newShape(type, boxFor(id, box, usualSize(type)), style), options);
      if (text) write(id, text, style);
      return self;
    },
    text(id, text, at, { width, ...options } = {}) {
      checkWords(id, text);
      const style = styleFrom(id, 'text', options);
      if (!isPoint(at) && !(at && typeof at === 'object' && 'place' in at)) throw new SketchError('BAD_OP', `the text "${id}" needs a point [x, y], or { place: { side, of } }`, id);
      const wrap = width ?? ('place' in at ? at.width : undefined);
      if (wrap !== undefined && (!Number.isFinite(wrap) || wrap <= 0)) throw new SketchError('BAD_OP', `"${id}" needs a width above 0`, id);
      const origin = 'place' in at ? { x: 0, y: 0 } : { x: at[0], y: at[1] };
      const sized = laidOut(newText(text, { ...origin, width: wrap }, style), roughMeter);
      put(id, 'place' in at ? { ...sized, ...boxFor(id, { place: at.place }, sized) } : sized, options);
      return self;
    },
    frame(id, name, box, options = {}) {
      const style = styleFrom(id, 'frame', options);
      checkWords(id, name);
      const held = box && typeof box === 'object' && 'around' in box ? withParts(made.elements(), all(box.around)) : null;
      if (held && !held.size) throw new SketchError('BAD_OP', `the frame "${id}" needs something to go around`, id);
      if (held) aims.push({ id, of: [...held], side: 'around' });
      const place = held ? grown(union(made.elements().filter(each => held.has(each.id) && !each.isDeleted).map(boundsOf))!, FRAME_MARGIN) : boxFor(id, box as SketchBox | SketchPlace, usualSize('frame'));
      // It takes in what stands wholly inside it, words with what they are on.
      const inside = new Set(made.elements().filter(each => !each.isDeleted && contains(place, boundsOf(each))).map(each => each.id));
      const words = made.elements().filter(each => each.type === 'text' && each.containerId && inside.has(each.containerId)).map(each => each.id);
      put(id, { ...newShape('frame', place, style), name: name || null } as DrawingElement, options, [...inside, ...words]);
      if (held) made.change(held, part => part.elements.filter(each => held.has(each.id) && !(each.frameId && held.has(each.frameId)) && !isFrame(each)).map(each => ({ op: 'update', id: each.id, set: { frameId: id } })));
      return self;
    },
    arrow(id, from, to, { text, ...options } = {}) {
      if (text !== undefined) checkWords(id, text);
      const style = styleFrom(id, 'arrow', options, { fontSize: ARROW_FONT_SIZE, textAlign: 'center' });
      if (style.textColor !== undefined && !text) throw new SketchError('BAD_OP', `"${id}" has no "text" for "textColor" to color`, id);
      const [start, end] = [endFor(id, from), endFor(id, to)];
      if ('on' in start && 'on' in end && start.on === end.on) throw new SketchError('BAD_OP', `the arrow "${id}" needs two elements`, id);
      put(id, connected(style.elbowed ? made.elements() : [], start, end, style, style.elbowed), options, [start, end].flatMap(each => ('on' in each ? [each.on.id] : [])));
      if (text) write(id, text, style);
      return self;
    },
    line(id, points, options = {}) {
      if (!arePoints(points, 2)) throw new SketchError('BAD_OP', `the line "${id}" needs two points or more, each [x, y]`, id);
      const [first, last] = [points[0], points[points.length - 1]];
      const isClosed = points.length > 3 && first[0] === last[0] && first[1] === last[1];
      put(id, { ...newLinear('line', points, styleFrom(id, 'line', options)), ...(isClosed ? { polygon: true } : {}) } as DrawingElement, options);
      return self;
    },
    pen(id, points, options = {}) {
      if (!arePoints(points, 1)) throw new SketchError('BAD_OP', `the stroke "${id}" needs points, each [x, y]`, id);
      put(id, newStroke(penPath(points), [], styleFrom(id, 'pen', options, { strokeWidth: 1 })), options);
      return self;
    },
    image(id, picture, box, options = {}) {
      const { opacity } = styleFrom(id, 'image', options);
      if (!/^data:image\//.test(picture?.dataUrl)) throw new SketchError('BAD_OP', `the picture "${id}" needs its bytes, in a "dataUrl" that starts with "data:image/"; \`readImage\` makes one from a file`, id);
      const scale = Math.min(1, MOST_PICTURE / Math.max(picture.width, picture.height));
      const place = boxFor(id, box, { width: picture.width * scale, height: picture.height * scale });
      const file = { id: picture.id, mimeType: picture.mimeType, dataURL: picture.dataUrl, created: 1 };
      if (!made.drawing().files[picture.id]) made.change(NONE, () => [{ op: 'add-files', files: { [picture.id]: file } }]);
      put(id, { ...newImage(picture.id, place), opacity }, options);
      return self;
    },
    move(ids, dx, dy) {
      if (!Number.isFinite(dx) || !Number.isFinite(dy)) throw new SketchError('BAD_OP', `"${[...idsOf(ids)].join('", "')}" cannot be moved by ${dx}, ${dy}`);
      const moved = all(ids);
      made.change(moved, part => moveOps(part, moved, dx, dy));
      return self;
    },
    align: (ids, to) => arrange('align', ids, (drawing, wanted) => alignOps(drawing, wanted, checked('align', to, ['left', 'center', 'right', 'top', 'middle', 'bottom']))),
    distribute: (ids, axis) => arrange('distribute', ids, (drawing, wanted) => distributeOps(drawing, wanted, checked('distribute', axis, ['x', 'y']))),
    flip: (ids, axis) => arrange('flip', ids, (drawing, wanted) => flipOps(drawing, wanted, checked('flip', axis, ['x', 'y']))),
    order: (ids, to) => arrange('order', ids, (drawing, wanted) => orderOps(drawing, wanted, checked('order', to, ['front', 'forward', 'backward', 'back']))),
    group: ids => arrange('group', ids, groupOps),
    ungroup: ids => arrange('ungroup', ids, ungroupOps),
    lock: ids => arrange('lock', ids, (drawing, wanted) => lockOps(drawing, wanted, true)),
    unlock: ids => arrange('unlock', ids, (drawing, wanted) => lockOps(drawing, wanted, false)),
    resize(ids, to) {
      if (!to || typeof to !== 'object' || Array.isArray(to)) throw new SketchError('BAD_OP', 'resize: "to" must be a box');
      for (const key of ['x', 'y', 'width', 'height'] as const) {
        const value = to[key];
        if (value !== undefined && (!Number.isFinite(value) || ((key === 'width' || key === 'height') && value <= 0))) throw new SketchError('BAD_OP', `resize: "${key}" cannot be ${shown(value)}`);
      }
      return arrange('resize', ids, (drawing, wanted) => {
        const from = selectionOf(drawing.elements, wanted)?.box;
        return from ? resizeOps(drawing, wanted, from, { x: to.x ?? from.x, y: to.y ?? from.y, width: to.width ?? from.width, height: to.height ?? from.height }) : [];
      });
    },
    turn(ids, radians, about) {
      if (!Number.isFinite(radians)) throw new SketchError('BAD_OP', `turn: "radians" must be a number, not ${shown(radians)}`);
      if (about !== undefined && !isPoint(about)) throw new SketchError('BAD_OP', 'turn: "about" must be a point [x, y]');
      return arrange('turn', ids, (drawing, wanted) => {
        const box = union(drawing.elements.filter(element => wanted.has(element.id)).map(boundsOf));
        return box ? turnOps(drawing, wanted, radians, about ?? middleOf(box)) : [];
      });
    },
    insert(from, options = {}) {
      if (!options || typeof options !== 'object' || Array.isArray(options)) throw new SketchError('BAD_OP', 'insert takes { at, prefix } as its options');
      const { at, prefix } = options;
      if (prefix !== undefined && typeof prefix !== 'string') throw new SketchError('BAD_OP', 'insert: "prefix" must be text');
      if (!Array.isArray(from?.elements) || !from.files) throw new SketchError('BAD_OP', 'insert: "from" must be a drawing');
      if (at !== undefined && !isPoint(at)) throw new SketchError('BAD_OP', 'insert: "at" must be a point [x, y]');
      const clip = clipOf(from, from.elements.map(element => element.id));
      if (prefix !== undefined) {
        const groups = new Set(made.elements().flatMap(element => element.groupIds));
        for (const { id, groupIds } of clip.elements) {
          if (made.get(prefix + id)) throw new SketchError('BAD_ELEMENT', `insert: "${prefix + id}" is there already`, prefix + id);
          for (const group of groupIds) if (groups.has(prefix + group)) throw new SketchError('BAD_ELEMENT', `insert: group "${prefix + group}" is there already`);
        }
      }
      const box = union(clip.elements.map(boundsOf));
      if (box) made.change(null, drawing => copyInto(drawing, clip, at ? at[0] - box.x : 0, at ? at[1] - box.y : 0, roughMeter, prefix).ops);
      return self;
    },
    setCustomData(id, data) {
      find(id);
      made.change(new Set([id]), () => [{ op: 'update', id, set: { customData: data } }]);
      return self;
    },
    background(color) {
      const wrong = styleProblem('backgroundColor', color);
      if (wrong) throw new SketchError('BAD_OP', wrong);
      made.change(null, () => [{ op: 'background', color }]);
      return self;
    },
    setText(id, words) {
      const element = find(id, 'it may have been deleted');
      if (element.type !== 'text' && element.type !== 'frame' && element.type !== 'magicframe' && !canHoldText(element)) throw new SketchError('BAD_OP', `"${id}" holds no words; add a text beside it`, id);
      checkWords(id, words);
      write(id, words);
      return self;
    },
    style(ids, look) {
      const styled = listed(ids);
      if (typeof look !== 'object' || !look) throw new SketchError('BAD_OP', `"${[...styled].join('", "')}" cannot be styled: a look is needed, such as { strokeColor: STROKES.red }`);
      for (const [key, value] of Object.entries(look)) {
        const wrong = !LOOK_FIELDS.includes(key) ? `there is no "${key}"; it takes ${LOOK_FIELDS.join(', ')}` : key === 'link' || value === undefined || (key === 'textColor' && value === null) ? null : styleProblem(key, value);
        if (wrong) throw new SketchError('BAD_OP', `"${[...styled].join('", "')}" cannot be styled: ${wrong}`);
      }
      for (const key of Object.keys(look).filter(key => look[key as keyof ElementLook] !== undefined)) {
        const takes = [...styled].map(id => looksOf(find(id, 'it may have been deleted')));
        if (takes.length && takes.every(each => each && !each.includes(key))) throw new SketchError('BAD_OP', `"${key}" does nothing on "${[...styled].join('", "')}"; it takes ${takes[0]!.join(', ')}`, [...styled][0]);
      }
      if (look.textColor === null) for (const id of styled) {
        const element = find(id);
        if (element.type === 'text' && !element.containerId) throw new SketchError('BAD_OP', `"${id}" is standalone text with no outline to follow. Give "textColor" a color.`, id);
      }
      made.change(all(styled), part => styleOps(part, styled, look));
      return self;
    },
    remove(ids) {
      const gone = all(ids);
      for (const id of gone) if (find(id).locked) throw new SketchError('LOCKED_ELEMENT', `"${id}" is locked; call unlock first`, id);
      made.change(gone, part => takenOffOps(part, gone));
      return self;
    },
    drawing: made.drawing,
    ops() {
      const { files, elements, appState } = made.drawing();
      const color = appState.viewBackgroundColor;
      const added = Object.entries(files).filter(([id]) => !start.files[id]);
      const ops = opsBetween(start, elements);
      if (added.length) ops.unshift({ op: 'add-files', files: Object.fromEntries(added) });
      if (color !== start.appState.viewBackgroundColor) ops.unshift({ op: 'background', color });
      return withAims(ops, aims);
    },
  };
  return self;
}
