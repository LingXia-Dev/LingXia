/**
 * Text that came with nothing but its characters: whether it is Markdown, and its blocks.
 */
import { paragraph } from './helpers.ts';
import { parseInlines } from './inlineMarkdown.ts';
import { PASTED_FRONT_RE, linkedBlocks, readBlocks, readMarkdown, withDollarMath } from './markdown.ts';
import { wordsMissing, writtenText } from './pastedWords.ts';
import type { Inline, JinshuBlock, JinshuFormat } from './types.ts';

const FENCE_RE = /^ {0,3}(?:```|~~~)/;
const ITEM_RE = /^\s*(?:[-*+]|\d{1,9}[.)])\s+\S/;
const TASK_RE = /^\s*[-*+]\s+\[[ xX]\]\s/;
const TABLE_RULE_RE = /^\s*\|?\s*:?-+:?\s*(?:\|\s*:?-+:?\s*)+\|?\s*$/;
const MARKS_RE = /(?:^|[^\w*])\*\*[^\s*](?:[^*\n]*[^\s*])?\*\*(?![\w*])|(?:!\[\]|\[[^\]\n]+\])\([^\s)]+[^)\n]*\)|~~\S[^~\n]*~~|(?:^|[^`])`[^`\n]+`(?!`)/m;

/** Whether `text` was written as Markdown: it has a construct of it that text and code do not have by chance. */
export function looksLikeMarkdown(text: string): boolean {
  const lines = text.split('\n');
  const isBlank = (line: string | undefined) => line === undefined || line.trim() === '';
  if (lines.some(line => FENCE_RE.test(line) || TASK_RE.test(line) || /^ {0,3}> ?\S/.test(line) || /^\s*\$\$/.test(line))) return true;
  if (lines.some((line, i) => i > 0 && TABLE_RULE_RE.test(line) && lines[i - 1].includes('|'))) return true;
  if (withDollarMath(text) !== text || PASTED_FRONT_RE.test(text)) return true;
  if (lines.some(line => /(?:[;{}]|\):)\s*$/.test(line))) return false;
  // Comments in a script start as headings do, with the next line at once below them.
  const titles = lines.flatMap((line, i) => (/^#\s+\S/.test(line) ? [i] : []));
  if (lines.some(line => /^#{2,6}\s+\S/.test(line)) || (titles.length > 0 && (titles.length === 1 || titles.some(i => isBlank(lines[i + 1]))))) return true;
  return lines.filter(line => ITEM_RE.test(line)).length > 1 || MARKS_RE.test(text);
}

/** A line's words as they are, its addresses as links. */
const linked = (line: string): Inline[] =>
  line.split(/(https?:\/\/[^\s<>"'“”‘’]+)/).flatMap((part, i): Inline[] => (i % 2 === 1 ? parseInlines(part, { dialect: 'markdown', strict: true }) : part ? [{ text: part }] : []));

/** The paragraphs of `text`, split at empty lines, with every line break and indent it has. */
export function plainBlocks(text: string, options?: { readonly links?: boolean }): JinshuBlock[] {
  const parts = text.replace(/\r\n?/g, '\n').split(/\n(?:[ \t]*\n)+/).map(part => part.replace(/^\n+|\s+$/g, ''));
  return parts
    .filter(part => part.trim() !== '')
    .map(part => paragraph(part.split('\n').flatMap((line, i): Inline[] => [...(i > 0 ? [{ break: true } as Inline] : []), ...(options?.links ? linked(line) : line ? [{ text: line }] : [])])));
}

/** Pasted text as blocks: as Markdown where it is that and all its words come through, else as it stands. */
export function pastedTextToBlocks(text: string, options?: { readonly format?: JinshuFormat; readonly markdown?: boolean }): JinshuBlock[] {
  const source = text.replace(/\r\n?/g, '\n');
  const read = options?.markdown ? readBlocks(source, options) : looksLikeMarkdown(source) ? readMarkdown(source, { format: options?.format, paste: true }) : [];
  return read.length > 0 && wordsMissing(writtenText(source), read).length === 0 ? linkedBlocks(read) : plainBlocks(source, { links: true });
}
