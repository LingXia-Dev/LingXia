import { type Clip, clipOf, cutOf, pasteOps } from '../edit/clipboard.ts';
import { drawingToSvg } from '../draw/svg.ts';
import { addOps, withParts } from '../edit/edit.ts';
import { newId, newImage } from '../edit/create.ts';
import type { Box } from '../geometry/box.ts';
import { roughMeter } from '../geometry/text.ts';
import { type DrawingOp, applyOps, asKnown, isSameValue } from '../schema/ops.ts';
import { nearIn } from '../schema/near.ts';
import { fieldsLeft, withoutEdits } from '../schema/originals.ts';
import { emptyDrawing, fileOf, indentOf, parseDrawing, picturesMissing, serializeDrawing } from '../schema/parse.ts';
import { runRecipe } from '../schema/recipe.ts';
import { type Sketch, SketchError, sketch } from '../schema/sketch.ts';
import type { Drawing, DrawingElement, PickedImage, Problem } from '../schema/types.ts';
import { withFollowers } from './followers.ts';
import { type Line, lineTo } from './line.ts';
import { toldTo } from './describe.ts';
import { type Answered, DRAFT, type Draft, type DraftKeeper, type Waiting, draftOf, printOf } from './draft.ts';
import { type Aim, aimedAnew, aimsOf, settledAims } from '../edit/aim.ts';
import { ghostOf } from './ghost.ts';
import { NotKept } from './keep.ts';
import { type Joints, type Late, applyLate, applyPersons, jointsOf, wordsBeside } from './late.ts';
import { LIMITS, isTooLarge, overLimit, pictureBytes } from './limits.ts';
import { lockedForAgents, lockedProblem, lockedSince } from './locks.ts';
import { type Change, type Harm, type Name, type Rights, asSuggested, asWritten, attachedTo, changeOf, changedIn, harmOf, missingFrom, othersWork, sparing, takingBack } from './net.ts';
import { idsIn, split } from './partial.ts';
import { handIn, keepHand } from './hand.ts';
import { shapesIn, shapesText, withoutPictures } from './shapes.ts';
import { copyPicture, isDrawingFile, isShapesFile, pickShapes, readClip, readShapesFile, readClipboard, readImage, savePicture, saveText } from './picture.ts';
import { report } from './report.ts';
import { type Began, beganBefore, beginning, goOn, leftOf } from './began.ts';
import { joined, stepOf, trimmed } from './history.ts';
import { type AbortSignalLike, after, withDeadline } from './signal.ts';
import { type Watch, lostIn, watchOver } from './whole.ts';
import type {
  AgentEditResult, AgentIdentity, AgentUndoResult, AimedSuggestion, AnswerRefusal, AnswerResult, BoardProblem, Batch, ChannelParams, ClientMessage, ConflictAnswer, DraftState, EditOptions, EditRefusal, EditResult, HuapingAgent, HuapingChannel,
  HuapingMissingReason, HuapingSaveAsRequest, HuapingSaveRequest, HuapingSaveStatus, HuapingSource, HuapingSourceOptions, HuapingSourceState, HuapingUnsaved, LoadResult, Origin, PickedFile, RefreshResult,
  RestoredDraftAnswer, ReviewDecision, ReviewRecord, SaveAsAnswer, SaveAsResult, SaveOptions, SaveRefusal, SaveResult, ServerMessage, Suggestion, SuggestionAnswer, UnreadDraftAnswer, UnreadDraftReason, VersionResult, WaitingItem,
} from './types.ts';

const AUTO_SAVE_MS = 1_500;
/** After a save or a draft that failed, the first pause before the next try; each one after it is twice as long. */
const RETRY_MS = { first: 2_000, most: 60_000 };
const KEEP_DRAFT_MS = 400;
/** The pauses before a draft that cannot be read is tried again, while the board still waits for it. */
const READ_AGAIN_MS = [100, 400];
/** Someone who draws without a pause waits no longer than this for a save, or for the draft to be kept. */
const LONGEST_WAIT_MS = { save: 3_000, draft: 1_000 };
const REVIEW_LENGTH = 100;
/** Batches a page may still ask about after its connection broke. */
const LANDED_LENGTH = 500;
const MOST_FILES = 20;
const MOST_UNANSWERED = 20;
const MOST_NOTE = 200;
/** Suggestions whose end is remembered, for an agent that asks later. */
const MOST_ENDED = 500;
/** How long an answer waits for the device to take the draft or let go of it, so that `unsaved` is right by then. */
const DRAFT_GONE_MS = 2_000;
/** How long a save waits for a page to put the words being typed there on the drawing. */
const WORDS_MS = 4_000;
/** One that takes longer to read is given up, so that the others go in. */
const PICTURE_MS = 20_000;
/** How long the first try of a save may take, and how long any. */
const SAVE_MS = { first: 60_000, most: 480_000 };
const PICTURE_GAP = 20;

const PERSON: Origin = { kind: 'person', id: 'person' };
const APP: Origin = { kind: 'app', id: 'app' };
const ELSEWHERE: Origin = { kind: 'app', id: 'the stored drawing' };

function originOf(options: EditOptions = {}): Origin {
  checkNames('an edit', options, ['base', 'by']);
  const { by = 'app' } = options;
  checkAnswer('by', by, ['app', 'person']);
  if ('base' in options) checkBase(options.base);
  return by === 'person' ? PERSON : APP;
}

/** Each source counts from a place of its own, so that a revision of an earlier one is never taken for one of this. */
const firstRevision = () => 1e12 + Math.floor(Math.random() * 8e12);

/** What a change came to. Without a `batchId` nothing landed: it was refused, or so already. */
interface Landing {
  readonly revision: number;
  readonly batchId?: string;
  readonly problems: readonly Problem[];
  readonly missed?: Problem;
}

const REASONS: Partial<Record<Problem['code'], EditRefusal>> = {
  READ_ONLY: 'read-only', NOT_OPEN: 'not-found', NO_ELEMENT: 'not-found', STALE_ELEMENT: 'changed-since', OTHERS_WORK: 'changed-since', LOCKED_ELEMENT: 'locked', TOO_LARGE: 'too-large',
};
const refusedFor = ({ revision, problems }: Landing, reason: EditRefusal = REASONS[problems[0]?.code] ?? 'invalid') => ({ status: 'refused', reason, revision, problems }) as const;
const resultOf = (landing: Landing): EditResult => {
  const { revision, batchId, problems, missed } = landing;
  if (batchId !== undefined) return { status: 'applied', batchId, ...(missed ? { missed } : {}), revision, problems };
  return problems.length ? refusedFor(landing) : { status: 'unchanged', revision, problems };
};

/** Another version of the drawing that the person is asked about. */
interface Conflict {
  readonly id: string;
  readonly remote: LoadResult;
  /** Null when it cannot be read. */
  readonly drawing: Drawing | null;
}

export interface Landed {
  /** Brought back by a redo, all batches of the step are one. */
  readonly batches: readonly Batch[];
  /** What takes it back. */
  readonly inverse: readonly DrawingOp[];
  /** How the arrows, labels and things in frames stood that it changed or left behind. */
  readonly joints: Joints;
  /** What it put in and took out. */
  readonly change: Change;
  /** How often the drawing had been changed but by a person's steps, one after the other. */
  readonly others: number;
  /** An agent took a change of its own back: the person may take that back, the agent not. */
  readonly isTakingBack?: boolean;
  /** The step that took the stored version in place of the person's own, or went back: the drawing it left. */
  readonly swap?: Stand;
  /** The answers to suggestions that the step gave: taken back, they wait again. */
  readonly answers?: readonly Answer[];
}

/** One answer to a suggestion. */
interface Answer extends Answered {
  /** The suggestion as it waited, what of it was answered, and what waited on. */
  readonly before: AimedSuggestion;
  readonly part: AimedSuggestion;
  readonly rest: AimedSuggestion | null;
  /** The elements it named, where it was to a part. */
  readonly named?: readonly string[];
}

/** What became of a suggestion, for the agent that asks. */
interface Fate {
  readonly by: string;
  readonly answered: readonly Answered[];
  /** The rest of it went without an answer. */
  readonly end?: { readonly outcome: 'withdrawn' | 'outdated'; readonly ids: readonly string[] };
  readonly revision: number;
}

/** All there is to a drawing that another one takes the place of. */
interface Stand {
  readonly drawing: Drawing;
  readonly baseVersion: string;
  readonly indent: string | number;
  readonly readOnly: boolean;
  readonly unsafe: string | null;
  readonly unsafeNow: string | null;
  readonly fileProblems: readonly Problem[];
  readonly watch: Watch | null;
  readonly marks: ReadonlyMap<string, Mark>;
  readonly log: readonly Landed[];
  /** Suggestions that said nothing any more about the one that took its place. */
  readonly outdated: readonly Suggestion[];
  /** The steps there were once the way back was gone. */
  readonly known?: ReadonlySet<Landed>;
}

/** `failed`: the source stays open, since ending it would lose words being typed, or what is neither saved nor kept as a draft. */
export type CloseResult = { readonly status: 'closed' } | { readonly status: 'failed'; readonly error: string };

/** A source that nothing was loaded into yet: it takes no edit and saves nothing until `open` is done. */
export interface UnopenedSource extends HuapingSource {
  /** Loads the stored drawing, or the draft a crash left behind. */
  open(): Promise<void>;
  /** Answers one board's channel. */
  serve(params: unknown, channel: HuapingChannel): void;
  /** Ends the draft: one that saves itself saves first, another keeps what is unsaved in `storage`, as either does with suggestions that wait. */
  close(options?: {
    /** Gives up what is neither saved nor kept. @default false */
    readonly force?: boolean;
  }): Promise<CloseResult>;
  /** The page went out of sight, and the app may never run again: saves where that needs no person, and keeps the draft, then once more with what boards still hold. */
  saveOnLeave(): void;
  /** For an app that closes: saves what can be saved, with the words of its pages, and brings the draft up to date. `handedOver` is called once every page gave what it had. */
  wrapUp(handedOver: () => void): Promise<void>;
  /** Ends the draft and deletes the stored drawing where the app gave a way to. What the device has of it stays until `removeDraft`. */
  discard(): Promise<void>;
  readonly canRemove: boolean;
  removeDraft(): Promise<void>;
  /** Pages' batches that are in the drawing as it was stored. */
  landed(): readonly string[];
  /** The save under way, for the next source of the same drawing: that one goes on from its version. */
  underway(): Promise<Written | null> | null;
}

/** What a save put in the store. */
export interface Written {
  readonly text: string;
  readonly baseVersion: string;
  readonly version: string;
}

/** The options with the key that `createHuapingSources` was asked for. */
type KeyedOptions = HuapingSourceOptions & { readonly key: string };

/** The draft keeper that goes with the options of a source, if any. */
export const draftFor = (options: HuapingSourceOptions, key: string): DraftKeeper | undefined =>
  (options as { readonly [DRAFT]?: DraftKeeper })[DRAFT] ?? (options.storage && draftOf(options.storage, key));

/** The drawing with pictures it shows and does not have, taken from another state of it. */
function withPictures(drawing: Drawing, from: Drawing | null): Drawing {
  const missing = picturesMissing(drawing).filter(id => from?.files[id]);
  return missing.length ? { ...drawing, files: { ...drawing.files, ...Object.fromEntries(missing.map(id => [id, from!.files[id]])) } } : drawing;
}

/** The selection that was copied or cut last, for the boards of all drawings. */
let keptClip: { readonly name: string; readonly clip: Clip } | null = null;
/** The ids of the next one, where they come in several messages. */
let comingClip: { readonly name: string; readonly ids: readonly string[] } | null = null;
const readOnlyProblem: Problem = { code: 'READ_ONLY', message: 'The drawing can only be read.' };
const WORDS_OPEN: Problem = { code: 'UNFINISHED_TEXT', message: 'Words are being typed that could not be put on the drawing.' };
/** Why an answer was refused, for the page that gave it; of the others it sees that the question is still there. */
const REFUSALS: Partial<Record<AnswerRefusal, Problem>> = {
  'unfinished-text': WORDS_OPEN,
  unreadable: { code: 'NOT_A_DRAWING', message: 'The stored drawing could not be read.' },
  unsaved: { code: 'UNSAVED', message: 'What was drawn since is not saved yet. Save it first.' },
  'read-only': readOnlyProblem,
  'not-whole': { code: 'NOT_WHOLE', message: 'Saving would lose something of the file.' },
};
const notOpenProblem: Problem = { code: 'NOT_OPEN', message: 'The drawing is not open.' };
const NOT_FOUND = 'E_NOT_FOUND';
/** Why what an app's function threw says that the stored drawing cannot be reached, if it does: `lx` files give both. */
export function missingReasonOf(error: unknown): HuapingMissingReason | undefined {
  if (!isObject(error)) return undefined;
  if (error.reason === 'accessRevoked' || error.reason === 'handleForgotten') return 'access-revoked';
  return error.code === NOT_FOUND ? 'not-found' : undefined;
}
const messageOf = (error: unknown) => (error instanceof Error ? error.message : String(error));

/** Pictures at a size that fits, in rows around a point. */
function sideBySide(pictures: readonly PickedImage[], x: number, y: number, most: number): Box[] {
  const columns = Math.ceil(Math.sqrt(pictures.length));
  const sizes = pictures.map(({ width, height }) => {
    const scale = Math.min(1, most / Math.max(width, height));
    return { width: width * scale, height: height * scale };
  });
  const rows = Array.from({ length: Math.ceil(sizes.length / columns) }, (_, i) => sizes.slice(i * columns, (i + 1) * columns));
  const heights = rows.map(row => Math.max(...row.map(({ height }) => height)));
  const total = (lengths: readonly number[]) => lengths.reduce((sum, length) => sum + length, 0) + PICTURE_GAP * (lengths.length - 1);
  let top = y - total(heights) / 2;
  return rows.flatMap((row, i) => {
    let left = x - total(row.map(({ width }) => width)) / 2;
    const boxes = row.map(size => {
      const box = { ...size, x: left, y: top + (heights[i] - size.height) / 2 };
      left += size.width + PICTURE_GAP;
      return box;
    });
    top += heights[i] + PICTURE_GAP;
    return boxes;
  });
}

interface Client {
  readonly ids: readonly string[];
  /** Words are being typed there that are not on the drawing yet. */
  readonly isTyping?: boolean;
  readonly isEditor: boolean;
}

const OPTIONS: Readonly<Record<keyof KeyedOptions, true>> = { key: true, load: true, template: true, save: true, saveAs: true, remove: true, storage: true, saveMode: true, label: true, getVersion: true, pickImage: true };

/** An option that does nothing would lose drawings without a word, so it is refused at once. */
function checkOptions(options: KeyedOptions) {
  const wrong = Object.keys(options).find(name => !(name in OPTIONS));
  if (wrong) throw new TypeError(`Huaping: a source has no option "${wrong}". It takes ${Object.keys(OPTIONS).slice(1).join(', ')}.`);
  const { saveMode } = options;
  if (saveMode !== undefined && saveMode !== 'auto' && saveMode !== 'manual') throw new TypeError(`Huaping: \`saveMode\` is 'auto' or 'manual', not ${JSON.stringify(saveMode)}.`);
  if (saveMode === 'auto' && !options.save) throw new TypeError('Huaping: `saveMode: \'auto\'` needs a `save` to call.');
  if (options.label !== undefined && typeof options.label !== 'string' && typeof options.label !== 'function') throw new TypeError(`Huaping: \`label\` is a text or a function that gives one, not ${JSON.stringify(options.label)}.`);
}

function checkNames(what: string, options: object, allowed: readonly string[]) {
  const wrong = Object.keys(options).find(name => !allowed.includes(name));
  if (wrong !== undefined) throw new TypeError(`Huaping: ${what} takes ${allowed.map(name => `\`${name}\``).join(' and ')}, not "${wrong}".`);
}

/** A value that is not there would mean more than was asked for: the last step in place of one, all in place of a part. */
function checkId(method: string, id: unknown, without: string): asserts id is string {
  if (typeof id !== 'string' || !id) throw new TypeError(`Huaping: \`${method}\` was given ${JSON.stringify(id) ?? 'undefined'} where an id belongs. ${without}`);
}

function checkOnly(options: unknown): asserts options is { readonly only: readonly string[] } {
  if (!isObject(options)) throw new TypeError('Huaping: `answerSuggestion` was given undefined as its options. Leave them out to answer all of the suggestion, or give `{ only: ids }`.');
  checkNames('`answerSuggestion`', options, ['only']);
  if (!Array.isArray(options.only) || options.only.some(id => typeof id !== 'string')) throw new TypeError(`Huaping: \`only\` is a list of element ids, not ${JSON.stringify(options.only) ?? 'undefined'}. Leave the options out to answer all of the suggestion.`);
}

function checkBase(base: unknown): asserts base is number {
  if (typeof base !== 'number') throw new TypeError(`Huaping: \`base\` is the \`revision\` that the edit was made for, not ${JSON.stringify(base) ?? 'undefined'}.`);
}

const SUGGESTION_ANSWERS: readonly SuggestionAnswer[] = ['accept', 'reject'];
const CONFLICT_ANSWERS: readonly ConflictAnswer[] = ['mine', 'theirs', 'copy'];
/** The longest that a save waits for pictures. */
const PICTURES_WAIT_MS = 10_000;
const RESTORED_ANSWERS: readonly RestoredDraftAnswer[] = ['keep', 'discard'];
const DRAFT_ANSWERS: readonly UnreadDraftAnswer[] = ['bring-back', 'discard'];
const GIVE_ID = 'Give the `id` that the item has in `getState().waiting`.';
function checkAnswer(method: string, answer: unknown, allowed: readonly unknown[]) {
  if (!allowed.includes(answer)) throw new TypeError(`Huaping: \`${method}\` takes ${allowed.map(each => `'${each}'`).join(', ')}, not ${JSON.stringify(answer)}.`);
}

const isObject = (value: unknown): value is Record<string, unknown> => typeof value === 'object' && value !== null;

const NOTHING_STORED: LoadResult = { text: '', version: '' };

function missingFile(reason: HuapingMissingReason): Error {
  return Object.assign(new Error('The stored drawing cannot be reached.'), { code: NOT_FOUND, ...(reason === 'access-revoked' ? { reason: 'accessRevoked' } : {}) });
}

/** What the app's `load` answered, or an error that says what is missing: an empty board saved over a stored drawing is the worst answer to a slip. */
function checkLoaded(answer: unknown): LoadResult {
  if (answer === null) throw missingFile('not-found');
  if (isObject(answer) && (answer.missing === 'not-found' || answer.missing === 'access-revoked')) throw missingFile(answer.missing);
  if (!isObject(answer) || (typeof answer.text !== 'string' && !isObject(answer.drawing)))
    throw new TypeError('Huaping: `load` must answer { text, version } or { drawing, version }, with empty `text` and `version` for a new drawing, or { missing } when there is none.');
  if (typeof answer.version !== 'string') throw new TypeError(`Huaping: \`load\` must answer \`version\` as a string, not ${typeof answer.version}.`);
  return answer as unknown as LoadResult;
}

function checkVersion(answer: unknown): VersionResult {
  const { version, readOnly, missing } = isObject(answer) ? answer : {};
  if (missing === 'not-found' || missing === 'access-revoked') return { missing };
  if (typeof version !== 'string') throw new TypeError("Huaping: `getVersion` must answer { version } as a string, or { missing: 'not-found' }.");
  return { version, readOnly: readOnly === true };
}

const SAVE_ANSWERS = "Huaping: `save` must answer { status: 'saved', version }, { status: 'conflict' }, { status: 'missing' } or { status: 'failed', error }, with versions as strings, and with a conflict's `remoteVersion` its `remoteText` or `remoteDrawing` too.";
const SAVE_AS_ANSWERS = "Huaping: `saveAs` must answer { status: 'saved' }, { status: 'canceled' } or { status: 'failed', error }.";
const NOT_SAVED = 'The drawing was not saved.';

/** What the app's `save` answered: a conflict has the stored drawing here, unless it is to be read with `load`. */
type Saved = Exclude<SaveResult, { readonly status: 'refused' | 'conflict' }> | { readonly status: 'conflict'; readonly remote?: LoadResult };
const failedWith = (error: unknown, notice: unknown) => ({ status: 'failed', error: typeof error === 'string' ? error : NOT_SAVED, ...(typeof notice === 'string' ? { notice } : {}) }) as const;

function checkSaved(answer: unknown): Saved {
  const { status, version, remoteVersion, remoteText, remoteDrawing, error, notice, reason = 'not-found' } = isObject(answer) ? answer : {};
  if (status === 'saved' && typeof version === 'string') return { status, version };
  if (status === 'conflict' && remoteVersion === undefined && remoteText === undefined && remoteDrawing === undefined) return { status };
  if (status === 'conflict' && typeof remoteVersion === 'string') {
    if (typeof remoteText === 'string') return { status, remote: { version: remoteVersion, text: remoteText } };
    if (isObject(remoteDrawing)) return { status, remote: { version: remoteVersion, drawing: remoteDrawing as unknown as Drawing } };
  }
  if (status === 'missing' && (reason === 'not-found' || reason === 'access-revoked')) return { status, reason };
  if (status === 'failed') return failedWith(error, notice);
  throw new TypeError(SAVE_ANSWERS);
}

function checkSavedAs(answer: unknown): SaveAsAnswer {
  const { status, error, notice } = isObject(answer) ? answer : {};
  if (status === 'saved' || status === 'canceled') return { status };
  if (status === 'failed') return failedWith(error, notice);
  throw new TypeError(SAVE_AS_ANSWERS);
}

const isSameDrawing = (a: Drawing, b: Drawing) => a === b || serializeDrawing(a, 0) === serializeDrawing(b, 0);

/** The JSON of a file, or its text when it is none. */
function jsonOf(text: string): unknown {
  try {
    return JSON.parse(text);
  } catch {
    return text;
  }
}

/** The first element that is not as these ops would leave it. */
function overwritten({ elements }: Drawing, ops: readonly DrawingOp[]): string | undefined {
  for (const op of ops) {
    if (op.op !== 'update') continue;
    const now = elements.find(({ id }) => id === op.id) as unknown as Readonly<Record<string, unknown>> | undefined;
    if (!now || Object.entries(op.set).some(([key, value]) => !isSameValue(now[key] ?? null, value ?? null))) return op.id;
  }
  return undefined;
}

const oneLine = (note: string | undefined) => [...(note ?? '').replace(/\s+/g, ' ').trim()].slice(0, MOST_NOTE).join('');

type Way = (drawing: Drawing, ops: readonly DrawingOp[], at: number) => Late;
const asItIs: Way = (drawing, ops, at) => ({ ...applyOps(drawing, ops, { at }), ops, isLate: false });
/** For a step nothing came after: what takes it back leads exactly to where the drawing was. */
const backAsItWas: Way = (drawing, ops, at) => ({ ...applyOps(drawing, ops, { at, lenient: true }), ops, isLate: true });

/** Who last wrote a piece of an element, and with which revision. */
interface Mark {
  readonly value: string;
  readonly by: Origin;
  readonly revision: number;
  /** The page it was drawn on. */
  readonly page?: string;
}

const nameOf = ({ kind, id }: Origin) => `${kind} ${id}`;
/** Whose work a batch is: of an accepted suggestion, the agent's. */
const authorOf = (batch: Batch) => batch.acceptedFrom ?? batch.origin;

/** The background, among the ids of what was changed and read. */
/** As a field of a suggestion, left out where it is aimed at nothing. */
const aimedAt = (aims: readonly Aim[]) => (aims.length ? { aims } : {});
const BACKGROUND = '';
/** Where an element is, runs and breaks its words: what follows when something it is attached to changes. */
const FOLLOWS = new Set(['x', 'y', 'width', 'height', 'angle', 'points', 'startBinding', 'endBinding', 'fixedSegments', 'startIsSpecial', 'endIsSpecial', 'containerId', 'frameId', 'text', 'fontSize', 'autoResize']);

/** `landedBefore`: pages' batches that a source of this drawing, closed since, had put on it; `before`: the save it left under way. */
export function createHuapingSource(options: KeyedOptions, landedBefore: readonly string[] = [], before: Promise<Written | null> | null = null): UnopenedSource {
  checkOptions(options);
  const { key } = options;
  const draft = draftFor(options, key);
  let drawing = emptyDrawing();
  const first = firstRevision();
  let revision = first;
  /** The revision of the drawing's last change: the person's answers raise `revision` alone. */
  let drawnAt = first;
  let savedAt = first;
  let baseVersion = '';
  /** What the store had when it was last heard of. */
  let seen: { readonly version: string; readonly drawing: Drawing } | null = null;
  /** How the stored file is indented, and so the next one. */
  let indent: string | number = 2;
  let isOpen = false;
  let fileProblems: readonly Problem[] = [];
  let landedIds = landedBefore;
  /** Over what the drawing held when it was read. */
  let watch: Watch | null = null;
  /** What reading the stored drawing would lose of it; saving over it is refused then. */
  let unsafe: string | null = null;
  /** The same, found only when it was to be saved. */
  let unsafeNow: string | null = null;
  let readOnly = false;
  let saveStatus: HuapingSaveStatus = 'saved';
  let saveError: string | undefined;
  let saveNotice: string | undefined;
  /** Why the last look at the store failed. */
  let checkError: string | undefined;
  /** The stored drawing cannot be reached; nothing saves by itself until it can. */
  let missing: HuapingMissingReason | undefined;
  /** The last save failed because the device did not take it. */
  let isDeviceFull = false;
  /** What is on the device, all of it, as the draft; null when that is not known, or nothing. */
  let kept: { readonly drawnAt: number; readonly baseVersion: string; /** Without it only suggestions are. */ readonly isWhole: boolean; readonly suggestions: readonly Suggestion[]; /** What was on its way to the store then. */ readonly sent?: Drawing } | null = null;
  /** The device may hold the drawing in a draft, be it an earlier state of it. */
  let isDraftThere = false;
  let draftError: string | undefined;
  /** The draft of an earlier time that waits on the device. Until it is brought back or discarded, nothing is written over it. */
  let unreadDraft: { readonly id: string; readonly reason: UnreadDraftReason; readonly error: string } | undefined;
  /** Unsaved work of an earlier run that was opened in place of the stored drawing, until it is saved or the person says what becomes of it. */
  let restored: { readonly id: string; readonly updatedAt: number } | undefined;
  /** The person went on with it, which answers for it. */
  let isTakenUp = false;
  const waitsForAnswer = () => restored !== undefined && !isTakenUp;
  /** Whether anything was drawn here since the drawing was opened. */
  let isTouched = false;
  /** The device may have a draft of this source, of now or of before. */
  let isOnDevice = false;
  /** Changes that other windows make to the draft on the device just now: this one's may be gone. */
  let doubts = 0;
  /** The stored version that the person is asked about. */
  let stored: Conflict | null = null;
  let suggestions: readonly AimedSuggestion[] = [];
  let log: Landed[] = [];
  let undone: Landed[] = [];
  let others = 0;
  /** Steps that could not be taken back as the drawing is: Undo goes on with those before them, and comes back to them once something changed. */
  const refused = new Set<Landed>();
  /** By element and piece, who wrote what was not in the drawing as it was opened. */
  const marks = new Map<string, Mark>();
  /** By element, the last revision with which each hand changed it or took it off, since the drawing was opened. */
  const touchedAt = new Map<string, ReadonlyMap<string, number>>();
  /** By element, who put it there since the drawing was opened, and when. */
  let suggestedLast = 0;
  const madeAt = new Map<string, { readonly who: string; readonly revision: number }>();
  /** The change that locked an element last. */
  const locks = new Map<string, { readonly revision: number; readonly page: string | undefined }>();
  /** The last revision that each page brought, and under '' the last from anywhere else. */
  const lastFrom = new Map<string, number>();
  /** What the author of a waiting suggestion had before them, and made of it. */
  const suggested = new WeakMap<Suggestion, Change>();
  /** What the person decided, each `to` the agent it is about; to all without. */
  let reviews: readonly { readonly review: ReviewRecord; readonly to?: string }[] = [];
  /** By suggestion, the oldest first. */
  const fates = new Map<string, Fate>();
  /** Agents that wait for a change or an answer look again. */
  const awaiting = new Set<() => void>();
  let saving: Promise<unknown> | null = null;
  /** The drawing is being deleted: a save now would bring it back, and waits for what comes of that. */
  let removing: Promise<void> | null = null;
  /** What the save under way was given. */
  let sent: (Omit<Written, 'version'> & { readonly drawing: Drawing }) | null = null;
  /** What earlier saves were given that never said it is stored, or its print: the store may have it all the same, or get it yet. */
  let unanswered: readonly (Drawing | string)[] = [];
  let underway: Promise<Written | null> | null = null;
  let answering: { readonly id: string; readonly answer: ConflictAnswer; readonly result: Promise<AnswerResult> } | null = null;
  /** Dropped pictures by the id of their message, until they are on the drawing or were refused. A page that did not hear of it sends them again. */
  const taking = new Map<string, Promise<void>>();
  /** Pictures that somebody dropped or picked are still being read. */
  let reading = 0;
  /** Those who wait until none is. */
  let readers: (() => void)[] = [];
  /** A save is to come by itself. */
  let isSavePlanned = false;
  let cancelSave = () => {};
  let retryIn = RETRY_MS.first;
  let saveWithin = SAVE_MS.first;
  let cancelKeep = () => {};
  let keepAgainIn = RETRY_MS.first;
  let cancelLook = () => {};
  let unwatchDraft = () => {};
  /** When the first change came that no save, or no draft, has yet; null when there is none. */
  const waitsSince: { save: number | null; draft: number | null } = { save: null, draft: null };
  const waitFor = (what: 'save' | 'draft', ms: number) => {
    const since = (waitsSince[what] ??= Date.now());
    return Math.max(0, Math.min(ms, since + LONGEST_WAIT_MS[what] - Date.now()));
  };
  const listeners = new Set<(state: HuapingSourceState) => void>();
  const channels = new Map<HuapingChannel, Client>();

  const lastStep = (from: readonly Landed[]) => from.reduce<Landed | undefined>((last, landed) => (landed.batches[0].origin.kind === 'person' ? landed : last), undefined);

  /** A stored version that can only be read gives the person's own back all the same, and a suggestion that was turned down. */
  const isFree = ({ swap, answers, inverse }: Landed) => swap !== undefined || (answers !== undefined && !inverse.length);
  const canTurn = (landed: Landed | undefined) => landed !== undefined && (!readOnly || isFree(landed));

  /** What waits for the person, the most urgent first. */
  const waitingItems = (): WaitingItem[] => [
    ...(stored ? [{ kind: 'conflict', id: stored.id, remoteVersion: stored.remote.version, ...(stored.drawing ? { remoteDrawing: stored.drawing } : {}) } as const] : []),
    ...(unreadDraft ? [{ kind: 'unread-draft', id: unreadDraft.id, reason: unreadDraft.reason } as const] : []),
    ...(restored && !stored ? [{ kind: 'restored-draft', ...restored } as const] : []),
    ...suggestions.map(suggestion => ({ kind: 'suggestion', id: suggestion.id, suggestion }) as const),
  ];

  const unsavedNow = (): HuapingUnsaved => {
    if (!isOpen) return 'none';
    if (isTyping() || reading) return 'in-memory';
    const isDrawn = drawnAt !== savedAt;
    if (isDrawn || suggestions.length) return (!isDrawn || isKept()) && isAllKept() && !doubts ? 'on-device' : 'in-memory';
    // An old draft that is still there would bring back what is behind it.
    return unreadDraft ? 'on-device' : isOnDevice ? 'in-memory' : 'none';
  };

  /** What is typed on a page, or a picture on its way, is not saved with the drawing that it is not on yet. */
  const statusNow = (): HuapingSaveStatus => (saveStatus === 'saved' && (isTyping() || reading) ? 'dirty' : saveStatus);

  /** Asked each time: a drawing can be renamed while it is open. */
  const labelNow = (): { readonly label?: string } => {
    const label = typeof options.label === 'function' ? options.label() : options.label;
    return label === undefined ? {} : { label };
  };

  const getState = (): HuapingSourceState => ({
    key,
    drawing,
    revision,
    baseVersion,
    unsaved: unsavedNow(),
    waiting: waitingItems(),
    saveStatus: statusNow(),
    ...(saveError !== undefined ? { saveError } : {}),
    ...(saveNotice !== undefined ? { saveNotice } : {}),
    savePlanned: isSavePlanned,
    ...(checkError !== undefined ? { checkError } : {}),
    ...(unreadDraft?.reason === 'unreadable' ? { draftError: { doing: 'reading', error: unreadDraft.error } } : draftError !== undefined ? { draftError: { doing: 'writing', error: draftError } } : {}),
    ...(missing ? { missing } : {}),
    readOnly,
    hasSave: Boolean(options.save),
    hasSaveAs: Boolean(options.saveAs),
    ...labelNow(),
    problems: fileProblems,
    canUndo: canTurn(lastStep(log)),
    canRedo: canTurn(undone[undone.length - 1]),
    selectedIds: [...new Set([...channels.values()].flatMap(({ ids }) => ids))],
    viewers: channels.size,
  });

  const draftState = (): DraftState => {
    const { canUndo, canRedo } = getState();
    return {
      saveStatus: statusNow(), readOnly, canUndo, canRedo, ...labelNow(),
      ...(saveNotice !== undefined ? { saveNotice } : {}),
      draft: draftError !== undefined ? 'failed' : draft ? 'kept' : 'none',
      ...(missing ? { missing } : {}),
      ...(stored ? { conflictId: stored.id } : {}),
      ...(unreadDraft ? { unreadDraftId: unreadDraft.id } : {}),
      ...(restored && !stored ? { restoredDraftId: restored.id } : {}),
      ...(saveStatus === 'failed' && isDeviceFull ? { saveFailure: 'device-full' } : {}),
      autoSaved: options.saveMode === 'auto',
      hasSave: Boolean(options.save),
      hasSaveAs: Boolean(options.saveAs),
      unreadable: fileProblems.filter(({ code }) => code === 'BAD_ELEMENT').length,
      repaired: fileProblems.filter(({ code }) => code === 'BAD_FIELD').length,
      picturesMissing: fileProblems.filter(({ code }) => code === 'NO_PICTURE').length,
      isTooLarge: fileProblems.some(({ code }) => code === 'TOO_LARGE'),
      isNotWhole: (unsafe ?? unsafeNow) !== null,
      canPickImage: Boolean(options.pickImage),
      canKeepShapes: true,
      canAddFiles: true,
    };
  };

  const lines = new WeakMap<HuapingChannel, Line>();
  const sendTo = (channel: HuapingChannel, message: ServerMessage) => lines.get(channel)?.send(message);
  const send = (message: ServerMessage) => {
    for (const channel of channels.keys()) sendTo(channel, message);
  };
  /** What was last said about whether the app may close. */
  let told: HuapingUnsaved = 'none';
  const notify = () => {
    send({ t: 'state', state: draftState() });
    tellListeners();
  };
  const tellListeners = () => {
    const state = getState();
    told = state.unsaved;
    for (const listener of [...listeners])
      try {
        listener(state);
      } catch (error) {
        report(`a subscriber of "${key}" failed`, error);
      }
    for (const look of [...awaiting]) look();
  };
  const sendDrawing = () => send({ t: 'drawing', revision, drawing });

  const printsSent = () => [...new Set([...unanswered, ...(sent ? [sent.drawing] : [])].map(each => (typeof each === 'string' ? each : printOf(each))))].slice(-MOST_UNANSWERED);
  /** Whether what is stored is what was sent from here: then nobody else changed it. */
  const isOwn = (there: Drawing | null) => there !== null && (sent !== null || unanswered.length > 0) && printsSent().includes(printOf(there));
  /** The save that failed is behind it: another one stands for it, or it is no longer needed. */
  const forgetFailure = () => {
    saveError = saveNotice = undefined;
  };
  /** Goes on from the drawing's own work that turned out to be stored. */
  const goOnAt = (version: string, there: Drawing) => {
    baseVersion = version;
    seen = { version, drawing: there };
    unanswered = [];
    if (!isSameDrawing(there, drawing)) return touchedDraft();
    savedAt = drawnAt;
    saveStatus = 'saved';
    restored = undefined;
    forgetFailure();
    settleDraft();
  };

  const isKept = () => kept?.isWhole === true && kept.drawnAt === drawnAt && kept.baseVersion === baseVersion && (!sent || kept.sent === sent.drawing);
  /**
   * Whether the drawing belongs in the draft. Beside one that is saved here anyway it does only when that has failed, or
   * where suggestions are kept: one just accepted leaves the draft together with what it became.
   */
  const isDrawingAsked = () =>
    drawnAt !== savedAt && (!draft?.isSpare || missing !== undefined || saveStatus === 'failed' || saveStatus === 'conflict' || suggestions.length > 0 || isDraftThere || Boolean(kept?.suggestions.length));
  const isDraftAsked = () => isDrawingAsked() || suggestions.length > 0;
  const isAllKept = () => kept !== null && kept.suggestions === suggestions && (isDrawingAsked() ? isKept() : !kept.isWhole);
  const waiting = (): Waiting[] => suggestions.map(suggestion => ({ suggestion, change: suggested.get(suggestion)!, answered: answeredOf(suggestion.id).map(({ answer, ids, unmadeIds }) => ({ answer, ids, ...(unmadeIds ? { unmadeIds } : {}) })) }));
  const unsaved = () => ({ drawing: isDrawingAsked() ? drawing : null, baseVersion, waiting: waiting(), sent: isDrawingAsked() ? printsSent() : [] });
  const writeDraft = async () => {
    cancelKeep();
    waitsSince.draft = null;
    await draft?.inTurn(async () => {
      // By its turn there may be nothing left to do: a slow storage gets the last of many, not each.
      if (!isOpen || !isDraftAsked() || isAllKept()) return;
      const now = { drawnAt, baseVersion, isWhole: isDrawingAsked(), suggestions, sent: sent?.drawing };
      const was = draftError;
      // An earlier draft is in its place, which the person is asked about.
      if (unreadDraft) return void (kept = null);
      kept = null;
      isOnDevice = true;
      await draft.write(unsaved());
      kept = now;
      isDraftThere = now.isWhole;
      draftDone(was);
    }).catch(error => draftFailed(error, `the draft of "${key}" could not be kept`));
  };
  /** The draft may be gone, taken off or replaced by another window with the same drawing: then it is written again. `isTold` when one did either, so what cannot be read counts as gone. */
  const checkDraft = async (isTold = false) => {
    if (kept) await draft
      ?.inTurn(async () => {
        if (!isOpen || !kept || (await draft.isThere().catch(error => { if (isTold) return false; throw error; }))) return;
        kept = null;
        isDraftThere = isOnDevice = false;
        if (unsavedNow() !== told) tellListeners();
        keepDraft();
      })
      .catch(error => report(`the draft of "${key}" could not be looked at`, error));
  };
  const draftDone = (was: string | undefined) => {
    draftError = undefined;
    keepAgainIn = RETRY_MS.first;
    if (was !== undefined) notify();
    // Pages show no more of it than that.
    else if (unsavedNow() !== told) tellListeners();
  };
  /** What the device did not do, or not say that it did, is tried until it has. */
  const draftFailed = (error: unknown, what: string) => {
    const was = draftError;
    kept = null;
    draftError = messageOf(error);
    if (was === undefined) report(what, error);
    if (isOpen) {
      cancelKeep();
      cancelKeep = after(keepAgainIn, () => void (isDraftAsked() ? writeDraft() : dropDraft()));
      keepAgainIn = Math.min(RETRY_MS.most, keepAgainIn * 2);
    }
    if (draftError !== was) notify();
    else if (unsavedNow() !== told) tellListeners();
  };
  const keepDraft = () => {
    if (!draft || !isDraftAsked()) return;
    cancelKeep();
    cancelKeep = after(waitFor('draft', KEEP_DRAFT_MS), () => void writeDraft());
  };
  /** Only once all that is in it is stored, or the person let go of it. */
  const dropDraft = async () => {
    cancelKeep();
    await draft
      ?.inTurn(async () => {
        const was = draftError;
        // By its turn there may be something to keep again, and a write before it has kept that.
        if (isDraftAsked()) return;
        kept = null;
        if (unreadDraft) return void (draftError = undefined);
        await draft.drop();
        isDraftThere = isOnDevice = false;
        draftDone(was);
      })
      .catch(error => draftFailed(error, `the draft of "${key}" could not be taken off the device`));
  };

  /** Brings the draft up to what is unsaved or waits by now, or takes it off when nothing does. */
  const settleDraft = () => {
    if (isDraftAsked()) keepDraft();
    else if (drawnAt === savedAt) void dropDraft();
  };

  const isAutoSaved = options.saveMode === 'auto' && Boolean(options.save);
  const planSave = (ms: number) => {
    cancelSave();
    isSavePlanned = true;
    const cancel = after(ms, () => {
      isSavePlanned = false;
      void save();
    });
    cancelSave = () => {
      isSavePlanned = false;
      cancel();
    };
  };
  /** Until a save gets through, one that saves itself says so all the while, not anew with every change and try. */
  const isFailing = () => isAutoSaved && saveStatus === 'failed';
  const touchedDraft = () => {
    if (saveStatus !== 'conflict' && saveStatus !== 'saving' && !isFailing()) saveStatus = 'dirty';
    keepDraft();
    // Where there is nothing to save to, each try would only fail.
    if (!isAutoSaved || missing || waitsForAnswer()) return;
    planSave(waitFor('save', AUTO_SAVE_MS));
  };

  const refuse = (problems: readonly Problem[]): Landing => ({ revision, problems });
  const closedTo = (): Problem | null => (!isOpen ? notOpenProblem : readOnly ? readOnlyProblem : null);

  /** Notes who changed what since `before`, and which elements. */
  function mark(before: Drawing, by: Origin, { was, is }: Change = changeOf(before, drawing), touched: Iterable<string> = changedIn(before, drawing), page?: string) {
    const who = nameOf(by);
    const near = [nearIn(before), nearIn(drawing)];
    // An arrow led to a shape, words written on it, and what is in a frame change that too for who read it before.
    const all = new Set(touched);
    // Grows as it goes: words on a shape in a frame change the frame too.
    for (const id of all) {
      const [old, now] = near.map(each => each.find(id));
      const at = attachedTo(old);
      for (const each of [...attachedTo(now).filter(each => !at.includes(each)), old?.frameId, now?.frameId, now?.type === 'text' ? now.containerId : null]) if (each) all.add(each);
    }
    if (before.appState.viewBackgroundColor !== drawing.appState.viewBackgroundColor) all.add(BACKGROUND);
    for (const id of all) {
      touchedAt.set(id, new Map(touchedAt.get(id)).set(who, revision));
      if (!near[0].find(id) && near[1].find(id)) madeAt.set(id, { who, revision });
    }
    for (const id of new Set([...was.keys(), ...is.keys()])) {
      const [old, now] = [was.get(id) ?? {}, is.get(id) ?? {}];
      for (const name of new Set([...Object.keys(old), ...Object.keys(now)]) as Set<Name>)
        if (now[name] === undefined) marks.delete(`${id} ${name}`);
        else if (now[name] !== old[name]) marks.set(`${id} ${name}`, { value: now[name], by, revision, page });
    }
    lastFrom.set(page ?? '', revision);
  }

  /**
   * Looks at what a change comes to before it lands. What it would lose of others is left alone, and told; where that
   * does not help, and where a redo does not bring all of its step, nothing changes.
   */
  const watched = (way: Way, rights: Rights, isRedo = false): Way => (before, asked, at) => {
    const theirs = ({ id, name }: Pick<Harm, 'id' | 'name'>) => othersWork({ id, name }, marks.get(`${id} ${name}`)?.by);
    let ops = asked;
    let harmed: Harm | undefined;
    for (;;) {
      const late = way(before, ops, at);
      if (late.problems.length) return late;
      const [harm] = harmOf(before, late.drawing, rights);
      const [missing] = isRedo ? missingFrom(before, late.drawing, rights) : [];
      if (!harm && !missing) return !harmed ? late : late.drawing === before ? { ...late, problems: [theirs(harmed)] } : { ...late, missed: late.missed ?? theirs(harmed) };
      const less = isRedo || !harm ? null : sparing(ops, harm.keep);
      if (!less) return { ...late, drawing: before, problems: [theirs(harmed ?? harm ?? missing)] };
      harmed ??= harm;
      ops = less;
    }
  };

  /**
   * Leaves alone what a person locked after the change was made. What a person did is done but for that, and
   * words go beside; anything else is refused as a whole.
   */
  const respecting = (way: Way, isNew: (id: string) => boolean, by?: Origin['kind']): Way => (before, asked, at) => {
    let ops = asked;
    let first: Problem | undefined;
    for (;;) {
      const late = way(before, ops, at);
      if (late.problems.length) return late;
      const locked = lockedSince(before, late.drawing, ops, isNew, by === 'agent');
      if (!locked) return !first ? late : late.drawing === before ? { ...late, problems: [first] } : { ...late, missed: first };
      first ??= lockedProblem(locked);
      const less = by === 'person' ? sparing(ops, [{ id: locked.id }]) : null;
      if (!less) return { ...late, drawing: before, problems: [first] };
      ops = [...less, ...wordsBeside(before, ops, locked)];
    }
  };
  const lockedAfter = ({ locked }: Change) => (id: string) => !locked.includes(id);

  const nothingDone = () => ({ inverse: [], joints: new Map(), change: { was: new Map(), is: new Map(), hidden: [], locked: [], hides: new Map() }, others });
  /** A step that leaves the drawing as it is, as a suggestion turned down: pages hear of it as of any other. */
  function landNothing({ id, at }: Pick<Batch, 'id' | 'at'>, takesBack?: readonly string[], isRedo = false): Landing & Omit<Landed, 'batches'> {
    send({ t: 'batch', revision, id, origin: PERSON, ops: [], at, ...(takesBack ? { takesBack } : {}), ...(isRedo ? { isRedo } : {}) });
    return { revision, batchId: id, problems: [], ...nothingDone() };
  }

  /** Puts a batch on the drawing. One that changes nothing leaves the revision, and so the draft, as it was. */
  function land(batch: Batch, apply: Way = asItIs, takesBack?: readonly string[], { page, isRedo }: { readonly page?: string; readonly isRedo?: boolean } = {}): Landing & Omit<Landed, 'batches'> {
    const nothing = nothingDone();
    const closed = closedTo();
    if (closed) return { ...refuse([closed]), ...nothing };
    const { ops, at } = batch;
    const applied = apply(drawing, ops, at);
    // Taking a step back is never refused for size: it only leads to where the drawing was.
    const over = applied.problems.length || takesBack ? null : overLimit(applied.drawing, drawing, applied.touched);
    if (applied.problems.length || over) return { ...refuse(over ? [over] : applied.problems), ...nothing };
    if (applied.drawing === drawing) return { ...refuse([]), ...nothing };
    const joints = jointsOf(drawing, applied.touched);
    const change = changeOf(drawing, applied.drawing);
    const before = drawing;
    drawing = applied.drawing;
    drawnAt = revision += 1;
    if (batch.origin.kind !== 'person') others += 1;
    mark(before, authorOf(batch), change, applied.touched, page);
    for (const op of applied.ops) if (op.op === 'update' && op.set.locked) locks.set(op.id, { revision, page });
    const [old, now] = [nearIn(before), nearIn(drawing)];
    watch?.note(applied.ops, [...applied.touched].flatMap(id => {
      const was = old.find(id);
      return was ? [[was, now.find(id)] as const] : [];
    }));
    isTouched = true;
    if (batch.origin.kind === 'person') isTakenUp = true;
    send({ t: 'batch', revision, id: batch.id, origin: batch.origin, ops: applied.ops, at, ...(applied.isLate ? { lenient: true } : {}), ...(takesBack ? { takesBack } : {}), ...(isRedo ? { isRedo } : {}) });
    touchedDraft();
    return { revision, batchId: batch.id, problems: [], inverse: applied.inverse, joints, change, others, ...(applied.missed ? { missed: applied.missed } : {}) };
  }

  /** How the drawing was before the last step of this log: of any other log it says nothing. */
  let latest: { readonly log: readonly Landed[]; readonly began: Began } | null = null;

  /** Puts a change on the log. What a person goes on with until nothing is left of it is no step: undo would do nothing. */
  function commit(batch: Batch, apply: Way = asItIs, page?: string): Landing {
    const last = log[log.length - 1];
    const isMore = batch.origin.kind === 'person' && batch.step !== undefined && last !== undefined && stepOf(last) === stepOf({ batches: [batch] });
    let from = log.length;
    while (isMore && from > 0 && stepOf(log[from - 1]) === stepOf(last)) from -= 1;
    const began = !isMore ? beginning(drawing) : latest?.log === log ? latest.began : beganBefore(drawing, log.slice(from).reverse().map(({ inverse }) => inverse));
    let isNothing = false;
    const way: Way = (before, ops, at) => {
      const late = apply(before, ops, at);
      if (late.problems.length || late.drawing === before) return late;
      goOn(began, before, late);
      const rest = isMore ? leftOf(began, late.drawing) : null;
      isNothing = rest !== null;
      if (!rest?.length) return late;
      const all = [...late.ops, ...rest];
      return { ...late, ...applyOps(before, all, { at, lenient: late.isLate }), ops: all };
    };
    const { inverse, joints, change, others: at, ...result } = land(batch, way, undefined, { page });
    if (result.batchId === undefined) return result;
    refused.clear();
    if (inverse.length) {
      const landed: Landed = { batches: [batch], inverse, joints, change, others: at };
      const repeat = isNothing ? null : joined(last, landed);
      log = isNothing ? log.slice(0, from) : trimmed(repeat ? [...log.slice(0, -1), repeat] : [...log, landed]);
      latest = isNothing ? null : { log, began };
      if (batch.origin.kind === 'person') undone = [];
    }
    notify();
    return result;
  }

  /** Words that a step taken back leaves loose, since they were written later than what they were on. */
  function wordsLeft({ was, is }: Change, landed: readonly Landed[]): Problem | undefined {
    for (const [id, { words, on }] of is) {
      const shape = was.get(id)?.on;
      if (!words || on || !shape || is.has(shape) || !was.has(shape)) continue;
      // Words that stood by themselves before the step only go back to that.
      if (landed.some(({ change }) => change.was.has(id) && !change.was.get(id)!.on)) continue;
      const by = marks.get(`${id} words`)?.by;
      return { code: 'WORDS_STAY', message: `"${shape}" is gone. The words that were put on it later stay, as "${id}".`, elementId: id, ...(by?.kind === 'agent' && by.label ? { by: by.label } : {}) };
    }
    return undefined;
  }

  /** Takes landed batches back, newest first, as one batch; what it did can be taken back in turn. */
  function takeBack(landed: readonly Landed[], by: Origin, { id = newId(), isRedo = false }: { readonly id?: string; readonly isRedo?: boolean } = {}): { result: Landing } & Omit<Landed, 'batches'> {
    const before = drawing;
    const newestFirst = [...landed].reverse();
    const past = new Map(newestFirst.flatMap(({ joints }) => [...joints]));
    const batch = { id, origin: by, ops: newestFirst.flatMap(({ inverse }) => inverse), at: Date.now() };
    const rights = takingBack(landed.map(({ change }) => change));
    const back: Way = (now, ops, at) => applyLate(now, ops, at, past);
    const isLast = by.kind === 'person' && landed.every(item => item.others === others) && (isRedo || log.slice(-landed.length).every((item, i) => item === landed[i]));
    const way = isLast ? backAsItWas : watched(by.kind === 'agent' ? respecting(back, id => landed.every(({ change }) => lockedAfter(change)(id)), 'agent') : back, rights, isRedo);
    const { inverse, joints, change, others: at, ...result } = land(batch, way, landed.flatMap(({ batches }) => batches.map(({ id }) => id)), { isRedo });
    // Somebody went on from there, which is not the same as nothing being left to do.
    const later = result.batchId === undefined && !result.problems.length && !isRedo ? overwritten(before, batch.ops) : undefined;
    if (later !== undefined) {
      const [last] = log.slice(log.indexOf(landed[landed.length - 1]) + 1).filter(({ batches }) => batches.some(({ ops }) => ops.some(op => op.op === 'update' && op.id === later))).slice(-1);
      const who = last && authorOf(last.batches[0]);
      return { result: refuse([{ code: 'OTHERS_WORK', message: `${who?.label ? `"${who.label}"` : 'Another change'} went on with "${later}" since, so it stays as it is.`, elementId: later, ...(who?.kind === 'agent' && who.label ? { by: who.label } : {}) }]), inverse, joints, change, others: at };
    }
    if (result.batchId !== undefined && !isRedo) drawing = withoutEdits(before, drawing, newestFirst.map(each => each.inverse));
    const stayed = wordsLeft(change, landed);
    return { result: stayed && !result.missed ? { ...result, missed: stayed } : result, inverse, joints, change, others: at };
  }

  const standNow = (outdated: readonly Suggestion[] = []): Stand => ({ drawing, baseVersion, indent, readOnly, unsafe, unsafeNow, fileProblems, watch, marks: new Map(marks), log, outdated });
  /** Of the steps on a drawing that another one took the place of, only the way back is left. */
  const forgetSteps = () => {
    log = log.filter(({ swap }) => swap);
    undone = [];
  };

  /** Puts back what a stored version took the place of, or that version again. What others did since is done to it too. */
  function exchange(item: Landed, isRedo: boolean, id = newId()): EditResult {
    // The words belong to what is shown.
    if (isTyping()) return refusedFor(refuse([WORDS_OPEN]), 'unfinished-text');
    const to = item.swap!;
    const since = isRedo ? log.filter(each => each.batches[0].origin.kind !== 'person' && !to.known!.has(each)) : log.slice(log.indexOf(item) + 1);
    if (to.readOnly && since.length) return refusedFor(refuse([{ code: 'OTHERS_WORK', message: 'An agent changed the drawing since, and the stored one can only be read.' }]));
    const from = standNow();
    const isStored = !saving && seen !== null && !since.length && isSameDrawing(to.drawing, seen.drawing);
    ({ drawing, indent, readOnly, unsafe, unsafeNow, watch } = to);
    baseVersion = isStored ? seen!.version : to.baseVersion;
    fileProblems = problemsOf(drawing, to.fileProblems);
    drawnAt = revision += 1;
    mark(from.drawing, PERSON);
    // What was an agent's is so again.
    for (const [key, { value, by }] of to.marks) if (marks.get(key)?.value === value) marks.set(key, { value, by, revision });
    // A save under way is of the drawing that goes: saying that it is stored makes this one no newer than that.
    unanswered = [];
    sent = null;
    refused.clear();
    send({ t: 'drawing', revision, drawing, turn: { id, isRedo } });
    if (isStored) {
      savedAt = drawnAt;
      if (stored?.remote.version === baseVersion) stored = null;
      saveStatus = stored ? 'conflict' : 'saved';
      forgetFailure();
      cancelSave();
    } else touchedDraft();
    log = [...to.log];
    let missed: Problem | undefined;
    for (const { batches, change, answers } of since)
      for (const [i, batch] of batches.entries()) {
        const own = asSuggested(change);
        const { inverse, joints, change: done, others: at, ...result } = land(batch, watched(respecting(applyLate, lockedAfter(change)), own), []);
        missed ??= result.missed ?? result.problems[0];
        const given = i ? undefined : answers;
        if (inverse.length || given) log = [...log, { batches: [batch], inverse, joints, change: done, others: at, ...(given ? { answers: given } : {}) }];
      }
    // What they changed of something that only the other drawing has stays with it.
    const there = new Set(drawing.elements.map(each => each.id));
    const touched = new Set(since.flatMap(({ change }) => [...change.is.keys()]));
    const left = from.drawing.elements.filter(each => touched.has(each.id) && !each.isDeleted && !there.has(each.id));
    if (left.length) {
      const files = Object.fromEntries(left.flatMap(each => (each.type === 'image' && each.fileId && from.drawing.files[each.fileId] ? [[each.fileId, from.drawing.files[each.fileId]]] : [])));
      const batch: Batch = { id: newId(), origin: since[since.length - 1].batches[0].origin, ops: [...(Object.keys(files).length ? [{ op: 'add-files', files } as const] : []), { op: 'add', elements: left }], at: Date.now() };
      const { inverse, joints, change, others: at } = land(batch, applyLate, []);
      if (inverse.length) log = [...log, { batches: [batch], inverse, joints, change, others: at }];
    }
    const back = to.outdated.filter(each => !suggestions.includes(each));
    if (back.length) {
      setSuggestions([...suggestions, ...back]);
      for (const { id, origin, ops } of back) {
        setFate(id, { end: undefined });
        record({ kind: 'suggestion', suggestionId: id, outcome: 'reopened', ...remainingPart(id, ops) }, origin.id);
      }
    }
    const other: Landed = { ...item, swap: { ...from, outdated: dropOutdated(), known: new Set(log) } };
    if (isRedo) log = log.map(each => (each.batches[0].id === item.batches[0].id ? other : each));
    undone = isRedo ? undone.slice(0, -1) : [...undone, other];
    settleDraft();
    notify();
    return { status: 'applied', batchId: id, ...(missed ? { missed } : {}), revision, problems: [] };
  }

  /** `batchId` may also be a step of several batches, as of suggestions accepted together. `id`: what the page that asked knows it by. */
  function undo(batchId?: string, id?: string): EditResult {
    const isStep = batchId !== undefined && log.some(({ batches: [{ step }] }) => step === batchId);
    const target = batchId !== undefined ? log.find(({ batches }) => batches.some(({ id, step }) => id === batchId || step === batchId)) : (lastStep(log.filter(item => !refused.has(item))) ?? lastStep(log));
    const closed = closedTo();
    if (closed && !(isOpen && target && isFree(target))) return resultOf(refuse([closed]));
    if (target?.swap) return exchange(target, false, id);
    if (!target) return batchId === undefined ? { status: 'unchanged', revision, problems: [] } : refusedFor(refuse([{ code: 'BAD_OP', message: `There is no batch "${batchId}" to take back.` }]), 'not-found');
    const { step, origin } = target.batches[0];
    // One step of several, as long as nothing else lies between them.
    const isOfIt = ({ batches: [batch] }: Landed) => step !== undefined && batch.step === step && batch.origin.id === origin.id;
    let [from, to] = [log.indexOf(target), log.indexOf(target) + 1];
    if (batchId === undefined || isStep) {
      while (from > 0 && isOfIt(log[from - 1])) from -= 1;
      while (to < log.length && isOfIt(log[to])) to += 1;
    }
    const landed = log.slice(from, to);
    const batches = landed.flatMap(item => item.batches);
    // Out of its turn it leaves what came after it, which is not then on what it was done on.
    if (batchId !== undefined) others += 1;
    const answers = landed.flatMap(item => item.answers ?? []);
    const { result, ...back } = answers.length && landed.every(({ inverse }) => !inverse.length) ? turnNothing(batches, id) : takeBack(landed, PERSON, { id });
    if (result.problems.length) {
      if (batchId === undefined) for (const item of landed) refused.add(item);
      return resultOf(result);
    }
    log = log.filter(item => !landed.includes(item));
    // What the person brings back is theirs from then on.
    if (back.inverse.length || answers.length) undone = [...undone, { batches: batches.map(batch => ({ ...batch, step: undefined, ...(batch.origin.kind === 'person' ? {} : { origin: PERSON, acceptedFrom: batch.origin }) })), ...back, ...(answers.length ? { answers } : {}) }];
    if (answers.length) {
      setSuggestions([...answers].reverse().reduce(withAgain, suggestions));
      for (const answer of answers) {
        setFate(answer.before.id, { answered: answeredOf(answer.before.id).filter(each => each !== answer) });
        record({ kind: 'suggestion', suggestionId: answer.before.id, outcome: 'reopened', ...namedBy(answer) }, answer.before.origin.id);
      }
      settleDraft();
    }
    recordTurn('undone', landed);
    notify();
    return resultOf({ ...result, ...(answers.length ? { batchId: result.batchId ?? id ?? newId() } : {}), revision });
  }

  const turnNothing = (batches: readonly Batch[], id = newId(), isRedo = false) => {
    const { revision, batchId, problems, ...back } = landNothing({ id, at: Date.now() }, batches.map(batch => batch.id), isRedo);
    return { result: { revision, batchId, problems } as Landing, ...back };
  };
  /** Tells agents what the person did about changes that had landed at once. */
  const recordTurn = (kind: 'undone' | 'redone', landed: readonly Landed[]) => {
    for (const { batches, inverse } of landed)
      for (const batch of batches) {
        const origin = authorOf(batch);
        if (origin.kind === 'agent' && batch.suggestionId === undefined) record({ kind, origin, batchId: batch.id, elementIds: [...new Set(idsIn(inverse))] }, origin.id);
      }
  };

  function redo(id?: string): EditResult {
    const last = undone[undone.length - 1];
    const closed = closedTo();
    if (closed && !(isOpen && last && isFree(last))) return resultOf(refuse([closed]));
    if (!last) return { status: 'unchanged', revision, problems: [] };
    if (last.swap) return exchange(last, true, id);
    const { answers = [] } = last;
    const { result, ...back } = answers.length && !last.inverse.length ? turnNothing(last.batches, id, true) : takeBack([last], PERSON, { id, isRedo: true });
    if (result.problems.length) return resultOf(result);
    undone = undone.slice(0, -1);
    log = [...log, { batches: last.batches, ...back, ...(answers.length ? { answers } : {}) }];
    if (answers.length) {
      setSuggestions(answers.reduce(withoutAnswered, suggestions));
      for (const answer of answers) decided(answer);
      settleDraft();
    }
    recordTurn('redone', [last]);
    notify();
    return resultOf({ ...result, ...(answers.length ? { batchId: result.batchId ?? id ?? newId() } : {}), revision });
  }

  /** Each has a revision of its own, so that who read up to one hears of all behind it, and of none twice. */
  const record = (review: ReviewRecord extends infer Kind ? (Kind extends ReviewRecord ? Omit<Kind, 'revision'> : never) : never, to?: string) => {
    revision += 1;
    reviews = [...reviews, { review: { ...review, revision } as ReviewRecord, ...(to === undefined ? {} : { to }) }].slice(-REVIEW_LENGTH);
  };

  /** Changes what waits, and tells pages. */
  function setSuggestions(next: readonly AimedSuggestion[]) {
    const [was, is] = [new Set(suggestions), new Set(next)];
    const added = next.filter(each => !was.has(each));
    const gone = suggestions.filter(each => !is.has(each));
    if (!added.length && !gone.length) return;
    const isInOrder = [...suggestions.filter(each => is.has(each)), ...added].every((each, i) => each === next[i]);
    suggestions = next;
    send({ t: 'suggestions', added: isInOrder ? added : next, gone: isInOrder ? gone.map(({ id }) => id) : 'all' });
  }
  const answeredOf = (id: string): readonly Answered[] => fates.get(id)?.answered ?? [];
  function setFate(id: string, change: Partial<Pick<Fate, 'by' | 'answered' | 'end'>>) {
    const { by = '', answered = [], end } = fates.get(id) ?? {};
    fates.delete(id);
    fates.set(id, { by, answered, end, ...change, revision });
    // The oldest that no longer waits makes room.
    if (fates.size > MOST_ENDED) for (const [each] of fates) if (!suggestions.some(({ id: waits }) => waits === each)) return void fates.delete(each);
  }
  const remainingPart = (id: string, ops: readonly DrawingOp[]) => answeredOf(id).length ? { elementIds: [...new Set(idsIn(ops))] } : {};
  const namedBy = ({ named }: Answer) => (named ? { elementIds: named } : {});
  /** Notes an answer that was just given, for the agent. */
  function decided(answer: Answer) {
    const { before: { id, origin } } = answer;
    record({ kind: 'suggestion', suggestionId: id, outcome: answer.answer === 'accept' ? 'accepted' : 'rejected', ...namedBy(answer) }, origin.id);
    setFate(id, { by: origin.id, answered: [...answeredOf(id), answer] });
  }
  /** What waits once an answer is taken back: the suggestion as it was, or what is left of it by now with what was answered. */
  const withAgain = (all: readonly AimedSuggestion[], { before, part, rest }: Answer): readonly AimedSuggestion[] => {
    const now = all.find(({ id }) => id === before.id) ?? null;
    let again = before;
    if (now !== rest) {
      again = now ? { ...before, ops: [...part.ops, ...now.ops], ...aimedAt([...part.aims ?? [], ...now.aims ?? []]) } : part;
      suggested.set(again, suggested.get(before)!);
    }
    if (now) return all.map(each => (each === now ? again : each));
    // Where it waited before: the first is the one that is shown.
    const i = all.findIndex(({ at }) => at > before.at);
    return i < 0 ? [...all, again] : [...all.slice(0, i), again, ...all.slice(i)];
  };
  /** What waits once an answer is given again. */
  const withoutAnswered = (all: readonly AimedSuggestion[], { before, rest }: Answer): readonly AimedSuggestion[] => all.flatMap(each => (each.id !== before.id ? [each] : rest ? [rest] : []));

  /** A suggestion for the drawing as it is by now: what it was aimed at may stand elsewhere, or have another label. */
  function aimed(suggestion: AimedSuggestion): { readonly now: AimedSuggestion; readonly change: Change } {
    const change = suggested.get(suggestion)!;
    const { ops, aims, renamed } = aimedAnew(drawing, suggestion.ops, suggestion.aims ?? []);
    if (ops === suggestion.ops) return { now: suggestion, change };
    const now = { ...suggestion, ops, aims };
    if (!renamed.size) return { now, change };
    const named = <Value>(all: ReadonlyMap<string, Value>) => new Map([...all].map(([id, value]) => [renamed.get(id) ?? id, value] as const));
    return { now, change: { ...change, was: named(change.was), is: named(change.is), hides: named(change.hides) } };
  }

  /** Answers what waits: one suggestion or a part of it, or all of them for `id` null. */
  function answerSuggestions(id: string | null, answer: SuggestionAnswer, only?: readonly string[]): EditResult {
    const closed = answer === 'accept' || !isOpen ? closedTo() : null;
    if (closed) return refusedFor(refuse([closed]));
    const asked = id === null ? suggestions : suggestions.filter(each => each.id === id);
    if (!asked.length) return id === null ? { status: 'unchanged', revision, problems: [] } : refusedFor(refuse([{ code: 'BAD_OP', message: `There is no suggestion "${id}" to ${answer}.` }]), 'not-found');
    const problems: Problem[] = [];
    let missed: Problem | undefined;
    const step = newId();
    let [isAny, isDone] = [false, answer === 'reject'];
    for (const suggestion of asked) {
      const { id, origin } = suggestion;
      const { now, change } = aimed(suggestion);
      const found = only && split(drawing, now, answer, only);
      if (found === null) {
        problems.push({ code: 'NO_ELEMENT', message: only!.length ? 'The suggestion changes none of these elements by themselves.' : '`only` names no element, so nothing was answered.' });
        continue;
      }
      const ops = found?.part ?? now.ops;
      const named = found?.ids ?? (answeredOf(id).length ? ghostOf(drawing, now).ids : undefined);
      const unmadeIds: string[] = [];
      const batch: Batch = { id: newId(), origin: PERSON, suggestionId: id, ops: answer === 'accept' ? ops : [], step, at: Date.now(), ...(answer === 'accept' ? { acceptedFrom: origin } : {}) };
      let landed: ReturnType<typeof land> | null = null;
      if (answer === 'accept') {
        // The person accepts what they see: the suggestion as it applies to the drawing now.
        const parts = found && new Set(idsIn(ops));
        const rights = asSuggested(change, parts ? each => parts.has(each) : undefined);
        const before = drawing;
        landed = land(batch, watched(respecting(applyLate, lockedAfter(change), 'agent'), rights));
        if (landed.problems.length) {
          problems.push(...landed.problems);
          continue;
        }
        for (const { id } of missingFrom(before, drawing, rights)) unmadeIds.push(id);
        for (const op of ops) if (op.op === 'update' && !drawing.elements.some(({ id }) => id === op.id)) unmadeIds.push(op.id);
        if (landed.missed?.elementId) unmadeIds.push(landed.missed.elementId);
        const [left] = unmadeIds;
        const unmade = left === undefined ? undefined : ({ code: 'NO_ELEMENT', message: `"${left}" is not there as it was, so not all of the suggestion could be made.`, elementId: left } as const);
        if (landed.batchId === undefined && unmade) {
          problems.push(unmade);
          continue;
        }
        missed ??= landed.missed ?? unmade;
        // One kept on a full device may have come back without its pictures.
        if (ops.some(op => op.op === 'add' && op.elements.some(({ type }) => type === 'image'))) fileProblems = problemsOf(drawing, fileProblems);
      }
      if (landed?.batchId === undefined) landed = landNothing(batch);
      else isDone = true;
      let rest: AimedSuggestion | null = null;
      if (found && applyOps(drawing, found.rest, { lenient: true }).drawing !== drawing) {
        rest = { ...suggestion, ops: found.rest, ...aimedAt(settledAims(drawing, found.rest, now.aims ?? [])) };
        const waits = new Set(idsIn(rest.ops));
        const gone = new Set(idsIn(ops).filter(each => !waits.has(each)));
        const kept = <Value>(all: ReadonlyMap<string, Value>) => new Map([...all].filter(([each]) => !gone.has(each)));
        suggested.set(rest, { ...change, was: kept(change.was), is: kept(change.is), hides: kept(change.hides) });
      }
      const given: Answer = {
        answer, ids: named ?? [], before: suggestion, part: found ? { ...now, ops } : suggestion, rest,
        ...(named ? { named } : {}),
        ...(unmadeIds.length ? { unmadeIds } : {}),
      };
      const { inverse, joints, change: done, others: at } = landed;
      log = trimmed([...log, { batches: [batch], inverse, joints, change: done, others: at, answers: [given] }]);
      isAny = true;
      setSuggestions(withoutAnswered(suggestions, given));
      settleDraft();
      decided(given);
    }
    if (isAny) {
      refused.clear();
      undone = [];
    }
    notify();
    if (!isAny) return refusedFor({ revision, problems });
    // Answered, though the drawing was like that already.
    if (!isDone) return { status: 'unchanged', revision, problems };
    return { status: 'applied', batchId: step, ...(missed ? { missed } : {}), revision, problems };
  }

  const copyRequest = (): HuapingSaveAsRequest => ({ drawing, text: serializeDrawing(drawing, indent) });

  /** Asks about another version of the drawing. Met again, it is the question that waits already. */
  function openConflict(remote: LoadResult): void {
    if (stored?.remote.version !== remote.version) stored = { id: newId(), remote, drawing: parseDrawing('drawing' in remote ? remote.drawing : remote.text).drawing };
    forgetFailure();
    missing = undefined;
    saveStatus = 'conflict';
    cancelSave();
    keepDraft();
  }

  /** What is shown stays, and saves by itself again once the stored drawing is back. */
  function markMissing(reason: HuapingMissingReason): { readonly status: 'missing'; readonly reason: HuapingMissingReason } {
    missing = reason;
    forgetFailure();
    checkError = undefined;
    cancelSave();
    saveStatus = stored ? 'conflict' : drawnAt === savedAt ? 'saved' : 'dirty';
    keepDraft();
    return { status: 'missing', reason };
  }

  /** Why there is no use in trying to save, and nothing is written. */
  function saveRefusal(file: ReturnType<typeof fileOf>): { readonly status: 'refused'; readonly reason: SaveRefusal; readonly error: string } | null {
    if (!options.save) return { status: 'refused', reason: 'not-supported', error: 'The app gave no way to save.' };
    if (readOnly) return { status: 'refused', reason: 'read-only', error: readOnlyProblem.message };
    const lost = unsafe ?? watch?.lostIn(file) ?? null;
    if (!lost) return null;
    if (lost !== unsafe) {
      unsafeNow = lost;
      fileProblems = problemsOf(drawing, fileProblems);
      report(`"${key}" is not saved over: some of what it holds would be lost`, lost);
    }
    return { status: 'refused', reason: 'not-whole', error: `Saving would lose ${lost}, which nobody changed. The stored drawing stays as it is.` };
  }

  /** `over`: the conflict that goes with it once it is stored; until then nothing about it changes. */
  async function write(isAgain = false, over?: Conflict): Promise<SaveResult> {
    cancelSave();
    waitsSince.save = null;
    if (!isOpen) return { status: 'missing', reason: 'not-found' };
    const file = fileOf(drawing);
    const refusal = saveRefusal(file);
    if (refusal) {
      const { status, reason, error } = refusal;
      if (reason !== 'not-supported' && drawnAt !== savedAt && !over) {
        saveStatus = 'failed';
        saveError = error;
        saveNotice = undefined;
        keepDraft();
        notify();
      }
      return { status, reason };
    }
    const at = drawnAt;
    let given: typeof sent = null;
    if (!isFailing()) {
      saveStatus = 'saving';
      forgetFailure();
      notify();
    }
    let result: Saved;
    isDeviceFull = false;
    try {
      const asked = { drawing, text: JSON.stringify(file, null, indent), baseVersion: over ? over.remote.version : baseVersion };
      sent = given = { text: asked.text, drawing: asked.drawing, baseVersion };
      // A crash leaves the draft, which has to say what is on its way.
      if (isDraftThere && !isKept()) void writeDraft();
      result = checkSaved(await withDeadline(saveWithin, signal => options.save!({ ...asked, signal }), () => {
        // A slow line gets longer with the next try.
        saveWithin = Math.min(SAVE_MS.most, saveWithin * 2);
        return new Error('The store did not answer in time.');
      }));
      if (result.status === 'conflict' && !result.remote) {
        if (!options.load) throw new TypeError("Huaping: `save` answered { status: 'conflict' } alone, which needs a `load` to read the stored drawing with; give the source one, or answer `remoteVersion` and `remoteText` too.");
        result = { status: 'conflict', remote: checkLoaded(await options.load()) };
      }
    } catch (error) {
      const reason = missingReasonOf(error);
      if (!reason) report(`saving "${key}" failed`, error);
      isDeviceFull = error instanceof NotKept;
      result = reason ? { status: 'missing', reason } : { status: 'failed', error: messageOf(error) };
    }
    const answer = took(result, at, isAgain, given !== null && sent !== given ? given.drawing : null, over);
    if (!answer) return write(true);
    notify();
    return answer;
  }

  /** What the store said of the save that began `at` a revision; null when it is to be tried again on what the store has from here. `before`: what it was given, when the person went back from that meanwhile. */
  function took(result: Saved, at: number, isAgain: boolean, before: Drawing | null, over?: Conflict): SaveResult | null {
    if (result.status === 'saved' && over && stored === over) stored = null;
    if (result.status === 'saved' && before) {
      seen = { version: result.version, drawing: before };
      if (saveStatus === 'saving') saveStatus = 'dirty';
      keepDraft();
      return result;
    }
    if (result.status === 'saved') {
      seen = { version: result.version, drawing: sent!.drawing };
      baseVersion = result.version;
      savedAt = at;
      restored = undefined;
      forgetFailure();
      checkError = missing = undefined;
      unsafeNow = null;
      unanswered = [];
      retryIn = RETRY_MS.first;
      saveWithin = SAVE_MS.first;
      saveStatus = stored ? 'conflict' : drawnAt === at ? 'saved' : 'dirty';
      fileProblems = problemsOf(drawing, fileProblems);
      settleDraft();
      return result;
    }
    if (result.status === 'conflict') {
      const { drawing: there } = parseDrawing('drawing' in result.remote! ? result.remote.drawing : result.remote!.text);
      if (!isAgain && !result.remote!.readOnly && isOpen && isOwn(there)) {
        baseVersion = result.remote!.version;
        // It is stored already, and only the answer was lost.
        if (stored === over) stored = null;
        return null;
      }
      openConflict(result.remote!);
      return asConflict()!;
    }
    if (result.status === 'missing') return markMissing(result.reason);
    saveStatus = over ? 'conflict' : 'failed';
    if (!over) [saveError, saveNotice] = [result.error, result.notice];
    if (sent) unanswered = [...unanswered.filter(each => each !== sent!.drawing), sent.drawing].slice(-MOST_UNANSWERED);
    keepDraft();
    if (isAutoSaved && isOpen && !over) {
      planSave(retryIn);
      retryIn = Math.min(RETRY_MS.most, retryIn * 2);
    }
    return result;
  }

  /** Saves what is on the drawing. `over`: the other version that the person said it goes over, also where nothing was drawn. */
  async function save(over?: Conflict): Promise<SaveResult> {
    if (saving || removing) {
      await (saving ?? removing!.catch(() => {}));
      return save(over);
    }
    if (stored && stored !== over) return asConflict()!;
    if (!stored && drawnAt === savedAt && (baseVersion || draft?.isSpare || template) && !missing) return { status: 'saved', version: baseVersion };
    const writing = write(false, stored ? over : undefined);
    saving = writing;
    underway = writing.then(result => (result.status === 'saved' && sent ? { ...sent, version: result.version } : null));
    try {
      return await writing;
    } finally {
      saving = null;
      underway = null;
      sent = null;
    }
  }

  /** Who waits for a page to have put its words on the drawing, by the id it was asked with; `isLost`: they did not get there. */
  const wordsAsked = new Map<string, (channel: HuapingChannel, isLost?: boolean) => void>();
  /**
   * Gets what pages have onto the drawing: words being typed, and what is still on its way. All of them are asked, as
   * what was last begun there may not be known here yet. False when some may stay behind.
   */
  async function takeWords(): Promise<boolean> {
    const asked = new Set([...channels].filter(([, { isEditor }]) => isEditor).map(([channel]) => channel));
    if (!asked.size) return true;
    const id = newId();
    let isAll = true;
    await new Promise<void>(resolve => {
      const cancel = after(WORDS_MS, resolve);
      wordsAsked.set(id, (channel, isLost = false) => {
        if (!asked.delete(channel)) return;
        if (isLost) isAll = false;
        if (asked.size) return;
        cancel();
        resolve();
      });
      for (const channel of [...asked]) sendTo(channel, { t: 'take-words', id });
    });
    wordsAsked.delete(id);
    return isAll && !asked.size && !isTyping();
  }
  /** Waits for pictures that are being read, though not for long: one may never come. */
  const picturesIn = () =>
    !reading ? Promise.resolve() : new Promise<void>(resolve => {
      const cancel = after(PICTURES_WAIT_MS, resolve);
      readers.push(() => {
        cancel();
        resolve();
      });
    });
  /** All that pages have and the drawing has not. False when words are still missing. */
  const takeAll = async (): Promise<boolean> => {
    const [isAll] = await Promise.all([takeWords(), picturesIn()]);
    return isAll && !isTyping();
  };
  const UNFINISHED = { status: 'refused', reason: 'unfinished-text' } as const;

  /** Saves and copies that were asked for and still wait for words. */
  const collecting = new Set<Promise<boolean>>();
  /** Writes the drawing with all words in it, or does not begin. */
  async function withWords<Result>(write: () => Promise<Result>, isForced = false): Promise<Result | typeof UNFINISHED> {
    const words = takeAll();
    collecting.add(words);
    const isAll = await words;
    if (reading && (isAll || isForced)) for (const [channel, { isEditor }] of channels) if (isEditor) sendTo(channel, { t: 'problem', problem: { code: 'PICTURE_LATE', message: 'A picture that is still being read is not in it.' } });
    // Called at once, it is of what was shown until now.
    const written = isAll || isForced ? write() : UNFINISHED;
    collecting.delete(words);
    return written;
  }

  /** Answers once the device has the draft as it is by then: an app closes on what `unsaved` says. */
  async function settled<Result>(work: Promise<Result>): Promise<Result> {
    const result = await work;
    if (isOpen && draft) await new Promise<void>(resolve => {
      const cancel = after(DRAFT_GONE_MS, resolve);
      void (isDraftAsked() ? writeDraft() : dropDraft()).then(() => {
        cancel();
        resolve();
      });
    });
    return result;
  }
  const saveNow = async (asked: SaveOptions = {}): Promise<SaveResult> => {
    checkNames('`save`', asked, ['skipUnfinishedText']);
    return settled<SaveResult>(options.save ? withWords(save, asked.skipUnfinishedText) : save());
  };

  /** Writes what is on the drawing somewhere else. */
  async function writeCopy(): Promise<SaveAsResult> {
    if (!options.saveAs) return { status: 'refused', reason: 'not-supported' };
    try {
      return checkSavedAs(await options.saveAs(copyRequest()));
    } catch (error) {
      report(`saving a copy of "${key}" failed`, error);
      return { status: 'failed', error: messageOf(error) };
    }
  }
  const saveAs = async (asked: SaveOptions = {}): Promise<SaveAsResult> => {
    checkNames('`saveAs`', asked, ['skipUnfinishedText']);
    return options.saveAs ? withWords(writeCopy, asked.skipUnfinishedText) : writeCopy();
  };

  /** Goes on from what the source before this one saved last: it is the person's own work, not a change made elsewhere. */
  function goOnFrom(written: Written | null) {
    if (!written || !isOpen || stored || baseVersion !== written.baseVersion) return;
    if (drawnAt === savedAt) {
      // Nothing was brought back or drawn here, so what is shown is only older.
      const newer = { version: written.version, text: written.text, readOnly };
      if (isTyping()) openConflict(newer);
      else {
        take(newer);
        dropOutdated();
        sendDrawing();
      }
    } else goOnAt(written.version, parseDrawing(written.text).drawing!);
    notify();
  }

  /** What a drawing just read is short of. */
  const problemsOf = (read: Drawing, problems: readonly Problem[]): readonly Problem[] => {
    const left = new Set(fieldsLeft(read).map(({ id, field }) => `${id} ${field}`));
    return [
      ...problems.filter(({ code, elementId = null, field }) => code !== 'NO_PICTURE' && code !== 'TOO_LARGE' && code !== 'NOT_WHOLE' && (code !== 'BAD_FIELD' || left.has(`${elementId} ${field}`))),
      ...picturesMissing(read).map((id): Problem => ({ code: 'NO_PICTURE', message: `The picture "${id}" is missing.` })),
      ...((unsafe ?? unsafeNow) ? [{ code: 'NOT_WHOLE', message: `Saving would lose ${unsafe ?? unsafeNow}, so the stored drawing stays as it is.` } as const] : []),
      ...(isTooLarge(read) ? [{ code: 'TOO_LARGE', message: 'The drawing is over the limits: what is in it can be changed and taken off, and nothing added.' } as const] : []),
    ];
  };

  let template: Drawing | undefined;
  /** Only a board that was never stored, without a `version`, starts from the template. A conflict always reads what the store has. */
  function loadedDrawing(answer: unknown, version: string, hasDraft = false): LoadResult {
    const start = version ? undefined : options.template;
    const result = answer === null && start ? NOTHING_STORED : checkLoaded(answer);
    if (!start || !('text' in result) || result.text !== '' || result.version !== '') return result;
    try {
      const made = template ?? (typeof start === 'function' ? start() : start);
      if (!template && !parseDrawing(made).drawing) throw new TypeError('`template` gives no drawing.');
      template = made;
    } catch (error) {
      if (!hasDraft || result.readOnly) throw error;
      report(`the template of "${key}" failed, and its draft opens without it`, error);
      return result;
    }
    return { drawing: template, version: '', readOnly: result.readOnly };
  }

  /** Shows a stored drawing in place of the draft. */
  function take(result: LoadResult): void {
    const file = 'drawing' in result ? result.drawing : jsonOf(result.text);
    const parsed = parseDrawing(file);
    if (!parsed.drawing) throw Object.assign(new Error(parsed.problems[0]?.message ?? 'The file holds no drawing.'), { code: 'NOT_A_DRAWING' });
    const shown = drawing;
    drawing = asKnown(parsed.drawing);
    const first = fileOf(drawing);
    unsafe = lostIn(file, first);
    unsafeNow = null;
    if (unsafe) report(`"${key}" is not saved over: some of what it holds was not read`, unsafe);
    watch = watchOver(first);
    fileProblems = problemsOf(drawing, parsed.problems);
    baseVersion = result.version;
    seen = { version: result.version, drawing };
    if ('text' in result) indent = indentOf(result.text);
    readOnly = result.readOnly ?? false;
    drawnAt = revision += 1;
    if (isOpen) mark(shown, ELSEWHERE);
    savedAt = drawnAt;
    saveStatus = 'saved';
    forgetFailure();
    checkError = missing = undefined;
    stored = null;
    restored = undefined;
    unanswered = [];
    forgetSteps();
  }

  /** Lets go of suggestions of which nothing is left to be done or seen in another version of the drawing. */
  function dropOutdated(): readonly Suggestion[] {
    const outdated = suggestions.filter(each => applyOps(drawing, aimed(each).now.ops, { lenient: true }).drawing === drawing);
    if (!outdated.length) return outdated;
    setSuggestions(suggestions.filter(each => !outdated.includes(each)));
    for (const { id, origin, ops } of outdated) {
      record({ kind: 'suggestion', suggestionId: id, outcome: 'outdated', ...remainingPart(id, ops) }, origin.id);
      setFate(id, { by: origin.id, end: { outcome: 'outdated', ids: idsIn(ops) } });
    }
    settleDraft();
    return outdated;
  }

  /** Puts in the pictures that the drawing names without having them and `from` has: a window whose device was full saved it so. */
  function regain(from: Drawing | null): boolean {
    const whole = withPictures(drawing, from);
    if (whole === drawing) return false;
    drawing = asKnown(whole);
    fileProblems = problemsOf(drawing, fileProblems);
    drawnAt = revision += 1;
    if (readOnly) savedAt = drawnAt;
    else touchedDraft();
    return true;
  }

  /** Shows an earlier draft in place of the drawing it was made on, and asks about it unless the person asked for it. */
  function bringBack({ drawing: found, problems, baseVersion: drawnOn, waiting, sent: earlier, updatedAt }: Draft, isAsked = false): void {
    unreadDraft = undefined;
    isDraftThere = Boolean(found);
    isOnDevice = true;
    if (found) unanswered = [...earlier, ...unanswered];
    const back = waiting.filter(({ suggestion: { id } }) => !suggestions.some(each => each.id === id));
    for (const { suggestion, change, answered = [] } of back) {
      suggested.set(suggestion, change);
      setFate(suggestion.id, { by: suggestion.origin.id, answered });
    }
    const isNoneNew = !suggestions.length;
    if (back.length) {
      suggestions = [...back.map(({ suggestion }) => suggestion), ...suggestions];
      send({ t: 'suggestions', added: suggestions, gone: 'all' });
    }
    if (!found) {
      kept = isNoneNew ? { drawnAt, baseVersion: drawnOn, isWhole: false, suggestions } : null;
      return settleDraft();
    }
    // A picture that did not fit on the device may be in the stored drawing.
    const whole = withPictures(found, drawing);
    // A blank draft can be the person's edit to a template that has never been saved.
    const isSame = options.load && (!options.template || baseVersion) && isSameDrawing(whole, drawing);
    // On the version the draft was made on, one that is still on its way would take its place.
    if (isSame && (baseVersion !== drawnOn || !unanswered.length)) {
      unanswered = [];
      return settleDraft();
    }
    // What the store would lose without a word is said.
    const isWhole = !picturesMissing(whole).length;
    const shown = drawing;
    drawing = asKnown(whole);
    watch = watchOver(fileOf(drawing));
    unsafe = unsafeNow = null;
    fileProblems = problemsOf(drawing, problems);
    // Saving against the version it was drawn on lets the store report that the file changed since.
    baseVersion = drawnOn;
    drawnAt = revision += 1;
    if (isTouched) mark(shown, PERSON);
    restored = isAsked ? undefined : { id: newId(), updatedAt };
    isTakenUp = false;
    cancelSave();
    if (isWhole && isNoneNew) kept = { drawnAt, baseVersion, isWhole, suggestions };
    forgetSteps();
    touchedDraft();
  }

  /** Says why the draft of an earlier time waits. One that waits already is still the same question. */
  const holdDraft = (reason: UnreadDraftReason, error: string) => {
    unreadDraft = { id: unreadDraft?.id ?? newId(), reason, error };
  };
  /** Reads the draft and brings it back, or says why it waits on. */
  async function lookForDraft(isAsked: boolean): Promise<'back' | UnreadDraftReason | 'unsaved'> {
    let found: Draft | null;
    try {
      found = await draft!.inTurn(draft!.read);
    } catch (error) {
      if (!unreadDraft) report(`the draft of "${key}" could not be read`, error);
      holdDraft('unreadable', messageOf(error));
      return 'unreadable';
    }
    if (!isOpen || !unreadDraft) return 'back';
    if (found?.drawing && readOnly) {
      holdDraft('read-only', readOnlyProblem.message);
      return 'read-only';
    }
    // Not under the hands of someone who draws, drops a picture or waits for a copy, and never over what is not saved.
    if (found?.drawing && (stored || saving || drawnAt !== savedAt || isTyping() || (!isAsked && (isTouched || reading || collecting.size)))) return 'unsaved';
    if (found) bringBack(found, isAsked);
    else {
      unreadDraft = undefined;
      // What came meanwhile had no place to be kept in.
      keepDraft();
    }
    if (found?.drawing) sendDrawing();
    return 'back';
  }
  const lookAgain = (wait: number) => {
    cancelLook();
    cancelLook = after(wait, async () => {
      if (!isOpen || !unreadDraft || readOnly || isTouched) return;
      if ((await lookForDraft(false)) !== 'back' && isOpen) lookAgain(Math.min(RETRY_MS.most, Math.max(RETRY_MS.first, wait * 2)));
      notify();
    });
  };

  async function answerUnreadDraft(id: string, answer: UnreadDraftAnswer): Promise<AnswerResult> {
    checkId('answerUnreadDraft', id, GIVE_ID);
    checkAnswer('answerUnreadDraft', answer, DRAFT_ANSWERS);
    if (!draft || !unreadDraft || unreadDraft.id !== id) return { status: 'none-waiting' };
    if (answer === 'discard') {
      try {
        await draft.inTurn(draft.discard);
      } catch (error) {
        report(`the draft of "${key}" could not be taken off the device`, error);
        return { status: 'failed', error: messageOf(error) };
      }
      unreadDraft = undefined;
      draftError = undefined;
      keepDraft();
      notify();
      return { status: 'settled' };
    }
    if (readOnly) return { status: 'refused', reason: 'read-only' };
    if (!(await takeAll())) return UNFINISHED;
    if (unreadDraft?.id !== id) return { status: 'none-waiting' };
    if (isAutoSaved && drawnAt !== savedAt) await save();
    const outcome = drawnAt !== savedAt ? 'unsaved' : await lookForDraft(true);
    notify();
    return outcome === 'back' ? { status: 'settled' } : { status: 'refused', reason: outcome };
  }

  async function answerRestoredDraft(id: string, answer: RestoredDraftAnswer): Promise<AnswerResult> {
    checkId('answerRestoredDraft', id, GIVE_ID);
    checkAnswer('answerRestoredDraft', answer, RESTORED_ANSWERS);
    const isAsked = () => restored?.id === id;
    if (!isAsked()) return { status: 'none-waiting' };
    if (answer === 'keep') {
      restored = undefined;
      if (!stored && drawnAt !== savedAt) touchedDraft();
      notify();
      return { status: 'settled' };
    }
    if (!(await takeAll())) return UNFINISHED;
    const at = drawnAt;
    let loaded: LoadResult = { text: '', version: '' };
    try {
      // A save that begins while the store answers makes the answer the older of the two.
      do {
        while (saving) await saving;
        if (isAsked()) loaded = loadedDrawing(options.load ? await options.load() : NOTHING_STORED, '');
      } while (saving);
    } catch (error) {
      const reason = missingReasonOf(error);
      if (reason && isOpen && isAsked()) {
        markMissing(reason);
        notify();
      }
      return { status: 'failed', error: messageOf(error) };
    }
    if (!isAsked()) return { status: 'none-waiting' };
    // Drawn on the very thing that was to go: the question stays.
    if (drawnAt !== at || isTyping()) return { status: 'refused', reason: 'edited-meanwhile' };
    if (!takeStored(loaded, true)) return { status: 'refused', reason: 'unreadable' };
    return { status: 'settled' };
  }

  /** One answer at a time: a second press must not write a second copy, and another answer finds what the first left. */
  async function answerConflict(id: string, answer: ConflictAnswer, asked: SaveOptions = {}): Promise<AnswerResult> {
    checkId('answerConflict', id, GIVE_ID);
    checkAnswer('answerConflict', answer, CONFLICT_ANSWERS);
    checkNames('`answerConflict`', asked, ['skipUnfinishedText']);
    while (answering && (answering.id !== id || answering.answer !== answer)) await answering.result;
    answering ??= { id, answer, result: settleConflict(id, answer, asked.skipUnfinishedText === true).finally(() => (answering = null)) };
    return answering.result;
  }

  async function settleConflict(id: string, answer: ConflictAnswer, isForced: boolean): Promise<AnswerResult> {
    const isAsked = () => stored?.id === id;
    if (!isAsked()) return { status: 'none-waiting' };
    const isWhole = await takeAll();
    if (!isAsked()) return { status: 'none-waiting' };
    if (!isWhole && !isForced) return UNFINISHED;
    const conflict = stored!;
    if (answer === 'mine') {
      const refusal = saveRefusal(fileOf(drawing));
      if (refusal) return { status: 'refused', reason: refusal.reason };
      // A picture this version came without is not to go with the stored one.
      if (regain(conflict.drawing)) sendDrawing();
      const result = await save(conflict);
      if (result.status === 'saved') {
        record({ kind: 'conflict', answer });
        notify();
        return { status: 'settled' };
      }
      if (result.status === 'failed' || result.status === 'refused') return result;
      return { status: 'failed', error: result.status === 'missing' ? 'The stored drawing is gone.' : 'The stored drawing was changed again.' };
    }
    const at = drawnAt;
    if (answer === 'copy') {
      const copied = await writeCopy();
      if (copied.status === 'canceled') return { status: 'canceled' };
      if (copied.status === 'failed' || copied.status === 'refused') return copied;
    }
    // A save or a copy asked for before is of what was shown then.
    while (collecting.size) await Promise.all(collecting);
    if (!isAsked()) return { status: 'none-waiting' };
    // What was drawn or is being typed since the copy was begun is not in it.
    if (answer === 'copy' && (drawnAt !== at || (isTyping() && !isForced))) return { status: 'refused', reason: 'edited-meanwhile' };
    if (!takeStored(conflict.remote, true, answer)) return { status: 'refused', reason: 'unreadable' };
    return { status: 'settled' };
  }

  /** Shows the stored drawing in place of what is shown; false when it cannot be read. `isStep`: the person's own goes for it, and undo brings that back. `answer`: it settled a conflict. */
  function takeStored(remote: LoadResult, isStep = false, answer?: ConflictAnswer): boolean {
    const mine = isStep && drawnAt !== savedAt ? standNow() : null;
    const shown = drawing;
    try {
      take(remote);
    } catch (error) {
      report(`the stored drawing of "${key}" could not be read`, error);
      return false;
    }
    const outdated = dropOutdated();
    if (mine) log = [{ batches: [{ id: newId(), origin: PERSON, ops: [], at: Date.now() }], inverse: [], joints: new Map(), change: changeOf(shown, shown), others, swap: { ...mine, outdated } }];
    settleDraft();
    regain(shown);
    sendDrawing();
    if (answer) record({ kind: 'conflict', answer });
    notify();
    return true;
  }

  const isTyping = () => [...channels.values()].some(client => client.isTyping);
  /** Nobody waits for it: nothing is lost by a picture too many, and what stays goes when the drawing is opened next. */
  const tidyDraft = () => void draft?.inTurn(draft.tidy).catch(error => report(`pictures of the last draft of "${key}" are still on the device`, error));

  async function refresh(isDiscarding = false): Promise<RefreshResult> {
    // Words that a page has are given up with the rest, and come back with it.
    if (isDiscarding) await takeAll();
    const at = drawnAt;
    while (saving) await saving.catch(() => {});
    await checkDraft();
    if (!isOpen) return { status: 'missing', reason: 'not-found' };
    const found = await look(isDiscarding ? at : null);
    notify();
    return found;
  }

  const asConflict = () => (stored ? ({ status: 'conflict', id: stored.id } as const) : null);

  /** Looks at what is stored. `givenUp`: the state that the person gives up for it. */
  async function look(givenUp: number | null): Promise<RefreshResult> {
    if (!options.load && (!options.template || givenUp === null || baseVersion)) return { status: 'unchanged' };
    if (stored && givenUp === null) return asConflict()!;
    const from = baseVersion;
    let loaded: LoadResult | null = null;
    let version: string;
    let isReadOnly: boolean;
    try {
      const answer = givenUp === null && options.getVersion ? checkVersion(await options.getVersion()) : null;
      // A new board is stored nowhere yet.
      const now = answer?.missing === 'not-found' && !from ? NOTHING_STORED : answer;
      if (now && 'missing' in now && now.missing) throw missingFile(now.missing);
      if (!now || now.version !== from) loaded = loadedDrawing(options.load ? await options.load() : NOTHING_STORED, from);
      ({ version, readOnly: isReadOnly = false } = (loaded ?? now) as { readonly version: string; readonly readOnly?: boolean });
    } catch (error) {
      const reason = missingReasonOf(error);
      if (reason) return isOpen && !saving ? markMissing(reason) : { status: 'missing', reason };
      report(`looking at "${key}" again failed`, error);
      checkError = messageOf(error);
      return { status: 'failed', error: checkError };
    }
    checkError = undefined;
    // The person was asked meanwhile.
    const asked = asConflict();
    if (asked && givenUp === null) return asked;
    // A save that ran while the store answered makes the answer the older of the two.
    if (saving || !isOpen || baseVersion !== from) return { status: 'unchanged' };
    const wasMissing = missing !== undefined;
    missing = undefined;
    const isAllSaved = drawnAt === savedAt;
    if (givenUp !== null && (!isAllSaved || stored)) {
      // What was drawn since then was not given up.
      if (drawnAt !== givenUp || isTyping()) {
        openConflict(loaded!);
        return asConflict()!;
      }
      // Nothing is stored any more: what is shown is all there is of it.
      if (from && !loaded!.version) return markMissing('not-found');
      if (takeStored(loaded!, true, stored ? 'theirs' : undefined)) return { status: 'reloaded' };
      checkError = 'What is stored is no drawing.';
      return { status: 'failed', error: checkError };
    }
    if (!loaded || version === baseVersion) {
      const isOther = isReadOnly !== readOnly;
      readOnly = isReadOnly;
      if (!readOnly && (isOther || wasMissing)) {
        flush();
        if (unreadDraft) lookAgain(0);
      }
      return { status: 'unchanged' };
    }
    const there = !isAllSaved && unanswered.length && !loaded.readOnly ? parseDrawing('drawing' in loaded ? loaded.drawing : loaded.text).drawing : null;
    if (there && isOwn(there)) {
      goOnAt(loaded.version, there);
      return { status: 'unchanged' };
    }
    // Stored before, and nothing by now: what is shown is all there is of it.
    if (isAllSaved && !loaded.version && baseVersion) return markMissing('not-found');
    if (isAllSaved && !isTyping()) {
      if (!takeStored(loaded)) {
        checkError = 'What is stored is no drawing.';
        return { status: 'failed', error: checkError };
      }
      if (unreadDraft) lookAgain(0);
      return { status: 'reloaded' };
    }
    openConflict(loaded);
    return asConflict()!;
  }

  /** Whether ops change what the person has selected, its label and its place in the order included. */
  const isSelected = (ops: readonly DrawingOp[]) => {
    const selected = new Set(getState().selectedIds);
    if (!selected.size) return false;
    const shapes = new Map(drawing.elements.map(element => [element.id, element.type === 'text' && element.containerId ? element.containerId : element.id]));
    const isPicked = (id: string) => selected.has(id) || selected.has(shapes.get(id) ?? id);
    return ops.some(op => (op.op === 'update' ? isPicked(op.id) : op.op === 'delete' || op.op === 'reorder' ? op.ids.some(isPicked) : op.op === 'add' && op.elements.some(element => element.type === 'text' && element.containerId !== null && selected.has(element.containerId))));
  };

  /** Hands on the ops of a recipe, or refuses what it got wrong. */
  function edited<Result>(recipe: (plan: Sketch) => unknown, then: (ops: readonly DrawingOp[]) => Result, isAgents = false): Result | EditResult {
    const closed = closedTo();
    if (closed) return resultOf(refuse([closed]));
    const plan = sketch(drawing);
    try {
      runRecipe(recipe, plan);
    } catch (error) {
      if (!(error instanceof SketchError)) throw error;
      const { code, elementId } = error;
      if (isAgents && code === 'LOCKED_ELEMENT') return resultOf(refuse([lockedForAgents(elementId!)]));
      return resultOf(refuse([{ code, message: error.message.replace(/^sketch: /, ''), ...(elementId ? { elementId } : {}) }]));
    }
    return then(plan.ops());
  }

  /** Whether nobody has changed the background since a new drawing had it. */
  const isPlainPaper = () => !touchedAt.has(BACKGROUND) && ['#ffffff', 'transparent'].includes(drawing.appState.viewBackgroundColor ?? '#ffffff');
  /** Something that ops change and that is newer than they are: `isUnread` when who made them never read it. */
  interface Newer {
    readonly id: string;
    readonly isUnread: boolean;
  }
  const newerThan = (ops: readonly DrawingOp[], aims: readonly Aim[], base: number | undefined, own?: string, read: ReadonlyMap<string, number> = new Map()): Newer | undefined => {
    const near = nearIn(drawing);
    const isThere = (id: string) => (id === BACKGROUND ? !isPlainPaper() : near.find(id) !== undefined);
    const lastAt = (id: string) => Math.max(0, ...[...(touchedAt.get(id) ?? [])].flatMap(([who, at]) => (who === own ? [] : [at])));
    /** What only gets something attached or placed by it is not changed by it, but words on it may cover its own. */
    const joined = [...ops.flatMap(op => (op.op === 'update' ? attachedTo(op.set) : op.op === 'add' ? op.elements.flatMap(attachedTo) : [])), ...aims.flatMap(({ of }) => of)];
    const labeled = ops.flatMap(op => (op.op === 'update' ? [op.set] : op.op === 'add' ? op.elements : []) as readonly { readonly containerId?: string | null }[]).flatMap(({ containerId }) => containerId ?? []);
    const changed = ops.flatMap(op => (op.op === 'update' ? [op.id] : op.op === 'delete' || op.op === 'reorder' ? op.ids : op.op === 'background' ? [BACKGROUND] : []));
    if (base !== undefined) {
      // One of another run is older than everything here.
      const from = base >= first && base <= revision ? base : 0;
      const id = [...changed, ...joined].find(each => isThere(each) && (!from || lastAt(each) > from));
      return id === undefined ? undefined : { id, isUnread: false };
    }
    const asked = new Set(changed);
    /** An arrow or a label goes where what it is attached to goes, and nothing of its own is lost. */
    const isCarried = (id: string) => attachedTo(near.find(id)).some(each => asked.has(each)) && ops.every(op => (op.op === 'update' ? op.id !== id || Object.keys(op.set).every(name => FOLLOWS.has(name)) : !('ids' in op) || !op.ids.includes(id)));
    for (const id of new Set([...changed, ...joined])) {
      if (!isThere(id)) continue;
      const made = madeAt.get(id);
      const readAt = Math.max(read.get(id) ?? 0, made?.who === own ? made!.revision : 0);
      if (readAt ? lastAt(id) > readAt : (asked.has(id) && !isCarried(id)) || labeled.includes(id)) return { id, isUnread: !readAt };
    }
    return undefined;
  };
  const refusedAsNewer = ({ id, isUnread }: Newer) => {
    const name = id === BACKGROUND ? 'The background' : `"${id}"`;
    const current = isUnread ? undefined : nearIn(drawing).find(id);
    return refuse([{ code: 'STALE_ELEMENT', message: isUnread ? `${name} was not read yet. Read it before you change it.` : `${name} was changed since. Read it again.`, ...(id === BACKGROUND ? {} : { elementId: id }), ...(current ? { current } : {}) }]);
  };
  /** What the app does for itself or for the person. */
  const applied = (ops: readonly DrawingOp[], origin: Origin, base: number | undefined): EditResult => {
    const closed = closedTo();
    const newer = closed || base === undefined ? undefined : newerThan(ops, aimsOf(drawing, ops), base);
    return resultOf(newer ? refusedAsNewer(newer) : commit({ id: newId(), origin, ops, at: Date.now() }));
  };

  /** Waits until `ask` has an answer, or for `last` once the source or `signal` ends. */
  const until = <Found>(ask: () => Found | undefined, last: () => Found, signal: AbortSignalLike | undefined): Promise<Found> =>
    new Promise(resolve => {
      const done = (found: Found) => {
        awaiting.delete(look);
        signal?.removeEventListener('abort', stop);
        resolve(found);
      };
      const stop = () => done(last());
      const look = () => {
        const found = ask();
        if (found !== undefined) done(found);
        else if (!isOpen || signal?.aborted) stop();
      };
      awaiting.add(look);
      signal?.addEventListener('abort', stop, { once: true });
      look();
    });
  /** How a suggestion ended; undefined while some of it waits. */
  const decisionOn = (id: string): ReviewDecision | undefined => {
    const fate = fates.get(id);
    if (!fate || suggestions.some(each => each.id === id)) return undefined;
    const { answered, end, revision } = fate;
    if (!answered.length) return end && { outcome: end.outcome, revision };
    if (!answered.some(({ answer }) => answer === 'accept')) return { outcome: 'rejected', revision };
    const rejected = answered.some(({ answer }) => answer === 'reject');
    if (!rejected && !end && !answered.some(part => part.unmadeIds?.length)) return { outcome: 'accepted', revision };
    const left = answered.flatMap(part => part.answer === 'reject' ? part.ids : part.unmadeIds ?? []);
    return { outcome: 'accepted-in-part', revision, unacceptedIds: [...new Set([...left, ...(end?.ids ?? [])])] };
  };

  const agent = ({ id: agentId, label }: AgentIdentity): HuapingAgent => {
    if (typeof agentId !== 'string' || !agentId) throw new TypeError('Huaping: an agent has an id of its own, as in source.agent({ id, label }).');
    const origin: Origin = { kind: 'agent', id: agentId, ...(label ? { label } : {}) };
    /** The revision at which each element was last read through this handle. */
    const readAt = new Map<string, number>();
    const applyAs: HuapingAgent['apply'] = (given, { mode = 'suggest', note, base } = {}): AgentEditResult => {
      const closed = closedTo();
      if (closed) return resultOf(refuse([closed]));
      if (base !== undefined) checkBase(base);
      const ops = withFollowers(drawing, given);
      if (mode !== 'suggest' && mode !== 'direct') return resultOf(refuse([{ code: 'BAD_OP', message: `There is no mode ${JSON.stringify(mode)}: it is "suggest" or "direct".` }]));
      const tried = applyOps(drawing, ops);
      const locked = tried.problems.length ? null : lockedSince(drawing, tried.drawing, ops, () => true, true);
      if (locked) return resultOf(refuse([lockedForAgents(locked.id)]));
      const aims = aimsOf(drawing, ops, given);
      const newer = newerThan(ops, aims, base, nameOf(origin), readAt);
      if (newer) return resultOf(refusedAsNewer(newer));
      const at = Date.now();
      const downgraded = mode === 'direct' && isSelected(ops) ? ({ downgraded: 'selected' } as const) : null;
      if (mode === 'direct' && !downgraded) return resultOf(commit({ id: newId(), origin, ops, at }));
      const over = tried.problems.length ? null : overLimit(tried.drawing, drawing, tried.touched);
      if (tried.problems.length || over) return resultOf(refuse(over ? [over] : tried.problems));
      if (tried.drawing === drawing) return { status: 'unchanged', revision, problems: [] };
      // Two of one moment still have an order, which an answer taken back puts them in again.
      suggestedLast = Math.max(at, suggestedLast + 1, ...suggestions.map(each => each.at + 1));
      const suggestion: AimedSuggestion = { id: newId(), origin, ops, at: suggestedLast, ...aimedAt(aims), ...(oneLine(note) ? { note: oneLine(note) } : {}), ...downgraded };
      suggested.set(suggestion, changeOf(drawing, tried.drawing));
      setSuggestions([...suggestions, suggestion]);
      setFate(suggestion.id, { by: agentId });
      settleDraft();
      notify();
      return { status: 'suggested', suggestionId: suggestion.id, ...downgraded, revision, problems: [] };
    };
    return {
      origin,
      read(asked = {}) {
        checkNames('`read`', asked, ['since', 'search', 'area', 'after']);
        const { since, ...part } = asked;
        const from = since !== undefined && since >= first && since <= revision ? since : null;
        const lastAt = (id: string) => Math.max(first, ...(touchedAt.get(id)?.values() ?? []));
        const { selectedIds, waiting } = getState();
        const { ids, ...told } = toldTo(drawing, part, from === null ? undefined : id => lastAt(id) > from, from === null ? [] : [...touchedAt.keys()].filter(id => lastAt(id) > from));
        const near = nearIn(drawing);
        readAt.set(BACKGROUND, revision);
        for (const id of ids) for (const each of [id, ...(near.find(id)?.boundElements ?? []).flatMap(({ id: label, type }) => (type === 'text' ? [label] : []))]) readAt.set(each, revision);
        return {
          revision,
          ...told,
          readOnly,
          selectedIds,
          suggestionIds: waiting.flatMap(({ kind, id }) => (kind === 'suggestion' ? [id] : [])),
          conflict: stored !== null,
          reviews: reviews.flatMap(({ review, to }) => ((to === undefined || to === agentId) && (from === null || review.revision > from) ? [review] : [])),
        };
      },
      waitForChange: async (since, signal) => {
        checkBase(since);
        // One of another run is older than everything here.
        await until(() => revision > since || since > revision || since < first || undefined, () => true, signal);
      },
      async waitForReview(id, signal) {
        if (typeof id !== 'string' || fates.get(id)?.by !== agentId) throw new Error(`Huaping: nobody here knows a suggestion ${JSON.stringify(id) ?? 'undefined'} of this agent. Give the \`suggestionId\` that \`edit\` or \`apply\` answered.`);
        return until(() => decisionOn(id), () => ({ outcome: 'canceled', revision }), signal);
      },
      edit: (recipe, options) => edited(recipe, ops => applyAs(ops, options), true),
      apply: applyAs,
      undo(...given: readonly string[]): AgentUndoResult {
        if (given.length) checkId('undo', given[0], 'Call `undo()` for your latest work, or give the `batchId` or `suggestionId` of some.');
        const [id] = given;
        if (!isOpen) return resultOf(refuse([notOpenProblem]));
        const [waiting] = suggestions.filter(item => item.origin.id === agentId && (id === undefined || item.id === id)).slice(-1);
        const [last] = log.filter(({ batches, isTakingBack }) => !isTakingBack && batches.every(batch => authorOf(batch).id === agentId) && (id === undefined || batches.some(batch => batch.id === id || batch.suggestionId === id))).slice(-1);
        if (waiting && (id !== undefined || !last || waiting.at >= last.batches[0].at)) {
          const { ids } = ghostOf(drawing, waiting);
          setSuggestions(suggestions.filter(item => item !== waiting));
          setFate(waiting.id, { by: agentId, end: { outcome: 'withdrawn', ids } });
          settleDraft();
          notify();
          return { status: 'withdrawn', suggestionId: waiting.id, revision, problems: [] };
        }
        if (!last) return id === undefined ? { status: 'unchanged', revision, problems: [] } : refusedFor(refuse([{ code: 'BAD_OP', message: `There is no edit "${id}" of yours to take back.` }]), 'not-found');
        if (last.batches.some(({ acceptedFrom }) => acceptedFrom)) return refusedFor(refuse([{ code: 'BAD_OP', message: 'The person accepted this, so it is theirs now. Suggest a change to it instead.' }]), 'not-allowed');
        const { result, ...back } = takeBack([last], origin);
        if (!result.problems.length) log = trimmed([...log.filter(item => item !== last), ...(back.inverse.length ? [{ batches: [{ id: result.batchId!, origin, ops: [], at: Date.now() }], ...back, isTakingBack: true }] : [])]);
        notify();
        return resultOf(result);
      },
    };
  };

  /** Puts what the person picks, or the files they dropped, side by side around a point. */
  async function saveDrawing({ name, ids, svg }: Extract<ClientMessage, { t: 'save-file' }>): Promise<void> {
    if (svg) return saveText(drawingToSvg(drawing, { ...svg, ...(ids ? { ids } : {}) }), name, 'svg');
    const some = ids && withParts(drawing.elements, ids);
    await saveText(serializeDrawing(some ? { ...drawing, elements: drawing.elements.filter(({ id }) => some.has(id)) } : drawing), name, 'excalidraw');
  }

  /** Pages that show My shapes, and how each stops hearing of them. */
  const shelf = shapesIn(options.storage);
  const shelved = new Map<HuapingChannel, () => void>();
  async function addShapes(channel: HuapingChannel, shapes: Parameters<typeof shelf.add>[0] | null): Promise<void> {
    if (!shapes) return;
    const { skipped } = await shelf.add(shapes);
    if (skipped) sendTo(channel, { t: 'problem', problem: { code: 'NOT_ALL_ADDED', message: `${skipped} could not be kept.` } });
  }

  async function workOnShapes(channel: HuapingChannel, message: Extract<ClientMessage, { t: `${string}-shape` | `${string}-shapes` }>): Promise<void> {
    switch (message.t) {
      case 'read-shapes': {
        const tell = async () => sendTo(channel, { t: 'shapes', shapes: await shelf.all() });
        if (!shelved.has(channel)) shelved.set(channel, shelf.onChange(() => void tell().catch(error => report('My shapes could not be sent', error))));
        return tell();
      }
      case 'keep-shape': {
        const elements = withoutPictures(clipOf(drawing, message.ids).elements);
        return addShapes(channel, elements.length ? [{ elements }] : null);
      }
      case 'remove-shape':
        return shelf.remove(message.id);
      case 'restore-shape':
        return shelf.restore();
      case 'open-shapes':
        return addShapes(channel, await pickShapes());
      case 'save-shapes':
        return saveText(shapesText(await shelf.all()), message.name, 'excalidrawlib');
    }
  }

  async function addFiles(channel: HuapingChannel, message: Extract<ClientMessage, { t: 'pick-image' }>): Promise<void> {
    const drawings = message.files?.filter(isDrawingFile) ?? [];
    const pictures = message.files?.filter(file => !isDrawingFile(file) && !isShapesFile(file));
    if (!pictures || pictures.length) await addPictures(channel, { ...message, files: pictures });
    for (const file of message.files?.filter(isShapesFile) ?? []) {
      const found = await readShapesFile(file);
      if (!found.length) throw new Error(`${file.name} holds nothing to keep.`);
      await addShapes(channel, found);
      sendTo(channel, { t: 'shapes-added' });
    }
    for (const file of drawings) {
      try {
        const clip = await readClip(file);
        const closed = closedTo();
        if (closed) return sendTo(channel, { t: 'problem', problem: closed });
        const { ops, ids } = pasteOps(drawing, clip, [message.x, message.y], roughMeter);
        const [problem] = commit({ id: newId(), origin: PERSON, ops, at: Date.now() }).problems;
        sendTo(channel, problem ? { t: 'problem', problem } : { t: 'added', ids });
        if (!problem && clip.isPart) sendTo(channel, { t: 'problem', problem: { code: 'NOT_ALL_ADDED', message: `Some of ${file.name ?? 'the file'} could not be added.` } });
      } catch (error) {
        sendTo(channel, { t: 'problem', problem: { code: 'NOT_ALL_ADDED', message: messageOf(error) } });
      }
    }
  }

  async function addPictures(channel: HuapingChannel, { x, y, most, files, id: name }: Extract<ClientMessage, { t: 'pick-image' }>): Promise<void> {
    const problems: Problem[] = [];
    const pictures: PickedImage[] = [];
    const closed = closedTo();
    if (closed) return sendTo(channel, { t: 'problem', problem: closed });
    // The dialog may stay open for as long as the person likes.
    const picked = files ? null : await options.pickImage?.();
    if (!files && !picked) return;
    reading += 1;
    notify();
    let room = LIMITS.pictureBytes - pictureBytes(drawing);
    try {
      for await (const picture of chosen(files ?? picked!)) {
        const size = picture instanceof Error ? 0 : String(picture.dataUrl).length;
        if (picture instanceof Error) problems.push({ code: 'BAD_PICTURE', message: picture.message });
        else if (!(picture.width > 0 && picture.height > 0) || !/^data:image\//.test(picture.dataUrl)) problems.push({ code: 'BAD_PICTURE', message: 'A picked image needs its size and a `data:image/` address.' });
        else if (size > LIMITS.pictureBytes) problems.push({ code: 'PICTURE_TOO_LARGE', message: `A picture takes at most ${LIMITS.pictureBytes / 1_000_000} MB, and this one ${(size / 1_000_000).toFixed(1)} MB.` });
        else if (size > room && !drawing.files[picture.id]) problems.push({ code: 'TOO_LARGE', message: `The pictures of a drawing take at most ${LIMITS.pictureBytes / 1_000_000} MB.` });
        else {
          pictures.push(picture);
          room -= size;
        }
      }
      if (pictures.length && isOpen) {
        const at = Date.now();
        const added = Object.fromEntries(pictures.filter(({ id }) => !drawing.files[id]).map(({ id, mimeType, dataUrl }) => [id, { id, mimeType, dataURL: dataUrl, created: at }]));
        const images = sideBySide(pictures, x, y, most).map((place, i) => ({ ...newImage(pictures[i].id, place), ...(name === undefined ? {} : { id: `${name}-${i}` }) }));
        const ops: DrawingOp[] = [...(Object.keys(added).length ? [{ op: 'add-files', files: added } as const] : []), ...addOps(drawing, images, roughMeter)];
        const refused = commit({ id: newId(), origin: PERSON, ops, at }).problems;
        problems.push(...refused);
        if (!refused.length) sendTo(channel, { t: 'added', ids: images.map(({ id }) => id) });
      }
    } finally {
      reading -= 1;
      if (!reading) for (const done of readers.splice(0)) done();
      notify();
    }
    if (problems.length && channels.has(channel)) sendTo(channel, { t: 'problem', problem: problems[0] });
    else if (problems.length) report(`pictures for "${key}" did not go in, and the page that asked for them is gone`, problems[0]);
  }

  async function* chosen(files: readonly PickedFile[] | PickedImage | { readonly file: PickedFile }): AsyncGenerator<PickedImage | Error> {
    if (!('length' in files)) return yield 'file' in files ? await inTime(files.file) : files;
    if (files.length > MOST_FILES) return yield new Error(`At most ${MOST_FILES} pictures go in at once.`);
    // One after another: twenty photos at once would not fit in memory.
    for (const file of files) yield await inTime(file);
  }
  const inTime = (file: PickedFile) =>
    new Promise<PickedImage | Error>(resolve => {
      const cancel = after(PICTURE_MS, () => resolve(new Error(`${file.name ?? 'The picture'} took too long to read.`)));
      void readImage(file).catch((error: unknown) => (error instanceof Error ? error : new Error(String(error)))).then(picture => {
        cancel();
        resolve(picture);
      });
    });

  /** Saves and keeps what is drawn now, not when the timers would have. */
  const flush = () => {
    if (isAutoSaved && !missing && !waitsForAnswer() && (saveStatus === 'dirty' || saveStatus === 'failed')) void save();
    if (isDraftAsked()) void writeDraft();
  };
  const saveOnLeave = () => {
    const again = () => {
      if (!isOpen) return;
      // Behind a save under way, which this is not in.
      if (saving && isAutoSaved && !waitsForAnswer()) void save();
      flush();
    };
    flush();
    void takeWords().then(again);
    // Words do not wait for a picture, which can take seconds to read.
    if (reading) void picturesIn().then(again);
  };

  function end(why?: { readonly code: string; readonly message: string }): void {
    isOpen = false;
    cancelSave();
    cancelKeep();
    cancelLook();
    unwatchDraft();
    for (const channel of channels.keys()) channel.close(why);
    channels.clear();
    listeners.clear();
    for (const look of [...awaiting]) look();
  }

  /** Until the stored drawing is gone, everybody goes on with it, and still does when it cannot be deleted. */
  async function remove(): Promise<void> {
    // One still under way would bring it back.
    while (saving) await saving;
    await options.remove?.();
    missing = 'not-found';
    end({ code: NOT_FOUND, message: 'The drawing was removed.' });
    landedIds = [];
  }

  function serve(params: unknown, channel: HuapingChannel): void {
    const isEditor = (params as ChannelParams | undefined)?.role === 'editor';
    if (!isOpen) return channel.close({ code: 'E_INVALID_STATE', message: notOpenProblem.message });
    /** The pieces that have come of a large batch on its way. */
    let coming: { readonly batch: string; readonly pieces: string[] } | null = null;
    channels.set(channel, { ids: [], isEditor });
    lines.set(channel, lineTo(channel));
    sendTo(channel, { t: 'drawing', revision, drawing, landed: landedIds });
    sendTo(channel, { t: 'suggestions', added: suggestions, gone: 'all' });
    if (isEditor) void handIn(options).then(hand => { if (hand && channels.has(channel)) sendTo(channel, { t: 'hand', hand }); });
    notify();
    const tell = (result: EditResult) => {
      const problem = result.problems[0] ?? (result.status === 'applied' ? result.missed : undefined);
      if (problem) sendTo(channel, { t: 'problem', problem });
    };
    const tellProblem = (problem: BoardProblem, notice?: string) => sendTo(channel, { t: 'problem', problem, ...(notice !== undefined ? { notice } : {}) });
    /** `again`: what goes on without the words, if the person says so. */
    const tellRefusal = (reason: AnswerRefusal, again?: Extract<ClientMessage, { readonly skipUnfinishedText?: boolean }>) => {
      const problem = REFUSALS[reason];
      if (problem) sendTo(channel, { t: 'problem', problem, ...(again && reason === 'unfinished-text' ? { again: { ...again, skipUnfinishedText: true } } : {}) });
    };
    const tellCopy = (result: SaveAsResult | AnswerResult, again: Parameters<typeof tellRefusal>[1]) => {
      if (result.status === 'saved' || result.status === 'settled') sendTo(channel, { t: 'copied', what: result.status === 'settled' ? 'mine' : 'copy' });
      else if (result.status === 'failed') tellProblem({ code: 'COPY_FAILED', message: result.error }, result.notice);
      else if (result.status === 'refused') tellRefusal(result.reason, again);
    };
    /** Answers whether a step went there or back, by which the page knows what is to be brought back next. */
    const turn = (id: string, run: () => EditResult, isRedo = false) => {
      const steps = undone.length;
      const result = run();
      sendTo(channel, { t: 'turned', id, isDone: isRedo ? !steps || undone.length < steps : undone.length > steps });
      tell(result);
    };
    channel.onData(received => {
      const message = received as ClientMessage;
      if (message.t === 'taken') return lines.get(channel)?.taken();
      if (message.t === 'select') {
        channels.set(channel, { ...channels.get(channel), ids: message.ids, isEditor });
        notify();
        return;
      }
      if (!isEditor) return;
      switch (message.t) {
        case 'typing':
          channels.set(channel, { ...channels.get(channel)!, isTyping: message.isOn });
          notify();
          break;
        case 'piece': {
          if (coming?.batch !== message.batch) coming = { batch: message.batch, pieces: [] };
          coming.pieces.push(message.data);
          sendTo(channel, { t: 'taken' });
          break;
        }
        case 'ops': {
          const ops = coming?.batch === message.id ? (JSON.parse(coming.pieces.join('')) as readonly DrawingOp[]) : message.ops;
          coming = null;
          // Sent again by a page that did not hear it had landed.
          if (landedIds.includes(message.id)) break;
          // Or that an earlier run of the app has put there: ids are chance, and all of a batch goes in or nothing.
          // An element that takes the place of one the batch deletes says nothing of that.
          const replaced = new Set(ops.flatMap(op => (op.op === 'delete' ? op.ids : [])));
          const isThere = (op: DrawingOp) => {
            const own = op.op === 'add' ? op.elements.filter(({ id }) => !replaced.has(id)) : [];
            return own.length > 0 && own.every(({ id }) => nearIn(drawing).find(id));
          };
          if (ops.some(isThere)) {
            landedIds = [...landedIds, message.id].slice(-LANDED_LENGTH);
            sendTo(channel, { t: 'batch', revision, id: message.id, origin: PERSON, ops: [], at: message.at });
            break;
          }
          const { page, seen } = message;
          const from = seen !== undefined && seen >= first && seen <= revision ? seen : 0;
          const isBehind = [...lastFrom].some(([other, last]) => other !== page && last > from);
          const isLockedSince = (id: string) => {
            const lock = locks.get(id);
            return lock !== undefined && lock.revision > from && lock.page !== page;
          };
          const rights = asWritten(ops, (id, name, value) => {
            const last = marks.get(`${id} ${name}`);
            return last !== undefined && last.value === value && last.revision > from && last.page !== page;
          });
          const { problems, batchId, missed } = commit({ id: message.id, origin: PERSON, ops, step: message.step, at: message.at }, isBehind ? watched(respecting(applyPersons, isLockedSince, 'person'), rights) : applyPersons, page);
          if (problems.length) {
            sendTo(channel, { t: 'drawing', revision, drawing, problems, refused: message.id });
            // A save that waits for what this page has does not get this.
            for (const answered of [...wordsAsked.values()]) answered(channel, true);
            break;
          }
          landedIds = [...landedIds, message.id].slice(-LANDED_LENGTH);
          // Nothing changed, but the page still waits to hear of it.
          if (batchId === undefined) sendTo(channel, { t: 'batch', revision, id: message.id, origin: PERSON, ops: [], at: message.at });
          if (missed) sendTo(channel, { t: 'problem', problem: missed });
          break;
        }
        case 'undo':
          turn(message.id, () => undo(undefined, message.id));
          break;
        case 'redo':
          turn(message.id, () => redo(message.id), true);
          break;
        case 'undo-batch':
          // What a page turned down it knows only as the suggestion.
          turn(message.id, () => undo([...log].reverse().find(({ batches }) => batches[0].suggestionId === message.batch)?.batches[0].id ?? message.batch, message.id));
          break;
        case 'review':
          tell(answerSuggestions(message.id, message.answer, message.only ?? (message.except && suggestions.filter(({ id }) => id === message.id).flatMap(each => ghostOf(drawing, each).ids.filter(id => !message.except!.includes(id))))));
          break;
        case 'review-all':
          tell(answerSuggestions(null, message.answer));
          break;
        case 'save':
          // `save` goes on until a write that began with all of this has ended.
          void saveNow({ skipUnfinishedText: message.skipUnfinishedText }).then(result => {
            if (result.status === 'refused' && result.reason === 'unfinished-text') tellRefusal(result.reason, { t: 'save' });
            sendTo(channel, { t: 'save-result', ...(message.id === undefined ? {} : { id: message.id }), saved: result.status === 'saved' });
          });
          break;
        case 'save-as':
          void saveAs({ skipUnfinishedText: message.skipUnfinishedText }).then(result => tellCopy(result, message));
          break;
        case 'refresh':
          void refresh();
          break;
        case 'answer-conflict':
          void answerConflict(message.id, message.answer, { skipUnfinishedText: message.skipUnfinishedText }).then(result => {
            if (message.answer === 'copy') return tellCopy(result, message);
            if (result.status === 'refused') tellRefusal(result.reason, message);
            else if (result.status === 'failed') tellProblem({ code: 'NOT_SAVED', message: result.error }, result.notice);
          });
          break;
        case 'words-taken':
          wordsAsked.get(message.id)?.(channel);
          break;
        case 'pick-image':
          {
            const { id } = message;
            // Their elements are named after the message, so an earlier run of the app is known to have them too.
            const isThere = id !== undefined && nearIn(drawing).find(`${id}-0`) !== undefined;
            const done = (id !== undefined && taking.get(id)) || (isThere ? Promise.resolve() : addFiles(channel, message).catch(error => sendTo(channel, { t: 'problem', problem: { code: 'BAD_PICTURE', message: messageOf(error) } })));
            if (id === undefined) break;
            taking.set(id, done);
            // One asked for again after that is known by its elements.
            if (taking.size > LANDED_LENGTH) taking.delete(taking.keys().next().value!);
            void done.then(() => sendTo(channel, { t: 'has-pictures', id }));
          }
          break;
        case 'keep-clip': {
          const { name, isCut, isMore } = message;
          const ids = [...(comingClip?.name === name ? comingClip.ids : []), ...message.ids];
          comingClip = isMore ? { name, ids } : null;
          if (isMore) break;
          const clip = (isCut ? cutOf : clipOf)(drawing, ids);
          keptClip = clip.elements.length ? { name, clip } : null;
          sendTo(channel, { t: 'clip-kept', name });
          break;
        }
        case 'paste-kept': {
          if (keptClip?.name !== message.name) {
            sendTo(channel, { t: 'problem', problem: { code: 'CLIP_GONE', message: 'What was copied was too large for the clipboard, and the app was closed since.' } });
            break;
          }
          const { ops, ids } = pasteOps(drawing, keptClip.clip, [message.x, message.y], roughMeter);
          const [problem] = commit({ id: newId(), origin: PERSON, ops, at: Date.now() }).problems;
          sendTo(channel, problem ? { t: 'problem', problem } : { t: 'added', ids });
          break;
        }
        case 'keep-hand':
          keepHand(options, message.change);
          break;
        case 'read-shapes':
        case 'keep-shape':
        case 'remove-shape':
        case 'restore-shape':
        case 'open-shapes':
        case 'save-shapes':
          void workOnShapes(channel, message).catch(error => {
            report(`${message.t} failed`, error);
            sendTo(channel, { t: 'problem', problem: { code: 'SHAPES_FAILED', message: messageOf(error) } });
          });
          break;
        case 'copy-picture':
        case 'save-picture':
        case 'save-file':
          void (message.t === 'copy-picture' ? copyPicture(message.path).then(() => { keptClip = null; }) : message.t === 'save-picture' ? savePicture(message.path, message.name) : saveDrawing(message)).catch(error => {
            report(`${message.t} failed`, error);
            sendTo(channel, { t: 'problem', problem: { code: 'PICTURE_FAILED', message: messageOf(error) } });
          });
          break;
        case 'read-remote':
          sendTo(channel, { t: 'remote', drawing: stored?.drawing ?? null });
          break;
        case 'answer-restored-draft':
          void answerRestoredDraft(message.id, message.answer).then(result => {
            if (result.status === 'refused') tellRefusal(result.reason);
            else if (result.status === 'failed') tellProblem({ code: 'NOT_A_DRAWING', message: result.error });
          });
          break;
        case 'answer-unread-draft':
          void answerUnreadDraft(message.id, message.answer).then(result => {
            // One that still cannot be read is still asked about.
            if (result.status === 'refused' && result.reason !== 'unreadable') tellRefusal(result.reason);
          });
          break;
        case 'read-clipboard':
          void readClipboard().then(found => sendTo(channel, { t: 'clipboard', ...found, ...(found.text === null && keptClip ? { kept: keptClip.name } : {}) }));
          break;
      }
    });
    void channel.closed.then(() => {
      const { isTyping: wasTyping } = channels.get(channel) ?? {};
      if (!channels.delete(channel)) return;
      shelved.get(channel)?.();
      shelved.delete(channel);
      for (const answered of [...wordsAsked.values()]) answered(channel, wasTyping);
      // The person left. A failed save gets one more try.
      if (isEditor) flush();
      notify();
    });
  }

  return {
    key,
    getState,
    subscribe(listener) {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
    apply: (ops, options) => applied(withFollowers(drawing, ops), originOf(options), options?.base),
    edit(recipe, options) {
      const origin = originOf(options);
      return edited(recipe, ops => applied(ops, origin, options?.base));
    },
    undo(...given: readonly string[]) {
      if (given.length) checkId('undo', given[0], 'Call `undo()` for the last step, or give the `batchId` of one.');
      return undo(given[0]);
    },
    redo: () => redo(),
    answerSuggestion(id, answer, ...given) {
      checkId('answerSuggestion', id, GIVE_ID);
      checkAnswer('answerSuggestion', answer, SUGGESTION_ANSWERS);
      if (given.length) checkOnly(given[0]);
      return answerSuggestions(id, answer, given[0]?.only);
    },
    answerAllSuggestions(answer) {
      checkAnswer('answerAllSuggestions', answer, SUGGESTION_ANSWERS);
      return answerSuggestions(null, answer);
    },
    save: saveNow,
    saveAs,
    refresh(asked = {}) {
      checkNames('`refresh`', asked, ['discardEdits']);
      return settled(refresh(asked.discardEdits === true));
    },
    answerConflict: (...given) => settled(answerConflict(...given)),
    answerRestoredDraft: (...given) => settled(answerRestoredDraft(...given)),
    answerUnreadDraft: (...given) => settled(answerUnreadDraft(...given)),
    file: () => serializeDrawing(drawing, indent),
    agent,
    serve,
    async close({ force = false } = {}): Promise<CloseResult> {
      if (!isOpen) return { status: 'closed' };
      await picturesIn();
      await checkDraft();
      if (!isOpen) return { status: 'closed' };
      let saves = isAutoSaved && !waitsForAnswer();
      let last: number;
      // What is drawn while this runs is kept too.
      do {
        while (saves && drawnAt !== savedAt && !stored) saves = (await save()).status === 'saved';
        last = drawnAt;
        await writeDraft();
        // A save that began meanwhile belongs in it.
        if (drawnAt !== savedAt && !isKept()) await writeDraft();
        // A save under way may yet take what no draft holds.
        if (drawnAt !== savedAt && !isKept()) await saving;
        // One that ended meanwhile gave the drawing another version to go on from.
        if (drawnAt !== savedAt && !isKept()) await writeDraft();
      } while (isOpen && drawnAt !== last);
      if (!isOpen) return { status: 'closed' };
      if (!force && drawnAt !== savedAt && !isKept()) return { status: 'failed', error: saveError ?? draftError ?? 'Nothing saves the drawing or keeps its draft.' };
      if (!force && reading) return { status: 'failed', error: 'A picture is still being read.' };
      if (!force && isTyping()) return { status: 'failed', error: 'Words are being typed on a board that shows the drawing.' };
      if (!force && suggestions.length && kept?.suggestions !== suggestions) return { status: 'failed', error: draftError ?? 'A suggestion waits for the person, and nothing keeps it.' };
      if (isOnDevice && !isDraftAsked()) await dropDraft();
      if (!force && isOpen && unsavedNow() === 'in-memory') return { status: 'failed', error: draftError ?? 'The device still has an earlier draft.' };
      tidyDraft();
      if (isOpen) end();
      return { status: 'closed' };
    },
    saveOnLeave,
    async wrapUp(handedOver) {
      if (!isOpen) return;
      if (await takeAll()) handedOver();
      if (isOpen && options.save && drawnAt !== savedAt && !stored && !waitsForAnswer()) await save();
      if (isOpen) await (isDraftAsked() ? writeDraft() : dropDraft());
      tidyDraft();
    },
    // What was neither saved nor kept is gone, and a page that still has some of it brings it back.
    landed: () => (drawnAt === savedAt || isKept() ? landedIds : []),
    underway: () => underway,
    removeDraft: async () => draft?.inTurn(draft.remove),
    canRemove: !!options.remove,
    discard: () => (removing ??= remove().finally(() => (removing = null))),
    async open() {
      let found: Draft | null = null;
      for (let i = 0; draft; i++)
        try {
          found = await draft.inTurn(draft.read);
          break;
        } catch (error) {
          if (i < READ_AGAIN_MS.length) {
            await new Promise<void>(resolve => after(READ_AGAIN_MS[i], resolve));
            continue;
          }
          report(`the draft of "${key}" could not be read`, error);
          holdDraft('unreadable', messageOf(error));
          break;
        }
      let loaded: LoadResult | undefined;
      try {
        if (options.load || options.template) loaded = loadedDrawing(options.load ? await options.load() : NOTHING_STORED, found?.drawing ? found.baseVersion : '', Boolean(found?.drawing));
      } catch (error) {
        missing = missingReasonOf(error);
        // What was drawn and never stored is still here, though the drawing it was drawn on is not.
        if (!missing || !found?.drawing) throw error;
      }
      if (loaded) take(loaded);
      isOpen = true;
      if (draft) unwatchDraft = draft.watch(over => {
        doubts += 1;
        if (unsavedNow() !== told) tellListeners();
        void over.then(() => checkDraft(true)).then(() => {
          doubts -= 1;
          if (isOpen && unsavedNow() !== told) tellListeners();
        });
      });
      // What only waits takes nothing from the store.
      if (found?.drawing && readOnly) holdDraft('read-only', readOnlyProblem.message);
      else if (found) bringBack(found);
      if (unreadDraft) lookAgain(RETRY_MS.first);
      // What an earlier session was suggested may be about what the store no longer has.
      if (loaded) dropOutdated();
      if (before) {
        const going = before.then(goOnFrom, () => {}).then(() => {
          if (saving === going) saving = null;
          if (underway === before) underway = null;
        });
        saving = going;
        // Closed before that ends, this one hands it on.
        underway = before;
      }
    },
  };
}
