import { newBlockId } from '../schema/helpers.ts';
import { isObject } from './check.ts';
import type { JinshuDraftStorage, JinshuMissingReason, JinshuSourceOptions, SaveAnswer } from './types.ts';

/** The part of `FileHandle` that a source uses; a `FileHandle` fits as it is. */
export interface JinshuFile {
  /** Its file name. */
  readonly name: string;
  /** Returns the current version and whether the file is writable. */
  stat(): Promise<{ readonly version: string; readonly writable: boolean }>;
  /** Its text, and the version that is. */
  readText(): Promise<{ readonly text: string; readonly version: string; readonly writable: boolean }>;
  /** Writes it, unless the file is another than `baseVersion` by now. */
  write(data: string, options: { readonly baseVersion: string }): Promise<{ readonly outcome: 'saved' | 'conflict'; readonly version: string }>;
}

/** Why a file call failed for good, if it did: the file is gone, or the app cannot reach it. */
export function missingReasonOf(error: unknown): JinshuMissingReason | undefined {
  if (!error || typeof error !== 'object') return undefined;
  const { code, reason } = error as { code?: unknown; reason?: unknown };
  // A handle the host evicted or forgot: the file may well exist.
  if (reason === 'accessRevoked' || reason === 'handleForgotten') return 'access-revoked';
  return code === 'E_NOT_FOUND' ? 'not-found' : undefined;
}

function isFileTooLargeError(err: unknown): boolean {
  if (!err || typeof err !== 'object') return false;
  const { reason } = err as { reason?: unknown };
  return reason === 'fileTooLarge';
}

/**
 * The options of a source that opens and saves a Markdown file the person picked, by itself. What a file does not say stands
 * beside them: `{ ...fileSourceOptions(file), storage: lx.storage, saveAs }`.
 */
export function fileSourceOptions(file: JinshuFile): JinshuSourceOptions {
  return {
    saveMode: 'auto',
    format: 'markdown',
    label: file.name,
    async load() {
      try {
        const { text, version, writable } = await file.readText();
        return { text, version, readOnly: !writable };
      } catch (err) {
        if (isFileTooLargeError(err)) {
          throw new Error('File is too large to edit (16 MiB limit)');
        }
        throw err;
      }
    },
    async getVersion() {
      try {
        const { version, writable } = await file.stat();
        return { version, readOnly: !writable };
      } catch (err) {
        const reason = missingReasonOf(err);
        if (reason) return { missing: reason };
        throw err;
      }
    },
    async save({ text, baseVersion }): Promise<SaveAnswer> {
      const written = await file.write(text, { baseVersion });
      if (written.outcome === 'saved') return { status: 'saved', version: written.version };
      // Read as one: the file may have changed again since the write was refused.
      const remote = await file.readText();
      return { status: 'conflict', remoteText: remote.text, remoteVersion: remote.version };
    },
  };
}

/** By storage: a look and the write that follows it are one step. */
const turns = new WeakMap<JinshuDraftStorage, Promise<unknown>>();

/**
 * The options of a source whose document stays on the device: kept in `storage`, `lx.storage` say, under `key`, and saved by
 * itself. Its unsaved draft lies beside it, so `key` is all that has to be its own. What nothing was saved for yet is a new document. `documents.remove` deletes all of it.
 * What else it takes stands beside: `{ ...deviceSourceOptions(lx.storage, key), template }`.
 */
export function deviceSourceOptions(storage: JinshuDraftStorage, key: string): JinshuSourceOptions {
  const kept = async (): Promise<{ readonly text: string; readonly version: string } | null> => {
    const found = await storage.get(key);
    if (found === null || found === undefined) return null;
    if (!isObject(found) || typeof found.text !== 'string' || typeof found.version !== 'string') throw new TypeError(`Jinshu: what \`storage\` has as "${key}" is no document: that key belongs to something else.`);
    return { text: found.text, version: found.version };
  };
  const inTurn = <T>(run: () => Promise<T>): Promise<T> => {
    const turn = (turns.get(storage) ?? Promise.resolve()).then(run);
    turns.set(storage, turn.catch(() => {}));
    return turn;
  };
  // Two documents that are opened by the same key each have their own draft.
  const draftKey = (name: string) => `${key}#${name}`;
  return {
    saveMode: 'auto',
    storage: { get: name => storage.get(draftKey(name)), set: (name, value) => storage.set(draftKey(name), value), delete: name => storage.delete(draftKey(name)) },
    load: async () => (await kept()) ?? { text: '', version: '' },
    save: ({ text, baseVersion }) => inTurn(async (): Promise<SaveAnswer> => {
      const now = await kept();
      if ((now?.version ?? '') !== baseVersion) return now ? { status: 'conflict', remoteText: now.text, remoteVersion: now.version } : { status: 'missing' };
      // Not only a number: two that count on from the same version must not end with the same one.
      const version = `${(parseInt(baseVersion, 10) || 0) + 1}-${newBlockId('v')}`;
      await storage.set(key, { text, version });
      return { status: 'saved', version };
    }),
    remove: () => inTurn(async () => storage.delete(key)),
  };
}
