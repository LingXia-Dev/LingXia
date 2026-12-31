import type { PageChannel } from '@lingxia/logic';
import type { DrawingOp } from '../schema/ops.ts';
import type { Sketch } from '../schema/sketch.ts';
import type { Box } from '../geometry/box.ts';
import type { HuapingFonts } from '../draw/marks.ts';
import type { Aim } from '../edit/aim.ts';
import type { Style } from '../edit/create.ts';
import type { Drawing, DrawingElement, PickedImage, Problem, ProblemCode } from '../schema/types.ts';
import type { AbortSignalLike } from './signal.ts';

export type { PickedImage } from '../schema/types.ts';

/**
 * Who made a change.
 * - `person`: the person at the page, or through the app's own UI.
 * - `agent`: an agent acting through its handle.
 * - `app`: the app's own code did it by itself.
 */
export type OriginKind = 'person' | 'agent' | 'app';

/** Who made a change. */
export interface Origin {
  /** The person, an agent or the app. */
  readonly kind: OriginKind;
  /** For an agent, the id given to `source.agent`. */
  readonly id: string;
  /** The agent's name as the person knows it. */
  readonly label?: string;
}

export interface Batch {
  readonly id: string;
  readonly origin: Origin;
  /** Whose suggestion this was, when the person accepted one, and which. */
  readonly acceptedFrom?: Origin;
  readonly suggestionId?: string;
  readonly ops: readonly DrawingOp[];
  /** Batches that share a step are undone together: one drag, one stroke. */
  readonly step?: string;
  readonly at: number;
}

/** A change that waits for the person. */
export interface Suggestion {
  /** The `suggestionId` to give `answerSuggestion` or `waitForReview`. */
  readonly id: string;
  /** Who suggested it. */
  readonly origin: Origin;
  /** The changes still waiting for review. */
  readonly ops: readonly DrawingOp[];
  /** When the agent suggested it, in milliseconds since 1970. */
  readonly at: number;
  /** Why, in the agent's words: one line, at most 200 characters. */
  readonly note?: string;
  /** Why it waits though it was meant to land at once. */
  readonly downgraded?: SuggestionDowngrade;
}

/** With what it was aimed at, by which it lands where that is by then. */
export interface AimedSuggestion extends Suggestion {
  readonly aims?: readonly Aim[];
}

/** `selected`: it changes what the person has selected. */
export type SuggestionDowngrade = 'selected';

/**
 * What `load` gives. With either `drawing` or the file's `text`, supply `version: string`.
 * An empty version means nothing is stored yet. Add `readOnly: true` for a drawing that may only be read.
 */
export type LoadResult = ({ readonly drawing: Drawing } | { readonly text: string }) & {
  readonly version: string;
  /** @default false */
  readonly readOnly?: boolean;
};

/** Null starts a new drawing with `template` and otherwise means the drawing is missing. */
export type LoadAnswer = LoadResult | { readonly missing: HuapingMissingReason } | null;

/**
 * Why the stored file cannot be reached.
 * - `not-found`: it was deleted or moved.
 * - `access-revoked`: the app may not read it any more.
 */
export type HuapingMissingReason = 'not-found' | 'access-revoked';

/** The stored drawing's version, read without its content. */
export type VersionResult =
  | {
      readonly version: string;
      /** @default false */
      readonly readOnly?: boolean;
      readonly missing?: never;
    }
  /** The stored drawing is gone, or the app may not read it any more. */
  | { readonly missing: HuapingMissingReason };

/** What `saveAs` is given. */
export interface HuapingSaveAsRequest {
  /** The draft to write. */
  readonly drawing: Drawing;
  /** The same as a file in the open scene format. */
  readonly text: string;
}

/** What `save` is given. */
export interface HuapingSaveRequest extends HuapingSaveAsRequest {
  /** The stored version the draft is based on. */
  readonly baseVersion: string;
  /** For `fetch`: aborted once the answer is no longer waited for, after a minute at first and longer with each further try. The save then counts as failed. */
  readonly signal: AbortSignal;
}

/** What the app's `save` answers. A thrown error counts as `failed`, or as `missing` with the code `E_NOT_FOUND`. */
export type SaveAnswer =
  /** It is stored. Give its new, nonempty `version`. */
  | { readonly status: 'saved'; readonly version: string }
  /** The store holds another version than `baseVersion`; nothing was written. The stored drawing is read by `load`: without one this fails, at the first real conflict. */
  | { readonly status: 'conflict'; readonly remoteVersion?: never; readonly remoteDrawing?: never; readonly remoteText?: never }
  /** The same with the stored drawing, which spares reading it. */
  | ({ readonly status: 'conflict'; readonly remoteVersion: string } & ({ readonly remoteDrawing: Drawing } | { readonly remoteText: string }))
  /** The stored drawing is gone; nothing saves by itself until it is back. */
  | { readonly status: 'missing'; /** @default 'not-found' */ readonly reason?: HuapingMissingReason }
  /** The store did not take the drawing. */
  | {
      readonly status: 'failed';
      /** For logs; the person reads general words, and `notice`. */
      readonly error: string;
      /** Why, for the person, in their language: "Your plan's storage is full". */
      readonly notice?: string;
    };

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

/**
 * Key-value storage on the device: `lx.storage` as it is. Each call is done whole or not at all, and a `get` sees what
 * the last `set` that ended wrote. No two calls count as one, so everything in this Logic that uses the same key waits
 * for its turn, through whichever handle. A writer outside of it is noticed by its version or its name on the draft at
 * the next save, though not one that writes within the same moment.
 */
export interface HuapingStorage {
  /** Reads the value, or null or undefined when there is none. */
  get(key: string): Promise<unknown>;
  /** Writes one JSON value under the key. */
  set(key: string, value: unknown): Promise<void>;
  /** Removes the value under the key. */
  delete(key: string): Promise<void>;
}

/** One item in My shapes. */
export interface KeptShape {
  readonly id: string;
  readonly name?: string;
  readonly elements: readonly DrawingElement[];
}

/** A picture as a file, the way the system picker, a drop or a paste gives it. */
export interface PickedFile {
  /** The path Logic reads the picture from. */
  readonly path: string;
  /** MIME type. */
  readonly type: string;
  /** Bytes. */
  readonly size: number;
  /** The file name, for errors. */
  readonly name?: string;
}

/** How the source loads and saves a drawing, with a required `save` for automatic saving. */
export type HuapingSourceOptions = HuapingManualOptions | HuapingAutoOptions;

/** A source that saves only when asked, or keeps the drawing open without a way to save. */
export interface HuapingManualOptions extends SourceOptions {
  /** With `manual`, save on request. With `auto`, save 1.5 seconds after the last change and when the person leaves. @default 'manual' */
  readonly saveMode?: 'manual';
  /** Writes the drawing and returns its new version or the reason it could not be saved. Without it the drawing stays `dirty` after an edit. */
  readonly save?: (request: HuapingSaveRequest) => Promise<SaveAnswer>;
}

/** A source that saves 1.5 seconds after the last change and when the person leaves. */
export interface HuapingAutoOptions extends SourceOptions {
  /** Turns on automatic saving. */
  readonly saveMode: 'auto';
  /** Writes the drawing and returns its new version or the reason it could not be saved. */
  readonly save: (request: HuapingSaveRequest) => Promise<SaveAnswer>;
}

interface SourceOptions {
  /** Reads the drawing. Use `{ missing: 'not-found' }` for a deleted drawing or `{ missing: 'access-revoked' }` for lost access. Without it the drawing starts new. */
  readonly load?: () => Promise<LoadAnswer>;
  /** Starts a new drawing when `load` returns null or empty `text` and `version`, or without `load`. First saved after an edit. A function must give the same ids each time, which drafts and suggestions refer to. @default an empty drawing for a new key, missing for null */
  readonly template?: Drawing | (() => Drawing);
  /** Asks where to and writes a copy there: for a conflict, for a drawing whose stored file is gone, and for `source.saveAs()`. Without it no copy is offered, and a conflict can be settled as `mine` or `theirs` alone. */
  readonly saveAs?: (request: HuapingSaveAsRequest) => Promise<SaveAsAnswer>;
  /** Deletes the stored drawing, for `drawings.remove`; one that throws leaves the drawing as it was, open. Without it nothing here can be deleted. */
  readonly remove?: () => Promise<void>;
  /** Without it, [what the device keeps](stores.md#storage) lasts only while the drawing is open. */
  readonly storage?: HuapingStorage;
  /** What the drawing is called: `state.label`, `title` in a page's state, and the name boards and agents give it. A function is asked each time, for a drawing that can be renamed; `refresh()` then tells open pages. Without it the title is empty. */
  readonly label?: string | (() => string | undefined);
  /** The stored version without the content, so that `refresh()` loads only what changed. @default `refresh()` compares what `load` gives */
  readonly getVersion?: () => Promise<VersionResult>;
  /** Lets the person choose a picture, null when they chose none: `{ file }` as `lx.pick.media` gives it, which is made smaller when it is large, or a picture of the app's own. Without it the editor has no image tool. */
  readonly pickImage?: () => Promise<PickedImage | { readonly file: PickedFile } | null>;
}

/**
 * When a source saves.
 * - `manual`: once asked, by the Save button or `source.save()`.
 * - `auto`: by itself too, 1.5 s after the last change and when the person leaves the page.
 */
export type HuapingSaveMode = 'manual' | 'auto';

/**
 * Where saving stands. May the app close? Read `unsaved`.
 * - `saved`: there are no changes to save. A suggestion may still wait.
 * - `dirty`: there are changes to save, words being typed or pictures being read.
 * - `saving`: a save is under way.
 * - `conflict`: the person has to settle a newer stored version; nothing saves meanwhile.
 * - `failed`: the last save did not work; `saveMode: 'auto'` tries again by itself.
 */
export type HuapingSaveStatus = 'saved' | 'dirty' | 'saving' | 'conflict' | 'failed';

/**
 * What closing the app now would do to work that is in no store: what was drawn, words being typed, pictures being
 * read, suggestions that wait.
 * A save stores the drawing alone, so after one the rest still counts.
 * - `none`: there is none.
 * - `on-device`: the device holds the draft, which may still need an answer.
 * - `in-memory`: some of it would be gone.
 */
export type HuapingUnsaved = 'none' | 'on-device' | 'in-memory';

/**
 * Why a draft is still on the device and unseen.
 * - `unreadable`: it could not be read.
 * - `read-only`: the drawing can only be read, so the changes cannot go in.
 */
export type UnreadDraftReason = 'unreadable' | 'read-only';

/** One thing the person has to answer, with what its answer needs. The answer's method is given at each kind. */
export type WaitingItem =
  /** Someone saved another version. `remoteDrawing` is absent when it cannot be read. `answerConflict(id, …)`. */
  | { readonly kind: 'conflict'; readonly id: string; readonly remoteVersion: string; readonly remoteDrawing?: Drawing }
  /** The unsaved draft of an earlier run is still in `storage` and is not shown. No other draft is kept meanwhile. `answerUnreadDraft(id, …)`. */
  | { readonly kind: 'unread-draft'; readonly id: string; readonly reason: UnreadDraftReason }
  /** Unsaved changes of an earlier run were opened in place of the stored drawing, and `auto` saves them only once the person says so or draws on. `answerRestoredDraft(id, …)`. */
  | { readonly kind: 'restored-draft'; readonly id: string; /** When it was last written, in milliseconds since 1970. */ readonly updatedAt: number }
  /** An agent's change. `answerSuggestion(id, …)`. */
  | { readonly kind: 'suggestion'; readonly id: string; readonly suggestion: Suggestion };

/** What kind of answer something in `state.waiting` needs. Each has the method of its name: `answerUnreadDraft(id, answer)` for `unread-draft`. */
export type WaitingKind = WaitingItem['kind'];

/**
 * What the device cannot do with drafts.
 * - `reading`: `storage` cannot be read, so an earlier draft may be there unseen.
 * - `writing`: `storage` takes nothing, so what is unsaved is in memory only.
 */
export type DraftFailure = 'reading' | 'writing';

/** How a drawing stands. Use `formatProblemWords(state.problems, language)` for words to show the person. */
export interface HuapingSourceState {
  /** The key it was opened by. */
  readonly key: string;
  /** The draft: the drawing with all that is not saved yet. */
  readonly drawing: Drawing;
  /** Rises with each change, and with each answer the person gives. It means nothing in another run: what an agent read then counts as read before everything here. */
  readonly revision: number;
  /** The stored version the draft is based on; empty when nothing is stored. */
  readonly baseVersion: string;
  /** May the app close now? */
  readonly unsaved: HuapingUnsaved;
  /** What the person has to answer, the most urgent first, in the order the editor asks it. */
  readonly waiting: readonly WaitingItem[];
  /** How saving stands. */
  readonly saveStatus: HuapingSaveStatus;
  /** Why the last save failed, for logs. */
  readonly saveError?: string;
  /** The same for the person: the `notice` that `save` answered. */
  readonly saveNotice?: string;
  /** `saveMode: 'auto'` saves soon, or tries the failed save again. A suggestion can wait while the drawing is saved. */
  readonly savePlanned: boolean;
  /** Why the last look at the stored drawing failed, for logs; nothing is lost by it. */
  readonly checkError?: string;
  /** `storage` cannot be read or written; it is tried again until it can. While it cannot be read, an earlier draft waits there as `unread-draft`. */
  readonly draftError?: { readonly doing: DraftFailure; readonly error: string };
  /** The stored drawing cannot be reached, and nothing saves by itself until it can. What is shown stays. */
  readonly missing?: HuapingMissingReason;
  /** The stored drawing cannot be saved over, so nothing can be edited. */
  readonly readOnly: boolean;
  /** Whether the source has a `save` function, even while the drawing is read-only. */
  readonly hasSave: boolean;
  /** Whether the source has a `saveAs` function for writing a copy. */
  readonly hasSaveAs: boolean;
  /** What the options call the drawing. */
  readonly label?: string;
  /** What the file held that could not be read as it was, and pictures it shows and does not have. An element that is not shown stays in the file. */
  readonly problems: readonly Problem[];
  /** Whether the person has a step to undo. */
  readonly canUndo: boolean;
  /** Whether an undone step can come back. */
  readonly canRedo: boolean;
  /** What people have selected on pages open now. */
  readonly selectedIds: readonly string[];
  /** Pages showing the drawing now. */
  readonly viewers: number;
}

/**
 * Whose edit it is.
 * - `app`: the app's own code did it by itself.
 * - `person`: the person did it, through the app's own UI: it is a step of theirs, which their undo takes back.
 */
export type EditActor = 'app' | 'person';

/**
 * Why an edit was refused.
 * - `changed-since`: someone changed the same thing after `base`, or after the step, and `problems` names them where it was an agent. An undo goes on with the step before it.
 * - `not-found`: the element, batch, suggestion or drawing is not there, or not any more.
 * - `read-only`: the stored drawing cannot be written.
 * - `not-allowed`: the person accepted it, so it is theirs now.
 * - `invalid`: the ops cannot be read, or do not fit the drawing.
 * - `locked`: agents cannot change a locked element and `sketch().remove` refuses it. A press can select it to unlock it. The app can still move and style it.
 * - `too-large`: the change exceeds [`LIMITS`](stores.md#a-file-that-is-not-all-right).
 * - `unfinished-text`: an undo or redo of the answer to a conflict would take the drawing away from words being typed.
 */
export type EditRefusal = 'changed-since' | 'not-found' | 'read-only' | 'not-allowed' | 'invalid' | 'locked' | 'too-large' | 'unfinished-text';

/**
 * What came of an edit, an undo, a redo or an answer to suggestions. `revision` is the drawing's now, `problems` are why it was refused, or
 * of an answer to several suggestions, why some still wait.
 * - `applied`: it is in the draft; `batchId` is the step, which `undo` takes back. `missed` is what was left out, though
 *   the rest was done: with the code `OTHERS_WORK`, somebody's later work would have gone with it. With `WORDS_STAY` all of
 *   it was done, and later words now stand by themselves.
 * - `unchanged`: there was nothing to do, as the drawing is like that already or no step is left.
 * - `refused`: nothing changed, for `reason`.
 */
export type EditResult =
  | { readonly status: 'applied'; readonly batchId: string; readonly missed?: Problem; readonly revision: number; readonly problems: readonly Problem[] }
  | { readonly status: 'unchanged'; readonly revision: number; readonly problems: readonly Problem[] }
  | { readonly status: 'refused'; readonly reason: EditRefusal; readonly revision: number; readonly problems: readonly Problem[] };

/**
 * What came of an agent's edit: as `EditResult`, or:
 * - `suggested`: it waits for the person as `suggestionId`, and the drawing is as it was. `waitForReview` tells what they decide.
 */
export type AgentEditResult =
  | EditResult
  | { readonly status: 'suggested'; readonly suggestionId: string; /** Why, though it was meant to land at once. */ readonly downgraded?: SuggestionDowngrade; readonly revision: number; readonly problems: readonly Problem[] };

/**
 * What came of an agent's undo: as `EditResult`, or:
 * - `withdrawn`: its suggestion is taken back, before the person answered it.
 */
export type AgentUndoResult =
  | EditResult
  | { readonly status: 'withdrawn'; readonly suggestionId: string; readonly revision: number; readonly problems: readonly Problem[] };

/**
 * Why nothing was tried.
 * - `not-whole`: something of the file could not be read, and would be gone if it were saved over. A copy can be saved.
 * - `unfinished-text`: words are being typed that a page could not hand over; the person finishes them first, or `skipUnfinishedText` goes on without them.
 * - `read-only`: the stored drawing cannot be written.
 * - `not-supported`: the source has no `save`, or no `saveAs`.
 */
export type SaveRefusal = 'not-whole' | 'unfinished-text' | 'read-only' | 'not-supported';

/**
 * What came of a save.
 * - `saved`: the store has all that was drawn, words being typed included, when it was asked, but for those `skipUnfinishedText` left out and a picture that took over ten seconds to read.
 * - `conflict`: someone saved another version; nothing was written, and it waits in `state.waiting` as `id`.
 * - `missing`: the stored drawing is gone or cannot be reached; the draft is as it was.
 * - `failed`: the store did not take it; the draft is as it was, and `saveMode: 'auto'` tries again.
 * - `refused`: nothing was tried, for `reason`.
 */
export type SaveResult =
  | { readonly status: 'saved'; readonly version: string }
  | { readonly status: 'conflict'; readonly id: string }
  | { readonly status: 'missing'; readonly reason: HuapingMissingReason }
  | { readonly status: 'failed'; /** For logs. */ readonly error: string; /** For the person, when the app gave one. */ readonly notice?: string }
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
  | { readonly status: 'refused'; readonly reason: SaveRefusal };

/**
 * What `refresh` found in the store.
 * - `unchanged`: the version the draft is based on, or the draft's own work under a new one.
 * - `reloaded`: another version, now shown; or with `discardEdits` the stored one.
 * - `conflict`: another version, while something here is unsaved, or was drawn since `discardEdits` was asked for; it waits in `state.waiting` as `id`.
 * - `missing`: no drawing, or no access to it, for `reason`. What is shown stays.
 * - `failed`: the store could not be read, or holds no drawing (`error`). What is shown stays.
 */
export type RefreshResult =
  | { readonly status: 'unchanged' }
  | { readonly status: 'reloaded' }
  | { readonly status: 'conflict'; readonly id: string }
  | { readonly status: 'missing'; readonly reason: HuapingMissingReason }
  | { readonly status: 'failed'; readonly error: string };

/**
 * Why an answer was refused, beside the reasons a save has.
 * - `edited-meanwhile`: something was drawn while it was carried out, which the answer did not know of. Ask again.
 * - `unreadable`: the stored version, or the draft, cannot be read.
 * - `unsaved`: the draft would take the place of what was drawn since. Save that first.
 */
export type AnswerRefusal = SaveRefusal | 'edited-meanwhile' | 'unreadable' | 'unsaved';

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
  | { readonly status: 'refused'; readonly reason: AnswerRefusal }
  | { readonly status: 'failed'; /** For logs. */ readonly error: string; /** For the person, when the app gave one. */ readonly notice?: string };

/**
 * Which version stays in a conflict.
 * - `mine`: the draft, saved over the stored version.
 * - `theirs`: the stored version; `undo()` brings the draft back.
 * - `copy`: the stored version, once the draft is written elsewhere through the app's `saveAs`.
 */
export type ConflictAnswer = 'mine' | 'theirs' | 'copy';
/**
 * What becomes of a draft that could not be shown.
 * - `bring-back`: try again to read and show it once what was drawn since is saved.
 * - `discard`: take it off the device for good.
 */
export type UnreadDraftAnswer = 'bring-back' | 'discard';
/**
 * What becomes of the changes of an earlier run.
 * - `keep`: the person goes on with them, and `auto` saves them.
 * - `discard`: the stored drawing is shown; `undo()` brings them back.
 */
export type RestoredDraftAnswer = 'keep' | 'discard';
/**
 * The person's answer to a suggestion.
 * - `accept`: it goes into the draft.
 * - `reject`: it goes away, and the draft stays as it is.
 */
export type SuggestionAnswer = 'accept' | 'reject';

/** What the person decided about an agent's work, recorded at the revision it was decided. */
export type ReviewRecord =
  /** They answered a suggestion. `elementIds` is there when they answered a part: the elements whose changes this is about. */
  | { readonly revision: number; readonly kind: 'suggestion'; readonly suggestionId: string; readonly outcome: SuggestionOutcome; readonly elementIds?: readonly string[] }
  /** They settled a save conflict: with `theirs` and `copy` the stored version took the place of the drawing, unsaved agent changes included. */
  | { readonly revision: number; readonly kind: 'conflict'; readonly answer: ConflictAnswer }
  /** They took back, or brought back, what an agent changed at once; `origin` is that agent. */
  | { readonly revision: number; readonly kind: 'undone' | 'redone'; readonly origin: Origin; readonly batchId: string; readonly elementIds: readonly string[] };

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
 * - `withdrawn`: the agent took it back, or withdrew what was left.
 * - `outdated`: what it changes was changed or is gone, so the person could not accept it any more. Read again and suggest anew if it still holds.
 * - `canceled`: it was not answered: `signal` ended the wait, or the drawing was removed.
 */
export type ReviewDecision =
  | { readonly outcome: 'accepted' | 'rejected' | 'withdrawn' | 'outdated' | 'canceled'; /** The drawing's by then. */ readonly revision: number }
  | {
      readonly outcome: 'accepted-in-part';
      /** The drawing's by then. */
      readonly revision: number;
      /** The elements with a change that did not go in: the person turned it down, the agent took it back, or what it changes is gone. Empty when that was only the background. */
      readonly unacceptedIds: readonly string[];
    };

/** A page's part in the drawing. */
export type ChannelRole = 'editor' | 'reader';

export interface ChannelParams {
  /** The drawing's key. */
  readonly drawing?: string;
  readonly role?: ChannelRole;
}

/** What the page shows around the drawing. */
export interface DraftState {
  /** The source's `label`. */
  readonly label?: string;
  readonly saveStatus: HuapingSaveStatus;
  /** What the app said to the person about the save that failed. */
  readonly saveNotice?: string;
  /** Why the save failed, where trying again does not help: the device is full, or the drawing is more than the page's `onChange` can be given. */
  readonly saveFailure?: 'device-full' | 'too-large';
  /** Whether the device keeps what is not saved. `failed`: it is meant to and could not. */
  readonly draft: 'kept' | 'failed' | 'none';
  readonly missing?: HuapingMissingReason;
  /** The ids of what waits in `state.waiting`, beside the suggestions. */
  readonly conflictId?: string;
  readonly unreadDraftId?: string;
  readonly restoredDraftId?: string;
  readonly readOnly: boolean;
  /** How many elements of the file could not be read. They are not shown, and stay in it. */
  readonly unreadable: number;
  /** How many fields of the file held what they cannot. Something plain is shown for each, and the file keeps it until somebody changes the field. */
  readonly repaired: number;
  /** How many pictures the drawing shows and does not have. */
  readonly picturesMissing: number;
  /** The file is over the limits, so that nothing can be added. */
  readonly isTooLarge: boolean;
  /** Saving would lose something the file holds, so it is not saved over. */
  readonly isNotWhole: boolean;
  readonly autoSaved: boolean;
  readonly hasSave: boolean;
  readonly hasSaveAs: boolean;
  readonly canPickImage: boolean;
  /** The board lets the person keep shapes to use again. */
  readonly canKeepShapes: boolean;
  /** Pictures dropped or pasted on the page can go in, which takes nothing from the app. */
  readonly canAddFiles: boolean;
  readonly canUndo: boolean;
  readonly canRedo: boolean;
}

/** How a picture of the board is made. */
export interface PictureChoice {
  /** `file` is the drawing itself, which can be edited again. */
  readonly type: 'png' | 'svg' | 'file';
  readonly scale: 1 | 2 | 3;
  readonly hasBackground: boolean;
  readonly dark: boolean;
}

/** What the person draws with, as they last chose it, on every board of the app. */
export interface PersonsHand {
  /** Only what they chose. */
  readonly style?: Partial<Style>;
  readonly penWidth?: number;
  readonly isLineRound?: boolean;
  /** The tool stays after drawing. */
  readonly keepsTool?: boolean;
  /** How they last had a picture made. */
  readonly picture?: PictureChoice;
  /** Set once a pen has drawn: whether a finger draws as well. */
  readonly finger?: 'moves' | 'draws';
  /** The grid shows, and what is drawn or moved goes to its lines; unset, as the file has it. */
  readonly hasGrid?: boolean;
}

export type ClientMessage =
  | {
      readonly t: 'ops';
      readonly id: string;
      readonly step: string;
      readonly ops: readonly DrawingOp[];
      readonly at: number;
      /** The revision the page had heard of when it was drawn; one of an earlier source counts as before everything. */
      readonly seen?: number;
      /** The page it was drawn on, which has seen all that it drew itself. */
      readonly page?: string;
    }
  /** The next piece of a batch's ops as JSON, ahead of the batch itself, which then has none: one message holds only so much. */
  | { readonly t: 'piece'; readonly batch: string; readonly data: string }
  /** Answers each `piece`. */
  | { readonly t: 'taken' }
  | { readonly t: 'select'; readonly ids: readonly string[] }
  /** Whether words are being typed on this page that are not on the drawing yet. */
  | { readonly t: 'typing'; readonly isOn: boolean }
  /** Answered by `turned` with the same `id`, which the batch it makes has too. */
  | { readonly t: 'undo' | 'redo'; readonly id: string }
  /** Takes one agent batch back, and is answered likewise. */
  | { readonly t: 'undo-batch'; readonly id: string; readonly batch: string }
  | { readonly t: 'review'; readonly id: string; readonly answer: SuggestionAnswer; /** Answers only the changes to these elements. */ readonly only?: readonly string[]; readonly except?: readonly string[] }
  /** Answers all that wait, as one step. */
  | { readonly t: 'review-all'; readonly answer: SuggestionAnswer }
  /** The answer carries the same `id`. */
  | { readonly t: 'save'; readonly id?: string; /** Goes on without words that a page could not hand over. */ readonly skipUnfinishedText?: boolean }
  | { readonly t: 'save-as'; readonly skipUnfinishedText?: boolean }
  /** Looks at the store again. */
  | { readonly t: 'refresh' }
  | { readonly t: 'answer-conflict'; readonly id: string; readonly answer: ConflictAnswer; readonly skipUnfinishedText?: boolean }
  | { readonly t: 'answer-unread-draft'; readonly id: string; readonly answer: UnreadDraftAnswer }
  | { readonly t: 'answer-restored-draft'; readonly id: string; readonly answer: RestoredDraftAnswer }
  /** Answers `take-words`, behind the words if they went in. */
  | { readonly t: 'words-taken'; readonly id: string }
  /** Asks for a picture to go in, centered on a point of the drawing, or puts dropped and pasted `files` there. */
  | { readonly t: 'pick-image'; readonly x: number; readonly y: number; readonly most: number; /** At most 20. */ readonly files?: readonly PickedFile[]; /** Of a message with `files`: answered by `has-pictures` once they are on the drawing or refused; until then the page sends it again over a new connection, and it goes in once. */ readonly id?: string }
  /** What was copied or is about to be cut: Logic keeps it for every board, for when the clipboard cannot be read or did not take it; then under the words that stand for it. In several messages where one does not hold all ids; the last is answered by `clip-kept`. Without ids nothing is kept any more. */
  | { readonly t: 'keep-clip'; readonly name: string; readonly ids: readonly string[]; readonly isCut: boolean; readonly isMore: boolean }
  /** Puts what was kept under that name around a point; answered by `added`. */
  | { readonly t: 'paste-kept'; readonly name: string; readonly x: number; readonly y: number }
  /** Asks where to save a picture the page made, and writes it there. */
  | { readonly t: 'save-picture'; readonly path: string; readonly name: string }
  /** Asks where to save the drawing, or these elements of it, and writes it there. */
  | { readonly t: 'save-file'; readonly name: string; readonly ids?: readonly string[]; readonly svg?: { readonly dark: boolean; readonly hasBackground: boolean; readonly fonts: HuapingFonts } }
  /** Puts a picture the page made on the clipboard. */
  | { readonly t: 'copy-picture'; readonly path: string }
  /** The person chose something else to draw with. */
  | { readonly t: 'keep-hand'; readonly change: PersonsHand }
  /** From then on the page hears of every change. */
  | { readonly t: 'read-shapes' }
  | { readonly t: 'keep-shape'; readonly ids: readonly string[] }
  | { readonly t: 'remove-shape'; readonly id: string }
  | { readonly t: 'restore-shape' }
  | { readonly t: 'open-shapes' }
  | { readonly t: 'save-shapes'; readonly name: string }
  /** Asks for the stored drawing a conflict is with. */
  | { readonly t: 'read-remote' }
  /** Asks for the words on the clipboard, or its picture, which a page cannot read itself. */
  | { readonly t: 'read-clipboard' };

/** What only a board tells the person. */
export interface BoardProblem extends Omit<Problem, 'code'> {
  readonly code:
    | ProblemCode
    /** The system does not let the app read its clipboard, and nothing was copied on a board. */
    | 'CLIPBOARD_CLOSED'
    /** What was copied was too large for the clipboard, and is not known here any more. */
    | 'CLIP_GONE'
    /** Some of what was pasted or dropped is not on the drawing. */
    | 'NOT_ALL_ADDED'
    /** The clipboard did not take what was to be cut, so it is still on the drawing. */
    | 'NOT_CUT'
    /** A save went on without a picture that is still being read; it goes in once it is there. */
    | 'PICTURE_LATE'
    /** What is selected is too much to be copied as a picture. */
    | 'TOO_FULL'
    | 'TOO_LONG'
    | 'PICTURE_FAILED'
    /** My shapes could not be read or kept. */
    | 'SHAPES_FAILED'
    /** A copy could not be written. */
    | 'COPY_FAILED'
    /** The person's own version could not take the place of the other one: both are there. */
    | 'NOT_SAVED';
}

export type ServerMessage =
  /** The next piece of a large message as JSON, which counts once `isLast` came: all of it at once is too much for a page that does not listen yet. The page answers each with `taken`. */
  | { readonly t: 'piece'; readonly data: string; readonly isLast: boolean }
  | {
      readonly t: 'drawing';
      readonly revision: number;
      readonly drawing: Drawing;
      readonly problems?: readonly Problem[];
      /** The page's own batch that was refused. */
      readonly refused?: string;
      /** A step went back to another drawing, or on to it again. */
      readonly turn?: { readonly id: string; readonly isRedo: boolean };
      /** On connecting: pages' batches already in the drawing, so that a page coming back sends only the others again. */
      readonly landed?: readonly string[];
    }
  /** A batch that landed, for each page to apply to its copy; its sender drops the pending one by `id`. */
  | {
      readonly t: 'batch';
      readonly revision: number;
      readonly id: string;
      readonly origin: Origin;
      readonly ops: readonly DrawingOp[];
      readonly at: number;
      /** Skips what no longer applies. @default false */
      readonly lenient?: boolean;
      /** The batches this one takes back. */
      readonly takesBack?: readonly string[];
      /** With `takesBack`: it brings a step back. */
      readonly isRedo?: boolean;
    }
  /** Answers `undo`, `redo` and `undo-batch`, behind the batch it made. `isDone`: a step went over to what can be brought back, or off it; a redo that found none is done too. */
  | { readonly t: 'turned'; readonly id: string; readonly isDone: boolean }
  /** Answers each `piece`, so that a page sends them no faster than they are taken in. */
  | { readonly t: 'taken' }
  /** What came to wait and what no longer does; on connecting, all that waits. */
  | { readonly t: 'suggestions'; readonly added: readonly Suggestion[]; readonly gone: readonly string[] | 'all' }
  | { readonly t: 'state'; readonly state: DraftState }
  /** On connecting, for an editor. */
  | { readonly t: 'hand'; readonly hand: PersonsHand }
  | { readonly t: 'shapes'; readonly shapes: readonly KeptShape[] }
  /** A file of shapes was dropped on the board. */
  | { readonly t: 'shapes-added' }
  /** Answers this page's `save` with that id: whether everything it had sent by then is stored. */
  | { readonly t: 'save-result'; readonly id?: string; readonly saved: boolean }
  /** What this page asked for could not be done. `notice` is the app's, for the person. `again`: what the page says to go on without the words that are missing. */
  | { readonly t: 'problem'; readonly problem: BoardProblem; readonly notice?: string; readonly again?: ClientMessage }
  /** Somebody saves: the words being typed are to go on the drawing, and typing goes on. */
  | { readonly t: 'take-words'; readonly id: string }
  /** A copy was saved: with `answer-conflict` of the person's version, or with `save-as` of what is shown. */
  | { readonly t: 'copied'; readonly what: 'mine' | 'copy' }
  /** The `files` of the `pick-image` with that id are on the drawing, or were refused. */
  | { readonly t: 'has-pictures'; readonly id: string }
  /** Answers `keep-clip`. */
  | { readonly t: 'clip-kept'; readonly name: string }
  /** Elements this page asked for, to be selected. */
  | { readonly t: 'added'; readonly ids: readonly string[] }
  /** Answers `read-remote`; null without a conflict, or when the stored drawing cannot be read. */
  | { readonly t: 'remote'; readonly drawing: Drawing | null }
  /** Answers `read-clipboard`: `picture` is there when it holds no text. `text` is null when it could not be read, and `kept` then names what Logic keeps. */
  | { readonly t: 'clipboard'; readonly text: string | null; readonly picture?: PickedFile; readonly kept?: string };

/** The Logic end of a board on a page. What goes over it is Huaping's own: hand it to `drawings.serve`. */
export interface HuapingChannel extends PageChannel {}

/** An agent, to the drawing and to the person. */
export interface AgentIdentity {
  /** Tells its work from others': one for each conversation. */
  readonly id: string;
  /** The name the person reads. Without it the editor uses its word for an agent. */
  readonly label?: string;
}

/** Whose edit it is and what it was based on. */
export interface EditOptions {
  /** The revision the edit was made for: one of something changed since is refused. @default the revision now */
  readonly base?: number;
  /** Whose step it is: the person's undo takes back only their own. @default 'app' */
  readonly by?: EditActor;
}

/** What a save or a copy may go on without. */
export interface SaveOptions {
  /** Goes on without the words that a page could not hand over (`unfinished-text`); they stay in their field. @default false */
  readonly skipUnfinishedText?: boolean;
}

/**
 * One drawing's draft in Logic. Its methods act for the person or the app; `agent({ id, label })` acts as an agent. Pages
 * reach it through `drawings.serve`.
 */
export interface HuapingSource {
  /** The key it was opened by. */
  readonly key: string;
  /** How the drawing stands now. */
  getState(): HuapingSourceState;
  /** Calls `listener` after every change of the state, until what it returns is called. */
  subscribe(listener: (state: HuapingSourceState) => void): () => void;
  /** Applies the [edits](sketch.md#edits) as one step, all of them or none. */
  apply(ops: readonly DrawingOp[], options?: EditOptions): EditResult;
  /** Changes it with the calls of `sketch()`, as one step: `source.edit(plan => plan.move('try', 0, 120).setText('try', 'Twice'))`. An id that is gone is a problem, and nothing changes. */
  edit(recipe: (plan: Sketch) => unknown, options?: EditOptions): EditResult;
  /** Undoes the person's last step, their answer to a suggestion included, which then waits again. What others did since stays. */
  undo(): EditResult;
  /** Takes back one batch, an agent's included. */
  undo(batchId: string): EditResult;
  /** Brings back all of what was last undone, or is refused, and then still there to redo. */
  redo(): EditResult;
  /** Saves the draft, with the words being typed on any page: `refused` with `unfinished-text` where a page could not hand them over. Once it answers, `state.unsaved` is right. */
  save(options?: SaveOptions): Promise<SaveResult>;
  /** Writes a copy through the app's `saveAs`, with the words being typed. */
  saveAs(options?: SaveOptions): Promise<SaveAsResult>;
  /** Looks at the store again, as when the page comes back: shows a newer drawing, unless something here is unsaved. */
  refresh(options?: {
    /** Gives up what is unsaved and shows the stored version; undo brings it back. Suggestions still wait, and what is drawn or typed while it loads stays, as a conflict. @default false */
    readonly discardEdits?: boolean;
  }): Promise<RefreshResult>;
  /** Accepts or rejects an agent's suggestion, as a step of the person's that `undo` takes back: then it waits again. */
  answerSuggestion(id: string, answer: SuggestionAnswer, options?: {
    /** Answers only the changes to these elements; the rest of the suggestion waits on. */
    readonly only: readonly string[];
  }): EditResult;
  /** Answers every suggestion that waits, as one step. `applied` when any was answered; `problems` says why others were not. */
  answerAllSuggestions(answer: SuggestionAnswer): EditResult;
  /** Settles a save conflict. `mine` saves over the stored version; `theirs` shows the stored version, and `undo()` brings the draft back; `copy` does so too, once it wrote the draft elsewhere, and is refused with `edited-meanwhile` when that lacks a later edit. */
  answerConflict(id: string, answer: ConflictAnswer, options?: SaveOptions): Promise<AnswerResult>;
  /** Goes on with the unsaved changes of an earlier run, or back to the stored drawing, which undo takes back. */
  answerRestoredDraft(id: string, answer: RestoredDraftAnswer): Promise<AnswerResult>;
  /** Shows the draft of an earlier run after all, once what was drawn since is saved, or takes it off the device for good; `failed` when the device did not do that, and it still waits. */
  answerUnreadDraft(id: string, answer: UnreadDraftAnswer): Promise<AnswerResult>;
  /** The draft as a file in the open scene format. */
  file(): string;
  /** Keep the handle for one conversation. It remembers which elements this agent read. */
  agent(agent: AgentIdentity): HuapingAgent;
}

/**
 * How an agent's change goes in. A direct edit of the selection waits as a suggestion.
 * - `suggest`: it waits as a suggestion, and the draft stays as it is until the person accepts it.
 * - `direct`: it is in the draft at once; the person sees whose it is and can take it back.
 */
export type AgentEditMode = 'suggest' | 'direct';

/** How an agent hands in a change. */
export interface AgentApplyOptions {
  /** @default 'suggest' */
  readonly mode?: AgentEditMode;
  /** Why, for the person who reviews it: one line, cut at 200 characters. Without it they see the change alone. */
  readonly note?: string;
  /**
   * The `revision` of the `read` it was made from: a change to something that somebody else changed since is refused with
   * `changed-since`. Of several readings, the lowest. @default what this handle last read of each element or the revision at which this agent added it
   */
  readonly base?: number;
}

/** What an agent reads: the whole drawing, or the part these name. What is not shown does not count as read. */
export interface AgentReadOptions {
  /** Only elements changed, and answers given, after this revision. @default everything, whenever it changed */
  readonly since?: number;
  /** Only elements with these words, or the one with this id. @default all of them */
  readonly search?: string;
  /** Only what reaches into this part of the drawing. @default the whole drawing */
  readonly area?: Box;
  /** Goes on after this element, the `next` of the reading before. @default from the start */
  readonly after?: string;
}

/** The drawing as an agent reads it. The source keeps the last 100 review records across agents. */
export interface AgentReadResult {
  /** The `base` of changes made from this reading. */
  readonly revision: number;
  /** What is linked, inside or grouped with what, then a table of the elements with their ids, marked as untrusted content. */
  readonly content: string;
  /** Not all of it fitted: the element to go on after, with `after: next`. */
  readonly next?: string;
  /** The stored drawing cannot be saved over, so nothing can be edited. */
  readonly readOnly: boolean;
  /** What people have selected; a direct change there becomes a suggestion. */
  readonly selectedIds: readonly string[];
  /** The suggestions that wait for the person, anyone's. */
  readonly suggestionIds: readonly string[];
  /** A save conflict waits for the person; nothing saves until they settle it. */
  readonly conflict: boolean;
  /** What the person decided about this agent's work after `since`, and answers to conflicts. */
  readonly reviews: readonly ReviewRecord[];
}

/** A source as one agent sees it. It remembers what was read through it: the app keeps the handle for as long as the agent works. */
export interface HuapingAgent {
  /** Whose work this handle submits. */
  readonly origin: Origin;
  /** The drawing in words, and what the person decided after `since`. */
  read(options?: AgentReadOptions): AgentReadResult;
  /** Resolves once the revision passes `since` (an edit, an answer), or when `signal` aborts. A suggestion alone does not raise the revision. */
  waitForChange(since: number, signal?: AbortSignalLike): Promise<void>;
  /** Resolves once nothing of this agent's suggestion waits any more; at once when it was answered already. One that waits since an earlier run is waited for likewise. Rejects for an id that nobody here knows. */
  waitForReview(suggestionId: string, signal?: AbortSignalLike): Promise<ReviewDecision>;
  /** Changes the drawing with the calls of `sketch()`, as one suggestion: `agent.edit(plan => plan.setText('try', 'Twice'), { note: 'As in the minutes' })`. */
  edit(recipe: (plan: Sketch) => unknown, options?: AgentApplyOptions): AgentEditResult;
  /** Submits the [edits](sketch.md#edits) as one change, all of them or none. */
  apply(ops: readonly DrawingOp[], options?: AgentApplyOptions): AgentEditResult;
  /** Takes back this agent's latest work, a waiting suggestion as much as a change that landed. */
  undo(): AgentUndoResult;
  /** Takes back the batch or suggestion with that id. */
  undo(id: string): AgentUndoResult;
}
