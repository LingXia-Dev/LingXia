/** Which ops of a suggestion only make sense together: what a person can answer apart from the rest. */
import { sideOf } from '../schema/helpers.ts';
import { holdingsOf, indexOf } from '../schema/holdings.ts';
import type { AnyJinshuOp, JinshuDocument } from '../schema/types.ts';

/** The ids of the blocks `value` holds, and of all in them. */
export function idsIn(value: unknown, out: string[] = []): string[] {
  if (Array.isArray(value)) for (const item of value) idsIn(item, out);
  else if (value && typeof value === 'object') {
    for (const [key, inner] of Object.entries(value)) {
      if (key === 'id' && typeof inner === 'string') out.push(inner);
      else if (key !== 'attributes') idsIn(inner, out);
    }
  }
  return out;
}

interface Leaning {
  /** What it changes, makes or takes away. */
  readonly about: readonly string[];
  /** Where it puts something: the place by name, and what that is beside or in. */
  readonly at?: { readonly name: string; readonly id: string; readonly isInside: boolean };
  /** `about` comes, goes or stands elsewhere after it. */
  readonly isPlacing: boolean;
  /** What is in `about` goes with it. */
  readonly isWhole: boolean;
}

function leaningOf(op: Exclude<AnyJinshuOp, { readonly op: 'rewrite' }>): Leaning {
  const made = 'blocks' in op && op.blocks ? idsIn(op.blocks) : [];
  const place = op.op === 'insert' ? op.at : op.op === 'move' ? op.to : undefined;
  const on = place && sideOf(place);
  const at = on && { name: `${on.side} ${on.id}`, id: on.id, isInside: on.side === 'start' || on.side === 'end' };
  const leaning = (about: readonly string[], isPlacing: boolean, isWhole = false): Leaning => ({ about, isPlacing, isWhole, ...(at ? { at } : {}) });
  switch (op.op) {
    case 'text':
    case 'mark':
      return leaning([op.target.blockId], false);
    case 'edit':
    case 'update':
    case 'table-row':
    case 'table-column':
      return leaning([op.id], false);
    case 'insert':
      return leaning(made, true);
    case 'move':
      return leaning([op.id], true);
    case 'split':
      return leaning([op.id, op.newId], true);
    case 'merge':
      return leaning(op.into === undefined ? [op.id] : [op.id, op.into], true);
    case 'set-type':
      return leaning(op.childId === undefined ? [op.id] : [op.id, op.childId], true, true);
    case 'delete':
    case 'replace':
      return leaning([op.id, ...made], true, true);
    case 'set-meta':
      return leaning([...(op.title === undefined ? [] : [' title']), ...(op.lang === undefined ? [] : [' lang']), ...Object.keys(op.meta ?? {}).map(name => ` meta ${name}`)], false);
  }
}

/**
 * `ops`, which fit `doc`, as changes that each stand by themselves: answered in any order, they come to what all of
 * them at once come to. Ops on one block are one change, as one edit of its words may be several ops.
 */
export function changesIn(ops: readonly AnyJinshuOp[], doc: JinshuDocument): readonly (readonly AnyJinshuOp[])[] {
  if (ops.length < 2 || ops.some(op => op.op === 'rewrite')) return [ops];
  const first = ops.map((_, index) => index);
  const headOf = (index: number): number => {
    while (first[index] !== index) index = first[index] = first[first[index]];
    return index;
  };
  const join = (a: number, b: number | undefined) => {
    if (b === undefined) return;
    const [one, other] = [headOf(a), headOf(b)];
    first[Math.max(one, other)] = Math.min(one, other);
  };
  const joinAll = (named: Map<string, number>, name: string, index: number) => {
    join(index, named.get(name));
    named.set(name, index);
  };
  const about = new Map<string, number>();
  const placing = new Map<string, number>();
  const whole = new Map<string, number>();
  const places = new Map<string, number>();
  const inside = new Map<string, number>();
  const all = ops.map(op => leaningOf(op as Exclude<AnyJinshuOp, { readonly op: 'rewrite' }>));
  all.forEach(({ about: ids, at, isPlacing, isWhole }, index) => {
    for (const id of ids) {
      joinAll(about, id, index);
      if (isPlacing) placing.set(id, index);
      if (isWhole) whole.set(id, index);
    }
    if (!at) return;
    joinAll(places, at.name, index);
    if (at.isInside && at.id !== 'doc') inside.set(at.id, index);
  });
  const parentOf = (id: string) => {
    const top = indexOf(doc).blockOf(id);
    return top && holdingsOf(top).parents.get(id);
  };
  const isBeside = (before: string, after: string) => {
    const at = doc.blocks.findIndex(block => block.id === after);
    return at > 0 && doc.blocks[at - 1].id === before;
  };
  all.forEach(({ about: ids, at, isPlacing }, index) => {
    if (at) join(index, placing.get(at.id));
    for (const id of at ? [...ids, at.id] : ids) {
      let over = parentOf(id);
      // A container that is to lose what it has may be given something first.
      if (isPlacing && over !== undefined && id !== at?.id) join(index, inside.get(over));
      for (; over !== undefined; over = parentOf(over)) join(index, whole.get(over));
    }
    // It needs what stands between the two gone or moved away.
    const op = ops[index];
    if (op.op === 'merge' && op.into !== undefined && !isBeside(op.into, op.id)) for (const other of placing.values()) join(index, other);
  });
  const changes = new Map<number, AnyJinshuOp[]>();
  ops.forEach((op, index) => {
    const head = headOf(index);
    if (head === index) changes.set(head, [op]);
    else changes.get(head)!.push(op);
  });
  return [...changes.values()];
}
