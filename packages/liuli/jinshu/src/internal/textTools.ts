/** Find and replace: the pure half of the editor's command. */
import type { PasteEvent } from '@lingxia/view';
import { splitInlinesAt } from '../schema/ops.ts';
import { utf8Bytes } from './wholeText.ts';
import { visibleText } from '../schema/pastedWords.ts';
import { isInlineRun } from '../schema/helpers.ts';
import { isShown, textFields, type TextField } from '../schema/textFields.ts';
import type { Inline, JinshuDocument, JinshuFormat, TextTarget } from '../schema/types.ts';

export interface FindOptions {
  readonly matchCase?: boolean;
  readonly regex?: boolean;
}

/** A search ready to run, or why the typed regular expression is not one. */
export type FindPattern = { readonly ok: true; readonly re: RegExp; readonly regex: boolean } | { readonly ok: false; readonly error: string };

/** `query` as a search; null when it is empty. A bad regular expression answers its error and never throws. */
export function findPattern(query: string, options: FindOptions = {}): FindPattern | null {
  if (!query) return null;
  const source = options.regex ? query : query.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
  try {
    return { ok: true, re: new RegExp(source, options.matchCase ? 'gdu' : 'giud'), regex: options.regex === true };
  } catch (err) {
    return { ok: false, error: err instanceof Error ? err.message : String(err) };
  }
}

/** Each non-empty match of `pattern` in `text`, left to right, at most `limit`. */
export function findMatches(text: string, pattern: FindPattern, limit = Infinity): RegExpMatchArray[] {
  const out: RegExpMatchArray[] = [];
  if (!pattern.ok || limit <= 0) return out;
  // An empty match (`^`, `a*`) has nothing to mark or replace.
  for (const m of text.matchAll(pattern.re)) {
    if (m[0] === '') continue;
    out.push(m);
    if (out.length >= limit) break;
  }
  return out;
}

/** The text that replaces `match`: `$1`, `$<name>`, `$&` and `$$` expand for a regular expression; otherwise `template` as typed. */
export function replacementFor(template: string, match: RegExpMatchArray, pattern: FindPattern): string {
  if (!pattern.ok || !pattern.regex) return template;
  const groups = match.length - 1;
  return template.replace(/\$(\$|&|<([^>]*)>|(\d\d?))/g, (all, token: string, name: string | undefined, digits: string | undefined) => {
    if (token === '$') return '$';
    if (token === '&') return match[0];
    if (name !== undefined) return match.groups ? match.groups[name] ?? '' : all;
    let n = Number(digits);
    let rest = '';
    // `$12` with one group is `$1` then "2", as String.replace reads it.
    if (digits!.length === 2 && (n > groups || n === 0)) {
      n = Number(digits![0]);
      rest = digits![1];
    }
    if (n === 0 || n > groups) return all;
    return (match[n] ?? '') + rest;
  });
}

/** A match in a field, with the top-level block it sits in. */
export interface FindHit {
  readonly blockId: string;
  readonly field: TextField;
  readonly match: RegExpMatchArray;
  readonly from: number;
  readonly to: number;
}

/** Matches of `pattern` in reading order, at most `limit`. */
export function findHits(doc: JinshuDocument, pattern: FindPattern, limit = Infinity, unreadable?: readonly string[]): FindHit[] {
  const out: FindHit[] = [];
  for (const blk of doc.blocks) {
    for (const field of textFields(blk)) {
      if (!isShown(field, unreadable)) continue;
      for (const match of findMatches(field.text, pattern, limit - out.length)) out.push({ blockId: blk.id, field, match, from: match.index!, to: match.index! + match[0].length });
      if (out.length >= limit) return out;
    }
  }
  return out;
}

export const sameTarget = (a: TextTarget, b: TextTarget) => JSON.stringify(a) === JSON.stringify(b);

const currentMarks = new WeakSet<Inline>();
/** `item` with the current match's mark, which it keeps also where a text is drawn plain. */
export function markCurrent(item: Inline): Inline {
  if (!isInlineRun(item)) return item;
  const marked = { ...item, highlight: 'accent' as const };
  currentMarks.add(marked);
  return marked;
}
export const isCurrentMark = (item: Inline): boolean => currentMarks.has(item);

/** A field's runs with the current match marked, when it is in this field. */
export function foundRuns(runs: readonly Inline[], hit: FindHit | undefined, target: TextTarget): readonly Inline[] {
  if (!hit || hit.field.target.blockId !== target.blockId || !sameTarget(hit.field.target, target)) return runs;
  const [before, rest] = splitInlinesAt(runs, hit.from);
  const [inside, after] = splitInlinesAt(rest, hit.to - hit.from);
  return [...before, ...inside.map(markCurrent), ...after];
}

/** A cell up to its tab, line end or the end: in quotes, or as it is. */
const SHEET_CELL = /"((?:[^"]|"")*)"(?![^\t\n])|[^\t\n]*/y;
/** Quotes that open a cell and do not close at its end, a tab or line break after them: in the cell or past it, who can say. */
const UNCLEAR_CELL = /"(?:[^"]|"")*[\t\n]/y;

/** The cells of text parted by tabs and lines; null where a quote leaves open what a cell is. */
function sheetRows(text: string): string[][] | null {
  const rows: string[][] = [[]];
  for (let at = 0; ; at++) {
    SHEET_CELL.lastIndex = UNCLEAR_CELL.lastIndex = at;
    const [cell, inside] = SHEET_CELL.exec(text)!;
    if (inside === undefined && UNCLEAR_CELL.test(text)) return null;
    // A sheet puts a cell in quotes only for a tab, a line break or a quote in it; any other pair is the person's.
    rows[rows.length - 1].push((inside !== undefined && /[\t\n"]/.test(inside) ? inside.replace(/""/g, '"') : cell).trim());
    at += cell.length;
    if (at >= text.length) return rows;
    if (text[at] === '\n') rows.push([]);
  }
}

export const overFieldLimit = (text: string): boolean => text.length * 3 > 65536 && utf8Bytes(text) > 65536;

/** A file notice can move the field before native insertion. Only Markdown can spread a paste over several fields. */
export function pasteWords(
  event: PasteEvent, value: string, put: (value: string) => void, isOneLine = true,
  { selection = event.selection, changed, overflow, original }: { selection?: PasteEvent['selection']; changed?: boolean; overflow?: 'split' | (() => void); original?: string } = {},
): void {
  const words = original || event.text || (event.html && !event.plain ? visibleText(event.html) : '');
  if (!words) return event.preventDefault();
  const lines = words.replace(/\r\n?/g, '\n');
  const insert = isOneLine ? lines.replace(event.text || original ? /\n/g : /\s*\n\s*/g, ' ') : lines;
  const next = value.slice(0, selection.start) + insert + value.slice(selection.end);
  const over = overFieldLimit(next);
  if (over && overflow !== 'split') {
    event.preventDefault();
    overflow?.();
    return;
  }
  if (!changed && words === event.text && !event.files.length && !over) return;
  event.preventDefault();
  put(next);
}

/**
 * Text copied from a sheet, its cells parted by tabs, as rows of equal length; null for any other text, for fewer rows
 * than `atLeast`, and where a quote leaves open what a cell is. A Markdown cell holds no line break, so it gets a space.
 * `isTable` when it is known to be one: then a column, or a first column that is empty, is no plain text.
 */
export function cellsFromTabs(text: string, format: JinshuFormat = 'json', atLeast = 2, isTable = false): readonly (readonly (readonly Inline[])[])[] | null {
  const rows = sheetRows(text.replace(/\r\n?/g, '\n').replace(/\n+$/, ''));
  // Lines that all start with a tab are indented text.
  if (!rows || rows.length < atLeast || rows.some(row => row.length !== rows[0].length)) return null;
  if (isTable ? rows.length * rows[0].length < 2 : rows[0].length < 2 || rows.every(row => row[0] === '')) return null;
  const runsOf = (cell: string): Inline[] => (format === 'markdown' ? [cell.replace(/\s*\n\s*/g, ' ')] : cell.split('\n')).flatMap((line, i) => [...(i > 0 ? [{ break: true as const }] : []), ...(line === '' ? [] : [{ text: line }])]);
  return rows.map(row => row.map(runsOf));
}

export interface CodeEdit {
  /** What is replaced, and with what. */
  readonly start: number;
  readonly end: number;
  readonly text: string;
  /** The selection after it. */
  readonly from: number;
  readonly to: number;
}

const INDENT = '  ';
/** Tab (`step` 1) and Shift+Tab (-1) in code: every line the selection touches moves by one step; a bare caret types it. */
export function indentCode(code: string, sel: { readonly start: number; readonly end: number }, step: 1 | -1): CodeEdit | null {
  const { start, end } = sel;
  const unit = /^\t/m.test(code) ? '\t' : INDENT;
  if (step > 0 && start === end) return { start, end, text: unit, from: start + unit.length, to: start + unit.length };
  const head = code.lastIndexOf('\n', start - 1) + 1;
  // A selection that ends at the start of a line leaves that line alone.
  const last = end > start && code[end - 1] === '\n' ? end - 1 : end;
  const tail = code.indexOf('\n', last) < 0 ? code.length : code.indexOf('\n', last);
  const lines = code.slice(head, tail).split('\n');
  const moved = lines.map(line => (step > 0 ? (line === '' ? line : unit + line) : line.replace(/^(?:\t| {1,2})/, '')));
  const text = moved.join('\n');
  const first = moved[0].length - lines[0].length;
  const all = text.length - (tail - head);
  if (all === 0) return null;
  const from = Math.max(head, start + first);
  return { start: head, end: tail, text, from, to: Math.max(from, end + all) };
}

/** Enter in code: the new line starts where the one before did. Null when that is the margin. */
export function breakCode(code: string, sel: { readonly start: number; readonly end: number }): CodeEdit | null {
  const head = code.lastIndexOf('\n', sel.start - 1) + 1;
  const lead = /^[ \t]*/.exec(code.slice(head, sel.start))![0];
  if (lead === '') return null;
  const at = sel.start + 1 + lead.length;
  return { start: sel.start, end: sel.end, text: `\n${lead}`, from: at, to: at };
}
