import { movedRange } from './inlineMarkdown';
import type { PasteEvent } from '@lingxia/view';
import { pasteWords } from '../internal/textTools';
import type { Inline, JinshuBlock } from '../schema/types';
import { newBlockId, plainText } from '../schema/helpers';
import { documentToMarkdown } from '../schema/markdown';
import { copyReference, pastedHtml } from '../schema/html';
import { linesOf } from '../schema/asText';
import { visitBlocks } from '../schema/visit';
import { utf8Bytes } from '../internal/wholeText';

interface Kept {
  readonly id: string;
  pieces?: readonly (string | null)[];
  readonly blocks: readonly JinshuBlock[];
  readonly text: string;
  isCut: boolean;
}

// Only a reference travels with the HTML. Private attributes stay on this page.
const kept = new Map<string, Kept>();
export function keepPieces(id: string, pieces: readonly (string | null)[]): void {
  const entry = kept.get(id);
  if (entry) entry.pieces = pieces;
}

/** A tab at an end is a sheet's empty cell. */
const keyOf = (text: string) => text.replace(/\r\n?/g, '\n').replace(/^[^\S\t]+|[^\S\t]+$/g, '');

export function keptBlocks(text: string, html?: string): Kept | undefined {
  // Without HTML only an exact match counts, including spaces and tabs at either end.
  if (!html) return text ? [...kept.values()].reverse().find(entry => entry.text === text) : undefined;
  const id = copyReference(html);
  const entry = id ? kept.get(id) : undefined;
  return entry && (!text || keyOf(entry.text) === keyOf(text)) ? entry : undefined;
}

// An HTML-only return through a plain field still keeps indentation and trailing spaces.
export function pasteFieldWords(
  event: PasteEvent, value: string | (() => string), put: (value: string) => void, isOneLine: boolean,
  start: (() => unknown) | undefined, overflow: 'split' | (() => void),
) {
  let original = !event.text && !event.plain ? keptBlocks('', event.html)?.text : undefined;
  // Browsers can put only the labels in the text part of a copy.
  if (!original && !event.plain && event.html && /checkbox|data-checked/i.test(event.html)) {
    const blocks = pastedHtml(event.html, { text: event.text });
    visitBlocks(blocks, { block: block => {
      if (block.type === 'list' && block.style === 'task') original ??= linesOf(blocks).map(line => plainText(line)).join('\n');
    } });
  }
  const before = typeof value === 'string' ? value : value();
  const cancel = start?.();
  if (cancel === false || cancel === null) return event.preventDefault();
  const now = typeof value === 'string' ? value : value();
  pasteWords(event, now, put, isOneLine, { overflow, original, selection: movedRange(before, now, event.selection), changed: before !== now });
}

/** View takes up to 2 MiB each for text and HTML. A device may refuse less. */
const COPY_BYTES = 2 * 1024 * 1024;
const fitsCopy = (text: string): boolean => text.length * 3 <= COPY_BYTES || utf8Bytes(text) <= COPY_BYTES;

const escaped = (text: string) => text.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;');

function inlineHtml(runs: readonly Inline[]): string {
  return runs.map(run => {
    if ('break' in run) return '<br>';
    if ('math' in run) return '<span class="math-inline" data-latex="' + escaped(run.math) + '">$' + escaped(run.math) + '$</span>';
    if ('inline' in run) return escaped(run.fallback);
    let body = escaped(run.text).replace(/\n/g, '<br>');
    if (run.code) body = '<code>' + body + '</code>';
    if (run.script === 'sub') body = '<sub>' + body + '</sub>';
    if (run.script === 'super') body = '<sup>' + body + '</sup>';
    if (run.strike) body = '<s>' + body + '</s>';
    if (run.underline) body = '<u>' + body + '</u>';
    if (run.italic) body = '<em>' + body + '</em>';
    if (run.bold) body = '<strong>' + body + '</strong>';
    if (run.highlight) body = '<mark data-tone="' + escaped(run.highlight) + '">' + body + '</mark>';
    if (run.link && /^(?:https?:\/\/|mailto:|tel:)/i.test(run.link)) body = '<a href="' + escaped(run.link) + '">' + body + '</a>';
    return body;
  }).join('');
}

const linesHtml = (block: JinshuBlock): string => linesOf([block]).map(line => '<p>' + inlineHtml(line) + '</p>').join('');

/** Only what is on screen goes out: a `data-jinshu-block` names the kind, for a paste on another page. */
const blocksHtml = (blocks: readonly JinshuBlock[]): string => blocks.map(block => {
  switch (block.type) {
    case 'paragraph': return '<p>' + inlineHtml(block.runs) + '</p>';
    case 'heading': return '<h' + block.level + '>' + inlineHtml(block.runs) + '</h' + block.level + '>';
    case 'quote': return '<blockquote>' + blocksHtml(block.blocks) + '</blockquote>';
    case 'code': {
      const language = block.language ? ' class="language-' + escaped(block.language) + '"' : '';
      return '<pre><code' + language + '>' + escaped(block.code) + '</code></pre>';
    }
    case 'math': return '<p class="math-block" data-latex="' + escaped(block.latex) + '">$$' + escaped(block.latex) + '$$</p>';
    case 'divider': return '<hr>';
    case 'columns': return '<div data-jinshu-block="columns">' + block.columns.map(column => '<div>' + blocksHtml(column.blocks) + '</div>').join('') + '</div>';
    case 'details':
    case 'callout': {
      const title = block.type === 'details' ? block.summary : block.title ?? [];
      const tone = block.type === 'callout' ? ' data-tone="' + escaped(block.tone) + '"' : '';
      return '<div data-jinshu-block="' + block.type + '"' + tone + '>' + (title.length ? '<p data-jinshu-title><strong>' + inlineHtml(title) + '</strong></p>' : '') + blocksHtml(block.blocks) + '</div>';
    }
    case 'image': {
      if (!/^https?:\/\//i.test(block.src)) return linesHtml(block);
      const caption = block.caption?.length ? '<figcaption>' + inlineHtml(block.caption) + '</figcaption>' : '';
      return '<figure><img src="' + escaped(block.src) + '" alt="' + escaped(block.alt ?? '') + '">' + caption + '</figure>';
    }
    case 'list': {
      const tag = block.style === 'ordered' ? 'ol' : 'ul';
      const items = block.items.map(item => {
        const box = block.style === 'task' ? '<input type="checkbox" disabled' + (item.checked ? ' checked' : '') + '> ' : '';
        return '<li>' + box + inlineHtml(item.runs) + blocksHtml(item.blocks ?? []) + '</li>';
      });
      const start = block.start === undefined ? '' : ' start="' + block.start + '"';
      return '<' + tag + start + '>' + items.join('') + '</' + tag + '>';
    }
    case 'table': return '<table>' + block.rows.map((row, index) => {
      const tag = !index && block.headerRow ? 'th' : 'td';
      return '<tr>' + row.cells.map(cell => '<' + tag + '>' + inlineHtml(cell.runs) + '</' + tag + '>').join('') + '</tr>';
    }).join('') + '</table>';
    default: return linesHtml(block);
  }
}).join('');

/** Keep the original before calling copy, since Paste can arrive before its promise settles. */
export function prepareCopy(blocks: readonly JinshuBlock[], selection?: string) {
  const text = selection ?? clipText(blocks);
  if (text === null || !fitsCopy(text)) return null;
  const id = newBlockId('clip');
  const inline = selection !== undefined && blocks[0].type === 'paragraph';
  const tag = inline ? 'span' : 'div';
  const body = inline && blocks[0].type === 'paragraph' ? inlineHtml(blocks[0].runs) : blocksHtml(blocks);
  const html = '<' + tag + ' data-jinshu-copy="' + id + '">' + body + '</' + tag + '>';
  if (!fitsCopy(html)) return null;
  const entry = { id, blocks, text, isCut: false };
  kept.set(id, entry);
  if (kept.size > 64) kept.delete(kept.keys().next().value!);
  return { content: { text, html }, entry, discard: () => kept.delete(id) };
}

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
  length = 0;
  for (let from = 0, to = 1; from < blocks.length; from = to, to = from + 1) {
    // Lists one after another are told apart by their markers, so they are written together.
    while (blocks[from].type === 'list' && to < blocks.length && (blocks[to].type === 'list' || textLength(blocks[to]) === 0)) to++;
    const text = markdownOf(blocks.slice(from, to));
    if (text !== '') parts.push(text);
    if ((length += text.length) > COPY_BYTES) return null;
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
