import { sliceOf } from '../geometry/box.ts';
import { saysItsWords } from '../geometry/text.ts';
import { type Chain, chainOver } from './chain.ts';
import { type ElementPatch, type KeptField, fieldProblem } from './fields.ts';
import { notJson } from './json.ts';
import { holdersOf, know, nearIn, placesOf } from './near.ts';
import { isInOrder, orderAt, withOrder } from './order.ts';
import { asReadAgain, withEdits } from './originals.ts';
import { parseElement, repairedAmong } from './parse.ts';
import type { Drawing, DrawingElement, DrawingFile, Problem } from './types.ts';

export type { ElementPatch } from './fields.ts';

/** The smallest changes a drawing takes. The edits a person or an agent makes are built from these. */
export type DrawingOp =
  | {
      readonly op: 'add';
      readonly elements: readonly DrawingElement[];
      /** The id they go above; null puts them at the bottom, and leaving it out on top. */
      readonly after?: string | null;
      /** Written by the editor. Leave it out of your own ops. */
      readonly under?: string | null;
    }
  | {
      readonly op: 'update';
      readonly id: string;
      /** A rectangle, a diamond and an ellipse turn into one another with `type`. */
      readonly set: ElementPatch & { readonly type?: PlainShape; /** Of a text: its words, as `originalText` is. The drawing breaks them into lines itself. */ readonly text?: string };
      /** The element's `version` the edit was made against; a newer one refuses it as stale. */
      readonly version?: number;
      /** Written by the editor. Leave it out of your own ops. */
      readonly expect?: ElementPatch & { readonly type?: PlainShape };
      /** Written by the editor. Leave it out of your own ops. */
      readonly wordsBefore?: string;
      /** Written by the editor. Leave it out of your own ops. */
      readonly asRead?: readonly string[];
    }
  | {
      readonly op: 'delete';
      readonly ids: readonly string[];
      /** Written by the editor. Leave it out of your own ops. */
      readonly wordsBefore?: Readonly<Record<string, string>>;
    }
  | { readonly op: 'reorder'; readonly ids: readonly string[]; readonly after: string | null; /** Written by the editor. Leave it out of your own ops. */ readonly under?: string | null }
  | { readonly op: 'add-files'; readonly files: Readonly<Record<string, DrawingFile>> }
  | {
      readonly op: 'background';
      readonly color: string;
      /** Written by the editor. Leave it out of your own ops. @default false */
      readonly asRead?: boolean;
    };

/** What `applyOps` gives. */
export interface Applied {
  /** The one given when the ops change nothing. */
  readonly drawing: Drawing;
  /** What takes the ops back, to be applied in order. */
  readonly inverse: readonly DrawingOp[];
  readonly problems: readonly Problem[];
  /** The elements the ops touched. */
  readonly touched: ReadonlySet<string>;
}

export const KEPT: ReadonlySet<string> = new Set<KeptField>(['id', 'version', 'versionNonce', 'index', 'isDeleted', 'seed', 'updated', 'boundElements']);

// Both sides of a channel apply the same op and must end with the same element, so nothing here is random.
const nextNonce = (nonce: number, version: number) => (Math.imul(nonce ^ (version + 1), 48271) >>> 1) || 1;

export const isSameValue = (a: unknown, b: unknown): boolean => {
  if (Object.is(a, b)) return true;
  if (typeof a !== 'object' || typeof b !== 'object' || a === null || b === null || Array.isArray(a) !== Array.isArray(b)) return false;
  const keys = Object.keys(a);
  return keys.length === Object.keys(b).length && keys.every(key => Object.prototype.hasOwnProperty.call(b, key) && isSameValue((a as Record<string, unknown>)[key], (b as Record<string, unknown>)[key]));
};

export const bumped = (element: DrawingElement, set: object): DrawingElement =>
  ({ ...element, ...set, version: element.version + 1, versionNonce: nextNonce(element.versionNonce, element.version) }) as DrawingElement;

/** The kinds that one shape can be turned into another of. */
export type PlainShape = 'rectangle' | 'diamond' | 'ellipse';
const PLAIN: ReadonlySet<unknown> = new Set<PlainShape>(['rectangle', 'diamond', 'ellipse']);
/** A slice of an ellipse is none: it has a start and an end that the others have not. */
export const isPlainShape = (element: DrawingElement): boolean => PLAIN.has(element.type) && !sliceOf(element);

/**
 * Ops written by hand, where `text` that says something else than the element is meant for its words. Only for ops made
 * for this very drawing: in older ones it may be nothing but the lines of the words from before.
 */
export function byHand(drawing: Drawing, ops: readonly DrawingOp[]): readonly DrawingOp[] {
  const near = nearIn(drawing);
  return ops.map(op => {
    if (op?.op !== 'update' || op.wordsBefore !== undefined || op.expect || !op.set) return op;
    const { text, originalText } = op.set as { readonly text?: unknown; readonly originalText?: unknown };
    if (typeof text !== 'string' || originalText !== undefined) return op;
    const element = near.find(op.id);
    return element?.type !== 'text' || saysItsWords({ ...element, text }) ? op : { ...op, set: { ...op.set, originalText: text } as ElementPatch };
  });
}

const OP_FIELDS: Readonly<Record<DrawingOp['op'], readonly string[]>> = {
  add: ['elements', 'after', 'under'], update: ['id', 'set', 'version', 'expect', 'wordsBefore', 'asRead'], delete: ['ids', 'wordsBefore'], reorder: ['ids', 'after', 'under'], 'add-files': ['files'], background: ['color', 'asRead'],
};
/** A field that nobody reads would be lost without a word. */
function unknownField(op: DrawingOp): string | null {
  const wrong = Object.keys(op).find(key => key !== 'op' && !OP_FIELDS[op.op]?.includes(key));
  return wrong === undefined ? null : `"${wrong}" is no field of "${op.op}", which takes ${OP_FIELDS[op.op]?.join(', ')}.`;
}

/** Ops that say of the words they change or take off what those were, where they leave it out. */
export function withWords(drawing: Drawing, ops: readonly DrawingOp[]): readonly DrawingOp[] {
  const byId = new Map(drawing.elements.map(element => [element.id, element]));
  return ops.map((op): DrawingOp => {
    if (op.op === 'delete' && !op.wordsBefore) return { ...op, ...allWritten(op.ids.flatMap(id => byId.get(id) ?? [])) };
    const was = op.op === 'update' && op.wordsBefore === undefined && ('originalText' in op.set || 'name' in op.set) ? byId.get(op.id) : undefined;
    return op.op === 'update' && was ? { ...op, wordsBefore: writtenIn(was) } : op;
  });
}

/** What a person wrote in an element: a text's words or a frame's name. */
export const writtenIn = (element: DrawingElement): string => (element.type === 'text' ? element.originalText : element.type === 'frame' || element.type === 'magicframe' ? (element.name ?? '') : '');
const allWritten = (elements: readonly DrawingElement[]) => {
  const written = elements.map(element => [element.id, writtenIn(element)] as const).filter(([, words]) => words);
  return written.length ? { wordsBefore: Object.fromEntries(written) } : {};
};

type Fields = Readonly<Record<string, unknown>>;
const fieldsOf = (element: DrawingElement) => element as unknown as Fields;
const patch = (keys: readonly string[], from: Fields): ElementPatch => Object.fromEntries(keys.map(key => [key, from[key] ?? null]));
/** The fields in which two states of an element differ, without the ones the drawing keeps itself. */
const changedKeys = (a: Fields, b: Fields) => {
  const keys: string[] = [];
  const isChanged = (key: string) => !KEPT.has(key) && !isSameValue(a[key] ?? null, b[key] ?? null);
  for (const key in a) if (a[key] !== b[key] && isChanged(key)) keys.push(key);
  for (const key in b) if (!(key in a) && isChanged(key)) keys.push(key);
  return keys;
};
/** Fields that stand alone: with a value that fits, the element is as whole as it was and need not be read again. */
const ALONE: ReadonlySet<string> = new Set(['x', 'y', 'strokeColor', 'backgroundColor', 'fillStyle', 'strokeWidth', 'strokeStyle', 'roughness', 'opacity', 'link', 'locked']);

const problem = (code: Problem['code'], message: string, elementId?: string, current?: DrawingElement): Problem => ({
  code,
  message,
  ...(elementId ? { elementId } : {}),
  ...(current ? { current } : {}),
});

/** How `applyOps` applies. */
export interface ApplyOptions {
  /** When the change was made, kept on each element it touches. */
  readonly at?: number;
  /** Skips what no longer applies instead of refusing the batch, as when one is taken back, and leaves what others wrote meanwhile. @default false */
  readonly lenient?: boolean;
}

/** Says that a drawing's references and order agree, as after `parseDrawing` and `applyOps`, so that its first change is as quick as the later ones. */
export function asKnown(drawing: Drawing): Drawing {
  know(drawing.elements);
  return drawing;
}

const REFERENCES = ['startBinding', 'endBinding', 'containerId', 'frameId'];

/** The id for a picture beside those there are: its own, unless another picture has that. */
export function pictureId(id: string, { dataURL }: DrawingFile, files: Drawing['files']): string {
  const isFree = (each: string) => !files[each] || files[each].dataURL === dataURL;
  if (isFree(id)) return id;
  let n = 2;
  while (!isFree(`${id}-${n}`)) n++;
  return `${id}-${n}`;
}

/** The op with elements, and pictures, named by their new ids. */
function withIds(op: DrawingOp, renamed: ReadonlyMap<string, string>, pictures: ReadonlyMap<string, string>): DrawingOp {
  const told = <Id extends string | null | undefined>(id: Id) => (renamed.get(id as string) ?? id) as Id;
  const toldIn = <F extends object>(fields: F): F => {
    const next = { ...fields } as Record<string, unknown>;
    for (const key of ['containerId', 'frameId']) if (typeof next[key] === 'string') next[key] = told(next[key] as string);
    for (const key of ['startBinding', 'endBinding']) if (next[key]) next[key] = { ...(next[key] as object), elementId: told((next[key] as { elementId: string }).elementId) };
    if (typeof next.fileId === 'string') next.fileId = pictures.get(next.fileId) ?? next.fileId;
    return next as F;
  };
  switch (op.op) {
    case 'add':
      return { ...op, after: told(op.after), under: told(op.under), elements: op.elements.map(element => ({ ...toldIn(element), id: told(element.id) })) };
    case 'update':
      return { ...op, id: told(op.id), set: toldIn(op.set) };
    case 'reorder':
      return { ...op, ids: op.ids.map(told), after: told(op.after), under: told(op.under) };
    case 'add-files':
      return { ...op, files: Object.fromEntries(Object.entries(op.files).map(([id, file]) => [pictures.get(id) ?? id, pictures.has(id) ? { ...file, id: pictures.get(id)! } : file])) };
    default:
      return op;
  }
}

/** Applies all ops or none. If one has a problem, `drawing` is the one you gave. */
export const applyWritten = (drawing: Drawing, ops: readonly DrawingOp[], options: ApplyOptions = {}): Applied => applyOps(drawing, options.lenient ? ops : byHand(drawing, ops), options);

const OPS: readonly DrawingOp['op'][] = ['add', 'update', 'delete', 'reorder', 'add-files', 'background'];

export function applyOps(drawing: Drawing, ops: readonly DrawingOp[], { at: time, lenient = false }: ApplyOptions = {}): Applied {
  const problems: Problem[] = [];
  const inverse: DrawingOp[][] = [];
  const touched = new Set<string>();
  const before = drawing.elements;
  let { files, appState } = drawing;
  const near = nearIn(drawing);
  const { isKnown, places, place: placeOf } = near;
  /** The elements the ops made, null for one they took off. */
  const made = new Map<string, DrawingElement | null>();
  const find = (id: string): DrawingElement | undefined => {
    const next = made.get(id);
    return next === undefined ? near.find(id) : (next ?? undefined);
  };
  /** What went on top while nothing else changed its place; from then on the row has it all. */
  const onTop: string[] = [];
  let row: Chain | null = null;
  const inRow = () => {
    if (!row) {
      row = chainOver(before, placeOf);
      row.put(onTop, row.top());
    }
    return row;
  };
  /** Runs of these ids as they stand, each with the id below it. */
  const runsOf = (ids: ReadonlySet<string>) => {
    const { above, below } = inRow();
    return [...ids].filter(id => !ids.has(below(id)!)).map(first => {
      const run: string[] = [];
      for (let id: string | null = first; id !== null && ids.has(id); id = above(id)) run.push(id);
      return { run, after: below(first), under: above(run[run.length - 1]) };
    });
  };
  /** Where a late op puts something: over `after`, or where that is gone under `under`. Undefined when both are. */
  const placeFor = ({ after, under }: { readonly after?: string | null; readonly under?: string | null }) => {
    if (after === undefined || after === null || find(after)) return after;
    return under === null ? inRow().top() : under !== undefined && find(under) ? inRow().below(under) : undefined;
  };
  /** Ids that a late op brings back and that something else goes by now. */
  const renamed = new Map<string, string>();
  const freeId = (id: string) => {
    let n = 2;
    while (find(`${id}-${n}`)) n++;
    return `${id}-${n}`;
  };
  // What this batch itself changed does not make a later op of it stale.
  const own = new Set<string>();
  /** What has another place in the order now, or is on another shape. */
  const placed = new Set<string>();
  /** The versions of elements the ops took off. */
  const last = new Map<string, number>();

  /** Pictures of a late op whose ids are those of others by now. */
  const pictures = new Map<string, string>();
  if (lenient) {
    const gone = new Set<string>();
    for (const op of ops)
      if (op.op === 'add-files') {
        for (const [id, file] of Object.entries(op.files)) if (file && pictureId(id, file, files) !== id) pictures.set(id, pictureId(id, file, files));
      } else if (op.op === 'delete') for (const id of op.ids) gone.add(id);
      else if (op.op === 'add')
        for (const element of op.elements) {
          const { id } = element;
          const other = gone.has(id) ? undefined : find(id);
          // Written with fewer fields it is the same all the same.
          if (other && changedKeys(fieldsOf(other), fieldsOf(parseElement(element) ?? element)).length) renamed.set(id, freeId(id));
        }
  }

  /** Words under the shape they are on would be painted over, so they go right above it. */
  const labelsUp = (): DrawingOp[] => {
    const shapes = new Map<string, string>();
    for (const id of placed) {
      const element = find(id);
      if (element?.isDeleted) continue;
      if (element?.type === 'text') {
        if (element.containerId && find(element.containerId)) shapes.set(id, element.containerId);
      } else for (const bound of element?.boundElements ?? []) if ((find(bound.id) as { containerId?: unknown } | undefined)?.containerId === id) shapes.set(bound.id, id);
    }
    for (const [id, shape] of shapes) if (row?.above(shape) === id) shapes.delete(id);
    if (!shapes.size) return [];
    const order = new Map((row ? row.ids() : onTop).map((id, i) => [id, i]));
    const at = (id: string) => order.get(id) ?? placeOf(id) - before.length;
    const under = new Map<string, string[]>();
    for (const [id, shape] of shapes) if (at(id) < at(shape)) under.set(shape, [...(under.get(shape) ?? []), id]);
    return [...under].map(([after, ids]) => ({ op: 'reorder', ids, after }));
  };
  let isLast = false;
  function* all() {
    yield* ops;
    isLast = true;
    if (!problems.length) yield* labelsUp();
  }

  for (const given of all()) {
    const op = (renamed.size || pictures.size) && !isLast ? withIds(given, renamed, pictures) : given;
    const unread = lenient ? null : unknownField(op);
    if (unread) {
      problems.push(problem('BAD_OP', unread));
      continue;
    }
    if (op.op === 'add') {
      const added: DrawingElement[] = [];
      const ids = new Set<string>();
      for (const raw of op.elements) {
        const element = parseElement(raw);
        const wrong = element && !lenient ? notJson(element, '') : null;
        if (!element) problems.push(problem('BAD_ELEMENT', 'An added element could not be read.'));
        else if (wrong) problems.push(problem('BAD_ELEMENT', `"${element.id}" was not added: ${wrong}, which a drawing cannot hold.`, element.id));
        else if (lenient && find(element.id)) continue;
        else if (find(element.id) || ids.has(element.id)) problems.push(problem('BAD_ELEMENT', `The id "${element.id}" is taken.`, element.id));
        else {
          ids.add(element.id);
          const was = last.get(element.id);
          const next = was !== undefined && element.version <= was ? { ...element, version: was + 1 } : element;
          // A new note bears its day; one that comes back is as it was.
          added.push(time !== undefined && next.type === 'stickynote' && !next.created && next.version === 1 ? { ...next, created: time } : next);
        }
      }
      if (!added.length) continue;
      const after = placeFor(op);
      const top = onTop[onTop.length - 1] ?? before[before.length - 1]?.id ?? null;
      if (!row && (after === undefined || after === top)) onTop.push(...ids);
      else inRow().put(ids, after === undefined ? inRow().top() : after);
      for (const element of added) {
        made.set(element.id, element);
        touched.add(element.id);
        own.add(element.id);
        placed.add(element.id);
      }
      inverse.push([{ op: 'delete', ids: [...ids], ...allWritten(added) }]);
    } else if (op.op === 'update') {
      const element = find(op.id);
      if (!element) {
        if (lenient) continue;
        problems.push(problem('NO_ELEMENT', `There is no element "${op.id}".`, op.id));
        continue;
      }
      if (!lenient && op.version !== undefined && op.version < element.version && !own.has(op.id)) {
        problems.push(problem('STALE_ELEMENT', `"${op.id}" is at version ${element.version}, not ${op.version}.`, op.id, element));
        continue;
      }
      const isAnothers = lenient && op.wordsBefore !== undefined && op.wordsBefore !== writtenIn(element) && 'containerId' in op.set && !('originalText' in op.set);
      const set: Record<string, unknown> = {};
      for (const [key, value] of isAnothers ? [] : Object.entries(op.set)) {
        const old = fieldsOf(element)[key];
        if (isSameValue(old, value)) continue;
        if (key === 'type') {
          if (isPlainShape(element) && PLAIN.has(value)) set[key] = value;
          else if (!lenient) problems.push(problem('BAD_OP', `"${op.id}" was not changed: only a rectangle, a diamond and an ellipse turn into one another.`, op.id));
          continue;
        }
        if (lenient) {
          if (KEPT.has(key)) continue;
        } else {
          const unfit = notJson(value, key);
          const wrong = KEPT.has(key) ? `"${key}" is kept by the drawing itself.` : (fieldProblem(element, key, value) ?? (unfit && `${unfit}, which a drawing cannot hold.`));
          if (wrong) problems.push(problem('BAD_OP', `"${op.id}" was not changed: ${wrong}`, op.id));
        }
        const expected = op.expect as Record<string, unknown> | undefined;
        if (expected && key in expected && !isSameValue(old ?? null, expected[key] ?? null)) continue;
        set[key] = value;
      }
      if (!Object.keys(set).length) continue;
      const isWhole = Object.keys(set).every(key => ALONE.has(key) && fieldsOf(element)[key] !== undefined && !fieldProblem(element, key, set[key]));
      const changed = bumped(element, time === undefined ? set : { ...set, updated: time });
      const next = isWhole ? changed : parseElement(changed);
      if (!next) {
        if (lenient) continue;
        problems.push(problem('BAD_ELEMENT', `The change leaves "${op.id}" unreadable.`, op.id));
        continue;
      }
      // Reading may put a value in order, and move the element with it: what is there now is what is taken back.
      const keys = isWhole ? Object.keys(set) : changedKeys(fieldsOf(element), fieldsOf(next));
      if (!keys.length) continue;
      made.set(op.id, next);
      if ('containerId' in set) placed.add(op.id);
      own.add(op.id);
      touched.add(op.id);
      inverse.push([{ op: 'update', id: op.id, set: patch(keys, fieldsOf(element)), expect: patch(keys, fieldsOf(next)) }]);
    } else if (op.op === 'delete') {
      const { wordsBefore } = op;
      const isWritten = (id: string) => wordsBefore !== undefined && !(own.has(id) && !lenient) && writtenIn(find(id)!) !== (wordsBefore[id] ?? '');
      const gone = new Set(op.ids.filter(id => find(id) && !isWritten(id)));
      if (!lenient)
        for (const id of op.ids)
          if (!find(id)) problems.push(problem('NO_ELEMENT', `There is no element "${id}".`, id));
          else if (!gone.has(id)) problems.push(problem('STALE_ELEMENT', `"${id}" says something else by now.`, id, find(id)));
      if (!gone.size) continue;
      inverse.push(runsOf(gone).map(({ run, after, under }) => ({ op: 'add', elements: run.map(id => find(id)!), after, under })));
      for (const id of gone) {
        last.set(id, find(id)!.version);
        made.set(id, null);
        touched.add(id);
        inRow().take(id);
      }
    } else if (op.op === 'reorder') {
      const moved = new Set(op.ids.filter(id => find(id)));
      let after = lenient ? placeFor(op) : op.after;
      // The one it goes under may stand on one that moves along.
      while (lenient && after && moved.has(after) && after !== op.after) after = inRow().below(after);
      if (after === undefined || (after !== null && (moved.has(after) || !find(after)))) {
        if (lenient) continue;
        problems.push(moved.has(op.after!) ? problem('BAD_OP', `"${op.after}" cannot go above itself.`, op.after!) : problem('NO_ELEMENT', `There is no element "${op.after}" to go above.`, op.after!));
        continue;
      }
      const runs = runsOf(moved);
      if (!runs.length || (runs.length === 1 && runs[0].after === after)) continue;
      // They go in the order they stand in, not the one they are named in.
      const taken = runs.length === 1 ? runs[0].run : inRow().ids().filter(id => moved.has(id));
      for (const id of moved) {
        inRow().take(id);
        touched.add(id);
        placed.add(id);
      }
      inRow().put(taken, after);
      inverse.push(runs.map(({ run, after, under }) => ({ op: 'reorder', ids: run, after, under })));
    } else if (op.op === 'add-files') {
      const wrong = Object.entries(op.files).find(([, file]) => typeof (file as Partial<DrawingFile> | null)?.dataURL !== 'string');
      const unfit = wrong ? null : notJson(op.files, '');
      if (wrong) problems.push(problem('BAD_OP', `The picture "${wrong[0]}" needs a "dataURL".`));
      else if (unfit) problems.push(problem('BAD_OP', `The pictures were not added: ${unfit}, which a drawing cannot hold.`));
      else {
        // An id names one picture for good: others may show the one that is there, and nothing would bring it back.
        const other = Object.entries(op.files).find(([id, file]) => files[id] && files[id].dataURL !== file.dataURL);
        if (other && !lenient) problems.push(problem('BAD_OP', `The id "${other[0]}" is that of another picture.`));
        const added = Object.entries(op.files).filter(([id]) => !files[id]);
        if (added.length) files = { ...files, ...Object.fromEntries(added) };
      }
    } else if (op.op === 'background') {
      if (typeof op.color !== 'string') problems.push(problem('BAD_OP', 'A background needs a "color" in text.'));
      if (op.color === appState.viewBackgroundColor) continue;
      inverse.push([{ op: 'background', color: appState.viewBackgroundColor }]);
      appState = { ...appState, viewBackgroundColor: op.color };
    } else problems.push(problem('BAD_OP', `There is no op "${String((op as { op?: unknown }).op)}". An op has as \`op\` one of ${OPS.map(name => `"${name}"`).join(', ')}.`));
  }
  if (problems.length) return { drawing, inverse: [], problems, touched: new Set() };

  const moved = row as Chain | null;
  const elements = moved ? moved.ids().map(id => find(id)!) : [...before];
  let now: Map<string, number>;
  if (moved) now = placesOf(elements);
  else {
    for (const [id, element] of made) {
      const i = placeOf(id);
      if (i >= 0) elements[i] = element!;
    }
    // Shared as long as only one drawing goes on from here.
    now = places.size === before.length ? places : placesOf(before);
    for (const id of onTop) {
      now.set(id, elements.length);
      elements.push(find(id)!);
    }
  }

  /** The elements whose references have to be looked at again; null for all. */
  let asked: Set<string> | null = null;
  if (isKnown) {
    asked = new Set();
    for (const [id, element] of made) {
      const was = near.find(id);
      if (was && element && !last.has(id) && REFERENCES.every(key => isSameValue(fieldsOf(was)[key], fieldsOf(element)[key]))) continue;
      // What was on one that is gone, or in it, is on nothing now.
      const left = was && last.has(id) ? [...near.on(id), ...near.inFrame(id).map(each => each.id)] : [];
      for (const each of [id, ...holdersOf(was), ...holdersOf(element ?? undefined), ...left]) if (find(each)) asked.add(each);
    }
  }
  const hanging = asked
    ? [...new Set([...asked].flatMap(id => [id, ...(find(id)!.boundElements ?? []).map(bound => bound.id).filter(find)]))].sort((a, b) => now.get(a)! - now.get(b)!).map(id => find(id)!)
    : [...elements];
  // Two batches may each attach something to one shape, so its list is made anew instead of being sent.
  const cleared: DrawingOp[] = [];
  repairedAmong(hanging, find, asked ? id => asked.has(id) : undefined).forEach((element, i) => {
    if (element === hanging[i]) return;
    touched.add(element.id);
    const [was, is] = [fieldsOf(hanging[i]), fieldsOf(element)];
    const keys = changedKeys(was, is);
    // Words that came off a shape go back to it only while they are the same.
    if (keys.length) cleared.push({ op: 'update', id: element.id, set: patch(keys, was), expect: patch(keys, is), ...(keys.includes('containerId') ? { wordsBefore: writtenIn(element) } : {}) });
    elements[now.get(element.id)!] = bumped(element, time === undefined ? {} : { updated: time });
  });
  if (!touched.size && files === drawing.files && appState === drawing.appState) return { drawing, inverse: [], problems, touched };
  // The same keys on both sides of a channel, whatever is known of either copy.
  const isSorted = isKnown || isInOrder(before);
  if (isSorted) orderAt(elements, [...placed].flatMap(id => now.get(id) ?? []));
  const ordered = isSorted ? elements : withOrder(elements);
  know(ordered, now);
  const back = [...cleared, ...inverse.reverse().flat()];
  return { drawing: asReadAgain(withEdits({ ...drawing, elements: ordered, appState, files }, [back]), ops), inverse: back, problems, touched };
}

/** As many of the ids as can stay where they are while the others move: the longest run of rising places. */
function inOrder(places: ReadonlyMap<string, number>, ids: readonly string[]): Set<string> {
  /** At `n`, the id with the lowest place that ends a run of n + 1. */
  const ends: string[] = [];
  const before = new Map<string, string | undefined>();
  for (const id of ids) {
    const place = places.get(id)!;
    const isNext = !ends.length || places.get(ends[ends.length - 1])! < place;
    let [low, high] = [isNext ? ends.length : 0, ends.length];
    while (low < high) {
      const middle = (low + high) >> 1;
      if (places.get(ends[middle])! < place) low = middle + 1;
      else high = middle;
    }
    before.set(id, ends[low - 1]);
    ends[low] = id;
  }
  const kept = new Set<string>();
  for (let id = ends[ends.length - 1] as string | undefined; id !== undefined; id = before.get(id)) kept.add(id);
  return kept;
}

function updateOf(was: DrawingElement, is: DrawingElement): DrawingOp[] {
  const keys = was === is ? [] : changedKeys(fieldsOf(was), fieldsOf(is));
  const isReworded = keys.includes('originalText') || keys.includes('name');
  return keys.length ? [{ op: 'update', id: is.id, set: patch(keys, fieldsOf(is)), version: was.version, ...(isReworded ? { wordsBefore: writtenIn(was) } : {}) }] : [];
}

/** Whether one op can make the first the second: no update makes an element any other kind, or brings one back that is deleted. */
const canBecome = (was: DrawingElement | undefined, is: DrawingElement) => was !== undefined && was.isDeleted === is.isDeleted && (was.type === is.type || (isPlainShape(was) && isPlainShape(is)));

/** The ops that turn one state of the elements into another, each update carrying the version it changes. */
export function opsBetween(before: Drawing, after: readonly DrawingElement[]): DrawingOp[] {
  const { elements } = before;
  // Most changes leave every element in its place, and then there is nothing to look up.
  if (after.length === elements.length && after.every((element, i) => elements[i].id === element.id && canBecome(elements[i], element)))
    return after.flatMap((element, i) => updateOf(elements[i], element));
  const old = new Map(before.elements.map(element => [element.id, element]));
  const kept = after.filter(element => canBecome(old.get(element.id), element)).map(({ id }) => id);
  const stays = new Set(kept);
  const ops: DrawingOp[] = [];
  const gone = before.elements.filter(({ id }) => !stays.has(id));
  if (gone.length) ops.push({ op: 'delete', ids: gone.map(({ id }) => id), ...allWritten(gone) });
  const still = inOrder(new Map(before.elements.map(({ id }, i) => [id, i])), kept);
  let below: string | null = null;
  let added: { elements: DrawingElement[]; after: string | null } | null = null;
  const flush = () => {
    if (added) ops.push({ op: 'add', elements: added.elements, after: added.after });
    added = null;
  };
  for (const element of after) {
    const was = old.get(element.id);
    if (!was || !stays.has(element.id)) {
      if (added) added.elements.push(element);
      else added = { elements: [element], after: below };
    } else {
      flush();
      if (!still.has(element.id)) ops.push({ op: 'reorder', ids: [element.id], after: below });
      ops.push(...updateOf(was, element));
    }
    below = element.id;
  }
  flush();
  return ops;
}
