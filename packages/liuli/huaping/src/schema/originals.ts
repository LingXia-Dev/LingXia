import { FURTHEST, LARGEST, isKnownElement } from './defaults.ts';
import { isPoint } from './fields.ts';
import type { DrawingOp } from './ops.ts';
import type { Drawing, DrawingElement, UnreadField } from './types.ts';

type Raw = Readonly<Record<string, unknown>>;
const isRecord = (value: unknown): value is Raw => typeof value === 'object' && value !== null && !Array.isArray(value);
const isWithin = (value: unknown, most: number) => typeof value === 'number' && Math.abs(value) <= most;
const isSame = (a: unknown, b: unknown) => Object.is(a, b) || (typeof a === 'object' && typeof b === 'object' && JSON.stringify(a) === JSON.stringify(b));

const arePoints = (value: unknown) => Array.isArray(value) && value.length > 1 && value.every(isPoint);

/** Made anew from the rest of the drawing with every change. */
const MADE: ReadonlySet<string> = new Set(['id', 'index', 'version', 'versionNonce', 'updated', 'seed', 'boundElements']);
/** These run along the points one by one. */
const ALONG: ReadonlySet<string> = new Set(['pressures', 'fixedSegments']);

/** A value that was read as something else, and whether that is wrong of it: a reference may only name what is not there. */
export interface Original extends UnreadField {
  readonly isWrong: boolean;
}

/** The fields of an element that a file had otherwise than they were read, unless what was read says the same. */
export function originalsOf(raw: Raw, element: DrawingElement, find: (id: string) => DrawingElement | undefined): Original[] {
  const read = element as unknown as Raw;
  const originals: Original[] = [];
  const keep = (field: string, isWrong = true) =>
    originals.push({ id: element.id, field, was: raw[field], is: { [field]: read[field], ...(ALONG.has(field) ? { points: read.points } : {}) }, isWrong });
  for (const [field, value] of Object.entries(raw)) {
    // A name from an older version went over to another.
    if (value === null || value === undefined || MADE.has(field) || !(field in read) || isSame(value, read[field])) continue;
    switch (field) {
      case 'type':
        break;
      case 'x':
      case 'y':
        if (!isWithin(value, FURTHEST)) keep(field);
        break;
      case 'width':
      case 'height':
        // Only a box drawn to the left has a size below 0, and a line’s follows from its points.
        if (element.type === 'line' || element.type === 'arrow') {
          // While its points stay in the file unread, the line is read from its size the next time too.
          if (raw.points !== undefined && raw.points !== null && !arePoints(raw.points)) keep(field, false);
        } else if (!isWithin(value, LARGEST) || ((value as number) < 0 && (element.type === 'freedraw' || !isKnownElement(element)))) keep(field);
        break;
      case 'startArrowhead':
      case 'endArrowhead':
        if (typeof value !== 'string' || !read[field]) keep(field);
        break;
      case 'text':
      case 'originalText':
        if (value !== '') keep(field);
        break;
      case 'points':
        if (!arePoints(value)) keep(field);
        break;
      case 'fixedSegments':
        if (!read[field]) keep(field);
        break;
      case 'startBinding':
      case 'endBinding': {
        if (!isRecord(value) || typeof value.elementId !== 'string') keep(field);
        else if (!read[field]) keep(field, false);
        else if (value.fixedPoint !== undefined && value.fixedPoint !== null && !isSame(value.fixedPoint, (read[field] as Raw).fixedPoint)) keep(field);
        break;
      }
      case 'containerId':
      case 'frameId': {
        if (typeof value !== 'string') keep(field);
        else if (!read[field] && (!find(value) || find(value)!.isDeleted)) keep(field, false);
        break;
      }
      default:
        keep(field);
    }
  }
  return originals;
}

/** Whether nobody changed the field since it was read. */
const isAsRead = (element: Raw | undefined, { is, edits }: UnreadField) => !edits && element !== undefined && Object.entries(is).every(([field, value]) => isSame(element[field] ?? null, value ?? null));

/** The elements with what the file had in the fields that nobody changed since. */
export function withOriginals(elements: readonly unknown[], unread: unknown): readonly unknown[] {
  if (!Array.isArray(unread) || !unread.length) return elements;
  const byId = new Map<string | null, UnreadField[]>();
  for (const each of unread as readonly UnreadField[]) if (isRecord(each) && isRecord(each.is)) byId.set(each.id, [...(byId.get(each.id) ?? []), each]);
  return elements.map(element => {
    const own = isRecord(element) ? byId.get(element.id as string)?.filter(each => isAsRead(element, each)) : undefined;
    return own?.length ? { ...(element as Raw), ...Object.fromEntries(own.map(({ field, was }) => [field, was])) } : element;
  });
}

/** The background as the file had it, while nobody changed it. */
export function withOriginalState(appState: unknown, unread: unknown): unknown {
  const own = Array.isArray(unread) ? (unread as readonly UnreadField[]).filter(each => isRecord(each) && each.id === null && isRecord(each.is) && isAsRead(isRecord(appState) ? appState : {}, each)) : [];
  return own.length ? { ...(appState as Raw), ...Object.fromEntries(own.map(({ field, was }) => [field, was])) } : appState;
}

/** The fields still to be written back as the file had them. */
export function fieldsLeft({ elements, appState, unreadFields }: Drawing): readonly UnreadField[] {
  if (!unreadFields?.length) return [];
  const asked = new Set(unreadFields.map(({ id }) => id));
  const byId = new Map(elements.filter(({ id, isDeleted }) => asked.has(id) && !isDeleted).map(element => [element.id as string | null, element as unknown as Raw]));
  byId.set(null, appState as unknown as Raw);
  return unreadFields.filter(each => isAsRead(byId.get(each.id), each));
}

type Batches = readonly (readonly DrawingOp[])[];
/** Counts batches that changed fields the file had otherwise. */
export function withEdits(drawing: Drawing, batches: Batches, by: 1 | -1 = 1): Drawing {
  const { unreadFields } = drawing;
  if (!unreadFields?.length) return drawing;
  const isNamed = (ops: readonly DrawingOp[], { id, is }: UnreadField) => ops.some(op => (op.op === 'update' ? op.id === id && Object.keys(op.set).some(key => key in is) : op.op === 'background' && id === null));
  const changed = unreadFields.map(each => {
    const count = batches.filter(ops => isNamed(ops, each)).length;
    return count ? { ...each, edits: Math.max(0, (each.edits ?? 0) + by * count) } : each;
  });
  return changed.some((each, i) => each !== unreadFields[i]) ? { ...drawing, unreadFields: changed } : drawing;
}

/** After ops that say which fields are again as they were read: nobody's edits to those are left. */
export function asReadAgain(drawing: Drawing, ops: readonly DrawingOp[]): Drawing {
  const { unreadFields } = drawing;
  const isBack = ({ id, field }: UnreadField) => ops.some(op => (op.op === 'update' ? op.id === id && op.asRead?.includes(field) : op.op === 'background' && id === null && op.asRead));
  return unreadFields?.some(isBack) ? { ...drawing, unreadFields: unreadFields.map(each => (isBack(each) ? { ...each, edits: 0 } : each)) } : drawing;
}

/** Of ops that make one drawing the other, says which fields nobody has changed any more. */
export function sayingAsRead(ops: readonly DrawingOp[], from: Drawing, to: Drawing): readonly DrawingOp[] {
  const changed = new Set((from.unreadFields ?? []).filter(({ edits }) => edits).map(({ id, field }) => `${id} ${field}`));
  const back = (to.unreadFields ?? []).filter(({ id, field, edits }) => !edits && changed.has(`${id} ${field}`));
  if (!back.length) return ops;
  return ops.map((op): DrawingOp => {
    if (op.op === 'background') return back.some(({ id }) => id === null) ? { ...op, asRead: true } : op;
    if (op.op !== 'update') return op;
    const asRead = back.filter(({ id, is }) => id === op.id && Object.keys(is).some(key => key in op.set)).map(({ field }) => field);
    return asRead.length ? { ...op, asRead } : op;
  });
}

/** `after`, which these batches taken back made of `before`: that is no edit more, but one less for each. */
export const withoutEdits = (before: Drawing, after: Drawing, batches: Batches): Drawing => (before.unreadFields ? { ...after, unreadFields: withEdits(before, batches, -1).unreadFields } : after);
