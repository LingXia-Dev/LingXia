import type { FilePolicy, JinshuRegistry, OpBatch, Origin } from '../schema/types.ts';
import type { Reading } from './reading.ts';
import type { PageChannel } from '@lingxia/logic';
import type { AgentEditResult, JinshuAgent, JinshuDraftStorage, JinshuSource } from './types.ts';

/** What the package's own modules use on a source beyond its public methods. */
export interface SourceInternals {
  readonly registry: JinshuRegistry;
  readonly filePolicy?: FilePolicy;
  readonly agentSave: 'confirm' | 'allow' | 'deny';
  readonly storage?: JinshuDraftStorage;
  /** Answers one page's channel. */
  serve(params: unknown, channel: PageChannel): void;
  /** Ends it, with its draft left on the device. */
  close(): void;
  /** Deletes the stored document with the app's `remove`, and ends this for good: what is here of it is gone, and nothing is written any more. Where that throws, all goes on. `onGone` runs before pages hear of it. */
  /** Whether the options have a `remove`, which `remove` calls. */
  readonly canRemove: boolean;
  remove(onGone: () => void): Promise<void>;
  hasEnded(): boolean;
  /** Whether a page may hold words that were not sent yet. */
  holdsPages(): boolean;
  /** For an app that closes: saves what can be saved and brings the draft on the device up to date. `handedOver` runs once every page sent all it had. */
  wrapUp(handedOver: () => void): Promise<void>;
  /** Settles once no save and no write of the draft is under way. */
  untilStill(): Promise<void>;
  /** Restores an unsaved draft from `storage`; false when none is kept. */
  restoreDraft(): Promise<boolean>;
  /** Runs `move` while nothing of the draft is being written. `isDue`: a later one waits to be; `gone()`: the device has none of it any more. */
  betweenWrites<T>(move: (draft: { isLatest(): boolean; isDue(): boolean; gone(): void }) => Promise<T>): Promise<T>;
  /** Shows the stored document; throws when there is none to show. */
  load(): Promise<void>;
  /** Applies a batch as whoever its `origin` names. */
  apply(batch: OpBatch): AgentEditResult;
  /** An agent known by more than its name: the host's conversation, and the app it came through. */
  agentAs(origin: Origin, reading?: Reading, view?: Reading): JinshuAgent;
  /** The person left the document: the text open editors hold joins the draft, and an auto-saving one saves now. */
  saveOnLeave(): void;
  /** Blocks the app marks as the person's focus, beside those open editors report. */
  setFocus(blockIds: readonly string[]): void;
}

/** Where a source keeps the unsaved draft of document `key` in its `storage`. */
export const draftStorageKeyOf = (key: string) => `jinshu:draft:${key}`;

/** What changed in it since it was last written whole. */
export const draftChangesKeyOf = (key: string) => `jinshu:draft-changes:${key}`;

/** Which source wrote them last. It is written before them, so a source that finds its own name there may write on. */
export const draftWriterKeyOf = (key: string) => `jinshu:draft-writer:${key}`;

const table = new WeakMap<JinshuSource, SourceInternals>();

export function attachInternals(source: JinshuSource, internals: SourceInternals): void {
  table.set(source, internals);
}

export function internals(source: JinshuSource): SourceInternals {
  const found = table.get(source);
  if (!found) throw new Error('Not a Jinshu source: make it with createJinshuSources');
  return found;
}
