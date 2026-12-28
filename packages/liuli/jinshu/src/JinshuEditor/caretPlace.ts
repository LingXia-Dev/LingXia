/** Places the caret goes to: where an undo or redo changed something, and to and from the Markdown source. */
import type { JinshuBlock, JinshuDocument, JinshuFormat, ListBlock, ListItem } from '../schema/types';
import { idsIn } from './blockClipboard';
import { changedSpan, inlinesToShorthand } from './inlineMarkdown';
import { allFields, fieldAtRow, fieldText, shorthandOptions, type Field, type FieldPart } from './fields';
import { childRows, placeOf } from './places';
import { leadOf, timesIn } from '../internal/sourcePlace';
import type { BlockCaret, SourcePlace } from '../source/wire';

/** Blocks or list items that stand together, by the ids of the first and the last. */
export interface Span {
  readonly first: string;
  readonly last: string;
  readonly ids: readonly string[];
}

export type StepPlace =
  | { readonly at: 'title' }
  | { readonly at: 'field'; readonly blockId: string; readonly part: FieldPart; readonly caret: number }
  | { readonly at: 'code'; readonly blockId: string; readonly caret: number }
  /** Blocks or items that came back, or one that changed in something other than its words. */
  | ({ readonly at: 'blocks' } & Span)
  /** Two runs changed places: either may be the one that was moved. */
  | { readonly at: 'moved'; readonly runs: readonly [Span, Span] }
  /** Something else about how blocks or items stand changed, from `id` on. */
  | { readonly at: 'near'; readonly id: string }
  /** Blocks or items went, and left what is on either side. */
  | { readonly at: 'gap'; readonly above: string | null; readonly below: string | null };

interface Compared {
  readonly format: JinshuFormat;
  /** Whether the document had `id` before, wherever it stood. */
  readonly had: (id: string) => boolean;
}

type Unit = { readonly id: string };

const isSame = (a: Unit, b: Unit) => a === b || JSON.stringify(a) === JSON.stringify(b);
const spanOf = (units: readonly Unit[]): Span => ({ first: units[0].id, last: units[units.length - 1].id, ids: units.map(({ id }) => id) });

/** The first place `now` differs from `was`; null when they read the same. */
export function stepPlace(was: JinshuDocument, now: JinshuDocument, format: JinshuFormat): StepPlace | null {
  let ids: ReadonlySet<string> | undefined;
  const compared: Compared = { format, had: id => (ids ??= idsIn(was.blocks)).has(id) };
  return inRow(was.blocks, now.blocks, compared, inBlock) ?? ((was.title ?? '') !== (now.title ?? '') ? { at: 'title' } : null);
}

function inRow<T extends Unit>(was: readonly T[], now: readonly T[], compared: Compared, within: (old: T, unit: T, compared: Compared) => StepPlace): StepPlace | null {
  const before = new Map(was.map(unit => [unit.id, unit]));
  for (const [index, unit] of now.entries()) {
    const old = before.get(unit.id);
    if (old && isSame(old, unit)) continue;
    if (old) return within(old, unit, compared);
    if (compared.had(unit.id)) return { at: 'near', id: unit.id };
    let last = index;
    while (now[last + 1] && !before.has(now[last + 1].id) && !compared.had(now[last + 1].id)) last++;
    return { at: 'blocks', ...spanOf(now.slice(index, last + 1)) };
  }
  const left = new Set(now.map(({ id }) => id));
  const gone = was.findIndex(({ id }) => !left.has(id));
  if (gone >= 0) {
    const beside = (units: readonly T[]) => units.find(({ id }) => left.has(id))?.id ?? null;
    return { at: 'gap', above: beside(was.slice(0, gone).reverse()), below: beside(was.slice(gone)) };
  }
  const at = now.findIndex((unit, index) => unit.id !== was[index].id);
  if (at < 0) return null;
  let end = was.length;
  while (now[end - 1].id === was[end - 1].id) end--;
  const cut = was.findIndex(({ id }) => id === now[at].id);
  const [down, up] = [was.slice(at, cut), was.slice(cut, end)];
  const isExchange = [...up, ...down].every(({ id }, index) => id === now[at + index].id);
  return isExchange ? { at: 'moved', runs: [spanOf(up), spanOf(down)] } : { at: 'near', id: now[at].id };
}

function inItems(old: ListBlock, list: ListBlock, rootId: string, compared: Compared): StepPlace | null {
  return inRow<ListItem>(old.items, list.items, compared, (was, item) => {
    const [oldText, text] = [was, item].map(({ runs }) => inlinesToShorthand(runs, shorthandOptions({ runs }, compared.format)));
    const atEnd = { at: 'field', blockId: rootId, part: item.id, caret: text.length } as const;
    if (text !== oldText) {
      const span = changedSpan(oldText, text);
      return { ...atEnd, caret: span.start + span.text.length };
    }
    const place = inRow<JinshuBlock>(was.blocks ?? [], item.blocks ?? [], compared, (held, block) =>
      (held.type === 'list' && block.type === 'list' ? inItems(held, block, rootId, compared) : null) ?? inBlock(held, block, compared));
    if (place?.at === 'gap' && place.above === null && place.below === null) return atEnd;
    return place ?? { at: 'blocks', ...spanOf([item]) };
  });
}

function inBlock(old: JinshuBlock, block: JinshuBlock, compared: Compared): StepPlace {
  const { format } = compared;
  const whole = { at: 'blocks', ...spanOf([block]) } as const;
  if (old.type === 'list' && block.type === 'list') return inItems(old, block, block.id, compared) ?? whole;
  const own = (of: JinshuBlock) => allFields(of).filter(({ blockId }) => blockId === of.id);
  const olds = new Map(own(old).map(field => [field.part, fieldText(field, format)]));
  for (const field of own(block)) {
    const text = fieldText(field, format);
    const oldText = olds.get(field.part) ?? '';
    if (text === oldText) continue;
    const span = changedSpan(oldText, text);
    return { at: 'field', blockId: field.blockId, part: field.part, caret: span.start + span.text.length };
  }
  if (block.type === 'code' && block.code !== (old.type === 'code' ? old.code : '')) {
    const span = changedSpan(old.type === 'code' ? old.code : '', block.code);
    return { at: 'code', blockId: block.id, caret: span.start + span.text.length };
  }
  const beside = besideGoneRow(old, block);
  if (beside) return { at: 'field', blockId: beside.blockId, part: beside.part, caret: fieldText(beside, format).length };
  const rows = new Map(childRows(old).map(row => [row.holder, row.blocks]));
  for (const { holder, blocks } of childRows(block)) {
    const held = rows.get(holder);
    const place = held && inRow(held, blocks, compared, inBlock);
    if (place) return place;
  }
  return whole;
}

/** The field above the first row a table lost, or below when that was its first. */
function besideGoneRow(old: JinshuBlock, block: JinshuBlock): Field | null {
  const rowsOf = (of: JinshuBlock) => (of.type === 'table' ? of.rows.map(row => row.id) : []);
  const left = new Set(rowsOf(block));
  const gone = rowsOf(old).findIndex(id => !left.has(id));
  return gone < 0 ? null : fieldAtRow(block, Math.max(0, gone - 1), ':0');
}

/** Enough of the text around a caret to tell its place. */
const AROUND = 40;

/** The caret at `caret` in field `part` of block `id`, or in its code, as its Markdown source is asked for it. */
export function blockCaret(doc: JinshuDocument, id: string, part: FieldPart, caret: number, format: JinshuFormat): BlockCaret | undefined {
  const at = placeOf(doc, id);
  if (!at) return undefined;
  const fields = allFields(at.top);
  const index = fields.findIndex(field => field.blockId === id && field.part === part);
  const text = at.block.type === 'code' ? at.block.code : index < 0 ? '' : fieldText(fields[index], format);
  const line = at.block.type === 'code' ? 0 : text.lastIndexOf('\n', caret - 1) + 1;
  const end = at.block.type === 'code' ? -1 : text.indexOf('\n', caret);
  const from = Math.max(line, caret - AROUND);
  const words = text.slice(from, Math.min(end < 0 ? text.length : end, caret + AROUND));
  const before = [...fields.slice(0, Math.max(0, index)).map(field => fieldText(field, format)), text.slice(0, from)];
  return { id: at.top.id, words, nth: before.reduce((sum, each) => sum + timesIn(each, words), 0), offset: caret - from };
}

/** Where in `block` its source has the caret; null when that is no text of it. */
export function placeOfSource(block: JinshuBlock, { row, column, line, nth }: SourcePlace, format: JinshuFormat): StepPlace | null {
  if (block.type === 'code') {
    const lines = block.code.split('\n');
    const at = Math.min(row - 1, lines.length);
    return { at: 'code', blockId: block.id, caret: row === 0 ? 0 : Math.min(block.code.length, lines.slice(0, at).join('\n').length + (at > 0 ? 1 : 0) + Math.min(column, lines[at]?.length ?? 0)) };
  }
  if (block.type === 'table') {
    const before = line.slice(0, column).replace(/\\./g, '  ');
    const field = fieldAtRow(block, Math.min(row === 0 ? 0 : Math.max(1, row - 1), block.rows.length - 1), `:${Math.min(Math.max(0, before.split('|').length - 2), block.rows[0].cells.length - 1)}`);
    if (!field) return null;
    const cell = line.slice(before.lastIndexOf('|') + 1);
    const into = column - before.lastIndexOf('|') - 1 - (cell.length - cell.trimStart().length);
    return { at: 'field', blockId: block.id, part: field.part, caret: Math.max(0, Math.min(into, fieldText(field, format).length)) };
  }
  const lead = leadOf(line).length;
  const words = line.slice(lead);
  let left = nth;
  for (const field of words === '' ? [] : allFields(block)) {
    let start = 0;
    for (const text of fieldText(field, format).split('\n')) {
      if (text === words && left-- === 0) return { at: 'field', blockId: field.blockId, part: field.part, caret: start + Math.max(0, column - lead) };
      start += text.length + 1;
    }
  }
  return null;
}
