import type {
  AudioBlock,
  BlockSpec,
  CalloutBlock,
  CalloutTone,
  CodeBlock,
  ColumnItem,
  ColumnsBlock,
  DetailsBlock,
  DividerBlock,
  CustomBlock,
  FileBlock,
  FileDisplay,
  HardBreak,
  HeadingBlock,
  HeadingLevel,
  ImageBlock,
  ImageSize,
  Inline,
  InlineAtom,
  InlineKind,
  InlineMath,
  InlineMarks, InlineRun,
  InlineSpec,
  JinshuBlock,
  JinshuDocument,
  ListBlock,
  ListItem,
  ListStyle,
  MathBlock,
  MediaChapter,
  OutlineItem,
  ParagraphBlock,
  Position,
  QuoteBlock,
  TableAlign,
  TableBlock,
  TableCell,
  TableRow,
  VideoBlock,
  VideoSubtitle,
} from './types.ts';
import { headOfBytes } from '../internal/wholeText.ts';

const ID_ALPHABET = '0123456789abcdefghijklmnopqrstuvwxyz';

/** Generates a stable short random block id matching `[a-z0-9_-]{1,32}`. */
export function newBlockId(prefix = 'b'): string {
  let rand = '';
  // Eight, so that a paste of thousands of blocks does not make the same one twice.
  for (let i = 0; i < 8; i++) {
    rand += ID_ALPHABET[Math.floor(Math.random() * ID_ALPHABET.length)];
  }
  const cleanPrefix = prefix.toLowerCase().replace(/[^a-z0-9_-]/g, '').slice(0, 12) || 'b';
  return `${cleanPrefix}_${rand}`;
}

const INLINE_KIND_KEYS: readonly (readonly [string, InlineKind])[] = [
  ['text', 'text'],
  ['break', 'break'],
  ['math', 'math'],
  ['inline', 'atom'],
];

/**
 * The one inline discriminator: which of `text` / `break` / `math` / `inline` is present.
 * `undefined` when none is, or when more than one is (a validation error).
 */
export function inlineKind(item: unknown): InlineKind | undefined {
  if (item === null || typeof item !== 'object' || Array.isArray(item)) return undefined;
  let kind: InlineKind | undefined;
  for (const [key, k] of INLINE_KIND_KEYS) {
    if ((item as Record<string, unknown>)[key] !== undefined && Object.prototype.hasOwnProperty.call(item, key)) {
      if (kind) return undefined;
      kind = k;
    }
  }
  return kind;
}

export function isInlineRun(item: Inline): item is InlineRun {
  return inlineKind(item) === 'text';
}

export function isHardBreak(item: Inline): item is HardBreak {
  return inlineKind(item) === 'break';
}

export function isInlineAtom(item: Inline): item is InlineAtom {
  return inlineKind(item) === 'atom';
}

export function isInlineMath(item: Inline): item is InlineMath {
  return inlineKind(item) === 'math';
}

/** Converts `string | Inline[]` into `Inline[]`. */
export function toInlines(input: string | readonly Inline[]): readonly Inline[] {
  if (typeof input === 'string') {
    return input.length === 0 ? [] : [{ text: input }];
  }
  return input;
}

/** Extracts plain text from an `Inline[]` sequence. */
export function plainText(inlines: readonly Inline[] | undefined): string {
  if (!Array.isArray(inlines) || inlines.length === 0) return '';
  let out = '';
  for (const item of inlines) {
    switch (inlineKind(item)) {
      case 'text': out += (item as InlineRun).text; break;
      case 'break': out += '\n'; break;
      case 'math': out += (item as InlineMath).math; break;
      case 'atom': out += (item as InlineAtom).fallback; break;
    }
  }
  return out;
}

/** Computes UTF-16 code unit length of an `Inline[]` sequence (break/atom/math each count as 1). */
export function inlineLength(inlines: readonly Inline[]): number {
  let len = 0;
  for (const item of inlines) {
    if (isInlineRun(item)) len += item.text.length;
    else len += 1;
  }
  return len;
}

/** Text with its marks: `run('now', { bold: true })`. A builder that takes a string makes one without marks. */
export function run(text: string, marks?: InlineMarks): InlineRun {
  return marks ? { text, ...marks } : { text };
}

/** A line break within a paragraph; `\n` may not stand in a text. */
export function hardBreak(): HardBreak {
  return { break: true };
}

/** A formula within a line, in LaTeX. */
export function inlineMath(latex: string): InlineMath {
  return { math: latex };
}

/** An inline of the app's own, as `spec` from `defineInline` has it. */
export function inlineAtom<TAttrs extends Readonly<Record<string, unknown>>>(spec: InlineSpec<TAttrs>, attributes: TAttrs, options?: { id?: string }): InlineAtom {
  return { id: options?.id ?? newBlockId('at'), inline: spec.inline, version: spec.version, attributes, fallback: spec.fallbackText(attributes) };
}

// Builders take what a block holds positionally, and everything optional, its id included, in one options object.

/** A paragraph. As every builder here, it makes a new id unless given one. */
export function paragraph(content: string | readonly Inline[] = [], options?: { id?: string }): ParagraphBlock {
  return { id: options?.id ?? newBlockId('p'), type: 'paragraph', runs: toInlines(content) };
}

/** A heading of level 1 to 4. */
export function heading(level: HeadingLevel, content: string | readonly Inline[], options?: { id?: string }): HeadingBlock {
  return { id: options?.id ?? newBlockId('h'), type: 'heading', level, runs: toInlines(content) };
}

/** A quotation of blocks. */
export function quote(blocks: readonly JinshuBlock[], options?: { id?: string }): QuoteBlock {
  return { id: options?.id ?? newBlockId('q'), type: 'quote', blocks };
}

/** A callout. Without a `title` the reader writes the name of its tone. */
export function callout(
  tone: CalloutTone,
  blocks: readonly JinshuBlock[],
  options?: { title?: string | readonly Inline[]; id?: string },
): CalloutBlock {
  const block: CalloutBlock = {
    id: options?.id ?? newBlockId('c'),
    type: 'callout',
    tone,
    ...(options?.title !== undefined ? { title: toInlines(options.title) } : {}),
    blocks,
  };
  return block;
}

/** A fold, closed unless `defaultOpen`. */
export function details(
  summary: string | readonly Inline[],
  blocks: readonly JinshuBlock[],
  options?: {
    /** @default false */
    defaultOpen?: boolean;
    id?: string;
  },
): DetailsBlock {
  return {
    id: options?.id ?? newBlockId('d'),
    type: 'details',
    summary: toInlines(summary),
    ...(options?.defaultOpen ? { defaultOpen: true } : {}),
    blocks,
  };
}

/** An item of a `list`; `blocks` stand under its line, a nested list too. */
export function listItem(
  content: string | readonly Inline[],
  options?: {
    id?: string;
    /** @default false */
    checked?: boolean;
    blocks?: readonly JinshuBlock[];
  },
): ListItem {
  return {
    id: options?.id ?? newBlockId('li'),
    ...(options?.checked !== undefined ? { checked: options.checked } : {}),
    runs: toInlines(content),
    ...(options?.blocks && options.blocks.length > 0 ? { blocks: options.blocks } : {}),
  };
}

/** A list. `start` is the first number of an ordered one. */
export function list(
  style: ListStyle,
  items: readonly ListItem[],
  options?: { start?: number; id?: string },
): ListBlock {
  return {
    id: options?.id ?? newBlockId('l'),
    type: 'list',
    style,
    ...(options?.start !== undefined && options.start !== 1 ? { start: options.start } : {}),
    items,
  };
}

/** A block of code. `highlightLines` counts from 1. */
export function codeBlock(
  code: string,
  options?: {
    /** @default 'text' */
    language?: string;
    filename?: string;
    highlightLines?: readonly number[];
    id?: string;
  },
): CodeBlock {
  return {
    id: options?.id ?? newBlockId('code'),
    type: 'code',
    language: options?.language ?? 'text',
    code,
    ...(options?.filename ? { filename: options.filename } : {}),
    ...(options?.highlightLines && options.highlightLines.length > 0 ? { highlightLines: options.highlightLines } : {}),
  };
}

/** A formula on a line of its own, in LaTeX. */
export function mathBlock(latex: string, options?: { id?: string }): MathBlock {
  return { id: options?.id ?? newBlockId('m'), type: 'math', latex };
}

/** A row for `table`, where it is to have an id of its own. */
export function tableRow(cells: readonly (string | readonly Inline[])[], options?: { id?: string }): TableRow {
  return { id: options?.id ?? newBlockId('r'), cells: cells.map(c => ({ runs: toInlines(c) })) };
}

/** A table row as `table` takes it: its cells, or a `TableRow` that keeps its id. */
export type TableRowInput = readonly (string | readonly Inline[])[] | TableRow;
const toRow = (row: TableRowInput): TableRow => (Array.isArray(row) ? tableRow(row as readonly (string | readonly Inline[])[]) : (row as TableRow));

/**
 * Builds a table. `header` becomes `rows[0]` with `headerRow: true`; pass `null` for a table without one.
 * A row given as a `TableRow`, the header too, keeps its id; a plain cell array gets a fresh one.
 */
export function table(
  header: TableRowInput | null,
  rows: readonly TableRowInput[],
  options?: { align?: readonly TableAlign[]; widths?: readonly number[]; id?: string },
): TableBlock {
  const body = rows.map(toRow);
  return {
    id: options?.id ?? newBlockId('t'),
    type: 'table',
    ...(options?.align ? { align: options.align } : {}),
    ...(options?.widths ? { widths: options.widths } : {}),
    ...(header ? { headerRow: true as const } : {}),
    rows: header ? [toRow(header), ...body] : body,
  };
}

/** A cell holding these inlines. */
export function tableCell(content: string | readonly Inline[]): TableCell {
  return { runs: toInlines(content) };
}

/** Number of columns (cells in the first row). */
export function tableColumnCount(block: TableBlock): number {
  return block.rows[0]?.cells.length ?? 0;
}

/** Blocks side by side: one array of blocks per column. `widths` are shares, such as `[2, 1]`. */
export function columns(
  items: readonly (readonly JinshuBlock[] | ColumnItem)[],
  options?: { widths?: readonly number[]; id?: string },
): ColumnsBlock {
  return {
    id: options?.id ?? newBlockId('cols'),
    type: 'columns',
    ...(options?.widths ? { widths: options.widths } : {}),
    columns: items.map(c => (Array.isArray(c) ? { id: newBlockId('col'), blocks: c } : (c as ColumnItem))),
  };
}

/** A line across. */
export function divider(options?: { id?: string }): DividerBlock {
  return { id: options?.id ?? newBlockId('hr'), type: 'divider' };
}

/** A picture. With `width` and `height`, its place is kept before it loads. */
export function image(
  src: string,
  options?: { alt?: string; width?: number; height?: number; caption?: string | readonly Inline[]; size?: ImageSize; id?: string },
): ImageBlock {
  return {
    id: options?.id ?? newBlockId('img'),
    type: 'image',
    src,
    ...(options?.alt !== undefined ? { alt: options.alt } : {}),
    ...(options?.width !== undefined ? { width: options.width } : {}),
    ...(options?.height !== undefined ? { height: options.height } : {}),
    ...(options?.caption !== undefined ? { caption: toInlines(options.caption) } : {}),
    ...(options?.size && options.size !== 'full' ? { size: options.size } : {}),
  };
}

/** A video. `seek` and `maxRate` only tighten what the reader allows. */
export function video(
  src: string,
  options?: {
    poster?: string;
    durationMs?: number;
    caption?: string | readonly Inline[];
    chapters?: readonly MediaChapter[];
    subtitles?: readonly VideoSubtitle[];
    seek?: VideoBlock['seek'];
    maxRate?: number;
    id?: string;
  },
): VideoBlock {
  return {
    id: options?.id ?? newBlockId('v'),
    type: 'video',
    src,
    ...(options?.poster ? { poster: options.poster } : {}),
    ...(options?.durationMs !== undefined ? { durationMs: options.durationMs } : {}),
    ...(options?.caption !== undefined ? { caption: toInlines(options.caption) } : {}),
    ...(options?.chapters && options.chapters.length > 0 ? { chapters: options.chapters } : {}),
    ...(options?.subtitles && options.subtitles.length > 0 ? { subtitles: options.subtitles } : {}),
    ...(options?.seek ? { seek: options.seek } : {}),
    ...(options?.maxRate !== undefined ? { maxRate: options.maxRate } : {}),
  };
}

/** An audio. */
export function audio(
  src: string,
  options?: {
    title?: string;
    cover?: string;
    durationMs?: number;
    chapters?: readonly MediaChapter[];
    transcript?: readonly JinshuBlock[];
    id?: string;
  },
): AudioBlock {
  return {
    id: options?.id ?? newBlockId('a'),
    type: 'audio',
    src,
    ...(options?.title ? { title: options.title } : {}),
    ...(options?.cover ? { cover: options.cover } : {}),
    ...(options?.durationMs !== undefined ? { durationMs: options.durationMs } : {}),
    ...(options?.chapters && options.chapters.length > 0 ? { chapters: options.chapters } : {}),
    ...(options?.transcript && options.transcript.length > 0 ? { transcript: options.transcript } : {}),
  };
}

/** A file; without `display` it shows as the source's `filePolicy` says. */
export function fileBlock(
  src: string,
  name: string,
  options?: {
    display?: FileDisplay;
    mimeType?: string;
    sizeBytes?: number;
    pageCount?: number;
    description?: string;
    id?: string;
  },
): FileBlock {
  return {
    id: options?.id ?? newBlockId('f'),
    type: 'file',
    src,
    name,
    ...(options?.display ? { display: options.display } : {}),
    ...(options?.mimeType ? { mimeType: options.mimeType } : {}),
    ...(options?.sizeBytes !== undefined ? { sizeBytes: options.sizeBytes } : {}),
    ...(options?.pageCount !== undefined ? { pageCount: options.pageCount } : {}),
    ...(options?.description ? { description: options.description } : {}),
  };
}

/** A block of the app's own, as `spec` from `defineBlock` has it. */
export function customBlock<TAttrs extends Readonly<Record<string, unknown>>>(
  spec: BlockSpec<TAttrs>,
  attributes: TAttrs,
  options?: { runs?: readonly Inline[]; blocks?: readonly JinshuBlock[]; id?: string },
): CustomBlock<TAttrs> {
  return {
    id: options?.id ?? newBlockId('x'),
    type: spec.type,
    version: spec.version,
    attributes,
    fallback: spec.fallbackText(attributes),
    ...(options?.runs ? { runs: options.runs } : {}),
    ...(options?.blocks ? { blocks: options.blocks } : {}),
  };
}

/** A new document; without `blocks` it holds an empty paragraph. */
export function createDocument(options?: {
  id?: string;
  title?: string;
  lang?: string;
  /** The `id` of the template it is made from. */
  template?: string;
  meta?: Readonly<Record<string, unknown>>;
  blocks?: readonly JinshuBlock[];
}): JinshuDocument {
  const blocks = options?.blocks && options.blocks.length > 0 ? options.blocks : [paragraph()];
  return {
    version: 1,
    ...(options?.id ? { id: options.id } : {}),
    ...(options?.title !== undefined ? { title: options.title } : {}),
    ...(options?.lang ? { lang: options.lang } : {}),
    ...(options?.template ? { template: options.template } : {}),
    ...(options?.meta ? { meta: options.meta } : {}),
    blocks,
  };
}

/** Visits every block in order, those within others too, with the id of what holds it: a block, a list item, a column, or `doc`. */
export function walkBlocks(blocks: readonly JinshuBlock[], visit: (block: JinshuBlock, parentId: string | 'doc') => void): void {
  walkIn(blocks, visit, 'doc');
}

function walkIn(blocks: readonly JinshuBlock[], visit: (block: JinshuBlock, parentId: string | 'doc') => void, parentId: string | 'doc'): void {
  for (const block of blocks) {
    visit(block, parentId);
    if (block.type === 'quote' || block.type === 'callout' || block.type === 'details') {
      walkIn(block.blocks, visit, block.id);
    } else if (block.type === 'list') {
      for (const item of block.items) {
        if (item.blocks) walkIn(item.blocks, visit, item.id);
      }
    } else if (block.type === 'columns') {
      for (const col of block.columns) {
        walkIn(col.blocks, visit, col.id);
      }
    } else if (block.type === 'audio' && block.transcript) {
      walkIn(block.transcript, visit, block.id);
    } else if (block.type.startsWith('x-') && (block as CustomBlock).blocks) {
      walkIn((block as CustomBlock).blocks!, visit, block.id);
    }
  }
}

/** Which side of what a place is; undefined for one that names none, or two. */
export function sideOf(at: Position | undefined): { readonly side: 'before' | 'after' | 'start' | 'end'; readonly id: string } | undefined {
  const named = (['before', 'after', 'start', 'end'] as const).filter(side => at?.[side] !== undefined);
  const id = at?.[named[0]];
  return named.length === 1 && typeof id === 'string' ? { side: named[0], id } : undefined;
}

/** Recursively collects blocks, optionally filtered by `type`. */
export function listBlocks<T extends JinshuBlock['type']>(
  doc: JinshuDocument,
  type: T,
): Extract<JinshuBlock, { readonly type: T }>[];
export function listBlocks(doc: JinshuDocument): JinshuBlock[];
export function listBlocks(doc: JinshuDocument, type?: string): JinshuBlock[] {
  const out: JinshuBlock[] = [];
  walkBlocks(doc.blocks, block => {
    if (!type || block.type === type) out.push(block);
  });
  return out;
}

/** Finds a block anywhere in the document by `id`. */
export function findBlockById(doc: JinshuDocument, id: string): JinshuBlock | undefined {
  let found = doc.blocks.find(block => block.id === id);
  if (!found) walkBlocks(doc.blocks, block => {
    if (!found && block.id === id) found = block;
  });
  return found;
}

/**
 * What to call a document: its title, else the plain text of a leading level-1 heading, as a Markdown
 * file names itself; '' when it has neither.
 */
export function documentTitle(doc: JinshuDocument): string {
  if (doc.title) return doc.title;
  const head = doc.blocks[0];
  return head?.type === 'heading' && head.level === 1 ? plainText(head.runs).replace(/\s+/g, ' ').trim() : '';
}

const outlineCache = new WeakMap<JinshuDocument, OutlineItem[]>();

/** The headings of a document in order, those within other blocks too. Worked out once per document. */
export function extractOutline(doc: JinshuDocument): OutlineItem[] {
  const cached = outlineCache.get(doc);
  if (cached) return cached;
  const items = listBlocks(doc, 'heading').map(h => ({
    id: h.id,
    level: h.level,
    label: headOfBytes(plainText(h.runs), 1_000),
  }));
  outlineCache.set(doc, items);
  return items;
}

/** Simple deterministic FNV-1a content hash for block change detection / observation contentHash. */
export function hashString(input: string): string {
  let h = 0x811c9dc5;
  for (let i = 0; i < input.length; i++) {
    h ^= input.charCodeAt(i);
    h = Math.imul(h, 0x01000193);
  }
  return (h >>> 0).toString(36);
}

export function blockContentHash(block: JinshuBlock): string {
  return hashString(JSON.stringify(block));
}
