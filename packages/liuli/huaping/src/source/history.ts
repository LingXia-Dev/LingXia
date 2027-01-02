import type { DrawingOp } from '../schema/ops.ts';
import { amountsToNothing } from './began.ts';
import type { Landed } from './source.ts';

/** Steps the person can take back, however many batches each came in. */
const LOG_STEPS = 200;
/** How many changed elements the steps hold among them: thousands moved at once take a megabyte or two each time. */
const LOG_ELEMENTS = 40_000;
/** So many steps are there whatever they hold. */
const LEAST_STEPS = 10;

const sizeOf = (op: DrawingOp) => ('elements' in op ? op.elements.length : 'ids' in op ? op.ids.length : 1);
const weightOf = ({ inverse }: Landed) => inverse.reduce((sum, op) => sum + sizeOf(op), 0);
export const stepOf = ({ batches: [batch] }: Pick<Landed, 'batches'>) => (batch.step === undefined ? batch.id : `${batch.origin.id} ${batch.step}`);

/** The last steps of the log, each with all of its batches. */
export function trimmed(log: Landed[]): Landed[] {
  const kept = new Set<string>();
  let weight = 0;
  for (let i = log.length - 1; i >= 0; i--) {
    const step = stepOf(log[i]);
    weight += weightOf(log[i]);
    if (!kept.has(step) && (kept.size >= LOG_STEPS || (weight > LOG_ELEMENTS && kept.size >= LEAST_STEPS))) return log.slice(i + 1);
    kept.add(step);
  }
  return log;
}

type Update = Extract<DrawingOp, { op: 'update' }>;
/** Changes of place or look alone: what says more, as of words, is told apart one by one. */
const areUpdates = (ops: readonly DrawingOp[]): ops is readonly Update[] => ops.every(op => op.op === 'update' && op.wordsBefore === undefined && op.asRead === undefined);
/** One update for each element, as if the second had gone on from the first: the last value is set, and the first is what it expects. */
function joinedUpdates(ops: readonly Update[]): Update[] {
  const all = new Map<string, Update>();
  for (const op of ops) {
    const first = all.get(op.id);
    all.set(op.id, first ? { ...first, set: { ...first.set, ...op.set }, ...(first.expect || op.expect ? { expect: { ...op.expect, ...first.expect } } : {}) } : op);
  }
  return [...all.values()];
}

/** A repeat of the last step, as of an arrow key held down, joined to it; null when it is more than a change of place or look. */
export function joined(last: Landed | undefined, next: Landed): Landed | null {
  if (!last || last.others !== next.others || stepOf(last) !== stepOf(next) || last.batches[0].origin.kind !== 'person' || last.answers || last.swap || last.isTakingBack) return null;
  if ([last, next].some(({ change: { was, is, hides } }) => was.size || is.size || hides.size)) return null;
  const [done, more] = [last.batches.flatMap(({ ops }) => ops), next.batches.flatMap(({ ops }) => ops)];
  if (!areUpdates(done) || !areUpdates(more) || !areUpdates(last.inverse) || !areUpdates(next.inverse)) return null;
  const inverse = joinedUpdates([...next.inverse, ...last.inverse]);
  // Apart, each still takes something back.
  if (amountsToNothing(inverse)) return null;
  const batches = [...last.batches, ...next.batches];
  return {
    ...next,
    batches: batches.map((batch, i) => ({ ...batch, ops: i ? [] : joinedUpdates([...done, ...more]) })),
    inverse,
    joints: new Map([...next.joints, ...last.joints]),
    change: { ...next.change, hidden: [...new Set([...last.change.hidden, ...next.change.hidden])], locked: [...new Set([...last.change.locked, ...next.change.locked])] },
  };
}
