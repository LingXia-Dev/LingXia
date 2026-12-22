import { blockFields } from './fields.ts';
import { blockContentHash, plainText } from './helpers.ts';
import type { JinshuBlock, JinshuDocument } from './types.ts';

export type DiffMode = 'smart' | 'inline' | 'block';

export type WordDiffKind = 'equal' | 'insert' | 'delete';

export interface WordDiffSegment {
  readonly kind: WordDiffKind;
  readonly text: string;
}

export interface AttributeChange {
  readonly key: string;
  readonly before: unknown;
  readonly after: unknown;
}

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
    /** @default false */
    readonly changed?: boolean;
  }
  | {
      readonly kind: 'modified';
      readonly id: string;
      readonly before: JinshuBlock;
      readonly after: JinshuBlock;
      readonly typeChanged: boolean;
      readonly marksOnly: boolean;
      readonly wordDiff?: readonly WordDiffSegment[];
      readonly attributeChanges: readonly AttributeChange[];
      readonly fullBlockReplace: boolean;
      /** Also moved, by the same measure as a `moved` entry; counted under `modified` only. */
      readonly moved?: { readonly fromIndex: number; readonly toIndex: number };
    };

export interface DocumentDiff {
  readonly mode: DiffMode;
  readonly entries: readonly BlockDiffEntry[];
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

/** Simple LCS-based word diff for block text comparison. */
export function diffWords(aText: string, bText: string, segmenter = defaultSegmenter): WordDiffSegment[] {
  if (aText === bText) return aText ? [{ kind: 'equal', text: aText }] : [];
  const a = segmenter(aText);
  const b = segmenter(bText);

  // Guard against quadratic blowup on huge blocks
  if (a.length * b.length > 200_000) {
    return [
      ...(aText ? [{ kind: 'delete' as const, text: aText }] : []),
      ...(bText ? [{ kind: 'insert' as const, text: bText }] : []),
    ];
  }

  const m = a.length;
  const n = b.length;
  const dp: Uint32Array[] = Array.from({ length: m + 1 }, () => new Uint32Array(n + 1));
  for (let i = m - 1; i >= 0; i--) {
    for (let j = n - 1; j >= 0; j--) {
      dp[i][j] = a[i] === b[j] ? dp[i + 1][j + 1] + 1 : Math.max(dp[i + 1][j], dp[i][j + 1]);
    }
  }

  const raw: WordDiffSegment[] = [];
  let i = 0;
  let j = 0;
  while (i < m && j < n) {
    if (a[i] === b[j]) {
      raw.push({ kind: 'equal', text: a[i] });
      i += 1;
      j += 1;
    } else if (dp[i + 1][j] >= dp[i][j + 1]) {
      raw.push({ kind: 'delete', text: a[i] });
      i += 1;
    } else {
      raw.push({ kind: 'insert', text: b[j] });
      j += 1;
    }
  }
  while (i < m) raw.push({ kind: 'delete', text: a[i++] });
  while (j < n) raw.push({ kind: 'insert', text: b[j++] });

  // Merge adjacent segments of same kind
  const merged: WordDiffSegment[] = [];
  for (const seg of raw) {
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

function diffAttributes(before: JinshuBlock, after: JinshuBlock): AttributeChange[] {
  // Content and identity fields are diffed as text or whole blocks, not as attributes.
  const skip = new Set(['id', 'type']);
  for (const f of [...(blockFields(before.type) ?? []), ...(blockFields(after.type) ?? [])]) {
    if (f.structural) skip.add(f.name);
  }
  const aObj = before as unknown as Record<string, unknown>;
  const bObj = after as unknown as Record<string, unknown>;
  const keys = new Set([...Object.keys(aObj), ...Object.keys(bObj)]);
  const changes: AttributeChange[] = [];
  for (const key of keys) {
    if (skip.has(key)) continue;
    if (JSON.stringify(aObj[key]) !== JSON.stringify(bObj[key])) {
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

/**
 * Aligns two documents by stable block `id` and computes block/word/attribute diffs.
 */
export function diffDocuments(
  a: JinshuDocument,
  b: JinshuDocument,
  options?: { readonly mode?: DiffMode; readonly segmenter?: (text: string) => string[] },
): DocumentDiff {
  const mode: DiffMode = options?.mode ?? 'smart';
  const segmenter = options?.segmenter ?? defaultSegmenter;

  const aIndexById = new Map<string, number>();
  const aBlockById = new Map<string, JinshuBlock>();
  const aHashById = new Map<string, string>();
  a.blocks.forEach((blk, idx) => {
    aIndexById.set(blk.id, idx);
    aBlockById.set(blk.id, blk);
    aHashById.set(blk.id, blockContentHash(blk));
  });

  const bIndexById = new Map<string, number>();
  b.blocks.forEach((blk, idx) => bIndexById.set(blk.id, idx));

  const entries: BlockDiffEntry[] = [];
  let added = 0;
  let removed = 0;
  let modified = 0;
  let moved = 0;
  let unchanged = 0;

  // Track which removed blocks from `a` occur before the next surviving block in `b`
  const emittedRemoved = new Set<string>();
  let aCursor = 0;

  function flushRemovedBefore(targetAIndex: number): void {
    while (aCursor < targetAIndex) {
      const blk = a.blocks[aCursor];
      if (!bIndexById.has(blk.id) && !emittedRemoved.has(blk.id)) {
        emittedRemoved.add(blk.id);
        entries.push({ kind: 'removed', id: blk.id, block: blk, fromIndex: aCursor });
        removed += 1;
      }
      aCursor += 1;
    }
  }

  // A block moved when it is outside the longest run of matched blocks still in their old order,
  // so one block moving up is one move, not a move of everything it jumped over.
  const stayed = longestIncreasing(b.blocks.map(blk => aIndexById.get(blk.id) ?? -1).filter(i => i >= 0));

  for (let bIdx = 0; bIdx < b.blocks.length; bIdx++) {
    const bBlock = b.blocks[bIdx];
    const aIdx = aIndexById.get(bBlock.id);
    if (aIdx === undefined) {
      entries.push({ kind: 'added', id: bBlock.id, block: bBlock, toIndex: bIdx });
      added += 1;
      continue;
    }

    flushRemovedBefore(aIdx);
    const aBlock = aBlockById.get(bBlock.id)!;
    const isMoved = !stayed.has(aIdx);

    const sameHash = aHashById.get(bBlock.id) === blockContentHash(bBlock);
    if (sameHash) {
      if (isMoved) {
        entries.push({ kind: 'moved', id: bBlock.id, block: bBlock, fromIndex: aIdx, toIndex: bIdx, changed: false });
        moved += 1;
      } else {
        entries.push({ kind: 'unchanged', id: bBlock.id, block: bBlock });
        unchanged += 1;
      }
      continue;
    }

    const typeChanged = aBlock.type !== bBlock.type;
    const aText = blockPlainText(aBlock);
    const bText = blockPlainText(bBlock);
    const attributeChanges = diffAttributes(aBlock, bBlock);

    let wordDiff: WordDiffSegment[] | undefined;
    let marksOnly = false;
    let fullBlockReplace = mode === 'block';

    if (aText !== null && bText !== null) {
      if (aText === bText && !typeChanged && attributeChanges.length === 0) {
        marksOnly = true;
      } else if (mode !== 'block') {
        wordDiff = diffWords(aText, bText, segmenter);
        if (mode === 'smart') {
          const equalChars = wordDiff.filter(s => s.kind === 'equal').reduce((acc, s) => acc + s.text.length, 0);
          const maxLen = Math.max(1, aText.length, bText.length);
          if (equalChars / maxLen < 0.5) {
            fullBlockReplace = true;
          }
        }
      }
    } else if (mode === 'smart') {
      fullBlockReplace = true;
    }

    entries.push({
      kind: 'modified',
      id: bBlock.id,
      before: aBlock,
      after: bBlock,
      typeChanged,
      marksOnly,
      wordDiff,
      attributeChanges,
      fullBlockReplace,
      ...(isMoved ? { moved: { fromIndex: aIdx, toIndex: bIdx } } : {}),
    });
    modified += 1;
  }

  flushRemovedBefore(a.blocks.length);

  return {
    mode,
    entries,
    stats: { added, removed, modified, moved, unchanged },
  };
}
