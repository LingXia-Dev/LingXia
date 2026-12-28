/** The text fields the editor opens in place, one at a time: what each holds, and the ops that write it. */
import { formatAllows } from '../schema/profile';
import { headingInlines } from '../schema/validate';
import { normalizeInlines } from '../schema/validate';
import { inlineLength } from '../schema/helpers';
import { splitInlinesAt } from '../schema/internal';
import { rewordingOf } from '../source/rewording';
import type { NoteWord, WordedOp as AnyJinshuOp } from '../schema/noteWords';
import type { HeadingLevel, Inline, InlineAtom, JinshuBlock, JinshuDocument, JinshuFormat, TextTarget } from '../schema/types';
import { listRows, type ListRow } from './listTree';
import { childRows, placeOf } from './places';
import { changedSpan, addressesIn, atomsIn, inlinesToShorthand, openShorthand, readShorthand, shorthandToInlines, type InlineDialect, type ShorthandOptions } from './inlineMarkdown';
import { heldIn, movedTo, type TypedOver } from './textEdits';

/** Which field of a block: null for its own text, else a list item's id, a table's `rowId:column`, or the name of the field. */
export type FieldPart = string | null;

export const cellPart = (rowId: string, column: number): string => `${rowId}:${column}`;

interface Common {
  readonly blockId: string;
  readonly part: FieldPart;
  readonly runs: readonly Inline[];
}

export type Field = Common &
  (
    | { readonly kind: 'paragraph' }
    | { readonly kind: 'heading'; readonly level: HeadingLevel; readonly stored: readonly Inline[] }
    | { readonly kind: 'math'; readonly latex: string }
    | { readonly kind: 'item'; readonly row: ListRow; readonly rowIndex: number }
    | { readonly kind: 'title' }
    | { readonly kind: 'summary' }
    | { readonly kind: 'caption'; readonly media: 'image' | 'video' }
    | { readonly kind: 'cell'; readonly rowId: string; readonly rowIndex: number; readonly column: number; readonly isHeader: boolean }
  );

export type FieldKind = Field['kind'];

/** Field `part` of `block`; null when the block has none by that name (any more). */
export function fieldOf(block: JinshuBlock, part: FieldPart): Field | null {
  const at = { blockId: block.id, part };
  if (part === null) {
    if (block.type === 'paragraph') return { ...at, kind: 'paragraph', runs: block.runs };
    if (block.type === 'heading') return { ...at, kind: 'heading', level: block.level, stored: block.runs, runs: headingInlines(block.runs) };
    if (block.type === 'math') return { ...at, kind: 'math', runs: [], latex: block.latex };
    return null;
  }
  switch (block.type) {
    case 'list': {
      const rowIndex = listRows(block).findIndex(row => row.item.id === part);
      if (rowIndex < 0) return null;
      const row = listRows(block)[rowIndex];
      return { ...at, kind: 'item', runs: row.item.runs, row, rowIndex };
    }
    case 'table': {
      const cut = part.lastIndexOf(':');
      const rowId = part.slice(0, cut);
      const column = Number(part.slice(cut + 1));
      const rowIndex = block.rows.findIndex(row => row.id === rowId);
      const cell = block.rows[rowIndex]?.cells[column];
      return cell ? { ...at, kind: 'cell', runs: cell.runs, rowId, rowIndex, column, isHeader: rowIndex === 0 && block.headerRow === true } : null;
    }
    case 'callout':
      return part === 'title' ? { ...at, kind: 'title', runs: block.title ?? [] } : null;
    case 'details':
      return part === 'summary' ? { ...at, kind: 'summary', runs: block.summary } : null;
    case 'image':
    case 'video':
      return part === 'caption' ? { ...at, kind: 'caption', media: block.type, runs: block.caption ?? [] } : null;
    default:
      return null;
  }
}

/** Every field in `block` and in the blocks it holds, in reading order. */
export function allFields(block: JinshuBlock): Field[] {
  const parts: FieldPart[] =
    block.type === 'table' ? block.rows.flatMap(row => row.cells.map((_, column) => cellPart(row.id, column)))
    : block.type === 'callout' ? ['title']
    : block.type === 'details' ? ['summary']
    : block.type === 'image' || block.type === 'video' ? ['caption']
    : [null];
  if (block.type === 'list') {
    return listRows(block).flatMap(({ item }) => [
      fieldOf(block, item.id)!,
      ...(item.blocks ?? []).flatMap(child => (child.type === 'list' ? [] : allFields(child))),
    ]);
  }
  return [...parts.flatMap(part => fieldOf(block, part) ?? []), ...childRows(block).flatMap(row => row.blocks.flatMap(allFields))];
}

/** Field `part` of block `id`, at any depth. */
export function fieldIn(doc: JinshuDocument | null, id: string | null, part: FieldPart): Field | null {
  const block = doc && id !== null ? placeOf(doc, id)?.block : undefined;
  return block ? fieldOf(block, part) : null;
}

/** The row a cell or list item is in; -1 for any other field. */
export const rowOf = (field: Field): number => (field.kind === 'cell' || field.kind === 'item' ? field.rowIndex : -1);

/** The field in row `row` of a table or list whose rows were replaced; `part` names a cell's column. */
export function fieldAtRow(block: JinshuBlock, row: number, part: FieldPart): Field | null {
  if (block.type === 'list') return listRows(block)[row] ? fieldOf(block, listRows(block)[row].item.id) : null;
  if (block.type !== 'table' || !block.rows[row] || part === null) return null;
  return fieldOf(block, cellPart(block.rows[row].id, Number(part.slice(part.lastIndexOf(':') + 1))));
}

export const dialectOf = (format: JinshuFormat | undefined): InlineDialect => (format === 'markdown' ? 'markdown' : 'jinshu');

/** What a field's shorthand is written and read with; once edited, `typed` says how it became `text`. */
export function shorthandOptions(field: Pick<Common, 'runs'> | null, format: JinshuFormat, typed?: TypedOver, text = typed?.text ?? ''): ShorthandOptions & { readonly existingAtoms: readonly InlineAtom[] } {
  let held = typed && heldIn(typed, text);
  if (held && typed?.composingFrom !== undefined) {
    const span = changedSpan(typed.composingFrom, text);
    const letters = [...held.letters];
    for (const match of span.text.matchAll(/[*_~^+=$\x60\[\]{}\\]/g)) letters.push({ at: span.start + match.index! });
    held = { ...held, letters };
  }
  return { dialect: dialectOf(format), existingAtoms: [...atomsIn(field?.runs), ...(typed?.atoms ?? [])], addresses: addressesIn(field?.runs), ...(held ? { held } : {}) };
}

/** `field` as it opens, before anything is typed. */
export function untyped(field: Field, format: JinshuFormat): TypedOver {
  return { edits: [], ...(field.kind === 'math' ? { text: field.latex } : openShorthand(field.runs, shorthandOptions(field, format))) };
}

/** The text a field opens with. */
export function fieldText(field: Field, format: JinshuFormat): string {
  return field.kind === 'math' ? field.latex : inlinesToShorthand(field.runs, shorthandOptions(field, format));
}

/** Whether the field takes marks, links and formulas. */
export const takesMarks = (field: Field | null): boolean => field !== null && field.kind !== 'math';

/** Whether the field is one line in the document: a break in it is written as a space. */
export function isOneLine(field: Field, format: JinshuFormat): boolean {
  return field.kind === 'heading' || field.kind === 'title' || field.kind === 'summary' || (field.kind === 'cell' && format === 'markdown');
}

/** What `text` says in `field`, by the edits that made it. */
export function fieldRuns(field: Field, text: string, format: JinshuFormat, typed?: TypedOver): Inline[] {
  return asRunsOf(field, format, shorthandToInlines(text, { inHeading: field.kind === 'heading', ...shorthandOptions(field, format, typed, text) }));
}

const asRunsOf = (field: Field, format: JinshuFormat, runs: Inline[]): Inline[] => (isOneLine(field, format) ? normalizeInlines(onOneLine(runs), { inHeading: field.kind === 'heading' }) : runs);

/** What `text` says in `field`, and which letters stayed, from one reading. */
function readField(field: Field, text: string, format: JinshuFormat, typed: TypedOver): { readonly runs: Inline[]; readonly kept?: KeptLetters } {
  const inHeading = field.kind === 'heading';
  const now = readShorthand(text, { inHeading, ...shorthandOptions(field, format, typed, text) });
  const was = typed.held?.read ?? readShorthand(typed.text, { inHeading, ...shorthandOptions(field, format, { ...typed, edits: [] }) }).letters;
  const runs = asRunsOf(field, format, now.inlines);
  if (was.text !== lettersOf(field.runs) || now.letters.text !== lettersOf(runs)) return { runs };
  const at = new Map<number, number>();
  now.letters.starts.forEach((start, i) => at.set(start, i));
  return { runs, kept: was.starts.map(start => at.get(movedTo(typed.edits, start) ?? -1)) };
}

/** `runs` with each break, and the spaces around it, as one space. */
function onOneLine(runs: readonly Inline[]): Inline[] {
  const isBreak = (run: Inline | undefined) => run !== undefined && 'break' in run;
  return runs.map((run, i) => {
    if (isBreak(run)) return { text: isBreak(runs[i - 1]) ? '' : ' ' };
    if (!('text' in run)) return run;
    const text = isBreak(runs[i - 1]) ? run.text.trimStart() : run.text;
    return { ...run, text: isBreak(runs[i + 1]) ? text.trimEnd() : text };
  });
}

export function fieldTarget(field: Field): TextTarget {
  if (field.kind === 'item') return { blockId: field.row.item.id };
  if (field.kind === 'cell') return { blockId: field.blockId, field: { cell: [field.rowId, field.column] } };
  if (field.kind === 'title' || field.kind === 'summary' || field.kind === 'caption') return { blockId: field.blockId, field: field.kind };
  return { blockId: field.blockId };
}

function noteOf(field: Field): NoteWord | undefined {
  switch (field.kind) {
    case 'title': return { key: '@jinshu.note.editCallout' };
    case 'summary': return { key: '@jinshu.note.editDetails' };
    case 'caption': return { key: field.media === 'image' ? '@jinshu.note.imageProps' : '@jinshu.note.mediaProps' };
    case 'cell': return { key: field.isHeader ? '@jinshu.note.tableHeader' : '@jinshu.note.tableCell' };
    default: return undefined;
  }
}

/** Each letter of `runs`, anything else as one. */
const lettersOf = (runs: readonly Inline[]): string => runs.map(run => ('text' in run ? run.text : 'break' in run ? '\n' : '\ufffc')).join('');

/** By letter of what `field` holds, its place in what `text` says, by the edits that made it; undefined for one that went. */
export type KeptLetters = readonly (number | undefined)[];

export function keptLetters(field: Field, text: string, typed: TypedOver, format: JinshuFormat): KeptLetters | undefined {
  return readField(field, text, format, typed).kept;
}

/** Whether comparing the two texts takes a letter for another one, or its place for that of one that went. */
function isMistaken(was: readonly Inline[], runs: readonly Inline[], kept: KeptLetters): boolean {
  const from = new Map(kept.map((now, i) => [now, i]));
  let [i, grown] = [0, 0];
  for (const { from: start, to, insert } of [...rewordingOf(was, runs).words, { from: kept.length, to: kept.length, insert: [] }]) {
    for (; i < start; i++) if ((kept[i] ?? i + grown) !== i + grown || (from.get(i + grown) ?? i) !== i) return true;
    i = to;
    grown += inlineLength(insert) - (to - start);
  }
  return false;
}

/** The stretches of `was` to write over for it to read `runs`, last first, with the `kept` letters staying. */
function stretches(was: readonly Inline[], runs: readonly Inline[], kept: KeptLetters): { readonly from: number; readonly to: number; readonly insert: readonly Inline[] }[] {
  const out: { from: number; to: number; insert: readonly Inline[] }[] = [];
  const size = inlineLength(runs);
  const slice = (from: number, to: number) => splitInlinesAt(splitInlinesAt(runs, to)[0], from)[1];
  const write = (from: number, to: number, start: number, end: number) => {
    const insert = slice(start, end);
    if (!isSameRuns(splitInlinesAt(splitInlinesAt(was, to)[0], from)[1], insert)) out.unshift({ from, to, insert });
  };
  let [i, j] = [0, 0];
  while (i < kept.length) {
    let next = i;
    while (next < kept.length && (kept[next] === undefined || kept[next]! >= size)) next += 1;
    const start = next < kept.length ? kept[next]! : size;
    if (next > i || start > j) write(i, next, j, start);
    let end = next;
    while (end < kept.length && kept[end] === start + end - next && start + end - next < size) end += 1;
    // Those that stayed may have other marks.
    if (end > next) write(next, end, start, start + end - next);
    [i, j] = [end, start + end - next];
  }
  if (j < size) write(i, i, j, size);
  return out;
}

const isSameRuns = (a: readonly Inline[], b: readonly Inline[], inHeading = false) => JSON.stringify(normalizeInlines(a, { inHeading })) === JSON.stringify(normalizeInlines(b, { inHeading }));

/** The ops that write `runs` into `field`; none when it says that already. The source finds what changed by comparing: only where that would go wrong is each edit written at its place, by `kept`. */
export function runsOps(field: Field, runs: readonly Inline[], kept?: KeptLetters): AnyJinshuOp[] {
  if (isSameRuns(runs, field.runs, field.kind === 'heading')) return [];
  const noteWord = noteOf(field);
  const noted = noteWord ? { noteWord } : {};
  if (kept && (field.kind === 'heading' || isMistaken(field.runs, runs, kept))) {
    const visible = field.kind === 'heading' ? headingInlines(runs) : runs;
    return stretches(field.runs, visible, kept).map(stretch => ({ op: 'text', target: fieldTarget(field), ...stretch, ...noted }));
  }
  // A title or caption that is emptied goes, so the callout or picture has none.
  if (field.kind === 'title' || field.kind === 'caption') return [{ op: 'update', id: field.blockId, attributes: { [field.kind]: runs.length > 0 ? runs : null }, ...noted }];
  return [{ op: 'text', target: fieldTarget(field), from: 0, to: inlineLength(field.runs), insert: runs, ...noted }];
}

/** LaTeX without the delimiters it stood between elsewhere. */
export function bareLatex(text: string): string {
  const inner = /^\s*(?:\$\$([\s\S]*)\$\$|\$([^$]+)\$|\\\[([\s\S]*)\\\]|\\\(([\s\S]*)\\\))\s*$/.exec(text);
  return inner ? (inner[1] ?? inner[2] ?? inner[3] ?? inner[4]).trim() : text;
}

/** The ops that write `text`, as typed, into `field`; none when it reads back as what the field says already. `typed` tells one of two equal words from the other. */
export function fieldOps(field: Field, text: string, format: JinshuFormat, typed?: TypedOver): AnyJinshuOp[] {
  if (text === fieldText(field, format)) return [];
  if (field.kind === 'math') return bareLatex(text) === field.latex ? [] : [{ op: 'update', id: field.blockId, attributes: { latex: bareLatex(text) } }];
  if (!typed) return runsOps(field, fieldRuns(field, text, format));
  const { runs, kept } = readField(field, text, format, typed);
  return runsOps(field, runs, kept);
}

/** The field a caption is edited in under selected media: the caption, or an image's alt text where the format holds no caption. */
export function captionField(block: JinshuBlock, format: JinshuFormat | undefined): 'caption' | 'alt' | null {
  if (block.type !== 'image' && block.type !== 'video') return null;
  if (formatAllows(format ?? 'json', { block: block.type, field: 'caption' })) return 'caption';
  return block.type === 'image' ? 'alt' : null;
}
