import {
  isRecord,
  LIST_ITEM_FIELDS,
  RUN_MARK_FIELDS,
  blockFields,
  updatableFields,
  type FieldSpec,
} from './fields.ts';
import {
  inlineKind,
  isInlineRun,
  inlineLength,
  newBlockId,
  paragraph,
  plainText,
  sideOf,
  tableColumnCount,
  walkBlocks,
} from './helpers.ts';
import {
  blockFingerprint,
  inlinesToMarkup,
  parseInlineHolding,
  parseMarkupHolding,
  documentToMarkup,
  toBlockMarkup,
  type ExistingAtoms,
} from './markup.ts';
import { listsWithItems } from './listItems.ts';
import { indexOf, readHoldings, spanOf } from './holdings.ts';
import { isId, NewNames, inlinesWithoutHeldLinks, renamedProblem, renamedTarget, withoutHeldLinks, type NewId } from './newIds.ts';
import { emptyRegistry, validateJsonSchema } from './registry.ts';
import { upgraded } from './upgrade.ts';
import { checkAfter, checkFieldValue, headingInlines, normalizeHeading, normalizeInlines, normalizeNext } from './validate.ts';
import { untouchedTops } from './sidecar.ts';
import { keepSound, soundDocument } from './sound.ts';
import { isSame, sameContent } from './same.ts';
import { noteWordOf } from './noteWords.ts';
import words from '../i18n/words.ts';
import type {
  AnyJinshuOp,
  ApplyOpsResult,
  CheckOptions,
  BlockInput,
  CalloutBlock,
  CodeBlock,
  DetailsBlock,
  EditField,
  CustomBlock,
  HeadingBlock,
  ImageBlock,
  Inline,
  InlineAtom,
  InlineMarkKey,
  InlineMarks, InlineRun,
  JinshuBlock,
  JinshuDocument,
  JinshuRegistry,
  JinshuTextOp,
  ListBlock,
  ListItem,
  ParagraphBlock,
  Position,
  Problem,
  TableAlign,
  TableBlock,
  TableRow,
  VideoBlock,
} from './types.ts';

/** Any block's fields, as a program may have got them wrong. */
type LooseInput = Partial<Record<'rows' | 'blocks' | 'transcript' | 'items' | 'columns' | 'version' | 'fallback', any>>;

function hydrateBlockInput(given: BlockInput, registry: JinshuRegistry): JinshuBlock {
  const input = given as BlockInput & LooseInput;
  if (!isRecord(input) || typeof input.type !== 'string') return input as unknown as JinshuBlock;
  const id = input.id || newBlockId(input.type.slice(0, 4));
  const raw = { ...input, id } as Record<string, unknown>;
  if (Array.isArray(input.rows)) {
    raw.rows = input.rows.map((row: unknown) => (isRecord(row) && !row.id ? { ...row, id: newBlockId('r') } : row));
  }
  if (Array.isArray(input.blocks)) {
    raw.blocks = input.blocks.map((b: BlockInput) => hydrateBlockInput(b, registry));
  }
  if (Array.isArray(input.transcript)) raw.transcript = input.transcript.map((b: BlockInput) => hydrateBlockInput(b, registry));
  if (Array.isArray(input.items)) {
    raw.items = input.items.map((item: unknown) => (!isRecord(item) ? item : {
      ...item,
      id: item.id || newBlockId('li'),
      ...(Array.isArray(item.blocks) ? { blocks: item.blocks.map((b: BlockInput) => hydrateBlockInput(b, registry)) } : {}),
    }));
  }
  if (Array.isArray(input.columns)) {
    raw.columns = input.columns.map((col: unknown) => (!isRecord(col) ? col : {
      ...col,
      id: col.id || newBlockId('col'),
      blocks: Array.isArray(col.blocks) ? col.blocks.map((b: BlockInput) => hydrateBlockInput(b, registry)) : col.blocks,
    }));
  }
  if (input.type.startsWith('x-')) {
    const spec = registry.blocks.get(input.type);
    const attributes = (input as { attributes?: Record<string, unknown> }).attributes ?? {};
    raw.version = input.version ?? spec?.version ?? 1;
    raw.attributes = attributes;
    raw.fallback = input.fallback ?? `[${input.type}]`;
  }
  return raw as unknown as JinshuBlock;
}

function resolveNewBlocks(
  op: { readonly markup?: string; readonly blocks?: readonly BlockInput[] },
  registry: JinshuRegistry,
  opIndex: number,
  existingAtoms: ExistingAtoms,
  check: CheckOptions | undefined,
  holdLink: (() => void) | undefined,
): { blocks: JinshuBlock[]; problems: Problem[] } {
  if (op.markup !== undefined) {
    if (typeof op.markup !== 'string') {
      return { blocks: [], problems: [{ code: 'INVALID', severity: 'error', opIndex, message: 'markup must be a string.' }] };
    }
    const parsed = parseMarkupHolding(op.markup, { registry, existingAtoms, check }, holdLink);
    const problems = parsed.problems.map(p => ({ ...p, opIndex }));
    const hasError = problems.some(p => p.severity === 'error');
    if (hasError || parsed.blocks.length === 0) {
      if (!hasError && parsed.blocks.length === 0) {
        problems.push({ code: 'PARSE', severity: 'error', opIndex, message: 'Markup produced no blocks.' });
      }
      return { blocks: [], problems };
    }
    return { blocks: [...parsed.blocks], problems };
  }
  if (op.blocks !== undefined) {
    if (!Array.isArray(op.blocks) || op.blocks.length === 0) {
      return { blocks: [], problems: [{ code: 'INVALID', severity: 'error', opIndex, message: 'blocks must be a non-empty array.' }] };
    }
    const wrong = op.blocks.findIndex(b => !isRecord(b) || typeof b.type !== 'string');
    if (wrong >= 0) {
      const isMarkup = typeof op.blocks[wrong] === 'string';
      return { blocks: [], problems: [{ code: 'INVALID', severity: 'error', opIndex, message: `blocks[${wrong}] is not a block, an object with a \`type\`.${isMarkup ? ' Text in Jinshu Markup goes in `markup`, in place of `blocks`.' : ''}` }] };
    }
    return { blocks: op.blocks.map(b => hydrateBlockInput(b, registry)), problems: [] };
  }
  return { blocks: [], problems: [{ code: 'INVALID', severity: 'error', opIndex, message: 'Provide either markup or blocks.' }] };
}

interface BlockListRef {
  readonly list: JinshuBlock[];
  readonly index: number;
}

interface ListItemRef {
  readonly listBlock: ListBlock;
  readonly items: ListItem[];
  readonly index: number;
}

function cloneDoc(doc: JinshuDocument): JinshuDocument {
  return JSON.parse(JSON.stringify(doc)) as JinshuDocument;
}

/**
 * The working copy of a batch: the top-level array is copied, and a top-level block is copied only before an
 * op changes something in it, so every block the batch leaves alone stays shared with the input document.
 */
class Working {
  readonly doc: JinshuDocument;
  readonly source: JinshuDocument;
  private readonly copies = new Map<JinshuBlock, JinshuBlock>();
  private readonly list: readonly JinshuBlock[];
  // What the blocks this batch changed or added hold, until the next op.
  private changed: { readonly ids: ReadonlySet<string>; readonly atoms: ReadonlyMap<string, InlineAtom> } | null = null;
  // How far the last block found stood from its place in the input, and where it was.
  private shift = 0;
  private last = 0;
  // The ids ops put in, and whether one of them names something else as well.
  private readonly added = new Set<string>();
  /** The input's top-level blocks a delete took away. */
  readonly gone = new Set<JinshuBlock>();
  private hasRepeats = false;

  constructor(source: JinshuDocument) {
    this.source = source;
    this.list = [...source.blocks];
    this.doc = { ...source, blocks: this.list };
  }

  /** Whether a top-level block is the input's own, as it was. */
  private isInput(block: JinshuBlock): boolean {
    return indexOf(this.source).isTop(block);
  }

  /**
   * The top-level place an id is at or in, -1 for none. Looks outward from where the last find says it is, so
   * a batch in reading order steps straight from block to block, however long the document.
   */
  private topOf(id: string): number {
    const blocks = this.doc.blocks;
    const from = blocks === this.list ? indexOf(this.source).topOf(id) : undefined;
    const home = from === undefined ? undefined : this.source.blocks[from];
    const copy = home && this.copies.get(home);
    const isHere = (at: number) => {
      const block = blocks[at];
      return block !== undefined && (block === home || (block === copy && holds(block, id)) || (!this.isInput(block) && holds(block, id)));
    };
    const found = (at: number) => {
      if (from !== undefined) this.shift = at - from;
      return (this.last = at);
    };
    const near = Math.min(Math.max(from === undefined ? this.last : from + this.shift, 0), blocks.length - 1);
    for (let step = 0; step < blocks.length; step++) {
      if (isHere(near + step)) return found(near + step);
      if (step > 0 && isHere(near - step)) return found(near - step);
    }
    return -1;
  }

  /** Runs `find` on the top-level block holding `id`; on all of them while an id names two things, as the first one counts. */
  private within<T>(id: string, find: (blocks: JinshuBlock[], id: string, from: number, to: number) => T | null): T | null {
    const blocks = this.doc.blocks as JinshuBlock[];
    if (this.hasRepeats) return find(blocks, id, 0, blocks.length);
    const at = this.topOf(id);
    return at < 0 ? null : find(blocks, id, at, at + 1);
  }

  /** The block `id`, wherever it is. */
  block(id: string): BlockListRef | null {
    return this.within(id, findBlockLocation);
  }

  /** The list item `id`, wherever it is. */
  item(id: string): ListItemRef | null {
    return this.within(id, findListItemLocation);
  }

  /** The blocks in a container, list item or column, or the document's own. */
  children(id: string): JinshuBlock[] | null {
    return id === 'doc' ? (this.doc.blocks as JinshuBlock[]) : this.within(id, findContainerChildren);
  }

  /** Notes new blocks and ids; those of the block they replace are not new. */
  add(blocks: readonly JinshuBlock[], replaced?: JinshuBlock): void {
    const kept = new Set(replaced ? readHoldings(replaced).ids : []);
    for (const id of blocks.flatMap(block => readHoldings(block).ids)) {
      if (kept.has(id)) continue;
      if (this.added.has(id) || indexOf(this.source).blockOf(id)) this.hasRepeats = true;
      this.added.add(id);
    }
  }

  private changedHoldings() {
    if (this.changed) return this.changed;
    const ids = new Set<string>();
    const atoms = new Map<string, InlineAtom>();
    for (const block of this.doc.blocks) {
      if (this.isInput(block)) continue;
      const held = readHoldings(block);
      for (const id of held.ids) ids.add(id);
      for (const id of held.rows) ids.add(id);
      for (const atom of held.atoms) atoms.set(atom.id, atom);
    }
    return (this.changed = { ids, atoms });
  }

  /** Whether what the input's `top` holds is still there as it was. */
  private stands(top: JinshuBlock | undefined): boolean {
    return top !== undefined && this.doc.blocks === this.list && !this.copies.has(top) && !this.gone.has(top);
  }

  /** The inline atom `id` names, so markup that echoes it keeps its attributes. */
  readonly atoms: ExistingAtoms = {
    get: id => {
      const changed = this.changedHoldings().atoms.get(id);
      if (changed) return changed;
      const index = indexOf(this.source);
      return this.stands(index.blockOf(id)) ? index.atomOf(id) : undefined;
    },
  };

  /** Whether a block, item, row, column or atom has this id. */
  isTaken(id: string): boolean {
    const { ids, atoms } = this.changedHoldings();
    return ids.has(id) || atoms.has(id) || this.stands(indexOf(this.source).blockOf(id));
  }

  /** Copies the top-level block holding `id`, the block itself when it is top-level. */
  own(id: unknown): void {
    if (typeof id !== 'string') return;
    const original = indexOf(this.source).blockOf(id);
    if (!original || this.copies.has(original)) return;
    const blocks = this.doc.blocks as JinshuBlock[];
    const i = this.hasRepeats ? blocks.indexOf(original) : this.topOf(id);
    // Gone from the top level (deleted or replaced earlier in the batch): nothing shared is left to copy.
    if (blocks[i] !== original) return;
    const copy = cloneDoc({ blocks: [original] } as unknown as JinshuDocument).blocks[0];
    this.copies.set(original, copy);
    blocks[i] = copy;
  }

  private isTop(id: unknown): boolean {
    if (id === 'doc') return true;
    return typeof id === 'string' && !this.hasRepeats && this.doc.blocks[this.topOf(id)]?.id === id;
  }

  /** Copies every top-level block an op may change before it runs; one that only comes, goes or stands beside is not changed. */
  ownFor(op: AnyJinshuOp): void {
    this.changed = null;
    if (!isRecord(op)) return;
    const raw = op as unknown as Record<string, unknown>;
    const place = [raw.at, raw.to].find(isRecord) ?? {};
    const beside = [place.before, place.after].filter(id => id !== undefined && !this.isTop(id));
    const into = [place.start, place.end].filter(id => id !== undefined && id !== 'doc');
    const staysTop = raw.op === 'delete' || (raw.op === 'move' && beside.length === 0 && into.length === 0);
    if (!staysTop || !this.isTop(raw.id)) this.own(raw.id);
    if (isRecord(raw.target)) this.own(raw.target.blockId);
    for (const id of [...beside, ...into]) this.own(id);
  }
}

/** The places in `after` of the top-level blocks it shares with `before`. */
function sharedTops(before: readonly JinshuBlock[], after: readonly JinshuBlock[]): { has(top: number): boolean } {
  const { from, a, b } = spanOf(before, after);
  const was = new Set(before.slice(from, a));
  return { has: top => top < from || top >= b || was.has(after[top]) };
}

/** Whether `top` is, or has in it, the block, list item or column `id`. */
function holds(top: JinshuBlock, id: string): boolean {
  if (top.id === id) return true;
  let isIn = false;
  walkBlocks([top], block => {
    isIn ||= block.id === id || (block.type === 'list' ? block.items.some(item => item.id === id) : block.type === 'columns' && block.columns.some(col => col.id === id));
  });
  return isIn;
}

function findBlockLocation(blocks: JinshuBlock[], id: string, from = 0, to = blocks.length): BlockListRef | null {
  for (let i = from; i < to; i++) {
    const b = blocks[i];
    if (b.id === id) return { list: blocks, index: i };
    if (b.type === 'quote' || b.type === 'callout' || b.type === 'details') {
      const found = findBlockLocation(b.blocks as JinshuBlock[], id);
      if (found) return found;
    } else if (b.type === 'list') {
      for (const item of b.items) {
        if (item.blocks) {
          const found = findBlockLocation(item.blocks as JinshuBlock[], id);
          if (found) return found;
        }
      }
    } else if (b.type === 'columns') {
      for (const col of b.columns) {
        const found = findBlockLocation(col.blocks as JinshuBlock[], id);
        if (found) return found;
      }
    } else if (b.type === 'audio' && b.transcript) {
      const found = findBlockLocation(b.transcript as JinshuBlock[], id);
      if (found) return found;
    } else if (b.type.startsWith('x-') && (b as CustomBlock).blocks) {
      const found = findBlockLocation((b as CustomBlock).blocks as JinshuBlock[], id);
      if (found) return found;
    }
  }
  return null;
}

function findListItemLocation(blocks: JinshuBlock[], itemId: string, from = 0, to = blocks.length): ListItemRef | null {
  for (let at = from; at < to; at++) {
    const b = blocks[at];
    if (b.type === 'list') {
      const items = b.items as ListItem[];
      for (let i = 0; i < items.length; i++) {
        if (items[i].id === itemId) return { listBlock: b, items, index: i };
        if (items[i].blocks) {
          const found = findListItemLocation(items[i].blocks as JinshuBlock[], itemId);
          if (found) return found;
        }
      }
    } else if (b.type === 'quote' || b.type === 'callout' || b.type === 'details') {
      const found = findListItemLocation(b.blocks as JinshuBlock[], itemId);
      if (found) return found;
    } else if (b.type === 'columns') {
      for (const col of b.columns) {
        const found = findListItemLocation(col.blocks as JinshuBlock[], itemId);
        if (found) return found;
      }
    } else if (b.type.startsWith('x-') && (b as CustomBlock).blocks) {
      const found = findListItemLocation((b as CustomBlock).blocks as JinshuBlock[], itemId);
      if (found) return found;
    }
  }
  return null;
}

function findContainerChildren(tops: JinshuBlock[], containerId: string, from: number, to: number): JinshuBlock[] | null {
  const loc = findBlockLocation(tops, containerId, from, to);
  if (loc) {
    const b = loc.list[loc.index];
    if (b.type === 'quote' || b.type === 'callout' || b.type === 'details') return b.blocks as JinshuBlock[];
    if (b.type === 'audio') {
      const a = b as { transcript?: JinshuBlock[] };
      if (!a.transcript) a.transcript = [];
      return a.transcript;
    }
    if (b.type.startsWith('x-')) {
      const ext = b as { blocks?: JinshuBlock[] };
      if (!ext.blocks) ext.blocks = [];
      return ext.blocks;
    }
    return null;
  }
  // Check column id or list item id
  let colTarget: JinshuBlock[] | null = null;
  function scan(blocks: JinshuBlock[]): void {
    for (const b of blocks) {
      if (colTarget) return;
      if (b.type === 'columns') {
        for (const col of b.columns) {
          if (col.id === containerId) {
            colTarget = col.blocks as JinshuBlock[];
            return;
          }
          scan(col.blocks as JinshuBlock[]);
        }
      } else if (b.type === 'list') {
        for (const item of b.items) {
          if (item.id === containerId) {
            const mutable = item as { blocks?: JinshuBlock[] };
            if (!mutable.blocks) mutable.blocks = [];
            colTarget = mutable.blocks;
            return;
          }
          if (item.blocks) scan(item.blocks as JinshuBlock[]);
        }
      } else if (b.type === 'quote' || b.type === 'callout' || b.type === 'details') {
        scan(b.blocks as JinshuBlock[]);
      } else if (b.type.startsWith('x-') && (b as CustomBlock).blocks) {
        scan((b as CustomBlock).blocks as JinshuBlock[]);
      }
    }
  }
  scan(tops.slice(from, to));
  return colTarget;
}

/** What goes into a list: a list's items, and each paragraph as one. */
function insertItems(work: Working, target: ListBlock, index: number, blocks: readonly JinshuBlock[], opIndex: number): Problem | null {
  const listId = target.id;
  const items: ListItem[] = [];
  for (const b of blocks) {
    if (b.type === 'list') items.push(...b.items);
    else if (b.type === 'paragraph') items.push({ id: b.id, runs: b.runs });
    else return { code: 'INVALID', severity: 'error', opIndex, id: listId, message: `A "${b.type}" cannot stand in the list "${listId}" as an item. Insert a <list> or paragraphs, or put it in an item: { end: itemId }.` };
  }
  const place = work.block(listId)!;
  const all = [...target.items.slice(0, index), ...items, ...target.items.slice(index)];
  place.list.splice(place.index, 1, ...listsWithItems(target, all, blocks, id => work.isTaken(id)));
  return null;
}

function insertAtPosition(
  work: Working,
  at: Position,
  newBlocks: readonly JinshuBlock[],
  opIndex: number,
): Problem | null {
  const place = isRecord(at) ? sideOf(at) : undefined;
  if (!place) return { code: 'INVALID', severity: 'error', opIndex, message: 'A place is one of { before: id }, { after: id }, { start: id } and { end: id }, not two of them; `doc` as the id of the last two is the document.' };
  const { side, id } = place;
  if (side === 'before' || side === 'after') {
    const step = side === 'before' ? 0 : 1;
    const loc = work.block(id);
    if (loc) {
      loc.list.splice(loc.index + step, 0, ...newBlocks);
      return null;
    }
    // Check if targeting a list item `<li id="...">`
    const liLoc = work.item(id);
    if (liLoc) return insertItems(work, liLoc.listBlock, liLoc.index + step, newBlocks, opIndex);
    return { code: 'NOT_FOUND', severity: 'error', opIndex, id, message: `Target id "${id}" not found.` };
  }

  const list = id === 'doc' ? null : work.block(id);
  const target = list?.list[list.index];
  if (target?.type === 'list') return insertItems(work, target, side === 'start' ? 0 : target.items.length, newBlocks, opIndex);
  const container = work.children(id);
  if (!container) {
    return { code: 'NOT_FOUND', severity: 'error', opIndex, id, message: `Container "${id}" not found or cannot hold child blocks.` };
  }
  if (side === 'start') container.unshift(...newBlocks);
  else container.push(...newBlocks);
  return null;
}

/** Where blocks and list items are: a batch's working copy, or a document as it stands. */
type Places = Pick<Working, 'block' | 'item'>;

const placesIn = (doc: JinshuDocument): Places => {
  const within = <T,>(id: string, find: (blocks: JinshuBlock[], id: string, from: number, to: number) => T | null): T | null => {
    const at = indexOf(doc).topOf(id);
    return at === undefined ? null : find(doc.blocks as JinshuBlock[], id, at, at + 1);
  };
  return { block: id => within(id, findBlockLocation), item: id => within(id, findListItemLocation) };
};

function getInlineField(
  places: Places,
  id: string,
  field: EditField | undefined,
): { inlines: readonly Inline[]; inHeading: boolean; set: (next: readonly Inline[]) => void } | null {
  const loc = places.block(id);
  if (!loc) {
    // Check list item
    const liLoc = places.item(id);
    if (liLoc && (!field || field === 'runs')) {
      return {
        inlines: liLoc.items[liLoc.index].runs,
        inHeading: false,
        set: next => {
          liLoc.items[liLoc.index] = { ...liLoc.items[liLoc.index], runs: next };
        },
      };
    }
    return null;
  }

  const blk = loc.list[loc.index];
  const f = field ?? 'runs';
  if (f === 'runs' && blk.type.startsWith('x-') && (blk as CustomBlock).blocks === undefined) {
    const ext = blk as CustomBlock;
    return {
      inlines: ext.runs ?? [],
      inHeading: false,
      set: next => {
        loc.list[loc.index] = { ...ext, runs: next } as CustomBlock;
      },
    };
  }
  if (f === 'runs' && (blk.type === 'paragraph' || blk.type === 'heading')) {
    return {
      inlines: blk.runs,
      inHeading: blk.type === 'heading',
      set: next => {
        loc.list[loc.index] = { ...blk, runs: next } as ParagraphBlock | HeadingBlock;
      },
    };
  }
  if (f === 'title' && blk.type === 'callout') {
    return {
      inlines: blk.title ?? [],
      inHeading: false,
      set: next => {
        loc.list[loc.index] = { ...blk, title: next } as CalloutBlock;
      },
    };
  }
  if (f === 'summary' && blk.type === 'details') {
    return {
      inlines: blk.summary,
      inHeading: false,
      set: next => {
        loc.list[loc.index] = { ...blk, summary: next } as DetailsBlock;
      },
    };
  }
  if (f === 'caption' && (blk.type === 'image' || blk.type === 'video')) {
    return {
      inlines: blk.caption ?? [],
      inHeading: false,
      set: next => {
        loc.list[loc.index] = { ...blk, caption: next } as ImageBlock | VideoBlock;
      },
    };
  }
  if (typeof f === 'object' && blk.type === 'table') {
    const cell = (f as { cell?: readonly [unknown, unknown] }).cell;
    if (!Array.isArray(cell)) return null;
    const [rowId, c] = cell;
    const r = blk.rows.findIndex(row => row.id === rowId);
    const row = blk.rows[r];
    if (!row || typeof c !== 'number' || c < 0 || c >= row.cells.length) return null;
    return {
      inlines: row.cells[c].runs,
      inHeading: false,
      set: next => {
        const rows = blk.rows.map((rr, i) => (i === r ? { ...rr, cells: rr.cells.map((cell, j) => (j === c ? { ...cell, runs: next } : cell)) } : rr));
        loc.list[loc.index] = { ...blk, rows } as TableBlock;
      },
    };
  }
  return null;
}

/** The text ops count in: a field's inlines, or a code block's text as one run; null when there is none. */
export function inlinesAt(doc: JinshuDocument, id: string, field: EditField | undefined): readonly Inline[] | null {
  if (field === undefined || field === 'code') {
    const loc = placesIn(doc).block(id);
    const block = loc?.list[loc.index];
    if (block?.type === 'code') return block.code ? [{ text: block.code }] : [];
  }
  return getInlineField(placesIn(doc), id, field)?.inlines ?? null;
}

/** Checks whether UTF-16 offset `at` splits a surrogate pair in `text`. */
export function isSurrogateSplit(text: string, at: number): boolean {
  if (at <= 0 || at >= text.length) return false;
  const prev = text.charCodeAt(at - 1);
  const next = text.charCodeAt(at);
  return prev >= 0xd800 && prev <= 0xdbff && next >= 0xdc00 && next <= 0xdfff;
}

/** Checks whether UTF-16 inline offset `at` splits a surrogate pair inside `inlines`. */
export function isInlineSurrogateSplit(inlines: readonly Inline[], at: number): boolean {
  if (at <= 0) return false;
  let cursor = 0;
  for (const item of inlines) {
    if (isInlineRun(item)) {
      const end = cursor + item.text.length;
      if (at > cursor && at < end) {
        return isSurrogateSplit(item.text, at - cursor);
      }
      cursor = end;
    } else {
      cursor += 1;
    }
  }
  return false;
}

/** Slices `inlines` at UTF-16 code unit offset `at` into `[before, after]`. */
export function splitInlinesAt(inlines: readonly Inline[], at: number): [Inline[], Inline[]] {
  const before: Inline[] = [];
  const after: Inline[] = [];
  let cursor = 0;

  for (const item of inlines) {
    if (isInlineRun(item)) {
      const end = cursor + item.text.length;
      if (end <= at) {
        before.push(item);
      } else if (cursor >= at) {
        after.push(item);
      } else {
        const cut = at - cursor;
        if (cut > 0) before.push({ ...item, text: item.text.slice(0, cut) });
        if (cut < item.text.length) after.push({ ...item, text: item.text.slice(cut) });
      }
      cursor = end;
    } else {
      if (cursor < at) before.push(item);
      else after.push(item);
      cursor += 1;
    }
  }
  return [before, after];
}

function spliceInlines(
  inlines: readonly Inline[],
  from: number,
  to: number,
  insert: readonly Inline[],
  inHeading: boolean,
): Inline[] {
  const [prefix] = splitInlinesAt(inlines, Math.max(0, from));
  const [, suffix] = splitInlinesAt(inlines, Math.max(from, to));
  if (!inHeading) return normalizeInlines([...prefix, ...insert, ...suffix]);
  // A heading shows no bold, raised or lowered text, so what is typed comes without: it is as bold as what it replaces or
  // follows, and raised or lowered where it replaces such text or goes into the middle of it.
  const marks = marksAt(inlines, to > from ? from : Math.max(0, from - 1)) as InlineMarks;
  const isInside = to > from || marksAt(inlines, from).script === marks.script;
  const own = { ...(marks.bold ? { bold: true as const } : {}), ...(marks.script && isInside ? { script: marks.script } : {}) };
  const typed = headingInlines(insert).map(item => (isInlineRun(item) ? { ...item, ...own } : item));
  return normalizeHeading([...prefix, ...typed, ...suffix]);
}

function applyMarksToInlines(
  inlines: readonly Inline[],
  from: number,
  to: number,
  add: InlineMarks | undefined,
  remove: readonly InlineMarkKey[] | undefined,
  inHeading: boolean,
): Inline[] {
  const [prefix, rest] = splitInlinesAt(inlines, Math.max(0, from));
  const [middle, suffix] = splitInlinesAt(rest, Math.max(0, to - from));
  const updatedMiddle = middle.map(item => {
    if (!isInlineRun(item)) return item;
    const next: Record<string, unknown> = { ...item };
    if (remove) {
      for (const k of remove) delete next[k];
    }
    if (add) {
      for (const [k, v] of Object.entries(add)) {
        if (v !== undefined && !(inHeading && (k === 'bold' || k === 'script'))) next[k] = v;
      }
    }
    return next as unknown as InlineRun;
  });
  const all = [...prefix, ...updatedMiddle, ...suffix];
  return inHeading ? normalizeHeading(all) : normalizeInlines(all);
}

/** Plain-text projection of inlines; offsets equal inline offsets (a break is `\n`, math and atoms one U+FFFC). */
export function inlinePlainProjection(inlines: readonly Inline[]): string {
  let out = '';
  for (const item of inlines) {
    const kind = inlineKind(item);
    if (kind === 'text') out += (item as InlineRun).text;
    else if (kind === 'break') out += '\n';
    else out += '￼';
  }
  return out;
}

function findAll(haystack: string, needle: string): number[] {
  const out: number[] = [];
  if (!needle) return out;
  let pos = 0;
  while ((pos = haystack.indexOf(needle, pos)) >= 0) {
    out.push(pos);
    pos += needle.length;
  }
  return out;
}

/** Marks of the text run holding the character at `offset` (none when it is not inside a run). */
function marksAt(inlines: readonly Inline[], offset: number): Record<string, unknown> {
  let cursor = 0;
  for (const item of inlines) {
    if (inlineKind(item) === 'text') {
      const run = item as InlineRun;
      const end = cursor + run.text.length;
      if (offset >= cursor && offset < end) {
        const { text: _text, ...marks } = run as unknown as Record<string, unknown>;
        return marks;
      }
      cursor = end;
    } else {
      if (offset === cursor) return {};
      cursor += 1;
    }
  }
  return {};
}

function isPlainRuns(runs: readonly Inline[]): boolean {
  return runs.every(r => inlineKind(r) === 'text' && Object.keys(r).every(k => k === 'text'));
}

type ConvertResult = { readonly block: JinshuBlock } | { readonly lost: string };

/** The block's single inline content, or what converting it to text would lose. */
function singleInlineContent(blk: JinshuBlock): { runs: readonly Inline[] } | { lost: string } {
  switch (blk.type) {
    case 'paragraph':
    case 'heading':
      return { runs: blk.runs };
    case 'code':
      if (blk.filename || blk.highlightLines?.length) return { lost: 'the file name or highlighted lines' };
      if (blk.code.includes('\n')) return { lost: 'the code\'s line breaks' };
      return { runs: blk.code ? [{ text: blk.code }] : [] };
    case 'list': {
      if (blk.items.length !== 1) return { lost: `${blk.items.length - 1} other list item(s)` };
      const item = blk.items[0];
      if (item.blocks && item.blocks.length > 0) return { lost: 'the list item\'s nested blocks' };
      return { runs: item.runs };
    }
    case 'quote':
    case 'callout': {
      if (blk.type === 'callout' && blk.title && blk.title.length > 0) return { lost: 'the callout title' };
      if (blk.blocks.length !== 1 || blk.blocks[0].type !== 'paragraph') return { lost: `the ${blk.type}'s child blocks other than one paragraph` };
      return { runs: blk.blocks[0].runs };
    }
    default:
      return { lost: `the ${blk.type} block's content` };
  }
}

const losesTick = (items: readonly ListItem[], style?: string) => style !== 'task' && items.some(item => item.checked);
const tickLoss = 'the task\'s checked state. Use a task list or uncheck the item first';

/** Type conversion, allowed only when nothing would be lost. Keeps the block id. */
function convertBlock(blk: JinshuBlock, op: Extract<JinshuTextOp, { op: 'set-type' }>, childId: string): ConvertResult {
  const id = blk.id;
  if (blk.type === 'list' && losesTick(blk.items, op.type === 'list' ? op.style ?? blk.style : undefined)) return { lost: tickLoss };
  // Same-family conversions keep the structure.
  if (op.type === 'list' && blk.type === 'list') {
    const style = op.style ?? blk.style;
    return { block: { ...blk, style } };
  }
  if ((op.type === 'quote' || op.type === 'callout') && (blk.type === 'quote' || blk.type === 'callout')) {
    if (op.type === 'quote' && blk.type === 'callout' && blk.title && blk.title.length > 0) return { lost: 'the callout title' };
    return {
      block: op.type === 'quote'
        ? { id, type: 'quote', blocks: blk.blocks }
        : { ...(blk.type === 'callout' ? blk : {}), id, type: 'callout', tone: (op.type === 'callout' ? op.tone : undefined) ?? (blk.type === 'callout' ? blk.tone : 'info'), blocks: blk.blocks },
    };
  }
  if (op.type === 'code' && blk.type === 'code') return { block: { ...blk, language: op.language ?? blk.language } };

  const content = singleInlineContent(blk);
  if ('lost' in content) return content;
  const runs = content.runs;
  switch (op.type) {
    case 'paragraph':
      return { block: { id, type: 'paragraph', runs } };
    case 'heading': {
      if (blk.type !== 'heading' && JSON.stringify(headingInlines(runs)) !== JSON.stringify(normalizeInlines(runs))) {
        return { lost: 'line breaks, bold or sub/superscript marks (headings drop them)' };
      }
      return { block: { id, type: 'heading', level: op.level ?? (blk.type === 'heading' ? blk.level : 2), runs } };
    }
    case 'quote':
      return { block: { id, type: 'quote', blocks: [{ id: childId, type: 'paragraph', runs }] } };
    case 'callout':
      return { block: { id, type: 'callout', tone: op.tone ?? 'info', blocks: [{ id: childId, type: 'paragraph', runs }] } };
    case 'list':
      return { block: { id, type: 'list', style: op.style ?? 'bullet', items: [{ id: childId, runs }] } };
    case 'code': {
      if (!runs.every(r => inlineKind(r) === 'break' || isPlainRuns([r]))) {
        return { lost: 'inline formatting, links, math or atoms (code is plain text)' };
      }
      return { block: { id, type: 'code', language: op.language ?? 'text', code: inlinePlainProjection(runs) } };
    }
    default:
      return { lost: `conversion to "${String((op as { type: unknown }).type)}" is not supported` };
  }
}

function rejected(doc: JinshuDocument, problems: Problem[]): ApplyOpsResult {
  return { status: 'refused', doc, problems };
}

/**
 * Applies edits, all of them or none, and says which in `status`. The new document shares every block that did
 * not change. Never throws.
 */
export function applyOps(
  doc: JinshuDocument,
  ops: readonly AnyJinshuOp[],
  options?: CheckOptions,
): ApplyOpsResult {
  const result = overSound(doc, sound => runOps(sound, ops, options, true));
  return result.status === 'applied' && sameContent(doc, result.doc) ? { ...result, status: 'unchanged' } : result;
}

/** {@link applyOps} for an edit the editor makes: a new block whose random id is used already gets another one, as the source gives it. */
export function applyOwn(doc: JinshuDocument, ops: readonly AnyJinshuOp[], options: CheckOptions): ApplyOpsResult {
  return overSound(doc, sound => applyWritten(sound, ops, { ...options, keepsUnreadable: true }));
}

function overSound(doc: JinshuDocument, run: (sound: JinshuDocument) => ApplyOpsResult): ApplyOpsResult {
  const sound = soundDocument(doc);
  const result = run(sound);
  if (result.doc === sound) return { ...result, doc };
  keepSound(sound, result.doc);
  return result;
}

/** What {@link applyWritten} answers: `renamed` are the ids it could not use. */
export type WrittenResult = ApplyOpsResult & { readonly renamed: readonly NewId[] };

/**
 * {@link applyOps} for ops a program or a model wrote: a new block whose id is malformed or taken, there or by
 * `isTaken`, gets another, with a warning; a later op of the batch that names it by that id fails.
 */
export function applyWritten(
  doc: JinshuDocument,
  ops: readonly AnyJinshuOp[],
  options: (CheckOptions & { readonly isReplay?: boolean; readonly isAgent?: boolean; readonly keepsUnreadable?: boolean }) | undefined,
  isTaken: (id: string) => boolean = () => false,
): WrittenResult {
  const run = (names: NewNames) => ({ ...runOps(doc, ops, options, !options?.isReplay, names), renamed: names.renamed });
  const names = new NewNames(isTaken);
  const result = run(names);
  return names.isLinkedAcross ? run(new NewNames(isTaken, names)) : result;
}

/**
 * {@link applyOps} for batches that were checked before, one after another: what each op needs is still found
 * or refused, but the whole document is left for one {@link checkReplayed} at the end.
 */
export function replayOps(doc: JinshuDocument, ops: readonly AnyJinshuOp[], options?: CheckOptions): ApplyOpsResult {
  return runOps(doc, ops, options, false);
}

/** The problems of a replay's result; errors in blocks it left as they were in `before` are warnings, as after any batch. */
export function checkReplayed(before: JinshuDocument, after: JinshuDocument, options?: CheckOptions): Problem[] {
  untouchedTops.set(after, sharedTops(before.blocks, after.blocks));
  return checkAfter(after, { ...options, keepsUnreadable: true }, before);
}

/** Every id an op names something by. */
function namedBy(op: AnyJinshuOp): readonly string[] {
  const { id, into, before, after, rowId, at, to, target, op: name } = op as unknown as Record<string, unknown>;
  const places = [at, to].flatMap(place => (isRecord(place) ? Object.values(place) : []));
  return [id, into, before, after, name === 'table-row' ? rowId : undefined, isRecord(target) ? target.blockId : undefined, ...places].filter((value): value is string => typeof value === 'string');
}

function runOps(
  doc: JinshuDocument,
  ops: readonly AnyJinshuOp[],
  options: (CheckOptions & { readonly isAgent?: boolean }) | undefined,
  isChecked: boolean,
  names?: NewNames,
): ApplyOpsResult {
  const registry = options?.registry ?? emptyRegistry;
  const problems: Problem[] = [];
  let opIndex = -1;
  try {
    if (!Array.isArray(ops)) {
      return rejected(doc, [{ code: 'INVALID', severity: 'error', message: 'ops must be an array.' }]);
    }
    const work = new Working(doc);
    const working = work.doc;
    const resolved: AnyJinshuOp[] = [];
    for (opIndex = 0; opIndex < ops.length; opIndex++) {
      const op = ops[opIndex];
      if (!isRecord(op) || typeof op.op !== 'string') {
        problems.push({ code: 'INVALID', severity: 'error', opIndex, message: 'Each op must be an object with an "op" name.' });
        return rejected(doc, problems);
      }
      const noteWord = noteWordOf(op);
      if (noteWord !== undefined && !isNoteWord(noteWord)) {
        problems.push({ code: 'INVALID', severity: 'error', opIndex, message: `noteWord must name one of Jinshu's note words (@jinshu.note.*); got ${JSON.stringify(noteWord)}.` });
        return rejected(doc, problems);
      }
      const strange = unknownField(op as unknown as AnyJinshuOp, opIndex);
      if (strange) return rejected(doc, [...problems, strange]);
      const named = names && names.renamed.length > 0 ? namedBy(op as unknown as AnyJinshuOp).find(id => names.renamed.some(({ from }) => from === id)) : undefined;
      if (named !== undefined) return rejected(doc, [...problems, renamedTarget(named, opIndex)]);
      work.ownFor(op as unknown as AnyJinshuOp);
      const failure = applyOne(work, (names?.op(opIndex, op) ?? op) as unknown as AnyJinshuOp, opIndex, registry, options, problems, resolved, names);
      if (failure) return rejected(doc, problems);
    }
    if (names) problems.push(...renamedProblem(names.renamed));

    const normalized = normalizeNext(working, doc, options, options?.isAgent ? block => {
      if (losesTick(block.items, block.style)) problems.push({ code: 'INVALID', severity: 'error', id: block.id, message: `List "${block.id}" would lose ${tickLoss}.` });
    } : undefined);
    if (problems.some(p => p.severity === 'error')) return rejected(doc, problems);
    if (!isChecked) return { status: 'applied', doc: normalized, problems, ops: resolved };
    // Normalizing keeps the blocks' order and count, so the shared indexes still name the same blocks.
    if (normalized.blocks.length === working.blocks.length) untouchedTops.set(normalized, sharedTops(doc.blocks, working.blocks));
    problems.push(...checkAfter(normalized, options, doc));
    if (problems.some(p => p.severity === 'error')) return rejected(doc, problems);
    return { status: 'applied', doc: normalized, problems, ops: resolved };
  } catch {
    problems.push({
      code: 'INVALID',
      severity: 'error',
      ...(opIndex >= 0 ? { opIndex } : {}),
      message: `The ${opIndex >= 0 ? `"${String(ops[opIndex]?.op)}" op` : 'batch'} could not be read: a field is missing or is not of its type. exportAiSchema().operationsSchema has each op's fields.`,
    });
    return rejected(doc, problems);
  }
}

const noteKeys = new Set(Object.keys(words.languages.en).filter(key => key.startsWith('@jinshu.note.')));

/** A `noteWord` names a note word this package words; a writer with any other text sends `note`. */
function isNoteWord(value: unknown): boolean {
  return isRecord(value) && typeof value.key === 'string' && noteKeys.has(value.key) && (value.args === undefined || isRecord(value.args));
}

export const OP_FIELDS: Readonly<Record<AnyJinshuOp['op'], readonly string[]>> = {
  insert: ['at', 'markup', 'blocks'],
  replace: ['id', 'markup', 'blocks'],
  edit: ['id', 'field', 'lineRange', 'find', 'replace', 'all'],
  update: ['id', 'attributes'],
  'table-row': ['id', 'action', 'rowId', 'before', 'after', 'cells'],
  'table-column': ['id', 'action', 'index', 'toIndex', 'header', 'align', 'width'],
  delete: ['id'],
  move: ['id', 'to'],
  'set-meta': ['title', 'lang', 'meta'],
  rewrite: ['markup', 'blocks'],
  text: ['target', 'from', 'to', 'insert'],
  mark: ['target', 'from', 'to', 'add', 'remove'],
  split: ['id', 'at', 'newId'],
  merge: ['id', 'into'],
  'set-type': ['id', 'type', 'level', 'style', 'tone', 'language', 'childId'],
};
const OP_NAMES = Object.keys(OP_FIELDS);

/** A field that `op` does not have, which would do nothing and say nothing. */
export function unknownField(op: AnyJinshuOp, opIndex: number): Problem | undefined {
  const fields = Object.prototype.hasOwnProperty.call(OP_FIELDS, op.op) ? OP_FIELDS[op.op] : undefined;
  const strange = fields && Object.entries(op).find(([name, value]) => value !== undefined && name !== 'op' && name !== 'noteWord' && !fields.includes(name));
  return strange && { code: 'UNKNOWN_FIELD', severity: 'error', opIndex, message: `"${op.op}" has no field "${strange[0]}"; its fields are ${fields!.join(', ')}.` };
}

const STRUCTURAL_HINT = 'use replace (or text ops) to change content and structure';

const customUpdateHint = new Map([
  ['attributes', 'Put the keys to change directly in update.attributes, for example { op: "update", id, attributes: { closed: true } }.'],
  ['fallback', 'Update the attributes instead. The fallback is written for you.'],
  ['version', 'Set version and upgrade in defineBlock, then update the attributes.'],
  ['runs', 'Use replace to change the runs of a custom block.'],
  ['blocks', 'Use replace to change the child blocks of a custom block.'],
]);

/** Checks an `update` op's attributes against the target's field table before anything is applied. */
function checkUpdateAttributes(
  attributes: Readonly<Record<string, unknown>>,
  fields: readonly FieldSpec[],
  label: string,
  opIndex: number,
  id: string,
  options: CheckOptions | undefined,
): Problem[] {
  const out: Problem[] = [];
  for (const [key, value] of Object.entries(attributes)) {
    if (value === undefined) continue;
    const spec = fields.find(f => f.name === key);
    if (!spec) {
      const allowed = updatableFields(fields).map(f => f.name);
      out.push({
        code: 'UNKNOWN_FIELD',
        severity: 'error',
        opIndex,
        id,
        message: `${label} has no field "${key}"${allowed.length > 0 ? `; updatable fields: ${allowed.join(', ')}` : ''}.`,
      });
      continue;
    }
    if (spec.structural) {
      out.push({ code: 'UNKNOWN_FIELD', severity: 'error', opIndex, id, message: `"${key}" cannot be set through update; ${STRUCTURAL_HINT}.` });
      continue;
    }
    if (value === null) {
      if (spec.required) out.push({ code: 'INVALID', severity: 'error', opIndex, id, message: `Required field "${key}" of ${label} cannot be removed.` });
      continue;
    }
    const err = checkFieldValue(value, spec, options);
    if (err) out.push({ code: 'INVALID', severity: 'error', opIndex, id, message: `${label}: ${err}.` });
  }
  return out;
}

function mergeAttributes(base: Record<string, unknown>, attributes: Readonly<Record<string, unknown>>): Record<string, unknown> {
  const next = { ...base };
  for (const [k, v] of Object.entries(attributes)) {
    if (v === undefined) continue;
    if (v === null) delete next[k];
    else next[k] = v;
  }
  return next;
}

function resolveRowIndex(rows: readonly TableRow[], rowId: unknown): number {
  return typeof rowId === 'string' ? rows.findIndex(r => r.id === rowId) : -1;
}

/** Applies one op to the working copy in place. Returns true when it failed (problems already pushed). */
function applyOne(
  work: Working,
  op: AnyJinshuOp,
  opIndex: number,
  registry: JinshuRegistry,
  options: CheckOptions | undefined,
  problems: Problem[],
  resolved: AnyJinshuOp[],
  names: NewNames | undefined,
): boolean {
  let done: AnyJinshuOp = op;
  const failed = applyOneInner(work, op, opIndex, registry, options, problems, next => (done = next), names);
  if (!failed) resolved.push(done);
  return failed;
}

/** Gives each inline atom of new blocks an id of its own; those of the block they replace keep theirs. */
function ensureUniqueNewAtomIds(blocks: JinshuBlock[], work: Working, replaced?: JinshuBlock): void {
  let kept: ReadonlySet<string> | undefined;
  const isKept = (id: string) => {
    if (!replaced) return false;
    if (!kept) {
      const held = readHoldings(replaced);
      kept = new Set([...held.ids, ...held.rows, ...held.atoms.map(atom => atom.id)]);
    }
    return kept.has(id);
  };
  const taken = new Set<string>();
  const isTaken = (id: string) => taken.has(id) || (!isKept(id) && work.isTaken(id));
  const reserveBlocks = (list: readonly JinshuBlock[]) => {
    for (const b of list) {
      if (typeof b.id === 'string') taken.add(b.id);
      if (b.type === 'list') {
        for (const item of b.items) {
          if (typeof item.id === 'string') taken.add(item.id);
          if (item.blocks) reserveBlocks(item.blocks);
        }
      } else if (b.type === 'table') {
        for (const row of b.rows) if (typeof row.id === 'string') taken.add(row.id);
      } else if (b.type === 'columns') {
        for (const col of b.columns) {
          if (typeof col.id === 'string') taken.add(col.id);
          reserveBlocks(col.blocks);
        }
      } else if (b.type === 'audio' && b.transcript) {
        reserveBlocks(b.transcript);
      } else if ('blocks' in b && Array.isArray(b.blocks)) {
        reserveBlocks(b.blocks as readonly JinshuBlock[]);
      }
    }
  };
  reserveBlocks(blocks);
  const rewriteInlines = (inlines: Inline[] | undefined) => {
    if (!Array.isArray(inlines)) return;
    for (let i = 0; i < inlines.length; i++) {
      const item = inlines[i];
      if (inlineKind(item) !== 'atom') continue;
      const atom = item as InlineAtom;
      if (typeof atom.id !== 'string' || !atom.id || isTaken(atom.id)) {
        let fresh = newBlockId('at');
        while (isTaken(fresh)) fresh = newBlockId('at');
        inlines[i] = { ...atom, id: fresh };
        taken.add(fresh);
      } else {
        taken.add(atom.id);
      }
    }
  };
  const walk = (list: JinshuBlock[]) => {
    for (const b of list) {
      if ('runs' in b && Array.isArray(b.runs)) rewriteInlines(b.runs as Inline[]);
      if (b.type === 'callout') {
        rewriteInlines(b.title as Inline[] | undefined);
        walk(b.blocks as JinshuBlock[]);
      } else if (b.type === 'quote') {
        walk(b.blocks as JinshuBlock[]);
      } else if (b.type === 'details') {
        rewriteInlines(b.summary as Inline[]);
        walk(b.blocks as JinshuBlock[]);
      } else if (b.type === 'list') {
        for (const item of b.items) {
          rewriteInlines(item.runs as Inline[]);
          if (item.blocks) walk(item.blocks as JinshuBlock[]);
        }
      } else if (b.type === 'table') {
        for (const row of b.rows) for (const cell of row.cells) rewriteInlines(cell.runs as Inline[]);
      } else if (b.type === 'columns') {
        for (const col of b.columns) walk(col.blocks as JinshuBlock[]);
      } else if (b.type === 'image' || b.type === 'video') {
        rewriteInlines(b.caption as Inline[] | undefined);
      } else if (b.type === 'audio' && b.transcript) {
        walk(b.transcript as JinshuBlock[]);
      } else if ('blocks' in b && Array.isArray(b.blocks)) {
        walk(b.blocks as JinshuBlock[]);
      }
    }
  };
  walk(blocks);
}


/** New blocks as an op carries them once their ids are minted; a copy, as later ops edit `working` in place. */
function withBlocks<T extends { readonly markup?: string; readonly blocks?: readonly BlockInput[] }>(op: T, blocks: readonly JinshuBlock[]): T {
  const { markup: _markup, ...rest } = op;
  return { ...rest, blocks: cloneDoc({ blocks } as unknown as JinshuDocument).blocks } as unknown as T;
}

function applyOneInner(
  work: Working,
  op: AnyJinshuOp,
  opIndex: number,
  registry: JinshuRegistry,
  options: CheckOptions | undefined,
  problems: Problem[],
  resolve: (op: AnyJinshuOp) => void,
  names: NewNames | undefined,
): boolean {
  const fail = (p: Omit<Problem, 'opIndex' | 'severity'> & { severity?: Problem['severity'] }) => {
    problems.push({ severity: 'error', opIndex, ...p });
    return true;
  };
  const outside = (id: string, field: string, offset: number, length: number) =>
    fail({ code: 'INVALID', id, message: `Offset ${offset} outside ${id}.${field} (valid range 0..${length}).` });
  const working = work.doc;
  const blocks = working.blocks as JinshuBlock[];
  let hasHeldLinks = false;
  const holdLink = names && (() => void (hasHeldLinks = true));
  /** `made` with ids it can have; those `kept` says are its own already, and `given` those it was not written with. */
  const named = (made: JinshuBlock[], kept?: (id: string) => boolean, given: readonly NewId[] = []): JinshuBlock[] => {
    if (!names) return made;
    const own = names.blocks(opIndex, made, id => !kept?.(id) && (work.isTaken(id) || names.isTaken(id)), given);
    if (!hasHeldLinks) return own as JinshuBlock[];
    const without = withoutHeldLinks(own);
    problems.push(...without.problems.map(p => ({ ...p, opIndex })));
    return without.blocks as JinshuBlock[];
  };

  switch (op.op) {
    case 'insert': {
      const res = resolveNewBlocks(op, registry, opIndex, work.atoms, options, holdLink);
      problems.push(...res.problems);
      if (res.problems.some(p => p.severity === 'error')) return true;
      const made = named(res.blocks);
      ensureUniqueNewAtomIds(made, work);
      work.add(made);
      const err = insertAtPosition(work, op.at, made, opIndex);
      if (err) {
        problems.push(err);
        return true;
      }
      resolve(withBlocks(op, made));
      return false;
    }

    case 'replace': {
      const loc = work.block(op.id);
      if (!loc) return fail({ code: 'NOT_FOUND', id: op.id, message: `Block "${op.id}" not found.` });
      const res = resolveNewBlocks(op, registry, opIndex, work.atoms, options, holdLink);
      problems.push(...res.problems);
      if (res.problems.some(p => p.severity === 'error')) return true;
      // First replacement block inherits the original `id`; remaining blocks keep new ids.
      const held = names && readHoldings(loc.list[loc.index]);
      const own = held && new Set([...held.ids, ...held.rows]);
      const replaced = named(res.blocks.map((b, idx) => (idx === 0 ? { ...b, id: op.id } : b)), own && (id => own.has(id)), [{ from: res.blocks[0].id, to: op.id }]);
      ensureUniqueNewAtomIds(replaced, work, loc.list[loc.index]);
      work.add(replaced, loc.list[loc.index]);
      loc.list.splice(loc.index, 1, ...replaced);
      resolve(withBlocks(op, replaced));
      return false;
    }

    case 'edit': {
      if (typeof op.find !== 'string' || op.find.length === 0) {
        return fail({ code: 'INVALID', id: op.id, message: 'edit needs a non-empty "find" string.' });
      }
      const given = op.replace;
      if (typeof given !== 'string' && !Array.isArray(given)) return fail({ code: 'INVALID', id: op.id, message: 'edit needs a "replace": inline markup, or runs such as [{ "text": "Words" }].' });
      const loc = work.block(op.id);
      const block = loc ? loc.list[loc.index] : undefined;

      // Code block plain-text edit (supports optional 1-based inclusive lineRange)
      const isCodeEdit = block?.type === 'code' && (op.field === undefined || op.field === 'code');
      if (op.lineRange && !isCodeEdit) {
        return fail({ code: 'INVALID', id: op.id, message: 'lineRange is only valid for field: "code" on a code block.' });
      }

      if (isCodeEdit && block && loc) {
        const codeBlk = block as CodeBlock;
        const current = toBlockMarkup(codeBlk, registry, '', { includeLineNumbers: true });
        const lines = codeBlk.code.split('\n');
        let targetText = codeBlk.code;
        let startLine = 1;
        let endLine = lines.length;
        if (op.lineRange) {
          [startLine, endLine] = op.lineRange;
          if (!Number.isInteger(startLine) || !Number.isInteger(endLine) || startLine < 1 || endLine < startLine || endLine > lines.length) {
            return fail({ code: 'INVALID', id: op.id, message: `lineRange [${startLine}, ${endLine}] out of bounds (code has ${lines.length} lines).`, current });
          }
          targetText = lines.slice(startLine - 1, endLine).join('\n');
        }
        const hits = findAll(targetText, op.find).length;
        if (hits === 0) return fail({ code: 'NO_MATCH', id: op.id, message: `Quote not found in code block "${op.id}".`, current });
        if (hits > 1 && !op.all) {
          return fail({ code: 'AMBIGUOUS_MATCH', id: op.id, message: `Quote matched ${hits} times in code block "${op.id}". Pass a longer quote, lineRange, or all: true.`, current });
        }
        const code = typeof given === 'string' ? given : plainText(given);
        const updatedSegment = op.all ? targetText.split(op.find).join(code) : targetText.replace(op.find, () => code);
        const nextCode = op.lineRange
          ? [...lines.slice(0, startLine - 1), updatedSegment, ...lines.slice(endLine)].join('\n')
          : updatedSegment;
        loc.list[loc.index] = { ...codeBlk, code: nextCode };
        return false;
      }

      // Inline field: match plain text, splice parsed inline markup back at run offsets.
      const fieldRef = getInlineField(work, op.id, op.field);
      if (!fieldRef) return fail({ code: 'NOT_FOUND', id: op.id, message: `Editable field not found on "${op.id}".` });
      const current = block ? toBlockMarkup(block, registry) : inlinesToMarkup(fieldRef.inlines);
      const projection = inlinePlainProjection(fieldRef.inlines);
      const matches = findAll(projection, op.find);
      if (matches.length === 0) {
        return fail({ code: 'NO_MATCH', id: op.id, message: `Text "${op.find.slice(0, 40)}" not found in "${op.id}" (find matches the plain text, not markup).`, current });
      }
      if (matches.length > 1 && !op.all) {
        return fail({ code: 'AMBIGUOUS_MATCH', id: op.id, message: `Text matched ${matches.length} times in "${op.id}". Provide more context or set all: true.`, current });
      }
      const parsed = typeof given !== 'string' ? { runs: normalizeInlines(given), problems: [] } : parseInlineHolding(given, { existingAtoms: work.atoms, inHeading: fieldRef.inHeading, registry, check: options }, holdLink);
      const parseErrors = parsed.problems.filter(p => p.severity === 'error');
      if (parseErrors.length > 0) {
        problems.push(...parseErrors.map(p => ({ ...p, opIndex, id: op.id, current })));
        return true;
      }
      const { list: runs, problems: dropped } = inlinesWithoutHeldLinks(names?.inlines(opIndex, parsed.runs) ?? parsed.runs);
      problems.push(...[...parsed.problems, ...dropped].map(p => ({ ...p, opIndex, id: op.id })));
      const plain = isPlainRuns(runs);
      let next: readonly Inline[] = fieldRef.inlines;
      for (let m = matches.length - 1; m >= 0; m--) {
        const start = matches[m];
        const marks = plain ? marksAt(next, start) : {};
        const insert = plain ? runs.map(r => ({ ...marks, text: (r as InlineRun).text }) as InlineRun) : runs;
        next = spliceInlines(next, start, start + op.find.length, insert, fieldRef.inHeading);
      }
      fieldRef.set(next);
      if (runs.some((run, i) => (run as InlineRun).link !== (parsed.runs[i] as InlineRun).link)) resolve({ ...op, replace: runs });
      return false;
    }

    case 'update': {
      if (!isRecord(op.attributes)) return fail({ code: 'INVALID', id: op.id, message: 'update needs an "attributes" object.' });
      const loc = work.block(op.id);
      if (!loc) {
        const liLoc = work.item(op.id);
        if (!liLoc) return fail({ code: 'NOT_FOUND', id: op.id, message: `Block or list item "${op.id}" not found.` });
        const errs = checkUpdateAttributes(op.attributes, LIST_ITEM_FIELDS, 'list item', opIndex, op.id, options);
        if (errs.length > 0) {
          problems.push(...errs);
          return true;
        }
        liLoc.items[liLoc.index] = mergeAttributes(liLoc.items[liLoc.index] as unknown as Record<string, unknown>, op.attributes) as unknown as ListItem;
        return false;
      }
      const blk = loc.list[loc.index];
      if (typeof blk.type === 'string' && blk.type.startsWith('x-')) {
        const spec = registry.blocks.get(blk.type);
        const { own: ext, why } = upgraded(blk as CustomBlock, registry);
        if (spec && ext.version > spec.version) return fail({ code: 'VERSION', id: op.id, message: `${ext.type} version ${ext.version} is newer than this app reads (${spec.version}): it can be moved or deleted, not changed.` });
        if (why !== undefined) return fail({ code: 'INVALID', id: op.id, message: `${ext.type} of version ${ext.version} could not be made into one of version ${spec!.version}: ${why}. Replace it to change it.` });
        const known = spec?.attributesSchema.properties;
        for (const key of Object.keys(op.attributes)) {
          if (known && Object.prototype.hasOwnProperty.call(known, key)) continue;
          const fix = customUpdateHint.get(key);
          if (fix) return fail({ code: 'UNKNOWN_FIELD', id: op.id, message: `${ext.type} has no attribute "${key}". ${fix}` });
          if (known && spec?.attributesSchema.additionalProperties === false) {
            const names = Object.keys(known);
            const hint = names.length ? `Use one of ${names.join(', ')}.` : 'Declare the key in attributesSchema.properties.';
            return fail({ code: 'UNKNOWN_FIELD', id: op.id, message: `${ext.type} has no attribute "${key}". ${hint}` });
          }
        }
        const nextAttributes = mergeAttributes(isRecord(ext.attributes) ? ext.attributes : {}, op.attributes);
        if (spec) {
          const errs = validateJsonSchema(nextAttributes, spec.attributesSchema);
          if (errs.length > 0) return fail({ code: 'INVALID', id: op.id, message: `${ext.type}: ${errs.join('; ')}` });
        }
        if (ext !== blk && isSame(ext.attributes, nextAttributes)) return false;
        loc.list[loc.index] = { ...ext, attributes: nextAttributes };
        return false;
      }
      const fields = blockFields(blk.type);
      if (!fields) return fail({ code: 'INVALID', id: op.id, message: `Block "${op.id}" has unknown type "${String(blk.type)}".` });
      const errs = checkUpdateAttributes(op.attributes, fields, `"${blk.type}" block`, opIndex, op.id, options);
      if (errs.length > 0) {
        problems.push(...errs);
        return true;
      }
      loc.list[loc.index] = mergeAttributes(blk as unknown as Record<string, unknown>, op.attributes) as unknown as JinshuBlock;
      return false;
    }

    case 'table-row': {
      const loc = work.block(op.id);
      if (!loc || loc.list[loc.index].type !== 'table') return fail({ code: 'NOT_FOUND', id: op.id, message: `Table block "${op.id}" not found.` });
      const tbl = loc.list[loc.index] as TableBlock;
      const cols = tableColumnCount(tbl);
      const rows = [...tbl.rows];
      const { before, after } = op as { readonly before?: string; readonly after?: string };
      if (before !== undefined && after !== undefined) return fail({ code: 'INVALID', id: op.id, message: 'table-row takes `before` or `after`, not both.' });
      if (op.action !== 'insert' && op.rowId === undefined) return fail({ code: 'INVALID', id: op.id, message: `table-row ${op.action} needs the rowId of a row.` });
      const anchorId = before ?? after;
      const anchorIndex = () => {
        const i = resolveRowIndex(rows, anchorId);
        return i < 0 ? -1 : before !== undefined ? i : i + 1;
      };
      if (op.action === 'insert') {
        if (anchorId !== undefined && resolveRowIndex(rows, anchorId) < 0) {
          return fail({ code: 'NOT_FOUND', id: op.id, message: `Row "${String(anchorId)}" not found in table "${op.id}".` });
        }
        if (op.cells !== undefined && (!Array.isArray(op.cells) || op.cells.some(c => !isRecord(c) || !Array.isArray(c.runs)))) {
          return fail({ code: 'INVALID', id: op.id, message: 'table-row cells must be an array of { runs } cells.' });
        }
        const canHave = op.rowId === undefined || !names || (isId(op.rowId) && !work.isTaken(op.rowId) && !names.isTaken(op.rowId));
        const rowId = canHave && op.rowId !== undefined ? op.rowId : canHave ? newBlockId('r') : names.mint('r');
        if (!canHave) names.renamed.push({ from: String(op.rowId), to: rowId });
        if (op.rowId !== undefined) names?.wrote(opIndex, String(op.rowId), rowId);
        const newRow: TableRow = {
          id: rowId,
          cells: Array.from({ length: cols }, (_, c) => op.cells?.[c] ?? { runs: [] }),
        };
        rows.splice(anchorId === undefined ? rows.length : anchorIndex(), 0, newRow);
        resolve({ ...op, rowId: newRow.id });
      } else if (op.action === 'delete' || op.action === 'move') {
        const from = resolveRowIndex(rows, op.rowId);
        if (from < 0) return fail({ code: 'NOT_FOUND', id: op.id, message: `Row "${String(op.rowId)}" not found in table "${op.id}".` });
        if (op.action === 'delete') {
          if (rows.length <= 1) return fail({ code: 'INVALID', id: op.id, message: 'Cannot delete the last row of a table; delete the table instead.' });
          rows.splice(from, 1);
        } else {
          if (anchorId === undefined || anchorId === op.rowId) {
            return fail({ code: 'INVALID', id: op.id, message: 'table-row move needs before or after naming another row.' });
          }
          const [moved] = rows.splice(from, 1);
          const to = anchorIndex();
          if (to < 0) return fail({ code: 'NOT_FOUND', id: op.id, message: `Row "${String(anchorId)}" not found in table "${op.id}".` });
          rows.splice(to, 0, moved);
        }
      } else {
        return fail({ code: 'INVALID', message: `Unknown table-row action "${String((op as { action?: unknown }).action)}".` });
      }
      loc.list[loc.index] = { ...tbl, rows };
      return false;
    }

    case 'table-column': {
      const loc = work.block(op.id);
      if (!loc || loc.list[loc.index].type !== 'table') return fail({ code: 'NOT_FOUND', id: op.id, message: `Table block "${op.id}" not found.` });
      const tbl = loc.list[loc.index] as TableBlock;
      const cols = tableColumnCount(tbl);
      const rows = tbl.rows.map(r => ({ ...r, cells: [...r.cells] }));
      let align: TableAlign[] | undefined = tbl.align ? [...tbl.align] : undefined;
      let widths: number[] | undefined = tbl.widths ? [...tbl.widths] : undefined;
      const index = op.index;
      if (!Number.isInteger(index)) return fail({ code: 'INVALID', id: op.id, message: 'table-column needs an integer index.' });
      const move = <T>(arr: T[], from: number, to: number) => {
        const [x] = arr.splice(from, 1);
        arr.splice(to, 0, x);
      };

      if (op.action === 'insert') {
        if (index < 0 || index > cols) return fail({ code: 'INVALID', id: op.id, message: `Column index ${index} out of bounds.` });
        rows.forEach((row, r) => row.cells.splice(index, 0, { runs: r === 0 && tbl.headerRow ? op.header ?? [] : [] }));
        // A table without alignments or widths gets them when the new column names one; the rest keep the defaults.
        if (align || op.align !== undefined) {
          const next = align ?? Array.from({ length: cols }, () => 'start' as const);
          next.splice(index, 0, op.align ?? 'start');
          align = next;
        }
        if (widths || op.width !== undefined) {
          const next = widths ?? Array.from({ length: cols }, () => 1);
          next.splice(index, 0, op.width ?? 1);
          widths = next;
        }
      } else if (op.action === 'delete') {
        if (cols <= 1) return fail({ code: 'INVALID', id: op.id, message: 'Cannot delete the last column of a table.' });
        if (index < 0 || index >= cols) return fail({ code: 'INVALID', id: op.id, message: `Column index ${index} out of bounds.` });
        for (const row of rows) row.cells.splice(index, 1);
        if (align) align.splice(index, 1);
        if (widths) widths.splice(index, 1);
      } else if (op.action === 'move') {
        const to = op.toIndex;
        if (to === undefined || !Number.isInteger(to) || index < 0 || index >= cols || to < 0 || to >= cols) {
          return fail({ code: 'INVALID', id: op.id, message: `Invalid table-column move indices (${index} -> ${String(to)}).` });
        }
        for (const row of rows) move(row.cells, index, to);
        if (align) move(align, index, to);
        if (widths) move(widths, index, to);
      } else {
        return fail({ code: 'INVALID', message: `Unknown table-column action "${String((op as { action?: unknown }).action)}".` });
      }
      loc.list[loc.index] = { ...tbl, rows, ...(align ? { align } : {}), ...(widths ? { widths } : {}) };
      return false;
    }

    case 'delete': {
      const loc = work.block(op.id);
      if (loc) {
        const [taken] = loc.list.splice(loc.index, 1);
        work.gone.add(taken);
        if (working.blocks.length === 0) blocks.push(paragraph());
        return false;
      }
      const liLoc = work.item(op.id);
      if (liLoc) {
        if (liLoc.items.length <= 1) {
          return fail({ code: 'INVALID', id: op.id, message: 'Cannot delete the last item of a list; delete the list block itself instead.' });
        }
        liLoc.items.splice(liLoc.index, 1);
        return false;
      }
      return fail({ code: 'NOT_FOUND', id: op.id, message: `Id "${op.id}" not found.` });
    }

    case 'move': {
      const loc = work.block(op.id);
      if (!loc) return fail({ code: 'NOT_FOUND', id: op.id, message: `Block "${op.id}" not found.` });
      const [moved] = loc.list.splice(loc.index, 1);
      const err = insertAtPosition(work, op.to, [moved], opIndex);
      if (err) {
        problems.push(err);
        return true;
      }
      return false;
    }

    case 'set-meta': {
      const mut = working as { title?: unknown; lang?: unknown; meta?: Record<string, unknown> };
      for (const name of ['title', 'lang'] as const) {
        const value = op[name];
        if (value != null && typeof value !== 'string') return fail({ code: 'INVALID', message: `set-meta ${name} must be a string, or null to clear it.` });
        if (value === null) delete mut[name];
        else if (value !== undefined) mut[name] = value;
      }
      if (op.meta !== undefined && !isRecord(op.meta)) return fail({ code: 'INVALID', message: 'set-meta meta must be an object.' });
      if (op.meta !== undefined) {
        // Merged key by key; a `null` value removes the key.
        const meta: Record<string, unknown> = { ...(mut.meta ?? {}) };
        for (const [key, value] of Object.entries(op.meta)) {
          if (value === null) delete meta[key];
          else meta[key] = value;
        }
        mut.meta = meta;
      }
      return false;
    }

    case 'rewrite': {
      if (op.markup !== undefined && typeof op.markup !== 'string') return fail({ code: 'INVALID', message: 'markup must be a string.' });
      const parsed: { readonly blocks: readonly JinshuBlock[]; readonly problems: readonly Problem[] } & Pick<JinshuDocument, 'title' | 'lang' | 'id' | 'meta'> =
        op.markup !== undefined ? parseMarkupHolding(op.markup, { registry, existingAtoms: work.atoms, check: options }, holdLink) : resolveNewBlocks(op, registry, opIndex, work.atoms, options, holdLink);
      problems.push(...parsed.problems.map(p => ({ ...p, opIndex })));
      if (parsed.problems.some(p => p.severity === 'error')) return true;
      // Align blocks without explicit IDs by content fingerprint
      const oldById = new Map<string, JinshuBlock>();
      walkBlocks(working.blocks, b => oldById.set(b.id, b));
      const oldByFingerprint = new Map<string, string[]>();
      for (const oldBlk of working.blocks) {
        const fp = blockFingerprint(oldBlk);
        const list = oldByFingerprint.get(fp) ?? [];
        list.push(oldBlk.id);
        oldByFingerprint.set(fp, list);
      }
      const usedIds = new Set<string>();
      const aligned = parsed.blocks.map(b => {
        if (oldById.has(b.id) && !usedIds.has(b.id)) {
          usedIds.add(b.id);
          return b;
        }
        const candidates = oldByFingerprint.get(blockFingerprint(b));
        if (candidates && candidates.length > 0) {
          const reuse = candidates.shift()!;
          if (!usedIds.has(reuse)) {
            usedIds.add(reuse);
            return { ...b, id: reuse };
          }
        }
        usedIds.add(b.id);
        return b;
      });
      const mut = working as unknown as { title?: string; lang?: string; id?: string; meta?: Readonly<Record<string, unknown>>; blocks: JinshuBlock[] };
      if (parsed.title !== undefined) mut.title = parsed.title;
      if (parsed.lang !== undefined) mut.lang = parsed.lang;
      if (parsed.id !== undefined) mut.id = parsed.id;
      if (parsed.meta !== undefined) mut.meta = parsed.meta;
      // Everything there goes, so only what is written elsewhere can take an id from it.
      mut.blocks = aligned.length > 0 ? named(aligned, id => !names?.isTaken(id) || indexOf(work.source).blockOf(id) !== undefined, parsed.blocks.flatMap((b, i) => (b.id === aligned[i].id ? [] : [{ from: b.id, to: aligned[i].id }]))) : [paragraph()];
      // Markup again, with the ids it aligned to and minted; only the document fields it set.
      const written = { blocks: mut.blocks } as Record<string, unknown>;
      for (const key of ['title', 'lang', 'id', 'meta'] as const) if (parsed[key] !== undefined) written[key] = parsed[key];
      const { blocks: _blocks, ...rest } = op;
      resolve({ ...rest, markup: documentToMarkup(written as unknown as JinshuDocument, { registry }) });
      return false;
    }

    // ====================================================================
    // Editor fine-grained JinshuTextOp
    // ====================================================================
    case 'text': {
      if (!isRecord(op.target)) return fail({ code: 'INVALID', message: 'text op needs a target.' });
      if (!Number.isInteger(op.from) || !Number.isInteger(op.to) || op.from < 0 || op.to < op.from) {
        return fail({ code: 'INVALID', id: op.target.blockId, message: `Invalid text range [${op.from}, ${op.to}].` });
      }
      if (!Array.isArray(op.insert)) return fail({ code: 'INVALID', id: op.target.blockId, message: 'text op insert must be an Inline[] array.' });
      const loc = work.block(op.target.blockId);
      const blk = loc ? loc.list[loc.index] : undefined;
      if (blk?.type === 'code' && (op.target.field === undefined || op.target.field === 'code') && loc) {
        if (op.to > blk.code.length) return outside(blk.id, 'code', op.to, blk.code.length);
        if (isSurrogateSplit(blk.code, op.from) || isSurrogateSplit(blk.code, op.to)) {
          return fail({ code: 'INVALID', id: op.target.blockId, message: 'Text offset splits a UTF-16 surrogate pair.' });
        }
        loc.list[loc.index] = { ...blk, code: blk.code.slice(0, op.from) + plainText(op.insert) + blk.code.slice(op.to) };
        return false;
      }
      const fieldRef = getInlineField(work, op.target.blockId, op.target.field);
      if (!fieldRef) return fail({ code: 'NOT_FOUND', id: op.target.blockId, message: `Text target "${op.target.blockId}" not found.` });
      const length = inlineLength(fieldRef.inlines);
      if (op.to > length) return outside(op.target.blockId, typeof op.target.field === 'object' ? JSON.stringify(op.target.field) : op.target.field ?? 'runs', op.to, length);
      if (isInlineSurrogateSplit(fieldRef.inlines, op.from) || isInlineSurrogateSplit(fieldRef.inlines, op.to)) {
        return fail({ code: 'INVALID', id: op.target.blockId, message: 'Text offset splits a UTF-16 surrogate pair.' });
      }
      fieldRef.set(spliceInlines(fieldRef.inlines, op.from, op.to, op.insert, fieldRef.inHeading));
      return false;
    }

    case 'mark': {
      if (!isRecord(op.target)) return fail({ code: 'INVALID', message: 'mark op needs a target.' });
      if (!Number.isInteger(op.from) || !Number.isInteger(op.to) || op.from < 0 || op.to < op.from) {
        return fail({ code: 'INVALID', id: op.target.blockId, message: `Invalid mark range [${op.from}, ${op.to}].` });
      }
      if (op.add !== undefined) {
        if (!isRecord(op.add)) return fail({ code: 'INVALID', id: op.target.blockId, message: 'mark add must be an object.' });
        const errs = checkUpdateAttributes(op.add, RUN_MARK_FIELDS, 'inline run', opIndex, op.target.blockId, options);
        if (errs.length > 0) {
          problems.push(...errs);
          return true;
        }
      }
      const fieldRef = getInlineField(work, op.target.blockId, op.target.field);
      if (!fieldRef) return fail({ code: 'NOT_FOUND', id: op.target.blockId, message: `Mark target "${op.target.blockId}" not found.` });
      const length = inlineLength(fieldRef.inlines);
      if (op.to > length) return outside(op.target.blockId, typeof op.target.field === 'object' ? JSON.stringify(op.target.field) : op.target.field ?? 'runs', op.to, length);
      if (isInlineSurrogateSplit(fieldRef.inlines, op.from) || isInlineSurrogateSplit(fieldRef.inlines, op.to)) {
        return fail({ code: 'INVALID', id: op.target.blockId, message: 'Mark offset splits a UTF-16 surrogate pair.' });
      }
      fieldRef.set(applyMarksToInlines(fieldRef.inlines, op.from, op.to, op.add, op.remove, fieldRef.inHeading));
      return false;
    }

    case 'split': {
      const loc = work.block(op.id);
      if (!loc) return fail({ code: 'NOT_FOUND', id: op.id, message: `Block "${op.id}" not found.` });
      const blk = loc.list[loc.index];
      if (blk.type !== 'paragraph' && blk.type !== 'heading') {
        return fail({ code: 'INVALID', id: op.id, message: `Cannot split block of type "${blk.type}".` });
      }
      const length = inlineLength(blk.runs);
      if (op.at > length) return outside(op.id, 'runs', op.at, length);
      if (!Number.isInteger(op.at) || op.at < 0 || isInlineSurrogateSplit(blk.runs, op.at)) {
        return fail({ code: 'INVALID', id: op.id, message: 'Split offset is negative or splits a UTF-16 surrogate pair.' });
      }
      const [before, after] = splitInlinesAt(blk.runs, op.at);
      const atEnd = op.at === length;
      loc.list[loc.index] = { ...blk, runs: before };
      // Enter at end of heading creates a paragraph
      const second: JinshuBlock = blk.type === 'heading' && atEnd
        ? { id: op.newId, type: 'paragraph', runs: after }
        : { ...blk, id: op.newId, runs: after };
      work.add([second]);
      loc.list.splice(loc.index + 1, 0, second);
      return false;
    }

    case 'merge': {
      const loc = work.block(op.id);
      if (!loc || loc.index === 0) return fail({ code: 'INVALID', id: op.id, message: `Block "${op.id}" has no previous sibling to merge with.` });
      const prev = loc.list[loc.index - 1];
      const curr = loc.list[loc.index];
      if (op.into !== undefined && op.into !== prev.id) {
        return fail({ code: 'INVALID', id: op.id, message: `Block "${op.id}" no longer follows "${op.into}".` });
      }
      if ((prev.type !== 'paragraph' && prev.type !== 'heading') || (curr.type !== 'paragraph' && curr.type !== 'heading')) {
        return fail({ code: 'INVALID', id: op.id, message: 'Only paragraph/heading blocks can be merged.' });
      }
      if (op.into === undefined) resolve({ ...op, into: prev.id });
      // previous block keeps id; current block id disappears
      loc.list[loc.index - 1] = {
        ...prev,
        runs: prev.type === 'heading' ? normalizeHeading([...prev.runs, ...curr.runs]) : normalizeInlines([...prev.runs, ...curr.runs]),
      };
      loc.list.splice(loc.index, 1);
      return false;
    }

    case 'set-type': {
      const loc = work.block(op.id);
      if (!loc) return fail({ code: 'NOT_FOUND', id: op.id, message: `Block "${op.id}" not found.` });
      const blk = loc.list[loc.index];
      const childId = op.childId || newBlockId('p');
      const res = convertBlock(blk, op, childId);
      if ('lost' in res) {
        return fail({ code: 'INVALID', id: op.id, message: `Converting "${blk.type}" to "${String(op.type)}" would lose ${res.lost}.` });
      }
      work.add([res.block], blk);
      loc.list[loc.index] = res.block;
      if (!op.childId && (op.type === 'quote' || op.type === 'callout' || op.type === 'list')) resolve({ ...op, childId });
      return false;
    }

    default:
      return fail({ code: 'INVALID', message: `There is no op ${JSON.stringify((op as { op?: unknown }).op) ?? 'without an "op"'}. There are ${OP_NAMES.join(', ')}.` });
  }
}
