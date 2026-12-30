/** A few of the words a history step wrote, took out or worked on, so that one step reads unlike the next. */
import { indexOf } from '../schema/holdings.ts';
import { textFields, type TextField } from '../schema/textFields.ts';
import { inlinePlainProjection } from '../schema/ops.ts';
import { headOf, sharedEnds, wholeAt } from './wholeText.ts';
import type { AnyJinshuOp, HistoryStepKind, HistoryStepWords, Inline, JinshuBlock, JinshuDocument, TextTarget } from '../schema/types.ts';
import type { NoteWord } from '../schema/noteWords.ts';

const MOST = 60;
/** Letters of a script that parts its words with spaces. */
const isLetter = (char: string | undefined): boolean => char !== undefined && /[\p{L}\p{N}]/u.test(char) && !/[\p{Script=Han}\p{Script=Hiragana}\p{Script=Katakana}\p{Script=Thai}]/u.test(char);

/** `text` on one line and cut, without what stands for a formula or a chip. */
function few(text: string): string {
  const line = text.slice(0, wholeAt(text, MOST * 8)).replace(/[\s\uFFFC]+/g, ' ').trim();
  return headOf(line, MOST + 1);
}
const say = (kind: HistoryStepKind, text: string | undefined): HistoryStepWords | undefined => {
  const said = few(text ?? '');
  return said ? { kind, text: said } : undefined;
};
const joined = (fields: readonly TextField[]): string => fields.map(field => field.text).join('\n');

/** The change of `before` at `from` to `to` into `now`, told by whole words. */
function changeWords(before: string, from: number, to: number, now: string): HistoryStepWords | undefined {
  const { head, tail } = sharedEnds(before.slice(from, to), now);
  now = now.slice(head, now.length - tail);
  [from, to] = [from + head, to - tail];
  const gone = before.slice(from, to);
  const edge = now || gone;
  const isCut = (isLetter(before[from - 1]) && isLetter(edge[0])) || (isLetter(before[to]) && isLetter(edge[edge.length - 1]));
  if (now === '' && !isCut) return say('removed', gone);
  let [start, end] = [from, to];
  while (from - start < MOST && isLetter(before[start - 1]) && (start < from || isLetter(edge[0]))) start -= 1;
  while (end - to < MOST && isLetter(before[end]) && (end > to || isLetter(edge[edge.length - 1]))) end += 1;
  return say('wrote', before.slice(start, from) + now + before.slice(to, end)) ?? say('removed', gone);
}

/** The parts of `text` two versions do not share, compared from both ends. */
const difference = (before: string, now: string) => (before === now ? undefined : changeWords(before, 0, before.length, now));

const topOf = (doc: JinshuDocument, id: string): JinshuBlock | undefined => indexOf(doc).blockOf(id);
/** What is written in block, item or row `id`; a picture or file by what it is called. */
function textUnder(doc: JinshuDocument, id: string): string {
  const top = topOf(doc, id);
  if (!top) return '';
  const find = (value: unknown): JinshuBlock | undefined => {
    if (!value || typeof value !== 'object') return undefined;
    if (Array.isArray(value)) {
      for (const one of value) {
        const found = find(one);
        if (found) return found;
      }
      return undefined;
    }
    const held = value as { readonly id?: string; readonly type?: string } & Record<string, unknown>;
    if (held.id === id && held.type) return value as JinshuBlock;
    return find(held.items ?? held.blocks ?? held.columns ?? held.transcript);
  };
  const block = find(top);
  if (!block) return joined(textFields(top).filter(({ target }) => target.blockId === id));
  const { alt, name, filename } = block as { readonly alt?: string; readonly name?: string; readonly filename?: string };
  return joined(textFields(block)) || alt || name || filename || '';
}
const rowText = (doc: JinshuDocument, id: string, rowId: string | undefined): string =>
  textFields(topOf(doc, id) ?? { id, type: 'divider' }).filter(({ target }) => target.blockId === id && typeof target.field === 'object' && 'cell' in target.field && target.field.cell[0] === rowId).map(({ text }) => text).join(' ');

function fieldText(doc: JinshuDocument, { blockId, field }: TextTarget): string {
  const top = topOf(doc, blockId);
  if (!top) return '';
  const fields = textFields(top).filter(({ target }) => target.blockId === blockId);
  if (typeof field !== 'object') return fields.find(({ target }) => target.field === field)?.text ?? '';
  const [rowId, column] = field.cell;
  return fields.find(({ target }) => typeof target.field === 'object' && target.field.cell[0] === rowId && target.field.cell[1] === column)?.text ?? '';
}
const isSameTarget = (a: TextTarget, b: TextTarget) => a.blockId === b.blockId && String(typeof a.field === 'object' ? a.field.cell : a.field) === String(typeof b.field === 'object' ? b.field.cell : b.field);

type TextOp = Extract<AnyJinshuOp, { op: 'text' }>;
/** What the text ops come to together: the stretch they changed and what it reads now. Only that stretch is written out per op. */
function typedWords(doc: JinshuDocument, ops: readonly TextOp[]): HistoryStepWords | undefined {
  const before = fieldText(doc, ops[0].target);
  let [from, to, now] = [ops[0].from, ops[0].from, ''];
  for (const op of ops) {
    if (!isSameTarget(op.target, ops[0].target)) break;
    const start = Math.min(from, op.from);
    const beyond = Math.max(0, op.to - (from + now.length));
    const held = before.slice(start, from) + now + before.slice(to, to + beyond);
    now = held.slice(0, op.from - start) + inlinePlainProjection(op.insert as readonly Inline[]) + held.slice(op.to - start);
    [from, to] = [start, to + beyond];
  }
  return changeWords(before, from, to, now) ?? say('about', before);
}

function opWords(doc: JinshuDocument, op: AnyJinshuOp, hasNote: boolean): HistoryStepWords | undefined {
  switch (op.op) {
    case 'text': return typedWords(doc, [op]);
    case 'mark': return say('formatted', fieldText(doc, op.target).slice(op.from, op.to));
    case 'edit': return difference(op.find, typeof op.replace === 'string' ? op.replace : inlinePlainProjection(op.replace)) ?? say('about', textUnder(doc, op.id));
    case 'insert': return op.blocks && say('wrote', joined((op.blocks as readonly JinshuBlock[]).flatMap(textFields)));
    case 'replace': {
      if (!op.blocks) return undefined;
      const before = textUnder(doc, op.id);
      const now = joined((op.blocks as readonly JinshuBlock[]).flatMap(textFields));
      // Under a note such as "Indented an item", a list's first words would name the wrong item.
      return difference(before, now) ?? (hasNote && before.includes('\n') ? undefined : say('about', before));
    }
    case 'delete': return say('removed', textUnder(doc, op.id));
    case 'table-row':
      if (op.action === 'insert') return say('wrote', (op.cells ?? []).map(cell => inlinePlainProjection(cell.runs)).join(' '));
      return say(op.action === 'delete' ? 'removed' : 'about', rowText(doc, op.id, op.rowId));
    case 'table-column': return op.action !== 'insert' ? undefined : op.header && say('wrote', inlinePlainProjection(op.header));
    case 'set-meta': return say('wrote', op.title ?? undefined);
    case 'rewrite': return undefined;
    default: return say('about', textUnder(doc, op.id));
  }
}

/** None for a step that says in its own free text what it did, or whose ops have no words. */
export function stepWords(step: { readonly ops: readonly AnyJinshuOp[]; readonly beforeDoc: JinshuDocument; readonly note?: string; readonly noteWord?: NoteWord }): HistoryStepWords | undefined {
  const { ops, beforeDoc } = step;
  if (step.note || ops.some(op => op.op === 'rewrite')) return undefined;
  if (ops.length > 1 && ops.every(op => op.op === 'text')) return typedWords(beforeDoc, ops as readonly TextOp[]);
  for (const op of ops) {
    const words = opWords(beforeDoc, op, step.noteWord !== undefined);
    if (words) return words;
  }
  return undefined;
}
