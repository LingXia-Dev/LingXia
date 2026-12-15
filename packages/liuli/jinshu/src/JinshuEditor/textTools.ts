/** Find and replace, and spacing between CJK and Latin text: the pure halves of the editor's text commands. */
import { isInlineRun } from '../schema/helpers';
import type { Inline, InlineRun } from '../schema/types';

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

// ---------------------------------------------------------------------------------------------
// Space between CJK and Latin text

/** `open` and `close` are a link's brackets in shorthand, `[` and `](…)`; marks are looked through. */
type Kind = 'cjk' | 'latin' | 'mark' | 'open' | 'close' | 'other';
interface Token {
  readonly at: number;
  readonly end: number;
  readonly kind: Kind;
}

const CJK_CHAR = /[\p{Script=Han}\p{Script=Hiragana}\p{Script=Katakana}\p{Script=Hangul}]/u;
const LATIN_CHAR = /[\p{Script=Latin}0-9]/u;
const kindOfChar = (ch: string): Kind => (CJK_CHAR.test(ch) ? 'cjk' : LATIN_CHAR.test(ch) ? 'latin' : 'other');

function edgeKindsOfSpan(inner: string, isMath = false): readonly [Kind, Kind] {
  const cleaned = isMath ? inner.replace(/^\\(?=[A-Za-z])/, '') : inner;
  const trimmed = cleaned.trim();
  if (!trimmed) return ['other', 'other'];
  const chars = [...trimmed];
  return [kindOfChar(chars[0]), kindOfChar(chars[chars.length - 1])];
}

function charTokens(text: string, offset: number, out: Token[], kind?: Kind): void {
  let at = offset;
  for (const ch of text) {
    out.push({ at, end: at + ch.length, kind: kind ?? kindOfChar(ch) });
    at += ch.length;
  }
}

/**
 * Where a space goes between CJK and Latin text touching it. Marks between the two are looked
 * through, and the space goes on the CJK side, so it lands outside them ("中文 **bold**"), or just
 * outside a link's bracket between them. Only pairs inside `[from, to)` count.
 */
function spacePoints(tokens: readonly Token[], from: number, to: number): number[] {
  const out: number[] = [];
  let prev: Token | undefined;
  let gap: Token[] = [];
  for (const tok of tokens) {
    if (tok.kind === 'mark' || tok.kind === 'open' || tok.kind === 'close') {
      gap.push(tok);
      continue;
    }
    if (prev && prev.at >= from && tok.end <= to && ((prev.kind === 'cjk' && tok.kind === 'latin') || (prev.kind === 'latin' && tok.kind === 'cjk'))) {
      const close = [...gap].reverse().find(t => t.kind === 'close');
      const open = gap.find(t => t.kind === 'open');
      out.push(close ? close.end : open ? open.at : prev.kind === 'cjk' ? prev.end : tok.at);
    }
    prev = tok;
    gap = [];
  }
  return out;
}

// Spans of shorthand nothing is spaced inside: code, math, atoms, autolinks; a link's
// destination is looked through, as its brackets are. Code and math space against CJK neighbors.
const SHORTHAND_SPANS = /(`+)([\s\S]*?)\1|\$([^$\n]+)\$|⟦[^⟧]*⟧|<[a-z][a-z0-9+.-]*:[^>\s]*>|(\]\([^)\s]*\))/giu;
const SHORTHAND_MARK_CHARS = new Set(['*', '~', '=', '+', '^', ']']);

/**
 * The editor's shorthand with a space added between CJK and Latin text inside `[from, to)`, leaving
 * inline code, math, atoms and link destinations alone inside, and where the range ends up.
 */
export function spaceCjkShorthand(text: string, from = 0, to = text.length): { readonly text: string; readonly start: number; readonly end: number; readonly count: number } {
  const tokens: Token[] = [];
  let cursor = 0;
  for (const m of text.matchAll(SHORTHAND_SPANS)) {
    for (const t of tokenizeShorthand(text.slice(cursor, m.index), cursor)) tokens.push(t);
    const start = m.index;
    const end = start + m[0].length;
    if (m[4]) {
      tokens.push({ at: start, end, kind: 'close' });
    } else if (m[1] !== undefined || m[3] !== undefined) {
      const [leftKind, rightKind] = edgeKindsOfSpan(m[2] ?? m[3] ?? '', m[3] !== undefined);
      if (leftKind === rightKind || end - start < 2) {
        tokens.push({ at: start, end, kind: leftKind });
      } else {
        tokens.push({ at: start, end: start + 1, kind: leftKind });
        tokens.push({ at: start + 1, end: end - 1, kind: 'other' });
        tokens.push({ at: end - 1, end, kind: rightKind });
      }
    } else {
      tokens.push({ at: start, end, kind: 'other' });
    }
    cursor = end;
  }
  for (const t of tokenizeShorthand(text.slice(cursor), cursor)) tokens.push(t);
  const points = spacePoints(tokens, from, to);
  let out = text;
  for (const at of [...points].reverse()) out = `${out.slice(0, at)} ${out.slice(at)}`;
  return { text: out, start: from, end: to + points.length, count: points.length };
}

function tokenizeShorthand(text: string, offset: number): Token[] {
  const out: Token[] = [];
  charTokens(text, offset, out);
  return out.map(t => {
    const ch = text.slice(t.at - offset, t.end - offset);
    return ch === '[' ? { ...t, kind: 'open' as const } : SHORTHAND_MARK_CHARS.has(ch) ? { ...t, kind: 'mark' as const } : t;
  });
}

/** A space to insert into a field's runs: its offset, and the marks both neighbors share. */
export interface SpaceInsert {
  readonly at: number;
  readonly marks: Omit<InlineRun, 'text'>;
}

/** Where `runs` need a space between CJK and Latin text; inline code, math and atoms are left alone inside. */
export function cjkSpaceInserts(runs: readonly Inline[]): SpaceInsert[] {
  const tokens: Token[] = [];
  const startMap = new Map<number, Omit<InlineRun, 'text'>>();
  const endMap = new Map<number, Omit<InlineRun, 'text'>>();
  let at = 0;
  for (const item of runs) {
    if (isInlineRun(item)) {
      const { text, ...marks } = item;
      if (item.code) {
        const end = at + text.length;
        if (text.length > 0) {
          const [leftKind, rightKind] = edgeKindsOfSpan(text, false);
          const outerMarks: Omit<InlineRun, 'text'> = (() => {
            const copy: Record<string, unknown> = { ...marks };
            delete copy.code;
            return copy as Omit<InlineRun, 'text'>;
          })();
          if (leftKind === rightKind || text.length < 2) {
            tokens.push({ at, end, kind: leftKind });
          } else {
            tokens.push({ at, end: at + 1, kind: leftKind });
            tokens.push({ at: at + 1, end: end - 1, kind: 'other' });
            tokens.push({ at: end - 1, end, kind: rightKind });
          }
          startMap.set(at, outerMarks);
          endMap.set(end, outerMarks);
        }
        at = end;
      } else {
        let pos = at;
        for (const ch of text) {
          const next = pos + ch.length;
          tokens.push({ at: pos, end: next, kind: kindOfChar(ch) });
          startMap.set(pos, marks);
          endMap.set(next, marks);
          pos = next;
        }
        at = pos;
      }
    } else if ('math' in item) {
      const [leftKind, rightKind] = edgeKindsOfSpan(item.math, true);
      tokens.push({ at, end: at + 1, kind: leftKind === rightKind ? leftKind : leftKind !== 'other' ? leftKind : rightKind });
      startMap.set(at, {});
      endMap.set(at + 1, {});
      at += 1;
    } else {
      tokens.push({ at, end: at + 1, kind: 'other' });
      startMap.set(at, {});
      endMap.set(at + 1, {});
      at += 1;
    }
  }
  return spacePoints(tokens, 0, at).map(point => {
    const left = endMap.get(point) ?? {};
    const right = startMap.get(point) ?? {};
    const shared: Record<string, unknown> = {};
    for (const [key, value] of Object.entries(left)) if ((right as Record<string, unknown>)[key] === value) shared[key] = value;
    return { at: point, marks: shared as Omit<InlineRun, 'text'> };
  });
}
