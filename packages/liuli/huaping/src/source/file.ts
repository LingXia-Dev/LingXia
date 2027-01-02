import { newId } from '../edit/create.ts';
import { emptyDrawing } from '../schema/parse.ts';
import type { Drawing } from '../schema/types.ts';
import { DRAFT, draftOn } from './draft.ts';
import { shelfOf } from './keep.ts';
import type { HuapingAutoOptions, HuapingStorage, SaveAnswer } from './types.ts';

/** The part of `FileHandle` that a source uses; a `FileHandle` fits as it is. */
export interface HuapingFile {
  /** The label of the drawing. */
  readonly name: string;
  /** Returns the current version and whether the file is writable. */
  stat(): Promise<{ readonly version: string; readonly writable: boolean }>;
  /** Reads the text and the version it belongs to together. */
  readText(): Promise<{ readonly text: string; readonly version: string; readonly writable: boolean }>;
  /** Writes only over `baseVersion`. A different version gives `conflict`. */
  write(data: string, options: { readonly baseVersion: string }): Promise<{ readonly outcome: 'saved' | 'conflict'; readonly version: string }>;
}

/**
 * The options of a source that opens and saves a `.excalidraw` file the person picked, by itself. What a file does not say stands
 * beside them: `{ ...fileSourceOptions(file), storage: lx.storage, saveAs }`.
 *
 * A function is asked for the file at each use, and answers null when the app cannot reach it: the drawing then opens
 * from its draft, if there is one. Once it gives a file again, `refresh()` goes on with that one, unsaved work and all.
 */
export function fileSourceOptions(file: HuapingFile | (() => HuapingFile | null | undefined | Promise<HuapingFile | null | undefined>)): HuapingAutoOptions {
  let name = typeof file === 'function' ? undefined : file.name;
  const find = async () => {
    const found = typeof file === 'function' ? await file() : file;
    if (found) name = found.name;
    return found;
  };
  const lost = { missing: 'access-revoked' } as const;
  return {
    saveMode: 'auto',
    label: () => name,
    async getVersion() {
      const found = await find();
      if (!found) return lost;
      const { version, writable } = await found.stat();
      return { version, readOnly: !writable };
    },
    async load() {
      const found = await find();
      if (!found) return lost;
      const { text, version, writable } = await found.readText();
      return { text, version, readOnly: !writable };
    },
    async save({ text, baseVersion }): Promise<SaveAnswer> {
      const file = await find();
      if (!file) return { status: 'missing', reason: 'access-revoked' };
      const written = await file.write(text, { baseVersion });
      if (written.outcome === 'saved') return { status: 'saved', version: written.version };
      // Read as one: the file may have changed again since the write was refused.
      const remote = await file.readText();
      return { status: 'conflict', remoteText: remote.text, remoteVersion: remote.version };
    },
  };
}

/**
 * The options of a source whose drawing stays on the device: kept in `storage`, `lx.storage` say, under `key`, its
 * pictures under keys of their own, and saved by itself. A save that does not fit changes nothing of what is stored;
 * the source tries to keep a draft beside it. `drawings.remove` deletes all of it.
 * Give a new board a starting drawing with `{ ...deviceSourceOptions(lx.storage, key), template }`.
 */
export function deviceSourceOptions(storage: HuapingStorage, key: string): HuapingAutoOptions & { readonly storage: HuapingStorage } {
  const draft = `huaping:unsaved:${key}`;
  const shelf = shelfOf(storage, key, [key, draft]);
  const versionNow = async () => String((await shelf.words(key))?.version ?? '');
  const load = async () => {
    const kept = await shelf.get(key);
    return kept ? { drawing: kept.drawing as unknown as Drawing, version: String(kept.words.version) } : { text: '', version: '' };
  };
  const conflict = async (): Promise<SaveAnswer> => {
    const now = await load();
    // Also when nothing is stored by now: the person can then still store theirs.
    return { status: 'conflict', remoteDrawing: now.drawing ?? emptyDrawing(), remoteVersion: now.version };
  };
  return {
    saveMode: 'auto',
    storage,
    load: () => shelf.inTurn(load),
    save: ({ drawing, baseVersion }) =>
      shelf.inTurn(async (): Promise<SaveAnswer> => {
        if ((await versionNow()) !== baseVersion) return conflict();
        // Not only a number: two that count on from the same version must not end with the same one.
        const version = `${(parseInt(baseVersion, 10) || 0) + 1}-${newId()}`;
        // Looked at again behind the pictures: a store may have writers that do not wait for each other.
        const isSaved = await shelf.put(key, drawing, { version }, { isWanted: async () => (await versionNow()) === baseVersion });
        return isSaved ? { status: 'saved', version } : conflict();
      }),
    remove: () => shelf.inTurn(() => shelf.remove(key)),
    ...{ [DRAFT]: draftOn(shelf, draft, true) },
  };
}
