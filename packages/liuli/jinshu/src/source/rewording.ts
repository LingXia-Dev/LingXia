/** How one text differs from another: the words that changed, and the marks of those that stayed. */
import { fallbackSegmenter } from '../schema/diff.ts';
import { diffWords, splitInlinesAt } from '../schema/internal.ts';
import { isSame } from '../schema/same.ts';
import type { Inline } from '../schema/types.ts';

type Raw = Readonly<Record<string, unknown>>;

interface Unit {
  readonly is: string;
  readonly marks: Raw;
  readonly look: string;
}

const unitsOf = (runs: readonly Inline[]): Unit[] =>
  runs.flatMap(run => {
    if (!('text' in run)) return [{ is: JSON.stringify(run), marks: {}, look: '' }];
    const { text, ...marks } = run;
    const look = JSON.stringify(marks);
    return Array.from({ length: text.length }, (_, i) => ({ is: text[i], marks, look }));
  });

/** Whether two letters side by side are of one word. */
export const isOneWord = (a: string, b: string): boolean => /^[\p{L}\p{M}\p{N}_]/u.test(a) && fallbackSegmenter(a + b).length === 1;

/** The one range where `a` and `b` differ, from `from` to `to` and to `end`; whole characters. */
function rangeOf(a: readonly Unit[], b: readonly Unit[], isAlike: (a: Unit, b: Unit) => boolean): { readonly from: number; readonly to: number; readonly end: number } {
  let from = 0;
  while (from < a.length && from < b.length && isAlike(a[from], b[from])) from += 1;
  if (from > 0 && /^[\ud800-\udbff]$/.test(a[from - 1].is)) from -= 1;
  let [to, end] = [a.length, b.length];
  while (to > from && end > from && isAlike(a[to - 1], b[end - 1])) [to, end] = [to - 1, end - 1];
  if (to < a.length && /^[\udc00-\udfff]$/.test(a[to].is)) [to, end] = [to + 1, end + 1];
  return { from, to, end };
}

/** The one range of `was` that reads otherwise in `next`, marks as well. */
export function computeRangeChange(was: readonly Inline[], next: readonly Inline[]): { from: number; to: number; insert: readonly Inline[] } {
  const { from, to, end } = rangeOf(unitsOf(was), unitsOf(next), (a, b) => a.is === b.is && a.look === b.look);
  return { from, to, insert: splitInlinesAt(splitInlinesAt(next, end)[0], from)[1] };
}

export interface Rewording {
  readonly words: readonly { readonly from: number; readonly to: number; readonly insert: readonly Inline[] }[];
  /** `from`–`to` counts in the new text, `was` is where that began in the old. */
  readonly marks: readonly { readonly from: number; readonly to: number; readonly was: number; readonly marks: Raw }[];
}

/** What one write changed in a text, word by word. */
export function rewordingOf(was: readonly Inline[], next: readonly Inline[], compare = diffWords): Rewording {
  const [a, b] = [unitsOf(was), unitsOf(next)];
  let { from, to, end } = rangeOf(a, b, (x, y) => x.is === y.is);
  const isWithin = (units: readonly Unit[], at: number) => at > 0 && at < units.length && isOneWord(units[at - 1].is, units[at].is);
  if (from === to || from === end) {
    // Between equal letters the range could stand in several places: "w3 [w4 ]w5", not "w3 w[4 w]5".
    const [short, long, stop] = from === to ? [a, b, end] : [b, a, to];
    let by = 0;
    while (by < from && isWithin(short, from - by) && long[from - by - 1].is === long[stop - by - 1].is) by += 1;
    if (!isWithin(short, from - by)) [from, to, end] = [from - by, to - by, end - by];
  }
  if (from === to ? isWithin(a, from) : from !== end || isWithin(b, from)) {
    // A word put for another is no longer the same one, whatever letters they share.
    while (isWithin(a, from) || isWithin(b, from)) from -= 1;
    while (isWithin(a, to) || isWithin(b, end)) [to, end] = [to + 1, end + 1];
  }
  const words: { from: number; to: number; start: number; end: number }[] = [];
  const marks: { from: number; to: number; was: number; marks: Raw; key: string }[] = [];
  let [i, j] = [0, 0];
  const change = (gone: number, come: number) => {
    const last = words[words.length - 1];
    if (last && last.to === i && last.end === j) [last.to, last.end] = [i + gone, j + come];
    else if (gone + come > 0) words.push({ from: i, to: i + gone, start: j, end: j + come });
    [i, j] = [i + gone, j + come];
  };
  const keep = (count: number) => {
    for (let k = 0; k < count; k++) {
      if (a[i].is !== b[j].is) {
        change(1, 1);
        continue;
      }
      if (a[i].look !== b[j].look) {
        const key = a[i].look + b[j].look;
        const last = marks[marks.length - 1];
        const names = Object.keys({ ...a[i].marks, ...b[j].marks }).filter(name => !isSame(a[i].marks[name], b[j].marks[name]));
        if (last && last.to === j && last.was + j - last.from === i && last.key === key) last.to += 1;
        else marks.push({ from: j, to: j + 1, was: i, key, marks: Object.fromEntries(names.map(name => [name, b[j].marks[name]])) });
      }
      [i, j] = [i + 1, j + 1];
    }
  };
  keep(from);
  if (from === to || from === end) change(to - from, end - from);
  else {
    const plain = (units: readonly Unit[]) => units.map(({ is }) => (is.length === 1 ? is : '\ufffc')).join('');
    for (const { kind, text } of compare(plain(a.slice(from, to)), plain(b.slice(from, end)))) {
      if (kind === 'equal') keep(text.length);
      else change(kind === 'delete' ? text.length : 0, kind === 'insert' ? text.length : 0);
    }
  }
  keep(a.length - to);
  return { words: words.map(({ from: at, to: until, start, end: stop }) => ({ from: at, to: until, insert: splitInlinesAt(splitInlinesAt(next, stop)[0], start)[1] })), marks };
}
