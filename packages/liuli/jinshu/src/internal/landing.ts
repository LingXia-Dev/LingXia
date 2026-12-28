import { reveal, type Local } from '@lingxia/view';
import { blockElementId } from '../nav';
import type { JinshuDocument } from '../schema/types';
import { codePartAt, codeParts, MANY_PARTS } from './codeParts';
import { isMany, type Screen } from './cost';
import type { RowAim } from './Rows';
import type { FindHit } from './textTools';
import { topLevelBlockId } from './topOwners';

interface TreeNode { readonly id?: string; readonly [children: string]: unknown }
const CHILDREN = ['blocks', 'items', 'rows', 'columns', 'transcript'] as const;

/** How the page was drawn: whether all of it is built, and whether its blocks are rows themselves. */
export interface Drawn { readonly screen: Screen; readonly isWhole: boolean; readonly isInRows?: boolean }

/** `id` and the ids of what holds it, from the inside out, and the innermost row on the way that may not be built. */
function wayTo(doc: JinshuDocument, id: string, { screen, isWhole, isInRows }: Drawn): { readonly path: readonly string[]; readonly row: string | undefined } {
  const top = topLevelBlockId(doc, id);
  const path: string[] = [];
  let row: string | undefined;
  const holds = (node: TreeNode): boolean => {
    let isHere = node.id === id;
    for (const key of CHILDREN) {
      if (isHere) break;
      const children = node[key] as readonly TreeNode[] | undefined;
      if (!Array.isArray(children)) continue;
      // A table's header row is always built, as columns are.
      const rows = (key === 'rows' && node.headerRow === true ? children.slice(1) : children) as unknown as Parameters<typeof isMany>[0];
      const isLong = key !== 'columns' && isMany(rows, screen, isWhole);
      const child = children.find(holds);
      if (!child) continue;
      isHere = true;
      if (isLong && (rows as readonly unknown[]).includes(child)) row ??= child.id;
    }
    if (isHere && node.id !== undefined) path.push(node.id);
    return isHere;
  };
  const block = doc.blocks.find(blk => blk.id === top);
  if (block && holds(block as unknown as TreeNode) && isInRows) row ??= block.id;
  return { path, row };
}

/** The element of one cell, which a table draws with it while a match in it is shown. */
export const cellElement = ([rowId, column]: readonly [string, number]) => `${rowId}#c${column}`;

/**
 * Brings the block, item, row or column `id` on screen, or `element` in it, through `aim` when a row on the way may
 * not be built yet.
 */
export function landOn(doc: JinshuDocument, scope: string, id: string, aim: Local<RowAim | null>, drawn: Drawn, element = id): void {
  const { path, row } = wayTo(doc, id, drawn);
  if (row === undefined) reveal(blockElementId(scope, element));
  else aim.set({ id: blockElementId(scope, element), path, row });
}

/** Brings a match on screen: its item, row, lines of code or block. */
export function landOnHit(doc: JinshuDocument, scope: string, { field: { target, text }, from }: FindHit, aim: Local<RowAim | null>, drawn: Drawn): void {
  const { blockId, field } = target;
  if (field === 'code') {
    const part = codePartAt(blockId, text, from);
    const { path, row } = wayTo(doc, blockId, drawn);
    const isLong = codeParts({ code: text }).parts.length >= MANY_PARTS;
    if (isLong || row !== undefined) aim.set({ id: blockElementId(scope, part), path: [part, ...path], row: isLong ? part : row! });
    else reveal(blockElementId(scope, part));
  } else if (typeof field === 'object') landOn(doc, scope, field.cell[0], aim, drawn, cellElement(field.cell));
  else landOn(doc, scope, blockId, aim, drawn);
}
