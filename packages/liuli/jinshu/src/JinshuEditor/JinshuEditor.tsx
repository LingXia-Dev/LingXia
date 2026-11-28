import {
  cx,
  reveal,
  useChannel,
  useId,
  useLeaveGuard,
  useLocal,
  useView,
  type Child,
  type PasteEvent,
} from '@lingxia/view';
import { Badge } from '@liulidesign/core/Badge';
import { Button } from '@liulidesign/core/Button';
import { Dialog } from '@liulidesign/core/Dialog';
import { Lightbox } from '@liulidesign/core/Lightbox';
import { DropdownMenu, type DropdownMenuEntry } from '@liulidesign/core/DropdownMenu';
import { Tooltip } from '@liulidesign/core/Tooltip';
import { ToggleButton } from '@liulidesign/core/ToggleButton';
import { IconButton, type IconButtonProps } from '@liulidesign/core/IconButton';
import { Popover } from '@liulidesign/core/Popover';
import { ProgressBar } from '@liulidesign/core/ProgressBar';
import {
  callout,
  codeBlock,
  columns,
  details,
  divider,
  extractOutline,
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
import type { AgentActivity, AgentBatch, ChannelClientMsg, ChannelServerMsg } from '../source/types';
import { BlockBody, JinshuSkeleton, blockTopSpacing, renderBlock, type BlockRenderContext, type CustomBlockRenderer } from '../internal/Blocks';
import { renderInlineRuns, type InlineAtomRenderer } from '../internal/InlineRuns';
import { useJinshuChannelContext, type JinshuChannelAction } from '../internal/channel';
import { MathFormulaView } from '../internal/MathView';
import { scrollToInPage, type JinshuNavHandle } from '../internal/nav';
import { jinshuViewRecipe as r } from '../JinshuView/JinshuView.recipe';
import { formatLineWith, formatWordsWith } from '../i18n/formatWords';
import { jinshuText } from '../i18n/text';
import {
  CalloutBlockEditor,
  CodeBlockEditor,
  ColumnsBlockEditor,
  DetailsBlockEditor,
  ImageBlockInspector,
  ListBlockEditor,
  MediaBlockInspector,
  QuoteBlockEditor,
  TableBlockEditor,
  type BlockEditorCallbacks,
} from './BlockEditors';
import { jinshuEditorRecipe as e } from './JinshuEditor.recipe';
import { stableCallbacks } from '../internal/stable';
import {
  linkAt,
  markSpanAt,
  SHORTHAND_MARKS,
  splitAt,
  toggleMarkAt,
  type TextRange,
  atomsIn,
  inlinesToShorthand,
  shorthandToInlines,
} from './inlineMarkdown';

export { JinshuProvider, type JinshuChannelAction, type JinshuProviderProps } from '../internal/channel';
export type { CustomBlockRenderer } from '../internal/Blocks';
export type { InlineAtomRenderer } from '../internal/InlineRuns';
export type { JinshuNavHandle } from '../internal/nav';

export interface JinshuEditorProps {
  /** The page's `syncDoc` action, which Logic answers with `source.serve`: edits, history, saving, the review queue and agent changes all go through the source. */
  readonly channel?: JinshuChannelAction;
  /** Which document `channel` serves. */
  readonly docKey?: string;
  /** The document, held by the page, when there is no `channel`; each edit comes back through `onOps`. */
  readonly doc?: JinshuDocument;
  /** The ops of each edit to `doc`, for the page to apply with `applyOps`. */
  readonly onOps?: (ops: readonly AnyJinshuOp[]) => void;
  /** Read-only: hides editing chrome, keeps selection and copy. */
  readonly isReadOnly?: boolean;
  /** Pins the bottom formatting bar and any open top search or review bar while scrolling. @default true */
  readonly isToolbarSticky?: boolean;
  /** Extra quiet action(s) beside the status controls at the end of the bottom bar. */
  readonly toolbarActions?: Child;
  /** Hands blocks to the app's agent as context; offered in each block's menu when set. */
  readonly onAskAgent?: (blockIds: readonly string[]) => void;
  /** Enable `useLeaveGuard` when draft has unsaved changes. @default true */
  readonly hasLeaveGuard?: boolean;
  /** Unsaved changes, for the leave guard and the toolbar's Save; on a live `channel` the source's, else `saveStatus === 'dirty'`. */
  readonly isDirty?: boolean;
  /** Where saving stands; on a live `channel` the source sends it. The toolbar shows it, with Save or Retry. */
  readonly saveStatus?: 'saved' | 'dirty' | 'saving' | 'failed';
  /** Shared with a `JinshuOutline` from `useJinshuNav()`. */
  readonly nav?: JinshuNavHandle;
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
  /** Renderers for the app's own block types, keyed by `x-scope-name`; they edit through their attrs. */
  readonly customBlocks?: Readonly<Record<string, CustomBlockRenderer>>;
  /** Renderers for the app's own inline atoms, keyed by `x-scope-name`. */
  readonly customInlines?: Readonly<Record<string, InlineAtomRenderer>>;
  /** As on JinshuView. */
  readonly onLinkPress?: (info: { readonly blockId: string; readonly href: string }) => void;
  /** As on JinshuView. */
  readonly onFileAction?: (info: { readonly blockId: string; readonly src: string; readonly action: 'download' }) => void;
  readonly className?: string;
  readonly 'data-testid'?: string;
}

interface EditorLiveState {
  readonly doc: JinshuDocument | null;
  readonly revision: number;
  readonly suggestions: readonly Suggestion[];
  readonly conflicts: readonly ConflictItem[];
  readonly history: readonly HistoryEntry[];
  readonly canUndo: boolean;
  readonly canRedo: boolean;
  readonly filePolicy?: FilePolicy;
  readonly hasMedia?: boolean;
  readonly format?: JinshuFormat;
  readonly autoSave?: boolean;
  /** Where saving stands, as the source sends it. */
  readonly saveState?: { readonly dirty: boolean; readonly saveStatus: 'saved' | 'dirty' | 'saving' | 'failed' };
  /** Upload progress by block id, 0–1, while a picked file uploads. */
  readonly uploads?: Readonly<Record<string, number>>;
  readonly saveRequest?: { readonly origin: Origin; readonly summary?: string } | null;
  readonly activities?: readonly AgentActivity[];
  /** Agent batches the person has not dismissed or undone yet. */
  readonly agentBatches?: readonly AgentBatch[];
  readonly streamPreview?: {
    readonly streamId: string;
    readonly origin: Origin;
    readonly blocks: readonly JinshuBlock[];
    readonly status: 'streaming' | 'done' | 'aborted';
  } | null;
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
// Where the caret or selection is in the open text field, by its draft cell; read when a format applies, so moving it renders nothing.
const selections = new WeakMap<object, TextRange & { readonly id: string | null }>();
const MARKS = SHORTHAND_MARKS;
// Block editors holding a field open, per editor, with how to save and close each.
const openEditors = new WeakMap<object, Map<string, { readonly close: () => void; readonly save: () => void }>>();
// A page-held document comes back only on the page's next render; edits made before then build on this copy.
const heldDocs = new WeakMap<object, { readonly from: JinshuDocument; readonly doc: JinshuDocument }>();

function holdsBlock(doc: JinshuDocument | null, id: string): boolean {
  let found = false;
  if (doc) walkBlocks(doc.blocks, blk => { if (blk.id === id) found = true; });
  return found;
}

/** A field the reader sees, with the text op target that edits it. */
interface TextField {
  readonly target: TextTarget;
  readonly text: string;
  /** Absent for code, whose text carries no marks. */
  readonly runs?: readonly Inline[];
}
const textFieldCache = new WeakMap<JinshuBlock, readonly TextField[]>();

/** Every piece of text the reader sees in `block` and the blocks inside it, as Find searches it. */
function textFields(block: JinshuBlock): readonly TextField[] {
  const hit = textFieldCache.get(block);
  if (hit) return hit;
  const out: TextField[] = [];
  const runs = (target: TextTarget, inlines: readonly Inline[] | undefined) => {
    if (inlines && inlines.length > 0) out.push({ target, text: inlinePlainProjection(inlines), runs: inlines });
  };
  walkBlocks([block], blk => {
    if (blk.type === 'paragraph' || blk.type === 'heading') runs({ blockId: blk.id }, blk.runs);
    else if (blk.type === 'list') for (const item of blk.items) runs({ blockId: item.id }, item.runs);
    else if (blk.type === 'table') for (const row of blk.rows) row.cells.forEach((cell, col) => runs({ blockId: blk.id, field: { cell: [row.id, col] } }, cell));
    else if (blk.type === 'callout') runs({ blockId: blk.id, field: 'title' }, blk.title);
    else if (blk.type === 'details') runs({ blockId: blk.id, field: 'summary' }, blk.summary);
    else if (blk.type === 'image' || blk.type === 'video') runs({ blockId: blk.id, field: 'caption' }, blk.caption);
    else if (blk.type === 'code') out.push({ target: { blockId: blk.id, field: 'code' }, text: blk.code });
  });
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
    else if (block.type === 'table') for (const row of block.rows) for (const cell of row.cells) runs(cell);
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
  if ((next.title ?? '') !== (prev.title ?? '')) ops.push({ op: 'setMeta', title: next.title ?? '' });
  const frontMatter = (d: JinshuDocument) => (d.meta as { frontMatter?: unknown } | undefined)?.frontMatter;
  // `null` removes it: an absent value would not survive the channel.
  if (frontMatter(next) !== frontMatter(prev)) ops.push({ op: 'setMeta', meta: { frontMatter: frontMatter(next) ?? null } });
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
    case 'paragraph': return { op: 'setType', id: block.id, type: 'paragraph', noteWord: note('@jinshu.note.turnInto', { kind }) };
    case 'h1': case 'h2': case 'h3': case 'h4': {
      const level = Number(kind.slice(1)) as HeadingLevel;
      return { op: 'setType', id: block.id, type: 'heading', level, noteWord: note('@jinshu.note.turnInto', { kind: 'heading', level }) };
    }
    case 'bullet': case 'ordered': case 'task':
      if (block.type === 'list') return { op: 'update', id: block.id, attrs: { style: kind }, noteWord: note('@jinshu.note.listStyle') };
      return { op: 'setType', id: block.id, type: 'list', style: kind, noteWord: note('@jinshu.note.turnInto', { kind }) };
    case 'quote': return { op: 'setType', id: block.id, type: 'quote', noteWord: note('@jinshu.note.turnInto', { kind }) };
    case 'callout': return { op: 'setType', id: block.id, type: 'callout', tone: 'info', noteWord: note('@jinshu.note.turnInto', { kind }) };
    case 'code': return { op: 'setType', id: block.id, type: 'code', language: 'text', noteWord: note('@jinshu.note.turnInto', { kind }) };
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

// No label: the person editing is named in their own language when drawn.
const HUMAN_ORIGIN: Origin = { kind: 'human', id: 'editor' };

/** Who made a change, as the history and review show it. During render only. */
function originName(origin: Origin): string {
  const name = origin.label ?? (origin.kind === 'human' ? jinshuText('@jinshu.editor.origin.you') : origin.id);
  return origin.via ? jinshuText('@jinshu.editor.origin.via', { name, via: origin.via }) : name;
}

/** A history or suggestion note: the editor's word, else the writer's text. During render only. */
function noteText(item: { readonly note?: string; readonly noteWord?: NoteWord }): string | undefined {
  if (item.noteWord) {
    try {
      return jinshuText(item.noteWord.key, item.noteWord.args);
    } catch {
      // A note from a newer editor whose word this build lacks falls back to its text.
    }
  }
  return item.note;
}

/** The top-level block that holds `id`, for marks and jumps on nested changes. */
function topLevelOf(id: string, doc: JinshuDocument): string | null {
  if (doc.blocks.some(b => b.id === id)) return id;
  return doc.blocks.find(b => JSON.stringify(b).includes(`"id":"${id}"`))?.id ?? null;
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
    columns: [1, 2, 3, 4, 5, 6].map(column => jinshuText('@jinshu.editor.seed.column', { column })),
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
    case 'code': return codeBlock('ts', '// code');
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

/** Clones a block with fresh IDs for Duplicate. */
function duplicateBlockInput(block: JinshuBlock): BlockInput {
  const copy = JSON.parse(JSON.stringify(block)) as Record<string, unknown>;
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
    const owner = doc.blocks.find(b => JSON.stringify(b).includes(`"id":"${id}"`));
    if (owner) return owner.id;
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
  const hoverGrid = useLocal<{ readonly r: number; readonly c: number }>(`jinshu-tbl-pick-${nameKey}`, { r: 2, c: 3 });
  const gr = hoverGrid.value.r;
  const gc = hoverGrid.value.c;
  const blocks = SLASH_ITEMS.filter(item => !item.media && item.id !== 'table' && item.id !== 'paragraph' && allows(item.id));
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
      <view className={e.tablePicker.base}>
        <view className={e.tablePicker.header}>
          <text className={e.tablePicker.title}>{blockTypeLabel('table')}</text>
          <text className={e.tablePicker.size}>{`${gr} × ${gc}`}</text>
        </view>
        <view className={e.tablePicker.grid}>
          {[1, 2, 3, 4].map(rIdx => (
            <view key={`gr-${rIdx}`} className={e.tablePicker.row}>
              {[1, 2, 3, 4, 5, 6].map(cIdx => {
                const lit = rIdx <= gr && cIdx <= gc;
                return (
                  <button
                    key={`gc-${rIdx}-${cIdx}`}
                    aria-label={jinshuText('@jinshu.editor.insert.tableSize', { rows: rIdx, columns: cIdx })}
                    onPointerEnter={() => hoverGrid.set({ r: rIdx, c: cIdx })}
                    onClick={() => onPickTable(rIdx, cIdx)}
                    className={cx(e.tablePicker.cell, lit ? e.tablePicker.cellLit : e.tablePicker.cellIdle)}
                  />
                );
              })}
            </view>
          ))}
        </view>
      </view>
    </view>
  );
}

/** Each match of `needle` in `text`, ignoring case, left to right, as `[from, to]`. */
function findMatches(text: string, needle: string): [number, number][] {
  const out: [number, number][] = [];
  const pattern = new RegExp(needle.replace(/[.*+?^${}()|[\]\\]/g, '\\$&'), 'giu');
  for (const m of text.matchAll(pattern)) out.push([m.index, m.index + m[0].length]);
  return out;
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
 * - Floating `<Popover>` / `<DropdownMenu>` for block handles (`+` / `⋮`), Link insertion, Formula live preview, History, and `+ Add` Table Grid Picker.
 * - Direct in-place editing with auto-growing `<textarea maxRows>`, table edge bars with a danger preview, and in-place AI suggestion diff review.
 */
export function JinshuEditor(props: JinshuEditorProps) {
  const { env } = useView();
  const ownScope = useId();
  // Driven by a nav, the editor takes its scope so the nav's `scrollTo` finds the blocks.
  const scope = props.nav ? props.nav.scope : ownScope;
  const ctxChannel = useJinshuChannelContext();
  const activeChannel = props.channel ?? ctxChannel;
  const docKey = props.docKey ?? 'default';

  const live = useLocal<any>(`jinshu-ed-live-${docKey}`, {
    doc: null,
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

  const seed = blockSeeds();
  const editingTitle = useLocal<boolean>(`jinshu-ed-title-ed-${docKey}`, false);
  const titleDraft = useLocal<string>(`jinshu-ed-title-val-${docKey}`, '');
  const activeId = useLocal<string | null>(`jinshu-ed-active-${docKey}`, null);
  const draftText = useLocal<string>(`jinshu-ed-draft-${docKey}`, '');
  // Which ends of the bottom toolbar's scroll are reached; a cut end fades to say there is more.
  const barEdges = useLocal<{ start: boolean; end: boolean }>('bar-edges', { start: true, end: true });
  // Measured, since a row that grows (the phone bar opening) runs under its end without a scroll event.
  const barWidths = useLocal<{ frame: number; row: number }>('bar-widths', { frame: 0, row: 0 });
  // Whether text is selected, and the marks around the caret: written only when they change.
  const caretMarks = useLocal(`jinshu-ed-marks-${docKey}`, '');
  const fieldId = useId();
  const opening = useLocal<{ readonly id: string; readonly text: string } | null>(`jinshu-ed-opening-${docKey}`, null);
  const hoveredId = useLocal<string | null>(`jinshu-ed-hover-${docKey}`, null);
  const openedAt = useLocal(`jinshu-ed-opened-at-${docKey}`, '');
  const selectedNonTextId = useLocal<string | null>(`jinshu-ed-sel-nt-${docKey}`, null);
  /** A block just made from the toolbar, scrolled to once it is laid out. */
  const revealing = useLocal<string | null>(`jinshu-ed-revealing-${docKey}`, null);
  const slashAfterId = useLocal<string | null>(`jinshu-ed-slash-${docKey}`, null);
  const slashQuery = useLocal<string>(`jinshu-ed-slash-q-${docKey}`, '');
  const slashIndex = useLocal<number>(`jinshu-ed-slash-idx-${docKey}`, 0);
  const showFind = useLocal<boolean>(`jinshu-ed-find-open-${docKey}`, false);
  const findQuery = useLocal<string>(`jinshu-ed-find-q-${docKey}`, '');
  const replaceQuery = useLocal<string>(`jinshu-ed-repl-q-${docKey}`, '');
  const queueCursor = useLocal<number>(`jinshu-ed-queue-cur-${docKey}`, 0);
  const changeCursor = useLocal(`jinshu-ed-change-at-${docKey}`, { batch: '', at: 0 });
  // The selected block shows its inspector only after "properties".
  const inspecting = useLocal<boolean>(`jinshu-ed-inspect-${docKey}`, false);
  const previewId = useLocal<string | null>(`jinshu-ed-preview-${docKey}`, null);
  // Source mode: the whole document as one Markdown text, parsed back on leaving.
  // `useLocal` cannot type a document (open records), so the state is held as `any` and read through SourceState.
  const source = useLocal<any>(`jinshu-ed-source-${docKey}`, null) as { value: SourceState | null; set(next: SourceState | null): void };

  // Link & Equation popover state (triggers own open/close via native popoverTarget; incrementing epoch closes after insert)
  const popEpoch = useLocal<number>(`jinshu-ed-pop-ep-${docKey}`, 0);
  const linkLabel = useLocal<string>(`jinshu-ed-link-lbl-${docKey}`, '');
  const linkHref = useLocal<string>(`jinshu-ed-link-href-${docKey}`, 'https://');
  const mathDraft = useLocal<string>(`jinshu-ed-math-val-${docKey}`, '\\frac{-b \\pm \\sqrt{b^2 - 4ac}}{2a}');
  const gutterAddId = useLocal<string | null>(`jinshu-ed-gadd-${docKey}`, null);

  const chan = activeChannel
    ? useChannel(`jinshu-editor-${docKey}`, activeChannel, {
        params: { doc: docKey, role: 'editor' },
        onData(msg: ChannelServerMsg) {
          const cur = live.value as EditorLiveState;
          if (msg.t === 'snapshot') {
            live.set({
              ...cur,
              doc: msg.doc as JinshuDocument,
              revision: msg.revision,
              filePolicy: msg.policy?.filePolicy ?? cur.filePolicy,
              hasMedia: msg.policy?.hasMedia ?? cur.hasMedia,
              format: msg.policy?.format ?? cur.format,
              autoSave: msg.policy?.autoSave === true,
            });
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
          } else if (msg.t === 'saveRequest') {
            live.set({ ...cur, saveRequest: { origin: msg.origin, ...(msg.summary ? { summary: msg.summary } : {}) } });
          } else if (msg.t === 'activity') {
            live.set({ ...cur, activities: msg.activities as AgentActivity[] });
          } else if (msg.t === 'agentBatches') {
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
          } else if (msg.t === 'saveState') {
            live.set({ ...cur, saveState: { dirty: msg.dirty, saveStatus: msg.saveStatus } });
          } else if (msg.t === 'saveResult' && msg.requestId === leaving.value) {
            // Save and leave: leave only once the save landed; a conflict or failure stays to show it.
            leaving.set(null);
            guard.answer(msg.ok);
          } else if (msg.t === 'uploadProgress') {
            const uploads = { ...(cur.uploads ?? {}) };
            if (msg.ratio >= 1) delete uploads[msg.blockId];
            else uploads[msg.blockId] = msg.ratio;
            live.set({ ...cur, uploads });
          } else if (msg.t === 'file' && source.value?.fetching) {
            source.set({ text: msg.text, entered: cur.doc as JinshuDocument, enteredText: msg.text, base: msg.revision });
          } else if (msg.t === 'ack' && source.value?.pending === msg.batchId) {
            source.set(null);
          } else if (msg.t === 'reject' && leaving.value !== null && source.value?.pending !== msg.batchId) {
            // A flushed draft was refused: leaving now would lose it.
            leaving.set(null);
            guard.answer(false);
            if (msg.snapshot) live.set({ ...cur, doc: msg.snapshot as JinshuDocument, revision: msg.revision ?? cur.revision });
          } else if (msg.t === 'reject' && source.value?.pending === msg.batchId) {
            // The text stays: the person decides what to do with it.
            const stale = msg.problems.some(p => p.code === 'STALE_BLOCK');
            source.set({ ...source.value, pending: undefined, refused: { stale, words: formatWordsWith(msg.problems, jinshuText) } });
            if (msg.snapshot) live.set({ ...cur, doc: msg.snapshot as JinshuDocument, revision: msg.revision ?? cur.revision });
          } else if (msg.t === 'reject' && msg.snapshot) {
            live.set({
              ...cur,
              doc: msg.snapshot as JinshuDocument,
              revision: msg.revision ?? cur.revision,
            });
          }
        },
      })
    : null;

  const sourceSave = activeChannel ? (live.value as EditorLiveState).saveState : undefined;
  const saveStatus = props.saveStatus ?? sourceSave?.saveStatus;
  const isDirty = props.isDirty ?? sourceSave?.dirty ?? saveStatus === 'dirty';
  // The save "Save and leave" waits for; the guard stays up meanwhile, or turning clean would answer "stay".
  const leaving = useLocal<string | null>(`jinshu-ed-leaving-${docKey}`, null);
  const guard = useLeaveGuard(`jinshu-draft-${docKey}`, {
    enabled: !props.isReadOnly && props.hasLeaveGuard !== false && (isDirty || leaving.value !== null),
  });

  /** Puts text still in open fields into the document; the fields stay open. */
  const flushDrafts = () => {
    const cur = live.value as EditorLiveState;
    const block = cur.doc?.blocks.find(b => b.id === activeId.value);
    if (block && (block.type === 'paragraph' || block.type === 'heading' || block.type === 'math') && slashAfterId.value !== block.id) {
      commitActiveDraft(block, draftText.value, cur.revision);
    }
    // An open list, quote, callout, code block or table cell saves too.
    for (const { save } of openEditors.get(activeId)?.values() ?? []) {
      try {
        save();
      } catch {
        // Its block left the document; nothing is left to save.
      }
    }
  };

  const liveState = live.value as EditorLiveState;
  const doc = activeChannel ? liveState.doc : (props.doc ?? null);
  const suggestions = liveState.suggestions;
  const conflicts = liveState.conflicts;
  const history = liveState.history;
  const saveRequest = liveState.saveRequest;
  const streamPreview = liveState.streamPreview;
  const activities = liveState.activities ?? [];
  const agentBatches = liveState.agentBatches ?? [];
  const readOnly = props.isReadOnly === true;
  const stickyToolbar = props.isToolbarSticky !== false;
  const isDesktop = env.pointer === 'fine' && env.sizeClass === 'regular';
  const isCoarse = env.pointer === 'coarse';
  // A large screen, touch or not: room for the common inserts in the bar.
  const isWide = env.sizeClass === 'regular';
  const docFormat: JinshuFormat = props.format ?? liveState.format ?? 'json';
  const allows = (what: Parameters<typeof formatAllows>[1]) => formatAllows(docFormat, what);
  const dialect: Dialect = { dialect: docFormat === 'markdown' ? 'markdown' : 'jinshu' };

  /** A new block without the fields the format cannot hold, such as a callout's title in Markdown. */
  const fitFormat = (blk: BlockInput): BlockInput => {
    if (docFormat === 'json') return blk;
    const out: Record<string, unknown> = { ...blk };
    for (const field of OPTIONAL_FIELDS) if (field in out && !allows({ block: blk.type, field })) delete out[field];
    return out as unknown as BlockInput;
  };

  const sendMsg = (msg: ChannelClientMsg) => {
    chan?.send(msg);
  };

  /** The document with every edit sent so far, read in a handler: the render's `doc` lags one behind. */
  const currentDoc = (): JinshuDocument | null => {
    if (activeChannel) return (live.value as EditorLiveState).doc;
    const held = heldDocs.get(activeId);
    return held && held.from === props.doc ? held.doc : (props.doc ?? null);
  };

  /** Sends one human batch; returns its id on a live channel. */
  const dispatchOps = (ops: readonly AnyJinshuOp[], base = liveState.revision): string | undefined => {
    if (readOnly || ops.length === 0) return undefined;
    // Applied here first, so the page shows it at once (keys typed while a line-start rule swaps the field
    // land in the new one); the ops sent on carry the ids this made, so the owner's copy agrees.
    const from = currentDoc();
    const local = from ? applyOps(from, ops, undefined, { format: docFormat }) : null;
    const applied = local && !local.problems.some(p => p.severity === 'error') ? local : null;
    const sent = applied?.ops ?? ops;
    if (chan) {
      // Logic's snapshot replaces this copy. A batch the page cannot apply alone waits for Logic.
      if (applied) live.set({ ...(live.value as EditorLiveState), doc: applied.doc });
      const batch: OpBatch = { batchId: newBlockId('ed'), origin: HUMAN_ORIGIN, base, ops: sent, mode: 'direct' };
      sendMsg({ t: 'ops', batch });
      return batch.batchId;
    }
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
    return block.type === 'math' ? [{ op: 'update', id: block.id, attrs: { latex: nextValue } }] : [];
  };

  const commitActiveDraft = (block: JinshuBlock, nextValue: string, base?: number) => {
    const ops = draftOps(block, nextValue);
    if (ops.length > 0) dispatchOps(ops, base);
  };

  /**
   * Turning `block` into `kind`, with the open field's text written in first, as ops and the block they
   * make; null when it would lose content or the format cannot hold the result.
   */
  const turnIntoPlan = (block: JinshuBlock, kind: string): { readonly ops: readonly AnyJinshuOp[]; readonly made: JinshuBlock } | null => {
    const op = turnIntoOp(block, kind);
    if (!op || !doc) return null;
    const typed = block.id === activeId.value ? draftOps(block, draftText.value) : [];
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
    if (plan.made.type === 'paragraph' || plan.made.type === 'heading') draftText.set(shorthandOf(plan.made, dialect));
    else activeId.set(null);
  };

  /** One selected block at a time; selecting closes the inspector and ends text editing. */
  const selectBlock = (blockId: string | null) => {
    if (blockId !== selectedNonTextId.value) inspecting.set(false);
    selectedNonTextId.set(blockId);
  };

  const focusBlock = (block: JinshuBlock) => {
    if (readOnly) return;
    if (activeId.value && doc && activeId.value !== block.id) {
      const prev = doc.blocks.find(b => b.id === activeId.value);
      if (prev && isInlineTextBlock(prev)) commitActiveDraft(prev, draftText.value);
    }
    slashAfterId.set(null);
    slashQuery.set('');
    slashIndex.set(0);
    selectBlock(null);
    activeId.set(block.id);
    draftText.set(shorthandOf(block, dialect));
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

  const pickMedia = (kind: MediaKind, afterId: string | null, replacingId?: string) => {
    if (readOnly) return;
    sendMsg({ t: 'media', action: 'pick', kind, at: afterId ? { after: afterId } : { end: 'doc' }, ...(replacingId ? { replacingId } : {}) });
  };

  /**
   * A paste into the open text field. HTML, or plain text with line breaks, that reads as blocks splits
   * the block at the selection and goes in between, in one undo step; one paragraph with marks goes in
   * at the caret. Anything else, or a result the document refuses, is left to the field as typed text.
   */
  const handlePaste = (block: JinshuBlock, event: PasteEvent) => {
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
    const [beforeText, afterText] = splitAt(draftText.value, event.selection, MARKS);
    const before = parse(beforeText);
    const after = parse(afterText);

    if (single) {
      const text = write([...before, ...single.runs, ...after]);
      const at = caretAfter([...before, ...single.runs], text);
      event.preventDefault();
      placeDraft(block, text, { start: at, end: at });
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
      activeId.set(null);
      return;
    }
    const text = shorthandOf(landed, dialect);
    const at = caretAfter(caret.prefix, text);
    activeId.set(landed.id);
    draftText.set(text);
    draftText.setSelection(at, at);
    noteSelection(text, { start: at, end: at });
  };

  /** The caret follows the paragraph into the block a line-start rule made of it, holding the text after the marker. */
  const openMade = (id: string, text: string) => {
    activeId.set(id);
    draftText.set('');
    opening.set({ id, text });
  };

  const handleLiveInput = (block: JinshuBlock, next: string) => {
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
      const hMatch = /^(#{1,4}) (.*)$/.exec(next);
      if (hMatch) {
        const level = hMatch[1].length as HeadingLevel;
        const rest = hMatch[2];
        dispatchOps([
          { op: 'replace', id: block.id, blocks: [{ id: block.id, type: 'heading', level, runs: shorthandToInlines(rest, { inHeading: true, existingAtoms: atomsIn(block.runs), ...dialect }) }], noteWord: note('@jinshu.note.turnInto', { kind: 'heading', level }) },
        ]);
        draftText.set(rest);
        return;
      }
      const task = /^(?:- \[( |x|X)\] |\[\] )(.*)$/.exec(next);
      if (task) {
        const checked = task[1] === 'x' || task[1] === 'X';
        dispatchOps([{ op: 'replace', id: block.id, blocks: [list('task', [listItem(task[2], { checked })], { id: block.id })], noteWord: note('@jinshu.note.turnInto', { kind: 'task' }) }]);
        openMade(block.id, task[2]);
        return;
      }
      if (next.startsWith('- ') || next.startsWith('* ')) {
        const rest = next.slice(2);
        dispatchOps([{ op: 'replace', id: block.id, blocks: [list('bullet', [listItem(rest)], { id: block.id })], noteWord: note('@jinshu.note.turnInto', { kind: 'bullet' }) }]);
        openMade(block.id, rest);
        return;
      }
      const ordered = /^(\d{1,4})[.)] (.*)$/.exec(next);
      if (ordered) {
        const start = Number(ordered[1]);
        const blk = list('ordered', [listItem(ordered[2])], { id: block.id, ...(start !== 1 ? { start } : {}) });
        dispatchOps([{ op: 'replace', id: block.id, blocks: [blk], noteWord: note('@jinshu.note.turnInto', { kind: 'ordered' }) }]);
        openMade(block.id, ordered[2]);
        return;
      }
      if (next === '$$') {
        dispatchOps([{ op: 'replace', id: block.id, blocks: [mathBlock('', block.id)], noteWord: note('@jinshu.note.turnInto', { kind: 'math' }) }]);
        draftText.set('');
        return;
      }
      const alert = /^> \[!(note|tip|important|warning|caution)\] (.*)$/i.exec(next);
      if (alert) {
        const tone = ALERT_TONES[alert[1].toLowerCase()];
        dispatchOps([{ op: 'replace', id: block.id, blocks: [callout(tone, [paragraph(alert[2])], { id: block.id })], noteWord: note('@jinshu.note.turnInto', { kind: 'callout' }) }]);
        openMade(block.id, alert[2]);
        return;
      }
      if (docFormat === 'json' && next.startsWith('!> ')) {
        const rest = next.slice(3);
        dispatchOps([{ op: 'replace', id: block.id, blocks: [fitFormat(callout('info', [paragraph(rest)], { id: block.id }))], noteWord: note('@jinshu.note.turnInto', { kind: 'callout' }) }]);
        openMade(block.id, rest);
        return;
      }
      // `> [!NOTE]` is typed one key at a time: wait while the text after `> ` could still become it.
      if (next.startsWith('> ') && !/^(?:\[(?:!\w*\]?)?)?$/.test(next.slice(2))) {
        const rest = next.slice(2);
        dispatchOps([{ op: 'replace', id: block.id, blocks: [quote([paragraph(rest)], block.id)], noteWord: note('@jinshu.note.turnInto', { kind: 'quote' }) }]);
        openMade(block.id, rest);
        return;
      }
      if (next === '---') {
        const nextP = paragraph('');
        dispatchOps([{ op: 'replace', id: block.id, blocks: [divider(block.id), nextP], noteWord: note('@jinshu.note.insert', { kind: 'divider' }) }]);
        activeId.set(nextP.id);
        draftText.set('');
        return;
      }
    }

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
      revealing.set(newId);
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
    const media = SLASH_ITEMS.find(item => item.id === kind)?.media;
    if (media) {
      // The typed `/query` paragraph becomes the picked media; a cancelled pick leaves it empty.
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
  const noteSelection = (text: string, range: TextRange) => {
    const id = activeId.value;
    selections.set(draftText, { id, start: range.start, end: range.end });
    const key = `${range.start < range.end ? 1 : 0}|${MARKS.filter(mark => markSpanAt(text, range, mark)).join(' ')}|${id ?? ''}`;
    if (caretMarks.value !== key) caretMarks.set(key);
  };
  const caretRange = (): TextRange => {
    const held = selections.get(draftText);
    const length = draftText.value.length;
    // Noted in another block, or before an edit shortened the text: the caret is taken to be at the end.
    return held && held.id === activeId.value && held.end <= length ? held : { start: length, end: length };
  };
  /** Puts new text in the open field with the selection where it belongs, and saves it. */
  const placeDraft = (blk: JinshuBlock, text: string, range: TextRange) => {
    draftText.set(text);
    draftText.setSelection(range.start, range.end);
    noteSelection(text, range);
    commitActiveDraft(blk, text);
  };
  const activeTextBlock = () => {
    const blk = doc && activeId.value ? doc.blocks.find(b => b.id === activeId.value) : undefined;
    return blk && (blk.type === 'paragraph' || blk.type === 'heading') ? blk : undefined;
  };

  const applyFormatButton = (mark: string) => {
    const blk = activeTextBlock();
    if (!blk) return;
    const next = toggleMarkAt(draftText.value, caretRange(), mark, seed.text);
    placeDraft(blk, next.text, next);
  };

  const insertInlineSnippet = (snippet: string) => {
    if (!doc) return;
    const blk = activeTextBlock();
    if (blk) {
      const { start, end } = caretRange();
      const text = draftText.value;
      const caret = start + snippet.length;
      placeDraft(blk, text.slice(0, start) + snippet + text.slice(end), { start: caret, end: caret });
      draftText.focus();
      return;
    }
    const nextP = paragraph(shorthandToInlines(snippet, dialect));
    dispatchOps([{ op: 'insert', at: { end: 'doc' }, blocks: [nextP], noteWord: note('@jinshu.note.insertText') }]);
  };

  const insertLink = (href: string, label: string) => {
    const blk = activeTextBlock();
    if (!blk) {
      insertInlineSnippet(`[${label || href}](${href})`);
      return;
    }
    const next = linkAt(draftText.value, caretRange(), href, label);
    placeDraft(blk, next.text, next);
    draftText.focus();
  };

  const blockCb: BlockEditorCallbacks = {
    testScope: props['data-testid'],
    format: docFormat,
    ...(opening.value ? { opening: opening.value } : {}),
    ...stableCallbacks(opening, {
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
      onTyping() {
        if ((live.value as EditorLiveState).autoSave) sendMsg({ t: 'typing' });
      },
      onFocusBlock(blockId: string) {
        if (opening.value?.id !== blockId) opening.set(null);
        activeId.set(blockId);
        sendMsg({ t: 'focus', blockIds: [blockId] });
      },
      onBlurBlock() {
        opening.set(null);
        sendMsg({ t: 'focus', blockIds: [] });
      },
      onEditParagraph(blockId: string) {
        activeId.set(blockId);
        draftText.set('');
      },
    }),
  };

  // Replaces what Find counts, ignoring case as it does, with the replacement as plain text taking
  // the marks of the text it replaces. Matches go last to first so earlier offsets stay put.
  const runReplaceAll = () => {
    if (!findQuery.value) return;
    // Open fields save first, so the replacement lands on what they hold and leaving them cannot write the old text back.
    closeOpenEditors();
    const open = activeTextBlock();
    if (open) commitActiveDraft(open, draftText.value);
    const current = currentDoc();
    if (!current) return;
    const needle = findQuery.value;
    const insert = replaceQuery.value;
    const noteWord = note('@jinshu.note.replace', { text: needle });
    const ops: AnyJinshuOp[] = [];
    for (const blk of current.blocks) {
      for (const field of textFields(blk)) {
        for (const [from, to] of findMatches(field.text, needle).reverse()) {
          ops.push({ op: 'text', target: field.target, from, to, insert: insert ? [{ ...(field.runs ? marksAt(field.runs, from) : {}), text: insert }] : [], noteWord });
        }
      }
    }
    if (ops.length > 0) dispatchOps(ops);
    // The open field takes the replaced text.
    const after = open && currentDoc()?.blocks.find(b => b.id === open.id);
    if (after && activeId.value === after.id) draftText.set(shorthandOf(after, dialect));
  };

  const renderCtx: BlockRenderContext = {
    mode: readOnly ? 'view' : 'edit',
    idScope: scope,
    testScope: props['data-testid'],
    filePolicy: props.filePolicy ?? liveState.filePolicy,
    mediaPolicy: props.mediaPolicy,
    customBlocks: props.customBlocks,
    customInlines: props.customInlines,
    isSelectable: true,
    targetBlockId: props.nav?.state.targetBlockId,
    ...stableCallbacks(live, {
      resolveSrc: props.resolveSrc,
      onLinkPress: props.onLinkPress,
      onInPageLink: (id: string) => {
        const held = currentDoc();
        if (held) scrollToInPage(held, id, scope, props.nav);
      },
      onFileAction: props.onFileAction,
      onOpenImage: readOnly ? undefined : (blockId: string) => selectBlock(selectedNonTextId.value === blockId ? null : blockId),
      onUpdateCustomAttrs: readOnly
        ? undefined
        : (blockId: string, attrs: Record<string, unknown>) => {
            dispatchOps([{ op: 'update', id: blockId, attrs, noteWord: note('@jinshu.note.custom') }]);
          },
    }),
  };

  const activeBlock = doc && activeId.value ? doc.blocks.find(b => b.id === activeId.value) ?? null : null;
  if (activeId.value || selectedNonTextId.value) lastWorked.set(activeId, (activeId.value ?? selectedNonTextId.value)!);
  const canFormatInline = Boolean(activeBlock && (activeBlock.type === 'paragraph' || activeBlock.type === 'heading'));
  const outlineHeadings = doc ? extractOutline(doc) : [];

  const hasMedia = liveState.hasMedia === true;
  const uploads = liveState.uploads ?? {};
  const filteredSlash = SLASH_ITEMS.filter(item => {
    if (item.media && !hasMedia) return false;
    if (!allows({ block: blockOfKind(item.id) })) return false;
    const q = slashQuery.value.toLowerCase();
    return q === '' || blockTypeLabel(item.id).toLowerCase().includes(q) || item.keywords.includes(q);
  });

  // Matches by top-level block, counting text inside lists, tables, containers and columns.
  const matchingBlockIds = new Set<string>();
  let matchCount = 0;
  if (showFind.value && findQuery.value && doc) {
    for (const blk of doc.blocks) {
      const n = textFields(blk).reduce((sum, field) => sum + findMatches(field.text, findQuery.value).length, 0);
      if (n > 0) matchingBlockIds.add(blk.id);
      matchCount += n;
    }
  }

  // Text typed in the open field counts as a change before it reaches the document.
  const typedBlock = activeId.value && doc ? doc.blocks.find(blk => blk.id === activeId.value) : undefined;
  const hasChanges = isDirty || (typedBlock !== undefined && isInlineTextBlock(typedBlock) && draftText.value !== shorthandOf(typedBlock, dialect));
  // An auto-saving document is saving whenever it has changes: no Save to press, unless saving failed or waits on a conflict.
  const savesItself = liveState.autoSave === true && saveStatus !== 'failed' && conflicts.length === 0;
  const saveLabel =
    saveStatus === 'saving' || (savesItself && hasChanges)
      ? jinshuText('@jinshu.editor.save.saving')
      : saveStatus === 'failed'
        ? jinshuText('@jinshu.editor.save.failed')
        : hasChanges
          ? jinshuText('@jinshu.editor.save.unsaved')
          : jinshuText('@jinshu.editor.save.saved');

  const hasGutter = !readOnly && isDesktop;
  // Quiet, and left out on a phone, where the toolbar has no room for it.
  const wordCount = doc && isDesktop ? <text className={e.wordCount.base}>{jinshuText('@jinshu.editor.wordCount', { count: cachedWords(docKey, activeChannel ? liveState.revision : doc, doc) })}</text> : null;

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
    sendMsg({ t: 'save', action: accepted ? 'confirmAgentSave' : 'cancelAgentSave' });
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
  // The bar is one batch, the latest: its count, View and Undo all mean that batch; dismissing it shows the one before.
  const latestBatch = agentBatches[agentBatches.length - 1];
  const latestOrder = latestBatch ? topLevelIds([latestBatch]) : [];
  // What View steps through, plus blocks the batch deleted.
  const latestCount = latestOrder.length + (latestBatch && doc ? latestBatch.blockIds.filter(id => topLevelOf(id, doc) === null).length : 0);
  const dropBatch = (batchId: string) =>
    live.set({ ...liveState, agentBatches: agentBatches.filter(b => b.batchId !== batchId) });
  const revealBlock = (blockId: string) => reveal(`jinshu-${scope}-r-${blockId}`);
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
          onClick={() => sendMsg(act.streamId ? { t: 'streamAbort', streamId: act.streamId } : { t: 'stopAgent', originId: act.origin.id })}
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
  const turnIntoEntries = (block: JinshuBlock, current: string | null, withCurrent: boolean) =>
    turnIntoKinds
      .filter(t => withCurrent || t.id !== current)
      .map(t => {
        const isCurrent = t.id === current;
        const blocked = !isCurrent && turnIntoPlan(block, t.id) === null;
        return {
          id: `turn-${t.id}`,
          label: blockTypeLabel(t.id),
          ...(isCurrent ? { icon: 'check' as const } : {}),
          ...(blocked ? { isDisabled: true, description: jinshuText('@jinshu.editor.format.turnIntoLoses') } : {}),
          onClick: () => {
            if (!isCurrent) turnInto(block, t.id);
          },
        };
      });
  const turnIntoItems: DropdownMenuEntry[] = !canTurnInto
    ? []
    : activeBlock
      ? turnIntoEntries(activeBlock, turnIntoValue, true)
      : turnIntoKinds.map(t => ({
          id: `turn-${t.id}`,
          label: blockTypeLabel(t.id),
          onClick: () => quickInsert(t.id),
        }));

  const [, marksHere, markedIn] = caretMarks.value.split('|');
  const isHere = markedIn === (activeId.value ?? '');
  const onMarks = new Set(isHere ? marksHere?.split(' ') : []);
  const markButton = (icon: IconButtonProps['icon'], label: string, mark: string) => (
    <Tooltip content={label} placement="top">
      <ToggleButton
        label={label}
        icon={icon}
        isLabelHidden
        variant="ghost"
        size="sm"
        isDisabled={!inBlockMode || !canFormatInline}
        value={inBlockMode && canFormatInline && onMarks.has(mark)}
        isFocusKept
        onChange={() => applyFormatButton(mark)}
      />
    </Tooltip>
  );

  // Like a line-start rule: an empty line becomes the block, else it goes below; text blocks open empty.
  const workedId = lastWorked.get(activeId);
  const insertAfter = activeBlock?.id ?? (workedId && doc?.blocks.some(b => b.id === workedId) ? workedId : null);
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
  const quickInsert = (kind: string, afterOverride?: string | null) => {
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
      : kind === 'code' ? codeBlock('text', '')
      : makeBlockForSlash(kind, seed);
    const id = lineEmpty && at ? at.id : newBlockId('b');
    const blk = { ...fitFormat(made), id } as BlockInput;
    dispatchOps([
      lineEmpty
        ? { op: 'replace', id, blocks: [blk], noteWord: note('@jinshu.note.turnInto', kindOf(blk)) }
        : { op: 'insert', at: targetAfter ? { after: targetAfter } : { end: 'doc' }, blocks: [blk], noteWord: note('@jinshu.note.insert', kindOf(blk)) },
    ]);
    revealing.set(id);
    if (blk.type === 'paragraph' || blk.type === 'heading' || blk.type === 'math') {
      activeId.set(id);
      draftText.set(blk.type === 'math' ? blk.latex : '');
    } else if (blk.type === 'list' || blk.type === 'quote' || blk.type === 'callout' || blk.type === 'code') {
      openMade(id, '');
    } else {
      activeId.set(null);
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

  const quickInserts = QUICK_INSERTS.filter(item => (item.id === 'image' ? hasMedia : true) && allows({ block: blockOfKind(item.id) })).map(item => (
    <Tooltip key={item.id} content={jinshuText('@jinshu.editor.insert.quick', { kind: blockTypeLabel(item.id) })} placement="top"><IconButton
      label={jinshuText('@jinshu.editor.insert.quick', { kind: blockTypeLabel(item.id) })}
      icon={item.icon}
      size="sm"
      isDisabled={!inBlockMode}
      onClick={() => quickInsert(item.id)}
      data-testid={props['data-testid'] && `${props['data-testid']}-quick-${item.id}`}
    /></Tooltip>
  ));

  const linkPopover = (place: string) => (
    <Popover
      key={`link-pop-${place}-${popEpoch.value}`}
      label={jinshuText('@jinshu.editor.link.insert')}
      placement="top"
      onOpenChange={isOpen => {
        const { start, end } = caretRange();
        if (isOpen && start < end) linkLabel.set(draftText.value.slice(start, end).trim());
      }}
      title={jinshuText('@jinshu.editor.link.title')}
      content={
        <view className={e.link.base}>
          <input
            aria-label={jinshuText('@jinshu.editor.link.text')}
            value={linkLabel.value}
            placeholder={jinshuText('@jinshu.editor.link.textPlaceholder')}
            onInput={v => linkLabel.set(v)}
            className={e.link.text}
          />
          <input
            aria-label={jinshuText('@jinshu.editor.link.address')}
            value={linkHref.value}
            placeholder={jinshuText('@jinshu.editor.link.addressPlaceholder')}
            onInput={v => linkHref.set(v)}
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
                      if (!linkLabel.value) linkLabel.set(headingItem.text);
                      linkHref.set(`#${headingItem.id}`);
                    }}
                    className={cx(e.link.section, linkHref.value === `#${headingItem.id}` && e.link.sectionSelected)}
                  >
                    <text className={e.link.sectionText}>{headingItem.text}</text>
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
              isDisabled={!linkHref.value.trim() || linkHref.value.trim() === 'https://'}
              onClick={() => {
                insertLink(linkHref.value.trim(), linkLabel.value.trim());
                linkLabel.set('');
                linkHref.set('https://');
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
        isDisabled={!inBlockMode || !canFormatInline}
        disabledMessage={jinshuText('@jinshu.editor.link.needsText')}
      /></Tooltip>
    </Popover>
  );

  const mathPopover = (place: string) => (
    <Popover
      key={`math-pop-${place}-${popEpoch.value}`}
      label={jinshuText('@jinshu.editor.math.insert')}
      placement="top"
      onOpenChange={isOpen => {
        const { start, end } = caretRange();
        if (isOpen && start < end) mathDraft.set(draftText.value.slice(start, end).trim());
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
            onInput={v => mathDraft.set(v)}
            className={e.math.source}
          />
          <view className={e.math.actions}>
            <Button
              label={jinshuText('@jinshu.editor.math.inline')}
              size="sm"
              variant="secondary"
              isDisabled={!canFormatInline || !allows({ mark: 'math' })}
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
      <Tooltip content={blockTypeLabel('math')} placement="top"><IconButton label={blockTypeLabel('math')} icon={'formula'} size="sm" isDisabled={!inBlockMode} /></Tooltip>
    </Popover>
  );

  /** Block type and inline marks in the bottom pill (matching `[🖼 ⊞ | Paragraph ▾ | B I <> S … | +]`). */
  const formatControls = (
    <>
      <DropdownMenu label={jinshuText('@jinshu.editor.format.turnInto')} placement="top" size="sm" items={turnIntoItems}>
        <Button label={turnIntoLabel} endIcon="chevron-down" size="sm" variant="ghost" isDisabled={!canTurnInto} data-testid={props['data-testid'] && `${props['data-testid']}-turn-into`} />
      </DropdownMenu>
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

  const endEditing = () => {
    if (activeBlock) blurActive(activeBlock);
    else activeId.set(null);
  };

  const profileProblems = doc && docFormat === 'json' ? checkMarkdownProfile(doc).filter(p => p.severity === 'error') : [];
  const canSource = doc !== null && !readOnly && profileProblems.length === 0;
  const enterSource = () => {
    if (!doc) return;
    endEditing();
    selectBlock(null);
    // A Markdown file comes from the source, as written: untouched blocks keep their bytes.
    if (activeChannel && docFormat === 'markdown') {
      source.set({ text: '', entered: doc, enteredText: '', base: liveState.revision, fetching: true });
      sendMsg({ t: 'file' });
      return;
    }
    const text = documentToMarkdown(doc).text;
    source.set({ text, entered: doc, enteredText: text, base: liveState.revision });
  };
  /** Parses the text against the document it started from and sends only the blocks the person changed, as one batch. */
  const leaveSource = (acceptWarnings = false) => {
    const cur = source.value;
    if (!cur) return;
    if (cur.fetching || cur.text === cur.enteredText) {
      source.set(null);
      return;
    }
    const read = markdownToDocument(cur.text, { previous: cur.entered });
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
  const previewImage = doc && previewId.value ? doc.blocks.find((b): b is Extract<JinshuBlock, { type: 'image' }> => b.id === previewId.value && b.type === 'image') : undefined;
  const isEditingText = !readOnly && activeBlock !== null && isInlineTextBlock(activeBlock) && activeBlock.type !== 'math';
  const isKeyboardBar = !isDesktop && isEditingText;
  const showFormatInPill = isWide || isEditingText;
  const keyboardInset = env.keyboard.height;
  const hasTopNotices = (!readOnly && showFind.value) || Boolean(latestBatch) || topMarks.length > 0 || Boolean(queueItem);

  const barOverflows = barWidths.value.row > barWidths.value.frame + 0.5;
  const barUnder = !barOverflows ? undefined : barEdges.value.start ? 'end' : barEdges.value.end ? 'start' : 'both';
  const toolbarPill = (
    <view
      role="toolbar"
      aria-label={jinshuText('@jinshu.editor.toolbar')}
      className={isKeyboardBar ? e.toolbar.keyboard : e.toolbar.base}
    >
      <scroll
        className={e.toolbarScroll.base}
        onScrollEdge={({ edge, at }) => barEdges.set({ ...barEdges.value, [edge]: at })}
        onLayout={({ width }) => { if (width !== barWidths.value.frame) barWidths.set({ ...barWidths.value, frame: width }); }}
      >
        <view className={e.toolbarRow.base} onLayout={({ width }) => { if (width !== barWidths.value.row) barWidths.set({ ...barWidths.value, row: width }); }}>
          {chan && (
            <>
              <Tooltip content={jinshuText('@jinshu.editor.undo')} placement="top"><IconButton label={jinshuText('@jinshu.editor.undo')} icon="undo" size="sm" isDisabled={!liveState.canUndo} onClick={() => sendMsg({ t: 'history', action: 'undo' })} /></Tooltip>
              <Tooltip content={jinshuText('@jinshu.editor.redo')} placement="top"><IconButton label={jinshuText('@jinshu.editor.redo')} icon="redo" size="sm" isDisabled={!liveState.canRedo} onClick={() => sendMsg({ t: 'history', action: 'redo' })} /></Tooltip>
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
              {formatControls}
              <ToolbarSep />
            </>
          )}
          <Popover key={`add-pop-${popEpoch.value}`} label={jinshuText('@jinshu.editor.insert')} placement="top" panelClassName={e.insertPanel.panel} content={insertPanel(`bar-${docKey}`)}>
            <Tooltip content={jinshuText('@jinshu.editor.insert')} placement="top"><IconButton label={jinshuText('@jinshu.editor.insert')} icon="add" size="sm" isDisabled={!inBlockMode} data-testid={props['data-testid'] && `${props['data-testid']}-toolbar-add`} /></Tooltip>
          </Popover>
        </view>
      </scroll>
      {(['start', 'end'] as const).filter(edge => barUnder === edge || barUnder === 'both').flatMap(edge =>
        e.toolbarFade[edge].map(step => <view key={step} aria-hidden className={step} />),
      )}
    </view>
  );

  return (
    <view data-testid={props['data-testid']} className={cx(e.root.base, props.className, isKeyboardBar && e.root.keyboardPad)}>
      {/* Top strip: absent at rest so switching from reading shifts nothing; pins find, agent changes and the review queue. */}
      {hasTopNotices && (
        <view className={cx(e.header.base, stickyToolbar && e.header.sticky)}>
          {/* Find & Replace bar */}
          {!readOnly && showFind.value && (
            <view className={e.findBar.base}>
              <view className={e.findBar.fields}>
                <input
                  aria-label={jinshuText('@jinshu.editor.find.field')}
                  value={findQuery.value}
                  placeholder={jinshuText('@jinshu.editor.find.placeholder')}
                  autoFocus
                  onInput={v => findQuery.set(v)}
                  className={e.findBar.field}
                />
                <input
                  aria-label={jinshuText('@jinshu.editor.find.replaceWith')}
                  value={replaceQuery.value}
                  placeholder={jinshuText('@jinshu.editor.find.replaceWith')}
                  onInput={v => replaceQuery.set(v)}
                  className={e.findBar.field}
                />
                {findQuery.value !== '' && <text className={e.findBar.count}>{jinshuText('@jinshu.editor.find.count', { count: matchCount })}</text>}
                <Button label={jinshuText('@jinshu.editor.find.replaceAll')} size="sm" variant="tonal" isDisabled={!findQuery.value || matchCount === 0} onClick={runReplaceAll} />
              </view>
              <Tooltip content={jinshuText('@jinshu.editor.find.close')} placement="bottom"><IconButton label={jinshuText('@jinshu.editor.find.close')} icon="close" size="sm" onClick={() => showFind.set(false)} /></Tooltip>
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
                {latestOrder.length > 0 && (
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
                    sendMsg({ t: 'history', action: 'undoBatch', batchId: latestBatch.batchId });
                    dropBatch(latestBatch.batchId);
                  }}
                />
                <Tooltip content={jinshuText('@jinshu.editor.agent.dismiss')} placement="bottom"><IconButton label={jinshuText('@jinshu.editor.agent.dismiss')} icon="close" size="sm" onClick={() => dropBatch(latestBatch.batchId)} /></Tooltip>
              </view>
            </view>
          )}

          {topMarks.map(act => renderActivity(act, true))}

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
                    <Button label={jinshuText('@jinshu.editor.review.rejectAll')} size="sm" variant="ghost" onClick={() => sendMsg({ t: 'review', action: 'rejectAll' })} />
                    <Button label={jinshuText('@jinshu.editor.review.acceptAll')} size="sm" variant="tonal" onClick={() => sendMsg({ t: 'review', action: 'acceptAll' })} />
                  </view>
                )}
              </view>
              {queueItem.kind === 'conflict' ? (
                <view className={e.queue.item}>
                  <view className={e.queue.body}>
                    <text className={e.queue.title}>{jinshuText('@jinshu.editor.queue.conflict')}</text>
                  </view>
                  <view className={e.queue.actions}>
                    <Button label={jinshuText('@jinshu.editor.conflict.theirs')} size="sm" variant="ghost" onClick={() => sendMsg({ t: 'save', action: 'resolveConflict', resolution: 'theirs' })} />
                    <Button label={jinshuText('@jinshu.editor.conflict.copy')} size="sm" variant="ghost" onClick={() => sendMsg({ t: 'save', action: 'resolveConflict', resolution: 'copy' })} />
                    <Button label={jinshuText('@jinshu.editor.conflict.mine')} size="sm" variant="tonal" onClick={() => sendMsg({ t: 'save', action: 'resolveConflict', resolution: 'mine' })} />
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
                      <Button label={jinshuText('@jinshu.editor.review.show')} size="sm" variant="ghost" onClick={() => reveal(`jinshu-${scope}-s-${queueItem.anchor}`)} />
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
      {doc === null && chan?.error ? (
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
            onInput={text => source.set({ ...sourceState, text, warnings: undefined, refused: undefined })}
            onKeyDown={{ Escape: () => { leaveSource(); return true; } }}
            className={e.source.field}
          />
        </view>
      ) : (
        <view className={e.canvas.base}>
          {/* Directly editable Document Title sharing the exact same gutter track as body blocks */}
          <view className={e.row.base}>
            {!readOnly && isDesktop && <view className={e.gutter.spacer} />}
            <view className={e.row.body}>
            {!readOnly && editingTitle.value ? (
              <input
                aria-label={jinshuText('@jinshu.editor.title')}
                value={titleDraft.value}
                autoFocus
                placeholder={jinshuText('@jinshu.editor.title.untitled')}
                onInput={v => titleDraft.set(v)}
                onBlur={() => {
                  editingTitle.set(false);
                  if (titleDraft.value !== (doc.title ?? '')) {
                    dispatchOps([{ op: 'setMeta', title: titleDraft.value, noteWord: note('@jinshu.note.title') }]);
                  }
                }}
                onKeyDown={{
                  Enter: () => {
                    editingTitle.set(false);
                    if (titleDraft.value !== (doc.title ?? '')) {
                      dispatchOps([{ op: 'setMeta', title: titleDraft.value, noteWord: note('@jinshu.note.title') }]);
                    }
                    if (doc.blocks[0] && isInlineTextBlock(doc.blocks[0])) focusBlock(doc.blocks[0]);
                  },
                  Escape: () => editingTitle.set(false),
                }}
                className={cx(e.title.input, r.docTitle.base)}
              />
            ) : !readOnly ? (
              <button
                aria-label={jinshuText('@jinshu.editor.title.edit')}
                onClick={() => {
                  titleDraft.set(doc.title ?? '');
                  editingTitle.set(true);
                }}
                className={e.title.button}
              >
                <text role="heading" headingLevel={1} className={cx(r.docTitle.base, !doc.title && e.title.empty)}>
                  {doc.title || jinshuText('@jinshu.editor.title.untitled')}
                </text>
              </button>
            ) : (
              doc.title && (
                <text role="heading" headingLevel={1} className={r.docTitle.base}>
                  {doc.title}
                </text>
              )
            )}
            </view>
          </view>

          {doc.blocks.map((block, idx) => {
            const isActive = !readOnly && activeId.value === block.id;
            const isHovered = !readOnly && hoveredId.value === block.id;
            const isSlashOpen = !readOnly && slashAfterId.value === block.id;
            const isFindMatch = matchingBlockIds.has(block.id);
            const isNonTextSelected = !readOnly && selectedNonTextId.value === block.id;
            const prevType = idx > 0 ? doc.blocks[idx - 1].type : null;
            const spacing = blockTopSpacing(prevType, block.type);
            const showGutter = !readOnly && isDesktop && (isHovered || isActive || gutterAddId.value === block.id);

            const blockMenuEntries: DropdownMenuEntry[] = [
              // Worked out only where the menu can open: each choice is tried on the block.
              ...(currentTurnInto(block) !== null && (showGutter || isNonTextSelected)
                ? ([
                    {
                      type: 'group',
                      label: jinshuText('@jinshu.editor.blockMenu.turnInto'),
                      items: turnIntoEntries(block, currentTurnInto(block), false).map(entry => ({ ...entry, id: entry.id.replace('turn-', 't-') })),
                    },
                    { type: 'divider' },
                  ] as DropdownMenuEntry[])
                : []),
              ...(idx > 0
                ? [{ id: 'mv-up', label: jinshuText('@jinshu.editor.blockMenu.moveUp'), icon: 'arrow-up' as const, onClick: () => dispatchOps([{ op: 'move', id: block.id, to: { before: doc.blocks[idx - 1].id }, noteWord: note('@jinshu.note.moveUp') }]) }]
                : []),
              ...(idx < doc.blocks.length - 1
                ? [{ id: 'mv-dn', label: jinshuText('@jinshu.editor.blockMenu.moveDown'), icon: 'arrow-down' as const, onClick: () => dispatchOps([{ op: 'move', id: block.id, to: { after: doc.blocks[idx + 1].id }, noteWord: note('@jinshu.note.moveDown') }]) }]
                : []),
              {
                id: 'dup',
                label: jinshuText('@jinshu.editor.blockMenu.duplicate'),
                icon: 'copy',
                onClick: () => dispatchOps([{ op: 'insert', at: { after: block.id }, blocks: [duplicateBlockInput(block)], noteWord: note('@jinshu.note.duplicate') }]),
              },
              ...(isObjectBlock(block) && !isNonTextSelected
                ? [{ id: 'sel', label: jinshuText('@jinshu.editor.blockMenu.properties'), icon: 'edit' as const, onClick: () => { selectBlock(block.id); inspecting.set(isMediaBlock(block)); } }]
                : []),
              ...(block.type === 'details'
                ? [{
                    id: 'det-open',
                    label: jinshuText('@jinshu.editor.blockMenu.detailsStart', { open: block.defaultOpen ? 'yes' : 'no' }),
                    icon: 'chevron-down' as const,
                    onClick: () => dispatchOps([{ op: 'update', id: block.id, attrs: { defaultOpen: block.defaultOpen ? null : true }, noteWord: note('@jinshu.note.detailsStart') }]),
                  }]
                : []),
              ...(props.onAskAgent
                ? [{ id: 'ask', label: jinshuText('@jinshu.editor.blockMenu.askAgent'), icon: 'message' as const, onClick: () => props.onAskAgent?.([block.id]) }]
                : []),
              { type: 'divider' },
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
            ];

            return (
              <view
                key={block.id}
                id={`jinshu-${scope}-r-${block.id}`}
                onLayout={
                  block.id === revealing.value
                    ? () => {
                        revealing.set(null);
                        revealBlock(block.id);
                      }
                    : block.id === props.openAt && openedAt.value !== block.id
                      ? () => {
                          if (openedAt.value === block.id) return;
                          openedAt.set(block.id);
                          revealBlock(block.id);
                        }
                      : undefined
                }
                onPointerEnter={isDesktop ? () => hoveredId.set(block.id) : undefined}
                onPointerLeave={isDesktop ? () => { if (hoveredId.value === block.id) hoveredId.set(null); } : undefined}
                className={cx(spacing, e.block.base, isFindMatch && e.block.findMatch)}
              >
                {markByBlock.has(block.id) && <view className={cx(hasGutter && e.gutter.indent)}>{renderActivity(markByBlock.get(block.id)!, false)}</view>}
                <view className={e.row.base}>
                  {/* Quiet left gutter: true floating Popover (+) and DropdownMenu (⋮) with zero layout shift */}
                  {!readOnly && isDesktop && (
                    <view className={e.gutter.base}>
                      {showGutter && (
                        <view className={e.gutter.handles}>
                          <Popover
                            key={`gpop-${block.id}-${popEpoch.value}`}
                            label={jinshuText('@jinshu.editor.insert.below')}
                            onOpenChange={open => gutterAddId.set(open ? block.id : null)}
                            panelClassName={e.insertPanel.panel}
                            content={insertPanel(`g-${block.id}`, block.id)}
                          >
                            <Tooltip content={jinshuText('@jinshu.editor.insert.below')} placement="bottom"><IconButton label={jinshuText('@jinshu.editor.insert.below')} icon="add" size="sm" /></Tooltip>
                          </Popover>

                          <DropdownMenu label={jinshuText('@jinshu.editor.blockMenu')} size="sm" items={blockMenuEntries}>
                            <Tooltip content={jinshuText('@jinshu.editor.blockMenu')} placement="bottom"><IconButton label={jinshuText('@jinshu.editor.blockMenu')} icon="more-vertical" size="sm" /></Tooltip>
                          </DropdownMenu>
                        </view>
                      )}
                    </view>
                  )}

                  {/* Block body: 1:1 geometry between read & edit states */}
                  <view className={e.block.body}>
                    {changedIds.includes(block.id) && <view aria-hidden className={e.block.agentChanged} />}
                    {!readOnly && block.type === 'columns' ? (
                      <ColumnsBlockEditor
                        block={block}
                        cb={blockCb}
                        renderFallback={child => <view>{renderBlock(child, null, renderCtx)}</view>}
                      />
                    ) : !readOnly && block.type === 'list' ? (
                      <ListBlockEditor block={block} cb={blockCb} />
                    ) : !readOnly && block.type === 'callout' ? (
                      <CalloutBlockEditor block={block} cb={blockCb} />
                    ) : !readOnly && block.type === 'quote' ? (
                      <QuoteBlockEditor block={block} cb={blockCb} />
                    ) : !readOnly && block.type === 'details' ? (
                      <DetailsBlockEditor block={block} cb={blockCb} />
                    ) : !readOnly && block.type === 'code' ? (
                      <CodeBlockEditor block={block} cb={blockCb} />
                    ) : isActive && block.type === 'math' ? (
                      /* The rendered formula stays live above its LaTeX source */
                      <view className={e.mathEditor.base}>
                        <scroll className={e.mathEditor.scroll}>
                          <view className={e.mathEditor.preview}>
                            <MathFormulaView latex={draftText.value || block.latex} />
                          </view>
                        </scroll>
                        <view className={e.mathEditor.source}>
                          <textarea
                            aria-label={jinshuText('@jinshu.editor.edit.source', { type: 'math' })}
                            value={draftText.value}
                            autoFocus
                            rows={1}
                            maxRows={6}
                            placeholder={jinshuText('@jinshu.editor.math.editPlaceholder', { example: '\\int_0^\\infty e^{-x^2}\\,dx = \\frac{\\sqrt{\\pi}}{2}' })}
                            onInput={val => {
                              draftText.set(val);
                              if (liveState.autoSave) sendMsg({ t: 'typing' });
                            }}
                            onBlur={() => commitOnBlur(block)}
                            onKeyDown={{
                              Escape: () => blurActive(block),
                            }}
                            className={e.mathEditor.field}
                          />
                          <view className={e.mathEditor.footer}>
                            <text className={e.mathEditor.hint}>{jinshuText('@jinshu.editor.math.hint')}</text>
                            <Button label={jinshuText('@jinshu.editor.done')} size="sm" variant="tonal" onClick={() => blurActive(block)} />
                          </view>
                        </view>
                      </view>
                    ) : isActive && isInlineTextBlock(block) ? (
                      <view className={e.textEditor.base}>
                      {/* Its own key: when a line-start rule makes a list or quote here, focus leaves this field for the new one. */}
                      <textarea
                        key="text-field"
                        id={fieldId}
                        aria-label={jinshuText('@jinshu.editor.edit.source', { type: block.type })}
                        bind={draftText}
                        autoFocus
                        rows={1}
                        maxRows={24}
                        placeholder={block.type === 'paragraph' ? jinshuText('@jinshu.editor.text.placeholder') : jinshuText('@jinshu.editor.heading.placeholder')}
                        onInput={val => handleLiveInput(block, val)}
                        onPaste={event => handlePaste(block, event)}
                        onSelectionChange={sel => noteSelection(draftText.value, sel)}
                        onBlur={() => commitOnBlur(block)}
                        onKeyDown={{
                          Enter: () => {
                            if (isSlashOpen && filteredSlash.length > 0) {
                              const picked = filteredSlash[Math.min(slashIndex.value, filteredSlash.length - 1)];
                              applySlashChoice(block.id, picked.id, true);
                              return true;
                            }
                            // A fence waits for Enter, so its language can be typed after the backticks.
                            const fence = block.type === 'paragraph' ? /^```([^\s`]*)$/.exec(draftText.value) : null;
                            if (fence) {
                              dispatchOps([{ op: 'replace', id: block.id, blocks: [codeBlock(fence[1] || 'text', '', { id: block.id })], noteWord: note('@jinshu.note.turnInto', { kind: 'code' }) }]);
                              openMade(block.id, '');
                              return true;
                            }
                            const header = block.type === 'paragraph' ? pipeRow(draftText.value) : null;
                            if (header) {
                              const grid = table(header, [header.map(() => '')], { id: block.id });
                              dispatchOps([{ op: 'replace', id: block.id, blocks: [grid], noteWord: note('@jinshu.note.turnInto', { kind: 'table' }) }]);
                              activeId.set(null);
                              return true;
                            }
                            // The line breaks at the caret: what follows it moves into a new paragraph below, the caret at its start.
                            const [before, after] = splitAt(draftText.value, caretRange(), MARKS);
                            commitActiveDraft(block, before);
                            const nextP = paragraph(after ? shorthandToInlines(after, dialect) : '');
                            dispatchOps([{ op: 'insert', at: { after: block.id }, blocks: [nextP] }]);
                            activeId.set(nextP.id);
                            draftText.set(after);
                            draftText.setSelection(0, 0);
                            noteSelection(after, { start: 0, end: 0 });
                            return true;
                          },
                          ArrowUp: () => {
                            if (isSlashOpen && filteredSlash.length > 0) {
                              slashIndex.set((slashIndex.value - 1 + filteredSlash.length) % filteredSlash.length);
                              return true;
                            }
                            if (idx > 0 && isInlineTextBlock(doc.blocks[idx - 1])) {
                              focusBlock(doc.blocks[idx - 1]);
                              return true;
                            }
                            return false;
                          },
                          ArrowDown: () => {
                            if (isSlashOpen && filteredSlash.length > 0) {
                              slashIndex.set((slashIndex.value + 1) % filteredSlash.length);
                              return true;
                            }
                            if (idx < doc.blocks.length - 1 && isInlineTextBlock(doc.blocks[idx + 1])) {
                              focusBlock(doc.blocks[idx + 1]);
                              return true;
                            }
                            return false;
                          },
                          Escape: () => {
                            if (isSlashOpen) {
                              slashAfterId.set(null);
                              slashQuery.set('');
                            } else {
                              blurActive(block);
                            }
                            return true;
                          },
                        }}
                        className={
                          block.type === 'heading'
                            ? cx(e.textEditor.field, r.heading.base, r.heading.level[block.level])
                            : cx(e.textEditor.field, r.paragraph.base)
                        }
                      />
                      </view>
                    ) : !readOnly && isInlineTextBlock(block) ? (
                      <view className={e.textBlock.base}>
                        <BlockBody block={block} ctx={renderCtx} />
                        <button
                          aria-label={jinshuText('@jinshu.editor.edit.block', { id: block.id })}
                          onClick={() => focusBlock(block)}
                          className={e.textBlock.hit}
                        />
                      </view>
                    ) : !readOnly ? (
                      <>
                        <view className={cx(e.objectBlock.base, isNonTextSelected && e.objectBlock.selected)}>
                          {isCoarse && !isNonTextSelected ? (
                            <>
                              {renderBlock(block, null, { ...renderCtx, mode: 'view', onOpenImage: undefined })}
                              {/* Laid over the block, not around it: a table's scroll cannot sit inside a button. */}
                              <button
                                aria-label={jinshuText('@jinshu.editor.selection.select')}
                                onClick={() => {
                                  endEditing();
                                  selectBlock(block.id);
                                }}
                                className={e.objectBlock.hit}
                              />
                            </>
                          ) : block.type === 'table' ? (
                            <TableBlockEditor block={block} cb={blockCb} />
                          ) : (
                            <BlockBody block={block} ctx={renderCtx} />
                          )}
                          {uploads[block.id] !== undefined && (
                            <ProgressBar label={jinshuText('@jinshu.editor.uploading')} value={Math.round(uploads[block.id] * 100)} valueLabel={`${Math.round(uploads[block.id] * 100)}%`} size="sm" />
                          )}
                        </view>
                        {isNonTextSelected && (
                          <view role="toolbar" aria-label={jinshuText('@jinshu.editor.selection.toolbar')} className={e.selectionBar.base} data-testid={props['data-testid'] && `${props['data-testid']}-selection-bar`}>
                            {idx > 0 && (
                              <Tooltip content={jinshuText('@jinshu.editor.object.moveUp')} placement="bottom"><IconButton label={jinshuText('@jinshu.editor.object.moveUp')} icon="arrow-up" size="sm" onClick={() => dispatchOps([{ op: 'move', id: block.id, to: { before: doc.blocks[idx - 1].id }, noteWord: note('@jinshu.note.moveUp') }])} /></Tooltip>
                            )}
                            {idx < doc.blocks.length - 1 && (
                              <Tooltip content={jinshuText('@jinshu.editor.object.moveDown')} placement="bottom"><IconButton label={jinshuText('@jinshu.editor.object.moveDown')} icon="arrow-down" size="sm" onClick={() => dispatchOps([{ op: 'move', id: block.id, to: { after: doc.blocks[idx + 1].id }, noteWord: note('@jinshu.note.moveDown') }])} /></Tooltip>
                            )}
                            {isMediaBlock(block) && hasMedia && (
                              <Tooltip content={jinshuText('@jinshu.editor.selection.replace')} placement="bottom"><IconButton label={jinshuText('@jinshu.editor.selection.replace')} icon="refresh" size="sm" onClick={() => pickMedia(block.type as MediaKind, null, block.id)} /></Tooltip>
                            )}
                            {isMediaBlock(block) && (
                              <Tooltip content={jinshuText('@jinshu.editor.blockMenu.properties')} placement="bottom"><IconButton
                                label={jinshuText('@jinshu.editor.blockMenu.properties')}
                                icon="edit"
                                size="sm"
                                variant={inspecting.value ? 'tonal' : 'ghost'}
                                onClick={() => inspecting.set(!inspecting.value)}
                              /></Tooltip>
                            )}
                            {block.type === 'image' && (
                              <Tooltip content={jinshuText('@jinshu.editor.selection.preview')} placement="bottom"><IconButton label={jinshuText('@jinshu.editor.selection.preview')} icon="expand" size="sm" onClick={() => previewId.set(block.id)} /></Tooltip>
                            )}
                            <Tooltip content={jinshuText('@jinshu.editor.object.delete')} placement="bottom"><IconButton
                              label={jinshuText('@jinshu.editor.object.delete')}
                              icon="delete"
                              size="sm"
                              onClick={() => {
                                dispatchOps([{ op: 'delete', id: block.id, noteWord: note('@jinshu.note.delete') }]);
                                selectBlock(null);
                              }}
                            /></Tooltip>
                            <view aria-hidden className={e.selectionBar.sep} />
                            <DropdownMenu label={jinshuText('@jinshu.editor.blockMenu')} size="sm" items={blockMenuEntries.filter(entry => !('id' in entry) || !['mv-up', 'mv-dn', 'del', 'sel'].includes(entry.id ?? ''))}>
                              <Tooltip content={jinshuText('@jinshu.editor.blockMenu')} placement="bottom"><IconButton label={jinshuText('@jinshu.editor.blockMenu')} icon="more" size="sm" /></Tooltip>
                            </DropdownMenu>
                            <Tooltip content={jinshuText('@jinshu.editor.selection.clear')} placement="bottom"><IconButton label={jinshuText('@jinshu.editor.selection.clear')} icon="close" size="sm" onClick={() => selectBlock(null)} /></Tooltip>
                          </view>
                        )}
                        {isNonTextSelected && inspecting.value && block.type === 'image' && <ImageBlockInspector block={block} cb={blockCb} />}
                        {isNonTextSelected && inspecting.value && (block.type === 'video' || block.type === 'audio' || block.type === 'file') && (
                          <MediaBlockInspector block={block} cb={blockCb} />
                        )}
                      </>
                    ) : (
                      <BlockBody block={block} ctx={renderCtx} />
                    )}
                  </view>
                </view>

                {/* In-place AI suggestions for this block */}
                {sugByBlock.has(block.id) && (
                  <view id={`jinshu-${scope}-s-${block.id}`} className={cx(hasGutter && e.gutter.indent, e.suggestions.base)}>
                    {(sugByBlock.get(block.id) ?? []).map(sug => renderSuggestionCard(sug, block))}
                  </view>
                )}

                {/* Keyboard-navigable `/` Slash Command Palette */}
                {isSlashOpen && (
                  <view className={cx(hasGutter && e.gutter.indent, e.slashMenu.base)}>
                    <text className={e.slashMenu.hint}>
                      {slashQuery.value ? jinshuText('@jinshu.editor.slash.matching', { query: slashQuery.value }) : jinshuText('@jinshu.editor.slash.hint')}
                    </text>
                    <view className={e.slashMenu.grid}>
                      {filteredSlash.map((item, sIdx) => {
                        const isSelectedSlash = sIdx === Math.min(slashIndex.value, Math.max(0, filteredSlash.length - 1));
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
                )}
              </view>
            );
          })}

          {/* Clickable trailing canvas space */}
          {!readOnly && (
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
          )}
        </view>
      )}

      {/* Bottom dock: floating formatting & insert pill on the start side, quiet status & utilities on the end; rides above the keyboard on phones. */}
      {/* One tree in both modes, so the pill's buttons (and a hint or panel anchored on one) outlive the switch. */}
      {!readOnly && (
        <view
          className={isKeyboardBar ? e.footer.keyboard : cx(e.footer.base, stickyToolbar && e.footer.sticky)}
          style={!isKeyboardBar ? undefined : keyboardInset > 0 ? { bottom: keyboardInset } : { bottom: -env.safeArea.bottom, paddingBottom: env.safeArea.bottom + 4 }}
        >
          <view className={isKeyboardBar ? e.footerInner.keyboard : e.footerInner.base}>
            {toolbarPill}
            {isKeyboardBar ? (
              <Button label={jinshuText('@jinshu.editor.done')} size="sm" variant="tonal" onClick={endEditing} data-testid={props['data-testid'] && `${props['data-testid']}-done`} />
            ) : (
              <view className={e.toolbarEnd.base}>
                {props.toolbarActions}
                {doc && (
                  <Tooltip content={jinshuText(sourceState ? '@jinshu.editor.source.leave' : '@jinshu.editor.source.enter')} placement="top"><IconButton
                    label={jinshuText(sourceState ? '@jinshu.editor.source.leave' : '@jinshu.editor.source.enter')}
                    icon={'code'}
                    size="sm"
                    variant={sourceState ? 'tonal' : 'ghost'}
                    isDisabled={!sourceState && !canSource}
                    disabledMessage={profileProblems.length > 0 ? jinshuText('@jinshu.editor.source.unavailable', { reason: formatLineWith(profileProblems, jinshuText) }) : undefined}
                    isLoading={sourceState?.pending !== undefined}
                    onClick={() => (sourceState ? leaveSource() : enterSource())}
                    data-testid={props['data-testid'] && `${props['data-testid']}-source`}
                  /></Tooltip>
                )}
                <Tooltip content={jinshuText('@jinshu.editor.find.toggle')} placement="top"><IconButton label={jinshuText('@jinshu.editor.find.toggle')} icon="search" size="sm" variant={showFind.value ? 'tonal' : 'ghost'} onClick={() => showFind.set(!showFind.value)} /></Tooltip>
                {chan && (
                  <>
                    <Popover
                      label={jinshuText('@jinshu.editor.history')}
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
                                      <Button label={jinshuText('@jinshu.editor.undo')} size="sm" variant="ghost" onClick={() => sendMsg({ t: 'history', action: 'undoBatch', batchId: entry.batchId })} />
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
                    </Popover>
                    {wordCount}
                    {!savesItself && (hasChanges || saveStatus === 'failed' || saveStatus === 'saving') ? (
                      <Button
                        label={saveStatus === 'saving' ? jinshuText('@jinshu.editor.save.saving') : saveStatus === 'failed' ? jinshuText('@jinshu.editor.save.retry') : jinshuText('@jinshu.editor.save')}
                        size="sm"
                        variant={saveStatus === 'failed' ? 'destructive' : 'primary'}
                        isDisabled={saveStatus === 'saving'}
                        onClick={() => sendMsg({ t: 'save', action: 'save' })}
                      />
                    ) : (
                      <view className={e.saved.base}>
                        {!hasChanges && saveStatus !== 'saving' && <vector aria-hidden paths={SAVED_PATH} viewBox={[0, 0, 16, 16]} className={e.saved.glyph} />}
                        <text className={e.saved.label}>{saveLabel}</text>
                      </view>
                    )}
                  </>
                )}
                {!chan && wordCount}
              </view>
            )}
          </view>
        </view>
      )}

      {previewImage && (
        <Lightbox
          isOpen
          onOpenChange={open => {
            if (!open) previewId.set(null);
          }}
          index={0}
          onIndexChange={() => previewId.set(previewId.value)}
          label={jinshuText('@jinshu.editor.selection.preview')}
          images={[{ src: props.resolveSrc ? props.resolveSrc(previewImage.src) : previewImage.src, alt: previewImage.alt ?? '' }]}
        />
      )}

      {/* Leave guard confirmation dialog */}
      <Dialog
        isOpen={guard.pending !== null}
        onOpenChange={open => {
          if (open) return;
          leaving.set(null);
          guard.answer(false);
        }}
        label={jinshuText('@jinshu.editor.leave.title')}
        description={jinshuText('@jinshu.editor.leave.description')}
        actions={
          <>
            <Button label={jinshuText('@jinshu.editor.leave.stay')} variant="secondary" onClick={() => guard.answer(false)} />
            <Button
              label={leaving.value !== null ? jinshuText('@jinshu.editor.save.saving') : jinshuText('@jinshu.editor.leave.save')}
              variant="primary"
              isDisabled={leaving.value !== null}
              onClick={() => {
                flushDrafts();
                if (!chan) return guard.answer(true);
                const requestId = newBlockId('save');
                leaving.set(requestId);
                sendMsg({ t: 'save', action: 'save', requestId });
              }}
            />
            <Button label={jinshuText('@jinshu.editor.leave.discard')} variant="destructive" onClick={() => guard.answer(true)} />
          </>
        }
      />
    </view>
  );
}
