/** Whether two values, or two documents, say the same. */
import type { JinshuDocument } from './types.ts';

type Raw = Readonly<Record<string, unknown>>;

export const isSame = (a: unknown, b: unknown) => a === b || JSON.stringify(a) === JSON.stringify(b);

/** The same fields in any order. */
export const isAlike = (x: Raw, y: Raw) => Object.keys({ ...x, ...y }).every(name => isSame(x[name], y[name]));

/** Same content: blocks the two share are compared by identity, the rest by value. */
export function sameContent(a: JinshuDocument, b: JinshuDocument): boolean {
  if (a === b) return true;
  if (a.blocks.length !== b.blocks.length) return false;
  if (!isAlike({ ...a, blocks: 0, meta: 0 }, { ...b, blocks: 0, meta: 0 }) || !isAlike((a.meta ?? {}) as Raw, (b.meta ?? {}) as Raw)) return false;
  return a.blocks.every((block, i) => block === b.blocks[i] || JSON.stringify(block) === JSON.stringify(b.blocks[i]));
}
