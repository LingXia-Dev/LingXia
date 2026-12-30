/** From a place in a document's blocks to the same place in its Markdown source, and back. */
import type { TextSection } from './sections.ts';
import type { MarkdownOriginal } from '../schema/markdown.ts';
import type { BlockCaret, SourceCaret, SourcePlace } from '../source/wire.ts';

/** What Markdown writes on a line before its first word. */
const LEAD = /^(?:[ \t]+|#{1,6}[ \t]+|>[ \t]?|(?:[-*+]|\d+[.)])[ \t]+(?:\[[ xX]\][ \t]+)?|\|[ \t]*)*/;
const OPENING = /^[ \t]*(?:`{3,}|~{3,}|\$\$)[^\n]*\n/;
export const leadOf = (line: string): string => LEAD.exec(line)![0];

/** How often `words` stands in `text`. */
export function timesIn(text: string, words: string): number {
  return words === '' ? 0 : text.split(words).length - 1;
}

/** Where `at` is in `sections`; the block's end when its words are written otherwise there, undefined when the block is not in it. */
export function caretInSource(sections: readonly TextSection[], source: MarkdownOriginal, at: BlockCaret): SourceCaret | undefined {
  const part = source.segments.find(segment => segment.ids.includes(at.id));
  if (!part) return undefined;
  const text = source.text.slice(part.start, part.end);
  const pieces = text.split(at.words);
  const inText = at.words === '' ? (OPENING.exec(text) ?? LEAD.exec(text)!)[0].length
    : pieces.length > at.nth + 1 ? pieces.slice(0, at.nth + 1).join(at.words).length + at.offset
    : text.length;
  let offset = part.start + inText;
  for (const { id, text: held, glue } of sections) {
    if (offset < held.length + glue.length || (offset === held.length && glue === '')) return { section: id, offset: Math.min(offset, held.length) };
    offset -= held.length + glue.length;
  }
  return undefined;
}

/** The block the caret is in, or the one above it on a line between two; undefined when there is none. */
export function placeInSource(sections: readonly TextSection[], source: MarkdownOriginal, caret: SourceCaret): SourcePlace | undefined {
  const index = sections.findIndex(section => section.id === caret.section);
  if (index < 0) return undefined;
  const at = sections.slice(0, index).reduce((sum, { text, glue }) => sum + text.length + glue.length, 0) + Math.min(caret.offset, sections[index].text.length);
  const parts = source.segments.filter(segment => segment.ids.length > 0);
  const part = parts.filter(segment => segment.start <= at).pop() ?? parts[0];
  if (!part) return undefined;
  const body = source.text.slice(part.start, part.end);
  const before = body.slice(0, Math.max(0, at - part.start)).split('\n');
  const row = before.length - 1;
  const lines = body.split('\n');
  const line = lines[row];
  const words = line.slice(leadOf(line).length);
  return { id: part.ids[0], row, column: before[row].length, line, nth: lines.slice(0, row).filter(each => each.slice(leadOf(each).length) === words).length };
}
