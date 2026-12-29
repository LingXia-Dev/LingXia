/** What a person typed that has no place in the document: told apart from what still fits, and turned into blocks they can take back. */
import { applyOps, JINSHU_DOC_VERSION, newBlockId, paragraph } from '../schema/internal.ts';
import { indexOf } from '../schema/holdings.ts';
import type { AnyJinshuOp, CheckOptions, Inline, JinshuBlock, JinshuDocument, JinshuFormat, JinshuRegistry, Problem } from '../schema/types.ts';
import type { Content } from './content.ts';
import { extractOpTargetIds } from './targets.ts';
import type { AsideReason } from './types.ts';

/** Words or a draft kept aside, as this source and the draft on the device hold them. */
export interface Aside {
  readonly id: string;
  readonly updatedAt: number;
  readonly reason: AsideReason | 'displaced';
  readonly content: Content;
  readonly problems: readonly Problem[];
  readonly blockId?: string;
  readonly typed?: string;
  /** How far the source that wrote it was with its edits. */
  readonly edits?: string | undefined;
}

/** The top-level blocks some ops are for, and the title when they change it, as they were when the ops were written. */
export interface TypedPlace {
  readonly title?: string;
  readonly blocks: readonly JinshuBlock[];
}

/** What the text in one page's open fields would write. */
export interface TypedText {
  readonly ops: readonly AnyJinshuOp[];
  /** Its place as it was, once someone else changed that: written there, it would cover their words. */
  readonly over?: TypedPlace;
}

const isSame = (a: unknown, b: unknown): boolean => a === b || JSON.stringify(a) === JSON.stringify(b);
const isTitled = (ops: readonly AnyJinshuOp[]) => ops.some(op => op.op === 'set-meta' && op.title !== undefined);

export function placeOf(doc: JinshuDocument, ops: readonly AnyJinshuOp[]): TypedPlace {
  const index = indexOf(doc);
  const blocks = new Set(ops.flatMap(extractOpTargetIds).flatMap(id => index.blockOf(id) ?? []));
  return { ...(isTitled(ops) ? { title: doc.title ?? '' } : {}), blocks: [...blocks] };
}

/** Which of the texts `typed` in several fields can go into `doc` together; the rest wrote where someone else changed the words, or where one before them does. */
export function sortTyped(typed: readonly TypedText[], doc: JinshuDocument): { readonly fits: readonly { readonly ops: readonly AnyJinshuOp[]; readonly place: TypedPlace }[]; readonly apart: readonly { readonly ops: readonly AnyJinshuOp[]; readonly place: TypedPlace }[] } {
  const taken = new Set<string>();
  const [fits, apart]: { ops: readonly AnyJinshuOp[]; place: TypedPlace }[][] = [[], []];
  for (const { ops, over } of typed) {
    const place = over ?? placeOf(doc, ops);
    const names = [...place.blocks.map(block => block.id), ...(place.title === undefined ? [] : [''])];
    (over || names.some(name => taken.has(name)) ? apart : fits).push({ ops, place });
    for (const name of names) taken.add(name);
  }
  return { fits, apart };
}

const NAMES = new Set(['op', 'id', 'blockId', 'newId', 'rowId', 'into', 'at', 'type', 'field', 'find', 'to', 'target', 'before', 'after', 'note', 'noteWord', 'action', 'style', 'tone', 'align']);

/** The words and files the ops bring. */
function wordsOf(value: unknown): string[] {
  if (typeof value === 'string') return value.trim() === '' ? [] : [value];
  if (Array.isArray(value)) return value.flatMap(wordsOf);
  if (value === null || typeof value !== 'object') return [];
  return Object.entries(value).flatMap(([name, inner]) => (NAMES.has(name) ? [] : wordsOf(inner)));
}

/**
 * The typed text as blocks: the blocks of its place as they would read with it, or its words alone where that cannot
 * be told. Null when the ops bring no words.
 */
export function typedBlocks(ops: readonly AnyJinshuOp[], over: TypedPlace | undefined, registry: JinshuRegistry, checks: CheckOptions & { readonly format: JinshuFormat }): { readonly blocks: readonly JinshuBlock[]; readonly after?: string } | null {
  if (wordsOf(ops).length === 0) return null;
  const last = over?.blocks[over.blocks.length - 1]?.id ?? ops.flatMap(extractOpTargetIds)[0];
  const after = last === undefined ? {} : { after: last };
  if (over && (over.blocks.length > 0 || over.title !== undefined)) {
    const was: JinshuDocument = { version: JINSHU_DOC_VERSION, ...(over.title ? { title: over.title } : {}), blocks: over.blocks.length > 0 ? over.blocks : [paragraph()] };
    const { doc, problems } = applyOps(was, ops, { ...checks, registry });
    if (problems.every(p => p.severity !== 'error')) {
      const blocks = doc.blocks.filter(block => !was.blocks.some(other => isSame(other, block)));
      if (over.title !== undefined && doc.title && doc.title !== over.title) blocks.unshift(paragraph(doc.title));
      if (blocks.length > 0) return { blocks, ...after };
    }
  }
  const blocks = ops.flatMap((op): readonly JinshuBlock[] => {
    if (op.op === 'insert' && op.blocks) return op.blocks as readonly JinshuBlock[];
    if (op.op === 'text') return op.insert.length > 0 ? [paragraph(op.insert as readonly Inline[])] : [];
    const words = wordsOf(op);
    return words.length > 0 ? [paragraph(words.join(' '))] : [];
  });
  return { blocks: blocks.map(block => (typeof block.id === 'string' ? block : { ...(block as JinshuBlock), id: newBlockId('p') })), ...after };
}
