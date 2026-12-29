import type {
  AnyJinshuOp,
  CheckOptions,
  FilePolicy,
  HistoryEntry,
  JinshuBlock,
  JinshuDocument,
  JinshuFormat,
  JinshuProgress,
  JinshuRegistry,
  JinshuTemplate,
  TemplateSlot,
  OpBatch,
  Origin,
  Position,
  Problem,
  Suggestion,
  SuggestionDowngrade,
} from '../schema/types.ts';
import type { PageChannel } from '@lingxia/logic';
import type { AbortSignalLike } from './signal.ts';

/** A file as `lx.pick.media` and `lx.pick.file` return it, so an adapter passes it on unchanged. */
export interface PickedFile {
  /** Where it is in this session, as `lx://…`. */
  readonly path: string;
  /** Its file name. */
  readonly name: string;
  /** Bytes. */
  readonly size: number;
  /** MIME type. */
  readonly type: string;
}

/** What a picker gives: where the media is already, or a local file that `upload` takes from here. */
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

/** What a person asks to add or replace: an `image`, a `video`, an `audio` recording, or a `file` of any other kind. */
export type JinshuMediaKind = 'image' | 'video' | 'audio' | 'file';

/**
 * How the editor gets media. The app owns the choice: a project's asset library, the system
 * picker (`lx.pick.media`), a recorder. Without an adapter the editor offers no media entries.
 */
export interface JinshuMediaAdapter {
  /** Runs when the author asks to insert or replace media; `null` means they canceled. */
  readonly pick: (request: {
    readonly kind: JinshuMediaKind;
    readonly replacing?: JinshuBlock;
  }) => Promise<PickResult | null>;
  /**
   * Saves a local file and returns its permanent address. Without `upload`, the document stores the path for this session
   * and the picture is gone after a restart. Dropped and pasted files require `upload` too.
   * A new block shows the local file during upload. A replacement shows the old file until the new one arrives.
   * A save waits until the upload finishes or `onProgress` has been silent for 10 seconds.
   * Edits to the name or poster stay. If the address changes or another version replaces the block,
   * the uploaded file waits as `displaced-edit`.
   */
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

/** Lets the op in, with `ops` in its place when given; or refuses its whole batch. */
export type BeforeApplyResult =
  | { readonly accept: true; readonly ops?: readonly AnyJinshuOp[] }
  | {
      readonly accept: false;
      /** Why, for an agent or a log. */
      readonly message: string;
      /** Why, for the person, in their language: the editor shows it. */
      readonly notice?: string;
    };

/** What `beforeApply` sees beside the op: who made it, the block it is about, and the document before its batch. */
export interface BeforeApplyContext {
  /** Who made the edit: the person, an agent or the app. */
  readonly origin: Origin;
  /** The block the op names, which is not all it may change: a `rewrite` names none, and what goes with a block that is deleted is not named. Absent for a new one, or for the document itself. */
  readonly block?: JinshuBlock;
  /** The document before the batch. */
  readonly doc: JinshuDocument;
}

/** See `beforeApply` of the source's options. */
export type BeforeApplyHook = (op: AnyJinshuOp, context: BeforeApplyContext) => BeforeApplyResult;

/** What `validateBatch` sees beside the two documents. */
export interface ValidateBatchContext {
  /** Who made the edit: the person, an agent or the app. */
  readonly origin: Origin;
  /** The agent whose suggestion the person accepts with it: `origin` is the person then. */
  readonly suggestedBy?: Origin;
  readonly batch: OpBatch;
}

/** See `validateBatch` of the source's options: what is wrong with `nextDoc`, or nothing. A problem's `notice` is what the person reads. */
export type ValidateBatchHook = (
  nextDoc: JinshuDocument,
  previousDoc: JinshuDocument,
  context: ValidateBatchContext,
) => readonly Problem[];

/**
 * The stored document: parsed, or the file's text in the source's `format`. `version` is never empty, except beside an empty
 * `text`: nothing is stored yet then.
 */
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

/** What the app's `load` answers. Null says the same as `{ missing: 'not-found' }`. */
export type LoadAnswer = LoadResult | { readonly missing: JinshuMissingReason } | null;

/**
 * Why the stored file cannot be reached.
 * - `not-found`: it was deleted or moved.
 * - `access-revoked`: the app may not read it any more.
 */
export type JinshuMissingReason = 'not-found' | 'access-revoked';

/** The stored document's version, read without its content. */
export type VersionResult =
  | {
      readonly version: string;
      /** @default false */
      readonly readOnly?: boolean;
      readonly missing?: never;
    }
  /** The stored document is gone, or the app may not read it any more. */
  | { readonly missing: JinshuMissingReason };

/** What `saveAs` is given: the current draft and its serialized text in the source's `format`. */
export interface JinshuSaveAsRequest {
  /** The draft. */
  readonly doc: JinshuDocument;
  /** The whole file to write. */
  readonly text: string;
}

/**
 * What the app's `saveAs` answers. A thrown error counts as `failed`.
 * - `saved`: the copy is written.
 * - `canceled`: the person closed the app's dialog.
 * - `failed`: it is not written.
 */
export type SaveAsAnswer =
  | { readonly status: 'saved' }
  | { readonly status: 'canceled' }
  | { readonly status: 'failed'; /** For logs. */ readonly error: string; /** Why, for the person, in their language. */ readonly notice?: string };

/** What `save` is given: the draft, its file in the source's `format`, and the version it was loaded from. */
export interface JinshuSaveRequest {
  /** The draft, for a store that keeps the parsed JSON. */
  readonly doc: JinshuDocument;
  /** The draft serialized in `format`: canonical JSON, or Markdown keeping the bytes of untouched blocks. */
  readonly text: string;
  /** The stored version the draft is based on; empty when nothing is stored, as in a document that starts from `template`. */
  readonly baseVersion: string;
}

/** What the app's `save` answers. A thrown error counts as `failed`, or as `missing` with the code `E_NOT_FOUND`. */
export type SaveAnswer =
  /** It is stored, now as `version`, which is never empty. */
  | { readonly status: 'saved'; readonly version: string }
  /** The store holds another version than `baseVersion`; nothing was written. The stored document is read by `load`: without one this fails, at the first real conflict. */
  | { readonly status: 'conflict'; readonly remoteVersion?: never; readonly remoteDoc?: never; readonly remoteText?: never }
  /** The same with the stored document, which spares reading it. */
  | ({ readonly status: 'conflict'; readonly remoteVersion: string } & ({ readonly remoteDoc: JinshuDocument } | { readonly remoteText: string }))
  /** The stored document is gone; nothing saves by itself until it is back. */
  | { readonly status: 'missing'; /** @default 'not-found' */ readonly reason?: JinshuMissingReason }
  | {
      readonly status: 'failed';
      /** For logs; the person reads general words, and `notice`. */
      readonly error: string;
      /** Why, for the person, in their language: "Your plan's storage is full". */
      readonly notice?: string;
    };

/** Reading progress by document key; one store can serve every document. */
export interface JinshuProgressStore {
  /** What was kept for the document; undefined or null for one nobody has read. */
  load(key: string): JinshuProgress | null | undefined | Promise<JinshuProgress | null | undefined>;
  /** Keeps it in place of the last. */
  save(key: string, progress: JinshuProgress): unknown;
}

/** Local key-value storage for crash recovery: `lx.storage` fits as it is. */
export interface JinshuDraftStorage {
  /** What is kept under `key`; undefined when nothing is. */
  get(key: string): Promise<unknown>;
  /** Keeps `value`, which is plain JSON, and resolves once it would survive a crash. */
  set(key: string, value: any): Promise<void>;
  /** Forgets `key`. */
  delete(key: string): Promise<void>;
}

/** How a source loads, saves and guards a document. */
export interface JinshuSourceOptions extends CheckOptions {
  /**
   * Reads the stored document. An empty `text` is a new one, null (or an error with the code `E_NOT_FOUND`) says there is
   * none, which with a `template` starts a new one too, `{ missing: 'access-revoked' }` that this person may not read it, and any other error is a look that failed.
   * Without `load` a new document starts from the template, or is empty.
   */
  readonly load?: () => Promise<LoadAnswer>;
  /** Without it the document cannot be saved and its state stays `dirty`. */
  readonly save?: (request: JinshuSaveRequest) => Promise<SaveAnswer>;
  /** Asks where to and writes a copy there: for a conflict, for a document whose stored file is gone, and for `source.saveAs()`. Without it no copy is offered, and a conflict can be settled as `mine` or `theirs` alone. */
  readonly saveAs?: (request: JinshuSaveAsRequest) => Promise<SaveAsAnswer>;
  /** Deletes the stored document, for `documents.remove`; one that throws leaves the document as it was, open. Without it nothing here can be deleted. */
  readonly remove?: () => Promise<void>;
  /** Keeps an unsaved draft across a crash, text still being typed included, and the suggestions nobody has answered yet; `lx.storage` as it is. Without it all that is unsaved is lost when the app closes. */
  readonly storage?: JinshuDraftStorage;
  /** `auto` saves 1.5 s after the last change, whoever made it, and when the person leaves. @default 'manual' */
  readonly saveMode?: JinshuSaveMode;
  /** What the document is called where the editor asks about it: `state.label`. For a file, its name. Without it the question about a conflict names no document. */
  readonly label?: string;
  /** The stored version without the content, so that `refresh()` loads only what changed. @default `refresh()` compares what `load` gives */
  readonly getVersion?: () => Promise<VersionResult>;
  /** How pictures and other files are chosen and uploaded. Without it the editor offers none. */
  readonly media?: JinshuMediaAdapter;
  /** Custom blocks and inlines. Without it a block of a type Jinshu does not know stays in the document, and shows its fallback text. */
  readonly registry?: JinshuRegistry;
  /** Which files may be shown in the page, and how. Without it a file is a card, unless its block says that it is shown in the page. */
  readonly filePolicy?: FilePolicy;
  /**
   * What a new document starts as: where `load` answers null or an empty `text`, or there is no `load`. In a document made
   * from it, which records its `id`, an agent fills its slots and changes nothing else; a person may change all of it. For `json` only, as Markdown
   * keeps no ids. Without it a new document is empty.
   */
  readonly template?: JinshuTemplate;
  /** Keeps how far a reader is: a `JinshuView` on the channel then goes on where the person left off. Without it each reading starts at the top. */
  readonly progress?: JinshuProgressStore;
  /** What an agent's `requestSave` does: asks the person, saves, or is refused. @default 'confirm' */
  readonly agentSave?: JinshuAgentSave;
  /**
   * An agent's `direct` edit that rewrites the document, or after which more than 30% of it is gone: waits for the person, or
   * lands. In a document of fewer than three blocks, one that leaves no words. @default 'suggest'
   */
  readonly largeAgentEdits?: AgentEditMode;
  /** Sees each op before it goes in, whoever made it: lets it in, changes it, or refuses its batch. A suggestion is checked when it is made, not again when it is accepted. Without it every op goes in that fits the document. */
  readonly beforeApply?: BeforeApplyHook;
  /** The app's own rules over the whole result, also of a suggestion as it is accepted; an error refuses the batch. The place to protect a field: it sees all that changed, whichever op changed it. Without it only the document's own rules hold. */
  readonly validateBatch?: ValidateBatchHook;
}

/**
 * When a source saves.
 * - `manual`: once asked, by the Save button or `source.save()`.
 * - `auto`: by itself too, 1.5 s after the last change and when the person leaves the page.
 */
export type JinshuSaveMode = 'manual' | 'auto';
/**
 * What an agent's `requestSave` does.
 * - `confirm`: it asks the person.
 * - `allow`: it saves at once.
 * - `deny`: it is refused.
 */
export type JinshuAgentSave = 'confirm' | 'allow' | 'deny';
/**
 * How an agent's change goes in.
 * - `suggest`: it waits as a suggestion, and the draft stays as it is until the person accepts it.
 * - `direct`: it is in the draft at once; the person sees whose it is and can take it back.
 */
export type AgentEditMode = 'suggest' | 'direct';

/**
 * Where saving stands. May the app close? Read `unsaved`.
 * - `saved`: the store has all that is in the draft; with `missing`, a copy was saved or the person gave the draft up.
 * - `dirty`: there are changes to save.
 * - `saving`: a save is under way.
 * - `conflict`: the person has to settle a newer stored version; nothing saves meanwhile.
 * - `failed`: the last save did not work; `saveMode: 'auto'` tries again by itself.
 */
export type JinshuSaveStatus = 'saved' | 'dirty' | 'saving' | 'conflict' | 'failed';

/**
 * What closing the app now would do to work that is in no store: edits, what is being typed as far as pages have told it,
 * suggestions, work kept aside and files not uploaded. A save stores the draft alone, so after one the rest still counts.
 * - `none`: there is none.
 * - `on-device`: `storage` has answered that it holds all of it, and the next run opens it.
 * - `in-memory`: some of it would be gone.
 */
export type JinshuUnsaved = 'none' | 'on-device' | 'in-memory';

/**
 * Why a draft is kept aside.
 * - `invalid`: it breaks the document's rules.
 * - `late`: it could be read only after this document was edited.
 * - `elsewhere`: another source wrote it to the same `storage` and key, as when the app is running twice.
 * - `other-document`: nothing of this document is in it. Another one keeps its draft in the same `storage` by the same key, or all of this one was replaced elsewhere.
 */
export type AsideReason = 'invalid' | 'late' | 'elsewhere' | 'other-document';

/**
 * What was stopped.
 * - `save`: a save.
 * - `save-as`: `saveAs`.
 * - `copy`: `answerConflict` with `'copy'`.
 * - `displaced-edit`: `answerDisplacedEdit` with `'save-as'`.
 * - `aside-draft`: `answerAsideDraft` with `'save-as'`.
 */
export type WouldDropBy = 'save' | 'save-as' | 'copy' | 'displaced-edit' | 'aside-draft';

/** Work that is in no document. It stays on the device until it is answered. */
export interface KeptAside {
  /** What to answer. */
  readonly id: string;
  /** When it was last written, in milliseconds since 1970. */
  readonly updatedAt: number;
  /** The work as a document of its own. */
  readonly doc: JinshuDocument;
  /** All of it as a file in the source's `format`: a Markdown one has the link titles and definitions that `doc` cannot say. */
  readonly text: string;
}

/** One thing the person has to answer, with what its answer needs. The answer's method is given at each kind. */
export type WaitingItem =
  /** Someone saved another version. `answerConflict(id, …)`; `remoteDoc` is absent when it cannot be read. */
  | { readonly kind: 'conflict'; readonly id: string; readonly remoteVersion: string; readonly remoteDoc?: JinshuDocument }
  /** Nothing was written, as these lines of the Markdown file would be lost, or read otherwise, though no edit touched them. `answerWouldDrop(id, …)`. */
  | { readonly kind: 'would-drop'; readonly id: string; readonly by: WouldDropBy; readonly lines: readonly string[] }
  /** Words a person typed, or a file they chose, that did not go in: their place was changed meanwhile, or the document refused them. `blockId` is the block they were for. `answerDisplacedEdit(id, …)`. */
  | ({ readonly kind: 'displaced-edit'; readonly blockId?: string } & KeptAside)
  /** An unsaved draft that could not be opened here, for `reason`; `problems` say what is wrong with an `invalid` one. `answerAsideDraft(id, …)`. */
  | ({ readonly kind: 'aside-draft'; readonly reason: AsideReason; readonly problems: readonly Problem[] } & KeptAside)
  /** Unsaved changes of an earlier run were opened in place of the stored document, and `auto` saves them only once the person says so or edits on. `answerRestoredDraft(id, …)`. */
  | { readonly kind: 'restored-draft'; readonly id: string; /** When it was last written, in milliseconds since 1970. */ readonly updatedAt: number }
  /** The file of block `id` was not uploaded, or nothing was heard of its upload for some seconds: a save writes a path that is good on this device and in this session only. `answerFailedUpload(id, …)`. */
  | { readonly kind: 'failed-upload'; readonly id: string }
  /** An agent asks to save. `answerSaveRequest(id, …)`. */
  | { readonly kind: 'save-request'; readonly id: string; readonly origin: Origin; readonly summary?: string }
  /** An agent's [suggestion](#suggestion). `answerSuggestion(id, …)`; one that is `outdated` can only be rejected. */
  | { readonly kind: 'suggestion'; readonly id: string; readonly suggestion: Suggestion };

/** What kind of answer something in `state.waiting` needs. Each has the method of its name: `answerRestoredDraft(id, answer)` for `restored-draft`. */
export type WaitingKind = WaitingItem['kind'];

/**
 * What the device cannot do with drafts.
 * - `reading`: `storage` cannot be read, so an earlier draft may be there unseen.
 * - `writing`: `storage` takes nothing, so what is unsaved is in memory only.
 */
export type DraftFailure = 'reading' | 'writing';

/** How a document stands. */
export interface JinshuSourceState {
  /** The key it was opened by. */
  readonly key: string;
  /** The format of the stored text. */
  readonly format: JinshuFormat;
  /** The draft: the document with all that is not saved yet. */
  readonly doc: JinshuDocument;
  /** Rises with each change, and with each answer the person gives. It means nothing in another run: what an agent read then counts as read before everything here. */
  readonly revision: number;
  /** The stored version the draft is based on; empty when nothing is stored. */
  readonly baseVersion: string;
  /** May the app close now? */
  readonly unsaved: JinshuUnsaved;
  /** What the person has to answer, the most urgent first, in the order the editor asks it. */
  readonly waiting: readonly WaitingItem[];
  /** How saving stands. */
  readonly saveStatus: JinshuSaveStatus;
  /** Why the last save failed, for logs. */
  readonly saveError?: string;
  /** The same for the person: the `notice` that `save` answered. */
  readonly saveNotice?: string;
  /** `saveMode: 'auto'` saves soon, or tries the failed save again. False while a change waits for the person. */
  readonly savePlanned: boolean;
  /** Why the last look at the stored document failed, for logs; nothing is lost by it. */
  readonly checkError?: string;
  /** `storage` cannot be read or written; it is tried again until it can. While it cannot be read an earlier draft may be there: it is neither deleted nor written over. */
  readonly draftError?: { readonly doing: DraftFailure; readonly error: string };
  /** The stored document cannot be reached, and nothing saves by itself until it can. With `not-found` the draft is the only copy: `saveStatus` is `dirty` and `unsaved` is not `none` until `saveAs()` wrote a copy, `remove(key)` deleted it, or the person answered `discard` to the `restored-draft` of the next run. `refresh({ discardEdits: true })` does not give it up. */
  readonly missing?: JinshuMissingReason;
  /** The stored document cannot be saved over, so nothing can be edited. */
  readonly readOnly: boolean;
  /** Whether the source has a `save` function, even while the document is read-only. */
  readonly hasSave: boolean;
  /** Whether the source has a `saveAs` function for writing a copy. */
  readonly hasSaveAs: boolean;
  /** What the options call the document. */
  readonly label?: string;
  /** What the document or its file has that is not right, warnings included: found on load, or by the last edit or save. */
  readonly problems: readonly Problem[];
  /** What was done, the oldest first; a step that is undone now says so. */
  readonly history: readonly HistoryEntry[];
  /** Whether the person has a step to undo. */
  readonly canUndo: boolean;
  /** Whether an undone step can come back. */
  readonly canRedo: boolean;
  /** The blocks people have the caret in. */
  readonly focusIds: readonly string[];
  /** Pages showing the document now. */
  readonly viewers: number;
  /** What agents are doing in it now. */
  readonly activities: readonly AgentActivity[];
}

/** What the person decided about an agent's work, recorded at the revision it was decided. */
export type ReviewRecord =
  /** They answered a suggestion. `blockIds` is there when they answered a part: the blocks whose changes this is about. */
  | { readonly revision: number; readonly kind: 'suggestion'; readonly suggestionId: string; readonly outcome: SuggestionOutcome; readonly blockIds?: readonly string[] }
  /** They settled a save conflict: with `theirs` and `copy` the stored version took the place of the draft, unsaved agent changes included. */
  | { readonly revision: number; readonly kind: 'conflict'; readonly answer: ConflictAnswer }
  /** They took back, or brought back, what an agent changed at once; `origin` is that agent. */
  | { readonly revision: number; readonly kind: 'undone' | 'redone'; readonly origin: Origin; readonly batchId: string; readonly blockIds: readonly string[] }
  /** What came of `origin`'s request to save, once that is known; any save that stores the draft answers it. */
  | { readonly revision: number; readonly kind: 'save-request'; readonly origin: Origin; readonly outcome: SaveRequestOutcome }
  /** They stopped `origin`: its edits, undos and requests to save are refused until it reads again. */
  | { readonly revision: number; readonly kind: 'stop'; readonly origin: Origin };

/**
 * What became of a suggestion, or of a part of it.
 * - `accepted`: the person took it.
 * - `rejected`: they did not want it.
 * - `reopened`: they took their answer back, so it waits again.
 * - `outdated`: what it changes was changed or is gone, so the person could not accept it any more.
 */
export type SuggestionOutcome = 'accepted' | 'rejected' | 'reopened' | 'outdated';

/**
 * How a suggestion ended, once nothing of it waits.
 * - `accepted`: the person took all of it.
 * - `accepted-in-part`: some of it went in, and some did not.
 * - `rejected`: they took nothing of it.
 * - `withdrawn`: the agent took it back, or suggested other words for the same place.
 * - `outdated`: what it changes was changed or is gone, so the person could not accept it any more. Read again, and suggest anew if it still holds.
 * - `canceled`: it was not answered: `signal` ended the wait, or the document was removed.
 */
export type ReviewDecision =
  | { readonly outcome: 'accepted' | 'rejected' | 'withdrawn' | 'outdated' | 'canceled'; /** The document's by then. */ readonly revision: number }
  | {
      readonly outcome: 'accepted-in-part';
      /** The document's by then. */
      readonly revision: number;
      /** The blocks with a change that did not go in: the person turned it down, the agent took it back, or what it changes is gone. Empty when that was only the title or another field of the document. */
      readonly unacceptedIds: readonly string[];
    };

/**
 * What came of an agent's request to save, once the person was asked.
 * - `saved`: the draft is stored.
 * - `declined`: the person said no, or gave the changes up.
 * - `failed`: they said yes and the store did not take it.
 */
export type SaveRequestOutcome = 'saved' | 'declined' | 'failed';

/**
 * What an agent says it is doing.
 * - `reading`: the page marks where it reads.
 * - `writing`: the page marks where it writes.
 */
export type AgentActivityKind = 'reading' | 'writing';

/** What an agent is doing in the document now, for the page's marker. */
export interface AgentActivity {
  /** Its own, while it lasts. */
  readonly id: string;
  /** Which agent. */
  readonly origin: Origin;
  /** What it does. */
  readonly kind: AgentActivityKind;
  /** Where; empty means the whole document. */
  readonly blockIds: readonly string[];
  /** Set while a `stream()` writes; `stopAgent` ends it. */
  readonly streamId?: string;
}

/** How an agent hands in a change. */
export interface AgentApplyOptions {
  /** @default 'suggest' */
  readonly mode?: AgentEditMode;
  /** Why, for the person who reviews it: one line, cut at 200 characters. Without it they see the change alone. */
  readonly note?: string;
  /**
   * The `revision` of the `read` it was made from: a change to something that was changed since, by this agent too, is refused with
   * `changed-since`. Of several readings, the lowest. @default what this handle last read or wrote of each block; one it never read is refused likewise
   */
  readonly base?: number;
}

/** Where an agent writes a stream, and how it goes in. */
export interface AgentStreamOptions {
  /** Where the first block goes; the others follow it. */
  readonly at: Position;
  /** `suggest` waits for the person once it is written; `direct` goes into the draft then. @default 'suggest' */
  readonly mode?: AgentEditMode;
}

/** What an agent reads: the whole document, or the part these name. What is not shown does not count as read. */
export interface AgentReadOptions {
  /** Only blocks changed, and answers given, after this revision; blocks deleted since are named. @default everything, whenever it changed */
  readonly since?: number;
  /** Only top-level blocks with these words, and the one on each side. @default all of them */
  readonly search?: string;
  /** Top-level blocks from one to another, both included. With an end that is gone nothing is read: `missingIds` names it. @default all of them, as far as they fit */
  readonly range?: { readonly from?: string; readonly to?: string };
  /** The headings, or without any each block with its first words. Only the headings count as read. @default false */
  readonly outline?: boolean;
}

/** A slot of the template, by its name there, with the id its block has in the document. */
export interface OpenSlot extends TemplateSlot {
  readonly name: string;
}

/** The document as an agent reads it. */
export interface AgentReadResult {
  /** The `base` of changes made from this reading. */
  readonly revision: number;
  readonly title: string;
  /** Jinshu Markup with ids, marked as untrusted content. */
  readonly markup: string;
  /** Not all of it fitted: the block to go on from, with `range: { from: next }`. What comes after counts as read only then. */
  readonly next?: string;
  /** The ends of `range` that are not in the document: nothing was read. */
  readonly missingIds?: readonly string[];
  readonly readOnly: boolean;
  /** The blocks people have the caret in; a direct change there becomes a suggestion. */
  readonly focusIds: readonly string[];
  /** What the person decided about this agent's work after `since`. */
  readonly reviews: readonly ReviewRecord[];
  /** The suggestions that wait for the person, anyone's; also `outdated` ones, which can only be rejected. */
  readonly suggestionIds: readonly string[];
  /** An agent's request to save waits for the person. */
  readonly saveRequest: boolean;
  /** A save conflict waits for the person; nothing saves until they settle it. */
  readonly conflict: boolean;
  /** The person stopped this agent since it last read; from here on it may edit again. */
  readonly stopped?: true;
  /** In a document from a template: the only places an agent may change. */
  readonly slots?: readonly OpenSlot[];
  readonly format: JinshuFormat;
}

/** An agent's writing, block by block as it arrives. */
export interface JinshuStream {
  /** Names it in `state.activities`. */
  readonly streamId: string;
  /** Takes the next piece of markup; `blocks` is what can be read so far. */
  push(chunk: string): { readonly blocks: readonly JinshuBlock[]; readonly problems: readonly Problem[] };
  /** Hands in what was written. Every result includes all the text sent to `push`. */
  finish(): StreamResult;
  /** Ends it early: what can be read of it waits for the person. */
  abort(): StreamResult;
}

/**
 * Whose edit it is.
 * - `app`: the app's own code did it by itself.
 * - `person`: the person did it, through the app's own UI: it is a step of theirs, which their undo takes back.
 */
export type EditActor = 'app' | 'person';

/**
 * Why an edit was refused.
 * - `changed-since`: an edit is about something that was changed after `base`, or that the agent never read: read it, then edit. An undo or redo is under later edits: `includeLaterEdits` does it all the same where `changedBy` is given; without that its place is gone.
 * - `not-found`: the block, batch, suggestion or document is not there, or not any more.
 * - `read-only`: the stored file cannot be written, or is of a newer version than this app reads.
 * - `stopped`: the person stopped this agent; it reads again before it does anything else.
 * - `not-allowed`: the app's rules, the template or another edit under way do not let it.
 * - `invalid`: the ops cannot be read, or the document would break its rules or its format.
 */
export type EditRefusal = 'changed-since' | 'not-found' | 'read-only' | 'stopped' | 'not-allowed' | 'invalid';

/**
 * What came of an edit, an undo, a redo or an answer to suggestions. `revision` is the document's now, `problems` are why it was refused, or
 * of an answer to several suggestions, why some still wait; else warnings, such as a new block that got another id.
 * - `applied`: it is in the draft; `batchId` is the step, which `undo` takes back.
 * - `unchanged`: there was nothing to do, as the document is like that already or no step is left.
 * - `refused`: nothing changed, for `reason`. For an undo or redo, `batchId` is the step it was about, and `changedBy` everyone whose work `includeLaterEdits` would give up.
 */
export type EditResult =
  | { readonly status: 'applied'; readonly batchId: string; readonly revision: number; readonly problems: readonly Problem[] }
  | { readonly status: 'unchanged'; readonly revision: number; readonly problems: readonly Problem[] }
  | { readonly status: 'refused'; readonly reason: EditRefusal; readonly batchId?: string; readonly changedBy?: readonly Origin[]; readonly revision: number; readonly problems: readonly Problem[] };

/**
 * What came of an agent's edit: as `EditResult`, or:
 * - `suggested`: it waits for the person as `suggestionId`, and the document is as it was. `waitForReview` tells what they decide.
 */
export type AgentEditResult =
  | EditResult
  | { readonly status: 'suggested'; readonly suggestionId: string; /** Why, though it was meant to land at once. */ readonly downgraded?: SuggestionDowngrade; readonly revision: number; readonly problems: readonly Problem[] };

/**
 * Why only a part was written.
 * - `broken-off`: the markup ended in the middle.
 * - `stopped`: the person stopped the agent.
 * - `aborted`: `abort()` ended it.
 */
export type StreamCutoff = 'broken-off' | 'stopped' | 'aborted';

/**
 * What came of a stream: as `EditResult`, or `suggested`. `text` is all that was pushed. `problems` name what was left out, as errors also when the rest is `suggested`. Blank input is `unchanged`.
 * - `suggested`: it waits for the person as `suggestionId`; with a `reason`, only the part that could be read.
 */
export type StreamResult = { readonly text: string } & (
  | EditResult
  | { readonly status: 'suggested'; readonly suggestionId: string; readonly reason?: StreamCutoff; /** Why, though it was meant to land at once. */ readonly downgraded?: SuggestionDowngrade; readonly revision: number; readonly problems: readonly Problem[] }
);

/**
 * What came of an agent's undo: as `EditResult`, or:
 * - `withdrawn`: its suggestion is taken back, before the person answered it.
 */
export type AgentUndoResult =
  | EditResult
  | { readonly status: 'withdrawn'; readonly suggestionId: string; readonly revision: number; readonly problems: readonly Problem[] };

/** Nothing was written, as these `lines` of the Markdown file would be lost. They wait in `state.waiting` as `id`: `answerWouldDrop(id, …)`. */
export interface WouldDropResult {
  readonly status: 'refused';
  readonly reason: 'would-drop';
  /** What to answer, by `answerWouldDrop`. */
  readonly id: string;
  /** As they stand in the file. */
  readonly lines: readonly string[];
}

/**
 * Why nothing was tried.
 * - `unfinished-text`: what is being typed is not in the document: a page did not hand it over within some seconds, someone changed that place, a rule refused it, or as Markdown it would lose something. The editor says so; the person finishes it first, or `skipUnfinishedText` goes on without it.
 * - `read-only`: the stored file is read-only, of which `saveAs` still writes a copy; or the document is of a newer version than this app reads.
 * - `not-supported`: the source has no `save`, or no `saveAs`.
 */
export type SaveRefusal = 'unfinished-text' | 'read-only' | 'not-supported';

/**
 * What came of a save.
 * - `saved`: the store has all that was in the draft, and in open fields, when it was asked, but for what `skipUnfinishedText` left out. Suggestions and work kept aside are not in it: see `state.unsaved`.
 * - `conflict`: someone saved another version; nothing was written, and it waits in `state.waiting` as `id`.
 * - `missing`: the stored document is gone or cannot be reached; the draft is as it was.
 * - `failed`: the store did not take it; the draft is as it was, and `saveMode: 'auto'` tries again.
 * - `refused`: nothing was tried, for `reason`.
 */
export type SaveResult =
  | { readonly status: 'saved'; readonly version: string }
  | { readonly status: 'conflict'; readonly id: string }
  | { readonly status: 'missing'; readonly reason: JinshuMissingReason }
  | { readonly status: 'failed'; /** For logs. */ readonly error: string; /** For the person, when the app gave one. */ readonly notice?: string }
  | WouldDropResult
  | { readonly status: 'refused'; readonly reason: SaveRefusal };

/**
 * What came of a copy. The draft stays as it is.
 * - `saved`: the copy is written.
 * - `canceled`: the person closed the app's dialog.
 * - `failed`: the app's `saveAs` did not write it.
 * - `refused`: nothing was tried, for `reason`.
 */
export type SaveAsResult =
  | { readonly status: 'saved' }
  | { readonly status: 'canceled' }
  | { readonly status: 'failed'; /** For logs. */ readonly error: string; /** For the person, when the app gave one. */ readonly notice?: string }
  | WouldDropResult
  | { readonly status: 'refused'; readonly reason: SaveRefusal };

/**
 * What `refresh` found in the store.
 * - `unchanged`: the version the draft is based on, or the draft's own work under a new one.
 * - `reloaded`: another version, now shown; or with `discardEdits` the stored one.
 * - `conflict`: another version, while something here is unsaved, or was typed since `discardEdits` was asked for; it waits in `state.waiting` as `id`.
 * - `missing`: no document, or no access to it, for `reason`. What is shown stays.
 * - `failed`: the store could not be read, or holds no document (`error`). What is shown stays.
 */
export type RefreshResult =
  | { readonly status: 'unchanged' }
  | { readonly status: 'reloaded' }
  | { readonly status: 'conflict'; readonly id: string }
  | { readonly status: 'missing'; readonly reason: JinshuMissingReason }
  | { readonly status: 'failed'; readonly error: string };

/**
 * Why an answer was refused, beside the reasons a save has.
 * - `edited-meanwhile`: the draft was edited while it was carried out, which the answer did not know of. Ask again.
 * - `unreadable`: the stored version cannot be read, so it cannot take the place of the draft. Answer again later, or keep the draft.
 * - `not-allowed`: the document's rules do not take what was to go in. It can still be saved elsewhere.
 */
export type AnswerRefusal = SaveRefusal | 'edited-meanwhile' | 'unreadable' | 'not-allowed';

/**
 * What came of an answer to something in `state.waiting`.
 * - `settled`: done, and it is off the list.
 * - `canceled`: the person closed the app's dialog; it still waits.
 * - `refused`: it cannot be done as things stand, for `reason`; it still waits.
 * - `failed`: the answer needed the store, which did not do it; `state.waiting` has what waits now, such as a newer conflict.
 * - `none-waiting`: nothing with that id waits: it was answered already, or is another question by now.
 */
export type AnswerResult =
  | { readonly status: 'settled' }
  | { readonly status: 'canceled' }
  | { readonly status: 'none-waiting' }
  | WouldDropResult
  | { readonly status: 'refused'; readonly reason: AnswerRefusal }
  | { readonly status: 'failed'; /** For logs. */ readonly error: string; /** For the person, when the app gave one. */ readonly notice?: string };

/**
 * The person's answer to a suggestion.
 * - `accept`: it goes into the draft.
 * - `reject`: it goes away, and the draft stays as it is.
 */
export type SuggestionAnswer = 'accept' | 'reject';
/**
 * Which version stays in a conflict.
 * - `mine`: the draft, saved over the stored version.
 * - `theirs`: the stored version; `undo()` brings the draft back.
 * - `copy`: the stored version, once the draft is written elsewhere through the app's `saveAs`.
 */
export type ConflictAnswer = 'mine' | 'theirs' | 'copy';
/**
 * Whether lines of a Markdown file may go.
 * - `drop`: goes on with what was stopped, without the lines listed.
 * - `keep`: leaves things as they are: nothing is written, and `saveMode: 'auto'` does not ask about the same lines again.
 */
export type WouldDropAnswer = 'drop' | 'keep';
/**
 * What becomes of the changes of an earlier run.
 * - `keep`: the person goes on with them, and `auto` saves them.
 * - `discard`: the stored document is shown, or a new one from the `template` where there is none; `undo()` brings them back. With `missing: 'not-found'` and no `template`, the words stay on the page until it closes; nothing keeps them, and there is nothing to undo.
 */
export type RestoredDraftAnswer = 'keep' | 'discard';
/**
 * What becomes of what could not be put in its place.
 * - `insert`: it goes in below its place, or at the end where that is gone.
 * - `save-as`: it is written to a file of its own, through the app's `saveAs`.
 * - `discard`: it is deleted for good.
 */
export type DisplacedEditAnswer = 'insert' | 'save-as' | 'discard';
/**
 * What becomes of a draft that could not be opened here.
 * - `save-as`: it is written to a file of its own, through the app's `saveAs`.
 * - `discard`: it is deleted for good.
 */
export type AsideDraftAnswer = 'save-as' | 'discard';
/**
 * What becomes of a file that was not uploaded.
 * - `retry`: it is uploaded again; when the app closed since, the person chooses it again.
 * - `leave-out`: its block is taken out, which undo brings back; where it was to replace another file, that one stays.
 */
export type FailedUploadAnswer = 'retry' | 'leave-out';
/**
 * The person's answer to an agent that asks to save.
 * - `save`: the draft is saved.
 * - `decline`: nothing is saved, and the agent hears so.
 */
export type SaveRequestAnswer = 'save' | 'decline';

/**
 * Why an agent's request was refused, beside the reasons a save has.
 * - `denied`: the app denies such requests.
 * - `stopped`: the person stopped the agent and it has not read again.
 * - `would-drop`: lines of the Markdown file would be lost; the person is asked about them.
 * - `busy`: something has to be done first, such as a suggestion, a conflict, an upload or another agent's request.
 */
export type SaveRequestRefusal = SaveRefusal | 'would-drop' | 'denied' | 'busy' | 'stopped';

/**
 * What came of an agent's `requestSave`. `message` says it for the agent.
 * - `saved`: the store has the draft.
 * - `waiting`: the person is asked; a later `read` has the answer in `reviews`, once a save has ended.
 * - `refused`: nothing was tried, for `reason`.
 * - `failed`: it was tried, and the store does not have it; `error` is for logs.
 */
export type SaveRequestResult =
  | { readonly status: 'saved' }
  | { readonly status: 'waiting' }
  | { readonly status: 'refused'; readonly reason: SaveRequestRefusal; readonly message: string }
  | { readonly status: 'failed'; readonly error: string; readonly message: string };

/** An agent, to the document and to the person. */
export interface AgentIdentity {
  /** Tells its work from others': one for each conversation. */
  readonly id: string;
  /** The name the person reads. @default `id` */
  readonly label?: string;
}

/** Whose edit it is, and what it was made for. */
export interface EditOptions {
  /** The revision the edit was made for: one of something changed since, or that someone is typing in, is refused. @default the document as it is now */
  readonly base?: number;
  /** Whose step it is: the person's undo takes back only their own. @default 'app' */
  readonly by?: EditActor;
  /** What it was for, for the person: `state.history` has it. One line, cut at 200 characters. Without it the history says what was changed. */
  readonly note?: string;
}

/** What a save or a copy may go on without. */
export interface SaveOptions {
  /** Goes on without the words that `unfinished-text` is about; they stay in their field. Lines of the file never go with them: those have `answerWouldDrop`. @default false */
  readonly skipUnfinishedText?: boolean;
}

/** What an undo or a redo may take with it. */
export interface TakeBackOptions {
  /** Does it also where others changed the same words since: their changes there go with it, until this is taken back in turn. @default false */
  readonly includeLaterEdits?: boolean;
}

/**
 * One document's draft in Logic. Its methods act for the person or the app; `agent({ id, label })` acts as an agent. Pages
 * reach it through `documents.serve`.
 */
export interface JinshuSource {
  /** The key it was opened by. */
  readonly key: string;
  /** The format of its stored text, as in the options. */
  readonly format: JinshuFormat;
  /** How the document stands now. */
  getState(): JinshuSourceState;
  /** Calls `listener` after every change of the state, until what it returns is called. */
  subscribe(listener: (state: JinshuSourceState) => void): () => void;
  /** Applies the [edits](format.md#edits) as one step, all of them or none. */
  apply(ops: readonly AnyJinshuOp[], options?: EditOptions): EditResult;
  /** Undoes the person's last step, their answer to a suggestion included, which then waits again. What others did since stays; where they changed the same words, it is refused with `changedBy` and the `batchId`. */
  undo(): EditResult;
  /** Takes back one batch, an agent's included. */
  undo(batchId: string, options?: TakeBackOptions): EditResult;
  /** Brings back all of what was last undone, or is refused, and then still there to redo. */
  redo(options?: TakeBackOptions): EditResult;
  /** Saves the draft, with the words being typed on any page and once its files are uploaded: `refused` with `unfinished-text` where a page could not hand them over. Once it answers, `state.unsaved` is right. */
  save(options?: SaveOptions): Promise<SaveResult>;
  /** Writes a copy through the app's `saveAs`, with the words being typed and once its files are uploaded. */
  saveAs(options?: SaveOptions): Promise<SaveAsResult>;
  /** Looks at the store again, as when the page comes back: shows a newer document, unless something here is unsaved. */
  refresh(options?: {
    /** Gives up what is unsaved and shows the stored version; undo brings it back. Suggestions and what is kept aside still wait, and what is typed while it loads stays, as a conflict. @default false */
    readonly discardEdits?: boolean;
  }): Promise<RefreshResult>;
  /** Accepts or rejects a [suggestion](#suggestion). Undo brings it back for review. */
  answerSuggestion(id: string, answer: SuggestionAnswer, options?: {
    /** Use the `id` of each entry in `suggestion.changes` you want to answer. The other changes stay pending. */
    readonly only: readonly string[];
  }): EditResult;
  /** Answers every suggestion that waits, as one step. `applied` when any was answered; `problems` says why others were not, such as those that are `outdated`. */
  answerAllSuggestions(answer: SuggestionAnswer): EditResult;
  /** Settles a save conflict. `mine` saves over the stored version; `theirs` shows the stored version, and `undo()` brings the draft back; `copy` does so too, once it wrote the draft elsewhere, and is refused with `edited-meanwhile` when that lacks a later edit. */
  answerConflict(id: string, answer: ConflictAnswer, options?: SaveOptions): Promise<AnswerResult>;
  /** `drop` does what was stopped, without the lines listed; if more would go by now, it asks again. `keep` takes the question off the list. */
  answerWouldDrop(id: string, answer: WouldDropAnswer): Promise<AnswerResult>;
  /** Goes on with the unsaved changes of an earlier run, or back to the stored document, which undo takes back. */
  answerRestoredDraft(id: string, answer: RestoredDraftAnswer): Promise<AnswerResult>;
  /** Puts it in below its place, or at the end where that is gone; writes it to a file through the app's `saveAs`; or deletes it for good. A copy that cannot say all of it is refused with `would-drop`, and not written. */
  answerDisplacedEdit(id: string, answer: DisplacedEditAnswer): Promise<AnswerResult>;
  /** Writes a draft kept aside to a file through the app's `saveAs`, or deletes it for good. A copy that cannot say all of it is refused with `would-drop`, and not written. */
  answerAsideDraft(id: string, answer: AsideDraftAnswer): Promise<AnswerResult>;
  /** Answers a file that was not uploaded, by its block. `settled` for `retry` means it is on its way; if it fails again it waits again. */
  answerFailedUpload(id: string, answer: FailedUploadAnswer): Promise<AnswerResult>;
  /** Answers an agent's request to save. `settled` for `save` means the draft is stored; the agent reads what came of it. */
  answerSaveRequest(id: string, answer: SaveRequestAnswer): Promise<AnswerResult>;
  /** The draft as the file `save` would write it now; a Markdown file keeps the bytes of untouched blocks. */
  file(): string;
  /** The document as an agent has it: what it changes waits for the person unless it says `direct`. Keep it for the conversation: what was read is known to this handle only. */
  agent(agent: AgentIdentity): JinshuAgent;
  /** Stops the agent with that `id`, for the person: its stream ends, with what it wrote kept as a suggestion, and its edits, undos and requests to save are refused until it reads again. */
  stopAgent(agentId: string): void;
}

/** A source as one agent sees it. It remembers what was read through it: the app keeps the handle for as long as the agent works. */
export interface JinshuAgent {
  readonly origin: Origin;
  /** The document as markup with ids, and what the person decided after `since`. */
  read(options?: AgentReadOptions): AgentReadResult;
  /** Resolves once the revision passes `since` (an edit, an answer, a save it asked for), or when `signal` aborts. */
  waitForChange(since: number, signal?: AbortSignalLike): Promise<void>;
  /** Resolves once nothing of this agent's suggestion waits any more; at once when it was answered already. One that waits since an earlier run is waited for likewise. Rejects for an id that nobody here knows. */
  waitForReview(suggestionId: string, signal?: AbortSignalLike): Promise<ReviewDecision>;
  /** Submits the [edits](format.md#edits) as one change, all of them or none. An insert at the start or the end of the document needs no reading before. */
  apply(ops: readonly AnyJinshuOp[], options?: AgentApplyOptions): AgentEditResult;
  /** Writes blocks as markup arrives, shown on the page meanwhile; one stream per document at a time. */
  stream(options: AgentStreamOptions): JinshuStream;
  /** Takes back this agent's latest work, a waiting suggestion as much as a change that landed. */
  undo(): AgentUndoResult;
  /** Takes back the batch or suggestion with that id. */
  undo(id: string): AgentUndoResult;
  /** Saves by the source's `agentSave`: at once, after the person confirms, or never. Asked again while it waits, it keeps its place with the new `summary`, which the person reads. */
  requestSave(summary?: string): Promise<SaveRequestResult>;
  /** Shows the person that this agent is reading or writing in these blocks, or without any in the whole document; it clears itself shortly after, or at once with `null`. */
  activity(doing: AgentActivityKind | null, blockIds?: readonly string[]): void;
}
