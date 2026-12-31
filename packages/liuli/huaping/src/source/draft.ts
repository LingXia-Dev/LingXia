import { newId } from '../edit/create.ts';
import { emptyDrawing, fileOf, parseDrawing } from '../schema/parse.ts';
import type { Drawing, Problem } from '../schema/types.ts';
import { NotKept, PicturesLeft, type Shelf, shelfOf } from './keep.ts';
import type { Change, Pieces } from './net.ts';
import { report } from './report.ts';
import { after } from './signal.ts';
import type { HuapingStorage, Suggestion, SuggestionAnswer } from './types.ts';

export const draftKeyOf = (key: string) => `huaping:draft:${key}`;

/** An answer to a suggestion or a part of it, and the elements it was about. */
export interface Answered {
  readonly answer: SuggestionAnswer;
  readonly unmadeIds?: readonly string[];
  readonly ids: readonly string[];
}

/** A suggestion, and what its author had before them and made of it. */
export interface Waiting {
  readonly suggestion: Suggestion;
  readonly change: Change;
  /** What the person said to other parts of it. */
  readonly answered?: readonly Answered[];
}

/** What is kept of a source on the device. */
export interface Unsaved {
  /** Null when all of it is saved, and only suggestions wait. */
  readonly drawing: Drawing | null;
  /** The version it was drawn on. */
  readonly baseVersion: string;
  readonly waiting: readonly Waiting[];
  /** Prints of what was given to saves that have not said that it is stored: it may be, or come to be yet. */
  readonly sent: readonly string[];
}

export interface Draft extends Unsaved {
  readonly problems: readonly Problem[];
  /** When it was last written, in milliseconds since 1970. */
  readonly updatedAt: number;
}

const prints = new WeakMap<Drawing, string>();
/** A picture is named by what is in it, so a few of its letters are enough: to go through megabytes would hold Logic up. */
const SAMPLES = 512;
function sampled(files: Drawing['files']): Drawing['files'] {
  return Object.fromEntries(Object.entries(files).map(([id, file]) => {
    const data = String(file.dataURL ?? '');
    if (data.length <= SAMPLES) return [id, file];
    let letters = `${data.length}:`;
    for (let n = 0; n < SAMPLES; n++) letters += data[Math.floor((n * (data.length - 1)) / (SAMPLES - 1))];
    return [id, { ...file, dataURL: letters }];
  }));
}
/** Tells one drawing's content from another's in a few letters. */
export function printOf(drawing: Drawing): string {
  let print = prints.get(drawing);
  if (print) return print;
  // By element, as most stay the very same from one save to the next.
  const { elements, ...rest } = fileOf({ ...drawing, files: sampled(drawing.files) });
  print = hashOf([...(elements as readonly object[]).map(elementPrint), JSON.stringify(rest)].join());
  prints.set(drawing, print);
  return print;
}
const elementPrints = new WeakMap<object, string>();
function elementPrint(element: object): string {
  let print = elementPrints.get(element);
  if (print === undefined) elementPrints.set(element, (print = hashOf(JSON.stringify(element))));
  return print;
}
function hashOf(text: string): string {
  let [a, b] = [0xdeadbeef, 0x41c6ce57];
  for (let i = 0; i < text.length; i++) {
    const letter = text.charCodeAt(i);
    a = Math.imul(a ^ letter, 2654435761);
    b = Math.imul(b ^ letter, 1597334677);
  }
  a = Math.imul(a ^ (a >>> 16), 2246822507) ^ Math.imul(b ^ (b >>> 13), 3266489909);
  b = Math.imul(b ^ (b >>> 16), 2246822507) ^ Math.imul(a ^ (a >>> 13), 3266489909);
  return [text.length, a >>> 0, b >>> 0].map(each => each.toString(36)).join('-');
}

type Files = Drawing['files'];
/** A suggestion's own pictures go where those of the drawing do. */
const filesOf = (waiting: readonly Waiting[]): Files =>
  Object.assign({}, ...waiting.flatMap(({ suggestion }) => suggestion.ops.flatMap(op => (op.op === 'add-files' ? [op.files] : []))));
const packed = ({ suggestion, change: { was, is, hidden, locked, hides }, answered }: Waiting) => ({
  ...suggestion,
  ...(answered?.length ? { answered } : {}),
  ops: suggestion.ops.map(op => (op.op === 'add-files' ? { op: op.op, ids: Object.keys(op.files) } : op)),
  change: { was: [...was], is: [...is], hidden, locked, hides: [...hides] },
});
function unpacked({ change, answered, ...suggestion }: ReturnType<typeof packed>, files: Files): Waiting {
  const pieces = (list: readonly (readonly [string, Pieces])[]) => new Map(list);
  const ops = suggestion.ops.map(op => ('ids' in op && op.op === 'add-files' ? { op: op.op, files: Object.fromEntries(op.ids.flatMap(id => (files[id] ? [[id, files[id]]] : []))) } : op)) as Suggestion['ops'];
  return { suggestion: { ...suggestion, ops }, ...(answered ? { answered } : {}), change: { was: pieces(change.was), is: pieces(change.is), hidden: change.hidden, locked: change.locked, hides: pieces(change.hides) } };
}

/** Keeps one source's draft on the device. A draft of another source that is open now, in a second window say, is neither written over nor taken off. */
export interface DraftKeeper {
  /** Drawings are saved on this device anyway, so a draft is worth its room only once that has failed. */
  readonly isSpare: boolean;
  /** Runs once what was asked for before has ended. The other calls belong inside. */
  inTurn<T>(run: () => Promise<T>): Promise<T>;
  /** The draft that is there, which is then this source's. Rejects when it cannot be read. */
  read(): Promise<Draft | null>;
  /** What a list says of the draft that is there, without reading the drawing; null when there is none. */
  glance(): Promise<{ readonly hasEdits: boolean; readonly suggestionCount: number } | null>;
  /** Throws `NotKept` when the device did not take all of it. */
  write(unsaved: Unsaved): Promise<void>;
  /** Whether the draft that is there is still the last this source read or wrote. */
  isThere(): Promise<boolean>;
  /** Calls back when another source in this Logic begins to write the draft or to take it off; `over` is when that has ended, however it did. */
  watch(changed: (over: Promise<void>) => void): () => void;
  /** Takes this source's draft off. Its pictures stay for a while, as the next change would write them all again. */
  drop(): Promise<void>;
  /** Takes off the pictures that such a draft left. */
  tidy(): Promise<void>;
  /** Takes off whatever draft is there. */
  discard(): Promise<void>;
  /** The same, and rejects as long as a picture of it is left. */
  remove(): Promise<void>;
}

/** On a drawing's options: the draft kept beside the drawing itself, which shares its pictures. */
export const DRAFT = Symbol('huaping.draft');

/** How long the pictures of a draft that is gone wait for the next one. */
const PICTURES_STAY_MS = 60_000;

type Watcher = (over: Promise<void>) => void;
/** By draft, those who want to hear of what others do to it. */
const watchers = new Map<string, Set<Watcher>>();

export function draftOn(shelf: Shelf, record: string, isSpare: boolean): DraftKeeper {
  /** The names of the draft as this source read or wrote it. Each write gives it a new one, so that a window that read it knows when it went on without that window. */
  let mine: readonly string[] = [];
  let hasDraft = false;
  let own: Watcher | null = null;
  /** Pictures are left of a draft that is gone. */
  let hasLeft = false;
  let hasPictures = false;
  let stay = () => {};
  /** Changes the draft; the others hear of it before, as nobody knows how far it is while it goes on. */
  const changing = async (change: () => Promise<unknown>) => {
    const made = change();
    const over = made.then(() => {}, () => {});
    for (const changed of [...(watchers.get(record) ?? [])]) if (changed !== own) changed(over);
    await made;
  };
  const isMine = (holder: string | undefined) => holder === undefined || mine.includes(holder);
  const gone = () =>
    changing(() => shelf.remove(record, true).catch(error => {
      if (!(error instanceof PicturesLeft)) throw error;
      report('pictures of a draft could not be taken off the device', error);
    }));
  const tidy = async () => {
    // Another window may have a draft there by now.
    if (!hasLeft || hasDraft || !isMine(await shelf.holder()) || (await shelf.words(record))) return;
    hasLeft = false;
    stay();
    await gone();
  };
  return {
    isSpare,
    inTurn: shelf.inTurn,
    tidy,
    async read() {
      const holder = await shelf.holder();
      const kept = await shelf.get(record);
      mine = holder === undefined ? [] : [holder];
      if (!kept) {
        // The app ended before the pictures of a draft that was saved were taken off.
        if (!isSpare && holder !== undefined) await gone();
        return null;
      }
      const { drawing, problems } = parseDrawing(kept.drawing);
      if (!drawing) throw new Error(problems[0].message);
      const { baseVersion, isSaved, suggestions = [], sent = [], updatedAt } = kept.words;
      const waiting = (suggestions as ReturnType<typeof packed>[]).map(each => unpacked(each, kept.drawing.files as Files));
      hasDraft = true;
      hasPictures = Object.keys(kept.drawing.files as Files).length > 0;
      return { drawing: isSaved ? null : drawing, problems, baseVersion: String(baseVersion), waiting, sent: sent as readonly string[], updatedAt: Number(updatedAt) };
    },
    async glance() {
      const words = await shelf.words(record);
      return words && { hasEdits: !words.isSaved, suggestionCount: Number(words.suggestionCount ?? 0) };
    },
    async write({ drawing, baseVersion, waiting, sent }) {
      const holder = await shelf.holder();
      if (!isMine(holder)) throw new NotKept('The draft on this device is that of another window with the same drawing.');
      const next = newId();
      mine = holder === undefined ? [next] : [holder, next];
      hasDraft = true;
      hasPictures = Object.keys({ ...drawing?.files, ...filesOf(waiting) }).length > 0;
      const words = { baseVersion, updatedAt: Date.now(), ...(drawing ? {} : { isSaved: true }), ...(waiting.length ? { suggestions: waiting.map(packed), suggestionCount: waiting.length } : {}), ...(sent.length ? { sent } : {}) };
      await changing(() => shelf.put(record, drawing ?? emptyDrawing(), words, { isPartFine: true, holder: next, more: filesOf(waiting) }));
    },
    // A device may say that it did not take the draft off although it did, so the draft itself is looked for too.
    isThere: async () => mine.length > 0 && (await shelf.holder()) === mine[mine.length - 1] && (await shelf.words(record)) !== null,
    watch(changed) {
      own = changed;
      const all = watchers.get(record) ?? new Set();
      watchers.set(record, all.add(changed));
      return () => {
        all.delete(changed);
        if (!all.size && watchers.get(record) === all) watchers.delete(record);
      };
    },
    async drop() {
      if (!hasDraft || !isMine(await shelf.holder())) return;
      const isLeaving = hasPictures && !isSpare;
      if (isLeaving) await changing(() => shelf.removeWords(record));
      else await gone();
      hasDraft = false;
      hasLeft = isLeaving;
      stay();
      if (hasLeft) stay = after(PICTURES_STAY_MS, () => void shelf.inTurn(tidy).catch(error => report('pictures of a draft could not be taken off the device', error)));
    },
    discard: gone,
    remove: () => changing(() => shelf.remove(record, true)),
  };
}

export function draftOf(storage: HuapingStorage, key: string): DraftKeeper {
  const record = draftKeyOf(key);
  return draftOn(shelfOf(storage, record, [record]), record, false);
}
