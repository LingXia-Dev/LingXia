import { plainText } from '../schema/helpers';
import { headOf } from '../internal/wholeText';
import type { JinshuBlock } from '../schema/types';

/** The first words of a block, or of what it holds; empty for one with none. */
export function firstText(block: JinshuBlock): string {
  const short = (text: string) => headOf(text.trim(), 200);
  const inside = (blocks: readonly JinshuBlock[]): string => {
    for (const child of blocks) {
      const text = firstText(child);
      if (text) return text;
    }
    return '';
  };
  switch (block.type) {
    case 'paragraph':
    case 'heading':
      return short(plainText(block.runs));
    case 'code':
      return short(block.code);
    case 'math':
      return short(block.latex);
    case 'list':
      return short(block.items.map(item => plainText(item.runs)).find(text => text.trim() !== '') ?? '');
    case 'table':
      return short((block.rows[0]?.cells ?? []).map(cell => plainText(cell.runs)).join(' · '));
    case 'quote':
      return inside(block.blocks);
    case 'callout':
      return short(plainText(block.title ?? [])) || inside(block.blocks);
    case 'details':
      return short(plainText(block.summary)) || inside(block.blocks);
    case 'columns':
      return inside(block.columns.flatMap(column => column.blocks));
    case 'image':
      return short(plainText(block.caption ?? []) || block.alt || '');
    case 'video':
      return short(plainText(block.caption ?? []));
    case 'audio':
      return short(block.title ?? '');
    case 'file':
      return short(block.name);
    default:
      return 'fallback' in block && typeof block.fallback === 'string' ? short(block.fallback) : '';
  }
}
