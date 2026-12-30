/** What a suggestion comes to. */
import type { AnyJinshuOp, JinshuDocument, Suggestion } from './types.ts';

const known = new WeakMap<Suggestion['changes'], readonly AnyJinshuOp[]>();
/** The ops a suggestion comes to. */
export function opsOf({ changes }: Suggestion): readonly AnyJinshuOp[] {
  let ops = known.get(changes);
  if (!ops) known.set(changes, (ops = changes.length === 1 ? changes[0].ops : changes.flatMap(change => change.ops)));
  return ops;
}

export type Rewording = Extract<AnyJinshuOp, { readonly op: 'text' }>;
/** The one place a suggestion rewords, where that is all it does. */
export function rewordingIn(s: Suggestion): Rewording | undefined {
  const [op, ...others] = opsOf(s);
  return op?.op === 'text' && others.length === 0 ? op : undefined;
}

/** The document its places count in: the part it was made for while it is outdated, else `doc`. */
export const madeOn = <T extends JinshuDocument | null>(s: Suggestion, doc: T): JinshuDocument | T => (s.status === 'outdated' ? s.madeFor : doc);
