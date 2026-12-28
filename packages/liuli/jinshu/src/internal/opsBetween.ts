import { isSame } from '../schema/same.ts';
import type { AnyJinshuOp, JinshuDocument, Position } from '../schema/types.ts';

/**
 * The ops that turn `prev` into `next`, block by block: an unchanged block is left alone, so an agent's
 * work elsewhere and the history stay as they were.
 */
export function opsBetween(prev: JinshuDocument, next: JinshuDocument): AnyJinshuOp[] {
  const ops: AnyJinshuOp[] = [];
  if ((next.title ?? '') !== (prev.title ?? '')) ops.push({ op: 'set-meta', title: next.title ?? '' });
  const frontMatter = (d: JinshuDocument) => (d.meta as { frontMatter?: unknown } | undefined)?.frontMatter;
  // `null` removes it: an absent value would not survive the channel.
  if (frontMatter(next) !== frontMatter(prev)) ops.push({ op: 'set-meta', meta: { frontMatter: frontMatter(next) ?? null } });
  const before = new Map(prev.blocks.map(b => [b.id, b]));
  const kept = new Set(next.blocks.map(b => b.id).filter(id => before.has(id)));
  const order = prev.blocks.map(b => b.id).filter(id => kept.has(id));
  let anchor: string | null = null;
  // `order` is walked with `next`: everything before `at` already stands where it belongs.
  let place = 0;
  for (const block of next.blocks) {
    const at: Position = anchor ? { after: anchor } : { start: 'doc' };
    const old = before.get(block.id);
    if (!old) ops.push({ op: 'insert', at, blocks: [block] });
    else {
      if (order[place] !== block.id) {
        ops.push({ op: 'move', id: block.id, to: at });
        order.splice(order.indexOf(block.id, place), 1);
        order.splice(place, 0, block.id);
      }
      place += 1;
      if (!isSame(old, block)) ops.push({ op: 'replace', id: block.id, blocks: [block] });
    }
    anchor = block.id;
  }
  // Deletes go last: emptying the document first would leave the blank paragraph it then gets.
  for (const b of prev.blocks) if (!kept.has(b.id)) ops.push({ op: 'delete', id: b.id });
  return ops;
}
