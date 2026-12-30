import { sideOf } from '../schema/helpers.ts';
import type { AnyJinshuOp, TextTarget } from '../schema/types.ts';

/** One name for each field that holds text. */
export const fieldNameOf = ({ blockId, field }: TextTarget): string => JSON.stringify([blockId, field ?? null]);

type Range = { readonly from: number; readonly to: number };

/** Whether two edits of one field are for the same place: they write over a common letter, or put something in at one point. Two that only touch are not. */
export const isSamePlace = (a: Range, b: Range): boolean => (a.from < b.to && b.from < a.to) || (a.from === a.to && b.from === b.to && a.from === b.from);

/** The one field all `ops` write text in; undefined where they do more. */
export function fieldOf(ops: readonly AnyJinshuOp[]): string | undefined {
  const [first, ...others] = ops.map(op => (op.op === 'text' ? fieldNameOf(op.target) : undefined));
  return others.every(name => name === first) ? first : undefined;
}

/** The ids an op works on; for an insert, the block it goes beside. */
export function extractOpTargetIds(op: AnyJinshuOp): string[] {
  switch (op.op) {
    case 'replace':
    case 'edit':
    case 'update':
    case 'table-row':
    case 'table-column':
    case 'delete':
    case 'move':
    case 'split':
    case 'merge':
    case 'set-type':
      return [op.id];
    case 'text':
    case 'mark':
      return [op.target.blockId];
    case 'insert': {
      const id = sideOf(op.at)?.id;
      return id === undefined || id === 'doc' ? [] : [id];
    }
    default:
      return [];
  }
}

/** Whether `written` has what `typed` would write, or leaves no place for it: a tick or a move of the same block does not. */
export function writesOver(written: AnyJinshuOp, typed: AnyJinshuOp): boolean {
  if (typed.op === 'set-meta') return written.op === 'set-meta';
  if (['insert', 'move', 'set-type', 'mark'].includes(written.op)) return false;
  const ids = extractOpTargetIds(written);
  if (!extractOpTargetIds(typed).some(id => ids.includes(id))) return false;
  if (written.op === 'update') return typed.op === 'update' && Object.keys(typed.attributes).every(key => key in written.attributes);
  if (written.op === 'text' && typed.op === 'text') return fieldNameOf(written.target) === fieldNameOf(typed.target);
  return true;
}
