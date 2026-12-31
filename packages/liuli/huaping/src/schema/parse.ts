import { bindTo, fixedPointAt } from '../geometry/binding.ts';
import { boundsOf, boxOf, contains, holds, middleOf, overlaps, placedPoints } from '../geometry/box.ts';
import { nearestOnSegment } from '../geometry/outline.ts';
import { placeUnder } from '../geometry/text.ts';
import { DEFAULT_FONT_SIZE, HAND_FONT, LARGEST, PAPER, canHoldText, commonDefaults, fontOf, isKnownElement } from './defaults.ts';
import { isPoint, shown, wrongFields } from './fields.ts';
import { withOrder } from './order.ts';
import { originalsOf, withOriginalState, withOriginals } from './originals.ts';
import type { Arrowhead, Binding, Drawing, DrawingElement, DrawingFile, FixedSegment, Point, Problem, UnreadElement, UnreadField } from './types.ts';

type Raw = Record<string, unknown>;

const isRecord = (value: unknown): value is Raw => typeof value === 'object' && value !== null && !Array.isArray(value);
const isNumber = (value: unknown): value is number => typeof value === 'number' && Number.isFinite(value);
/** Without what no text field or canvas takes: NUL and half a character. */
const readable = (text: string) => (/[\0\ud800-\udfff]/.test(text) ? text.replace(/[\0\p{Cs}]/gu, '') : text);

/** Past this a dashed line alone would take more marks than a canvas draws. */
const LONGEST_LINE = 75_000;
/** Whether a line is not too long to be drawn. */
export const isDrawable = ({ width, height }: { readonly width: number; readonly height: number }) => width <= LONGEST_LINE && height <= LONGEST_LINE;

const OLD_HEADS: Readonly<Record<string, Arrowhead>> = {
  dot: 'circle',
  crowfoot_one: 'cardinality_one',
  crowfoot_many: 'cardinality_many',
  crowfoot_one_or_many: 'cardinality_one_or_many',
};
const head = (value: unknown) => (typeof value === 'string' ? (OLD_HEADS[value] ?? value) : null);

const OLD_FONTS: Readonly<Record<string, number>> = { Virgil: 1, Helvetica: 2, Cascadia: 3, Excalifont: 5, Nunito: 6, 'Lilita One': 7, 'Comic Shanns': 8, 'Liberation Sans': 9, Assistant: 10 };

/** Letters as versions before the numbers wrote them, as for a canvas: `bold 28px Helvetica, sans-serif`. `isAll`: nothing else is said. */
function oldLettering(font: unknown): { readonly fontSize: number; readonly fontFamily: number | string; readonly isAll: boolean } | null {
  const [, before, size, names] = (typeof font === 'string' && /^(.*?)(\d+(?:\.\d+)?)px\s+(.+)$/.exec(font)) || [];
  if (size === undefined) return null;
  const name = names.split(',')[0].replace(/["']/g, '').trim();
  return { fontSize: Number(size), fontFamily: OLD_FONTS[name] ?? (name || HAND_FONT), isAll: !before.trim() };
}

const isWord = (value: unknown): value is string => typeof value === 'string';
/** The list without what is not of its kind; the same one when all of it is. */
const listOf = <T>(value: unknown, isOne: (item: unknown) => item is T): readonly T[] => (Array.isArray(value) ? (value.every(isOne) ? value : value.filter(isOne)) : []);

/** Fills in what a file may leave out or has wrong; what the element holds beyond that stays. */
function common(raw: Raw): Raw {
  const { strokeSharpness, boundElementIds, moveMidPointsWithElement, ...element } = raw;
  const defaults: Raw = commonDefaults();
  if (raw.type === 'draw') element.type = 'line';
  if (raw.roundness === undefined && strokeSharpness === 'round') element.roundness = { type: raw.type === 'rectangle' ? 1 : 2 };
  if (Array.isArray(boundElementIds)) element.boundElements = boundElementIds.map(id => ({ type: 'arrow', id }));
  // A box drawn towards the top left can come with a negative size.
  const isBox = isKnownElement(element as { readonly type: string }) && !['line', 'arrow', 'freedraw'].includes(element.type as string);
  for (const [at, size] of isBox ? [['x', 'width'], ['y', 'height']] : []) {
    const value = element[size];
    if (isNumber(value) && value < 0 && value >= -LARGEST) Object.assign(element, { [at]: isNumber(element[at] ?? 0) ? ((element[at] ?? 0) as number) + value : element[at], [size]: -value });
  }
  for (const key of wrongFields(element)) element[key] = null;
  for (const [key, value] of Object.entries({ x: 0, y: 0, width: 0, height: 0, ...defaults })) if (element[key] === undefined || (element[key] === null && value !== null && key !== 'boundElements')) element[key] = value;
  if (!Number.isSafeInteger(element.version)) element.version = defaults.version;
  for (const key of ['seed', 'versionNonce', 'updated']) if (!isNumber(element[key])) element[key] = defaults[key];
  for (const key of ['isDeleted', 'locked']) element[key] = element[key] === true;
  element.groupIds = listOf(element.groupIds, isWord);
  if (element.boundElements !== null) element.boundElements = listOf(element.boundElements, (item): item is Raw => isRecord(item) && isWord(item.id));
  return element;
}

const areSegments = (value: unknown, count: number) => Array.isArray(value) && value.every(item => isRecord(item) && Number.isInteger(item.index) && (item.index as number) > 0 && (item.index as number) < count && isPoint(item.start) && isPoint(item.end));

/** The stretches put by hand, from the line's new start; null for what are none. */
function segmentsIn(value: unknown, count: number, { x, y }: { readonly x: number; readonly y: number }) {
  if (!areSegments(value, count)) return null;
  if (!x && !y) return value;
  const moved = (point: Point): Point => [point[0] - x, point[1] - y];
  return (value as FixedSegment[]).map(segment => ({ ...segment, start: moved(segment.start), end: moved(segment.end) }));
}

/** Without points of its own a line runs across its size, which is below 0 where it runs to the left or up. */
function linePoints(element: Raw, { width, height }: Raw): Point[] {
  const points = Array.isArray(element.points) ? element.points.filter(isPoint) : [];
  return points.length >= 2 ? points : [[0, 0], [isNumber(width) ? width : (element.width as number), isNumber(height) ? height : (element.height as number)]];
}

function restored(raw: Raw): DrawingElement | null {
  if (typeof raw.id !== 'string' || !raw.id || typeof raw.type !== 'string' || raw.type === 'selection') return null;
  const element = common(raw);
  switch (element.type) {
    case 'text': {
      const { font, rawText, ...rest } = element;
      const lettering = rest.fontSize === undefined && rest.fontFamily === undefined ? oldLettering(font) : null;
      if (lettering) Object.assign(rest, { fontSize: lettering.fontSize, fontFamily: lettering.fontFamily });
      // What it says beyond that, as bold letters, stays in the file.
      if (font !== undefined && !lettering?.isAll) rest.font = font;
      const [given, drawn, raw] = [rest.originalText, rest.text, rawText].map(value => (typeof value === 'string' ? readable(value) : ''));
      const written = given || (drawn ? '' : raw);
      const text = drawn || written;
      if (rawText !== undefined && rawText !== (written || text)) rest.rawText = rawText;
      const fontSize = isNumber(rest.fontSize) && rest.fontSize > 0 && rest.fontSize <= 10_000 ? rest.fontSize : DEFAULT_FONT_SIZE;
      const fontFamily = (rest.fontFamily ?? HAND_FONT) as number | string;
      const detected = (rest.height as number) / text.split('\n').length / fontSize;
      return {
        ...rest,
        text,
        fontSize,
        fontFamily,
        originalText: written || text,
        textAlign: rest.textAlign ?? 'left',
        verticalAlign: rest.verticalAlign ?? 'top',
        containerId: rest.containerId ?? null,
        ...(isNumber(rest.labelPosition) ? { labelPosition: Math.max(0, Math.min(1, rest.labelPosition)) } : {}),
        autoResize: rest.autoResize ?? true,
        lineHeight: rest.lineHeight ?? (detected > 0 && detected <= 100 ? detected : fontOf(fontFamily).lineHeight),
      } as unknown as DrawingElement;
    }
    case 'freedraw': {
      const given = Array.isArray(element.points) ? element.points : [];
      const points = given.filter(isPoint);
      if (!points.length) return null;
      const pressures = Array.isArray(element.pressures) ? element.pressures.slice(0, given.length).filter((_, i) => isPoint(given[i])).map(value => (isNumber(value) ? Math.max(0, Math.min(1, value)) : 0.5)) : [];
      return { ...element, points, pressures, simulatePressure: element.simulatePressure ?? pressures.length === 0 } as unknown as DrawingElement;
    }
    case 'line':
    case 'arrow': {
      const points = linePoints(element, raw);
      const place = placedPoints(points);
      if (!isDrawable(place)) return null;
      const isMoved = place.x !== 0 || place.y !== 0;
      // Without its first point nobody could tell where the others belong.
      if (isMoved && (element.points as unknown[]).length !== points.length) return null;
      return {
        ...element,
        points: isMoved ? place.points : points,
        x: (element.x as number) + place.x,
        y: (element.y as number) + place.y,
        width: place.width,
        height: place.height,
        startBinding: element.type === 'arrow' ? (element.startBinding ?? null) : null,
        endBinding: element.type === 'arrow' ? (element.endBinding ?? null) : null,
        startArrowhead: head(element.startArrowhead),
        endArrowhead: element.endArrowhead === undefined && element.type === 'arrow' ? 'arrow' : head(element.endArrowhead),
        ...(element.type === 'arrow' ? { elbowed: element.elbowed ?? false } : {}),
        ...(element.fixedSegments ? { fixedSegments: segmentsIn(element.fixedSegments, points.length, place) } : {}),
      } as unknown as DrawingElement;
    }
    case 'image':
      return { ...element, fileId: element.fileId ?? null, status: element.status ?? 'pending', scale: element.scale ?? [1, 1], crop: element.crop ?? null } as unknown as DrawingElement;
    case 'stickynote':
      return { ...element, baseHeight: isNumber(element.baseHeight) ? element.baseHeight : element.height } as unknown as DrawingElement;
    case 'frame':
    case 'magicframe':
      return { ...element, name: typeof element.name === 'string' ? readable(element.name) : null } as unknown as DrawingElement;
    default:
      return element as unknown as DrawingElement;
  }
}

/** One element from outside, completed; null when it cannot be one. */
export function parseElement(raw: unknown): DrawingElement | null {
  return isRecord(raw) ? restored(raw) : null;
}

const isLabelOf = (element: DrawingElement | undefined, id: string) => element?.type === 'text' && !element.isDeleted && element.containerId === id;

type Find = (id: string) => DrawingElement | undefined;

/** How many times its size from a shape an arrow may still be held by it. */
const MOST_SHARE = 1_000;

/** An old file says how an arrow is aimed instead of which point of the shape it is on. */
function repairedBinding(binding: unknown, arrow: DrawingElement, end: 'start' | 'end', find: Find): Binding | null {
  if (!isRecord(binding) || typeof binding.elementId !== 'string') return null;
  const target = find(binding.elementId);
  if (!target || target.isDeleted || arrow.type !== 'arrow') return null;
  if (isPoint(binding.fixedPoint)) {
    const { mode, fixedPoint } = binding;
    if (typeof mode === 'string' && mode && fixedPoint.every(share => Math.abs(share) <= MOST_SHARE)) return binding as unknown as Binding;
    return { ...binding, mode: typeof mode === 'string' && mode ? mode : 'orbit', fixedPoint: fixedPoint.map(share => Math.max(-MOST_SHARE, Math.min(MOST_SHARE, share))) } as unknown as Binding;
  }
  const at = (point: Point): Point => [arrow.x + point[0], arrow.y + point[1]];
  const { points } = arrow;
  const [tip, next] = end === 'start' ? [at(points[0]), at(points[1])] : [at(points[points.length - 1]), at(points[points.length - 2])];
  const box = boxOf(target);
  if (holds(box, tip)) return { elementId: target.id, mode: 'inside', fixedPoint: fixedPointAt(target, tip) };
  const beyond: Point = [tip[0] + (tip[0] - next[0]) * 1000, tip[1] + (tip[1] - next[1]) * 1000];
  return bindTo(target, nearestOnSegment(middleOf(box), tip, beyond));
}

/**
 * References that agree: both sides of a binding name each other, and nothing names what is not there. What an
 * element is attached to counts; the list a shape keeps of what hangs on it is made from that. An element
 * already in order comes back as the same object.
 */
export function repaired(elements: readonly DrawingElement[]): DrawingElement[] {
  const byId = new Map(elements.map(element => [element.id, element]));
  return repairedAmong(elements, id => byId.get(id));
}

/** As `repaired`, looking only at the elements that `isAsked`: `hanging` are these and all that hangs on them, in drawing order. */
export function repairedAmong(hanging: readonly DrawingElement[], find: Find, isAsked: (id: string) => boolean = () => true): DrawingElement[] {
  const linked = new Map<string, Map<string, 'arrow' | 'text'>>();
  const link = (to: string, id: string, type: 'arrow' | 'text') => linked.set(to, (linked.get(to) ?? new Map<string, 'arrow' | 'text'>()).set(id, type));
  /** How far down words go under a shape that has more than one label. */
  const below = new Map<string, number>();
  /** One shape shows one label: the one it knows, else the first. Words that came beside it stand under it by themselves. */
  const isSecond = (text: DrawingElement, container: DrawingElement) => {
    const labels = [...(linked.get(container.id) ?? [])].filter(([, type]) => type === 'text').map(([id]) => id);
    const first = (container.boundElements ?? []).find(bound => isRecord(bound) && bound.type === 'text' && isLabelOf(find(bound.id), container.id))?.id;
    return first === undefined ? labels.length > 0 : first !== text.id;
  };
  const ends = hanging.map((element): DrawingElement => {
    if (element.isDeleted) return element;
    if (element.type === 'arrow') {
      const startBinding = repairedBinding(element.startBinding, element, 'start', find);
      const endBinding = repairedBinding(element.endBinding, element, 'end', find);
      if (startBinding) link(startBinding.elementId, element.id, 'arrow');
      if (endBinding) link(endBinding.elementId, element.id, 'arrow');
      return startBinding === element.startBinding && endBinding === element.endBinding ? element : { ...element, startBinding, endBinding };
    }
    if (element.type === 'text' && element.containerId) {
      const container = find(element.containerId);
      if (!container || container.isDeleted || container.type === 'text') return { ...element, containerId: null };
      if (isSecond(element, container)) {
        const { x, y } = placeUnder(container, element);
        const down = below.get(container.id) ?? 0;
        below.set(container.id, down + element.height);
        const loose = { ...element, containerId: null, ...(overlaps(boundsOf(element), boundsOf(container)) ? { x, y: y + down } : {}) };
        const frame = loose.frameId ? find(loose.frameId) : undefined;
        return frame && !holds(boundsOf(frame), middleOf(boundsOf(loose))) ? { ...loose, frameId: null } : loose;
      }
      link(container.id, element.id, 'text');
    }
    return element;
  });
  return ends.map((element): DrawingElement => {
    let next = element;
    if (element.isDeleted || !isAsked(element.id)) return element;
    const wanted = linked.get(element.id) ?? new Map<string, 'arrow' | 'text'>();
    const now = Array.isArray(element.boundElements) ? element.boundElements : [];
    // How an element of a later version hangs on this one is not known, so its entry stays.
    const isUnknown = (id: string) => {
      const bound = find(id);
      return bound !== undefined && !isKnownElement(bound);
    };
    const kept = now.filter(bound => isRecord(bound) && (wanted.get(bound.id as string) === bound.type || isUnknown(bound.id as string)));
    const added = [...wanted].filter(([id]) => !kept.some(bound => bound.id === id)).map(([id, type]) => ({ id, type }));
    if (kept.length !== now.length || added.length) next = { ...next, boundElements: [...kept, ...added] };
    if (element.frameId && (find(element.frameId)?.isDeleted ?? true)) next = { ...next, frameId: null };
    return next;
  });
}

/** Some files name a label only on its shape. */
function labelsFound(elements: readonly DrawingElement[]): DrawingElement[] {
  const byId = new Map(elements.map(element => [element.id, element]));
  const labeled = new Set(elements.map(element => (element.type === 'text' && !element.isDeleted ? element.containerId : null)));
  const owners = new Map<string, string>();
  for (const shape of elements) {
    if (shape.isDeleted || labeled.has(shape.id) || !canHoldText(shape) || !Array.isArray(shape.boundElements)) continue;
    const label = shape.boundElements.map(bound => (isRecord(bound) ? byId.get(bound.id as string) : undefined)).find(item => item?.type === 'text' && !item.isDeleted && !item.containerId && !owners.has(item.id));
    if (label) owners.set(label.id, shape.id);
  }
  return owners.size ? elements.map(element => (owners.has(element.id) ? ({ ...element, containerId: owners.get(element.id) } as DrawingElement) : element)) : [...elements];
}

/** Of several elements with one id all but the first got new ones, and what hangs on them still names the first: each goes to the one it stands in, or that lists it. */
function rejoined(elements: readonly DrawingElement[], twins: ReadonlyMap<string, readonly string[]>): readonly DrawingElement[] {
  if (!twins.size) return elements;
  const byId = new Map(elements.map(element => [element.id, element]));
  const ownerOf = (element: DrawingElement, id: string, isInside: boolean): string => {
    const all = [id, ...(twins.get(id) ?? [])].flatMap(each => byId.get(each) ?? []);
    const [x, y] = middleOf(boundsOf(element));
    const around = isInside ? all.filter(each => contains(boundsOf(each), { x, y, width: 0, height: 0 })) : [];
    return (around[0] ?? all.find(each => each.boundElements?.some(bound => bound.id === element.id)))?.id ?? id;
  };
  return elements.map(element => {
    let next = element;
    if (next.frameId && twins.has(next.frameId)) next = { ...next, frameId: ownerOf(element, next.frameId, true) };
    if (next.type === 'text' && next.containerId && twins.has(next.containerId)) next = { ...next, containerId: ownerOf(element, next.containerId, true) };
    if (next.type !== 'arrow') return next;
    const held = (binding: Binding | null) => (binding && twins.has(binding.elementId) ? { ...binding, elementId: ownerOf(element, binding.elementId, false) } : binding);
    return { ...next, startBinding: held(next.startBinding), endBinding: held(next.endBinding) };
  });
}

/** Words in a file may come before the shape they are on, which would be painted over them. */
function labelsAbove(elements: readonly DrawingElement[]): readonly DrawingElement[] {
  const places = new Map(elements.map(({ id }, i) => [id, i]));
  const late = new Map<string, DrawingElement[]>();
  elements.forEach((element, i) => {
    if (element.isDeleted || element.type !== 'text' || !element.containerId || !(places.get(element.containerId)! > i)) return;
    late.set(element.containerId, [...(late.get(element.containerId) ?? []), element]);
  });
  if (!late.size) return elements;
  const moved = new Set([...late.values()].flat());
  return elements.filter(element => !moved.has(element)).flatMap(element => [element, ...(late.get(element.id) ?? [])]);
}

function parseFiles(raw: unknown): Record<string, DrawingFile> {
  const files: Record<string, DrawingFile> = {};
  if (!isRecord(raw)) return files;
  // One kept in a way this version does not know stays in the file.
  for (const [id, file] of Object.entries(raw)) if (file !== null && file !== undefined) files[id] = file as unknown as DrawingFile;
  return files;
}

/** Puts back what could not be read, each over the element it was over, or on top when that is gone. */
function withUnread(elements: readonly unknown[], unread: unknown): readonly unknown[] {
  if (!Array.isArray(unread) || !unread.length) return elements;
  const over = new Map<unknown, unknown[]>();
  const ids = new Set<unknown>([null, ...elements.map(element => (isRecord(element) ? element.id : undefined))]);
  const top: unknown[] = [];
  for (const each of unread as readonly UnreadElement[]) {
    if (!isRecord(each)) continue;
    if (ids.has(each.over)) over.set(each.over, [...(over.get(each.over) ?? []), each.element]);
    else top.push(each.element);
  }
  return [...(over.get(null) ?? []), ...elements.flatMap(element => [element, ...(over.get((element as Raw).id) ?? [])]), ...top];
}

/** A drawing with nothing on it. */
export const emptyDrawing = (): Drawing => ({ type: 'excalidraw', version: 2, source: '', elements: [], appState: { viewBackgroundColor: PAPER }, files: {} });

/** What reading a file gave. */
export interface Parsed {
  /** Null when the text or value is not a drawing at all. */
  readonly drawing: Drawing | null;
  readonly problems: readonly Problem[];
}

/**
 * A drawing from a file's text or its parsed JSON. Older files are brought up to date, references are
 * made to agree, and an element or a field that cannot be read is put aside with a problem, to be written back as it is.
 * Of two with one id, the second is renamed. A file already in order comes back unchanged.
 */
export function parseDrawing(input: unknown): Parsed {
  const refuse = (message: string): Parsed => ({ drawing: null, problems: [{ code: 'NOT_A_DRAWING', message }] });
  let raw = input;
  if (typeof input === 'string') {
    if (!input.trim()) return { drawing: emptyDrawing(), problems: [] };
    try {
      raw = JSON.parse(input);
    } catch {
      return refuse('The text is not JSON.');
    }
  }
  if (!isRecord(raw) || !Array.isArray(raw.elements) || (raw.type !== undefined && raw.type !== 'excalidraw')) return refuse('The JSON holds no drawing.');
  const problems: Problem[] = [];
  const taken = new Set<string>();
  const twins = new Map<string, readonly string[]>();
  const elements: DrawingElement[] = [];
  const given = withUnread(withOriginals(raw.elements, raw.unreadFields), raw.unreadElements);
  /** By the id it goes by now, each element as the file has it. */
  const raws = new Map<string, Raw>();
  const unread: UnreadElement[] = [];
  const known = new Set(given.map(item => (isRecord(item) ? item.id : undefined)));
  const freeId = (wanted: string) => {
    let n = 2;
    while (known.has(`${wanted}-${n}`) || taken.has(`${wanted}-${n}`)) n++;
    return `${wanted}-${n}`;
  };
  for (const item of given) {
    // What a selection leaves behind was never on the drawing.
    if (item === null || (isRecord(item) && item.type === 'selection')) continue;
    const wanted = isRecord(item) && typeof item.id === 'string' && item.id ? item.id : undefined;
    const id = wanted === undefined ? freeId('element') : taken.has(wanted) ? freeId(wanted) : wanted;
    const element = parseElement(isRecord(item) && id !== wanted ? { ...item, id } : item);
    if (!element) {
      problems.push({ code: 'BAD_ELEMENT', message: 'An element could not be read. It is not shown, and stays in the file.', ...(wanted ? { elementId: wanted } : {}) });
      unread.push({ element: item, over: elements[elements.length - 1]?.id ?? null });
      continue;
    }
    if (wanted !== undefined && id !== wanted) problems.push({ code: 'NEW_ID', message: `Two elements had the id "${wanted}"; the second is now "${id}".`, elementId: id });
    if (wanted !== undefined && id !== wanted) twins.set(wanted, [...(twins.get(wanted) ?? []), id]);
    taken.add(element.id);
    raws.set(element.id, item as Raw);
    elements.push(element);
  }
  const givenState = withOriginalState(raw.appState, raw.unreadFields);
  const appState = isRecord(givenState) ? givenState : {};
  const { unreadElements: _, unreadFields: __, ...rest } = raw;
  const read = withOrder(labelsAbove(repaired(labelsFound(rejoined(elements, twins)))));
  const byId = new Map(read.map(element => [element.id, element]));
  const unreadFields: UnreadField[] = [];
  const keep = ({ id, field, was, is }: UnreadField, isWrong: boolean) => {
    unreadFields.push({ id, field, was, is });
    if (isWrong) problems.push({ code: 'BAD_FIELD', message: `The "${field}" of ${id === null ? 'the drawing' : `"${id}"`} is ${shown(was)}, which it cannot be. It stays in the file until it is changed.`, ...(id === null ? {} : { elementId: id }), field });
  };
  for (const element of read) for (const original of originalsOf(raws.get(element.id)!, element, id => byId.get(id))) keep(original, original.isWrong);
  const { viewBackgroundColor: color } = appState;
  if (color !== undefined && color !== null && typeof color !== 'string') keep({ id: null, field: 'viewBackgroundColor', was: color, is: { viewBackgroundColor: PAPER } }, true);
  const drawing = {
    type: 'excalidraw',
    version: 2,
    source: '',
    ...rest,
    elements: read,
    appState: { ...appState, viewBackgroundColor: typeof appState.viewBackgroundColor === 'string' ? appState.viewBackgroundColor : PAPER },
    files: parseFiles(raw.files),
    ...(unread.length ? { unreadElements: unread } : {}),
    ...(unreadFields.length ? { unreadFields } : {}),
  } as unknown as Drawing;
  return { drawing, problems };
}

/** The drawing's pictures without those no element shows any more. */
export function filesShown({ elements, files, unreadElements = [] }: Drawing): Record<string, DrawingFile> {
  // Any element may name a file, one of a type this version does not know included.
  const used = new Set(elements.map(element => (element.isDeleted ? null : (element as { fileId?: unknown }).fileId)));
  for (const { element } of unreadElements) if (isRecord(element)) used.add(element.fileId);
  return Object.fromEntries(Object.entries(files).filter(([id]) => used.has(id)));
}

/** The pictures that elements show and the drawing does not have. */
export function picturesMissing({ elements, files }: Drawing): string[] {
  return [...new Set(elements.flatMap(element => (element.type === 'image' && !element.isDeleted && element.fileId && !files[element.fileId] ? [element.fileId] : [])))];
}

/** The drawing as a file holds it: with what could not be read in its place, and without the pictures no element shows any more. */
export function fileOf(drawing: Drawing): Readonly<Record<string, unknown>> {
  const { unreadElements, unreadFields, ...rest } = drawing;
  return { ...rest, elements: withUnread(withOriginals(withOrder(drawing.elements), unreadFields), unreadElements), appState: withOriginalState(drawing.appState, unreadFields), files: filesShown(drawing) };
}

/** The drawing as the text of a file, with two spaces for each step in, or what `indent` says; 0 or '' puts it on one line. */
export const serializeDrawing = (drawing: Drawing, indent: string | number = 2): string => JSON.stringify(fileOf(drawing), null, indent);

/** What a file's text is indented with, so that it is saved as it was. */
export const indentOf = (text: string): string | number => /^\s*\{[ \t]*\r?\n([ \t]+)\S/.exec(text)?.[1] ?? (text.trim() ? '' : 2);
