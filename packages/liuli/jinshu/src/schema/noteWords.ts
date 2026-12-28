/** The words of Jinshu's own steps: a key of its catalog that goes with an op, a step or a suggestion, worded when drawn. */
import type { AnyJinshuOp } from './types.ts';

export interface NoteWord {
  readonly key: `@jinshu.note.${string}`;
  readonly args?: Readonly<Record<string, string | number>>;
}

export type Worded<T> = T & { readonly noteWord?: NoteWord };
export type WordedOp = Worded<AnyJinshuOp>;

export const noteWordOf = (item: object): NoteWord | undefined => (item as Worded<object>).noteWord;
