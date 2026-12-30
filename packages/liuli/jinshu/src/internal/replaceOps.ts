/** What replacing matches writes: the ops, the same on a page and in Logic. */
import { isInlineRun, newBlockId } from '../schema/helpers.ts';
import { splitInlinesAt } from '../schema/ops.ts';
import type { TextField } from '../schema/textFields.ts';
import type { AnyJinshuOp, Inline, InlineMarks, JinshuFormat } from '../schema/types.ts';
import { replacementFor, type FindHit, type FindPattern } from './textTools.ts';

/** Replacement inlines preserving matched InlineMath / InlineAtom nodes and respecting line-break rules. */
export function replacementInlines(
  field: TextField,
  hit: FindHit,
  template: string,
  pattern: FindPattern,
  format: JinshuFormat,
): Inline[] {
  const forbidBreak = field.singleLine === true || (field.tableCell === true && format === 'markdown');
  const plainChunks = (text: string, marks: InlineMarks): Inline[] => {
    const normalized = forbidBreak ? text.replace(/\r?\n/g, ' ') : text;
    const out: Inline[] = [];
    normalized.split('\n').forEach((line, i) => {
      if (i > 0) out.push({ break: true });
      if (line) out.push({ ...marks, text: line });
    });
    return out;
  };
  if (!field.runs) {
    const text = replacementFor(template, hit.match, pattern);
    return text ? [{ text }] : [];
  }
  const marks = runMarksAt(field.runs, hit.from);
  if (!pattern.ok || !pattern.regex) {
    return plainChunks(template.replace(/\uFFFC/g, ''), marks);
  }
  const seenAtomIds = new Set<string>();
  const sliceRuns = (start: number, end: number): Inline[] => {
    const sliced = splitInlinesAt(splitInlinesAt(field.runs!, start)[1], Math.max(0, end - start))[0];
    return sliced
      .filter(item => !(forbidBreak && 'break' in item))
      .map(item => {
        if ('inline' in item) {
          if (seenAtomIds.has(item.id)) return { ...item, id: newBlockId('at') };
          seenAtomIds.add(item.id);
        }
        return item;
      });
  };
  const indices = (hit.match as RegExpMatchArray & { indices?: ([number, number] | undefined)[] & { groups?: Record<string, [number, number] | undefined> } }).indices;
  const groups = hit.match.length - 1;
  const out: Inline[] = [];
  const tokenRe = /\$(\$|&|<([^>]*)>|(\d\d?))/g;
  let last = 0;
  for (const m of template.matchAll(tokenRe)) {
    const idx = m.index!;
    if (idx > last) out.push(...plainChunks(template.slice(last, idx).replace(/\uFFFC/g, ''), marks));
    const [, token, name, digits] = m;
    if (token === '$') {
      out.push(...plainChunks('$', marks));
    } else if (token === '&') {
      out.push(...sliceRuns(hit.from, hit.to));
    } else if (name !== undefined) {
      const span = indices?.groups?.[name];
      if (span) out.push(...sliceRuns(span[0], span[1]));
      else if (!hit.match.groups || !(name in hit.match.groups)) out.push(...plainChunks(m[0], marks));
    } else if (digits !== undefined) {
      let n = Number(digits);
      let rest = '';
      if (digits.length === 2 && (n > groups || n === 0)) {
        n = Number(digits[0]);
        rest = digits[1];
      }
      if (n === 0 || n > groups) {
        out.push(...plainChunks(m[0], marks));
      } else {
        const span = indices?.[n];
        if (span) out.push(...sliceRuns(span[0], span[1]));
        if (rest) out.push(...plainChunks(rest, marks));
      }
    }
    last = idx + m[0].length;
  }
  if (last < template.length) out.push(...plainChunks(template.slice(last).replace(/\uFFFC/g, ''), marks));
  return out;
}

/**
 * One text op for every match in a field, replacing `hits` in order: a long document's
 * matches as an op each would outgrow the channel's message.
 */
export function fieldReplaceOp(field: TextField, hits: readonly FindHit[], template: string, pattern: FindPattern, format: JinshuFormat): AnyJinshuOp {
  if (field.mathId) {
    let out = '';
    let cursor = 0;
    hits.forEach(hit => {
      out += field.text.slice(cursor, hit.from) + replacementFor(template, hit.match, pattern);
      cursor = hit.to;
    });
    out += field.text.slice(cursor);
    return { op: 'update', id: field.mathId, attributes: { latex: out } };
  }
  const from = hits[0].from;
  const to = hits[hits.length - 1].to;
  const insert: Inline[] = [];
  let at = from;
  hits.forEach(hit => {
    if (field.runs) insert.push(...splitInlinesAt(splitInlinesAt(field.runs, at)[1], hit.from - at)[0]);
    else if (hit.from > at) insert.push({ text: field.text.slice(at, hit.from) });
    insert.push(...replacementInlines(field, hit, template, pattern, format));
    at = hit.to;
  });
  return { op: 'text' as const, target: field.target, from, to, insert: field.runs ? insert : mergeText(insert) };
}

/** Code takes one plain run. */
const mergeText = (items: readonly Inline[]): Inline[] => {
  const text = items.map(item => (isInlineRun(item) ? item.text : '')).join('');
  return text ? [{ text }] : [];
};

/** The marks of the text run at `offset`, so replaced text keeps its look. */
function runMarksAt(runs: readonly Inline[], offset: number): InlineMarks {
  let cursor = 0;
  for (const item of runs) {
    const length = isInlineRun(item) ? item.text.length : 1;
    if (isInlineRun(item) && offset >= cursor && offset < cursor + length) {
      const { text: _text, ...marks } = item;
      return marks;
    }
    cursor += length;
  }
  return {};
}

/** One op per field with a match in `hits`, which are in reading order. */
export function replaceOps(hits: readonly FindHit[], template: string, pattern: FindPattern, format: JinshuFormat): AnyJinshuOp[] {
  const ops: AnyJinshuOp[] = [];
  for (let i = 0; i < hits.length; ) {
    let j = i;
    while (j < hits.length && hits[j].field === hits[i].field) j++;
    ops.push(fieldReplaceOp(hits[i].field, hits.slice(i, j), template, pattern, format));
    i = j;
  }
  return ops;
}
