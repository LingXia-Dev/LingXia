import { parseClip } from '../edit/clipboard.ts';
import { newId } from '../edit/create.ts';
import type { DrawingElement } from '../schema/types.ts';
import { report } from './report.ts';
import { withDeadline } from './signal.ts';
import type { HuapingStorage, KeptShape } from './types.ts';

const LIST = 'huaping:shapes';
const sizeOf = ({ elements }: { readonly elements: readonly DrawingElement[] }) => JSON.stringify(elements).length;
// A file chooses the public id. Only a local slot can name a storage record.
interface Slot {
  readonly id: string;
  readonly slot: string;
}
const keyOf = ({ slot }: Slot) => `huaping:shape:${slot}`;
const isSlot = (value: unknown): value is Slot =>
  typeof value === 'object' && value !== null && 'id' in value && typeof value.id === 'string' && 'slot' in value && typeof value.slot === 'string';

type StoredShape = KeptShape & Slot;
type Addition = Omit<KeptShape, 'id'> & { readonly id?: string };
/** Of one, as text. */
const MOST_LETTERS = 400_000;
/** Of all: a page is given them together. */
const MOST_TOGETHER = 4_000_000;
const MOST_SHAPES = 200;

/** My shapes on boards that share storage. */
export interface ShapeShelf {
  readonly all: () => Promise<readonly KeptShape[]>;
  readonly add: (shapes: readonly Addition[]) => ReturnType<ShapeLibrary['add']>;
  readonly remove: (id: string) => Promise<void>;
  /** Puts back what was removed last. */
  readonly restore: () => Promise<void>;
  /** Hears every change; answers how to stop. */
  readonly onChange: (listener: () => void) => () => void;
}

/** My shapes as a file the app can share across boards. */
export interface ShapeLibrary {
  /** Exports the shapes and their ids as a `.excalidrawlib` file. */
  file(): Promise<string>;
  /** Adds new shapes and leaves known ids alone. Only unreadable shapes and those that do not fit count as skipped. */
  add(file: string): Promise<{ readonly added: number; readonly skipped: number }>;
  /** Hears changes through this storage object until the returned function is called. */
  subscribe(listener: () => void): () => void;
}

/** Opens My shapes for boards that use this storage object. */
export function shapeLibrary(storage: HuapingStorage): ShapeLibrary {
  const shelf = shapesIn(storage);
  return {
    file: async () => shapesText(await shelf.all()),
    async add(file) {
      const found = parseShapes(file);
      if (!found) throw new TypeError('Huaping: shapeLibrary.add needs a .excalidrawlib file.');
      return shelf.add(found);
    },
    subscribe: shelf.onChange,
  };
}

const GIVE_UP_MS = 10_000;

// Two handles can point to the same list, so the read and the write share one turn.
let last: Promise<unknown> = Promise.resolve();
function inTurn<T>(run: () => Promise<T>): Promise<T> {
  const next = last.then(run);
  // Whoever waits is told in time, but the turn stays taken: a late write over a newer list would lose shapes.
  last = next.catch(() => {});
  return withDeadline(GIVE_UP_MS, () => next, () => new Error('The storage does not answer.'));
}

const shelves = new WeakMap<HuapingStorage, ShapeShelf>();

export function shapesIn(storage?: HuapingStorage): ShapeShelf {
  const known = storage && shelves.get(storage);
  if (known) return known;
  const listeners = new Set<() => void>();
  let local: readonly StoredShape[] = [];
  /** Listed, but not to be read now: they stay on the list. */
  let unread: readonly Slot[] = [];
  let removed: { readonly shape: StoredShape; readonly at: number } | null = null;
  // A list that cannot be read throws, and so nothing is ever written over it.
  const read = async (): Promise<readonly StoredShape[]> => {
    if (!storage) return local;
    const kept = await storage.get(LIST);
    const slots = Array.isArray(kept) ? kept.filter(isSlot) : [];
    const found = await Promise.all(slots.map(async entry => ({ entry, shape: soundShape(await storage.get(keyOf(entry))) })));
    unread = found.flatMap(({ entry, shape }) => (shape ? [] : [entry]));
    if (unread.length) report(`${unread.length} items in My shapes could not be read`, null);
    return found.flatMap(({ entry, shape }) => (shape ? [{ ...entry, ...shape }] : []));
  };
  const write = async (next: readonly StoredShape[]) => {
    if (storage) await storage.set(LIST, [...next.map(({ id, slot }) => ({ id, slot })), ...unread]);
    else local = next;
    for (const listener of listeners) {
      try {
        listener();
      } catch (error) {
        report('a listener for My shapes failed', error);
      }
    }
  };
  const put = async (shape: StoredShape) => storage?.set(keyOf(shape), { elements: shape.elements, ...(shape.name ? { name: shape.name } : {}) });
  const shelf: ShapeShelf = {
    all: () => inTurn(async () => (await read()).map(({ slot, ...shape }) => shape)),
    add: more =>
      inTurn(async () => {
        const was = await read();
        let room = MOST_TOGETHER - was.reduce((sum, shape) => sum + sizeOf(shape) + shape.id.length, 0);
        const ids = new Set(was.map(({ id }) => id));
        const inFile = new Set<string>();
        const made: StoredShape[] = [];
        let skipped = 0;
        for (const shape of more) {
          let id = shape.id ?? newId();
          // Two of a file with one id are both kept, and are known again the next time.
          while (inFile.has(id)) id += '-2';
          inFile.add(id);
          if (ids.has(id)) continue;
          const size = sizeOf(shape) + id.length;
          if (!shape.elements.length || size > MOST_LETTERS || size > room || ids.size + unread.filter(each => each.id !== id && !ids.has(each.id)).length >= MOST_SHAPES) {
            skipped++;
            continue;
          }
          room -= size;
          ids.add(id);
          made.push({ ...shape, id, slot: newId() });
        }
        try {
          for (const shape of made) await put(shape);
          // One that could not be read and comes back takes its place again.
          const isBack = ({ id }: Slot) => made.some(shape => shape.id === id);
          const old = unread.filter(isBack);
          unread = unread.filter(entry => !isBack(entry));
          if (made.length) await write([...made, ...was]);
          await Promise.all(old.map(entry => storage?.delete(keyOf(entry)))).catch(error => report('a damaged item of My shapes could not be removed', error));
        } catch (error) {
          // Without a place on the list nobody would find them again.
          await Promise.all(made.map(shape => storage?.delete(keyOf(shape)))).catch(() => {});
          throw error;
        }
        return { added: made.length, skipped };
      }),
    remove: id =>
      inTurn(async () => {
        const was = await read();
        const at = was.findIndex(shape => shape.id === id);
        if (at < 0) return;
        await write(was.filter(shape => shape.id !== id));
        removed = { shape: was[at], at };
        await storage?.delete(keyOf(was[at]));
      }),
    restore: () =>
      inTurn(async () => {
        if (!removed) return;
        const { shape, at } = removed;
        const was = await read();
        if ([...was, ...unread].some(({ id }) => id === shape.id)) return;
        await put(shape);
        await write([...was.slice(0, at), shape, ...was.slice(at)]);
        removed = null;
      }),
    onChange(listener) {
      listeners.add(listener);
      return () => void listeners.delete(listener);
    },
  };
  if (storage) shelves.set(storage, shelf);
  return shelf;
}

/** What can be drawn of a shape from a file or the device; pictures are not kept with one. */
function soundShape(value: unknown): Omit<KeptShape, 'id'> | null {
  const { elements, name } = (Array.isArray(value) ? { elements: value } : (value ?? {})) as { readonly elements?: unknown; readonly name?: unknown };
  if (!Array.isArray(elements)) return null;
  const sound = withoutPictures(parseClip(JSON.stringify({ type: 'excalidraw/clipboard', elements }))?.elements ?? []);
  return sound.length ? { elements: sound, ...(typeof name === 'string' && name.trim() ? { name: name.trim().slice(0, 80) } : {}) } : null;
}

export const withoutPictures = (elements: readonly DrawingElement[]): DrawingElement[] => elements.filter(({ type }) => type !== 'image');

/** Reads either version of a library file, keeping ids even on unreadable entries so duplicates do not count as skipped. */
export function parseShapes(text: string): readonly Addition[] | null {
  let raw: { readonly type?: unknown; readonly libraryItems?: unknown; readonly library?: unknown } | null;
  try {
    raw = JSON.parse(text) as typeof raw;
  } catch {
    return null;
  }
  const items = raw?.type === 'excalidrawlib' ? (raw.libraryItems ?? raw.library) : null;
  if (!Array.isArray(items)) return null;
  return items.map((item: unknown) => {
    const shape = soundShape(item) ?? { elements: [] };
    const id = item && typeof item === 'object' && 'id' in item ? item.id : undefined;
    return typeof id === 'string' && id ? { ...shape, id } : shape;
  });
}

export const shapesText = (shapes: readonly KeptShape[]): string =>
  JSON.stringify({ type: 'excalidrawlib', version: 2, source: 'huaping', libraryItems: shapes.map(({ id, name, elements }) => ({ id, status: 'unpublished', created: 0, ...(name ? { name } : {}), elements })) }, null, 2);
