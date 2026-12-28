/** Writes changed text over the source it was read from: only what changed is written, the rest keeps its bytes. */
import { inlineKind } from './helpers.ts';
import { equalInOrder } from './inOrder.ts';
import { fitInlines, inlineUnits, writeInlines, type InlineContext, type InlineSpan, type InlineUnit, type InlineWriteOptions, type LinkReference } from './inlineMarkdown.ts';
import type { Inline, InlineRun } from './types.ts';
import { normalizeInlines } from './validate.ts';

/** Source as the inline reader takes it, and where each unit of it stands in the raw text. */
export interface CookedText {
  readonly text: string;
  readonly at: readonly number[];
}

export interface InlineEditOptions {
  readonly context: 'block' | 'heading' | 'cell';
  readonly refs: ReadonlyMap<string, LinkReference>;
  /** Source read as text, such as raw HTML, that is written as it stands. */
  readonly literals?: readonly string[];
  /** How the source ended a link, as the writer of text takes it. */
  readonly linkEnd?: InlineWriteOptions['linkEnd'];
  /** Tells which of two places that read alike changed. */
  readonly letters?: KeptLetters;
  /** Null for a text the reader gives no part of, such as one with a line too many. */
  readonly cook: (raw: string) => CookedText | null;
  /** What a reader gets from the raw text where it stands; null when that is another kind of block. */
  readonly read: (raw: string) => readonly Inline[] | null;
}

/** By letter of a text as it is, where it stood in the text as it was; undefined for one written since. A break is `\n` in both, a formula `$`. */
export interface KeptLetters {
  readonly was: string;
  readonly now: string;
  readonly from: readonly (number | undefined)[];
}

/** `runs` as {@link KeptLetters} has them. */
export const lettersIn = (runs: readonly Inline[]): string => runs.map(item => ('text' in item ? item.text : 'break' in item ? '\n' : '$')).join('');

/** A character or a formula, with its marks. */
interface Glyph {
  readonly ch: string;
  /** Two of the same look and content are one and the same. */
  readonly key: string;
  readonly item: Inline;
  /** How the source closes the link it is in. */
  readonly end?: string;
}

interface Change {
  /** Units of the source, and the glyphs in their place. */
  readonly from: number;
  readonly to: number;
  readonly glyphs: readonly Glyph[];
  /** Where they start in the text wanted. */
  readonly at: number;
}

/** Raw text to write in place of what stands from `start` to `end`. */
interface Patch {
  readonly start: number;
  readonly end: number;
  readonly text: string;
}

/** With more, the stretch from the first to the last is written anew; and the most times a text is read to see what holds. */
const MOST_CHANGES = 1_000;
const MOST_READS = 60;

function glyphsOf(runs: readonly Inline[]): Glyph[] {
  return runs.flatMap((item): Glyph[] => {
    const kind = inlineKind(item);
    if (kind !== 'text') return [{ ch: kind === 'break' ? '\n' : '$', key: JSON.stringify(item), item }];
    const { text, ...marks } = item as InlineRun;
    const look = JSON.stringify(Object.entries(marks).sort(([a], [b]) => (a < b ? -1 : 1)));
    return [...text].map(ch => ({ ch, key: ch + look, item: { text: ch, ...marks } as Inline }));
  });
}

const inlinesOf = (glyphs: readonly Glyph[]): Inline[] => {
  const out: Inline[] = [];
  let look: string | undefined;
  for (const { ch, key, item } of glyphs) {
    const own = 'text' in item ? key.slice(ch.length) : undefined;
    const last = out[out.length - 1];
    if (own !== undefined && own === look) out[out.length - 1] = { ...last, text: (last as InlineRun).text + ch } as Inline;
    else out.push(item);
    look = own;
  }
  return out;
};

const range = (count: number) => Array.from({ length: count }, (_, i) => i);
const isSpace = (ch: string | undefined) => ch !== undefined && /\s/.test(ch);
const isWide = (ch: string) => /[\p{Script=Han}\p{Script=Hiragana}\p{Script=Katakana}]/u.test(ch);
const isWord = (ch: string) => /[\p{L}\p{N}\p{M}_]/u.test(ch) && !isWide(ch);

/** The words, and what is between them one by one. */
function wordsOf(glyphs: readonly Glyph[]): { readonly keys: string[]; readonly starts: number[] } {
  const [keys, starts]: [string[], number[]] = [[], []];
  glyphs.forEach(({ ch, key }, i) => {
    const before = glyphs[i - 1];
    if (before && isWord(ch) && isWord(before.ch) && key.slice(ch.length) === before.key.slice(before.ch.length)) keys[keys.length - 1] += key;
    else {
      keys.push(key);
      starts.push(i);
    }
  });
  starts.push(glyphs.length);
  return { keys, starts };
}

/** What follows the text of a link or picture; one found by that text gets it as a name, so that the text can change. */
export const endAfter = (text: string, end: string) => (end === ']' || end === '][]' ? `][${text}]` : end);

/** By glyph of `next`, the one of `was` it is; null when `letters` are not of these texts. */
function originsOf(was: readonly Glyph[], next: readonly Glyph[], letters: KeptLetters): (number | undefined)[] | null {
  const textOf = (glyphs: readonly Glyph[]) => glyphs.map(({ ch }) => ch).join('');
  // Spaces at the ends are not written.
  const [lead, start] = [letters.was.indexOf(textOf(was)), letters.now.indexOf(textOf(next))];
  if (lead < 0 || start < 0 || letters.was.trim() !== textOf(was).trim() || letters.now.trim() !== textOf(next).trim()) return null;
  const glyphAt = new Map<number, number>();
  let at = lead;
  was.forEach(({ ch }, i) => {
    glyphAt.set(at, i);
    at += ch.length;
  });
  at = start;
  return next.map(({ ch }) => {
    const from = letters.from[at];
    at += ch.length;
    return from === undefined ? undefined : glyphAt.get(from);
  });
}

/** Where `next` differs from `was`: by `origins` where they are known, else word by word, and in a word only its changed letters. */
function changesOf(was: readonly Glyph[], next: readonly Glyph[], origins: readonly (number | undefined)[] | null): Change[] {
  const [a, b] = origins ? [was, next].map(glyphs => ({ keys: glyphs.map(({ key }) => key), starts: range(glyphs.length + 1) })) : [wordsOf(was), wordsOf(next)];
  const pairs: (readonly [number, number])[] = [];
  if (origins) {
    let last = -1;
    origins.forEach((from, i) => {
      if (from === undefined || from <= last || was[from]?.key !== next[i].key) return;
      pairs.push([from, i]);
      last = from;
    });
  } else pairs.push(...equalInOrder(a.keys, b.keys));
  const changes: Change[] = [];
  let [i, j] = [0, 0];
  for (const [ai, bi] of [...pairs, [a.keys.length, b.keys.length] as const]) {
    let [from, to, first, last] = [a.starts[i], a.starts[ai], b.starts[j], b.starts[bi]];
    [i, j] = [ai + 1, bi + 1];
    while (from < to && first < last && was[from].key === next[first].key) (from++, first++);
    while (from < to && first < last && was[to - 1].key === next[last - 1].key) (to--, last--);
    if (from < to || first < last) changes.push({ from, to, glyphs: next.slice(first, last), at: first });
  }
  if (changes.length <= MOST_CHANGES) return changes;
  const { from } = changes[0];
  const { to } = changes[changes.length - 1];
  return [{ from, to, glyphs: next.slice(from, next.length - (was.length - to)), at: from }];
}

const FIELD: Partial<Record<InlineSpan['mark'], keyof InlineRun>> = { bold: 'bold', italic: 'italic', strike: 'strike', code: 'code', link: 'link' };
const valueOf = ({ item }: Glyph, mark: InlineSpan['mark']): unknown => (item as unknown as Record<string, unknown>)[FIELD[mark] ?? ''];

/** A neighbor that reads as the one in the source does, for the writer to know what it writes beside. */
const standIn = (ch: string | undefined, isBefore: boolean): string =>
  ch === undefined || ch === '\n' ? '' : isSpace(ch) ? (isBefore ? 'a ' : ' a') : isWide(ch) ? '中' : isWord(ch) ? 'a' : isBefore ? '(' : ')';

/** What writes `change` into `raw`, spread to what has to be written with it; null when it cannot be written there. */
function write(raw: string, { text: source, at }: CookedText, units: readonly InlineUnit[], was: readonly Glyph[], spans: readonly InlineSpan[], change: Change, options: InlineEditOptions): Patch[] | null {
  let { from, to } = change;
  let glyphs = change.glyphs;
  let start: number;
  let end: number;
  const isHeld = (span: InlineSpan) => span.inner.start <= start && end <= span.inner.end && !(start === end && span.isWhole && (start === span.start || end === span.end));
  // Bold in a heading says nothing.
  const says = (span: InlineSpan) => !(options.context === 'heading' && span.mark === 'bold');
  /** Whether what is written in `span` may stay in it. */
  const takes = (span: InlineSpan, units: readonly Glyph[]) => {
    const inside = was.find(({ item }, i) => 'text' in item && spanHas(span, i));
    // A break or a formula has no marks wherever it stands.
    return !span.isWhole && (!says(span) || (inside !== undefined && units.every(glyph => !('text' in glyph.item) || valueOf(glyph, span.mark) === valueOf(inside, span.mark))));
  };
  const spanHas = (span: InlineSpan, i: number) => units[i] !== undefined && span.inner.start <= units[i].start && units[i].end <= span.inner.end;
  if (from < to) [start, end] = [units[from].start, units[to - 1].end];
  else {
    // Of the places between two characters, the one with the most of the marks of what goes there.
    const [low, high] = [units[from - 1]?.end ?? 0, units[from]?.start ?? source.length];
    const places = [low, high, ...spans.flatMap(span => [span.start, span.inner.start, span.inner.end, span.end])].filter(place => place >= low && place <= high);
    let best = -1;
    [start, end] = [low, low];
    for (const place of new Set(places)) {
      const holders = spans.filter(span => span.inner.start <= place && place <= span.inner.end);
      const count = holders.every(span => takes(span, glyphs)) ? holders.length : -1;
      if (count > best) [best, start, end] = [count, place, place];
    }
  }
  const spread = (span: InlineSpan) => {
    [start, end] = [Math.min(start, span.start), Math.max(end, span.end)];
    let [first, last] = [from, to];
    while (first > 0 && units[first - 1].start >= start) first--;
    while (last < units.length && units[last].end <= end) last++;
    glyphs = [...was.slice(first, from), ...glyphs, ...was.slice(to, last)];
    [from, to] = [first, last];
  };
  for (let isSettled = false; !isSettled; ) {
    isSettled = true;
    for (const span of spans) {
      if (start <= span.start && span.end <= end) continue;
      const isApart = end <= span.start || span.end <= start;
      const isEmptied = () => glyphs.length === 0 && from < to && !spanHas(span, from - 1) && !spanHas(span, to);
      const isJoined = isApart && says(span) && [[from - 1, 0], [to, glyphs.length - 1]].some(([unit, glyph]) =>
        glyphs[glyph] && spanHas(span, unit) && valueOf(glyphs[glyph], span.mark) !== undefined && valueOf(glyphs[glyph], span.mark) === valueOf(was[unit], span.mark));
      if (isApart ? !isJoined : isHeld(span) && !isEmptied() && takes(span, glyphs)) continue;
      spread(span);
      isSettled = false;
    }
  }

  const holders = spans.filter(span => isHeld(span) && !(start <= span.start && span.end <= end));
  const held = new Set(holders.filter(says).map(span => FIELD[span.mark]));
  const inlines = inlinesOf(glyphs).map(item => ('text' in item ? (Object.fromEntries(Object.entries(item).filter(([field]) => !held.has(field as keyof InlineRun))) as unknown as Inline) : item));
  let text = '';
  if (held.has('code')) {
    text = glyphs.map(({ ch }) => ch).join('');
    if (/[`\n]/.test(text)) return null;
  } else if (glyphs.length > 0) {
    const before = [...source.slice(Math.max(0, start - 2), start)].pop();
    const after = [...source.slice(end, end + 2)][0];
    const [left, right] = [standIn(before, true), standIn(after, false)];
    const context: InlineContext = held.has('link') ? 'label' : options.context;
    const beside = normalizeInlines([...(left ? [{ text: left }] : []), ...inlines, ...(right ? [{ text: right }] : [])] as Inline[]);
    const ends = new Map<number, string | undefined>();
    let place = left.length;
    for (const { ch, end } of glyphs) (ends.set(place, end), (place += ch.length));
    const written = writeInlines(beside, { dialect: 'markdown', context, refs: options.refs, literals: options.literals, linkEnd: (link, words, at) => ends.get(at) ?? options.linkEnd?.(link, words, at) }).text;
    if (!written.startsWith(left) || !written.endsWith(right)) return null;
    text = written.slice(left.length, written.length - right.length);
    if (context === 'label' && options.context === 'cell') text = text.replace(/\|/g, '\\|');
  }
  const patches: Patch[] = [{ start: at[start], end: at[end], text }];
  // A link that finds its address by its text: that text stays as its name.
  const link = holders.find(span => span.mark === 'link');
  if (link && ['', '[]'].includes(source.slice(link.inner.end + 1, link.end))) {
    patches.push({ start: at[link.inner.end], end: at[link.end], text: `][${raw.slice(at[link.inner.start], at[link.inner.end])}]` });
  }
  return patches;
}

/** `raw` with all of `patches`; null where one stands in another. */
function patched(raw: string, patches: readonly Patch[]): string | null {
  let out = '';
  let from = 0;
  let last: Patch | undefined;
  for (const patch of [...patches].sort((a, b) => a.start - b.start || a.end - b.end)) {
    if (last && patch.start === last.start && patch.end === last.end && patch.text === last.text) continue;
    if (patch.start < from) return null;
    out += raw.slice(from, patch.start) + patch.text;
    from = patch.end;
    last = patch;
  }
  return out + raw.slice(from);
}

/** `raw` changed to read as `next`, the bytes of all that did not change as they were; null when that cannot be told. */
export function editInlines(raw: string, next: readonly Inline[], options: InlineEditOptions): string | null {
  const isInHeading = options.context === 'heading';
  const wanted = normalizeInlines(fitInlines(normalizeInlines(next as Inline[]), { dialect: 'markdown', context: options.context }), { inHeading: isInHeading });
  const target = glyphsOf(wanted);
  let origins: (number | undefined)[] | null | undefined;
  for (let reads = 0; reads < MOST_READS; ) {
    const cooked = options.cook(raw);
    const runs = options.read(raw);
    if (!cooked || !runs) return null;
    const { units, spans } = inlineUnits(cooked.text, { dialect: 'markdown', strict: true, inHeading: isInHeading, refs: options.refs });
    const read = glyphsOf(runs);
    const was = read.map((glyph, i): Glyph => {
      const span = spans.find(({ mark, inner, isWhole }) => mark === 'link' && !isWhole && units[i] && inner.start <= units[i].start && units[i].end <= inner.end);
      return span ? { ...glyph, end: endAfter(cooked.text.slice(span.inner.start, span.inner.end), cooked.text.slice(span.inner.end, span.end)) } : glyph;
    });
    if (was.length !== units.length || was.some(({ ch }, i) => ch !== units[i].ch && !(units[i].isBreak && ch === ' '))) return null;
    origins ??= options.letters ? originsOf(was, target, options.letters) : null;
    const wanting = !origins ? target : target.map((glyph, i): Glyph => {
      const from = was[origins![i] ?? -1];
      return from?.end !== undefined && valueOf(from, 'link') === valueOf(glyph, 'link') ? { ...glyph, end: from.end } : glyph;
    });
    const changes = changesOf(was, wanting, origins);
    if (changes.length === 0) return raw;
    const attempt = (some: readonly Change[]): string | null => {
      reads += 1;
      const patches = some.map(change => write(raw, cooked, units, was, spans, change, options));
      const out = patches.includes(null) ? null : patched(raw, patches.flatMap(each => each!));
      const got = out === null ? null : options.read(out);
      const goal = inlinesOf([...was.slice(0, some[0].from), ...target.slice(some[0].at)]);
      return got !== null && JSON.stringify(got) === JSON.stringify(normalizeInlines(fitInlines(normalizeInlines(goal), { dialect: 'markdown', context: options.context }))) ? out : null;
    };
    // The last ones first, so that those before stand where they were; as many at once as read back.
    let written: string | null = null;
    let first = changes[changes.length - 1];
    for (let count = changes.length; count > 1 && written === null; count >>= 1) {
      written = attempt(changes.slice(-count));
      if (written !== null) first = changes[changes.length - count];
    }
    const change = changes[changes.length - 1];
    const spreadTo = (isEnd: (i: number) => boolean, more = 0): Change => {
      let { from, to } = change;
      while (from > 0 && !isEnd(from - 1)) from--;
      while (to < units.length && !isEnd(to)) to++;
      [from, to] = [Math.max(0, from - more), Math.min(units.length, to + more)];
      return { from, to, glyphs: [...was.slice(from, change.from), ...change.glyphs, ...was.slice(change.to, to)], at: change.at - (change.from - from) };
    };
    const isLineEnd = (i: number) => cooked.text.slice(units[i].start, units[i].end).includes('\n');
    const isGap = (i: number) => isSpace(units[i].ch);
    // Its own letters; the words they are in; those with the spaces beside them, as two at the end of a line are none; the lines.
    for (const spreads of [() => change, () => spreadTo(isGap), () => spreadTo(isGap, 1), () => spreadTo(isLineEnd)]) written ??= attempt([spreads()]);
    if (written === null) return null;
    // From there on the text is the one wanted.
    origins = origins && origins.map((from, i) => (i < first.at ? from : first.from + i - first.at));
    raw = written;
  }
  return null;
}
