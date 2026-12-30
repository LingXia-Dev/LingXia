/** Where an open field's text was edited: equal words cannot be told apart by comparing it with what the field held. */
import type { changedSpan, HeldMarks, HeldRun, TextRange } from './inlineMarkdown';
import type { InlineAtom } from '../schema/types';

/** `text` written over `from`–`to` of the text as it was. */
export interface TextEdit {
  readonly from: number;
  readonly to: number;
  readonly text: string;
}

/** The text a field and the document last agreed on, and what was edited in it since, in order. */
export interface TypedOver {
  /** New delimiters stay letters until the input method finishes the word. */
  readonly composingFrom?: string;
  readonly text: string;
  readonly edits: readonly TextEdit[];
  /** What the delimiters in `text` are. */
  readonly held?: HeldMarks;
  /** What a paste brought, which the text names by its id. */
  readonly atoms?: readonly InlineAtom[];
}

type Span = ReturnType<typeof changedSpan>;

const isLow = (text: string, at: number) => at > 0 && at < text.length && /[\udc00-\udfff]/.test(text[at]);

/** The one edit that turned `before` into `after`, by the caret or selection `held` from before it, or as it left it; the first of equal places when that fits neither. */
export function editAt(before: string, after: string, held: { readonly start: number; readonly end: number } | null): Span {
  const grew = after.length - before.length;
  /** The edit within `start`–`end` of `before`, when all around that stayed; as little of it as differs, kept to its end or its start. */
  const within = (start: number, end: number, isToEnd = true): Span | null => {
    if (start < 0 || end > before.length || start > end || end + grew < start) return null;
    if (after.slice(0, start) !== before.slice(0, start) || after.slice(end + grew) !== before.slice(end)) return null;
    let [from, to] = [start, end];
    const trimStart = () => { while (from < to && from < to + grew && before[from] === after[from]) from += 1; };
    const trimEnd = () => { while (to > from && to + grew > from && before[to - 1] === after[to + grew - 1]) to -= 1; };
    if (isToEnd) { trimStart(); trimEnd(); } else { trimEnd(); trimStart(); }
    while (isLow(before, from) || isLow(after, from)) from -= 1;
    while (isLow(before, to) || isLow(after, to + grew)) to += 1;
    return { start: from, end: to, text: after.slice(from, to + grew) };
  };
  const first = () => within(0, before.length, false)!;
  if (!held) return first();
  const { start, end } = held;
  if (start < end) return within(start, end) ?? first();
  const atEnd = (at: number) => { const s = within(0, at); return s && s.end === at ? s : null; };
  const atStart = (at: number) => { const s = within(at, before.length, false); return s && s.start === at ? s : null; };
  return atEnd(start) ?? atStart(start) ?? atEnd(start - grew) ?? first();
}

/** `edits` with one more, made in the text as they left it. */
export function withEdit(edits: readonly TextEdit[], span: Span): readonly TextEdit[] {
  if (span.start === span.end && span.text === '') return edits;
  const [before, after]: TextEdit[][] = [[], []];
  let { start, end, text } = span;
  let [from, to] = [start, end];
  let grown = 0;
  for (const edit of edits) {
    const at = edit.from + grown;
    const until = at + edit.text.length;
    grown += edit.text.length - (edit.to - edit.from);
    if (until < start) {
      before.push(edit);
      [from, to] = [start - grown, end - grown];
    } else if (at > end) after.push(edit);
    else {
      // The two are one: what is left of the earlier edit goes on around the new text.
      from = at < start ? edit.from : Math.min(from, edit.from);
      to = until > end ? edit.to : end - grown;
      text = edit.text.slice(0, Math.max(0, start - at)) + text + edit.text.slice(Math.min(edit.text.length, end - at));
      [start, end] = [Math.min(start, at), Math.max(end, until)];
    }
  }
  return [...before, { from, to, text }, ...after];
}

/** Where the letter at `at` of the old text is in the new one; undefined when it was written over. */
export function movedTo(edits: readonly TextEdit[], at: number): number | undefined {
  let grown = 0;
  for (const { from, to, text } of edits) {
    if (at < from) break;
    if (at < to) return undefined;
    grown += text.length - (to - from);
  }
  return at + grown;
}

/** What the delimiters of `typed.text` are in `now`, the text its edits made of it: those edited, or typed on to with the same character, are read anew. */
export function heldIn({ edits, held }: TypedOver, now: string): HeldMarks | undefined {
  if (!held || edits.length === 0) return held;
  let grown = 0;
  const typed = edits.map(({ from, to, text }) => {
    const start = from + grown;
    grown += text.length - (to - from);
    return { start, end: start + text.length };
  });
  const isTyped = (at: number) => typed.some(({ start, end }) => start <= at && at < end);
  const moved = (run: HeldRun, isAlone = false): HeldRun | undefined => {
    const at = movedTo(edits, run.at);
    const end = at === undefined ? 0 : at + run.text.length;
    if (at === undefined || movedTo(edits, run.at + run.text.length - 1) !== end - 1 || !now.startsWith(run.text, at)) return undefined;
    if (isAlone) return { ...run, at };
    for (let i = at - 1; now[i] === now[at]; i -= 1) if (isTyped(i)) return undefined;
    for (let i = end; now[i] === now[end - 1]; i += 1) if (isTyped(i)) return undefined;
    return { ...run, at };
  };
  /** The place of the first letter from `at` on, by `step`, that is still there. */
  const nearest = (at: number, step: 1 | -1): number => {
    for (let i = at; i >= 0 && i < at + now.length; i += step) {
      const place = movedTo(edits, i);
      if (place !== undefined) return Math.min(place, now.length);
    }
    return step === 1 ? now.length : -1;
  };
  return {
    // A bracket beside a link's is no part of it.
    pairs: held.pairs.flatMap(({ open, close, ...pair }) => {
      const [from, to] = [open, close].map(run => moved(run, pair.mark === 'link'));
      return from && to ? [{ ...pair, open: from, close: to }] : [];
    }),
    plain: held.plain.flatMap(run => moved(run) ?? []),
    letters: held.letters.flatMap(({ at, by }) => {
      const [letter, slash] = [movedTo(edits, at), by === undefined ? undefined : movedTo(edits, by)];
      return letter === undefined || (by !== undefined && slash === undefined) ? [] : [{ at: letter, ...(slash === undefined ? {} : { by: slash }) }];
    }),
    typed: [...typed.map(({ start, end }) => ({ from: start, end })), ...held.typed.map(({ from, end }) => ({ from: nearest(from, 1), end: nearest(end - 1, -1) + 1 }))].filter(({ from, end }) => from < end),
    addresses: held.addresses.map(({ from, end, isLink }) => ({ from: nearest(from - 1, -1) + 1, end: nearest(end, 1), isLink })),
  };
}

/** As `editAt`, with all of a replaced selection in the edit: also the letters its replacement has in common with it. `picked` is one from before `held`, which can already be the caret behind the replacement. */
export function replacedAt(before: string, after: string, held: TextRange | null, picked: TextRange | null): Span {
  const grew = after.length - before.length;
  const over = (range: TextRange | null): Span | null => {
    if (!range || range.start === range.end || range.end + grew < range.start) return null;
    const { start, end } = range;
    if (after.slice(0, start) !== before.slice(0, start) || after.slice(end + grew) !== before.slice(end)) return null;
    return { start, end, text: after.slice(start, end + grew) };
  };
  const isBehind = picked && held && held.start === held.end && held.end === picked.end + grew;
  return (isBehind && over(picked)) || over(held) || editAt(before, after, held);
}
