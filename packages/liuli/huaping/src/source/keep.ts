import { newId } from '../edit/create.ts';
import { fileOf, filesShown } from '../schema/parse.ts';
import type { Drawing, DrawingFile } from '../schema/types.ts';
import { report } from './report.ts';
import { after } from './signal.ts';
import type { HuapingStorage } from './types.ts';

export type Value = Readonly<Record<string, unknown>>;
const isValue = (value: unknown): value is Value => typeof value === 'object' && value !== null && !Array.isArray(value);

/** A device that says nothing for this long may never: who waits for it is told so. */
const ANSWER_MS = 10_000;
interface Line {
  /** What is asked later waits for this. */
  last: Promise<void>;
  /** Called when an answer stays out. */
  readonly waiting: Set<(error: Error) => void>;
  silence: Error | null;
}
/**
 * What is under way for each name, so that no read and the write that follows from it have another write between them.
 * Nothing goes past a call without an answer: it may be done at any time, and would undo what came after it. By the name
 * alone, since two handles to one store cannot be told apart.
 */
const lines = new Map<string, Line>();
const lineOf = (name: string): Line => {
  const line = lines.get(name) ?? { last: Promise.resolve(), waiting: new Set(), silence: null };
  lines.set(name, line);
  return line;
};
function noticing(storage: HuapingStorage, line: () => Line): HuapingStorage {
  const noticed = async <Answer>(ask: () => Promise<Answer>): Promise<Answer> => {
    const at = line();
    const cancel = after(ANSWER_MS, () => {
      at.silence = new Error('The device does not answer.');
      for (const giveUp of [...at.waiting]) giveUp(at.silence);
    });
    try {
      return await ask();
    } finally {
      cancel();
      at.silence = null;
    }
  };
  return { get: key => noticed(() => storage.get(key)), set: (key, value) => noticed(() => storage.set(key, value)), delete: key => noticed(() => storage.delete(key)) };
}

/** The drawing is off the device, and pictures of it are not yet. They are still listed, and go with the next write or `remove`. */
export class PicturesLeft extends Error {}

/** The device did not take something: it is most likely full. */
export class NotKept extends Error {}

/** A drawing as it was kept. */
export interface Kept {
  readonly words: Value;
  /** Still to be parsed. A picture that was not kept is not among its `files`, though an element names it. */
  readonly drawing: Value;
}

export interface PutOptions {
  /** Keeps the rest when a picture does not fit. The put still fails. @default false */
  readonly isPartFine?: boolean;
  /** Asked once more when pictures took their time: false leaves what is stored as it was. */
  readonly isWanted?: () => Promise<boolean>;
  /** Whose draft this is. */
  readonly holder?: string;
  /** Pictures to be kept although the drawing does not show them. */
  readonly more?: Readonly<Record<string, DrawingFile>>;
}

/** What is written down of the pictures of a shelf, and of the parts of drawings too large for one value: each may be there, and is listed before it is, so that none is left behind unknown. */
interface List {
  readonly slots: readonly string[];
  /** Being taken off: may be there or not, and no drawing gets one of these again. */
  readonly going?: readonly string[];
  /** Another one with every change of the list, by which a shelf knows that nobody else changed it. */
  readonly stamp?: string;
  /** Whose the draft on the shelf is. */
  readonly holder?: string;
}

/**
 * Drawings in key-value storage that share their pictures. A value holds only so much, so each picture has a key of its
 * own, and never the key of one that a kept drawing shows: the single write of the drawing makes all of it visible at once.
 * The parts of a drawing too large for one value are kept as the pictures are.
 */
export interface Shelf {
  /** Runs once all that was asked for this shelf before has ended. The other calls belong inside. Rejects when the device goes silent: what had not begun is then not done. */
  inTurn<T>(run: () => Promise<T>): Promise<T>;
  /** What stands beside the drawing at `record`, of a large one only its texts and numbers; null when there is none. */
  words(record: string): Promise<Value | null>;
  get(record: string): Promise<Kept | null>;
  /** Writes the drawing in place of the one at `record`. Answers false when it was not wanted any more; throws `NotKept` when the device did not take all of it. */
  put(record: string, drawing: Drawing, words: Value, options?: PutOptions): Promise<boolean>;
  /** Takes off the drawing at `record` and leaves its pictures, for one that comes there soon. */
  removeWords(record: string): Promise<void>;
  /** `isDraft`: from then on the shelf's draft is nobody's. */
  remove(record: string, isDraft?: boolean): Promise<void>;
  /** Whose the draft on the shelf is. */
  holder(): Promise<string | undefined>;
}

/** The device takes 5 MiB in one value, and a letter may need three bytes. */
const LONGEST_PART = 1_500_000;
function partsOf(text: string): string[] {
  const parts: string[] = [];
  for (let at = 0; at < text.length; ) {
    let end = Math.min(at + LONGEST_PART, text.length);
    // Half of a letter written with two would be lost.
    if (end < text.length && (text.charCodeAt(end - 1) & 0xfc00) === 0xd800) end--;
    parts.push(text.slice(at, end));
    at = end;
  }
  return parts;
}

const isSameFile = (a: DrawingFile, b: DrawingFile) => a === b || (a.dataURL === b.dataURL && a.mimeType === b.mimeType);

/** `records`: the keys of all drawings on the shelf. */
export function shelfOf(device: HuapingStorage, name: string, records: readonly string[]): Shelf {
  const storage = noticing(device, () => lineOf(name));
  // Not under the app's own prefix, where it may list its drawings.
  const listKey = `huaping:pictures:${name}`;
  const pictureKey = (slot: string) => `huaping:picture:${name}:${encodeURIComponent(slot)}`;
  /** The pictures as this shelf read or wrote them, and where. One that is not sure is looked at before a drawing counts on it. */
  const known = new Map<string, { readonly slot: string; file: DrawingFile; isSure: boolean }>();
  /** The list as this shelf last wrote or checked it: under any other, a picture it knows may be gone. */
  let trusted: string | undefined;

  const listed = async (): Promise<List> => {
    const list = await storage.get(listKey);
    return isValue(list) && Array.isArray(list.slots) ? (list as unknown as List) : { slots: [] };
  };
  const put = async (what: string, at: string, value: unknown) => {
    try {
      await storage.set(at, value);
    } catch (error) {
      throw Object.assign(new NotKept(`${what} could not be kept on the device: ${error instanceof Error ? error.message : String(error)}`), { cause: error });
    }
  };
  /** As long before pictures are taken off as after, so that a full device can still get rid of them. */
  const list = async ({ slots, going = [], holder }: List) => {
    const stamp = newId();
    await put('The list of pictures', listKey, { slots, going, stamp, ...(holder === undefined ? {} : { holder }) });
    trusted = stamp;
  };
  /** Takes pictures off, listed as going first: one half taken off must never be taken for one that is there. */
  const takeOff = async (slots: readonly string[], left: List) => {
    const isGoing = new Set(slots);
    const isLast = !left.slots.length && left.holder === undefined;
    for (const [id, { slot }] of known) if (isGoing.has(slot)) known.delete(id);
    if (slots.length)
      await list({ ...left, going: slots }).catch(error => {
        // On a device that takes nothing at all, no list is as good when no drawing is left.
        if (!isLast) throw error;
        return storage.delete(listKey);
      });
    const stuck = [...slots];
    try {
      for (const slot of slots) {
        await storage.delete(pictureKey(slot));
        stuck.shift();
      }
    } catch (error) {
      // Without a list nobody would know of them any more.
      if (isLast) await list({ ...left, going: stuck });
      throw error;
    }
    await (isLast ? storage.delete(listKey) : list({ ...left, going: [] }));
  };
  const slotsOf = (value: Value | null) => (value && isValue(value.pictures) ? (value.pictures as Readonly<Record<string, string>>) : {});
  const partsAt = (value: Value | null) => (value && Array.isArray(value.parts) ? (value.parts as readonly string[]) : []);
  const usedBy = (value: Value | null) => [...Object.values(slotsOf(value)), ...partsAt(value)];

  /** Takes off the pictures that no drawing on the shelf shows. */
  const sweep = async (written: string, slots: readonly string[]) => {
    const was = await listed();
    const { going = [] } = was;
    const used = new Set(slots);
    if (!going.length && was.slots.every(slot => used.has(slot))) return;
    for (const record of records) if (record !== written) for (const slot of usedBy(await shelf.words(record))) used.add(slot);
    const unused = [...was.slots.filter(slot => !used.has(slot)), ...going];
    if (unused.length) await takeOff(unused, { ...was, slots: was.slots.filter(slot => used.has(slot)) });
  };

  const shelf: Shelf = {
    inTurn<T>(run: () => Promise<T>) {
      const line = lineOf(name);
      return new Promise<T>((resolve, reject) => {
        let isGivenUp = false;
        const giveUp = (error: Error) => {
          isGivenUp = true;
          line.waiting.delete(giveUp);
          reject(error);
        };
        if (line.silence) return reject(line.silence);
        line.waiting.add(giveUp);
        const ended: Promise<void> = line.last
          .then(() => (isGivenUp ? undefined : run().then(resolve, reject)))
          .finally(() => {
            line.waiting.delete(giveUp);
            if (line.last === ended) lines.delete(name);
          });
        line.last = ended;
      });
    },
    async words(record) {
      const value = await storage.get(record);
      if (value === undefined || value === null) return null;
      if (!isValue(value) || !(isValue(value.drawing) || partsAt(value).length)) throw new Error(`"${record}" holds something else than a drawing.`);
      return value;
    },
    async get(record) {
      const stored = await shelf.words(record);
      if (!stored) return null;
      let value = stored;
      const texts: unknown[] = [];
      for (const slot of partsAt(stored)) texts.push(await storage.get(pictureKey(slot)));
      if (texts.length) {
        if (!texts.every(text => typeof text === 'string')) throw new Error(`A part of "${record}" is not there.`);
        value = { ...stored, ...JSON.parse(texts.join('')) };
      }
      const files: Record<string, DrawingFile> = {};
      for (const [id, slot] of Object.entries(slotsOf(value))) {
        const file = (await storage.get(pictureKey(slot))) as DrawingFile | null | undefined;
        if (!isValue(file)) continue;
        files[id] = file;
        known.set(id, { slot, file, isSure: true });
      }
      return { words: value, drawing: { ...(value.drawing as Value), files } };
    },
    async put(record, drawing, words, { isPartFine = false, isWanted, holder: next, more = {} } = {}) {
      const was = await listed();
      const names = new Set([...was.slots, ...(was.going ?? [])]);
      const isThere = new Set(was.slots);
      const isTrusted = was.stamp !== undefined && was.stamp === trusted;
      const pictures: Record<string, string> = {};
      const fresh: { readonly id: string; readonly slot: string; readonly file: DrawingFile }[] = [];
      for (const [id, file] of Object.entries({ ...more, ...filesShown(drawing) })) {
        const kept = known.get(id);
        if (kept && isThere.has(kept.slot) && isSameFile(kept.file, file)) {
          const stored = isTrusted && kept.isSure ? file : ((await storage.get(pictureKey(kept.slot))) as DrawingFile | null | undefined);
          if (isValue(stored) && isSameFile(stored, file)) {
            Object.assign(kept, { file, isSure: true });
            pictures[id] = kept.slot;
            continue;
          }
        }
        let slot = id;
        for (let n = 2; names.has(slot); n++) slot = `${id}~${n}`;
        names.add(slot);
        fresh.push({ id, slot, file });
      }
      let body: Value = { ...words, drawing: { ...fileOf(drawing), files: {} } };
      const text = JSON.stringify(body);
      const parts = text.length > LONGEST_PART ? partsOf(text).map(part => ({ slot: newId(), part })) : [];
      if (parts.length) body = { ...Object.fromEntries(Object.entries(words).filter(([, word]) => typeof word !== 'object')), parts: parts.map(({ slot }) => slot) };
      if (!isTrusted) for (const [id, kept] of known) if (!(id in pictures)) kept.isSure = false;
      const holder = next ?? was.holder;
      let failure: unknown = null;
      let isWhole = true;
      try {
        if (fresh.length || parts.length || holder !== was.holder) await list({ slots: [...was.slots, ...[...fresh, ...parts].map(({ slot }) => slot)], going: was.going, holder });
        else trusted = was.stamp;
      } catch (error) {
        // A draft that does not say whose it is could be written over by another window.
        if (holder !== was.holder || parts.length) throw error;
        failure = error;
      }
      // One that is not listed could never be taken off again.
      const isListed = failure === null;
      for (const { id, slot, file } of fresh) {
        try {
          if (!isListed) throw failure;
          await put('A picture', pictureKey(slot), file);
          known.set(id, { slot, file, isSure: true });
          pictures[id] = slot;
        } catch (error) {
          failure ??= error;
          isWhole = false;
        }
      }
      if (!isWhole && !isPartFine) throw failure;
      for (const { slot, part } of parts) await put('A part of the drawing', pictureKey(slot), part);
      if ((fresh.length || parts.length) && isWanted && !(await isWanted())) return false;
      try {
        await put('The drawing', record, { ...body, pictures });
      } catch (error) {
        throw failure ?? error;
      }
      // What is left over is still listed, and goes with the next write.
      await sweep(record, [...Object.values(pictures), ...parts.map(({ slot }) => slot)]).catch(error => report(`pictures that "${name}" no longer shows could not be taken off the device`, error));
      if (!isWhole) throw failure;
      return true;
    },
    removeWords: record => storage.delete(record),
    async remove(record, isDraft = false) {
      await storage.delete(record);
      await clearAfter(record, isDraft).catch(error => {
        throw Object.assign(new PicturesLeft(error instanceof Error ? error.message : String(error)), { cause: error });
      });
    },
    holder: async () => (await listed()).holder,
  };
  /** Takes off what only a removed drawing had. */
  const clearAfter = async (record: string, isDraft: boolean) => {
    const others = records.filter(other => other !== record);
    const left = await Promise.all(others.map(other => shelf.words(other)));
    const at = left.findIndex(value => value !== null);
    if (at >= 0) {
      await sweep(others[at], usedBy(left[at]));
      const { holder, ...rest } = await listed();
      if (isDraft && holder !== undefined) await (rest.slots.length || rest.going?.length ? list(rest) : storage.delete(listKey));
      return;
    }
    known.clear();
    const { slots, going = [] } = await listed();
    await takeOff([...slots, ...going], { slots: [] });
  };
  return shelf;
}
