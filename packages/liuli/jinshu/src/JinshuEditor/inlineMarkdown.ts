/**
 * The editor's inline shorthand. Parsing and printing live in the schema's one inline codec (shared with
 * Markdown files); this module re-exports them and adds the format bar's toggles.
 */
import { atomsIn, inlinesToShorthand, shorthandToInlines, sourceMarks, sourceSegments } from '../schema/inlineMarkdown';
import type { InlineDialect, SegmentMarks, SourceGroup, SourceMarks, SourcePart, SourceSegment } from '../schema/inlineMarkdown';

export { atomsIn, inlinesToShorthand, shorthandToInlines, sourceMarks, sourceSegments };
export type { InlineDialect, SegmentMarks, SourceGroup, SourceMarks, SourcePart, SourceSegment };

/** A selection in a field's text: UTF-16 offsets, `start <= end`, equal for a caret. */
export interface TextRange {
  readonly start: number;
  readonly end: number;
}

/** The shorthand mark delimiters, longest of each family first. */
export const SHORTHAND_MARKS = ['**', '*', '++', '~~', '`', '==', '^', '~'] as const;

/** A field's text after a format, with the selection to show in it. */
export interface FormattedText extends TextRange {
  readonly text: string;
}

interface MarkSpan {
  readonly mark: string;
  readonly open: number;
  readonly close: number;
  readonly openLen: number;
  readonly closeLen: number;
}

function hasMarkInSegments(segments: readonly SourceSegment[], from: number, to: number, mark: string): boolean {
  let at = 0;
  for (const seg of segments) {
    const len = seg.parts.reduce((sum, p) => sum + p.text.length, 0);
    const end = at + len;
    if (end > from && at < to) {
      const m = seg.marks;
      if (mark === '**' && m.bold) return true;
      if (mark === '*' && m.italic) return true;
      if (mark === '++' && m.underline) return true;
      if (mark === '~~' && m.strike) return true;
      if (mark === '`' && m.code) return true;
      if (mark === '==' && m.highlight) return true;
      if (mark === '^' && m.script === 'super') return true;
      if (mark === '~' && m.script === 'sub') return true;
    }
    at = end;
  }
  return false;
}

/** Active paired mark spans in single-line `text` matching `mark`, derived from the full inline lexer (`sourceMarks`). */
function markSpansFor(text: string, mark: string, parsed = sourceMarks(text, 'jinshu')): MarkSpan[] {
  const out: MarkSpan[] = [];
  const ch = mark[0];
  const want = mark.length;
  for (const g of parsed.groups) {
    if (text[g.start] !== ch || text[g.end - 1] !== ch) continue;
    if (mark === '`') {
      let ticks = 0;
      while (g.start + ticks < g.end && text[g.start + ticks] === '`') ticks += 1;
      if (ticks === 0 || g.end - g.start <= 2 * ticks || !text.slice(g.end - ticks, g.end).startsWith('`'.repeat(ticks))) continue;
      if (!hasMarkInSegments(parsed.segments, g.start, g.end, mark)) continue;
      out.push({ mark: '`'.repeat(ticks), open: g.start, close: g.end - ticks, openLen: ticks, closeLen: ticks });
      continue;
    }
    if (ch === '*' || ch === '~') {
      const innerOpen = parsed.groups.find(
        other => other !== g && other.start > g.start && other.end <= g.end && other.start <= g.start + 2 && text[other.start] === ch,
      );
      const innerClose = parsed.groups.find(
        other => other !== g && other.end < g.end && other.start >= g.start && other.end >= g.end - 2 && text[other.end - 1] === ch,
      );
      let openRun = 0;
      const openCap = innerOpen ? innerOpen.start - g.start : 3;
      while (openRun < openCap && g.start + openRun < g.end && text[g.start + openRun] === ch) openRun += 1;
      let closeRun = 0;
      const closeCap = innerClose ? g.end - innerClose.end : 3;
      while (closeRun < closeCap && g.end - 1 - closeRun >= g.start && text[g.end - 1 - closeRun] === ch) closeRun += 1;
      if (openRun !== want || closeRun !== want || g.end - g.start <= 2 * want) continue;
      if (!hasMarkInSegments(parsed.segments, g.start, g.end, mark)) continue;
      out.push({ mark, open: g.start, close: g.end - want, openLen: want, closeLen: want });
    } else {
      if (!text.startsWith(mark, g.start) || !text.endsWith(mark, g.end) || g.end - g.start <= 2 * want) continue;
      if (!hasMarkInSegments(parsed.segments, g.start, g.end, mark)) continue;
      out.push({ mark, open: g.start, close: g.end - want, openLen: want, closeLen: want });
    }
  }
  return out;
}

function lineBoundsAt(text: string, pos: number): { readonly lineStart: number; readonly lineEnd: number } {
  const lineStart = pos <= 0 ? 0 : text.lastIndexOf('\n', pos - 1) + 1;
  const nl = text.indexOf('\n', pos);
  return { lineStart, lineEnd: nl < 0 ? text.length : nl };
}

function markSpansOnLine(
  text: string,
  lineStart: number,
  lineEnd: number,
  mark: string,
  parsed = sourceMarks(text.slice(lineStart, lineEnd), 'jinshu'),
): MarkSpan[] {
  return markSpansFor(text.slice(lineStart, lineEnd), mark, parsed).map(s => ({
    ...s,
    open: s.open + lineStart,
    close: s.close + lineStart,
  }));
}

/**
 * The `mark...mark` pair on the selection's line that holds the selection (or exactly is it), as
 * the offsets of its two delimiters; null when the selection is not inside one.
 */
export function markSpanAt(text: string, range: TextRange, mark: string): { readonly open: number; readonly close: number } | null {
  if (range.start < range.end && text.slice(range.start, range.end).includes('\n')) return null;
  const { lineStart, lineEnd } = lineBoundsAt(text, range.start);
  if (range.end > lineEnd) return null;
  const spans = markSpansOnLine(text, lineStart, lineEnd, mark);
  let best: MarkSpan | null = null;
  for (const span of spans) {
    const inside = span.open + span.openLen <= range.start && range.end <= span.close;
    const whole =
      range.start <= span.open &&
      span.close + span.closeLen <= range.end &&
      range.end - range.start <= span.close + span.closeLen - span.open;
    if (inside || whole) {
      if (!best || span.open >= best.open) best = span;
    }
  }
  return best ? { open: best.open, close: best.close } : null;
}

const WORD_RE = /[\p{Script=Latin}\p{Script=Greek}\p{Script=Cyrillic}\p{N}_'’-]/u;

function prevCodePointLen(text: string, index: number): number {
  if (index >= 2) {
    const lo = text.charCodeAt(index - 1);
    const hi = text.charCodeAt(index - 2);
    if (hi >= 0xd800 && hi <= 0xdbff && lo >= 0xdc00 && lo <= 0xdfff) return 2;
  }
  return 1;
}

function nextCodePointLen(text: string, index: number): number {
  const cp = text.codePointAt(index);
  return cp !== undefined && cp > 0xffff ? 2 : 1;
}

function trimSelection(text: string, range: TextRange): TextRange {
  let { start, end } = range;
  while (end > start && /\s/.test(text[end - 1])) end -= 1;
  while (start < end && /\s/.test(text[start])) start += 1;
  return { start, end };
}

/**
 * Turns a mark on or off where the person is: inside a marked span it comes off that span; a
 * selection gets wrapped; a caret in a word wraps that word; elsewhere a selected placeholder goes
 * in, so typing replaces it. The selection stays on the same text.
 */
export function toggleMarkAt(text: string, range: TextRange, mark: string, placeholder: string): FormattedText {
  const trimmed = range.start < range.end ? trimSelection(text, range) : range;
  const probe = range.start < range.end && trimmed.start < trimmed.end ? trimmed : range;
  if (!text.slice(probe.start, probe.end).includes('\n')) {
    const { lineStart, lineEnd } = lineBoundsAt(text, probe.start);
    const spans = probe.end <= lineEnd ? markSpansOnLine(text, lineStart, lineEnd, mark) : [];
    let hit: MarkSpan | null = null;
    for (const span of spans) {
      const inside = span.open + span.openLen <= probe.start && probe.end <= span.close;
      const whole =
        probe.start <= span.open &&
        span.close + span.closeLen <= probe.end &&
        probe.end - probe.start <= span.close + span.closeLen - span.open;
      if (inside || whole) {
        if (!hit || span.open >= hit.open) hit = span;
      }
    }
    if (hit) {
      const { open, close, openLen, closeLen } = hit;
      const moved = (at: number) =>
        at <= open ? at : at <= open + openLen ? open : at <= close ? at - openLen : at <= close + closeLen ? close - openLen : at - openLen - closeLen;
      return {
        text: text.slice(0, open) + text.slice(open + openLen, close) + text.slice(close + closeLen),
        start: moved(range.start),
        end: moved(range.end),
      };
    }
  }

  const n = mark.length;
  let { start, end } = range;
  if (start === end) {
    while (start > 0) {
      const step = prevCodePointLen(text, start);
      if (!WORD_RE.test(text.slice(start - step, start))) break;
      start -= step;
    }
    while (end < text.length) {
      const step = nextCodePointLen(text, end);
      if (!WORD_RE.test(text.slice(end, end + step))) break;
      end += step;
    }
    if (start === end) {
      const out = text.slice(0, start) + mark + placeholder + mark + text.slice(end);
      return { text: out, start: start + n, end: start + n + placeholder.length };
    }
    const out = text.slice(0, start) + mark + text.slice(start, end) + mark + text.slice(end);
    return { text: out, start: range.start + n, end: range.end + n };
  }

  ({ start, end } = trimmed);
  if (start === end) return { text, start: range.start, end: range.end };
  const selected = text.slice(start, end);
  if (selected.includes('\n')) {
    const wrapped = selected
      .split('\n')
      .map(line => {
        const sub = trimSelection(line, { start: 0, end: line.length });
        return sub.start === sub.end ? line : line.slice(0, sub.start) + mark + line.slice(sub.start, sub.end) + mark + line.slice(sub.end);
      })
      .join('\n');
    const out = text.slice(0, start) + wrapped + text.slice(end);
    return { text: out, start: start + n, end: start + wrapped.length - n };
  }
  const out = text.slice(0, start) + mark + selected + mark + text.slice(end);
  return { text: out, start: start + n, end: end + n };
}

function escapeLinkLabel(label: string): string {
  return label.replace(/\\.|([[\]])/g, (all, bracket: string | undefined) => (bracket ? `\\${bracket}` : all));
}

function encodeLinkHref(href: string): string {
  let clean = href.trim().replace(/ /g, '%20');
  let depth = 0;
  let balanced = true;
  for (const ch of clean) {
    if (ch === '(') depth += 1;
    else if (ch === ')') {
      if (depth === 0) {
        balanced = false;
        break;
      }
      depth -= 1;
    }
  }
  if (!balanced || depth !== 0) {
    clean = clean.replace(/\(/g, '%28').replace(/\)/g, '%29');
  }
  return clean;
}

/** Replaces the selection with a link to `href` showing `label`, else the selected text, else `href`; the link's text ends selected. */
export function linkAt(text: string, range: TextRange, href: string, label: string): FormattedText {
  const rep = range.start < range.end && !label ? trimSelection(text, range) : range;
  const replaceRange = rep.start < rep.end ? rep : range;
  const rawShown = label || text.slice(replaceRange.start, replaceRange.end).trim() || href.trim();
  const shown = escapeLinkLabel(rawShown);
  const safeHref = encodeLinkHref(href);
  const out = `${text.slice(0, replaceRange.start)}[${shown}](${safeHref})${text.slice(replaceRange.end)}`;
  return { text: out, start: replaceRange.start + 1, end: replaceRange.start + 1 + shown.length };
}

/**
 * Breaks a line at the selection, which goes. A mark open across the break is closed before it and
 * opened again after, so both halves keep their formatting; a half left with nothing inside a mark
 * drops that mark.
 */
export function splitAt(text: string, range: TextRange, marks: readonly string[]): readonly [string, string] {
  const sLine = lineBoundsAt(text, range.start);
  const sParsed = sourceMarks(text.slice(sLine.lineStart, sLine.lineEnd), 'jinshu');
  const startSpans = marks
    .flatMap(mark => markSpansOnLine(text, sLine.lineStart, sLine.lineEnd, mark, sParsed))
    .filter(s => s.open + s.openLen <= range.start && range.start <= s.close)
    .sort((a, b) => b.open - a.open);

  const eLine = range.end === range.start ? sLine : lineBoundsAt(text, range.end);
  const eParsed = range.end === range.start ? sParsed : sourceMarks(text.slice(eLine.lineStart, eLine.lineEnd), 'jinshu');
  const endSpans = marks
    .flatMap(mark => markSpansOnLine(text, eLine.lineStart, eLine.lineEnd, mark, eParsed))
    .filter(s => s.open + s.openLen <= range.end && range.end <= s.close)
    .sort((a, b) => a.close - b.close);

  let before = text.slice(0, range.start);
  for (const s of startSpans) {
    if (before.length === s.open + s.openLen) before = before.slice(0, s.open);
    else before += s.mark;
  }

  let after = text.slice(range.end);
  let afterAt = range.end;
  for (const s of endSpans) {
    if (afterAt === s.close) {
      after = after.slice(s.closeLen);
      afterAt += s.closeLen;
    } else {
      after = s.mark + after;
    }
  }
  return [before, after];
}

// A Chinese keyboard's marks, read as the half-width ones the line-start rules match. Full-width ASCII
// (U+FF01–FF5E) shifts down; these have no full-width twin.
const KEYBOARD_MARKS: Readonly<Record<string, string>> = { '　': ' ', '》': '>', '【': '[', '】': ']', '·': '`' };

/**
 * `text` with a Chinese keyboard's marks read as half-width (`＃` `#`, `》` `>`, `【】` `[]`, `·` a
 * backtick, a leading `—— ` as `- `); `typed(rest)` gives back, as typed, the part of `text` that a
 * trailing `rest` of the read text covers, so the words after a marker keep their own punctuation.
 */
export function readLineStart(text: string): { readonly text: string; readonly typed: (rest: string) => string } {
  let read = '';
  const from: number[] = [];
  let i = 0;
  if (text.startsWith('—— ') || text.startsWith('——\u3000')) {
    read = '-';
    from.push(0);
    i = 2;
  }
  for (; i < text.length; i += 1) {
    const c = text[i];
    const code = c.charCodeAt(0);
    read += code >= 0xff01 && code <= 0xff5e ? String.fromCharCode(code - 0xfee0) : (KEYBOARD_MARKS[c] ?? c);
    from.push(i);
  }
  from.push(text.length);
  return { text: read, typed: rest => text.slice(from[read.length - rest.length]) };
}

const URL_START_RE = /(?:https?:\/\/[\w-]|www\.[\w-]+\.[\w-])/i;
const URL_CHAR_RE = /[\w\-.~:/?#@!$&'()*+,;=%[\]]/;
// Sentence punctuation, Latin or Chinese, after a URL ends the sentence, not the address.
const URL_TRAIL_RE = /[.,;:!?'"*\]。，、；：！？…”’）》」』】]/;
const PAIRED_CLOSERS = ['~~', '==', '++', '~'] as const;

/**
 * The bare URL that ends at `at` in `text`, give or take sentence punctuation after it (`.`, `)`, `。`,
 * `，` stay outside), with the address it links to; null inside a code span, a link's shorthand or a
 * `<url>`.
 */
export function urlEndingAt(text: string, at: number): { readonly start: number; readonly end: number; readonly href: string } | null {
  const lineStart = text.lastIndexOf('\n', at - 1) + 1;
  const line = text.slice(lineStart, at);
  const word = /\S+$/.exec(line);
  if (!word) return null;
  const found = URL_START_RE.exec(word[0]);
  if (!found) return null;
  const before = line.slice(0, word.index + found.index);
  if (/(?:\w|\]\(|<|\[)$/.test(before) || (before.match(/`/g)?.length ?? 0) % 2 === 1) return null;
  const tail = word[0].slice(found.index);
  let end = 0;
  while (end < tail.length && URL_CHAR_RE.test(tail[end])) end += 1;
  const unbalanced = (url: string) => (url.match(/\)/g)?.length ?? 0) > (url.match(/\(/g)?.length ?? 0);
  let strippedCloser = true;
  while (end > 0 && strippedCloser) {
    strippedCloser = false;
    while (end > 0 && (URL_TRAIL_RE.test(tail[end - 1]) || (tail[end - 1] === ')' && unbalanced(tail.slice(0, end))))) {
      end -= 1;
      strippedCloser = true;
    }
    for (const closer of PAIRED_CLOSERS) {
      if (end > closer.length && tail.slice(0, end).endsWith(closer) && before.includes(closer)) {
        end -= closer.length;
        strippedCloser = true;
        break;
      }
    }
  }
  const url = tail.slice(0, end);
  const allowedTrailing = (rest: string) => {
    let rem = rest;
    for (const closer of PAIRED_CLOSERS) if (before.includes(closer)) rem = rem.split(closer).join('');
    return [...rem].every(c => URL_TRAIL_RE.test(c) || c === ')' || c === '^');
  };
  if (!URL_START_RE.test(url) || !allowedTrailing(tail.slice(end))) return null;
  const start = lineStart + word.index + found.index;
  return { start, end: start + url.length, href: /^www\./i.test(url) ? `https://${url}` : url };
}

/**
 * The one span that turns `before` into `after`: what their common start and end leave, never
 * splitting a surrogate pair. What a field's `replaceRange` takes, so a format is one undo step.
 */
export function changedSpan(before: string, after: string): { readonly start: number; readonly end: number; readonly text: string } {
  const low = (s: string, i: number) => i > 0 && i < s.length && /[\uDC00-\uDFFF]/.test(s[i]);
  let start = 0;
  const shorter = Math.min(before.length, after.length);
  while (start < shorter && before[start] === after[start]) start += 1;
  while (low(before, start) || low(after, start)) start -= 1;
  let tail = 0;
  while (tail < shorter - start && before[before.length - 1 - tail] === after[after.length - 1 - tail]) tail += 1;
  while (low(before, before.length - tail) || low(after, after.length - tail)) tail -= 1;
  return { start, end: before.length - tail, text: after.slice(start, after.length - tail) };
}
