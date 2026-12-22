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
  JinshuProgress,
  Observation,
  JinshuRegistry,
  JinshuTemplate,
  OpBatch,
  Origin,
  Position,
  Problem,
  Suggestion,
} from '../schema/types.ts';
import type { PageChannel } from '@lingxia/logic';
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
  /** Runs when the author asks to insert or replace media; `null` means they canceled. */
  readonly pick: (request: {
    readonly kind: 'image' | 'video' | 'audio' | 'file';
    readonly replacing?: JinshuBlock;
  }) => Promise<PickResult | null>;
  /** Uploads a picked local file; a new block shows the local file meanwhile, a replaced one its old file until this lands. Without it, the local path is kept. */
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
  | {
      readonly doc: JinshuDocument;
      readonly version: string;
      /** @default false */
      readonly readOnly?: boolean;
    }
  | {
      readonly text: string;
      readonly version: string;
      /** @default false */
      readonly readOnly?: boolean;
    };

/** Why the stored file cannot be reached: it was deleted or moved, or access to it was lost. */
export type JinshuMissingReason = 'not-found' | 'access-revoked';

/** The stored file's version, read without its content. */
export type VersionResult =
  | {
      readonly version: string;
      /** @default false */
      readonly readOnly?: boolean;
      readonly missing?: never;
    }
  | {
      /** The stored file was deleted, moved, or had its access permanently revoked. */
      readonly missing: true;
      /** @default 'not-found' */
      readonly reason?: JinshuMissingReason;
    };

/** What `saveAs` is given: the current draft and its serialized text in the source's `format`. */
export interface JinshuSaveAsRequest {
  readonly doc: JinshuDocument;
  readonly text: string;
}

export type RefreshOutcome = 'current' | 'reloaded' | 'conflict' | 'missing' | 'failed';

/** The draft serialized in the source's `format`, ready to write as a file. */
export interface SaveFile {
  readonly text: string;
}

/** What `save` is given: the draft, its file in the source's `format`, and the version it was loaded from. */
export interface JinshuSaveRequest {
  readonly doc: JinshuDocument;
  /** The draft serialized in `format`: canonical JSON, or Markdown keeping the bytes of untouched blocks. */
  readonly text: string;
  readonly baseVersion: string;
}

export type SaveResult =
  | { readonly status: 'saved'; readonly version: string }
  | ({ readonly status: 'conflict'; readonly remoteVersion: string } & (
      | { readonly remoteDoc: JinshuDocument }
      | { readonly remoteText: string }
    ))
  | {
      readonly status: 'failed';
      readonly error: string;
      /** The storage's error code, e.g. `E_NOT_FOUND` when the file was deleted or moved. */
      readonly code?: string;
      /** The storage's error reason, e.g. `accessRevoked`. */
      readonly reason?: string;
    };

/** Local key-value storage for crash recovery: `lx.storage` fits as it is. */
/** Reading progress by document key; one store can serve every document. */
export interface JinshuProgressStore {
  load(key: string): JinshuProgress | undefined | Promise<JinshuProgress | undefined>;
  save(key: string, progress: JinshuProgress): unknown;
}

export interface JinshuDraftStorage {
  get(key: string): Promise<unknown>;
  set(key: string, value: any): Promise<void>;
  delete(key: string): Promise<void>;
}

export interface JinshuSourceOptions extends CheckOptions {
  readonly key: string;
  readonly registry?: JinshuRegistry;
  readonly defaultDoc?: JinshuDocument;
  /** The stored file's text in `format`, instead of `defaultDoc`. */
  readonly defaultText?: string;
  readonly defaultVersion?: string;
  readonly load?: () => Promise<LoadResult>;
  readonly save?: (request: JinshuSaveRequest) => Promise<SaveResult>;
  /** Human-readable name (e.g. `file.name`) shown in conflict and failure banners. */
  readonly label?: string;
  /** Lightweight stored-version probe without reading content; enables `refresh()`. */
  readonly getVersion?: () => Promise<VersionResult>;
  /**
   * Saves the current draft to a new destination ("Save as…" on conflict, failed save, read-only or
   * missing file). Resolves `{ saved: true }` once written, or `{ saved: false }` if the person
   * dismissed the dialog (leaving the conflict or dirty draft untouched).
   */
  readonly saveAs?: (request: JinshuSaveAsRequest) => Promise<{ readonly saved: boolean }>;
  /** Keeps an unsaved draft across a crash; `lx.storage` as it is. */
  readonly storage?: JinshuDraftStorage;
  /**
   * Where a reader's progress is kept. With it, a `JinshuView` on the channel resumes where the person
   * left off and reports what they read, with no `resume` or `onObserve` wiring in the page.
   */
  readonly progress?: JinshuProgressStore;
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

/**
 * Where saving stands: `dirty` has unsaved changes, `conflict` waits for the person to settle a newer
 * stored version (nothing saves meanwhile), `failed` keeps the draft and retries on the next edit.
 */
export type JinshuSaveStatus = 'saved' | 'dirty' | 'saving' | 'conflict' | 'failed';

export interface JinshuSourceState {
  readonly key: string;
  readonly format: JinshuFormat;
  readonly doc: JinshuDocument;
  readonly revision: number;
  readonly savedRevision: number;
  readonly baseVersion: string;
  /** Unsaved changes are anything but `saved`. */
  readonly saveStatus: JinshuSaveStatus;
  readonly saveError?: string;
  /** @default false */
  readonly readOnly?: boolean;
  /** @default false */
  readonly missing?: boolean;
  /** Set while `missing`: offer to open the file again when it is gone, to grant access again when that was lost. */
  readonly missingReason?: JinshuMissingReason;
  /** @default false */
  readonly canSaveAs?: boolean;
  readonly label?: string;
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
  /** @default false */
  readonly readOnly?: boolean;
  /** @default false */
  readonly canSaveAs?: boolean;
  readonly label?: string;
}

export type ChannelReviewAction = 'accept' | 'reject' | 'accept-all' | 'reject-all';
export type ChannelHistoryAction = 'undo' | 'redo' | 'undo-batch';
export type ChannelSaveAction = 'save' | 'save-as' | 'confirm-agent-save' | 'cancel-agent-save' | 'resolve-conflict';
export type ConflictResolution = 'mine' | 'theirs' | 'copy';
/** `retry` and `dismiss` answer an upload that failed for `blockId`: upload the same file again, or give it up. */
export type ChannelMediaAction = 'pick' | 'upload' | 'files' | 'retry' | 'dismiss';
export type ChannelMediaKind = 'image' | 'video' | 'audio' | 'file';

export type ChannelClientMessage =
  /** What a reader read, played and where it stopped; kept through the source's `progress` store. */
  | { readonly t: 'observe'; readonly events: readonly Observation[] }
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
      /** With `pick` or one file of its kind in `files`: the media block whose file is replaced in place. */
      readonly replacingId?: string;
      /** With `retry` or `dismiss`: the block whose upload failed. */
      readonly blockId?: string;
      readonly tempPath?: string;
      readonly files?: readonly { readonly path: string; readonly type: string; readonly name?: string; readonly size: number }[];
    };

export type StreamStatus = 'streaming' | 'done' | 'canceled';

export type ChannelServerMessage =
  /** A reader's progress as kept, sent to readers only when the source has a `progress` store. */
  | { readonly t: 'progress'; readonly progress?: JinshuProgress }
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
  | {
      readonly t: 'save-state';
      readonly saveStatus: JinshuSaveStatus;
      readonly saveError?: string;
      /** @default false */
      readonly missing?: boolean;
      /** Set while `missing`. */
      readonly missingReason?: JinshuMissingReason;
      /** `saveError` is from checking the stored version, not from saving. @default false */
      readonly checkFailed?: boolean;
    }
  /** A clean draft was replaced by the stored file another program changed. */
  | { readonly t: 'reloaded' }
  /** The save a `save` message with `requestId` asked for has finished; not ok on a conflict or failure. */
  | { readonly t: 'save-result'; readonly requestId: string; readonly ok: boolean }
  /**
   * A file uploading into `blockId`; ratio 1 once it landed, also for a replacement that needed no upload.
   * A replacement's local file is `previewSrc`, shown over the block: the document keeps the old file until it lands.
   */
  | {
      readonly t: 'upload-progress';
      readonly blockId: string;
      readonly ratio: number;
      readonly previewSrc?: string;
      /** The upload failed and the block keeps what it had, until a `retry` or `dismiss`. @default false */
      readonly failed?: boolean;
    }
  | { readonly t: 'ack'; readonly revision: number; readonly batchId: string }
  | { readonly t: 'file'; readonly revision: number; readonly text: string }
  /** Auto-save is due: put the text being typed into the document. */
  | { readonly t: 'flush' }
  | { readonly t: 'reject'; readonly batchId: string; readonly problems: readonly Problem[]; readonly snapshot?: JinshuDocument; readonly revision?: number };

/** A page's channel to a source, as a `syncDoc` action receives it. */
export type JinshuChannel = PageChannel<ChannelServerMessage, ChannelClientMessage>;

export interface ApplyResult {
  readonly revision: number;
  readonly batchId: string;
  readonly problems: readonly Problem[];
  /** The batch waits for review as this suggestion instead of landing. */
  readonly suggestionId?: string;
}

export interface EditResult {
  readonly revision: number;
  readonly problems: readonly Problem[];
}

/**
 * One document's draft in Logic. Its methods act as the person or the app; `agent(origin)` acts as
 * an agent. Pages reach it through `serve`; agent tools through `agent`.
 */
export interface JinshuSource {
  readonly key: string;
  readonly format: JinshuFormat;
  getState(): JinshuSourceState;
  subscribe(listener: (state: JinshuSourceState) => void): () => void;
  /** Applies a batch atomically with the batch's own origin; a failing op changes nothing. */
  apply(batch: OpBatch): ApplyResult;
  /** Undoes the person's last change, or one batch (an agent's included); refused when later edits overlap it, unless `force`. */
  undo(options?: {
    readonly batchId?: string;
    /** @default false */
    readonly force?: boolean;
  }): EditResult;
  redo(): EditResult;
  /** Accepts or rejects one suggestion, or all of them without an id. */
  review(action: 'accept' | 'reject', suggestionId?: string): EditResult;
  save(): Promise<SaveResult>;
  /** Saves the current draft to a new destination via `options.saveAs`. */
  saveAs(): Promise<{ readonly saved: boolean }>;
  /**
   * Probes `getVersion()` against `baseVersion` (waiting for any in-flight save first):
   * - `'current'`: version matches, or version changed while the loaded bytes match the saved base.
   * - `'reloaded'`: bytes changed and nothing is unsaved — reloads via `load()`, keeping block ids.
   * - `'conflict'`: bytes changed while work is unsaved — loads remote text into the version `ConflictItem`.
   * - `'missing'`: `getVersion()` reported `{ missing: true }` — stops auto-save retries.
   * - `'failed'`: `getVersion()` or `load()` threw a transient error — records `saveError`, never throws.
   */
  refresh(): Promise<RefreshOutcome>;
  /** Answers an agent's save request: saves, or records the refusal; `null` when none waits. */
  answerSaveRequest(accept: boolean): Promise<SaveResult | null>;
  /** Settles a save conflict: `mine` writes against `remoteVersion`, `theirs` drops the draft, `copy` invokes `saveAs`. */
  resolveConflict(resolution: ConflictResolution): Promise<SaveResult | null>;
  /** Loads the stored document again, replacing the draft. */
  reload(): Promise<JinshuSourceState>;
  /** The draft as the file `save` would write it now; a Markdown file keeps the bytes of untouched blocks. */
  file(): SaveFile;
  /** Acts as `origin`, an agent, for an app's own agent tools or streaming. */
  agent(origin: Origin): JinshuAgent;
  /** Stops an agent: aborts its stream, or refuses its edits until it reads again. */
  stopAgent(originId: string): void;
  /** Serves a page's channel; `params` are what the page opened it with. */
  serve(params: ChannelParams | undefined, channel: JinshuChannel): void;
  close(): void;
}

/** A source as one agent sees it: every edit carries its origin, and the person reviews what it asks. */
export interface JinshuAgent {
  readonly origin: Origin;
  /** The document as markup with ids, and what the person decided since `since`. */
  read(options?: Omit<ForAgentOptions, 'origin'>): ForAgentResult;
  /** Resolves once the revision passes `since` (an edit or a review), or when `signal` aborts. */
  waitForChange(since: number, signal: AbortSignalLike): Promise<void>;
  /** Applies ops read at revision `base`; `suggest` waits for review. */
  apply(ops: readonly AnyJinshuOp[], options: {
    readonly base: number;
    /** @default 'direct' */
    readonly mode?: 'direct' | 'suggest';
  }): ApplyResult;
  /** Writes blocks as markup arrives; one stream per document at a time. */
  stream(options: {
    readonly at: Position;
    /** @default 'direct' */
    readonly mode?: 'direct' | 'suggest';
  }): JinshuStream;
  /** Undoes this agent's last batch or `batchId`, or withdraws its pending suggestion with that id. */
  undo(batchId?: string): EditResult;
  /** Saves by the source's `agentSave`: at once, after the person confirms, or never. */
  requestSave(summary?: string): Promise<{
    readonly saved: boolean;
    /** @default false */
    readonly pendingConfirmation?: boolean;
    readonly problems: readonly Problem[];
  }>;
  /** Shows the person that this agent is reading or writing there; it clears itself shortly after, or at once with `null`. */
  activity(doing: AgentActivityKind | null, blockIds?: readonly string[]): void;
}
