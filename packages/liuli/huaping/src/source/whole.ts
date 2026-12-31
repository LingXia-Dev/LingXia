import type { DrawingOp } from '../schema/ops.ts';
import type { DrawingElement } from '../schema/types.ts';

/**
 * A net under saving: whether all that a file held and nobody changed is in what is about to take its place. It compares
 * plain JSON with plain JSON and knows nothing of how the one was read and the other is written.
 */

type Raw = Readonly<Record<string, unknown>>;
const isRecord = (value: unknown): value is Raw => typeof value === 'object' && value !== null && !Array.isArray(value);
const isEmpty = (value: unknown) => value === undefined || value === null;

function isSame(a: unknown, b: unknown): boolean {
  if (Object.is(a, b)) return true;
  if (typeof a !== 'object' || typeof b !== 'object' || a === null || b === null || Array.isArray(a) !== Array.isArray(b)) return false;
  if (Array.isArray(a)) return a.length === (b as unknown[]).length && a.every((item, i) => isSame(item, (b as unknown[])[i]));
  // An empty field may be left out.
  return [...new Set([...Object.keys(a), ...Object.keys(b)])].every(key => isSame((a as Raw)[key] ?? null, (b as Raw)[key] ?? null));
}

/** What a drawing counts and makes itself, and the names of older versions, whose values go over to others. */
const OWN: ReadonlySet<string> = new Set(['id', 'index', 'version', 'versionNonce', 'updated', 'seed', 'boundElements', 'strokeSharpness', 'boundElementIds', 'moveMidPointsWithElement']);
const REFERENCES: ReadonlySet<string> = new Set(['containerId', 'frameId', 'startBinding', 'endBinding']);
const PLACE: ReadonlySet<string> = new Set(['x', 'y', 'width', 'height', 'points']);
const HEADS: ReadonlySet<string> = new Set(['startArrowhead', 'endArrowhead']);

const isNumber = (value: unknown): value is number => typeof value === 'number';
const isLine = ({ type }: Raw) => type === 'line' || type === 'arrow' || type === 'draw';
/** One left out is 0; NaN for what is no number. */
const numberOf = (value: unknown) => (isEmpty(value) ? 0 : isNumber(value) ? value : NaN);
/** Where an element is, however that is written down: a box drawn to the left, or a line that starts beside its own place. */
function placeOf(element: Raw): readonly number[] | null {
  const { type, points } = element;
  const [x, y, width, height] = [element.x, element.y, element.width, element.height].map(numberOf);
  const isDrawn = Array.isArray(points) && (isLine(element) ? points.length > 1 : type === 'freedraw' && points.length > 0);
  if (isDrawn || isLine(element)) {
    const all: readonly unknown[] = isDrawn ? points : [[0, 0], [width, height]];
    return all.every(point => Array.isArray(point) && point.every(isNumber)) ? [...(all as readonly (readonly number[])[]).flatMap(([px, py]) => [x + px, y + py]), ...(type === 'freedraw' ? [width, height] : [])] : null;
  }
  return [width < 0 ? x + width : x, height < 0 ? y + height : y, Math.abs(width), Math.abs(height)];
}
/** What is no number in one of them is kept as it was, and compared by itself. */
function isAtPlace(a: Raw, b: Raw): boolean {
  const [from, to] = [placeOf(a), placeOf(b)];
  return from !== null && to !== null && from.length === to.length && from.every((value, i) => !(Math.abs(value - to[i]) >= 1e-6));
}

const idOf = (value: unknown) => (isRecord(value) ? value.elementId : value);

/** Words that came off a shape which has others stand beside it. */
const isLoosened = (was: Raw, is: Raw, field: string) => !isEmpty(was.containerId) && isEmpty(is.containerId) && ['x', 'y', 'containerId', 'frameId'].includes(field);

/** The first field of an element that its written form has not. */
function lostOf(was: Raw, is: Raw, isThere: (id: unknown) => boolean): string | undefined {
  return Object.keys(was).find(field => {
    const [old, now] = [was[field], is[field]];
    if (isEmpty(old) || OWN.has(field) || isSame(old, now) || (old === '' && REFERENCES.has(field))) return false;
    if (isLoosened(was, is, field) && isThere(was.containerId)) return false;
    // An older version's name for the same: lines, arrowheads, and how an arrow is aimed.
    if (field === 'type') return old !== 'draw';
    if (field === 'font') return !String(old).includes(`${String(is.fontSize)}px`);
    if (field === 'rawText') return old !== is.originalText && old !== is.text;
    if (HEADS.has(field)) return typeof old !== 'string' || typeof now !== 'string';
    // A line’s size follows from its points.
    if ((field === 'width' || field === 'height') && isLine(is) && (!isNumber(old) || (Array.isArray(was.points) && was.points.length > 1))) return false;
    if ((field === 'width' || field === 'height') && !isLine(is)) return !(Math.abs(numberOf(old)) === Math.abs(numberOf(now)));
    if (PLACE.has(field)) return !isAtPlace(was, is);
    if (field === 'fixedSegments') return !(Array.isArray(now) && Array.isArray(old) && now.length === old.length);
    // A second label stands beside its shape, and what is on one of two with the same id may be on the other.
    if (REFERENCES.has(field)) return !isThere(idOf(old)) || (isRecord(old) && (!isRecord(now) || (!isEmpty(old.fixedPoint) && !isSame(old.fixedPoint, now.fixedPoint))));
    // Of words written down once only, the other is made from them.
    return !((field === 'originalText' || field === 'text') && old === '');
  });
}

const listIn = (value: unknown): readonly unknown[] => (isRecord(value) && Array.isArray(value.elements) ? value.elements : []);

/** What a file holds that is not in `written`, in words for a log; null when all of it is there. */
export function lostIn(file: unknown, written: Raw): string | null {
  if (!isRecord(file)) return null;
  const isGone = (element: unknown): element is Raw => isRecord(element) && element.isDeleted === true;
  const elements = listIn(file).filter(element => !isEmpty(element) && !isGone(element) && !(isRecord(element) && element.type === 'selection'));
  const all = new Set(listIn(written));
  const byId = new Map<unknown, Raw>();
  for (const element of all) if (isRecord(element) && !byId.has(element.id)) byId.set(element.id, element);
  const isThere = (id: unknown) => byId.has(id) && !isGone(byId.get(id));
  // One that is deleted keeps its id too.
  const met = new Set<unknown>(listIn(file).filter(isGone).map(({ id }) => id));
  let nameless = 0;
  for (const element of elements) {
    const { id } = isRecord(element) ? element : ({} as Raw);
    if (all.has(element)) {
      met.add(id);
      continue;
    }
    if (!isRecord(element) || typeof id !== 'string' || !id) {
      nameless += 1;
      continue;
    }
    // The second of two with one id goes by another, unless the first could not be read.
    const twins = met.has(id) ? [...all].filter((each): each is Raw => isRecord(each) && typeof each.id === 'string' && (each.id === id || each.id.startsWith(`${id}-`))) : [byId.get(id)];
    met.add(id);
    const lost = twins.map(twin => (twin ? lostOf(element, twin, isThere) : 'id'));
    if (!lost.length || lost.every(field => field !== undefined)) return `"${String(lost[0] ?? 'id')}" of "${id}"`;
  }
  if (nameless && all.size < elements.length) return 'an element without an id';
  for (const [part, from, to] of [['', file, written], ['appState.', file.appState, written.appState]] as const)
    if (isRecord(from)) for (const [key, value] of Object.entries(from)) if (!['elements', 'files', 'appState', 'unreadElements', 'unreadFields'].includes(key) && !isEmpty(value) && !isSame(value, isRecord(to) ? to[key] : undefined)) return `"${part}${key}"`;
  const { files } = file;
  if (isRecord(files))
    for (const element of elements) {
      const { fileId } = isRecord(element) ? element : ({} as Raw);
      if (typeof fileId === 'string' && !isEmpty(files[fileId]) && !isSame(files[fileId], isRecord(written.files) ? written.files[fileId] : undefined)) return `the picture "${fileId}"`;
    }
  return null;
}

/** Watches over what was in a file from when it was read. */
export interface Watch {
  /** Notes what ops changed as they landed, by all elements that came out of it otherwise. */
  note(ops: readonly DrawingOp[], changes: Iterable<readonly [was: DrawingElement, is: DrawingElement | undefined]>): void;
  /** What of it is not in `written` though nobody changed it, in words for a log. */
  lostIn(written: Raw): string | null;
}

/** What never follows from a change of something else. */
const CONTENT: ReadonlySet<string> = new Set(['originalText', 'name', 'link', 'fileId', 'customData']);

/** What runs along the points of a line one by one. */
const ALONG = ['pressures', 'fixedSegments'];

/** `first`: the drawing as it would have been written right after it was read. */
export function watchOver(first: Raw): Watch {
  // One that is deleted is nobody's any more: other apps leave them in.
  const elements = listIn(first).filter(element => !(isRecord(element) && element.isDeleted === true));
  const ids = new Set(elements.map(element => (isRecord(element) ? element.id : undefined)));
  /** The fields that somebody changed, by element; all of them where it was taken off. */
  const changed = new Map<string, Set<string> | 'all'>();
  let isPainted = false;
  return {
    note(ops, changes) {
      const [named, deleted] = [new Set<string>(), new Set<string>()];
      for (const op of ops) {
        if (op.op === 'delete') for (const id of op.ids) deleted.add(id);
        else if (op.op === 'background') isPainted = true;
        else if (op.op === 'update') for (const field of Object.keys(op.set)) named.add(`${op.id} ${field}`);
      }
      for (const [was, is] of changes) {
        const { id } = was;
        const fields = changed.get(id) ?? new Set<string>();
        if (!ids.has(id) || fields === 'all') continue;
        // What came in its place at once is another, whatever its id.
        if (deleted.has(id)) changed.set(id, 'all');
        if (!is || deleted.has(id)) continue;
        const [old, now] = [was, is] as unknown as readonly Raw[];
        for (const field of Object.keys(old)) if (old[field] !== now[field] && (!CONTENT.has(field) || named.has(`${id} ${field}`))) fields.add(field);
        if (fields.has('points')) for (const field of ALONG) fields.add(field);
        changed.set(id, fields);
      }
    },
    lostIn(written) {
      const now = listIn(written);
      const all = new Set(now);
      let places: Map<unknown, Raw> | null = null;
      const find = (id: unknown) => (places ??= new Map(now.flatMap(element => (isRecord(element) ? [[element.id, element] as const] : [])))).get(id);
      for (const element of elements) {
        if (all.has(element)) continue;
        const id = isRecord(element) ? (element.id as string) : '';
        const fields = changed.get(id);
        if (fields === 'all') continue;
        const is = isRecord(element) ? find(id) : undefined;
        if (!is) return `"${id}"`;
        const lost = Object.keys(element as Raw).find(field => {
          const old = (element as Raw)[field];
          if (isEmpty(old) || OWN.has(field) || fields?.has(field) || isSame(old, is[field]) || isLoosened(element as Raw, is, field)) return false;
          // What it hung on was taken off.
          return !(REFERENCES.has(field) && changed.get(idOf(old) as string) === 'all');
        });
        if (lost) return `"${lost}" of "${id}"`;
      }
      const [from, to] = [first.appState, written.appState];
      if (isRecord(from)) for (const [key, value] of Object.entries(from)) if (!(key === 'viewBackgroundColor' && isPainted) && !isEmpty(value) && !isSame(value, isRecord(to) ? to[key] : undefined)) return `"appState.${key}"`;
      for (const [key, value] of Object.entries(first)) if (!['elements', 'files', 'appState'].includes(key) && !isEmpty(value) && !isSame(value, written[key])) return `"${key}"`;
      return null;
    },
  };
}
