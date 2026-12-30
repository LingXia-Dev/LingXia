// What goes between a page and its source. Both ends ship together, so none of it is public.
import type { TypedStop } from '../internal/typedMarkdown.ts';
import type { PageChannel } from '@lingxia/logic';
import type { DocumentDiff } from '../schema/diff.ts';
import type { AnyJinshuOp, FilePolicy, HistoryEntry, JinshuBlock, JinshuDocument, JinshuFormat, JinshuProgress, Observation, OpBatch, Origin, Position, Problem, Suggestion } from '../schema/types.ts';
import type { DocDelta, ListDelta } from './delta.ts';
import type { AgentActivity, AsideDraftAnswer, AsideReason, ConflictAnswer, DisplacedEditAnswer, DraftFailure, FailedUploadAnswer, JinshuMediaKind, JinshuMissingReason, JinshuSaveStatus, JinshuUnsaved, PickedFile, RestoredDraftAnswer, SaveRequestAnswer, SuggestionAnswer, WaitingItem, WouldDropAnswer } from './types.ts';

/** What a page's channel serves: both show agent changes as they land; an editor takes the ones made while no editor was open, with undo, and a reader the ones made while no page was open. */
export type ChannelRole = 'editor' | 'reader';

/** The parameters a page opens its channel with. */
export interface ChannelParams {
  readonly doc?: string;
  readonly role?: ChannelRole;
  readonly revision?: number;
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

export interface SnapshotPolicy {
  readonly filePolicy?: FilePolicy;
  /** @default false */
  readonly hasMedia?: boolean;
  /** The source has an `upload` handler for pasted and dropped files. @default false */
  readonly takesFiles?: boolean;
  readonly format?: JinshuFormat;
  /** The source saves on its own (`saveMode: 'auto'`), so the editor shows where saving stands, not a Save button. @default false */
  readonly autoSave?: boolean;
  /** @default false */
  readonly readOnly?: boolean;
  /** The app gave a `save`; without one the editor offers none and never says that the document is saved. @default false */
  readonly hasSave?: boolean;
  /** The app gave a `saveAs`. @default false */
  readonly hasSaveAs?: boolean;
  /** The apps an `lx:` link may open. @default none */
  readonly allowedLxApps?: readonly string[];
  /** The addresses a picture or other file may have. @default any that is safe to show */
  readonly allowedSrcSchemes?: readonly string[];
  readonly label?: string;
  /** What is unsaved is kept on the device, unless `save-state` says that it cannot be. @default false */
  readonly keepsDrafts?: boolean;
}

/** A caret in the source: `offset` characters into a section's text. */
export interface SourceCaret {
  readonly section: string;
  readonly offset: number;
}

/** A caret in a top-level block: `offset` characters into `words`, the text around it, which the block has `nth` times before. */
export interface BlockCaret {
  readonly id: string;
  readonly words: string;
  readonly nth: number;
  readonly offset: number;
}

/** A caret in a top-level block's source: `column` characters into `line`, its line number `row`, which it has `nth` times before, marks aside. */
export interface SourcePlace {
  readonly id: string;
  readonly row: number;
  readonly column: number;
  readonly line: string;
  readonly nth: number;
}

/** What stands after a stretch of text: a line end, or nothing where a line was cut. */
export type TextSectionGlue = '\n' | '';

/** A stretch of the text; `glue` is what stands between it and the next one. */
export interface TextSection {
  readonly id: string;
  readonly text: string;
  readonly glue: TextSectionGlue;
}

/** What a page does with its Markdown source beside writing and applying it. */
export type ChannelHistoryAction = 'undo' | 'redo' | 'undo-batch';
/** What can be told as `refused`: `accept` a suggestion, `pick` a file, `copy` a draft that was edited meanwhile, `insert-aside` words kept aside. */
export type ChannelRefusedAction = ChannelHistoryAction | 'accept' | 'pick' | 'copy' | 'save' | 'save-as' | 'insert-aside';
/** The two that write the draft out. */
export type ChannelSaveAction = 'save' | 'save-as';
/** What a page shows of `state.waiting`: suggestions come by themselves, and the rest without the documents. `text` says what is kept aside as Markdown, for the person to copy. */
export type WireWaiting =
  | Exclude<WaitingItem, { readonly kind: 'conflict' | 'displaced-edit' | 'aside-draft' | 'suggestion' }>
  | { readonly kind: 'conflict'; readonly id: string; readonly remoteVersion: string }
  | { readonly kind: 'displaced-edit'; readonly id: string; readonly updatedAt: number; readonly text: string }
  | { readonly kind: 'aside-draft'; readonly id: string; readonly reason: AsideReason; readonly updatedAt: number; readonly text: string };
/** The answer to one of them. */
export type WireAnswer =
  /** `skipUnfinishedText` goes on without text that is in no document yet. */
  | { readonly kind: 'conflict'; readonly answer: ConflictAnswer; readonly skipUnfinishedText?: true }
  | { readonly kind: 'would-drop'; readonly answer: WouldDropAnswer }
  | { readonly kind: 'displaced-edit'; readonly answer: DisplacedEditAnswer }
  | { readonly kind: 'aside-draft'; readonly answer: AsideDraftAnswer }
  | { readonly kind: 'restored-draft'; readonly answer: RestoredDraftAnswer }
  | { readonly kind: 'save-request'; readonly answer: SaveRequestAnswer }
  /** `id` is the block's. */
  | { readonly kind: 'failed-upload'; readonly answer: FailedUploadAnswer }
  /** `only` lists ids from `suggestion.changes`. The other changes stay pending. */
  | { readonly kind: 'suggestion'; readonly answer: SuggestionAnswer; readonly only?: readonly string[] };
export type ChannelMediaAction = 'pick' | 'upload' | 'files';

export type ChannelClientMessage =
  | { readonly t: 'copy'; readonly id: string; readonly ids: readonly string[] }
  /** What a reader read, played and where it stopped; kept through the source's `progress` store. */
  | { readonly t: 'observe'; readonly events: readonly Observation[] }
  | { readonly t: 'open'; readonly doc: string; readonly role?: ChannelRole; readonly revision?: number }
  /** `over` is the revision the ops were written over, where that is newer than the batch's `base`. `goesOn` names the step whose typing they go on with: while it is the last, they are one undo step. */
  | { readonly t: 'ops'; readonly batch: OpBatch; readonly pasted?: readonly [string, string][]; readonly over?: number; readonly goesOn?: string; readonly files?: readonly PickedFile[] }
  | { readonly t: 'focus'; readonly blockIds: readonly string[] }
  | {
      readonly t: 'history';
      readonly action: ChannelHistoryAction;
      /** Batches still on screen when the person asked. A refusal uses up this request. */
      readonly after?: readonly string[];
      readonly batchId?: string;
      /** Gives up what someone changed there since. @default false */
      readonly includeLaterEdits?: boolean;
    }
  | {
      readonly t: 'save';
      readonly action: ChannelSaveAction;
      /** With `save`: answered by a `save-result` with the same id once that save finishes. */
      readonly requestId?: string;
      /** Goes on without text that is in no document yet. */
      readonly skipUnfinishedText?: true;
    }
  /** The person stops an agent: what it was streaming waits as a suggestion, and its next edits are refused until it reads again. */
  | { readonly t: 'stop-agent'; readonly originId: string }
  /**
   * A field holds words that are not in the document: sent with the first letter, then twice a second at most. Once they pause, `flush` asks for them.
   * `typed` is what the text so far would write at `base`: it is kept with the draft, and written if the page is cut off.
   * `over` as in `ops`.
   */
  | { readonly t: 'typing'; readonly typed?: { readonly base: number; readonly over?: number; readonly ops: readonly AnyJinshuOp[] } }
  /** No field holds words of its own any more, or with `isHeld` some stay there, as they do not go in. With `isOpen` a form the person did not confirm yet holds them, as last told in `typing`. `ask` is the `flush` it answers. */
  | { readonly t: 'flushed'; readonly ask?: number; readonly isHeld?: true; readonly isOpen?: true }
  /**
   * Typed words the page shows that no document took, under an id of the page's; without `text` they are somewhere
   * else, or the person let them go. A refused batch of ops counts as such, under its `batchId`, until the page says so.
   * The source keeps them aside when the page closes.
   */
  | { readonly t: 'lost'; readonly id: string; readonly text?: { readonly typed?: string; readonly blocks: readonly JinshuBlock[]; readonly after?: string } }
  /** Replaces every match in the draft as one step of the person's; answered by `replaced`, after the change itself. */
  | {
      readonly t: 'replace';
      readonly query: string;
      /** @default false */
      readonly matchCase?: boolean;
      /** `query` is a pattern. @default false */
      readonly regex?: boolean;
      readonly replacement: string;
    }
  /**
   * The document's Markdown source, typed on the page and read in Logic: neither the page nor one message ever holds
   * all of it at once. `open` asks for it. `write` tells sections that changed since the last one, `order` every id when
   * one came or went; it is kept with the draft, and answers a `flush`, with no sections when nothing is new. `apply` puts it into the document and
   * leaves it open; `includeStopped` says yes to what a `stopped` answer told. `close` ends it and drops what is not applied.
   * With `at`, where the person's caret is, the answer to `open` says where that is in the text; with `caret`, the
   * one to `close` says which block that is in.
   */
  | { readonly t: 'source'; readonly action: 'open'; readonly at?: BlockCaret }
  | { readonly t: 'source'; readonly action: 'close'; readonly caret?: SourceCaret }
  /** `session` is the text it was typed over. On a new channel a page sends every section with `order`. */
  | { readonly t: 'source'; readonly action: 'write'; readonly sections: readonly TextSection[]; readonly order?: readonly string[]; readonly session: string }
  | {
      readonly t: 'source';
      readonly action: 'apply';
      /** Counts the applies of this page; the answer has it. */
      readonly ask: number;
      /** Goes in all the same, and gives up what others changed under the text. @default false */
      readonly includeStopped?: boolean;
    }
  /** Asks what an `apply` with `includeStopped` would change; answered by `comparison`. */
  | { readonly t: 'source'; readonly action: 'compare' }
  /** Answers what a `waiting` message told. */
  | ({ readonly t: 'answer'; readonly id: string } & WireAnswer)
  /** Answers every suggestion. */
  | { readonly t: 'answer-all'; readonly answer: SuggestionAnswer }
  /** Part of a message too large for the channel, as its JSON, counted from 0; the last one completes it. */
  | { readonly t: 'piece'; readonly index: number; readonly data: string; readonly last: boolean }
  /** Asks what taking the stored version of a save conflict would change; answered by `comparison`. */
  | { readonly t: 'compare' }
  | {
      readonly t: 'media';
      readonly goesOn?: string;
      /** `files`: pasted or dropped files, already copies in the app's temp storage, go in as media blocks. */
      readonly action: ChannelMediaAction;
      readonly kind?: JinshuMediaKind;
      readonly at?: Position;
      /** With `pick` or one file of its kind in `files`: the media block whose file is replaced in place. */
      readonly replacingId?: string;
      readonly tempPath?: string;
      readonly files?: readonly { readonly path: string; readonly type: string; readonly name?: string; readonly size: number }[];
    };

/** What can fail beside a save. */
export type AlsoFailed = 'check' | 'copy';

/** How an agent's writing ended: `canceled` by the person or the app, `failed` when it broke off or could not go in. */
export type StreamEnd = 'done' | 'canceled' | 'failed';

/** What an `apply` that nothing stopped did. */
export type ChannelSourceResult = 'applied' | 'unchanged';

export type SourceStop = TypedStop;

export type ColumnMoves = readonly (readonly [string, readonly number[]])[] | null;

export type TextOp = Extract<AnyJinshuOp, { op: 'text' }>;

export type ChannelServerMessage =
  | { readonly t: 'copied'; readonly id: string; readonly pieces: readonly (string | null)[] }
  /** A reader's progress as kept, sent to readers only when the source has a `progress` store. */
  | { readonly t: 'progress'; readonly progress?: JinshuProgress }
  | {
      readonly t: 'snapshot';
      readonly textOps?: readonly TextOp[];
      readonly since?: number;
      readonly columns?: ColumnMoves;
      readonly revision: number;
      readonly doc: JinshuDocument;
      readonly policy?: SnapshotPolicy;
      /** Custom blocks and inlines whose attributes its code cannot read: they show their fallback. */
      readonly unreadable?: readonly string[];
      /** The first on this channel: what was sent on an earlier one gets no answer any more. Any other snapshot answers nothing by itself. */
      readonly opens?: true;
    }
  /** The document could not be loaded, as the device is offline; it comes on this channel once it is back. */
  | { readonly t: 'offline' }
  /** After the first snapshot: what changed since the copy sent at `base`, patched by block id. */
  | ({ readonly t: 'delta'; readonly columns?: ColumnMoves; readonly textOps?: readonly TextOp[]; readonly revision: number; readonly base: number; readonly unreadable?: readonly string[] } & DocDelta)
  | ({ readonly t: 'suggestions' } & ListDelta<Suggestion>)
  /** What an agent is writing: `blocks` take the place of those the page has from `from` on. */
  | { readonly t: 'stream'; readonly status: 'streaming'; readonly streamId: string; readonly origin: Origin; readonly at: Position; readonly from: number; readonly blocks: readonly JinshuBlock[] }
  /** It ended; what it wrote comes as an edit or a suggestion. */
  | { readonly t: 'stream'; readonly status: Exclude<StreamEnd, 'failed'>; readonly streamId: string }
  /** `suggestionId`: what it wrote before waits there. */
  | { readonly t: 'stream'; readonly status: 'failed'; readonly streamId: string; readonly origin: Origin; readonly suggestionId?: string }
  | { readonly t: 'activity'; readonly activities: readonly AgentActivity[] }
  | { readonly t: 'agent-batches'; readonly batches: readonly AgentBatch[] }
  /** `changed` and `gone` are by `batchId`. */
  | ({ readonly t: 'history'; readonly canUndo: boolean; readonly canRedo: boolean } & ListDelta<HistoryEntry>)
  /** What waits for the person, the most urgent first; what is not in it is settled. */
  | { readonly t: 'waiting'; readonly items: readonly WireWaiting[] }
  /** Where saving stands; sent on open and whenever it changes, so a page needs no flags of its own. */
  | {
      readonly t: 'save-state';
      readonly saveStatus: JinshuSaveStatus;
      readonly saveNotice?: string;
      /** What went wrong beside a save: a look at the stored version, or a copy. */
      readonly alsoFailed?: AlsoFailed;
      readonly missing?: JinshuMissingReason;
      /** The source saves by itself soon. @default false */
      readonly savePlanned?: boolean;
      readonly unsaved: JinshuUnsaved;
      /** What this device cannot do with the draft. */
      readonly draftFailed?: DraftFailure;
    }
  /** What the person asked for changed nothing: an undo or redo under later edits, a suggestion that no longer applies, a file the app could not pick, or a copy the draft has moved past. */
  | {
      readonly t: 'refused';
      readonly action: ChannelRefusedAction;
      /** Files the document could keep only by name. */
      readonly names?: readonly string[];
      readonly batchId?: string;
      readonly suggestionId?: string;
      /** With `save` and `save-as`: the answer to a conflict that stopped for text in no document. */
      readonly conflictAnswer?: { readonly id: string; readonly answer: ConflictAnswer };
      /** Who changed the same content since. */
      readonly changedBy?: readonly Origin[];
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
      /** The upload failed and the block keeps what it had, until that is answered. @default false */
      readonly failed?: boolean;
      /** The app closed before it was uploaded: `retry` asks the person for the file again. @default false */
      readonly cutOff?: boolean;
    }
  | { readonly t: 'ack'; readonly revision: number; readonly batchId: string }
  /** The source to type in; `unfinished` when an earlier page left text in it that is not in the document, with what `stopped` it, and sent unasked then; else it is the document as it stands. */
  | {
      readonly t: 'source';
      readonly answer: 'open';
      readonly session: string;
      readonly sections: readonly TextSection[];
      /** @default false */
      readonly unfinished?: boolean;
      /** What was typed here is gone with the draft of the earlier run. @default false */
      readonly discarded?: boolean;
      readonly stopped?: SourceStop;
      readonly caret?: SourceCaret;
    }
  /** Answers a `close` that told a caret; without `at` when no block of the document has it. */
  | { readonly t: 'source'; readonly answer: 'closed'; readonly at?: SourcePlace }
  /** What was typed is in the document; or there was nothing new to put there. Without `ask` something else put it there, such as a save. */
  | { readonly t: 'source'; readonly answer: ChannelSourceResult; readonly ask?: number }
  /** It is not in the document yet. */
  | { readonly t: 'source'; readonly answer: 'stopped'; readonly ask?: number; readonly stopped: SourceStop }
  /** An undo, a redo or a decision of this page changed the document: what its untouched text says now. */
  | { readonly t: 'source'; readonly answer: 'changed'; readonly session: string; readonly sections: readonly TextSection[] }
  /** How many matches a `replace` changed, and how many could not take the text. */
  | { readonly t: 'replaced'; readonly count: number; readonly skipped?: number }
  /** From the draft to the stored version of the open save conflict; absent when that cannot be read. */
  | { readonly t: 'comparison'; /** The Markdown text as typed. @default the stored version of a save conflict */ readonly of?: 'source'; readonly diff?: DocumentDiff }
  /** Typing paused, the person left or something is saved: put the text being typed into the document, then say `flushed` with the same `ask`. */
  | { readonly t: 'flush'; readonly ask: number }
  | { readonly t: 'reject'; readonly batchId: string; readonly problems: readonly Problem[]; readonly snapshot?: JinshuDocument; readonly revision?: number };

/** A page's channel as the source writes to it. */
export type WireChannel = PageChannel<ChannelServerMessage, ChannelClientMessage>;
