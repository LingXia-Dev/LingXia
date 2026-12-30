/** What items of a list become when they turn into another kind of block. */
import { callout, newBlockId, quote } from '../schema/helpers';
import { applyOps } from '../schema/ops';
import type { CodeBlock, JinshuBlock, JinshuDocument, JinshuFormat, ListItem, ListStyle, ParagraphBlock } from '../schema/types';
import { turnIntoOp } from './kinds';
import { listOf } from './listTree';

const STYLES: ReadonlySet<string> = new Set<ListStyle>(['bullet', 'ordered', 'task']);
export const isListKind = (kind: string): kind is ListStyle => STYLES.has(kind);

/**
 * `items` as blocks of `kind`, the best way first; each brings the blocks it holds along. None when marks of the words or a
 * tick would be lost.
 */
export function itemsAs(items: readonly ListItem[], kind: string, format: JinshuFormat): readonly (readonly JinshuBlock[])[] {
  if (kind !== 'task' && items.some(item => item.checked)) return [];
  if (isListKind(kind)) return [[listOf(items, kind)]];
  const texts = items.map(({ id, runs }): ParagraphBlock => ({ id, type: 'paragraph', runs }));
  const held = items.map(item => item.blocks ?? []);
  if (kind === 'quote' || kind === 'callout') {
    const around = (blocks: readonly JinshuBlock[]) => (kind === 'quote' ? quote([...blocks], { id: newBlockId('q') }) : callout('info', [...blocks], { id: newBlockId('c') }));
    const all = texts.flatMap((text, at) => [text, ...held[at]]);
    return held.every(blocks => blocks.length === 0) ? [[around(all)]] : [[around(all)], texts.flatMap((text, at) => [around([text]), ...held[at]])];
  }
  const made: JinshuBlock[] = [];
  for (const text of texts) {
    const op = turnIntoOp(text, kind);
    const result = kind === 'paragraph' || !op ? null : applyOps({ version: 1, blocks: [text] } as unknown as JinshuDocument, [op], { format });
    if (result?.problems.some(problem => problem.severity === 'error')) return [];
    made.push(result ? result.doc.blocks[0] : text);
  }
  if (kind === 'code' && held.every(blocks => blocks.length === 0)) return [[{ ...(made[0] as CodeBlock), code: made.map(block => (block as CodeBlock).code).join('\n') }]];
  return [made.flatMap((block, at) => [block, ...held[at]])];
}
