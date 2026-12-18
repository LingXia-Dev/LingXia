/** The text fields a block shows, each with the text op target that edits it: what Find searches and what CJK spacing walks. */
import { inlinePlainProjection } from './ops.ts';
import type { Inline, JinshuBlock, TextTarget } from './types.ts';

/** A field the reader sees, with the text op target that edits it. */
export interface TextField {
  readonly target: TextTarget;
  readonly text: string;
  /** Absent for code and math, whose text carries no marks. */
  readonly runs?: readonly Inline[];
  /** Present on a display math block, whose LaTeX updates through `op: 'update'`. */
  readonly mathId?: string;
  readonly singleLine?: boolean;
  readonly tableCell?: boolean;
}
const textFieldCache = new WeakMap<JinshuBlock, readonly TextField[]>();

/** Every piece of text the reader sees in `block` and the blocks inside it, as Find searches it. */
export function textFields(block: JinshuBlock): readonly TextField[] {
  const hit = textFieldCache.get(block);
  if (hit) return hit;
  const out: TextField[] = [];
  const runs = (target: TextTarget, inlines: readonly Inline[] | undefined, extra?: { readonly singleLine?: boolean; readonly tableCell?: boolean }) => {
    if (inlines && inlines.length > 0) out.push({ target, text: inlinePlainProjection(inlines), runs: inlines, ...extra });
  };
  const visit = (blk: JinshuBlock) => {
    if (blk.type === 'paragraph' || blk.type === 'heading') runs({ blockId: blk.id }, blk.runs, blk.type === 'heading' ? { singleLine: true } : undefined);
    else if (blk.type === 'list') {
      for (const item of blk.items) {
        runs({ blockId: item.id }, item.runs);
        for (const child of item.blocks ?? []) visit(child);
      }
    } else if (blk.type === 'table') {
      for (const row of blk.rows) row.cells.forEach((cell, col) => runs({ blockId: blk.id, field: { cell: [row.id, col] } }, cell.runs, { tableCell: true }));
    } else if (blk.type === 'callout') {
      runs({ blockId: blk.id, field: 'title' }, blk.title, { singleLine: true });
      for (const child of blk.blocks) visit(child);
    } else if (blk.type === 'quote') {
      for (const child of blk.blocks) visit(child);
    } else if (blk.type === 'details') {
      runs({ blockId: blk.id, field: 'summary' }, blk.summary, { singleLine: true });
      for (const child of blk.blocks) visit(child);
    } else if (blk.type === 'columns') {
      for (const col of blk.columns) for (const child of col.blocks) visit(child);
    } else if (blk.type === 'image' || blk.type === 'video') {
      runs({ blockId: blk.id, field: 'caption' }, blk.caption);
    } else if (blk.type === 'audio') {
      for (const child of blk.transcript ?? []) visit(child);
    } else if (blk.type === 'code') {
      out.push({ target: { blockId: blk.id, field: 'code' }, text: blk.code });
    } else if (blk.type === 'math') {
      if (blk.latex) out.push({ target: { blockId: blk.id }, text: blk.latex, mathId: blk.id });
    } else if (blk.type.startsWith('x-')) {
      const ext = blk as { id: string; runs?: readonly Inline[]; blocks?: readonly JinshuBlock[] };
      if (ext.runs) runs({ blockId: ext.id }, ext.runs);
      for (const child of ext.blocks ?? []) visit(child);
    }
  };
  visit(block);
  textFieldCache.set(block, out);
  return out;
}
