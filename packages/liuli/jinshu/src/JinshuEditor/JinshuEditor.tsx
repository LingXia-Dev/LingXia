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
  keyCaps,
  useKeyCommand,
  useList,
  useLocal,
  useRef,
  useEnv,
  useTimer,
  type Child,
  type ClickEvent,
  type JSX,
  type KeyCommandName,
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
import { MissingFile, missingFileOf } from '../internal/MissingFile';
import { runAction } from '@liulidesign/core/internal/action';
import { Dialog } from '@liulidesign/core/Dialog';
import { Lightbox } from '@liulidesign/core/Lightbox';
import { Menu, type MenuEntry } from '@liulidesign/core/Menu';
import { Tooltip } from '@liulidesign/core/Tooltip';
import { ToggleButton } from '@liulidesign/core/ToggleButton';
import { Icon, type IconDefinition } from '@liulidesign/core/Icon';
import { IconButton, type IconButtonProps } from '@liulidesign/core/IconButton';
import { Popover } from '@liulidesign/core/Popover';
import { Progress } from '@liulidesign/core/Progress';
import { SegmentedControl } from '@liulidesign/core/SegmentedControl';
import {
  callout,
  codeBlock,
  columns,
  details,
  divider,
  extractOutline,
  findBlockById,
  heading,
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
import { normalizeInlines } from '../schema/validate';
import { applyOps, checkMarkdownProfile, documentToMarkdown, formatAllows, htmlToBlocks, inlinePlainProjection, markdownToBlocks, markdownToDocument } from '../schema/index';
import type {
  AnyJinshuOp,
  BlockInput,
  CalloutTone,
  ColumnsBlock,
  ConflictItem,
  FilePolicy,
  HeadingLevel,
  HistoryEntry,
  Inline,
  InlineRun,
  Position,
  JinshuBlock,
  JinshuDocument,
  JinshuFormat,
  MediaPolicy,
  NoteWord,
  OpBatch,
  Origin,
  Suggestion,
  TextTarget,
} from '../schema/types';
import type { AgentActivity, AgentBatch, ChannelClientMessage, ChannelServerMessage, JinshuMissingReason } from '../source/types';
import { receivedDocument } from '../source/delta';
import { BlockBody, JinshuSkeleton, blockTopSpacing, mediaBlockName, renderBlock, type BlockRenderContext, type CustomBlockRenderer } from '../internal/Blocks';
import { renderEditorRuns, renderInlineRuns, shownToInlineOffset, type InlineAtomRenderer } from '../internal/InlineRuns';
import { useJinshuChannelContext, type JinshuChannelAction } from '../channel';
import { MathFormulaView } from '../internal/MathView';
import { blockElementId, scrollToInPage, setNavJump, setNavReader, type JinshuNavHandle } from '../nav';
import { jinshuViewRecipe as r } from '../JinshuView/JinshuView.recipe';
import { formatLineWith, formatWordsWith } from '../i18n/formatWords';
import { jinshuText } from '../i18n/text';
import {
  CalloutBlockEditor,
  CodeBlockEditor,
  ColumnsBlockEditor,
  DetailsBlockEditor,
  ListBlockEditor,
  MediaCaptionSlot,
  MediaTextDialog,
  SelectionPath,
  QuoteBlockEditor,
  TableBlockEditor,
  columnCountOps,
  columnWidthOps,
  inPlaceField,
  joinOffset,
  wideColumnIndex,
  lastListItem,
  leavesField,
  type BlockEditorCallbacks,
  type InlineFieldHandle,
} from './BlockEditors';
import { jinshuEditorRecipe as e } from './JinshuEditor.recipe';
import { cjkSpaceInserts, findMatches, findPattern, replacementFor, spaceCjkShorthand, type FindPattern } from './textTools';
import { stableCallbacks } from '../internal/stable';
import { shallowMemoObject, topLevelBlockId } from '../internal/topOwners';
import {
  linkAt,
  markSpanAt,
  readLineStart,
  urlEndingAt,
  SHORTHAND_MARKS,
  splitAt,
  toggleMarkAt,
  changedSpan,
  sourceMarks,
  type TextRange,
  atomsIn,
  inlinesToShorthand,
  shorthandToInlines,
} from './inlineMarkdown';

export type { JinshuChannelAction } from '../channel';
export type { CustomBlockRenderer, InlineAtomRenderer } from '../renderers';
export type { JinshuNavHandle } from '../nav';

/** Where the editor's bars sit while the document scrolls. */
export type JinshuEditorToolbar = 'sticky' | 'static';

export type JinshuEditorSaveStatus = 'saved' | 'dirty' | 'saving' | 'conflict' | 'failed';
export type JinshuEditorFileAction = 'open' | 'download';
/** `find`: find and replace (also Mod+F); `history`: the change list with per-change undo; `source`: edit the file as text; `word-count`: desktop only. */
export type JinshuEditorTool = 'find' | 'history' | 'source' | 'word-count';

export interface JinshuEditorProps {
  /** The page's `syncDoc` action, which Logic answers with `source.serve`: edits, history, saving, the review queue and agent changes all go through the source. */
  readonly channel?: JinshuChannelAction;
  /** Which document `channel` serves. */
  readonly docKey?: string;
  /** The document, held by the page, when there is no `channel`; each edit comes back through `onOps`. */
  readonly doc?: JinshuDocument;
  /** The ops of each edit to `doc`, for the page to apply with `applyOps`. */
  readonly onOps?: (ops: readonly AnyJinshuOp[]) => void;
  /**
   * Locks editing in place: same layout, scroll and selection, editing chrome hidden; for a toggle or a
   * permission that arrives late. A page that only reads uses `JinshuView`. @default false
   */
  readonly readOnly?: boolean;
  /** The utilities in the bottom bar. Review, agent marks and save state always show when they occur. @default ['find', 'history'], with 'source' for a Markdown document */
  readonly tools?: readonly JinshuEditorTool[];
  /** `sticky` pins the bottom formatting bar and any open top search or review bar while scrolling; `static` lets them scroll with the document. @default 'sticky' */
  readonly toolbar?: JinshuEditorToolbar;
  /** Typewriter scrolling: while a text block is edited, the caret's line stays at the middle of the scroll. @default false */
  readonly typewriterMode?: boolean;
  /** Focus mode: while a block is edited, every other block is dimmed. @default false */
  readonly focusMode?: boolean;
  /** Extra quiet action(s) beside the status controls at the end of the bottom bar. */
  readonly toolbarActions?: Child;
  /** The app's action(s) where the stored file is missing or unreachable, e.g. opening it again: in the notice, or in place of a document that could not load. Save as joins the notice's while changes are unsaved. */
  readonly fileActions?: Child;
  /** Hands blocks to the app's agent as context; offered in each block's menu when set. */
  readonly onAskAgent?: (blockIds: readonly string[]) => void;
  /** Confirm before leaving (`useConfirmLeave`) while the draft has unsaved changes. @default true */
  readonly confirmLeave?: boolean;
  /** Where saving stands; on a live `channel` the source sends it. The toolbar shows it, with Save or Retry; anything but `saved` keeps the leave guard up. */
  readonly saveStatus?: JinshuEditorSaveStatus;
  /** Saves a page-held `doc`: the toolbar's Save and the leave dialog's Save and leave call it. Return a promise to leave only once it resolves; a rejection stays. Without it (and without a `channel`) no Save is offered. */
  readonly saveAction?: () => void | Promise<unknown>;
  /** From `useJinshuNav()`, shared with an `Outline` that lists its headings. Without `scrollable`, give `nav.onVisibleChange` to the `<scroll>` holding the editor; either way an agent change's View hides while the change is on screen. */
  readonly nav?: JinshuNavHandle;
  /**
   * Scrolls itself: give it a bounded height (`grow basis-0 min-h-0` in a column) in place of a `<scroll>`
   * around it. It hears its own scroll, so `nav` needs no `onVisibleChange` given anywhere. @default false
   */
  readonly scrollable?: boolean;
  /** A top-level block to open at, once: where an agent's change landed (a tool result's `page`). */
  readonly openAt?: string;
  /** The document's file format; on a live `channel` the source's. In `markdown` the editor offers only what Markdown holds. */
  readonly format?: JinshuFormat;
  /** As on JinshuView. */
  readonly filePolicy?: FilePolicy;
  /** As on JinshuView. */
  readonly mediaPolicy?: MediaPolicy;
  /** As on JinshuView. */
  readonly resolveSrc?: (src: string) => string;
  /** Renderers for the app's own block types, keyed by `x-scope-name`; they edit through their attributes. */
  readonly customBlocks?: Readonly<Record<string, CustomBlockRenderer>>;
  /** Renderers for the app's own inline atoms, keyed by `x-scope-name`. */
  readonly customInlines?: Readonly<Record<string, InlineAtomRenderer>>;
  /** As on JinshuView. */
  readonly onLinkClick?: (href: string, details: { readonly blockId: string }) => void;
  /** As on JinshuView. */
  readonly onFileClick?: (src: string, details: { readonly blockId: string; readonly action: JinshuEditorFileAction }) => void;
  readonly className?: string;
  readonly 'data-testid'?: string;
}

interface EditorLiveState {
  /** Bumped when the held document changes; the document itself is held outside the cell. */
  readonly docTick: number;
  readonly revision: number;
  readonly suggestions: readonly Suggestion[];
  readonly conflicts: readonly ConflictItem[];
  readonly history: readonly HistoryEntry[];
  readonly canUndo: boolean;
  readonly canRedo: boolean;
  readonly filePolicy?: FilePolicy;
  readonly hasMedia?: boolean;
  readonly takesFiles?: boolean;
  readonly format?: JinshuFormat;
  readonly autoSave?: boolean;
  readonly readOnly?: boolean;
  readonly canSaveAs?: boolean;
  readonly label?: string;
  /** Where saving stands, as the source sends it. */
  readonly saveState?: {
    readonly saveStatus: JinshuEditorSaveStatus;
    readonly saveError?: string;
    readonly missing?: boolean;
    readonly missingReason?: JinshuMissingReason;
    readonly checkFailed?: boolean;
  };
  /** Uploads by block id, as the source reports them, until they land or are given up. */
  readonly uploads?: Readonly<Record<string, UploadShown>>;
  readonly saveRequest?: { readonly origin: Origin; readonly summary?: string } | null;
  readonly activities?: readonly AgentActivity[];
  /** Agent batches the person has not dismissed or undone yet. */
  readonly agentBatches?: readonly AgentBatch[];
  readonly streamPreview?: {
    readonly streamId: string;
    readonly origin: Origin;
    readonly blocks: readonly JinshuBlock[];
    readonly status: 'streaming' | 'done' | 'canceled';
  } | null;
}

/** An upload as a block shows it: how far it got, a replacement's new file, or that it failed. */
interface UploadShown {
  readonly ratio: number;
  readonly previewSrc?: string;
  readonly failed?: boolean;
}

interface SlashItem {
  readonly id: string;
  readonly keywords: string;
  readonly badge: string;
  /** Inserted through the app's `media.pick`; offered only when the source has one. */
  readonly media?: MediaKind;
}

type MediaKind = 'image' | 'video' | 'audio' | 'file';

const SLASH_ITEMS: readonly SlashItem[] = [
  { id: 'paragraph', keywords: 'p paragraph text 段落 正文 zw', badge: 'T' },
  { id: 'h1', keywords: 'h1 heading title 标题 一级 bt', badge: 'H1' },
  { id: 'h2', keywords: 'h2 heading 标题 二级 bt', badge: 'H2' },
  { id: 'h3', keywords: 'h3 heading 标题 三级 bt', badge: 'H3' },
  { id: 'bullet', keywords: 'ul bullet list 列表 无序 lb', badge: '•' },
  { id: 'ordered', keywords: 'ol ordered list 列表 有序 lb', badge: '1.' },
  { id: 'task', keywords: 'todo task check 任务 待办 rw', badge: '☑' },
  { id: 'quote', keywords: 'quote blockquote 引用 yy', badge: '“' },
  { id: 'callout', keywords: 'callout tip info 提示 高亮 ts', badge: '!' },
  { id: 'details', keywords: 'details fold toggle 折叠 zd', badge: '▸' },
  { id: 'image', keywords: 'image img picture photo 图片 照片 tp', badge: '▣', media: 'image' },
  { id: 'video', keywords: 'video movie 视频 sp', badge: '▶', media: 'video' },
  { id: 'audio', keywords: 'audio sound voice 音频 语音 yp', badge: '♪', media: 'audio' },
  { id: 'file', keywords: 'file attachment pdf 附件 文件 fj', badge: '⎘', media: 'file' },
  { id: 'table', keywords: 'table grid 表格 bg', badge: '⊞' },
  { id: 'code', keywords: 'code ts js 代码 dm', badge: '</>' },
  { id: 'math', keywords: 'math latex formula 公式 gs', badge: '∑' },
  { id: 'columns', keywords: 'columns grid 双栏 分栏 fl', badge: '▥' },
  { id: 'divider', keywords: 'hr divider line 分割线 fgx', badge: '—' },
];

// The block the person last worked in, per editor: a toolbar insert lands there, not at the end.
const lastWorked = new WeakMap<object, string>();
// The open field's text as its last input left it: a bound field holds the new text by the time its input arrives.
const lastInput = new WeakMap<object, { readonly id: string; readonly text: string }>();
// Where the caret or selection is in the open text field, by its draft cell; read when a format applies, so moving it renders nothing.
const selections = new WeakMap<object, TextRange & { readonly id: string | null; readonly line?: number; readonly lineCount?: number }>();
const MARKS = SHORTHAND_MARKS;
// Block editors holding a field open, per editor, with how to save and close each.
const openEditors = new WeakMap<object, Map<string, { readonly close: () => void; readonly save: () => void }>>();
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
const heldDocs = new WeakMap<object, { readonly from: JinshuDocument; readonly doc: JinshuDocument }>();

function holdsBlock(doc: JinshuDocument | null, id: string): boolean {
  let found = false;
  if (doc) walkBlocks(doc.blocks, blk => { if (blk.id === id) found = true; });
  return found;
}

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

/** A field the reader sees, with the text op target that edits it. */
interface TextField {
  readonly target: TextTarget;
  readonly text: string;
  /** Absent for code and math, whose text carries no marks. */
  readonly runs?: readonly Inline[];
  /** Present on a display math block, whose LaTeX updates through `op: 'update'`. */
  readonly mathId?: string;
  readonly singleLine?: boolean;
  readonly tableCell?: boolean;
}
const textFieldCache = new WeakMap<JinshuBlock, readonly TextField[]>();

/** Every piece of text the reader sees in `block` and the blocks inside it, as Find searches it. */
function textFields(block: JinshuBlock): readonly TextField[] {
  const hit = textFieldCache.get(block);
  if (hit) return hit;
  const out: TextField[] = [];
  const runs = (target: TextTarget, inlines: readonly Inline[] | undefined, extra?: { readonly singleLine?: boolean; readonly tableCell?: boolean }) => {
    if (inlines && inlines.length > 0) out.push({ target, text: inlinePlainProjection(inlines), runs: inlines, ...extra });
  };
  const visit = (blk: JinshuBlock) => {
    if (blk.type === 'paragraph' || blk.type === 'heading') runs({ blockId: blk.id }, blk.runs, blk.type === 'heading' ? { singleLine: true } : undefined);
    else if (blk.type === 'list') {
      for (const item of blk.items) {
        runs({ blockId: item.id }, item.runs);
        for (const child of item.blocks ?? []) visit(child);
      }
    } else if (blk.type === 'table') {
      for (const row of blk.rows) row.cells.forEach((cell, col) => runs({ blockId: blk.id, field: { cell: [row.id, col] } }, cell.runs, { tableCell: true }));
    } else if (blk.type === 'callout') {
      runs({ blockId: blk.id, field: 'title' }, blk.title, { singleLine: true });
      for (const child of blk.blocks) visit(child);
    } else if (blk.type === 'quote') {
      for (const child of blk.blocks) visit(child);
    } else if (blk.type === 'details') {
      runs({ blockId: blk.id, field: 'summary' }, blk.summary, { singleLine: true });
      for (const child of blk.blocks) visit(child);
    } else if (blk.type === 'columns') {
      for (const col of blk.columns) for (const child of col.blocks) visit(child);
    } else if (blk.type === 'image' || blk.type === 'video') {
      runs({ blockId: blk.id, field: 'caption' }, blk.caption);
    } else if (blk.type === 'audio') {
      for (const child of blk.transcript ?? []) visit(child);
    } else if (blk.type === 'code') {
      out.push({ target: { blockId: blk.id, field: 'code' }, text: blk.code });
    } else if (blk.type === 'math') {
      if (blk.latex) out.push({ target: { blockId: blk.id }, text: blk.latex, mathId: blk.id });
    } else if (blk.type.startsWith('x-')) {
      const ext = blk as { id: string; runs?: readonly Inline[]; blocks?: readonly JinshuBlock[] };
      if (ext.runs) runs({ blockId: ext.id }, ext.runs);
      for (const child of ext.blocks ?? []) visit(child);
    }
  };
  visit(block);
  textFieldCache.set(block, out);
  return out;
}

/** Non-text blocks the wide bottom pill offers in one tap; text block types live in `Paragraph ▾`, and all blocks in `+`. */
const QUICK_INSERTS: readonly { readonly id: string; readonly icon: IconButtonProps['icon'] }[] = [
  { id: 'image', icon: 'image' },
  { id: 'table', icon: 'table' },
];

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
const wordCounts = new Map<string, { readonly stamp: unknown; readonly count: number }>();
function cachedWords(key: string, stamp: unknown, doc: JinshuDocument): number {
  const hit = wordCounts.get(key);
  if (hit && hit.stamp === stamp) return hit.count;
  const count = documentWords(doc);
  wordCounts.set(key, { stamp, count });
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

/**
 * The ops that turn `prev` into `next`, block by block: an unchanged block is left alone, so an agent's
 * work elsewhere and the history stay as they were.
 */
function sourceEditOps(prev: JinshuDocument, next: JinshuDocument): AnyJinshuOp[] {
  const ops: AnyJinshuOp[] = [];
  if ((next.title ?? '') !== (prev.title ?? '')) ops.push({ op: 'set-meta', title: next.title ?? '' });
  const frontMatter = (d: JinshuDocument) => (d.meta as { frontMatter?: unknown } | undefined)?.frontMatter;
  // `null` removes it: an absent value would not survive the channel.
  if (frontMatter(next) !== frontMatter(prev)) ops.push({ op: 'set-meta', meta: { frontMatter: frontMatter(next) ?? null } });
  const before = new Map(prev.blocks.map(b => [b.id, b]));
  const kept = new Set(next.blocks.map(b => b.id).filter(id => before.has(id)));
  const order = prev.blocks.map(b => b.id).filter(id => kept.has(id));
  let anchor: string | null = null;
  for (const block of next.blocks) {
    const at: Position = anchor ? { after: anchor } : { start: 'doc' };
    const old = before.get(block.id);
    if (!old) {
      ops.push({ op: 'insert', at, blocks: [block] });
      order.splice(anchor ? order.indexOf(anchor) + 1 : 0, 0, block.id);
    } else {
      const want = anchor ? order.indexOf(anchor) + 1 : 0;
      if (order.indexOf(block.id) !== want) {
        ops.push({ op: 'move', id: block.id, to: at });
        order.splice(order.indexOf(block.id), 1);
        order.splice(anchor ? order.indexOf(anchor) + 1 : 0, 0, block.id);
      }
      if (JSON.stringify(old) !== JSON.stringify(block)) ops.push({ op: 'replace', id: block.id, blocks: [block] });
    }
    anchor = block.id;
  }
  // Deletes go last: emptying the document first would leave the blank paragraph it then gets.
  for (const b of prev.blocks) if (!kept.has(b.id)) ops.push({ op: 'delete', id: b.id });
  return ops;
}

interface SourceState {
  readonly text: string;
  /** The document and revision source mode started from: the person's edits are measured against them. */
  readonly entered: JinshuDocument;
  readonly enteredText: string;
  readonly base: number;
  /** Waiting for the source's file text. */
  readonly fetching?: boolean;
  /** What parsing could not keep exactly, as words, shown before applying. */
  readonly warnings?: readonly string[];
  readonly warningCount?: number;
  /** The batch sent on leaving, until the source answers. */
  readonly pending?: string;
  /** The source refused the batch: someone changed those blocks meanwhile (`stale`), or what it could not hold. */
  readonly refused?: { readonly stale: boolean; readonly words: readonly string[] };
}

/** Fields a new block may carry that some formats cannot hold. */
const OPTIONAL_FIELDS = ['title', 'caption', 'filename', 'size', 'width', 'height'] as const;

/** Every type a text block can turn into, in one place for the format bar and the block handle. */
const TURN_INTO: readonly { readonly id: string; readonly badge: string }[] = [
  { id: 'paragraph', badge: 'T' },
  { id: 'h1', badge: 'H1' },
  { id: 'h2', badge: 'H2' },
  { id: 'h3', badge: 'H3' },
  { id: 'h4', badge: 'H4' },
  { id: 'bullet', badge: '•' },
  { id: 'ordered', badge: '1.' },
  { id: 'task', badge: '☑' },
  { id: 'quote', badge: '“' },
  { id: 'callout', badge: '!' },
  { id: 'code', badge: '</>' },
];

/** A block type's name, as the slash menu, insert panel and turn-into menu show it. During render only. */
function blockTypeLabel(id: string): string {
  if (/^h\d$/.test(id)) return jinshuText('@jinshu.blockType', { type: 'heading', level: Number(id.slice(1)) });
  return jinshuText('@jinshu.blockType', { type: id });
}

/** A history note the reader words in their own language. */
function note(key: NoteWord['key'], args?: NoteWord['args']): NoteWord {
  return args ? { key, args } : { key };
}

/** The kind a block reads as in a note: its type, its list style, or a heading with its level. */
function kindOf(block: BlockInput | JinshuBlock): NoteWord['args'] {
  if (block.type === 'heading') return { kind: 'heading', level: block.level };
  if (block.type === 'list') return { kind: block.style };
  return { kind: block.type };
}

function turnIntoOp(block: JinshuBlock, kind: string): AnyJinshuOp | null {
  switch (kind) {
    case 'paragraph': return { op: 'set-type', id: block.id, type: 'paragraph', noteWord: note('@jinshu.note.turnInto', { kind }) };
    case 'h1': case 'h2': case 'h3': case 'h4': {
      const level = Number(kind.slice(1)) as HeadingLevel;
      return { op: 'set-type', id: block.id, type: 'heading', level, noteWord: note('@jinshu.note.turnInto', { kind: 'heading', level }) };
    }
    case 'bullet': case 'ordered': case 'task':
      if (block.type === 'list') return { op: 'update', id: block.id, attributes: { style: kind }, noteWord: note('@jinshu.note.listStyle') };
      return { op: 'set-type', id: block.id, type: 'list', style: kind, noteWord: note('@jinshu.note.turnInto', { kind }) };
    case 'quote': return { op: 'set-type', id: block.id, type: 'quote', noteWord: note('@jinshu.note.turnInto', { kind }) };
    case 'callout': return { op: 'set-type', id: block.id, type: 'callout', tone: 'info', noteWord: note('@jinshu.note.turnInto', { kind }) };
    case 'code': return { op: 'set-type', id: block.id, type: 'code', language: 'text', noteWord: note('@jinshu.note.turnInto', { kind }) };
    default: return null;
  }
}

function currentTurnInto(block: JinshuBlock | null): string | null {
  if (!block) return null;
  if (block.type === 'heading') return `h${block.level}`;
  if (block.type === 'list') return block.style;
  if (block.type === 'paragraph' || block.type === 'quote' || block.type === 'callout' || block.type === 'code') return block.type;
  return null;
}

const SAVED_PATH = [
  { d: 'M3.5 8.5l3 3 6-7', fill: 'none', stroke: 'currentColor', strokeWidth: 1.75, strokeLinecap: 'round', strokeLinejoin: 'round' },
] as const;

const FOCUS_DIM_STYLE = { opacity: 0.4 } as const;

// No label: the person editing is named in their own language when drawn.
const HUMAN_ORIGIN: Origin = { kind: 'human', id: 'editor' };

/** Who made a change, as the history and review show it. During render only. */
function originName(origin: Origin): string {
  const name = origin.label ?? (origin.kind === 'human' ? jinshuText('@jinshu.editor.origin.you') : origin.id);
  return origin.via ? jinshuText('@jinshu.editor.origin.via', { name, via: origin.via }) : name;
}

/** A history or suggestion note: the editor's word, else the writer's text. During render only. */
function noteText(item: { readonly note?: string; readonly noteWord?: NoteWord }): string | undefined {
  return item.noteWord ? jinshuText(item.noteWord.key, item.noteWord.args) : item.note;
}

const markdownProfileErrorCache = new WeakMap<JinshuDocument, ReturnType<typeof checkMarkdownProfile>>();
function cachedMarkdownProfileErrors(doc: JinshuDocument) {
  const hit = markdownProfileErrorCache.get(doc);
  if (hit) return hit;
  const errors = checkMarkdownProfile(doc).filter(p => p.severity === 'error');
  markdownProfileErrorCache.set(doc, errors);
  return errors;
}

const outlineCache = new WeakMap<JinshuDocument, ReturnType<typeof extractOutline>>();
function cachedOutline(doc: JinshuDocument) {
  const hit = outlineCache.get(doc);
  if (hit) return hit;
  const items = extractOutline(doc);
  outlineCache.set(doc, items);
  return items;
}

const EDITOR_HEAD = Object.freeze({ id: '#head' });
const EDITOR_TAIL = Object.freeze({ id: '#tail' });
type EditorListRow = typeof EDITOR_HEAD | typeof EDITOR_TAIL | JinshuBlock;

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

const NO_UPLOADS: Readonly<Record<string, UploadShown>> = {};

/** Whether a choice's options sit inline in a selection bar on a phone's width: at most three short labels, a CJK character counted twice. */
function fitsInline(options: readonly { label: string }[]): boolean {
  if (options.length > 3) return false;
  return options.every(option => {
    let width = 0;
    for (const ch of option.label) width += ch.charCodeAt(0) > 0x2e7f ? 2 : 1;
    return width <= 10;
  });
}

const fallbackRendererCache = new WeakMap<BlockRenderContext, (child: JinshuBlock) => JSX.Element>();
function fallbackRendererFor(ctx: BlockRenderContext): (child: JinshuBlock) => JSX.Element {
  let fn = fallbackRendererCache.get(ctx);
  if (!fn) {
    fn = (child: JinshuBlock) => <view>{renderBlock(child, null, ctx)}</view>;
    fallbackRendererCache.set(ctx, fn);
  }
  return fn;
}

/** The top-level block that holds `id`, for marks and jumps on nested changes. */
function topLevelOf(id: string, doc: JinshuDocument): string | null {
  return topLevelBlockId(doc, id);
}

const uploadsWithinCache = new WeakMap<object, WeakMap<JinshuBlock, Readonly<Record<string, UploadShown>> | undefined>>();
/** The uploads into blocks inside columns block `block`, the same object while neither changes; none when there are none. */
function uploadsWithin(uploads: Readonly<Record<string, UploadShown>>, block: Extract<JinshuBlock, { type: 'columns' }>): Readonly<Record<string, UploadShown>> | undefined {
  let byBlock = uploadsWithinCache.get(uploads);
  if (!byBlock) uploadsWithinCache.set(uploads, (byBlock = new WeakMap()));
  if (byBlock.has(block)) return byBlock.get(block);
  let found: Record<string, UploadShown> | undefined;
  for (const col of block.columns) for (const child of col.blocks) if (uploads[child.id]) (found ??= {})[child.id] = uploads[child.id];
  byBlock.set(block, found);
  return found;
}

const captionlessCache = new WeakMap<JinshuBlock, JinshuBlock>();
/** `block` without its caption, which the selected block's own caption field shows instead. */
function withoutCaption(block: JinshuBlock): JinshuBlock {
  if (!('caption' in block) || block.caption === undefined) return block;
  let shown = captionlessCache.get(block);
  if (!shown) {
    const { caption: _caption, ...rest } = block;
    captionlessCache.set(block, (shown = rest as JinshuBlock));
  }
  return shown;
}

/** Blocks an unselected tap selects on a coarse pointer, instead of reaching their own controls. */
function isObjectBlock(block: JinshuBlock): boolean {
  return block.type === 'image' || block.type === 'video' || block.type === 'audio' || block.type === 'file' || block.type === 'divider' || block.type === 'table' || block.type.startsWith('x-');
}

type MediaBlockKind = 'image' | 'video' | 'audio' | 'file';
const isMediaBlock = (block: JinshuBlock): block is Extract<JinshuBlock, { type: MediaBlockKind }> =>
  block.type === 'image' || block.type === 'video' || block.type === 'audio' || block.type === 'file';

function isInlineTextBlock(block: JinshuBlock): boolean {
  return block.type === 'paragraph' || block.type === 'heading' || block.type === 'math';
}

/** The block type a menu kind makes: `h2` is a heading, `task` a list. */
function blockOfKind(kind: string): string {
  if (/^h\d$/.test(kind)) return 'heading';
  return kind === 'bullet' || kind === 'ordered' || kind === 'task' ? 'list' : kind;
}

type Dialect = { readonly dialect: 'jinshu' | 'markdown' };

function shorthandOf(block: JinshuBlock, dialect: Dialect): string {
  if (block.type === 'paragraph' || block.type === 'heading') return inlinesToShorthand(block.runs, dialect);
  if (block.type === 'math') return block.latex;
  return '';
}

/** The starter text a new block is written with, in the page's language. During render only. */
function blockSeeds() {
  return {
    listItem: jinshuText('@jinshu.editor.seed.listItem'),
    firstItem: jinshuText('@jinshu.editor.seed.firstItem'),
    task: jinshuText('@jinshu.editor.seed.task'),
    quote: jinshuText('@jinshu.editor.seed.quote'),
    calloutTitle: jinshuText('@jinshu.editor.seed.calloutTitle'),
    calloutBody: jinshuText('@jinshu.editor.seed.calloutBody'),
    detailsSummary: jinshuText('@jinshu.editor.seed.detailsSummary'),
    detailsBody: jinshuText('@jinshu.editor.seed.detailsBody'),
    columnStart: jinshuText('@jinshu.editor.seed.columnStart'),
    columnEnd: jinshuText('@jinshu.editor.seed.columnEnd'),
    linkText: jinshuText('@jinshu.editor.seed.linkText'),
    text: jinshuText('@jinshu.editor.seed.text'),
    // Up to the table picker's six columns.
    columns: TABLE_COLUMNS.map(column => jinshuText('@jinshu.editor.seed.column', { column })),
  };
}
type BlockSeeds = ReturnType<typeof blockSeeds>;

function makeBlockForSlash(kind: string, seed: BlockSeeds, rows = 2, cols = 3): BlockInput {
  switch (kind) {
    case 'h1': return heading(1, '');
    case 'h2': return heading(2, '');
    case 'h3': return heading(3, '');
    case 'h4': return heading(4, '');
    case 'bullet': return list('bullet', [listItem(seed.listItem)]);
    case 'ordered': return list('ordered', [listItem(seed.firstItem)]);
    case 'task': return list('task', [listItem(seed.task, { checked: false })]);
    case 'quote': return quote([paragraph(seed.quote)]);
    case 'callout': return callout('info', [paragraph(seed.calloutBody)], { title: seed.calloutTitle });
    case 'details': return details(seed.detailsSummary, [paragraph(seed.detailsBody)], { defaultOpen: true });
    case 'columns': return columns([[paragraph(seed.columnStart)], [paragraph(seed.columnEnd)]]);
    case 'code': return codeBlock('// code', { language: 'ts' });
    case 'math': return mathBlock('\\frac{a + b}{2} \\ge \\sqrt{ab}');
    case 'table':
      return table(
        Array.from({ length: cols }, (_, c) => seed.columns[c]),
        Array.from({ length: rows }, () => Array.from({ length: cols }, () => '')),
      );
    case 'divider': return divider();
    default: return paragraph('');
  }
}

function stripAtomIds(value: unknown): void {
  if (Array.isArray(value)) {
    for (const item of value) stripAtomIds(item);
    return;
  }
  if (!value || typeof value !== 'object') return;
  const rec = value as Record<string, unknown>;
  if (typeof rec.inline === 'string') {
    delete rec.id;
    return;
  }
  for (const [k, v] of Object.entries(rec)) {
    if (k !== 'attributes') stripAtomIds(v);
  }
}

/** Clones a block with fresh IDs for Duplicate. */
function duplicateBlockInput(block: JinshuBlock): BlockInput {
  const copy = JSON.parse(JSON.stringify(block)) as Record<string, unknown>;
  stripAtomIds(copy);
  delete copy.id;
  if (Array.isArray(copy.blocks)) {
    copy.blocks = (copy.blocks as JinshuBlock[]).map(duplicateBlockInput);
  }
  if (Array.isArray(copy.transcript)) {
    copy.transcript = (copy.transcript as JinshuBlock[]).map(duplicateBlockInput);
  }
  if (Array.isArray(copy.items)) {
    copy.items = (copy.items as { id?: string; blocks?: JinshuBlock[] }[]).map(it => {
      const next = { ...it };
      delete next.id;
      if (next.blocks) next.blocks = next.blocks.map(duplicateBlockInput) as unknown as JinshuBlock[];
      return next;
    });
  }
  if (Array.isArray(copy.rows)) {
    copy.rows = (copy.rows as { id?: string }[]).map(({ id: _id, ...row }) => row);
  }
  if (Array.isArray(copy.columns)) {
    copy.columns = (copy.columns as { id?: string; blocks: JinshuBlock[] }[]).map(col => ({
      blocks: col.blocks.map(duplicateBlockInput),
    }));
  }
  return copy as unknown as BlockInput;
}

function suggestionSummary(sug: Suggestion): string {
  if (sug.kind === 'range') {
    return `→ "${plainText(sug.insert)}"`;
  }
  return sug.ops.map(o => o.op).join(' · ');
}

function suggestionAnchor(sug: Suggestion, doc: JinshuDocument): string | null {
  const topIds = new Set(doc.blocks.map(b => b.id));
  const candidates: string[] = [];
  if (sug.kind === 'range') candidates.push(sug.block);
  else {
    for (const op of sug.ops) {
      if ('id' in op && typeof op.id === 'string') candidates.push(op.id);
      else if (op.op === 'insert') {
        if ('after' in op.at) candidates.push(op.at.after);
        else if ('before' in op.at) candidates.push(op.at.before);
      }
    }
  }
  for (const id of candidates) {
    if (topIds.has(id)) return id;
    const owner = topLevelOf(id, doc);
    if (owner) return owner;
  }
  return null;
}

function blockPlainText(block: JinshuBlock | undefined): string {
  if (!block) return '';
  if (block.type === 'paragraph' || block.type === 'heading') return plainText(block.runs);
  if (block.type === 'code') return block.code;
  if (block.type === 'math') return block.latex;
  return '';
}

function ToolbarSep() {
  return <view aria-hidden className={e.toolbarSep.base} />;
}

/** Crisp 32×32 typographic mark button matching icon buttons in the sticky ribbon. */
function PaletteButton({ badge, label, onClick }: { readonly badge: string; readonly label: string; readonly onClick: () => void }) {
  return (
    <button onClick={onClick} className={e.insertPanel.item}>
      <text aria-hidden className={e.insertPanel.badge}>{badge}</text>
      <text className={e.insertPanel.label}>{label}</text>
    </button>
  );
}

/** A chord as one tooltip word: `⌘F` on Apple, `Ctrl+F` elsewhere. */
function chordText(chord: KeyCommandName): string {
  const { keys } = keyCaps(chord);
  return keys.join(keys.every(key => key.length === 1) ? '' : '+');
}

/** Find's toggles as editors draw them: `Aa` and `.*`. */
const MATCH_CASE_ICON: IconDefinition = { paths: ['M2.5 18L7 6l4.5 12M4.2 13.5h5.6', 'M20.5 11.5V18M20.5 15.25a2.75 2.75 0 1 0 -5.5 0a2.75 2.75 0 1 0 5.5 0'] };
const REGEX_ICON: IconDefinition = { paths: ['M16 5v8M12.5 7l7 4M19.5 7l-7 4', 'M6 18.5a1.5 1.5 0 1 0 0.01 0'] };

const TABLE_COLUMNS = [1, 2, 3, 4, 5, 6];
const TABLE_ROWS = [2, 3, 4, 5, 6, 7, 8];

function DesktopTablePicker({ onInsert }: { onInsert: (rows: number, columns: number) => void }) {
  const size = useLocal({ rows: 3, columns: 3 });
  const picker = e.tablePicker;
  return (
    <view className={picker.base}>
      <view className={picker.header}>
        <text className={picker.title}>{blockTypeLabel('table')}</text>
        <text role="status" className={picker.size}>{jinshuText('@jinshu.editor.insert.tableDimensions', size.value)}</text>
      </view>
      <view className={picker.grid}>
        <view aria-hidden className={picker.row}>
          {TABLE_COLUMNS.map(col => <view key={col} className={cx(picker.headerCell, col <= size.value.columns ? picker.headerLit : picker.cellIdle)} />)}
        </view>
        {TABLE_ROWS.map(rows => (
          <view key={rows} className={picker.row}>
            {TABLE_COLUMNS.map(columns => {
              const preview = () => size.set({ rows, columns });
              return (
                <button
                  key={columns}
                  aria-label={jinshuText('@jinshu.editor.insert.tableSize', { rows, columns })}
                  onPointerEnter={preview}
                  onFocus={event => { if (event.focusVisible) preview(); }}
                  onClick={() => onInsert(rows - 1, columns)}
                  className={cx(picker.cell, rows <= size.value.rows && columns <= size.value.columns ? picker.cellLit : picker.cellIdle)}
                />
              );
            })}
          </view>
        ))}
      </view>
    </view>
  );
}

function TableSizeDialog({ onInsert, onCancel }: {
  onInsert: (rows: number, columns: number) => void;
  onCancel: () => void;
}) {
  const size = useLocal({ rows: 3, columns: 3 });
  const { rows, columns } = size.value;
  const picker = e.tablePicker;
  return (
    <Dialog
      open
      label={jinshuText('@jinshu.editor.insert.quick', { kind: blockTypeLabel('table') })}
      onOpenChange={open => { if (!open) onCancel(); }}
      actions={
        <>
          <Button label={jinshuText('@jinshu.editor.insert.tableCancel')} variant="secondary" onClick={onCancel} />
          <Button label={jinshuText('@jinshu.editor.insert')} onClick={() => onInsert(rows - 1, columns)} />
        </>
      }
    >
      <view className={picker.touch}>
        <text role="status" className={picker.dimensions}>{jinshuText('@jinshu.editor.insert.tableDimensions', size.value)}</text>
        <text className={picker.hint}>{jinshuText('@jinshu.editor.insert.tableHint')}</text>
        <view className={picker.gridTouch}>
          <view aria-hidden className={picker.row}>
            {TABLE_COLUMNS.map(col => (
              <view key={col} className={cx(picker.headerCell, col <= columns ? picker.headerLit : picker.cellIdle)} />
            ))}
          </view>
          {TABLE_ROWS.map(row => (
            <view key={row} className={picker.row}>
              {TABLE_COLUMNS.map(col => (
                <button
                  key={col}
                  aria-label={jinshuText('@jinshu.editor.insert.tableSelect', { rows: row, columns: col })}
                  aria-pressed={row === rows && col === columns}
                  onClick={() => size.set({ rows: row, columns: col })}
                  className={cx(picker.touchCell, row <= rows && col <= columns ? picker.cellLit : picker.cellIdle)}
                >
                  {row === rows && col === columns && <Icon name="check" size="sm" className={picker.check} />}
                </button>
              ))}
            </view>
          ))}
        </view>
      </view>
    </Dialog>
  );
}

/** Insert palette: blocks, media through the app's picker, and a table sized on a grid. */
function InsertBlockPanel({
  nameKey,
  hasMedia,
  allows,
  onPickBlock,
  onPickMedia,
  onPickTable,
}: {
  readonly nameKey: string;
  readonly hasMedia: boolean;
  /** Whether the document's format holds a block of this menu kind. */
  readonly allows: (kind: string) => boolean;
  readonly onPickBlock: (kind: string) => void;
  readonly onPickMedia: (kind: MediaKind) => void;
  readonly onPickTable: (rows: number, cols: number) => void;
}) {
  const touch = useEnv().pointer === 'coarse';
  const blocks = SLASH_ITEMS.filter(item => !item.media && (touch || item.id !== 'table') && item.id !== 'paragraph' && allows(item.id));
  const media = SLASH_ITEMS.filter(item => item.media && allows(item.id));

  return (
    <view className={e.insertPanel.base}>
      <view className={e.insertPanel.section}>
        <text className={e.insertPanel.heading}>{jinshuText('@jinshu.editor.insert.blocks')}</text>
        <view className={e.insertPanel.grid}>
          {blocks.map(item => <PaletteButton key={item.id} badge={item.badge} label={blockTypeLabel(item.id)} onClick={() => onPickBlock(item.id)} />)}
        </view>
      </view>
      {hasMedia && media.length > 0 && (
        <view className={e.insertPanel.section}>
          <text className={e.insertPanel.heading}>{jinshuText('@jinshu.editor.insert.media')}</text>
          <view className={e.insertPanel.grid}>
            {media.map(item => <PaletteButton key={item.id} badge={item.badge} label={blockTypeLabel(item.id)} onClick={() => onPickMedia(item.media!)} />)}
          </view>
        </view>
      )}
      {!touch && allows('table') && <DesktopTablePicker onInsert={onPickTable} />}
    </view>
  );
}

/** The most matches Find counts and steps through; past it the count reads "999+". */
const FIND_CAP = 999;
const RELOADED_SHOWN_MS = 3000;

/** A match in a field, with the top-level block it sits in. */
interface FindHit {
  readonly blockId: string;
  readonly field: TextField;
  readonly match: RegExpMatchArray;
  readonly from: number;
  readonly to: number;
}

/** Matches of `pattern` in reading order, at most `limit`. */
function findHits(doc: JinshuDocument, pattern: FindPattern, limit = Infinity): FindHit[] {
  const out: FindHit[] = [];
  for (const blk of doc.blocks) {
    for (const field of textFields(blk)) {
      for (const match of findMatches(field.text, pattern, limit - out.length)) out.push({ blockId: blk.id, field, match, from: match.index!, to: match.index! + match[0].length });
      if (out.length >= limit) return out;
    }
  }
  return out;
}

const sameTarget = (a: TextTarget, b: TextTarget) => JSON.stringify(a) === JSON.stringify(b);

/** Replacement inlines preserving matched InlineMath / InlineAtom nodes and respecting line-break rules. */
function replacementInlines(
  field: TextField,
  hit: FindHit,
  template: string,
  pattern: FindPattern,
  format: JinshuFormat,
): Inline[] {
  const forbidBreak = field.singleLine === true || (field.tableCell === true && format === 'markdown');
  const plainChunks = (text: string, marks: Omit<InlineRun, 'text'>): Inline[] => {
    const normalized = forbidBreak ? text.replace(/\r?\n/g, ' ') : text;
    const out: Inline[] = [];
    normalized.split('\n').forEach((line, i) => {
      if (i > 0) out.push({ break: true });
      if (line) out.push({ ...marks, text: line });
    });
    return out;
  };
  if (!field.runs) {
    const text = replacementFor(template, hit.match, pattern);
    return text ? [{ text }] : [];
  }
  const marks = marksAt(field.runs, hit.from);
  if (!pattern.ok || !pattern.regex) {
    return plainChunks(template.replace(/\uFFFC/g, ''), marks);
  }
  const seenAtomIds = new Set<string>();
  const sliceRuns = (start: number, end: number): Inline[] => {
    const sliced = splitInlinesAt(splitInlinesAt(field.runs!, start)[1], Math.max(0, end - start))[0];
    return sliced
      .filter(item => !(forbidBreak && 'break' in item))
      .map(item => {
        if ('inline' in item) {
          if (seenAtomIds.has(item.id)) return { ...item, id: newBlockId('at') };
          seenAtomIds.add(item.id);
        }
        return item;
      });
  };
  const indices = (hit.match as RegExpMatchArray & { indices?: ([number, number] | undefined)[] & { groups?: Record<string, [number, number] | undefined> } }).indices;
  const groups = hit.match.length - 1;
  const out: Inline[] = [];
  const tokenRe = /\$(\$|&|<([^>]*)>|(\d\d?))/g;
  let last = 0;
  for (const m of template.matchAll(tokenRe)) {
    const idx = m.index!;
    if (idx > last) out.push(...plainChunks(template.slice(last, idx).replace(/\uFFFC/g, ''), marks));
    const [, token, name, digits] = m;
    if (token === '$') {
      out.push(...plainChunks('$', marks));
    } else if (token === '&') {
      out.push(...sliceRuns(hit.from, hit.to));
    } else if (name !== undefined) {
      const span = indices?.groups?.[name];
      if (span) out.push(...sliceRuns(span[0], span[1]));
      else if (!hit.match.groups || !(name in hit.match.groups)) out.push(...plainChunks(m[0], marks));
    } else if (digits !== undefined) {
      let n = Number(digits);
      let rest = '';
      if (digits.length === 2 && (n > groups || n === 0)) {
        n = Number(digits[0]);
        rest = digits[1];
      }
      if (n === 0 || n > groups) {
        out.push(...plainChunks(m[0], marks));
      } else {
        const span = indices?.[n];
        if (span) out.push(...sliceRuns(span[0], span[1]));
        if (rest) out.push(...plainChunks(rest, marks));
      }
    }
    last = idx + m[0].length;
  }
  if (last < template.length) out.push(...plainChunks(template.slice(last).replace(/\uFFFC/g, ''), marks));
  return out;
}

/**
 * One text op for every match in a field, replacing `hits` in order: a long document's
 * matches as an op each would outgrow the channel's message.
 */
function fieldReplaceOp(field: TextField, hits: readonly FindHit[], template: string, pattern: FindPattern, format: JinshuFormat): AnyJinshuOp {
  if (field.mathId) {
    let out = '';
    let cursor = 0;
    hits.forEach(hit => {
      out += field.text.slice(cursor, hit.from) + replacementFor(template, hit.match, pattern);
      cursor = hit.to;
    });
    out += field.text.slice(cursor);
    return { op: 'update', id: field.mathId, attributes: { latex: out } };
  }
  const from = hits[0].from;
  const to = hits[hits.length - 1].to;
  const insert: Inline[] = [];
  let at = from;
  hits.forEach(hit => {
    if (field.runs) insert.push(...splitInlinesAt(splitInlinesAt(field.runs, at)[1], hit.from - at)[0]);
    else if (hit.from > at) insert.push({ text: field.text.slice(at, hit.from) });
    insert.push(...replacementInlines(field, hit, template, pattern, format));
    at = hit.to;
  });
  return { op: 'text' as const, target: field.target, from, to, insert: field.runs ? insert : mergeText(insert) };
}

/** Code takes one plain run. */
const mergeText = (items: readonly Inline[]): Inline[] => {
  const text = items.map(item => (isInlineRun(item) ? item.text : '')).join('');
  return text ? [{ text }] : [];
};

/** `block` drawn with the current match marked in its own text. */
function withFoundMark(block: JinshuBlock, hit: FindHit | undefined): JinshuBlock {
  if (!hit || (block.type !== 'paragraph' && block.type !== 'heading') || hit.field.target.blockId !== block.id || hit.field.target.field) return block;
  const [before, rest] = splitInlinesAt(block.runs, hit.from);
  const [inside, after] = splitInlinesAt(rest, hit.to - hit.from);
  return { ...block, runs: [...before, ...inside.map(item => (isInlineRun(item) ? { ...item, highlight: 'accent' as const } : item)), ...after] };
}

/** The marks of the text run at `offset`, so replaced text keeps its look. */
function marksAt(runs: readonly Inline[], offset: number): Omit<InlineRun, 'text'> {
  let cursor = 0;
  for (const item of runs) {
    const length = isInlineRun(item) ? item.text.length : 1;
    if (isInlineRun(item) && offset >= cursor && offset < cursor + length) {
      const { text: _text, ...marks } = item;
      return marks;
    }
    cursor += length;
  }
  return {};
}

/**
 * Publication-grade block editor & AI co-authoring workspace:
 * - Bottom formatting & insert pill with word count and save status at the end; zero layout jump from reading.
 * - Floating `<Popover>` / `<Menu>` for block handles (`+` / `⋮`), Link insertion, Formula live preview, History, and `+ Add` Table Grid Picker.
 * - Direct in-place editing with auto-growing `<textarea maxRows>`, table edge bars with a danger preview, and in-place AI suggestion diff review.
 */
export function JinshuEditor({ focusMode = false, ...props }: JinshuEditorProps) {
  // Keyed by the document, so another document starts with fresh editor state.
  return <DocumentEditor key={props.docKey ?? 'default'} {...props} focusMode={focusMode} />;
}

function DocumentEditor({ focusMode = false, ...props }: JinshuEditorProps) {
  const env = useEnv();
  const ownScope = useId();
  // Driven by a nav, the editor takes its scope so the nav's `scrollTo` finds the blocks.
  const scope = props.nav ? props.nav.scope : ownScope;
  const ctxChannel = useJinshuChannelContext();
  const activeChannel = props.channel ?? ctxChannel;
  const docKey = props.docKey ?? 'default';

  const live = useLocal<any>({
    docTick: 0,
    revision: 1,
    suggestions: [],
    conflicts: [],
    history: [],
    canUndo: false,
    canRedo: false,
    saveRequest: null,
    activities: [],
    agentBatches: [],
    streamPreview: null,
  } as EditorLiveState);

  // The document is held here, not in `live`: a cell copies what it is set to, which would give every block a
  // new identity and miss the per-block checks and memoised blocks. `received` is Logic's copy, which deltas patch.
  const editingTitle = useLocal<boolean>(false);
  const titleDraft = useLocal<string>('');
  const activeId = useLocal<string | null>(null);
  const draftText = useLocal<string>('');
  const openEditorTyped = useLocal(false);
  const draftBaseRef = useRef<{ id: string | null; block: JinshuBlock | null; baseText: string; base: number }>({ id: null, block: null, baseText: '', base: 0 });
  const inlineFieldRef = useRef<InlineFieldHandle | null>(null);
  // A phone's columns bars, by columns block: the open child's rides in the keyboard bar.
  const dockBars = useRef(new Map<string, () => JSX.Element | null>());
  const docHold = useRef<{ doc: JinshuDocument | null; received: { readonly doc: JinshuDocument; readonly revision: number } | null }>({ doc: null, received: null });
  const showDoc = (doc: JinshuDocument, patch: Partial<EditorLiveState> = {}) => {
    docHold.current.doc = doc;
    const cur = live.value as EditorLiveState;
    live.set({ ...cur, ...patch, docTick: cur.docTick + 1 });
  };
  const receiveDoc = (nextDoc: JinshuDocument, revision: number, patch: Partial<EditorLiveState> = {}) => {
    docHold.current.received = { doc: nextDoc, revision };
    const openId = activeId.value;
    const openTop = openId ? nextDoc.blocks.find(blk => blk.id === openId) : undefined;
    if (openTop && isInlineTextBlock(openTop) && draftBaseRef.current.id === openTop.id && draftBaseRef.current.block !== openTop) {
      const fmt = patch.format ?? (live.value as EditorLiveState).format ?? props.format ?? 'json';
      const nextShorthand = shorthandOf(openTop, { dialect: fmt === 'markdown' ? 'markdown' : 'jinshu' });
      if (draftText.value === draftBaseRef.current.baseText) {
        if (draftText.value !== nextShorthand) draftText.set(nextShorthand);
        lastInput.set(draftText, { id: openTop.id, text: nextShorthand });
        draftBaseRef.current = { id: openTop.id, block: openTop, baseText: nextShorthand, base: revision };
      } else {
        draftBaseRef.current = { ...draftBaseRef.current, block: openTop };
      }
    }
    showDoc(nextDoc, { ...patch, revision });
  };

  const seed = blockSeeds();

  // The open block's editor: the caret and page edits go through it.
  const draftEditor = useEditor();
  // Only offer jumps toward tools outside the viewport.
  const tableOpen = useLocal(false);
  const barEdges = useLocal<{ start: boolean; end: boolean }>({ start: true, end: true });
  // Measured, since a row that grows (the phone bar opening) runs under its end without a scroll event.
  const barWidths = useLocal<{ frame: number; row: number }>({ frame: 0, row: 0 });
  // Whether text is selected, and the marks around the caret: written only when they change.
  const caretMarks = useLocal('');
  const fieldId = useId();
  const opening = useLocal<{ readonly id: string; readonly text: string; readonly item?: string } | null>(null);
  const linkOpen = useLocal(false);
  // Which link button the panel opens from: the bottom bar's, or the one beside the selection.
  const linkPlace = useLocal<'toolbar' | 'bubble'>('toolbar');
  const hoveredId = useLocal<string | null>(null);
  const openedAt = useLocal('');
  const selectedNonTextId = useLocal<string | null>(null);
  // The object child a selected columns block was stepped up from: its path keeps the way back down.
  const cameFrom = useLocal<{ readonly parent: string; readonly child: string } | null>(null);
  // How each columns block opens one of its text children, for Enter on it.
  const columnEntries = useRef(new Map<string, (childId: string) => void>());
  /** A block just made from the toolbar, scrolled to once it is laid out. */
  const revealing = useLocal<string | null>(null);
  const slashAfterId = useLocal<string | null>(null);
  const slashQuery = useLocal<string>('');
  const slashIndex = useLocal<number>(0);
  const showFind = useLocal<boolean>(false);
  const showReplace = useLocal<boolean>(false);
  const findField = useEditor();
  const findQuery = useLocal<string>('');
  const replaceQuery = useLocal<string>('');
  const matchCase = useLocal<boolean>(false);
  const findRegex = useLocal<boolean>(false);
  // Which match is current, in reading order; held past the end, it reads as the last.
  const findAt = useLocal<number>(0);
  const queueCursor = useLocal<number>(0);
  const changeCursor = useLocal({ batch: '', at: 0 });
  const shownEpoch = useLocal(0);
  const previewId = useLocal<string | null>(null);
  // The selected media whose caption (or alt text) is open in place, and the one whose text dialog is open.
  const captionOpen = useLocal<string | null>(null);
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
  // A block edit the source refused: the page is back to Logic's copy, and says why.
  // It stays until dismissed or until an edit to one of its blocks lands.
  const refused = useLocal<{ readonly stale: boolean; readonly words: readonly string[]; readonly blocks: readonly string[] } | null>(null);
  // The stored file changed elsewhere and replaced a clean draft: said briefly, then gone.
  const reloaded = useLocal(false);
  const reloadedFor = useTimer();
  const sentOps = useRef(new Map<string, readonly AnyJinshuOp[]>());

  // Link & Equation popover state (triggers own open/close via native popoverTarget; incrementing epoch closes after insert)
  const popEpoch = useLocal<number>(0);
  const linkLabel = useLocal<string>('');
  const linkHref = useLocal<string>('https://');
  const mathDraft = useLocal<string>('\\frac{-b \\pm \\sqrt{b^2 - 4ac}}{2a}');
  const gutterAddId = useLocal<string | null>(null);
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

  const chan = activeChannel
    ? useChannel(activeChannel, {
        params: { doc: docKey, role: 'editor' },
        onData(msg: ChannelServerMessage) {
          const cur = live.value as EditorLiveState;
          if (msg.t === 'snapshot') {
            receiveDoc(receivedDocument(null, msg), msg.revision, {
              filePolicy: msg.policy?.filePolicy ?? cur.filePolicy,
              hasMedia: msg.policy?.hasMedia ?? cur.hasMedia,
              takesFiles: msg.policy?.takesFiles ?? cur.takesFiles,
              format: msg.policy?.format ?? cur.format,
              autoSave: msg.policy?.autoSave === true,
              readOnly: msg.policy?.readOnly === true,
              canSaveAs: msg.policy?.canSaveAs === true,
              label: msg.policy?.label ?? cur.label,
            });
          } else if (msg.t === 'delta') {
            const got = docHold.current.received;
            let next: JinshuDocument | null = null;
            try {
              if (got && got.revision === msg.base) next = receivedDocument(got.doc, msg);
            } catch {
              // It does not fit the copy here; a snapshot replaces it.
            }
            if (next) receiveDoc(next, msg.revision);
            else sendMsg({ t: 'open', doc: docKey, role: 'editor' });
          } else if (msg.t === 'suggestions') {
            live.set({ ...cur, suggestions: msg.suggestions as Suggestion[] });
          } else if (msg.t === 'conflicts') {
            live.set({ ...cur, conflicts: msg.conflicts as ConflictItem[] });
          } else if (msg.t === 'history') {
            const entries = msg.entries as HistoryEntry[];
            const live_ = new Set(entries.filter(h => !h.undone).map(h => h.batchId));
            live.set({
              ...cur,
              history: entries,
              canUndo: msg.canUndo,
              canRedo: msg.canRedo,
              // A batch undone from anywhere drops its bar and marks.
              agentBatches: (cur.agentBatches ?? []).filter(b => live_.has(b.batchId)),
            });
          } else if (msg.t === 'save-request') {
            live.set({ ...cur, saveRequest: { origin: msg.origin, ...(msg.summary ? { summary: msg.summary } : {}) } });
          } else if (msg.t === 'activity') {
            live.set({ ...cur, activities: msg.activities as AgentActivity[] });
          } else if (msg.t === 'agent-batches') {
            live.set({ ...cur, agentBatches: [...(cur.agentBatches ?? []), ...(msg.batches as AgentBatch[])] });
          } else if (msg.t === 'stream') {
            live.set({
              ...cur,
              streamPreview:
                msg.status === 'streaming'
                  ? { streamId: msg.streamId, origin: msg.origin as Origin, blocks: msg.blocks as JinshuBlock[], status: msg.status }
                  : null,
            });
          } else if (msg.t === 'flush') {
            // Auto-save is due mid-typing.
            flushDrafts();
          } else if (msg.t === 'save-state') {
            if (msg.saveStatus === 'saved') openEditorTyped.set(false);
            live.set({
              ...cur,
              saveState: {
                saveStatus: msg.saveStatus,
                ...(msg.saveError ? { saveError: msg.saveError } : {}),
                ...(msg.missing ? { missing: true, ...(msg.missingReason ? { missingReason: msg.missingReason } : {}) } : {}),
                ...(msg.checkFailed ? { checkFailed: true } : {}),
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
            const uploads = { ...(cur.uploads ?? {}) };
            const done = msg.ratio >= 1 && !msg.failed;
            if (done) delete uploads[msg.blockId];
            else uploads[msg.blockId] = { ratio: msg.ratio, ...(msg.previewSrc !== undefined ? { previewSrc: msg.previewSrc } : {}), ...(msg.failed ? { failed: true } : {}) };
            live.set({ ...cur, uploads });
            if (done) settleReplace(msg.blockId);
          } else if (msg.t === 'file' && source.value?.fetching) {
            source.set({ text: msg.text, entered: docHold.current.doc as JinshuDocument, enteredText: msg.text, base: msg.revision });
          } else if (msg.t === 'ack' && source.value?.pending === msg.batchId) {
            source.set(null);
          } else if (msg.t === 'ack') {
            const ops = sentOps.current.get(msg.batchId);
            sentOps.current.delete(msg.batchId);
            const shown = refused.value;
            if (shown && ops && topIdsOf(docHold.current.doc as JinshuDocument, ops).some(id => shown.blocks.includes(id))) refused.set(null);
          } else if (msg.t === 'reject' && leaving.value !== null && source.value?.pending !== msg.batchId) {
            // A flushed draft was refused: leaving now would lose it.
            leaving.set(null);
            guard.stay();
            if (msg.snapshot) receiveDoc(receivedDocument(null, { t: 'snapshot', doc: msg.snapshot as JinshuDocument }), msg.revision ?? cur.revision);
          } else if (msg.t === 'reject' && source.value?.pending === msg.batchId) {
            // The text stays: the person decides what to do with it.
            const stale = msg.problems.some(p => p.code === 'STALE_BLOCK');
            source.set({ ...source.value, pending: undefined, refused: { stale, words: formatWordsWith(msg.problems, jinshuText) } });
            if (msg.snapshot) receiveDoc(receivedDocument(null, { t: 'snapshot', doc: msg.snapshot as JinshuDocument }), msg.revision ?? cur.revision);
          } else if (msg.t === 'reject') {
            const ops = sentOps.current.get(msg.batchId) ?? [];
            sentOps.current.delete(msg.batchId);
            refused.set({ stale: msg.problems.some(p => p.code === 'STALE_BLOCK'), words: formatWordsWith(msg.problems, jinshuText), blocks: topIdsOf(docHold.current.doc as JinshuDocument, ops) });
            if (msg.snapshot) receiveDoc(receivedDocument(null, { t: 'snapshot', doc: msg.snapshot as JinshuDocument }), msg.revision ?? cur.revision);
          }
        },
      })
    : null;

  const liveState = live.value as EditorLiveState;
  const doc = activeChannel ? docHold.current.doc : (props.doc ?? null);
  const suggestions = liveState.suggestions;
  const conflicts = liveState.conflicts;
  const history = liveState.history;
  const saveRequest = liveState.saveRequest;
  const streamPreview = liveState.streamPreview;
  const activities = liveState.activities ?? [];
  const agentBatches = liveState.agentBatches ?? [];
  // A read-only stored file reads like `readOnly`; its draft leaves only through "Save as…".
  const readOnly = props.readOnly === true || liveState.readOnly === true;
  const docFormat: JinshuFormat = props.format ?? liveState.format ?? 'json';
  const allows = (what: Parameters<typeof formatAllows>[1]) => formatAllows(docFormat, what);
  const dialect: Dialect = { dialect: docFormat === 'markdown' ? 'markdown' : 'jinshu' };

  // Track controlled props.doc changes on an open top-level text field without mutating state during render.
  const pendingControlledSync = useRef<{ id: string; block: JinshuBlock; text: string } | null>(null);
  const openTopBlock = doc && activeId.value ? doc.blocks.find(blk => blk.id === activeId.value) : undefined;
  if (!activeId.value) {
    draftBaseRef.current = { id: null, block: null, baseText: '', base: 0 };
    pendingControlledSync.current = null;
  } else if (!activeChannel && openTopBlock && isInlineTextBlock(openTopBlock)) {
    if (draftBaseRef.current.id !== openTopBlock.id) {
      draftBaseRef.current = { id: openTopBlock.id, block: openTopBlock, baseText: shorthandOf(openTopBlock, dialect), base: liveState.revision };
      pendingControlledSync.current = null;
    } else if (draftBaseRef.current.block !== openTopBlock) {
      if (draftText.value === draftBaseRef.current.baseText) {
        pendingControlledSync.current = { id: openTopBlock.id, block: openTopBlock, text: shorthandOf(openTopBlock, dialect) };
      } else {
        draftBaseRef.current = { ...draftBaseRef.current, block: openTopBlock };
        pendingControlledSync.current = null;
      }
    }
  }

  const sourceSave = activeChannel ? liveState.saveState : undefined;
  const saveStatus = props.saveStatus ?? sourceSave?.saveStatus;
  const isDirty = saveStatus !== undefined && saveStatus !== 'saved';
  // Text typed in the open field (or an open block editor) counts as a change before it reaches the document.
  const typedBlock = openTopBlock;
  const hasOpenDraft =
    openEditorTyped.value ||
    (editingTitle.value && titleDraft.value !== (doc?.title ?? '')) ||
    (typedBlock !== undefined && isInlineTextBlock(typedBlock) && slashAfterId.value !== typedBlock.id && draftText.value !== shorthandOf(typedBlock, dialect));
  const hasChanges = isDirty || hasOpenDraft;
  // The save "Save and leave" waits for; the guard stays up meanwhile, or turning clean would answer "stay".
  const leaving = useLocal<string | null>(null);
  const guard = useConfirmLeave({
    enabled: !readOnly && props.confirmLeave !== false && (hasChanges || leaving.value !== null),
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
  // ⇧⌘↑ and ⇧⌘↓ (Ctrl+Shift elsewhere), as in Notion: the block menu's move, the caret kept.
  useKeyCommand('Mod+Shift+ArrowUp', () => moveCurrent(-1), { enabled: !readOnly && currentId !== null });
  useKeyCommand('Mod+Shift+ArrowDown', () => moveCurrent(1), { enabled: !readOnly && currentId !== null });
  useKeyCommand('Mod+Shift+C', () => copyCurrent(), { enabled: currentId !== null });
  const stickyToolbar = props.toolbar !== 'static';
  const isDesktop = env.pointer === 'fine' && env.sizeClass === 'regular';
  const isCoarse = env.pointer === 'coarse';
  // A large screen, touch or not: room for the common inserts in the bar.
  const isWide = env.sizeClass === 'regular';

  /** Puts text still in open fields into the document; the fields stay open. */
  const flushDrafts = () => {
    const cur = live.value as EditorLiveState;
    const latest = currentDoc();
    if (editingTitle.value && latest && titleDraft.value !== (latest.title ?? '')) {
      dispatchOps([{ op: 'set-meta', title: titleDraft.value, noteWord: note('@jinshu.note.title') }], cur.revision);
    }
    const block = latest?.blocks.find(b => b.id === activeId.value);
    if (block && (block.type === 'paragraph' || block.type === 'heading' || block.type === 'math') && slashAfterId.value !== block.id) {
      commitActiveDraft(block, draftText.value);
    }
    // An open list, quote, callout, code block, media inspector or table cell saves too.
    for (const { save } of openEditors.get(activeId)?.values() ?? []) {
      try {
        save();
      } catch {
        // Its block left the document; nothing is left to save.
      }
    }
    openEditorTyped.set(false);
  };

  onUnmount.current = () => {
    if (!(live.value as EditorLiveState).autoSave) return;
    try {
      flushDrafts();
    } catch {
      // The channel already closed; the source saves what it has.
    }
  };
  const tools = new Set<JinshuEditorTool>(props.tools ?? (docFormat === 'markdown' ? ['find', 'history', 'source'] : ['find', 'history']));
  const canFind = !readOnly && tools.has('find');
  useKeyCommand('Mod+F', () => openFind(false), { enabled: canFind });
  // ⌘H hides the app on macOS, so replace is also ⇧⌘H there.
  useKeyCommand('Mod+Shift+H', () => openFind(true), { enabled: canFind });
  useKeyCommand('Mod+H', () => openFind(true), { enabled: canFind });
  useKeyCommand('Mod+G', () => stepFind(1), { enabled: canFind && showFind.value });
  useKeyCommand('Mod+Shift+G', () => stepFind(-1), { enabled: canFind && showFind.value });

  /** A new block without the fields the format cannot hold, such as a callout's title in Markdown. */
  const fitFormat = (blk: BlockInput): BlockInput => {
    if (docFormat === 'json') return blk;
    const out: Record<string, unknown> = { ...blk };
    for (const field of OPTIONAL_FIELDS) if (field in out && !allows({ block: blk.type, field })) delete out[field];
    return out as unknown as BlockInput;
  };

  const sendMsg = (msg: ChannelClientMessage) => {
    chan?.send(msg);
  };

  /** The document with every edit sent so far, read in a handler: the render's `doc` lags one behind. */
  const currentDoc = (): JinshuDocument | null => {
    if (activeChannel) return docHold.current.doc;
    const held = heldDocs.get(activeId);
    return held && held.from === props.doc ? held.doc : (props.doc ?? null);
  };

  /** Sends one human batch; returns its id on a live channel, or false when validation rejected a local edit. */
  const dispatchOps = (ops: readonly AnyJinshuOp[], base = liveState.revision): string | false | undefined => {
    if (readOnly || ops.length === 0) return undefined;
    // Applied here first, so the page shows it at once (keys typed while a line-start rule swaps the field
    // land in the new one); the ops sent on carry the ids this made, so the owner's copy agrees.
    const from = currentDoc();
    const local = from ? applyOps(from, ops, undefined, { format: docFormat }) : null;
    const hasError = Boolean(local?.problems.some(p => p.severity === 'error'));
    const applied = local && !hasError ? local : null;
    const sent = applied?.ops ?? ops;
    if (chan) {
      // Logic's snapshot replaces this copy. A batch the page cannot apply alone waits for Logic.
      if (applied) showDoc(applied.doc);
      const batch: OpBatch = { batchId: newBlockId('ed'), origin: HUMAN_ORIGIN, base, ops: sent, mode: 'direct' };
      sentOps.current.set(batch.batchId, sent);
      sendMsg({ t: 'ops', batch });
      return batch.batchId;
    }
    if (hasError) return false;
    if (applied && props.doc) heldDocs.set(activeId, { from: props.doc, doc: applied.doc });
    props.onOps?.(sent);
    return undefined;
  };

  /** The ops that write the open field's text into `block`; none when it reads back the same. */
  const draftOps = (block: JinshuBlock, nextValue: string): AnyJinshuOp[] => {
    if (nextValue === shorthandOf(block, dialect)) return [];
    if (block.type === 'paragraph' || block.type === 'heading') {
      const runs = shorthandToInlines(nextValue, { inHeading: block.type === 'heading', existingAtoms: atomsIn(block.runs), ...dialect });
      // A draft that reads back to the same runs (e.g. only escapes differ) is no edit.
      if (JSON.stringify(normalizeInlines(runs)) === JSON.stringify(normalizeInlines(block.runs))) return [];
      return [{ op: 'replace', id: block.id, blocks: [block.type === 'heading' ? { id: block.id, type: 'heading', level: block.level, runs } : { id: block.id, type: 'paragraph', runs }] }];
    }
    return block.type === 'math' ? [{ op: 'update', id: block.id, attributes: { latex: nextValue } }] : [];
  };

  const noteDraftBase = (id: string | null, block: JinshuBlock | null, baseText: string, base = (live.value as EditorLiveState).revision) => {
    draftBaseRef.current = { id, block, baseText, base };
  };

  const commitActiveDraft = (block: JinshuBlock, nextValue: string, base?: number) => {
    const synced = pendingControlledSync.current;
    if (synced && synced.id === block.id && nextValue === draftBaseRef.current.baseText) {
      pendingControlledSync.current = null;
      draftText.set(synced.text);
      lastInput.set(draftText, { id: block.id, text: synced.text });
      noteDraftBase(block.id, synced.block, synced.text);
      return;
    }
    const ops = draftOps(block, nextValue);
    const effectiveBase = base ?? (draftBaseRef.current.id === block.id && draftBaseRef.current.base > 0 ? draftBaseRef.current.base : undefined);
    if (ops.length > 0) {
      const ok = dispatchOps(ops, effectiveBase);
      if (ok !== false) {
        const updated = currentDoc()?.blocks.find(b => b.id === block.id) ?? block;
        noteDraftBase(block.id, updated, shorthandOf(updated, dialect));
      }
    } else if (draftBaseRef.current.id === block.id) {
      noteDraftBase(block.id, block, nextValue);
    }
  };

  /** The current block's index in the document as sent, and the block with its open field's text. */
  const currentBlock = (): { readonly doc: JinshuDocument; readonly idx: number; readonly block: JinshuBlock } | null => {
    const cur = currentDoc();
    const id = activeId.value ?? selectedNonTextId.value;
    const idx = cur && id ? cur.blocks.findIndex(b => b.id === id) : -1;
    if (!cur || idx < 0) return null;
    const block = cur.blocks[idx];
    const typed = block.id === activeId.value ? draftOps(block, draftText.value) : [];
    const res = typed.length > 0 ? applyOps({ ...cur, blocks: [block] }, typed, undefined, { format: docFormat }) : null;
    return { doc: cur, idx, block: res && !res.problems.some(p => p.severity === 'error') ? res.doc.blocks[0] : block };
  };
  /** Moves the current block one place; the typing before it is its own step, so undo takes back only the move. */
  const moveCurrent = (step: -1 | 1) => {
    const at = currentBlock();
    const next = at?.doc.blocks[at.idx + step];
    if (!at || !next) return;
    const id = at.block.id;
    const { start, end } = caretRange();
    if (id === activeId.value) commitActiveDraft(at.doc.blocks[at.idx], draftText.value);
    const to = step < 0 ? { before: next.id } : { after: next.id };
    dispatchOps([{ op: 'move', id, to, noteWord: note(step < 0 ? '@jinshu.note.moveUp' : '@jinshu.note.moveDown') }]);
    if (id === activeId.value) draftEditor.setSelection(start, end);
  };
  /** The current block as Markdown on the clipboard, with what is typed in it. */
  const copyCurrent = () => {
    const at = currentBlock();
    if (!at) return;
    void copyText(documentToMarkdown({ version: at.doc.version, blocks: [at.block] }).text.replace(/\n$/, ''));
  };

  /**
   * Turning `block` into `kind`, with the open field's text written in first, as ops and the block they
   * make; null when it would lose content or the format cannot hold the result.
   */
  const turnIntoPlan = (
    block: JinshuBlock,
    kind: string,
    precomputedTyped?: readonly AnyJinshuOp[],
  ): { readonly ops: readonly AnyJinshuOp[]; readonly made: JinshuBlock } | null => {
    const op = turnIntoOp(block, kind);
    if (!op || !doc) return null;
    const typed = precomputedTyped ?? (block.id === activeId.value ? draftOps(block, draftText.value) : []);
    const ops = typed.length > 0 ? [{ ...typed[0], noteWord: op.noteWord }, op] : [op];
    // The block alone is enough: a conversion never depends on the rest of the document.
    const res = applyOps({ ...doc, blocks: [block] }, ops, undefined, { format: docFormat });
    return res.problems.some(p => p.severity === 'error') ? null : { ops, made: res.doc.blocks[0] };
  };
  const turnInto = (block: JinshuBlock, kind: string) => {
    const plan = turnIntoPlan(block, kind);
    if (!plan) return;
    dispatchOps(plan.ops);
    if (block.id !== activeId.value) return;
    if (plan.made.type === 'paragraph' || plan.made.type === 'heading') {
      const nextText = shorthandOf(plan.made, dialect);
      draftText.set(nextText);
      const updated = currentDoc()?.blocks.find(b => b.id === block.id) ?? plan.made;
      noteDraftBase(block.id, updated, nextText);
    }
    else activeId.set(null);
  };

  /** One selected block at a time, top-level or nested in columns; selecting closes its caption field. */
  const selectBlock = (blockId: string | null) => {
    if (blockId !== null) claimDock(dockKey);
    if (cameFrom.value && blockId !== cameFrom.value.parent) cameFrom.set(null);
    if (blockId !== selectedNonTextId.value) {
      captionOpen.set(null);
      textDialogFor.set(null);
    }
    selectedNonTextId.set(blockId);
  };

  /** The blocks `id` sits among, and the columns block holding them when it is nested in one. */
  const siblingsOf = (id: string): { readonly blocks: readonly JinshuBlock[]; readonly index: number; readonly parent: JinshuBlock | null } | null => {
    const cur = currentDoc();
    if (!cur) return null;
    const top = cur.blocks.findIndex(b => b.id === id);
    if (top >= 0) return { blocks: cur.blocks, index: top, parent: null };
    for (const blk of cur.blocks) {
      if (blk.type !== 'columns') continue;
      for (const col of blk.columns) {
        const index = col.blocks.findIndex(b => b.id === id);
        if (index >= 0) return { blocks: col.blocks, index, parent: blk };
      }
    }
    return null;
  };
  const childOf = (parent: JinshuBlock, id: string): JinshuBlock | null =>
    parent.type === 'columns' ? parent.columns.flatMap(col => col.blocks).find(b => b.id === id) ?? null : null;
  /** Selects the columns block around `childId`, remembering an object child so its path still offers the way back. */
  const stepUp = (childId: string) => {
    const parent = siblingsOf(childId)?.parent ?? null;
    selectBlock(parent?.id ?? null);
    const child = parent && childOf(parent, childId);
    if (parent && child && !isInlineTextBlock(child)) cameFrom.set({ parent: parent.id, child: childId });
  };
  /** The child a selected columns block was reached from, while it is still in there. */
  const rememberedChild = (parent: JinshuBlock): JinshuBlock | null => {
    const at = cameFrom.value;
    if (!at || at.parent !== parent.id || siblingsOf(at.child)?.parent?.id !== parent.id) return null;
    return childOf(parent, at.child);
  };
  /** Enter on a selected columns block: back to the child it was reached from, else its first block. */
  const stepInto = (parent: ColumnsBlock) => {
    const child = rememberedChild(parent) ?? parent.columns[0]?.blocks[0];
    if (!child) return;
    if (isInlineTextBlock(child)) {
      selectBlock(null);
      columnEntries.current.get(parent.id)?.(child.id);
      return;
    }
    selectBlock(child.id);
    reveal(blockElementId(scope, child.id));
  };
  /** Escape and Back: a caption field back to its media, a nested block to the columns around it, else none. */
  const leaveSelection = () => {
    const id = selectedNonTextId.value;
    if (id === null) return;
    if (captionOpen.value === id) {
      captionOpen.set(null);
      keysEpoch.set(keysEpoch.value + 1);
      return;
    }
    stepUp(id);
  };
  /** Selects the block `step` away from `id` among its siblings: an object is selected, text opens for typing. */
  const selectNeighbor = (id: string, step: -1 | 1, fallback: string | null = null) => {
    const at = siblingsOf(id);
    const next = at?.blocks[at.index + step];
    if (!next) {
      selectBlock(fallback);
      return;
    }
    if (at.parent === null && isInlineTextBlock(next)) focusBlock(next);
    else selectBlock(next.id);
  };
  /** Moves `id` one place among its siblings: a column's blocks within the column. */
  const moveAmongSiblings = (id: string, step: -1 | 1) => {
    const at = siblingsOf(id);
    const adj = at?.blocks[at.index + step];
    if (!adj) return;
    dispatchOps([{ op: 'move', id, to: step < 0 ? { before: adj.id } : { after: adj.id }, noteWord: note(step < 0 ? '@jinshu.note.moveUp' : '@jinshu.note.moveDown') }]);
  };
  /** Deletes the selected block and selects the one before it, as Backspace on a selection does. */
  const deleteSelected = (id: string) => {
    const at = siblingsOf(id);
    const before = at && at.index > 0 ? at.blocks[at.index - 1] : null;
    // A column keeps at least one block: its last one gives way to an empty paragraph to type in.
    if (at?.parent && at.blocks.length === 1) {
      dispatchOps([{ op: 'replace', id, blocks: [{ id, type: 'paragraph', runs: [] }], noteWord: note('@jinshu.note.delete') }]);
    } else dispatchOps([{ op: 'delete', id, noteWord: note('@jinshu.note.delete') }]);
    if (before && at?.parent === null && isInlineTextBlock(before)) focusBlock(before);
    else selectBlock(before?.id ?? at?.parent?.id ?? null);
  };
  /** Asks the app for a new file for media block `block`, which keeps its id and what was written about it. */
  const replaceMedia = (block: Extract<JinshuBlock, { type: MediaBlockKind }>) => {
    replacing.current.set(block.id, { src: block.src, chapters: 'chapters' in block ? block.chapters?.length ?? 0 : 0 });
    pickMedia(block.type, null, block.id);
  };
  /** A replacement's upload landed or was given up: say so when the file changed, and hand focus back. */
  const settleReplace = (blockId: string) => {
    const asked = replacing.current.get(blockId);
    if (!asked) return;
    replacing.current.delete(blockId);
    const now = currentDoc() ? findBlockById(currentDoc()!, blockId) : undefined;
    if (!now || !('src' in now) || now.src === asked.src) return;
    const dropped = Math.max(0, asked.chapters - ('chapters' in now ? now.chapters?.length ?? 0 : 0));
    mediaNotice.set({ text: jinshuText('@jinshu.editor.media.replaced', { dropped }), count: mediaNotice.value.count + 1 });
    if (selectedNonTextId.value === blockId) keysEpoch.set(keysEpoch.value + 1);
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

  /** `pressed`: the rendered text a tap landed on; the caret opens where it landed. */
  const focusBlock = (block: JinshuBlock, pressed?: ClickEvent['text']) => {
    if (readOnly) return;
    claimDock(dockKey);
    if (activeId.value && doc && activeId.value !== block.id) {
      const prev = doc.blocks.find(b => b.id === activeId.value);
      if (prev && isInlineTextBlock(prev)) commitActiveDraft(prev, draftText.value);
    }
    slashAfterId.set(null);
    slashQuery.set('');
    slashIndex.set(0);
    selectBlock(null);
    activeId.set(block.id);
    const text = shorthandOf(block, dialect);
    draftText.set(text);
    noteDraftBase(block.id, block, text);
    lastInput.delete(draftText);
    if (pressed && pressed.id === blockElementId(scope, block.id) && (block.type === 'paragraph' || block.type === 'heading')) {
      // The shown text drops the marks; the caret goes past as much shorthand as the runs before the tap write.
      const [before] = splitInlinesAt(block.runs, shownToInlineOffset(block.runs, pressed.offset));
      const head = inlinesToShorthand(before, dialect);
      let at = 0;
      while (at < head.length && head[at] === text[at]) at += 1;
      draftEditor.setSelection(at, at);
    }
    sendMsg({ t: 'focus', blockIds: [block.id] });
  };

  const blurActive = (block: JinshuBlock) => {
    commitActiveDraft(block, draftText.value);
    if (activeId.value === block.id) {
      activeId.set(null);
      sendMsg({ t: 'focus', blockIds: [] });
    }
  };

  // Commit on blur but keep the block active: a tap on the format bar blurs the field first.
  const commitOnBlur = (block: JinshuBlock) => commitActiveDraft(block, draftText.value);

  // Pasted or dropped files go in as media blocks the source uploads, where media is on.
  const takesFiles = !readOnly && liveState.takesFiles === true;
  // One file onto selected media replaces its file, when it is of the same kind; else the files go in after.
  const addFiles = (files: readonly PastedFile[], afterId: string | null) => {
    if (!takesFiles || files.length === 0) return;
    const cur = currentDoc();
    const held = cur && selectedNonTextId.value ? findBlockById(cur, selectedNonTextId.value) : undefined;
    const target = held && isMediaBlock(held) && files.length === 1 ? held : undefined;
    if (target) replacing.current.set(target.id, { src: target.src, chapters: 'chapters' in target ? target.chapters?.length ?? 0 : 0 });
    sendMsg({
      t: 'media',
      action: 'files',
      files: files.map(f => ({ path: f.path, type: f.type, ...(f.name !== undefined ? { name: f.name } : {}), size: f.size })),
      at: afterId ? { after: afterId } : { end: 'doc' },
      ...(target ? { replacingId: target.id } : {}),
    });
  };
  const dropOver = useLocal(false);

  const pickMedia = (kind: MediaKind, afterId: string | null, replacingId?: string) => {
    if (readOnly) return;
    sendMsg({ t: 'media', action: 'pick', kind, at: afterId ? { after: afterId } : { end: 'doc' }, ...(replacingId ? { replacingId } : {}) });
  };

  /**
   * A paste into the open text field. HTML, or plain text with line breaks, that reads as blocks splits
   * the block at the selection and goes in between, in one undo step; one paragraph with marks goes in
   * at the caret. Anything else, or a result the document refuses, is left to the field as typed text.
   */
  const pasteIntoTextBlock = (
    block: JinshuBlock,
    currentText: string,
    event: PasteEvent,
    handlers: {
      readonly place: (text: string, range: TextRange) => void;
      readonly open: (id: string, text: string, caret: number) => void;
      readonly close: () => void;
    },
  ) => {
    if (takesFiles && event.files.length > 0) {
      event.preventDefault();
      const cur = currentDoc();
      addFiles(event.files, (cur ? topLevelOf(block.id, cur) : null) ?? block.id);
      return;
    }
    if (block.type !== 'paragraph' && block.type !== 'heading') return;
    const html = event.plain ? undefined : event.html;
    const pasted = html ? htmlToBlocks(html, { format: docFormat }) : event.text.includes('\n') ? markdownToBlocks(event.text, { format: docFormat }) : [];
    if (pasted.length === 0) return;
    const single = pasted.length === 1 && pasted[0].type === 'paragraph' ? pasted[0] : null;
    // HTML that adds nothing to its text goes in as typed, so pasted shorthand still reads as marks.
    if (single && (!html || single.runs.every(r => isInlineRun(r) && Object.keys(r).length === 1))) return;

    const inHeading = block.type === 'heading';
    const parse = (text: string) => shorthandToInlines(text, { inHeading, existingAtoms: atomsIn(block.runs), ...dialect });
    const write = (runs: readonly Inline[]) => inlinesToShorthand(normalizeInlines(runs, { inHeading }), dialect);
    // Where the caret lands after `prefix` inside `whole`: their shared start, as a merged mark moves its closer.
    const caretAfter = (prefix: readonly Inline[], whole: string) => {
      const head = write(prefix);
      let at = 0;
      while (at < head.length && head[at] === whole[at]) at += 1;
      return at;
    };
    const [beforeText, afterText] = splitAt(currentText, event.selection, MARKS);
    const before = parse(beforeText);
    const after = parse(afterText);

    if (single) {
      const text = write([...before, ...single.runs, ...after]);
      const at = caretAfter([...before, ...single.runs], text);
      event.preventDefault();
      handlers.place(text, { start: at, end: at });
      return;
    }

    const own = (runs: readonly Inline[], id: string): JinshuBlock =>
      block.type === 'heading' ? { id, type: 'heading', level: block.level, runs: [...runs] } : { id, type: 'paragraph', runs: [...runs] };
    let rest: JinshuBlock[] = [...pasted];
    let first: JinshuBlock;
    if (rest[0].type === 'paragraph') {
      first = own([...before, ...rest[0].runs], block.id);
      rest = rest.slice(1);
    } else if (before.length === 0) {
      // Nothing before the caret: the first pasted block takes the place, and the id, of this one.
      first = { ...rest[0], id: block.id };
      rest = rest.slice(1);
    } else {
      first = own(before, block.id);
    }
    const placed = [first, ...rest];
    let caret: { readonly id: string; readonly prefix: readonly Inline[] } | null = null;
    const last = placed[placed.length - 1];
    if (after.length > 0 && last.type === 'paragraph' && placed.length > 1) {
      caret = { id: last.id, prefix: last.runs };
      placed[placed.length - 1] = { ...last, runs: [...last.runs, ...after] };
    } else if (after.length > 0) {
      const tail = paragraph([...after]);
      caret = { id: tail.id, prefix: [] };
      placed.push(tail);
    } else if (last.type === 'paragraph' || last.type === 'heading') {
      caret = { id: last.id, prefix: last.runs };
    }
    const ops: AnyJinshuOp[] = [{ op: 'replace', id: block.id, blocks: placed, noteWord: note('@jinshu.note.paste', { count: placed.length }) }];
    const from = currentDoc();
    if (!from || applyOps(from, ops, undefined, { format: docFormat }).problems.some(p => p.severity === 'error')) return;
    event.preventDefault();
    dispatchOps(ops);
    const landed = caret && placed.find(b => b.id === caret.id);
    if (!caret || !landed || (landed.type !== 'paragraph' && landed.type !== 'heading')) {
      handlers.close();
      return;
    }
    const text = shorthandOf(landed, dialect);
    const at = caretAfter(caret.prefix, text);
    handlers.open(landed.id, text, at);
  };

  const handlePaste = (block: JinshuBlock, event: PasteEvent) =>
    pasteIntoTextBlock(block, draftText.value, event, {
      place: (text, range) => placeDraft(block, text, range),
      open: (id, text, at) => {
        activeId.set(id);
        draftText.set(text);
        noteDraftBase(id, currentDoc()?.blocks.find(b => b.id === id) ?? null, text);
        draftEditor.setSelection(at, at);
        noteSelection(text, { start: at, end: at });
      },
      close: () => activeId.set(null),
    });

  /** The caret follows the paragraph into the block a line-start rule made of it, holding the text after the marker. */
  const openMade = (id: string, text: string) => {
    activeId.set(id);
    draftText.set('');
    opening.set({ id, text });
  };

  /**
   * The op that links the bare URL ending at `at` in `text`, the open field's shorthand for `block`;
   * null when there is none, it is code or a link already, or the format has no links.
   */
  const urlLinkOp = (block: JinshuBlock, text: string, at: number): AnyJinshuOp | null => {
    if ((block.type !== 'paragraph' && block.type !== 'heading') || !allows({ mark: 'link' })) return null;
    const url = urlEndingAt(text, at);
    if (!url) return null;
    const existingAtoms = atomsIn(block.runs);
    const runs = shorthandToInlines(text, { inHeading: block.type === 'heading', existingAtoms, ...dialect });
    const shown = text.slice(url.start, url.end);
    const sm = sourceMarks(text, dialect.dialect, { existingAtoms });
    let srcPos = 0;
    let projPos = 0;
    let from = -1;
    for (const seg of sm.segments) {
      const segSrcLen = seg.parts.reduce((sum, p) => sum + p.text.length, 0);
      if (seg.marks.math || seg.marks.atom) {
        if (url.start >= srcPos && url.start < srcPos + segSrcLen) return null;
        srcPos += segSrcLen;
        projPos += 1;
        continue;
      }
      for (const part of seg.parts) {
        const nextSrc = srcPos + part.text.length;
        if (!part.shorthand) {
          if (url.start >= srcPos && url.start <= nextSrc) {
            from = projPos + (url.start - srcPos);
            break;
          }
          projPos += part.text.length;
        }
        srcPos = nextSrc;
      }
      if (from >= 0) break;
    }
    const projection = inlinePlainProjection(runs);
    if (from < 0 || projection.slice(from, from + shown.length) !== shown) return null;
    const [inside] = splitInlinesAt(splitInlinesAt(runs, from)[1], shown.length);
    if (!inside.every(r => isInlineRun(r) && !r.code && !r.link)) return null;
    return { op: 'mark', target: { blockId: block.id }, from, to: from + shown.length, add: { link: url.href }, noteWord: note('@jinshu.note.link') };
  };

  /**
   * A space typed after a bare URL links it, as its own step after the typing: undo takes the link
   * off and keeps the text. True when it did.
   */
  const linkTyped = (block: JinshuBlock, before: string, next: string): boolean => {
    if (next.length !== before.length + 1) return false;
    let at = 0;
    while (at < before.length && before[at] === next[at]) at += 1;
    if (!/[ 　]/.test(next[at]) || next.slice(at + 1) !== before.slice(at)) return false;
    const op = urlLinkOp(block, next, at);
    if (!op) return false;
    dispatchOps(draftOps(block, next));
    dispatchOps([op]);
    const linked = currentDoc()?.blocks.find(b => b.id === block.id);
    if (!linked) return true;
    const text = shorthandOf(linked, dialect);
    // What follows the caret reads back as it was typed.
    const caret = Math.max(0, text.length - (next.length - at - 1));
    draftText.set(text);
    noteDraftBase(block.id, linked, text);
    lastInput.set(draftText, { id: block.id, text });
    draftEditor.setSelection(caret, caret);
    noteSelection(text, { start: caret, end: caret });
    if (liveState.autoSave) sendMsg({ t: 'typing' });
    return true;
  };

  const handleLiveInput = (block: JinshuBlock, next: string) => {
    const held = lastInput.get(draftText);
    const typedBefore = held?.id === block.id ? held.text : shorthandOf(block, dialect);
    lastInput.set(draftText, { id: block.id, text: next });
    if (block.type === 'paragraph' && next.startsWith('/')) {
      draftText.set(next);
      slashAfterId.set(block.id);
      slashQuery.set(next.slice(1).trim());
      slashIndex.set(0);
      return;
    }
    if (slashAfterId.value === block.id) {
      slashAfterId.set(null);
      slashQuery.set('');
      slashIndex.set(0);
    }

    if (block.type === 'paragraph') {
      // Matched on the marks as half-width; the words after a marker stay as typed.
      const { text: line, typed } = readLineStart(next);
      /** A rule's change, as its own step after the typing that made it: undo gives the marker back as text. */
      const ruleStep = (ops: readonly AnyJinshuOp[]) => {
        const typing = draftOps(block, next);
        if (typing.length > 0) dispatchOps(typing);
        dispatchOps(ops);
      };
      const hMatch = /^(#{1,4}) (.*)$/.exec(line);
      if (hMatch) {
        const level = hMatch[1].length as HeadingLevel;
        const rest = typed(hMatch[2]);
        ruleStep([
          { op: 'replace', id: block.id, blocks: [{ id: block.id, type: 'heading', level, runs: shorthandToInlines(rest, { inHeading: true, existingAtoms: atomsIn(block.runs), ...dialect }) }], noteWord: note('@jinshu.note.turnInto', { kind: 'heading', level }) },
        ]);
        draftText.set(rest);
        const turned = currentDoc()?.blocks.find(b => b.id === block.id) ?? null;
        noteDraftBase(block.id, turned, rest);
        lastInput.set(draftText, { id: block.id, text: rest });
        return;
      }
      const task = /^(?:- \[( |x|X)\] |\[\] )(.*)$/.exec(line);
      if (task) {
        const checked = task[1] === 'x' || task[1] === 'X';
        const rest = typed(task[2]);
        ruleStep([{ op: 'replace', id: block.id, blocks: [list('task', [listItem(rest, { checked })], { id: block.id })], noteWord: note('@jinshu.note.turnInto', { kind: 'task' }) }]);
        openMade(block.id, rest);
        return;
      }
      if (line.startsWith('- ') || line.startsWith('* ')) {
        const rest = typed(line.slice(2));
        ruleStep([{ op: 'replace', id: block.id, blocks: [list('bullet', [listItem(rest)], { id: block.id })], noteWord: note('@jinshu.note.turnInto', { kind: 'bullet' }) }]);
        openMade(block.id, rest);
        return;
      }
      const ordered = /^(\d{1,4})[.)] (.*)$/.exec(line);
      if (ordered) {
        const start = Number(ordered[1]);
        const rest = typed(ordered[2]);
        const blk = list('ordered', [listItem(rest)], { id: block.id, ...(start !== 1 ? { start } : {}) });
        ruleStep([{ op: 'replace', id: block.id, blocks: [blk], noteWord: note('@jinshu.note.turnInto', { kind: 'ordered' }) }]);
        openMade(block.id, rest);
        return;
      }
      if (line === '$$') {
        ruleStep([{ op: 'replace', id: block.id, blocks: [mathBlock('', { id: block.id })], noteWord: note('@jinshu.note.turnInto', { kind: 'math' }) }]);
        draftText.set('');
        return;
      }
      const alert = /^> \[!(note|tip|important|warning|caution)\] (.*)$/i.exec(line);
      if (alert) {
        const tone = ALERT_TONES[alert[1].toLowerCase()];
        const rest = typed(alert[2]);
        ruleStep([{ op: 'replace', id: block.id, blocks: [callout(tone, [paragraph(rest)], { id: block.id })], noteWord: note('@jinshu.note.turnInto', { kind: 'callout' }) }]);
        openMade(block.id, rest);
        return;
      }
      if (docFormat === 'json' && line.startsWith('!> ')) {
        const rest = typed(line.slice(3));
        ruleStep([{ op: 'replace', id: block.id, blocks: [fitFormat(callout('info', [paragraph(rest)], { id: block.id }))], noteWord: note('@jinshu.note.turnInto', { kind: 'callout' }) }]);
        openMade(block.id, rest);
        return;
      }
      // `> [!NOTE]` is typed one key at a time: wait while the text after `> ` could still become it.
      if (line.startsWith('> ') && !/^(?:\[(?:!\w*\]?)?)?$/.test(line.slice(2))) {
        const rest = typed(line.slice(2));
        ruleStep([{ op: 'replace', id: block.id, blocks: [quote([paragraph(rest)], { id: block.id })], noteWord: note('@jinshu.note.turnInto', { kind: 'quote' }) }]);
        openMade(block.id, rest);
        return;
      }
      if (line === '---') {
        const nextP = paragraph('');
        ruleStep([{ op: 'replace', id: block.id, blocks: [divider({ id: block.id }), nextP], noteWord: note('@jinshu.note.insert', { kind: 'divider' }) }]);
        activeId.set(nextP.id);
        draftText.set('');
        return;
      }
    }

    if (linkTyped(block, typedBefore, next)) return;
    draftText.set(next);
    if (liveState.autoSave) sendMsg({ t: 'typing' });
  };

  const insertBlockAt = (afterBlockId: string | null, input: BlockInput, replaceTarget = false) => {
    const blk = fitFormat(input);
    if (replaceTarget && afterBlockId) {
      dispatchOps([{ op: 'replace', id: afterBlockId, blocks: [blk], noteWord: note('@jinshu.note.turnInto', kindOf(blk)) }]);
      if (blk.type === 'paragraph' || blk.type === 'heading' || blk.type === 'math') {
        activeId.set(afterBlockId);
        draftText.set(blk.type === 'math' ? blk.latex : '');
      } else {
        activeId.set(null);
      }
    } else {
      const newId = newBlockId('b');
      const pos = afterBlockId && doc?.blocks.some(b => b.id === afterBlockId) ? { after: afterBlockId } : ({ end: 'doc' } as const);
      dispatchOps([{ op: 'insert', at: pos, blocks: [{ ...blk, id: newId }], noteWord: note('@jinshu.note.insert', kindOf(blk)) }]);
      revealInsertedBlock(newId);
      if (blk.type === 'paragraph' || blk.type === 'heading' || blk.type === 'math') {
        activeId.set(newId);
        draftText.set(blk.type === 'math' ? blk.latex : '');
      }
    }
    slashAfterId.set(null);
    slashQuery.set('');
    slashIndex.set(0);
  };

  const applySlashChoice = (targetBlockId: string, kind: string, replaceEmpty: boolean) => {
    // Opened with Mod+/ on a line with text: the line keeps its text, and the new block goes below.
    const target = replaceEmpty ? undefined : currentDoc()?.blocks.find(b => b.id === targetBlockId);
    if (target && activeId.value === targetBlockId && isInlineTextBlock(target)) commitActiveDraft(target, draftText.value);
    const media = SLASH_ITEMS.find(item => item.id === kind)?.media;
    if (media) {
      // The typed `/query` paragraph becomes the picked media; a canceled pick leaves it empty.
      if (replaceEmpty) draftText.set('');
      pickMedia(media, targetBlockId, replaceEmpty ? targetBlockId : undefined);
      slashAfterId.set(null);
      slashQuery.set('');
      slashIndex.set(0);
      activeId.set(null);
      return;
    }
    insertBlockAt(targetBlockId, makeBlockForSlash(kind, seed), replaceEmpty);
  };

  /** Notes where the caret is; the bar re-renders only when a selection starts or ends, or the marks around it change. */
  const noteSelection = (text: string, range: TextRange & { readonly line?: number; readonly lineCount?: number }) => {
    const id = activeId.value;
    selections.set(draftText, { id, start: range.start, end: range.end, line: range.line, lineCount: range.lineCount });
    const key = `${range.start < range.end ? 1 : 0}|${MARKS.filter(mark => markSpanAt(text, range, mark)).join(' ')}|${id ?? ''}`;
    if (caretMarks.value !== key) caretMarks.set(key);
  };
  const caretRange = (): TextRange => {
    const held = selections.get(draftText);
    const length = draftText.value.length;
    // Noted in another block, or before an edit shortened the text: the caret is taken to be at the end.
    return held && held.id === activeId.value && held.end <= length ? held : { start: length, end: length };
  };
  /** Puts new text in the open field with the selection where it belongs, and saves it; the field's undo takes it back in one step. */
  const placeDraft = (blk: JinshuBlock, text: string, range: TextRange) => {
    const span = changedSpan(draftText.value, text);
    if (span.start < span.end || span.text) draftEditor.replaceRange(span.start, span.end, span.text);
    draftEditor.setSelection(range.start, range.end);
    noteSelection(text, range);
    commitActiveDraft(blk, text);
  };
  const activeTextBlock = () => {
    const blk = doc && activeId.value ? doc.blocks.find(b => b.id === activeId.value) : undefined;
    return blk && (blk.type === 'paragraph' || blk.type === 'heading') ? blk : undefined;
  };

  /** The scroll's visible height, taken as the page's above the keyboard. */
  const typewriterSpan = () => Math.max(1, Math.round((env.viewport?.height ?? 0) - env.keyboard.height));
  /** Brings the caret's line to the middle of the scroll, once per line it moves to. */
  const centerCaretLine = (blockId: string, sel: { readonly line?: number; readonly lineCount?: number }) => {
    if (!props.typewriterMode || sel.line === undefined || !sel.lineCount) return;
    const at = `${blockId}|${sel.line}|${sel.lineCount}`;
    if (caretLineAt.current === at) return;
    caretLineAt.current = at;
    const middle = (fieldHeight.current * (sel.line + 0.5)) / sel.lineCount;
    const height = typewriterSpan();
    caretLineBox.set({ top: Math.round(middle - height / 2), height });
    reveal(`jinshu-${scope}-caret-line`, { block: 'start' });
  };

  /** The open field's caret, for the line it is on; null when it was noted in another block. */
  const heldCaret = () => {
    const held = selections.get(draftText);
    return held && held.id === activeId.value ? held : null;
  };
  /** Opens text block `id` holding `text`, the caret at `at`. */
  const openTextAt = (id: string, text: string, at: number) => {
    activeId.set(id);
    draftText.set(text);
    noteDraftBase(id, currentDoc()?.blocks.find(b => b.id === id) ?? null, text);
    lastInput.set(draftText, { id, text });
    const caret = Math.min(at, text.length);
    draftEditor.setSelection(caret, caret);
    noteSelection(text, { start: caret, end: caret });
    sendMsg({ t: 'focus', blockIds: [id] });
  };
  /** The turn-into menu's change from a key, the caret kept where it was. */
  const turnHere = (block: JinshuBlock, kind: string) => {
    if (currentTurnInto(block) === kind || !allows({ block: blockOfKind(kind) })) return;
    const { start, end } = caretRange();
    turnInto(block, kind);
    if (activeId.value !== block.id) return;
    const length = draftText.value.length;
    draftEditor.setSelection(Math.min(start, length), Math.min(end, length));
  };
  /**
   * Backspace at the start of a paragraph or heading: it joins the text block above in one step, the
   * caret at the join; an empty paragraph under a list goes, and the caret ends the list's last item.
   */
  const mergeUp = (block: JinshuBlock): boolean => {
    const cur = currentDoc();
    const idx = cur ? cur.blocks.findIndex(b => b.id === block.id) : -1;
    const prev = cur && idx > 0 ? cur.blocks[idx - 1] : undefined;
    if (!cur || !prev) return false;
    if (prev.type === 'list' && block.type === 'paragraph' && draftText.value === '') {
      const last = lastListItem(prev);
      if (!last) return false;
      dispatchOps([{ op: 'delete', id: block.id, noteWord: note('@jinshu.note.merge') }]);
      activeId.set(prev.id);
      draftText.set('');
      opening.set({ id: prev.id, text: inlinesToShorthand(last.runs, dialect), item: last.id });
      sendMsg({ t: 'focus', blockIds: [prev.id] });
      return true;
    }
    if (prev.type !== 'paragraph' && prev.type !== 'heading') return false;
    const ops: AnyJinshuOp[] = [...draftOps(block, draftText.value), { op: 'merge', id: block.id, noteWord: note('@jinshu.note.merge') }];
    const res = applyOps({ ...cur, blocks: [prev, block] }, ops, undefined, { format: docFormat });
    if (res.problems.some(p => p.severity === 'error')) return false;
    const text = shorthandOf(res.doc.blocks[0], dialect);
    dispatchOps(ops);
    openTextAt(prev.id, text, joinOffset(shorthandOf(prev, dialect), text));
    return true;
  };
  /** Mod+/: the slash menu, as `/` typed on an empty line opens it; elsewhere it opens below the line. */
  const toggleSlash = (block: JinshuBlock) => {
    if (slashAfterId.value === block.id) {
      if (draftText.value === '/') draftText.set('');
      slashAfterId.set(null);
      slashQuery.set('');
      return;
    }
    if (block.type === 'paragraph' && draftText.value === '') {
      handleLiveInput(block, '/');
      draftEditor.setSelection(1, 1);
      return;
    }
    slashAfterId.set(block.id);
    slashQuery.set('');
    slashIndex.set(0);
  };
  const nestedInline = (): InlineFieldHandle | null => {
    const h = inlineFieldRef.current;
    return h && activeId.value === h.id ? h : null;
  };

  /** Mod+K: the format bar's link panel, holding the selected words. */
  const openLink = () => {
    const nested = nestedInline();
    if ((!activeTextBlock() && !nested) || !allows({ mark: 'link' })) return;
    const text = nested ? nested.text() : draftText.value;
    const { start, end } = nested ? nested.range() : caretRange();
    if (start < end) linkLabel.set(text.slice(start, end).trim());
    linkPlace.set(!nested && env.pointer === 'fine' && start < end ? 'bubble' : 'toolbar');
    linkOpen.set(true);
  };

  const applyFormatButton = (mark: string) => {
    const nested = nestedInline();
    if (nested) {
      if (nested.inHeading && (mark === '**' || mark === '^' || mark === '~')) return;
      const next = toggleMarkAt(nested.text(), nested.range(), mark, seed.text);
      nested.place(next.text, next);
      nested.focus();
      return;
    }
    const blk = activeTextBlock();
    if (!blk) return;
    const next = toggleMarkAt(draftText.value, caretRange(), mark, seed.text);
    placeDraft(blk, next.text, next);
  };

  const insertInlineSnippet = (snippet: string) => {
    if (!doc) return;
    const nested = nestedInline();
    if (nested) {
      const { start, end } = nested.range();
      const text = nested.text();
      const caret = start + snippet.length;
      nested.place(text.slice(0, start) + snippet + text.slice(end), { start: caret, end: caret });
      nested.focus();
      return;
    }
    const blk = activeTextBlock();
    if (blk) {
      const { start, end } = caretRange();
      const text = draftText.value;
      const caret = start + snippet.length;
      placeDraft(blk, text.slice(0, start) + snippet + text.slice(end), { start: caret, end: caret });
      draftEditor.focus();
      return;
    }
    const nextP = paragraph(shorthandToInlines(snippet, dialect));
    dispatchOps([{ op: 'insert', at: { end: 'doc' }, blocks: [nextP], noteWord: note('@jinshu.note.insertText') }]);
  };

  const insertLink = (href: string, label: string) => {
    const nested = nestedInline();
    if (nested) {
      const next = linkAt(nested.text(), nested.range(), href, label);
      nested.place(next.text, next);
      nested.focus();
      return;
    }
    const blk = activeTextBlock();
    if (!blk) {
      insertInlineSnippet(`[${label || href}](${href})`);
      return;
    }
    const next = linkAt(draftText.value, caretRange(), href, label);
    placeDraft(blk, next.text, next);
    draftEditor.focus();
  };

  const listRef = useList();
  const openedAnchorRef = useRef<{ key: string | undefined; anchor?: { readonly index: number; readonly align: 'start' } } | null>(null);
  const blockCbMemo = useRef<BlockEditorCallbacks | null>(null);
  const latestRevisionRef = useRef<number | undefined>(undefined);
  latestRevisionRef.current = chan ? liveState.revision : undefined;
  const rowCtrlImplRef = useRef<EditorRowController | null>(null);
  const rowCtrlRef = useRef<EditorRowController | null>(null);
  const stableBlockCallbacks = stableCallbacks(opening, {
    getRevision: () => latestRevisionRef.current,
    dispatchOps,
    holdOpen(blockId: string, close: (() => void) | null, save?: () => void) {
      let held = openEditors.get(activeId);
      if (!held) openEditors.set(activeId, (held = new Map()));
      if (!close) {
        held.delete(blockId);
        return;
      }
      // An editor whose block left the document (deleted, undone, replaced) has nothing to save: it drops out.
      const map = held;
      const present = () => {
        if (holdsBlock(currentDoc(), blockId)) return true;
        map.delete(blockId);
        return false;
      };
      held.set(blockId, { close: () => void (present() && close()), save: () => void (present() && save?.()) });
    },
    holdInline(handle: InlineFieldHandle | null) {
      inlineFieldRef.current = handle;
    },
    holdDockBar(blockId: string, bar: (() => JSX.Element | null) | null) {
      if (bar) dockBars.current.set(blockId, bar);
      else dockBars.current.delete(blockId);
    },
    holdEntry(blockId: string, enter: ((childId: string) => void) | null) {
      if (enter) columnEntries.current.set(blockId, enter);
      else columnEntries.current.delete(blockId);
    },
    onInlineSelection(id: string, text: string, range: TextRange) {
      const key = `${range.start < range.end ? 1 : 0}|${MARKS.filter(mark => markSpanAt(text, range, mark)).join(' ')}|${id}`;
      if (caretMarks.value !== key) caretMarks.set(key);
    },
    onOpenLink: openLink,
    onPasteInColumn: pasteIntoTextBlock,
    onTyping() {
      openEditorTyped.set(true);
      if ((live.value as EditorLiveState).autoSave) sendMsg({ t: 'typing' });
    },
    onFocusBlock(blockId: string) {
      claimDock(dockKey);
      // Typing in another block ends the selection; a selected table's own cells keep it.
      if (selectedNonTextId.value !== null && selectedNonTextId.value !== blockId) selectBlock(null);
      if (opening.value?.id !== blockId) opening.set(null);
      activeId.set(blockId);
      sendMsg({ t: 'focus', blockIds: [blockId] });
    },
    onBlurBlock(blurredId?: string) {
      openEditorTyped.set(false);
      opening.set(null);
      const curId = activeId.value;
      const curDoc = currentDoc();
      const sameOwner =
        !blurredId ||
        curId === blurredId ||
        (curDoc !== null && curId !== null && topLevelOf(curId, curDoc) === (topLevelOf(blurredId, curDoc) ?? blurredId));
      if (sameOwner) {
        inlineFieldRef.current = null;
        activeId.set(null);
        sendMsg({ t: 'focus', blockIds: [] });
      }
    },
    onEditParagraph(blockId: string, text = '', caret = 0) {
      opening.set(null);
      openTextAt(blockId, text, caret);
    },
    onSelectBlock(blockId: string) {
      endEditing();
      selectBlock(blockId);
    },
  });
  const baseBlockCb = shallowMemoObject<BlockEditorCallbacks>(blockCbMemo, {
    idScope: scope,
    testScope: props['data-testid'],
    format: docFormat,
    ...stableBlockCallbacks,
  });

  const findOf = (query = findQuery.value, options = { matchCase: matchCase.value, regex: findRegex.value }) => findPattern(query, options);
  /** Makes match `at` current and scrolls its block into view. */
  const showHit = (hits: readonly FindHit[], at: number) => {
    findAt.set(at);
    if (hits[at]) revealBlock(hits[at].blockId);
  };
  /** Starts over at the first match of a changed search. */
  const restartFind = (query: string, options: { matchCase: boolean; regex: boolean }) => {
    const pattern = findOf(query, options);
    const cur = currentDoc();
    showHit(pattern && cur ? findHits(cur, pattern, 1) : [], 0);
  };
  /** Opens find holding the selected words, one line of plain text, with the field's text selected to type over. */
  const openFind = (withReplace: boolean) => {
    const open = activeTextBlock();
    const range = caretRange();
    const picked = open && range.end > range.start ? draftText.value.slice(range.start, range.end) : '';
    const query = picked !== '' && picked.length <= 200 && !picked.includes('\n') && !MARKS.some(mark => picked.includes(mark)) ? picked : findQuery.value;
    if (query !== findQuery.value) {
      findQuery.set(query);
      restartFind(query, { matchCase: matchCase.value, regex: findRegex.value });
    }
    if (withReplace) showReplace.set(true);
    showFind.set(true);
    findField.focus();
    findField.setSelection(0, query.length);
  };
  const stepFind = (by: 1 | -1) => {
    const pattern = findOf();
    const cur = currentDoc();
    const hits = pattern && cur ? findHits(cur, pattern, FIND_CAP) : [];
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
  // Open fields save first, so a replacement lands on what they hold and leaving them cannot write the old text back.
  const saveOpenFields = () => {
    closeOpenEditors();
    const open = activeTextBlock();
    if (open) commitActiveDraft(open, draftText.value);
    return open;
  };
  // The open field takes the replaced text.
  const refreshOpenField = (open: JinshuBlock | undefined) => {
    const after = open && currentDoc()?.blocks.find(b => b.id === open.id);
    if (after && activeId.value === after.id) {
      const nextText = shorthandOf(after, dialect);
      draftText.set(nextText);
      noteDraftBase(after.id, after, nextText);
    }
  };
  /** One op per field holding a match, each match taking `texts[i]`, as one batch: one undo step. */
  const replaceHits = (hits: readonly FindHit[], pattern: FindPattern) => {
    const noteWord = note('@jinshu.note.replace', { text: findQuery.value });
    const ops: AnyJinshuOp[] = [];
    for (let i = 0; i < hits.length; ) {
      let j = i;
      while (j < hits.length && hits[j].field === hits[i].field) j++;
      const group = hits.slice(i, j);
      ops.push({ ...fieldReplaceOp(group[0].field, group, replaceQuery.value, pattern, docFormat), noteWord });
      i = j;
    }
    if (ops.length > 0) dispatchOps(ops);
  };
  // The replacement is plain text taking the marks of the text it replaces.
  const runReplaceOne = () => {
    const pattern = findOf();
    if (!pattern?.ok) return;
    const open = saveOpenFields();
    const cur = currentDoc();
    const hits = cur ? findHits(cur, pattern, FIND_CAP) : [];
    if (hits.length === 0) return;
    const at = Math.min(findAt.value, hits.length - 1);
    const hit = hits[at];
    replaceHits([hit], pattern);
    refreshOpenField(open);
    // The next match is the one after the new text, so a replacement that matches again is not stepped on.
    const replacedLen = hit.field.mathId
      ? replacementFor(replaceQuery.value, hit.match, pattern).length
      : inlinePlainProjection(replacementInlines(hit.field, hit, replaceQuery.value, pattern, docFormat)).length;
    const end = hit.from + replacedLen;
    const after = currentDoc();
    const next = after ? findHits(after, pattern, FIND_CAP) : [];
    const inside = next.filter(h => sameTarget(h.field.target, hit.field.target) && h.from >= hit.from && h.from < end).length;
    showHit(next, at + inside < next.length ? at + inside : 0);
  };
  // Every match, uncapped, in one step.
  const runReplaceAll = () => {
    const pattern = findOf();
    if (!pattern?.ok) return;
    const open = saveOpenFields();
    const cur = currentDoc();
    if (!cur) return;
    replaceHits(findHits(cur, pattern), pattern);
    refreshOpenField(open);
    findAt.set(0);
  };

  /**
   * Adds a space between CJK and Latin text: in the open field's selection, in the selected block,
   * or else in the whole document, as one undo step. Code, inline code and link targets stay as they are.
   */
  const runSpaceCjk = () => {
    const blk = activeTextBlock();
    const range = blk ? caretRange() : null;
    if (blk && range && range.start < range.end) {
      const next = spaceCjkShorthand(draftText.value, range.start, range.end);
      if (next.count > 0) placeDraft(blk, next.text, next);
      return;
    }
    const open = saveOpenFields();
    const cur = currentDoc();
    if (!cur) return;
    const blocks = selectedNonTextId.value ? cur.blocks.filter(b => b.id === selectedNonTextId.value) : cur.blocks;
    const noteWord = note('@jinshu.note.spaceCjk');
    const ops: AnyJinshuOp[] = [];
    for (const top of blocks) {
      for (const field of textFields(top)) {
        if (!field.runs) continue;
        for (const { at, marks } of cjkSpaceInserts(field.runs).reverse()) ops.push({ op: 'text', target: field.target, from: at, to: at, insert: [{ ...marks, text: ' ' }], noteWord });
      }
    }
    if (ops.length > 0) dispatchOps(ops);
    refreshOpenField(open);
  };

  const renderCtxMemo = useRef<BlockRenderContext | null>(null);
  const coarseViewCtxMemo = useRef<BlockRenderContext | null>(null);
  const pressCtxMemo = useRef<BlockRenderContext | null>(null);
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
      if (held) scrollToInPage(held, id, scope, props.nav);
    },
    onFileClick: props.onFileClick,
    // A second press previews with a mouse; on touch, a selected image is already where it can be edited.
    onOpenImage: readOnly
      ? undefined
      : (blockId: string, details: { readonly clicks: number }) => {
          if (selectedNonTextId.value !== blockId) {
            endEditing();
            selectBlock(blockId);
          } else if (!isCoarse && details.clicks >= 2) previewId.set(blockId);
        },
    onPressMedia: (blockId: string) => {
      endEditing();
      selectBlock(blockId);
    },
    onUpdateCustomAttributes: readOnly
      ? undefined
      : (blockId: string, attributes: Record<string, unknown>) => {
          dispatchOps([{ op: 'update', id: blockId, attributes, noteWord: note('@jinshu.note.custom') }]);
        },
  });
  const renderCtx = shallowMemoObject<BlockRenderContext>(renderCtxMemo, {
    mode: readOnly ? 'view' : 'edit',
    idScope: scope,
    testScope: props['data-testid'],
    filePolicy: props.filePolicy ?? liveState.filePolicy,
    mediaPolicy: props.mediaPolicy,
    customBlocks: props.customBlocks,
    customInlines: props.customInlines,
    isSelectable: true,
    targetBlockId: props.nav?.state.targetBlockId,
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

  const activeBlock = doc && activeId.value ? doc.blocks.find(b => b.id === activeId.value) ?? null : null;
  const activeTopId = doc && activeId.value ? topLevelOf(activeId.value, doc) : null;
  const selectedTopId = doc && selectedNonTextId.value ? topLevelOf(selectedNonTextId.value, doc) ?? selectedNonTextId.value : null;
  const activeNestedInline = inlineFieldRef.current && inlineFieldRef.current.id === activeId.value ? inlineFieldRef.current : null;
  if (activeId.value || selectedNonTextId.value) lastWorked.set(activeId, (activeTopId ?? activeId.value ?? selectedNonTextId.value)!);
  const canFormatInline = Boolean((activeBlock && (activeBlock.type === 'paragraph' || activeBlock.type === 'heading')) || activeNestedInline !== null);
  const outlineHeadings = doc ? cachedOutline(doc) : [];

  const hasMedia = liveState.hasMedia === true;
  const uploads = liveState.uploads ?? NO_UPLOADS;
  const filteredSlash = slashAfterId.value === null
    ? []
    : SLASH_ITEMS.filter(item => {
        if (item.media && !hasMedia) return false;
        if (!allows({ block: blockOfKind(item.id) })) return false;
        const q = slashQuery.value.toLowerCase();
        return q === '' || blockTypeLabel(item.id).toLowerCase().includes(q) || item.keywords.includes(q);
      });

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
      foundAll = findHits(doc, findPat, FIND_CAP + 1);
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
  // An auto-saving document is saving whenever it has changes: no Save to press, unless saving failed or waits on a conflict.
  const fileMissing = sourceSave?.missing === true;
  const savesItself = liveState.autoSave === true && !fileMissing && saveStatus !== 'failed' && conflicts.length === 0;
  const saveLabel =
    saveStatus === 'saving' || (savesItself && hasChanges)
      ? jinshuText('@jinshu.editor.save.saving')
      : saveStatus === 'conflict'
        ? jinshuText('@jinshu.editor.save.conflict')
        : saveStatus === 'failed'
          ? jinshuText('@jinshu.editor.save.failed')
          : hasChanges
            ? jinshuText('@jinshu.editor.save.unsaved')
            : jinshuText('@jinshu.editor.save.saved');
  const saveAction = props.saveAction;
  const canSave = !!chan || saveAction !== undefined;
  // Anything but `saved` is a change. A conflict is settled in the review bar, not by saving again.
  // A missing file is settled in its notice: saving again cannot reach it.
  const saveControl = fileMissing ? (
    <view className={e.saved.base}>
      {!hasChanges && <vector aria-hidden paths={SAVED_PATH} viewBox={[0, 0, 16, 16]} className={e.saved.glyph} />}
      <text className={e.saved.label}>{saveLabel}</text>
    </view>
  ) : liveState.readOnly ? (
    <view className={e.saved.base}>
      <text className={e.saved.label}>{jinshuText('@jinshu.editor.save.readOnly')}</text>
      {liveState.canSaveAs && (
        <Button
          label={jinshuText('@jinshu.editor.saveAs')}
          size="sm"
          variant="ghost"
          onClick={() => sendMsg({ t: 'save', action: 'save-as' })}
        />
      )}
    </view>
  ) : !savesItself && hasChanges && saveStatus !== 'conflict' ? (
    <view className={e.saved.base}>
      {saveStatus === 'failed' && liveState.canSaveAs && (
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
        clickAction={() => {
          flushDrafts();
          if (chan) return sendMsg({ t: 'save', action: 'save' });
          return saveAction?.();
        }}
      />
    </view>
  ) : !hasChanges && env.sizeClass === 'compact' ? (
    // A phone's dock has no room for the word: the check carries it, so pill and status share one row.
    <view role="img" className={e.saved.base} aria-label={saveLabel}>
      <vector aria-hidden paths={SAVED_PATH} viewBox={[0, 0, 16, 16]} className={e.saved.glyph} />
    </view>
  ) : (
    <view className={e.saved.base}>
      {!hasChanges && <vector aria-hidden paths={SAVED_PATH} viewBox={[0, 0, 16, 16]} className={e.saved.glyph} />}
      <text className={e.saved.label}>{saveLabel}</text>
    </view>
  );

  // The gutter keeps its column while locked, so text never shifts when `readOnly` flips.
  const hasGutter = isDesktop;
  /** A block dropped among the others: the menu's move, so one undo step and an ordinary edit to the agent. */
  const reorderBlocks = readOnly || !doc ? undefined : ({ fromIndex: from, toIndex: to }: { fromIndex: number; toIndex: number }) => {
    const blocks = doc.blocks;
    const block = blocks[from];
    const target = blocks[to];
    if (!block || !target || from === to) return;
    dispatchOps([{ op: 'move', id: block.id, to: to < from ? { before: target.id } : { after: target.id }, noteWord: note(to < from ? '@jinshu.note.moveUp' : '@jinshu.note.moveDown') }]);
    movedTo.set({ place: to + 1, count: movedTo.value.count + 1 });
  };
  // Quiet, and left out on a phone, where the toolbar has no room for it.
  const wordCount = doc && isDesktop && tools.has('word-count') ? <text className={e.wordCount.base}>{jinshuText('@jinshu.editor.wordCount', { count: cachedWords(docKey, activeChannel ? liveState.revision : doc, doc) })}</text> : null;

  // AI suggestions grouped under anchor block
  const sugByBlock = new Map<string, Suggestion[]>();
  const unanchoredSugs: Suggestion[] = [];
  if (doc) {
    for (const sug of suggestions) {
      const anchor = suggestionAnchor(sug, doc);
      if (anchor) sugByBlock.set(anchor, [...(sugByBlock.get(anchor) ?? []), sug]);
      else unanchoredSugs.push(sug);
    }
  }
  const anchoredOrder = doc ? doc.blocks.filter(b => sugByBlock.has(b.id)).map(b => b.id) : [];

  // What needs the person, in one queue: conflicts, an agent's save request, then suggestions in document order.
  type QueueItem =
    | { readonly kind: 'conflict'; readonly id: string }
    | { readonly kind: 'save'; readonly origin: Origin; readonly summary?: string }
    | { readonly kind: 'suggestion'; readonly suggestion: Suggestion; readonly anchor: string | null };
  const queue: QueueItem[] = [
    ...conflicts.map(c => ({ kind: 'conflict' as const, id: c.id })),
    ...(saveRequest ? [{ kind: 'save' as const, origin: saveRequest.origin, ...(saveRequest.summary ? { summary: saveRequest.summary } : {}) }] : []),
    ...anchoredOrder.flatMap(anchor => (sugByBlock.get(anchor) ?? []).map(sug => ({ kind: 'suggestion' as const, suggestion: sug, anchor }))),
    ...unanchoredSugs.map(sug => ({ kind: 'suggestion' as const, suggestion: sug, anchor: null })),
  ];
  const queueIndex = queue.length === 0 ? 0 : Math.min(queueCursor.value, queue.length - 1);
  const queueItem = queue[queueIndex];
  const stepQueue = (step: number) => {
    const next = (queueIndex + step + queue.length) % queue.length;
    queueCursor.set(next);
    const item = queue[next];
    if (item.kind === 'suggestion' && item.anchor) reveal(`jinshu-${scope}-s-${item.anchor}`);
  };
  const answerSave = (accepted: boolean) => {
    live.set({ ...liveState, saveRequest: null });
    sendMsg({ t: 'save', action: accepted ? 'confirm-agent-save' : 'cancel-agent-save' });
  };

  // Blocks changed by every batch not yet dismissed or undone, by top-level block, are marked.
  const topLevelIds = (batches: readonly AgentBatch[]): string[] => {
    const ids = new Set<string>();
    if (doc) for (const batch of batches) for (const id of batch.blockIds) {
      const top = topLevelOf(id, doc);
      if (top) ids.add(top);
    }
    return doc ? doc.blocks.filter(b => ids.has(b.id)).map(b => b.id) : [];
  };
  const changedIds = topLevelIds(agentBatches);
  const changedIdSet = new Set(changedIds);
  // The bar is one batch, the latest: its count, View and Undo all mean that batch; dismissing it shows the one before.
  const latestBatch = agentBatches[agentBatches.length - 1];
  const latestOrder = latestBatch ? topLevelIds([latestBatch]) : [];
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
  const dropBatch = (batchId: string) =>
    live.set({ ...liveState, agentBatches: agentBatches.filter(b => b.batchId !== batchId) });
  const revealBlock = (blockId: string) => {
    if (virtualized) {
      const row = rowIndexOfBlock(blockId);
      if (row > 0) listRef.scrollToIndex(row);
      return;
    }
    reveal(`jinshu-${scope}-r-${blockId}`);
  };
  const revealInsertedBlock = (id: string) => {
    // dispatchOps has installed the new document. A list takes its request from
    // this handler, while a plain scroll must wait for the new row to lay out.
    if (virtualized) revealBlock(id);
    else revealing.set(id);
  };
  if (props.nav && virtualized) setNavJump(props.nav, revealBlock);
  // With a nav, View hides while every block of the change is already on screen.
  const isChangeShown = (shown: ReadonlySet<string> | undefined) => shown !== undefined && latestOrder.length > 0 && latestOrder.every(id => shown.has(id));
  const changeShown = isChangeShown(shownBlocks.get(changeCursor));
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
    if (props.nav && doc && outlineHeadings.length > 0) {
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
        props.nav.setActiveHeading(directHeading.id);
      } else if (visibleItems.length > 0) {
        const firstTop = topLevelOf(visibleItems[0].id, doc) ?? visibleItems[0].id;
        let lastSeen: string | null = outlineHeadings[0]?.id ?? null;
        for (const top of doc.blocks) {
          walkBlocks([top], b => {
            if (headingIds.has(b.id)) lastSeen = b.id;
          });
          if (top.id === firstTop) break;
        }
        props.nav.setActiveHeading(lastSeen);
      }
    }
  };
  if (props.nav) setNavReader(props.nav, 'editor', onBlocksShown);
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
          onClick={() => sendMsg(act.streamId ? { t: 'stream-abort', streamId: act.streamId } : { t: 'stop-agent', originId: act.origin.id })}
        />
      )}
    </view>
  );

  const renderSuggestionCard = (sug: Suggestion, block: JinshuBlock | undefined) => {
    const isStale = sug.kind === 'block' && sug.status === 'stale';
    let prefixCtx = '';
    let suffixCtx = '';
    let removed = '';
    let added = '';
    if (sug.kind === 'range') {
      const before = blockPlainText(block);
      prefixCtx = before.slice(Math.max(0, sug.from - 12), sug.from);
      if (sug.from > 12) prefixCtx = `…${prefixCtx}`;
      removed = before.slice(sug.from, sug.to);
      added = plainText(sug.insert);
      // What the two sides share is context, so only the change is struck and inserted.
      let head = 0;
      while (head < removed.length && head < added.length && removed[head] === added[head]) head++;
      let tail = 0;
      while (tail < removed.length - head && tail < added.length - head && removed[removed.length - 1 - tail] === added[added.length - 1 - tail]) tail++;
      const from = sug.from + head;
      const to = sug.to - tail;
      prefixCtx = before.slice(Math.max(0, from - 12), from);
      if (from > 12) prefixCtx = `…${prefixCtx}`;
      suffixCtx = before.slice(to, Math.min(before.length, to + 12));
      if (to + 12 < before.length) suffixCtx = `${suffixCtx}…`;
      removed = removed.slice(head, removed.length - tail);
      added = added.slice(head, added.length - tail);
    } else {
      for (const op of sug.ops) {
        if (op.op === 'edit') {
          removed += op.find;
          added += op.replace;
        } else if (op.op === 'replace' || op.op === 'insert') {
          added += (op.blocks ?? []).map(b => ('runs' in b && Array.isArray(b.runs) ? plainText(b.runs as never) : `[${b.type}]`)).join(' ');
          if (op.op === 'replace') removed += blockPlainText(block);
        } else if (op.op === 'delete') {
          removed += blockPlainText(block) || jinshuText('@jinshu.editor.suggestion.wholeBlock');
        }
      }
    }
    // Same text, other marks: show the new formatting itself rather than an empty diff.
    const isFormatOnly = sug.kind === 'range' && !removed && !added;
    const fallbackSummary = !removed && !added && !isFormatOnly;
    return (
      <view key={sug.id} className={e.suggestion.base}>
        <view className={e.suggestion.header}>
          <view className={e.suggestion.meta}>
            <Badge label={originName(sug.origin)} tone="info" size="sm" />
            {isStale && <Badge label={jinshuText('@jinshu.editor.suggestion.stale')} tone="warning" size="sm" />}
            <text className={e.suggestion.note}>{noteText(sug) ?? jinshuText('@jinshu.editor.suggestion.untitled')}</text>
          </view>
          <view className={e.suggestion.actions}>
            {!isStale && <Button label={jinshuText('@jinshu.editor.suggestion.accept')} size="sm" variant="tonal" onClick={() => sendMsg({ t: 'review', action: 'accept', suggestionId: sug.id })} />}
            <Button label={jinshuText('@jinshu.editor.suggestion.reject')} size="sm" variant="ghost" onClick={() => sendMsg({ t: 'review', action: 'reject', suggestionId: sug.id })} />
          </view>
        </view>
        {isFormatOnly && sug.kind === 'range' ? (
          <view className={e.suggestion.formatOnly}>
            <text className={e.suggestion.formatLabel}>{jinshuText('@jinshu.editor.suggestion.formatOnly')}</text>
            <text className={e.suggestion.diff}>{renderInlineRuns(sug.insert, { blockId: sug.block })}</text>
          </view>
        ) : fallbackSummary ? (
          <text className={e.suggestion.summary}>{suggestionSummary(sug)}</text>
        ) : (
          <text className={e.suggestion.diff}>
            {prefixCtx && <span className={e.suggestion.context}>{prefixCtx}</span>}
            {removed && <span className={e.suggestion.removed}>{removed}</span>}
            {removed && added ? ' ' : ''}
            {added && <span className={e.suggestion.added}>{added}</span>}
            {suffixCtx && <span className={e.suggestion.context}>{suffixCtx}</span>}
          </text>
        )}
      </view>
    );
  };

  const sourceState = source.value;
  const inBlockMode = sourceState === null;
  const turnIntoValue = currentTurnInto(activeBlock);
  const canTurnInto = inBlockMode && doc !== null && (activeBlock === null || turnIntoValue !== null);
  const turnIntoLabel = blockTypeLabel(TURN_INTO.find(t => t.id === turnIntoValue)?.id ?? 'paragraph');
  const turnIntoKinds = TURN_INTO.filter(t => allows({ block: blockOfKind(t.id) }));
  /** The turn-into choices for `block`: one that would lose content is shown disabled, saying so. */
  const turnIntoEntries = (block: JinshuBlock, current: string | null, withCurrent: boolean) => {
    const typed = block.id === activeId.value ? draftOps(block, draftText.value) : [];
    return turnIntoKinds
      .filter(t => withCurrent || t.id !== current)
      .map(t => {
        const isCurrent = t.id === current;
        const blocked = !isCurrent && turnIntoPlan(block, t.id, typed) === null;
        return {
          id: `turn-${t.id}`,
          label: blockTypeLabel(t.id),
          ...(isCurrent ? { icon: 'check' as const } : {}),
          ...(blocked ? { disabled: true, description: jinshuText('@jinshu.editor.format.turnIntoLoses') } : {}),
          onClick: () => {
            if (!isCurrent) turnInto(block, t.id);
          },
        };
      });
  };
  const buildTurnIntoItems = (): MenuEntry[] =>
    !canTurnInto
      ? []
      : activeBlock
        ? turnIntoEntries(activeBlock, turnIntoValue, true)
        : turnIntoKinds.map(t => ({
            id: `turn-${t.id}`,
            label: blockTypeLabel(t.id),
            onClick: () => quickInsert(t.id),
          }));

  const [spanNoted, marksHere, markedIn] = caretMarks.value.split('|');
  const isHere = markedIn === (activeId.value ?? '');
  const onMarks = new Set(isHere ? marksHere?.split(' ') : []);
  const markButton = (icon: IconButtonProps['icon'], label: string, mark: string, tip: 'top' | 'bottom' = 'top') => (
    <Tooltip content={label} placement={tip}>
      <ToggleButton
        label={label}
        icon={icon}
        labelHidden
        variant="ghost"
        size="sm"
        disabled={!inBlockMode || !canFormatInline}
        value={inBlockMode && canFormatInline && onMarks.has(mark)}
        keepFocus
        onChange={() => applyFormatButton(mark)}
      />
    </Tooltip>
  );

  // Like a line-start rule: an empty line becomes the block, else it goes below; text blocks open empty.
  const workedId = lastWorked.get(activeId);
  const resolvedWorkedTop = workedId && doc ? topLevelOf(workedId, doc) : null;
  const insertAfter = activeTopId ?? resolvedWorkedTop;
  // A toolbar press leaves focus where it was: an open block saves and closes before the insert.
  const closeOpenEditors = () => {
    const held = openEditors.get(activeId);
    if (!held) return;
    for (const [blockId, { close }] of [...held]) {
      held.delete(blockId);
      try {
        close();
      } catch {
        // Its block left the document since it opened; nothing is left to save.
      }
    }
  };
  const quickInsert = (kind: string, afterOverride?: string | null, size?: { rows: number; columns: number }) => {
    if (isCoarse && kind === 'table' && !size) {
      tableOpen.set(true);
      return;
    }
    const targetAfter = afterOverride !== undefined ? afterOverride : insertAfter;
    closeOpenEditors();
    if (kind === 'image' || kind === 'video' || kind === 'audio' || kind === 'file') {
      pickMedia(kind, targetAfter);
      return;
    }
    const at = afterOverride === undefined ? activeBlock : null;
    const lineEmpty = at?.type === 'paragraph' && draftText.value.trim() === '';
    if (at && isInlineTextBlock(at) && !lineEmpty) commitActiveDraft(at, draftText.value);
    const made: BlockInput =
      kind === 'paragraph' ? paragraph('')
      : kind === 'bullet' ? list('bullet', [listItem('')])
      : kind === 'ordered' ? list('ordered', [listItem('')])
      : kind === 'task' ? list('task', [listItem('', { checked: false })])
      : kind === 'quote' ? quote([paragraph('')])
      : kind === 'callout' ? callout('info', [paragraph('')])
      : kind === 'code' ? codeBlock('', { language: 'text' })
      : makeBlockForSlash(kind, seed, size?.rows, size?.columns);
    const id = lineEmpty && at ? at.id : newBlockId('b');
    const blk = { ...fitFormat(made), id } as BlockInput;
    dispatchOps([
      lineEmpty
        ? { op: 'replace', id, blocks: [blk], noteWord: note('@jinshu.note.turnInto', kindOf(blk)) }
        : { op: 'insert', at: targetAfter ? { after: targetAfter } : { end: 'doc' }, blocks: [blk], noteWord: note('@jinshu.note.insert', kindOf(blk)) },
    ]);
    revealInsertedBlock(id);
    if (blk.type === 'paragraph' || blk.type === 'heading' || blk.type === 'math') {
      activeId.set(id);
      draftText.set(blk.type === 'math' ? blk.latex : '');
    } else if (blk.type === 'list' || blk.type === 'quote' || blk.type === 'callout' || blk.type === 'code') {
      openMade(id, '');
    } else {
      activeId.set(null);
      if (isCoarse && blk.type === 'table') selectBlock(id);
    }
  };

  const insertPanel = (key: string, afterOverride?: string | null) => (
    <InsertBlockPanel
      nameKey={key}
      hasMedia={hasMedia}
      allows={kind => allows({ block: blockOfKind(kind) })}
      onPickBlock={kind => {
        quickInsert(kind, afterOverride);
        gutterAddId.set(null);
        popEpoch.set(popEpoch.value + 1);
      }}
      onPickMedia={kind => {
        pickMedia(kind, afterOverride !== undefined ? afterOverride : insertAfter);
        gutterAddId.set(null);
        popEpoch.set(popEpoch.value + 1);
      }}
      onPickTable={(rows, cols) => {
        const at = afterOverride === undefined ? activeBlock : null;
        const lineEmpty = at?.type === 'paragraph' && draftText.value.trim() === '';
        if (at && isInlineTextBlock(at) && !lineEmpty) commitActiveDraft(at, draftText.value);
        closeOpenEditors();
        insertBlockAt(
          afterOverride !== undefined ? afterOverride : (lineEmpty && at ? at.id : insertAfter),
          makeBlockForSlash('table', seed, rows, cols),
          lineEmpty && Boolean(at),
        );
        gutterAddId.set(null);
        popEpoch.set(popEpoch.value + 1);
      }}
    />
  );

  const buildQuickInserts = () =>
    QUICK_INSERTS.filter(item => (item.id !== 'image' || hasMedia) && allows({ block: blockOfKind(item.id) })).map(item => {
      const label = jinshuText('@jinshu.editor.insert.quick', { kind: blockTypeLabel(item.id) });
      const pickSize = item.id === 'table' && !isCoarse;
      const trigger = (
        <Tooltip key={item.id} content={label} placement="top">
          <IconButton
            label={label}
            icon={item.icon}
            size="sm"
            disabled={!inBlockMode}
            onClick={pickSize ? undefined : () => quickInsert(item.id)}
            data-testid={props['data-testid'] && `${props['data-testid']}-quick-${item.id}`}
          />
        </Tooltip>
      );
      if (!pickSize) return trigger;
      return (
        <Popover
          key={`table-${popEpoch.value}`}
          label={label}
          placement="top"
          content={<DesktopTablePicker onInsert={(rows, columns) => {
            quickInsert('table', undefined, { rows, columns });
            popEpoch.set(popEpoch.value + 1);
          }} />}
        >
          {trigger}
        </Popover>
      );
    });

  const linkPopover = (place: 'toolbar' | 'bubble') => (
    <Popover
      key={`link-pop-${place}-${popEpoch.value}`}
      placement="top"
      open={linkOpen.value && linkPlace.value === place}
      onOpenChange={open => {
        const nested = nestedInline();
        const text = nested ? nested.text() : draftText.value;
        const { start, end } = nested ? nested.range() : caretRange();
        if (open && start < end) linkLabel.set(text.slice(start, end).trim());
        if (open) linkPlace.set(place);
        linkOpen.set(open);
      }}
      title={jinshuText('@jinshu.editor.link.title')}
      content={
        <view className={e.link.base}>
          <input
            aria-label={jinshuText('@jinshu.editor.link.text')}
            value={linkLabel.value}
            placeholder={jinshuText('@jinshu.editor.link.textPlaceholder')}
            onChange={v => linkLabel.set(v)}
            className={e.link.text}
          />
          <input
            aria-label={jinshuText('@jinshu.editor.link.address')}
            value={linkHref.value}
            placeholder={jinshuText('@jinshu.editor.link.addressPlaceholder')}
            onChange={v => linkHref.set(v)}
            className={e.link.href}
          />
          {outlineHeadings.length > 0 && (
            <view className={e.link.sections}>
              <text className={e.link.sectionsTitle}>{jinshuText('@jinshu.editor.link.sections')}</text>
              <view className={e.link.sectionList}>
                {outlineHeadings.slice(0, 6).map(headingItem => (
                  <button
                    key={headingItem.id}
                    onClick={() => {
                      if (!linkLabel.value) linkLabel.set(headingItem.label);
                      linkHref.set(`#${headingItem.id}`);
                    }}
                    className={cx(e.link.section, linkHref.value === `#${headingItem.id}` && e.link.sectionSelected)}
                  >
                    <text className={e.link.sectionText}>{headingItem.label}</text>
                  </button>
                ))}
              </view>
            </view>
          )}
          <view className={e.link.actions}>
            <Button
              label={jinshuText('@jinshu.editor.insert')}
              size="sm"
              variant="primary"
              disabled={!linkHref.value.trim() || linkHref.value.trim() === 'https://'}
              onClick={() => {
                insertLink(linkHref.value.trim(), linkLabel.value.trim());
                linkLabel.set('');
                linkHref.set('https://');
                linkOpen.set(false);
                popEpoch.set(popEpoch.value + 1);
              }}
            />
          </view>
        </view>
      }
    >
      <Tooltip content={jinshuText('@jinshu.editor.link.title')} placement="top"><IconButton
        label={jinshuText('@jinshu.editor.link.title')}
        icon="link"
        size="sm"
        disabled={!inBlockMode || !canFormatInline}
        disabledMessage={jinshuText('@jinshu.editor.link.needsText')}
      /></Tooltip>
    </Popover>
  );

  const mathPopover = (place: string) => (
    <Popover
      key={`math-pop-${place}-${popEpoch.value}`}
      placement="top"
      onOpenChange={open => {
        const { start, end } = caretRange();
        if (open && start < end) mathDraft.set(draftText.value.slice(start, end).trim());
      }}
      title={blockTypeLabel('math')}
      content={
        <view className={e.math.base}>
          <view className={e.math.preview}>
            <MathFormulaView latex={mathDraft.value || 'E = mc^2'} />
          </view>
          <textarea
            aria-label={jinshuText('@jinshu.editor.math.source')}
            value={mathDraft.value}
            rows={2}
            maxRows={5}
            placeholder={jinshuText('@jinshu.editor.math.sourcePlaceholder', { example: '\\frac{a}{b}' })}
            onChange={v => mathDraft.set(v)}
            className={e.math.source}
          />
          <view className={e.math.actions}>
            <Button
              label={jinshuText('@jinshu.editor.math.inline')}
              size="sm"
              variant="secondary"
              disabled={!canFormatInline || !allows({ mark: 'math' })}
              onClick={() => {
                if (mathDraft.value.trim()) insertInlineSnippet(`$${mathDraft.value.trim()}$`);
                popEpoch.set(popEpoch.value + 1);
              }}
            />
            <Button
              label={jinshuText('@jinshu.editor.math.block')}
              size="sm"
              variant="primary"
              onClick={() => {
                insertBlockAt(activeBlock?.id ?? insertAfter, mathBlock(mathDraft.value.trim() || 'E = mc^2'));
                popEpoch.set(popEpoch.value + 1);
              }}
            />
          </view>
        </view>
      }
    >
      <Tooltip content={blockTypeLabel('math')} placement="top"><IconButton label={blockTypeLabel('math')} icon={'formula'} size="sm" disabled={!inBlockMode} /></Tooltip>
    </Popover>
  );

  /** Block type and inline marks in the bottom pill (matching `[🖼 ⊞ | Paragraph ▾ | B I <> S … | +]`). */
  const buildFormatControls = () => (
    <>
      <Menu label={jinshuText('@jinshu.editor.format.turnInto')} placement="top" size="sm" items={buildTurnIntoItems()}>
        <Button label={turnIntoLabel} endIcon="chevron-down" size="sm" variant="ghost" disabled={!canTurnInto} data-testid={props['data-testid'] && `${props['data-testid']}-turn-into`} />
      </Menu>
      <ToolbarSep />
      {allows({ mark: 'bold' }) && markButton('bold', jinshuText('@jinshu.editor.format.bold'), '**')}
      {allows({ mark: 'italic' }) && markButton('italic', jinshuText('@jinshu.editor.format.italic'), '*')}
      {allows({ mark: 'code' }) && markButton('code', jinshuText('@jinshu.editor.format.code'), '`')}
      {allows({ mark: 'strike' }) && markButton('strikethrough', jinshuText('@jinshu.editor.format.strike'), '~~')}
      {allows({ mark: 'underline' }) && markButton('underline', jinshuText('@jinshu.editor.format.underline'), '++')}
      {allows({ mark: 'highlight' }) && markButton('highlight', jinshuText('@jinshu.editor.format.highlight'), '==')}
      {allows({ mark: 'link' }) && linkPopover('toolbar')}
      {allows({ mark: 'script' }) && markButton('superscript', jinshuText('@jinshu.editor.format.superscript'), '^')}
      {allows({ mark: 'script' }) && markButton('subscript', jinshuText('@jinshu.editor.format.subscript'), '~')}
      {mathPopover('toolbar')}
    </>
  );

  // On a fine pointer the marks also float beside the selected words; touch keeps its own selection menu.
  const renderBubbleBar = (): Child => {
    if (env.pointer !== 'fine' || readOnly || !inBlockMode || !canFormatInline) return null;
    const [curSpan, curMarks, curMarkedIn] = caretMarks.value.split('|');
    const curIsHere = curMarkedIn === (activeId.value ?? '');
    const isLinkBubble = linkOpen.value && linkPlace.value === 'bubble';
    if (!curIsHere || (curSpan !== '1' && !isLinkBubble)) return null;
    const bubbleMarks = new Set(curMarks ? curMarks.split(' ') : []);
    const bubbleMarkButton = (icon: IconButtonProps['icon'], label: string, mark: string) => (
      <Tooltip content={label} placement="bottom">
        <ToggleButton
          label={label}
          icon={icon}
          labelHidden
          variant="ghost"
          size="sm"
          disabled={!inBlockMode || !canFormatInline}
          value={inBlockMode && canFormatInline && bubbleMarks.has(mark)}
          keepFocus
          onChange={() => applyFormatButton(mark)}
        />
      </Tooltip>
    );
    return (
      <popover
        id={`${fieldId}-format`}
        mode="manual"
        open
        anchor={`${fieldId}:selection`}
        autoFocus={false}
        style={{ positionArea: 'top' }}
        className={e.bubbleBar.panel}
      >
        <view role="toolbar" aria-label={jinshuText('@jinshu.editor.format.toolbar')} className={e.bubbleBar.base} data-testid={props['data-testid'] && `${props['data-testid']}-format-bubble`}>
          {allows({ mark: 'bold' }) && bubbleMarkButton('bold', jinshuText('@jinshu.editor.format.bold'), '**')}
          {allows({ mark: 'italic' }) && bubbleMarkButton('italic', jinshuText('@jinshu.editor.format.italic'), '*')}
          {allows({ mark: 'code' }) && bubbleMarkButton('code', jinshuText('@jinshu.editor.format.code'), '`')}
          {allows({ mark: 'strike' }) && bubbleMarkButton('strikethrough', jinshuText('@jinshu.editor.format.strike'), '~~')}
          {allows({ mark: 'underline' }) && bubbleMarkButton('underline', jinshuText('@jinshu.editor.format.underline'), '++')}
          {allows({ mark: 'highlight' }) && bubbleMarkButton('highlight', jinshuText('@jinshu.editor.format.highlight'), '==')}
          {allows({ mark: 'link' }) && linkPopover('bubble')}
          {allows({ mark: 'script' }) && bubbleMarkButton('superscript', jinshuText('@jinshu.editor.format.superscript'), '^')}
          {allows({ mark: 'script' }) && bubbleMarkButton('subscript', jinshuText('@jinshu.editor.format.subscript'), '~')}
        </view>
      </popover>
    );
  };

  const endEditing = () => {
    if (activeBlock) blurActive(activeBlock);
    else activeId.set(null);
  };

  const needsSourceCheck = doc !== null && docFormat === 'json' && (tools.has('source') || sourceState !== null);
  const profileProblems = needsSourceCheck && doc ? cachedMarkdownProfileErrors(doc) : [];
  const canSource = doc !== null && !readOnly && profileProblems.length === 0;
  const enterSource = () => {
    if (!doc) return;
    closeOpenEditors();
    endEditing();
    flushDrafts();
    selectBlock(null);
    const latest = currentDoc() ?? doc;
    // A Markdown file comes from the source, as written: untouched blocks keep their bytes.
    if (activeChannel && docFormat === 'markdown') {
      source.set({ text: '', entered: latest, enteredText: '', base: liveState.revision, fetching: true });
      sendMsg({ t: 'file' });
      return;
    }
    const text = documentToMarkdown(latest).text;
    source.set({ text, entered: latest, enteredText: text, base: liveState.revision });
  };
  /** Parses the text against the document it started from and sends only the blocks the person changed, as one batch. */
  const leaveSource = (acceptWarnings = false) => {
    const cur = source.value;
    if (!cur) return;
    if (cur.fetching || cur.text === cur.enteredText) {
      source.set(null);
      return;
    }
    // A JSON document's non-empty title went out as the leading heading; an empty title must not swallow a body H1.
    const read = markdownToDocument(cur.text, { previous: cur.entered, ...(docFormat === 'json' && Boolean(cur.entered.title?.trim()) ? { title: 'leading-heading' as const } : {}) });
    if (read.problems.length > 0 && !acceptWarnings) {
      source.set({ ...cur, warnings: formatWordsWith(read.problems, jinshuText), warningCount: read.problems.length, refused: undefined });
      return;
    }
    const ops = sourceEditOps(cur.entered, read.doc);
    if (ops.length === 0) {
      source.set(null);
      return;
    }
    const pending = dispatchOps([{ ...ops[0], noteWord: note('@jinshu.note.source') }, ...ops.slice(1)], cur.base);
    source.set(pending ? { ...cur, warnings: undefined, refused: undefined, pending } : null);
  };
  const previewed = doc && previewId.value ? findBlockById(doc, previewId.value) : undefined;
  const previewImage = previewed?.type === 'image' ? previewed : undefined;
  // From the focus itself, not the field handle the child registers a render later: the keyboard
  // bar is whole in the render the focus causes, so the field's reveal clears all of it.
  const nestedTextOwner = (() => {
    if (!doc || activeBlock || !activeId.value || !activeTopId || activeTopId === activeId.value) return null;
    if (doc.blocks.find(b => b.id === activeTopId)?.type !== 'columns') return null;
    const child = findBlockById(doc, activeId.value);
    return child && (child.type === 'paragraph' || child.type === 'heading') ? activeTopId : null;
  })();
  const isEditingText = !readOnly && ((activeBlock !== null && isInlineTextBlock(activeBlock) && activeBlock.type !== 'math') || activeNestedInline !== null || nestedTextOwner !== null);
  const isKeyboardBar = !isDesktop && isEditingText;
  // The open column child's bar, above the formatting it shares the keyboard bar with.
  const nestedBar = isKeyboardBar && nestedTextOwner ? dockBars.current.get(nestedTextOwner)?.() ?? null : null;
  const selectedBlock = doc && selectedNonTextId.value && !readOnly ? findBlockById(doc, selectedNonTextId.value) ?? null : null;
  const dockedSelection = isCoarse && floatsDock && !isKeyboardBar ? selectedBlock : null;
  // Back on a phone steps out of the selection, as Escape does with a keyboard.
  useBackHandler(leaveSelection, { enabled: isCoarse && selectedBlock !== null });
  const isMobileDock = !isWide && stickyToolbar && floatsDock && !props.scrollable;
  const showFormatInPill = isWide || isEditingText;
  // Fixed offsets already start above the keyboard. Only bleed into the safe area while it is hidden.
  const dockBleed = env.keyboard.height > 0 ? 0 : env.safeArea.bottom;
  // Why the stored file is not saving, or that it was reloaded; a conflict speaks in the queue instead.
  // No document to show: the channel closed before one arrived. A file that is gone says so in its place.
  const unavailable = doc === null && Boolean(chan?.error);
  const missingInPlace = unavailable ? missingFileOf(chan?.error) : undefined;
  const fileNotice: { readonly title: string; readonly detail?: string; readonly missing?: true } | null = sourceSave?.missing
    ? sourceSave.missingReason === 'access-revoked'
      ? { title: jinshuText('@jinshu.editor.file.revoked'), detail: jinshuText('@jinshu.editor.file.revoked.detail'), missing: true }
      : { title: jinshuText('@jinshu.editor.file.missing'), detail: jinshuText('@jinshu.editor.file.missing.detail'), missing: true }
    : saveStatus === 'failed' && sourceSave?.saveError
      ? { title: jinshuText(sourceSave.checkFailed ? '@jinshu.editor.file.checkFailed' : '@jinshu.editor.file.saveFailed'), detail: sourceSave.saveError }
      : reloaded.value
        ? { title: jinshuText('@jinshu.editor.file.reloaded') }
        : null;
  const hasTopNotices = (!readOnly && showFind.value) || Boolean(latestBatch) || topMarks.length > 0 || Boolean(queueItem) || Boolean(refused.value) || fileNotice !== null;

  const barOverflows = barWidths.value.row > barWidths.value.frame + 0.5;
  const barUnder = !barOverflows ? undefined : barEdges.value.start ? 'end' : barEdges.value.end ? 'start' : 'both';
  const rendersToolbarPill = !readOnly && (floatsDock || isKeyboardBar);
  const quickInserts = rendersToolbarPill && showFormatInPill ? buildQuickInserts() : [];
  const barJump = (edge: 'start' | 'end') => {
    if (barUnder !== edge && barUnder !== 'both') return null;
    const label = jinshuText(edge === 'start' ? '@jinshu.editor.toolbarStart' : '@jinshu.editor.toolbarEnd');
    return (
      <Tooltip content={label} placement="top">
        <IconButton label={label} icon={edge === 'start' ? 'chevron-start' : 'chevron-end'} size="sm"
          onClick={() => reveal(`${fieldId}-tools-${edge}`)} />
      </Tooltip>
    );
  };
  const toolbarPill = rendersToolbarPill && (
    <view
      role="toolbar"
      aria-label={jinshuText('@jinshu.editor.toolbar')}
      className={isKeyboardBar ? e.toolbar.keyboard : e.toolbar.base}
    >
      {barJump('start')}
      <scroll
        className={e.toolbarScroll.base}
        scrollEdgeAction={({ edge, at }) => barEdges.set({ ...barEdges.value, [edge]: at })}
        onLayout={({ width }) => { if (width !== barWidths.value.frame) barWidths.set({ ...barWidths.value, frame: width }); }}
      >
        <view className={e.toolbarRow.base} onLayout={({ width }) => { if (width !== barWidths.value.row) barWidths.set({ ...barWidths.value, row: width }); }}>
          <view id={`${fieldId}-tools-start`} aria-hidden className={e.toolbarRow.marker} />
          {chan && (
            <>
              <Tooltip content={jinshuText('@jinshu.editor.undo')} placement="top"><IconButton label={jinshuText('@jinshu.editor.undo')} icon="undo" size="sm" disabled={!liveState.canUndo} onClick={() => { if (hasOpenDraft) flushDrafts(); sendMsg({ t: 'history', action: 'undo' }); }} /></Tooltip>
              <Tooltip content={jinshuText('@jinshu.editor.redo')} placement="top"><IconButton label={jinshuText('@jinshu.editor.redo')} icon="redo" size="sm" disabled={!liveState.canRedo} onClick={() => { if (hasOpenDraft) flushDrafts(); sendMsg({ t: 'history', action: 'redo' }); }} /></Tooltip>
              <ToolbarSep />
            </>
          )}
          {showFormatInPill && quickInserts.length > 0 && (
            <>
              {quickInserts}
              <ToolbarSep />
            </>
          )}
          {showFormatInPill && (
            <>
              {buildFormatControls()}
              <ToolbarSep />
            </>
          )}
          <Popover key={`add-pop-${popEpoch.value}`} label={jinshuText('@jinshu.editor.insert')} placement="top" panelClassName={e.insertPanel.panel} content={insertPanel(`bar-${docKey}`)}>
            <Tooltip content={jinshuText('@jinshu.editor.insert')} placement="top"><IconButton label={jinshuText('@jinshu.editor.insert')} icon="add" size="sm" disabled={!inBlockMode} data-testid={props['data-testid'] && `${props['data-testid']}-toolbar-add`} /></Tooltip>
          </Popover>
          <view id={`${fieldId}-tools-end`} aria-hidden className={e.toolbarRow.marker} />
        </view>
      </scroll>
      {barJump('end')}
    </view>
  );

  /** The selected block's More menu: what its bar has no room for. */
  const selectionMore = (block: JinshuBlock): MenuEntry[] => {
    const at = siblingsOf(block.id);
    const entries: MenuEntry[] = [];
    if (at && at.index > 0) entries.push({ id: 'mv-up', label: jinshuText('@jinshu.editor.blockMenu.moveUp'), icon: 'arrow-up', onClick: () => moveAmongSiblings(block.id, -1) });
    if (at && at.index < at.blocks.length - 1) entries.push({ id: 'mv-dn', label: jinshuText('@jinshu.editor.blockMenu.moveDown'), icon: 'arrow-down', onClick: () => moveAmongSiblings(block.id, 1) });
    entries.push({
      id: 'dup',
      label: jinshuText('@jinshu.editor.blockMenu.duplicate'),
      icon: 'copy',
      onClick: () => dispatchOps([{ op: 'insert', at: { after: block.id }, blocks: [duplicateBlockInput(block)], noteWord: note('@jinshu.note.duplicate') }]),
    });
    // Where the format holds no caption, the alt text is already edited in place.
    if (block.type === 'image' && inPlaceField(block, docFormat) === 'caption') {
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
    return entries;
  };

  /**
   * A selected block's bar, its actions labeled: Replace for media, an image's width or a file's
   * display, a columns block's layout, then Delete and More. On touch it leads with the block around a nested one,
   * More stays pinned at its end, and Replace and Delete turn to icons where choices share the dock.
   */
  const renderSelectionBar = (block: JinshuBlock, place: 'float' | 'dock') => {
    const parent = siblingsOf(block.id)?.parent ?? null;
    const media = isMediaBlock(block) ? block : null;
    const sep = <view aria-hidden className={e.selectionBar.sep} />;
    const wide = block.type === 'columns' ? wideColumnIndex(block) : null;
    const hasChoices = block.type === 'image' || block.type === 'file' || block.type === 'columns';
    const returnTo = block.type === 'columns' ? rememberedChild(block) : null;
    const levels = parent
      ? [{ type: parent.type, onSelect: () => { stepUp(block.id); reveal(`jinshu-${scope}-r-${parent.id}`, { block: 'start' }); } }, { type: block.type }]
      : returnTo
        ? [{ type: block.type }, { type: returnTo.type, onSelect: () => { selectBlock(returnTo.id); reveal(blockElementId(scope, returnTo.id)); } }]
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
            size => dispatchOps([{ op: 'update', id: block.id, attributes: { size: size === 'full' ? null : (size as 'sm' | 'md') }, noteWord: note('@jinshu.note.imageProps') }]),
          )}
        {block.type === 'file' &&
          allows({ block: 'file', field: 'display' }) &&
          choice(
            jinshuText('@jinshu.editor.media.display'),
            block.display ?? 'attachment',
            (['attachment', 'inline'] as const).map(display => ({ value: display, label: jinshuText('@jinshu.editor.block.fileDisplay', { display }) })),
            display => dispatchOps([{ op: 'update', id: block.id, attributes: { display: display === 'attachment' ? null : 'inline' }, noteWord: note('@jinshu.note.mediaProps') }]),
          )}
        {block.type === 'columns' &&
          choice(
            jinshuText('@jinshu.editor.block.columnCountLabel'),
            String(block.columns.length),
            ['2', '3'].map(count => ({ value: count, label: jinshuText('@jinshu.editor.block.columnCount', { count: Number(count) }) })),
            count => dispatchOps(columnCountOps(block, Number(count))),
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
            value => dispatchOps(columnWidthOps(block, value === 'equal' ? null : Number(value))),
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

  rowCtrlImplRef.current = {
    clearRevealingAndReveal: blockId => {
      revealing.set(null);
      revealBlock(blockId);
    },
    markOpenedAndReveal: blockId => {
      if (openedAt.value === blockId) return;
      openedAt.set(blockId);
      revealBlock(blockId);
    },
    setHovered: blockId => hoveredId.set(blockId),
    clearHovered: blockId => {
      if (hoveredId.value === blockId) hoveredId.set(null);
    },
    setGutterAdd: blockId => gutterAddId.set(blockId),
    focusTextBlock: (block, textHit) => focusBlock(block, textHit),
    selectCoarseObject: blockId => {
      endEditing();
      selectBlock(blockId);
    },
    selectBlock: blockId => selectBlock(blockId),
    moveAdjacent: (blockId, step) => {
      const cur = currentDoc() ?? doc;
      if (!cur) return;
      const curIdx = cur.blocks.findIndex(b => b.id === blockId);
      const adj = curIdx >= 0 ? cur.blocks[curIdx + step] : undefined;
      if (!adj) return;
      dispatchOps([{
        op: 'move',
        id: blockId,
        to: step < 0 ? { before: adj.id } : { after: adj.id },
        noteWord: note(step < 0 ? '@jinshu.note.moveUp' : '@jinshu.note.moveDown'),
      }]);
    },
    renderSelectionBar: (block, place) => renderSelectionBar(block, place),
    openCaption: blockId => {
      const blk = findBlockById(currentDoc() ?? doc!, blockId);
      if (!blk || readOnly) return;
      if (inPlaceField(blk, docFormat)) captionOpen.set(blockId);
      else if (blk.type === 'image' || blk.type === 'audio' || blk.type === 'file') textDialogFor.set(blockId);
    },
    closeCaption: blockId => {
      if (captionOpen.value !== blockId) return;
      captionOpen.set(null);
      keysEpoch.set(keysEpoch.value + 1);
    },
    selectionKeys: block => ({
      Enter: event => {
        event.preventDefault();
        if (block.type === 'columns') stepInto(block);
        else rowCtrlImplRef.current?.openCaption(block.id);
      },
      Escape: event => { event.preventDefault(); leaveSelection(); },
      Backspace: event => { event.preventDefault(); deleteSelected(block.id); },
      ArrowUp: event => { event.preventDefault(); selectNeighbor(block.id, -1, block.id); },
      ArrowDown: event => { event.preventDefault(); selectNeighbor(block.id, 1, block.id); },
    }),
    selectionSpace: block => playOrPreview(block),
    pasteOnSelection: (block, event) => {
      if (!takesFiles || event.files.length === 0) return;
      event.preventDefault();
      addFiles(event.files, block.id);
    },
    answerUpload: (blockId, action) => sendMsg({ t: 'media', action, blockId }),
    buildBlockMenuEntries: (block, idx, blockCount, isNonTextSelected) => [
      ...(currentTurnInto(block) !== null
        ? ([
            {
              type: 'group',
              label: jinshuText('@jinshu.editor.blockMenu.turnInto'),
              items: turnIntoEntries(block, currentTurnInto(block), false).map(entry => ({ ...entry, id: entry.id.replace('turn-', 't-') })),
            },
            { type: 'divider' },
          ] as MenuEntry[])
        : []),
      ...(idx > 0
        ? [{
            id: 'mv-up',
            label: jinshuText('@jinshu.editor.blockMenu.moveUp'),
            icon: 'arrow-up' as const,
            onClick: () => rowCtrlImplRef.current?.moveAdjacent(block.id, -1),
          }]
        : []),
      ...(idx < blockCount - 1
        ? [{
            id: 'mv-dn',
            label: jinshuText('@jinshu.editor.blockMenu.moveDown'),
            icon: 'arrow-down' as const,
            onClick: () => rowCtrlImplRef.current?.moveAdjacent(block.id, 1),
          }]
        : []),
      {
        id: 'dup',
        label: jinshuText('@jinshu.editor.blockMenu.duplicate'),
        icon: 'copy',
        onClick: () => dispatchOps([{ op: 'insert', at: { after: block.id }, blocks: [duplicateBlockInput(block)], noteWord: note('@jinshu.note.duplicate') }]),
      },
      ...((isObjectBlock(block) || block.type === 'columns') && !isNonTextSelected
        ? [{ id: 'sel', label: jinshuText('@jinshu.editor.blockMenu.select'), icon: 'edit' as const, onClick: () => { endEditing(); selectBlock(block.id); } }]
        : []),
      ...(block.type === 'details'
        ? [{
            id: 'det-open',
            label: jinshuText('@jinshu.editor.blockMenu.detailsStart', { open: block.defaultOpen ? 'yes' : 'no' }),
            icon: 'chevron-down' as const,
            onClick: () => dispatchOps([{ op: 'update', id: block.id, attributes: { defaultOpen: block.defaultOpen ? null : true }, noteWord: note('@jinshu.note.detailsStart') }]),
          }]
        : []),
      ...(props.onAskAgent
        ? [{ id: 'ask', label: jinshuText('@jinshu.editor.blockMenu.askAgent'), icon: 'message' as const, onClick: () => props.onAskAgent?.([block.id]) }]
        : []),
      // The selection bar already has Delete, so its overflow menu has no destructive group.
      ...(!isNonTextSelected ? [{ type: 'divider' as const }] : []),
      {
        id: 'del',
        label: jinshuText('@jinshu.editor.blockMenu.delete'),
        icon: 'delete',
        variant: 'destructive',
        onClick: () => {
          dispatchOps([{ op: 'delete', id: block.id, noteWord: note('@jinshu.note.delete') }]);
          if (activeId.value === block.id) activeId.set(null);
        },
      },
    ],
    renderInsertPanel: (key, afterOverride) => insertPanel(key, afterOverride),
    renderActivity: act => renderActivity(act, false),
    renderSuggestionCard: (sug, block) => renderSuggestionCard(sug, block),
    renderSlashMenu: (block, isActive) => {
      const curQuery = slashQuery.value;
      const curSlashIdx = slashIndex.value;
      const q = curQuery.toLowerCase();
      const curSlashItems = SLASH_ITEMS.filter(item => {
        if (item.media && !hasMedia) return false;
        if (!allows({ block: blockOfKind(item.id) })) return false;
        return q === '' || blockTypeLabel(item.id).toLowerCase().includes(q) || item.keywords.includes(q);
      });
      return (
        <view className={cx(hasGutter && e.gutter.indent, e.slashMenu.base)}>
          <text className={e.slashMenu.hint}>
            {curQuery ? jinshuText('@jinshu.editor.slash.matching', { query: curQuery }) : jinshuText('@jinshu.editor.slash.hint')}
          </text>
          <view className={e.slashMenu.grid}>
            {curSlashItems.map((item, sIdx) => {
              const isSelectedSlash = sIdx === Math.min(curSlashIdx, Math.max(0, curSlashItems.length - 1));
              return (
                <button
                  key={item.id}
                  onClick={() => applySlashChoice(block.id, item.id, isActive && draftText.value.startsWith('/'))}
                  className={cx(e.slashMenu.item, isSelectedSlash ? e.slashMenu.itemSelected : e.slashMenu.itemIdle)}
                >
                  <text className={e.slashMenu.badge}>{item.badge}</text>
                  <text className={e.slashMenu.label}>{blockTypeLabel(item.id)}</text>
                </button>
              );
            })}
          </view>
        </view>
      );
    },
    renderActiveInlineOrMath: (block, idx, isSlashOpen) => {
      if (block.type === 'math') {
        const curMath = draftText.value;
        return (
          <view id={blockElementId(scope, block.id)} className={e.mathEditor.base}>
            <scroll className={e.mathEditor.scroll}>
              <view className={e.mathEditor.preview}>
                <MathFormulaView latex={curMath || block.latex} />
              </view>
            </scroll>
            <view className={e.mathEditor.source}>
              <textarea
                aria-label={jinshuText('@jinshu.editor.edit.source', { type: 'math' })}
                value={curMath}
                autoFocus
                rows={1}
                maxRows={6}
                placeholder={jinshuText('@jinshu.editor.math.editPlaceholder', { example: '\\int_0^\\infty e^{-x^2}\\,dx = \\frac{\\sqrt{\\pi}}{2}' })}
                onChange={val => {
                  draftText.set(val);
                  if (liveState.autoSave) sendMsg({ t: 'typing' });
                }}
                onBlur={() => commitOnBlur(block)}
                keys={{
                  Escape: event => { event.preventDefault(); blurActive(block); },
                }}
                className={e.mathEditor.field}
              />
              <view className={e.mathEditor.footer}>
                <text className={e.mathEditor.hint}>{jinshuText('@jinshu.editor.math.hint')}</text>
                <Button label={jinshuText('@jinshu.editor.done')} size="sm" variant="tonal" onClick={() => blurActive(block)} />
              </view>
            </view>
          </view>
        );
      }
      const curDraft = draftText.value;
      const blocks = doc?.blocks ?? [];
      return (
        <view id={blockElementId(scope, block.id)} className={e.textEditor.base} onLayout={props.typewriterMode ? ({ height }) => void (fieldHeight.current = height) : undefined}>
          {props.typewriterMode && (
            <view
              aria-hidden
              id={`jinshu-${scope}-caret-line`}
              className={e.textEditor.caretLine}
              style={{ top: caretLineBox.value.top, height: Math.max(1, caretLineBox.value.height) }}
            />
          )}
          {/* Its own key: when a line-start rule makes a list or quote here, focus leaves this field for the new one. */}
          <textarea
            key="text-field"
            id={fieldId}
            aria-label={jinshuText('@jinshu.editor.edit.source', { type: block.type })}
            bind={draftText}
            ref={draftEditor}
            autoFocus
            rows={1}
            maxRows={24}
            placeholder={block.type === 'paragraph' ? jinshuText('@jinshu.editor.text.placeholder') : jinshuText('@jinshu.editor.heading.placeholder')}
            onChange={val => handleLiveInput(block, val)}
            onPaste={event => handlePaste(block, event)}
            onSelectionChange={sel => {
              noteSelection(draftText.value, sel);
              centerCaretLine(block.id, sel);
            }}
            onBlur={() => commitOnBlur(block)}
            keys={{
              Enter: event => {
                if (isSlashOpen && filteredSlash.length > 0) {
                  const picked = filteredSlash[Math.min(slashIndex.value, filteredSlash.length - 1)];
                  applySlashChoice(block.id, picked.id, draftText.value.startsWith('/'));
                  event.preventDefault();
                  return;
                }
                // A fence waits for Enter, so its language can be typed after the backticks.
                const fence = block.type === 'paragraph' ? /^```([^\s`]*)$/.exec(readLineStart(draftText.value).text) : null;
                // A rule's change is its own step after the typing, as for the rules typed in place.
                const ruleStep = (ops: readonly AnyJinshuOp[]) => {
                  commitActiveDraft(block, draftText.value);
                  dispatchOps(ops);
                };
                if (fence) {
                  ruleStep([{ op: 'replace', id: block.id, blocks: [codeBlock('', { language: fence[1] || 'text', id: block.id })], noteWord: note('@jinshu.note.turnInto', { kind: 'code' }) }]);
                  openMade(block.id, '');
                  event.preventDefault();
                  return;
                }
                const header = block.type === 'paragraph' ? pipeRow(draftText.value.replace(/｜/g, '|')) : null;
                if (header) {
                  const grid = table(header, [header.map(() => '')], { id: block.id });
                  ruleStep([{ op: 'replace', id: block.id, blocks: [grid], noteWord: note('@jinshu.note.turnInto', { kind: 'table' }) }]);
                  activeId.set(null);
                  event.preventDefault();
                  return;
                }
                // The line breaks at the caret: what follows it moves into a new paragraph below, the caret at its start.
                const [before, after] = splitAt(draftText.value, caretRange(), MARKS);
                const existingAtoms = 'runs' in block ? atomsIn(block.runs) : [];
                const nextP = paragraph(after ? shorthandToInlines(after, { existingAtoms, ...dialect }) : '');
                dispatchOps([...draftOps(block, before), { op: 'insert', at: { after: block.id }, blocks: [nextP] }]);
                // A URL the break ends is linked last, so the first undo takes off only the link.
                const linking = urlLinkOp(block, before, before.length);
                if (linking) dispatchOps([linking]);
                activeId.set(nextP.id);
                draftText.set(after);
                noteDraftBase(nextP.id, currentDoc()?.blocks.find(b => b.id === nextP.id) ?? nextP, after);
                draftEditor.setSelection(0, 0);
                noteSelection(after, { start: 0, end: 0 });
                event.preventDefault();
              },
              ArrowUp: event => {
                if (isSlashOpen && filteredSlash.length > 0) {
                  slashIndex.set((slashIndex.value - 1 + filteredSlash.length) % filteredSlash.length);
                  event.preventDefault();
                  return;
                }
                // From the first line only: on a line below it the caret moves up within the block.
                if (!leavesField(heldCaret(), true)) return;
                if (idx > 0 && blocks[idx - 1] && isInlineTextBlock(blocks[idx - 1])) {
                  focusBlock(blocks[idx - 1]);
                  event.preventDefault();
                }
              },
              ArrowDown: event => {
                if (isSlashOpen && filteredSlash.length > 0) {
                  slashIndex.set((slashIndex.value + 1) % filteredSlash.length);
                  event.preventDefault();
                  return;
                }
                if (!leavesField(heldCaret(), false)) return;
                if (idx < blocks.length - 1 && blocks[idx + 1] && isInlineTextBlock(blocks[idx + 1])) {
                  focusBlock(blocks[idx + 1]);
                  event.preventDefault();
                }
              },
              // Only at the very start, with nothing selected: a heading turns back into text, a paragraph joins the block above.
              Backspace: event => {
                if (block.type === 'heading') {
                  turnHere(block, 'paragraph');
                  event.preventDefault();
                  return;
                }
                if (mergeUp(block)) event.preventDefault();
              },
              'Mod+B': event => {
                event.preventDefault();
                if (allows({ mark: 'bold' })) applyFormatButton('**');
              },
              'Mod+I': event => {
                event.preventDefault();
                if (allows({ mark: 'italic' })) applyFormatButton('*');
              },
              'Mod+K': event => { event.preventDefault(); openLink(); },
              'Mod+1': event => { event.preventDefault(); turnHere(block, 'h1'); },
              'Mod+2': event => { event.preventDefault(); turnHere(block, 'h2'); },
              'Mod+3': event => { event.preventDefault(); turnHere(block, 'h3'); },
              'Mod+4': event => { event.preventDefault(); turnHere(block, 'h4'); },
              'Mod+0': event => { event.preventDefault(); turnHere(block, 'paragraph'); },
              'Mod+/': event => { event.preventDefault(); toggleSlash(block); },
              Escape: event => {
                if (isSlashOpen) {
                  slashAfterId.set(null);
                  slashQuery.set('');
                } else {
                  blurActive(block);
                }
                event.preventDefault();
              },
            }}
            className={
              block.type === 'heading'
                ? cx(e.textEditor.field, r.heading.base, r.heading.level[block.level])
                : cx(e.textEditor.field, r.paragraph.base)
            }
          >
            {/* Its marks drawn as the read view draws them; a mark's shorthand shows, dimmed, while the caret touches it. */}
            {renderEditorRuns(sourceMarks(curDraft, dialect.dialect, { existingAtoms: atomsIn('runs' in block ? block.runs : undefined) }), { inHeading: block.type === 'heading' })}
          </textarea>
          {renderBubbleBar()}
        </view>
      );
    },
  };

  const rowCtrl = (rowCtrlRef.current ??= {
    clearRevealingAndReveal: id => rowCtrlImplRef.current!.clearRevealingAndReveal(id),
    markOpenedAndReveal: id => rowCtrlImplRef.current!.markOpenedAndReveal(id),
    setHovered: id => rowCtrlImplRef.current!.setHovered(id),
    clearHovered: id => rowCtrlImplRef.current!.clearHovered(id),
    setGutterAdd: id => rowCtrlImplRef.current!.setGutterAdd(id),
    focusTextBlock: (blk, hit) => rowCtrlImplRef.current!.focusTextBlock(blk, hit),
    selectCoarseObject: id => rowCtrlImplRef.current!.selectCoarseObject(id),
    selectBlock: id => rowCtrlImplRef.current!.selectBlock(id),
    moveAdjacent: (id, step) => rowCtrlImplRef.current!.moveAdjacent(id, step),
    renderSelectionBar: (blk, place) => rowCtrlImplRef.current!.renderSelectionBar(blk, place),
    openCaption: id => rowCtrlImplRef.current!.openCaption(id),
    closeCaption: id => rowCtrlImplRef.current!.closeCaption(id),
    selectionKeys: blk => rowCtrlImplRef.current!.selectionKeys(blk),
    selectionSpace: blk => rowCtrlImplRef.current!.selectionSpace(blk),
    pasteOnSelection: (blk, event) => rowCtrlImplRef.current!.pasteOnSelection(blk, event),
    answerUpload: (id, action) => rowCtrlImplRef.current!.answerUpload(id, action),
    buildBlockMenuEntries: (blk, idx, count, nonTextSel) => rowCtrlImplRef.current!.buildBlockMenuEntries(blk, idx, count, nonTextSel),
    renderInsertPanel: (key, after) => rowCtrlImplRef.current!.renderInsertPanel(key, after),
    renderActivity: act => rowCtrlImplRef.current!.renderActivity(act),
    renderSuggestionCard: (sug, blk) => rowCtrlImplRef.current!.renderSuggestionCard(sug, blk),
    renderSlashMenu: (blk, act) => rowCtrlImplRef.current!.renderSlashMenu(blk, act),
    renderActiveInlineOrMath: (blk, idx, slash) => rowCtrlImplRef.current!.renderActiveInlineOrMath(blk, idx, slash),
  });

  const editor = (
    <view
      data-testid={props.scrollable && !virtualized ? undefined : props['data-testid']}
      className={cx(virtualized ? e.scroll.base : e.root.base, (!props.scrollable || virtualized) && props.className, (isKeyboardBar || isMobileDock) && e.root.keyboardPad, takesFiles && dropOver.value && e.root.dropOver)}
      pointerAxis="none"
      onPointer={(event: PointerInputEvent) => { if (event.phase === 'down') claimDock(dockKey); }}
      {...(takesFiles ? {
        onDropOver: (event: { over: boolean }) => dropOver.set(event.over),
        onDrop: (event: { files: readonly PastedFile[] }) => { dropOver.set(false); addFiles(event.files, activeId.value ?? selectedNonTextId.value); },
      } : {})}
    >
      {/* Top strip: absent at rest so switching from reading shifts nothing; pins find, agent changes and the review queue. */}
      {hasTopNotices && (
        <view className={cx(e.header.base, stickyToolbar && e.header.sticky)}>
          {/* Find & Replace bar */}
          {!readOnly && showFind.value && (
            <view className={e.findBar.base}>
              <view className={e.findBar.row}>
                <Tooltip content={jinshuText(showReplace.value ? '@jinshu.editor.find.hideReplace' : '@jinshu.editor.find.showReplace')} placement="bottom"><IconButton
                  label={jinshuText(showReplace.value ? '@jinshu.editor.find.hideReplace' : '@jinshu.editor.find.showReplace')}
                  icon={showReplace.value ? 'chevron-down' : 'chevron-end'}
                  size="sm"
                  aria-expanded={showReplace.value}
                  onClick={() => showReplace.set(!showReplace.value)}
                /></Tooltip>
                <input
                  ref={findField}
                  aria-label={jinshuText('@jinshu.editor.find.field')}
                  value={findQuery.value}
                  placeholder={jinshuText('@jinshu.editor.find.placeholder')}
                  autoFocus
                  onChange={v => {
                    findQuery.set(v);
                    restartFind(v, { matchCase: matchCase.value, regex: findRegex.value });
                  }}
                  keys={{
                    Enter: event => { event.preventDefault(); stepFind(1); },
                    'Shift+Enter': event => { event.preventDefault(); stepFind(-1); },
                    Escape: event => { event.preventDefault(); showFind.set(false); },
                  }}
                  className={e.findBar.field}
                />
                {findPat && !findPat.ok ? (
                  <text role="alert" className={e.findBar.error}>{jinshuText('@jinshu.editor.find.invalid')}</text>
                ) : (
                  findQuery.value !== '' && (
                    <text role="status" className={e.findBar.count}>
                      {found.length === 0
                        ? jinshuText('@jinshu.editor.find.count', { count: 0 })
                        : jinshuText('@jinshu.editor.find.position', { at: found.indexOf(currentHit!) + 1, count: found.length, more: findCapped ? 'yes' : 'no' })}
                    </text>
                  )
                )}
                <view className={e.findBar.group}>
                  <Tooltip content={jinshuText('@jinshu.editor.find.previous')} placement="bottom"><IconButton label={jinshuText('@jinshu.editor.find.previous')} icon="chevron-up" size="sm" disabled={found.length === 0} onClick={() => stepFind(-1)} /></Tooltip>
                  <Tooltip content={jinshuText('@jinshu.editor.find.next')} placement="bottom"><IconButton label={jinshuText('@jinshu.editor.find.next')} icon="chevron-down" size="sm" disabled={found.length === 0} onClick={() => stepFind(1)} /></Tooltip>
                  {isCoarse ? (
                    <Menu
                      label={jinshuText('@jinshu.editor.find.options')}
                      size="sm"
                      items={[
                        { type: 'checkbox', id: 'case', label: jinshuText('@jinshu.editor.find.matchCase'), value: matchCase.value, onChange: setMatchCase },
                        { type: 'checkbox', id: 'regex', label: jinshuText('@jinshu.editor.find.regex'), value: findRegex.value, onChange: setFindRegex },
                      ]}
                    >
                      <IconButton label={jinshuText('@jinshu.editor.find.options')} icon="sliders" size="sm" variant={matchCase.value || findRegex.value ? 'tonal' : 'ghost'} />
                    </Menu>
                  ) : (
                    <>
                      <Tooltip content={jinshuText('@jinshu.editor.find.matchCase')} placement="bottom"><ToggleButton label={jinshuText('@jinshu.editor.find.matchCase')} icon={MATCH_CASE_ICON} labelHidden variant="ghost" size="sm" value={matchCase.value} onChange={setMatchCase} /></Tooltip>
                      <Tooltip content={jinshuText('@jinshu.editor.find.regex')} placement="bottom"><ToggleButton label={jinshuText('@jinshu.editor.find.regex')} icon={REGEX_ICON} labelHidden variant="ghost" size="sm" value={findRegex.value} onChange={setFindRegex} /></Tooltip>
                    </>
                  )}
                </view>
                <Tooltip content={jinshuText('@jinshu.editor.find.close')} placement="bottom"><IconButton label={jinshuText('@jinshu.editor.find.close')} icon="close" size="sm" onClick={() => showFind.set(false)} /></Tooltip>
              </view>
              {showReplace.value && (
                <view className={e.findBar.replaceRow}>
                  <input
                    aria-label={jinshuText('@jinshu.editor.find.replaceWith')}
                    value={replaceQuery.value}
                    placeholder={jinshuText('@jinshu.editor.find.replaceWith')}
                    onChange={v => replaceQuery.set(v)}
                    keys={{ Enter: event => { event.preventDefault(); runReplaceOne(); }, Escape: event => { event.preventDefault(); showFind.set(false); } }}
                    className={e.findBar.field}
                  />
                  <view className={e.findBar.group}>
                    <Button label={jinshuText('@jinshu.editor.find.replace')} size="sm" variant="ghost" disabled={found.length === 0} onClick={runReplaceOne} />
                    <Button label={jinshuText('@jinshu.editor.find.replaceAll')} size="sm" variant="tonal" disabled={found.length === 0} onClick={runReplaceAll} />
                  </view>
                </view>
              )}
            </view>
          )}

          {/* An agent's direct change: who, how much, view and undo for that batch only */}
          {latestBatch && (
            <view role="status" className={e.agentBar.base}>
              <text className={e.agentBar.text}>
                {jinshuText(latestBatch.away ? '@jinshu.editor.agent.changedAway' : '@jinshu.editor.agent.changed', {
                  name: latestBatch.origin.label ?? latestBatch.origin.id,
                  count: latestCount,
                })}
              </text>
              <view className={e.agentBar.actions}>
                {latestOrder.length > 0 && !changeShown && (
                  <Button
                    label={jinshuText('@jinshu.editor.agent.view')}
                    size="sm"
                    variant="ghost"
                    onClick={nextChange}
                  />
                )}
                <Button
                  label={jinshuText('@jinshu.editor.agent.undo')}
                  startIcon="undo"
                  size="sm"
                  variant="tonal"
                  onClick={() => {
                    sendMsg({ t: 'history', action: 'undo-batch', batchId: latestBatch.batchId });
                    dropBatch(latestBatch.batchId);
                  }}
                />
                <Tooltip content={jinshuText('@jinshu.editor.agent.dismiss')} placement="bottom"><IconButton label={jinshuText('@jinshu.editor.agent.dismiss')} icon="close" size="sm" onClick={() => dropBatch(latestBatch.batchId)} /></Tooltip>
              </view>
            </view>
          )}

          {topMarks.map(act => renderActivity(act, true))}

          {refused.value && (
            <view role="status" className={e.source.notice}>
              <text className={e.source.noticeTitle}>{jinshuText(refused.value.stale ? '@jinshu.editor.refused.stale' : '@jinshu.editor.refused')}</text>
              {!refused.value.stale && refused.value.words.length > 0 && <text className={e.source.noticeItem}>{refused.value.words.join(jinshuText('@jinshu.format.separator'))}</text>}
              <view className={e.source.actions}>
                <Button label={jinshuText('@jinshu.editor.agent.dismiss')} size="sm" variant="ghost" onClick={() => refused.set(null)} />
              </view>
            </view>
          )}

          {fileNotice && (
            <view role="status" className={e.source.notice}>
              <text className={e.source.noticeTitle}>{fileNotice.title}</text>
              {fileNotice.detail && <text className={e.source.noticeItem}>{fileNotice.detail}</text>}
              {fileNotice.missing && (props.fileActions || (liveState.canSaveAs && hasChanges)) && (
                <view className={e.source.actions}>
                  {liveState.canSaveAs && hasChanges && (
                    <Button label={jinshuText('@jinshu.editor.saveAs')} size="sm" variant="ghost" onClick={() => sendMsg({ t: 'save', action: 'save-as' })} />
                  )}
                  {props.fileActions}
                </view>
              )}
            </view>
          )}

          {/* Everything waiting for the person, one item at a time; nothing an agent asks for opens a modal */}
          {queueItem && (
            <view role="status" className={e.queue.base}>
              <view className={e.queue.head}>
                <view className={e.queue.nav}>
                  <text className={e.queue.count}>{jinshuText('@jinshu.editor.queue.count', { count: queue.length })}</text>
                  {queue.length > 1 && (
                    <>
                      <Tooltip content={jinshuText('@jinshu.editor.queue.previous')} placement="bottom"><IconButton label={jinshuText('@jinshu.editor.queue.previous')} icon="chevron-up" size="sm" onClick={() => stepQueue(-1)} /></Tooltip>
                      <Tooltip content={jinshuText('@jinshu.editor.queue.next')} placement="bottom"><IconButton label={jinshuText('@jinshu.editor.queue.next')} icon="chevron-down" size="sm" onClick={() => stepQueue(1)} /></Tooltip>
                    </>
                  )}
                </view>
                {suggestions.length > 1 && (
                  <view className={e.queue.actions}>
                    <Button label={jinshuText('@jinshu.editor.review.rejectAll')} size="sm" variant="ghost" onClick={() => sendMsg({ t: 'review', action: 'reject-all' })} />
                    <Button label={jinshuText('@jinshu.editor.review.acceptAll')} size="sm" variant="tonal" onClick={() => sendMsg({ t: 'review', action: 'accept-all' })} />
                  </view>
                )}
              </view>
              {queueItem.kind === 'conflict' ? (
                <view className={e.queue.item}>
                  <view className={e.queue.body}>
                    <text className={e.queue.title}>
                      {liveState.label ? jinshuText('@jinshu.editor.queue.conflict.file', { name: liveState.label }) : jinshuText('@jinshu.editor.queue.conflict')}
                    </text>
                  </view>
                  <view className={e.queue.actions}>
                    <Button label={jinshuText('@jinshu.editor.conflict.theirs')} size="sm" variant="ghost" onClick={() => sendMsg({ t: 'save', action: 'resolve-conflict', resolution: 'theirs' })} />
                    {liveState.canSaveAs && (
                      <Button label={jinshuText('@jinshu.editor.conflict.copy')} size="sm" variant="ghost" onClick={() => sendMsg({ t: 'save', action: 'resolve-conflict', resolution: 'copy' })} />
                    )}
                    <Button label={jinshuText('@jinshu.editor.conflict.mine')} size="sm" variant="tonal" onClick={() => sendMsg({ t: 'save', action: 'resolve-conflict', resolution: 'mine' })} />
                  </view>
                </view>
              ) : queueItem.kind === 'save' ? (
                <view className={e.queue.item}>
                  <view className={e.queue.body}>
                    <text className={e.queue.title}>{jinshuText('@jinshu.editor.queue.save', { name: queueItem.origin.label ?? queueItem.origin.id })}</text>
                    {queueItem.summary && <text className={e.queue.detail}>{queueItem.summary}</text>}
                  </view>
                  <view className={e.queue.actions}>
                    <Button label={jinshuText('@jinshu.editor.queue.save.decline')} size="sm" variant="ghost" onClick={() => answerSave(false)} />
                    <Button label={jinshuText('@jinshu.editor.queue.save.confirm')} size="sm" variant="tonal" onClick={() => answerSave(true)} />
                  </view>
                </view>
              ) : (
                <view className={e.queue.item}>
                  <view className={e.queue.body}>
                    <text className={e.queue.title}>
                      {jinshuText('@jinshu.editor.queue.suggestion', {
                        name: queueItem.suggestion.origin.label ?? queueItem.suggestion.origin.id,
                        note: noteText(queueItem.suggestion) ?? jinshuText('@jinshu.editor.suggestion.untitled'),
                      })}
                    </text>
                    {queueItem.suggestion.downgraded && (
                      <text className={e.queue.detail}>
                        {jinshuText(queueItem.suggestion.downgraded === 'focus' ? '@jinshu.editor.queue.downgraded.focus' : '@jinshu.editor.queue.downgraded.large')}
                      </text>
                    )}
                  </view>
                  <view className={e.queue.actions}>
                    {queueItem.anchor && (
                      <Button label={jinshuText('@jinshu.editor.review.show')} size="sm" variant="ghost" onClick={() => (virtualized ? revealBlock(queueItem.anchor!) : reveal(`jinshu-${scope}-s-${queueItem.anchor}`))} />
                    )}
                    <Button label={jinshuText('@jinshu.editor.suggestion.reject')} size="sm" variant="ghost" onClick={() => sendMsg({ t: 'review', action: 'reject', suggestionId: queueItem.suggestion.id })} />
                    {!(queueItem.suggestion.kind === 'block' && queueItem.suggestion.status === 'stale') && (
                      <Button label={jinshuText('@jinshu.editor.suggestion.accept')} size="sm" variant="tonal" onClick={() => sendMsg({ t: 'review', action: 'accept', suggestionId: queueItem.suggestion.id })} />
                    )}
                  </view>
                </view>
              )}
            </view>
          )}
        </view>
      )}
      {unanchoredSugs.length > 0 && <view className={e.unanchored.base}>{unanchoredSugs.map(sug => renderSuggestionCard(sug, undefined))}</view>}

      {/* Streaming preview */}
      {streamPreview && streamPreview.status === 'streaming' && (
        <view className={e.stream.base}>
          {renderActivity({ id: streamPreview.streamId, origin: streamPreview.origin, kind: 'writing', blockIds: [], streamId: streamPreview.streamId }, false)}
          {streamPreview.blocks.map((blk, idx) =>
            renderBlock(blk, idx > 0 ? streamPreview.blocks[idx - 1].type : null, renderCtx),
          )}
        </view>
      )}

      {/* Calm, Centered Publication Canvas */}
      {missingInPlace ? (
        <MissingFile reason={missingInPlace} actions={props.fileActions} className={e.unavailable.base} />
      ) : unavailable ? (
        <text role="status" className={e.loading.base}>{jinshuText('@jinshu.view.unavailable')}</text>
      ) : doc === null ? (
        <view className={e.canvas.base}>
          <JinshuSkeleton />
        </view>
      ) : sourceState?.fetching ? (
        <text className={e.loading.base}>{jinshuText('@jinshu.editor.loading')}</text>
      ) : sourceState ? (
        <view className={e.source.base}>
          {sourceState.warnings && (
            <view role="status" className={e.source.notice}>
              <text className={e.source.noticeTitle}>{jinshuText('@jinshu.editor.source.warnings', { count: sourceState.warningCount ?? sourceState.warnings.length })}</text>
              {sourceState.warnings.length > 0 && <text className={e.source.noticeItem}>{sourceState.warnings.join(jinshuText('@jinshu.format.separator'))}</text>}
              <view className={e.source.actions}>
                <Button label={jinshuText('@jinshu.editor.source.keep')} size="sm" variant="ghost" onClick={() => source.set({ ...sourceState, warnings: undefined })} />
                <Button label={jinshuText('@jinshu.editor.source.apply')} size="sm" variant="tonal" onClick={() => leaveSource(true)} />
              </view>
            </view>
          )}
          {sourceState.refused && (
            <view role="status" className={e.source.notice}>
              <text className={e.source.noticeTitle}>
                {jinshuText(sourceState.refused.stale ? '@jinshu.editor.source.stale' : '@jinshu.editor.source.refused')}
              </text>
              {!sourceState.refused.stale && sourceState.refused.words.length > 0 && <text className={e.source.noticeItem}>{sourceState.refused.words.join(jinshuText('@jinshu.format.separator'))}</text>}
              <view className={e.source.actions}>
                <Button label={jinshuText('@jinshu.editor.source.discard')} size="sm" variant="ghost" onClick={() => source.set(null)} />
              </view>
            </view>
          )}
          <textarea
            aria-label={jinshuText('@jinshu.editor.source.field')}
            value={sourceState.text}
            autoFocus
            rows={16}
            maxRows={80}
            onChange={text => source.set({ ...sourceState, text, warnings: undefined, refused: undefined })}
            keys={{ Escape: event => { event.preventDefault(); leaveSource(); } }}
            className={e.source.field}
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
                  <input
                    aria-label={jinshuText('@jinshu.editor.title')}
                    value={titleDraft.value}
                    autoFocus
                    placeholder={jinshuText('@jinshu.editor.title.untitled')}
                    onChange={v => titleDraft.set(v)}
                    onBlur={() => {
                      editingTitle.set(false);
                      if (titleDraft.value !== (doc.title ?? '')) {
                        dispatchOps([{ op: 'set-meta', title: titleDraft.value, noteWord: note('@jinshu.note.title') }]);
                      }
                    }}
                    keys={{
                      Enter: event => {
                        event.preventDefault();
                        editingTitle.set(false);
                        if (titleDraft.value !== (doc.title ?? '')) {
                          dispatchOps([{ op: 'set-meta', title: titleDraft.value, noteWord: note('@jinshu.note.title') }]);
                        }
                        if (doc.blocks[0] && isInlineTextBlock(doc.blocks[0])) focusBlock(doc.blocks[0]);
                      },
                      Escape: event => { event.preventDefault(); editingTitle.set(false); },
                    }}
                    className={cx(e.title.input, r.docTitle.base)}
                  />
                ) : !readOnly ? (
                  <button
                    aria-label={jinshuText('@jinshu.editor.title.edit')}
                    onClick={() => {
                      claimDock(dockKey);
                      titleDraft.set(doc.title ?? '');
                      editingTitle.set(true);
                    }}
                    className={e.title.button}
                  >
                    <text role="heading" aria-level={1} className={cx(r.docTitle.base, !doc.title && e.title.empty)}>
                      {doc.title || jinshuText('@jinshu.editor.title.untitled')}
                    </text>
                  </button>
                ) : (
                  doc.title && (
                    <text role="heading" aria-level={1} className={r.docTitle.base}>
                      {doc.title}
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
            </>
          );

          const renderTrailingSpace = () => !readOnly && (
            <button
              aria-label={jinshuText('@jinshu.editor.trailing')}
              onClick={() => {
                selectBlock(null);
                const last = doc.blocks[doc.blocks.length - 1];
                if (last && last.type === 'paragraph' && plainText(last.runs) === '') {
                  focusBlock(last);
                  return;
                }
                const nextP = paragraph('');
                dispatchOps([{ op: 'insert', at: { end: 'doc' }, blocks: [nextP] }]);
                activeId.set(nextP.id);
                draftText.set('');
              }}
              className={cx(hasGutter && e.gutter.indent, e.trailing.base)}
            >
              <text className={e.trailing.hint}>{jinshuText('@jinshu.editor.trailing.hint')}</text>
            </button>
          );

          const renderBlockRow = (block: JinshuBlock, idx: number, keyed: boolean) => {
            const isActive = !readOnly && (activeId.value === block.id || activeTopId === block.id);
            const prevType = idx > 0 ? doc.blocks[idx - 1].type : null;
            const isRevealing = !virtualized && block.id === revealing.value;
            const shouldOpenAt = !virtualized && block.id === props.openAt && openedAt.value !== block.id;
            // Keep editor-only props out of the common mobile scroll path.
            if (!isDesktop && !readOnly && !isActive && isInlineTextBlock(block)
              && slashAfterId.value !== block.id && !markByBlock.has(block.id) && !sugByBlock.has(block.id)) {
              return (
                <IdleTextRow
                  key={keyed ? block.id : undefined}
                  block={block}
                  spacing={blockTopSpacing(prevType, block.type)}
                  scope={scope}
                  isRevealing={isRevealing}
                  shouldOpenAt={shouldOpenAt}
                  dimmed={focusMode && activeId.value !== null}
                  focusMode={focusMode}
                  isFindMatch={matchingBlockIds.has(block.id)}
                  currentHit={currentHit?.blockId === block.id ? currentHit : undefined}
                  isAgentChanged={changedIdSet.has(block.id)}
                  renderCtx={renderCtx}
                  ctrl={rowCtrl}
                />
              );
            }
            const isOpening = !readOnly && opening.value?.id === block.id;
            const isHovered = !readOnly && hoveredId.value === block.id;
            const isGutterAdd = !readOnly && gutterAddId.value === block.id;
            const isSlashOpen = !readOnly && slashAfterId.value === block.id;
            const isFindMatch = matchingBlockIds.has(block.id);
            const isFindCurrent = currentHit?.blockId === block.id;
            const isNonTextSelected = !readOnly && selectedNonTextId.value === block.id;
            // Only the row holding the selection hears about it, so the others keep their props.
            const holdsSelection = !readOnly && selectedTopId === block.id;
            const showGutter = !readOnly && isDesktop && (isHovered || isActive || isGutterAdd);
            return (
              <EditorBlockRow
                key={keyed ? block.id : undefined}
                block={block}
                idx={idx}
                blockCount={doc.blocks.length}
                prevType={prevType}
                isActive={isActive}
                isOpening={isOpening}
                openingText={isOpening ? opening.value?.text : undefined}
                openingItem={isOpening ? opening.value?.item : undefined}
                isHovered={isHovered}
                isGutterAdd={isGutterAdd}
                isSlashOpen={isSlashOpen}
                isFindMatch={isFindMatch}
                isFindCurrent={isFindCurrent}
                currentHit={isFindCurrent ? currentHit : undefined}
                isNonTextSelected={isNonTextSelected}
                selectedInside={holdsSelection && !isNonTextSelected ? selectedNonTextId.value : null}
                captionOpenId={holdsSelection ? captionOpen.value : null}
                keysEpoch={holdsSelection ? keysEpoch.value : 0}
                isRevealing={isRevealing}
                shouldOpenAt={shouldOpenAt}
                focusMode={focusMode}
                dimmed={focusMode && activeId.value !== null && !isActive}
                isAgentChanged={changedIdSet.has(block.id)}
                activity={markByBlock.get(block.id)}
                suggestions={sugByBlock.get(block.id)}
                upload={uploads[block.id]}
                nestedUploads={block.type === 'columns' ? uploadsWithin(uploads, block) : undefined}
                readOnly={readOnly}
                isDesktop={isDesktop}
                isCoarse={isCoarse}
                hasGutter={hasGutter}
                hasMedia={hasMedia}
                hasAskAgent={Boolean(props.onAskAgent)}
                typewriterMode={Boolean(props.typewriterMode)}
                popEpoch={showGutter ? popEpoch.value : 0}
                scope={scope}
                testId={props['data-testid']}
                renderCtx={renderCtx}
                coarseViewCtx={coarseViewCtx}
                pressCtx={pressCtx}
                blockCb={baseBlockCb}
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
                renderItem={row => {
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
                      <view className={e.canvas.listMeasure}>{renderBlockRow(blk, idx, false)}</view>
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
                onVisibleChange={props.nav ? props.nav.onVisibleChange : onBlocksShown}
                data-testid={props['data-testid'] && `${props['data-testid']}-blocks`}
                className={e.scroll.list}
              />
            );
          }

          return (
            <view className={e.canvas.base}>
              {renderTitleAndMoved()}
              {/* The blocks alone, so a child's place is the block's index. */}
              <view onReorder={reorderBlocks} className={e.blocks.base} data-testid={props['data-testid'] && `${props['data-testid']}-blocks`}>
                {doc.blocks.map((block, idx) => renderBlockRow(block, idx, true))}
              </view>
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
          className={isKeyboardBar ? cx(e.footer.keyboard, nestedBar && e.footer.keyboardStacked) : isMobileDock ? e.footer.mobileDock : cx(e.footer.base, stickyToolbar && floatsDock && e.footer.sticky)}
          style={isKeyboardBar ? { bottom: -dockBleed, paddingBottom: dockBleed + 4 } : undefined}
        >
          {nestedBar}
          <view className={isKeyboardBar ? e.footerInner.keyboard : e.footerInner.base}>
            {/* On touch the selected block's bar takes the dock: never under tall media or the keyboard. */}
            {dockedSelection ? renderSelectionBar(dockedSelection!, 'dock') : (floatsDock || isKeyboardBar) && toolbarPill}
            {dockedSelection ? null : isKeyboardBar ? (
              <Button label={jinshuText('@jinshu.editor.done')} size="sm" variant="tonal" onClick={endEditing} data-testid={props['data-testid'] && `${props['data-testid']}-done`} />
            ) : (floatsDock || props.toolbarActions || wordCount || chan || (saveAction && saveControl)) && (
              <view className={e.toolbarEnd.base}>
                {props.toolbarActions}
                {/* Only the editor holding the dock offers the utilities; the others keep their status, so a page shows one toolbar. */}
                {floatsDock && doc && (tools.has('source') || sourceState) && (
                  <Tooltip content={jinshuText(sourceState ? '@jinshu.editor.source.leave' : '@jinshu.editor.source.enter')} placement="top"><IconButton
                    label={jinshuText(sourceState ? '@jinshu.editor.source.leave' : '@jinshu.editor.source.enter')}
                    icon={'code'}
                    size="sm"
                    variant={sourceState ? 'tonal' : 'ghost'}
                    disabled={!sourceState && !canSource}
                    disabledMessage={profileProblems.length > 0 ? jinshuText('@jinshu.editor.source.unavailable', { reason: formatLineWith(profileProblems, jinshuText) }) : undefined}
                    loading={sourceState?.pending !== undefined}
                    onClick={() => (sourceState ? leaveSource() : enterSource())}
                    data-testid={props['data-testid'] && `${props['data-testid']}-source`}
                  /></Tooltip>
                )}
                {floatsDock && doc && !sourceState && (
                  <Menu
                    label={jinshuText('@jinshu.editor.docTools')}
                    placement="top"
                    size="sm"
                    items={[{ id: 'space-cjk', label: jinshuText('@jinshu.editor.spaceCjk'), onClick: runSpaceCjk }]}
                  >
                    <Tooltip content={jinshuText('@jinshu.editor.docTools')} placement="top"><IconButton label={jinshuText('@jinshu.editor.docTools')} icon="more" size="sm" /></Tooltip>
                  </Menu>
                )}
                {floatsDock && tools.has('find') && (
                  <Tooltip content={`${jinshuText('@jinshu.editor.find.toggle')} ${chordText('Mod+F')}`} placement="top"><IconButton label={jinshuText('@jinshu.editor.find.toggle')} icon="search" size="sm" variant={showFind.value ? 'tonal' : 'ghost'} onClick={() => (showFind.value ? showFind.set(false) : openFind(false))} /></Tooltip>
                )}
                {chan && (
                  <>
                    {floatsDock && tools.has('history') && <Popover
                      title={jinshuText('@jinshu.editor.history.titleCount', { count: history.length })}
                      placement="top"
                      alignment="end"
                      content={
                        <view className={e.history.base}>
                          {history.length === 0 ? (
                            <text className={e.history.empty}>{jinshuText('@jinshu.editor.history.empty')}</text>
                          ) : (
                            <scroll className={e.history.scroll}>
                              <view className={e.history.list}>
                                {[...history].reverse().map(entry => (
                                  <view key={entry.batchId} className={e.history.entry}>
                                    <view className={e.history.entryBody}>
                                      <text className={cx(e.history.note, entry.undone ? e.history.noteUndone : e.history.noteDone)}>
                                        {noteText(entry) || jinshuText('@jinshu.editor.history.entry', { count: entry.blockIds.length })}
                                      </text>
                                      <text className={e.history.origin}>{originName(entry.origin)}</text>
                                    </view>
                                    {!entry.undone && (
                                      <Button label={jinshuText('@jinshu.editor.undo')} size="sm" variant="ghost" onClick={() => sendMsg({ t: 'history', action: 'undo-batch', batchId: entry.batchId })} />
                                    )}
                                  </view>
                                ))}
                              </view>
                            </scroll>
                          )}
                        </view>
                      }
                    >
                      <Tooltip content={jinshuText('@jinshu.editor.history')} placement="top"><IconButton label={jinshuText('@jinshu.editor.history')} icon="clock" size="sm" /></Tooltip>
                    </Popover>}
                    {wordCount}
                    {saveControl}
                  </>
                )}
                {!chan && wordCount}
                {!chan && saveAction && saveControl}
              </view>
            )}
          </view>
        </view>
      )}

      {previewImage && (
        <Lightbox
          open
          onOpenChange={open => {
            if (!open) previewId.set(null);
          }}
          label={jinshuText('@jinshu.editor.selection.preview')}
          items={[{ src: props.resolveSrc ? props.resolveSrc(previewImage.src) : previewImage.src, alt: previewImage.alt ?? '' }]}
        />
      )}

      {selectedBlock && textDialogFor.value === selectedBlock.id && (selectedBlock.type === 'image' || selectedBlock.type === 'audio' || selectedBlock.type === 'file') && (
        <MediaTextDialog
          block={selectedBlock}
          cb={baseBlockCb}
          onClose={() => {
            textDialogFor.set(null);
            keysEpoch.set(keysEpoch.value + 1);
          }}
        />
      )}

      {tableOpen.value && !readOnly && (
        <TableSizeDialog
          onCancel={() => tableOpen.set(false)}
          onInsert={(rows, columns) => {
            tableOpen.set(false);
            quickInsert('table', undefined, { rows, columns });
          }}
        />
      )}

      {/* Leave guard confirmation dialog */}
      <Dialog
        open={guard.leaving !== null}
        onOpenChange={open => {
          if (open) return;
          leaving.set(null);
          guard.stay();
        }}
        label={jinshuText('@jinshu.editor.leave.title')}
        description={jinshuText('@jinshu.editor.leave.description')}
        actions={
          <>
            <Button label={jinshuText('@jinshu.editor.leave.stay')} variant="secondary" onClick={() => guard.stay()} />
            {canSave && (
              <Button
                label={leaving.value !== null ? jinshuText('@jinshu.editor.save.saving') : jinshuText('@jinshu.editor.leave.save')}
                variant="primary"
                disabled={leaving.value !== null}
                onClick={() => {
                  flushDrafts();
                  const requestId = newBlockId('save');
                  if (chan) {
                    leaving.set(requestId);
                    return sendMsg({ t: 'save', action: 'save', requestId });
                  }
                  const saved = saveAction ? runAction(saveAction) : undefined;
                  if (!saved) return guard.leave();
                  leaving.set(requestId);
                  saved.then(
                    () => {
                      if (leaving.value !== requestId) return;
                      leaving.set(null);
                      guard.leave();
                    },
                    () => {
                      if (leaving.value !== requestId) return;
                      leaving.set(null);
                      guard.stay();
                    },
                  );
                }}
              />
            )}
            <Button label={jinshuText('@jinshu.editor.leave.discard')} variant="destructive" onClick={() => guard.leave()} />
          </>
        }
      />
    </view>
  );
  if (!props.scrollable || virtualized) return editor;
  return (
    <scroll data-testid={props['data-testid']} className={cx(e.scroll.base, props.className)} onVisibleChange={props.nav ? props.nav.onVisibleChange : onBlocksShown}>
      {editor}
    </scroll>
  );
}

interface EditorRowController {
  clearRevealingAndReveal(blockId: string): void;
  markOpenedAndReveal(blockId: string): void;
  setHovered(blockId: string): void;
  clearHovered(blockId: string): void;
  setGutterAdd(blockId: string | null): void;
  focusTextBlock(block: JinshuBlock, textHit?: ClickEvent['text']): void;
  selectCoarseObject(blockId: string): void;
  selectBlock(blockId: string | null): void;
  moveAdjacent(blockId: string, step: -1 | 1): void;
  renderSelectionBar(block: JinshuBlock, place: 'float' | 'dock'): JSX.Element;
  openCaption(blockId: string): void;
  closeCaption(blockId: string): void;
  selectionKeys(block: JinshuBlock): EditorKeys;
  selectionSpace(block: JinshuBlock): void;
  pasteOnSelection(block: JinshuBlock, event: PasteEvent): void;
  answerUpload(blockId: string, action: 'retry' | 'dismiss'): void;
  buildBlockMenuEntries(block: JinshuBlock, idx: number, blockCount: number, isNonTextSelected: boolean): MenuEntry[];
  renderInsertPanel(key: string, afterOverride?: string | null): JSX.Element;
  renderActivity(act: AgentActivity): JSX.Element;
  renderSuggestionCard(sug: Suggestion, block: JinshuBlock | undefined): JSX.Element;
  renderSlashMenu(block: JinshuBlock, isActive: boolean): JSX.Element;
  renderActiveInlineOrMath(block: JinshuBlock, idx: number, isSlashOpen: boolean): JSX.Element;
}

interface EditorBlockRowProps {
  readonly block: JinshuBlock;
  readonly idx: number;
  readonly blockCount: number;
  readonly prevType: JinshuBlock['type'] | null;
  readonly isActive: boolean;
  readonly isOpening: boolean;
  readonly openingText: string | undefined;
  readonly openingItem: string | undefined;
  readonly isHovered: boolean;
  readonly isGutterAdd: boolean;
  readonly isSlashOpen: boolean;
  readonly isFindMatch: boolean;
  readonly isFindCurrent: boolean;
  readonly currentHit: FindHit | undefined;
  readonly isNonTextSelected: boolean;
  /** A block nested in this one that is selected (a columns child). */
  readonly selectedInside: string | null;
  readonly captionOpenId: string | null;
  readonly keysEpoch: number;
  readonly isRevealing: boolean;
  readonly shouldOpenAt: boolean;
  readonly focusMode: boolean;
  readonly dimmed: boolean;
  readonly isAgentChanged: boolean;
  readonly activity: AgentActivity | undefined;
  readonly suggestions: readonly Suggestion[] | undefined;
  readonly upload: UploadShown | undefined;
  readonly nestedUploads: Readonly<Record<string, UploadShown>> | undefined;
  readonly readOnly: boolean;
  readonly isDesktop: boolean;
  readonly isCoarse: boolean;
  readonly hasGutter: boolean;
  readonly hasMedia: boolean;
  readonly hasAskAgent: boolean;
  readonly typewriterMode: boolean;
  readonly popEpoch: number;
  readonly scope: string;
  readonly testId: string | undefined;
  readonly renderCtx: BlockRenderContext;
  readonly coarseViewCtx: BlockRenderContext;
  readonly pressCtx: BlockRenderContext;
  readonly blockCb: BlockEditorCallbacks;
  readonly ctrl: EditorRowController;
}

type RowLayoutProps = Pick<EditorBlockRowProps, 'block' | 'isRevealing' | 'shouldOpenAt' | 'ctrl'>;

function rowLayoutHandler({ block, isRevealing, shouldOpenAt, ctrl }: RowLayoutProps) {
  if (isRevealing) return () => ctrl.clearRevealingAndReveal(block.id);
  if (shouldOpenAt) return () => ctrl.markOpenedAndReveal(block.id);
  return undefined;
}

type IdleTextRowProps = RowLayoutProps & Pick<EditorBlockRowProps,
  'scope' | 'dimmed' | 'focusMode' | 'isFindMatch' | 'currentHit' | 'isAgentChanged' | 'renderCtx'
> & { readonly spacing: ReturnType<typeof blockTopSpacing> };

function IdleTextRow(props: IdleTextRowProps) {
  const { block, spacing, scope, dimmed, focusMode, isFindMatch, currentHit, isAgentChanged, renderCtx, ctrl } = props;
  return (
    <view
      id={`jinshu-${scope}-r-${block.id}`}
      onLayout={rowLayoutHandler(props)}
      style={dimmed ? FOCUS_DIM_STYLE : undefined}
      className={cx(spacing, e.textBlock.base, focusMode && e.block.focusable, isFindMatch && (currentHit ? e.block.findCurrent : e.block.findMatch))}
    >
      {isAgentChanged && <view aria-hidden className={e.block.agentChanged} />}
      <BlockBody block={currentHit ? withFoundMark(block, currentHit) : block} ctx={renderCtx} />
      <button
        aria-label={jinshuText('@jinshu.editor.edit.block', { id: block.id })}
        onClick={event => ctrl.focusTextBlock(block, event.text)}
        className={e.textBlock.hit}
      />
    </view>
  );
}

interface ObjectFrameProps {
  readonly block: JinshuBlock;
  readonly selected: boolean;
  readonly captionOpen: boolean;
  readonly keysEpoch: number;
  readonly upload: UploadShown | undefined;
  readonly isCoarse: boolean;
  /** What the block edits as while it takes presses (a table's grid, a columns block's editor); its reader body otherwise. */
  readonly live?: JSX.Element;
  readonly renderCtx: BlockRenderContext;
  readonly coarseViewCtx: BlockRenderContext;
  readonly pressCtx: BlockRenderContext;
  readonly blockCb: BlockEditorCallbacks;
  readonly ctrl: EditorRowController;
}

/**
 * A table, media, divider, columns or `x-` block in the editor, top-level or in a column. Before it is
 * selected a press selects it (on touch, wherever it lands); selected, it is outlined, its own controls
 * work, its caption edits in place, and with a mouse its bar floats over it and its keys reach it.
 */
function ObjectFrame(props: ObjectFrameProps) {
  const { block, selected, captionOpen, keysEpoch, upload, isCoarse, live, renderCtx, coarseViewCtx, pressCtx, blockCb, ctrl } = props;
  const media = isMediaBlock(block) ? block : null;
  const inPlace = media && selected ? inPlaceField(block, blockCb.format) : null;
  let body: JSX.Element;
  // A columns block's children stay editable whether or not it is selected.
  if (block.type === 'columns' && live) {
    body = live;
  } else if (!selected && isCoarse) {
    body = (
      <>
        <BlockBody block={block} ctx={coarseViewCtx} />
        {/* Laid over the block, not around it: a table's scroll cannot sit inside a button. */}
        <button
          aria-label={media ? mediaBlockName(media) : jinshuText('@jinshu.editor.selection.select')}
          onClick={() => ctrl.selectCoarseObject(block.id)}
          className={e.objectBlock.hit}
        />
      </>
    );
  } else if (!selected && media && block.type !== 'image') {
    body = <BlockBody block={block} ctx={pressCtx} />;
  } else {
    body = live ?? <BlockBody block={inPlace === 'caption' ? withoutCaption(block) : block} ctx={renderCtx} />;
  }
  const pct = upload ? Math.round(upload.ratio * 100) : 0;
  const replacing = upload !== undefined && upload.previewSrc !== undefined && !upload.failed;
  const previewSrc = replacing && renderCtx.resolveSrc ? renderCtx.resolveSrc(upload.previewSrc!) : upload?.previewSrc;
  return (
    <view className={cx(e.objectBlock.base, selected && e.objectBlock.selected)}>
      {/* First, so Tab goes on to the bar after it, and Shift+Tab comes back. */}
      {selected && !isCoarse && !captionOpen && (
        <input
          key={`keys-${keysEpoch}`}
          aria-label={media ? mediaBlockName(media) : jinshuText('@jinshu.blockType', { type: block.type })}
          value=""
          autoFocus
          onChange={text => { if (text.includes(' ')) ctrl.selectionSpace(block); }}
          onPaste={event => ctrl.pasteOnSelection(block, event)}
          keys={ctrl.selectionKeys(block)}
          className={e.objectBlock.keys}
        />
      )}
      {selected && !isCoarse && (
        <view className={e.selectionBar.anchor}>
          <view className={e.selectionBar.float}>{ctrl.renderSelectionBar(block, 'float')}</view>
        </view>
      )}
      {body}
      {replacing && (
        <view className={e.objectBlock.pending}>
          {block.type === 'image' && previewSrc && <image src={previewSrc} alt="" className={e.objectBlock.pendingPicture} />}
          <Progress label={jinshuText('@jinshu.editor.media.replacing')} value={pct} valueLabel={`${pct}%`} size="sm" className={e.objectBlock.pendingProgress} />
        </view>
      )}
      {inPlace && (block.type === 'image' || block.type === 'video') && (
        <MediaCaptionSlot
          block={block}
          cb={blockCb}
          editing={captionOpen}
          onEdit={() => ctrl.openCaption(block.id)}
          onDone={() => ctrl.closeCaption(block.id)}
        />
      )}
      {upload && !replacing && !upload.failed && (
        <Progress label={jinshuText('@jinshu.editor.uploading')} value={pct} valueLabel={`${pct}%`} size="sm" />
      )}
      {upload?.failed && (
        <view role="alert" className={e.objectBlock.failed}>
          <text className={e.objectBlock.failedText}>
            {jinshuText(upload.previewSrc !== undefined ? '@jinshu.editor.media.replaceFailed' : '@jinshu.editor.media.uploadFailed')}
          </text>
          <Button label={jinshuText('@jinshu.view.retry')} size="sm" variant="tonal" onClick={() => ctrl.answerUpload(block.id, 'retry')} />
          <Button label={jinshuText('@jinshu.editor.media.dismiss')} size="sm" variant="ghost" onClick={() => ctrl.answerUpload(block.id, 'dismiss')} />
        </view>
      )}
    </view>
  );
}

function EditorBlockRow(props: EditorBlockRowProps) {
  const {
    block,
    idx,
    blockCount,
    prevType,
    isActive,
    isOpening,
    openingText,
    openingItem,
    isHovered,
    isGutterAdd,
    isSlashOpen,
    isFindMatch,
    isFindCurrent,
    currentHit,
    isNonTextSelected,
    selectedInside,
    captionOpenId,
    keysEpoch,
    focusMode,
    dimmed,
    isAgentChanged,
    activity,
    suggestions,
    upload,
    nestedUploads,
    readOnly,
    isDesktop,
    isCoarse,
    hasGutter,
    hasMedia,
    popEpoch,
    scope,
    testId,
    renderCtx,
    coarseViewCtx,
    pressCtx,
    blockCb,
    ctrl,
  } = props;

  const spacing = blockTopSpacing(prevType, block.type);
  const showGutter = !readOnly && isDesktop && (isHovered || isActive || isGutterAdd);
  const effectiveCb = isOpening
    ? { ...blockCb, opening: { id: block.id, text: openingText ?? '', ...(openingItem !== undefined ? { item: openingItem } : {}) } }
    : blockCb;
  const blockMenuEntries = showGutter || isNonTextSelected
    ? ctrl.buildBlockMenuEntries(block, idx, blockCount, isNonTextSelected)
    : [];

  const onRowLayout = rowLayoutHandler(props);
  const hasOuterExtras = activity !== undefined || (suggestions !== undefined && suggestions.length > 0) || isSlashOpen;

  // Fast 4-node path for idle desktop inline text blocks when gutter handles are hidden and no outer extras exist.
  if (isDesktop && !showGutter && !hasOuterExtras && !readOnly && !isActive && isInlineTextBlock(block)) {
    return (
      <view
        id={`jinshu-${scope}-r-${block.id}`}
        onLayout={onRowLayout}
        onPointerEnter={() => ctrl.setHovered(block.id)}
        onPointerLeave={() => ctrl.clearHovered(block.id)}
        style={dimmed ? FOCUS_DIM_STYLE : undefined}
        className={cx(spacing, e.row.base, focusMode && e.block.focusable, isFindMatch && (isFindCurrent ? e.block.findCurrent : e.block.findMatch))}
      >
        <view className={e.gutter.base} />
        <view className={cx(e.block.body, e.textBlock.base)}>
          {isAgentChanged && <view aria-hidden className={e.block.agentChanged} />}
          <BlockBody block={isFindCurrent ? withFoundMark(block, currentHit) : block} ctx={renderCtx} />
          <button
            aria-label={jinshuText('@jinshu.editor.edit.block', { id: block.id })}
            onClick={event => ctrl.focusTextBlock(block, event.text)}
            className={e.textBlock.hit}
          />
        </view>
      </view>
    );
  }

  const bodyContent = (
    <>
      {isAgentChanged && <view aria-hidden className={e.block.agentChanged} />}
      {!readOnly && block.type === 'columns' ? (
            (() => {
              const frameOf = (child: JinshuBlock, live?: JSX.Element) => (
                <ObjectFrame
                  block={child}
                  selected={child.id === block.id ? isNonTextSelected : child.id === selectedInside}
                  captionOpen={captionOpenId === child.id}
                  keysEpoch={keysEpoch}
                  upload={child.id === block.id ? upload : nestedUploads?.[child.id]}
                  isCoarse={isCoarse}
                  live={live}
                  renderCtx={renderCtx}
                  coarseViewCtx={coarseViewCtx}
                  pressCtx={pressCtx}
                  blockCb={effectiveCb}
                  ctrl={ctrl}
                />
              );
              const editor = (
                <ColumnsBlockEditor
                  block={block}
                  cb={effectiveCb}
                  renderFallback={fallbackRendererFor(renderCtx)}
                  renderObject={child => frameOf(child)}
                  selectedChildId={selectedInside}
                />
              );
              // Framed either way, so selecting it does not remount the editor and lose its open child.
              return frameOf(block, editor);
            })()
          ) : !readOnly && block.type === 'list' ? (
            // Opened at an item from outside (a Backspace from below), the editor starts over to take it.
            <ListBlockEditor
              key={isOpening ? `open-${openingItem ?? ''}` : 'list'}
              block={block}
              cb={effectiveCb}
              renderFallback={fallbackRendererFor(renderCtx)}
            />
          ) : !readOnly && block.type === 'callout' ? (
            <CalloutBlockEditor block={block} cb={effectiveCb} />
          ) : !readOnly && block.type === 'quote' ? (
            <QuoteBlockEditor block={block} cb={effectiveCb} />
          ) : !readOnly && block.type === 'details' ? (
            <DetailsBlockEditor block={block} cb={effectiveCb} />
          ) : !readOnly && block.type === 'code' ? (
            <CodeBlockEditor block={block} cb={effectiveCb} />
          ) : isActive && (block.type === 'math' || isInlineTextBlock(block)) ? (
            ctrl.renderActiveInlineOrMath(block, idx, isSlashOpen)
          ) : !readOnly && isInlineTextBlock(block) ? (
            <view className={e.textBlock.base}>
              <BlockBody block={isFindCurrent ? withFoundMark(block, currentHit) : block} ctx={renderCtx} />
              <button
                aria-label={jinshuText('@jinshu.editor.edit.block', { id: block.id })}
                onClick={event => ctrl.focusTextBlock(block, event.text)}
                className={e.textBlock.hit}
              />
            </view>
          ) : !readOnly ? (
            <ObjectFrame
              block={block}
              selected={isNonTextSelected}
              captionOpen={captionOpenId === block.id}
              keysEpoch={keysEpoch}
              upload={upload}
              isCoarse={isCoarse}
              live={block.type === 'table' ? <TableBlockEditor block={block} cb={effectiveCb} /> : undefined}
              renderCtx={renderCtx}
              coarseViewCtx={coarseViewCtx}
              pressCtx={pressCtx}
              blockCb={effectiveCb}
              ctrl={ctrl}
            />
          ) : (
            <BlockBody block={block} ctx={renderCtx} />
          )}
    </>
  );

  if (!isDesktop && !hasOuterExtras) {
    return (
      <view
        id={`jinshu-${scope}-r-${block.id}`}
        onLayout={onRowLayout}
        style={dimmed ? FOCUS_DIM_STYLE : undefined}
        className={cx(spacing, e.block.body, focusMode && e.block.focusable, isFindMatch && (isFindCurrent ? e.block.findCurrent : e.block.findMatch))}
      >
        {bodyContent}
      </view>
    );
  }

  return (
    <view
      id={`jinshu-${scope}-r-${block.id}`}
      onLayout={onRowLayout}
      onPointerEnter={isDesktop ? () => ctrl.setHovered(block.id) : undefined}
      onPointerLeave={isDesktop ? () => ctrl.clearHovered(block.id) : undefined}
      style={dimmed ? FOCUS_DIM_STYLE : undefined}
      className={cx(spacing, e.block.base, focusMode && e.block.focusable, isFindMatch && (isFindCurrent ? e.block.findCurrent : e.block.findMatch))}
    >
      {activity !== undefined && <view className={cx(hasGutter && e.gutter.indent)}>{ctrl.renderActivity(activity)}</view>}
      <view className={e.row.base}>
        {/* Quiet left gutter: true floating Popover (+) and Menu (⋮) with zero layout shift */}
        {isDesktop && (
          <view className={e.gutter.base}>
            {showGutter && (
              <view className={e.gutter.handles}>
                <view reorderHandle aria-label={jinshuText('@jinshu.editor.block.move', { number: idx + 1 })} className={e.grip.gutter}>
                  <Icon name="grip" size="sm" />
                </view>
                <Popover
                  key={`gpop-${block.id}-${popEpoch}`}
                  label={jinshuText('@jinshu.editor.insert.below')}
                  onOpenChange={open => ctrl.setGutterAdd(open ? block.id : null)}
                  panelClassName={e.insertPanel.panel}
                  content={ctrl.renderInsertPanel(`g-${block.id}`, block.id)}
                >
                  <Tooltip content={jinshuText('@jinshu.editor.insert.below')} placement="bottom"><IconButton label={jinshuText('@jinshu.editor.insert.below')} icon="add" size="sm" /></Tooltip>
                </Popover>

                <Menu label={jinshuText('@jinshu.editor.blockMenu')} size="sm" items={blockMenuEntries}>
                  <Tooltip content={jinshuText('@jinshu.editor.blockMenu')} placement="bottom"><IconButton label={jinshuText('@jinshu.editor.blockMenu')} icon="more-vertical" size="sm" /></Tooltip>
                </Menu>
              </view>
            )}
          </view>
        )}

        {/* Block body: 1:1 geometry between read & edit states */}
        <view className={e.block.body}>
          {bodyContent}
        </view>
      </view>

      {/* In-place AI suggestions for this block */}
      {suggestions !== undefined && suggestions.length > 0 && (
        <view id={`jinshu-${scope}-s-${block.id}`} className={cx(hasGutter && e.gutter.indent, e.suggestions.base)}>
          {suggestions.map(sug => ctrl.renderSuggestionCard(sug, block))}
        </view>
      )}

      {/* Keyboard-navigable `/` Slash Command Palette */}
      {isSlashOpen && ctrl.renderSlashMenu(block, isActive)}
    </view>
  );
}
