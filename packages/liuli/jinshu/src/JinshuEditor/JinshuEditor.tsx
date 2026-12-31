import {
  copy as copyText,
  cx,
  List,
  reveal,
  useAbortSignal,
  useBackHandler,
  useChannel,
  useId,
  useConfirmLeave,
  useEditor,
  useElement,
  useKeyCommand,
  useList,
  useLocal,
  useRef,
  useEnv,
  useTimer,
  type Child,
  type ClickEvent,
  type Editor,
  type JSX,
  type KeyCommandName,
  type EditorCommandEvent,
  type EditorKeyEvent,
  type EditorKeys,
  type PasteEvent,
  type PastedFile,
  type PointerInputEvent,
  type Video,
  type VisibleChangeEvent,
} from '@lingxia/view';
import { splitInlinesAt } from '../schema/ops';
import { Badge } from '@liulidesign/core/Badge';
import { Button } from '@liulidesign/core/Button';
import { CopyButton } from '@liulidesign/core/CopyButton';
import { keepSound, soundDocument } from '../schema/sound';
import { visitBlocks } from '../schema/visit';
import { Unavailable } from '../internal/Unavailable';
import { runAction } from '@liulidesign/core/internal/action';
import { Lightbox } from '@liulidesign/core/Lightbox';
import { Menu, type MenuEntry } from '@liulidesign/core/Menu';
import { Tooltip } from '@liulidesign/core/Tooltip';
import { Icon, type IconDefinition } from '@liulidesign/core/Icon';
import { IconButton } from '@liulidesign/core/IconButton';
import { Popover } from '@liulidesign/core/Popover';
import { SegmentedControl } from '@liulidesign/core/SegmentedControl';
import {
  callout,
  codeBlock,
  columns,
  details,
  divider,
  documentTitle,
  extractOutline,
  findBlockById,
  heading,
  inlineLength,
  isInlineRun,
  list,
  listItem,
  mathBlock,
  newBlockId,
  paragraph,
  plainText,
  quote,
  table,
  walkBlocks,
} from '../schema/helpers';
import { MAX_BLOCKS, MAX_BLOCK_CHARS, normalizeInlines } from '../schema/validate';
import { hasPicture, isEditorSource, pastedCells, pastedHtml } from '../schema/html';
import { pastedTextToBlocks, plainBlocks } from '../schema/pastedText';
import { saidIn, visibleText, wordsMissing, writtenText } from '../schema/pastedWords';
import { applyOwn } from '../schema/ops';
import { applyOps, checkMarkdownProfile, documentToMarkdown, formatAllows, inlinePlainProjection } from '../schema/internal';
import type { AnyJinshuOp as PlainOp } from '../schema/types';
import type { NoteWord, WordedOp as AnyJinshuOp } from '../schema/noteWords';
import { madeOn, opsOf } from '../schema/suggestions';
import { sideOf } from '../schema/helpers';
import type {
  BlockInput,
  CalloutTone,
  CodeBlock,
  ColumnsBlock,
  FilePolicy,
  HeadingLevel,
  HistoryEntry,
  Inline,
  InlineRun,
  ListBlock,
  ListItem,
  ListStyle,
  MathBlock,
  ParagraphBlock,
  Position,
  JinshuBlock,
  JinshuDocument,
  JinshuFormat,
  MediaPolicy, Problem,
  OpBatch,
  Origin,
  Suggestion,
} from '../schema/types';
import { JINSHU_DOC_VERSION } from '../schema/types';
import type { AgentActivity, AsideDraftAnswer, ConflictAnswer, DisplacedEditAnswer, DraftFailure, FailedUploadAnswer, JinshuMediaKind, JinshuMissingReason, JinshuSaveStatus, JinshuUnsaved, WaitingKind, WouldDropAnswer } from '../source/types';
import type { AgentBatch, AlsoFailed, ChannelClientMessage, ChannelRefusedAction, ChannelServerMessage, ColumnMoves, TextOp, SourceStop, WireWaiting } from '../source/wire';
import { diffDocuments, type DocumentDiff } from '../schema/diff';
import { receivedDocument } from '../source/delta';
import { BlockBody, JinshuSkeleton, blockTopSpacing, renderBlock, safeResolveSrc, type BlockRenderContext } from '../internal/Blocks';
import { renderEditorRuns, renderInlineRuns, shownToInlineOffset, type InlineAtomRenderer } from '../internal/InlineRuns';
import { useJinshuChannel, type JinshuChannelAction } from '../channel';
import { MathFormulaView } from '../internal/MathView';
import { blockElementId, insideNav, revealTargetId, type JinshuNavHandle } from '../nav';
import { jinshuViewRecipe as r } from '../JinshuView/JinshuView.recipe';
import { formatLineWith, formatWordsWith, refusalWordsWith } from '../i18n/formatWords';
import { jinshuText } from '../i18n/text';
import {
  BlockMenu,
  EditableBlock,
  MediaTextDialog,
  SelectionPath,
  columnCountOps,
  columnWidthOps,
  editName,
  isMediaBlock,
  stateIn,
  wideColumnIndex,
  type BlockState,
  type CodeCaret,
  type DraftText,
  type EditorContext,
  drawIdleText,
  isObject,
  isTextLine,
  type HeldField,
  type OpenText,
  type TextLineBlock,
  type FlushResult,
  type MediaBlockKind,
  type UploadShown,
  edWith,
} from './BlockEditors';
import { SLASH_ITEMS, TURN_INTO, TypeMarkView, blockOfKind, blockTypeLabel, currentTurnInto, customBlockMade, customChoices, emptyBlock, kindOf, note, turnIntoOp, withoutGuesses, type SlashChoice } from './kinds';
import { HEADING_LESS, InsertButton, TableSizeDialog, ToolbarPill, FormatBubble, type IndentsOffered, type LinkAt, type MarksTaken, type ToolbarContext, type TypedForm } from './Toolbar';
import { CompareDialog } from './CompareDialog';
import { EditorNotice, KeptNotice, RestoredNotice } from './EditorNotice';
import { HistoryPanel } from './HistoryPanel';
import { LeaveDialog } from './LeaveDialog';
import { blockCaret, placeOfSource, stepPlace, type StepPlace } from './caretPlace';
import { isSame } from '../schema/same';
import { columnsWere } from '../source/history';
import { mergedText } from '../source/rebase';
import { NO_HISTORY, stepOps, withStep, type PageHistory } from './pageHistory';
import { noteText, originName, anywayText, refusalText, outdatedWord, suggestionText, withKeys } from './words';
import { SourceField } from './SourceField';
import { NO_SOURCE_STEPS, changedCaret, pastSource, sourceStep, withTyped, type SourceSteps } from './sourceSteps';
import { StreamPreview, type StreamSoFar } from './StreamPreview';
import { PickBar } from './PickBar';
import { BlockKeys, type HistoryCommands, type FieldCommands } from './BlockKeys';
import { pasteFieldWords, prepareCopy, idsIn, keepPieces, keptBlocks, withNewIds } from './blockClipboard';
import { SuggestionCard } from './SuggestionCard';
import { shapeOfCard } from './suggestionChanges';
import { changePage } from '../JinshuDiff/DiffEntry';
import { jinshuEditorRecipe as e } from './JinshuEditor.recipe';
import { allFields, captionField, cellPart, dialectOf, fieldAtRow, fieldIn, fieldOf, bareLatex, fieldOps, fieldRuns, fieldTarget, fieldText, isOneLine, keptLetters, rowOf, runsOps, shorthandOptions, takesMarks, untyped, type Field, type FieldKind, type FieldPart } from './fields';
import { editAt, replacedAt, heldIn, withEdit, type TypedOver } from './textEdits';
import { editList, holdsItem, indentRow, listOf, listRows, outdentRow, placeItems, placeInList, placeOutOfList, shiftRow, splitItem, type ListRow } from './listTree';
import { isListKind, itemsAs } from './itemTurn';
import { isOverText, lineOf, runPieces, textPieces } from '../internal/longText';
import { holdsBlock, isBlank, itemPlaceOf, pickedRun, placeOf, rootList, type BlockPlace, type ItemPlace, type PickEnds, type PickedRun } from './places';
import { pasteWords, overFieldLimit, cellsFromTabs, findHits, findPattern, foundRuns, replacementFor, sameTarget, type FindHit, type FindPattern } from '../internal/textTools';
import { FIND_CAP, FindBar } from '../internal/FindBar';
import { textFields, type TextField } from '../schema/textFields';
import { blockAsText, inOneBlock, linesOf } from '../schema/asText';
import { holdingsOf } from '../schema/holdings';
import { replacementInlines, replaceOps } from '../internal/replaceOps';
import { readTyped, standsFor, stopFor, typedOps } from '../internal/typedMarkdown';
import { namedAs, sectionsText, textSections, type TextSection } from '../internal/sections';
import { caretInSource, placeInSource } from '../internal/sourcePlace';
import type { SourceCaret, SourcePlace } from '../source/wire';
import { patchList, patchSuggestions } from '../source/delta';
import { sendTo } from '../internal/messages';
import { ROOM, screenOf, shape, shapeOf, type Screen, type Shape } from '../internal/cost';
import { mathWeight } from '../internal/mathParse';
import { scaleOf, startLoad, useLoad } from '../internal/load';
import { ALL_SMALL, planRows, rowsFrom, type Plan, type SmallParts } from '../internal/plan';
import { openedIn, usePresses, type OpenedMemo } from '../internal/presses';
import { landOn, landOnHit, type Drawn } from '../internal/landing';
import { nearRows, Rows, useNearCell, type RowAim } from '../internal/Rows';
import { isTightTitle } from '@liulidesign/core/internal/title';
import { nameOf } from '../internal/names';
import { sameIds, stableCallbacks } from '../internal/stable';
import { shallowMemoObject, topLevelBlockId } from '../internal/topOwners';
import {
  SHORTHAND_MARKS,
  changedSpan,
  heldMarks,
  inlinesToShorthand,
  linkAt,
  linkTargetAt,
  mathAt,
  wordsAfter,
  marksAt,
  offsetPast,
  pasteLinkAt,
  markSpans,
  movedRange,
  textSpans,
  respelled,
  readLineStart,
  shorthandToInlines,
  sourceMarks,
  selectedRuns,
  splitAt,
  toggleMarkAt,
  unlinkAt,
  urlEndingAt,
  type FormattedText,
  type ShorthandMark,
  type TextRange,
} from './inlineMarkdown';

export type { JinshuChannelAction } from '../channel';
import type { CustomBlocks, JinshuFileAction } from '../renderers';
export type { CustomBlockView, CustomBlockInsert, CustomBlockRenderer, CustomBlocks, InlineAtomRenderer, JinshuFileAction } from '../renderers';
export type { JinshuSaveStatus } from '../source/types';
import { readingOf } from '../schema/upgrade';
import { customNodesOf, tellDeveloper, checkSourceBlocks, pageRegistry, type PageBlocks } from '../internal/customBlocks';
export { useJinshuNav, type JinshuNavHandle, type JinshuNavState, type JinshuOutline } from '../nav';
export { JinshuProvider, type JinshuProviderProps } from '../channel';

/** Where the editor's bars sit while the document scrolls. */
export type JinshuEditorToolbarPosition = 'sticky' | 'static';

/** A sheet's range grows a table to this many columns, as many as one read from HTML has. */
const MOST_COLUMNS = 100;

/** A utility of the bottom bar. */
export type JinshuEditorTool = 'find' | 'history' | 'markdown' | 'word-count';

/** What a page does with the edits of a document it holds: needed unless the document is only shown. */
export type JinshuEditorEdits =
  | {
      readonly onChange?: never;
      readonly onOps?: never;
      readonly saveAction?: never;
      readonly saveStatus?: never;
      readonly readOnly: true;
    }
  | ({
      /** The document after each edit, and half a second after typing pauses; pass it back as `doc`. */
      readonly onChange: (doc: JinshuDocument) => void;
      /** The same edit as ops, for a page that sends on only what changed. Told right before `onChange`. */
      readonly onOps?: (ops: readonly PlainOp[]) => void;
      /** @default false */
      readonly readOnly?: boolean;
    } & JinshuEditorSaving);

/** How the page saves the document it holds: with a Save button, or on its own. */
export type JinshuEditorSaving =
  | {
      /** Saves the document: the toolbar's Save, Mod+S and the leave dialog's Save and leave call it. Return a promise to leave only once it resolves; a rejection stays. Without it the page saves on its own. */
      readonly saveAction: () => void | Promise<unknown>;
      /** Where saving stands: anything but `saved` is an unsaved change, which leaving asks about and, with `saveAction`, the toolbar shows with Save or Retry. Without it leaving asks only about what is still in a field. */
      readonly saveStatus: JinshuSaveStatus;
    }
  | {
      readonly saveAction?: never;
      readonly saveStatus?: JinshuSaveStatus;
    };

/** What an editor edits: a document the page holds, or one of the app's sources, which saves it and brings in what others change. */
export type JinshuEditorSubject =
  | ({
      /** A document the page holds; null while it is not here yet, as `useRead`'s `value` is. When it cannot be read, the page says so in the editor's place. A block whose id is missing, malformed or taken twice gets one. */
      readonly doc: JinshuDocument | null;
      /** The file format the document is stored as. In `markdown` the editor offers only what Markdown holds. @default 'json' */
      readonly format?: JinshuFormat;
      /** Whether files may show inline or only as attachments. A source has this in its own options. */
      readonly filePolicy?: FilePolicy;
      readonly docKey?: never;
      readonly channel?: never;
      readonly recoveryActions?: never;
      readonly appAsks?: never;
    } & PageBlocks & JinshuEditorEdits)
  | {
      readonly doc?: never;
      readonly onChange?: never;
      readonly onOps?: never;
      readonly saveAction?: never;
      readonly saveStatus?: never;
      readonly format?: never;
      /** Which document of the app's sources to edit. */
      readonly docKey: string;
      readonly filePolicy?: never;
      readonly registry?: never;
      /** The page's `syncDoc` action, which Logic answers with `documents.serve`: edits, history, saving, the review queue and agent changes all go through the source. Defaults to the one of a `JinshuProvider` around it. */
      readonly channel?: JinshuChannelAction;
      /** What waits for the person that the page asks itself, from the source's `state.waiting`: the editor then does not. The save mark still says that something waits. None by default. */
      readonly appAsks?: readonly WaitingKind[];
      /** The app's own buttons beside why the document cannot be shown, or that its stored file is gone: Open again. */
      readonly recoveryActions?: Child;
    };

/** Props of `JinshuEditor`. */
export type JinshuEditorProps = JinshuEditorSubject & {
  /**
   * Locks editing in place: same layout, scroll and selection, editing chrome hidden; for a toggle or a
   * permission that arrives late. A page that only reads uses `JinshuView`. @default false
   */
  readonly readOnly?: boolean;
  /** What the bottom bar offers: `find`, find and replace (also Mod+F); `history`, Undo, Redo and the changes with an undo for each; `markdown`, the document as Markdown text; `word-count`, its length, not on a phone. Without `history` the page has its own Undo and Redo, and the keys go on working. Review, agent marks and save state show whatever is given. @default ['find', 'history'], with 'markdown' for a Markdown document */
  readonly tools?: readonly JinshuEditorTool[];
  /** Whether the bar shows Undo and Redo. False for an app with buttons of its own: they call `nav.undo()` and `nav.redo()`. The keys work either way. @default true */
  readonly hasUndo?: boolean;
  /** `sticky` pins the bottom formatting bar and any open top search or review bar while scrolling; `static` lets them scroll with the document. @default 'sticky' */
  readonly toolbarPosition?: JinshuEditorToolbarPosition;
  /** Typewriter scrolling: while a text block is edited, the caret's line stays at the middle of the scroll. @default false */
  readonly typewriterMode?: boolean;
  /** Focus mode: while a block is edited, every other block is dimmed. @default false */
  readonly focusMode?: boolean;
  /** The app's own buttons at the end of the bottom bar: Share, Export. Small ghost `IconButton`s sit best. */
  readonly toolbarActions?: Child;
  /** Hands blocks, or list items selected together, to the app's agent as context by their ids; offered in each block's menu when set. */
  readonly onAskAgent?: (blockIds: readonly string[]) => void;
  /** Confirm before leaving (`useConfirmLeave`) while there are unsaved changes, saying whether they are kept on this device. An auto-saving document whose draft is kept does not ask. @default true */
  readonly confirmLeave?: boolean;
  /** From `useJinshuNav()`, shared with an `Outline` (`{...nav.outline()}`) that lists its headings. Without `scrollable`, give `nav.onVisibleChange` to the `<scroll>` holding the editor; either way an agent change's View hides while the change is on screen. */
  readonly nav?: JinshuNavHandle;
  /**
   * Scrolls itself: give it a bounded height (`grow basis-0 min-h-0` in a column) in place of a `<scroll>`
   * around it. It hears its own scroll, so `nav` needs no `onVisibleChange` given anywhere. @default false
   */
  readonly scrollable?: boolean;
  /** A top-level block to open at, once: where an agent's change landed (a tool result's `page`). */
  readonly openAt?: string;
  /** How media may be scrubbed (`any`, `played-only`, `none`) and the fastest rate offered. */
  readonly mediaPolicy?: MediaPolicy;
  /** Turns a block's `src` into what the page loads: a signed URL, a custom scheme. */
  readonly resolveSrc?: (src: string) => string;
  /** Custom block types, keyed by `x-scope-name`: each its renderer, or `{ renderBlock, insert, maxNodes }`, where `insert` offers it in the insert menus. They edit through their attributes. */
  readonly customBlocks?: CustomBlocks;
  /** Renderers for custom inlines, keyed by `x-scope-name`. */
  readonly customInlines?: Readonly<Record<string, InlineAtomRenderer>>;
  /** Runs with a pressed link's address and, in `details`, its block's id; the app opens it (`lx.openExternal`). Without it only links within the document go anywhere. */
  readonly onLinkClick?: (href: string, details: { readonly blockId: string }) => void;
  /** Runs with a file's address when its Open or Download is pressed, and in `details` its block's id and which; the app opens it (`lx.openFile`) or saves it. Without it a file has no such buttons. */
  readonly onFileClick?: (src: string, details: { readonly blockId: string; readonly action: JinshuFileAction }) => void;
  readonly className?: string;
  readonly 'data-testid'?: string;
};

interface EditorLiveState {
  /** Bumped when the held document changes; the document itself is held outside the cell. */
  readonly docTick: number;
  readonly revision: number;
  readonly canUndo: boolean;
  readonly canRedo: boolean;
  readonly filePolicy?: FilePolicy;
  readonly allowedLxApps?: readonly string[];
  readonly allowedSrcSchemes?: readonly string[];
  readonly hasMedia?: boolean;
  readonly takesFiles?: boolean;
  readonly format?: JinshuFormat;
  readonly autoSave?: boolean;
  readonly readOnly?: boolean;
  readonly hasSave?: boolean;
  readonly hasSaveAs?: boolean;
  readonly keepsDrafts?: boolean;
  readonly label?: string;
  /** Where saving stands, as the source sends it. */
  readonly saveState?: {
    readonly saveStatus: JinshuSaveStatus;
    /** The app's own words for a failed save. */
    readonly saveNotice?: string;
    readonly alsoFailed?: AlsoFailed;
    readonly savePlanned?: boolean;
    readonly unsaved: JinshuUnsaved;
    /** Writing them there fails. */
    readonly draftFailed?: DraftFailure;
    readonly missing?: JinshuMissingReason;
  };
  /** What the person has to answer beside suggestions, as the source orders it. */
  readonly waiting: readonly WireWaiting[];
  readonly activities?: readonly AgentActivity[];
}

/** What grows with the document or the session. Held outside the cells, as a document is: each part keeps its identity until a message changes it. */
interface HeldState {
  readonly suggestions: readonly Suggestion[];
  readonly history: readonly HistoryEntry[];
  /** Agent batches the person has not dismissed or undone yet. */
  readonly agentBatches: readonly AgentBatch[];
  /** Uploads by block id, as the source reports them, until they land or are given up. */
  readonly uploads?: Readonly<Record<string, UploadShown>>;
}
const NO_IDS: readonly string[] = [];
const NOTHING_HELD: HeldState = { suggestions: [], history: [], agentBatches: [] };

// The block the person last worked in, per editor: a toolbar insert lands there, not at the end.
const lastWorked = new WeakMap<object, string>();
// A page-held document comes back only on the page's next render; edits made before then build on this copy.
const unmountListened = new WeakSet<object>();
// The editors on the page, first mounted first. Only the one last worked in (the first, until anyone
// works in one) floats its full dock; the rest keep their status at their own foot.
const docked: { holder: object | null; editors: { readonly key: object; readonly wake: () => void }[] } = { holder: null, editors: [] };
function claimDock(key: object) {
  if (docked.holder === key || !docked.editors.some(editor => editor.key === key)) return;
  docked.holder = key;
  for (const editor of docked.editors) editor.wake();
}
// The top-level blocks the nav's scroll last showed, so scrolling re-renders only when a change's visibility flips.
const shownBlocks = new WeakMap<object, ReadonlySet<string>>();
const sourceFieldId = (scope: string, section: string) => `jinshu-${scope}-source-${section}`;
/** Of a document the page holds: what it gave last, that with every edit since, and what it was told and has not given back. */
const heldDocs = new WeakMap<object, { readonly from: JinshuDocument; readonly doc: JinshuDocument; readonly told: readonly JinshuDocument[] }>();
/** A page further behind than this is taken at its word. */
const MOST_TOLD = 50;
/** The document as edited last. A page may give an edit back late, or a copy of it; what was edited since stays. */
function editedDoc(key: object, given: JinshuDocument): JinshuDocument {
  const held = heldDocs.get(key);
  if (held?.from === given) return held.doc;
  const at = held?.told.findIndex(doc => doc === given || isSame(doc, given)) ?? -1;
  if (!held || at < 0) {
    heldDocs.delete(key);
    return soundDocument(given);
  }
  heldDocs.set(key, { from: given, doc: held.doc, told: held.told.slice(at + 1) });
  return held.doc;
}

/** What came from the clipboard: `own` are the blocks, where it was this editor that put them there, or what its HTML was read as. */
interface Pasted {
  readonly event: PasteEvent;
  /** What it stands for, when that is known. */
  readonly own?: readonly JinshuBlock[];
}

/** Whether every word pasted is in what was made of it. */
const isAllIn = ({ event, own }: Pasted, made: unknown): boolean =>
  wordsMissing(own ? saidIn(own) : event.plain ? event.text : writtenText(event.text), made).length === 0;

/** The HTML a paste is read from; none where its text is what was meant. */
const htmlOf = ({ html, text, plain }: PasteEvent): string | undefined => (plain || !html || isEditorSource(html, text) ? undefined : html);

const hasBlock = (doc: JinshuDocument | null, id: string): boolean => doc !== null && topLevelBlockId(doc, id) !== null;

/** The top-level blocks holding what `ops` name. */
function topIdsOf(doc: JinshuDocument | null, ops: readonly AnyJinshuOp[]): string[] {
  const named = new Set<string>();
  for (const op of ops) {
    const o = op as { id?: unknown; target?: { blockId?: unknown }; into?: unknown };
    for (const v of [o.id, o.target?.blockId, o.into]) if (typeof v === 'string') named.add(v);
  }
  if (!doc || named.size === 0) return [];
  return doc.blocks
    .filter(top => {
      let hit = false;
      walkBlocks([top], blk => {
        if (named.has(blk.id) || (blk.type === 'list' && blk.items.some(item => named.has(item.id)))) hit = true;
      });
      return hit;
    })
    .map(top => top.id);
}


/** The callout tone each `> [!KIND]` line start makes. */
const ALERT_TONES: Readonly<Record<string, CalloutTone>> = { note: 'info', important: 'info', tip: 'tip', warning: 'warning', caution: 'danger' };

/** A row of cells between pipes, `| a | b |`, read as a table's header. */
function pipeRow(text: string): string[] | null {
  const m = /^\|(.+)\|\s*$/.exec(text.trim());
  if (!m) return null;
  const cells = m[1].split('|').map(c => c.trim());
  return cells.length >= 1 && cells.length <= 12 ? cells : null;
}

const CJK = /[\u3040-\u30ff\u3400-\u4dbf\u4e00-\u9fff\uf900-\ufaff\uac00-\ud7af]/g;

/** How long `text` is: a CJK character counts as one, other text by runs of letters and digits. */
function countWords(text: string): number {
  const cjk = text.match(CJK)?.length ?? 0;
  const words = text.replace(CJK, ' ').match(/[\p{L}\p{N}][\p{L}\p{N}\p{M}'’_-]*/gu)?.length ?? 0;
  return cjk + words;
}

// Counted once per revision (or per document object without a channel), not on every render.
type WordMemo = { readonly stamp: unknown; readonly count: number };
function cachedWords(memo: { current: WordMemo | null }, stamp: unknown, doc: JinshuDocument): number {
  if (memo.current && memo.current.stamp === stamp) return memo.current.count;
  const count = documentWords(doc);
  memo.current = { stamp, count };
  return count;
}

/** The document's readable text, block by block; code, math and media metadata do not count. */
function documentWords(doc: JinshuDocument): number {
  let total = 0;
  const runs = (inlines: readonly Inline[] | undefined) => {
    if (inlines) total += countWords(plainText(inlines));
  };
  walkBlocks(doc.blocks, block => {
    if (block.type === 'paragraph' || block.type === 'heading') runs(block.runs);
    else if (block.type === 'list') for (const item of block.items) runs(item.runs);
    else if (block.type === 'table') for (const row of block.rows) for (const cell of row.cells) runs(cell.runs);
    else if (block.type === 'callout') runs(block.title);
    else if (block.type === 'details') runs(block.summary);
  });
  return total;
}

interface SourceState {
  /** The document the page itself started from, when no source holds it: what was typed is measured against it. */
  readonly entered?: JinshuDocument;
  readonly base: number;
  /** Names the opening of it to Logic, which holds what it started from. */
  readonly session?: string;
  /** Asked for, not here yet. */
  readonly fetching?: boolean;
  /** Sent into the document, until the source answers. */
  readonly applying?: 'stay' | 'leave';
  /** Why the text is not in the document: `lossy` waits for the person's word. */
  readonly stopped?: { readonly reason: SourceStop['reason']; readonly words: readonly string[]; readonly count: number };
}

/** Fields a new block may carry that some formats cannot hold. */
const OPTIONAL_FIELDS = ['title', 'caption', 'filename', 'size', 'width', 'height'] as const;

const SAVED_PATH = [
  { d: 'M3.5 8.5l3 3 6-7', fill: 'none', stroke: 'currentColor', strokeWidth: 1.75, strokeLinecap: 'round', strokeLinejoin: 'round' },
] as const;

/** How often typing is told to the source, after the first letter. */
const TYPING_TOLD_MS = 500;
/** A pause in typing this long ends its undo step. */
const TYPING_PAUSE_MS = 500;
/** The least height above a phone's keyboard for its bar, in pt: the page's own top bar, a line of text and the bar. */
const BAR_ROOM = 176;
/** Moves remembered; an undo further back selects nothing. */
const MOST_MOVES = 200;
/** The nodes taken from the page for what is drawn beside it: suggestions for blocks that are gone, a text being written. */
const ASIDE_ROOM = Math.floor(ROOM / 3);
/** How much of its room a page may take, before its blocks move into a list under an open field. */
const HELD_ROOM = 1.06;
/** The most nodes a formula takes that is drawn while it is edited, wherever it stands; and those it may grow by between two versions. */
const HELD_NODES = 850;
const DRAFT_NODES = 300;

const FOCUS_DIM_STYLE = { opacity: 0.4 } as const;

// No label: the person editing is named in their own language when drawn.
const PERSON: Origin = { kind: 'person', id: 'editor' };

const markdownProfileErrorCache = new WeakMap<JinshuDocument, ReturnType<typeof checkMarkdownProfile>>();
function cachedMarkdownProfileErrors(doc: JinshuDocument) {
  const hit = markdownProfileErrorCache.get(doc);
  if (hit) return hit;
  const errors = checkMarkdownProfile(doc).filter(p => p.severity === 'error');
  markdownProfileErrorCache.set(doc, errors);
  return errors;
}

const EDITOR_HEAD = Object.freeze({ id: '#head' });
const EDITOR_TAIL = Object.freeze({ id: '#tail' });
type EditorListRow = typeof EDITOR_HEAD | typeof EDITOR_TAIL | JinshuBlock;
/** A row of the editor: its block, what is around every row, and the suggestions under it. */
function shapeOfRow(row: EditorListRow, suggestions: readonly Suggestion[] | undefined, doc: JinshuDocument | null, screen: Screen, opened: ReadonlySet<string>): Shape {
  if (!('type' in row)) return ROW_END;
  const block = shapeOf(row, screen);
  let known = rowShapes.get(block);
  if (!known) rowShapes.set(block, (known = shape(ROW_FRAME, { rows: [block] })));
  return suggestions ? shape(ROW_FRAME, { rows: [block, ...suggestions.map(sug => shapeOfCard(sug, doc, screen, opened))] }) : known;
}
const rowShapes = new WeakMap<Shape, Shape>();
const ROW_FRAME = { nodes: 5, px: 6 };
/** The most nodes around a block at rest, with a gutter and without. */
const AT_REST_FRAME = { gutter: 3, plain: 1 };
const ROW_END = shape({ nodes: 8, px: 80 });

interface DocEditorIndex {
  readonly topIds: ReadonlySet<string>;
  readonly indexOf: ReadonlyMap<string, number>;
  readonly rows: readonly EditorListRow[];
}

const editorIndexCache = new WeakMap<JinshuDocument, DocEditorIndex>();
function cachedEditorIndex(doc: JinshuDocument): DocEditorIndex {
  const hit = editorIndexCache.get(doc);
  if (hit) return hit;
  const topIds = new Set<string>();
  const indexOf = new Map<string, number>();
  for (let i = 0; i < doc.blocks.length; i++) {
    const id = doc.blocks[i].id;
    topIds.add(id);
    indexOf.set(id, i);
  }
  const built: DocEditorIndex = {
    topIds,
    indexOf,
    rows: Object.freeze([EDITOR_HEAD, ...doc.blocks, EDITOR_TAIL]),
  };
  editorIndexCache.set(doc, built);
  return built;
}

/** Whether a choice's options sit inline in a selection bar on a phone's width: at most three short labels, a CJK character counted twice. */
function fitsInline(options: readonly { label: string }[]): boolean {
  if (options.length > 3) return false;
  return options.every(option => {
    let width = 0;
    for (const ch of option.label) width += ch.charCodeAt(0) > 0x2e7f ? 2 : 1;
    return width <= 10;
  });
}

/** The top-level block that holds `id`, for marks and jumps on nested changes. */
function topLevelOf(id: string, doc: JinshuDocument): string | null {
  return topLevelBlockId(doc, id);
}

/** Where a stream's preview is drawn: `start`, `end`, or before or after the top-level block that holds its place. */
function streamPlaceOf(at: Position, doc: JinshuDocument | null): string {
  const { side, id } = sideOf(at)!;
  if (id === 'doc') return side;
  const top = doc && topLevelOf(id, doc);
  return top ? `${side === 'before' && top === id ? 'before' : 'after'}:${top}` : 'end';
}

/** Blocks an unselected tap selects on a coarse pointer, instead of reaching their own controls. */
function isObjectBlock(block: JinshuBlock): boolean {
  return block.type === 'image' || block.type === 'video' || block.type === 'audio' || block.type === 'file' || block.type === 'divider' || block.type === 'table' || block.type.startsWith('x-');
}

/** The text field that is open: what the document said when it last matched, and what was sent since. */
interface OpenedField {
  readonly id: string | null;
  readonly part: FieldPart;
  readonly kind: FieldKind | null;
  /** The table row or list item, counted from 0 at its top; -1 for a field of neither. */
  readonly row: number;
  /** The document's text for the field. */
  readonly text: string;
  /** What that was written from. */
  readonly runs: readonly Inline[];
  /** Typed text already written, where the document spells it another way. */
  readonly sent: string | null;
  /** The revision `text` is from. */
  readonly base: number;
}
const NO_FIELD: OpenedField = { id: null, part: null, kind: null, row: -1, text: '', runs: [], sent: null, base: 0 };

/** What a field on the device holds, as the handlers of one drawing hear it. */
interface ShownText {
  id: string;
  part: FieldPart;
  /** Its words, without the marker that made the block. */
  text: string;
  /** The marker its field still has before the words. */
  lead: string;
  /** A marker just taken out of the text; the next input says whether the field still has it. */
  marker: string;
  /** The caret as the last key that changed the text was pressed: a key that says it again was pressed before that showed. */
  past: TextRange | null;
  /** The caret the device said last, in `text`. */
  at: TextRange | null;
  /** The draft as formatting left it since: the last put a caret at `from` in `text` to `to` in the draft. */
  formatted: { readonly text: string; readonly from: TextRange | null; readonly to: TextRange } | null;
}

/** Typed text the document did not take; `stale` when someone changed the block meanwhile. */
interface LostText extends DraftText {
  readonly key: string;
  readonly stale: boolean;
  /** Why, when it is not that the place changed. */
  readonly reasons: readonly string[];
  /** Logic has it too, so it outlives the page. */
  readonly isTold: boolean;
}
/** As many blocks as the text needs. */
const lostBlocks = ({ fieldId, text, runs }: DraftText): readonly JinshuBlock[] =>
  fieldId === 'code'
    ? textPieces(text, MAX_BLOCK_CHARS).map(code => codeBlock(code.replace(/\n$/, '')))
    : runPieces(runs.length > 0 ? runs : [{ text }], MAX_BLOCK_CHARS).map(piece => paragraph(piece));
/** What the person asked for that changed nothing, and who changed the same blocks since. */
interface Unmoved {
  readonly action: ChannelRefusedAction;
  readonly names?: readonly string[];
  readonly batchId?: string;
  readonly conflictAnswer?: { readonly id: string; readonly answer: ConflictAnswer };
  readonly changedBy?: readonly Origin[];
}
interface WriteOptions {
  readonly draft?: DraftText;
  readonly own?: SlashChoice;
  readonly files?: readonly PastedFile[];
  readonly pasted?: readonly [string, string][];
}
/** A copied block can draw immediately if the source already showed this type and version. */
function pendingCopies(ops: readonly AnyJinshuOp[], received: JinshuDocument, unreadable?: readonly string[]): string[] {
  const copies = new Map<string, string>();
  const collect = (blocks: readonly JinshuBlock[], add: (id: string, version: string) => void) => {
    walkBlocks(blocks, block => {
      if ('attributes' in block) add(block.id, block.type + ':' + block.version);
    });
    for (const top of blocks) for (const atom of holdingsOf(top).atoms) add(atom.id, 'inline:' + atom.inline + ':' + atom.version);
  };
  for (const op of ops) {
    if ((op.op === 'insert' || op.op === 'replace') && op.blocks) {
      collect(op.blocks as JinshuBlock[], (id, version) => copies.set(id, version));
    }
  }
  if (!copies.size) return [];
  const known = new Set<string>();
  const hidden = new Set(unreadable);
  collect(received.blocks, (id, version) => {
    if (!hidden.has(id)) known.add(version);
  });
  return [...copies].filter(([, version]) => !known.has(version)).map(([id]) => id);
}

interface SentBatch {
  readonly pendingCopies?: readonly string[];
  readonly opened?: OpenedField;
  readonly ops: readonly AnyJinshuOp[];
  readonly draft?: DraftText;
  /** Sent and not answered, so the page still shows it itself. */
  readonly isPending: boolean;
  /** The app's own block it makes. */
  readonly own?: SlashChoice;
}

/** The blocks beside a place between blocks. */
interface Gap {
  readonly above: string | null;
  readonly below: string | null;
}

/** Items `from` to `to` of a list. */
type ItemSpan = { readonly list: ListBlock; readonly from: number; readonly to: number };
/** `made`: the first and last of the blocks made, where there may be more than one. */
type TurnPlan = { readonly op: AnyJinshuOp; readonly made?: readonly [first: string, last: string] } | { readonly refused: 'content' | 'place' };
// By top-level block, whose identity changes with any edit inside it.
const turnPlans = new WeakMap<JinshuBlock, Map<string, TurnPlan>>();

const QUOTED: ReadonlySet<JinshuBlock['type']> = new Set(['paragraph', 'list', 'math', 'code']);

const suggestionsId = (scope: string, blockId: string, isAbove: boolean) => `jinshu-${scope}-${isAbove ? 'sa' : 's'}-${blockId}`;

/** Where the card of a suggestion is drawn: by which top-level block, and on which side of it, as `streamPlaceOf` has it while it is written. */
interface SuggestionPlace {
  readonly id: string;
  readonly isAbove: boolean;
}

function suggestionPlace(sug: Suggestion, doc: JinshuDocument): SuggestionPlace | null {
  const candidates: string[] = [];
  for (const op of opsOf(sug)) {
    if ('id' in op && typeof op.id === 'string') candidates.push(op.id);
    else if (op.op === 'text') candidates.push(op.target.blockId);
    else if (op.op === 'insert') {
      const { side, id } = sideOf(op.at)!;
      if (id === 'doc') {
        if (doc.blocks.length > 0) return { id: doc.blocks[side === 'end' ? doc.blocks.length - 1 : 0].id, isAbove: side === 'start' };
      } else if (side === 'before' && cachedEditorIndex(doc).topIds.has(id)) return { id, isAbove: true };
      candidates.push(id);
    }
  }
  for (const id of candidates) {
    const top = topLevelOf(id, doc);
    if (top) return { id: top, isAbove: false };
  }
  return null;
}

function inDocumentOrder(doc: JinshuDocument, ids: Iterable<string>): string[] {
  const { indexOf } = cachedEditorIndex(doc);
  return [...ids].sort((a, b) => indexOf.get(a)! - indexOf.get(b)!);
}

function groupSuggestions(doc: JinshuDocument | null, suggestions: readonly Suggestion[]) {
  const sugByBlock = new Map<string, Suggestion[]>();
  const sugAbove = new Map<string, Suggestion[]>();
  const sugBelow = new Map<string, Suggestion[]>();
  const unanchoredSugs: Suggestion[] = [];
  if (doc) for (const sug of suggestions) {
    const place = suggestionPlace(sug, doc);
    if (!place) unanchoredSugs.push(sug);
    else for (const by of [sugByBlock, place.isAbove ? sugAbove : sugBelow]) {
      const group = by.get(place.id);
      if (group) group.push(sug);
      else by.set(place.id, [sug]);
    }
  }
  const ordered = doc ? inDocumentOrder(doc, sugByBlock.keys()).flatMap(id =>
    [sugAbove, sugBelow].flatMap(by => (by.get(id) ?? []).map(suggestion => ({ kind: 'suggestion' as const, suggestion, place: { id, isAbove: by === sugAbove } }))),
  ) : [];
  return { doc, suggestions, sugByBlock, sugAbove, sugBelow, unanchoredSugs, ordered };
}

function AskHead({ count, index, canAnswerAll, stepAsk, rejectAll, acceptAll }: {
  readonly count: number;
  readonly index: number;
  readonly canAnswerAll: boolean;
  stepAsk(step: number): void;
  rejectAll(): void;
  acceptAll(): void;
}) {
  return (
    <view className={e.asks.head}>
      {count > 1 && (
        <view className={e.asks.nav}>
          <text className={e.asks.count}>{jinshuText('@jinshu.editor.queue.count', { index: index + 1, count: count })}</text>
          <Tooltip content={jinshuText('@jinshu.editor.queue.previous')} placement="bottom"><IconButton label={jinshuText('@jinshu.editor.queue.previous')} icon="chevron-up" size="sm" onClick={() => stepAsk(-1)} /></Tooltip>
          <Tooltip content={jinshuText('@jinshu.editor.queue.next')} placement="bottom"><IconButton label={jinshuText('@jinshu.editor.queue.next')} icon="chevron-down" size="sm" onClick={() => stepAsk(1)} /></Tooltip>
        </view>
      )}
      {canAnswerAll && (
        <view className={e.queue.actions}>
          <Button label={jinshuText('@jinshu.editor.review.rejectAll')} size="sm" variant="ghost" onClick={rejectAll} />
          <Button label={jinshuText('@jinshu.editor.review.acceptAll')} size="sm" variant="tonal" onClick={acceptAll} />
        </view>
      )}
    </view>
  );
}

function blockPlainText(block: JinshuBlock | undefined): string {
  if (!block) return '';
  if (block.type === 'paragraph' || block.type === 'heading') return plainText(block.runs);
  if (block.type === 'code') return block.code;
  if (block.type === 'math') return block.latex;
  return '';
}

const RELOADED_SHOWN_MS = 3000;

/**
 * Publication-grade block editor & AI co-authoring workspace:
 * - Bottom formatting & insert pill with word count and save status at the end; zero layout jump from reading.
 * - Floating `<Popover>` / `<Menu>` for block handles (`+` / `⋮`), Link insertion, Formula live preview, History, and `+ Add` Table Grid Picker.
 * - Direct in-place editing with auto-growing `<textarea maxRows>`, table edge bars with a danger preview, and in-place AI suggestion diff review.
 */
export function JinshuEditor({ focusMode = false, ...props }: JinshuEditorProps) {
  // Keyed by the document, so another document starts with fresh editor state.
  return <DocumentEditor key={props.docKey} {...props} focusMode={focusMode} />;
}

function DocumentEditor({ focusMode = false, ...given }: JinshuEditorProps) {
  // Held while unchanged: a handler that reads either keeps its identity as the person types.
  const propsMemo = useRef<Omit<JinshuEditorProps, 'focusMode'> | null>(null);
  const props = shallowMemoObject(propsMemo, given);
  const envMemo = useRef<ReturnType<typeof useEnv> | null>(null);
  const env = shallowMemoObject(envMemo, useEnv());
  const ownScope = useId();
  // Driven by a nav, the editor takes its scope so the nav's `scrollTo` finds the blocks.
  const nav = props.nav && insideNav(props.nav);
  const scope = nav ? nav.scope : ownScope;
  const activeChannel = useJinshuChannel(props);
  const { docKey } = props;
  const registry = pageRegistry(props);
  const wordMemo = useRef<WordMemo | null>(null);

  const live = useLocal<any>({
    docTick: 0,
    revision: 1,
    canUndo: false,
    canRedo: false,
    waiting: [],
    activities: [],
  } as EditorLiveState);
  const heldRef = useRef<HeldState>(NOTHING_HELD);
  const heldTick = useLocal(0);
  const hold = (patch: Partial<HeldState>) => {
    heldRef.current = { ...heldRef.current, ...patch };
    heldTick.set(heldTick.value + 1);
  };

  const editingTitle = useLocal<boolean>(false);
  const titleDraft = useLocal<string>('');
  // Bindings already contain the new input when a pause closes the preceding step.
  const typedTitle = useRef('');
  const composing = useLocal(false);
  const showTitle = (text: string) => {
    typedTitle.current = text;
    if (titleDraft.value !== text) titleDraft.set(text);
  };
  // What the open title was typed over, and at which revision.
  const titleFrom = useRef({ text: '', base: 0 });
  // The one open text field: the block it belongs to and which of its texts it holds.
  const activeId = useLocal<string | null>(null);
  const activePart = useLocal<string | null>(null);
  const draftText = useLocal<string>('');
  // The empty line opened below the last block: in no document until something is written in it.
  const tailLine = useLocal<string | null>(null);
  const tailed = useRef<{ readonly from: JinshuDocument; readonly id: string; readonly doc: JinshuDocument } | null>(null);
  const opened = useRef<OpenedField>(NO_FIELD);
  // An open code block or alt text holds its own fields; this says one was typed in.
  const openEditorTyped = useLocal(false);
  const heldSaves = useRef(new Map<string, HeldField>());
  const toggles = useRef(new Map<string, { readonly isOpen: () => boolean; readonly set: (open: boolean) => void }>());
  // A list, quote, callout or toggle just made: left with nothing in it, it goes again.
  const justMade = useRef<string | null>(null);
  // The line `---` left the caret in, until something is done there: the Enter many type after it is part of making it.
  const afterRule = useRef<string | null>(null);
  // Typed texts no document took, oldest first, each in a notice that hands it back.
  const lost = useLocal<readonly LostText[]>([]);
  // An agent's writing that ended before it was done, and the suggestion that keeps what there was of it.
  const brokeOff = useLocal<{ readonly origin: Origin; readonly suggestionId?: string } | null>(null);
  // The document is held here, not in `live`: a cell copies what it is set to, which would give every block a
  // new identity and miss the per-block checks and memoised blocks. `received` is Logic's copy, which deltas patch.
  const docHold = useRef<{ doc: JinshuDocument | null; received: { readonly doc: JinshuDocument; readonly revision: number } | null; unreadable?: readonly string[] }>({ doc: null, received: null });
  // Batches sent, by id, until the source answers: the page shows them over the document it last received.
  const sentBatches = useRef(new Map<string, SentBatch>());
  /** `doc` with the empty line below its last block, while that is the open field. */
  const withTail = (doc: JinshuDocument | null): JinshuDocument | null => {
    const id = tailLine.value;
    if (!doc || id === null || activeId.value !== id || placeOf(doc, id)) return doc;
    if (tailed.current?.from !== doc || tailed.current.id !== id) tailed.current = { from: doc, id, doc: keepSound(doc, { ...doc, blocks: [...doc.blocks, paragraph('', { id })] }) };
    return tailed.current.doc;
  };
  /** `ops` for a document without that line: they put it in first when they write in it. */
  const withTailOps = (ops: readonly AnyJinshuOp[]): readonly AnyJinshuOp[] => {
    const id = tailLine.value;
    return id !== null && JSON.stringify(ops).includes(id) ? [{ op: 'insert', at: { end: 'doc' }, blocks: [paragraph('', { id })] }, ...ops] : ops;
  };
  const revisionNow = () => (live.value as EditorLiveState).revision;
  const formatNow = (): JinshuFormat => props.format ?? (live.value as EditorLiveState).format ?? 'json';
  const showDoc = (doc: JinshuDocument, patch: Partial<EditorLiveState> = {}) => {
    docHold.current.doc = doc;
    nav?.showDoc(doc);
    const cur = live.value as EditorLiveState;
    live.set({ ...cur, ...patch, docTick: cur.docTick + 1 });
  };
  const columnMoves = useRef<ColumnMoves[]>([]);
  const incomingTextOps = useRef<TextOp[]>([]);
  const pendingField = useRef<OpenedField | undefined>(undefined);
  const receive = (doc: JinshuDocument, revision: number, unreadable = docHold.current.unreadable, columns?: ColumnMoves, textOps?: readonly TextOp[]) => {
    if (columns !== undefined) columnMoves.current.push(columns);
    if (textOps && opened.current.id) incomingTextOps.current.push(...textOps);
    checkSourceBlocks(props.customBlocks, doc, unreadable);
    docHold.current.received = { doc, revision };
    docHold.current.unreadable = sameIds(docHold.current.unreadable, unreadable);
  };
  /**
   * Shows the document last received with this page's own unanswered edits over it. A change from
   * elsewhere waits for those answers, so an edit never shows twice and typing never jumps back.
   */
  const settleDoc = (patch: Partial<EditorLiveState> = {}, isAnswer = false) => {
    const got = docHold.current.received;
    const waiting = [...sentBatches.current.values()].filter(batch => batch.isPending);
    if (!got || (waiting.length > 0 && (!isAnswer || columnMoves.current.length > 0))) {
      if (Object.keys(patch).length > 0) live.set({ ...(live.value as EditorLiveState), ...patch });
      return;
    }
    let doc = got.doc;
    for (const { ops } of waiting) {
      const res = applyOps(doc, ops, { format: patch.format ?? formatNow() });
      if (!res.problems.some(p => p.severity === 'error')) doc = res.doc;
    }
    const step = stepping.current;
    if (step?.isHere) stepping.current = null;
    followTitle(doc, got.revision);
    const before = currentDoc();
    showDoc(doc, { ...patch, revision: got.revision });
    followField(step?.isHere ? step.from : null, columnMoves.current.splice(0), before);
    followHeld();
    // Its menu went with the block and says no more that it closed.
    if (openGutterId.value !== null && !placeNow(openGutterId.value)) openGutterId.set(null);
    settleRefused();
  };
  /** The document an undo or redo makes may be in what arrives from here on. */
  const stepArrives = () => {
    const step = stepping.current;
    if (step?.behind === 0) stepping.current = { ...step, isHere: true };
  };
  const isTitleTyped = () => editingTitle.value && typedTitle.current !== titleFrom.current.text;
  const followTitle = (next: JinshuDocument, base = revisionNow(), finishing = false) => {
    if (!editingTitle.value || (composing.value && !finishing)) return;
    const text = next.title ?? '';
    const was = titleFrom.current.text;
    if (text !== was) {
      const ours = typedTitle.current;
      const merged = mergeDraft(was, text, { blockId: 'doc', fieldId: 'title', text: ours, runs: [{ text: ours }] }, finishing);
      if (merged === null) return;
      showTitle(merged);
    }
    titleFrom.current = { text, base };
  };
  /** The source answered batch `batchId`; returns what was sent in it. */
  const answered = (batchId: string): SentBatch | undefined => {
    const batch = sentBatches.current.get(batchId);
    sentBatches.current.delete(batchId);
    const step = stepping.current;
    if (step && step.behind > 0) stepping.current = { ...step, behind: step.behind - 1 };
    return batch;
  };
  // Not the drawn text: what is drawn runs ahead of an input, and no longer changes once the page closed.
  const textNow = (): string => typedText.current;
  /** What the open field says, without a command being typed after a slash. */
  const typedWords = (): string => {
    const at = slash.value?.at ?? null;
    return at === null ? textNow() : textNow().slice(0, at) + textNow().slice(at + 1 + slash.value!.query.length);
  };
  /** The edits that made it so. */
  const typedEdits = (): TypedOver => {
    const { at = null, query = '' } = slash.value ?? {};
    const { edits, ...over } = typedOver.current;
    return at === null ? typedOver.current : { ...over, edits: withEdit(edits, { start: at, end: at + 1 + query.length, text: '' }) };
  };
  /** How the open field's text became `text`: all of it, all but the command after a slash, or what follows a marker at its start. */
  const editsTo = (text: string): TypedOver => {
    const all = textNow();
    if (text === all || !all.endsWith(text)) return text === all ? typedOver.current : typedEdits();
    return { ...typedOver.current, edits: withEdit(typedOver.current.edits, { start: 0, end: all.length - text.length, text: '' }) };
  };
  /** What `text`, typed in the open field, is read with. */
  const typedOptions = (field: Pick<Field, 'runs'> | null, text = textNow()) => shorthandOptions(field, formatNow(), editsTo(text), text);
  /** What it says. */
  const typedRuns = (field: Field, text = textNow()) => fieldRuns(field, text, formatNow(), editsTo(text));
  /** The document has what the open field says, `text`, but for the command after a slash. */
  const settleTyped = (text: string) => {
    const at = slash.value?.at ?? null;
    if (typedOver.current.composingFrom !== undefined) return;
    const held = heldIn(typedEdits(), text);
    typedOver.current = { text, ...(held ? { held } : {}), edits: at === null ? [] : [{ from: at, to: at, text: textNow().slice(at, at + 1 + slash.value!.query.length) }] };
  };
  const isTyped = () => {
    const words = typedWords();
    return words !== opened.current.text && words !== opened.current.sent;
  };
  /** Everything typed and not yet in the document, when it can no longer go in: it closes and is handed back. */
  const handBackTyped = () => {
    const asTyped = (blockId: string, fieldId: FieldPart, text: string): DraftText => ({ blockId, fieldId, text, runs: opened.current.kind === 'math' ? [] : shorthandToInlines(text, typedOptions(opened.current, text)) });
    const { id, part } = opened.current;
    if (id !== null && activeId.value === id && isTyped()) loseText(asTyped(id, part, typedWords()), false);
    for (const held of heldSaves.current.values()) for (const draft of held.drafts()) loseText(draft, false);
    if (source.value !== null && sourceTyped.value) loseText({ blockId: 'doc', fieldId: null, text: sectionsText(sourceText.value), runs: [] }, false);
    if (isTitleTyped()) loseText({ blockId: 'doc', fieldId: null, text: typedTitle.current, runs: [] }, false);
    heldSaves.current.clear();
    openEditorTyped.set(false);
    source.set(null);
    editingTitle.set(false);
    forgetField();
  };
  /** Keeps the open field with the document: untouched it follows a change to its text; its block gone, it closes and hands back what was typed. After an undo or redo of `stepped` the caret goes to what it changed. */
  const followField = (stepped: JinshuDocument | null = null, moves: readonly ColumnMoves[] = [], before?: JinshuDocument | null, leaving = false) => {
    const held = opened.current;
    const pending = pendingField.current;
    pendingField.current = undefined;
    if (held.id === null || activeId.value !== held.id) {
      incomingTextOps.current.length = 0;
      if (stepped) landStep(stepped, activeId.value !== null || editingTitle.value);
      return;
    }
    const format = formatNow();
    const now = currentDoc();
    let part = held.part;
    if (held.kind === 'cell' && part !== null && moves.length) {
      const cut = part.lastIndexOf(':');
      let column = Number(part.slice(cut + 1));
      for (const move of moves) {
        const indices = move?.find(([id]) => id === held.id)?.[1];
        if (move === null || indices?.[column] === -1) {
          column = -1;
          break;
        }
        column = indices?.[column] ?? column;
      }
      part = cellPart(part.slice(0, cut), column);
    }
    let field = fieldIn(now, held.id, part);
    if (!field && held.kind === 'item' && now && part) {
      const item = itemPlaceOf(now, part);
      if (item) field = fieldOf(rootList(now, item.list), part);
    }
    if (!field && held.row >= 0 && now) {
      const block = placeOf(now, held.id)?.block;
      // Only an untouched caret may keep its position when a table is read with entirely new row ids.
      if (block?.type === 'table' && held.kind === 'cell' && before && !isTyped() && held.sent === null) {
        const old = placeOf(before, held.id)?.block;
        if (old?.type === 'table') {
          const rows = new Set(old.rows.map(row => row.id));
          if (block.rows.every(row => !rows.has(row.id))) field = fieldAtRow(block, held.row, part);
        }
      }
    }
    // An unanswered edit may already be in the snapshot. Otherwise its words still belong to the page.
    if (pending && pending.id === held.id && pending.part === held.part && (!field || fieldText(field, format) !== held.text)) {
      opened.current = pending;
      typedOver.current = { text: pending.text, edits: withEdit([], changedSpan(pending.text, typedWords())) };
    }
    if (field && (field.part !== held.part || field.blockId !== held.id)) {
      activeId.set(field.blockId);
      activePart.set(field.part);
      opened.current = { ...opened.current, id: field.blockId, part: field.part };
    }
    if (!field) {
      if (isTyped()) {
        const text = typedWords();
        loseText({ blockId: held.id, fieldId: held.part, text, runs: held.kind === 'math' ? [] : shorthandToInlines(text, typedOptions(held, text)) }, held.kind === 'cell');
      }
      forgetField();
      if (stepped) landStep(stepped, true);
      return;
    }
    if (composing.value && !leaving && !linkPanel.value && !mathOpen.value) return;
    const incoming = incomingTextOps.current.splice(0);
    const text = fieldText(field, format);
    if (text === opened.current.text) {
      opened.current = { ...opened.current, kind: field.kind, row: rowOf(field), runs: field.runs, base: revisionNow() };
      if (stepped && !isTyped() && !slash.value) landStep(stepped, true);
      return;
    }
    const ours = typedWords();
    const typed = isTyped();
    if (!typed && slash.value) return;
    const merged = typed ? mergeDraft(opened.current.text, text, { blockId: held.id, fieldId: held.part, text: ours, runs: held.kind === 'math' ? [] : shorthandToInlines(ours, typedOptions(held, ours)) }, leaving) : text;
    if (merged === null) return;
    const target = fieldTarget(field);
    const spans = textSpans(incoming.filter(op => isSame(op.target, target)), held.runs, held.text, ours, merged,
      typed ? typedEdits().edits : [], field.kind === 'heading', runs => shorthandOptions({ runs }, format));
    const range = movedRange(ours, merged, caretRange(), spans);
    takeText(field);
    if (merged !== text) {
      typedText.current = merged;
      draftText.set(merged);
      typedOver.current = { ...typedOver.current, edits: withEdit([], changedSpan(text, merged)) };
    }
    if (stepped && !typed) {
      const span = changedSpan(ours, merged);
      setCaret({ start: span.start + span.text.length, end: span.start + span.text.length });
    } else setCaret(range);
    if (linkPanel.value) followLink(ours, merged, spans);
    if (mathOpen.value && mathRange.current) mathRange.current = movedRange(ours, merged, mathRange.current, spans);
    if (typed || openForm.current) tellTyped();
  };
  /** Shows what `field` says in the document in the open field. */
  const takeText = (field: Field) => {
    if (composing.value) composing.set(false);
    const over = untyped(field, formatNow());
    const { text } = over;
    opened.current = { id: field.blockId, part: field.part, kind: field.kind, row: rowOf(field), text, runs: field.runs, sent: null, base: revisionNow() };
    typedText.current = text;
    typedOver.current = over;
    if (draftText.value !== text) draftText.set(text);
  };
  const forgetField = () => {
    if (openForm.current) typeForm(null, true);
    if (linkPanel.value) linkPanel.set(null);
    if (mathOpen.value) mathOpen.set(false);
    mathRange.current = null;
    if (composing.value) composing.set(false);
    opened.current = NO_FIELD;
    activeId.set(null);
    activePart.set(null);
    slash.set(null);
    if (isTypedTold.current) noteTyping();
    settleRefused();
  };
  const inDocument = ({ blockId, fieldId, text }: DraftText): boolean => {
    const doc = docHold.current.received?.doc;
    if (!doc) return false;
    if (blockId === 'doc' && fieldId === 'title') return doc.title === text;
    const field = fieldIn(doc, blockId, fieldId);
    if (field) return fieldText(field, formatNow()) === text;
    const block = placeOf(doc, blockId)?.block;
    return !!block && fieldId !== null && (block as unknown as Record<string, unknown>)[fieldId] === text;
  };
  const stillOpen = ({ blockId, fieldId, text }: DraftText): boolean => {
    const open = openDraft();
    if (open?.blockId === blockId && open.fieldId === fieldId) return open.text === text;
    return heldSaves.current.get(blockId)?.drafts().some(draft => draft.fieldId === fieldId && draft.text === text) ?? false;
  };
  /** Hands back what was typed; false when there were no words in it. */
  const loseText = (draft: DraftText, stale: boolean, reasons: readonly string[] = [], batchId?: string): boolean => {
    if (draft.text.trim() === '') return false;
    const text = { ...draft, key: batchId ?? newBlockId('l'), stale, reasons };
    lost.set([...lost.value, { ...text, isTold: tellLost(text) }]);
    return true;
  };
  /** What a field says once both changes are in. Null: they are to the same words, and the person's stay until `leaving` hands them back. */
  const mergeDraft = (was: string, now: string, draft: DraftText, leaving: boolean): string | null => {
    const merged = mergedText(was, now, draft.text);
    if (merged !== null || !leaving) return merged;
    if (!loseText(draft, true)) {
      const doc = currentDoc();
      refused.set({ stale: true, words: [], blocks: draft.blockId === 'doc' ? [] : [doc ? topLevelOf(draft.blockId, doc) ?? draft.blockId : draft.blockId] });
    }
    return now;
  };
  /** Refused batches whose words are still in their field; Logic keeps them until it hears of the field again. */
  const refusedHere = useRef<{ id: string; draft: DraftText; words: readonly string[] }[]>([]);
  const settleRefused = () => {
    if (!refusedHere.current.length) return;
    refusedHere.current = refusedHere.current.filter(({ id, draft, words }) => {
      if (inDocument(draft)) sendMsg({ t: 'lost', id });
      else if (stillOpen(draft)) return true;
      else loseText(draft, false, words, id);
      return false;
    });
  };
  /** Logic keeps the words the page has in a notice, should the page close. */
  const tellLost = (text: Omit<LostText, 'isTold'>): boolean =>
    Boolean(activeChannel) && sendMsg({ t: 'lost', id: text.key, text: { typed: text.text, blocks: lostBlocks(text), ...(text.blockId !== 'doc' ? { after: text.blockId } : {}) } });
  // The document an undo or redo was asked for on, and how many edits sent before it are still to be answered.
  const stepping = useRef<{ readonly from: JinshuDocument; readonly behind: number; readonly isHere: boolean } | null>(null);
  // The field's text as its last input left it: a bound field holds the new text by the time its input arrives.
  const typedText = useRef('');
  /** What the field of the last drawing holds on the device. */
  const shownText = useRef<ShownText | null>(null);
  /** Where the caret stood as a word ended in the field `shown`, and where others' words put in at that moment moved it. */
  const wordEnd = useRef<{ readonly shown: ShownText | null; readonly from: TextRange; readonly to: TextRange } | null>(null);
  /** An input made another block of the open one. */
  const isReopened = useRef(false);
  // What the field and the document last agreed on, and where it was edited since.
  const typedOver = useRef<TypedOver>({ text: '', edits: [] });
  // Where the caret or selection is in the open field; read when a format applies, so moving it renders nothing.
  const selection = useRef<(TextRange & { readonly line?: number; readonly lineCount?: number }) | null>(null);

  // What a mark toggled between words writes, to type over.
  const markPlaceholder = jinshuText('@jinshu.editor.seed.text');
  // The open field's editor: the caret and page edits go through it.
  const draftEditor = useEditor();
  const codeEditor = useEditor();
  /** The field of the open code that had the focus last: its words, its language or its file name. */
  const codeFocus = useRef<Editor | null>(null);
  // Where a table goes while its size is asked for, on touch.
  const tableOpen = useLocal<{ readonly after?: string | null } | null>(null);
  // Whether text is selected, and the marks around the caret: written only when they change.
  const caretMarks = useLocal('');
  const fieldId = useId();
  const slashOptionId = (itemId: string) => `${fieldId}-slash-${itemId}`;
  /** Steps the slash menu's choice, keeping it in view when the menu scrolls. */
  const moveSlash = (step: 1 | -1) => {
    const items = matchSlash(slash.value?.query ?? '');
    const from = Math.min(slashIndex.value, items.length - 1);
    const next = from < 0 ? (step > 0 ? 0 : items.length - 1) : (from + step + items.length) % items.length;
    slashIndex.set(next);
    reveal(slashOptionId(items[next].item.id));
  };
  // The open link panel: what it opened on, and which button it opens from, the bottom bar's or the one beside the selection.
  const linkPanel = useLocal<LinkAt | null>(null);
  const mathOpen = useLocal(false);
  const linkText = useElement();
  const linkAddress = useElement();
  const hoveredId = useLocal<string | null>(null);
  const openedAt = useLocal('');
  const selectedNonTextId = useLocal<string | null>(null);
  // The child a selected columns block was stepped up from: its path keeps the way back down.
  const cameFrom = useLocal<{ readonly parent: string; readonly child: string } | null>(null);
  /** A block just made from the toolbar, scrolled to once it is laid out. */
  const revealing = useLocal<string | null>(null);
  // The slash menu on the open field: where the slash is in its text (none when a key opened it), and the words after it.
  const slash = useLocal<{ readonly at: number | null; readonly query: string } | null>(null);
  const slashIndex = useLocal<number>(0);
  const showFind = useLocal<boolean>(false);
  const showReplace = useLocal<boolean>(false);
  const findField = useEditor();
  const titleButton = useElement();
  const findButton = useElement();
  const root = useElement();
  const findQuery = useLocal<string>('');
  /** How many matches Replace all replaced and could not, until the search or the document moves on. */
  const replaced = useLocal<{ readonly count: number; readonly skipped?: number } | null>(null);
  const replaceQuery = useLocal<string>('');
  const matchCase = useLocal<boolean>(false);
  const findRegex = useLocal<boolean>(false);
  // Which match is current, in reading order; held past the end, it reads as the last.
  const findAt = useLocal<number>(0);
  /** Where the person stepped to in what the strip has to say, and what there was then. */
  const turned = useLocal<{ readonly at: unknown; readonly index: number; readonly known: readonly unknown[] } | null>(null);
  const changeCursor = useLocal({ batch: '', at: 0 });
  const shownEpoch = useLocal(0);
  const previewId = useLocal<string | null>(null);
  // The selected image whose alt text is open in place, and the media whose text dialog is open.
  const altOpen = useLocal<string | null>(null);
  const textDialogFor = useLocal<string | null>(null);
  // Bumped to hand focus back to the selected block, its key target mounting afresh.
  const keysEpoch = useLocal(0);
  // Read, never drawn: that a replacement landed. The count makes a repeat a new announcement.
  const mediaNotice = useLocal({ text: '', count: 0 });
  // Replacements asked for, by block: the file each had, to tell once the new one lands.
  const replacing = useRef(new Map<string, { readonly src: string; readonly chapters: number }>());
  // Each media block's player, filled as they render: Space plays and pauses the selected one.
  const players = useRef(new Map<string, Video>());
  // Typewriter scrolling: a box as tall as the visible scroll, centered on the caret's line, revealed at the scroll's start.
  const caretLineBox = useLocal<{ top: number; height: number }>({ top: 0, height: 0 });
  const caretLineAt = useRef('');
  const fieldHeight = useRef(0);
  // Source mode: the whole document as one Markdown text, parsed back on leaving.
  // `useLocal` cannot type a document (open records), so the state is held as `any` and read through SourceState.
  const source = useLocal<any>(null) as { value: SourceState | null; set(next: SourceState | null): void };
  // A text too long for one field: shown, but opened only in parts.
  const tooLong = useLocal<{ readonly id: string; readonly canSplit: boolean } | null>(null);
  // The text being typed is over what its block holds.
  const isOverfull = useLocal(false);
  // Blocks selected together, and the hidden field that keeps the keys meanwhile.
  const picked = useLocal<PickEnds | null>(null);
  // Where the keys are once blocks were deleted: at the gap, with nothing selected.
  const resting = useLocal<Gap | null>(null);
  // What is beside the selected blocks, should they go.
  const gap = useRef<Gap>({ above: null, below: null });
  const copyFailed = useLocal(false);
  const pickKeysField = useEditor();
  const streamed = useRef<StreamSoFar | null>(null);
  const streamTick = useLocal(0);
  const streamPlace = useLocal<string | null>(null);
  // Apart from the rest, so a key in it draws the source field alone.
  const sourceText = useLocal<readonly TextSection[]>([]);
  const sourceComposing = useRef(false);
  const sourceTyped = useLocal(false);
  // Where the caret is in the source, once put there by the person or for them, and the field of the section it opens in.
  const sourceCaret = useRef<SourceCaret | null>(null);
  const sourceStart = useLocal<string | null>(null);
  const sourceAim = useLocal<RowAim | null>(null);
  const sourceEditor = useEditor();
  const sourceEditors = useRef(new Map<string, Editor>());
  const sourceLanding = useTimer();
  // An undo or redo writes the field, not the person.
  const isSourceShown = useRef(false);
  const isSourceFocused = useRef(false);
  const sourceSteps = useRef<SourceSteps>(NO_SOURCE_STEPS);
  // Which of undo and redo the text has a step for; written only when it changes.
  const sourceCan = useLocal('');
  // Runs while no pause came in the typing.
  const sourceRun = useTimer();
  const wantsSource = useRef(false);
  const isSourcePasted = useRef(false);
  // The undo or redo of the document asked for from the source.
  const sourceAsked = useRef<'undo' | 'redo' | null>(null);
  // The text the document has, and the text it was last asked to take.
  const sourceClean = useRef<readonly TextSection[]>([]);
  const sourceGiven = useRef<readonly TextSection[]>([]);
  // What the text did to a document the page holds, as Logic keeps it for its own.
  const sourceApplied = useRef<readonly { readonly text: string; readonly entered: JinshuDocument }[]>([]);
  const codeCaret = useRef<CodeCaret>({ start: 0, end: 0 });
  // Without `scrollable`: the blocks are in a list, since a page cannot hold them all.
  const isInRows = useRef(false);
  // Where the caret was as the open field moved into that list.
  const movedCaret = useRef<{ readonly text: TextRange | null; readonly code: CodeCaret } | null>(null);
  // A block edit the source refused: the page is back to Logic's copy, and says why.
  // It stays until dismissed or until an edit to one of its blocks lands.
  const refused = useLocal<{ readonly stale: boolean; readonly words: readonly string[]; readonly blocks: readonly string[] } | null>(null);
  // Said beside what was pressed, until something changes or it is dismissed.
  const unmoved = useLocal<Unmoved | null>(null);
  // Own steps Undo goes past, as they cannot be undone or the person left them; and whether Redo waits for another undo.
  const passed = useLocal<readonly string[]>([]);
  const isRedoPassed = useLocal(false);
  // A key asked for a kind of block that would lose content.
  const isUnturned = useLocal(false);
  // Whether a cut left its blocks, for they were changed meanwhile.
  const isUncut = useLocal(false);
  // More blocks were pasted than fit, so the last of them went in as text.
  const isMerged = useLocal(false);
  // The comparison of a save conflict. Held outside its cell, which would copy both documents.
  // Where a jump goes when its place is not built yet.
  const aim = useLocal<RowAim | null>(null);
  const landing = useTimer();
  const comparing = useLocal<'closed' | 'waiting' | 'ready'>('closed');
  /** What the comparison is with: the stored version, or the Markdown text as typed. */
  const comparedWith = useLocal<'stored' | 'source'>('stored');
  const comparison = useRef<DocumentDiff | null>(null);
  // Undo of a document the page holds itself.
  const pageHistory = useRef<PageHistory>(NO_HISTORY);
  const isStepping = useRef(false);
  // Whether there was nothing in the document as it opened, and no caret put there yet.
  const opensEmpty = useRef<boolean | null>(null);
  // The blocks and items moved here, by step.
  const moves = useRef<readonly (readonly string[])[]>([]);
  /** Logic holds typed text that is not in the document. */
  const isTypedTold = useRef(false);
  /** Whether something was typed since the source was told. */
  const isTypedSince = useRef(false);
  const typingTimer = useTimer();
  // The field typed in without a pause, and the step its words went into so far.
  const typingRun = useRef<{ readonly field: string; composing: boolean; step?: string } | null>(null);
  const typingPause = useTimer();
  // The text a paste leaves in the open field when the field itself puts it in.
  const pasteStep = useRef<{ step?: string; after?: string } | null>(null);
  const pendingPaste = useRef<{ text: string; selection: TextRange } | null>(null);
  const openForm = useRef<TypedForm | null>(null);
  const sourceTimer = useTimer();
  /** The sections as Logic has them; null when it has none of them. */
  const sourceSent = useRef<ReadonlyMap<string, TextSection> | null>(null);
  /** Source text typed since Logic last had it, or was last asked to put it into the document. */
  const isSourceNewer = useRef(false);
  /** How many times Logic was asked to put the source in: only the last answer says how that went. */
  const sourceApplies = useRef(0);
  /** Whether this page typed in the source, or put it in: what an earlier run left is not its to put in as it goes. */
  const isSourceTouched = useRef(false);
  // "Leave" pressed, but what was typed could not go to where drafts are kept: the dialog then says it will be lost.
  const cannotKeep = useLocal(false);
  // The stored file changed elsewhere and replaced a clean draft: said briefly, then gone.
  const reloaded = useLocal(false);
  const reloadedFor = useTimer();

  // The block whose handles have a menu or the insert panel open.
  const openGutterId = useLocal<string | null>(null);
  // The last drag-reorder's place, said by a status line: the engine moves the block but says nothing.
  const movedTo = useLocal({ place: 0, count: 0 });

  // Before the channel, so it aborts first as the editor unmounts: an auto-saving editor's open field
  // goes into the document while the channel can still take it, and the source saves it as the editor leaves.
  const unmounted = useAbortSignal();
  const onUnmount = useRef<(() => void) | null>(null);
  const dockTick = useLocal(0);
  const dockKey = useRef(null);
  const isDocked = useRef(false);
  const leaveDock = () => {
    if (!isDocked.current) return;
    isDocked.current = false;
    docked.editors = docked.editors.filter(editor => editor.key !== dockKey);
    if (docked.holder !== dockKey) return;
    docked.holder = docked.editors[0]?.key ?? null;
    for (const editor of docked.editors) editor.wake();
  };
  if (!unmountListened.has(unmounted)) {
    unmountListened.add(unmounted);
    unmounted.addEventListener('abort', () => {
      onUnmount.current?.();
      leaveDock();
    }, { once: true });
  }

  const isOffline = useLocal(false);
  const reopening = useRef(false);
  function hear(msg: ChannelServerMessage) {
    const cur = live.value as EditorLiveState;
    // A newer delta can arrive before the snapshot that connects the two revisions.
    if (reopening.current && (msg.t === 'delta' || (msg.t === 'snapshot' && !msg.opens && msg.since === undefined))) return;
    if (msg.t === 'copied') keepPieces(msg.id, msg.pieces);
    else if (msg.t === 'offline') isOffline.set(true);
    else if (msg.t === 'snapshot') {
      isOffline.set(false);
      if (msg.opens && source.value) reopenSource();
      // What was sent before is still answered in turn, unless this channel is a new one.
      if (msg.opens) {
        const held = opened.current;
        const pending = [...sentBatches.current.values()].find(batch => batch.isPending && batch.opened && batch.opened.id === held.id && batch.opened.part === held.part);
        pendingField.current = pending?.opened;
        for (const [id, batch] of sentBatches.current) sentBatches.current.set(id, { ...batch, isPending: false });
      }
      if (msg.opens && lost.value.length > 0) lost.set(lost.value.map(text => ({ ...text, isTold: tellLost(text) })));
      if (msg.policy?.readOnly === true && cur.readOnly !== true) handBackTyped();
      const ask = msg.opens && cur.revision && cur.revision !== msg.revision && opened.current.kind === 'cell' && msg.since !== cur.revision;
      if (msg.opens) {
        columnMoves.current.length = 0;
        incomingTextOps.current.length = 0;
      }
      if (ask && sendMsg({ t: 'open', doc: docKey!, role: 'editor', revision: cur.revision })) {
        reopening.current = true;
        return;
      }
      const rejoined = msg.opens || reopening.current;
      reopening.current = false;
      receive(receivedDocument(null, msg), msg.revision, msg.unreadable ?? [], ask ? null : msg.columns, msg.textOps);
      stepArrives();
      settleDoc({
        allowedLxApps: msg.policy?.allowedLxApps ?? cur.allowedLxApps,
        allowedSrcSchemes: msg.policy?.allowedSrcSchemes ?? cur.allowedSrcSchemes,
        filePolicy: msg.policy?.filePolicy ?? cur.filePolicy,
        hasMedia: msg.policy?.hasMedia ?? cur.hasMedia,
        takesFiles: msg.policy?.takesFiles ?? cur.takesFiles,
        format: msg.policy?.format ?? cur.format,
        autoSave: msg.policy?.autoSave === true,
        readOnly: msg.policy?.readOnly === true,
        hasSave: msg.policy?.hasSave === true,
        hasSaveAs: msg.policy?.hasSaveAs === true,
        keepsDrafts: msg.policy?.keepsDrafts === true,
        label: msg.policy?.label ?? cur.label,
      });
      if (rejoined && opened.current.id && isTyped()) tellTyped();
    } else if (msg.t === 'delta') {
      const got = docHold.current.received;
      let next: JinshuDocument | null = null;
      try {
        if (got && got.revision === msg.base) next = receivedDocument(got.doc, msg);
      } catch {
        // It does not fit the copy here; a snapshot replaces it.
      }
      if (next) {
        receive(next, msg.revision, msg.unreadable ?? [], msg.columns, msg.textOps);
        stepArrives();
        settleDoc();
      } else sendMsg({ t: 'open', doc: docKey!, role: 'editor', revision: got?.revision });
    } else if (msg.t === 'suggestions') {
      hold({ suggestions: patchSuggestions(heldRef.current.suggestions, msg) });
    } else if (msg.t === 'waiting') {
      live.set({ ...cur, waiting: msg.items });
      if (comparedWith.value === 'stored' && !msg.items.some(({ kind }) => kind === 'conflict')) comparing.set('closed');
    } else if (msg.t === 'comparison') {
      if (comparing.value !== 'waiting' || (msg.of ?? 'stored') !== comparedWith.value) return;
      comparison.current = msg.diff ?? null;
      comparing.set('ready');
    } else if (msg.t === 'replaced') {
      followField();
      findAt.set(0);
      replaced.set(msg);
    } else if (msg.t === 'refused') {
      if (msg.action !== 'pick' && msg.action !== 'copy' && msg.action !== 'insert-aside') {
        stepping.current = null;
        sourceAsked.current = null;
      }
      unmoved.set({ action: msg.action, ...(msg.names ? { names: msg.names } : {}), ...(msg.batchId !== undefined ? { batchId: msg.batchId } : {}), ...(msg.conflictAnswer ? { conflictAnswer: msg.conflictAnswer } : {}), ...(msg.changedBy ? { changedBy: msg.changedBy } : {}) });
      if (!msg.changedBy) passUnmoved();
    } else if (msg.t === 'history') {
      const entries = patchList(heldRef.current.history, msg, entry => entry.batchId);
      if (unmoved.value?.action !== 'pick') unmoved.set(null);
      const live_ = new Set(entries.filter(h => !h.undone).map(h => h.batchId));
      if (passed.value.some(id => !live_.has(id))) passed.set(passed.value.filter(id => live_.has(id)));
      if (isRedoPassed.value && heldRef.current.history.some(h => !h.undone && !live_.has(h.batchId))) isRedoPassed.set(false);
      // A batch undone from anywhere drops its bar and marks.
      hold({ history: entries, agentBatches: heldRef.current.agentBatches.filter(b => live_.has(b.batchId)) });
      live.set({ ...cur, canUndo: msg.canUndo, canRedo: msg.canRedo });
    } else if (msg.t === 'activity') {
      live.set({ ...cur, activities: msg.activities as AgentActivity[] });
    } else if (msg.t === 'agent-batches') {
      hold({ agentBatches: [...heldRef.current.agentBatches, ...(msg.batches as AgentBatch[])] });
    } else if (msg.t === 'stream') {
      if (msg.status === 'failed') brokeOff.set({ origin: msg.origin, ...(msg.suggestionId ? { suggestionId: msg.suggestionId } : {}) });
      if (msg.status === 'streaming') {
        if (brokeOff.value) brokeOff.set(null);
        const before = streamed.current?.streamId === msg.streamId ? streamed.current.blocks.slice(0, msg.from) : [];
        streamed.current = { streamId: msg.streamId, origin: msg.origin as Origin, blocks: [...before, ...(msg.blocks as JinshuBlock[])] };
        const place = streamPlaceOf(msg.at as Position, docHold.current.doc);
        if (streamPlace.value !== place) streamPlace.set(place);
        streamTick.set(streamTick.value + 1);
      } else {
        streamed.current = null;
        streamPlace.set(null);
      }
    } else if (msg.t === 'flush') {
      // Markdown source is kept as it is told; an app that cannot keep it puts in what this brings.
      const isHeld = source.value === null && !isWritten();
      if (source.value !== null) writeSource(true);
      const isOpen = source.value === null && formOps() !== null;
      if (isOpen) tellTyped();
      sendMsg({ t: 'flushed', ask: msg.ask, ...(isHeld ? { isHeld } : {}), ...(isOpen ? { isOpen } : {}) });
    } else if (msg.t === 'save-state') {
      if (msg.saveStatus === 'saved') {
        openEditorTyped.set(false);
        if (missedSave.value === 'save') missedSave.set(null);
        if (savedWord.value) savedWord.set('said');
      } else if (savedWord.value === 'said') savedWord.set(null);
      live.set({
        ...cur,
        saveState: {
          saveStatus: msg.saveStatus,
          ...(msg.saveNotice ? { saveNotice: msg.saveNotice } : {}),
          ...(msg.alsoFailed ? { alsoFailed: msg.alsoFailed } : {}),
          ...(msg.savePlanned ? { savePlanned: true } : {}),
          unsaved: msg.unsaved,
          ...(msg.draftFailed ? { draftFailed: msg.draftFailed } : {}),
          ...(msg.missing ? { missing: msg.missing } : {}),
        },
      });
    } else if (msg.t === 'reloaded') {
      reloaded.set(true);
      reloadedFor.after(RELOADED_SHOWN_MS, () => reloaded.set(false));
    } else if (msg.t === 'save-result' && msg.requestId === leaving.value) {
      // Save and leave: leave only once the save landed; a conflict or failure stays to show it.
      leaving.set(null);
      if (msg.ok) guard.leave();
      else guard.stay();
    } else if (msg.t === 'upload-progress') {
      const uploads = { ...heldRef.current.uploads };
      const done = msg.ratio >= 1 && !msg.failed;
      if (done) delete uploads[msg.blockId];
      else uploads[msg.blockId] = { ratio: msg.ratio, ...(msg.previewSrc !== undefined ? { previewSrc: msg.previewSrc } : {}), ...(msg.failed ? { failed: true } : {}), ...(msg.cutOff ? { cutOff: true } : {}) };
      hold({ uploads });
      if (done) settleReplace(msg.blockId);
    } else if (msg.t === 'source') {
      sourceAnswer(msg);
    } else if (msg.t === 'ack') {
      const batch = answered(msg.batchId);
      settleDoc({}, true);
      if (wantsSource.current && !hasPending()) {
        wantsSource.current = false;
        enterSource();
      }
      const shown = refused.value;
      if (shown && batch && topIdsOf(docHold.current.doc, batch.ops).some(id => shown.blocks.includes(id))) refused.set(null);
    } else if (msg.t === 'reject') {
      wantsSource.current = false;
      if (stepping.current?.behind) stepping.current = null;
      const batch = answered(msg.batchId);
      // What is typed on cannot join a step that never was.
      if (typingRun.current?.step === msg.batchId) typingRun.current.step = undefined;
      const stale = msg.problems.some(p => p.code === 'CHANGED_SINCE');
      const words = refusalWords(msg.problems, batch?.own, batch?.ops);
      if (msg.snapshot) receive(receivedDocument(null, { t: 'snapshot', doc: msg.snapshot as JinshuDocument }), msg.revision ?? cur.revision);
      settleDoc({}, true);
      const draft = batch?.draft;
      const missing = draft && draft.text.trim() && !inDocument(draft);
      if (missing && (stale || !stillOpen(draft))) loseText(draft, stale, words, msg.batchId);
      else {
        refused.set({ stale, words, blocks: topIdsOf(docHold.current.doc, batch?.ops ?? []) });
        if (missing) {
          if (opened.current.id === draft.blockId && opened.current.part === draft.fieldId && opened.current.sent === draft.text) opened.current = { ...opened.current, sent: null };
          refusedHere.current.push({ id: msg.batchId, draft, words });
        } else sendMsg({ t: 'lost', id: msg.batchId });
      }
      if (leaving.value !== null) {
        // Leaving now would lose what was refused.
        leaving.set(null);
        guard.stay();
      }
    }
  }
  const chan = activeChannel && docKey !== undefined
    ? useChannel(activeChannel, {
        params: { doc: docKey, role: 'editor' },
        onData(msg: ChannelServerMessage) {
          hear(msg);
          tellSteps();
        },
      })
    : null;

  const liveState = live.value as EditorLiveState;
  const pageDoc = props.doc ? editedDoc(activeId, props.doc) : null;
  const reading = pageDoc && registry ? readingOf(pageDoc, registry) : null;
  let unreadable = activeChannel ? docHold.current.unreadable ?? NO_IDS : reading?.unreadable;
  for (const batch of sentBatches.current.values()) {
    if (batch.isPending && batch.pendingCopies?.length) unreadable = [...(unreadable ?? []), ...batch.pendingCopies];
  }
  const doc = withTail(activeChannel ? docHold.current.doc : reading?.doc ?? pageDoc);
  // Reading the tick is what draws this again when one of them changes.
  const held = heldTick.value >= 0 ? heldRef.current : NOTHING_HELD;
  const { history, agentBatches, uploads } = held;
  const asksHere = (kind: WaitingKind) => !props.appAsks?.includes(kind);
  const waitingFor = <K extends WireWaiting['kind']>(kind: K) => liveState.waiting.find((item): item is Extract<WireWaiting, { readonly kind: K }> => item.kind === kind);
  const askedFor = <K extends WireWaiting['kind']>(kind: K) => (asksHere(kind) ? waitingFor(kind) : undefined);
  const suggestions = asksHere('suggestion') ? held.suggestions : NOTHING_HELD.suggestions;
  const isAppAsking = liveState.waiting.some(({ kind }) => !asksHere(kind)) || suggestions.length < held.suggestions.length;
  const [conflict, wouldDrop, restored, saveRequest] = [waitingFor('conflict'), askedFor('would-drop'), askedFor('restored-draft'), askedFor('save-request')];
  const apart = liveState.waiting.find((item): item is Extract<WireWaiting, { readonly kind: 'displaced-edit' | 'aside-draft' }> => (item.kind === 'displaced-edit' || item.kind === 'aside-draft') && asksHere(item.kind));
  const notUploaded = liveState.waiting.filter(({ kind }) => kind === 'failed-upload');
  const activities = liveState.activities ?? [];
  // Written here, a document of a later version would lose what this one does not know.
  const isNewer = doc !== null && doc.version > JINSHU_DOC_VERSION;
  // A read-only stored file reads like `readOnly`; its draft leaves only through "Save as…".
  // Edits no `onChange` takes would be gone as they are made.
  const readOnly = props.readOnly === true || liveState.readOnly === true || isNewer || (props.doc !== undefined && !props.onChange);
  const canSave = chan ? liveState.hasSave === true && liveState.readOnly !== true && !isNewer : props.saveAction !== undefined;
  // What a newer app wrote cannot be written whole, not even beside it.
  const canSaveAs = liveState.hasSaveAs === true && !isNewer;
  const docFormat: JinshuFormat = props.format ?? liveState.format ?? 'json';
  const heldKinds = useRef<readonly SlashChoice[]>([]);
  const customKinds = (heldKinds.current = docFormat === 'markdown' ? [] : customChoices(props.customBlocks, heldKinds.current));
  const allows = (what: Parameters<typeof formatAllows>[1]) => formatAllows(docFormat, what);

  const sourceSave = activeChannel ? liveState.saveState : undefined;
  const saveStatus = props.saveStatus ?? sourceSave?.saveStatus;
  const isDirty = saveStatus !== undefined && saveStatus !== 'saved';
  // Text typed in the open field (or an open block editor) counts as a change before it reaches the document.
  const isAnyTyped = () =>
    openEditorTyped.value ||
    (source.value !== null && sourceTyped.value) ||
    isTitleTyped() ||
    (activeId.value !== null && opened.current.id === activeId.value && isTyped());
  const hasOpenDraft = isAnyTyped();
  // An edit the source has not answered is not saved either, whatever the last word on saving was.
  const hasPending = () => [...sentBatches.current.values()].some(batch => batch.isPending);
  const isSending = chan !== null && hasPending();
  const hasChanges = isDirty || hasOpenDraft || isSending;
  const isKept = liveState.keepsDrafts === true && sourceSave !== undefined && sourceSave.unsaved !== 'in-memory' && !sourceSave.draftFailed && lost.value.every(text => text.isTold) && !cannotKeep.value;
  // An auto-saving document saves as the editor leaves, and until it has, its draft is on this device.
  const savesOnLeave = liveState.autoSave === true && isKept && !sourceSave?.missing && saveStatus !== 'failed' && saveStatus !== 'conflict';
  // The save "Save and leave" waits for; the guard stays up meanwhile, or turning clean would answer "stay".
  const leaving = useLocal<string | null>(null);
  const guard = useConfirmLeave({
    enabled: props.confirmLeave !== false && (lost.value.length > 0 || (!readOnly && ((hasChanges && !savesOnLeave) || leaving.value !== null))),
  });

  if (!readOnly && !isDocked.current && !unmounted.aborted) {
    isDocked.current = true;
    if (!docked.editors.some(editor => editor.key === dockKey)) {
      docked.editors.push({ key: dockKey, wake: () => dockTick.set(tick => tick + 1) });
    }
    docked.holder ??= dockKey;
  } else if (readOnly && isDocked.current) {
    leaveDock();
  }
  const floatsDock = !readOnly && docked.holder === dockKey;
  // The block being edited, or the object selected, as the block shortcuts take it.
  const currentId = activeId.value ?? selectedNonTextId.value;
  // ⇧⌘↑ and ⇧⌘↓ (Ctrl+Shift elsewhere): the block menu's move, the caret kept.
  useKeyCommand('Mod+Shift+ArrowUp', () => moveCurrent(-1), { enabled: !readOnly && (currentId !== null || picked.value !== null) });
  useKeyCommand('Mod+Shift+ArrowDown', () => moveCurrent(1), { enabled: !readOnly && (currentId !== null || picked.value !== null) });
  useKeyCommand('Mod+Shift+C', () => copyCurrent(), { enabled: currentId !== null || picked.value !== null });
  useKeyCommand('Mod+D', () => duplicateCurrent(), { enabled: !readOnly && (currentId !== null || picked.value !== null) });
  const stickyToolbar = props.toolbarPosition !== 'static';
  const isDesktop = env.pointer === 'fine' && env.sizeClass === 'regular';
  const isCoarse = env.pointer === 'coarse';
  // A large screen, touch or not: room for the common inserts in the bar.
  const isWide = env.sizeClass === 'regular';


  useKeyCommand('Mod+S', () => {
    const flushed = flushDraft();
    // A conflict is settled in the review bar, not by saving over it.
    if (flushed === 'refused' || conflict || (flushed === 'clean' && saveStatus !== undefined && !isDirty)) return;
    void runAction(sendSave)?.catch(() => {});
  }, { enabled: !readOnly && canSave });

  const tools = new Set<JinshuEditorTool>(props.tools ?? (docFormat === 'markdown' ? ['find', 'history', 'markdown'] : ['find', 'history']));
  const canFind = !readOnly && tools.has('find');
  const hasUndo = props.hasUndo !== false;
  useKeyCommand('Mod+F', () => openFind(false), { enabled: canFind });
  // ⌘H hides the app on macOS, so replace is also ⇧⌘H there.
  useKeyCommand('Mod+Shift+H', () => openFind(true), { enabled: canFind });
  useKeyCommand('Mod+H', () => openFind(true), { enabled: canFind });
  useKeyCommand('Mod+G', () => stepFind(1), { enabled: canFind && showFind.value });
  useKeyCommand('Mod+Shift+G', () => stepFind(-1), { enabled: canFind && showFind.value });

  /** A new block without the fields the format cannot hold, such as a callout's title in Markdown. */
  const fitFormat = (blk: JinshuBlock): JinshuBlock => {
    if (docFormat === 'json') return blk;
    const out: Record<string, unknown> = { ...blk };
    for (const field of OPTIONAL_FIELDS) if (field in out && !allows({ block: blk.type, field })) delete out[field];
    return out as unknown as JinshuBlock;
  };

  /** What was asked for and could not even be sent. */
  const missedSave = useLocal<'save' | 'save-as' | null>(null);
  /** The answer to a save that was asked for is read aloud; those a document does by itself are not. */
  const savedWord = useLocal<'awaited' | 'said' | null>(null);
  const sendMsg = (msg: ChannelClientMessage): boolean => {
    if (msg.t === 'history') {
      const after = [...sentBatches.current].flatMap(([id, batch]) => batch.isPending ? [id] : []);
      if (after.length) msg = { ...msg, after };
    }
    const sent = chan !== null && sendTo(chan, msg);
    if (msg.t === 'save') {
      missedSave.set(sent ? null : msg.action);
      if (sent && msg.action === 'save') savedWord.set('awaited');
    }
    return sent;
  };

  /** Has Logic change the document, once what is typed is in it. */
  const askLogic = (msg: ChannelClientMessage): boolean => isWritten() && sendMsg(msg);

  const sendSave = (): void | Promise<unknown> => {
    if (!chan) {
      missedSave.set(null);
      const saving = props.saveAction && runAction(props.saveAction);
      savedWord.set(null);
      saving?.then(() => savedWord.set('said'), () => missedSave.set('save'));
      return saving;
    }
    sendMsg({ t: 'save', action: 'save' });
  };
  /** A notice's buttons go with it: the keyboard returns to what is edited, else to the editor, whose first stop is the next notice. */
  const focusDocument = () => {
    if (openField()) draftEditor.focus();
    else if (activeBlock?.type === 'code') codeEditor.focus();
    else if (holdsKeys) pickKeysField.focus();
    else if (selectedBlock && !isCoarse) refocusSelection();
    else root.focus();
  };
  const focusTaken = useRef(false);
  /**
   * A menu that closes, chosen from or not, leaves the caret where it was, with the keyboard a phone put away for it.
   * The menu of a block the caret is not in leaves it alone: the page would jump back to the caret.
   */
  const focusField = (menuOf?: string) => {
    const isTaken = focusTaken.current;
    focusTaken.current = false;
    const block = menuOf === undefined ? undefined : placeNow(menuOf)?.block;
    if (isTaken || (menuOf !== undefined && !(block && holdsBlock(block, activeId.value)))) return;
    if (openField()) draftEditor.focus();
    else if (activeBlock?.type === 'code') (codeFocus.current ?? codeEditor).focus();
  };
  const settle = (answer: () => unknown) => () => {
    answer();
    focusDocument();
  };
  /** What is typed goes in first, so accepting never writes over it. */
  const acceptSuggestion = (suggestionId?: string, only?: readonly string[]) => {
    if (!isWritten()) return;
    unmoved.set(null);
    if (sendMsg(suggestionId === undefined ? { t: 'answer-all', answer: 'accept' } : { t: 'answer', kind: 'suggestion', id: suggestionId, answer: 'accept', ...(only ? { only } : {}) })) focusDocument();
  };
  const rejectSuggestion = (suggestionId?: string, only?: readonly string[]) => {
    if (askLogic(suggestionId === undefined ? { t: 'answer-all', answer: 'reject' } : { t: 'answer', kind: 'suggestion', id: suggestionId, answer: 'reject', ...(only ? { only } : {}) })) focusDocument();
  };
  const answerConflict = (answer: ConflictAnswer) => {
    if (!conflict || !isWritten()) return;
    comparing.set('closed');
    if (sendMsg({ t: 'answer', kind: 'conflict', id: conflict.id, answer })) focusDocument();
  };
  /** Does what stopped for text in no document; that text stays where it is. */
  const saveWithout = ({ action, conflictAnswer }: Unmoved) => {
    unmoved.set(null);
    if (conflictAnswer) sendMsg({ t: 'answer', kind: 'conflict', ...conflictAnswer, skipUnfinishedText: true });
    else sendMsg({ t: 'save', action: action === 'save-as' ? 'save-as' : 'save', skipUnfinishedText: true });
  };
  const compareVersions = () => {
    if (!isWritten()) return;
    comparison.current = null;
    comparedWith.set('stored');
    comparing.set('waiting');
    if (!sendMsg({ t: 'compare' })) comparing.set('ready');
  };
  const undoBatch = (batchId: string, includeLaterEdits = false) => {
    if (!isWritten()) return;
    sendMsg({ t: 'history', action: 'undo-batch', batchId, ...(includeLaterEdits ? { includeLaterEdits } : {}) });
  };
  /** Leaves the step that did not move as it is: Undo and Redo do not ask about it again. */
  function passUnmoved(): void {
    const at = unmoved.value;
    if (at?.action === 'redo') isRedoPassed.set(true);
    else if (at?.action === 'undo' && at.batchId !== undefined && !passed.value.includes(at.batchId)) passed.set([...passed.value, at.batchId]);
    tellSteps();
  }
  /** The person's latest step that Undo does not go past. */
  const nextUndo = () => [...heldRef.current.history].reverse().find(h => !h.undone && h.origin.kind === 'person' && !passed.value.includes(h.batchId))?.batchId;

  /** The document with every edit sent so far. */
  const writtenDoc = (): JinshuDocument | null => {
    if (activeChannel) return docHold.current.doc;
    // A key handler can outlive the render that opened the field.
    const given = propsMemo.current?.doc;
    return given ? editedDoc(activeId, given) : null;
  };
  /** A page's own document as today's code reads it. What is written goes into the one it holds, so blocks nobody edited stay as they were. */
  const readDoc = (held: JinshuDocument): JinshuDocument => (!activeChannel && registry ? readingOf(held, registry).doc : held);
  /** That document as the page shows it, read in a handler: the render's `doc` lags one behind. */
  const currentDoc = () => {
    const held = writtenDoc();
    return withTail(held && readDoc(held));
  };
  // Local values may only change after the page has finished rendering.
  const pageSeen = useRef<JinshuDocument | null>(null);
  if (!activeChannel && doc) {
    const next = reading?.doc ?? pageDoc!;
    const before = pageSeen.current;
    pageSeen.current = next;
    if (before && before !== next && (activeId.value || editingTitle.value || heldSaves.current.size)) {
      void Promise.resolve().then(() => {
        if (unmounted.aborted || pageSeen.current !== next) return;
        const { kind, id } = opened.current;
        const moves: ColumnMoves[] = [];
        if (kind === 'cell' && id) {
          const old = placeOf(before, id)?.block;
          const now = placeOf(next, id)?.block;
          if (old?.type === 'table' && now?.type === 'table' && !isSame(old, now)) {
            const was = columnsWere({ ...old }, { ...now });
            moves.push([[id, old.rows[0].cells.map((_, i) => was.indexOf(i))]]);
          }
        }
        followTitle(next);
        followField(null, moves, before);
        followHeld();
      });
    }
  }

  const taken = (id: string) => hasBlock(currentDoc(), id);
  const placeNow = (id: string | null) => {
    const cur = currentDoc();
    return cur && id !== null ? placeOf(cur, id) : null;
  };
  /** The addresses the source takes for media, for what is pasted to leave the others out. */
  const srcCheck = () => {
    const { allowedSrcSchemes } = live.value as EditorLiveState;
    return allowedSrcSchemes ? { allowedSrcSchemes } : {};
  };
  const accepts = (ops: readonly AnyJinshuOp[]): boolean => {
    const cur = currentDoc();
    return cur !== null && !applyOwn(cur, ops, { format: docFormat, registry, ...srcCheck() }).problems.some(p => p.severity === 'error');
  };

  /** Why the document refused an edit, as the person reads it; for a new block of the app's own, its developer reads the rest. */
  function refusalWords(problems: readonly Problem[], own: SlashChoice | undefined, ops?: readonly AnyJinshuOp[]): readonly string[] {
    const words = refusalWordsWith(problems, jinshuText);
    const update = ops?.find(op => op.op === 'update' && placeNow(op.id)?.block.type.startsWith('x-'));
    if (!own && !update) return words;
    const reason = problems.filter(p => p.severity === 'error').map(p => p.message).join(' ');
    tellDeveloper(own ? `the document refused a new "${own.item.id}": ${reason}` : `the document refused a block update: ${reason}`);
    if (!own) return words;
    return words.length > 0 ? words : [jinshuText('@jinshu.editor.insert.refused', { name: own.label })];
  }

  /**
   * Sends one batch as the person's; returns its id on a live channel, or false when validation rejected a local
   * edit. `draft` is the typed text among the ops, handed back if the source refuses them; `goesOn` the step they go on with, if that is still the last. For `writeTyped`, `startStep` and `splitTyped` alone.
   */
  const sendOps = (given: readonly AnyJinshuOp[], { base = revisionNow(), draft, own, goesOn, files, pasted }: WriteOptions & { readonly base?: number; readonly goesOn?: string } = {}): string | false | undefined => {
    if (readOnly || given.length === 0) return undefined;
    if (given.every(op => op.op === 'delete' && op.id === tailLine.value)) {
      tailLine.set(null);
      return undefined;
    }
    const ops = withTailOps(given);
    // Applied here first, so the page shows it at once (keys typed while a line-start rule swaps the field
    // land in the new one); the ops sent on carry the ids this made, so the owner's copy agrees.
    const from = writtenDoc();
    const local = from ? applyOwn(from, ops, { format: docFormat, registry }) : null;
    const hasError = Boolean(local?.problems.some(p => p.severity === 'error'));
    const applied = local && !hasError ? local : null;
    const sent = applied?.ops ? (own ? withoutGuesses(ops, applied.ops) : applied.ops) : ops;
    if (chan) {
      const batch: OpBatch = { batchId: newBlockId('ed'), origin: PERSON, base, ops: sent, mode: 'direct' };
      const at = draft && draft.blockId === opened.current.id && draft.fieldId === opened.current.part ? opened.current : undefined;
      const { received, unreadable } = docHold.current;
      const copies = !own && applied && received && (props.customBlocks || props.customInlines) ? pendingCopies(sent, received.doc, unreadable) : undefined;
      sentBatches.current.set(batch.batchId, { opened: at, pendingCopies: copies, ops: sent, isPending: true, ...(draft ? { draft } : {}), ...(own ? { own } : {}) });
      if (!sendMsg({
        t: 'ops', batch, ...(pasted?.length ? { pasted } : {}),
        ...(base !== revisionNow() ? { over: revisionNow() } : {}),
        ...(goesOn !== undefined ? { goesOn } : {}),
        ...(files?.length ? { files: files.map(file => ({ ...file, name: file.name ?? 'file' })) } : {}),
      })) {
        sentBatches.current.delete(batch.batchId);
        refused.set({ stale: false, words: [], blocks: topIdsOf(from, sent) });
        return false;
      }
      // Text of other fields is still typed: Logic hears of that anew.
      isTypedTold.current = isTypedSince.current = isTypedBeside(draft);
      // With no more to tell, the next letter is the first after a rest.
      if (!isTypedTold.current) typingTimer.cancel();
      else if (!typingTimer.running) typingTimer.after(TYPING_TOLD_MS, tellSince);
      // A batch the page cannot apply alone waits for Logic.
      if (applied) {
        if (ops !== given) tailLine.set(null);
        showDoc(applied.doc);
      }
      tellSteps();
      if (pasteStep.current) pasteStep.current.step ??= batch.batchId;
      return batch.batchId;
    }
    if (hasError) {
      refused.set({ stale: false, words: refusalWords(local!.problems, own, ops), blocks: topIdsOf(from, sent) });
      return false;
    }
    const page = propsMemo.current!;
    if (applied && page.doc && from) {
      pageSeen.current = readDoc(applied.doc);
      heldDocs.set(activeId, { from: page.doc, doc: applied.doc, told: [...(heldDocs.get(activeId)?.told ?? []), applied.doc].slice(-MOST_TOLD) });
      if (ops !== given) tailLine.set(null);
      if (!isStepping.current) pageHistory.current = withStep(pageHistory.current, { before: from, after: applied.doc }, goesOn !== undefined);
    }
    page.onOps?.(sent);
    if (applied) page.onChange?.(applied.doc);
    tellSteps();
    return undefined;
  };

  /** Writes what is typed in `field`, as one step with what the same run of typing wrote before. False when it was refused. */
  const writeTyped = (field: string, ops: readonly AnyJinshuOp[], base: number | undefined, draft: DraftText): boolean => {
    const run = typingRun.current?.field === field ? typingRun.current : null;
    const sent = sendOps(ops, { base, draft, goesOn: run?.step });
    if (sent === false) return false;
    if (run) run.step ??= sent ?? 'page';
    return true;
  };
  const writeStep: (ops: readonly AnyJinshuOp[], extra?: WriteOptions) => ReturnType<typeof sendOps> = sendOps;
  /**
   * The one way for a command to write. What is typed goes in first, as a step of its own, so ops that come of an open field
   * are made after this; null when that was refused, and the command stops.
   */
  const startStep = (): typeof writeStep | null => {
    if (composing.value) composing.set(false);
    if (typedOver.current.composingFrom !== undefined) typedOver.current = { ...typedOver.current, composingFrom: undefined };
    if (!isWritten(false)) return null;
    typingRun.current = pendingPaste.current = null;
    return writeStep;
  };
  const isWritten = (withSource = true): boolean => {
    const [previous, previousRefused] = [lost.value, refused.value];
    return flushDraft(withSource) !== 'refused' && lost.value === previous && refused.value === previousRefused;
  };
  /** Writes ops that do not come of an open field's text. */
  const command = (ops: readonly AnyJinshuOp[], extra?: WriteOptions): string | false | undefined => {
    const write = startStep();
    return write ? write(ops, extra) : false;
  };
  /** Whether another change is under the words being typed. They wait in their field then: written now, they would go over it. */
  const isTypedOverChange = (): boolean => {
    const field = openField();
    return (field !== null && field.blockId === opened.current.id && field.part === opened.current.part && fieldText(field, docFormat) !== opened.current.text)
      || (editingTitle.value && (currentDoc()?.title ?? '') !== titleFrom.current.text)
      || [...heldSaves.current].some(([id, held]) => placeNow(id) && held.isOverChange());
  };
  /** Before a letter goes into `field`: what was typed there before a pause, or in another field, is a step of its own. */
  const beforeTyping = (field: string, inWord = false) => {
    if (typingRun.current?.field !== field || (!typingRun.current.composing && !typingPause.running)) {
      if (!isTypedOverChange()) flushDraft(false);
      typingRun.current = { field, composing: inWord };
    } else typingRun.current.composing = inWord;
    // A pause can save a word without ending its undo step.
    typingPause.after(TYPING_PAUSE_MS, () => {
      if ((!chan || typingRun.current?.composing) && !isTypedOverChange()) flushDraft(false);
    });
  };

  /** Whether another field than the one of `draft` has text that is not in the document. */
  const isTypedBeside = (draft: DraftText | undefined): boolean =>
    (activeId.value !== null && opened.current.id === activeId.value && isTyped() && !(draft?.blockId === opened.current.id && draft.fieldId === opened.current.part))
    || (draft?.fieldId !== 'title' && titleOp() !== null)
    || formOps() !== null
    || [...heldSaves.current].some(([id, held]) => id !== draft?.blockId && held.typed() !== null);
  /** Tells Logic what is typed and not in the document, which is written if the page is cut off. */
  const tellTyped = () => {
    if (!chan) return;
    const form = formOps();
    const parts: { readonly base: number; readonly ops: readonly AnyJinshuOp[] }[] = [];
    const field = form?.isTextIn ? null : openField();
    if (field && opened.current.id === field.blockId && opened.current.part === field.part && isTyped()) parts.push({ base: fieldBase(), ops: fieldOps(field, typedWords(), docFormat, typedEdits()) });
    const title = titleOp();
    if (title) parts.push({ base: titleFrom.current.base, ops: [title] });
    if (form) parts.push(form);
    for (const [id, held] of heldSaves.current) if (placeNow(id)) parts.push(...[held.typed()].filter(part => part !== null).map(({ base, ops }) => ({ base: base ?? revisionNow(), ops })));
    const ops = withTailOps(parts.flatMap(part => part.ops));
    if (ops.length > 0) {
      const base = Math.min(...parts.map(part => part.base));
      isTypedTold.current = sendMsg({ t: 'typing', typed: { base, ...(base !== revisionNow() ? { over: revisionNow() } : {}), ops } });
    }
    else if (isTypedTold.current) {
      isTypedTold.current = false;
      sendMsg({ t: 'flushed' });
    }
  };
  /** Whether what is typed is more than its block holds. */
  const isTypedOver = (): boolean => {
    const field = openField();
    if (field && field.kind !== 'math') return textNow().length > MAX_BLOCK_CHARS && inlineLength(typedRuns(field)) > MAX_BLOCK_CHARS;
    for (const held of heldSaves.current.values()) if (held.drafts().some(draft => draft.text.length > MAX_BLOCK_CHARS)) return true;
    return false;
  };
  const tellSince = () => {
    if (!isTypedSince.current) return;
    isTypedSince.current = false;
    const over = isTypedOver();
    if (isOverfull.value !== over) isOverfull.set(over);
    tellTyped();
    if (isTypedTold.current) typingTimer.after(TYPING_TOLD_MS, tellSince);
    else typingTimer.cancel();
  };
  /** Every field passes here on each keystroke: Logic hears what is typed with the first after a rest, then twice a second. A field that says what the document says rests from there on. */
  const noteTyping = () => {
    settleRefused();
    isTypedSince.current = true;
    if (!typingTimer.running || !isTypedBeside(undefined)) tellSince();
    tellSteps();
  };

  /** What is typed in a panel and goes in with its button; null once it closed. */
  const typeForm = (form: TypedForm | null, abandoned = false) => {
    if (form === openForm.current) return;
    const previous = openForm.current;
    openForm.current = form && ('latex' in form ? form.latex : form.pending) ? form : null;
    if (abandoned && previous && !unmounted.aborted) {
      const text = 'latex' in previous ? previous.latex : previous.pending;
      if (text) loseText({ blockId: activeId.value ?? 'doc', fieldId: activePart.value, text, runs: [{ text }] }, false);
    }
    noteTyping();
  };
  /** What the open panel's button would write, and whether the open field's own text is in it. */
  const formOps = (): { readonly base: number; readonly ops: readonly AnyJinshuOp[]; readonly isTextIn?: boolean } | null => {
    const form = openForm.current;
    if (!form || readOnly) return null;
    if ('latex' in form) {
      if (form.latex === '') return null;
      const { ops, isTextIn } = insertOps(fitFormat(mathBlock(form.latex, { id: form.id })), undefined);
      return { ops, base: isTextIn ? fieldBase() : revisionNow(), ...(isTextIn ? { isTextIn } : {}) };
    }
    const at = inlineField();
    if (!at) return null;
    const next = form.href === undefined ? wordsAfter(at.text, at.range, form.words, at.options) : linkAt(at.text, at.range, form.href, form.words, at.options);
    const ops = fieldOps(at.field, next.text, docFormat, { ...typedOver.current, edits: withEdit(typedOver.current.edits, changedSpan(at.text, next.text)), held: undefined });
    return ops.length > 0 ? { ops, base: fieldBase(), isTextIn: true } : null;
  };

  const openField = (): Field | null => fieldIn(currentDoc(), activeId.value, activePart.value);
  const draftOf = (field: Field, text = textNow()): DraftText => ({
    blockId: field.blockId,
    fieldId: field.part,
    text,
    runs: field.kind === 'math' ? [] : typedRuns(field, text),
  });
  const fieldKey = ({ blockId, part }: Field) => `${blockId}|${part ?? ''}`;
  /** The revision the open field's text was typed over. */
  const fieldBase = () => (opened.current.base > 0 ? opened.current.base : revisionNow());

  /** Writes the open field's text into the document; the field stays open. `isStep` when a command changed it. */
  const commitField = (isStep = false): FlushResult => {
    const field = openField();
    if (!field || opened.current.id !== field.blockId || opened.current.part !== field.part) return 'clean';
    if ((isTyped() || typedOver.current.composingFrom !== undefined) && fieldText(field, docFormat) !== opened.current.text) {
      followField(null, [], undefined, true);
    }
    if (!isTyped()) return 'clean';
    const text = typedWords();
    const ops = fieldOps(field, text, docFormat, typedEdits());
    if (ops.length === 0) {
      opened.current = { ...opened.current, sent: text };
      settleTyped(text);
      return 'clean';
    }
    const draft = draftOf(field, text);
    if (isStep ? writeStep(ops, { draft }) === false : !writeTyped(fieldKey(field), ops, fieldBase(), draft)) return 'refused';
    const after = openField();
    opened.current = { ...opened.current, text: after ? fieldText(after, docFormat) : text, runs: after?.runs ?? [], sent: text, base: revisionNow() };
    settleTyped(text);
    return 'sent';
  };
  const isTitlePaste = useRef(false);
  const startTitlePaste = () => {
    if (!startStep()) return false;
    typingRun.current = null;
    isTitlePaste.current = true;
    return () => { isTitlePaste.current = false; };
  };
  const typeTitle = (typed: string, event?: { readonly composing: boolean }) => {
    const text = typed.replace(/\r\n|[\r\n\u2028\u2029]/g, ' ');
    beforeTyping('title', event?.composing);
    composing.set(!!event?.composing);
    showTitle(text);
    const doc = currentDoc();
    if (doc) followTitle(doc);
    if (isTitlePaste.current && commitTitle() !== 'refused') typingRun.current = null;
    else noteTyping();
    isTitlePaste.current = false;
  };
  const titleOp = (): AnyJinshuOp | null =>
    currentDoc() && isTitleTyped() ? { op: 'set-meta', title: typedTitle.current, noteWord: note('@jinshu.note.title') } : null;
  const commitTitle = (): FlushResult => {
    const doc = editingTitle.value && currentDoc();
    if (doc) followTitle(doc, revisionNow(), true);
    const op = titleOp();
    if (!op) return 'clean';
    const text = typedTitle.current;
    if (!writeTyped('title', [op], titleFrom.current.base, { blockId: 'doc', fieldId: 'title', text, runs: text ? [{ text }] : [] })) return 'refused';
    titleFrom.current = { text, base: revisionNow() };
    return 'sent';
  };
  const closeHeld = (id: string, held: HeldField) => {
    if (heldSaves.current.get(id) !== held) return;
    if (!placeNow(id) || held.save() === 'refused') {
      for (const draft of held.drafts()) if (loseText(draft, true, refused.value?.words)) refused.set(null);
    }
    heldSaves.current.delete(id);
    if (!heldSaves.current.size) openEditorTyped.set(false);
    settleRefused();
    if (isTypedTold.current) tellTyped();
  };
  const followHeld = () => {
    for (const [id, held] of heldSaves.current) {
      if (!placeNow(id)) closeHeld(id, held);
      else if (held.follow()) tellTyped();
    }
  };
  const saveHeld = (): FlushResult[] => {
    const results: FlushResult[] = [];
    for (const [id, held] of heldSaves.current) {
      if (placeNow(id)) results.push(held.save());
      else closeHeld(id, held);
    }
    if (!results.includes('refused')) openEditorTyped.set(false);
    return results;
  };

  function openSource(sections: readonly TextSection[], state: SourceState, isTyped = false, caret?: SourceCaret) {
    isSourceTouched.current = false;
    sourceCaret.current = caret ?? null;
    sourceStart.set(caret?.section ?? null);
    if (caret) {
      sourceEditor.setSelection(caret.offset, caret.offset);
      sourceAim.set(sections.length > 1 ? { id: sourceFieldId(scope, caret.section), index: sections.findIndex(({ id }) => id === caret.section) } : null);
    }
    sourceText.set(sections);
    sourceClean.current = isTyped ? [] : sections;
    sourceApplied.current = [];
    sourceComposing.current = false;
    isSourceFocused.current = false;
    setSourceSteps(NO_SOURCE_STEPS);
    sourceTyped.set(isTyped);
    source.set(state);
  }
  function setSourceSteps(steps: SourceSteps) {
    sourceSteps.current = steps;
    const can = `${steps.done.length > 0 ? 'undo ' : ''}${steps.undone.length > 0 ? 'redo' : ''}`;
    if (sourceCan.value !== can) sourceCan.set(can);
  }
  /** Shows the source as an undo or redo leaves it, the caret at what changed; on touch, no keyboard comes up for it. */
  function showSource(sections: readonly TextSection[], caret: SourceCaret) {
    const was = sourceText.value;
    const canType = isSourceFocused.current || !isCoarse;
    const index = sections.findIndex(({ id }) => id === caret.section);
    const editor = sourceEditors.current.get(caret.section);
    sourceCaret.current = caret;
    const isOne = was.length === sections.length && sections.every((part, at) => part.id === was[at].id && (at === index || part.text === was[at].text));
    if (editor && isOne) {
      // As an edit of the field, its text and caret change at once.
      const span = changedSpan(was[index].text, sections[index].text);
      isSourceShown.current = true;
      editor.replaceRange(span.start, span.end, span.text);
      isSourceShown.current = false;
      sourceText.set(sections);
      if (canType && (!isSourceFocused.current || sections.length > 1)) editor.focus();
      editor.setSelection(caret.offset, caret.offset);
    } else {
      sourceText.set(sections);
      if (canType) return landSource(caret);
    }
    if (sections.length > 1) sourceAim.set({ id: sourceFieldId(scope, caret.section), index });
  }
  /** Brings a section on screen, with the caret in it. */
  function landSource(caret: SourceCaret) {
    sourceCaret.current = caret;
    const index = sourceText.value.findIndex(({ id }) => id === caret.section);
    if (sourceText.value.length > 1) sourceAim.set({ id: sourceFieldId(scope, caret.section), index });
    landInSource(caret, 5);
  }
  /** Puts the caret in a section once it is built. */
  function landInSource(caret: SourceCaret, tries: number) {
    sourceLanding.after(tries === 5 ? 0 : 60, () => {
      const editor = sourceEditors.current.get(caret.section);
      if (!source.value || sourceCaret.current !== caret) return;
      if (!editor) {
        if (tries > 1) landInSource(caret, tries - 1);
        return;
      }
      editor.focus();
      editor.setSelection(caret.offset, caret.offset);
    });
  }
  /** The document changed by the person's own undo, redo or decision: the source, untouched since, says what it says. */
  function followSource(sections: readonly TextSection[]) {
    const asked = sourceAsked.current;
    sourceAsked.current = null;
    // Typed on meanwhile: that text goes in over it.
    if (sourceTyped.value) return;
    setSourceSteps(pastSource(sourceSteps.current, asked, sections));
    sourceClean.current = sections;
    sourceApplied.current = [];
    showSource(sections, changedCaret(sourceText.value, sections));
  }
  function closeSource() {
    sourceTimer.cancel();
    const cur = source.value;
    const caret = sourceCaret.current ?? undefined;
    source.set(null);
    if (chan && cur) sendMsg({ t: 'source', action: 'close', ...(caret ? { caret } : {}) });
    else if (cur?.entered && caret) landFromSource(placeInSource(sourceText.value, readSource(cur.entered).original, caret));
  }
  /** What the text typed in a document the page holds says; `was` is the document it was opened on. */
  function readSource(was: JinshuDocument) {
    return readTyped(sectionsText(sourceText.value), was, docFormat, registry);
  }
  /** Back from the source, the caret goes to the block it was in, unless the person has gone somewhere since. */
  function landFromSource(place: SourcePlace | undefined) {
    const at = place && placeNow(place.id);
    if (!at || source.value || editingTitle.value || activeId.value !== null || selectedNonTextId.value !== null || picked.value) return;
    const to = placeOfSource(at.block, place, docFormat);
    if (to?.at === 'field') enterField(to.blockId, to.part, { start: to.caret, end: to.caret });
    else if (to?.at === 'code') openCode(at.block as CodeBlock, to.caret);
    else enterBlock(at.block, 'end');
    revealInsertedBlock(at.top.id);
  }
  /** Tells Logic the sections typed in since the last time, and whether there were any; `isAnswer` also when there are none. */
  function writeSource(isAnswer = false): boolean {
    sourceTimer.cancel();
    const cur = source.value;
    if (!chan || !cur || cur.fetching) return false;
    const now = sourceText.value;
    const held = sourceSent.current;
    const sections = now.filter(({ id, text, glue }) => { const was = held?.get(id); return was?.text !== text || was.glue !== glue; });
    const ids = [...(held?.keys() ?? [])];
    const isOrdered = held !== null && ids.length === now.length && now.every(({ id }, at) => id === ids[at]);
    if (sections.length === 0 && isOrdered && !isAnswer) return false;
    if (!cur.applying) isSourceNewer.current = false;
    const isSent = sendMsg({ t: 'source', action: 'write', sections, session: cur.session!, ...(isOrdered ? {} : { order: now.map(({ id }) => id) }) });
    if (isSent) sourceSent.current = new Map(now.map(part => [part.id, part]));
    return isSent;
  }
  /** Whether the text says what it said when it was last the document's. */
  const isSourceClean = (): boolean => {
    const [now, was] = [sourceText.value, sourceClean.current];
    if (now.length === was.length && now.every((part, at) => part === was[at])) return true;
    const sizeOf = (parts: readonly TextSection[]) => parts.reduce((size, { text, glue }) => size + text.length + glue.length, 0);
    return was.length > 0 && sizeOf(now) === sizeOf(was) && sectionsText(now) === sectionsText(was);
  };
  const noteTypedSource = (was: readonly TextSection[], inWord = false) => {
    if (isSourceShown.current) return;
    const continuing = sourceComposing.current;
    sourceComposing.current = inWord;
    if (was === sourceText.value) return;
    setSourceSteps(withTyped(sourceSteps.current, was, sourceText.value, sourceRun.running, continuing));
    if (isSourcePasted.current) sourceRun.cancel();
    else sourceRun.after(TYPING_PAUSE_MS, () => {});
    isSourcePasted.current = false;
    noteSource(!isSourceClean());
  };
  /** One step back or on in what was typed; false when the next one is the document's. */
  const stepSource = (action: 'undo' | 'redo'): boolean => {
    const step = sourceStep(sourceSteps.current, action);
    if (!step) return false;
    sourceRun.cancel();
    sourceComposing.current = false;
    setSourceSteps(step.steps);
    showSource(step.sections, step.caret);
    noteSource(!isSourceClean());
    return true;
  };
  /** The source changed: Logic hears of it with the first letter after a rest, then twice a second, so little is lost if the page dies. */
  const noteSource = (isTyped = true) => {
    if (sourceTyped.value !== isTyped) sourceTyped.set(isTyped);
    tellSteps();
    isSourceNewer.current = true;
    isSourceTouched.current = true;
    if (source.value?.stopped) source.set({ ...source.value, stopped: undefined });
    if (!chan || (sourceTimer.running && isTyped)) return;
    const tell = () => {
      if (writeSource() && sourceTyped.value) sourceTimer.after(TYPING_TOLD_MS, tell);
    };
    tell();
  };
  /** A new channel knows nothing of the text here: what is typed goes there whole, the rest comes anew. */
  function reopenSource() {
    sourceSent.current = null;
    if (!sourceTyped.value) {
      sendMsg({ t: 'source', action: 'open' });
      return;
    }
    source.set({ ...source.value!, applying: undefined });
    writeSource();
  }
  const stopOf = ({ reason, problems }: SourceStop): SourceState['stopped'] => ({ reason, words: formatWordsWith(problems, jinshuText), count: problems.length });
  function sourceAnswer(msg: Extract<ChannelServerMessage, { t: 'source' }>) {
    const cur = source.value;
    if (msg.answer === 'open') {
      // What is typed here is newer than what an earlier page left, or what was just discarded.
      if (cur && sourceTyped.value) {
        if (!msg.discarded) return;
        if (sourceTimer.running) {
          sourceSent.current = null;
          return;
        }
      }
      if (!cur) {
        // Left before it came.
        if (!msg.unfinished) return;
        endEditing();
        selectBlock(null);
      }
      sourceSent.current = new Map(msg.sections.map(part => [part.id, part]));
      openSource(msg.sections, { base: revisionNow(), session: msg.session, ...(msg.stopped ? { stopped: stopOf(msg.stopped) } : {}) }, msg.unfinished === true, msg.caret);
      return;
    }
    if (msg.answer === 'closed') {
      landFromSource(msg.at);
      return;
    }
    if (!cur) return;
    if (msg.answer === 'changed') {
      // Text typed on meanwhile stays, and stays what it was typed over: the session before.
      if (!sourceTyped.value) {
        sourceSent.current = new Map(msg.sections.map(part => [part.id, part]));
        source.set({ ...cur, session: msg.session });
      }
      followSource(msg.sections);
      return;
    }
    if (cur.applying && msg.ask !== sourceApplies.current) return;
    if (msg.answer === 'stopped') {
      stepping.current = null;
      sourceAsked.current = null;
      source.set({ ...cur, applying: undefined, stopped: stopOf(msg.stopped) });
      if (leaving.value !== null) {
        leaving.set(null);
        guard.stay();
      }
      return;
    }
    if (cur.applying === 'leave' && !isSourceNewer.current) {
      closeSource();
      return;
    }
    source.set({ ...cur, applying: undefined, stopped: undefined });
    sourceClean.current = sourceGiven.current;
    sourceTyped.set(isSourceNewer.current);
  }
  /**
   * Puts the typed Markdown source into the document as one batch; `stay` keeps source mode open. Text that would lose
   * something waits for the person's word. Where the source runs, Logic reads the text and answers.
   */
  function commitSource({ stay = false, acceptLoss = false }: { readonly stay?: boolean; readonly acceptLoss?: boolean }): FlushResult {
    let cur = source.value;
    if (!cur || cur.fetching) return 'clean';
    // An answer may have crossed with words on their way: on leaving, Logic says whether all of it is in.
    if (!sourceTyped.value && (stay || !chan || !isSourceTouched.current)) return 'clean';
    if (!cur.entered) {
      writeSource();
      isSourceNewer.current = false;
      isSourceTouched.current = true;
      sourceGiven.current = sourceText.value;
      if (!sendMsg({ t: 'source', action: 'apply', ask: ++sourceApplies.current, ...(acceptLoss ? { includeStopped: true } : {}) })) return 'refused';
      source.set({ ...cur, applying: stay ? 'stay' : 'leave', stopped: undefined });
      return 'sent';
    }
    const text = sectionsText(sourceText.value);
    // The text says again what it said before it changed the document: those changes are undone, not written back.
    if (sourceApplied.current.some(step => step.text === text)) {
      for (let step = sourceApplied.current[sourceApplied.current.length - 1]; stepPage('undo'); step = sourceApplied.current[sourceApplied.current.length - 1]) {
        sourceApplied.current = sourceApplied.current.slice(0, -1);
        cur = { ...cur, entered: step.entered };
        if (step.text === text) break;
      }
    }
    const entered = cur.entered!;
    const now = currentDoc() ?? entered;
    const read = readSource(entered);
    const ops = typedOps(read, entered, now, acceptLoss);
    const stop = stopFor(read, ops, entered, now, acceptLoss, false);
    if (stop) {
      source.set({ ...cur, stopped: stopOf(stop) });
      return 'refused';
    }
    if (ops.length === 0) {
      if (stay) source.set(cur);
      sourceClean.current = sourceText.value;
      sourceTyped.set(false);
      return 'clean';
    }
    if (command([{ ...ops[0], noteWord: note('@jinshu.note.source') }, ...ops.slice(1)]) === false) {
      source.set({ ...cur, stopped: { reason: 'refused', words: [], count: 0 } });
      return 'refused';
    }
    if (stay) {
      sourceApplied.current = [...sourceApplied.current, { text: sectionsText(sourceClean.current), entered }];
      source.set({ entered: standsFor(read, ops, entered, now, currentDoc() ?? now), base: cur.base });
      sourceClean.current = sourceText.value;
      sourceTyped.set(false);
    } else {
      source.set(null);
      if (sourceCaret.current) landFromSource(placeInSource(sourceText.value, read.original, sourceCaret.current));
    }
    return 'sent';
  }

  /**
   * Puts the text still in open fields into the document, at once; the fields stay open. `sent` waits for
   * the source, which may still refuse it (`lost` then holds the text); `refused` never left the page.
   */
  const flushDraft = (withSource = true): FlushResult => {
    const results = [commitTitle(), commitField(), ...saveHeld(), ...(withSource ? [commitSource({ stay: true })] : [])];
    return results.includes('refused') ? 'refused' : results.includes('sent') ? 'sent' : 'clean';
  };
  /** The open text field and what is typed in it; null when none is open. */
  const openDraft = (): (Omit<DraftText, 'runs'> & { readonly dirty: boolean }) | null => {
    if (editingTitle.value) return { blockId: 'doc', fieldId: 'title', text: typedTitle.current, dirty: isTitleTyped() };
    const { id, part } = opened.current;
    return id === null || activeId.value !== id ? null : { blockId: id, fieldId: part, text: textNow(), dirty: isTyped() };
  };

  onUnmount.current = () => {
    try {
      const result = flushDraft(isSourceTouched.current);
      // Words just handed back are told as such, and not once more as typed.
      if (isTypedTold.current) tellTyped();
      if (openForm.current && result !== 'refused') {
        if (chan) tellTyped();
        else {
          const form = formOps();
          if (form) writeStep(form.ops);
        }
      }
    } catch {
      // The channel already closed; the source saves what it has.
    }
  };

  /** Notes where the caret is; the bar re-renders only when a selection starts or ends, or the marks around it change. */
  const noteSelection = (text: string, range: TextRange & { readonly line?: number; readonly lineCount?: number }) => {
    selection.current = range;
    const key = `${range.start < range.end ? 1 : 0}|${marksAt(text, range, typedOptions(opened.current, text)).join(' ')}`;
    if (caretMarks.value !== key) caretMarks.set(key);
  };
  /** A switch from a plain page to a list replaces the field even while focused. */
  const onFieldBuilt = () => {
    const moved = movedCaret.current;
    if (!moved) return;
    movedCaret.current = null;
    if (heldSaves.current.has(activeId.value ?? '')) {
      const { start, end } = moved.code;
      codeEditor.setSelection(start, end);
      return;
    }
    if (moved.text) selection.current = moved.text;
    const { start, end } = caretRange();
    draftEditor.setSelection(start, end);
  };
  const caretRange = (): TextRange => {
    const held = selection.current;
    const length = draftText.value.length;
    // Noted before an edit shortened the text: the caret is taken to be at the end.
    return held && held.end <= length ? held : { start: length, end: length };
  };
  const setCaret = (range: TextRange) => {
    const length = draftText.value.length;
    const at = { start: Math.min(range.start, length), end: Math.min(range.end, length) };
    draftEditor.setSelection(at.start, at.end);
    noteSelection(draftText.value, at);
  };

  /** Shows field `part` of block `id` open, with what the document says in it; the one open before is already written. */
  const showField = (id: string, part: FieldPart, caret: TextRange | 'start' | 'end'): boolean => {
    const field = fieldIn(currentDoc(), id, part);
    if (!field || readOnly) return false;
    slash.set(null);
    letPickGo();
    activeId.set(id);
    activePart.set(part);
    takeText(field);
    isReopened.current = true;
    const length = draftText.value.length;
    setCaret(caret === 'start' ? { start: 0, end: 0 } : caret === 'end' ? { start: length, end: length } : caret);
    sendMsg({ t: 'focus', blockIds: id === tailLine.value ? [] : [field.kind === 'item' ? field.row.item.id : id] });
    return true;
  };

  /** Writes and closes whatever is being edited, on the way to block `nextId`, if any. */
  const leaveField = (nextId: string | null = null) => {
    const lose = (draft: DraftText) => {
      if (loseText(draft, false, refused.value?.words)) refused.set(null);
    };
    if (openForm.current) typeForm(null, true);
    if (linkPanel.value) linkPanel.set(null);
    if (mathOpen.value) mathOpen.set(false);
    mathRange.current = null;
    if (editingTitle.value) {
      if (commitTitle() === 'refused') lose({ blockId: 'doc', fieldId: 'title', text: typedTitle.current, runs: [] });
      editingTitle.set(false);
      isTitlePaste.current = false;
    }
    slash.set(null);
    const field = openField();
    if (commitField() === 'refused' && field) lose(draftOf(field));
    if (composing.value) composing.set(false);
    if (typingRun.current) typingRun.current.composing = false;
    for (const [id, held] of heldSaves.current) closeHeld(id, held);
    if (isOverfull.value) isOverfull.set(false);
    openEditorTyped.set(false);
    opened.current = NO_FIELD;
    settleRefused();
    afterRule.current = null;
    const made = placeNow(justMade.current)?.block;
    if (made && holdsBlock(made, nextId)) return;
    justMade.current = null;
    if (made && isBlank(made) && made.type !== 'code') command([{ op: 'delete', id: made.id, noteWord: note('@jinshu.note.delete') }]);
  };
  const endEditing = () => {
    leaveField();
    if (activeId.value === null) return;
    activeId.set(null);
    activePart.set(null);
    sendMsg({ t: 'focus', blockIds: [] });
  };
  /** Whether a text is over what one field holds, which a notice then says, with the ways to edit it. */
  const refuseLong = (id: string, part: FieldPart): boolean => {
    const block = placeNow(id)?.block;
    const field = block?.type === 'code' ? null : fieldIn(currentDoc(), id, part);
    const text = field ? fieldText(field, docFormat) : block?.type === 'code' ? block.code : '';
    if (!isOverText(text)) {
      if (tooLong.value) tooLong.set(null);
      return false;
    }
    tooLong.set({ id, canSplit: block?.type === 'paragraph' });
    return true;
  };
  /** Cuts a paragraph too long for one field into several, at sentence ends. */
  const splitLong = (id: string) => {
    tooLong.set(null);
    const block = placeNow(id)?.block;
    if (block?.type !== 'paragraph') return;
    const [first, ...rest] = runPieces(block.runs);
    command([{ op: 'replace', id, blocks: [{ ...block, runs: first }, ...rest.map(runs => paragraph(runs))], noteWord: note('@jinshu.note.split') }]);
    enterField(id, null, 'end');
  };
  /** Writes what is typed past what one paragraph holds as several, for it cannot go in first. */
  const splitTyped = () => {
    const field = openField();
    if (field?.kind !== 'paragraph') return;
    const [first, ...rest] = runPieces(typedRuns(field, typedWords()), MAX_BLOCK_CHARS).map(runs => paragraph(runs));
    isOverfull.set(false);
    const last = rest[rest.length - 1];
    if (!last || sendOps([{ op: 'replace', id: field.blockId, blocks: [{ ...first, id: field.blockId }, ...rest], noteWord: note('@jinshu.note.split') }], { base: fieldBase(), draft: draftOf(field) }) === false) return;
    showField(last.id, null, 'end');
  };
  /** Opens a text field, the caret at `caret`. */
  const enterField = (id: string, part: FieldPart, caret: TextRange | 'start' | 'end' = 'end'): boolean => {
    if (readOnly) return false;
    claimDock(dockKey);
    if (activeId.value === id && activePart.value === part && opened.current.id === id) {
      draftEditor.focus();
      return true;
    }
    if (refuseLong(id, part)) return false;
    leaveField(id);
    if (selectedNonTextId.value !== null && selectedNonTextId.value !== id) selectBlock(null);
    return showField(id, part, caret);
  };
  /** A field opened with a press: the caret goes where it landed in the shown text. */
  const pressField = (id: string, part: FieldPart, event?: Pick<ClickEvent, 'text' | 'shiftKey'>) => {
    const field = fieldIn(currentDoc(), id, part);
    const target = field?.kind === 'item' ? field.row.item.id : id;
    if (event?.shiftKey && reachPick(target)) return;
    // An item around those being picked has no cover to press.
    if (isCoarse && picked.value) {
      tapPick(target);
      return;
    }
    const pressed = event?.text;
    if (!field) return;
    if (!pressed || field.kind === 'math') {
      enterField(id, part);
      return;
    }
    // The shown text drops the marks; the caret goes past as much shorthand as the runs before the press write.
    const [before] = splitInlinesAt(field.runs, shownToInlineOffset(field.runs, pressed.offset));
    const at = offsetPast(before, fieldText(field, docFormat), shorthandOptions(field, docFormat));
    enterField(id, part, { start: at, end: at });
  };
  /** Makes block `id` the one being edited, with none of its shared text fields open. */
  const holdBlock = (id: string) => {
    if (readOnly || (placeNow(id)?.block.type === 'code' && refuseLong(id, null))) return;
    claimDock(dockKey);
    if (activeId.value === id && activePart.value === null && opened.current.id === null) return;
    leaveField(id);
    if (selectedNonTextId.value !== null && selectedNonTextId.value !== id) selectBlock(null);
    letPickGo();
    activeId.set(id);
    activePart.set(null);
    sendMsg({ t: 'focus', blockIds: [id] });
  };
  const openCode = (block: CodeBlock, caret: 'start' | 'end' | number) => {
    if (refuseLong(block.id, null)) return;
    holdBlock(block.id);
    const at = caret === 'start' ? 0 : caret === 'end' ? block.code.length : caret;
    codeCaret.current = { start: at, end: at };
    codeEditor.setSelection(at, at);
  };
  const openTitle = () => {
    // One field holds no more.
    if (isOverText(currentDoc()?.title ?? '')) {
      tooLong.set({ id: 'doc', canSplit: false });
      return;
    }
    leaveField();
    activeId.set(null);
    activePart.set(null);
    selectBlock(null);
    letPickGo();
    claimDock(dockKey);
    titleFrom.current = { text: currentDoc()?.title ?? '', base: revisionNow() };
    showTitle(titleFrom.current.text);
    editingTitle.set(true);
  };

  // ---- Moving the caret between blocks ----

  const openItem = (item: ListItem, list: ListBlock, caret: TextRange | 'start' | 'end') => {
    const cur = currentDoc();
    return cur !== null && enterField(rootList(cur, list).id, item.id, caret);
  };
  /** Goes into `block` from outside, at its start or end: its text, or its selection when it holds none. */
  const enterBlock = (block: JinshuBlock, edge: 'start' | 'end'): boolean => {
    const child = (blocks: readonly JinshuBlock[]): boolean => {
      const next = edge === 'start' ? blocks[0] : blocks[blocks.length - 1];
      return next !== undefined && enterBlock(next, edge);
    };
    switch (block.type) {
      case 'paragraph':
      case 'heading':
      case 'math':
        return enterField(block.id, null, edge);
      case 'list': {
        const item = edge === 'start' ? block.items[0] : block.items[block.items.length - 1];
        if (edge === 'end' && item.blocks?.length) return child(item.blocks);
        return openItem(item, block, edge);
      }
      case 'table': {
        const row = edge === 'start' ? block.rows[0] : block.rows[block.rows.length - 1];
        return row !== undefined && enterField(block.id, cellPart(row.id, 0), edge);
      }
      case 'code':
        openCode(block, edge);
        return true;
      case 'quote':
        return child(block.blocks);
      case 'callout':
        return edge === 'start' && allows({ block: 'callout', field: 'title' }) ? enterField(block.id, 'title', edge) : child(block.blocks);
      case 'details':
        return edge === 'end' && toggles.current.get(block.id)?.isOpen() ? child(block.blocks) : enterField(block.id, 'summary', edge);
      case 'columns':
        return child((edge === 'start' ? block.columns[0] : block.columns[block.columns.length - 1])?.blocks ?? []);
      default:
        endEditing();
        selectBlock(block.id);
        reveal(blockElementId(scope, block.id));
        return true;
    }
  };
  /** Opens an empty line below the last block. */
  const openTail = (): boolean => {
    const id = newBlockId();
    leaveField(id);
    selectBlock(null);
    claimDock(dockKey);
    tailLine.set(id);
    activeId.set(id);
    return showField(id, null, 'start');
  };
  /** Out of block `id` to what comes before (-1) or after (1) it, through the blocks around it; a line opens below a last block that is no text. */
  const leaveBlock = (id: string, step: -1 | 1): boolean => {
    const at = placeNow(id);
    if (!at) return false;
    const edge = step > 0 ? 'start' : 'end';
    const next = at.siblings[at.index + step];
    if (next) return enterBlock(next, edge);
    const { parent } = at;
    if (!parent) {
      if (step > 0) return !readOnly && at.block.type !== 'paragraph' && at.block.type !== 'heading' && openTail();
      if (docFormat === 'markdown') return false;
      openTitle();
      return true;
    }
    if (parent.type === 'columns') {
      const col = parent.columns[parent.columns.findIndex(c => c.id === at.holder) + step];
      const first = col && (step > 0 ? col.blocks[0] : col.blocks[col.blocks.length - 1]);
      if (first) return enterBlock(first, edge);
    } else if (parent.type === 'list') {
      const index = parent.items.findIndex(item => item.id === at.holder);
      if (step < 0) return openItem(parent.items[index], parent, 'end');
      return leaveItem(parent, index);
    } else if (step < 0 && parent.type === 'callout' && allows({ block: 'callout', field: 'title' })) {
      return enterField(parent.id, 'title', 'end');
    } else if (step < 0 && parent.type === 'details') {
      return enterField(parent.id, 'summary', 'end');
    }
    return leaveBlock(parent.id, step);
  };
  /** Down past item `index` of `list` and what it holds. */
  const leaveItem = (list: ListBlock, index: number): boolean => {
    const next = list.items[index + 1];
    return next ? openItem(next, list, 'start') : leaveBlock(list.id, 1);
  };
  /** Up or down out of the open field. */
  const stepField = (field: Field, step: -1 | 1): boolean => {
    const block = placeNow(field.blockId)?.block;
    if (!block) return false;
    if (field.kind === 'item') {
      const { list, index, item } = field.row;
      if (step > 0) return item.blocks?.length ? enterBlock(item.blocks[0], 'start') : leaveItem(list, index);
      if (index === 0) return leaveBlock(list.id, -1);
      const above = list.items[index - 1];
      return above.blocks?.length ? enterBlock(above.blocks[above.blocks.length - 1], 'end') : openItem(above, list, 'end');
    }
    if (field.kind === 'cell' && block.type === 'table') {
      const row = block.rows[field.rowIndex + step];
      return row ? enterField(block.id, cellPart(row.id, field.column), step > 0 ? 'start' : 'end') : leaveBlock(block.id, step);
    }
    if (step > 0 && (block.type === 'callout' || (block.type === 'details' && toggles.current.get(block.id)?.isOpen())) && block.blocks[0]) return enterBlock(block.blocks[0], 'start');
    return leaveBlock(block.id, step);
  };

  /** Whether there is something to take back or to bring again, letters in an open field included. */
  function canStep(action: 'undo' | 'redo'): boolean {
    if (readOnly) return false;
    const { canUndo, canRedo } = live.value as EditorLiveState;
    const inSource = source.value !== null ? sourceCan.value : '';
    if (action === 'undo') return isAnyTyped() || inSource.includes('undo') || (chan ? canUndo && (passed.value.length === 0 || nextUndo() !== undefined) : pageHistory.current.done.length > 0);
    // Typing in the source leaves nothing of the document's to bring back.
    return inSource !== '' ? inSource.includes('redo') : chan ? canRedo && !isRedoPassed.value : pageHistory.current.undone.length > 0;
  }
  function tellSteps() {
    if (nav) nav.setSteps(canStep('undo'), canStep('redo'));
  }
  /** Undo and redo, of the buttons, the keys and the page's `nav` alike: text still in the open field becomes a step first, so undo takes that back before anything else. */
  const stepHistory = (action: 'undo' | 'redo', forced?: Unmoved) => {
    if (readOnly || (!forced && !canStep(action))) return;
    composing.set(false);
    sourceComposing.current = false;
    takeStep(action, forced);
    typingRun.current = null;
    tellSteps();
  };
  const takeStep = (action: 'undo' | 'redo', forced?: Unmoved) => {
    const shown = source.value;
    if (shown && (shown.fetching || shown.applying === 'leave' || stepSource(action) || (action === 'redo' && sourceSteps.current.done.length > 0))) return;
    if (!isWritten()) return;
    unmoved.set(null);
    if (isUnturned.value) isUnturned.set(false);
    if (isMerged.value) isMerged.set(false);
    replaced.set(null);
    if (chan) {
      const from = currentDoc();
      const pending = [...sentBatches.current.values()].filter(batch => batch.isPending).length;
      const batchId = forced?.batchId ?? (action === 'undo' && passed.value.length > 0 && pending === 0 ? nextUndo() : undefined);
      // With nothing to redo no answer comes, and none may be waited for.
      if (!from || (action === 'redo' ? !(live.value as EditorLiveState).canRedo : passed.value.length > 0 && pending === 0 && batchId === undefined)) return;
      stepping.current = { from, behind: pending, isHere: false };
      if (shown) writeSource();
      const isAsked = sendMsg({ t: 'history', action, ...(batchId !== undefined ? { batchId } : {}), ...(forced ? { includeLaterEdits: true } : {}) });
      if (!isAsked) stepping.current = null;
      sourceAsked.current = shown && isAsked ? action : null;
      return;
    }
    const cur = currentDoc();
    if (!cur || !stepPage(action)) return;
    const now = currentDoc();
    if (source.value?.entered && now) {
      sourceAsked.current = action;
      source.set({ ...source.value, entered: now });
      followSource(namedAs(sourceText.value, textSections(documentToMarkdown(now).text, String), () => newBlockId('s')));
    }
    followField(cur);
  };
  /** One step back or on in the history of a document the page holds; false when nothing changed. */
  function stepPage(action: 'undo' | 'redo'): boolean {
    const { done, undone } = pageHistory.current;
    const isUndo = action === 'undo';
    const from = isUndo ? done : undone;
    const step = from[from.length - 1];
    const cur = writtenDoc();
    if (!step || !cur) return false;
    const ops = isUndo ? stepOps(cur, step.after, step.before) : stepOps(cur, step.before, step.after);
    isStepping.current = true;
    const isApplied = ops !== null && ops.length > 0 && command(ops) !== false && !isSame(writtenDoc(), cur);
    isStepping.current = false;
    if (isApplied) followTitle(currentDoc()!);
    const rest = from.slice(0, -1);
    // A step the page has since written over cannot be taken back, now or later.
    const to = isApplied ? [...(isUndo ? undone : done), step] : isUndo ? undone : done;
    pageHistory.current = isUndo ? { done: rest, undone: to } : { done: to, undone: rest };
    if (!isApplied) unmoved.set({ action });
    return isApplied;
  }
  /** Whether block `id` is on screen, as far as the scroll around the editor tells. */
  const isOnScreen = (id: string) => shownBlocks.get(changeCursor)?.has(id) === true;
  /**
   * Takes the caret to what an undo or redo of `before` changed, and brings that on screen. Blocks selected whole stay
   * the way to work, so the next Undo by key goes on. On touch with no field open (`wasOpen`) no keyboard comes up.
   */
  const landStep = (before: JinshuDocument, wasOpen: boolean) => {
    // The source follows on its own.
    if (source.value) return;
    const now = currentDoc();
    const found = now && stepPlace(before, now, docFormat);
    if (!now || !found) return;
    const canType = wasOpen || !isCoarse;
    if (found.at === 'title') {
      if (canType && !editingTitle.value) openTitle();
      return;
    }
    const isHeld = !wasOpen && (picked.value !== null || resting.value !== null || selectedNonTextId.value !== null);
    // Of two runs that changed places, the one moved here; not known, neither is selected.
    const moved = found.at === 'moved'
      ? [...moves.current].reverse().flatMap(ids => found.runs.filter(run => run.ids.length === ids.length && run.ids.every(id => ids.includes(id))))[0]
      : undefined;
    const place: Exclude<StepPlace, { at: 'moved' | 'title' }> = found.at !== 'moved' ? found : moved ? { at: 'blocks', ...moved } : { at: 'near', id: found.runs[0].first };
    const unit = place.at === 'field' && itemPlaceOf(now, place.part ?? '') ? place.part
      : place.at === 'gap' ? place.above ?? place.below : place.at === 'blocks' ? place.last : place.at === 'near' ? place.id : place.blockId;
    if (unit === null) return;
    const item = itemPlaceOf(now, unit);
    const at = placeOf(now, item ? item.list.id : unit)!;
    const holdsCaret = activeId.value !== null && (item
      ? holdsItem(item.item, activePart.value ?? '') || (item.item.blocks ?? []).some(block => holdsBlock(block, activeId.value))
      : holdsBlock(at.block, activeId.value));
    justMade.current = null;
    if (place.at === 'field' && activeId.value === place.blockId && activePart.value === place.part) setCaret({ start: place.caret, end: place.caret });
    else if (place.at === 'code' && activeId.value === unit) codeEditor.setSelection(place.caret, place.caret);
    else if ((place.at === 'blocks' || place.at === 'near') && holdsCaret) { /* It changed around the caret. */ }
    else if (isHeld && !isCoarse) {
      const run = pickedNow();
      // What is selected in or among it stays so.
      const isThere = run !== null && (run.ids.has(unit) || (run.parent !== null && !item && holdsBlock(at.block, run.parent.id)));
      if (place.at === 'gap') restAt({ above: place.above, below: place.below }, null);
      else if (place.at === 'near') {
        if (!run && selectedNonTextId.value === null) restAt({ above: null, below: unit }, null);
      } else if (!isThere) holdBlocks(place.at === 'blocks' ? place.first : unit, unit);
    } else if (canType) {
      const edge = place.at === 'gap' && place.above === null ? 'start' : 'end';
      if (place.at === 'field') enterField(place.blockId, place.part, { start: place.caret, end: place.caret });
      else if (place.at === 'code') openCode(at.block as CodeBlock, place.caret);
      else if (item) openItem(item.item, item.list, edge);
      else enterBlock(at.block, edge);
    }
    const top = at.top.id;
    if (isOnScreen(top)) return;
    if (placeOf(before, top)) revealBlock(top);
    else revealInsertedBlock(top);
  };

  /** The block whose field or selection is current, as the block shortcuts take it. */
  const currentPlace = () => placeNow(activeId.value ?? selectedNonTextId.value);
  /** Moves block `id` one place among its siblings; the typing before it is its own step, so undo takes back only the move. */
  const moveBlock = (id: string, step: -1 | 1) => {
    const at = placeNow(id);
    const adj = at?.siblings[at.index + step];
    if (!adj) return;
    if (!isWritten()) return;
    command([{ op: 'move', id, to: step < 0 ? { before: adj.id } : { after: adj.id }, noteWord: note(step < 0 ? '@jinshu.note.moveUp' : '@jinshu.note.moveDown') }]);
    noteMoved([id]);
  };
  const moveCurrent = (step: -1 | 1) => {
    if (picked.value) {
      movePicked(step);
      return;
    }
    if (!startStep()) return;
    const at = currentPlace();
    if (!at) return;
    const field = openField();
    const range = caretRange();
    if (field?.kind === 'item' && at.block.type === 'list') {
      const write = startStep();
      if (!write) return;
      const now = openField();
      const root = placeNow(at.block.id)?.block;
      const next = now?.kind === 'item' && root?.type === 'list' ? shiftRow(root, now.row, step) : null;
      if (next) {
        write([{ op: 'replace', id: next.id, blocks: [next], noteWord: note(step < 0 ? '@jinshu.note.moveUp' : '@jinshu.note.moveDown') }]);
        noteMoved([field.row.item.id]);
      }
      else if (field.row.list.items.length === 1 && !field.row.up) moveBlock(at.block.id, step);
      else return;
    } else moveBlock(at.block.id, step);
    if (field) setCaret(range);
  };
  /** The current block as Markdown on the clipboard, with what is typed in it. */
  const copyCurrent = () => {
    if (picked.value) {
      void copyPicked();
      return;
    }
    flushDraft();
    const item = openItemRun();
    const at = currentPlace();
    if (item) void putOnClipboard(clipBlocks(item));
    else if (at) void putOnClipboard([at.block]);
  };

  /** The op that turns `block` into `kind`, or why it cannot: content would be lost, or its kind cannot stand where the block is. */
  const turnIntoPlan = (block: JinshuBlock, kind: string): TurnPlan => {
    const op = turnIntoOp(block, kind);
    const top = placeNow(block.id)?.top ?? block;
    if (!op) return { refused: 'place' };
    let plans = turnPlans.get(top);
    if (!plans) turnPlans.set(top, (plans = new Map()));
    const key = `${block.id}|${kind}|${docFormat}`;
    const hit = plans.get(key);
    if (hit) return hit;
    const single: TurnPlan = !fits([block], op) ? { refused: 'content' } : top === block || fits([top], op) ? { op } : { refused: 'place' };
    // A list of several items, or of one that holds blocks, turns item by item.
    const plan = 'refused' in single && block.type === 'list' ? itemsPlan({ list: block, from: 0, to: block.items.length - 1 }, kind) : single;
    plans.set(key, plan);
    return plan;
  };
  const fits = (blocks: readonly JinshuBlock[], op: AnyJinshuOp) =>
    !applyOps({ version: 1, blocks } as unknown as JinshuDocument, [op], { format: docFormat }).problems.some(p => p.severity === 'error');
  /** The op that turns items of a list into `kind`: they stay among what holds the list where they can, else the list opens around them. */
  const itemsPlan = ({ list: within, from, to }: ItemSpan, kind: string): TurnPlan => {
    const cur = currentDoc();
    const at = cur && placeOf(cur, within.id);
    if (!at) return { refused: 'place' };
    const root = rootList(cur!, within);
    const noteWord = isListKind(kind) ? note('@jinshu.note.listStyle') : note('@jinshu.note.turnInto', /^h\d$/.test(kind) ? { kind: 'heading', level: Number(kind[1]) } : { kind });
    const ways = itemsAs(within.items.slice(from, to + 1), kind, docFormat);
    for (const blocks of ways) {
      for (const place of root === within ? [placeInList] : [placeInList, placeOutOfList]) {
        const next = place(root, within.id, from, to, blocks);
        const op: AnyJinshuOp = { op: 'replace', id: root.id, blocks: next, noteWord };
        if (!fits([at.top], op)) continue;
        // What replaces a block first takes its id.
        const idOf = (block: JinshuBlock) => (block === next[0] ? root.id : block.id);
        return { op, made: [idOf(blocks[0]), idOf(blocks[blocks.length - 1])] };
      }
    }
    return { refused: ways.length > 0 ? 'place' : 'content' };
  };
  const itemNow = (id: string | null): ItemPlace | null => {
    const cur = currentDoc();
    return cur && id !== null ? itemPlaceOf(cur, id) : null;
  };
  /** The item with the caret, as a run of one. */
  const openItemRun = (): PickedRun | null => {
    const field = openField();
    const cur = currentDoc();
    const run = field?.kind === 'item' && cur ? pickedRun(cur, { anchor: field.row.item.id, head: field.row.item.id }) : null;
    return run?.list ? run : null;
  };
  /** The items an action is for: those picked, or the open one. */
  const itemsNow = (): PickedRun | null => {
    const run = picked.value ? pickedNow() : openItemRun();
    return run?.list ? run : null;
  };
  /** What of a list turns into `kind`: with the caret alone a list style is the whole list's, as its numbers and boxes are. */
  const itemSpan = ({ list: within, from, to }: PickedRun, kind: string): ItemSpan =>
    !picked.value && isListKind(kind) ? { list: within!, from: 0, to: within!.items.length - 1 } : { list: within!, from, to };
  const turnItems = (kind: string) => {
    if (isUnturned.value) isUnturned.set(false);
    if (!isWritten()) return;
    const run = itemsNow();
    if (!run || (run.list!.style === kind)) return;
    const isOpen = !picked.value;
    const id = run.blocks[0].id;
    const plan = itemsPlan(itemSpan(run, kind), kind);
    if ('refused' in plan) {
      isUnturned.set(true);
      return;
    }
    const range = caretRange();
    if (isOpen) opened.current = NO_FIELD;
    if (command([plan.op]) === false) return;
    const now = itemNow(id);
    if (isOpen) {
      if (now) openItem(now.item, now.list, range);
      else enterMade(placeNow(plan.made![0])!.block, range);
    } else if (now) pickBlocks(id, run.blocks[run.blocks.length - 1].id);
    else pickBlocks(...plan.made!);
  };
  /** The first text of `block`, where typing goes on after it was made of other text. */
  const enterMade = (block: JinshuBlock, caret: TextRange | 'start') => {
    if (block.type === 'paragraph' || block.type === 'heading' || block.type === 'math') showField(block.id, null, caret);
    else if (block.type === 'list') showField(rootList(currentDoc()!, block).id, block.items[0].id, caret);
    else if (block.type === 'table') showField(block.id, cellPart(block.rows[0].id, 0), 'start');
    else if (block.type === 'code') {
      holdBlock(block.id);
      if (caret !== 'start') codeEditor.setSelection(caret.start, caret.end);
    } else if (block.type === 'details') showField(block.id, 'summary', caret);
    else if ((block.type === 'quote' || block.type === 'callout') && block.blocks[0]) enterMade(block.blocks[0], caret);
    else if (block.type === 'columns' && block.columns[0]?.blocks[0]) enterMade(block.columns[0].blocks[0], caret);
  };
  const turnInto = (id: string, kind: string) => {
    const from = placeNow(id)?.block;
    const isOpen = from !== undefined && holdsBlock(from, activeId.value);
    if (!isWritten()) return;
    const range = caretRange();
    const block = placeNow(id)?.block;
    if (!block || currentTurnInto(block) === kind) return;
    const plan = turnIntoPlan(block, kind);
    if (isUnturned.value !== 'refused' in plan) isUnturned.set('refused' in plan);
    if ('refused' in plan) return;
    command([plan.op]);
    if (!isOpen) {
      if (picked.value && plan.made) pickBlocks(...plan.made);
      return;
    }
    if (plan.made) {
      enterMade(placeNow(plan.made[0])!.block, 'start');
      return;
    }
    if (fieldIn(currentDoc(), activeId.value, activePart.value) && opened.current.id !== null) {
      followField();
      setCaret(range);
    } else enterMade(placeNow(id)?.block ?? block, range);
  };

  /** No blocks are selected together, and the keys are no longer with them. */
  const letPickGo = () => {
    if (copyFailed.value) copyFailed.set(false);
    if (picked.value) picked.set(null);
    if (resting.value) resting.set(null);
  };
  /** One selected block at a time, at any depth; selecting closes the open field, but a table keeps its own cell. */
  const selectBlock = (blockId: string | null) => {
    const leavingText = blockId !== null && (activeId.value !== null || editingTitle.value || openForm.current);
    const leavingMedia = blockId !== selectedNonTextId.value && (altOpen.value || textDialogFor.value);
    if (leavingText || leavingMedia) endEditing();
    if (blockId !== null) {
      claimDock(dockKey);
      letPickGo();
    }
    if (cameFrom.value && blockId !== cameFrom.value.parent) cameFrom.set(null);
    if (blockId !== selectedNonTextId.value) {
      altOpen.set(null);
      textDialogFor.set(null);
    }
    selectedNonTextId.set(blockId);
  };
  /** Selects block `anchor`, or the run of blocks from it to `head`, whole: the open field is written and closes. */
  const pickBlocks = (anchor: string, head = anchor) => {
    endEditing();
    selectBlock(null);
    claimDock(dockKey);
    const cur = currentDoc();
    const run = cur && pickedRun(cur, { anchor, head });
    if (!run) return;
    const isHeld = picked.value !== null || resting.value !== null;
    picked.set({ anchor, head });
    if (resting.value) resting.set(null);
    gap.current = gapAround(run);
    copyFailed.set(false);
    if (isHeld) pickKeysField.focus();
    if (head !== anchor) revealBlock(topLevelOf(head, cur) ?? head);
  };
  const gapAround = ({ siblings, from, to }: { readonly siblings: readonly JinshuBlock[]; readonly from: number; readonly to: number }): Gap => ({ above: siblings[from - 1]?.id ?? null, below: siblings[to + 1]?.id ?? null });
  /** What of a run goes on the clipboard: items as a list of their own, whose id is not one still in use. */
  const clipBlocks = (run: PickedRun): readonly JinshuBlock[] => {
    if (!run.list) return run.blocks;
    const { start, ...rest } = run.list;
    return [{ ...rest, id: newBlockId('l'), ...(start !== undefined && run.from === 0 ? { start } : {}), items: run.list.items.slice(run.from, run.to + 1) }];
  };
  const putOnClipboard = async (blocks: readonly JinshuBlock[], selection?: string, event?: EditorCommandEvent) => {
    const clip = prepareCopy(blocks, selection);
    if (!clip) {
      event?.preventDefault();
      copyFailed.set(true);
      return null;
    }
    try {
      if (chan && docFormat === 'markdown' && selection === undefined) sendMsg({ t: 'copy', id: clip.entry.id, ids: blocks.map(b => b.id) });
      await copyText(clip.content);
      if (copyFailed.value) copyFailed.set(false);
      return clip.entry;
    } catch {
      clip.discard();
      copyFailed.set(true);
      return null;
    }
  };
  const pickedNow = (): PickedRun | null => {
    const cur = currentDoc();
    return cur && picked.value ? pickedRun(cur, picked.value) : null;
  };
  /** Selects from where the caret or the selection is to `id`; false when there is neither. */
  const reachPick = (id: string): boolean => {
    const field = openField();
    const from = picked.value?.anchor ?? (field?.kind === 'item' ? field.row.item.id : activeId.value) ?? selectedNonTextId.value;
    if (readOnly || from === null || (from === id && !picked.value)) return false;
    pickBlocks(from, id);
    return true;
  };
  /** Shift with an arrow: the end that moves goes one block that way. */
  const stretchPick = (to: -1 | 1 | 'all') => {
    const run = pickedNow();
    if (!run || !picked.value) {
      const id = (to === 1 ? gap.current.below : gap.current.above) ?? gap.current.above ?? gap.current.below;
      if (id !== null && (placeNow(id) || itemNow(id))) pickBlocks(id);
      return;
    }
    if (to === 'all') {
      const isAll = run.blocks.length === run.siblings.length;
      const [first, last] = isAll && run.around !== null ? [run.around, run.around] : [run.siblings[0].id, run.siblings[run.siblings.length - 1].id];
      pickBlocks(first, last);
      return;
    }
    const next = run.siblings[run.headAt + to];
    if (next || !run.list) pickBlocks(run.siblings[run.anchorAt].id, (next ?? run.siblings[run.headAt]).id);
    else stretchPast(run.around!, to);
  };
  /** At the end of a list the reach goes on: up into the item or list around it, down to what follows that. */
  const stretchPast = (around: string, to: -1 | 1) => {
    const run = pickedRun(currentDoc()!, { anchor: around, head: around });
    if (!run) return;
    const next = run.siblings[run.headAt + to];
    if (run.list && to < 0) pickBlocks(around);
    else if (next) pickBlocks(around, next.id);
    else if (run.list) stretchPast(run.around!, to);
  };
  /** An arrow: the one block beside the selection. */
  const stepPick = (step: -1 | 1) => {
    const run = pickedNow();
    if (!run) {
      // Nothing is selected: the arrow goes on to the text beside the gap.
      const id = step < 0 ? gap.current.above ?? gap.current.below : gap.current.below ?? gap.current.above;
      const [beside, item] = [placeNow(id)?.block, itemNow(id)];
      letPickGo();
      if (item) openItem(item.item, item.list, step < 0 ? 'end' : 'start');
      else if (beside) enterBlock(beside, step < 0 ? 'end' : 'start');
      return;
    }
    const next = run.siblings[step < 0 ? run.from - 1 : run.to + 1] ?? run.siblings[step < 0 ? run.from : run.to];
    pickBlocks(next.id);
    revealBlock(topLevelOf(next.id, currentDoc()!) ?? next.id);
  };
  /** Escape: out of a field to its block, then to the block around that, then to none. */
  const stepOut = () => {
    const at = placeNow(activeId.value);
    // An empty line that is not in the document yet cannot be selected; what it stands below can.
    const above = at && at.block.id === tailLine.value && draftText.value === '' ? at.siblings[at.index - 1] : undefined;
    const made = placeNow(justMade.current);
    if (above && isObject(above)) selectBlock(above.id);
    else if (made && typedWords() === '' && isBlank(made.block) && holdsBlock(made.block, activeId.value)) {
      // Only started, it goes; the keys stay where it was.
      const beside = gapAround({ siblings: made.siblings, from: made.index, to: made.index });
      endEditing();
      restAt(beside, null);
    }
    else if (at) pickBlocks(openItemRun()?.blocks[0].id ?? (above ?? at.block).id);
    else endEditing();
  };
  const leavePick = () => {
    const run = pickedNow();
    if (run && run.around !== null) pickBlocks(run.around);
    else dropPick();
  };
  /** Nothing is selected; the keys stay below what was, so that Undo and the arrows go on from there. */
  const dropPick = () => {
    const run = pickedNow();
    if (run) restAt({ above: run.siblings[run.to].id, below: run.siblings[run.to + 1]?.id ?? null }, null);
    else letPickGo();
  };
  /** A tap on a block while selecting on touch: up to it, or back from it; the only one lets go. */
  const tapPick = (id: string) => {
    const now = picked.value;
    if (!now) return;
    if (now.anchor === id && now.head === id) picked.set(null);
    else pickBlocks(now.anchor, id);
  };
  const deletePicked = () => {
    const held = pickedNow();
    if (held) deleteRun(held);
  };
  const deleteRun = (held: PickedRun) => {
    // Without its items there is no list.
    const run = held.list && held.blocks.length === held.siblings.length ? pickedRun(currentDoc()!, { anchor: held.list.id, head: held.list.id })! : held;
    const noteWord = note('@jinshu.note.deleteBlocks', { count: held.blocks.length, of: held.list ? 'items' : 'blocks' });
    const ops: AnyJinshuOp[] = [
      ...(!run.list && keepsLine(run.siblings, run.parent, run.blocks.length) ? [{ op: 'insert' as const, at: { before: run.blocks[0].id }, blocks: [paragraph('')], noteWord }] : []),
      ...run.blocks.map(block => ({ op: 'delete' as const, id: block.id, noteWord })),
    ];
    if (command(ops) === false) return;
    const beside = gapAround(run);
    // A list in an item goes: the item it was in is what stands beside the gap.
    restAt(beside.above === null && beside.below === null ? { above: run.around, below: null } : beside, lineIn(ops));
    return true;
  };
  /** The empty line that deleting ops put in the place of the last block there. */
  const lineIn = ([first]: readonly AnyJinshuOp[]): string | null => (first.op === 'insert' ? first.blocks?.[0].id ?? null : null);
  /**
   * After blocks were deleted or let go: the empty line left in their place opens. Else nothing is selected, so no key
   * deletes more; the keys stay at the gap, where Undo brings the blocks back and an arrow goes on.
   */
  const restAt = (beside: Gap, line: string | null) => {
    const isHeld = picked.value !== null;
    selectBlock(null);
    letPickGo();
    if (line !== null) {
      showField(line, null, 'start');
      return;
    }
    if (isCoarse) return;
    gap.current = beside;
    resting.set(beside);
    if (isHeld) pickKeysField.focus();
  };
  /** Enter at the gap: a new line there. */
  const lineAtGap = () => {
    const { above, below } = gap.current;
    const beside = above ?? below;
    const item = itemNow(beside);
    if (beside === null || (!placeNow(beside) && !item)) return;
    if (item) {
      const line = listItem('', { id: newBlockId('li'), ...(item.list.style === 'task' ? { checked: false } : {}) });
      command([{ op: 'insert', at: above !== null ? { after: above } : { before: beside }, blocks: [list(item.list.style, [line])] }]);
      openItem(line, item.list, 'start');
      return;
    }
    const line = paragraph('');
    command([{ op: 'insert', at: above !== null ? { after: above } : { before: beside }, blocks: [line] }]);
    showField(line.id, null, 'start');
  };
  /** Input continues during a prevented Cut. Recheck the selection and its contents after the write. */
  const cutPicked = async () => {
    const pick = picked.value;
    const run = pickedNow();
    const id = selectedNonTextId.value;
    const object = placeNow(id)?.block;
    if (readOnly || (!run && !object)) return;
    isUncut.set(false);
    const blocks = run ? clipBlocks(run) : [object!];
    const copied = await putOnClipboard(blocks);
    if (!copied || unmounted.aborted) return;
    const now = pickedNow();
    const page = propsMemo.current;
    const locked = page?.readOnly || (page?.doc && !page.onChange) || (live.value as EditorLiveState).readOnly;
    const busy = [...idsIn(blocks)].some(key => heldRef.current.uploads?.[key] || replacing.current.has(key));
    if (!locked && !busy && !isAnyTyped() && activeId.value === null && !altOpen.value && !textDialogFor.value && !source.value) {
      if (pick && picked.value === pick && run && now && isSame(run.blocks, now.blocks) && isSame(run.list, now.list)) {
        copied.isCut = !!deleteRun(now);
      } else if (!pick && !picked.value && id && selectedNonTextId.value === id && isSame(object, placeNow(id)?.block)) {
        copied.isCut = !!deleteSelected(id);
      }
    }
    if (!copied.isCut) isUncut.set(true);
  };
  /** Remembers what a step moved, for the undo of it to select. */
  const noteMoved = (ids: readonly string[]) => {
    moves.current = [...moves.current.slice(1 - MOST_MOVES), ids];
  };
  /** The to-dos with the caret or selected, and whether all of them are done. */
  const todosNow = () => {
    const items = (pickedNow() ?? openItemRun())?.blocks.flatMap(block => (block.type === 'list' && block.style === 'task' ? block.items : [])) ?? [];
    return items.length > 0 ? { items, isDone: items.every(item => item.checked === true) } : null;
  };
  const tickItems = () => {
    const todos = readOnly ? null : todosNow();
    if (!todos) return false;
    if (!isWritten()) return true;
    const { isDone } = todos;
    command(todos.items.filter(item => (item.checked === true) === isDone).map(({ id }) => ({ op: 'update', id, attributes: { checked: !isDone }, noteWord: note('@jinshu.note.taskToggle') })));
    return true;
  };
  const tickEntry = (): MenuEntry[] => {
    const todos = todosNow();
    return todos ? [{ id: 'tick', label: jinshuText('@jinshu.editor.blockMenu.tick', { done: todos.isDone ? 'yes' : 'no' }), icon: 'check', onClick: tickItems }] : [];
  };
  /** Whether items can go under the item above them, and out of the one they are in. */
  const canIndent = (run: PickedRun) => ({ in: run.from > 0, out: itemNow(run.blocks[0].id)?.up !== null });
  const movePicked = (step: -1 | 1) => {
    const run = pickedNow();
    const beside = run && run.siblings[step < 0 ? run.from - 1 : run.to + 1];
    if (!beside) return;
    const noteWord = note('@jinshu.note.moveBlocks', { count: run.blocks.length, of: run.list ? 'items' : 'blocks' });
    if (run.list) {
      reshapePicked(root => {
        const next = shiftRow(root, { list: run.list!, index: run.from }, step, run.to);
        return next && [next];
      }, noteWord);
      return;
    }
    const to = step < 0 ? { after: run.blocks[run.blocks.length - 1].id } : { before: run.blocks[0].id };
    command([{ op: 'move', id: beside.id, to, noteWord }]);
    noteMoved(run.blocks.map(block => block.id));
    revealBlock(topLevelOf(run.blocks[step < 0 ? 0 : run.blocks.length - 1].id, currentDoc()!) ?? beside.id);
  };
  /** Changes the shape of the list the picked items are in; they stay picked. */
  const reshapePicked = (change: (root: ListBlock) => readonly JinshuBlock[] | null, noteWord: NoteWord) => {
    const run = pickedNow();
    const cur = currentDoc();
    if (!run?.list || !cur) return;
    const root = rootList(cur, run.list);
    const next = change(root);
    if (!next || command([{ op: 'replace', id: root.id, blocks: next, noteWord }]) === false) return;
    noteMoved(run.blocks.map(block => block.id));
    pickBlocks(run.siblings[run.anchorAt].id, run.siblings[run.headAt].id);
  };
  /** Tab and Shift+Tab on picked items. */
  const indentPicked = (step: 1 | -1) => {
    const run = pickedNow();
    if (!run?.list || !canIndent(run)[step > 0 ? 'in' : 'out']) return;
    const row = listRows(rootList(currentDoc()!, run.list)).find(({ item }) => item.id === run.blocks[0].id)!;
    reshapePicked(root => (step > 0 ? [indentRow(root, row, run.to)] : outdentRow(root, row, taken, run.to)), note(step > 0 ? '@jinshu.note.listIndent' : '@jinshu.note.listOutdent'));
  };
  /** The copy of `items` below the last of them; where the caret is stays. */
  const duplicateItems = (run: PickedRun): readonly ListItem[] => {
    const copies = withNewIds(run.list!.items.slice(run.from, run.to + 1));
    command([{ op: 'insert', at: { after: run.blocks[run.blocks.length - 1].id }, blocks: [listOf(copies, run.list!.style)], noteWord: note('@jinshu.note.duplicateBlocks', { count: copies.length, of: 'items' }) }]);
    return copies;
  };
  const duplicatePicked = () => {
    const run = pickedNow();
    if (!run) return;
    if (run.list) {
      const copies = duplicateItems(run);
      pickBlocks(copies[0].id, copies[copies.length - 1].id);
      return;
    }
    const blocks = withNewIds(run.blocks);
    command([{ op: 'insert', at: { after: run.blocks[run.blocks.length - 1].id }, blocks, noteWord: note('@jinshu.note.duplicateBlocks', { count: blocks.length }) }]);
    const now = currentDoc();
    const after = now && placeOf(now, run.blocks[run.blocks.length - 1].id);
    const copies = after?.siblings.slice(after.index + 1, after.index + 1 + blocks.length);
    if (copies && copies.length === blocks.length) pickBlocks(copies[0].id, copies[copies.length - 1].id);
  };
  const copyPicked = async () => {
    const run = pickedNow();
    const block = placeNow(selectedNonTextId.value)?.block;
    if (run) await putOnClipboard(clipBlocks(run));
    else if (block) await putOnClipboard([block]);
  };
  /** The blocks behind pasted text that was cut or copied here: a cut comes back as it was, a copy gets new ids. */
  const ownBlocks = (event: PasteEvent): { readonly blocks: readonly JinshuBlock[]; readonly isBack: boolean; readonly pasted?: WriteOptions['pasted'] } | null => {
    const kept = event.plain ? undefined : keptBlocks(event.text, event.html);
    const cur = currentDoc();
    if (!kept || !cur) return null;
    const here = kept.isCut ? idsIn(cur.blocks) : null;
    const isBack = here !== null && ![...idsIn(kept.blocks)].some(id => here.has(id));
    // What Markdown has no way to say of a block is said as its file would say it.
    const original = registry ? readingOf({ version: JINSHU_DOC_VERSION, blocks: kept.blocks }, registry).doc.blocks : kept.blocks;
    const copied = isBack ? kept.blocks : withNewIds(original);
    const piece = { version: JINSHU_DOC_VERSION, blocks: copied };
    const lower = docFormat === 'markdown' && checkMarkdownProfile(piece).length > 0;
    const blocks = lower ? pastedTextToBlocks(documentToMarkdown(piece).text, { format: docFormat, markdown: true }) : copied;
    const pasted = docFormat === 'markdown' && !lower ? kept.pieces?.flatMap((text, i): [string, string][] => text ? [[blocks[i].id, text]] : []) : undefined;
    return blocks.length ? { blocks, isBack, pasted } : null;
  };
  /** `blocks` as they can stand at `at`: one that cannot (a heading in a quote) gives what it holds, and its words as paragraphs. */
  const fitted = (blocks: readonly JinshuBlock[], at: Position): readonly JinshuBlock[] => {
    if (blocks.length === 0 || accepts([{ op: 'insert', at, blocks }])) return blocks;
    return blocks.flatMap(block => {
      if (block.type === 'paragraph' || accepts([{ op: 'insert', at, blocks: [block] }])) return [block];
      return fitted(blockAsText(block), at);
    });
  };
  /** A pasted paragraph too long for one block or one field as several. */
  const inPieces = (block: JinshuBlock, room = MAX_BLOCK_CHARS): JinshuBlock[] => {
    if (block.type !== 'paragraph') return [block];
    const [first, ...rest] = runPieces(block.runs, room);
    return rest.length === 0 ? [block] : [{ ...block, runs: first }, ...rest.map(runs => paragraph(runs))];
  };
  /** Pasted blocks as the document has room for: the first as they are, and the text of the others in as few paragraphs as hold it. */
  const withinRoom = (blocks: readonly JinshuBlock[]): readonly JinshuBlock[] => {
    const countOf = (list: readonly JinshuBlock[]) => {
      let count = 0;
      visitBlocks(list, { block: () => { count += 1; } });
      return count;
    };
    const room = MAX_BLOCKS - countOf(currentDoc()?.blocks ?? []);
    if (countOf(blocks) <= room) return blocks;
    const textOf = (list: readonly JinshuBlock[]) => runPieces(inOneBlock(list), MAX_BLOCK_CHARS);
    let left = room - textOf(blocks).length - 1;
    const end = blocks.findIndex(block => (left -= countOf([block])) < 0);
    return [...blocks.slice(0, end), ...textOf(blocks.slice(end)).map(runs => paragraph(runs))];
  };
  /** Says why a paste is over what a document holds; false when it was refused for something else. */
  const isPasteOver = (ops: readonly AnyJinshuOp[]): boolean => {
    const cur = currentDoc();
    const { problems } = cur ? applyOwn(cur, ops, { format: docFormat, registry, ...srcCheck() }) : { problems: [] };
    if (!problems.some(p => p.code === 'LIMIT')) return false;
    refused.set({ stale: false, words: refusalWordsWith(problems, jinshuText), blocks: [] });
    return true;
  };
  /** Pasted text as blocks; one line of it is what typing it would be, but for math in LaTeX's delimiters. */
  const textBlocks = ({ text, plain }: PasteEvent) => (plain ? plainBlocks(text) : pastedTextToBlocks(text, { format: docFormat }));
  /** Files or blocks pasted with block `after` selected, or at a gap, go in below it. */
  const pasteBlocks = (event: PasteEvent, at: Position) => {
    const paste = clipboard(event, at);
    if (!paste) return;
    const { files } = paste;
    const own = paste.own();
    const insert = (blocks: readonly JinshuBlock[]) => {
      const ops: AnyJinshuOp[] = [{ op: 'insert', at, blocks, noteWord: note('@jinshu.note.paste') }];
      if (blocks.length === 0) return false;
      if (!accepts(ops)) {
        isPasteOver(ops);
        return false;
      }
      if (command(ops, { files, pasted: own?.pasted }) === false) return true;
      const [first, last] = [blocks[0], blocks[blocks.length - 1]];
      if (pasteStep.current) pasteStep.current.after = last.type === 'list' ? (last.items[last.items.length - 1]?.id ?? last.id) : last.id;
      if (isCoarse) return true;
      // Lists pasted beside an item joined its list.
      if (first.type === 'list' && last.type === 'list' && !placeNow(first.id)) pickBlocks(first.items[0].id, last.items[last.items.length - 1].id);
      else pickBlocks(first.id, last.id);
      return true;
    };
    const read = (own?.blocks ?? paste.read() ?? textBlocks(event)).flatMap(block => inPieces(block));
    paste.put(() => {
      const within = withinRoom(read);
      if (insert(fitted(within, at))) {
        if (within !== read) isMerged.set(true);
      } else if (own) insert(plainBlocks(event.text).flatMap(block => inPieces(block)));
    });
  };
  const pasteAtPick = (event: PasteEvent) => {
    const run = pickedNow();
    const { above, below } = gap.current;
    pasteBlocks(event, run ? { after: run.blocks[run.blocks.length - 1].id } : above !== null && (placeNow(above) || itemNow(above)) ? { after: above } : below !== null && (placeNow(below) || itemNow(below)) ? { before: below } : { end: 'doc' });
  };
  /** The columns block around `id`, through whatever else holds it. */
  const columnsAround = (id: string): JinshuBlock | null => {
    let parent = placeNow(id)?.parent ?? null;
    while (parent && parent.type !== 'columns') parent = placeNow(parent.id)?.parent ?? null;
    return parent;
  };
  /** Selects the columns block around `childId`, remembering it so its path still offers the way back. */
  const stepUp = (childId: string) => {
    const parent = columnsAround(childId);
    selectBlock(parent?.id ?? null);
    if (parent) cameFrom.set({ parent: parent.id, child: childId });
  };
  /** The child a selected columns block was reached from, while it is still in there. */
  const rememberedChild = (parent: JinshuBlock): JinshuBlock | null => {
    const at = cameFrom.value;
    return at && at.parent === parent.id && holdsBlock(parent, at.child) ? placeNow(at.child)?.block ?? null : null;
  };
  /** Enter on a selected columns block: back to the child it was reached from, else into its first block. */
  const stepInto = (parent: ColumnsBlock) => {
    const remembered = rememberedChild(parent);
    if (remembered && !isTextLine(remembered)) {
      selectBlock(remembered.id);
      reveal(blockElementId(scope, remembered.id));
      return;
    }
    const child = remembered ?? parent.columns[0]?.blocks[0];
    if (child) enterBlock(child, 'end');
  };
  /** Hands the keys back to the selected block. */
  const refocusSelection = () => keysEpoch.set(keysEpoch.value + 1);
  /** Escape and Back: a field of the selected block back to the block, a nested block to the columns around it, else none. */
  const leaveSelection = () => {
    const id = selectedNonTextId.value;
    if (id === null) return;
    if (altOpen.value === id || activeId.value === id) {
      endEditing();
      altOpen.set(null);
      refocusSelection();
      return;
    }
    stepUp(id);
  };
  /** Goes to `block` as arrows do, but text opens and anything else is selected whole. */
  const openOrSelect = (block: JinshuBlock) => {
    if (isObject(block)) selectBlock(block.id);
    else enterBlock(block, 'end');
  };
  /** Selects the blocks from `first` to `last`, an object alone with its own bar. */
  const holdBlocks = (first: string, last: string) => {
    const block = placeNow(first)?.block;
    if (first === last && block && isObject(block)) selectBlock(first);
    else pickBlocks(first, last);
  };
  /** Whether deleting `count` of `siblings` leaves an empty line there: a container and the document keep one to type in. */
  const keepsLine = (siblings: readonly JinshuBlock[], parent: JinshuBlock | null, count: number) => count === siblings.length && parent?.type !== 'list';
  /** The ops that delete block `id`, or put an empty line in its place. */
  const deleteOps = (id: string): AnyJinshuOp[] => {
    const at = placeNow(id);
    const noteWord = note('@jinshu.note.delete');
    return at && keepsLine(at.siblings, at.parent, 1)
      ? [{ op: 'insert', at: { before: id }, blocks: [paragraph('')], noteWord }, { op: 'delete', id, noteWord }]
      : [{ op: 'delete', id, noteWord }];
  };
  /** Deletes the selected block. On touch the selection goes to the one before it, else to the columns around it. */
  const deleteSelected = (id: string) => {
    const write = startStep();
    const at = placeNow(id);
    if (!write || !at) return;
    const ops = deleteOps(id);
    if (write(ops) === false) return;
    if (!isCoarse) {
      restAt(gapAround({ siblings: at.siblings, from: at.index, to: at.index }), lineIn(ops));
      return true;
    }
    const before = at.index > 0 ? at.siblings[at.index - 1] : null;
    if (before) openOrSelect(before);
    else selectBlock(at?.parent?.type === 'columns' ? at.parent.id : null);
    return true;
  };
  /** Deletes a block from its menu; the caret in it goes to the block beside it. */
  const deleteBlock = (id: string) => {
    const at = placeNow(id);
    if (!at) return;
    const holdsCaret = holdsBlock(at.block, activeId.value);
    if (holdsCaret) {
      // What was typed in it comes back with it.
      justMade.current = null;
      leaveField();
      forgetField();
    }
    if (holdsBlock(at.block, selectedNonTextId.value)) selectBlock(null);
    const ops = deleteOps(id);
    if (command(ops) === false) return;
    const beside = at.siblings[at.index - 1] ?? at.siblings[at.index + 1];
    if (!isCoarse || !beside) restAt(gapAround({ siblings: at.siblings, from: at.index, to: at.index }), lineIn(ops));
    else if (holdsCaret) openOrSelect(beside);
  };
  /** A block moved or copied from its menu or by its handle is selected where there may be a keyboard, so the keys act on it and Undo takes it back. */
  const holdMoved = (id: string) => {
    if (!isCoarse && activeId.value === null && selectedNonTextId.value === null) pickBlocks(id);
  };
  const duplicateCurrent = () => {
    const at = currentPlace();
    if (picked.value) duplicatePicked();
    else if (openItemRun()) {
      if (!isWritten()) return;
      duplicateItems(openItemRun()!);
    } else if (at) duplicateBlock(at.block);
  };
  const duplicateBlock = (block: JinshuBlock) => {
    if (!isWritten()) return;
    const copy = withNewIds(placeNow(block.id)?.block ?? block);
    command([{ op: 'insert', at: { after: block.id }, blocks: [copy], noteWord: note('@jinshu.note.duplicate') }]);
    holdMoved(copy.id);
  };
  /** Asks the app for a new file for media block `block`, which keeps its id and what was written about it. */
  const replaceMedia = (block: Extract<JinshuBlock, { type: MediaBlockKind }>) => {
    if (!startStep()) return;
    replacing.current.set(block.id, { src: block.src, chapters: 'chapters' in block ? block.chapters?.length ?? 0 : 0 });
    pickMedia(block.type, null, block.id);
  };
  /** A replacement's upload landed or was given up: say so when the file changed, and hand focus back. */
  const settleReplace = (blockId: string) => {
    const asked = replacing.current.get(blockId);
    if (!asked) return;
    replacing.current.delete(blockId);
    const now = placeNow(blockId)?.block;
    if (!now || !('src' in now) || now.src === asked.src) return;
    const dropped = Math.max(0, asked.chapters - ('chapters' in now ? now.chapters?.length ?? 0 : 0));
    mediaNotice.set({ text: jinshuText('@jinshu.editor.media.replaced', { dropped }), count: mediaNotice.value.count + 1 });
    if (selectedNonTextId.value === blockId) refocusSelection();
  };
  /** Space on the selected media: plays or pauses it, or shows an image large. */
  const playOrPreview = (block: JinshuBlock) => {
    if (block.type === 'image') {
      previewId.set(block.id);
      return;
    }
    const player = players.current.get(block.id);
    if (player) void (player.paused ? player.play() : player.pause());
  };

  // Pasted or dropped files go in as media blocks the source uploads, where media is on.
  const takesFiles = !readOnly && liveState.takesFiles === true;
  // Media arrives later. Only a line that has been written can be its anchor.
  const mediaPlace = (at: Position): Position => at.after === tailLine.value ? { end: 'doc' } : at;
  // One file onto selected media replaces its file, when it is of the same kind; else the files go in after.
  const addFiles = (files: readonly PastedFile[], at: Position, replace = true, goesOn?: string, flushed = false) => {
    if (!takesFiles || files.length === 0 || (!flushed && !startStep())) return;
    const held = placeNow(selectedNonTextId.value)?.block;
    const target = replace && held && isMediaBlock(held) && files.length === 1 ? held : undefined;
    if (target) replacing.current.set(target.id, { src: target.src, chapters: 'chapters' in target ? target.chapters?.length ?? 0 : 0 });
    sendMsg({
      t: 'media',
      action: 'files',
      ...(goesOn ? { goesOn } : {}),
      files: files.map(f => ({ path: f.path, type: f.type, ...(f.name !== undefined ? { name: f.name } : {}), size: f.size })),
      at: mediaPlace(at),
      ...(target ? { replacingId: target.id } : {}),
    });
  };
  const afterFileHost = (id: string | null): Position => {
    const doc = currentDoc();
    const top = id && doc ? topLevelOf(id, doc) : null;
    return top ? { after: top } : { end: 'doc' };
  };
  /** A copy with words takes the text path. Its HTML places pictures, and separate attachments go beside it. */
  const clipboard = (event: PasteEvent, at: Position, takesBlocks = true) => {
    const html = htmlOf(event);
    const files = event.files;
    const words = event.text.trim();
    const names = new Set(files.map(file => file.name ?? file.path.split('/').pop()));
    const onlyNames = (text: string) => text.split(/\r?\n/).every(line => names.has(line.trim()));
    const shown = files.length && html && (!words || onlyNames(words)) ? visibleText(html).trim() : '';
    const justFiles = files.length > 0 && (!words || onlyNames(words)) && (!shown || onlyNames(shown));
    const isPicture = (file: PastedFile) => file.type.startsWith('image/');
    const illustrated = files.some(isPicture) && html && hasPicture(html);
    const pictures = takesFiles && takesBlocks && illustrated && !justFiles ? files.filter(isPicture) : [];
    const read = () => html ? pastedHtml(html, { ...srcCheck(), format: docFormat, text: justFiles ? undefined : event.text }, pictures) : null;
    const placed = pictures.length || (!takesFiles && illustrated) ? read() : null;
    const sources = new Set<string>();
    let addressed = 0;
    if (placed) walkBlocks(placed, block => {
      if (block.type !== 'image') return;
      sources.add(block.src);
      if (!takesFiles && /^https?:\/\//i.test(block.src)) addressed++;
    });
    const alone = justFiles && !addressed;
    const picturesCovered = addressed > 0 && addressed >= files.filter(isPicture).length;
    const separate = files.filter(file => {
      if (alone || !isPicture(file) || !event.html) return true;
      if (picturesCovered) return false;
      if (!illustrated || sources.has(file.path)) return false;
      return !file.name || ![...sources].some(src => src.endsWith('/' + file.name));
    });
    const attach = (landed?: { readonly step?: string; readonly after?: string }) => {
      if (!separate.length) return;
      const where = landed?.after ? afterFileHost(landed.after) : at.after ? afterFileHost(at.after) : at;
      if (takesFiles && !source.value) addFiles(separate, where, alone && takesBlocks, landed?.step, landed !== undefined);
      else unmoved.set({ action: 'pick' });
    };
    if (alone) {
      event.preventDefault();
      attach();
      return null;
    }
    // With attachments the page itself puts the words in, synchronously.
    const put = (words: () => void) => {
      if (!separate.length) return words();
      if (!startStep()) return event.preventDefault();
      pasteStep.current = {};
      words();
      flushDraft(false);
      const landed = pasteStep.current;
      pasteStep.current = null;
      attach(landed);
    };
    const own = () => ownBlocks(event);
    return { html, files: pictures.filter(file => sources.has(file.path)), own, put, read: () => placed ?? read() };
  };
  const pasteTooLong = () => refused.set({ stale: false, words: [jinshuText('@jinshu.editor.tooLong')], blocks: [] });
  const pasteInText = (event: PasteEvent, id: string | null, put?: () => void) => {
    const paste = event.files.length ? clipboard(event, id ? { after: id } : { end: 'doc' }, false) : { put: (words: () => void) => words() };
    if (put) paste?.put(put);
    return !!paste;
  };
  const dropOver = useLocal(false);

  const pickMedia = (kind: JinshuMediaKind, afterId: string | null, replacingId?: string) => {
    if (readOnly) return;
    if (unmoved.value?.action === 'pick') unmoved.set(null);
    sendMsg({ t: 'media', action: 'pick', kind, at: mediaPlace(afterId ? { after: afterId } : { end: 'doc' }), ...(replacingId && replacingId !== tailLine.value ? { replacingId } : {}) });
  };

  // ---- Typing ----

  /** Saves a formatting command as one step and keeps its selection. */
  const placeDraft = (next: FormattedText): void => {
    const shown = shownText.current;
    const [held, caret] = [draftText.value, caretRange()];
    writeFormat(next);
    if (!shown || !isAt(shown.id, shown.part)) return;
    const from = shown.at ?? (held === shown.text ? caret : null);
    shown.formatted = held === shown.text || held === shown.formatted?.text ? { text: draftText.value, from, to: caretRange() } : null;
  };
  const writeFormat = (next: FormattedText): void => {
    if (composing.value) composing.set(false);
    const span = changedSpan(draftText.value, next.text);
    if (span.start < span.end || span.text) draftEditor.replaceRange(span.start, span.end, span.text);
    draftEditor.setSelection(next.start, next.end);
    noteSelection(next.text, next);
    typedText.current = next.text;
    typedOver.current = { ...typedOver.current, edits: withEdit(typedOver.current.edits, span) };
    const was = shorthandOptions(openField(), docFormat);
    // What was written is plain to read: it holds while more is typed beside it.
    typedOver.current = { ...typedOver.current, composingFrom: undefined, held: undefined };
    const isSent = commitField(true) === 'sent';
    const now = shorthandOptions(openField(), docFormat);
    if (isSent) typedOver.current = { ...typedOver.current, held: heldMarks(next.text, dialectOf(docFormat), now) };
    // A link made or taken off changes how its address shows.
    const shown = isSent ? respelled(next, was, now) : next;
    if (shown.text === next.text || shown.text !== opened.current.text) return;
    const respelling = changedSpan(next.text, shown.text);
    typedText.current = shown.text;
    typedOver.current = { text: shown.text, edits: [], held: heldMarks(shown.text, dialectOf(docFormat), now) };
    draftEditor.replaceRange(respelling.start, respelling.end, respelling.text);
    draftEditor.setSelection(shown.start, shown.end);
    noteSelection(shown.text, shown);
  };

  /** Pasted blocks as list items: a list's own items, code and pictures under the item before them, of anything else its words. */
  const itemBlocks = (blocks: readonly JinshuBlock[]): JinshuBlock[] =>
    blocks.flatMap(block => ['quote', 'callout', 'columns', 'details'].includes(block.type) ? itemBlocks(blockAsText(block)) : [block]);
  const asItems = (blocks: readonly JinshuBlock[], style: ListStyle): ListItem[] => {
    const items: ListItem[] = [];
    const isTask = style === 'task';
    const add = (runs: readonly Inline[]) => items.push({ id: newBlockId('li'), runs, ...(isTask ? { checked: false } : {}) });
    for (const block of blocks) {
      if (block.type === 'list') items.push(...block.items);
      else if (block.type === 'code' || block.type === 'image') {
        if (items.length === 0) add([]);
        const last = items[items.length - 1];
        items[items.length - 1] = { ...last, blocks: [...(last.blocks ?? []), block] };
      } else for (const line of linesOf([block])) add(line);
    }
    return items;
  };

  /** A range of cells written over the open one and those after and below it, the table grown to hold it. */
  const fillCells = (field: Extract<Field, { kind: 'cell' }>, range: readonly (readonly (readonly Inline[])[])[]): boolean => {
    const grid = placeNow(field.blockId)?.block;
    if (grid?.type !== 'table') return false;
    const first = grid.rows.findIndex(row => row.id === field.rowId);
    const count = grid.rows[0].cells.length;
    const width = field.column + range[0].length;
    if (first < 0 || width > MOST_COLUMNS) return false;
    const id = grid.id;
    const ops: AnyJinshuOp[] = [];
    for (let index = count; index < width; index++) ops.push({ op: 'table-column', id, action: 'insert', index });
    let lastRow = field.rowId;
    range.forEach((cells, at) => {
      const row = grid.rows[first + at];
      lastRow = row?.id ?? newBlockId('r');
      if (!row) {
        ops.push({ op: 'table-row', id, action: 'insert', rowId: lastRow, cells: Array.from({ length: Math.max(width, count) }, (_, column) => ({ runs: cells[column - field.column] ?? [] })) });
        return;
      }
      cells.forEach((runs, along) => {
        const column = field.column + along;
        const length = inlineLength(row.cells[column]?.runs ?? []);
        if (length > 0 || runs.length > 0) ops.push({ op: 'text', target: { blockId: id, field: { cell: [lastRow, column] } }, from: 0, to: length, insert: runs });
      });
    });
    if (ops.length === 0) return true;
    ops[0] = { ...ops[0], noteWord: note('@jinshu.note.pasteCells', { count: range.length * range[0].length }) };
    if (!accepts(ops)) return false;
    command(ops);
    showField(id, cellPart(lastRow, width - 1), 'end');
    return true;
  };
  const startCut = (selection: TextRange) => {
    if (!startPaste({ selection, text: '' })) return false;
    const pending = pendingPaste.current;
    return () => { if (pendingPaste.current === pending) pendingPaste.current = null; };
  };
  // The field hides a heading's stored bold and script marks. Split the original at the visible offsets.
  const splitField = (field: Field, text: string, range: TextRange) => {
    const [before, after] = splitAt(text, range, typedOptions(field, text));
    if (field.kind !== 'heading') return [before, after];
    return [splitInlinesAt(field.stored, inlineLength(before))[0], splitInlinesAt(field.stored, inlineLength(field.stored) - inlineLength(after))[1]];
  };

  /** Starts the step of a paste, which the field may put in itself. */
  const startPaste = (event: Pick<PasteEvent, 'selection' | 'text'>) => {
    const shown = shownText.current;
    if (shown) {
      shown.at = event.selection;
      settleFormat(shown, event.selection);
    }
    const before = draftText.value;
    const at = placeInDraft(shown, event.selection);
    const write = startStep();
    if (!write) return null;
    const selection = movedRange(before, draftText.value, at);
    pendingPaste.current = { selection, text: draftText.value.slice(0, selection.start) + event.text.replace(/\r\n?/g, '\n') + draftText.value.slice(selection.end) };
    return write;
  };
  /**
   * A paste into the open field. One address links the selected words. HTML or text that reads as blocks goes in as
   * blocks, in one undo step: before the block with the caret at its start, else behind what stands before the caret,
   * which stays the block it was; in a list as items; one paragraph goes in at the caret, and so does everything in
   * a one-line field. Text alone, or what the document refuses, is left to the field as if it was typed.
   */
  const pasteInField = (event: PasteEvent) => {
    if (readOnly) return event.preventDefault();
    const before = draftText.value;
    if (!startPaste(event)) return event.preventDefault();
    const { selection } = pendingPaste.current!;
    const field = openField();
    if (!field) return event.preventDefault();
    if (event.text === '') event.preventDefault();
    const paste = clipboard(event, { after: field.blockId }, ['paragraph', 'heading', 'item'].includes(field.kind));
    paste?.put(() => {
      pasteRich(event, selection, paste);
      if (!event.defaultPrevented && event.text) {
        pasteWords(event, draftText.value, onFieldInput, false, { overflow: pasteTooLong, selection, changed: before !== draftText.value });
      }
    });
  };
  const pasteRich = (event: PasteEvent, selection: TextRange, paste: NonNullable<ReturnType<typeof clipboard>>) => {
    const { html, files } = paste;
    const write = writeStep;
    const current = draftText.value;
    const field = openField();
    if (!field) return event.preventDefault();
    const options = typedOptions(field);
    const kept = paste.own();
    if (!kept && !event.plain && !files.length && !(html && hasPicture(html)) && event.text === event.text.trim() && allows({ mark: 'link' })) {
      const linked = pasteLinkAt(current, selection, event.text, options);
      if (linked) {
        event.preventDefault();
        placeDraft(linked);
        return;
      }
    }
    if (field.kind === 'cell' && !kept) {
      const range = pastedCells({ html, text: event.text }, { ...srcCheck(), format: docFormat });
      if (range && fillCells(field, range)) {
        event.preventDefault();
        return;
      }
    }
    const cells = html || event.plain || field.kind === 'cell' ? null : cellsFromTabs(event.text, docFormat);
    const asBlocks = event.plain || /\n|\\[([]|!\[/.test(event.text) || event.text.length + current.length > MAX_BLOCK_CHARS / 3;
    const read = kept ? [] : paste.read() ?? (cells && allows({ block: 'table' }) ? [table(cells[0], cells.slice(1))] : asBlocks ? textBlocks(event) : []);
    const [before, after] = splitField(field, current, selection);
    const room = Math.max(1_000, MAX_BLOCK_CHARS - inlineLength(before) - inlineLength(after));
    const pasted = (kept?.blocks ?? read).flatMap(block => inPieces(block, room));
    if (pasted.length === 0) return;
    // HTML and Markdown can leave the spaces that separate words outside the paragraph.
    if (!kept && event.text.trim()) {
      const edge = (start: boolean) => {
        const i = start ? 0 : pasted.length - 1;
        const re = start ? /^[^\S\r\n]+/ : /[^\S\r\n]+$/;
        const block = pasted[i];
        if (block.type !== 'paragraph') return;
        const meets = start ? before.length : after.length;
        const line = (start ? /^\s*[\r\n]/ : /[\r\n]\s*$/).test(event.text);
        const space = line ? (meets ? ' ' : '') : event.text.match(re)?.[0];
        if (!space) return;
        const held = plainText(block.runs).match(re)?.[0] ?? '';
        const text = space.slice(held.length);
        if (text) pasted[i] = { ...block, runs: start ? [{ text }, ...block.runs] : [...block.runs, { text }] };
      };
      edge(true);
      edge(false);
    }
    // Looked for in what is made of it alone: in its place the last word may stand right against another.
    const from: Pasted = { event, own: kept?.blocks ?? (html || (!cells && asBlocks && !event.plain) ? read : undefined) };
    const isEmpty = before.length === 0 && after.length === 0;
    const single = pasted.length === 1 && pasted[0].type === 'paragraph' && !(kept?.isBack && isEmpty && field.kind === 'paragraph') ? pasted[0] : null;
    const inHeading = field.kind === 'heading';
    const brought = pasted.flatMap(block => holdingsOf(block).atoms);
    const spell = (runs: readonly Inline[]) => inlinesToShorthand(normalizeInlines(runs, { inHeading }), options);
    // Left to the field only where that puts in the same. Words of HTML are letters: `**a**` in it is no bold.
    if (single && !kept && event.text !== '' && (html ? spell([...before, ...single.runs, ...after]) === pendingPaste.current?.text : spell(single.runs) === event.text)) return;

    const placeInline = (pastedRuns: readonly Inline[]) => {
      const runs = isOneLine(field, docFormat) ? pastedRuns.map((run): Inline => ('break' in run ? { text: ' ' } : run)) : pastedRuns;
      const text = spell([...before, ...runs, ...after]);
      if (overFieldLimit(text)) {
        event.preventDefault();
        pasteTooLong();
        return;
      }
      const at = offsetPast(normalizeInlines([...before, ...runs], { inHeading }), text, { ...options, held: undefined });
      // With a word short, the field takes the plain text as it does any other.
      // An app token stands for its fallback words only when read with the atoms it brought.
      const written = spell(runs);
      const made = shorthandToInlines(written, { ...options, held: undefined, existingAtoms: [...options.existingAtoms, ...brought] });
      if (!isAllIn(from, made)) return;
      typedOver.current = { ...typedOver.current, atoms: [...(typedOver.current.atoms ?? []), ...brought] };
      event.preventDefault();
      placeDraft({ text, start: at, end: at });
    };
    if (single) return placeInline(single.runs);
    if (field.kind !== 'paragraph' && field.kind !== 'heading' && field.kind !== 'item') {
      // A title, caption or cell holds no blocks: their text goes in line by line.
      const gap: Inline = isOneLine(field, docFormat) ? { text: ' ' } : { break: true };
      placeInline(linesOf(pasted).flatMap((line, i) => (i > 0 ? [gap, ...line] : [...line])));
      return;
    }
    if (field.kind === 'item') {
      const { row } = field;
      const root = placeNow(field.blockId)?.block;
      let incoming = itemBlocks(pasted);
      let items = asItems(incoming, row.list.style);
      if (!isAllIn(from, items)) items = asItems((incoming = plainBlocks(event.text)), row.list.style);
      if (items.length === 0 || root?.type !== 'list') return;
      const isBefore = before.length === 0 && after.length > 0;
      // Words go on in the item, and what stands under an item without any goes under this one.
      const goesOn = isEmpty || incoming[0]?.type === 'paragraph' || (incoming[0]?.type !== 'list' && items[0].runs.length === 0);
      const under = goesOn ? (items[0].blocks ?? []) : [];
      const task = isEmpty && incoming[0]?.type === 'list' && incoming[0].style === 'task' ? incoming[0] : null;
      const first: ListItem = { ...row.item, ...(task ? { checked: items[0].checked } : {}), runs: goesOn ? normalizeInlines([...before, ...items[0].runs]) : before, ...(under.length > 0 ? { blocks: [...under, ...(row.item.blocks ?? [])] } : {}) };
      if (task) incoming[0] = { ...task, items: [first, ...task.items.slice(1)] };
      const lastItem = isBefore ? items[items.length - 1] : undefined;
      if (!isBefore && goesOn) items = items.slice(1);
      // What stood behind the caret follows what went in.
      if (!isBefore && items.length === 0 && after.length > 0 && under.length > 0) items = [{ id: newBlockId('li'), runs: [], ...(row.list.style === 'task' ? { checked: false } : {}) }];
      const placed = isBefore ? [...items, { ...row.item, runs: after }] : [first, ...items];
      const last = placed[placed.length - 1];
      const caret = { id: last.id, head: isBefore ? [] : last.runs };
      if (!isBefore) placed[placed.length - 1] = { ...last, runs: normalizeInlines([...last.runs, ...after]) };
      const blocks = placeItems(root, row.list, row.index, placed, incoming, taken);
      const ops: AnyJinshuOp[] = [{ op: 'replace', id: root.id, blocks, noteWord: note('@jinshu.note.paste', { count: placed.length }) }];
      if (!accepts(ops)) {
        if (isPasteOver(ops)) event.preventDefault();
        return;
      }
      event.preventDefault();
      if (write(ops, { files, pasted: kept?.pasted }) === false) return;
      if (pasteStep.current) pasteStep.current.after = (lastItem ?? last).id;
      const item = itemNow(caret.id);
      if (item) showPast(rootList(currentDoc()!, item.list).id, caret.id, caret.head);
      return;
    }

    const id = field.blockId;
    const own = (runs: readonly Inline[]): JinshuBlock =>
      field.kind === 'heading' ? { id, type: 'heading', level: field.level, runs: [...runs] } : { id, type: 'paragraph', runs: [...runs] };
    const layOut = (blocks: readonly JinshuBlock[]): { readonly ops: AnyJinshuOp[]; readonly caret: { readonly id: string; readonly head: readonly Inline[] } | null; readonly last: JinshuBlock; readonly afterId: string } => {
      if (before.length === 0 && after.length > 0) {
        const here = own(after);
        const ops: AnyJinshuOp[] = [...runsOps(field, normalizeInlines(after, { inHeading }), keptLetters(field, current, typedOver.current, docFormat)), { op: 'insert', at: { before: id }, blocks, noteWord: note('@jinshu.note.paste', { count: blocks.length }) }];
        return { ops, caret: { id, head: [] }, last: here, afterId: blocks[blocks.length - 1].id };
      }
      let rest = [...blocks];
      let first: JinshuBlock;
      // What was no text of its own does not go on in a line.
      if (rest[0].type === 'paragraph' && pasted[0].type === 'paragraph') {
        first = own([...before, ...rest[0].runs]);
        rest = rest.slice(1);
      } else if (before.length === 0) {
        // Only an empty block gives its place, and its id, to what is pasted.
        first = { ...rest[0], id };
        rest = rest.slice(1);
      } else {
        first = own(before);
      }
      const placed = [first, ...rest];
      const last = placed[placed.length - 1];
      let afterId = last.id;
      let caret: { readonly id: string; readonly head: readonly Inline[] } | null = null;
      if (after.length > 0 && last.type === 'paragraph' && placed.length > 1 && field.kind !== 'heading') {
        caret = { id: last.id, head: last.runs };
        placed[placed.length - 1] = { ...last, runs: [...last.runs, ...after] };
      } else if (after.length > 0) {
        const tail = field.kind === 'heading' ? heading(field.level, after) : paragraph([...after]);
        caret = { id: tail.id, head: [] };
        placed.push(tail);
      } else if (last.type === 'paragraph' || last.type === 'heading') {
        caret = { id: last.id, head: last.runs };
      }
      const noteWord = note('@jinshu.note.paste', { count: placed.length });
      const ops: AnyJinshuOp[] = [{ op: 'replace', id, blocks: placed, noteWord }];
      return { ops, caret, last: placed[placed.length - 1], afterId };
    };
    if (isEmpty && (kept || pasted[0].type === 'heading')) {
      // A link may point to the first pasted block, so keep its id too.
      const noteWord = note('@jinshu.note.paste', { count: pasted.length });
      const ops: AnyJinshuOp[] = [{ op: 'insert', at: { after: id }, blocks: pasted, noteWord }, { op: 'delete', id, noteWord }];
      if (accepts(ops)) {
        event.preventDefault();
        opened.current = NO_FIELD;
        if (write(ops, { files, pasted: kept?.pasted }) !== false && pasteStep.current) pasteStep.current.after = pasted[pasted.length - 1].id;
        enterBlock(placeNow(pasted[pasted.length - 1].id)?.block ?? pasted[pasted.length - 1], 'end');
        return;
      }
    }
    const within = withinRoom(pasted);
    let made = within;
    let laid = layOut(made);
    if (!accepts(laid.ops)) {
      if (isPasteOver(laid.ops)) {
        event.preventDefault();
        return;
      }
      const rest = fitted(pasted, { after: id });
      if (rest.length === 0) return;
      laid = layOut((made = rest));
    }
    if (!accepts(laid.ops) || !isAllIn(from, made)) return;
    event.preventDefault();
    if (write(laid.ops, { files, pasted: kept?.pasted }) !== false && pasteStep.current) pasteStep.current.after = laid.afterId;
    if (within !== pasted) isMerged.set(true);
    if (laid.caret) showPast(laid.caret.id, null, laid.caret.head);
    else {
      opened.current = NO_FIELD;
      enterBlock(placeNow(laid.last.id)?.block ?? laid.last, 'end');
    }
  };
  /** Opens a field with the caret just past `head`, the text it starts with. */
  const showPast = (id: string, part: FieldPart, head: readonly Inline[]) => {
    const field = fieldIn(currentDoc(), id, part);
    if (!field) return;
    const inHeading = field.kind === 'heading';
    const at = offsetPast(normalizeInlines(head, { inHeading }), fieldText(field, docFormat), shorthandOptions(field, docFormat));
    showField(id, part, { start: at, end: at });
  };

  /** The op that links the bare URL ending at `at` in `text`, the open field's shorthand; null when there is none, it is code or a link already, or the format has no links. */
  const urlLinkOp = (field: Field, text: string, at: number): AnyJinshuOp | null => {
    if (!takesMarks(field) || !allows({ mark: 'link' })) return null;
    const url = urlEndingAt(text, at);
    if (!url) return null;
    const options = typedOptions(field, text);
    const [head, rest] = splitAt(text, { start: url.start, end: url.start }, options);
    const from = inlineLength(head);
    const shown = text.slice(url.start, url.end);
    const [inside] = splitInlinesAt(rest, shown.length);
    if (inlinePlainProjection(inside) !== shown || !inside.every(run => isInlineRun(run) && !run.code && !run.link)) return null;
    return { op: 'mark', target: fieldTarget(field), from, to: from + shown.length, add: { link: url.href }, noteWord: note('@jinshu.note.link') };
  };

  /**
   * A space typed after a bare URL links it, as its own step after the typing: undo takes the link
   * off and keeps the text. True when it did.
   */
  const linkTyped = (field: Field, next: string, span: { readonly start: number; readonly text: string }): boolean => {
    if (!/^[ 　]$/.test(span.text)) return false;
    const op = urlLinkOp(field, next, span.start);
    if (!op || !accepts([...fieldOps(field, next, docFormat, typedOver.current), op])) return false;
    command([op]);
    const linked = openField();
    if (!linked) return true;
    takeText(linked);
    // What follows the caret reads back as it was typed.
    const caret = Math.max(0, draftText.value.length - (next.length - span.start - 1));
    setCaret({ start: caret, end: caret });
    noteTyping();
    return true;
  };

  /** What the line start `line` makes of paragraph `id`; null when it is no rule. The caret goes past `rest`'s marker, or into `next`. */
  const lineRule = (id: string, line: string, typed: (rest: string) => string): { readonly blocks: JinshuBlock[]; readonly rest: string; readonly noteWord: NoteWord; readonly nextId?: string } | null => {
    const runs = (text: string, inHeading = false) => shorthandToInlines(text, { inHeading, ...typedOptions(openField(), text) });
    const made = (block: JinshuBlock, rest: string) => ({ blocks: [block], rest, noteWord: note('@jinshu.note.turnInto', kindOf(block)) });
    const hashes = /^(#{1,4}) (.*)$/.exec(line);
    if (hashes) {
      const rest = typed(hashes[2]);
      return made(heading(hashes[1].length as HeadingLevel, runs(rest, true), { id }), rest);
    }
    const task = /^(?:- \[( |x|X)\]|\[( |x|X)?\]) (.*)$/.exec(line);
    if (task) {
      const rest = typed(task[3]);
      return made(list('task', [listItem(runs(rest), { checked: /x/i.test(task[1] ?? task[2] ?? '') })], { id }), rest);
    }
    if (/^[-*+] /.test(line)) {
      const rest = typed(line.slice(2));
      return made(list('bullet', [listItem(runs(rest))], { id }), rest);
    }
    const ordered = /^(\d{1,3})[.)] (.*)$/.exec(line);
    if (ordered) {
      const start = Number(ordered[1]);
      const rest = typed(ordered[2]);
      return made(list('ordered', [listItem(runs(rest))], { id, ...(start !== 1 ? { start } : {}) }), rest);
    }
    if (line === '$$') return made(mathBlock('', { id }), '');
    const alert = /^> \[!(note|tip|important|warning|caution)\] (.*)$/i.exec(line);
    if (alert) {
      const rest = typed(alert[2]);
      return made(callout(ALERT_TONES[alert[1].toLowerCase()], [paragraph(runs(rest))], { id }), rest);
    }
    if (docFormat === 'json' && line.startsWith('!> ')) {
      const rest = typed(line.slice(3));
      return made(callout('info', [paragraph(runs(rest))], { id }), rest);
    }
    if (line.startsWith('> ')) {
      const rest = typed(line.slice(2));
      return made(quote([paragraph(runs(rest))], { id }), rest);
    }
    if (line === '---') {
      const nextP = paragraph('');
      return { blocks: [divider({ id }), nextP], rest: '', noteWord: note('@jinshu.note.insert', { kind: 'divider' }), nextId: nextP.id };
    }
    return null;
  };

  /** `from` is what the field held before this input. */
  const onFieldInput = (next: string, event?: { readonly composing: boolean }, from?: string) => {
    const finishing = composing.value && !event?.composing;
    afterRule.current = null;
    const typedIn = openField();
    if (typedIn) beforeTyping(fieldKey(typedIn), event?.composing);
    if (composing.value !== !!event?.composing) composing.set(!!event?.composing);
    const paste = pendingPaste.current?.text === next ? pendingPaste.current : null;
    pendingPaste.current = null;
    // A letter may come from the field still showing the text from before a merge.
    if (from !== undefined && from !== typedText.current && !paste) {
      const merged = mergedText(from, typedText.current, next);
      if (merged === null && typedIn) {
        mergeDraft(from, typedText.current, draftOf(typedIn, next), true);
        draftText.set(typedText.current);
        return;
      }
      next = merged ?? next;
    }
    const before = typedText.current;
    typedText.current = next;
    if (draftText.value !== next) draftText.set(next);
    const field = openField();
    if (!field) return;
    const same = before === next;
    // A keyboard can deliver the whole marker at once and repeat it on completion.
    const span = changedSpan(finishing ? typedOver.current.composingFrom ?? before : before, next);
    // The selection may be told before the input or after it.
    const edit = editAt(before, next, paste?.selection ?? selection.current);
    const over = typedOver.current;
    const composingFrom = event?.composing ? over.composingFrom ?? before : undefined;
    typedOver.current = { ...over, composingFrom, edits: same ? over.edits : withEdit(over.edits, edit) };
    if (finishing && opened.current.sent === next) opened.current = { ...opened.current, sent: null };
    const caret = same ? caretRange().end : edit.start + edit.text.length;
    if (!same) selection.current = { start: caret, end: caret };
    if (finishing && !paste && fieldText(field, docFormat) !== opened.current.text) {
      const from = caretRange();
      followField();
      wordEnd.current = { shown: shownText.current, from, to: caretRange() };
      noteTyping();
      return;
    }
    if (paste) {
      slash.set(null);
      if (commitField(true) === 'refused') noteTyping();
      return;
    }
    if (followSlash(field, next, caret, span.text, event?.composing) || event?.composing) {
      noteTyping();
      return;
    }
    // A rule is one key's work, the one that ends its marker: other typing on a line that starts so already, a
    // paste and the field's own undo leave it alone.
    const key = finishing ? span.text.slice(-1) : span.text.length === 1 ? span.text : '';
    const ended = (rest: string) => span.start + span.text.length === next.length - rest.length;
    if (field.kind === 'paragraph' && key !== '') {
      const alert = /^[ 　]$/.test(key) ? /^\[!(note|tip|important|warning|caution)\] (.*)$/i.exec(readLineStart(next).text) : null;
      const at = alert && ended(alert[2]) ? placeNow(field.blockId) : null;
      if (alert && at?.parent?.type === 'quote' && at.index === 0) {
        const { parent } = at;
        const rest = next.slice(next.length - alert[2].length);
        const ops: AnyJinshuOp[] = [{ op: 'replace', id: parent.id, blocks: [callout(ALERT_TONES[alert[1].toLowerCase()], [paragraph(typedRuns(field, rest), { id: field.blockId }), ...parent.blocks.slice(1)], { id: parent.id })], noteWord: note('@jinshu.note.turnInto', { kind: 'callout' }) }];
        if (accepts(ops)) {
          command(ops);
          showField(field.blockId, null, 'start');
          return;
        }
      }
      // Matched on the marks as half-width; the words after a marker stay as typed.
      const { text: line, typed } = readLineStart(next);
      const rule = lineRule(field.blockId, line, typed);
      const ops: AnyJinshuOp[] = rule ? [{ op: 'replace', id: field.blockId, blocks: rule.blocks, noteWord: rule.noteWord }] : [];
      if (rule && ended(rule.rest) && (/^[ 　]$/.test(key) || line === '$$' || line === '---') && accepts(ops)) {
        // Its own step after the typing that made it: undo gives the marker back as text.
        command(ops);
        const at = Math.max(0, caret - (next.length - rule.rest.length));
        const block = placeNow(rule.nextId ?? field.blockId)?.block;
        if (block) {
          enterMade(block, { start: at, end: at });
          justMade.current = block.id;
          afterRule.current = line === '---' ? block.id : null;
        }
        return;
      }
    }
    if (key !== '' && field.kind === 'item' && field.row.list.style === 'bullet' && !field.row.up && field.row.list.items.length === 1 && !field.row.item.blocks) {
      // `- [ ] ` typed key by key is a bullet at `- `; the box that follows makes it a task list.
      const box = /^(?:\[( |x|X)?\]) (.*)$/.exec(readLineStart(next).text);
      if (box && /^[ 　]$/.test(key) && ended(box[2])) {
        const rest = next.slice(next.length - box[2].length);
        const { list: from, item } = field.row;
        command([{ op: 'replace', id: from.id, blocks: [{ ...from, style: 'task', items: [{ ...item, checked: box[1] === 'x' || box[1] === 'X', runs: typedRuns(field, rest) }] }], noteWord: note('@jinshu.note.listStyle') }]);
        const at = Math.max(0, caret - (next.length - rest.length));
        showField(from.id, item.id, { start: at, end: at });
        return;
      }
    }
    if (key && linkTyped(field, next, { start: span.start + span.text.length - 1, text: key })) return;
    noteTyping();
  };

  // ---- Enter and Backspace ----

  /** The first root item of a list leaves it: `blocks` stand in its place, what it held after them, and the items below form a list again. */
  const exitListOps = (root: ListBlock, row: ListRow, blocks: readonly JinshuBlock[]): AnyJinshuOp[] => {
    const above = root.items.slice(0, row.index);
    const below = root.items.slice(row.index + 1);
    const { start: _start, ...rest } = root;
    return [{
      op: 'replace',
      id: root.id,
      blocks: [
        ...(above.length > 0 ? [{ ...root, items: above }] : []),
        ...blocks,
        ...(row.item.blocks ?? []),
        ...(below.length > 0 ? [{ ...rest, id: newBlockId('l'), items: below }] : []),
      ],
      noteWord: note('@jinshu.note.listExit'),
    }];
  };
  const withItemText = (root: ListBlock, field: Extract<Field, { kind: 'item' }>): ListBlock =>
    editList(root, field.row.list.id, l => ({ ...l, items: l.items.map(item => (item.id === field.row.item.id ? { ...item, runs: typedRuns(field) } : item)) }));
  /** Changes the shape of the open item's list, its typed text written in, the caret kept. */
  const reshapeList = (change: (root: ListBlock, row: ListRow) => readonly JinshuBlock[], key: NoteWord['key']) => {
    const write = startStep();
    const field = openField();
    const root = placeNow(field?.blockId ?? null)?.block;
    if (!write || field?.kind !== 'item' || root?.type !== 'list') return;
    const range = caretRange();
    if (write([{ op: 'replace', id: root.id, blocks: change(root, field.row), noteWord: note(key) }]) === false) return;
    const item = itemNow(field.row.item.id);
    if (item) showField(rootList(currentDoc()!, item.list).id, field.part, range);
  };
  /** The open item comes out a level: out of a nested list, or out of the list into a paragraph. */
  const liftItem = () => {
    const write = startStep();
    const field = openField();
    if (!write || field?.kind !== 'item') return;
    const { row } = field;
    if (row.up) {
      reshapeList((root, row) => outdentRow(root, row, taken), '@jinshu.note.listOutdent');
      return;
    }
    const root = placeNow(field.blockId)?.block;
    if (root?.type !== 'list') return;
    const range = caretRange();
    const out = paragraph(typedRuns(field), { id: row.index > 0 ? newBlockId('p') : root.id });
    write(exitListOps(root, row, [out]));
    showField(out.id, null, range);
  };
  const indentItem = () => {
    const field = openField();
    if (field?.kind === 'item' && field.row.index > 0) reshapeList((root, row) => [indentRow(root, row)], '@jinshu.note.listIndent');
  };
  const outdentItem = () => {
    const field = openField();
    if (field?.kind === 'item' && field.row.up) liftItem();
  };
  const insertRowBelow = (tableId: string, column: number) => {
    const rowId = newBlockId('r');
    command([{ op: 'table-row', id: tableId, action: 'insert', rowId, noteWord: note('@jinshu.note.rowInsert') }]);
    showField(tableId, cellPart(rowId, column), 'start');
  };
  /** Tab and Shift+Tab in a table: the next or previous cell, row by row; past the last cell a row is added. */
  const stepCell = (field: Extract<Field, { kind: 'cell' }>, step: -1 | 1) => {
    const block = placeNow(field.blockId)?.block;
    if (block?.type !== 'table') return;
    const cols = block.rows[0].cells.length;
    const at = field.rowIndex * cols + field.column + step;
    if (at < 0) return;
    const row = block.rows[Math.floor(at / cols)];
    if (row) enterField(block.id, cellPart(row.id, at % cols));
    else insertRowBelow(block.id, 0);
  };
  /** The empty last block of a quote, callout, toggle or list item leaves it, as a line below; false where there is nothing to leave. */
  const leaveContainer = (id: string): boolean => {
    const at = placeNow(id);
    if (!at?.parent || at.index < at.siblings.length - 1 || at.parent.type === 'columns') return false;
    const { parent } = at;
    const noteWord = note('@jinshu.note.leave', { kind: parent.type });
    if (parent.type === 'list') {
      const cur = currentDoc()!;
      const itemId = newBlockId('li');
      command([
        { op: 'delete', id, noteWord },
        { op: 'insert', at: { after: at.holder }, blocks: [list(parent.style, [listItem([], { id: itemId, ...(parent.style === 'task' ? { checked: false } : {}) })])], noteWord },
      ]);
      showField(rootList(cur, parent).id, itemId, 'start');
      return true;
    }
    const isBare = at.siblings.length === 1 && isBlank(parent);
    if (at.siblings.length === 1 && !isBare) return false;
    // A replaced block keeps its place's id.
    const next = paragraph('', isBare ? { id: parent.id } : {});
    command(isBare
      ? [{ op: 'replace', id: parent.id, blocks: [next], noteWord }]
      : [{ op: 'delete', id, noteWord }, { op: 'insert', at: { after: parent.id }, blocks: [next], noteWord }]);
    showField(next.id, null, 'start');
    return true;
  };

  /** Enter in the open field; false leaves the key to the field. */
  const enterKey = (): boolean => {
    const at = openField();
    if (!at || at.kind === 'math') return false;
    const write = startStep();
    const field = openField();
    if (!write || !field) return true;
    const isAfterRule = afterRule.current === at.blockId;
    afterRule.current = null;
    const text = draftText.value;
    const isEmpty = text === '';
    if (isAfterRule && isEmpty) return true;
    if (at.kind === 'caption') {
      leaveSelection();
      return true;
    }
    if (at.kind === 'cell') {
      if (!stepDownColumn(at)) insertRowBelow(at.blockId, at.column);
      return true;
    }
    const [before, after] = splitField(field, draftText.value, caretRange());
    const kept = keptLetters(field, draftText.value, typedOver.current, docFormat);
    if (field.kind === 'item') {
      if (isEmpty && !field.row.item.blocks?.length) {
        liftItem();
        return true;
      }
      const { list: within, item: own } = field.row;
      if (within.style === 'task' && !before.length && after.length && caretRange().end === 0) {
        write([{ op: 'insert', at: { before: own.id }, blocks: [list('task', [listItem('', { checked: false })])] }]);
        showField(field.blockId, own.id, 'start');
        return true;
      }
      const item = listItem(after, { id: newBlockId('li'), ...(within.style === 'task' ? { checked: false } : {}) });
      const root = placeNow(field.blockId)?.block;
      if (own.blocks?.length && root?.type === 'list' && (after.length > 0 || own.blocks[0].type === 'list')) {
        write([{ op: 'replace', id: root.id, blocks: [splitItem(root, within.id, own.id, before, item)] }]);
        showField(root.id, item.id, 'start');
        return true;
      }
      write([...runsOps(field, before, kept), { op: 'insert', at: { after: field.row.item.id }, blocks: [list(field.row.list.style, [item])] }]);
      showField(field.blockId, item.id, 'start');
      return true;
    }
    if (field.kind === 'title' || field.kind === 'summary') {
      const block = placeNow(field.blockId)?.block;
      if (block?.type !== 'callout' && block?.type !== 'details') return true;
      toggles.current.get(block.id)?.set(true);
      const first = block.blocks[0];
      if (after.length === 0 && first) {
        enterBlock(first, 'start');
        return true;
      }
      const next = paragraph(after);
      write([...runsOps(field, before, kept), { op: 'insert', at: { start: block.id }, blocks: [next] }]);
      showField(next.id, null, 'start');
      return true;
    }
    const id = field.blockId;
    if (field.kind === 'paragraph') {
      const replaceWith = (made: JinshuBlock) => {
        const ops: AnyJinshuOp[] = [{ op: 'replace', id, blocks: [made], noteWord: note('@jinshu.note.turnInto', kindOf(made)) }];
        if (!accepts(ops)) return false;
        write(ops);
        enterMade(made, { start: 0, end: 0 });
        return true;
      };
      // A fence waits for Enter, so its language can be typed after the backticks.
      const fence = /^```([^\s`]*)$/.exec(readLineStart(text).text);
      if (fence && replaceWith(codeBlock('', { language: fence[1] || 'text', id }))) return true;
      const header = pipeRow(text.replace(/｜/g, '|'));
      if (header) {
        const grid = table(header, [header.map(() => '')], { id });
        if (replaceWith(grid)) {
          showField(id, cellPart(grid.rows[1].id, 0), 'start');
          return true;
        }
      }
      if (isEmpty && leaveContainer(id)) return true;
    }
    if (field.kind === 'heading' && before.length === 0 && after.length > 0) {
      // The line goes in above, and the heading stays one.
      write([...runsOps(field, after, kept), { op: 'insert', at: { before: id }, blocks: [paragraph('')] }]);
      showField(id, null, 'start');
      return true;
    }
    // The line breaks at the caret: what follows it moves into a new paragraph below, the caret at its start.
    const next = paragraph(after);
    write([...runsOps(field, before, kept), { op: 'insert', at: { after: id }, blocks: [next] }]);
    // A URL the break ends is linked last, so the first undo takes off only the link.
    const upper = fieldIn(currentDoc(), id, null);
    const upperText = upper ? fieldText(upper, docFormat) : '';
    const linking = upper && urlLinkOp(upper, upperText, upperText.length);
    if (linking) command([linking]);
    showField(next.id, null, 'start');
    return true;
  };
  const stepDownColumn = (field: Extract<Field, { kind: 'cell' }>): boolean => {
    const block = placeNow(field.blockId)?.block;
    const row = block?.type === 'table' ? block.rows[field.rowIndex + 1] : undefined;
    return row !== undefined && enterField(field.blockId, cellPart(row.id, field.column));
  };

  /** Backspace at the very start of the open field, nothing selected; false leaves the key to the field. */
  const backspaceKey = (): boolean => {
    const field = openField();
    const at = placeNow(activeId.value);
    if (!field || !at) return false;
    if (!startStep()) return true;
    const isEmpty = draftText.value === '';
    switch (field.kind) {
      case 'heading':
        turnInto(field.blockId, 'paragraph');
        return true;
      case 'math':
        if (!isEmpty) return false;
        emptyToText(field.blockId);
        return true;
      case 'title':
      case 'summary':
        if (!isEmpty || at.block.type !== (field.kind === 'title' ? 'callout' : 'details')) return false;
        if (!isBlank(placeNow(field.blockId)?.block ?? at.block)) return leaveBlock(field.blockId, -1);
        emptyToText(field.blockId);
        return true;
      case 'item':
        return joinItem();
      case 'paragraph':
        return joinParagraph(isEmpty);
      default:
        return false;
    }
  };
  /** An empty block becomes a paragraph in its place, the caret in it. */
  const emptyToText = (id: string) => {
    const write = startStep();
    if (!write) return;
    const block = placeNow(id)?.block;
    if (!block || (block.type === 'math' ? block.latex !== '' : !isBlank(block))) return;
    heldSaves.current.clear();
    write([{ op: 'replace', id, blocks: [{ id, type: 'paragraph', runs: [] }], noteWord: note('@jinshu.note.turnInto', { kind: 'paragraph' }) }]);
    justMade.current = null;
    showField(id, null, 'start');
  };
  /** An item joins the one above it; an empty one, or the first, comes out a level instead. */
  const joinItem = (): boolean => {
    const write = startStep();
    const field = openField();
    if (!write || field?.kind !== 'item') return true;
    const { row } = field;
    if (draftText.value === '' || row.index === 0) {
      liftItem();
      return true;
    }
    const prev = row.list.items[row.index - 1];
    const root = placeNow(field.blockId)?.block;
    if (prev.blocks?.length || root?.type !== 'list') return stepField(field, -1);
    const runs = normalizeInlines([...prev.runs, ...typedRuns(field)]);
    const joined: ListItem = { ...prev, runs, ...(row.item.blocks ? { blocks: row.item.blocks } : {}) };
    const next = editList(root, row.list.id, l => ({ ...l, items: [...l.items.slice(0, row.index - 1), joined, ...l.items.slice(row.index + 1)] }));
    write([{ op: 'replace', id: root.id, blocks: [next], noteWord: note('@jinshu.note.merge') }]);
    showPast(root.id, prev.id, prev.runs);
    return true;
  };
  /** A paragraph joins what is above it, the caret at the join; the first one in a quote or callout comes out of it. */
  const joinParagraph = (isEmpty: boolean): boolean => {
    const write = startStep();
    const at = placeNow(activeId.value);
    if (!write || at?.block.type !== 'paragraph') return true;
    const own = at.block;
    const id = own.id;
    const noteWord = note('@jinshu.note.merge');
    const prev = at.siblings[at.index - 1];
    const { parent } = at;
    if (!prev) {
      if (!parent || parent.type === 'columns') return false;
      const hasTitle = parent.type === 'details' || (parent.type === 'callout' && !!parent.title?.length);
      if (hasTitle || parent.type === 'list') {
        // Empty with others after it, it goes; the caret ends the title or item above.
        if (isEmpty && (at.siblings.length > 1 || parent.type === 'list')) write([{ op: 'delete', id, noteWord }]);
        opened.current = NO_FIELD;
        if (parent.type === 'list') return enterField(rootList(currentDoc()!, parent).id, at.holder, 'end');
        return enterField(parent.id, parent.type === 'details' ? 'summary' : 'title', 'end');
      }
      const ops: AnyJinshuOp[] = at.siblings.length === 1
        ? [{ op: 'replace', id: parent.id, blocks: [{ ...own, id: parent.id }], noteWord }]
        : [{ op: 'move', id, to: { before: parent.id }, noteWord }];
      write(ops);
      justMade.current = null;
      showField(at.siblings.length === 1 ? parent.id : id, null, 'start');
      return true;
    }
    if (prev.type === 'paragraph' || prev.type === 'heading') {
      const ops: AnyJinshuOp[] = [{ op: 'merge', id, noteWord }];
      if (!accepts(ops)) return false;
      write(ops);
      showPast(prev.id, null, prev.runs);
      return true;
    }
    if (isEmpty) {
      write([{ op: 'delete', id, noteWord }]);
      opened.current = NO_FIELD;
      return enterBlock(placeNow(prev.id)?.block ?? prev, 'end');
    }
    if (prev.type === 'list') {
      const rows = listRows(prev);
      const last = rows[rows.length - 1].item;
      if (!last.blocks?.length) {
        const root = rootList(currentDoc()!, prev).id;
        write([{ op: 'text', target: { blockId: last.id }, from: inlineLength(last.runs), to: inlineLength(last.runs), insert: own.runs, noteWord }, { op: 'delete', id, noteWord }]);
        showPast(root, last.id, last.runs);
        return true;
      }
    }
    // Text cannot join a picture or a quote: it goes to it instead, as an arrow would.
    openOrSelect(prev);
    return true;
  };

  // ---- The slash menu ----

  /** The kinds each word of `query` finds, by a name or a search word. */
  const matchSlash = (query: string): SlashChoice[] => {
    // A space right after the slash: it is one of a text.
    if (/^\s/.test(query)) return [];
    const words = query.toLowerCase().split(/\s+/).filter(Boolean);
    return slashChoices.filter(({ item, label }) => {
      const names = item.keywords.split(' ');
      return words.every(q => label.toLowerCase().includes(q) || names.some(name => (/^[\x00-\x7f]*$/.test(q) ? name.startsWith(q) : name.includes(q))));
    });
  };
  /** The choice Enter takes; none yet (-1) after other words on the line, where the slash may be one of the text, until an arrow or enough of a kind's name chooses one. */
  const firstSlash = (text: string, at: number, query: string): number => {
    if (text.slice(text.lastIndexOf('\n', at - 1) + 1, at).trim() === '') return 0;
    const name = query.toLowerCase().trim();
    const choices = matchSlash(query).map(({ item, label }) => [label.toLowerCase(), ...item.keywords.split(' ')]);
    const named = choices.findIndex(names => names.includes(name));
    // Two letters start too many words: "and /or".
    return named >= 0 || name.length < (/^[\x00-\x7f]*$/.test(name) ? 3 : 2) ? named : choices.findIndex(names => names.some(word => word.startsWith(name)));
  };
  const slashChoice = (): SlashChoice | undefined => {
    const choices = matchSlash(slash.value?.query ?? '');
    return choices[Math.min(slashIndex.value, choices.length - 1)];
  };
  /**
   * Opens the menu for a slash typed where one can start a command, and follows the words typed after it;
   * it closes once nothing matches, so a slash meant as one stays text. True while it is open.
   */
  const followSlash = (field: Field, text: string, caret: number, inserted: string, inWord = false): boolean => {
    const cur = slash.value;
    if (cur && cur.at !== null && caret > cur.at && /[/／、]/.test(text[cur.at] ?? '')) {
      const query = text.slice(cur.at + 1, caret);
      if (query === cur.query) return true;
      const isOpen = query.length < 24 && matchSlash(query).length > 0;
      slash.set(isOpen ? { at: cur.at, query } : null);
      slashIndex.set(firstSlash(text, cur.at, query));
      return isOpen;
    }
    if (cur) slash.set(null);
    if (!/^[/／、]/.test(inserted) || (field.kind !== 'paragraph' && field.kind !== 'heading' && field.kind !== 'item')) return false;
    const query = inserted.slice(1);
    if (query && (!inWord || query.length >= 24 || !matchSlash(query).length)) return false;
    const at = caret - inserted.length;
    const before = text.slice(0, at);
    const starts = before === '' || /\s$/.test(before) || (inserted[0] !== '、' && /[([{（［｛【〔「『《〈“‘]$/.test(before));
    if (!starts || marksAt(text, { start: caret, end: caret }, typedOptions(field, text)).includes('`')) return false;
    slash.set({ at, query });
    slashIndex.set(firstSlash(text, at, query));
    return true;
  };
  /** Mod+/: the slash menu without a slash; what it makes goes below a line with text. */
  const toggleSlash = () => {
    const kind = openField()?.kind;
    if (slash.value) slash.set(null);
    else if (kind === 'paragraph' || kind === 'heading' || kind === 'item') {
      slash.set({ at: null, query: '' });
      slashIndex.set(0);
    }
  };
  const pickSlash = (kind: string) => {
    const cur = slash.value;
    const edited = typedEdits();
    slash.set(null);
    if (cur && cur.at !== null) {
      // Only the slash and the words after it go; the rest of the line stays.
      const text = draftText.value.slice(0, cur.at) + draftText.value.slice(cur.at + 1 + cur.query.length);
      typedOver.current = edited;
      draftText.set(text);
      typedText.current = text;
      selection.current = { start: cur.at, end: cur.at };
    }
    insertKind(kind);
  };

  // ---- Inserting ----

  /** Where a new block goes: in place of the empty line the caret is in, or below the block, out to where its type can stand. */
  const insertOps = (made: JinshuBlock, after: string | null | undefined): { readonly ops: readonly AnyJinshuOp[]; readonly id: string; readonly isTextIn?: boolean } => {
    const field = after === undefined ? openField() : null;
    const isEmptyLine = field !== null && draftText.value === '' && !(field.kind === 'item' && field.row.item.checked);
    const root = field?.kind === 'item' ? placeNow(field.blockId)?.block : null;
    if (field?.kind === 'item' && root?.type === 'list') {
      const { list: within, index, item, up } = field.row;
      const typed = withItemText(root, field);
      const held = item.blocks ?? [];
      const outside = (from: number, blocks: readonly JinshuBlock[]) => (up ? [placeInList, placeOutOfList] : [placeInList]).map(place => place(typed, within.id, from, index, blocks));
      // An empty item gives its place; else it goes under the item's words, or below the item with the list going on after it.
      const ways = isEmptyLine ? outside(index, [made, ...held]) : [
        ...(made.type === 'divider' ? [] : [[editList(typed, within.id, l => ({ ...l, items: l.items.map(own => (own.id === item.id ? { ...own, blocks: [made, ...held] } : own)) }))]]),
        ...outside(index + 1, [made]),
      ];
      for (const blocks of ways) {
        const ops: AnyJinshuOp[] = [{ op: 'replace', id: root.id, blocks, noteWord: note('@jinshu.note.insert', kindOf(made)) }];
        // What replaces a block first takes its id.
        if (accepts(ops)) return { ops, id: blocks[0] === made ? root.id : made.id, isTextIn: true };
      }
    }
    const at = placeNow(after === undefined ? activeId.value ?? workedTop : after);
    const isEmptyBlock = after === undefined && at !== null && ((field?.kind === 'paragraph' && isEmptyLine) || (justMade.current === at.block.id && isBlank(at.block)));
    if (isEmptyBlock) {
      const ops: AnyJinshuOp[] = [{ op: 'replace', id: at.block.id, blocks: [{ ...made, id: at.block.id }], noteWord: note('@jinshu.note.turnInto', kindOf(made)) }];
      if (accepts(ops)) return { ops, id: at.block.id };
    }
    const noteWord = note('@jinshu.note.insert', kindOf(made));
    for (let around = at; around; around = placeNow(around.parent?.id ?? null)) {
      // A quote holds words; a table or picture asked for beside one goes below it.
      if (around.parent?.type === 'quote' && !QUOTED.has(made.type)) continue;
      const ops: AnyJinshuOp[] = [
        { op: 'insert', at: { after: around.block.id }, blocks: [made], noteWord },
        // The empty line it was asked for on does not stay behind.
        ...(isEmptyBlock && at.siblings.length > 1 && around.block.id !== at.block.id ? [{ op: 'delete' as const, id: at.block.id, noteWord }] : []),
      ];
      if (accepts(ops)) return { ops, id: made.id };
    }
    return { ops: [{ op: 'insert', at: { end: 'doc' }, blocks: [made], noteWord }], id: made.id };
  };
  /** Inserts `made` and puts the caret inside; `after` names the block it goes below, else it goes where the caret is. */
  const insertBlock = (input: JinshuBlock, after?: string | null, own?: SlashChoice) => {
    if (readOnly) return;
    const made = fitFormat(input);
    const write = startStep();
    if (!write) return;
    if (after !== undefined) leaveField();
    const { ops, id } = insertOps(made, after);
    opened.current = NO_FIELD;
    heldSaves.current.clear();
    selectBlock(null);
    write(ops, { own });
    revealInsertedBlock(id);
    const landed = placeNow(id);
    if (!landed) return;
    justMade.current = null;
    if (landed.block.type === 'divider') {
      const next = landed.siblings[landed.index + 1];
      if (next && isTextLine(next)) {
        enterField(next.id, null, 'start');
        return;
      }
      const below = paragraph('');
      command([{ op: 'insert', at: { after: id }, blocks: [below] }]);
      showField(below.id, null, 'start');
      return;
    }
    if (own) selectBlock(id);
    else if (landed.block.type === 'math') showField(id, null, 'end');
    else enterMade(landed.block, { start: 0, end: 0 });
    justMade.current = id;
  };
  const insertKind = (kind: string, after?: string | null, size?: { readonly rows: number; readonly columns: number }) => {
    const media = SLASH_ITEMS.find(item => item.id === kind)?.media;
    if (media) {
      if (!startStep()) return;
      const field = after === undefined ? openField() : null;
      // The empty line becomes the picked media; a canceled pick leaves it empty.
      const replacingId = field?.kind === 'paragraph' && draftText.value === '' ? field.blockId : undefined;
      const target = after !== undefined ? after : activeId.value ?? workedTop;
      endEditing();
      pickMedia(media, target, replacingId);
      return;
    }
    if (kind === 'table' && isCoarse && !size) {
      tableOpen.set({ after });
      return;
    }
    const own = customKinds.find(({ item }) => item.id === kind);
    insertBlock((own && customBlockMade(props.customBlocks, kind)) ?? emptyBlock(kind, size), after, own);
  };

  // ---- Formats ----

  /** The open text field as a format or link applies to it; null when none is open that takes marks. */
  const linkRange = useRef<TextRange | null>(null);
  const mathRange = useRef<TextRange | null>(null);
  const followLink = (before: string, after: string, edits?: readonly { readonly start: number; readonly end: number; readonly text: string }[]) => {
    const range = linkRange.current!;
    const next = movedRange(before, after, range, edits);
    const target = linkTargetAt(after, next, typedOptions(openField()));
    if (isSame(target, linkPanel.value!.target) && before.slice(range.start, range.end) === after.slice(next.start, next.end)) linkRange.current = next;
    else {
      linkPanel.set(null);
      typeForm(null, true);
    }
  };
  const inlineField = () => {
    const field = openField();
    if (!field || !takesMarks(field)) return null;
    const range = linkPanel.value ? linkRange.current! : mathOpen.value && mathRange.current ? mathRange.current : caretRange();
    return { field, inHeading: field.kind === 'heading', text: draftText.value, range, options: typedOptions(field) };
  };
  /** A command for the words picked works on the text its field shows. */
  const startInline = () => {
    const shown = shownText.current;
    if (shown?.at && isAt(shown.id, shown.part)) settleFormat(shown, shown.at);
    return startStep();
  };
  const applyFormatButton = (mark: ShorthandMark) => {
    if (!startInline()) return;
    const at = inlineField();
    if (!at || (at.inHeading && HEADING_LESS.includes(mark))) return;
    placeDraft(toggleMarkAt(at.text, at.range, mark, markPlaceholder, at.options));
    draftEditor.focus();
  };
  /** Opens the link panel, on the link at the caret or the selected words; Mod+K without a `place` takes the nearest button. */
  const openLink = (place?: 'toolbar' | 'bubble') => {
    if (!startInline()) return;
    const at = inlineField();
    if (!at || !allows({ mark: 'link' })) return;
    linkRange.current = at.range;
    const target = linkTargetAt(at.text, at.range, at.options);
    linkPanel.set({ place: place ?? (env.pointer === 'fine' && at.range.start < at.range.end ? 'bubble' : 'toolbar'), target });
  };
  const openMath = (): boolean => {
    if (!startInline()) return false;
    mathRange.current = inlineField()?.range ?? null;
    mathOpen.set(true);
    return true;
  };
  const insertInlineMath = (latex: string) => {
    if (!startStep()) return;
    const at = inlineField();
    if (!at) return;
    openForm.current = null;
    mathOpen.set(false);
    mathRange.current = null;
    placeDraft(mathAt(at.text, at.range, latex, at.options));
    draftEditor.focus();
  };
  const insertLink = (href: string, label: string) => {
    if (!startStep()) return;
    const at = inlineField();
    if (!at) return;
    openForm.current = null;
    linkPanel.set(null);
    placeDraft(linkAt(at.text, at.range, href, label, at.options));
    draftEditor.focus();
  };
  const removeLink = () => {
    if (!startStep()) return;
    const at = inlineField();
    if (!at) return;
    openForm.current = null;
    linkPanel.set(null);
    placeDraft(unlinkAt(at.text, at.range, at.options));
    draftEditor.focus();
  };

  /** The scroll's visible height, taken as the page's above the keyboard. */
  const typewriterSpan = () => Math.max(1, Math.round((env.viewport?.height ?? 0) - env.keyboard.height));
  /** Brings the caret's line to the middle of the scroll, once per line it moves to. */
  const centerCaretLine = (sel: { readonly line?: number; readonly lineCount?: number }) => {
    if (!props.typewriterMode || sel.line === undefined || !sel.lineCount) return;
    const at = `${activeId.value}|${activePart.value ?? ''}|${sel.line}|${sel.lineCount}`;
    if (caretLineAt.current === at) return;
    caretLineAt.current = at;
    const middle = (fieldHeight.current * (sel.line + 0.5)) / sel.lineCount;
    const height = typewriterSpan();
    caretLineBox.set({ top: Math.round(middle - height / 2), height });
    reveal(`jinshu-${scope}-caret-line`, { block: 'start' });
  };

  const listRef = useList();
  const openedAnchorRef = useRef<{ key: string | undefined; anchor?: { readonly index: number; readonly align: 'start' } } | null>(null);

  const findOf = (query = findQuery.value, options = { matchCase: matchCase.value, regex: findRegex.value }) => findPattern(query, options);
  /** Makes match `at` current and scrolls its block into view. */
  const showHit = (hits: readonly FindHit[], at: number) => {
    replaced.set(null);
    findAt.set(at);
    const hit = hits[at];
    if (hit) travel(hit.blockId, cur => landOnHit(cur, scope, hit, aim, drawn));
  };
  /** Starts over at the first match of a changed search. */
  const restartFind = (query: string, options: { matchCase: boolean; regex: boolean }) => {
    const pattern = findOf(query, options);
    const cur = currentDoc();
    showHit(pattern && cur ? findHits(cur, pattern, 1, unreadable) : [], 0);
  };
  /** Opens find holding the selected words, one line of plain text, with the field's text selected to type over. */
  const openFind = (withReplace: boolean) => {
    const open = inlineField();
    const range = caretRange();
    const picked = open && range.end > range.start ? draftText.value.slice(range.start, range.end) : '';
    const query = picked !== '' && picked.length <= 200 && !picked.includes('\n') && !SHORTHAND_MARKS.some(mark => picked.includes(mark)) ? picked : findQuery.value;
    if (query !== findQuery.value) {
      findQuery.set(query);
      restartFind(query, { matchCase: matchCase.value, regex: findRegex.value });
    }
    replaced.set(null);
    if (withReplace) showReplace.set(true);
    showFind.set(true);
    findField.focus();
    findField.setSelection(0, query.length);
  };
  const closeFind = () => {
    showFind.set(false);
    if (isKeyboardBar || currentId || holdsKeys || !floatsDock) focusDocument();
    else findButton.focus();
  };
  /** Escape: the caret goes behind the current match, or back to where it was. */
  const leaveFind = () => {
    const cur = currentDoc();
    if (!cur || !currentHit || readOnly) return closeFind();
    showFind.set(false);
    const { field: { target }, to } = currentHit;
    const { blockId: id } = target;
    const item = itemNow(id);
    const [at, part] = item ? [rootList(cur, item.list).id, item.item.id] : [id, typeof target.field === 'object' ? cellPart(...target.field.cell) : target.field ?? null];
    const block = placeNow(at)?.block;
    if (block?.type === 'code') return openCode(block, to);
    const field = fieldIn(cur, at, part);
    if (!field) return holdBlocks(currentHit.blockId, currentHit.blockId);
    const caret = field.kind === 'math' ? to : offsetPast(splitInlinesAt(field.runs, to)[0], fieldText(field, docFormat), shorthandOptions(field, docFormat));
    if (opened.current.id === at && activePart.value === part) {
      setCaret({ start: caret, end: caret });
      draftEditor.focus();
    } else enterField(at, part, { start: caret, end: caret });
  };
  const stepFind = (by: 1 | -1) => {
    const pattern = findOf();
    const cur = currentDoc();
    const hits = pattern && cur ? findHits(cur, pattern, FIND_CAP, unreadable) : [];
    if (hits.length === 0) return;
    showHit(hits, (Math.min(findAt.value, hits.length - 1) + by + hits.length) % hits.length);
  };
  const setMatchCase = (on: boolean) => {
    matchCase.set(on);
    restartFind(findQuery.value, { matchCase: on, regex: findRegex.value });
  };
  const setFindRegex = (on: boolean) => {
    findRegex.set(on);
    restartFind(findQuery.value, { matchCase: matchCase.value, regex: on });
  };
  // Open fields save first, so a replacement lands on what they hold; the open one then takes the new text.
  const saveOpenFields = (): boolean => {
    slash.set(null);
    if (!isWritten()) return false;
    if (opened.current.id === null) endEditing();
    return true;
  };
  /** Replaces `hits` as one batch: one undo step. */
  const replaceHits = (hits: readonly FindHit[], pattern: FindPattern) => {
    const noteWord = note('@jinshu.note.replace', { text: findQuery.value });
    const ops = replaceOps(hits, replaceQuery.value, pattern, docFormat).map(op => ({ ...op, noteWord }));
    return ops.length > 0 && command(ops) !== false;
  };
  // The replacement is plain text taking the marks of the text it replaces.
  const runReplaceOne = () => {
    const pattern = findOf();
    if (!pattern?.ok) return;
    if (!saveOpenFields()) return;
    const cur = currentDoc();
    const hits = cur ? findHits(cur, pattern, FIND_CAP, unreadable) : [];
    if (hits.length === 0) return;
    const at = Math.min(findAt.value, hits.length - 1);
    const hit = hits[at];
    replaceHits([hit], pattern);
    followField();
    // The next match is the one after the new text, so a replacement that matches again is not stepped on.
    const replacedLen = hit.field.mathId
      ? replacementFor(replaceQuery.value, hit.match, pattern).length
      : inlinePlainProjection(replacementInlines(hit.field, hit, replaceQuery.value, pattern, docFormat)).length;
    const end = hit.from + replacedLen;
    const after = currentDoc();
    const next = after ? findHits(after, pattern, FIND_CAP, unreadable) : [];
    const inside = next.filter(h => sameTarget(h.field.target, hit.field.target) && h.from >= hit.from && h.from < end).length;
    showHit(next, at + inside < next.length ? at + inside : 0);
  };
  // Every match, uncapped, in one step.
  const runReplaceAll = () => {
    const pattern = findOf();
    if (!pattern?.ok) return;
    if (!saveOpenFields()) return;
    // Where the source runs: a long document's matches would outgrow one message.
    if (chan) {
      sendMsg({ t: 'replace', query: findQuery.value, matchCase: matchCase.value, regex: findRegex.value, replacement: replaceQuery.value });
      return;
    }
    const cur = currentDoc();
    if (!cur) return;
    const hits = findHits(cur, pattern, Infinity, unreadable);
    const done = replaceHits(hits, pattern);
    followField();
    findAt.set(0);
    replaced.set(done ? { count: hits.length } : { count: 0, skipped: hits.length });
  };

  const nearCell = useNearCell();
  const load = useLoad();
  const renderCtxMemo = useRef<BlockRenderContext | null>(null);
  const coarseViewCtxMemo = useRef<BlockRenderContext | null>(null);
  const pressCtxMemo = useRef<BlockRenderContext | null>(null);
  const streamCtxMemo = useRef<BlockRenderContext | null>(null);
  const findCacheRef = useRef<{
    doc: JinshuDocument;
    query: string;
    matchCase: boolean;
    regex: boolean;
    hits: FindHit[];
  } | null>(null);

  const stableRenderCallbacks = stableCallbacks(live, {
    resolveSrc: props.resolveSrc,
    onLinkClick: props.onLinkClick,
    onInPageLink: (id: string) => {
      const held = currentDoc();
      const resolved = held && revealTargetId(held, id);
      if (!resolved) return;
      if (props.nav) props.nav.scrollTo(resolved);
      else goTo(resolved);
    },
    onFileClick: props.onFileClick,
    // A second press previews with a mouse; on touch, a selected image is already where it can be edited.
    onOpenImage: readOnly
      ? undefined
      : (blockId: string, details: { readonly clicks: number }) => {
          if (selectedNonTextId.value !== blockId) selectBlock(blockId);
          else if (!isCoarse && details.clicks >= 2) previewId.set(blockId);
        },
    onPressMedia: (blockId: string, details: { readonly shiftKey?: boolean }) => pressBlock(blockId, { shiftKey: details.shiftKey === true }),
    onUpdateCustomAttributes: readOnly
      ? undefined
      : (blockId: string, attributes: Record<string, unknown>) => {
          command([{ op: 'update', id: blockId, attributes, noteWord: note('@jinshu.note.custom') }]);
        },
  });
  const activePlace = doc && activeId.value !== null ? placeOf(doc, activeId.value) : null;
  const activeBlock = activePlace?.block ?? null;
  const activeField = activeBlock ? fieldOf(activeBlock, activePart.value) : null;
  const activeTopId = activePlace?.top.id ?? null;
  const selectedTopId = doc && selectedNonTextId.value ? topLevelOf(selectedNonTextId.value, doc) ?? selectedNonTextId.value : null;
  if (activeId.value || selectedNonTextId.value) lastWorked.set(activeId, (activeTopId ?? activeId.value ?? selectedNonTextId.value)!);
  const marksTaken: MarksTaken = readOnly || source.value !== null || !takesMarks(activeField) ? 'none' : activeField?.kind === 'heading' ? 'heading' : 'all';
  const outlineHeadings = doc ? extractOutline(doc) : [];

  const hasMedia = liveState.hasMedia === true;

  // The toolbar inserts where the person last worked.
  const workedId = lastWorked.get(activeId);
  const workedTop = workedId && doc ? topLevelOf(workedId, doc) : null;
  // Labels are worded while rendering; the keys and the typing that search them are handled later.
  const slashChoices: readonly SlashChoice[] = activeField === null
    ? []
    : [...SLASH_ITEMS.filter(item => (!item.media || hasMedia) && allows({ block: blockOfKind(item.id) })).map(item => ({ item, label: blockTypeLabel(item.id) })), ...customKinds];

  // Matches by top-level block, counting text inside lists, tables, containers and columns.
  const findPat = showFind.value ? findOf() : null;
  let foundAll: FindHit[] = [];
  if (findPat?.ok && doc) {
    const prevFind = findCacheRef.current;
    if (
      prevFind &&
      prevFind.doc === doc &&
      prevFind.query === findQuery.value &&
      prevFind.matchCase === matchCase.value &&
      prevFind.regex === findRegex.value
    ) {
      foundAll = prevFind.hits;
    } else {
      foundAll = findHits(doc, findPat, FIND_CAP + 1, unreadable);
      findCacheRef.current = {
        doc,
        query: findQuery.value,
        matchCase: matchCase.value,
        regex: findRegex.value,
        hits: foundAll,
      };
    }
  }
  const findCapped = foundAll.length > FIND_CAP;
  const found = findCapped ? foundAll.slice(0, FIND_CAP) : foundAll;
  const currentHit = found.length > 0 ? found[Math.min(findAt.value, found.length - 1)] : undefined;
  const matchingBlockIds = new Set(found.map(hit => hit.blockId));

  // hasChanges is computed above before useConfirmLeave so leaving with an open field is guarded too.
  // An auto-saving document is saving once a save is planned, which what is typed does: no Save to press then.
  const fileMissing = sourceSave?.missing !== undefined;
  const savesItself = liveState.autoSave === true && !fileMissing && saveStatus !== 'failed' && !conflict && (!isDirty || sourceSave?.savePlanned === true || saveStatus === 'saving');
  // Words no document took are not saved, though the document is.
  const isAllSaved = !hasChanges && lost.value.length === 0;
  const saveLabel =
    saveStatus === 'saving' || (savesItself && hasChanges)
      ? jinshuText('@jinshu.editor.save.saving')
      : saveStatus === 'conflict'
        ? jinshuText('@jinshu.editor.save.conflict')
        : saveStatus === 'failed'
          ? jinshuText('@jinshu.editor.save.failed')
          : !isAllSaved
            ? jinshuText('@jinshu.editor.save.unsaved')
            : jinshuText('@jinshu.editor.save.saved');
  const saveAction = props.saveAction;
  // The parts around the page take these, so none of them runs again for a keystroke.
  const { saveNow, ...around } = stableCallbacks(comparing, {
    saveNow: () => (!isWritten() ? undefined : sendSave()),
    stay: () => stay(),
    saveAndLeave: () => saveAndLeave(),
    leave: () => {
      // Kept means all of it: what is still in a field goes to the draft first.
      if (isKept && !isWritten()) cannotKeep.set(true);
      else guard.leave();
    },
    placeOfEntry: (entry: HistoryEntry) => (doc && entry.blockIds.map(id => topLevelOf(id, doc)).find(id => id !== null)) ?? null,
    revealBlock: (id: string) => revealBlock(id),
    undoBatch: (batchId: string, includeLaterEdits?: boolean) => undoBatch(batchId, includeLaterEdits),
  });
  // Anything but `saved` is a change. A conflict is settled in the review bar, not by saving again.
  // A missing file is settled in its notice: saving again cannot reach it.
  const saveControl = fileMissing ? (
    <view className={e.saved.base}>
      {isAllSaved && <vector aria-hidden paths={SAVED_PATH} viewBox={[0, 0, 16, 16]} className={e.saved.glyph} />}
      <text className={e.saved.label}>{saveLabel}</text>
    </view>
  ) : liveState.readOnly || isNewer ? (
    <view className={e.saved.base}>
      <text className={e.saved.label}>{jinshuText('@jinshu.editor.save.readOnly')}</text>
      {canSaveAs && (
        <Button
          label={jinshuText('@jinshu.editor.saveAs')}
          size="sm"
          variant="ghost"
          onClick={() => sendMsg({ t: 'save', action: 'save-as' })}
        />
      )}
    </view>
  ) : !canSave ? (
    !isAllSaved && (
      <view className={e.saved.base}>
        <text className={e.saved.label}>{jinshuText('@jinshu.editor.save.unsaved')}</text>
        {canSaveAs && <Button label={jinshuText('@jinshu.editor.saveAs')} size="sm" variant="ghost" onClick={() => sendMsg({ t: 'save', action: 'save-as' })} />}
      </view>
    )
  ) : !savesItself && hasChanges && saveStatus !== 'conflict' ? (
    <view className={e.saved.base}>
      {saveStatus === 'failed' && canSaveAs && (
        <Button
          label={jinshuText('@jinshu.editor.saveAs')}
          size="sm"
          variant="ghost"
          onClick={() => sendMsg({ t: 'save', action: 'save-as' })}
        />
      )}
      <Button
        label={saveStatus === 'saving' ? jinshuText('@jinshu.editor.save.saving') : saveStatus === 'failed' ? jinshuText('@jinshu.editor.save.retry') : jinshuText('@jinshu.editor.save')}
        size="sm"
        variant={saveStatus === 'failed' ? 'destructive' : 'primary'}
        disabled={saveStatus === 'saving'}
        clickAction={saveNow}
      />
    </view>
  ) : isAllSaved && notUploaded.length > 0 ? (
    // What is stored lacks these files, so it is not simply saved.
    <Button label={jinshuText('@jinshu.editor.save.notUploaded', { count: notUploaded.length })} size="sm" variant="ghost" onClick={() => around.revealBlock(notUploaded[0].id)} />
  ) : isAllSaved && env.sizeClass === 'compact' ? (
    // A phone's dock has no room for the word: the check carries it, so pill and status share one row.
    <view role="img" className={e.saved.base} aria-label={saveLabel}>
      <vector aria-hidden paths={SAVED_PATH} viewBox={[0, 0, 16, 16]} className={e.saved.glyph} />
    </view>
  ) : (
    <view className={e.saved.base}>
      {isAllSaved && <vector aria-hidden paths={SAVED_PATH} viewBox={[0, 0, 16, 16]} className={e.saved.glyph} />}
      <text className={e.saved.label}>{saveLabel}</text>
    </view>
  );

  // Always there: a line that comes with its words is not read.
  const savedAloud = <text role="status" className={e.saved.aloud}>{savedWord.value === 'said' && isAllSaved ? saveLabel : ''}</text>;

  const stay = () => {
    leaving.set(null);
    cannotKeep.set(false);
    guard.stay();
  };
  /** Leaves once the save has landed; a conflict or a failure stays to show it. */
  const saveAndLeave = () => {
    if (!isWritten()) return stay();
    const requestId = newBlockId('save');
    if (chan) {
      leaving.set(requestId);
      if (!sendMsg({ t: 'save', action: 'save', requestId })) stay();
      return;
    }
    const saved = saveAction ? sendSave() : undefined;
    if (!saved) return guard.leave();
    leaving.set(requestId);
    saved.then(
      () => {
        if (leaving.value !== requestId) return;
        leaving.set(null);
        guard.leave();
      },
      () => {
        if (leaving.value === requestId) stay();
      },
    );
  };

  // The gutter keeps its column while locked, so text never shifts when `readOnly` flips.
  const hasGutter = isDesktop;
  /** A block dropped among the others, one selected with others taking them along: one undo step, and an ordinary edit to the agent. */
  const reorderBlocks = readOnly || !doc ? undefined : ({ fromIndex: from, toIndex: to }: { fromIndex: number; toIndex: number }) => {
    const blocks = doc.blocks;
    const block = blocks[from];
    const target = blocks[to];
    if (!block || !target || from === to) return;
    const run = pickedNow();
    const isRun = run !== null && !run.parent && run.ids.has(block.id);
    if (isRun && run.ids.has(target.id)) return;
    const moved = isRun ? run.blocks : [block];
    const noteWord = moved.length > 1 ? note('@jinshu.note.moveBlocks', { count: moved.length, of: 'blocks' }) : note(to < from ? '@jinshu.note.moveUp' : '@jinshu.note.moveDown');
    command(to < from
      ? moved.map(({ id }) => ({ op: 'move', id, to: { before: target.id }, noteWord }))
      : [...moved].reverse().map(({ id }) => ({ op: 'move', id, to: { after: target.id }, noteWord })));
    noteMoved(moved.map(({ id }) => id));
    movedTo.set({ place: to < from ? to + 1 : to + 2 - moved.length, count: movedTo.value.count + 1 });
    if (!isRun) holdMoved(block.id);
  };
  // Quiet, and left out on a phone, where the toolbar has no room for it.
  const wordCount = doc && isDesktop && tools.has('word-count') ? <text className={e.wordCount.base}>{jinshuText('@jinshu.editor.wordCount', { count: cachedWords(wordMemo, activeChannel ? liveState.revision : doc, doc) })}</text> : null;

  const grouped = useRef<ReturnType<typeof groupSuggestions> | null>(null);
  if (!grouped.current || grouped.current.doc !== doc || grouped.current.suggestions !== suggestions) grouped.current = groupSuggestions(doc, suggestions);
  const { sugByBlock, sugAbove, sugBelow, unanchoredSugs, ordered } = grouped.current;

  // What waits for the person: conflicts, an agent's save request, then suggestions in document order.
  type QueueItem =
    | { readonly kind: 'conflict'; readonly id: string }
    | Extract<WireWaiting, { readonly kind: 'save-request' }>
    | { readonly kind: 'suggestion'; readonly suggestion: Suggestion; readonly place: SuggestionPlace | null };
  const conflictAnswers = (
    <>
      <Button label={jinshuText('@jinshu.editor.conflict.theirs')} size="sm" variant="ghost" onClick={() => answerConflict('theirs')} />
      {canSaveAs && <Button label={jinshuText('@jinshu.editor.conflict.copy')} size="sm" variant="ghost" onClick={() => answerConflict('copy')} />}
      <Button label={jinshuText('@jinshu.editor.conflict.mine')} size="sm" variant="tonal" onClick={() => answerConflict('mine')} />
    </>
  );
  const queue: QueueItem[] = [
    ...(conflict && asksHere('conflict') ? [conflict] : []),
    ...(saveRequest ? [saveRequest] : []),
    ...ordered,
    ...unanchoredSugs.map(sug => ({ kind: 'suggestion' as const, suggestion: sug, place: null })),
  ];
  const showSuggestion = ({ id, isAbove }: SuggestionPlace) => (virtualized ? revealBlock(id) : revealIn(id, suggestionsId(scope, id, isAbove)));

  // Blocks changed by every batch not yet dismissed or undone, by top-level block, are marked.
  const topLevelIds = (batches: readonly AgentBatch[]): string[] => {
    const ids = new Set<string>();
    if (doc) for (const batch of batches) for (const id of batch.blockIds) {
      const top = topLevelOf(id, doc);
      if (top) ids.add(top);
    }
    return doc ? inDocumentOrder(doc, ids) : [];
  };
  const changedIds = topLevelIds(agentBatches);
  const changedIdSet = new Set(changedIds);
  // The bar is one batch, the latest: its count, View and Undo all mean that batch; dismissing it shows the one before.
  const latestBatch = agentBatches[agentBatches.length - 1];
  const latestOrder = latestBatch ? topLevelIds([latestBatch]) : [];
  const latestRefusal = latestBatch && unmoved.value?.batchId === latestBatch.batchId ? unmoved.value : null;
  // What View steps through, plus blocks the batch deleted.
  const latestCount = latestOrder.length + (latestBatch && doc ? latestBatch.blockIds.filter(id => topLevelOf(id, doc) === null).length : 0);
  const editorIdx = doc ? cachedEditorIndex(doc) : null;
  const virtualized = Boolean(props.scrollable && !props.typewriterMode && doc !== null && source.value === null);
  const rowIndexOfBlock = (blockId: string): number => {
    const cur = currentDoc() ?? doc;
    if (!cur) return 0;
    const top = topLevelOf(blockId, cur) ?? blockId;
    const idx = cachedEditorIndex(cur).indexOf.get(top);
    return idx !== undefined ? idx + 1 : 0;
  };
  const screen = screenOf(env, false, customNodesOf(props.customBlocks));
  const presses = usePresses();
  const openedMemo = useRef<OpenedMemo | null>(null);
  const shaped = useRef<{ readonly key: readonly unknown[]; readonly rows: readonly Shape[]; readonly nodes: number } | null>(null);
  const planned = useRef<{ readonly key: readonly unknown[]; readonly plan: Plan } | null>(null);
  // Cards above the page, what an agent is writing and a comparison laid over it are drawn with it.
  const room = (comparing.value === 'closed' ? ROOM : ROOM / 2) - (unanchoredSugs.length > 0 ? ASIDE_ROOM : 0) - (streamPlace.value !== null ? ASIDE_ROOM : 0);
  // An open formula shows itself drawn as it is typed.
  const heldId = activeBlock?.type === 'math' && mathWeight(activeBlock.latex).nodes <= HELD_NODES ? activeBlock.id : null;
  const shownIds = [activeId.value, selectedNonTextId.value, currentHit?.blockId ?? null].filter(id => id !== null);
  const pressed = openedIn(openedMemo, presses, doc && editorIdx ? shownIds.map(id => doc.blocks[editorIdx.indexOf.get(topLevelOf(id, doc) ?? id) ?? -1]) : [], shownIds);
  const scale = scaleOf(load, screen);
  const shapeKey = [editorIdx?.rows, suggestions, screen, pressed, isDesktop];
  if (!shaped.current || shapeKey.some((each, i) => each !== shaped.current!.key[i])) {
    const rows = (editorIdx?.rows ?? []).map(row => shapeOfRow(row, sugByBlock.get(row.id), doc, screen, pressed));
    shaped.current = { key: shapeKey, rows, nodes: rows.reduce((sum, { all, hidden }) => sum + all.nodes + hidden - ROW_FRAME.nodes + (isDesktop ? AT_REST_FRAME.gutter : AT_REST_FRAME.plain), 0) };
  }
  // In a scroll around it every block is built until a page cannot hold them all; from then on they stay in a list, since
  // each change of place builds every row anew. While something is open it waits as long as it can.
  const isHeld = activeId.value !== null || selectedNonTextId.value !== null || picked.value !== null;
  if (!virtualized && source.value === null && !isInRows.current && shaped.current.nodes > (isHeld ? HELD_ROOM : 1) * room) {
    isInRows.current = true;
    movedCaret.current = activeId.value === null ? null : { text: selection.current, code: codeCaret.current };
  }
  const isListed = !virtualized && isInRows.current;
  const planKey = [shaped.current, room, heldId, virtualized, isListed, scale];
  if (!planned.current || planKey.some((each, i) => each !== planned.current!.key[i])) {
    planned.current = { key: planKey, plan: planRows(shaped.current.rows, screen, { room, opened: pressed, isAllBuilt: !virtualized && !isListed, isTold: virtualized, scale, held: heldId === null ? undefined : new Set([heldId]), last: planned.current?.plan }) };
  }
  const { plan } = planned.current;
  if (!plan.isWhole) void presses.tick.value;
  // While a field is open its rows do not go back to all being built: a block that draws them anew drops the caret in it.
  const isSplit = useRef(false);
  isSplit.current = !plan.isWhole || isListed || (isSplit.current && activeId.value !== null);
  const drawn: Drawn = { screen, isWhole: !isSplit.current, isInRows: isListed };
  startLoad(load, screen, plan, virtualized ? 0 : isListed ? plan.bareOf(0) + plan.bareOf(shaped.current.rows.length - 1) : plan.alwaysBuilt);
  const near = nearRows(nearCell, editorIdx?.rows.length ?? 0, virtualized ? plan : undefined, screen.height, load, { first: () => (props.openAt ? rowIndexOfBlock(props.openAt) : 0) });
  const renderCtx = shallowMemoObject<BlockRenderContext>(renderCtxMemo, {
    mode: readOnly ? 'view' : 'edit',
    idScope: scope,
    testScope: props['data-testid'],
    filePolicy: props.filePolicy ?? liveState.filePolicy,
    mediaPolicy: props.mediaPolicy,
    customBlocks: props.customBlocks,
    customInlines: props.customInlines,
    unreadable,
    isSelectable: readOnly,
    targetBlockId: props.nav?.state.targetBlockId,
    aim,
    screen,
    load,
    isWhole: drawn.isWhole,
    presses,
    players: players.current,
    ...stableRenderCallbacks,
    onPressMedia: undefined,
  });
  const coarseViewCtx = shallowMemoObject<BlockRenderContext>(coarseViewCtxMemo, {
    ...renderCtx,
    mode: 'view',
    onOpenImage: undefined,
  });
  // Media not yet selected, with a mouse or trackpad: a press selects it, and its play control plays too.
  const pressCtx = shallowMemoObject<BlockRenderContext>(pressCtxMemo, {
    ...renderCtx,
    onPressMedia: stableRenderCallbacks.onPressMedia,
  });
  // It has its own room, taken from the page's.
  const streamCtx = shallowMemoObject<BlockRenderContext>(streamCtxMemo, { ...renderCtx, load: undefined });
  const dropBatch = (batchId: string) =>
    hold({ agentBatches: heldRef.current.agentBatches.filter(b => b.batchId !== batchId) });
  const revealBlock = (blockId: string) => {
    if (virtualized) {
      const row = rowIndexOfBlock(blockId);
      if (row > 0) {
        listRef.scrollToIndex(row);
        near.goTo(row);
      }
      return;
    }
    revealIn(blockId, `jinshu-${scope}-r-${blockId}`);
  };
  /** Brings `element` of top-level block `topId` on screen, whose row may not be built. */
  const revealIn = (topId: string, element: string) => {
    if (isInRows.current) aim.set({ id: element, path: [topId], row: topId });
    else reveal(element);
  };
  /** Goes to a top-level block's row first, then to what is in it, once the row is there. */
  const travel = (topId: string, land: (doc: JinshuDocument) => void) => {
    const go = () => {
      const cur = currentDoc();
      if (cur && !aim.value) land(cur);
    };
    if (aim.value) aim.set(null);
    if (virtualized) revealBlock(topId);
    else go();
    landing.after(80, go);
  };
  /** The blocks now stand in a list: at the block to open at, or where the person was. */
  const onRowsBuilt = () => {
    const { openAt } = props;
    if (openAt !== undefined && openedAt.value !== openAt) {
      openedAt.set(openAt);
      goTo(openAt);
      return;
    }
    const at = revealing.value ?? activeId.value ?? selectedNonTextId.value ?? picked.value?.head ?? [...(shownBlocks.get(changeCursor) ?? [])][0];
    const cur = currentDoc();
    if (at !== undefined && cur) revealBlock(topLevelOf(at, cur) ?? at);
  };
  const goTo = (id: string) => travel(id, cur => landOn(cur, scope, id, aim, drawn));
  const revealInsertedBlock = (id: string) => {
    // `sendOps` has installed the new document. A list takes its request from
    // this handler, while a plain scroll must wait for the new row to lay out.
    if (virtualized) revealBlock(id);
    else revealing.set(id);
  };
  const dropLost = (key: string) => {
    lost.set(lost.value.filter(each => each.key !== key));
    if (chan) sendMsg({ t: 'lost', id: key });
  };
  const answerAside = (answer: DisplacedEditAnswer | AsideDraftAnswer) => {
    if (!apart || !isWritten()) return;
    if (apart.kind === 'displaced-edit') sendMsg({ t: 'answer', kind: 'displaced-edit', id: apart.id, answer });
    else if (answer !== 'insert') sendMsg({ t: 'answer', kind: 'aside-draft', id: apart.id, answer });
  };
  /** Puts a text no document took below where it was typed, as many blocks as it needs. */
  const insertLost = ({ key, isTold: _, ...text }: LostText) => {
    flushDraft();
    const top = placeNow(text.blockId)?.top.id;
    const blocks = lostBlocks(text);
    const at: Position = top ? { after: top } : text.blockId === 'doc' ? { start: 'doc' } : { end: 'doc' };
    if (command([{ op: 'insert', at, blocks }], { draft: { ...text, blockId: blocks[0].id, fieldId: text.fieldId === 'code' ? 'code' : null } }) === false) return;
    dropLost(key);
    revealInsertedBlock(blocks[0].id);
  };
  if (nav) nav.jump = goTo;
  if (nav) {
    nav.openFind = canFind ? () => openFind(false) : undefined;
    nav.step = stepHistory;
  }
  // With a nav, View hides while every block of the change is already on screen.
  const isChangeShown = (shown: ReadonlySet<string> | undefined) => shown !== undefined && latestOrder.length > 0 && latestOrder.every(id => shown.has(id));
  // A scroll around a list does not name the rows in it.
  const changeShown = !isListed && isChangeShown(shownBlocks.get(changeCursor));
  const shownPrefix = `jinshu-${scope}-r-`;
  const blockPrefix = blockElementId(scope, '');
  const onBlocksShown = (event: VisibleChangeEvent) => {
    const topIds = editorIdx?.topIds;
    const extractShownId = (rawId: string): string | null => {
      if (rawId.startsWith(shownPrefix)) return rawId.slice(shownPrefix.length);
      if (virtualized && topIds?.has(rawId)) return rawId;
      return null;
    };
    const shown = new Set(event.items.flatMap(item => {
      if (item.ratio <= 0) return [];
      const id = extractShownId(item.id);
      return id ? [id] : [];
    }));
    shownBlocks.set(changeCursor, shown);
    if (isChangeShown(shown) !== changeShown) shownEpoch.set(shownEpoch.value + 1);
    if (nav && doc && outlineHeadings.length > 0) {
      const headingIds = new Set(outlineHeadings.map(h => h.id));
      const visibleItems = event.items
        .flatMap(item => {
          if (item.ratio <= 0) return [];
          const id = item.id.startsWith(shownPrefix)
            ? item.id.slice(shownPrefix.length)
            : item.id.startsWith(blockPrefix)
              ? item.id.slice(blockPrefix.length)
              : virtualized && topIds?.has(item.id)
                ? item.id
                : '';
          return id ? [{ id, top: item.top ?? 0 }] : [];
        })
        .sort((a, b) => a.top - b.top);
      const directHeading = visibleItems.find(item => headingIds.has(item.id));
      if (directHeading) {
        nav.setActiveHeading(directHeading.id);
      } else if (visibleItems.length > 0) {
        const firstTop = topLevelOf(visibleItems[0].id, doc) ?? visibleItems[0].id;
        let lastSeen: string | null = outlineHeadings[0]?.id ?? null;
        for (const top of doc.blocks) {
          walkBlocks([top], b => {
            if (headingIds.has(b.id)) lastSeen = b.id;
          });
          if (top.id === firstTop) break;
        }
        nav.setActiveHeading(lastSeen);
      }
    }
  };
  nav?.readers.set('editor', onBlocksShown);
  const nextChange = () => {
    if (!latestBatch || latestOrder.length === 0) return;
    const at = changeCursor.value.batch === latestBatch.batchId ? changeCursor.value.at % latestOrder.length : 0;
    changeCursor.set({ batch: latestBatch.batchId, at: at + 1 });
    revealBlock(latestOrder[at]);
  };

  // Where each agent is working; a stream's mark rides on its preview instead.
  const markByBlock = new Map<string, AgentActivity>();
  const topMarks: AgentActivity[] = [];
  if (doc) {
    for (const act of activities) {
      if (act.streamId) continue;
      const top = act.blockIds.length > 0 ? topLevelOf(act.blockIds[0], doc) : null;
      if (top) markByBlock.set(top, act);
      else topMarks.push(act);
    }
  }
  const renderActivity = (act: AgentActivity, isTop: boolean) => (
    <view key={act.id} role="status" className={cx(e.activity.base, isTop && e.activity.top)}>
      <view aria-hidden className={e.activity.dot} />
      <text className={e.activity.text}>
        {jinshuText(act.kind === 'reading' ? '@jinshu.editor.activity.reading' : '@jinshu.editor.activity.writing', { name: act.origin.label ?? act.origin.id })}
      </text>
      {act.kind === 'writing' && (
        <Button
          label={jinshuText('@jinshu.editor.activity.stop')}
          startIcon="stop"
          size="sm"
          variant="ghost"
          onClick={() => sendMsg({ t: 'stop-agent', originId: act.origin.id })}
        />
      )}
    </view>
  );

  /** Those for blocks that are gone stand above the page, all of them built. */
  const aside = unanchoredSugs.length > 0 ? planRows(unanchoredSugs.map(sug => shapeOfCard(sug, doc, screen, pressed)), screen, { room: ASIDE_ROOM, isAllBuilt: true, opened: pressed }) : null;
  const renderSuggestionCard = (sug: Suggestion, block: JinshuBlock | undefined, small: SmallParts | undefined) => (
    <SuggestionCard key={sug.id} sug={sug} block={block} doc={doc} format={docFormat} page={changePage(presses, screen, load, small, props)} onAccept={acceptSuggestion} onReject={rejectSuggestion} />
  );

  const sourceState = source.value;
  const inBlockMode = sourceState === null;
  const turnIntoValue = activeField?.kind === 'item' ? activeField.row.list.style : currentTurnInto(activeBlock);
  const canTurnInto = inBlockMode && doc !== null && (activeBlock === null || turnIntoValue !== null);
  const turnIntoKinds = TURN_INTO.filter(t => allows({ block: blockOfKind(t.id) }));
  /** The turn-into choices for `block`: one that would lose content is shown disabled, saying so; one that cannot stand there is left out. */
  const turnIntoEntries = (block: JinshuBlock, withCurrent: boolean) => turnEntries(currentTurnInto(block), withCurrent, kind => turnIntoPlan(block, kind), kind => turnInto(block.id, kind));
  /** The same for the items picked, or the open one. */
  const itemTurnEntries = (withCurrent: boolean) => {
    const run = itemsNow();
    return run ? turnEntries(run.list!.style, withCurrent, kind => itemsPlan(itemSpan(run, kind), kind), turnItems) : [];
  };
  const turnEntries = (current: string | null, withCurrent: boolean, planOf: (kind: string) => TurnPlan, turn: (kind: string) => void) =>
    turnIntoKinds.flatMap(t => {
      const isCurrent = t.id === current;
      if (isCurrent && !withCurrent) return [];
      const plan = isCurrent ? null : planOf(t.id);
      const refusal = plan && 'refused' in plan ? plan.refused : null;
      if (refusal === 'place') return [];
      return [{
        id: `turn-${t.id}`,
        label: blockTypeLabel(t.id),
        ...(isCurrent ? { icon: 'check' as const } : {}),
        ...(refusal ? { disabled: true, description: jinshuText('@jinshu.editor.format.turnIntoLoses') } : {}),
        onClick: () => {
          if (!isCurrent) turn(t.id);
        },
      }];
    });
  const turnIntoItems = (): MenuEntry[] =>
    !canTurnInto
      ? []
      : itemsNow()
        ? itemTurnEntries(true)
      : activeBlock
        ? turnIntoEntries(activeBlock, true)
        : turnIntoKinds.map(t => ({
            id: `turn-${t.id}`,
            label: blockTypeLabel(t.id),
            onClick: () => insertKind(t.id),
          }));

  const needsSourceCheck = doc !== null && docFormat === 'json' && (tools.has('markdown') || sourceState !== null || tooLong.value !== null);
  const profileProblems = needsSourceCheck && doc ? cachedMarkdownProfileErrors(doc) : [];
  const canSource = doc !== null && !readOnly && profileProblems.length === 0;
  /** Where the person is in the blocks, for the source to open there. */
  const caretInBlocks = () => {
    const cur = currentDoc();
    const id = activeId.value ?? selectedNonTextId.value ?? picked.value?.head;
    if (!cur || id === null || id === undefined) return undefined;
    const isText = activeId.value !== null && opened.current.id === id;
    return blockCaret(cur, id, isText ? activePart.value : null, isText ? caretRange().start : placeOf(cur, id)?.block.type === 'code' ? codeCaret.current.start : 0, docFormat);
  };
  const enterSource = () => {
    if (readOnly || !isWritten()) return;
    // An app can refuse or rewrite the last edit. Check the document it accepted.
    if (hasPending()) {
      wantsSource.current = true;
      return;
    }
    const latest = currentDoc();
    if (!latest || (docFormat === 'json' && cachedMarkdownProfileErrors(latest).length > 0)) return;
    const at = caretInBlocks();
    endEditing();
    typingRun.current = null;
    selectBlock(null);
    letPickGo();
    // Where the source runs it writes and reads the text: a Markdown file's untouched blocks keep their bytes.
    if (chan) {
      sourceSent.current = null;
      openSource([], { base: liveState.revision, fetching: true });
      sendMsg({ t: 'source', action: 'open', ...(at ? { at } : {}) });
      return;
    }
    const sections = textSections(documentToMarkdown(latest).text, index => `s${index}`);
    sourceText.set(sections);
    openSource(sections, { entered: latest, base: liveState.revision }, false, at && caretInSource(sections, readSource(latest).original, at));
  };
  /** Leaves source mode, putting what was typed into the document. */
  const compareSource = () => {
    writeSource();
    comparison.current = null;
    comparedWith.set('source');
    comparing.set('waiting');
    const { entered } = source.value ?? {};
    if (entered) {
      // As Logic answers for a document of a source.
      const now = currentDoc() ?? entered;
      const read = readSource(entered);
      const made = applyOps(now, typedOps(read, entered, now, true), { format: docFormat, registry });
      comparison.current = made.status === 'refused' ? null : diffDocuments(now, made.doc);
      comparing.set('ready');
    } else if (!sendMsg({ t: 'source', action: 'compare' })) comparing.set('ready');
  };
  const leaveSource = (acceptLoss = false) => {
    if (commitSource({ acceptLoss }) === 'clean') closeSource();
  };
  const pressBlock = (id: string, event?: Pick<ClickEvent, 'shiftKey'>) => {
    if (!event?.shiftKey || !reachPick(id)) selectBlock(id);
  };
  const previewed = doc && previewId.value ? findBlockById(doc, previewId.value) : undefined;
  const previewImage = previewed?.type === 'image' ? previewed : undefined;
  const previewSrc = previewImage ? safeResolveSrc(previewImage.src, props.resolveSrc) : null;
  const isEditingText = !readOnly && activeField !== null && activeField.kind !== 'math';
  const isEditingCode = !readOnly && activeId.value !== null && activeBlock?.type === 'code' && activeBlock.id === activeId.value;
  const isKeyboardBar = !isDesktop && (isEditingText || isEditingCode);
  // On a phone held sideways the keyboard may leave no line of text beside the bar: the text stays, the bar goes.
  const isBarSqueezed = isKeyboardBar && env.keyboard.height > 0 && env.viewport.height - env.keyboard.height < BAR_ROOM;
  /** Which of Tab and Shift+Tab have something to do, for a keyboard that has neither. */
  const indents: IndentsOffered | null = !isKeyboardBar ? null
    : isEditingCode ? 'both'
    : activeField?.kind !== 'item' ? null
    : activeField.row.index > 0 ? (activeField.row.up ? 'both' : 'in') : activeField.row.up ? 'out' : 'neither';
  const canUndo = canStep('undo');
  const canRedo = canStep('redo');
  useKeyCommand('Mod+Z', () => stepHistory('undo'), { enabled: floatsDock && canUndo });
  useKeyCommand('Mod+Shift+Z', () => stepHistory('redo'), { enabled: floatsDock && canRedo });
  const historyCommands = (): HistoryCommands => ({
    canUndo: canStep('undo'),
    canRedo: canStep('redo'),
    onUndo: event => { event.preventDefault(); stepHistory('undo'); },
    onRedo: event => { event.preventDefault(); stepHistory('redo'); },
  });
  // Leave deletion to the field. It queues typing until the clipboard confirms this exact selection.
  const fieldCommands: FieldCommands = (value, beforeCut, rich = false) => {
    const copy = (event: EditorCommandEvent, cut: boolean) => {
      const { start, end } = event.selection;
      const text = value().slice(start, end);
      if (!text || (cut && readOnly)) return event.preventDefault();
      const field = rich ? openField() : null;
      let runs = field ? selectedRuns(value(), event.selection, typedOptions(field)) : text.split(/\r\n?|\n/).flatMap((line, i): Inline[] =>
        [...(i ? [{ break: true as const }] : []), ...(line ? [{ text: line }] : [])]);
      if (field?.kind === 'heading') {
        // The field hides bold and script marks. Count the selection in the heading with pending edits applied.
        const [before, after] = splitAt(value(), event.selection, typedOptions(field));
        const ops = fieldOps(field, value(), docFormat, typedOver.current);
        const stored = ops.length ? fieldIn(applyOps(currentDoc()!, ops, { format: docFormat }).doc, field.blockId, field.part) : field;
        if (stored?.kind === 'heading' && inlineLength(before) + inlineLength(runs) + inlineLength(after) === inlineLength(stored.stored)) {
          runs = splitInlinesAt(splitInlinesAt(stored.stored, inlineLength(before))[1], inlineLength(runs))[0];
        }
      }
      const cancel = cut && beforeCut(event.selection);
      if (cut && !cancel) return event.preventDefault();
      const sent = putOnClipboard([paragraph(runs)], text, event);
      if (cancel) void sent.then(copied => { if (!copied) cancel(); });
    };
    return { ...historyCommands(), onCopy: event => copy(event, false), onCut: event => copy(event, true) };
  };
  const selectedBlock = doc && selectedNonTextId.value && !readOnly ? findBlockById(doc, selectedNonTextId.value) ?? null : null;
  const dockedSelection = isCoarse && floatsDock && !isKeyboardBar ? selectedBlock : null;
  // Back on a phone steps out of the selection, as Escape does with a keyboard.
  useBackHandler(() => (picked.value ? letPickGo() : leaveSelection()), { enabled: isCoarse && (selectedBlock !== null || picked.value !== null) });
  const isMobileDock = !isWide && stickyToolbar && floatsDock && !props.scrollable;
  // Fixed offsets already start above the keyboard. Only bleed into the safe area while it is hidden.
  const dockBleed = env.keyboard.height > 0 ? 0 : env.safeArea.bottom;
  // Why the stored file is not saving, or that it was reloaded; a conflict speaks in the queue instead.
  // No document to show: the channel closed before one arrived, or waits for the network.
  const unavailable = doc === null && (Boolean(chan?.error) || isOffline.value);
  const loadAgain = () => {
    isOffline.set(false);
    chan?.close();
    void chan?.connect();
  };
  const fileNotice: { readonly title: string; readonly details?: readonly string[]; readonly quote?: string; readonly missing?: true; readonly canRetry?: boolean; readonly isNews?: true } | null = isNewer
    ? { title: jinshuText('@jinshu.editor.newer'), details: [jinshuText('@jinshu.editor.newer.detail')] }
    : sourceSave?.missing
    ? sourceSave.missing === 'access-revoked'
      ? { title: jinshuText('@jinshu.editor.file.revoked'), details: [jinshuText('@jinshu.editor.file.revoked.detail')], missing: true }
      : { title: jinshuText('@jinshu.editor.file.missing'), details: [jinshuText('@jinshu.editor.file.missing.detail')], missing: true }
    : wouldDrop
      ? { title: jinshuText('@jinshu.editor.file.wouldDrop'), quote: wouldDrop.lines.join('\n') }
    : missedSave.value === 'save-as' || (missedSave.value && saveStatus !== 'failed' && (saveStatus === undefined || hasChanges))
      ? { title: jinshuText(missedSave.value === 'save-as' ? '@jinshu.editor.file.copyFailed' : '@jinshu.editor.file.saveFailed') }
    : saveStatus === 'failed' || sourceSave?.alsoFailed
      ? {
          title: jinshuText(saveStatus === 'failed' ? '@jinshu.editor.file.saveFailed' : sourceSave?.alsoFailed === 'copy' ? '@jinshu.editor.file.copyFailed' : '@jinshu.editor.file.checkFailed'),
          details: [
            ...(sourceSave?.saveNotice ? [sourceSave.saveNotice] : []),
            ...(hasChanges && isKept ? [jinshuText('@jinshu.editor.save.kept')] : []),
            ...(sourceSave?.savePlanned ? [jinshuText('@jinshu.editor.save.retrying')] : []),
          ],
          // The dock's own Retry gives way to a phone's keyboard bar and to what is done with selected blocks.
          canRetry: saveStatus === 'failed' && canSave && (isKeyboardBar || dockedSelection !== null || (picked.value !== null && !isWide)),
        }
      : reloaded.value
        ? { title: jinshuText('@jinshu.editor.file.reloaded'), isNews: true }
        : null;
  const isUnkept = sourceSave?.draftFailed !== undefined && hasChanges;
  // Undo of one step says so beside that step.
  const unmovedNotice = unmoved.value && unmoved.value.action !== 'undo-batch' ? unmoved.value : null;
  const unmovedWords = ({ action, changedBy, names }: Unmoved): readonly [title: string, detail?: string] => {
    switch (action) {
      case 'pick':
        if (names?.length === 1) return [jinshuText('@jinshu.editor.media.nameOnly', { name: names[0] })];
        if (names?.length) return [jinshuText('@jinshu.editor.media.namesOnly', { count: names.length })];
        return [jinshuText('@jinshu.editor.media.pickFailed'), jinshuText('@jinshu.editor.media.pickFailed.detail')];
      case 'copy': return [jinshuText('@jinshu.editor.conflict.copyBehind'), jinshuText('@jinshu.editor.conflict.copyBehind.detail')];
      case 'save': return [jinshuText('@jinshu.editor.save.typed'), jinshuText('@jinshu.editor.save.typed.detail')];
      case 'save-as': return [jinshuText('@jinshu.editor.saveAs.typed'), jinshuText('@jinshu.editor.saveAs.typed.detail')];
      case 'insert-aside': return [jinshuText('@jinshu.editor.aside.refused'), jinshuText('@jinshu.editor.aside.refused.detail')];
      case 'accept': return [jinshuText('@jinshu.editor.suggestion.refused')];
      default: {
        const step = action === 'redo' ? 'redo' : 'undo';
        return changedBy ? [refusalText(changedBy, step), anywayText(step, changedBy)] : [refusalText(changedBy, step)];
      }
    }
  };
  // Once its suggestion is answered there is nothing left to say.
  const brokeOffShown = brokeOff.value && (!brokeOff.value.suggestionId || held.suggestions.some(sug => sug.id === brokeOff.value!.suggestionId)) ? brokeOff.value : null;
  /** What was stopped for the lines shown: done without them, or let be. */
  const answerDrop = (answer: WouldDropAnswer) => {
    if (wouldDrop && (answer === 'keep' || isWritten()) && sendMsg({ t: 'answer', kind: 'would-drop', id: wouldDrop.id, answer })) focusDocument();
  };
  const drawFileNotice = () => fileNotice && (
      <EditorNotice title={fileNotice.title} details={fileNotice.details} quote={fileNotice.quote}>
        {fileNotice.quote !== undefined ? (
          <>
            <Button label={jinshuText('@jinshu.editor.save.anyway')} size="sm" variant="ghost" onClick={() => answerDrop('drop')} />
            <Button label={jinshuText('@jinshu.editor.save.notNow')} size="sm" variant="tonal" onClick={() => answerDrop('keep')} />
          </>
        ) : fileNotice.canRetry ? (
          <Button label={jinshuText('@jinshu.editor.save.retry')} size="sm" variant="tonal" clickAction={saveNow} />
        ) : missedSave.value && !fileNotice.missing && !isNewer ? (
          <Button label={jinshuText('@jinshu.editor.agent.dismiss')} size="sm" variant="ghost" onClick={settle(() => missedSave.set(null))} />
        ) : fileNotice.missing && (props.recoveryActions || (canSaveAs && hasChanges)) ? (
          <>
            {canSaveAs && hasChanges && (
              <Button label={jinshuText('@jinshu.editor.saveAs')} size="sm" variant="ghost" onClick={() => sendMsg({ t: 'save', action: 'save-as' })} />
            )}
            {props.recoveryActions}
          </>
        ) : null}
      </EditorNotice>
    );
  const drawAsk = (item: QueueItem) => ({
    key: item.kind === 'suggestion' ? item.suggestion.id : item.id,
    ...(item.kind === 'suggestion' ? { isReview: true as const } : {}),
    draw: () => (
      <view role="status" className={e.queue.base}>
        {item.kind === 'conflict' ? (
        <view className={e.queue.item}>
          <view className={e.queue.body}>
            <text className={e.queue.title}>
              {liveState.label ? jinshuText('@jinshu.editor.queue.conflict.file', { name: liveState.label }) : jinshuText('@jinshu.editor.queue.conflict')}
            </text>
            <text className={e.queue.detail}>{jinshuText('@jinshu.editor.queue.conflict.undo')}</text>
          </view>
          <view className={e.queue.actions}>
            <Button label={jinshuText('@jinshu.editor.compare')} size="sm" variant="ghost" onClick={compareVersions} />
            {conflictAnswers}
          </view>
        </view>
      ) : item.kind === 'save-request' ? (
        <view className={e.queue.item}>
          <view className={e.queue.body}>
            <text className={e.queue.title}>{jinshuText('@jinshu.editor.queue.save', { name: item.origin.label ?? item.origin.id })}</text>
            {item.summary && <text className={e.queue.detail}>{item.summary}</text>}
          </view>
          <view className={e.queue.actions}>
            <Button label={jinshuText('@jinshu.editor.queue.save.decline')} size="sm" variant="ghost" onClick={settle(() => sendMsg({ t: 'answer', kind: 'save-request', id: item.id, answer: 'decline' }))} />
            <Button label={jinshuText('@jinshu.editor.queue.save.confirm')} size="sm" variant="tonal" onClick={settle(() => sendMsg({ t: 'answer', kind: 'save-request', id: item.id, answer: 'save' }))} />
          </view>
        </view>
      ) : (
        <view className={e.queue.item}>
          <view className={e.queue.body}>
            <text className={e.queue.title}>
              {jinshuText('@jinshu.editor.queue.suggestion', {
                name: item.suggestion.origin.label ?? item.suggestion.origin.id,
                note: suggestionText(item.suggestion, madeOn(item.suggestion, doc)),
              })}
            </text>
            {item.suggestion.status === 'outdated' && <text className={e.queue.detail}>{jinshuText(outdatedWord(item.suggestion))}</text>}
            {item.suggestion.downgraded && (
              <text className={e.queue.detail}>
                {jinshuText(item.suggestion.downgraded === 'focus' ? '@jinshu.editor.queue.downgraded.focus' : '@jinshu.editor.queue.downgraded.large')}
              </text>
            )}
          </view>
          <view className={e.queue.actions}>
            {item.place && (
              <Button label={jinshuText('@jinshu.editor.review.show')} size="sm" variant="ghost" onClick={() => showSuggestion(item.place!)} />
            )}
            <Button label={jinshuText('@jinshu.editor.suggestion.reject')} size="sm" variant="ghost" onClick={() => rejectSuggestion(item.suggestion.id)} />
            {item.suggestion.status !== 'outdated' && (
              <Button label={jinshuText('@jinshu.editor.suggestion.accept')} size="sm" variant="tonal" onClick={() => acceptSuggestion(item.suggestion.id)} />
            )}
          </view>
        </view>
      )}
      </view>
    ),
  });
  // One thing at a time, the most urgent first: what came of the last press, words in no document, what stops saving, and
  // then what others wait for. Together they would leave no room for the document on a phone.
  const long = tooLong.value;
  const broken = brokeOffShown ? [{ key: brokeOffShown, draw: () => (
      <EditorNotice
        title={jinshuText('@jinshu.editor.brokeOff', { name: brokeOffShown.origin.label ?? brokeOffShown.origin.id })}
        details={[jinshuText(brokeOffShown.suggestionId ? '@jinshu.editor.brokeOff.kept' : '@jinshu.editor.brokeOff.nothing')]}
      >
        <Button label={jinshuText('@jinshu.editor.agent.dismiss')} size="sm" variant="ghost" onClick={settle(() => brokeOff.set(null))} />
      </EditorNotice>
    ) }] : [];
  const asks: readonly { readonly key: unknown; readonly isReview?: true; readonly draw: () => Child }[] = [
    ...(long ? [{ key: long, draw: () => (
      <EditorNotice title={jinshuText('@jinshu.editor.tooLong')} details={[jinshuText('@jinshu.editor.tooLong.detail')]}>
        <Button label={jinshuText('@jinshu.editor.agent.dismiss')} size="sm" variant="ghost" onClick={settle(() => tooLong.set(null))} />
        {canSource && <Button label={jinshuText('@jinshu.editor.source.enter')} size="sm" variant={long.canSplit ? 'ghost' : 'tonal'} onClick={() => { tooLong.set(null); enterSource(); }} />}
        {long.canSplit && <Button label={jinshuText('@jinshu.editor.tooLong.split')} size="sm" variant="tonal" onClick={() => splitLong(long.id)} />}
      </EditorNotice>
    ) }] : []),
    ...(isOverfull.value ? [{ key: 'full', draw: () => (
      <EditorNotice title={jinshuText('@jinshu.editor.full')} details={[jinshuText('@jinshu.editor.full.detail')]}>
        {openField()?.kind === 'paragraph' && <Button label={jinshuText('@jinshu.editor.tooLong.split')} size="sm" variant="tonal" onClick={splitTyped} />}
      </EditorNotice>
    ) }] : []),
    ...(unmovedNotice ? [{ key: unmovedNotice, draw: () => (
      <EditorNotice
        title={unmovedWords(unmovedNotice)[0]}
        details={unmovedWords(unmovedNotice).slice(1) as string[]}
      >
        <Button label={jinshuText('@jinshu.editor.agent.dismiss')} size="sm" variant="ghost" onClick={settle(() => { passUnmoved(); unmoved.set(null); })} />
        {unmovedNotice.changedBy && (unmovedNotice.action === 'undo' || unmovedNotice.action === 'redo') && (
          <Button label={jinshuText(unmovedNotice.action === 'redo' ? '@jinshu.editor.history.redoAnyway' : '@jinshu.editor.history.undoAnyway')} startIcon={unmovedNotice.action} size="sm" variant="tonal" onClick={() => stepHistory(unmovedNotice.action as 'undo' | 'redo', unmovedNotice)} />
        )}
        {unmovedNotice.action === 'copy' && conflict && <Button label={jinshuText('@jinshu.editor.conflict.copy')} size="sm" variant="tonal" onClick={() => { unmoved.set(null); answerConflict('copy'); }} />}
        {(unmovedNotice.action === 'save' || unmovedNotice.action === 'save-as') && <Button label={jinshuText(unmovedNotice.action === 'save-as' ? '@jinshu.editor.saveAs.without' : unmovedNotice.conflictAnswer ? '@jinshu.editor.save.overwrite' : '@jinshu.editor.save.without')} size="sm" variant="tonal" onClick={() => saveWithout(unmovedNotice)} />}
        {unmovedNotice.action === 'insert-aside' && apart && <CopyButton text={apart.text} label={jinshuText('@jinshu.editor.aside.copy')} size="sm" />}
      </EditorNotice>
    ) }] : []),
    ...(refused.value ? [{ key: refused.value, draw: () => (
      <EditorNotice title={jinshuText(refused.value!.stale ? '@jinshu.editor.refused.stale' : '@jinshu.editor.refused')} details={refused.value!.stale ? undefined : refused.value!.words}>
        <Button label={jinshuText('@jinshu.editor.agent.dismiss')} size="sm" variant="ghost" onClick={settle(() => refused.set(null))} />
      </EditorNotice>
    ) }] : []),
    ...(isUnturned.value ? [{ key: 'unturned', draw: () => (
      <EditorNotice title={jinshuText('@jinshu.editor.format.turnIntoLoses')}>
        <Button label={jinshuText('@jinshu.editor.agent.dismiss')} size="sm" variant="ghost" onClick={settle(() => isUnturned.set(false))} />
      </EditorNotice>
    ) }] : []),
    ...(copyFailed.value && !picked.value ? [{ key: 'copy', draw: () => (
      <text role="alert" className={e.pickBar.note}>{jinshuText('@jinshu.editor.pick.copyFailed')}</text>
    ) }] : []),
    ...(isUncut.value ? [{ key: 'uncut', draw: () => (
      <EditorNotice title={jinshuText('@jinshu.editor.pick.notCut')}>
        <Button label={jinshuText('@jinshu.editor.agent.dismiss')} size="sm" variant="ghost" onClick={settle(() => isUncut.set(false))} />
      </EditorNotice>
    ) }] : []),
    ...(isMerged.value ? [{ key: 'merged', draw: () => (
      <EditorNotice title={jinshuText('@jinshu.limit', { limit: 'blocks' })} details={[jinshuText('@jinshu.editor.pasteMerged')]}>
        <Button label={jinshuText('@jinshu.editor.agent.dismiss')} size="sm" variant="ghost" onClick={settle(() => isMerged.set(false))} />
      </EditorNotice>
    ) }] : []),
    ...lost.value.map(text => ({ key: `lost ${text.key}`, draw: () => <KeptNotice key={text.key} text={text.text} isStale={text.stale} reasons={text.reasons} onInsert={readOnly ? undefined : () => insertLost(text)} onDiscard={settle(() => dropLost(text.key))} /> })),
    ...queue.filter(({ kind }) => kind === 'conflict').map(drawAsk),
    ...(fileNotice && !fileNotice.isNews ? [{ key: fileNotice.title, draw: drawFileNotice }] : []),
    ...(isUnkept ? [{ key: 'unkept', draw: () => <EditorNotice title={jinshuText('@jinshu.editor.unkept')} details={[jinshuText('@jinshu.editor.unkept.detail')]} /> }] : []),
    ...(apart ? [{ key: apart.id, draw: () => (
      <KeptNotice
        key={apart.id}
        at={apart.updatedAt}
        reason={apart.kind === 'aside-draft' ? apart.reason : 'displaced'}
        text={apart.text}
        onInsert={apart.kind === 'displaced-edit' && !readOnly ? () => answerAside('insert') : undefined}
        onSaveAs={(apart.kind === 'aside-draft' || readOnly) && canSaveAs ? () => answerAside('save-as') : undefined}
        onDiscard={settle(() => answerAside('discard'))}
      />
    ) }] : []),
    ...(restored ? [{ key: restored.id, draw: () => (
      <RestoredNotice
        updatedAt={restored.updatedAt}
        onKeep={settle(() => sendMsg({ t: 'answer', kind: 'restored-draft', id: restored.id, answer: 'keep' }))}
        onDiscard={settle(() => sendMsg({ t: 'answer', kind: 'restored-draft', id: restored.id, answer: 'discard' }))}
      />
    ) }] : []),
    ...(sourceSave?.draftFailed === 'reading' ? [{ key: 'unread', draw: () => <EditorNotice title={jinshuText('@jinshu.editor.aside.unread')} details={[jinshuText('@jinshu.editor.aside.unread.detail')]} /> }] : []),
    ...(brokeOffShown?.suggestionId ? [] : broken),
    ...(latestBatch ? [{ key: latestBatch.batchId, draw: () => (
      <view role="status" className={e.agentBar.base}>
        <text className={e.agentBar.text}>
          {jinshuText(latestBatch.away ? '@jinshu.editor.agent.changedAway' : '@jinshu.editor.agent.changed', {
            name: latestBatch.origin.label ?? latestBatch.origin.id,
            count: latestCount,
          })}
        </text>
        {latestRefusal && <text className={e.history.refused}>{refusalText(latestRefusal.changedBy)}</text>}
        {latestRefusal?.changedBy && <text className={e.history.refused}>{anywayText('undo', latestRefusal.changedBy)}</text>}
        <view className={e.agentBar.actions}>
          {latestOrder.length > 0 && (!changeShown || latestRefusal) && (
            <Button
              label={jinshuText('@jinshu.editor.agent.view')}
              size="sm"
              variant="ghost"
              onClick={nextChange}
            />
          )}
          {(!latestRefusal || latestRefusal.changedBy) && <Button label={jinshuText(latestRefusal ? '@jinshu.editor.history.undoAnyway' : '@jinshu.editor.agent.undo')} startIcon="undo" size="sm" variant="tonal" onClick={() => undoBatch(latestBatch.batchId, latestRefusal !== null)} />}
          <Tooltip content={jinshuText('@jinshu.editor.agent.dismiss')} placement="bottom"><IconButton label={jinshuText('@jinshu.editor.agent.dismiss')} icon="close" size="sm" onClick={settle(() => dropBatch(latestBatch.batchId))} /></Tooltip>
        </view>
      </view>
    ) }] : []),
    ...queue.filter(({ kind }) => kind !== 'conflict').map(drawAsk),
    ...(brokeOffShown?.suggestionId ? broken : []),
    ...(fileNotice?.isNews ? [{ key: fileNotice.title, draw: drawFileNotice }] : []),
  ];
  // It stays where the person stepped to, unless something more urgent came since; what is settled makes room for what follows it.
  const askAt = (() => {
    if (!turned.value) return 0;
    const { at, index, known } = turned.value;
    const own = asks.findIndex(({ key }) => key === at);
    const place = own >= 0 ? own : Math.min(index, asks.length - 1);
    const previous = new Set(known);
    const newer = asks.findIndex(({ key }) => !previous.has(key));
    return newer >= 0 && newer < place ? newer : place;
  })();
  const stepAsk = (step: number) => {
    const index = (askAt + step + asks.length) % asks.length;
    const { key } = asks[index];
    turned.set({ at: key, index, known: asks.map(each => each.key) });
    const item = queue.find(each => each.kind === 'suggestion' && each.suggestion.id === key);
    if (item?.kind === 'suggestion' && item.place) showSuggestion(item.place);
  };
  const askActions = stableCallbacks(turned, {
    stepAsk,
    rejectAll: () => rejectSuggestion(),
    acceptAll: () => acceptSuggestion(),
  });
  const ask = asks[askAt];
  const hasTopNotices = (!readOnly && showFind.value) || topMarks.length > 0 || ask !== undefined;

  /** The selected block's More menu: what its bar has no room for. */
  const selectionMore = (block: JinshuBlock): MenuEntry[] => {
    const at = placeNow(block.id);
    const entries: MenuEntry[] = [];
    if (at && at.index > 0) entries.push({ id: 'mv-up', label: jinshuText('@jinshu.editor.blockMenu.moveUp'), icon: 'arrow-up', onClick: () => { moveBlock(block.id, -1); holdMoved(block.id); } });
    if (at && at.index < at.siblings.length - 1) entries.push({ id: 'mv-dn', label: jinshuText('@jinshu.editor.blockMenu.moveDown'), icon: 'arrow-down', onClick: () => { moveBlock(block.id, 1); holdMoved(block.id); } });
    entries.push({
      id: 'dup',
      label: jinshuText('@jinshu.editor.blockMenu.duplicate'),
      icon: 'copy',
      onClick: () => duplicateBlock(block),
    });
    // Where the format holds no caption, the alt text is already edited in place.
    if (block.type === 'image' && captionField(block, docFormat) === 'caption') {
      entries.push({ id: 'alt', label: jinshuText('@jinshu.editor.block.imageAlt'), icon: 'edit', onClick: () => textDialogFor.set(block.id) });
    }
    if (block.type === 'audio' || block.type === 'file') {
      entries.push({ id: 'text', label: jinshuText('@jinshu.editor.media.info', { kind: block.type }), icon: 'edit', onClick: () => textDialogFor.set(block.id) });
    }
    if (block.type === 'image') entries.push({ id: 'preview', label: jinshuText('@jinshu.editor.selection.preview'), icon: 'expand', onClick: () => previewId.set(block.id) });
    const onFileClick = props.onFileClick;
    if (block.type === 'file' && onFileClick) {
      entries.push({
        id: 'open',
        label: jinshuText('@jinshu.view.file.open'),
        icon: 'document',
        onClick: () => onFileClick(props.resolveSrc ? props.resolveSrc(block.src) : block.src, { blockId: block.id, action: 'open' }),
      });
    }
    if (props.onAskAgent) entries.push({ id: 'ask', label: jinshuText('@jinshu.editor.blockMenu.askAgent'), icon: 'message', onClick: () => props.onAskAgent?.([block.id]) });
    entries.push(...aroundEntries(block));
    return entries;
  };

  /**
   * A selected block's bar, its actions labeled: Replace for media, an image's width or a file's
   * display, a columns block's layout, then Delete and More. On touch it leads with the block around a nested one,
   * More stays pinned at its end, and Replace and Delete turn to icons where choices share the dock.
   */
  const renderSelectionBar = (block: JinshuBlock, place: 'float' | 'dock') => {
    const parent = columnsAround(block.id);
    const media = isMediaBlock(block) ? block : null;
    const sep = <view aria-hidden className={e.selectionBar.sep} />;
    const wide = block.type === 'columns' ? wideColumnIndex(block) : null;
    const hasChoices = block.type === 'image' || block.type === 'file' || block.type === 'columns';
    const returnTo = block.type === 'columns' ? rememberedChild(block) : null;
    const levels = parent
      ? [{ type: parent.type, onSelect: () => { stepUp(block.id); reveal(`jinshu-${scope}-r-${parent.id}`, { block: 'start' }); } }, { type: block.type }]
      : returnTo
        ? [{ type: block.type }, { type: returnTo.type, onSelect: () => { openOrSelect(returnTo); reveal(blockElementId(scope, returnTo.id)); } }]
        : null;
    // With choices the dock has room for words or icons, not both: Replace keeps its word, as an icon alone it is not
    // recognisable; Delete keeps its trash icon, which is.
    const compact = place === 'dock' && hasChoices;
    const action = (label: string, icon: 'refresh' | 'delete', onClick: () => void) =>
      compact && icon === 'delete' ? (
        <Tooltip content={label} placement="top"><IconButton label={label} icon={icon} size="sm" onClick={onClick} /></Tooltip>
      ) : (
        <Button label={label} startIcon={compact ? undefined : icon} size="sm" variant="ghost" onClick={onClick} />
      );
    const menuPlacement = place === 'dock' ? 'top' : 'bottom';
    // A bar is one line: a choice whose options would not fit there inline is a menu button showing the current one.
    const choice = (label: string, value: string, options: readonly { value: string; label: string }[], onChange: (value: string) => void) =>
      fitsInline(options) ? (
        <SegmentedControl label={label} size="sm" width="content" value={value} items={options} onChange={onChange} className={e.selectionBar.choice} />
      ) : (
        <Menu label={label} size="sm" placement={menuPlacement} items={[{ type: 'radio', value, onChange, keepOpen: false, options }]}>
          <Button label={options.find(option => option.value === value)?.label ?? label} endIcon="chevron-down" size="sm" variant="ghost" />
        </Menu>
      );
    const more = (
      <Menu label={jinshuText('@jinshu.editor.selection.more')} size="sm" placement={menuPlacement} items={selectionMore(block)}>
        <Button label={jinshuText('@jinshu.editor.selection.more')} startIcon="more" size="sm" variant="ghost" />
      </Menu>
    );
    const items = (
      <>
        {media && hasMedia && action(jinshuText('@jinshu.editor.selection.replace'), 'refresh', () => replaceMedia(media))}
        {block.type === 'image' &&
          allows({ block: 'image', field: 'size' }) &&
          choice(
            jinshuText('@jinshu.editor.media.width'),
            block.size ?? 'full',
            (['sm', 'md', 'full'] as const).map(size => ({ value: size, label: jinshuText('@jinshu.editor.block.imageSize', { size }) })),
            size => command([{ op: 'update', id: block.id, attributes: { size: size === 'full' ? null : (size as 'sm' | 'md') }, noteWord: note('@jinshu.note.imageProps') }]),
          )}
        {block.type === 'file' &&
          allows({ block: 'file', field: 'display' }) &&
          choice(
            jinshuText('@jinshu.editor.media.display'),
            block.display ?? 'attachment',
            (['attachment', 'inline'] as const).map(display => ({ value: display, label: jinshuText('@jinshu.editor.block.fileDisplay', { display }) })),
            display => command([{ op: 'update', id: block.id, attributes: { display: display === 'attachment' ? null : 'inline' }, noteWord: note('@jinshu.note.mediaProps') }]),
          )}
        {block.type === 'columns' &&
          choice(
            jinshuText('@jinshu.editor.block.columnCountLabel'),
            String(block.columns.length),
            ['2', '3'].map(count => ({ value: count, label: jinshuText('@jinshu.editor.block.columnCount', { count: Number(count) }) })),
            count => command(columnCountOps(block, Number(count))),
          )}
        {block.type === 'columns' &&
          allows({ block: 'columns', field: 'widths' }) &&
          choice(
            jinshuText('@jinshu.editor.block.columnWidthsLabel'),
            wide === null ? 'equal' : String(wide),
            [
              { value: 'equal', label: jinshuText('@jinshu.editor.block.columnsEqual') },
              ...block.columns.map((_, index) => ({ value: String(index), label: jinshuText('@jinshu.editor.block.columnWider', { index: index + 1 }) })),
            ],
            value => command(columnWidthOps(block, value === 'equal' ? null : Number(value))),
          )}
        {action(jinshuText('@jinshu.editor.object.delete'), 'delete', () => deleteSelected(block.id))}
      </>
    );
    const toolbar = { role: 'toolbar' as const, 'aria-label': jinshuText('@jinshu.editor.selection.toolbar'), 'data-testid': props['data-testid'] && `${props['data-testid']}-selection-bar` };
    // Its own row above the actions, so the current level never reads as one of them.
    const path = levels && (
      <view className={e.selectionBar.pathRow}>
        <SelectionPath levels={levels} />
      </view>
    );
    return place === 'dock' ? (
      <view {...toolbar} className={e.selectionBar.dock}>
        {path}
        <view className={e.selectionBar.actions}>
          {/* Keyed by the selection: a switch starts the row again at its first action. */}
          <scroll key={block.id} className={e.selectionBar.scroll}>
            <view className={e.selectionBar.row}>{items}</view>
          </scroll>
          {sep}
          {/* The pill that has Undo gives this bar its place. */}
          {hasUndo && <Tooltip content={withKeys(jinshuText('@jinshu.editor.undo'), 'Mod+Z')} placement="top"><IconButton label={jinshuText('@jinshu.editor.undo')} icon="undo" size="sm" disabled={!canUndo} onClick={() => stepHistory('undo')} /></Tooltip>}
          {more}
        </view>
      </view>
    ) : (
      <view {...toolbar} className={e.selectionBar.base}>
        {path}
        <view className={e.selectionBar.row}>
          {items}
          {more}
        </view>
      </view>
    );
  };

  // ---- What the blocks are drawn with ----

  const slashMenu = (): Child => {
    const choices = matchSlash(slash.value?.query ?? '');
    const selected = Math.min(slashIndex.value, choices.length - 1);
    // Anchored to the caret it follows the typing; the View places it below or above, whichever
    // side has room between the keyboard bar or dock and the top, and caps it to scroll there.
    return (
      <popover
        id={`${fieldId}-slash`}
        mode="manual"
        open
        anchor={`${fieldId}:caret`}
        autoFocus={false}
        style={{ positionArea: 'bottom span-inline-end' }}
        className={e.slashMenu.base}
      >
        <text className={e.slashMenu.hint}>
          {selected < 0 ? jinshuText('@jinshu.editor.slash.unchosen') : slash.value?.query ? jinshuText('@jinshu.editor.slash.matching', { query: slash.value.query }) : jinshuText('@jinshu.editor.slash.hint')}
        </text>
        <scroll className={e.slashMenu.scroll}>
          <view role="listbox" aria-label={jinshuText('@jinshu.editor.insert.block')} className={e.slashMenu.grid}>
            {choices.map(({ item, label }, index) => (
              <button
                key={item.id}
                id={slashOptionId(item.id)}
                role="option"
                aria-label={nameOf(label)}
                aria-selected={index === selected}
                onClick={() => pickSlash(item.id)}
                className={cx(e.slashMenu.item, index === selected ? e.slashMenu.itemSelected : e.slashMenu.itemIdle)}
              >
                <TypeMarkView mark={item} look={e.slashMenu} />
                <text className={e.slashMenu.label}>{label}</text>
              </button>
            ))}
          </view>
        </scroll>
      </popover>
    );
  };

  const isAt = (id: string, part: FieldPart) => activeId.value === id && activePart.value === part;
  const leaveKey = (step: -1 | 1) => (event: EditorKeyEvent) => {
    if (slash.value) {
      moveSlash(step);
      event.preventDefault();
      return;
    }
    // From the first or last line only: elsewhere the caret moves within the field.
    const field = openField();
    if (field && event.edge === (step < 0 ? 'start' : 'end') && stepField(field, step)) event.preventDefault();
  };
  const escapeKey = (event: EditorKeyEvent) => {
    event.preventDefault();
    if (slash.value) {
      slash.set(null);
      // The slash is text from here on.
      noteTyping();
    } else if (activeId.value !== null && activeId.value === selectedNonTextId.value) leaveSelection();
    else stepOut();
  };
  const turnKey = (kind: string) => (event: EditorKeyEvent) => {
    event.preventDefault();
    const id = activeId.value ?? (picked.value && picked.value.anchor === picked.value.head ? picked.value.anchor : null);
    if (!allows({ block: blockOfKind(kind) })) return;
    if (itemsNow()) turnItems(kind);
    else if (id !== null) turnInto(id, kind);
  };
  const turnKeys: EditorKeys = { 'Mod+1': turnKey('h1'), 'Mod+2': turnKey('h2'), 'Mod+3': turnKey('h3'), 'Mod+4': turnKey('h4'), 'Mod+0': turnKey('paragraph') };
  const tickKey = (event: EditorKeyEvent) => { if (tickItems()) event.preventDefault(); };
  const pickKeys: EditorKeys = {
    ArrowUp: event => { event.preventDefault(); stepPick(-1); },
    ArrowDown: event => { event.preventDefault(); stepPick(1); },
    Enter: event => {
      event.preventDefault();
      const id = picked.value?.head ?? null;
      const [at, item] = [placeNow(id), itemNow(id)];
      if (item) openItem(item.item, item.list, 'end');
      else if (at) openOrSelect(at.block);
      else lineAtGap();
    },
    Escape: event => { event.preventDefault(); leavePick(); },
    'Mod+Shift+ArrowUp': event => { event.preventDefault(); movePicked(-1); },
    'Mod+Shift+ArrowDown': event => { event.preventDefault(); movePicked(1); },
    'Mod+Enter': tickKey,
    'Mod+D': event => { event.preventDefault(); duplicatePicked(); },
    'Mod+Shift+C': event => { event.preventDefault(); void copyPicked(); },
    // With blocks picked, Tab goes on through the page.
    Tab: event => { if (pickedNow()?.list) { event.preventDefault(); indentPicked(1); } },
    'Shift+Tab': event => { if (pickedNow()?.list) { event.preventDefault(); indentPicked(-1); } },
    ...turnKeys,
  };
  const doKey = (run: () => void) => (event: EditorKeyEvent) => {
    event.preventDefault();
    run();
  };
  /** What this drawing's field holds. Its handlers hear the device until the next drawing is there. During render only. */
  const drawnText = (id: string, part: FieldPart): ShownText => (shownText.current = { id, part, text: draftText.value, lead: '', marker: '', past: null, at: null, formatted: null });
  /** Where a place in the field is in the draft, which can have others' words the field does not show yet. */
  const placeInDraft = (shown: ShownText | null, range: TextRange): TextRange => {
    if (!shown) return range;
    const before = (shown.marker || shown.lead).length;
    const at = { start: Math.max(0, range.start - before), end: Math.max(0, range.end - before) };
    const { text, formatted } = shown;
    if (!formatted) return movedRange(text, draftText.value, at);
    return movedRange(formatted.text, draftText.value, inFormatted(shown, at) ?? movedRange(text, formatted.text, at));
  };
  /** Where a place in the unformatted text is in the formatted one; undefined when it cuts through what formatting put there. */
  const inFormatted = ({ text, formatted }: ShownText, range: TextRange): TextRange | undefined => {
    if (!formatted) return undefined;
    const { start, end } = range;
    if (formatted.from?.start === start && formatted.from.end === end) return formatted.to;
    const whole = changedSpan(text, formatted.text);
    const grown = formatted.text.length - text.length;
    if (end < whole.start) return range;
    if (start > whole.end) return { start: start + grown, end: end + grown };
    if (start <= whole.start && end >= whole.end && end - start > whole.end - whole.start) return { start, end: end + grown };
    const spans = markSpans(text, formatted.text);
    const at = spans && movedRange(text, formatted.text, range, spans);
    const isWhole = at && (spans.every(span => span.text === '') || formatted.text.slice(at.start, at.end) === text.slice(start, end));
    return isWhole ? at : undefined;
  };
  /** Formatting that does not show yet gives way to a key or paste that cuts through it: the words are the ones on the screen. */
  const settleFormat = (shown: ShownText, range: TextRange) => {
    if (!shown.formatted || shown.formatted.text !== draftText.value || inFormatted(shown, range)) return;
    shown.formatted = null;
    writeFormat({ text: shown.text, start: range.start, end: range.end });
  };
  /** As `placeInDraft`, also where the caret is said as it was before others' words went in at a word's end. */
  const caretInDraft = (shown: ShownText, range: TextRange): TextRange => {
    const ended = wordEnd.current;
    if (ended?.shown && isAt(ended.shown.id, ended.shown.part) && ended.from.start === range.start && ended.from.end === range.end) return ended.to;
    wordEnd.current = null;
    return placeInDraft(shown, range);
  };
  /** A key acts where the caret is as it is pressed: what `onSelectionChange` said last can be older. */
  const atCaret = (shown: ShownText, keys: EditorKeys): EditorKeys =>
    Object.fromEntries((Object.entries(keys) as [string, (event: EditorKeyEvent) => void][]).map(([key, act]) => [key, (event: EditorKeyEvent) => {
      // Behind a key that changed the text or went to another field, the caret is where that key left it.
      const { start, end } = event.selection;
      const isBehind = !isAt(shown.id, shown.part) || (shown.past?.start === start && shown.past.end === end);
      shown.at = { start, end };
      if (!isBehind) {
        settleFormat(shown, shown.at);
        selection.current = caretInDraft(shown, shown.at);
      }
      wordEnd.current = null;
      const before = draftText.value;
      act(event);
      if (draftText.value !== before) shown.past = { start, end };
    }]));
  const fieldKeys = (kind: FieldKind, shown: ShownText): EditorKeys => atCaret(shown, {
    ArrowUp: leaveKey(-1),
    ArrowDown: leaveKey(1),
    Escape: escapeKey,
    Backspace: event => {
      if (event.edge !== 'start') return;
      // Held down, it comes again from the start of a paragraph already joined: that joins no other one.
      if (caretRange().end > 0 || backspaceKey()) event.preventDefault();
    },
    Enter: event => {
      // A formula starts on its first line, also after `$$`, which the page may not have drawn yet.
      if (openField()?.kind === 'math') {
        if (draftText.value.trim() === '') event.preventDefault();
        return;
      }
      const choice = slash.value ? slashChoice() : undefined;
      if (choice) pickSlash(choice.item.id);
      else slash.set(null);
      if (choice || enterKey()) event.preventDefault();
    },
    ...(kind === 'math'
      ? {}
      : {
          'Mod+B': doKey(() => { if (allows({ mark: 'bold' })) applyFormatButton('**'); }),
          'Mod+I': doKey(() => { if (allows({ mark: 'italic' })) applyFormatButton('*'); }),
          'Mod+U': doKey(() => { if (allows({ mark: 'underline' })) applyFormatButton('++'); }),
          'Mod+E': doKey(() => { if (allows({ mark: 'code' })) applyFormatButton('`'); }),
          'Mod+K': doKey(() => openLink()),
        }),
    ...(kind === 'paragraph' || kind === 'heading' || kind === 'item' ? { 'Mod+/': doKey(toggleSlash) } : {}),
    ...(kind === 'paragraph' || kind === 'heading' || kind === 'item' ? turnKeys : {}),
    ...(kind === 'item'
      ? {
          // The first item of a list has none above to go under; the key stays here either way.
          Tab: doKey(() => indentItem()),
          'Shift+Tab': doKey(() => outdentItem()),
          'Mod+Enter': tickKey,
        }
      : {}),
    ...(kind === 'cell'
      ? {
          Tab: doKey(() => { const field = openField(); if (field?.kind === 'cell') stepCell(field, 1); }),
          'Shift+Tab': doKey(() => { const field = openField(); if (field?.kind === 'cell') stepCell(field, -1); }),
        }
      : {}),
  });

  /**
   * What the open field hears. Several inputs can come before the next render, and an earlier one can have made
   * another block of the text: "# " and "- " do. What is typed behind it goes there, whether the letters come from
   * the field that still has the marker or from the new one.
   */
  const fieldInput = (shown: ShownText) => (text: string, event?: { readonly composing: boolean }) => {
    if (!isAt(shown.id, shown.part)) return;
    if (shown.marker) {
      shown.lead = text.startsWith(shown.marker) ? shown.marker : '';
      shown.marker = '';
    }
    const next = text.startsWith(shown.lead) ? text.slice(shown.lead.length) : text;
    const { text: from, at: held, formatted } = shown;
    const isFormatted = formatted !== null && formatted.text === typedText.current;
    const edit = isFormatted ? replacedAt(from, next, held, formatted.from) : null;
    const place = edit && inFormatted(shown, edit);
    shown.text = next;
    shown.past = null;
    shown.at = edit && { start: edit.start + edit.text.length, end: edit.start + edit.text.length };
    isReopened.current = false;
    wordEnd.current = null;
    if (edit && place) {
      const written = formatted!.text.slice(0, place.start) + edit.text + formatted!.text.slice(place.end);
      const caret = place.start + edit.text.length;
      // The same words put over the ones picked leave the caret behind them too.
      if (edit.text !== '' && written === formatted!.text) selection.current = { start: caret, end: caret };
      else if (from !== next) selection.current = place;
      onFieldInput(written, event);
      shown.formatted = { text: draftText.value, from: shown.at, to: caretRange() };
    } else {
      // Formatting that does not show yet gives way to words typed through it.
      onFieldInput(next, event, isFormatted ? undefined : from);
      shown.formatted = null;
    }
    if (!isReopened.current || activeId.value === null) return;
    const rest = draftText.value;
    const marker = next.endsWith(rest) ? shown.lead + next.slice(0, next.length - rest.length) : '';
    Object.assign(shown, { id: activeId.value, part: activePart.value, text: rest, lead: '', marker, at: null, formatted: null });
  };
  /** The open text field as the block that holds it draws it. During render only. */
  const openText = (): OpenText | null => {
    const field = activeField;
    if (!field) return null;
    const { blockId, part } = field;
    const shown = drawnText(blockId, part);
    const choice = slash.value ? slashChoice() : undefined;
    return {
      id: fieldId,
      text: draftText,
      editor: draftEditor,
      keys: fieldKeys(field.kind, shown),
      commands: fieldCommands(() => draftText.value, startCut, true),
      optionId: choice && slashOptionId(choice.item.id),
      // Its marks drawn as the read view draws them; a mark's shorthand shows, dimmed, while the caret touches it.
      runs: renderEditorRuns(sourceMarks(draftText.value, dialectOf(docFormat), typedOptions(field)), { inHeading: field.kind === 'heading' }),
      onLayout: props.typewriterMode ? ({ height }) => void (fieldHeight.current = height) : undefined,
      caretLine: props.typewriterMode ? { id: `jinshu-${scope}-caret-line`, top: caretLineBox.value.top, height: Math.max(1, caretLineBox.value.height) } : undefined,
      onChange: fieldInput(shown),
      onPaste: event => { if (isAt(shown.id, shown.part)) pasteInField(event); },
      onSelectionChange: sel => {
        if (!isAt(shown.id, shown.part)) return;
        if (wordEnd.current?.shown !== shown) wordEnd.current = null;
        shown.at = { start: sel.start, end: sel.end };
        const at = caretInDraft(shown, sel);
        noteSelection(draftText.value, { ...sel, ...at });
        const now = openField();
        if (now && slash.value && slash.value.at !== null) followSlash(now, draftText.value, at.end, '');
        centerCaretLine(sel);
      },
      // The field stays the one being edited: a tap on the format bar blurs it first.
      onBlur: () => { if (isAt(blockId, part)) commitField(); },
      beside: (
        <>
          {slash.value !== null && slashMenu()}
          {env.pointer === 'fine' && marksTaken !== 'none' && <FormatBubble tools={bar} taken={marksTaken} />}
        </>
      ),
    };
  };
  const renderMath = (block: MathBlock, isSmall: boolean): JSX.Element => {
    const shown = drawnText(block.id, null);
    return (
    <view id={blockElementId(scope, block.id)} className={e.mathEditor.base}>
      <scroll className={e.mathEditor.scroll}>
        <view className={e.mathEditor.preview}>
          <MathFormulaView latex={bareLatex(draftText.value) || block.latex} isWritten={mathWeight(bareLatex(draftText.value) || block.latex).nodes > (isSmall ? 0 : mathWeight(block.latex).nodes) + DRAFT_NODES} />
        </view>
      </scroll>
      <view className={e.mathEditor.source}>
        <view aria-hidden onLayout={onFieldBuilt} className={e.textEditor.built} />
        <textarea
          id={fieldId}
          aria-label={jinshuText('@jinshu.editor.edit.source', { type: 'math' })}
          bind={draftText}
          ref={draftEditor}
          autoFocus
          rows={1}
          maxRows={6}
          placeholder={jinshuText('@jinshu.editor.math.editPlaceholder', { example: '\\int_0^\\infty e^{-x^2}\\,dx = \\frac{\\sqrt{\\pi}}{2}' })}
          {...fieldCommands(() => draftText.value, startCut)}
          onChange={fieldInput(shown)}
          onPaste={event => {
            pasteInText(event, block.id, () => pasteFieldWords(event, () => draftText.value, onFieldInput, false, () => startPaste(event), pasteTooLong));
          }}
          onSelectionChange={sel => { if (isAt(block.id, null)) selection.current = placeInDraft(shown, sel); }}
          onBlur={() => { if (isAt(block.id, null)) commitField(); }}
          keys={fieldKeys('math', shown)}
          className={e.mathEditor.field}
        />
        <view className={e.mathEditor.footer}>
          <text className={e.mathEditor.hint}>{jinshuText('@jinshu.editor.math.hint')}</text>
          <Button label={jinshuText('@jinshu.editor.done')} size="sm" variant="tonal" onClick={endEditing} />
        </view>
      </view>
    </view>
    );
  };

  /** What holds `block`: deleting it, which "Delete block" does not, and its own actions, innermost first. */
  const aroundEntries = (block: JinshuBlock): MenuEntry[] => {
    const parent = placeNow(block.id)?.parent;
    const cur = currentDoc();
    if (!parent || !cur) return [];
    const around = parent.type === 'list' ? rootList(cur, parent) : parent;
    return [
      { id: 'del-around', label: jinshuText('@jinshu.editor.blockMenu.deleteAround', { type: around.type }), icon: 'delete', variant: 'destructive', onClick: () => deleteBlock(around.id) },
      { type: 'divider' },
      { id: 'around', label: jinshuText('@jinshu.editor.blockMenu.around', { type: around.type }), items: blockMenu(around) },
    ];
  };
  /** Deletes the open list item, the caret going to the one above it. */
  const deleteItem = () => {
    const field = openField();
    const root = placeNow(activeId.value)?.block;
    if (field?.kind !== 'item' || root?.type !== 'list') return;
    const { row, rowIndex } = field;
    if (row.list.items.length === 1 && !row.up) {
      deleteBlock(root.id);
      return;
    }
    const beside = listRows(root)[rowIndex - 1] ?? listRows(root).find(({ list: l }, i) => i > rowIndex && l === row.list);
    justMade.current = null;
    leaveField();
    command([{ op: 'delete', id: row.list.items.length === 1 ? row.list.id : row.item.id, noteWord: note('@jinshu.note.listItemDelete') }]);
    if (beside) showField(root.id, beside.item.id, 'end');
  };
  const turnGroup = (turns: readonly MenuEntry[]): MenuEntry[] => (turns.length > 0 ? [{ type: 'group', label: jinshuText('@jinshu.editor.blockMenu.turnInto'), items: turns as MenuEntry[] }, { type: 'divider' }] as MenuEntry[] : []);
  /** What a selection of items has beside the bar's own buttons. */
  const pickedItemMenu = (): MenuEntry[] => {
    const run = pickedNow();
    if (!run?.list) return [];
    const can = canIndent(run);
    return [
      ...tickEntry(),
      ...turnGroup(itemTurnEntries(false)),
      { id: 'in', label: jinshuText('@jinshu.editor.blockMenu.indent'), disabled: !can.in, onClick: () => indentPicked(1) },
      { id: 'out', label: jinshuText('@jinshu.editor.blockMenu.outdent'), disabled: !can.out, onClick: () => indentPicked(-1) },
    ];
  };
  /** The actions on the list item the caret is in, when `block` is its list: what Tab and Shift+Tab do, for a finger too. */
  const itemEntries = (block: JinshuBlock): MenuEntry[] => {
    const field = openField();
    if (field?.kind !== 'item' || field.blockId !== block.id) return [];
    const { index, list: within, up } = field.row;
    return [
      {
        type: 'group',
        label: jinshuText('@jinshu.editor.blockMenu.item'),
        items: [
          ...tickEntry(),
          ...(index > 0 ? [{ id: 'item-in', label: jinshuText('@jinshu.editor.blockMenu.indent'), onClick: () => indentItem() }] : []),
          ...(up ? [{ id: 'item-out', label: jinshuText('@jinshu.editor.blockMenu.outdent'), onClick: () => outdentItem() }] : []),
          ...(index > 0 ? [{ id: 'item-up', label: jinshuText('@jinshu.editor.blockMenu.moveUp'), icon: 'arrow-up' as const, onClick: () => moveCurrent(-1) }] : []),
          ...(index < within.items.length - 1 ? [{ id: 'item-dn', label: jinshuText('@jinshu.editor.blockMenu.moveDown'), icon: 'arrow-down' as const, onClick: () => moveCurrent(1) }] : []),
          { id: 'item-dup', label: jinshuText('@jinshu.editor.pick.duplicate'), icon: 'copy' as const, onClick: duplicateCurrent },
          { id: 'item-pick', label: jinshuText('@jinshu.editor.blockMenu.pickItems'), icon: 'checklist' as const, onClick: () => pickBlocks(field.row.item.id) },
          { id: 'item-del', label: jinshuText('@jinshu.editor.blockMenu.deleteItem'), icon: 'delete', onClick: deleteItem },
        ],
      },
      { type: 'divider' },
    ];
  };

  /** What can be done with a block, at any depth. */
  const blockMenu = (block: JinshuBlock): MenuEntry[] => {
    // Read so that a menu already drawn follows a neighbor that comes or goes.
    const at = (live.value as EditorLiveState).docTick >= 0 ? placeNow(block.id) : null;
    const items = itemEntries(block);
    // With the caret in an item, the kinds are for it.
    const turns = items.length > 0 ? itemTurnEntries(false) : currentTurnInto(block) !== null ? turnIntoEntries(block, false) : [];
    const isSelected = selectedNonTextId.value === block.id;
    return [
      ...items,
      ...turnGroup(turns),
      ...(at && at.index > 0 ? [{ id: 'mv-up', label: jinshuText('@jinshu.editor.blockMenu.moveUp'), icon: 'arrow-up' as const, onClick: () => { moveBlock(block.id, -1); holdMoved(block.id); } }] : []),
      ...(at && at.index < at.siblings.length - 1 ? [{ id: 'mv-dn', label: jinshuText('@jinshu.editor.blockMenu.moveDown'), icon: 'arrow-down' as const, onClick: () => { moveBlock(block.id, 1); holdMoved(block.id); } }] : []),
      { id: 'dup', label: jinshuText('@jinshu.editor.blockMenu.duplicate'), icon: 'copy', onClick: () => duplicateBlock(block) },
      ...((isObjectBlock(block) || block.type === 'columns') && !isSelected
        ? [{ id: 'sel', label: jinshuText('@jinshu.editor.blockMenu.select'), icon: 'edit' as const, onClick: () => selectBlock(block.id) }]
        : []),
      { id: 'pick', label: jinshuText('@jinshu.editor.blockMenu.pick'), icon: 'checklist', onClick: () => pickBlocks(block.id) },
      ...(block.type === 'details'
        ? [{
            id: 'det-open',
            label: jinshuText('@jinshu.editor.blockMenu.detailsStart', { open: block.defaultOpen ? 'yes' : 'no' }),
            icon: 'chevron-down' as const,
            onClick: () => command([{ op: 'update', id: block.id, attributes: { defaultOpen: block.defaultOpen ? null : true }, noteWord: note('@jinshu.note.detailsStart') }]),
          }]
        : []),
      ...(props.onAskAgent
        ? [{ id: 'ask', label: jinshuText('@jinshu.editor.blockMenu.askAgent'), icon: 'message' as const, onClick: () => { focusTaken.current = true; props.onAskAgent?.([block.id]); } }]
        : []),
      ...(!isSelected ? [{ type: 'divider' as const }] : []),
      { id: 'del', label: jinshuText('@jinshu.editor.blockMenu.delete'), icon: 'delete', variant: 'destructive', onClick: () => deleteBlock(block.id) },
      ...aroundEntries(block),
    ];
  };

  const openCaption = (id: string) => {
    const block = placeNow(id)?.block;
    if (!block || readOnly) return;
    const field = captionField(block, docFormat);
    if (field === 'caption') enterField(id, 'caption', 'end');
    else if (field === 'alt') altOpen.set(id);
    else if (block.type === 'image' || block.type === 'audio' || block.type === 'file') textDialogFor.set(id);
  };

  const barMemo = useRef<ToolbarContext | null>(null);
  const bar = shallowMemoObject<ToolbarContext>(barMemo, {
    fieldId,
    testId: props['data-testid'],
    format: docFormat,
    hasMedia,
    isCoarse,
    customKinds,
    marks: caretMarks,
    link: linkPanel,
    math: mathOpen,
    linkText,
    linkAddress,
    ...stableCallbacks(caretMarks, {
      focusField,
      undo: () => stepHistory('undo'),
      redo: () => stepHistory('redo'),
      indent: (step: 1 | -1) => {
        if (openField()?.kind === 'item') return step > 0 ? indentItem() : outdentItem();
        codeCaret.current.indent?.(step);
        codeEditor.focus();
      },
      formatText: applyFormatButton,
      openLink,
      openMath,
      applyLink: insertLink,
      removeLink,
      linkPlaces: () => ({
        sections: outlineHeadings.slice(0, 6),
        allowedLxApps: (live.value as EditorLiveState).allowedLxApps,
        hasTarget: (id: string) => hasBlock(currentDoc(), id),
      }),
      selectedText: () => {
        const { start, end } = (mathOpen.value && mathRange.current) || caretRange();
        return draftText.value.slice(start, end);
      },
      insertInlineMath,
      insertMath: (latex: string, id: string) => {
        openForm.current = null;
        mathOpen.set(false);
        mathRange.current = null;
        insertBlock(mathBlock(latex, { id }));
      },
      typeForm,
      insertKind,
      turnIntoItems,
    }),
  });

  const edMemo = useRef<EditorContext | null>(null);
  const ed = shallowMemoObject<EditorContext>(edMemo, {
    scope,
    testScope: props['data-testid'],
    format: docFormat,
    isCoarse,
    isDesktop,
    codeEditor,
    codeFocus,
    codeCaret,
    renderCtx,
    coarseViewCtx,
    pressCtx,
    asksUploads: asksHere('failed-upload'),
    ...stableCallbacks(draftText, {
      openField: pressField,
      focusField,
      openText,
      renderMath,
      holdBlock,
      endEditing,
      stepOut,
      pressBlock,
      holdSave: (id: string, held: HeldField | null) => {
        if (held) heldSaves.current.set(id, held);
        else {
          const field = heldSaves.current.get(id);
          if (field) closeHeld(id, field);
        }
      },
      mergeDraft,
      closeHeld,
      heldField: (id: string) => heldSaves.current.get(id),
      wasOpen: (id: string) => toggles.current.get(id)?.isOpen(),
      onFieldBuilt,
      holdToggle: (id: string, toggle: { readonly isOpen: () => boolean; readonly set: (open: boolean) => void }) => void toggles.current.set(id, toggle),
      leaveBlock,
      emptyToText,
      noteTyping: () => {
        openEditorTyped.set(true);
        noteTyping();
      },
      command,
      beginStep: () => !!startStep(),
      endStep: () => void (typingRun.current = null),
      writeTyped,
      beforeTyping,
      composing: (key: string) => typingRun.current?.field === key && typingRun.current.composing,
      getRevision: () => (chan ? revisionNow() : undefined),
      blockNow: (id: string) => placeNow(id)?.block,
      selectBlock,
      renderSelectionBar,
      openCaption,
      closeCaption: (id: string) => {
        if (altOpen.value !== id) return;
        altOpen.set(null);
        refocusSelection();
      },
      selectionKeys: (block: JinshuBlock): EditorKeys => ({
        Enter: doKey(() => {
          if (block.type === 'columns') stepInto(block);
          else if (block.type === 'table') enterBlock(block, 'start');
          else openCaption(block.id);
        }),
        Escape: doKey(leaveSelection),
        ArrowUp: doKey(() => { leaveBlock(block.id, -1); }),
        ArrowDown: doKey(() => { leaveBlock(block.id, 1); }),
      }),
      historyCommands,
      fieldCommands,
      copyPicked,
      cutPicked,
      reachObject: (id: string, to: -1 | 1 | 'all') => {
        pickBlocks(id);
        stretchPick(to);
      },
      deleteSelected,
      selectionSpace: playOrPreview,
      pasteInText,
      pasteTooLong,
      pasteOnSelection: (block: JinshuBlock, event: PasteEvent) => {
        pasteBlocks(event, { after: block.id });
      },
      answerUpload: (id: string, answer: FailedUploadAnswer) => askLogic({ t: 'answer', kind: 'failed-upload', id, answer }),
      blockMenu,
      renderPickCover: (id: string, isPicked: boolean, of: 'item' | 'block' = 'block') => (
        <button aria-label={jinshuText('@jinshu.editor.pick.upTo', { of })} aria-pressed={isPicked} onClick={() => tapPick(id)} className={e.block.pickHit} />
      ),
    }),
  });

  const rowCtrlMemo = useRef<EditorRowController | null>(null);
  const rowCtrl = shallowMemoObject<EditorRowController>(rowCtrlMemo, stableCallbacks(activeId, {
    clearRevealingAndReveal: (blockId: string) => {
      revealing.set(null);
      revealBlock(blockId);
    },
    markOpenedAndReveal: (blockId: string) => {
      if (openedAt.value === blockId) return;
      openedAt.set(blockId);
      revealBlock(blockId);
    },
    setHovered: (blockId: string) => hoveredId.set(blockId),
    clearHovered: (blockId: string) => {
      if (hoveredId.value === blockId) hoveredId.set(null);
    },
    holdGutter: (blockId: string, isOpen: boolean) => {
      if (isOpen) openGutterId.set(blockId);
      else if (openGutterId.value === blockId) openGutterId.set(null);
    },
    renderActivity: (act: AgentActivity) => renderActivity(act, false),
    renderSuggestionCard,
    renderPickCover: ed.renderPickCover,
    renderStream: () => <StreamPreview stream={{ held: streamed, tick: streamTick }} ctx={streamCtx} renderActivity={act => renderActivity(act, false)} />,
  }));
  const dock = stableCallbacks(showFind, {
    toggleSource: () => (source.value ? leaveSource() : enterSource()),
    toggleFind: () => (showFind.value ? showFind.set(false) : openFind(false)),
  });
  /** The parts of the editor's state that lie in some block; `stateIn` gives each row its own. */
  const pickedMemo = useRef<{ readonly doc: JinshuDocument; readonly pick: PickEnds; readonly run: PickedRun | null } | null>(null);
  if (doc && picked.value && !readOnly && (pickedMemo.current?.doc !== doc || pickedMemo.current.pick !== picked.value)) pickedMemo.current = { doc, pick: picked.value, run: pickedRun(doc, picked.value) };
  const pickedShown = doc && picked.value && !readOnly && inBlockMode ? pickedMemo.current!.run : null;
  // The keys stay when the selected blocks go, as an undone copy does.
  const holdsKeys = !isCoarse && !readOnly && inBlockMode && (picked.value !== null || resting.value !== null);
  const keysTurn = String(keysEpoch.value);
  const blockState: BlockState = {
    activeId: readOnly ? null : activeId.value,
    activePart: activePart.value,
    selectedId: readOnly ? null : selectedNonTextId.value,
    altOpenId: altOpen.value,
    keysTurn,
    picked: pickedShown ?? undefined,
    uploads,
    hit: currentHit,
  };
  const hasUploads = uploads !== undefined && Object.keys(uploads).length > 0;
  const editor = (
    <view
      ref={root}
      tabIndex={-1}
      role="group"
      aria-label={nameOf(doc ? documentTitle(doc) : '') || jinshuText('@jinshu.editor.title.untitled')}
      data-testid={props.scrollable && !virtualized ? undefined : props['data-testid']}
      className={cx(virtualized ? e.scroll.base : e.root.base, e.root.focus, (!props.scrollable || virtualized) && given.className, ((isKeyboardBar && !isBarSqueezed) || isMobileDock) && e.root.keyboardPad, takesFiles && dropOver.value && e.root.dropOver)}
      pointerAxis="none"
      onPointer={(event: PointerInputEvent) => { if (event.phase === 'down') claimDock(dockKey); }}
      {...(takesFiles ? {
        onDropOver: (event: { over: boolean }) => dropOver.set(event.over),
        onDrop: (event: { files: readonly PastedFile[] }) => { dropOver.set(false); addFiles(event.files, afterFileHost(activeId.value ?? selectedNonTextId.value)); },
      } : {})}
    >
      {/* Top strip: absent at rest so switching from reading shifts nothing; pins find, agent changes and the review queue. */}
      {hasTopNotices && (
        <view className={cx(e.header.base, stickyToolbar && e.header.sticky)}>
          {/* Find & Replace bar */}
          {!readOnly && showFind.value && (
            <FindBar
              field={findField}
              query={findQuery}
              matchCase={matchCase.value}
              regex={findRegex.value}
              isInvalid={findPat !== null && !findPat.ok}
              count={found.length}
              at={currentHit ? found.indexOf(currentHit) : 0}
              isCapped={findCapped}
              replaced={replaced.value}
              onQueryChange={v => {
                restartFind(v, { matchCase: matchCase.value, regex: findRegex.value });
              }}
              onMatchCaseChange={setMatchCase}
              onRegexChange={setFindRegex}
              onStep={stepFind}
              onOpenChange={open => open ? showFind.set(true) : closeFind()}
              onEscape={leaveFind}
              start={
                <Tooltip content={jinshuText('@jinshu.editor.find.replaceRow')} placement="bottom">
                  <IconButton
                    label={jinshuText('@jinshu.editor.find.replaceRow')}
                    icon={showReplace.value ? 'chevron-down' : 'chevron-end'}
                    size="sm"
                    expanded={showReplace.value}
                    onClick={() => showReplace.set(!showReplace.value)}
                  />
                </Tooltip>
              }
            >
              {showReplace.value && (
                <view className={r.findBar.replaceRow}>
                  <input
                    aria-label={jinshuText('@jinshu.editor.find.replaceWith')}
                    bind={replaceQuery}
                    placeholder={jinshuText('@jinshu.editor.find.replaceWith')}
                    onPaste={event => pasteWords(event, replaceQuery.value, v => replaceQuery.set(v))}
                    keys={{ Enter: event => { event.preventDefault(); runReplaceOne(); }, Escape: event => { event.preventDefault(); leaveFind(); } }}
                    className={r.findBar.field}
                  />
                  <view className={r.findBar.group}>
                    <Button label={jinshuText('@jinshu.editor.find.replace')} size="sm" variant="ghost" disabled={found.length === 0} onClick={runReplaceOne} />
                    <Button label={jinshuText('@jinshu.editor.find.replaceAll')} size="sm" variant="tonal" disabled={found.length === 0} onClick={runReplaceAll} />
                  </view>
                </view>
              )}
            </FindBar>
          )}

          {topMarks.map(act => renderActivity(act, true))}

          {ask && (
            <view className={e.asks.base}>
              {(asks.length > 1 || (ask.isReview && suggestions.length > 1)) && (
                <AskHead count={asks.length} index={askAt} canAnswerAll={!!ask.isReview && suggestions.length > 1} {...askActions} />
              )}
              {ask.draw()}
            </view>
          )}
        </view>
      )}
      {unanchoredSugs.length > 0 && <view className={e.unanchored.base}>{unanchoredSugs.map((sug, at) => renderSuggestionCard(sug, undefined, aside?.smallIn(at)))}</view>}

      {/* Calm, Centered Publication Canvas */}
      {unavailable ? (
        <Unavailable error={chan?.error} isOffline={!chan?.error} onRetry={loadAgain} actions={props.recoveryActions} className={e.unavailable.base} />
      ) : doc === null ? (
        <view className={e.canvas.base}>
          <JinshuSkeleton />
        </view>
      ) : sourceState?.fetching ? (
        <text className={e.loading.base}>{jinshuText('@jinshu.editor.loading')}</text>
      ) : sourceState ? (
        <view className={e.source.base}>
          {sourceState.stopped && (
            <view role="status" className={e.source.notice}>
              <text className={e.source.noticeTitle}>
                {sourceState.stopped.reason === 'lossy'
                  ? jinshuText('@jinshu.editor.source.warnings', { count: sourceState.stopped.count })
                  : jinshuText(sourceState.stopped.reason === 'stale' ? '@jinshu.editor.source.stale' : '@jinshu.editor.source.refused')}
              </text>
              {sourceState.stopped.reason !== 'stale' && sourceState.stopped.words.length > 0 && <text className={e.source.noticeItem}>{sourceState.stopped.words.join(jinshuText('@jinshu.format.separator'))}</text>}
              <view className={e.source.actions}>
                {sourceState.stopped.reason === 'stale' && <Button label={jinshuText('@jinshu.editor.source.compare')} size="sm" variant="ghost" onClick={compareSource} />}
                {sourceState.stopped.reason === 'lossy'
                  ? <Button label={jinshuText('@jinshu.editor.source.keep')} size="sm" variant="ghost" onClick={() => source.set({ ...sourceState, stopped: undefined })} />
                  : <Button label={jinshuText('@jinshu.editor.source.discard')} size="sm" variant="ghost" onClick={closeSource} />}
                {sourceState.stopped.reason !== 'refused' && <Button label={jinshuText('@jinshu.editor.source.apply')} size="sm" variant="tonal" onClick={() => leaveSource(true)} />}
              </view>
            </view>
          )}
          <SourceField
            fieldCommands={fieldCommands}
            sections={sourceText}
            start={{ section: sourceStart.value, editor: sourceEditor, aim: sourceAim, idOf: id => sourceFieldId(scope, id) }}
            onCaret={caret => { sourceCaret.current = caret; }}
            onLand={landSource}
            editors={sourceEditors.current}
            onTyped={noteTypedSource}
            onPasted={event => {
              if (event && !pasteInText(event, null)) return false;
              sourceComposing.current = false;
              sourceRun.cancel();
              isSourcePasted.current = true;
              return () => { isSourcePasted.current = false; };
            }}
            onFocus={() => { isSourceFocused.current = true; }}
            onBlur={() => { isSourceFocused.current = false; writeSource(); }}
            onLeave={() => leaveSource()}
          />
        </view>
      ) : (
        (() => {
          const renderTitleAndMoved = () => (
            <>
              {docFormat !== 'markdown' && <view className={e.row.base}>
                {isDesktop && <view className={e.gutter.spacer} />}
                <view className={e.row.body}>
                {!readOnly && editingTitle.value ? (
                  <textarea
                    aria-label={jinshuText('@jinshu.editor.title')}
                    bind={titleDraft}
                    {...fieldCommands(() => titleDraft.value, startTitlePaste)}
                    autoFocus
                    rows={1}
                    placeholder={jinshuText('@jinshu.editor.title.untitled')}
                    onChange={typeTitle}
                    onPaste={event => { pasteInText(event, null, () => pasteFieldWords(event, () => titleDraft.value, typeTitle, true, startTitlePaste, pasteTooLong)); }}
                    onBlur={() => {
                      if (!editingTitle.value) return;
                      leaveField();
                    }}
                    keys={{
                      Enter: event => { event.preventDefault(); if (!doc.blocks[0] || !enterBlock(doc.blocks[0], 'start')) { leaveField(); titleButton.focus(); } },
                      ArrowDown: event => { if (event.edge === 'end' && doc.blocks[0] && enterBlock(doc.blocks[0], 'start')) event.preventDefault(); },
                      Escape: event => { event.preventDefault(); leaveField(); titleButton.focus(); },
                    }}
                    className={cx(e.title.input, r.docTitle.base, isTightTitle(titleDraft.value || jinshuText('@jinshu.editor.title.untitled')) && r.docTitle.tight)}
                  />
                ) : !readOnly ? (
                  <button
                    ref={titleButton}
                    aria-label={jinshuText('@jinshu.editor.title.edit')}
                    onClick={openTitle}
                    className={e.title.button}
                  >
                    <text role="heading" aria-level={1} className={cx(r.docTitle.base, isTightTitle(doc.title || jinshuText('@jinshu.editor.title.untitled')) && r.docTitle.tight, !doc.title && e.title.empty)}>
                      {lineOf(doc.title ?? '') || jinshuText('@jinshu.editor.title.untitled')}
                    </text>
                  </button>
                ) : (
                  doc.title && (
                    <text role="heading" aria-level={1} className={cx(r.docTitle.base, isTightTitle(doc.title) && r.docTitle.tight)}>
                      {lineOf(doc.title)}
                    </text>
                  )
                )}
                </view>
              </view>}
              {!readOnly && (
                <text role="status" className={e.moved.base}>
                  {mediaNotice.value.text ? mediaNotice.value.text + (mediaNotice.value.count % 2 ? '' : '\u200B') : ''}
                </text>
              )}
              {reorderBlocks && (
                <text role="status" className={e.moved.base}>
                  {movedTo.value.place > 0 ? jinshuText('@jinshu.editor.block.moved', { place: movedTo.value.place, count: doc.blocks.length }) + (movedTo.value.count % 2 ? '' : '\u200B') : ''}
                </text>
              )}
              {streamPlace.value === 'start' && <view className={cx(hasGutter && e.gutter.indent)}>{rowCtrl.renderStream()}</view>}
            </>
          );

          const renderTrailingSpace = () => (
            <>
              {streamPlace.value === 'end' && <view className={cx(hasGutter && e.gutter.indent)}>{rowCtrl.renderStream()}</view>}
              {!readOnly && trailingButton()}
            </>
          );
          const goOnWriting = () => {
            const last = doc.blocks[doc.blocks.length - 1];
            if (last && last.type === 'paragraph' && plainText(last.runs) === '') enterField(last.id, null, 'end');
            else openTail();
          };
          const isUnwritten = doc.blocks.length === 0 || (doc.blocks.length === 1 && doc.blocks[0].type === 'paragraph' && doc.blocks[0].runs.length === 0);
          opensEmpty.current ??= isUnwritten && floatsDock && !isCoarse;
          const trailingButton = () => (
            <button
              aria-label={jinshuText('@jinshu.editor.trailing')}
              onClick={goOnWriting}
              // A document with nothing in it opens ready to type in; on touch a tap says when the keyboard comes.
              onLayout={opensEmpty.current && isUnwritten ? () => {
                if (!opensEmpty.current) return;
                opensEmpty.current = false;
                if (activeId.value === null && !editingTitle.value) goOnWriting();
              } : undefined}
              className={cx(hasGutter && e.gutter.indent, e.trailing.base)}
            >
              <text className={e.trailing.hint}>{jinshuText('@jinshu.editor.trailing.hint')}</text>
            </button>
          );

          const renderBlockRow = (block: JinshuBlock, idx: number, keyed: boolean, isAway: boolean) => {
            const isActive = !readOnly && activeTopId === block.id;
            const rowEd = edWith(ed, isAway ? ALL_SMALL : plan.smallIn(idx + 1));
            const prevType = idx > 0 ? doc.blocks[idx - 1].type : null;
            const isRevealing = !virtualized && block.id === revealing.value;
            const shouldOpenAt = !virtualized && !isListed && block.id === props.openAt && openedAt.value !== block.id;
            const stream = streamPlace.value === `before:${block.id}` ? 'before' as const : streamPlace.value === `after:${block.id}` ? 'after' as const : undefined;
            const isFindMatch = matchingBlockIds.has(block.id);
            const isPicked = pickedShown !== null && pickedShown.parent === null && pickedShown.ids.has(block.id);
            // A list whose items are selected takes the taps item by item.
            const isPicking = isCoarse && pickedShown !== null && !(pickedShown.list && holdsBlock(block, pickedShown.list.id));
            const hit = currentHit?.blockId === block.id ? currentHit : undefined;
            // Keep editor-only props out of the common mobile scroll path.
            if (!isDesktop && !readOnly && !isActive && !stream && isTextLine(block) && !markByBlock.has(block.id) && !sugByBlock.has(block.id)) {
              return (
                <IdleTextRow
                  key={keyed ? block.id : undefined}
                  block={block}
                  spacing={blockTopSpacing(prevType, block.type)}
                  isRevealing={isRevealing}
                  shouldOpenAt={shouldOpenAt}
                  dimmed={focusMode && activeId.value !== null}
                  focusMode={focusMode}
                  isFindMatch={isFindMatch}
                  isPicked={isPicked}
                  isPicking={isPicking}
                  hit={hit}
                  isAgentChanged={changedIdSet.has(block.id)}
                  ed={rowEd}
                  ctrl={rowCtrl}
                />
              );
            }
            // One block's handles are drawn at a time, so what `+` adds to is never in doubt.
            const opened = openGutterId.value;
            const pointed = opened !== null && placeNow(opened) ? opened : hoveredId.value;
            const isPointed = pointed === block.id && (!pickedShown || isPicked);
            const showGutter = !readOnly && isDesktop && (isPointed || isActive);
            // Only the row the state lies in hears about it, so the others keep their props.
            const state = isActive || selectedTopId === block.id || hit || hasUploads || pickedShown?.parent ? stateIn(block, blockState) : AT_REST;
            return (
              <EditorBlockRow
                key={keyed ? block.id : undefined}
                {...state}
                block={block}
                idx={idx}
                prevType={prevType}
                showGutter={showGutter}
                quietGutter={showGutter && pointed !== null && pointed !== block.id}
                isFindMatch={isFindMatch}
                isPicked={isPicked}
                isPicking={isPicking}
                isRevealing={isRevealing}
                shouldOpenAt={shouldOpenAt}
                focusMode={focusMode}
                dimmed={focusMode && activeId.value !== null && !isActive}
                isAgentChanged={changedIdSet.has(block.id)}
                activity={markByBlock.get(block.id)}
                stream={stream}
                suggestionsAbove={sugAbove.get(block.id)}
                suggestions={sugBelow.get(block.id)}
                readOnly={readOnly}
                ed={rowEd}
                tools={showGutter ? bar : undefined}
                ctrl={rowCtrl}
              />
            );
          };

          if (virtualized && editorIdx) {
            if (!openedAnchorRef.current || openedAnchorRef.current.key !== props.openAt) {
              const row = props.openAt ? rowIndexOfBlock(props.openAt) : 0;
              openedAnchorRef.current = { key: props.openAt, anchor: row > 0 ? { index: row, align: 'start' } : openedAnchorRef.current?.anchor };
            }
            return (
              <List
                items={editorIdx.rows}
                getKey={row => row.id}
                renderItem={(row, at) => {
                  const form = near.formOf(at, row.id === activeTopId || row.id === selectedTopId ? 'small' : undefined);
                  if (form === 'box') return near.box(at);
                  if (row === EDITOR_HEAD) {
                    return (
                      <view reorderFixed className={e.canvas.listRow}>
                        <view className={e.canvas.listMeasure}>{renderTitleAndMoved()}</view>
                      </view>
                    );
                  }
                  if (row === EDITOR_TAIL) {
                    return (
                      <view reorderFixed className={e.canvas.listRow}>
                        <view className={e.canvas.listTail}>{renderTrailingSpace()}</view>
                      </view>
                    );
                  }
                  const blk = row as JinshuBlock;
                  const idx = editorIdx.indexOf.get(blk.id) ?? 0;
                  return (
                    <view className={e.canvas.listRow}>
                      <view className={e.canvas.listMeasure}>{renderBlockRow(blk, idx, false, form === 'small')}</view>
                    </view>
                  );
                }}
                ref={listRef}
                anchor={openedAnchorRef.current.anchor}
                onReorder={reorderBlocks ? ({ fromIndex, toIndex }) => {
                  const max = doc.blocks.length - 1;
                  if (max < 0) return;
                  reorderBlocks({
                    fromIndex: Math.max(0, Math.min(max, fromIndex - 1)),
                    toIndex: Math.max(0, Math.min(max, toIndex - 1)),
                  });
                } : undefined}
                onVisibleChange={event => {
                  near.onVisibleChange(event);
                  (props.nav ? props.nav.onVisibleChange : onBlocksShown)(event);
                }}
                data-testid={props['data-testid'] && `${props['data-testid']}-blocks`}
                className={e.scroll.list}
              />
            );
          }

          return (
            <view className={e.canvas.base}>
              {renderTitleAndMoved()}
              {/* The blocks alone, so a child's place is the block's index. */}
              {isListed ? (
                <>
                  <view key={`rows-${props.openAt ?? ''}`} aria-hidden onLayout={onRowsBuilt} />
                  <Rows
                    isLong
                    aim={aim}
                    items={doc.blocks}
                    sizes={rowsFrom(plan, 1)}
                    load={load}
                    keyOf={block => block.id}
                    isKept={block => block.id === activeTopId || block.id === selectedTopId}
                    renderRow={(block, idx, isAway) => renderBlockRow(block, idx, false, isAway)}
                    onReorder={reorderBlocks}
                    testId={props['data-testid'] && `${props['data-testid']}-blocks`}
                    className={e.blocks.rows}
                  />
                </>
              ) : (
                <view onReorder={reorderBlocks} className={e.blocks.base} data-testid={props['data-testid'] && `${props['data-testid']}-blocks`}>
                  {doc.blocks.map((block, idx) => renderBlockRow(block, idx, true, false))}
                </view>
              )}
              {renderTrailingSpace()}
              {/* Room under the last line, so it too reaches the middle. */}
              {props.typewriterMode && !readOnly && <view aria-hidden style={{ height: Math.round(typewriterSpan() / 2) }} />}
            </view>
          );
        })()
      )}

      {/* Bottom dock: floating formatting & insert pill on the start side, quiet status & utilities on the end; rides above the keyboard on phones. */}
      {/* One tree in both modes, so the pill's buttons (and a hint or panel anchored on one) outlive the switch. */}
      {!readOnly && !unavailable && (
        <view
          className={isBarSqueezed ? e.footer.squeezed : isKeyboardBar ? e.footer.keyboard : isMobileDock ? e.footer.mobileDock : cx(e.footer.base, stickyToolbar && floatsDock && e.footer.sticky)}
          style={isKeyboardBar ? { bottom: -dockBleed, paddingBottom: dockBleed + 4 } : undefined}
        >
          <view className={isKeyboardBar ? e.footerInner.keyboard : cx(e.footerInner.base, isWide && e.footerInner.wide)}>
            {holdsKeys && (
              <view className={e.pickBar.keys}>
                <BlockKeys
                  key={`keys-${keysTurn}`}
                  field={pickKeysField}
                  label={pickedShown ? jinshuText('@jinshu.editor.pick.count', { count: pickedShown.blocks.length, of: pickedShown.list ? 'items' : 'blocks' }) : jinshuText('@jinshu.editor.pick.gap')}
                  keys={pickKeys}
                  history={historyCommands()}
                  canCopy={pickedShown !== null}
                  onCopy={copyPicked}
                  onCut={cutPicked}
                  onRemove={deletePicked}
                  onReach={stretchPick}
                  onPaste={pasteAtPick}
                  onBlur={() => { if (resting.value) resting.set(null); }}
                />
              </view>
            )}
            {pickedShown && (
              <PickBar
                data-testid={props['data-testid'] && `${props['data-testid']}-pick-bar`}
                count={pickedShown.blocks.length}
                isNarrow={!isWide}
                onAll={pickedShown.blocks.length < pickedShown.siblings.length || pickedShown.around !== null ? () => stretchPick('all') : undefined}
                itemMenu={pickedShown.list && pickedItemMenu}
                canMoveUp={pickedShown.from > 0}
                canMoveDown={pickedShown.to < pickedShown.siblings.length - 1}
                canAskAgent={props.onAskAgent !== undefined}
                copyFailed={copyFailed.value}
                onMove={movePicked}
                onDuplicate={duplicatePicked}
                onCut={() => void cutPicked()}
                onCopy={() => void copyPicked()}
                onAskAgent={() => props.onAskAgent?.(pickedShown.blocks.map(block => block.id))}
                onDelete={deletePicked}
                onDone={dropPick}
                onMenuClose={focusDocument}
              />
            )}
            {/* On touch the selected block's bar takes the dock, never under tall media or the keyboard; with little room, so do several blocks'. */}
            {pickedShown && !isWide ? null : dockedSelection ? renderSelectionBar(dockedSelection!, 'dock') : (floatsDock || isKeyboardBar) && (
              <ToolbarPill
                tools={bar}
                ed={ed}
                isKeyboardBar={isKeyboardBar}
                givesWay={pickedShown !== null}
                showFormats={!(isKeyboardBar && isEditingCode) && (isWide || isEditingText)}
                isBlocks={inBlockMode}
                taken={marksTaken}
                turnIntoKind={turnIntoValue ?? 'paragraph'}
                canTurnInto={canTurnInto}
                hasUndo={hasUndo}
                canUndo={canUndo}
                indents={indents}
                canRedo={canRedo}
                block={isDesktop || !inBlockMode ? null : activeBlock}
              />
            )}
            {dockedSelection || (pickedShown && !isWide) ? null : isKeyboardBar ? (
              <Button label={jinshuText('@jinshu.editor.done')} size="sm" variant="tonal" onClick={endEditing} data-testid={props['data-testid'] && `${props['data-testid']}-done`} />
            ) : (floatsDock || props.toolbarActions || wordCount || chan || (saveAction && saveControl)) && (
              <view className={e.toolbarEnd.base}>
                {props.toolbarActions}
                {/* Only the editor holding the dock offers the utilities; the others keep their status, so a page shows one toolbar. */}
                {floatsDock && doc && (tools.has('markdown') || sourceState) && (
                  <Tooltip content={jinshuText(sourceState ? '@jinshu.editor.source.leave' : '@jinshu.editor.source.enter')} placement="top"><IconButton
                    label={jinshuText(sourceState ? '@jinshu.editor.source.leave' : '@jinshu.editor.source.enter')}
                    icon={'code'}
                    size="sm"
                    variant={sourceState ? 'tonal' : 'ghost'}
                    disabled={!sourceState && !canSource}
                    disabledMessage={profileProblems.length > 0 ? jinshuText('@jinshu.editor.source.unavailable', { reason: formatLineWith(profileProblems, jinshuText) }) : undefined}
                    loading={sourceState?.applying === 'leave'}
                    onClick={dock.toggleSource}
                    data-testid={props['data-testid'] && `${props['data-testid']}-source`}
                  /></Tooltip>
                )}
                {floatsDock && tools.has('find') && (
                  <Tooltip content={withKeys(jinshuText('@jinshu.editor.find.toggle'), 'Mod+F')} placement="top"><IconButton ref={findButton} label={jinshuText('@jinshu.editor.find.toggle')} icon="search" size="sm" variant={showFind.value ? 'tonal' : 'ghost'} onClick={dock.toggleFind} /></Tooltip>
                )}
                {chan && (
                  <>
                    {floatsDock && tools.has('history') && <Popover
                      title={jinshuText('@jinshu.editor.history.titleCount', { count: history.length })}
                      placement="top"
                      alignment="end"
                      content={
                        <HistoryPanel
                          entries={history}
                          refused={unmoved.value?.action === 'undo-batch' ? unmoved.value : null}
                          placeOf={around.placeOfEntry}
                          onShow={around.revealBlock}
                          onUndo={around.undoBatch}
                        />
                      }
                    >
                      <Tooltip content={jinshuText('@jinshu.editor.history')} placement="top"><IconButton label={jinshuText('@jinshu.editor.history')} icon="clock" size="sm" /></Tooltip>
                    </Popover>}
                    {wordCount}
                    {isAppAsking && (isWide ? <text role="status" className={e.saved.label}>{jinshuText('@jinshu.editor.waits')}</text> : <view role="status" aria-label={jinshuText('@jinshu.editor.waits')}><Icon name="message" size="sm" label={jinshuText('@jinshu.editor.waits')} className={e.saved.waits} /></view>)}
                    {saveControl}
                    {savedAloud}
                  </>
                )}
                {!chan && wordCount}
                {!chan && saveAction && saveControl}
                {!chan && saveAction && savedAloud}
              </view>
            )}
          </view>
        </view>
      )}

      {previewImage && previewSrc !== null && (
        <Lightbox
          open
          onOpenChange={open => {
            if (!open) previewId.set(null);
          }}
          label={jinshuText('@jinshu.editor.selection.preview')}
          items={[{ src: previewSrc, alt: nameOf(previewImage.alt ?? '') }]}
        />
      )}

      {selectedBlock && textDialogFor.value === selectedBlock.id && (selectedBlock.type === 'image' || selectedBlock.type === 'audio' || selectedBlock.type === 'file') && (
        <MediaTextDialog
          block={selectedBlock}
          ed={ed}
          onClose={() => {
            textDialogFor.set(null);
            refocusSelection();
          }}
        />
      )}

      {tableOpen.value !== null && !readOnly && (
        <TableSizeDialog
          onCancel={() => { tableOpen.set(null); focusField(); }}
          onInsert={size => {
            const after = tableOpen.value?.after;
            tableOpen.set(null);
            insertKind('table', after, size);
          }}
        />
      )}

      {/* Leave guard confirmation dialog */}
      <LeaveDialog
        open={guard.leaving !== null}
        kept={isKept}
        hasTextOutside={!isKept && lost.value.length > 0}
        saving={leaving.value !== null}
        onStay={around.stay}
        onSave={canSave && !conflict ? around.saveAndLeave : undefined}
        onLeave={around.leave}
      />

      {comparing.value !== 'closed' && (
        <CompareDialog
          open
          onLinkClick={props.onLinkClick}
          resolveSrc={props.resolveSrc}
          compact={env.sizeClass === 'compact'}
          words={comparedWith.value === 'stored' ? undefined : {
            title: jinshuText('@jinshu.editor.source.compare.title'),
            description: jinshuText('@jinshu.editor.source.compare.description'),
            before: jinshuText('@jinshu.editor.source.compare.now'),
            after: jinshuText('@jinshu.editor.source.compare.mine'),
            unreadable: jinshuText('@jinshu.editor.source.compare.unreadable'),
          }}
          diff={comparing.value === 'ready' ? comparison.current : undefined}
          onOpenChange={open => {
            if (!open) comparing.set('closed');
          }}
          actions={comparedWith.value === 'stored' ? conflictAnswers : (
            <>
              <Button label={jinshuText('@jinshu.editor.source.discard')} size="sm" variant="ghost" onClick={() => { comparing.set('closed'); closeSource(); }} />
              <Button label={jinshuText('@jinshu.editor.source.apply')} size="sm" variant="tonal" onClick={() => { comparing.set('closed'); leaveSource(true); }} />
            </>
          )}
        />
      )}
    </view>
  );
  if (!props.scrollable || virtualized) return editor;
  return (
    <scroll data-testid={props['data-testid']} className={cx(e.scroll.base, given.className)} onVisibleChange={props.nav ? props.nav.onVisibleChange : onBlocksShown}>
      {editor}
    </scroll>
  );
}

interface EditorRowController {
  clearRevealingAndReveal(blockId: string): void;
  markOpenedAndReveal(blockId: string): void;
  setHovered(blockId: string): void;
  clearHovered(blockId: string): void;
  /** Keeps a block's handles drawn while what they opened is open. */
  holdGutter(blockId: string, isOpen: boolean): void;
  renderActivity(act: AgentActivity): JSX.Element;
  renderSuggestionCard(sug: Suggestion, block: JinshuBlock | undefined, small: SmallParts | undefined): JSX.Element;
  /** Laid over a block while several are being selected on touch. */
  renderPickCover(id: string, isPicked: boolean): JSX.Element;
  /** What an agent is writing here. */
  renderStream(): JSX.Element;
}

const AT_REST: BlockState = { activeId: null, activePart: null, selectedId: null, altOpenId: null, keysTurn: '', picked: undefined, uploads: undefined, hit: undefined };

interface EditorBlockRowProps extends BlockState {
  readonly block: JinshuBlock;
  readonly idx: number;
  readonly prevType: JinshuBlock['type'] | null;
  readonly showGutter: boolean;
  /** Not drawn: the pointer is on another block. */
  readonly quietGutter: boolean;
  readonly isFindMatch: boolean;
  readonly isPicked: boolean;
  /** On touch, a tap selects up to here. */
  readonly isPicking: boolean;
  readonly isRevealing: boolean;
  readonly shouldOpenAt: boolean;
  readonly focusMode: boolean;
  readonly dimmed: boolean;
  readonly isAgentChanged: boolean;
  readonly activity: AgentActivity | undefined;
  /** On which side an agent is writing. */
  readonly stream: 'before' | 'after' | undefined;
  readonly suggestionsAbove: readonly Suggestion[] | undefined;
  readonly suggestions: readonly Suggestion[] | undefined;
  readonly readOnly: boolean;
  readonly ed: EditorContext;
  /** While its gutter shows. */
  readonly tools: ToolbarContext | undefined;
  readonly ctrl: EditorRowController;
}

type RowLayoutProps = Pick<EditorBlockRowProps, 'block' | 'isRevealing' | 'shouldOpenAt' | 'ctrl'>;

function rowLayoutHandler({ block, isRevealing, shouldOpenAt, ctrl }: RowLayoutProps) {
  if (isRevealing) return () => ctrl.clearRevealingAndReveal(block.id);
  if (shouldOpenAt) return () => ctrl.markOpenedAndReveal(block.id);
  return undefined;
}

type IdleTextRowProps = RowLayoutProps & Pick<EditorBlockRowProps, 'dimmed' | 'focusMode' | 'isFindMatch' | 'isPicked' | 'isPicking' | 'hit' | 'isAgentChanged' | 'ed'> & { readonly block: TextLineBlock; readonly spacing: ReturnType<typeof blockTopSpacing> };

function IdleTextRow(props: IdleTextRowProps) {
  const { block, spacing, dimmed, focusMode, isFindMatch, isPicked, isPicking, hit, isAgentChanged, ed, ctrl } = props;
  return (
    <view
      id={`jinshu-${ed.scope}-r-${block.id}`}
      onLayout={rowLayoutHandler(props)}
      style={dimmed ? FOCUS_DIM_STYLE : undefined}
      className={cx(spacing, e.textBlock.base, focusMode && e.block.focusable, isFindMatch && (hit ? e.block.findCurrent : e.block.findMatch), isPicked && e.block.picked)}
    >
      {isAgentChanged && <view aria-hidden className={e.block.agentChanged} />}
      {drawIdleText({ block, hit, ed })}
      {isPicking && ctrl.renderPickCover(block.id, isPicked)}
    </view>
  );
}

function EditorBlockRow(props: EditorBlockRowProps) {
  const {
    block, idx, prevType, showGutter, quietGutter, isFindMatch, isPicked, isPicking, isRevealing: _revealing, shouldOpenAt: _opens, focusMode, dimmed, isAgentChanged,
    activity, stream, suggestionsAbove, suggestions, readOnly, ed, tools, ctrl, ...state
  } = props;
  const { isDesktop, scope } = ed;
  const spacing = blockTopSpacing(prevType, block.type);
  const onRowLayout = rowLayoutHandler(props);
  const hasOuterExtras = activity !== undefined || stream !== undefined || suggestionsAbove !== undefined || suggestions !== undefined;
  const look = cx(focusMode && e.block.focusable, isFindMatch && (state.hit ? e.block.findCurrent : e.block.findMatch));
  const cover = isPicking && ctrl.renderPickCover(block.id, isPicked);
  const cards = (sugs: readonly Suggestion[] | undefined, isAbove: boolean) => sugs && (
    <view id={suggestionsId(scope, block.id, isAbove)} className={cx(isDesktop && e.gutter.indent, e.suggestions.base)}>
      {sugs.map(sug => ctrl.renderSuggestionCard(sug, block, ed.renderCtx.small))}
    </view>
  );

  // Few nodes for a desktop row at rest: most rows on screen are one.
  if (isDesktop && !showGutter && !hasOuterExtras && !readOnly && state.activeId === null && isTextLine(block)) {
    return (
      <view
        id={`jinshu-${scope}-r-${block.id}`}
        onLayout={onRowLayout}
        onPointerEnter={() => ctrl.setHovered(block.id)}
        onPointerLeave={() => ctrl.clearHovered(block.id)}
        style={dimmed ? FOCUS_DIM_STYLE : undefined}
        className={cx(spacing, e.row.base, look)}
      >
        <view className={e.gutter.base} />
        <view className={cx(e.block.body, e.textBlock.base, isPicked && e.block.picked)}>
          {isAgentChanged && <view aria-hidden className={e.block.agentChanged} />}
          {drawIdleText({ block, hit: state.hit, ed })}
        </view>
      </view>
    );
  }

  const bodyContent = (
    <>
      {isAgentChanged && <view aria-hidden className={e.block.agentChanged} />}
      {readOnly ? <BlockBody block={block} ctx={ed.renderCtx} /> : <EditableBlock block={block} ed={ed} {...state} />}
    </>
  );

  // One shape whatever comes around the block: another one would build the field being typed in anew.
  return (
    <view
      id={`jinshu-${scope}-r-${block.id}`}
      onLayout={onRowLayout}
      onPointerEnter={isDesktop ? () => ctrl.setHovered(block.id) : undefined}
      onPointerLeave={isDesktop ? () => ctrl.clearHovered(block.id) : undefined}
      style={dimmed ? FOCUS_DIM_STYLE : undefined}
      className={cx(spacing, e.block.base, look)}
    >
      {activity !== undefined && <view className={cx(isDesktop && e.gutter.indent)}>{ctrl.renderActivity(activity)}</view>}
      {cards(suggestionsAbove, true)}
      {stream === 'before' && <view className={cx(isDesktop && e.gutter.indent)}>{ctrl.renderStream()}</view>}
      <view className={e.row.base}>
        {/* Handles float in the gutter, so showing them moves nothing. */}
        {isDesktop && (
          <view className={e.gutter.base}>
            {showGutter && (
              <view className={cx(e.gutter.handles, quietGutter && e.gutter.quiet)}>
                <view reorderHandle aria-label={jinshuText('@jinshu.editor.block.move', { number: idx + 1 })} className={e.grip.gutter}>
                  <Icon name="grip" size="sm" />
                </view>
                {/* What is done to selected blocks is in their bar. */}
                {!isPicked && tools && <InsertButton tools={tools} after={block.id} onOpenChange={open => ctrl.holdGutter(block.id, open)} />}
                {!isPicked && <BlockMenu block={block} ed={ed} onOpenChange={open => ctrl.holdGutter(block.id, open)} />}
              </view>
            )}
          </view>
        )}

        {/* The body keeps the reader's geometry, at rest and while edited. */}
        <view className={cx(e.block.body, isPicked && e.block.picked)}>{bodyContent}{cover}</view>
      </view>

      {cards(suggestions, false)}
      {stream === 'after' && <view className={cx(isDesktop && e.gutter.indent)}>{ctrl.renderStream()}</view>}
    </view>
  );
}
