import { blockFields, isRecord } from './fields.ts';
import { plainText } from './helpers.ts';
import { soundDocument } from './sound.ts';
import { normalizeDocument } from './validate.ts';
import { visitBlocks } from './visit.ts';
import type { Inline, JinshuBlock, JinshuDocument } from './types.ts';

/** `smart` compares the words of a light edit and shows a heavy one whole; `inline` always words; `block` always whole blocks. */
export type JinshuDiffMode = 'smart' | 'inline' | 'block';

export type WordDiffKind = 'equal' | 'insert' | 'delete';

export interface WordDiffSegment {
  readonly kind: WordDiffKind;
  readonly text: string;
}

/** A field of a block that is not its text or what it holds. */
export interface AttributeChange {
  readonly key: string;
  readonly before: unknown;
  readonly after: unknown;
}

/** What became of one top-level block; what is within it changed when it is `modified`. */
export type BlockDiffEntry =
  | { readonly kind: 'unchanged'; readonly id: string; readonly block: JinshuBlock }
  | { readonly kind: 'added'; readonly id: string; readonly block: JinshuBlock; readonly toIndex: number }
  | { readonly kind: 'removed'; readonly id: string; readonly block: JinshuBlock; readonly fromIndex: number }
  | {
    readonly kind: 'moved';
    readonly id: string;
    readonly block: JinshuBlock;
    readonly fromIndex: number;
    readonly toIndex: number;
  }
  | {
      readonly kind: 'modified';
      readonly id: string;
      readonly before: JinshuBlock;
      readonly after: JinshuBlock;
      readonly typeChanged: boolean;
      /** Two paragraphs or headings have equal plain text but different normalized runs. */
      readonly marksChanged: boolean;
      readonly attributeChanges: readonly AttributeChange[];
      /** Also moved, by the same measure as a `moved` entry; counted under `modified` only. */
      readonly moved?: { readonly fromIndex: number; readonly toIndex: number };
    };

/** A text of the document itself, before and after; empty where it has none. */
export interface TextChange {
  readonly before: string;
  readonly after: string;
}

/** What `diffDocuments` found, plain JSON: made in Logic, it can go to a page as `JinshuDiff`'s `diff`. `entries` are in the order of the later document, a removed block where it stood. */
export interface DocumentDiff {
  /** Set when the title changed. */
  readonly title?: TextChange;
  /** Set when a Markdown file's front matter changed. */
  readonly frontMatter?: TextChange;
  readonly entries: readonly BlockDiffEntry[];
  /** How many blocks there are of each kind; a changed title or front matter counts as one more. */
  readonly stats: {
    readonly added: number;
    readonly removed: number;
    readonly modified: number;
    readonly moved: number;
    readonly unchanged: number;
  };
}

/** `Intl.Segmenter`, which the ES2020 lib this package builds against does not declare. */
interface WordSegmenter {
  segment(text: string): Iterable<{ readonly segment: string }>;
}
type WordSegmenterConstructor = new (locales: undefined, options: { granularity: 'word' }) => WordSegmenter;

let segmenterFor: WordSegmenterConstructor | undefined;
let segmenter: WordSegmenter | undefined;

/** The engine's word segmenter, or none where `Intl.Segmenter` is missing or will not construct. */
function wordSegmenter(): WordSegmenter | undefined {
  const Segmenter = typeof Intl === 'object' ? (Intl as unknown as { Segmenter?: WordSegmenterConstructor }).Segmenter : undefined;
  if (typeof Segmenter !== 'function') return undefined;
  if (Segmenter !== segmenterFor) {
    segmenterFor = Segmenter;
    try {
      segmenter = new Segmenter(undefined, { granularity: 'word' });
    } catch {
      segmenter = undefined;
    }
  }
  return segmenter;
}

/** A Han or kana character alone, a run of letters and digits, a run of spaces, any other mark alone. */
export function fallbackSegmenter(text: string): string[] {
  return text.match(/[\p{Script=Han}\p{Script=Hiragana}\p{Script=Katakana}]|(?:(?![\p{Script=Han}\p{Script=Hiragana}\p{Script=Katakana}])[\p{L}\p{M}\p{N}_])+|\s+|[^\s\p{L}\p{M}\p{N}_]/gu) ?? (text ? [text] : []);
}

/**
 * Splits text into words with `Intl.Segmenter` where the engine has it, so Chinese and Japanese
 * split into dictionary words where its data has the dictionary; else as {@link fallbackSegmenter}.
 * Engines can differ on CJK text, so two engines may diff the same edit at different granularity.
 */
export function defaultSegmenter(text: string): string[] {
  const words = wordSegmenter();
  if (!words) return fallbackSegmenter(text);
  const out: string[] = [];
  for (const { segment } of words.segment(text)) out.push(segment);
  return out;
}

// Cap both the backtracking trace and the work spent following long matches.
const MAX_EDITS = 512;
const MAX_STEPS = 1_000_000;

/** Myers frontier at distance d. Slot j is diagonal 2j - d. */
function middleChanges(a: readonly string[], b: readonly string[]): WordDiffSegment[] {
  const rewrite = (): WordDiffSegment[] => [{ kind: 'delete', text: a.join('') }, { kind: 'insert', text: b.join('') }];
  if (!a.length || !b.length || Math.abs(a.length - b.length) > MAX_EDITS) return rewrite();
  const trace: Int32Array[] = [];
  const inserted = (prev: Int32Array, j: number) => j === 0 || (j < prev.length && prev[j - 1] < prev[j]);
  let left = MAX_STEPS;
  for (let d = 0; d <= MAX_EDITS; d++) {
    const prev = trace[d - 1];
    const row = new Int32Array(d + 1);
    trace.push(row);
    for (let j = 0; j <= d; j++) {
      let x = d === 0 ? 0 : inserted(prev, j) ? prev[j] : prev[j - 1] + 1;
      let y = x - (2 * j - d);
      while (x < a.length && y < b.length && a[x] === b[y]) {
        if (--left === 0) return rewrite();
        x++;
        y++;
      }
      row[j] = x;
      if (x !== a.length || y !== b.length) continue;

      const reversed: WordDiffSegment[] = [];
      for (let distance = d; distance > 0; distance--) {
        const previous = trace[distance - 1];
        const add = inserted(previous, j);
        if (!add) j--;
        const from = previous[j];
        const to = from - (2 * j - distance + 1);
        const start = add ? from : from + 1;
        if (start < x) reversed.push({ kind: 'equal', text: a.slice(start, x).join('') });
        reversed.push(add ? { kind: 'insert', text: b[to] } : { kind: 'delete', text: a[from] });
        x = from;
      }
      return reversed.reverse();
    }
  }
  return rewrite();
}

/** Keeps shared ends even when the middle exceeds the edit budget. */
export function diffWords(aText: string, bText: string, segmenter = defaultSegmenter): WordDiffSegment[] {
  if (aText === bText) return aText ? [{ kind: 'equal', text: aText }] : [];
  const aAll = segmenter(aText);
  const bAll = segmenter(bText);
  // Most edits leave the words before and after them as they were.
  const least = Math.min(aAll.length, bAll.length);
  let head = 0;
  while (head < least && aAll[head] === bAll[head]) head++;
  let tail = 0;
  while (tail < least - head && aAll[aAll.length - 1 - tail] === bAll[bAll.length - 1 - tail]) tail++;
  const a = aAll.slice(head, aAll.length - tail);
  const b = bAll.slice(head, bAll.length - tail);
  const around = (segments: readonly WordDiffSegment[]): WordDiffSegment[] =>
    [{ kind: 'equal' as const, text: aAll.slice(0, head).join('') }, ...segments, { kind: 'equal' as const, text: aAll.slice(aAll.length - tail).join('') }]
      .filter(({ text }) => text !== '');

  const merged: WordDiffSegment[] = [];
  for (const seg of around(middleChanges(a, b))) {
    const prev = merged[merged.length - 1];
    if (prev && prev.kind === seg.kind) {
      merged[merged.length - 1] = { kind: prev.kind, text: prev.text + seg.text };
    } else {
      merged.push(seg);
    }
  }
  return merged;
}

function blockPlainText(block: JinshuBlock): string | null {
  switch (block.type) {
    case 'paragraph':
    case 'heading':
      return plainText(block.runs);
    case 'code':
      return block.code;
    case 'math':
      return block.latex;
    default:
      return null;
  }
}

export interface WordChangeOptions {
  /** @default 'smart' */
  readonly mode?: JinshuDiffMode;
  readonly segmenter?: (text: string) => string[];
}

/**
 * The words a changed block gained and lost, or null where the block is better shown whole before and after:
 * it is no text, its runs differ on equal text, or the mode says so. Work it out for what is on screen.
 */
export function wordChanges(
  { before, after, marksChanged }: Extract<BlockDiffEntry, { readonly kind: 'modified' }>,
  { mode = 'smart', segmenter = defaultSegmenter }: WordChangeOptions = {},
): readonly WordDiffSegment[] | null {
  const was = blockPlainText(before);
  const now = blockPlainText(after);
  return marksChanged || was === null || now === null ? null : textWords(was, now, { mode, segmenter });
}

/** The words a text gained and lost; null when `mode` has it shown whole before and after. */
export function textWords(was: string, now: string, { mode = 'smart', segmenter = defaultSegmenter }: WordChangeOptions = {}): readonly WordDiffSegment[] | null {
  if (mode === 'block') return null;
  const words = diffWords(was, now, segmenter);
  if (mode === 'inline') return words;
  const kept = words.reduce((sum, { kind, text }) => (kind === 'equal' ? sum + text.length : sum), 0);
  return kept / Math.max(1, was.length, now.length) < 0.5 ? null : words;
}

/** One address per link, even when marks split its text into runs. */
function addresses(block: JinshuBlock): string[] {
  const links: string[] = [];
  visitBlocks([block], { inlines(items) {
    let previous: string | undefined;
    for (const item of items) {
      const href = isRecord(item) && typeof item.link === 'string' ? item.link : undefined;
      if (href && href !== previous) links.push(href);
      previous = href;
    }
  } });
  return links;
}

/** Project marks onto just the words the diff kept, in one pass over each side. */
function keptMarks(runs: readonly Inline[], words: readonly WordDiffSegment[], skip: 'insert' | 'delete') {
  const marks: { end: number; value: string }[] = [];
  const formulas: number[] = [];
  let index = 0;
  let offset = 0;
  let kept = 0;
  for (const run of runs) {
    let left = plainText([run]).length;
    while (left > 0 && index < words.length) {
      const word = words[index];
      if (word.kind === skip) {
        index++;
        continue;
      }
      const count = Math.min(left, word.text.length - offset);
      if (word.kind === 'equal') {
        if ('math' in run) formulas.push(kept, kept + count);
        const value = 'text' in run ? JSON.stringify({ ...run, text: undefined, link: undefined }) : 'math' in run ? '{}' : JSON.stringify(run);
        kept += count;
        const last = marks[marks.length - 1];
        if (last?.value === value) last.end = kept;
        else marks.push({ end: kept, value });
      }
      left -= count;
      offset += count;
      if (offset === word.text.length) {
        index++;
        offset = 0;
      }
    }
  }
  return { marks, formulas };
}

/** Details plain words and rendered links cannot convey. */
export function inlineChanges({ before, after, marksChanged }: Extract<BlockDiffEntry, { kind: 'modified' }>, words: readonly WordDiffSegment[] | null) {
  const a = addresses(before);
  const b = addresses(after);
  const links = sameValue(a, b) ? undefined : { before: a.join(', '), after: b.join(', ') };
  if ((before.type !== 'paragraph' && before.type !== 'heading') || (after.type !== 'paragraph' && after.type !== 'heading')) return { links };
  const plain = (run: Inline) => 'text' in run && Object.keys(run).length === 1;
  if (before.runs.every(plain) && after.runs.every(plain)) return { links };
  const retained = words ?? diffWords(plainText(before.runs), plainText(after.runs));
  const was = keptMarks(before.runs, retained, 'insert');
  const now = keptMarks(after.runs, retained, 'delete');
  const formula = !sameValue(was.formulas, now.formulas);
  const formatting = !sameValue(was.marks, now.marks) || (marksChanged && !links && !formula);
  return { links, formula, formatting };
}

function diffAttributes(before: JinshuBlock, after: JinshuBlock): AttributeChange[] {
  // Content and identity fields are diffed as text or whole blocks, not as attributes.
  const skip = new Set(['id', 'type', 'code', 'latex']);
  for (const f of [...(blockFields(before.type) ?? []), ...(blockFields(after.type) ?? [])]) {
    if (f.structural) skip.add(f.name);
  }
  const aObj = before as unknown as Record<string, unknown>;
  const bObj = after as unknown as Record<string, unknown>;
  const keys = new Set([...Object.keys(aObj), ...Object.keys(bObj)]);
  const changes: AttributeChange[] = [];
  for (const key of keys) {
    if (skip.has(key) || SILENT.has(key)) continue;
    if (!sameValue(aObj[key], bObj[key])) {
      changes.push({ key, before: aObj[key], after: bObj[key] });
    }
  }
  return changes;
}

/** The values of one longest strictly increasing subsequence, in O(n log n). */
function longestIncreasing(values: readonly number[]): Set<number> {
  const tails: number[] = [];
  const prev = new Array<number>(values.length).fill(-1);
  for (let i = 0; i < values.length; i++) {
    let lo = 0;
    let hi = tails.length;
    while (lo < hi) {
      const mid = (lo + hi) >> 1;
      if (values[tails[mid]] < values[i]) lo = mid + 1;
      else hi = mid;
    }
    if (lo > 0) prev[i] = tails[lo - 1];
    tails[lo] = i;
  }
  const out = new Set<number>();
  for (let i = tails.length > 0 ? tails[tails.length - 1] : -1; i >= 0; i = prev[i]) out.add(values[i]);
  return out;
}

/** What an item, row or block says, whatever its ids. */
const contentOf = (item: unknown): string => JSON.stringify(item, (key, value) => (key === 'id' ? undefined : key === 'attributes' ? JSON.stringify(value) : value));

/**
 * `now` with the ids `was` has for the items that stayed: one rewritten whole comes with new ids throughout, so
 * they are matched in order by what they say, and as many of the same kinds between two of them one by one.
 */
export function matchedIds<T extends { readonly id: string }>(was: readonly T[], now: readonly T[]): readonly T[] {
  const [before, after] = [new Set(was.map(item => item.id)), new Set(now.map(item => item.id))];
  const gone = was.filter(item => !after.has(item.id));
  const come = now.filter(item => !before.has(item.id));
  if (gone.length === 0 || come.length === 0 || gone.length * come.length > 200_000) return now;
  const [a, b] = [gone.map(contentOf), come.map(contentOf)];
  const common = Array.from({ length: a.length + 1 }, () => new Uint32Array(b.length + 1));
  for (let i = a.length - 1; i >= 0; i--) {
    for (let j = b.length - 1; j >= 0; j--) common[i][j] = a[i] === b[j] ? common[i + 1][j + 1] + 1 : Math.max(common[i + 1][j], common[i][j + 1]);
  }
  const same = new Map<string, T>();
  const kindOf = (item: T) => (item as { readonly type?: string }).type;
  let [fromA, fromB] = [0, 0];
  const pairUp = (toA: number, toB: number) => {
    const [left, right] = [gone.slice(fromA, toA), come.slice(fromB, toB)];
    if (left.length !== right.length || left.some((item, k) => kindOf(item) !== kindOf(right[k]))) return;
    right.forEach((item, k) => same.set(item.id, { ...item, id: left[k].id }));
  };
  let [i, j] = [0, 0];
  while (i < a.length && j < b.length) {
    if (a[i] === b[j]) {
      pairUp(i, j);
      same.set(come[j].id, gone[i]);
      [i, j] = [i + 1, j + 1];
      [fromA, fromB] = [i, j];
    } else if (common[i + 1][j] >= common[i][j + 1]) i += 1;
    else j += 1;
  }
  pairUp(a.length, b.length);
  return same.size === 0 ? now : now.map(item => same.get(item.id) ?? item);
}

const SILENT = new Set(['fallback', 'width', 'height', 'durationMs', 'mimeType', 'sizeBytes', 'pageCount']);

/** Metadata belongs to blocks only. An app's attributes and inline fallbacks are content. */
function sameValue(a: unknown, b: unknown, inBlocks = false): boolean {
  if (a === b) return true;
  if (Array.isArray(a)) return Array.isArray(b) && a.length === b.length && a.every((item, i) => sameValue(item, b[i], inBlocks));
  if (!isRecord(a) || !isRecord(b)) return false;
  const block = inBlocks && typeof a.type === 'string';
  for (const key of new Set([...Object.keys(a), ...Object.keys(b)])) {
    if (block && SILENT.has(key)) continue;
    if (!sameValue(a[key], b[key], inBlocks && key !== 'attributes')) return false;
  }
  return true;
}

const canonical = (block: JinshuBlock) => normalizeDocument({ version: 1, blocks: [block] }).blocks[0];

function comparisonDocument(doc: JinshuDocument): JinshuDocument {
  const sound = soundDocument(doc);
  const [only] = sound.blocks;
  return sound.blocks.length === 1 && only.type === 'paragraph' && only.runs.length === 0 ? { ...sound, blocks: [] } : sound;
}

/** What changed from `before` to `after`: the title, the front matter, then block by block, matched by `id`. Its time grows with the blocks that differ, so do it in Logic for a long document. */
export function diffDocuments(before: JinshuDocument, after: JinshuDocument): DocumentDiff {
  return compareBlocks(comparisonDocument(before), comparisonDocument(after));
}

/** A lone empty paragraph inside a container still occupies a line. */
export function compareBlocks(before: JinshuDocument, after: JinshuDocument): DocumentDiff {
  const aIndexById = new Map(before.blocks.map((block, index) => [block.id, index]));
  const present = new Set(after.blocks.map(block => block.id));

  const entries: BlockDiffEntry[] = [];
  let added = 0;
  let removed = 0;
  let modified = 0;
  let moved = 0;
  let unchanged = 0;

  let aCursor = 0;

  function flushRemovedBefore(targetAIndex: number): void {
    while (aCursor < targetAIndex) {
      const blk = before.blocks[aCursor];
      if (!present.has(blk.id)) {
        entries.push({ kind: 'removed', id: blk.id, block: blk, fromIndex: aCursor });
        removed += 1;
      }
      aCursor += 1;
    }
  }

  // A block moved when it is outside the longest run of matched blocks still in their old order,
  // so one block moving up is one move, not a move of everything it jumped over.
  const stayed = longestIncreasing(after.blocks.map(blk => aIndexById.get(blk.id) ?? -1).filter(i => i >= 0));

  for (let bIdx = 0; bIdx < after.blocks.length; bIdx++) {
    let bBlock = after.blocks[bIdx];
    const aIdx = aIndexById.get(bBlock.id);
    if (aIdx === undefined) {
      // What stood here goes first, then what came in its place.
      while (aCursor < before.blocks.length && !present.has(before.blocks[aCursor].id)) flushRemovedBefore(aCursor + 1);
      entries.push({ kind: 'added', id: bBlock.id, block: bBlock, toIndex: bIdx });
      added += 1;
      continue;
    }

    const isMoved = !stayed.has(aIdx);
    if (!isMoved) {
      flushRemovedBefore(aIdx + 1);
    }

    let aBlock = before.blocks[aIdx];
    let same = aBlock === bBlock || JSON.stringify(aBlock) === JSON.stringify(bBlock);
    if (!same) {
      aBlock = canonical(aBlock);
      bBlock = canonical(bBlock);
      same = sameValue(aBlock, bBlock, true);
    }
    if (same) {
      if (isMoved) {
        entries.push({ kind: 'moved', id: bBlock.id, block: bBlock, fromIndex: aIdx, toIndex: bIdx });
        moved += 1;
      } else {
        entries.push({ kind: 'unchanged', id: bBlock.id, block: bBlock });
        unchanged += 1;
      }
      continue;
    }

    const typeChanged = aBlock.type !== bBlock.type;
    const attributeChanges = diffAttributes(aBlock, bBlock);
    const marksChanged =
      (aBlock.type === 'paragraph' || aBlock.type === 'heading') &&
      (bBlock.type === 'paragraph' || bBlock.type === 'heading') &&
      plainText(aBlock.runs) === plainText(bBlock.runs) && !sameValue(aBlock.runs, bBlock.runs);

    entries.push({
      kind: 'modified',
      id: bBlock.id,
      before: aBlock,
      after: bBlock,
      typeChanged,
      marksChanged,
      attributeChanges,
      ...(isMoved ? { moved: { fromIndex: aIdx, toIndex: bIdx } } : {}),
    });
    modified += 1;
  }

  flushRemovedBefore(before.blocks.length);

  const textChange = (before: unknown, after: unknown): TextChange | undefined => {
    const change = { before: typeof before === 'string' ? before : '', after: typeof after === 'string' ? after : '' };
    if (change.before === change.after) return undefined;
    if (!change.before) added += 1;
    else if (!change.after) removed += 1;
    else modified += 1;
    return change;
  };
  const title = textChange(before.title, after.title);
  const frontMatter = textChange(before.meta?.frontMatter, after.meta?.frontMatter);

  return {
    ...(title ? { title } : {}),
    ...(frontMatter ? { frontMatter } : {}),
    entries,
    stats: { added, removed, modified, moved, unchanged },
  };
}
