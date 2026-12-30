/**
 * Whether what was pasted is all in what was made of it. This reads the clipboard in its own simple way and shares
 * nothing with the converters, so that a word one of them drops is missed here.
 */
import { COLUMN_FIELDS, INLINE_FIELDS, LIST_ITEM_FIELDS, PARTS, TABLE_ROW_FIELDS, blockFields, isRecord, type FieldSpec } from './fields.ts';
import { inlineKind } from './helpers.ts';

const UNSEEN = new Set(['head', 'script', 'style', 'title', 'template', 'noscript', 'iframe', 'object', 'svg', 'canvas', 'audio', 'video', 'select', 'textarea', 'button', 'noembed', 'noframes', 'xml', 'math', 'mjx-container']);
const LEAF = new Set(['area', 'base', 'br', 'col', 'embed', 'hr', 'img', 'input', 'link', 'meta', 'param', 'source', 'track', 'wbr']);
const INLINE = new Set(['a', 'abbr', 'b', 'bdi', 'bdo', 'big', 'cite', 'code', 'data', 'del', 'dfn', 'em', 'font', 'i', 'ins', 'kbd', 'mark', 'meta', 'q', 's', 'samp', 'small', 'span', 'strike', 'strong', 'sub', 'sup', 'time', 'tt', 'u', 'var', 'wbr']);
const NAME_RE = /<(\/?)([a-zA-Z][\w:-]*)/y;
/** Hidden, a list marker of a word processor, or a formula, which is kept as what it means. */
const UNSEEN_RE = /\shidden(?=[\s=/]|$)|\saria-hidden\s*=\s*["']?true|display\s*:\s*none|mso-list\s*:\s*ignore|\sclass\s*=\s*(?:"[^"]*|'[^']*)(?<![\w-])(?:katex(?:-display|-block)?|mathjax(?:_display|_svg)?|mwe-math-element|math-(?:inline|block|display))(?![\w-])/i;
const MARKER_RE = /<!(?:--)?\[if !support\w+\](?:--)?>/gi;
const MARKER_END_RE = /<!(?:--)?\[endif\](?:--)?>/gi;
/** What a page puts over a box of code: one word for its language, and a way to copy it. */
const LABEL_RE = /(<pre\b[^<>]*>)((?:[^<]|<(?!\/?pre\b|code\b))*)(<code\b)/gi;
const COPY_RE = /^(?:copy|copied|code|复制|代码|复制代码)$/i;

/** The types of a field that shows what is typed in it. */
export const TYPED_RE = /^(?:text|search|email|url|tel|number|date|time|month|week|datetime-local)$/i;

const NAMED: Readonly<Record<string, string>> = { amp: '&', lt: '<', gt: '>', quot: '"', apos: "'", nbsp: ' ' };
/** Stands for a character whose name is not known here; the word it is in is not looked for. */
export const UNKNOWN = '\ue000';
const decoded = (text: string) =>
  text.replace(/&(?:#(\d+)|#x([\da-f]+)|([a-z]\w*))(;?)/gi, (all, decimal?: string, hex?: string, name?: string, end?: string) => {
    if (name !== undefined) return NAMED[name] ?? (end ? UNKNOWN : all);
    const code = decimal !== undefined ? parseInt(decimal, 10) : parseInt(hex!, 16);
    return code > 0 && code <= 0x10ffff ? String.fromCodePoint(code) : UNKNOWN;
  });

/** Characters that show nothing where they stand: soft hyphens, joiners, the kind of an emoji. */
const UNDRAWN_RE = /[\u00ad\u200b-\u200d\u2060\ufe0e\ufe0f\ufeff]/g;
const WORD_RE = /[\p{L}\p{N}\ue000]/u;
/**
 * A word, what changes the number it stands at, what stands between two numbers, and the pictures people tick and warn with.
 * In one piece: the build spells out \p{…} for HarmonyOS only where it stands in the pattern itself.
 */
const WORDS_RE = new RegExp(
  '[\\p{L}\\p{N}\\ue000]+' +
    '|(?<![\\p{L}\\p{N}\\-+)\\]])[-+±](?=\\p{Sc}? ?[.,]?\\d)' +
    '|(?<=\\d ?)[-+±:/×÷=](?= ?[-+]?\\p{Sc}?\\d)' +
    '|(?<=\\d)[.,](?=\\d)' +
    '|(?<=\\d ?)(?:[‰°]|%(?![\\da-f]{2}))' +
    '|\\p{Sc}(?= ?[-+]?[.,]?\\d)|(?<=\\d ?)\\p{Sc}' +
    '|(?:[<≤≥≈≠]|(?<!~)~|(?<=[^\\s>] ?)>)(?= ?[-+]?\\p{Sc}?\\d)' +
    '|[\\u2600-\\u27bf\\u{1f000}-\\u{1faff}]',
  'gu',
);

/** As they sound: a page can show them in capitals its HTML does not have. Every dash is the same one. */
export const plainly = (text: string) => text.normalize('NFKC').toLowerCase().replace(UNDRAWN_RE, '').replace(/[\u2010-\u2015\u2212]/g, '-');

/** The words of `text`, and the signs that say something in it. */
const wordsIn = (text: string): string[] => (plainly(text).match(WORDS_RE) ?? []).filter(word => !word.includes(UNKNOWN));

interface Tag {
  readonly at: number;
  readonly end: number;
  readonly isEnd: boolean;
  /** Undefined for a comment and what else shows nothing. */
  readonly name?: string;
  readonly attributes: string;
}

/** The tags and comments of `html`. No place of it is read over and over, however many are open to its end. */
function* tagsIn(html: string): Generator<Tag> {
  /** Where `part` is next, from places that only go up. */
  const nextOf = (part: string) => {
    let at = -2;
    return (from: number) => (at === -1 || at >= from ? at : (at = html.indexOf(part, from)));
  };
  const [commentEnd, plainEnd] = [nextOf('-->'), nextOf('>')];
  const markRe = /['">]/g;
  const markFrom = (from: number) => {
    markRe.lastIndex = from;
    return markRe.exec(html)?.index ?? -1;
  };
  let mark = -2;
  /** Quotes from which on no tag ends. */
  const endless = new Set<number>();
  /** The `>` that ends the tag whose name ends at `from`: none in quotes. */
  const tagEnd = (from: number): number => {
    if (mark !== -1 && mark < from) mark = markFrom(from);
    const passed: number[] = [];
    for (let at = mark; at >= 0 && !endless.has(at); ) {
      if (html[at] === '>') return at;
      passed.push(at);
      const close = html.indexOf(html[at], at + 1);
      at = close < 0 ? -1 : markFrom(close + 1);
    }
    for (const at of passed) endless.add(at);
    return -1;
  };
  for (let at = html.indexOf('<'); at >= 0; ) {
    let end = -1;
    let tag: Pick<Tag, 'isEnd' | 'name' | 'attributes'> = { isEnd: false, attributes: '' };
    if (html[at + 1] === '!' || html[at + 1] === '?') {
      const close = html.startsWith('<!--', at) ? commentEnd(at + 4) : -1;
      end = close >= 0 ? close + 2 : plainEnd(at + 2);
    } else {
      NAME_RE.lastIndex = at;
      const named = NAME_RE.exec(html);
      if (named) {
        const from = at + named[0].length;
        end = tagEnd(from);
        if (end >= 0) tag = { isEnd: named[1] === '/', name: named[2].toLowerCase(), attributes: html.slice(from, end) };
      }
    }
    if (end >= 0) yield { at, end: end + 1, ...tag };
    at = html.indexOf('<', end >= 0 ? end + 1 : at + 1);
  }
}

/** `text` with a space for each stretch from an `open` to the next `close`. */
function without(text: string, open: RegExp, close: RegExp): string {
  let [out, from] = ['', 0];
  for (const { 0: opened, index } of text.matchAll(open)) {
    if (index < from) continue;
    close.lastIndex = index + opened.length;
    const closed = close.exec(text);
    if (!closed) break;
    out += `${text.slice(from, index)} `;
    from = closed.index + closed[0].length;
  }
  return out + text.slice(from);
}

/** `text` with `put` for each `<` and what follows up to a `>`. */
function untagged(text: string, put: string): string {
  let [out, from] = ['', 0];
  for (let at = text.indexOf('<'); at >= 0; at = text.indexOf('<', from)) {
    const close = text.indexOf('>', at);
    if (close < 0) break;
    out += text.slice(from, at) + put;
    from = close + 1;
  }
  return out + text.slice(from);
}

/** What a field of a form holds, by its attributes as they are written. */
function typedIn(attributes: string): string {
  const of = (name: string) => new RegExp(`\\s${name}\\s*=\\s*(?:"([^"]*)"|'([^']*)'|([^\\s"'>]+))`, 'i').exec(attributes)?.slice(1).find(value => value !== undefined);
  return TYPED_RE.test(of('type') ?? 'text') && !UNSEEN_RE.test(attributes) ? (of('value') ?? '') : '';
}

/** What a person sees of `html`, a line for each block. */
export function visibleText(html: string): string {
  const source = without(html, MARKER_RE, MARKER_END_RE).replace(LABEL_RE, (all, open: string, label: string, code: string) => {
    if (untagged(label, '').trim() === '' || !/^\s*</.test(label)) return all;
    return untagged(without(label, /<button\b/gi, /<\/button>/gi), ' ').split(/\s+/).filter(word => word && !COPY_RE.test(word)).length <= 1 ? open + code : all;
  });
  let [out, from, depth, unseen] = ['', 0, 0, ''];
  for (const { at, end, isEnd, name: tag, attributes } of tagsIn(source)) {
    if (depth === 0) out += source.slice(from, at);
    from = end;
    if (tag === undefined) continue;
    if (depth > 0) {
      if (tag === unseen && !LEAF.has(tag)) depth += isEnd ? -1 : 1;
      continue;
    }
    if (!isEnd && !LEAF.has(tag) && !attributes.endsWith('/') && (UNSEEN.has(tag) || UNSEEN_RE.test(attributes))) [depth, unseen] = [1, tag];
    else if (tag === 'input') out += ` ${typedIn(attributes)} `;
    else if (!INLINE.has(tag)) out += '\n';
  }
  if (depth === 0) out += source.slice(from);
  return decoded(out).replace(/\r\n?/g, '\n').replace(/(?<![ \t])[ \t]*\n\s*/g, '\n').trim();
}

/** `text` without the dollar signs around its formulas, which are no money. */
const unpriced = (text: string) => text.replace(/\$\$([\s\S]*?)\$\$/g, ' $1 ').replace(/(?<![\\$])\$(?=[^\s$])([^$\n]*[^\s\\$])\$(?![\d$])/g, ' $1 ');

/** What Markdown shows of `text`: without the marks that say how, and the title of a link, which no document holds. */
export const writtenText = (text: string): string =>
  decoded(
    unpriced(text)
      .replace(/^[ \t>]*(?:`{3,}|~{3,})(.*)$/gm, (_, info: string) => {
        const named = /(?:^|\s)(?:filename|title)\s*=\s*("[^"]*"|'[^']*'|\S+)/i.exec(info);
        return named?.[1] ?? /^\s*[\w.+#-]+:([^\s:]\S*)/.exec(info)?.[1] ?? /^\s*\S+[ \t]+("[^"]+"|'[^']+'|[^=\s]+)\s*$/.exec(info)?.[1] ?? '';
      })
      .replace(/^[ \t>]*(?:[-*+]|\d{1,9}[.)])[ \t]+(?:\[[ xX]\][ \t])?/gm, ' ')
      .replace(/^[ \t>]*\[!\w+\]/gm, ' ')
      .replace(/(?<=!\[[^\]\n]*)(\]\([^\s()]*)[ \t]+("[^"\n]*"|'[^'\n]*')\)/g, '$1) $2')
      .replace(/(\]\([^\s()]*|^[ \t>]*\[[^\]\n]+\]:[ \t]*\S+)[ \t]+(?:"[^"\n]*"|'[^'\n]*')/gm, '$1')
      .replace(/\\([!-/:-@[-\x60{-~])/g, '$1')
      .replace(/<br\s*\/?>/gi, ' '),
  );

/** Where a link or a picture leads, as its address is written in Markdown. */
const addressed = (address: string) => `](${address.replace(/[()\s]/g, '-')})`;
const ADDRESS_RE = /\]\([^)\]\s]*\)|^[ \t>]*\[[^\]\n]+\]:[ \t]*\S+|(?:[a-z][a-z\d+.-]{0,30}:\/\/|www\.|mailto:)\S+|(?<![\w.+-])[\w.+-]+@[\w-]+\.[\w.-]+/gim;

/** The lines of a WebVTT track, without its times. */
export const cueLines = (vtt: string): string[] =>
  vtt.replace(/\r\n?/g, '\n').split(/\n{2,}/).flatMap(part => {
    const lines = part.split('\n');
    const at = lines.findIndex(line => line.includes('-->'));
    return at < 0 ? [] : lines.slice(at + 1).map(line => untagged(line.replace(/<v(?:\.[^\s>]*)?\s+([^<>]*)>/g, '$1: '), '').trim()).filter(Boolean);
  });

/** Of list items, table rows and cells, which have no type of their own. */
const PART_FIELDS = [...LIST_ITEM_FIELDS, ...TABLE_ROW_FIELDS, ...COLUMN_FIELDS].filter((spec, at, all) => all.findIndex(({ name }) => name === spec.name) === at);

function saidBy(of: Record<string, unknown>, fields: readonly FieldSpec[]): string {
  return fields.flatMap(({ name, type, holds }) => {
    const value = of[name];
    const parts = PARTS[type];
    if (typeof value === 'string') return holds === 'words' ? [name === 'vtt' ? cueLines(value).join('\n') : value] : holds === 'address' ? [addressed(value)] : [];
    if (parts) return Array.isArray(value) ? value.map(part => (isRecord(part) ? saidBy(part, parts) : '')) : [];
    return type === 'inlines' || type === 'blocks' ? [saidIn(value)] : [];
  }).join('\n');
}

/** All that `made` says: blocks, what is in them, runs or text. */
export function saidIn(made: unknown): string {
  if (typeof made === 'string') return made;
  if (Array.isArray(made)) {
    const isRuns = made.some(part => part !== null && typeof part === 'object' && typeof part.text === 'string');
    const parts = made.map(saidIn).join(isRuns ? '' : '\n');
    // Beside the words, which stand without a gap.
    return isRuns ? `${parts}\n${made.flatMap(part => (part.link ? [addressed(part.link)] : [])).join('\n')}` : parts;
  }
  if (made === null || typeof made !== 'object') return '';
  const own = made as Record<string, unknown>;
  if (typeof own.text === 'string') return own.text;
  if (own.break === true) return '\n';
  const kind = inlineKind(own);
  return saidBy(own, kind ? INLINE_FIELDS[kind] : (blockFields(own.type) ?? PART_FIELDS));
}

const counted = (words: readonly string[]) => {
  const counts = new Map<string, number>();
  for (const word of words) counts.set(word, (counts.get(word) ?? 0) + 1);
  return counts;
};

/** The most words that are looked at as one. */
const MOST_JOINED = 6;

/** `words` from `at` on as one word, two of them at least; numbers and signs keep apart. */
function* joinedFrom(words: readonly string[], at: number): Generator<readonly [word: string, end: number]> {
  let joined = words[at];
  for (let end = at + 1; end < Math.min(words.length, at + MOST_JOINED); end++) {
    if (!WORD_RE.test(words[end]) || !WORD_RE.test(words[end - 1]) || (/\d$/.test(joined) && /^\d/.test(words[end]))) return;
    joined += words[end];
    yield [joined, end];
  }
}

/**
 * The words and signs of `seen` that `made` does not say as often, in their order. One that stands closer to its
 * neighbors than it did is there, and one that stands in two parts; a longer word that only holds it is another.
 */
export function wordsMissing(seen: string, made: unknown): string[] {
  const said = saidIn(made);
  const spoken = (text: string) => text.replace(ADDRESS_RE, ' ');
  // A word of an address is no word of the text.
  return [...new Set([...notIn(seen, said), ...notIn(spoken(seen), spoken(said))])];
}

function notIn(seen: string, said: string): string[] {
  const [wants, says] = [wordsIn(seen), wordsIn(said)];
  const [short, spare] = [counted(wants), counted(says)];
  for (const [word, count] of short) {
    const has = spare.get(word) ?? 0;
    spare.set(word, Math.max(0, has - count));
    if (has >= count) short.delete(word);
    else short.set(word, count - has);
  }
  if (short.size === 0) return [];
  const isSpare = (word: string) => (spare.get(word) ?? 0) > 0;
  const found = (words: readonly string[]) => {
    for (const word of words) short.set(word, (short.get(word) ?? 0) - 1);
  };
  for (let at = 0; at < wants.length; at++) {
    for (const [joined, end] of joinedFrom(wants, at)) {
      const words = wants.slice(at, end + 1);
      if (!isSpare(joined) || !words.some(word => (short.get(word) ?? 0) > 0)) continue;
      spare.set(joined, spare.get(joined)! - 1);
      found(words);
      at = end;
      break;
    }
  }
  for (let at = 0; at < says.length; at++) {
    if (!isSpare(says[at])) continue;
    for (const [joined, end] of joinedFrom(says, at)) {
      if (!isSpare(says[end])) break;
      if ((short.get(joined) ?? 0) > 0) found([joined]);
    }
  }
  return [...short].flatMap(([word, count]) => (count > 0 ? [word] : []));
}
