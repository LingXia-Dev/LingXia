import { type DrawingOp, applyOps, opsBetween } from '../schema/ops';
import { sayingAsRead } from '../schema/originals';
import { filesShown } from '../schema/parse';
import type { Drawing, DrawingElement } from '../schema/types';
import { MOST_BYTES, bytesOf } from './messages';

/** Of an op, around what it adds. */
const OP_BYTES = 200;

/** All that makes one drawing the other. */
function allBetween(from: Drawing, to: Drawing): readonly DrawingOp[] {
  // A picture that nothing shows any more is not worth its way, and may be the one that is too large for it.
  const files = Object.fromEntries(Object.entries(filesShown(to)).filter(([id]) => !from.files[id]));
  const { viewBackgroundColor: color } = to.appState;
  return sayingAsRead([
    ...(Object.keys(files).length ? [{ op: 'add-files', files } as const] : []),
    ...opsBetween(from, to.elements),
    ...(color === from.appState.viewBackgroundColor ? [] : [{ op: 'background', color } as const]),
  ], from, to);
}

/** How often one thing is handed over for the same drawing: more than once, as what refers to something that comes later is mended by it. */
const MOST_TIMES = 3;

type File = Extract<DrawingOp, { readonly op: 'add-files' }>['files'][string];
/** One thing that is handed over whole, and what it is remembered by. */
interface Item {
  readonly name: string;
  readonly op: DrawingOp;
  readonly value: DrawingElement | readonly [string, File] | readonly [string, string] | null;
}
const itemsOf = (op: DrawingOp): readonly Item[] => {
  if (op.op === 'add') return op.elements.map(value => ({ name: `add ${value.id}`, op, value }));
  if (op.op === 'add-files') return Object.entries(op.files).map(value => ({ name: `file ${value[0]}`, op, value }));
  if (op.op === 'delete') return op.ids.map(id => ({ name: `delete ${id}`, op, value: [id, op.wordsBefore?.[id] ?? ''] }));
  return [{ name: op.op === 'update' ? `update ${op.id}` : op.op === 'background' ? op.op : `${op.op} ${op.ids.join()}`, op, value: null }];
};
/** What was added is there before anything that is put in it or attached to it. */
const EARLY = ['delete', 'add-files', 'add'];
const byNeed = (ops: readonly DrawingOp[]) => [...ops.filter(({ op }) => EARLY.includes(op)), ...ops.filter(({ op }) => !EARLY.includes(op))];

export interface Part {
  readonly ops: readonly DrawingOp[];
  /** The drawing where they are applied. */
  readonly drawing: Drawing;
  /** More has to follow. */
  readonly hasMore: boolean;
}

/** Hands one drawing over to whoever has another, a part after the other. */
export interface Passing {
  /** What to hand over next: null once the other one is there, 'too-large' when only what no call can hold is left, and 'stuck' when what is left does not become what it is to be. It ends whatever the drawings are. */
  next(from: Drawing, to: Drawing): Part | null | 'too-large' | 'stuck';
}

export function passing(): Passing {
  let target: Drawing | null = null;
  const times = new Map<string, number>();
  return {
    next(from, to) {
      if (from === to) return null;
      if (target !== to) times.clear();
      target = to;
      for (;;) {
        const between = allBetween(from, to);
        if (!between.length) return null;
        const isWhole = bytesOf(between) <= MOST_BYTES && !times.size;
        const all = (isWhole ? between : byNeed(between)).flatMap(itemsOf);
        const left = all.filter(({ name }) => (times.get(name) ?? 0) < MOST_TIMES);
        const fits = left.filter(({ op, value }) => bytesOf(value ?? op) <= MOST_BYTES - OP_BYTES);
        if (!fits.length) return left.length ? 'too-large' : all.some(({ op, value }) => bytesOf(value ?? op) > MOST_BYTES - OP_BYTES) ? 'too-large' : 'stuck';
        const part = isWhole ? fits : fitting(fits);
        for (const { name } of part) times.set(name, (times.get(name) ?? 0) + 1);
        const ops = isWhole ? between : opsOf(part);
        const { drawing } = applyOps(from, ops, { lenient: true });
        // What changes nothing is not worth a call.
        if (drawing !== from) return { ops, drawing, hasMore: part.length < left.length };
      }
    },
  };
}

/** The first of them, as many as one call of a page's action holds. */
function fitting(items: readonly Item[]): readonly Item[] {
  let room = MOST_BYTES;
  let last: DrawingOp | null = null;
  const end = items.findIndex(({ op, value }) => {
    room -= bytesOf(value ?? op) + 1 + (op === last ? 0 : OP_BYTES);
    last = op;
    return room < 0;
  });
  return end < 0 ? items : items.slice(0, Math.max(1, end));
}

/** The ops again, each with those of its things that go along. */
const opsOf = (items: readonly Item[]): DrawingOp[] =>
  [...new Set(items.map(({ op }) => op))].map(op => {
    const some = items.filter(item => item.op === op).map(({ value }) => value);
    if (op.op === 'delete') {
      const ids = (some as [string, string][]).map(([id]) => id);
      return { ...op, ids, ...(op.wordsBefore ? { wordsBefore: Object.fromEntries(Object.entries(op.wordsBefore).filter(([id]) => ids.includes(id))) } : {}) };
    }
    return op.op === 'add' ? { ...op, elements: some as DrawingElement[] } : op.op === 'add-files' ? { ...op, files: Object.fromEntries(some as [string, File][]) } : op;
  });
