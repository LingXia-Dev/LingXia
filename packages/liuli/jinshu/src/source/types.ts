import type {
  AnyJinshuOp,
  BlockSuggestion,
  CheckOptions,
  ConflictItem,
  FilePolicy,
  HistoryEntry,
  JinshuBlock,
  JinshuDocument,
  JinshuFormat,
  JinshuOp,
  JinshuRegistry,
  JinshuTemplate,
  OpBatch,
  Origin,
  Position,
  Problem,
  Suggestion,
} from '../schema/types.ts';
import type { AbortSignalLike } from './signal.ts';
import type { DocDelta } from './delta.ts';

/** A file as `lx.pick.media` and `lx.pick.file` return it, so an adapter passes it on unchanged. */
export interface PickedFile {
  readonly path: string;
  readonly name: string;
  /** Bytes. */
  readonly size: number;
  /** MIME type. */
  readonly type: string;
}

export type PickResult =
  | {
      readonly src: string;
      readonly name?: string;
      readonly poster?: string;
      readonly durationMs?: number;
      readonly width?: number;
      readonly height?: number;
      readonly mimeType?: string;
      readonly sizeBytes?: number;
    }
  | { readonly file: PickedFile };

/**
 * How the editor gets media. The app owns the choice: a project's asset library, the system
 * picker (`lx.pick.media`), a recorder. Without an adapter the editor offers no media entries.
 */
export interface JinshuMediaAdapter {
  /** Runs when the author asks to insert or replace media; `null` means they cancelled. */
  readonly pick: (request: {
    readonly kind: 'image' | 'video' | 'audio' | 'file';
    readonly replacing?: JinshuBlock;
  }) => Promise<PickResult | null>;
  /** Uploads a picked local file; the block shows the local file meanwhile. Without it, the local path is kept. */
  readonly upload?: (
    file: PickedFile,
    onProgress: (ratio: number) => void,
  ) => Promise<{
    readonly src: string;
    readonly poster?: string;
    readonly durationMs?: number;
    readonly width?: number;
    readonly height?: number;
    readonly mimeType?: string;
    readonly sizeBytes?: number;
  }>;
}

export type BeforeApplyResult =
  | { readonly accept: true; readonly ops?: readonly AnyJinshuOp[] }
  | { readonly reject: string };

export interface BeforeApplyContext {
  readonly origin: Origin;
  readonly block?: JinshuBlock;
  readonly doc: JinshuDocument;
}

export type BeforeApplyHook = (op: AnyJinshuOp, context: BeforeApplyContext) => BeforeApplyResult;

export type ValidateBatchHook = (
  nextDoc: JinshuDocument,
  previousDoc: JinshuDocument,
  context: { readonly origin: Origin; readonly batch: OpBatch },
) => readonly Problem[];

/** The stored document: parsed, or the file's text in the source's `format`. */
export type LoadResult =
  | { readonly doc: JinshuDocument; readonly version: string }
  | { readonly text: string; readonly version: string };

/** The draft serialized in the source's `format`, ready to write as a file. */
export interface SaveFile {
  readonly text: string;
}

export type SaveResult =
  | { readonly ok: true; readonly version: string }
  | ({ readonly ok: false; readonly conflict: true; readonly remoteVersion: string } & (
      | { readonly remoteDoc: JinshuDocument }
      | { readonly remoteText: string }
    ))
  | { readonly ok: false; readonly conflict?: false; readonly error: string };

export interface JinshuDraftStorage {
  get(key: string): Promise<unknown>;
  set(key: string, value: unknown): Promise<void>;
  remove(key: string): Promise<void>;
}

export interface JinshuSourceOptions extends CheckOptions {
  readonly key: string;
  readonly registry?: JinshuRegistry;
  readonly defaultDoc?: JinshuDocument;
  /** The stored file's text in `format`, instead of `defaultDoc`. */
  readonly defaultText?: string;
  readonly defaultVersion?: string;
  readonly load?: () => Promise<LoadResult>;
  /** `file` is the draft serialized in `format`: canonical JSON, or Markdown. */
  readonly save?: (doc: JinshuDocument, baseVersion: string, file: SaveFile) => Promise<SaveResult>;
  /** Optional local key-value storage (such as `lx.storage`) for automatic crash-recovery draft persistence. */
  readonly storage?: JinshuDraftStorage;
  readonly filePolicy?: FilePolicy;
  /** `auto` saves 1.5 s after the person stops editing, and at once when they leave (`saveOnLeave`); an agent's edit alone never saves. */
  readonly saveMode?: 'manual' | 'auto';
  readonly agentSave?: 'confirm' | 'allow' | 'deny';
  readonly template?: JinshuTemplate;
  readonly media?: JinshuMediaAdapter;
  readonly beforeApply?: BeforeApplyHook;
  readonly validateBatch?: ValidateBatchHook;
  /** Prompt-injection defense: force `rewrite` or >30% deletions by agents to `suggest`. @default true */
  readonly guardLargeAgentEdits?: boolean;
}

export interface JinshuSourceState {
  readonly key: string;
  readonly doc: JinshuDocument;
  readonly revision: number;
  readonly savedRevision: number;
  readonly baseVersion: string;
  readonly dirty: boolean;
  readonly saving: boolean;
  readonly saveStatus: 'saved' | 'dirty' | 'saving' | 'failed';
  readonly saveError?: string;
  readonly problems: readonly Problem[];
  readonly suggestions: readonly Suggestion[];
  readonly conflicts: readonly ConflictItem[];
  readonly history: readonly HistoryEntry[];
  readonly canUndo: boolean;
  readonly canRedo: boolean;
  readonly focusIds: readonly string[];
  readonly pendingAgentSave?: { readonly origin: Origin; readonly summary?: string };
  /** Pages showing this document now. */
  readonly viewers: number;
  readonly activities: readonly AgentActivity[];
}

/** A person's decision on something an agent asked for, recorded at the revision it was made. */
export type ReviewRecord =
  | { readonly revision: number; readonly kind: 'suggestion'; readonly suggestionId: string; readonly accepted: boolean }
  | { readonly revision: number; readonly kind: 'save'; readonly origin: Origin; readonly accepted: boolean }
  | { readonly revision: number; readonly kind: 'stop'; readonly origin: Origin }
  /** The person settled a save conflict: `theirs` replaced the draft, unsaved agent changes included, with the stored version. */
  | { readonly revision: number; readonly kind: 'conflict'; readonly resolution: 'mine' | 'theirs' | 'copy' }
  /** The person took back (or restored) one of an agent's direct changes; `origin` is that agent. */
  | { readonly revision: number; readonly kind: 'undone' | 'redone'; readonly origin: Origin; readonly batchId: string; readonly blockIds: readonly string[] };

export type AgentActivityKind = 'reading' | 'writing';

/** What an agent is doing in the document now, for the page's marker. */
export interface AgentActivity {
  readonly id: string;
  readonly origin: Origin;
  readonly kind: AgentActivityKind;
  /** Where; empty means the whole document. */
  readonly blockIds: readonly string[];
  /** Set while a `stream()` writes; Stop aborts it. Without it, Stop stops the origin's next edits. */
  readonly streamId?: string;
}

/** An agent's direct batch the page shows in its change bar: with "undo this change" in an editor. */
export interface AgentBatch {
  readonly batchId: string;
  readonly revision: number;
  readonly origin: Origin;
  readonly blockIds: readonly string[];
  /** Landed while no page showed the document. */
  readonly away?: true;
}

export interface ForAgentOptions {
  readonly since?: number;
  readonly range?: { readonly from?: string; readonly to?: string };
  readonly search?: string;
  /** @default false */
  readonly outline?: boolean;
  /** The reader; a stop the person gave it is reported once and cleared. */
  readonly origin?: Origin;
}

export interface ForAgentResult {
  readonly revision: number;
  readonly title: string;
  readonly view: string;
  readonly focusIds: readonly string[];
  readonly reviews: readonly ReviewRecord[];
  /** Suggestion ids still waiting for the person. */
  readonly pending: readonly string[];
  /** An agent's save request still waiting for the person. */
  readonly saveWaiting: boolean;
  /** A save conflict still waiting for the person; nothing saves until they settle it. */
  readonly conflictWaiting: boolean;
  /** The person stopped this reader's edits since it last read. */
  readonly stopped?: true;
  readonly format: JinshuFormat;
}

export interface JinshuStream {
  readonly streamId: string;
  push(chunk: string): { readonly blocks: readonly JinshuBlock[]; readonly problems: readonly Problem[] };
  finish(): { readonly revision: number; readonly batchId?: string; readonly problems: readonly Problem[] };
  abort(): { readonly suggestion?: BlockSuggestion };
}

// ============================================================================
// GPU Bridge Channel Protocol
// ============================================================================

/** What a page's channel serves: both show agent changes as they land; an editor takes the ones made while no editor was open, with undo, and a reader the ones made while no page was open. */
export type ChannelRole = 'editor' | 'reader';

/** The parameters a page opens its channel with. */
export interface ChannelParams {
  readonly doc?: string;
  readonly have?: number;
  readonly role?: ChannelRole;
}

export interface SnapshotPolicy {
  readonly filePolicy?: FilePolicy;
  /** @default false */
  readonly hasMedia?: boolean;
  /** Pasted and dropped files become blocks: the source uploads them, so a document never keeps a session-only path. @default false */
  readonly takesFiles?: boolean;
  readonly format?: JinshuFormat;
  /** The source saves on its own (`saveMode: 'auto'`), so the editor shows where saving stands, not a Save button. @default false */
  readonly autoSave?: boolean;
}

export type ChannelReviewAction = 'accept' | 'reject' | 'accept-all' | 'reject-all';
export type ChannelHistoryAction = 'undo' | 'redo' | 'undo-batch';
export type ChannelSaveAction = 'save' | 'confirm-agent-save' | 'cancel-agent-save' | 'resolve-conflict';
export type ConflictResolution = 'mine' | 'theirs' | 'copy';
export type ChannelMediaAction = 'pick' | 'upload' | 'files';
export type ChannelMediaKind = 'image' | 'video' | 'audio' | 'file';

export type ChannelClientMessage =
  | { readonly t: 'open'; readonly doc: string; readonly have?: number; readonly role?: ChannelRole }
  | { readonly t: 'ops'; readonly batch: OpBatch }
  | { readonly t: 'focus'; readonly blockIds: readonly string[] }
  | { readonly t: 'review'; readonly action: ChannelReviewAction; readonly suggestionId?: string }
  | { readonly t: 'history'; readonly action: ChannelHistoryAction; readonly batchId?: string }
  | {
      readonly t: 'save';
      readonly action: ChannelSaveAction;
      readonly resolution?: ConflictResolution;
      /** With `save`: answered by a `save-result` with the same id once that save finishes. */
      readonly requestId?: string;
    }
  | { readonly t: 'stream-abort'; readonly streamId: string }
  /** The person stops an agent writing without a stream: its next edits are refused until it reads again. */
  | { readonly t: 'stop-agent'; readonly originId: string }
  /** The person is typing in a field whose text is not in the document yet. */
  | { readonly t: 'typing' }
  /** Asks for the draft as the file `save` would write it. */
  | { readonly t: 'file' }
  | {
      readonly t: 'media';
      /** `files`: pasted or dropped files, already copies in the app's temp storage, go in as media blocks. */
      readonly action: ChannelMediaAction;
      readonly kind?: ChannelMediaKind;
      readonly at?: Position;
      readonly replacingId?: string;
      readonly tempPath?: string;
      readonly files?: readonly { readonly path: string; readonly type: string; readonly name?: string; readonly size: number }[];
    };

export type StreamStatus = 'streaming' | 'done' | 'aborted';

export type ChannelServerMessage =
  | { readonly t: 'snapshot'; readonly revision: number; readonly doc: JinshuDocument; readonly policy?: SnapshotPolicy }
  /** After the first snapshot: what changed since the copy sent at `base`, patched by block id. */
  | ({ readonly t: 'delta'; readonly revision: number; readonly base: number } & DocDelta)
  | { readonly t: 'suggestions'; readonly suggestions: readonly Suggestion[] }
  | { readonly t: 'stream'; readonly streamId: string; readonly origin: Origin; readonly at: Position; readonly blocks: readonly JinshuBlock[]; readonly status: StreamStatus }
  | { readonly t: 'activity'; readonly activities: readonly AgentActivity[] }
  | { readonly t: 'agent-batches'; readonly batches: readonly AgentBatch[] }
  | { readonly t: 'conflicts'; readonly conflicts: readonly ConflictItem[] }
  | { readonly t: 'history'; readonly entries: readonly HistoryEntry[]; readonly canUndo: boolean; readonly canRedo: boolean }
  | { readonly t: 'save-request'; readonly origin: Origin; readonly summary?: string }
  /** Where saving stands; sent on open and whenever it changes, so a page needs no flags of its own. */
  | { readonly t: 'save-state'; readonly dirty: boolean; readonly saveStatus: JinshuSourceState['saveStatus']; readonly saveError?: string }
  /** The save a `save` message with `requestId` asked for has finished; not ok on a conflict or failure. */
  | { readonly t: 'save-result'; readonly requestId: string; readonly ok: boolean }
  | { readonly t: 'upload-progress'; readonly blockId: string; readonly ratio: number }
  | { readonly t: 'ack'; readonly revision: number; readonly batchId: string }
  | { readonly t: 'file'; readonly revision: number; readonly text: string }
  /** Auto-save is due: put the text being typed into the document. */
  | { readonly t: 'flush' }
  | { readonly t: 'reject'; readonly batchId: string; readonly problems: readonly Problem[]; readonly snapshot?: JinshuDocument; readonly revision?: number };

export interface MinimalChannelEndpoint {
  send(payload: ChannelServerMessage): void;
  close?(code?: string, reason?: string): void;
  on(event: 'data', handler: (payload: ChannelClientMessage) => void): () => void;
  on(event: 'close', handler: (info: { code: string; reason: string }) => void): () => void;
}

export interface JinshuSource {
  readonly key: string;
  readonly registry: JinshuRegistry;
  readonly filePolicy?: FilePolicy;
  readonly format: JinshuFormat;
  readonly agentSave: 'confirm' | 'allow' | 'deny';
  getState(): JinshuSourceState;
  load(): Promise<JinshuSourceState>;
  save(): Promise<SaveResult>;
  /**
   * The person left the document: its page hid or its editor closed. With `saveMode: 'auto'`, a dirty
   * draft saves now instead of after the pause, with the text open editors still hold; otherwise nothing.
   */
  saveOnLeave(): void;
  /** The draft as the file `save` would write it now; a Markdown file keeps the bytes of untouched blocks. */
  file(): SaveFile;
  /** Restores an unsaved crash-recovery draft from `options.storage` if one exists. */
  restoreDraft(): Promise<boolean>;
  apply(batch: OpBatch): { readonly revision: number; readonly batchId: string; readonly problems: readonly Problem[]; readonly suggestionId?: string };
  undo(batchId?: string, origin?: Origin, options?: {
    /** @default false */
    readonly force?: boolean;
  }): { readonly revision: number; readonly problems: readonly Problem[] };
  redo(origin?: Origin): { readonly revision: number; readonly problems: readonly Problem[] };
  acceptSuggestion(suggestionId: string, humanOrigin?: Origin): { readonly revision: number; readonly problems: readonly Problem[] };
  rejectSuggestion(suggestionId: string): { readonly revision: number; readonly problems: readonly Problem[] };
  acceptAllSuggestions(humanOrigin?: Origin): { readonly revision: number; readonly problems: readonly Problem[] };
  rejectAllSuggestions(): { readonly revision: number; readonly problems: readonly Problem[] };
  setFocus(blockIds: readonly string[]): void;
  requestSave(origin: Origin, summary?: string): Promise<{
    readonly saved: boolean;
    /** @default false */
    readonly pendingConfirmation?: boolean;
    readonly problems: readonly Problem[];
  }>;
  confirmAgentSave(): Promise<SaveResult>;
  cancelAgentSave(): void;
  resolveConflict(resolution: ConflictResolution): Promise<SaveResult | null>;
  stream(options: { readonly at: Position; readonly origin: Origin; readonly mode?: 'direct' | 'suggest' }): JinshuStream;
  forAgent(options?: ForAgentOptions): ForAgentResult;
  /** Resolves once the revision passes `since` (an edit or a review), or when `signal` aborts. */
  waitForChange(since: number, signal: AbortSignalLike): Promise<void>;
  /** Shows what an agent is doing; a mark without a stream clears itself a few seconds after it is set. */
  setActivity(activity: AgentActivity | null, originId?: string): void;
  /** Stops an agent: aborts its stream, or refuses its edits until it reads again (`forAgent({ origin })`). */
  stopAgent(originId: string): void;
  /** Serves a page's channel; `params` are what it opened with, its `role` included. */
  serve(channel: MinimalChannelEndpoint, params?: ChannelParams): () => void;
  subscribe(listener: (state: JinshuSourceState) => void): () => void;
  close(): void;
}
