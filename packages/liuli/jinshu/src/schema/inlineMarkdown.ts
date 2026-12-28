/**
 * The one inline codec: Jinshu inlines to and from Markdown-style text, used by the editor's shorthand
 * and by Markdown files.
 *
 * - Dialect `markdown`: CommonMark + GFM inlines (`**`, `*`, `~~`, `` ` ``, links, autolinks) and `$math$`.
 * - Dialect `jinshu`: the same plus `++underline++`, `==mark==` / `=={tone}…==`, `^sup^`, `~sub~` and
 *   `⟦fallback#id⟧` for an inline atom; an address is a link only beside one the text already held.
 *
 * Shorthand (the editor) and file text differ in mode. In a file a newline is a soft break, `\` before a
 * newline is a hard one, entities are read and delimiters follow CommonMark's flanking rules exactly. In
 * shorthand every newline is a line break, and a delimiter that ordinary prose also uses (`C++`, `5*3*2`,
 * `~20`, `10^2`, `$20`) is text unless it plainly marks something. `{**…**}`, the delimiters in braces,
 * marks wherever it stands; the writer uses it where the bare ones would read as text.
 */
import { scanBareLink } from '@liulidesign/core/internal/autolink';
import { inlineKind } from './helpers.ts';
import { mathWritable } from './profile.ts';
import { normalizeInlines, validateLink, validateSrc } from './validate.ts';
import type { FormatRule, HighlightTone, Inline, InlineAtom, InlineMath, InlineMarks, InlineRun } from './types.ts';

export type InlineDialect = 'jinshu' | 'markdown';

type Marks = { -readonly [K in keyof InlineMarks]?: InlineRun[K] };

export interface LinkReference {
  readonly href: string;
  readonly title?: string;
}

/**
 * The web and mail addresses a text holds, each as it reads: `linked` are links to themselves, with where
 * they lead, `plain` are words. A field shows both as the bare address, and its reader tells them apart by this.
 * `blank` is where links on nothing but spaces lead.
 */
export interface HeldAddresses {
  readonly linked: ReadonlyMap<string, string>;
  readonly plain: ReadonlySet<string>;
  readonly blank: ReadonlySet<string>;
}

/** Delimiter characters in shorthand. */
export interface HeldRun {
  readonly at: number;
  readonly text: string;
}

/**
 * What the delimiters and addresses of a shorthand text were before it was edited, at their places in it
 * now: a mark whose two are untouched stays one, one that was a letter makes none, and an address ends
 * where it did, whatever was typed beside them.
 */
export interface HeldMarks {
  readonly pairs: readonly { readonly mark: SourceMark; readonly link?: string; readonly open: HeldRun; readonly close: HeldRun }[];
  readonly plain: readonly HeldRun[];
  /** Characters that are letters whatever stands beside them: a backslash that is one, and what a backslash made one, as long as that (`by`) is there. */
  readonly letters: readonly { readonly at: number; readonly by?: number }[];
  /** What was typed since: a backslash there escapes only what was typed too. */
  readonly typed: readonly { readonly from: number; readonly end: number }[];
  /** Each address: where the text before it ends, and the text after it starts. */
  readonly addresses: readonly { readonly from: number; readonly end: number; readonly isLink: boolean }[];
  /** The letters of the text they were read in, where it still stands. */
  readonly read?: ReadLetters;
}

/** @internal Options of the full parser; the public shorthand functions fill them in. */
export interface InlineParseOptions {
  readonly dialect: InlineDialect;
  /** File text: CommonMark flanking, entities, soft line breaks. */
  readonly strict: boolean;
  readonly inHeading?: boolean;
  readonly existingAtoms?: readonly InlineAtom[];
  /** Shorthand: the addresses of the text it was written from. */
  readonly addresses?: HeldAddresses;
  /** Shorthand: what its delimiters were before it was edited. */
  readonly held?: HeldMarks;
  readonly refs?: ReadonlyMap<string, LinkReference>;
  readonly warn?: (message: string, rule: FormatRule) => void;
  /** Read symbols (emoji, `€`) as ordinary characters, as older CommonMark did; the writer checks both. */
  readonly symbolsAsText?: boolean;
  /** Keep where each character of text was read from, for {@link inlineUnits}. */
  readonly traced?: boolean;
}

/** An image met inside text; the block reader decides whether it stands alone. */
export interface InlineImage {
  readonly image: true;
  readonly title?: string;
  readonly src: string;
  readonly alt: string;
  readonly source: string;
  readonly link?: string;
}

// ============================================================================
// Characters
// ============================================================================

const ASCII_PUNCT_RE = /[!-/:-@[-`{-~]/;
const PUNCT_RE = /[\p{P}\p{S}]/u;
const PUNCT_P_RE = /\p{P}/u;
const WS_RE = /[\t\n\f\r\p{Zs}]/u;
const CJK_RE = /[\p{Script=Han}\p{Script=Hiragana}\p{Script=Katakana}\u3000-\u303f\uff00-\uffef]/u;
const TONES: ReadonlySet<string> = new Set(['accent', 'warning', 'success', 'danger']);

const isWs = (c: string | undefined) => c === undefined || WS_RE.test(c);
const isAsciiPunct = (c: string | undefined) => c !== undefined && c.length === 1 && ASCII_PUNCT_RE.test(c);
type PunctFn = (c: string | undefined) => boolean;
const punctPS: PunctFn = c => c !== undefined && PUNCT_RE.test(c);
// Older CommonMark (and some renderers) count only P as punctuation; the writer satisfies both.
const punctP: PunctFn = c => c !== undefined && (PUNCT_P_RE.test(c) || isAsciiPunct(c));

function lastChar(s: string): string | undefined {
  if (!s) return undefined;
  const cp = s.codePointAt(s.length - 1);
  if (cp !== undefined && cp >= 0xdc00 && cp <= 0xdfff && s.length >= 2) return s.slice(-2);
  return s[s.length - 1];
}

function charAt(s: string, i: number): string | undefined {
  if (i < 0 || i >= s.length) return undefined;
  const cp = s.codePointAt(i)!;
  return cp > 0xffff ? s.slice(i, i + 2) : s[i];
}

function charBefore(s: string, i: number): string | undefined {
  return i <= 0 ? undefined : lastChar(s.slice(Math.max(0, i - 2), i));
}

interface Flank {
  readonly left: boolean;
  readonly right: boolean;
}

// Wide (East Asian) text and Hangul, as the CJK-friendly amendment to CommonMark counts it.
const WIDE_RE = /[\p{Script=Han}\p{Script=Hiragana}\p{Script=Katakana}\p{Script=Hangul}\u3000-\u303f\uff00-\uffef]/u;
const isWide = (c: string | undefined) => c !== undefined && WIDE_RE.test(c);

function flanking(prev: string | undefined, next: string | undefined, strict: boolean, punct: PunctFn): Flank {
  if (!strict) return { left: !isWs(next), right: !isWs(prev) };
  // CJK text sets no space around emphasis, so a wide character beside the run is a boundary and wide
  // punctuation is not punctuation here (markdown-it and remark ship this as cjk-friendly).
  const narrowPunct = (c: string | undefined) => punct(c) && !isWide(c);
  return {
    left: !isWs(next) && (!narrowPunct(next) || isWs(prev) || narrowPunct(prev) || isWide(prev)),
    right: !isWs(prev) && (!narrowPunct(prev) || isWs(next) || narrowPunct(next) || isWide(next)),
  };
}

/** What stands around a delimiter run: the character on each side, and the one past `next`. */
interface Around {
  readonly prev: string | undefined;
  readonly next: string | undefined;
  readonly next2?: string | undefined;
}

function canOpenClose(ch: string, len: number, { prev, next, next2 }: Around, strict: boolean, punct: PunctFn): { open: boolean; close: boolean } {
  const f = flanking(prev, next, strict, punct);
  const underscore = { open: f.left && (!f.right || punct(prev)), close: f.right && (!f.left || punct(next)) };
  if (strict) return ch === '_' ? underscore : { open: f.left, close: f.right };
  // A delimiter alone between brackets or quotes, as in `(*)` or `"~"`, is the character itself.
  if (prev !== undefined && prev === next && PUNCT_RE.test(prev) && !DELIM_CHARS.has(prev)) return { open: false, close: false };
  const open = f.left && !NEVER_OPENS_RE.test(next!);
  const close = f.right && !NEVER_CLOSES_RE.test(prev!);
  const intraword = isNarrowWord(prev) && isNarrowWord(next);
  switch (ch) {
    case '_':
      return { open: open && underscore.open, close: close && underscore.close };
    case '*': {
      // `src/**/*.ts`, `*.js,*.ts`, `/*…*/`
      const glob = next === '/' || (len === 1 && next === '.' && isNarrowWord(next2));
      if (len === 1) return { open: open && !glob && !isWord(prev), close: close && !glob && !isNarrowWord(next) };
      return { open: open && !glob && !intraword, close };
    }
    case '+':
      return { open: open && !isNarrowWord(prev), close: close && !isNarrowWord(next) };
    case '=':
      return { open: open && !intraword, close: close && !intraword };
    default:
      return { open: open && (len === 1 || !intraword), close };
  }
}

/** Closing and sentence punctuation, which nothing marked starts with, and opening punctuation, which nothing marked ends with. */
const NEVER_OPENS_RE = /[\p{Pe}\p{Pf},;:!?，。、；：！？…]/u;
const NEVER_CLOSES_RE = /[\p{Ps}\p{Pi}]/u;
const WORD_RE = /[\p{L}\p{N}\p{M}]/u;
const isWord = (c: string | undefined) => c !== undefined && WORD_RE.test(c);
const isNarrowWord = (c: string | undefined) => isWord(c) && !isWide(c);

// `2`, `n+1`, `-1`, `2+`, `[1]`, `(n)`, `1,2`
const SCRIPT_RE = /^(?:[+\-−]?[\p{L}\p{N}]+(?:[+\-−.][\p{L}\p{N}]+)*[+\-−]?|\[[\p{L}\p{N},\-–]+\]|\([\p{L}\p{N}+\-−]+\)|\d+(?:[,–-]\d+)+)$/u;

/** Whether `inside`, between a bare `^` or `~` and the next, is a super- or subscript on what precedes it, not two powers or ranges. */
function readsAsScript(prev: string | undefined, inside: string, next: string | undefined): boolean {
  if (inside.length > 32 || !SCRIPT_RE.test(inside) || [...inside].some(isWide)) return false;
  if (!isNarrowWord(prev) && !(prev && ')]~^'.includes(prev)) && !(isWord(prev) && /^[\d[(]/.test(inside))) return false;
  // `H~2~O`, but not `2^8^2` or `a^b^c`.
  return !isNarrowWord(next) || (/^\d+[+\-−]?$/.test(inside) && !/\p{N}/u.test(next!));
}

/** Whether `inside`, between two `++`, is underlined text: `++i and i++` names one variable twice. */
function readsAsUnderline(inside: string): boolean {
  const names = inside.match(/[A-Za-z_]\w*/g) ?? [];
  return !(names.length > 1 && names[0] === names[names.length - 1] && inside.startsWith(names[0]!) && inside.endsWith(names[0]!));
}

/** Where `run}`, the closer of `{run`, starts at or after `from`; -1 when none does. A longer run, an escaped one, or one after a space closes nothing. */
function bracedEnd(src: string, run: string, from: number): number {
  for (let at = src.indexOf(`${run}}`, from); at >= 0; at = src.indexOf(`${run}}`, at + 1)) {
    const last = src[at - 1];
    if (run === '$') {
      if (last !== '$' && !isWs(last)) return at;
      continue;
    }
    // A space or the delimiter's own character is content only when escaped; anything else must not escape the closer.
    const escapable = isWs(last) || last === run[0];
    let slashes = 0;
    while (src[at - 1 - (escapable ? 1 : 0) - slashes] === '\\') slashes++;
    if ((slashes % 2 === 1) === escapable) return at;
  }
  return -1;
}

/**
 * The delimiter run at `pos` in braces, as in `{**…**}`: what it opens with, and where its closer starts;
 * null when no closer follows, so braces around ordinary marks stay text.
 */
function scanBraced(src: string, pos: number, dialect: InlineDialect): { open: string; run: string; tone?: HighlightTone; close: number } | null {
  const m = /^\{(\*{1,2}|~{1,2}|\+\+|==(?:\{(accent|warning|success|danger)\})?|\^|\$)/.exec(src.slice(pos, pos + 14));
  if (!m) return null;
  const run = m[2] ? '==' : m[1];
  if (dialect === 'markdown' && !['*', '**', '~~', '$'].includes(run)) return null;
  const from = pos + m[0].length;
  if (src[from] === run[0] || isWs(src[from])) return null;
  const close = bracedEnd(src, run, from + 1);
  if (close < 0 || (run === '$' && src.slice(from, close).search(/[$\n]/) >= 0)) return null;
  return { open: m[0], run, close, ...(m[2] ? { tone: m[2] as HighlightTone } : {}) };
}

/** Whether a backslash run's last one escapes `rest`, the text after it, in shorthand; elsewhere it is a backslash (`C:\\Users`, `\\(x\\)`). */
function shorthandEscapes(before: string | undefined, rest: string, { jinshu, links }: { readonly jinshu: boolean; readonly links: boolean }): boolean {
  const c = rest[0];
  if (c === undefined) return false;
  // `https\://`, `www\.a.org`, `me\@a.org`: an address that is no link.
  if (c === ':' || c === '.' || c === '@') return links && (c === ':' ? /[ps]/i : c === '.' ? /w/i : /[A-Za-z0-9._+-]/).test(before ?? '') && (c === ':' ? /^:\/\/[\w-]/ : /^.[\w-]/).test(rest);
  if (c === ' ' || c === '\t') return /[*_~+=^}]/.test(before ?? '') || /^[*_~+=^]/.test(rest.slice(1));
  if (c === '{') return /^\{(?:\\?[*_~+=^$]|(?:accent|warning|success|danger)\})/.test(rest);
  if (c === '!') return rest[1] === '[';
  if (c === '<') return /[A-Za-z/!?]/.test(rest[1] ?? '');
  return '*_~+=^$`[]#->'.includes(c) || (jinshu && (c === '⟦' || c === '⟧'));
}

/** Delimiter characters of a dialect and the run lengths that can act. */
function delimiterRunOk(ch: string, len: number, dialect: InlineDialect): boolean {
  switch (ch) {
    case '*':
    case '_':
      return true;
    case '~':
      return dialect === 'markdown' ? len <= 2 : len <= 3;
    case '+':
    case '=':
      return dialect === 'jinshu' && len === 2;
    case '^':
      return dialect === 'jinshu' && len === 1;
    default:
      return false;
  }
}

const DELIM_CHARS = new Set(['*', '_', '~', '+', '=', '^']);

// ============================================================================
// Entities
// ============================================================================

const NAMED_ENTITIES: Readonly<Record<string, string>> = {
  amp: '&', lt: '<', gt: '>', quot: '"', apos: "'", nbsp: '\u00a0', copy: '©', reg: '®', trade: '™',
  hellip: '…', mdash: '—', ndash: '–', lsquo: '‘', rsquo: '’', ldquo: '“', rdquo: '”', laquo: '«',
  raquo: '»', middot: '·', bull: '•', deg: '°', plusmn: '±', times: '×', divide: '÷', para: '¶',
  sect: '§', euro: '€', pound: '£', yen: '¥', cent: '¢', larr: '←', rarr: '→', uarr: '↑', darr: '↓',
  harr: '↔', le: '≤', ge: '≥', ne: '≠', infin: '∞', minus: '−', frac12: '½', frac14: '¼', frac34: '¾',
  sup1: '¹', sup2: '²', sup3: '³', iexcl: '¡', iquest: '¿', shy: '\u00ad', zwj: '\u200d',
  zwnj: '\u200c', ensp: '\u2002', emsp: '\u2003', thinsp: '\u2009', dagger: '†', Dagger: '‡',
  permil: '‰', prime: '′', Prime: '″', micro: 'µ', alpha: 'α', beta: 'β', gamma: 'γ', delta: 'δ',
  pi: 'π', sigma: 'σ', lambda: 'λ', mu: 'μ', theta: 'θ', omega: 'ω', Delta: 'Δ', Omega: 'Ω', Sigma: 'Σ',
};

const ENTITY_RE = /^&(?:#[xX]([0-9a-fA-F]{1,6})|#([0-9]{1,7})|([A-Za-z][A-Za-z0-9]{1,31}));/;
/** Anything a renderer might read as an entity, known to us or not. */
const ENTITY_LIKE_RE = /^&(?:#[xX][0-9a-fA-F]{1,6}|#[0-9]{1,7}|[A-Za-z][A-Za-z0-9]{1,31});/;

function fromCodePoint(cp: number): string {
  return cp === 0 || cp > 0x10ffff || (cp >= 0xd800 && cp <= 0xdfff) ? '\ufffd' : String.fromCodePoint(cp);
}

/** Decodes the entity at the start of `s`: its text and source length, or null. */
function readEntity(s: string): { text: string; length: number; name?: string } | null {
  const m = ENTITY_RE.exec(s);
  if (!m) return null;
  if (m[1] !== undefined) return { text: fromCodePoint(parseInt(m[1], 16)), length: m[0].length };
  if (m[2] !== undefined) return { text: fromCodePoint(parseInt(m[2], 10)), length: m[0].length };
  const named = NAMED_ENTITIES[m[3]];
  return named === undefined ? null : { text: named, length: m[0].length, name: m[3] };
}

/** `text` with the entities a reader of Markdown knows as what they stand for. */
export const decodeEntities = (text: string): string => text.replace(/&[#\w]+;/g, each => readEntity(each)?.text ?? each);

/** Resolves backslash escapes (ASCII punctuation) and, in file text, entities. */
export function unescapeMarkdown(s: string, strict: boolean): string {
  let out = '';
  for (let i = 0; i < s.length; i++) {
    const c = s[i];
    if (c === '\\' && isAsciiPunct(s[i + 1])) {
      out += s[i + 1];
      i += 1;
    } else if (c === '&' && strict) {
      const e = readEntity(s.slice(i));
      if (e) {
        out += e.text;
        i += e.length - 1;
      } else out += c;
    } else out += c;
  }
  return out;
}

// ============================================================================
// Links: destinations, titles, labels, autolinks, raw HTML
// ============================================================================

/** Parses a link destination at `pos`: `<…>` or a raw one with balanced parentheses. */
export function scanDestination(s: string, pos: number, strict: boolean): { dest: string; end: number } | null {
  if (s[pos] === '<') {
    for (let i = pos + 1; i < s.length; i++) {
      const c = s[i];
      if (c === '\\' && isAsciiPunct(s[i + 1])) {
        i += 1;
        continue;
      }
      if (c === '\n' || c === '<') return null;
      if (c === '>') return { dest: unescapeMarkdown(s.slice(pos + 1, i), strict), end: i + 1 };
    }
    return null;
  }
  let depth = 0;
  let i = pos;
  for (; i < s.length; i++) {
    const c = s[i];
    if (c === '\\' && isAsciiPunct(s[i + 1])) {
      i += 1;
      continue;
    }
    if (c.charCodeAt(0) <= 0x20 || c === '\u007f') break;
    if (c === '(') {
      depth += 1;
      if (depth > 32) return null;
    } else if (c === ')') {
      if (depth === 0) break;
      depth -= 1;
    }
  }
  if (i === pos || depth !== 0) return null;
  return { dest: unescapeMarkdown(s.slice(pos, i), strict), end: i };
}

/** Parses a link title (`"…"`, `'…'` or `(…)`) at `pos`. */
export function scanTitle(s: string, pos: number, strict: boolean): { title: string; end: number } | null {
  const open = s[pos];
  const close = open === '"' ? '"' : open === "'" ? "'" : open === '(' ? ')' : '';
  if (!close) return null;
  for (let i = pos + 1; i < s.length; i++) {
    const c = s[i];
    if (c === '\\' && isAsciiPunct(s[i + 1])) {
      i += 1;
      continue;
    }
    if (open === '(' && c === '(') return null;
    if (c === close) return { title: unescapeMarkdown(s.slice(pos + 1, i), strict), end: i + 1 };
  }
  return null;
}

/** Spaces, tabs and at most one line ending from `pos`. */
function skipSpaceNl(s: string, pos: number): number {
  let i = pos;
  let nl = false;
  while (i < s.length) {
    if (s[i] === ' ' || s[i] === '\t') i++;
    else if (s[i] === '\n' && !nl) {
      nl = true;
      i++;
    } else break;
  }
  return i;
}

/** Parses a link label `[…]` at `pos`; the raw text between the brackets. */
export function scanLabel(s: string, pos: number): { label: string; end: number } | null {
  if (s[pos] !== '[') return null;
  for (let i = pos + 1; i < s.length && i - pos <= 1000; i++) {
    const c = s[i];
    if (c === '\\' && isAsciiPunct(s[i + 1])) {
      i += 1;
      continue;
    }
    if (c === '[') return null;
    if (c === ']') {
      const label = s.slice(pos + 1, i);
      return /[^ \t\r\n]/.test(label) ? { label, end: i + 1 } : null;
    }
  }
  return null;
}

export function normalizeLabel(label: string): string {
  return label.replace(/^[ \t\r\n]+|[ \t\r\n]+$/g, '').replace(/[ \t\r\n]+/g, ' ').toLowerCase().toUpperCase();
}

const AUTOLINK_URI_RE = /^<([A-Za-z][A-Za-z0-9+.-]{1,31}:[^<>\x00-\x20]*)>/;
const AUTOLINK_EMAIL_RE = /^<([a-zA-Z0-9.!#$%&'*+/=?^_`{|}~-]+@[a-zA-Z0-9](?:[a-zA-Z0-9-]{0,61}[a-zA-Z0-9])?(?:\.[a-zA-Z0-9](?:[a-zA-Z0-9-]{0,61}[a-zA-Z0-9])?)*)>/;
const ATTRIBUTE = `(?:\\s+[A-Za-z_:][A-Za-z0-9_.:-]*(?:\\s*=\\s*(?:[^"'=<>\`\\x00-\\x20]+|'[^']*'|"[^"]*"))?)`;
const HTML_TAG_RE = new RegExp(
  `^(?:<[A-Za-z][A-Za-z0-9-]*${ATTRIBUTE}*\\s*/?>|</[A-Za-z][A-Za-z0-9-]*\\s*>|<!---?>|<!--[\\s\\S]*?-->|<\\?[\\s\\S]*?\\?>|<![A-Za-z][^>]*>|<!\\[CDATA\\[[\\s\\S]*?\\]\\]>)`,
);

// ============================================================================
// Parsing
// ============================================================================

/** A stretch of source a node was read from; exact in shorthand mode only. */
interface Piece {
  text: string;
  shorthand?: true;
}

/** Where a mark's source starts or ends, `at` units into a node's source, and how much of it is the delimiter. */
interface Edge {
  id: number;
  at: number;
  size: number;
  mark: SourceMark;
  end?: true;
}

type PNode = (
  // A delimiter or bracket keeps its `run`: `cut` units went to closers, the rest past `text` to openers, making `pair`.
  | { k: 'text'; text: string; marks: Marks; dead?: true; pieces?: Piece[]; run?: string; cut?: number; pair?: Marks }
  | { k: 'break'; dead?: true; pieces?: Piece[] }
  | { k: 'math'; math: string; dead?: true; pieces?: Piece[] }
  | { k: 'atom'; atom: InlineAtom; dead?: true; pieces?: Piece[] }
  | { k: 'image'; title?: string; src: string; alt: string; source: string; marks: Marks; dead?: true; pieces?: Piece[] }
) & {
  // A mark's ends in its delimiters, or the whole node for a code span, formula, atom or autolink.
  edges?: Edge[];
  whole?: SourceMark;
  /** A bare address, which gives way to a link around it. */
  isAddress?: true;
  /** Where its source starts, and where a break's or formula's ends. */
  at?: number;
  end?: number;
  /** Traced text: from and to in the source, for each UTF-16 unit. */
  spans?: number[];
};
type TextNode = Extract<PNode, { k: 'text' }>;

interface Delim {
  node: number;
  ch: string;
  len: number;
  orig: number;
  /** The run in the source: where it starts and what follows it. */
  at: number;
  past: number;
  canOpen: boolean;
  canClose: boolean;
  tone?: HighlightTone;
  prev: Delim | null;
  next: Delim | null;
}

/** An open `{**`: marks up to `close`, where its closer starts. */
interface Braced {
  node: number;
  open: string;
  run: string;
  marks: Marks;
  mark: SourceMark;
  close: number;
  /** What closes it, for a mark the text held; otherwise `run}`. */
  tail?: string;
  delimBottom: Delim | null;
}

interface Bracket {
  node: number;
  image: boolean;
  active: boolean;
  delimBottom: Delim | null;
  pos: number;
  prev: Bracket | null;
}

const marksNamed = (mark: SourceMark, tone: HighlightTone = 'accent'): Marks => (mark === 'super' || mark === 'sub' ? { script: mark } : mark === 'highlight' ? { highlight: tone } : { [mark]: true });

function markNamed(marks: Marks): SourceMark {
  if (marks.script) return marks.script;
  return marks.bold ? 'bold' : marks.italic ? 'italic' : marks.strike ? 'strike' : marks.underline ? 'underline' : 'highlight';
}

/** Counted from the end: a pattern would try every space of a long text. */
function trimSpaceEnd(text: string): string {
  let end = text.length;
  while (end > 0 && (text[end - 1] === ' ' || text[end - 1] === '\t')) end--;
  return end === text.length ? text : text.slice(0, end);
}

/** Appends `text` to `pieces`, joining the last piece of the same kind. */
function addPiece(pieces: Piece[], text: string, shorthand: boolean): void {
  if (!text) return;
  const last = pieces[pieces.length - 1];
  if (last && Boolean(last.shorthand) === shorthand) last.text += text;
  else pieces.push(shorthand ? { text, shorthand: true } : { text });
}

/** The one inline scanner: nodes in source order, each with the source it was read from. */
function scanInline(source: string, options: InlineParseOptions): PNode[] {
  const src = String(source ?? '').replace(/\r\n?/g, '\n');
  const { dialect, strict } = options;
  const jinshu = dialect === 'jinshu';
  const { addresses } = options;
  const links = readsAddresses(options);
  const starts = links ? placesOf(src, addresses?.linked.keys() ?? []) : new Set<number>();
  const pairs = new Map(options.held?.pairs.map(pair => [pair.open.at, pair]));
  const plain = new Set(options.held?.plain.map(run => run.at));
  const held = options.held?.addresses ?? [];
  const owned = new Set(held.flatMap(({ from, isLink }) => (isLink ? [from] : [])));
  const letters = new Set(options.held?.letters.map(({ at }) => at));
  const silent = new Set(options.held?.letters.flatMap(({ by }) => by ?? []));
  const isTyped = (at: number) => options.held === undefined || options.held.typed.some(({ from, end }) => from <= at && at < end);
  const edges = new Set(options.held?.pairs.flatMap(({ open, close }) => [open.at, open.at + open.text.length, close.at, close.at + close.text.length]));
  const atoms = new Map((options.existingAtoms ?? []).map(a => [a.id, a] as const));
  const nodes: PNode[] = [];
  let delims: Delim | null = null;
  let brackets: Bracket | null = null;
  // The text gathered so far: its finished lines, and the one being read.
  let lines: string[] = [];
  let text = '';
  let pending: Piece[] = [];
  let marks = 0;
  const braced: Braced[] = [];

  const traced = options.traced === true;
  let spans: number[] = [];

  /** `t` was read from the `size` units at `from`. */
  const addText = (t: string, size = t.length, from = pos) => {
    text += t;
    addPiece(pending, t, false);
    if (traced) for (let i = 0; i < t.length; i++) size === t.length ? spans.push(from + i, from + i + 1) : spans.push(from, from + size);
  };
  /** Takes the spaces off the end of `text` and says where they started; `at` without any. */
  const trimEnd = (at: number): number => {
    const { length } = text;
    text = trimSpaceEnd(text);
    if (!traced || text.length === length) return at;
    const kept = spans.length - 2 * (length - text.length);
    const from = spans[kept];
    spans.length = kept;
    return from;
  };
  const flush = () => {
    const all = lines.join('') + text;
    if (all) nodes.push(traced ? { k: 'text', text: all, marks: {}, pieces: pending, spans } : { k: 'text', text: all, marks: {}, pieces: pending });
    lines = [];
    text = '';
    pending = [];
    spans = [];
  };
  const pushText = (t: string, marks: Marks = {}, pieces: Piece[] = [{ text: t }]) => {
    flush();
    nodes.push({ k: 'text', text: t, marks, pieces, at: pos });
    return nodes.length - 1;
  };
  /** A delimiter run or bracket: what pairing consumes of it is shorthand. */
  const pushRun = (run: string) => {
    const node = pushText(run);
    (nodes[node] as TextNode).run = run;
    return node;
  };

  const escapedSpaceBefore = (at: number): boolean => {
    if (strict || at < 2 || (src[at - 1] !== ' ' && src[at - 1] !== '\t')) return false;
    if (letters.has(at - 2) || silent.has(at - 2)) return silent.has(at - 2);
    let slashes = 0;
    while (at - 2 - slashes >= 0 && src[at - 2 - slashes] === '\\' && !letters.has(at - 2 - slashes) && !silent.has(at - 2 - slashes)) slashes++;
    return slashes % 2 === 1;
  };

  const removeDelim = (d: Delim) => {
    if (d.prev) d.prev.next = d.next;
    if (d.next) d.next.prev = d.prev;
    else delims = d.prev;
  };

  const markFor = (ch: string, use: number, tone?: HighlightTone): Marks => {
    switch (ch) {
      case '*':
      case '_':
        return use === 2 ? { bold: true } : { italic: true };
      case '~':
        return jinshu && use === 1 ? { script: 'sub' } : { strike: true };
      case '+':
        return { underline: true };
      case '=':
        return { highlight: tone ?? 'accent' };
      default:
        return { script: 'super' };
    }
  };

  /** Whether two runs that could pair in shorthand mark what is between them, rather than being prose. */
  const readsAsMark = (opener: Delim, closer: Delim): boolean => {
    if (strict) return true;
    if (closer.node === opener.node + 1 || plain.has(opener.at) || plain.has(closer.at)) return false;
    const { ch, orig } = opener;
    if (ch === '+') return readsAsUnderline(src.slice(opener.past, closer.at));
    // `__init__`
    if (ch === '_' && orig === 2 && closer.orig === 2) return !/^[a-z0-9]+(?:_[a-z0-9]+)*$/.test(src.slice(opener.past, closer.at));
    // A face: `^_^ ^_^`, `(*^_^*)`.
    if ((ch === '_' || ch === '*') && orig === 1 && closer.orig === 1 && !/[\p{L}\p{N}]/u.test(src.slice(opener.past, closer.at))) return false;
    if (ch === '^' || (ch === '~' && orig === 1 && closer.orig === 1)) {
      return readsAsScript(charBefore(src, opener.at), src.slice(opener.past, closer.at), charAt(src, closer.past));
    }
    return true;
  };

  const applyMarks = (from: number, to: number, marks: Marks) => {
    for (let n = from + 1; n < to; n++) {
      const node = nodes[n];
      if (node.k === 'text' || node.k === 'image') node.marks = { ...marks, ...node.marks };
    }
  };

  const unlinkAddress = (node: PNode) => {
    if (!node.isAddress || node.k !== 'text') return;
    delete node.marks.link;
    delete node.whole;
  };

  /** The bare address at `at`: within the mark or label it is in, and one the text held from where it started to where it ended. */
  const bareAt = (at: number): ReturnType<typeof addressAt> => {
    const isOwn = owned.has(at);
    if (!isOwn && !starts.has(at) && !isAddressStart(src, at)) return null;
    const found = addressAt(src, at, addresses);
    if (!found && !isOwn) return null;
    const label = brackets ? src.indexOf('](', at) : -1;
    const ends = [...edges, ...held.map(address => address.end), braced[braced.length - 1]?.close ?? -1, label].filter(end => end > at);
    const end = Math.min(src.length, ...ends);
    const kept = isOwn ? addressAt(src.slice(at, end), 0, addresses) : at + found!.text.length > end ? addressAt(src.slice(0, end), at, addresses) : found;
    return kept && held.some(({ from, isLink }) => isLink && from > at && from < at + kept.text.length) ? null : kept;
  };

  function processEmphasis(bottom: Delim | null): void {
    const openersBottom = new Map<string, Delim | null>();
    let closer: Delim | null = delims;
    while (closer !== null && closer.prev !== bottom) closer = closer.prev;
    while (closer !== null) {
      if (!closer.canClose) {
        closer = closer.next;
        continue;
      }
      const star = closer.ch === '*' || closer.ch === '_';
      const key = star ? `${closer.ch}${closer.canOpen ? 1 : 0}${closer.orig % 3}` : `${closer.ch}${closer.orig}`;
      const floor = openersBottom.has(key) ? openersBottom.get(key)! : bottom;
      let opener: Delim | null = closer.prev;
      let found = false;
      while (opener !== null && opener !== bottom && opener !== floor) {
        if (opener.ch === closer.ch && opener.canOpen) {
          let ok: boolean;
          if (star) {
            const odd = (closer.canOpen || opener.canClose) && closer.orig % 3 !== 0 && (opener.orig + closer.orig) % 3 === 0;
            ok = !odd;
          } else if (closer.ch === '~' && !jinshu) ok = opener.len === closer.len;
          else if (closer.ch === '+' || closer.ch === '=') ok = opener.len === 2 && closer.len === 2;
          else if (closer.ch === '^') ok = opener.len === 1 && closer.len === 1;
          // `~` is sub and `~~` strike; only a run of three (both at once) may pair with a shorter one.
          else ok = opener.len === closer.len || opener.len === 3 || closer.len === 3;
          if (ok && readsAsMark(opener, closer)) {
            found = true;
            break;
          }
        }
        opener = opener.prev;
      }
      const oldCloser: Delim = closer;
      if (found && opener) {
        const use =
          closer.ch === '~'
            ? jinshu ? (opener.len === closer.len ? Math.min(closer.len, 2) : Math.min(opener.len, closer.len)) : closer.len
            : closer.ch === '+' || closer.ch === '=' ? 2 : closer.len >= 2 && opener.len >= 2 ? 2 : 1;
        const pair = markFor(opener.ch, use, opener.tone);
        applyMarks(opener.node, closer.node, pair);
        opener.len -= use;
        closer.len -= use;
        const on = nodes[opener.node] as TextNode;
        const cn = nodes[closer.node] as TextNode;
        // An opener gives from the end of what is left of its run, a closer from the start.
        const id = marks++;
        const mark = markNamed(pair);
        (on.edges ??= []).push({ id, mark, at: (on.cut ?? 0) + (opener.ch === '=' ? 0 : on.text.length - use), size: opener.ch === '=' ? on.text.length : use });
        (cn.edges ??= []).push({ id, mark, at: (cn.cut ?? 0) + use, size: use, end: true });
        on.text = opener.ch === '=' ? '' : on.text.slice(0, on.text.length - use);
        cn.text = cn.text.slice(use);
        cn.cut = (cn.cut ?? 0) + use;
        on.pair = { ...on.pair, ...pair };
        cn.pair = { ...cn.pair, ...pair };
        opener.next = closer;
        closer.prev = opener;
        if (opener.len === 0) removeDelim(opener);
        if (closer.len === 0) {
          const next: Delim | null = closer.next;
          removeDelim(closer);
          closer = next;
        }
      } else {
        closer = closer.next;
        openersBottom.set(key, oldCloser.prev);
        if (!oldCloser.canOpen) removeDelim(oldCloser);
      }
    }
    while (delims !== null && delims !== bottom) removeDelim(delims);
  }

  const plainOf = (from: number): string => {
    let out = '';
    for (let n = from + 1; n < nodes.length; n++) {
      const node = nodes[n];
      if (node.dead) continue;
      if (node.k === 'text') out += node.text;
      else if (node.k === 'math') out += node.math;
      else if (node.k === 'atom') out += node.atom.fallback;
      else if (node.k === 'image') out += node.alt;
      else out += ' ';
    }
    return out;
  };

  /** Tries to close the innermost bracket at `pos` (a `]`); returns the new position or -1. */
  function closeBracket(pos: number): number {
    const opener = brackets;
    if (!opener) return -1;
    brackets = opener.prev;
    // A link cannot close over a `{**` opened inside it.
    if (!opener.active || (braced.length > 0 && braced[braced.length - 1].node > opener.node)) return -1;
    let dest: string | undefined;
    let title: string | undefined;
    let end = pos + 1;
    let matched = false;
    if (src[end] === '(') {
      let i = skipSpaceNl(src, end + 1);
      if (src[i] === ')') {
        dest = '';
        end = i + 1;
        matched = true;
      } else {
        const d = scanDestination(src, i, strict);
        if (d) {
          i = d.end;
          const beforeTitle = i;
          i = skipSpaceNl(src, i);
          const t = i > beforeTitle ? scanTitle(src, i, strict) : null;
          if (t) i = skipSpaceNl(src, t.end);
          if (src[i] === ')') {
            dest = d.dest;
            title = t?.title;
            end = i + 1;
            matched = true;
          }
        }
      }
    }
    if (!matched && options.refs) {
      const raw = src.slice(opener.pos + (opener.image ? 2 : 1), pos);
      const full = scanLabel(src, pos + 1);
      let label: string | undefined;
      if (full) {
        label = full.label;
        end = full.end;
      } else {
        label = raw;
        end = src.startsWith('[]', pos + 1) ? pos + 3 : pos + 1;
      }
      const ref = label.length <= 999 ? options.refs.get(normalizeLabel(label)) : undefined;
      if (ref) {
        dest = ref.href;
        title = ref.title;
        matched = true;
      }
    }
    if (!matched || dest === undefined) return -1;
    // Typed, what a link cannot keep, or one without words to stand on, stays the letters it is, but for one that was there.
    if (!strict && !opener.image && (title !== undefined || !(hasWords(opener.node + 1) || options.addresses?.blank.has(dest.trim())))) return -1;
    const sourceText = src.slice(opener.pos, end);
    const href = dest.trim();
    // Which apps a document may link to is the source's to check; the editor's field keeps the link it was given.
    const problem = opener.image ? validateSrc(href) : !strict && /^lx:\/\/[^/?#]/i.test(href) ? null : validateLink(href);
    if (problem !== null) {
      options.warn?.(`${opener.image ? 'Image' : 'Link'} "${sourceText}": "${dest}" is not a ${opener.image ? 'source' : 'link'} Jinshu can keep; kept as text.`, 'link-as-text');
      return -1;
    }
    if (title !== undefined) options.warn?.(`${opener.image ? 'Image' : 'Link'} "${sourceText}": its title "${title}" is dropped.`, 'link-title');
    flush();
    processEmphasis(opener.delimBottom);
    if (opener.image) {
      const alt = plainOf(opener.node);
      for (let n = opener.node + 1; n < nodes.length; n++) nodes[n].dead = true;
      nodes[opener.node] = { k: 'image', title, src: href, alt, source: sourceText, marks: {}, pieces: [{ text: sourceText }], at: opener.pos };
    } else {
      for (let n = opener.node + 1; n < nodes.length; n++) unlinkAddress(nodes[n]);
      applyMarks(opener.node, nodes.length, { link: href });
      const bracket = nodes[opener.node] as TextNode;
      bracket.text = '';
      bracket.pair = { link: href };
      const id = marks++;
      (bracket.edges ??= []).push({ id, mark: 'link', at: 0, size: 1 });
      // `](dest)` reads as nothing; an empty node holds its source, inside any emphasis around the link.
      const tail = src.slice(pos, end);
      nodes.push({ k: 'text', text: '', marks: {}, pieces: [{ text: tail, shorthand: true }], pair: { link: href }, edges: [{ id, mark: 'link', at: tail.length, size: tail.length, end: true }], at: pos });
      for (let b = brackets; b; b = b.prev) if (!b.image) b.active = false;
    }
    return end;
  }

  /** Whether what is read from node `from` on, with the text being gathered, holds words a link can be on. */
  const hasWords = (from: number): boolean => (lines.join('') + text).trim() !== '' || nodes.slice(from).some(node => !node.dead && (node.k === 'image' || (node.k === 'text' && (node.isAddress || node.marks.link === undefined) && node.text.trim() !== '')));

  /** Ends the innermost `{**` at its closer. */
  const closeBraced = () => {
    const { node, open, run, marks: own, mark, close, tail = `${run}}`, delimBottom } = braced.pop()!;
    flush();
    processEmphasis(delimBottom);
    while (brackets && brackets.node > node) brackets = brackets.prev;
    if (own.link) for (let n = node + 1; n < nodes.length; n++) unlinkAddress(nodes[n]);
    applyMarks(node, nodes.length, own);
    const id = marks++;
    const opener = nodes[node] as TextNode;
    opener.text = '';
    opener.pieces = [{ text: open, shorthand: true }];
    opener.pair = own;
    opener.edges = [{ id, mark, at: 0, size: open.length }];
    nodes.push({ k: 'text', text: '', marks: {}, pieces: [{ text: tail, shorthand: true }], pair: own, edges: [{ id, mark, at: tail.length, size: tail.length, end: true }] });
    return close + tail.length;
  };

  let pos = 0;
  while (pos < src.length) {
    // Code, a formula or a link's address held what looked like the closer: the next one closes, or the `{**` stays the text it was pushed as.
    while (braced.length > 0 && braced[braced.length - 1].close < pos) {
      const inner = braced[braced.length - 1];
      const outer = braced[braced.length - 2];
      inner.close = inner.tail === undefined ? bracedEnd(src, inner.run, pos) : -1;
      if (inner.close < 0 || (outer && outer.close >= pos && inner.close > outer.close)) braced.pop();
    }
    if (braced.length > 0 && braced[braced.length - 1].close === pos) {
      pos = closeBraced();
      continue;
    }
    const c = src[pos];
    if (silent.has(pos) || letters.has(pos)) {
      if (silent.has(pos)) addPiece(pending, c, true);
      else addText(c);
      pos += 1;
      continue;
    }

    const pair = pairs.get(pos);
    if (pair && !(braced.length > 0 && braced[braced.length - 1].close < pair.close.at + pair.close.text.length)) {
      const { mark, link, open: { text: open }, close: { at: close, text: tail } } = pair;
      const from = pos + open.length;
      if (mark === 'code' || mark === 'math') {
        const inner = src.slice(from, close);
        const pieces: Piece[] = [{ text: open, shorthand: true }];
        addPiece(pieces, inner, false);
        addPiece(pieces, tail, true);
        flush();
        if (mark === 'code' && inner) nodes.push({ k: 'text', text: inner.replace(/\n/g, ' '), marks: { code: true }, pieces, whole: 'code' });
        else if (mark === 'math' && inner) nodes.push({ k: 'math', math: inner, pieces, whole: 'math' });
        else nodes.push({ k: 'text', text: '', marks: {}, pieces: [{ text: open + tail, shorthand: true }] });
        pos = close + tail.length;
        continue;
      }
      const own = link !== undefined ? { link } : marksNamed(mark, /=\{(\w+)\}/.exec(open)?.[1] as HighlightTone | undefined);
      flush();
      braced.push({ node: pushText(open), open, run: tail, marks: own, mark, close, tail, delimBottom: delims });
      pos = from;
      continue;
    }

    if (c === '\n') {
      if (!strict) {
        flush();
        nodes.push({ k: 'break', pieces: [{ text: '\n' }] });
        pos += 1;
        continue;
      }
      const hard = text.endsWith('  ');
      const from = trimEnd(pos);
      const before = lastChar(text || (lines[lines.length - 1] ?? ''));
      if (text) lines.push(text);
      text = '';
      pos += 1;
      while (src[pos] === ' ' || src[pos] === '\t') pos++;
      if (hard) {
        flush();
        nodes.push({ k: 'break', at: from, end: pos });
      } else if (pos < src.length) {
        const after = charAt(src, pos);
        if (!(before && after && CJK_RE.test(before) && CJK_RE.test(after))) addText(' ', pos - from, from);
      }
      continue;
    }

    if (c === '\\') {
      const n = src[pos + 1];
      if (strict && n === '\n') {
        const from = trimEnd(pos);
        flush();
        pos += 2;
        while (src[pos] === ' ' || src[pos] === '\t') pos++;
        nodes.push({ k: 'break', at: from, end: pos });
        continue;
      }
      if (!strict) {
        let run = 1;
        while (src[pos + run] === '\\' && !letters.has(pos + run) && !silent.has(pos + run)) run++;
        const rest = src.slice(pos + run, pos + run + 10);
        const escapes = isTyped(pos + run) && shorthandEscapes(charBefore(src, pos), rest, { jinshu, links });
        // Before a character shorthand reads, each pair spells one backslash; before any other they are as typed.
        for (let i = 0; i < run; i += escapes ? 2 : 1) {
          if (escapes) addPiece(pending, c, true);
          addText(escapes && i === run - 1 ? rest[0] : c);
        }
        pos += run + (escapes && run % 2 === 1 ? 1 : 0);
        continue;
      }
      if (isAsciiPunct(n)) {
        addPiece(pending, c, true);
        addText(n, 2);
        pos += 2;
        continue;
      }
      addText(c);
      pos += 1;
      continue;
    }

    if (c === '{' && !strict) {
      const b = scanBraced(src, pos, dialect);
      const outer = braced[braced.length - 1];
      if (b && (!outer || b.close + b.run.length < outer.close)) {
        const from = pos + b.open.length;
        const end = b.close + b.run.length + 1;
        flush();
        if (b.run === '$') {
          nodes.push({ k: 'math', math: src.slice(from, b.close), pieces: [{ text: b.open, shorthand: true }, { text: src.slice(from, b.close) }, { text: src.slice(b.close, end), shorthand: true }], whole: 'math' });
          pos = end;
          continue;
        }
        const own = markFor(b.run[0], b.run.length, b.tone);
        braced.push({ node: pushText(b.open), open: b.open, run: b.run, marks: own, mark: markNamed(own), close: b.close, delimBottom: delims });
        pos = from;
        continue;
      }
    }

    if (c === '`') {
      let n = 0;
      while (src[pos + n] === '`') n++;
      let close = -1;
      for (let i = pos + n; i < src.length; ) {
        if (src[i] !== '`') {
          i++;
          continue;
        }
        let m = 0;
        while (src[i + m] === '`') m++;
        if (m === n && !letters.has(i) && !plain.has(i)) {
          close = i;
          break;
        }
        i += m;
      }
      if (close < 0 || plain.has(pos)) {
        addText('`'.repeat(n));
        pos += n;
        continue;
      }
      const raw = src.slice(pos + n, close);
      let code = raw.replace(/\n/g, ' ');
      const padded = code.length >= 2 && code.startsWith(' ') && code.endsWith(' ') && /[^ ]/.test(code);
      if (padded) code = code.slice(1, -1);
      const ticks = '`'.repeat(n);
      const pieces: Piece[] = [];
      addPiece(pieces, ticks + (padded ? raw[0] : ''), true);
      addPiece(pieces, padded ? raw.slice(1, -1) : raw, false);
      addPiece(pieces, (padded ? raw[raw.length - 1] : '') + ticks, true);
      nodes[pushText(code, { code: true }, pieces)].whole = 'code';
      pos = close + n;
      continue;
    }

    if (c === '$') {
      let n = 0;
      while (src[pos + n] === '$') n++;
      const m = scanMath(src, pos, n, strict);
      if (m && !letters.has(m.end - n) && !plain.has(pos) && !plain.has(m.end - n)) {
        flush();
        const pieces: Piece[] = [];
        addPiece(pieces, src.slice(pos, pos + n), true);
        addPiece(pieces, m.math, false);
        addPiece(pieces, src.slice(pos + n + m.math.length, m.end), true);
        nodes.push({ k: 'math', math: m.math, pieces, whole: 'math', at: pos, end: m.end });
        pos = m.end;
      } else {
        addText('$'.repeat(n));
        pos += n;
      }
      continue;
    }

    if (DELIM_CHARS.has(c) && (c === '*' || c === '_' || c === '~' || jinshu)) {
      let n = 1;
      while (src[pos + n] === c && !edges.has(pos + n) && !letters.has(pos + n)) n++;
      let suffix = '';
      let tone: HighlightTone | undefined;
      if (c === '=' && n === 2) {
        const t = /^\{([a-z]+)\}/.exec(src.slice(pos + 2, pos + 12));
        if (t && TONES.has(t[1])) {
          suffix = t[0];
          tone = t[1] as HighlightTone;
        }
      }
      // Adjacent jinshu marks (`==a===={warning}b==`) meet as one run; split it into pairs (singles for `^`).
      const piece = c === '^' ? 1 : 2;
      if (jinshu && (c === '+' || c === '=' || c === '^') && n > piece && n % piece === 0) n = piece;
      if (c === '=' && n === 2 && !suffix) {
        const t = /^\{([a-z]+)\}/.exec(src.slice(pos + 2, pos + 12));
        if (t && TONES.has(t[1])) {
          suffix = t[0];
          tone = t[1] as HighlightTone;
        }
      }
      // A space escaped in shorthand (`**word\ **`) is text, so it lets the run close as a letter would.
      const prev = pos === 0 ? undefined : escapedSpaceBefore(pos) ? 'a' : charBefore(src, pos);
      const next = charAt(src, pos + n + suffix.length);
      const run = c.repeat(n) + suffix;
      if (!delimiterRunOk(c, n, dialect)) {
        addText(run);
        pos += run.length;
        continue;
      }
      // `=={tone}` only opens; what follows the `}` is content, a space included.
      const { open, close } = suffix ? { open: true, close: false } : canOpenClose(c, n, { prev, next, next2: next === undefined ? undefined : charAt(src, pos + n + next.length) }, strict, options.symbolsAsText ? punctP : punctPS);
      const node = pushRun(run);
      if (open || close) {
        const d: Delim = { node, ch: c, len: n, orig: n, at: pos, past: pos + run.length, canOpen: open, canClose: close, tone, prev: delims, next: null };
        if (delims) delims.next = d;
        delims = d;
      }
      pos += run.length;
      continue;
    }

    if (c === '[' || (c === '!' && src[pos + 1] === '[')) {
      const image = c === '!';
      const node = pushRun(image ? '![' : '[');
      brackets = { node, image, active: true, delimBottom: delims, pos, prev: brackets };
      pos += image ? 2 : 1;
      continue;
    }

    if (c === ']') {
      const end = closeBracket(pos);
      if (end < 0) {
        addText(']');
        pos += 1;
      } else pos = end;
      continue;
    }

    if (c === '<') {
      const rest = src.slice(pos);
      const uri = AUTOLINK_URI_RE.exec(rest);
      const email = uri ? null : AUTOLINK_EMAIL_RE.exec(rest);
      const m = uri ?? email;
      if (m) {
        const href = email ? `mailto:${m[1]}` : m[1];
        if (validateLink(href) === null) {
          nodes[pushText(m[1], { link: href }, [{ text: '<', shorthand: true }, { text: m[1] }, { text: '>', shorthand: true }])].whole = 'link';
        } else {
          options.warn?.(`Link "${m[0]}" is not a link Jinshu can keep; kept as text.`, 'link-as-text');
          addText(m[0]);
        }
        pos += m[0].length;
        continue;
      }
      const html = HTML_TAG_RE.exec(rest);
      if (html) {
        options.warn?.(`Raw HTML "${html[0].length > 40 ? `${html[0].slice(0, 40)}…` : html[0]}" is kept as text.`, 'raw-html');
        html[0].split('\n').forEach((line, i) => {
          if (i > 0) {
            flush();
            nodes.push({ k: 'break', at: pos, end: pos + 1 });
            pos += 1;
          }
          addText(line);
          pos += line.length;
        });
        continue;
      }
      addText(c);
      pos += 1;
      continue;
    }

    if (c === '&' && strict) {
      const e = readEntity(src.slice(pos));
      if (e) {
        const end = pos + e.length;
        addText(e.text, e.length);
        pos = end;
        continue;
      }
      addText(c);
      pos += 1;
      continue;
    }

    if (c === '⟦' && jinshu) {
      const end = findUnescaped(src, '⟧', pos + 1);
      const hash = end > 0 ? src.lastIndexOf('#', end) : -1;
      const atom = hash > pos ? atoms.get(src.slice(hash + 1, end)) : undefined;
      if (atom) {
        flush();
        const pieces: Piece[] = [{ text: c, shorthand: true }];
        // The fallback as written: a backslash before any character is shorthand, as `findUnescaped` reads it.
        for (let i = pos + 1; i < hash; i++) {
          if (src[i] === '\\' && i + 1 < hash) addPiece(pieces, src[i++], true);
          addPiece(pieces, src[i], false);
        }
        addPiece(pieces, src.slice(hash, end + 1), true);
        nodes.push({ k: 'atom', atom, pieces, whole: 'atom' });
        pos = end + 1;
        continue;
      }
    }

    if (links) {
      const auto = bareAt(pos);
      if (auto && validateLink(auto.href) === null) {
        // Its letters are no delimiters, link or not.
        if (addresses?.plain.has(auto.text) || held.some(address => !address.isLink && address.from < pos + auto.text.length && address.end > pos)) addText(auto.text);
        else Object.assign(nodes[pushText(auto.text, { link: auto.href })], { isAddress: true, whole: 'link' });
        pos += auto.text.length;
        continue;
      }
    }

    addText(c);
    pos += 1;
  }
  flush();
  processEmphasis(null);
  return nodes;
}

/** @internal Parses inline text into inlines and images; never throws. */
export function parseInlineNodes(source: string, options: InlineParseOptions): (Inline | InlineImage)[] {
  return inlinesOf(scanInline(source, options));
}

function inlinesOf(nodes: readonly PNode[]): (Inline | InlineImage)[] {
  const out: (Inline | InlineImage)[] = [];
  for (const node of nodes) {
    if (node.dead) continue;
    switch (node.k) {
      case 'text':
        if (node.text) out.push({ text: node.text, ...node.marks } as InlineRun);
        break;
      case 'break':
        out.push({ break: true });
        break;
      case 'math':
        out.push({ math: node.math });
        break;
      case 'atom':
        out.push(node.atom);
        break;
      case 'image':
        out.push({ image: true, ...(node.title ? { title: node.title } : {}), src: node.src, alt: node.alt, source: node.source, ...(node.marks.link ? { link: node.marks.link } : {}) });
        break;
    }
  }
  return out;
}

/** One character of what file text reads as, or a formula, and the source it was read from. */
export interface InlineUnit {
  readonly ch: string;
  readonly math?: string;
  readonly isBreak?: true;
  readonly link?: string;
  readonly start: number;
  readonly end: number;
}

/** A mark's source and what it holds; `isWhole` when that is spelled in no other way: a formula, an autolink. */
export interface InlineSpan {
  readonly mark: SourceMark;
  readonly start: number;
  readonly end: number;
  readonly inner: { readonly start: number; readonly end: number };
  readonly isWhole?: boolean;
}

/** @internal File text unit by unit, each with its source, and the source of each mark. */
export function inlineUnits(source: string, options: InlineParseOptions): { readonly units: readonly InlineUnit[]; readonly spans: readonly InlineSpan[] } {
  const units: InlineUnit[] = [];
  const spans: InlineSpan[] = [];
  const open = new Map<number, { readonly at: number; readonly size: number }>();
  for (const node of scanInline(source, { ...options, traced: true })) {
    if (node.dead) continue;
    const at = node.at ?? 0;
    for (const edge of node.edges ?? []) {
      const from = open.get(edge.id);
      if (!edge.end) open.set(edge.id, { at: at + edge.at, size: edge.size });
      else if (from) spans.push({ mark: edge.mark, start: from.at, end: at + edge.at, inner: { start: from.at + from.size, end: at + edge.at - edge.size } });
    }
    if (node.k === 'break') units.push({ ch: '\n', isBreak: true, start: at, end: node.end! });
    else if (node.k === 'math') {
      units.push({ ch: '$', math: node.math, start: at, end: node.end! });
      spans.push({ mark: 'math', start: at, end: node.end!, inner: { start: at, end: node.end! }, isWhole: true });
    } else if (node.k === 'text' || node.k === 'image') {
      const text = node.k === 'text' ? node.text : node.source;
      const sizes = (node.pieces ?? []).map(piece => piece.text.length);
      const head = node.whole && node.pieces![0].shorthand ? sizes[0] : 0;
      const from = at + (node.k === 'text' ? node.cut ?? 0 : 0) + head;
      const { link } = node.marks;
      let i = 0;
      for (const ch of text) {
        const last = i + ch.length - 1;
        units.push({ ch, ...(link === undefined ? {} : { link }), start: node.spans ? node.spans[2 * i] : from + i, end: node.spans ? node.spans[2 * last + 1] : from + last + 1 });
        i += ch.length;
      }
      // A bare address has no source but its text.
      const isAddress = node.k === 'text' && node.marks.link !== undefined && node.run === undefined && !node.spans && !node.edges;
      if (node.k === 'text' && (node.whole === 'code' || isAddress) && text !== '') {
        const end = node.whole ? at + sizes.reduce((sum, size) => sum + size, 0) : from + text.length;
        spans.push({ mark: node.whole ?? 'link', start: at, end, inner: { start: from, end: from + text.length }, ...(node.whole === 'code' ? {} : { isWhole: true }) });
      }
    }
  }
  return { units, spans };
}

/** What a stretch of source is drawn as: the marks of its run, or inside a formula or an atom. */
export type SegmentMarks = Marks & { math?: true; atom?: true };

/** Source text, `shorthand` where it only spells a mark (a delimiter, a link's address, an escape's backslash). */
export interface SourcePart {
  readonly text: string;
  readonly shorthand?: true;
}

/** Consecutive parts that share marks. */
export interface SourceSegment {
  readonly marks: SegmentMarks;
  readonly parts: readonly SourcePart[];
}

/** What a stretch of source spells, by the mark it makes. */
export type SourceMark = 'bold' | 'italic' | 'strike' | 'underline' | 'highlight' | 'super' | 'sub' | 'code' | 'link' | 'math' | 'atom';

/** The UTF-16 source of one mark: its delimiters and what they hold, a link's `[` to its `)`, an escape with its character, a code span, formula, atom or autolink. */
export interface SourceGroup {
  readonly start: number;
  readonly end: number;
  /** Absent for an escape. */
  readonly mark?: SourceMark;
  /** What the mark holds, between its delimiters. */
  readonly inner?: { readonly start: number; readonly end: number };
}

/** An editor's source as segments to draw, and each mark's whole source, to reveal as one. */
export interface SourceMarks {
  readonly segments: readonly SourceSegment[];
  readonly groups: readonly SourceGroup[];
}

/**
 * Shorthand split as `shorthandToInlines` reads it: the parts, in order, spell `source` exactly (a
 * source with no `\r`, as an editor holds), and without the shorthand parts they are the inlines' text
 * with their marks. An unmatched delimiter is plain text.
 */
export function sourceSegments(
  source: string,
  dialect: InlineDialect = 'jinshu',
  options?: Pick<InlineParseOptions, 'existingAtoms' | 'addresses' | 'held'>,
): SourceSegment[] {
  return sourceMarks(source, dialect, options).segments as SourceSegment[];
}

/** `sourceSegments` with each mark's source range, nested as the marks nest. */
export function sourceMarks(
  source: string,
  dialect: InlineDialect = 'jinshu',
  options?: Pick<InlineParseOptions, 'existingAtoms' | 'addresses' | 'held'>,
): SourceMarks {
  return marksOf(String(source ?? ''), scanInline(String(source ?? ''), { dialect, strict: false, existingAtoms: options?.existingAtoms, addresses: options?.addresses, held: options?.held }));
}

function marksOf(text: string, nodes: readonly PNode[]): SourceMarks {
  const out: { marks: SegmentMarks; parts: Piece[]; key: string }[] = [];
  const add = (text: string, shorthand: boolean | undefined, marks: SegmentMarks) => {
    if (!text) return;
    const own: SegmentMarks = { ...marks };
    // As the reader keeps them: code takes no highlight or script.
    if (own.code) {
      delete own.highlight;
      delete own.script;
    }
    const key = JSON.stringify(Object.keys(own).sort().map(k => [k, own[k as keyof SegmentMarks]]));
    const last = out[out.length - 1];
    if (last?.key === key) addPiece(last.parts, text, Boolean(shorthand));
    else out.push({ marks: own, parts: [shorthand ? { text, shorthand: true } : { text }], key });
  };
  for (const node of nodes) {
    if (node.dead) continue;
    if (node.k === 'text') {
      const spelled = { ...node.pair, ...node.marks };
      if (node.run !== undefined) {
        const cut = node.cut ?? 0;
        add(node.run.slice(0, cut), true, spelled);
        add(node.text, false, node.marks);
        add(node.run.slice(cut + node.text.length), true, spelled);
      } else for (const piece of node.pieces ?? []) add(piece.text, piece.shorthand, piece.shorthand ? spelled : node.marks);
    } else if (node.k === 'image') {
      // Shorthand reads an image as its source text, keeping only its link.
      add(node.source, false, node.marks.link ? { link: node.marks.link } : {});
    } else {
      const marks: SegmentMarks = node.k === 'math' ? { math: true } : node.k === 'atom' ? { atom: true } : {};
      for (const piece of node.pieces ?? []) add(piece.text, piece.shorthand, marks);
    }
  }
  const segments = out.map(({ marks, parts }) => ({ marks, parts }));
  // An editor refuses runs that miss its value; a source the scanner cannot spell back draws plain.
  const spelled = segments.map(segment => segment.parts.map(part => part.text).join('')).join('');
  if (spelled !== text) return { segments: text ? [{ marks: {}, parts: [{ text }] }] : [], groups: [] };
  return { segments, groups: groupsOf(nodes) };
}

/** The delimiters of shorthand that make marks and those that are letters, to hold while it is edited. */
export function heldMarks(source: string, dialect: InlineDialect, options?: Pick<InlineParseOptions, 'existingAtoms' | 'addresses' | 'held'>, nodes?: readonly PNode[]): HeldMarks {
  const marked = nodes ? marksOf(source, nodes) : sourceMarks(source, dialect, options);
  const { segments, groups } = marked;
  const runAt = (at: number, end: number): HeldRun => ({ at, text: source.slice(at, end) });
  let size = 0;
  const ends = segments.map(({ parts }) => (size += parts.reduce((sum, part) => sum + part.text.length, 0)));
  const linkAt = (place: number): string | undefined => {
    let [from, to] = [0, ends.length];
    while (from < to) {
      const mid = (from + to) >> 1;
      if (ends[mid] > place) to = mid;
      else from = mid + 1;
    }
    return segments[from]?.marks.link;
  };
  const pairs = groups.flatMap(({ mark, start, end, inner }) =>
    mark && inner && inner.start > start && mark !== 'atom' ? [{ mark, ...(mark === 'link' ? { link: linkAt(inner.start) } : {}), open: runAt(start, inner.start), close: runAt(inner.end, end) }] : []);
  const plain: HeldRun[] = [];
  const letters: { at: number; by?: number }[] = groups.flatMap(({ mark, start }) => (mark === undefined ? [{ at: start + 1, by: start }] : []));
  const escaped = new Set(letters.map(letter => letter.at));
  const addresses: { from: number; end: number; isLink: boolean }[] = [];
  let at = 0;
  for (const { marks, parts } of segments) {
    for (const { text, shorthand } of parts) {
      if (!shorthand && !marks.code && !marks.math && !marks.atom) {
        for (const { 0: letter, index } of text.matchAll(/[*_~+=^$`\\<]/g)) {
          if (escaped.has(at + index)) continue;
          // Complete, `<` with an address after it would be a link of its own, and go.
          if (letter === '\\' || letter === '<') letters.push({ at: at + index });
          else plain.push(runAt(at + index, at + index + 1));
        }
        for (let i = 0; MAY_HOLD_ADDRESS_RE.test(text) && i < text.length; ) {
          const found = addressAt(source, at + i, options?.addresses)?.text.slice(0, text.length - i);
          if (found && text.startsWith(found, i)) addresses.push({ from: at + i, end: at + i + found.length, isLink: marks.link !== undefined });
          i += found?.length ?? 1;
        }
      }
      at += text.length;
    }
  }
  return { pairs, plain, letters, typed: [], addresses, read: readLetters(marked) };
}

/** The letters shorthand reads as, a formula or an atom as one, and where each starts in it. */
export interface ReadLetters {
  readonly text: string;
  readonly starts: readonly number[];
}

function readLetters({ segments }: SourceMarks): ReadLetters {
  const starts: number[] = [];
  let [letters, at] = ['', 0];
  for (const { marks, parts } of segments) {
    const isOne = marks.math || marks.atom;
    if (isOne) {
      letters += '\ufffc';
      starts.push(at);
    }
    for (const { text, shorthand } of parts) {
      if (!shorthand && !isOne) {
        letters += text;
        for (let i = 0; i < text.length; i++) starts.push(at + i);
      }
      at += text.length;
    }
  }
  return { text: letters, starts };
}

/** Each mark's source range, from the edges the scanner left on its nodes. */
function groupsOf(nodes: readonly PNode[]): SourceGroup[] {
  const groups: SourceGroup[] = [];
  const open = new Map<number, { at: number; size: number }>();
  let at = 0;
  for (const node of nodes) {
    if (node.dead) continue;
    const pieces = node.pieces ?? [];
    const length =
      node.k === 'text' && node.run !== undefined ? node.run.length : node.k === 'image' ? node.source.length : pieces.reduce((sum, piece) => sum + piece.text.length, 0);
    for (const edge of node.edges ?? []) {
      if (!edge.end) open.set(edge.id, { at: at + edge.at, size: edge.size });
      else if (open.has(edge.id)) {
        const from = open.get(edge.id)!;
        const end = at + edge.at;
        groups.push({ start: from.at, end, mark: edge.mark, inner: { start: from.at + from.size, end: end - edge.size } });
      }
    }
    if (node.whole) {
      const head = pieces[0]?.shorthand ? pieces[0].text.length : 0;
      const tail = pieces.length > 1 && pieces[pieces.length - 1].shorthand ? pieces[pieces.length - 1].text.length : 0;
      groups.push({ start: at, end: at + length, mark: node.whole, inner: { start: at + head, end: at + length - tail } });
    }
    else if (node.k === 'text' && node.run === undefined) {
      // An escape: its backslash and the character after it.
      let from = at;
      pieces.forEach((piece, i) => {
        const next = pieces[i + 1]?.text;
        if (piece.shorthand && piece.text === '\\' && next) groups.push({ start: from, end: from + 1 + String.fromCodePoint(next.codePointAt(0)!).length });
        from += piece.text.length;
      });
    }
    at += length;
  }
  return groups.sort((a, b) => a.start - b.start || b.end - a.end);
}

/** Whether a `$` after `inside` ends a formula: not after a space, nor before what a next amount or name would start with (`$20-$30`, `$PATH:$HOME`). */
function mathCloses(inside: string, next: string | undefined): boolean {
  const last = lastChar(inside);
  if (isWs(last)) return false;
  if (next !== undefined && /\p{N}/u.test(next)) return false;
  return !((isNarrowWord(next) || next === '_' || next === '{') && !isNarrowWord(last) && !/[)}\]']/.test(last!));
}

/** Inline math at `pos` (a run of `n` dollars), or null. */
function scanMath(src: string, pos: number, n: number, strict: boolean): { math: string; end: number } | null {
  if (n > (strict ? 2 : 1)) return null;
  const from = pos + n;
  if (n === 1 && isWs(src[from])) return null;
  for (let i = from; i < src.length; i++) {
    const c = src[i];
    if (c === '\n' || (strict && c === '\\' && src[i + 1] === '\n')) return null;
    if (c === '\\' && strict) {
      i += 1;
      continue;
    }
    if (c !== '$') continue;
    let m = 0;
    while (src[i + m] === '$') m++;
    const math = src.slice(from, i);
    // `$a$$b$` is two maths: a single-dollar math closes at the first dollar of a longer run.
    if (math !== '' && (m === n || (n === 1 && m === 2)) && (n === 2 || mathCloses(math, m === 2 ? undefined : charAt(src, i + 1)))) {
      // `$20，赚了$` and `5$和6$`: amounts and words, not a formula.
      return !strict && (/^\d/.test(math) || /\d/.test(src[pos - 1] ?? '')) && !math.includes('\\') && [...math].some(isWide) ? null : { math, end: i + n };
    }
    // A formula holds no dollar, so one that closes nothing opens the next.
    if (n === 1) return null;
    i += m - 1;
  }
  return null;
}

/** Index of the first `ch` at or after `from` that is not backslash-escaped, or -1. */
function findUnescaped(src: string, ch: string, from: number): number {
  for (let i = from; i < src.length; i++) {
    if (src[i] === '\\' && i + 1 < src.length) {
      i += 1;
      continue;
    }
    if (src.startsWith(ch, i)) return i;
  }
  return -1;
}

/** Text an image stands for when it cannot be one: its own source. */
function imagesAsText(items: readonly (Inline | InlineImage)[]): Inline[] {
  return items.map(item => ('image' in item ? ({ text: item.source, ...(item.link ? { link: item.link } : {}) } as Inline) : item));
}

/** @internal Parses inline text and canonicalizes it; images become their source text. */
export function parseInlines(source: string, options: InlineParseOptions): Inline[] {
  const items = parseInlineNodes(source, options);
  if (options.warn && items.some(i => 'image' in i)) options.warn('An image inside text is kept as its Markdown source.', 'inline-image');
  return normalizeInlines(imagesAsText(items), { inHeading: options.inHeading });
}

// ============================================================================
// Writing
// ============================================================================

/** @internal Where written inline text goes; each place has its own escaping. */
export type InlineContext = 'shorthand' | 'block' | 'heading' | 'cell' | 'label';

export interface InlineWriteOptions {
  readonly dialect: InlineDialect;
  readonly context: InlineContext;
  /** Called once per thing the dialect cannot write (a mark, an atom, a break in a cell). */
  readonly onLoss?: (what: string) => void;
  /**
   * Source the text was read from as text (an inline image, raw HTML, a footnote reference): written as it
   * stands, unescaped, where that reads back the same.
   */
  readonly literals?: readonly string[];
  /** How the source closed the link to `link` with this text, from its `]` on: with a title, or by a name in `refs`. `at` is where the text starts. */
  readonly linkEnd?: (link: string, text: string, at: number) => string | undefined;
  readonly refs?: ReadonlyMap<string, LinkReference>;
  /** Shorthand: the addresses its reader will know of. */
  readonly addresses?: HeldAddresses;
}

interface Variant {
  readonly bare: boolean;
  readonly italic: '*' | '_';
  readonly bold: '*' | '_';
  /** Open `~sub~` outside `~~strike~~`, for when their tildes would run together. */
  readonly subOuter: boolean;
  /** Reopen emphasis with the other character after a `*` or `_` delimiter, so the runs stay apart. */
  readonly alternate: boolean;
  /** Shorthand: leave prose's own `*`, `++` and `$` bare, as a person types them. */
  readonly asTyped?: true;
  /** Shorthand: which marks take braces besides those whose bare delimiters cannot stand where they are. */
  readonly braces?: 'prose' | 'all';
  /** Shorthand: escape an address that is no link. */
  readonly escapesAddresses?: true;
}

const EMPHASIS = ['*', '_'] as const;

/** Equivalent spellings, tried in order; the first that reads back exactly wins. */
const VARIANTS: readonly Variant[] = [false, true].flatMap(subOuter =>
  [false, true].flatMap(alternate =>
    EMPHASIS.flatMap(bold => [true, false].flatMap(bare => EMPHASIS.map(italic => ({ bare, italic, bold, subOuter, alternate })))),
  ),
);

const PLAIN_VARIANTS = VARIANTS.filter(v => !v.bare);
/** Shorthand tries what a person would type, then escapes, then braces. */
const SHORTHAND_VARIANTS: readonly Variant[] = [
  { ...PLAIN_VARIANTS[0], asTyped: true },
  PLAIN_VARIANTS[0],
  { ...PLAIN_VARIANTS[0], asTyped: true, braces: 'prose' },
  { ...PLAIN_VARIANTS[0], braces: 'prose' },
  { ...PLAIN_VARIANTS[0], braces: 'all' },
  ...PLAIN_VARIANTS.slice(1),
];
/** For text with addresses: a link to itself as the bare address, then as any other link, and only then with a backslash in one that is no link. */
const ADDRESS_VARIANTS: readonly Variant[] = [
  ...SHORTHAND_VARIANTS.map(v => ({ ...v, bare: true })),
  ...SHORTHAND_VARIANTS,
  ...[true, false].flatMap(bare => SHORTHAND_VARIANTS.map(v => ({ ...v, bare, escapesAddresses: true as const }))),
];

/** A mark's two delimiters: `braced` puts both in braces. */
interface Pair {
  braced: boolean;
}

type Cell =
  | { kind: 'text'; ch: string; out: string; encoded?: boolean; inLink: boolean; seg: number }
  | { kind: 'syn'; out: string; delim?: { ch: string; len: number; role: 'open' | 'close'; pair: Pair }; role?: 'lopen' | 'lclose' | 'math' | 'code' | 'atom' | 'bare'; inLink: boolean; seg: number }
  | { kind: 'brk'; out: string; seg: number };

const MARK_ORDER = ['link', 'hl', 'b', 'i', 'u', 's', 'sup', 'sub'] as const;

function markKeys(run: InlineRun, dialect: InlineDialect): string[] {
  const keys: string[] = [];
  if (run.link) keys.push(`link:${run.link}`);
  if (dialect === 'jinshu' && run.highlight) keys.push(`hl:${run.highlight}`);
  if (run.bold) keys.push('b');
  if (run.italic) keys.push('i');
  if (dialect === 'jinshu' && run.underline) keys.push('u');
  if (run.strike) keys.push('s');
  if (dialect === 'jinshu' && run.script) keys.push(run.script === 'super' ? 'sup' : 'sub');
  return keys;
}

const orderOf = (key: string) => MARK_ORDER.indexOf(key.split(':')[0] as (typeof MARK_ORDER)[number]);

/** Writes a link destination so it reads back exactly. */
export function writeDestination(dest: string): string {
  if (dest === '' || /[\s<>\x00-\x1f\x7f]/.test(dest)) return `<${dest.replace(/[<>\\]/g, '\\$&')}>`;
  let depth = 0;
  let balanced = true;
  for (const c of dest) {
    if (c === '(') depth++;
    else if (c === ')' && --depth < 0) balanced = false;
  }
  if (depth !== 0) balanced = false;
  let out = '';
  for (let i = 0; i < dest.length; i++) {
    const c = dest[i];
    if (c === '\\' || (!balanced && (c === '(' || c === ')'))) out += `\\${c}`;
    else if (c === '&' && ENTITY_LIKE_RE.test(dest.slice(i))) out += '\\&';
    else out += c;
  }
  return out;
}

/** A code span for `code`: the shortest fence it does not contain, padded when needed. */
function codeSpan(code: string): string {
  const runs = new Set((code.match(/`+/g) ?? []).map(r => r.length));
  let n = 1;
  while (runs.has(n)) n++;
  const fence = '`'.repeat(n);
  const pad = code.startsWith('`') || code.endsWith('`') || (code.length >= 2 && code.startsWith(' ') && code.endsWith(' ') && /[^ ]/.test(code));
  return pad ? `${fence} ${code} ${fence}` : `${fence}${code}${fence}`;
}

/** @internal What the dialect can hold of canonical inlines: marks it cannot write are dropped, atoms become their fallback text. */
export function fitInlines(inlines: readonly Inline[], options: InlineWriteOptions): Inline[] {
  const markdown = options.dialect === 'markdown';
  const out: Inline[] = [];
  for (const item of inlines) {
    const kind = inlineKind(item);
    if (kind === 'text') {
      const run = item as InlineRun;
      if (markdown && (run.underline || run.highlight || run.script)) {
        if (run.underline) options.onLoss?.('underline');
        if (run.highlight) options.onLoss?.('highlight');
        if (run.script) options.onLoss?.(run.script === 'super' ? 'superscript' : 'subscript');
        const { underline: _u, highlight: _h, script: _s, ...rest } = run;
        out.push(rest as Inline);
      } else out.push(run);
    } else if (kind === 'atom') {
      if (markdown) {
        options.onLoss?.('inline atom');
        out.push({ text: (item as InlineAtom).fallback });
      } else out.push(item);
    } else if (kind === 'break') {
      if (options.context === 'heading' || options.context === 'cell' || options.context === 'label') {
        if (options.context === 'cell') options.onLoss?.('line break in a table cell');
        out.push({ text: ' ' });
      } else out.push(item);
    } else if (kind === 'math') {
      const math = (item as InlineMath).math;
      if (!mathWritable(math, options.dialect)) {
        options.onLoss?.('inline math');
        out.push({ text: math, code: true });
      } else out.push(item);
    }
  }
  // What was canonical and all fits still is.
  const fitted = out.length === inlines.length && out.every((item, i) => item === inlines[i]) ? out : normalizeInlines(out);
  return options.context === 'block' || options.context === 'heading' || options.context === 'cell' ? trimLineEdges(fitted) : fitted;
}

const isPlainText = (item: Inline | undefined): item is InlineRun => item !== undefined && inlineKind(item) === 'text' && !(item as InlineRun).code;

/** Drops what a Markdown line cannot say: spaces at the edges of each line, and breaks at the edges of the text. */
export function trimLineEdges(inlines: readonly Inline[]): Inline[] {
  const out = inlines.map(i => ({ ...i })) as Inline[];
  const trim = (at: number, step: 1 | -1) => {
    for (let i = at; i >= 0 && i < out.length && isPlainText(out[i]); i += step) {
      const run = out[i] as { text: string };
      run.text = step === 1 ? run.text.replace(/^[ \t]+/, '') : trimSpaceEnd(run.text);
      if (run.text !== '') break;
    }
  };
  trim(0, 1);
  trim(out.length - 1, -1);
  out.forEach((item, i) => {
    if (inlineKind(item) !== 'break') return;
    trim(i - 1, -1);
    trim(i + 1, 1);
  });
  const kept = normalizeInlines(out.filter(i => !(isPlainText(i) && i.text === '')));
  while (kept.length && inlineKind(kept[0]) === 'break') kept.shift();
  while (kept.length && inlineKind(kept[kept.length - 1]) === 'break') kept.pop();
  return kept;
}

/** Offsets of `text` that fall inside one of `literals`, leftmost and longest first. */
function literalSpans(text: string, literals: readonly string[] | undefined): boolean[] | null {
  if (!literals?.length) return null;
  const inside: boolean[] = new Array(text.length).fill(false);
  let any = false;
  for (const lit of [...literals].sort((a, b) => b.length - a.length)) {
    for (let at = text.indexOf(lit); at >= 0; at = text.indexOf(lit, at + lit.length)) {
      if (inside.slice(at, at + lit.length).some(Boolean)) continue;
      inside.fill(true, at, at + lit.length);
      any = true;
    }
  }
  return any ? inside : null;
}

function buildCells(inlines: readonly Inline[], options: InlineWriteOptions, variant: Variant, literals?: readonly string[], linkEnd?: InlineWriteOptions['linkEnd']): Cell[] {
  const { dialect } = options;
  const shorthand = options.context === 'shorthand';
  const cells: Cell[] = [];
  let seg = 0;
  let inLink = options.context === 'label';
  const stack: string[] = [];
  const linkEnds: (string | undefined)[] = [];
  let current = 0;
  const linkText = (key: string) => {
    let words = '';
    for (let i = current; i < inlines.length && keysOf[i].includes(key); i++) words += (inlines[i] as InlineRun).text;
    return words;
  };
  const syn = (out: string, extra: Partial<Extract<Cell, { kind: 'syn' }>> = {}) =>
    cells.push({ kind: 'syn', out, inLink, seg, ...extra });

  const delimOf = (key: string): { open: string; close: string; ch: string } | null => {
    if (key === 's') return { open: '~~', close: '~~', ch: '~' };
    if (key === 'u') return { open: '++', close: '++', ch: '+' };
    if (key === 'sup') return { open: '^', close: '^', ch: '^' };
    if (key === 'sub') return { open: '~', close: '~', ch: '~' };
    if (key.startsWith('hl:')) {
      const tone = key.slice(3);
      return { open: tone === 'accent' ? '==' : `=={${tone}}`, close: '==', ch: '=' };
    }
    return null;
  };
  // Emphasis opened right after a `*` or `_` delimiter would merge into its run; the other character keeps them apart.
  const emphasisChars: string[] = [];
  const pairs: Pair[] = [];
  const pairOf = (key: string): Pair => {
    const prose = key === 'u' || key === 'sup' || key === 'sub';
    const pair = { braced: shorthand && (variant.braces === 'all' || (variant.braces === 'prose' && prose)) };
    pairs.push(pair);
    return pair;
  };
  const open = (key: string) => {
    if (key === 'i' || key === 'b') {
      const prev = cells[cells.length - 1];
      const base = key === 'i' ? variant.italic : variant.bold;
      const other = base === '*' ? '_' : '*';
      const ch = variant.alternate && prev?.kind === 'syn' && prev.out.endsWith(base) ? other : base;
      emphasisChars.push(ch);
      syn(key === 'b' ? ch + ch : ch, { delim: { ch, len: key === 'b' ? 2 : 1, role: 'open', pair: pairOf(key) } });
      stack.push(key);
      return;
    }
    if (key.startsWith('link:')) {
      syn('[', { role: 'lopen' });
      linkEnds.push(linkEnd?.(key.slice(5), linkText(key), inlines.slice(0, current).reduce((sum, item) => sum + ('text' in item ? item.text.length : 1), 0)));
      inLink = true;
    } else {
      const d = delimOf(key)!;
      syn(d.open, { delim: { ch: d.ch, len: d.close.length, role: 'open', pair: pairOf(key) } });
    }
    stack.push(key);
  };
  const close = () => {
    const key = stack.pop()!;
    if (key.startsWith('link:')) {
      inLink = options.context === 'label';
      syn(linkEnds.pop() ?? `](${writeDestination(key.slice(5))})`, { role: 'lclose' });
    } else if (key === 'i' || key === 'b') {
      const ch = emphasisChars.pop()!;
      syn(key === 'b' ? ch + ch : ch, { delim: { ch, len: key === 'b' ? 2 : 1, role: 'close', pair: pairs.pop()! } });
    } else {
      const d = delimOf(key)!;
      syn(d.close, { delim: { ch: d.ch, len: d.close.length, role: 'close', pair: pairs.pop()! } });
    }
  };

  const items = inlines;
  const isBare = (i: number) => {
    if (!shorthand || !variant.bare || !isOwnAddress(items[i])) return false;
    const { text, link } = items[i] as InlineRun;
    const [before, after] = [items[i - 1], items[i + 1]];
    if ([before, after].some(beside => beside && 'link' in beside && beside.link === link) || options.addresses?.plain.has(text)) return false;
    // With no delimiter beside it, it must start and end where the link does.
    const [lead, tail] = [before, after].map(beside => (beside && 'text' in beside && String(markKeys(beside, dialect)) === String(markKeys({ ...(items[i] as InlineRun), link: undefined }, dialect)) ? beside.text : ''));
    return addressAt(text + tail, 0, options.addresses)?.text === text && !(link!.startsWith('mailto:') && /[\w.+-]$/.test(lead));
  };
  const keysOf = items.map((item, i) => (inlineKind(item) === 'text' ? markKeys(isBare(i) ? { ...(item as InlineRun), link: undefined } : (item as InlineRun), dialect) : []));
  for (let idx = 0; idx < items.length; idx++) {
    current = idx;
    const item = items[idx];
    const keys = keysOf[idx];
    let keep = 0;
    while (keep < stack.length && keys.includes(stack[keep])) keep++;
    while (stack.length > keep) close();
    const span = (key: string) => {
      let n = 0;
      while (idx + n < items.length && keysOf[idx + n].includes(key)) n++;
      return n;
    };
    const rank = (k: string) => (variant.subOuter && k === 'sub' ? orderOf('s') - 0.5 : orderOf(k));
    const missing = keys.filter(k => !stack.includes(k)).sort((a, b) => span(b) - span(a) || rank(a) - rank(b));
    const run = item as InlineRun;
    // A plain URL written bare reads back as the same link.
    if (
      variant.bare &&
      dialect === 'markdown' &&
      !shorthand &&
      options.context === 'block' &&
      missing.length === 1 &&
      keys.length === 1 &&
      !run.code &&
      run.link === run.text &&
      /^https?:\/\//i.test(run.text) &&
      span(keys[0]) === 1
    ) {
      syn(run.text, { role: 'bare' });
      continue;
    }
    for (const key of missing) open(key);
    switch (inlineKind(item)) {
      case 'break':
        cells.push({ kind: 'brk', out: shorthand ? '\n' : '\\\n', seg });
        seg += 1;
        break;
      case 'math':
        syn(shorthand && variant.braces ? `{$${(item as InlineMath).math}$}` : `$${(item as InlineMath).math}$`, { role: 'math' });
        break;
      case 'atom': {
        const atom = item as InlineAtom;
        let fallback = '';
        for (const ch of atom.fallback) fallback += ch === '\\' || ch === '⟧' || ch === '#' ? `\\${ch}` : ch;
        syn(`⟦${fallback}#${atom.id}⟧`, { role: 'atom' });
        break;
      }
      case 'text': {
        if (run.code) {
          syn(codeSpan(run.text), { role: 'code' });
          break;
        }
        if (isBare(idx)) {
          syn(run.text, { role: 'bare' });
          break;
        }
        const verbatim = literalSpans(run.text, literals);
        let at = 0;
        for (const ch of run.text) {
          // A verbatim character counts as already written: nothing escapes or encodes it.
          cells.push({ kind: 'text', ch, out: ch, inLink, seg, ...(verbatim?.[at] ? { encoded: true } : {}) });
          at += ch.length;
        }
        break;
      }
    }
  }
  while (stack.length) close();
  return cells;
}

const first = (cell: Cell | undefined): string | undefined => (cell ? charAt(cell.out, 0) : undefined);
const last = (cell: Cell | undefined): string | undefined => (cell ? lastChar(cell.out) : undefined);

function entityOf(ch: string): string {
  return `&#${ch.codePointAt(0)};`;
}

const isOutsideLink = (cell: Cell) => cell.kind === 'text' && !cell.inLink;

/** Renders cells with the escaping each character needs in its context. */
function renderCells(cells: Cell[], options: InlineWriteOptions, { asTyped, escapesAddresses }: Partial<Variant> = {}): string {
  const strict = options.context !== 'shorthand';
  const jinshu = options.dialect === 'jinshu';
  const prevCell = (i: number) => (i > 0 && cells[i - 1].kind !== 'brk' ? cells[i - 1] : undefined);
  const nextCell = (i: number) => (i + 1 < cells.length && cells[i + 1].kind !== 'brk' ? cells[i + 1] : undefined);
  const encode = (cell: Cell | undefined): boolean => {
    if (!cell || cell.kind !== 'text' || cell.encoded) return false;
    if (strict) cell.out = entityOf(cell.ch);
    else if (cell.ch === ' ' || cell.ch === '\t') cell.out = `\\${cell.ch}`;
    else return false;
    cell.encoded = true;
    return true;
  };

  const around = (from: number, to = from): Around => {
    const after = nextCell(to);
    const next = first(after);
    const next2 = next === undefined ? undefined : (charAt(after!.out, next.length) ?? first(nextCell(to + 1)));
    return { prev: last(prevCell(from)), next, next2 };
  };
  const braceOf = (cell: Extract<Cell, { kind: 'syn' }>) => {
    if (!cell.delim?.pair.braced || /[{}]$|^\{/.test(cell.delim.role === 'open' ? cell.out.slice(0, 1) : cell.out.slice(-1))) return;
    cell.out = cell.delim.role === 'open' ? `{${cell.out}` : `${cell.out}}`;
  };

  // Delimiters must flank as openers and closers; where they cannot, encode the character in the way, or in shorthand put them in braces.
  const punctFns: readonly PunctFn[] = strict ? [punctPS, punctP] : [punctPS];
  for (let pass = 0; pass < 4; pass++) {
    let changed = false;
    for (let i = 0; i < cells.length; i++) {
      const cell = cells[i];
      if (strict && cell.kind === 'syn' && cell.role === 'math') {
        const after = nextCell(i);
        if (!mathCloses(cell.out.slice(1, -1), first(after)) && encode(after)) changed = true;
      }
      if (cell.kind !== 'syn' || !cell.delim) continue;
      const { ch, len, role, pair } = cell.delim;
      const inside = role === 'open' ? nextCell(i) : prevCell(i);
      // After a bare `=={tone}` a space is content already.
      const spaceHolds = strict || (role === 'open' && !pair.braced && cell.out.startsWith('=={'));
      if (!spaceHolds && inside?.kind === 'text' && isWs(inside.ch) && encode(inside)) changed = true;
      braceOf(cell);
      if (pair.braced || cell.out.startsWith('=={')) continue;
      for (const punct of punctFns) {
        const oc = canOpenClose(ch, len, around(i), strict, punct);
        if (role === 'open' ? oc.open : oc.close) continue;
        if (!strict) {
          pair.braced = true;
          changed = true;
        } else if (role === 'open') {
          const n = nextCell(i);
          if (n?.kind === 'text' && isWs(n.ch) && encode(n)) changed = true;
          else if (encode(prevCell(i))) changed = true;
        } else {
          const p = prevCell(i);
          if (p?.kind === 'text' && isWs(p.ch) && encode(p)) changed = true;
          else if (encode(nextCell(i))) changed = true;
        }
      }
    }
    if (!changed) break;
  }

  // Characters that would read as syntax get a backslash.
  const laterClose: boolean[] = new Array(cells.length + 1).fill(false);
  for (let i = cells.length - 1; i >= 0; i--) laterClose[i] = laterClose[i + 1] || cells[i].out.includes(']');
  const segDollars = new Map<number, number>();
  for (const cell of cells) {
    if (cell.kind === 'text' && cell.ch === '$') segDollars.set(cell.seg, (segDollars.get(cell.seg) ?? 0) + 1);
    if (cell.kind === 'syn') segDollars.set(cell.seg, (segDollars.get(cell.seg) ?? 0) + (cell.role === 'math' ? 2 : cell.out.split('$').length - 1));
  }
  const autolinkEscapes = new Set<number>();
  // Inside a link's text nothing autolinks.
  if (strict ? !jinshu && options.context !== 'label' : escapesAddresses) {
    for (let i = 0; i < cells.length; ) {
      if (!isOutsideLink(cells[i])) {
        i++;
        continue;
      }
      let j = i;
      let s = '';
      const at: number[] = [];
      while (j < cells.length && isOutsideLink(cells[j])) {
        const c = cells[j] as Extract<Cell, { kind: 'text' }>;
        for (let u = 0; u < c.ch.length; u++) at.push(j);
        s += c.ch;
        j++;
      }
      for (const m of s.matchAll(/https?(:)\/\//gi)) autolinkEscapes.add(at[m.index! + m[0].indexOf(':')]);
      for (const m of s.matchAll(/www(\.)/gi)) autolinkEscapes.add(at[m.index! + 3]);
      for (const m of s.matchAll(/[A-Za-z0-9._+-](@)[A-Za-z0-9_-]/g)) autolinkEscapes.add(at[m.index! + 1]);
      i = j;
    }
  }
  for (const cell of cells) if (cell.kind === 'syn') braceOf(cell);

  for (let i = 0; i < cells.length; i++) {
    const cell = cells[i];
    if (cell.kind !== 'text' || cell.encoded) continue;
    const c = cell.ch;
    let esc = false;
    if (c === '\\') {
      // Shorthand doubles it once what follows is written, below.
      if (!strict) {
        cell.out = BACKSLASH;
        continue;
      }
      const after = first(nextCell(i));
      esc = after === undefined || isAsciiPunct(after);
    } else if (asTyped && !autolinkEscapes.has(i) && '*_~+=^$`[]{}<!'.includes(c)) continue;
    else if (DELIM_CHARS.has(c) && (c === '*' || c === '_' || c === '~' || jinshu)) {
      const a = i;
      let b = i;
      while (b + 1 < cells.length && cells[b + 1].kind === 'text' && (cells[b + 1] as { ch: string }).ch === c && !(cells[b + 1] as { encoded?: boolean }).encoded) b++;
      const len = b - a + 1;
      const before = prevCell(a);
      const after = nextCell(b);
      const touchesSyntax = (before?.kind === 'syn' && before.out.endsWith(c)) || (after?.kind === 'syn' && after.out.startsWith(c));
      let active = touchesSyntax || (!strict && first(after) === '}');
      if (!active && (c === '*' || c === '_' || c === '~' || len >= (c === '^' ? 1 : 2))) {
        for (const punct of punctFns) {
          const oc = canOpenClose(c, len, around(a, b), strict, punct);
          if (oc.open || oc.close) active = true;
        }
      }
      // The whole run is written one way.
      if (active) for (let j = a; j <= b; j++) cells[j].out = `\\${c}`;
      i = b;
      continue;
    } else if (c === '`') esc = true;
    else if (c === '[') esc = options.context === 'label' || laterClose[i + 1];
    else if (c === ']') esc = cell.inLink;
    else if (c === '!') esc = nextCell(i)?.kind === 'syn' && (nextCell(i) as { role?: string }).role === 'lopen';
    else if (c === '<') esc = /[A-Za-z/!?]/.test(first(nextCell(i)) ?? '');
    else if (c === '&') {
      if (strict) {
        let s = '&';
        for (let j = i + 1; j < cells.length && cells[j].kind === 'text' && s.length < 40; j++) s += (cells[j] as { ch: string }).ch;
        esc = ENTITY_LIKE_RE.test(s);
      }
    } else if (c === '$') esc = (segDollars.get(cell.seg) ?? 0) >= 2;
    else if (c === '⟦') esc = jinshu;
    else if (c === '{') {
      const p = prevCell(i);
      esc = (!strict && /^[*_~+=^$]/.test(first(nextCell(i)) ?? '')) || (jinshu && p?.kind === 'syn' && p.delim?.ch === '=' && p.delim.role === 'open' && /^\{?==$/.test(p.out) && (strict || /^(?:accent|warning|success|danger)\}/.test(cells.slice(i + 1, i + 10).map(cell => cell.out).join(''))));
    } else if (autolinkEscapes.has(i)) esc = true;
    if (esc) cell.out = `\\${c}`;
  }

  // A line that would start a block gets its first character escaped; an empty one is just its break.
  const segCount = cells.filter(c => c.kind === 'brk').length + 1;
  const lines: string[] = Array.from({ length: segCount }, () => '');
  const breaks: string[] = [];
  for (const cell of cells) {
    if (cell.kind === 'brk') breaks.push(cell.out);
    else lines[cell.seg] += cell.out;
  }
  let out = '';
  lines.forEach((line, n) => {
    let l = line;
    if (options.context === 'block') {
      if (l !== '') l = escapeLineStart(l, n === 0);
    }
    out += l + (n < breaks.length ? breaks[n] : '');
  });
  if (!strict) out = writeBackslashes(out, { jinshu, links: readsAddresses(options) });
  if (options.context === 'heading') out = escapeClosingHashes(out);
  if (options.context === 'cell') out = out.replace(/\|/g, '\\|');
  return out;
}

/** Stands for a literal backslash until shorthand knows what follows it. */
const BACKSLASH = '\u0000';

/** Writes literal backslashes: doubled before what they would escape, as typed elsewhere. */
function writeBackslashes(text: string, reads: { readonly jinshu: boolean; readonly links: boolean }): string {
  if (!text.includes(BACKSLASH)) return text;
  let out = '';
  for (let end = text.length; end > 0; ) {
    if (text[end - 1] !== BACKSLASH) {
      out = text[--end] + out;
      continue;
    }
    let from = end;
    while (text[from - 1] === BACKSLASH) from--;
    const doubled = out[0] === '\\' || shorthandEscapes(charBefore(text, from), out, reads);
    out = '\\'.repeat((end - from) * (doubled ? 2 : 1)) + out;
    end = from;
  }
  return out;
}

const THEMATIC_RE = /^(?:(?:\*[ \t]*){3,}|(?:-[ \t]*){3,}|(?:_[ \t]*){3,})$/;
const DELIM_ROW_RE = /^\|?[ \t]*:?-+:?[ \t]*(?:\|[ \t]*:?-+:?[ \t]*)*\|?[ \t]*$/;

/** Escapes what would make a line of a paragraph start a block. */
function escapeLineStart(line: string, firstLine: boolean): string {
  if (/^#{1,6}(?:[ \t]|$)/.test(line)) return escapeLead(line);
  if (/^[>+]/.test(line) && (line[0] === '>' || /^\+(?:[ \t]|$)/.test(line))) return escapeLead(line);
  // Two stars make a divider with the mark of a list before them.
  if (/^[-*](?:[ \t]|$)|^\*(?:[ \t]*\*)+[ \t]*$/.test(line) || THEMATIC_RE.test(line)) return escapeLead(line);
  const ordered = /^(\d{1,9})([.)])(?:[ \t]|$)/.exec(line);
  if (ordered) return `${ordered[1]}\\${line.slice(ordered[1].length)}`;
  if (/^(?:```|~~~)/.test(line)) return escapeLead(line);
  // Checked on a first line too: a callout's alert line comes before it.
  if (/^(?:=+|-+)[ \t]*$/.test(line) || (!firstLine && line.includes('|') && DELIM_ROW_RE.test(line))) return escapeLead(line);
  // Under the text of an item, that of one in it makes a table with the mark before it.
  if (line.startsWith('|') && DELIM_ROW_RE.test(`- ${line}`)) return escapeLead(line);
  return line;
}

/** Escapes a line's first character; a leading `*`, `_` or `~` run is escaped whole so no shorter run is left to pair. */
function escapeLead(line: string): string {
  const run = /^([*_~])\1*/.exec(line);
  if (!run) return `\\${line}`;
  return run[0].replace(/./g, '\\$&') + line.slice(run[0].length);
}

/** A heading's trailing `#`s would be read as its closing sequence. */
function escapeClosingHashes(content: string): string {
  const m = /(^|[ \t])(#+)$/.exec(content);
  if (!m) return content;
  const at = content.length - m[2].length;
  return `${content.slice(0, at)}\\${content.slice(at)}`;
}

/** @internal Reads back what `renderCells` wrote, the way its context reads it. */
export function readInlineContext(text: string, options: InlineParseOptions, context: InlineContext): Inline[] {
  if (context === 'shorthand') return parseInlines(text, options);
  if (context === 'label') return normalizeInlines(parseInlines(text, options).map(i => ('link' in i ? { ...i, link: undefined } : i)));
  if (context === 'block') return parseInlines(paragraphSource(text.split('\n')), options);
  if (context === 'heading') return parseInlines(headingSource(text), options);
  // A pipe the row splitter would take as a cell edge cannot be written in this cell.
  for (let i = 0; i < text.length; i++) {
    if (text[i] === '\\') i += 1;
    else if (text[i] === '|') return [{ text: '\u0000' }];
  }
  return parseInlines(cellSource(text), options);
}

/** A paragraph's inline source from its lines, as CommonMark strips them. */
export function paragraphSource(lines: readonly string[]): string {
  return trimSpaceEnd(lines.map(l => l.replace(/^[ \t]+/, '')).join('\n'));
}

/** An ATX heading's content: trimmed, without the closing `#` sequence. */
export function headingSource(content: string): string {
  const s = trimSpaceEnd(content.replace(/^[ \t]+/, ''));
  let end = s.length;
  while (s[end - 1] === '#') end--;
  // Hashes close a heading only after a space, or alone.
  if (end === 0 || (end < s.length && (s[end - 1] === ' ' || s[end - 1] === '\t'))) return trimSpaceEnd(s.slice(0, end));
  return s;
}

/** A table cell's inline source: trimmed, with `\|` read as `|`. */
export function cellSource(raw: string): string {
  return trimSpaceEnd(raw.replace(/^[ \t]+/, '')).replace(/\\\|/g, '|');
}

/** Prose without a character any dialect reads as more than itself: letters, digits, single spaces, brackets and quotation marks, and stops before a space or a closing one. */
const BARE_PROSE = /^[\p{L}(“"](?:[\p{L}\p{N}，。！？、；：“”‘’（）()"%—–…]|[,;.:?!](?=[ )"”\p{N}]|$)|[-'’/](?=\p{L})| (?=[\p{L}\p{N}(“"—–]))*$/u;

/** One line of words in a field without a character that could be, or start, a mark or an address. */
const BARE_TYPED = /^(?!\s)(?:[^\\`*_~=+^$[\]{}<>&|⟦⟧@/\n\r]|\/(?!\/))*(?<!\s)$/;

/**
 * @internal Writes inlines in a dialect and context. Tries a few equivalent spellings and keeps the
 * first that reads back exactly; `exact` is false when none did.
 */
export function writeInlines(inlines: readonly Inline[], options: InlineWriteOptions): { text: string; exact: boolean; nodes?: readonly PNode[] } {
  const fitted = fitInlines(normalizeInlines(inlines), options);
  if (fitted.length === 1 && Object.keys(fitted[0]).length === 1) {
    const { text } = fitted[0] as InlineRun;
    const isShorthand = options.context === 'shorthand';
    if (text !== undefined && (isShorthand ? BARE_TYPED : BARE_PROSE).test(text) && !/www\./i.test(text)) return { text, exact: true, ...(isShorthand ? { nodes: [{ k: 'text', text, marks: {}, pieces: [{ text }] }] } : {}) };
  }
  const strict = options.context !== 'shorthand';
  const parseOptions: InlineParseOptions = {
    dialect: options.dialect,
    strict,
    existingAtoms: fitted.filter(i => inlineKind(i) === 'atom') as InlineAtom[],
    inHeading: options.context === 'heading',
    ...(options.refs ? { refs: options.refs } : {}),
    ...(options.addresses ? { addresses: options.addresses } : {}),
  };
  const isShorthand = options.context === 'shorthand';
  const want = JSON.stringify(isShorthand ? fitted : normalizeInlines(fitted, { inHeading: options.context === 'heading' }));
  const variants = !strict ? (fitted.some(item => 'text' in item && MAY_HOLD_ADDRESS_RE.test(item.text)) ? ADDRESS_VARIANTS : SHORTHAND_VARIANTS) : options.dialect === 'markdown' && options.context === 'block' ? VARIANTS : PLAIN_VARIANTS;
  let fallback: string | undefined;
  // Source read as text is first tried as it stood, then escaped like any other text.
  const plain = variants.map(v => [v, undefined] as const);
  const tries = options.literals?.length ? [...variants.map(v => [v, options.literals] as const), ...plain] : plain;
  const hasLinks = options.linkEnd !== undefined && fitted.some(item => 'link' in item && item.link !== undefined);
  for (const [variant, literals, linkEnd] of [...(hasLinks ? tries.map(each => [...each, options.linkEnd] as const) : []), ...tries.map(each => [...each, undefined] as const)]) {
    const text = renderCells(buildCells(fitted, options, variant, literals, linkEnd), options, variant);
    if (isShorthand) {
      const nodes = scanInline(text, parseOptions);
      if (JSON.stringify(normalizeInlines(imagesAsText(inlinesOf(nodes)))) === want) return { text, exact: true, nodes };
    }
    const reads = (o: InlineParseOptions) => JSON.stringify(readInlineContext(text, o, options.context)) === want;
    if (!isShorthand && reads(parseOptions) && reads({ ...parseOptions, symbolsAsText: true })) return { text, exact: true };
    fallback ??= variant.bare || variant.asTyped || literals || linkEnd || variant.escapesAddresses ? undefined : text;
  }
  return { text: fallback!, exact: false };
}

// ============================================================================
// Shorthand: the editor's text form
// ============================================================================

/** All inline atoms in `inlines`, for `shorthandToInlines(..., { existingAtoms })`. */
export function atomsIn(inlines: readonly Inline[] | undefined): InlineAtom[] {
  return Array.isArray(inlines) ? (inlines.filter(i => inlineKind(i) === 'atom') as InlineAtom[]) : [];
}

const MAY_HOLD_ADDRESS_RE = /:\/\/|www\.|@/i;

/** What `www.a.org` is linked to when it is typed, where a file reads `http://`. */
const secured = (href: string, text: string) => (/^www\./i.test(text) ? href.replace(/^http:/, 'https:') : href);

const isOwnAddress = (item: Inline | undefined): boolean => {
  if (!item || !('text' in item) || !item.link || item.code || !MAY_HOLD_ADDRESS_RE.test(item.text)) return false;
  const found = scanBareLink(item.text, 0);
  return found?.text === item.text && (found.href === item.link || secured(found.href, item.text) === item.link);
};

const linkOf = (item: Inline): string | undefined => ('link' in item ? item.link : undefined);

/** The addresses in `inlines`, for the options that write and read their shorthand. */
export function addressesIn(inlines: readonly Inline[] | undefined): HeldAddresses {
  const [linked, plain, blank] = [new Map<string, string>(), new Set<string>(), new Set<string>()];
  const all = inlines ?? [];
  for (let at = 0, end = 0; at < all.length; at = Math.max(end, at + 1)) {
    const link = linkOf(all[at]);
    if (!link) continue;
    for (end = at; end < all.length && linkOf(all[end]) === link; ) end += 1;
    if (all.slice(at, end).every(item => 'text' in item && item.text.trim() === '')) blank.add(link);
  }
  // Each run's words, and those of runs that stand together.
  const texts: string[] = [];
  let words = '';
  for (const item of inlines ?? []) {
    if ('text' in item && !item.link && !item.code) {
      words += item.text;
      texts.push(item.text);
      continue;
    }
    if (isOwnAddress(item)) linked.set((item as InlineRun).text, (item as InlineRun).link!);
    texts.push(words);
    words = '';
  }
  for (const text of new Set([...texts, words])) {
    if (!MAY_HOLD_ADDRESS_RE.test(text)) continue;
    for (let at = 0; at < text.length; ) {
      const found = addressAt(text, at, { linked, plain: new Set(), blank });
      if (found) plain.add(found.text);
      at += found?.text.length ?? 1;
    }
  }
  return { linked, plain, blank };
}

/** Whether a bare address can be a link: in Markdown any, elsewhere only in a text that had one. */
const readsAddresses = ({ dialect, addresses }: Pick<InlineParseOptions, 'dialect' | 'addresses'>): boolean => dialect === 'markdown' || (addresses?.linked.size ?? 0) > 0;

/** Whether an address can start at `at`: at one of its own letters, and an e-mail address where no other comes before. */
const isAddressStart = (source: string, at: number): boolean => /[\w.+-]/.test(source[at]) && (/[hw]/i.test(source[at]) || at === 0 || !/[\w.+-]/.test(source[at - 1]));

/** Everywhere one of `texts` stands in `source`. */
function placesOf(source: string, texts: Iterable<string>): Set<number> {
  const places = new Set<number>();
  for (const text of texts) for (let at = source.indexOf(text); at >= 0; at = source.indexOf(text, at + 1)) places.add(at);
  return places;
}

/** What ends an address the text held, where one found anew would go on. */
const AFTER_ADDRESS_RE = /^(?:[^\x21-\x7e]|[*{}`[]|~~|==|\+\+|[_^](?!\w)|\]\()/;

/** The bare address at `pos`; one the text held stays itself beside what is typed after it: `https://a.org，`. */
function addressAt(source: string, pos: number, held: HeldAddresses | undefined): { readonly text: string; readonly href: string } | null {
  const found = scanBareLink(source, pos);
  const goesOn = (text: string) => found!.text.length > text.length && AFTER_ADDRESS_RE.test(source.slice(pos + text.length, pos + text.length + 2));
  for (const [text, href] of held?.linked ?? []) {
    if (source.startsWith(text, pos) && (!found || found.text === text || goesOn(text))) return { text, href };
  }
  for (const text of held?.plain ?? []) if (found && source.startsWith(text, pos) && goesOn(text)) return { text, href: found.href };
  const isSecure = found && [...(held?.linked ?? [])].some(([text, href]) => secured(href, text) === href && /^www\./i.test(text));
  return isSecure ? { text: found.text, href: secured(found.href, found.text) } : found;
}

/**
 * Inlines as editable shorthand; each line break is a newline. `markdown` writes only what Markdown holds.
 * `addresses` are those the text will be read back with.
 */
export function inlinesToShorthand(inlines: readonly Inline[], options?: { readonly dialect?: InlineDialect; readonly addresses?: HeldAddresses }): string {
  return writeInlines(inlines, { dialect: options?.dialect ?? 'jinshu', context: 'shorthand', ...(options?.addresses ? { addresses: options.addresses } : {}) }).text;
}

/** The shorthand a field opens with, and what its delimiters are, from the reading that checked it. */
export function openShorthand(inlines: readonly Inline[], options: { readonly dialect?: InlineDialect; readonly existingAtoms?: readonly InlineAtom[]; readonly addresses?: HeldAddresses }): { readonly text: string; readonly held: HeldMarks } {
  const dialect = options.dialect ?? 'jinshu';
  const { text, nodes } = writeInlines(inlines, { dialect, context: 'shorthand', ...(options.addresses ? { addresses: options.addresses } : {}) });
  return { text, held: heldMarks(text, dialect, options, nodes) };
}

/**
 * Parses shorthand back into canonical inlines. Never throws; an unmatched delimiter or a link whose
 * target Jinshu cannot keep stays literal text. Atom tokens resolve against `existingAtoms` by id.
 */
export function shorthandToInlines(
  source: string,
  options?: {
    /** @default false */
    readonly inHeading?: boolean;
    readonly existingAtoms?: readonly InlineAtom[];
    /** The addresses of the text the shorthand was written from. */
    readonly addresses?: HeldAddresses;
    readonly held?: HeldMarks;
    readonly dialect?: InlineDialect;
  },
): Inline[] {
  return parseInlines(source, {
    dialect: options?.dialect ?? 'jinshu',
    strict: false,
    inHeading: options?.inHeading,
    existingAtoms: options?.existingAtoms,
    addresses: options?.addresses,
    held: options?.held,
  });
}

/** Shorthand read once: what it says, and where in it each letter of that starts. */
export function readShorthand(source: string, options: Partial<Pick<InlineParseOptions, 'dialect' | 'inHeading' | 'existingAtoms' | 'addresses' | 'held'>>): { readonly inlines: Inline[]; readonly letters: ReadLetters } {
  const nodes = scanInline(source, { ...options, dialect: options.dialect ?? 'jinshu', strict: false });
  return { inlines: normalizeInlines(imagesAsText(inlinesOf(nodes)), { inHeading: options.inHeading }), letters: readLetters(marksOf(source, nodes)) };
}
