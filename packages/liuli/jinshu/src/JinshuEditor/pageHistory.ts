/** Undo and redo of a document the page holds itself; with a channel the source keeps the history. */
import { opsBetween } from '../internal/opsBetween';
import { normalizeDocument } from '../schema/validate';
import { isSame } from '../schema/same';
import type { AnyJinshuOp, JinshuDocument } from '../schema/types';

export { opsBetween };

/** The most steps kept. */
const MOST_STEPS = 200;

/** One edit: the document before and after it. */
export interface PageStep {
  readonly before: JinshuDocument;
  readonly after: JinshuDocument;
}

export interface PageHistory {
  readonly done: readonly PageStep[];
  readonly undone: readonly PageStep[];
}

export const NO_HISTORY: PageHistory = { done: [], undone: [] };

/** `goesOn` when the step is more of what the last one typed. */
export function withStep({ done }: PageHistory, step: PageStep, goesOn = false): PageHistory {
  const last = done[done.length - 1];
  return goesOn && last?.after === step.before ? { done: [...done.slice(0, -1), { before: last.before, after: step.after }], undone: [] } : { done: [...done.slice(1 - MOST_STEPS), step], undone: [] };
}

/** The ops that take `from` back to `to` in `cur`, or null when what they touch changed since. */
export function stepOps(cur: JinshuDocument, from: JinshuDocument, to: JinshuDocument): AnyJinshuOp[] | null {
  // The first edit also normalizes the page's input, including untouched blocks.
  const unchanged = cur === from;
  from = normalizeDocument(from);
  to = normalizeDocument(to);
  const changes = opsBetween(from, to);
  // A rejoined list needs the ids of the items leaving the other half.
  const ops = changes.some(op => op.op === 'replace')
    ? [...changes.filter(op => op.op === 'delete'), ...changes.filter(op => op.op !== 'delete')]
    : changes;
  if (unchanged) return ops;
  cur = normalizeDocument(cur);
  const now = new Map(cur.blocks.map(b => [b.id, b]));
  const then = new Map(from.blocks.map(b => [b.id, b]));
  const moved = new Set<string>();
  for (const op of ops) {
    if (op.op === 'move' || op.op === 'delete') moved.add(op.id);
    if (op.op === 'insert' && op.blocks?.some(block => block.id && now.has(block.id))) return null;
    if (op.op === 'set-meta' && op.meta && !isSame(cur.meta, from.meta)) return null;
    if (op.op === 'set-meta' && 'title' in op && op.title !== undefined && (cur.title ?? '') !== (from.title ?? '')) return null;
    if ('id' in op && typeof op.id === 'string' && (op.op === 'move' ? !now.has(op.id) : !isSame(now.get(op.id), then.get(op.id)))) return null;
  }
  // Place each run between its surviving neighbors. Keep later ops anchored to the run itself.
  const fixed = cur.blocks.filter(b => !moved.has(b.id));
  const positions = new Map(fixed.map((b, i) => [b.id, i]));
  for (const op of ops) {
    if (op.op !== 'move') continue;
    const inFrom = from.blocks.filter(b => b.id === op.id || positions.has(b.id)).map(b => b.id);
    const inCur = cur.blocks.filter(b => b.id === op.id || (then.has(b.id) && positions.has(b.id))).map(b => b.id);
    if (!isSame(inFrom, inCur)) return null;
  }
  const target = new Map(to.blocks.map((b, i) => [b.id, i]));
  for (const [i, op] of ops.entries()) {
    if (op.op !== 'insert' && op.op !== 'move') continue;
    const left = (op.op === 'insert' ? op.at : op.to).after;
    if (left && (!then.has(left) || moved.has(left))) continue;
    const start = left ? target.get(left)! + 1 : 0;
    let end = start;
    while (end < to.blocks.length && (!then.has(to.blocks[end].id) || moved.has(to.blocks[end].id))) end++;
    const next = to.blocks[end]?.id;
    const right = positions.has(next) ? next : undefined;
    const before = left && positions.has(left) ? left : undefined;
    if (before && right && positions.get(before)! + 1 !== positions.get(right)) return null;
    if (!before && !right && (left || next || fixed.length)) return null;
    if (!before && right) {
      const place = { before: right };
      ops[i] = op.op === 'insert' ? { ...op, at: place } : { ...op, to: place };
    }
  }
  return ops;
}
