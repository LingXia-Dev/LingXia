/**
 * The blocks behind a text this page put on the clipboard. The clipboard carries text alone, so blocks come
 * back as they were when what is pasted is that text; any other app pastes the Markdown.
 */
import type { JinshuBlock } from '../schema/types';
import { newBlockId } from '../schema/helpers';
import { documentToMarkdown } from '../schema/markdown';
import { visitBlocks } from '../schema/visit';
import { utf8Bytes } from '../internal/wholeText';

interface Kept {
  readonly blocks: readonly JinshuBlock[];
  /** Cut, so the first paste brings the same blocks back, ids included. */
  readonly isCut: boolean;
}

/** Selections a person may have copied from and moved on; the latest are the last to go. */
const MOST_KEPT = 64;
const kept = new Map<string, Kept>();
/** A tab at an end is a sheet's empty cell. */
const keyOf = (text: string) => text.replace(/\r\n?/g, '\n').replace(/^[^\S\t]+|[^\S\t]+$/g, '');

export function keepBlocks(text: string, blocks: readonly JinshuBlock[], isCut = false): void {
  const key = keyOf(text);
  if (key === '') return;
  kept.delete(key);
  kept.set(key, { blocks, isCut });
  if (kept.size > MOST_KEPT) kept.delete(kept.keys().next().value!);
}

/** The blocks `text` was made of; null for a text from elsewhere. */
export const keptBlocks = (text: string): Kept | null => kept.get(keyOf(text)) ?? null;

/** A page's `copy` takes 65,536 bytes of JSON; what goes around the text takes some of it. */
const COPY_BYTES = 65_000;
const fitsCopy = (text: string): boolean => text.length * 6 <= COPY_BYTES || utf8Bytes(JSON.stringify(text)) <= COPY_BYTES;

const lengths = new WeakMap<JinshuBlock, number>();
/** The characters of text a block holds: its Markdown has no fewer. */
function textLength(block: JinshuBlock): number {
  let length = lengths.get(block);
  if (length === undefined) {
    const count = (value: unknown): number => {
      if (Array.isArray(value)) return value.reduce<number>((total, item) => total + count(item), 0);
      if (!value || typeof value !== 'object') return 0;
      return Object.entries(value).reduce((total, [key, held]) => total + (typeof held === 'string' ? (key === 'text' || key === 'code' || key === 'latex' ? held.length : 0) : key === 'attributes' ? 0 : count(held)), 0);
    };
    lengths.set(block, (length = count(block)));
  }
  return length;
}

const written = new WeakMap<JinshuBlock, { readonly blocks: readonly JinshuBlock[]; readonly text: string }>();
const isSame = (a: readonly JinshuBlock[], b: readonly JinshuBlock[]) => a.length === b.length && a.every((block, at) => block === b[at]);
const markdownOf = (blocks: readonly JinshuBlock[]): string => {
  const known = written.get(blocks[0]);
  if (known && isSame(known.blocks, blocks)) return known.text;
  const text = documentToMarkdown({ version: 1, blocks }).text.replace(/\n$/, '');
  written.set(blocks[0], { blocks, text });
  return text;
};

/**
 * The Markdown of `blocks` for the clipboard, null when that takes less. Each block is written once, however often
 * the selection around it changes, and none past what the clipboard takes.
 */
export function clipText(blocks: readonly JinshuBlock[]): string | null {
  let length = 0;
  for (const block of blocks) if ((length += textLength(block)) > COPY_BYTES) return null;
  if (isLinkedWithin(blocks)) {
    // How such a link is written is known by the heading it leads to.
    const text = markdownOf(blocks);
    return fitsCopy(text) ? text : null;
  }
  const parts: string[] = [];
  for (let from = 0, to = 1; from < blocks.length; from = to, to = from + 1) {
    // Lists one after another are told apart by their markers, so they are written together.
    while (blocks[from].type === 'list' && to < blocks.length && (blocks[to].type === 'list' || textLength(blocks[to]) === 0)) to++;
    const text = markdownOf(blocks.slice(from, to));
    if (text !== '') parts.push(text);
    if ((length += text.length) > 2 * COPY_BYTES) return null;
  }
  const text = parts.join('\n\n');
  return fitsCopy(text) ? text : null;
}

/** Every id in `blocks`: theirs, and those of the items, rows, columns and inline pieces in them. */
export function idsIn(value: unknown, into: Set<string> = new Set()): Set<string> {
  if (Array.isArray(value)) for (const item of value) idsIn(item, into);
  else if (value && typeof value === 'object') {
    for (const [key, held] of Object.entries(value)) {
      if (key === 'id' && typeof held === 'string') into.add(held);
      else if (key !== 'attributes') idsIn(held, into);
    }
  }
  return into;
}

/** `value`, a block or anything in one, with new ids throughout; a link to what is copied with it leads to the copy. */
export function withNewIds<T>(value: T): T {
  const renamed = new Map([...idsIn(value)].map(id => [id, newBlockId()]));
  const copy = (part: unknown): unknown => {
    if (Array.isArray(part)) return part.map(copy);
    if (!part || typeof part !== 'object') return part;
    return Object.fromEntries(
      Object.entries(part).map(([key, held]) => {
        if (key === 'id' && typeof held === 'string') return [key, renamed.get(held)];
        if (key === 'link' && typeof held === 'string' && held.startsWith('#')) return [key, `#${renamed.get(held.slice(1)) ?? held.slice(1)}`];
        return [key, key === 'attributes' ? held : copy(held)];
      }),
    );
  };
  return copy(value) as T;
}

const targets = new WeakMap<JinshuBlock, readonly string[]>();
/** The blocks that links in `block` lead to. */
function targetsOf(block: JinshuBlock): readonly string[] {
  let found = targets.get(block);
  if (!found) {
    const to: string[] = [];
    visitBlocks([block], { inlines: runs => { for (const { link } of runs as readonly { readonly link?: string }[]) if (link?.startsWith('#')) to.push(link.slice(1)); } });
    targets.set(block, (found = to));
  }
  return found;
}
/** Whether a link in `blocks` leads to one of them. */
function isLinkedWithin(blocks: readonly JinshuBlock[]): boolean {
  const to = blocks.flatMap(targetsOf);
  if (to.length === 0) return false;
  const ids = idsIn(blocks);
  return to.some(id => ids.has(id));
}
