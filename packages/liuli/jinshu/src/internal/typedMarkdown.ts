/** Markdown typed over a document: what it says, what that changes, and what keeps it out. For a document in a source and one a page holds alike. */
import { isBlank, readMarkdownDocument } from '../schema/markdown.ts';
import { checkMarkdownProfile } from '../schema/profile.ts';
import { isSame } from '../schema/same.ts';
import type { AnyJinshuOp, JinshuDocument, JinshuFormat, JinshuRegistry, Problem } from '../schema/types.ts';
import { isUnderSame } from '../source/losses.ts';
import { opsBetween } from './opsBetween.ts';

export type ReadMarkdown = ReturnType<typeof readMarkdownDocument>;

/** `text`, typed over `entered`. A JSON document's title went out as the leading heading; without one, a heading of the text stays in it. */
export const readTyped = (text: string, entered: JinshuDocument, format: JinshuFormat, registry?: JinshuRegistry): ReadMarkdown =>
  readMarkdownDocument(text, { registry, previous: entered, keepsTargets: true, ...(format === 'json' && entered.title ? { title: 'leading-heading' as const } : {}) });

const byIdIn = (doc: JinshuDocument) => new Map(doc.blocks.map(block => [block.id, block]));

/** The ops that bring `read`, typed over `entered`, into `now`. With `isForced`, a block others deleted comes back with the text that has it. */
export function typedOps(read: ReadMarkdown, entered: JinshuDocument, now: JinshuDocument, isForced: boolean): readonly AnyJinshuOp[] {
  const there = byIdIn(now);
  const over = isForced ? { ...entered, blocks: entered.blocks.filter(({ id }) => there.has(id)) } : entered;
  // Markdown has no line for an empty paragraph, so a text without one takes none out.
  const unseen = new Set(over.blocks.filter(isBlank).map(({ id }) => id));
  return opsBetween(over, read.doc).filter(op => !(op.op === 'delete' && unseen.has(op.id)));
}

/** Whether others changed in `now` what `ops`, made for `entered`, are about to change. */
function isStale(ops: readonly AnyJinshuOp[], entered: JinshuDocument, now: JinshuDocument): boolean {
  if (now === entered || ops.length === 0) return false;
  const [was, is] = [byIdIn(entered), byIdIn(now)];
  const made = new Set<string>();
  return ops.some(op => {
    if (op.op === 'set-meta') return op.title !== undefined ? (now.title ?? '') !== (entered.title ?? '') : !isSame(now.meta, entered.meta);
    if ('id' in op && !isSame(was.get(op.id), is.get(op.id))) return true;
    const place = op.op === 'replace' ? { op: 'insert' as const, at: { before: op.id }, blocks: [] } : op;
    if (!isUnderSame(place, entered, now, () => false)) return true;
    if (op.op === 'insert') for (const block of op.blocks ?? []) if (block.id) made.add(block.id);
    const at = op.op === 'insert' ? op.at : op.op === 'move' ? op.to : undefined;
    if (at?.start === 'doc') return now.blocks[0]?.id !== entered.blocks[0]?.id;
    return at?.after !== undefined && !is.has(at.after) && !made.has(at.after);
  });
}

/** Why typed text is not in the document. `stale`: others changed what it changes. `lossy`: something it says has no place there. */
export interface TypedStop {
  readonly reason: 'refused' | 'stale' | 'lossy';
  readonly problems: readonly Problem[];
}

/** What keeps `ops`, made of `read`, out of `now`, unless the person said to go on; `isExact` when the text is itself the file, where nothing it says is lost. */
export function stopFor(read: ReadMarkdown, ops: readonly AnyJinshuOp[], entered: JinshuDocument, now: JinshuDocument, isForced: boolean, isExact: boolean): TypedStop | undefined {
  const unread = read.problems.filter(problem => problem.severity === 'error');
  if (unread.length > 0) return { reason: 'refused', problems: unread };
  if (isForced) return undefined;
  if (isStale(ops, entered, now)) return { reason: 'stale', problems: [] };
  if (isExact) return undefined;
  // The text may have shown only a fallback for something the document holds.
  const problems = [...read.problems, ...checkMarkdownProfile(entered).filter(problem => problem.severity === 'error')];
  return problems.length > 0 ? { reason: 'lossy', problems } : undefined;
}

/** What the text stands for once `ops` made `before` into `after`: as the document has it, but for blocks it shows as they were before others changed them. */
export function standsFor(read: ReadMarkdown, ops: readonly AnyJinshuOp[], entered: JinshuDocument, before: JinshuDocument, after: JinshuDocument): JinshuDocument {
  const [was, there, is] = [entered, before, after].map(byIdIn);
  const written = new Set(ops.flatMap(op => ('id' in op ? [op.id] : [])));
  const isOlder = (id: string) => !written.has(id) && was.has(id) && !isSame(was.get(id), there.get(id));
  return { ...read.doc, blocks: read.doc.blocks.map(block => (isOlder(block.id) ? block : (is.get(block.id) ?? block))) };
}
