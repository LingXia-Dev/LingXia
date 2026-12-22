import type { FilePolicy, JinshuRegistry } from '../schema/types.ts';
import type { JinshuSource, JinshuSourceState } from './types.ts';

/** What the package's own modules use on a source beyond its public methods. */
export interface SourceInternals {
  readonly registry: JinshuRegistry;
  readonly filePolicy?: FilePolicy;
  readonly agentSave: 'confirm' | 'allow' | 'deny';
  /** Restores an unsaved draft from `storage`; false when none is kept. */
  restoreDraft(): Promise<boolean>;
  load(): Promise<JinshuSourceState>;
  /** The person left the document: an auto-saving draft saves now, with the text open editors hold. */
  saveOnLeave(): void;
  /** Blocks the app marks as the person's focus, beside those open editors report. */
  setFocus(blockIds: readonly string[]): void;
}

/** Where a source keeps the unsaved draft of document `key` in its `storage`. */
export const draftStorageKeyOf = (key: string) => `jinshu:draft:${key}`;

const table = new WeakMap<JinshuSource, SourceInternals>();

export function attachInternals(source: JinshuSource, internals: SourceInternals): void {
  table.set(source, internals);
}

export function internals(source: JinshuSource): SourceInternals {
  const found = table.get(source);
  if (!found) throw new Error('Not a Jinshu source: make it with createJinshuSource or createJinshuSources');
  return found;
}
