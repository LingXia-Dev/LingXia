/**
 * The editor's inline shorthand. Parsing and printing live in the schema's one inline codec (shared with
 * Markdown files); this module re-exports them and adds what the format bar, the link panel and the keys
 * do to a field's text. Each reads the text as inlines, changes those and writes them back, so what the
 * person sees is what is edited.
 */
import { addressesIn, atomsIn, heldMarks, inlinesToShorthand, openShorthand, readShorthand, shorthandToInlines, sourceMarks, sourceSegments, type HeldAddresses, type HeldMarks, type HeldRun, type ReadLetters } from '../schema/inlineMarkdown';
import type { InlineDialect, SegmentMarks, SourceGroup, SourceMark, SourceMarks, SourcePart, SourceSegment } from '../schema/inlineMarkdown';
import { inlinePlainProjection, splitInlinesAt } from '../schema/ops';
import { movedTo, withEdit, type TextEdit } from './textEdits';
import type { TextOp } from '../source/wire';
import { inlineLength, isInlineRun } from '../schema/helpers';
import type { Inline, InlineAtom, InlineRun } from '../schema/types';
import { normalizeInlines, validateLink } from '../schema/validate';

export type { HeldMarks, HeldRun, ReadLetters };
export { addressesIn, atomsIn, heldMarks, inlinesToShorthand, openShorthand, readShorthand, shorthandToInlines, sourceMarks, sourceSegments };
export type { InlineDialect, SegmentMarks, SourceGroup, SourceMark, SourceMarks, SourcePart, SourceSegment };

/** A selection in a field's text: UTF-16 offsets, `start <= end`, equal for a caret. */
export interface TextRange {
  readonly start: number;
  readonly end: number;
}

/** What a field's text is read with: its document's dialect, and the atoms its tokens stand for. */
export interface ShorthandOptions {
  readonly dialect?: InlineDialect;
  readonly existingAtoms?: readonly InlineAtom[];
  readonly addresses?: HeldAddresses;
  readonly held?: HeldMarks;
}

/** The shorthand mark delimiters, longest of each family first. */
export const SHORTHAND_MARKS = ['**', '*', '++', '~~', '`', '==', '^', '~'] as const;
export type ShorthandMark = (typeof SHORTHAND_MARKS)[number];

const MARK_FIELDS = {
  '**': { bold: true },
  '*': { italic: true },
  '++': { underline: true },
  '~~': { strike: true },
  '`': { code: true },
  '==': { highlight: 'accent' },
  '^': { script: 'super' },
  '~': { script: 'sub' },
} as const satisfies Record<ShorthandMark, SegmentMarks>;

const MARK_NAMES: Readonly<Record<ShorthandMark, SourceMark>> = {
  '**': 'bold',
  '*': 'italic',
  '++': 'underline',
  '~~': 'strike',
  '`': 'code',
  '==': 'highlight',
  '^': 'super',
  '~': 'sub',
};

/** A field's text after a format, with the selection to show in it. */
export interface FormattedText extends TextRange {
  readonly text: string;
}

const inside = (at: number, group: SourceGroup): boolean => group.inner !== undefined && group.inner.start <= at && at <= group.inner.end;

// ---------------------------------------------------------------------------
// Offsets: a place in the source, and in the inlines it spells
// ---------------------------------------------------------------------------

/** Where each unit of the inlines is in the source: a UTF-16 unit of text, a line break, or a whole formula or atom. */
interface UnitSpan extends TextRange {
  readonly marks: SegmentMarks;
  readonly whole?: true;
}

function unitsOf(parsed: SourceMarks): UnitSpan[] {
  const units: UnitSpan[] = [];
  const objects = parsed.groups.filter(g => g.mark === 'math' || g.mark === 'atom').sort((a, b) => a.start - b.start);
  let at = 0;
  for (const { marks, parts } of parsed.segments) {
    for (const part of parts) {
      const end = at + part.text.length;
      if (marks.math || marks.atom) {
        while (objects.length > 0 && objects[0].start < end) {
          const { start, end: past } = objects.shift()!;
          units.push({ start, end: past, marks, whole: true });
        }
      } else if (!part.shorthand) {
        for (let i = at; i < end; i += 1) units.push({ start: i, end: i + 1, marks });
      }
      at = end;
    }
  }
  return units;
}

/** How many units come before `at`; from inside a formula or atom, which never breaks, the ones to its end, or with `keep` to its start. */
function unitOffset(units: readonly UnitSpan[], at: number, keep?: 'start'): number {
  let n = 0;
  while (n < units.length && (units[n].end <= at || (units[n].whole && units[n].start < at && keep === undefined))) n += 1;
  return n;
}

/** The caret's place after `offset` units: past the delimiters that close there, before those that open. */
function caretPlace(parsed: SourceMarks, units: readonly UnitSpan[], offset: number): number {
  if (offset <= 0 || units.length === 0) return 0;
  let at = units[Math.min(offset, units.length) - 1].end;
  for (let next = at; ; at = next) {
    for (const g of parsed.groups) if (g.inner?.end === next && g.end > next) next = g.end;
    if (next === at) return at;
  }
}

/** Where the caret goes in `text` to stand just past `head`, the inlines it starts with. */
export function offsetPast(head: readonly Inline[], text: string, options?: ShorthandOptions): number {
  const parsed = sourceMarks(text, options?.dialect, options);
  return caretPlace(parsed, unitsOf(parsed), inlinePlainProjection(head).length);
}

/** A field's text read once: its inlines, and where each of them is in the source. */
function read(text: string, options: ShorthandOptions | undefined) {
  const parsed = sourceMarks(text, options?.dialect, options);
  return { parsed, units: unitsOf(parsed), runs: shorthandToInlines(text, options) };
}

/** Writes `runs` back as the field's text, with units `start` to `end` selected. */
function written(runs: readonly Inline[], start: number, end: number, { held: _, ...options }: ShorthandOptions = {}): FormattedText {
  const text = inlinesToShorthand(normalizeInlines(runs), options);
  const parsed = sourceMarks(text, options?.dialect, options);
  const units = unitsOf(parsed);
  if (start < end && end <= units.length) return { text, start: units[start].start, end: units[end - 1].end };
  const at = caretPlace(parsed, units, start);
  return { text, start: at, end: at };
}

/** `shown`, written to be read with `was`, as a field that is read with `now` shows it. */
export function respelled(shown: FormattedText, was: ShorthandOptions, now: ShorthandOptions): FormattedText {
  const isSame = (key: keyof HeldAddresses) => [...(was.addresses?.[key] ?? [])].join(' ') === [...(now.addresses?.[key] ?? [])].join(' ');
  if (isSame('linked') && isSame('plain') && isSame('blank')) return shown;
  const { units, runs } = read(shown.text, was);
  return written(runs, unitOffset(units, shown.start), unitOffset(units, shown.end), now);
}

export function selectedRuns(text: string, range: TextRange, options: ShorthandOptions): Inline[] {
  const { units, runs } = read(text, options);
  const from = unitOffset(units, range.start);
  const to = unitOffset(units, range.end, 'start');
  // A piece of a token or a delimiter alone is still text.
  if (from >= to || units.some(unit => unit.whole && unit.start < range.end && unit.end > range.start && (unit.start < range.start || unit.end > range.end))) {
    return [{ text: text.slice(range.start, range.end) }];
  }
  return cut(runs, from, to)[1];
}

function cut(runs: readonly Inline[], from: number, to: number): [Inline[], Inline[], Inline[]] {
  const [before, rest] = splitInlinesAt(runs, from);
  const [middle, after] = splitInlinesAt(rest, to - from);
  return [before, middle, after];
}

// ---------------------------------------------------------------------------
// Marks
// ---------------------------------------------------------------------------

const holds = (marks: SegmentMarks, mark: ShorthandMark): boolean => {
  const [key, value] = Object.entries(MARK_FIELDS[mark])[0] as [keyof SegmentMarks, unknown];
  return key === 'highlight' ? marks.highlight !== undefined : marks[key] === value;
};

/** The units a selection holds, without the spaces around them. */
function selectedUnits(text: string, units: readonly UnitSpan[], range: TextRange): { readonly from: number; readonly to: number } {
  let from = unitOffset(units, range.start);
  let to = Math.max(from, unitOffset(units, range.end));
  const blank = (unit: UnitSpan) => !unit.whole && /\s/.test(text[unit.start]);
  while (to > from && blank(units[to - 1])) to -= 1;
  while (from < to && blank(units[from])) from += 1;
  return { from, to };
}

const isText = (text: string, unit: UnitSpan) => !unit.whole && text[unit.start] !== '\n';

/** Whether every selected character carries `mark`. */
function allHold(text: string, units: readonly UnitSpan[], from: number, to: number, mark: ShorthandMark): boolean {
  const chars = units.slice(from, to).filter(unit => isText(text, unit));
  return chars.length > 0 && chars.every(unit => holds(unit.marks, mark));
}

/** The marks that hold the caret, or every selected character: those a press of their button takes off. */
export function marksAt(text: string, range: TextRange, options?: ShorthandOptions): ShorthandMark[] {
  const parsed = sourceMarks(text, options?.dialect, options);
  if (range.start === range.end) {
    return SHORTHAND_MARKS.filter(mark => parsed.groups.some(g => g.mark === MARK_NAMES[mark] && inside(range.start, g)));
  }
  const units = unitsOf(parsed);
  const { from, to } = selectedUnits(text, units, range);
  return SHORTHAND_MARKS.filter(mark => allHold(text, units, from, to, mark));
}

const WORD_RE = /[\p{L}\p{M}\p{N}_'’\u200c\u200d-]/u;
/** Scripts written without spaces: nothing in them tells where a word ends. */
const UNSPACED_RE = /[\p{scx=Han}\p{scx=Hiragana}\p{scx=Katakana}\p{scx=Bopomofo}\p{scx=Yi}\p{scx=Thai}\p{scx=Lao}\p{scx=Khmer}\p{scx=Myanmar}\p{scx=Tibetan}]/u;
const isInWord = (char: string) => WORD_RE.test(char) && !(UNSPACED_RE.test(char) && /[\p{L}\p{M}]/u.test(char));

/** The units of the word around `at`; empty between words and in text written without spaces. */
function wordAround(plain: string, at: number): { readonly from: number; readonly to: number } {
  let from = at;
  let to = at;
  while (from > 0) {
    const step = from > 1 && /[\uDC00-\uDFFF]/.test(plain[from - 1]) ? 2 : 1;
    if (!isInWord(plain.slice(from - step, from))) break;
    from -= step;
  }
  while (to < plain.length) {
    const step = plain.codePointAt(to)! > 0xffff ? 2 : 1;
    if (!isInWord(plain.slice(to, to + step))) break;
    to += step;
  }
  return { from, to };
}

function withMark(runs: readonly Inline[], mark: ShorthandMark, on: boolean): Inline[] {
  const fields = MARK_FIELDS[mark];
  return runs.map(run => {
    if (!isInlineRun(run)) return run;
    if (on) return { ...run, ...fields };
    const rest: Record<string, unknown> = { ...run };
    for (const key of Object.keys(fields)) delete rest[key];
    return rest as unknown as Inline;
  });
}

/**
 * Turns a mark on or off where the person is: a caret inside a marked span takes it off that span, a
 * selection that carries it throughout loses it, any other selection gets it; a caret in a word marks
 * that word; elsewhere a selected placeholder goes in, so typing replaces it. The selection stays on the
 * same text.
 */
export function toggleMarkAt(text: string, range: TextRange, mark: ShorthandMark, placeholder: string, options?: ShorthandOptions): FormattedText {
  const { parsed, units, runs } = read(text, options);
  const apply = (from: number, to: number, on: boolean, start: number, end: number) => {
    const [before, middle, after] = cut(runs, from, to);
    return written([...before, ...withMark(middle, mark, on), ...after], start, end, options);
  };

  if (range.start < range.end) {
    const { from, to } = selectedUnits(text, units, range);
    if (from === to) return { text, start: range.start, end: range.end };
    return apply(from, to, !allHold(text, units, from, to, mark), from, to);
  }

  const at = unitOffset(units, range.start);
  const held = parsed.groups.filter(g => g.mark === MARK_NAMES[mark] && inside(range.start, g)).sort((a, b) => b.start - a.start)[0];
  if (held) return apply(unitOffset(units, held.inner!.start), unitOffset(units, held.inner!.end), false, at, at);

  const word = wordAround(inlinePlainProjection(runs), at);
  if (word.from < word.to) {
    const next = apply(word.from, word.to, true, word.from, word.to);
    // The caret stays in the word, inside the new delimiters.
    const place = at === word.from ? next.start : at === word.to ? next.end : apply(word.from, word.to, true, at, at).start;
    return { text: next.text, start: place, end: place };
  }
  const [before, , after] = cut(runs, at, at);
  // Between two characters with the same marks, the placeholder takes them too.
  const around = at > 0 && at < units.length && units[at - 1].end === units[at].start ? runAt(runs, at) : undefined;
  const seed = withMark([{ ...around, text: placeholder }], mark, true);
  return written([...before, ...seed, ...after], at, at + placeholder.length, options);
}

/** The run that unit `at` and the one before it are both in. */
function runAt(runs: readonly Inline[], at: number): InlineRun | undefined {
  let cursor = 0;
  for (const run of runs) {
    const length = isInlineRun(run) ? run.text.length : 1;
    if (cursor < at && at < cursor + length) return isInlineRun(run) ? run : undefined;
    cursor += length;
  }
  return undefined;
}

// ---------------------------------------------------------------------------
// Links
// ---------------------------------------------------------------------------

/** What a link panel opened at a selection works on. */
export interface LinkTarget {
  /** The words to link: the link's own around the caret, else the selected ones; `''` where a new link goes in. */
  readonly label: string;
  /** The address of the link that is there; absent when there is none. */
  readonly href?: string;
}

interface LinkUnits extends LinkTarget {
  readonly from: number;
  readonly to: number;
}

function linkUnits(text: string, range: TextRange, { parsed, units, runs }: ReturnType<typeof read>): LinkUnits {
  const plain = inlinePlainProjection(runs);
  const shown = (from: number, to: number) => plain.slice(from, to).replace(/\n/g, ' ');
  // Just past a link still means that link: its address and brackets are not on screen.
  const group = parsed.groups.find(g => g.mark === 'link' && g.inner!.start <= range.start && range.end <= g.end);
  if (group) {
    const from = unitOffset(units, group.inner!.start);
    const to = unitOffset(units, group.end);
    const href = units.slice(from, to).find(unit => unit.marks.link)?.marks.link;
    if (href) return { from, to, label: shown(from, to), href };
  }
  const { from, to } = selectedUnits(text, units, range);
  const selected = units.slice(from, to);
  const href = selected[0]?.marks.link;
  return { from, to, label: shown(from, to), ...(href && selected.every(unit => unit.marks.link === href) ? { href } : {}) };
}

/** The link or words a link panel opened at `range` shows. */
export function linkTargetAt(text: string, range: TextRange, options?: ShorthandOptions): LinkTarget {
  const { label, href } = linkUnits(text, range, read(text, options));
  return { label, ...(href ? { href } : {}) };
}

/**
 * Points what `linkTargetAt` finds at `range` to `href`, showing `label`: words left as they were keep
 * their marks, and with nothing there the link goes in at the caret, showing its address when it has no
 * label. Selected words stay selected; otherwise the caret ends past the link.
 */
export function linkAt(text: string, range: TextRange, href: string, label: string, options?: ShorthandOptions): FormattedText {
  const field = read(text, options);
  const target = linkUnits(text, range, field);
  const [before, middle, after] = cut(field.runs, target.from, target.to);
  const link = href.trim();
  const kept = target.from < target.to && (label === '' || label === target.label);
  let linked: Inline[];
  if (kept) linked = middle.map(run => (isInlineRun(run) ? { ...run, link } : run));
  else {
    const { text: _, ...marks } = middle.find(isInlineRun) ?? runAt(field.runs, target.from) ?? { text: '' };
    linked = [{ ...marks, text: label || link, link }];
  }
  const end = target.from + inlinePlainProjection(linked).length;
  return written([...before, ...linked, ...after], range.start < range.end ? target.from : end, end, options);
}

/** Puts a formula in the place of what is selected; the caret stands past it. */
export function mathAt(text: string, range: TextRange, latex: string, options?: ShorthandOptions): FormattedText {
  const { units, runs } = read(text, options);
  const [before, , after] = cut(runs, unitOffset(units, range.start), unitOffset(units, range.end));
  const past = unitOffset(units, range.start) + 1;
  return written([...before, { math: latex }, ...after], past, past, options);
}

/** Puts `words` behind what is selected, as letters. */
export function wordsAfter(text: string, range: TextRange, words: string, options?: ShorthandOptions): FormattedText {
  const field = read(text, options);
  const [before, , after] = cut(field.runs, linkUnits(text, range, field).to, linkUnits(text, range, field).to);
  const linked: Inline = { text: before.length > 0 ? ` ${words}` : words };
  return written([...before, linked, ...after], range.end, range.end, options);
}

/** Takes the link at `range` off its words, which stay. */
export function unlinkAt(text: string, range: TextRange, options?: ShorthandOptions): FormattedText {
  const field = read(text, options);
  const { from, to } = linkUnits(text, range, field);
  const [before, middle, after] = cut(field.runs, from, to);
  const plain = middle.map(run => {
    if (!isInlineRun(run)) return run;
    const { link: _, ...rest } = run;
    return rest;
  });
  return written([...before, ...plain, ...after], range.start < range.end ? from : to, to, options);
}

/** An address as a link keeps it, or why it cannot be one. */
export type LinkAddress =
  | { readonly href: string }
  | { readonly problem: 'address' | 'section' | 'app' }
  | { readonly problem: 'scheme'; readonly scheme: string };

const HOST_RE = /^(?:(?:[\p{L}\p{N}](?:[\p{L}\p{N}-]*[\p{L}\p{N}])?\.)+[\p{L}\p{N}-]{2,}|localhost|\d{1,3}(?:\.\d{1,3}){3}|\[[\da-f:.]+\])(?::\d{1,5})?(?=[/?#]|$)/iu;

/**
 * Reads what a person typed as an address: `x.dev/a` gets `https://`, a mail address `mailto:`, and what
 * no link can hold comes back with the reason.
 */
export function linkAddress(
  typed: string,
  options?: { readonly allowedLxApps?: readonly string[]; readonly hasTarget?: (id: string) => boolean },
): LinkAddress {
  const address = typed.trim().replace(/\s/g, '%20');
  if (address.startsWith('#')) {
    const id = address.slice(1);
    return validateLink(address) === null && (options?.hasTarget?.(id) ?? true) ? { href: address } : { problem: 'section' };
  }
  const bare = address.replace(/^\/\//, '');
  if (HOST_RE.test(bare)) return { href: `${/^(?:localhost|127\.|\[)/i.test(bare) ? 'http' : 'https'}://${bare}` };
  if (/^[^\s@/:]+@[^\s@/:]+\.[^\s@/:]+$/.test(address)) return { href: `mailto:${address}` };
  const [, scheme, rest] = /^([a-z][a-z\d+.-]*):(.*)$/is.exec(address) ?? [];
  if (scheme === undefined) return { problem: 'address' };
  if (/^lx$/i.test(scheme)) return validateLink(address, options) === null ? { href: address } : { problem: 'app' };
  if (validateLink(address, options) !== null) return { problem: 'scheme', scheme };
  const reaches = /^https?$/i.test(scheme) ? /^\/\/[^/?#%]+/.test(rest) : rest !== '' && !rest.startsWith('?');
  return reaches ? { href: address } : { problem: 'address' };
}

/**
 * The field after pasting `pasted`, when that is one web or mail address: selected words link to it, and
 * at a caret it goes in as a link to itself. Null when it is anything else, or goes into code or a link.
 */
export function pasteLinkAt(text: string, range: TextRange, pasted: string, options?: ShorthandOptions): FormattedText | null {
  const url = pasted.trim();
  if (!/^(?:https?:\/\/|www\.|mailto:)\S+$/i.test(url)) return null;
  const address = linkAddress(url);
  if ('problem' in address) return null;
  if (marksAt(text, range, options).includes('`')) return null;
  if (range.start === range.end && linkTargetAt(text, range, options).href !== undefined) return null;
  return linkAt(text, range, address.href, range.start === range.end ? url : '', options);
}

// ---------------------------------------------------------------------------
// Breaking a block
// ---------------------------------------------------------------------------

/**
 * Breaks a field's text at the selection, which goes: the inlines on each side, so a mark or link open
 * across the break is on both halves and joining them again gives back the text. A formula or atom the
 * selection only touches stays whole.
 */
export function splitAt(text: string, range: TextRange, options?: ShorthandOptions): readonly [Inline[], Inline[]] {
  const { units, runs } = read(text, options);
  const from = unitOffset(units, range.start);
  const to = range.start === range.end ? from : Math.max(from, unitOffset(units, range.end, 'start'));
  const [before, , after] = cut(runs, from, to);
  return [normalizeInlines(before), normalizeInlines(after)];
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

/** Where an inline `text` op (`from`–`to`) stands in a field's shorthand `before`, turning it into `after`. */
function textSpanAt(before: string, after: string, from: number, to: number, options?: ShorthandOptions): { readonly start: number; readonly end: number; readonly text: string } | null {
  const parsed = sourceMarks(before, options?.dialect, options);
  const units = unitsOf(parsed);
  const edges = (at: number) => (at <= 0 ? [0, ...(units[0] ? [units[0].start] : [])] : at >= units.length ? [before.length, units[units.length - 1]?.end ?? before.length] : [caretPlace(parsed, units, at), units[at - 1].end, units[at].start]);
  for (const start of edges(from)) for (const end of edges(to)) {
    if (start > end) continue;
    const tail = before.length - end;
    if (after.length >= start + tail && before.slice(0, start) === after.slice(0, start) && before.slice(end) === after.slice(after.length - tail)) {
      return { start, end, text: after.slice(start, after.length - tail) };
    }
  }
  return null;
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

type Span = ReturnType<typeof changedSpan>;

/** Prefer an equally short edit before the selected words to one that cuts through them. */
function spanAround(before: string, after: string, range: TextRange): Span {
  const span = changedSpan(before, after);
  if (span.start >= wordAround(before, range.end).to) return span;
  const end = wordAround(before, range.start).from;
  const start = end - (span.end - span.start);
  if (start < 0 || start >= span.start || before.slice(end) !== after.slice(start + span.text.length)) return span;
  return { start, end, text: after.slice(start, start + span.text.length) };
}

/** Replay a field's edits in shorthand, using their positions only if they explain the whole change. */
export function textSpans(ops: readonly TextOp[], runs: readonly Inline[], before: string, ours: string, merged: string, own: readonly TextEdit[], inHeading: boolean, options: (runs: readonly Inline[]) => ShorthandOptions): Span[] | undefined {
  if (!ops.length) return;
  const spans: Span[] = [];
  for (const { from, to, insert } of ops) {
    // A replacement of the whole field says nothing about which letters stayed.
    if (!from && to && to === inlineLength(runs) && insert.length) return;
    const next = normalizeInlines([...splitInlinesAt(runs, from)[0], ...insert, ...splitInlinesAt(runs, to)[1]], { inHeading });
    const text = inlinesToShorthand(next, options(next));
    const span = textSpanAt(before, text, from, to, options(runs));
    if (!span) return;
    spans.push(span);
    runs = next;
    before = text;
  }
  if (!own.length) return before === merged ? spans : undefined;
  const shifted: Span[] = [];
  // Last first, so positions in our text stay valid.
  for (const { from, to, text } of spans.reduce(withEdit, [] as readonly TextEdit[]).slice().reverse()) {
    const start = movedTo(own, from);
    if (start === undefined || (to > from && movedTo(own, to - 1) !== start + to - from - 1)) return;
    const end = start + to - from;
    shifted.push({ start, end, text });
    ours = ours.slice(0, start) + text + ours.slice(end);
  }
  return ours === merged ? shifted : undefined;
}

// A link's address is one piece: what formatting puts around words.
const PIECES = /\]\([^)\s]*\)|[^]/g;
const isMark = (piece: string | undefined) => piece !== undefined && (piece.length > 1 || '*+~`=^${}[]\\'.includes(piece));

/** What formatting put in and took out, each place in the text as the ones before left it; undefined when words changed too. */
export function markSpans(before: string, after: string): readonly Span[] | undefined {
  const whole = changedSpan(before, after);
  const [from, to] = [before.slice(whole.start, whole.end).match(PIECES) ?? [], whole.text.match(PIECES) ?? []];
  const spans: Span[] = [];
  let at = whole.start;
  for (let i = 0, j = 0; i < from.length || j < to.length;) {
    if (from[i] === to[j]) {
      at += from[i].length;
      i += 1;
      j += 1;
    } else if (isMark(to[j])) {
      spans.push({ start: at, end: at, text: to[j] });
      at += to[j].length;
      j += 1;
    } else if (isMark(from[i])) {
      spans.push({ start: at, end: at + from[i].length, text: '' });
      i += 1;
    } else return undefined;
  }
  return spans;
}

/** The same selection after an edit beside it: what is put in at its edges stays outside, and after a bare caret. */
export function movedRange(before: string, after: string, range: TextRange, edits?: readonly Span[]): TextRange {
  if (before === after && !edits?.length) return range;
  const spans = edits?.length ? edits : [spanAround(before, after, range)];
  return spans.reduce<TextRange>((cur, span) => {
    const delta = span.text.length - (span.end - span.start);
    const move = (at: number, right: boolean) => (at < span.start || (!right && at === span.start) ? at : Math.max(span.start + span.text.length, at + delta));
    return { start: move(cur.start, cur.start < cur.end), end: move(cur.end, false) };
  }, range);
}
