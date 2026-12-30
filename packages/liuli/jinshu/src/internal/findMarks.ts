/** A found block as the reader draws it: every match tinted, the current one apart. */
import { isInlineRun } from '../schema/helpers';
import { splitInlinesAt } from '../schema/ops';
import type { EditField, Inline, JinshuBlock, TextTarget } from '../schema/types';
import { markCurrent, type FindHit } from './textTools';

/** The most matches tinted in one text: past it, those around the current one. */
const MARKS_PER_TEXT = 60;

const keyOf = ({ blockId, field }: TextTarget) => `${blockId}|${typeof field === 'object' ? field.cell.join('|') : field ?? ''}`;

function markedRuns(runs: readonly Inline[], hits: readonly FindHit[], current: FindHit | undefined): readonly Inline[] {
  const at = Math.max(0, current ? hits.indexOf(current) : 0);
  const from = Math.max(0, Math.min(at - MARKS_PER_TEXT / 2, hits.length - MARKS_PER_TEXT));
  const out: Inline[] = [];
  let rest = runs;
  let passed = 0;
  for (const hit of hits.slice(from, from + MARKS_PER_TEXT)) {
    const [before, tail] = splitInlinesAt(rest, hit.from - passed);
    const [inside, after] = splitInlinesAt(tail, hit.to - hit.from);
    out.push(...before, ...inside.map(item => (hit === current ? markCurrent(item) : isInlineRun(item) ? { ...item, highlight: 'warning' as const } : item)));
    rest = after;
    passed = hit.to;
  }
  return [...out, ...rest];
}

const cache = new WeakMap<JinshuBlock, { readonly hits: readonly FindHit[]; readonly current: FindHit | undefined; readonly made: JinshuBlock }>();

/** `block` with `hits`, all of them in it, tinted; the same object while neither they nor `current` change. */
export function markedBlock(block: JinshuBlock, hits: readonly FindHit[], current: FindHit | undefined): JinshuBlock {
  const known = cache.get(block);
  if (known?.hits === hits && known.current === current) return known.made;
  const byText = new Map<string, FindHit[]>();
  for (const hit of hits) {
    const key = keyOf(hit.field.target);
    const held = byText.get(key);
    if (held) held.push(hit);
    else byText.set(key, [hit]);
  }
  const mark = <T extends readonly Inline[] | undefined>(blockId: string, runs: T, field?: EditField): T => {
    const found = runs && byText.get(keyOf({ blockId, field }));
    return found ? (markedRuns(runs, found, current) as unknown as T) : runs;
  };
  const visit = (blk: JinshuBlock): JinshuBlock => {
    switch (blk.type) {
      case 'paragraph':
      case 'heading':
        return { ...blk, runs: mark(blk.id, blk.runs) };
      case 'list':
        return { ...blk, items: blk.items.map(item => ({ ...item, runs: mark(item.id, item.runs), ...(item.blocks ? { blocks: item.blocks.map(visit) } : {}) })) };
      case 'table':
        return { ...blk, rows: blk.rows.map(row => ({ ...row, cells: row.cells.map((cell, col) => ({ ...cell, runs: mark(blk.id, cell.runs, { cell: [row.id, col] }) })) })) };
      case 'callout':
        return { ...blk, ...(blk.title ? { title: mark(blk.id, blk.title, 'title') } : {}), blocks: blk.blocks.map(visit) };
      case 'quote':
        return { ...blk, blocks: blk.blocks.map(visit) };
      case 'details':
        return { ...blk, summary: mark(blk.id, blk.summary, 'summary'), blocks: blk.blocks.map(visit) };
      case 'columns':
        return { ...blk, columns: blk.columns.map(column => ({ ...column, blocks: column.blocks.map(visit) })) };
      case 'image':
      case 'video':
        return blk.caption ? { ...blk, caption: mark(blk.id, blk.caption, 'caption') } : blk;
      case 'code': {
        // Code holds no marks; the current match's line is lit.
        const own = current && byText.get(keyOf({ blockId: blk.id, field: 'code' }))?.includes(current);
        return own ? { ...blk, highlightLines: [blk.code.slice(0, current.from).split('\n').length] } : blk;
      }
      default:
        return blk;
    }
  };
  const made = visit(block);
  cache.set(block, { hits, current, made });
  return made;
}

/** The toggles in `block` that `id` lies in the folded part of, added to `out`; whether it is in `block`. */
export function togglesAround(block: JinshuBlock, id: string, out: Set<string>): boolean {
  if (block.id === id) return true;
  const isIn = (blocks: readonly JinshuBlock[]) => blocks.some(child => togglesAround(child, id, out));
  switch (block.type) {
    case 'list':
      return block.items.some(item => item.id === id || isIn(item.blocks ?? []));
    case 'table':
      return block.rows.some(row => row.id === id);
    case 'columns':
      return block.columns.some(column => isIn(column.blocks));
    case 'quote':
    case 'callout':
      return isIn(block.blocks);
    case 'details': {
      const holds = isIn(block.blocks);
      if (holds) out.add(block.id);
      return holds;
    }
    default:
      return false;
  }
}

/** Whether `id` lies in the folded part of a toggle in `block`. */
export function isInToggle(block: JinshuBlock, id: string): boolean {
  const around = new Set<string>();
  return togglesAround(block, id, around) && around.size > 0;
}
