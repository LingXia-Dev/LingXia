/**
 * Compares a Markdown file about to be written with the one it was made from, line by line. It knows nothing of
 * how files are read or written here, so that a mistake there shows.
 */
import { decodeEntities } from './inlineMarkdown.ts';
import type { JinshuBlock } from './types.ts';

interface FileState {
  readonly text: string;
  readonly blocks: readonly JinshuBlock[];
  readonly frontMatter?: string;
  /** The lines that made blocks, in order, with how many each made. */
  readonly parts?: readonly { readonly first: number; readonly last: number; readonly count: number }[];
}

export interface FileLosses {
  /** Lines no edit explains, some of whose words are nowhere in the new file; each with the line of it they belong after, -1 for the start. */
  readonly lost: readonly { readonly line: string; readonly after: number }[];
  /** Lines written otherwise that no edit explains, or beside what an edit changed in them; their words are all there. */
  readonly rewritten: readonly string[];
}

/** Words, and signs of writing without spaces each on their own. */
const wordsIn = (text: string): string[] => text.replace(/\[!\w+\]/g, ' ').match(/[\p{Script=Han}\p{Script=Hiragana}\p{Script=Katakana}\p{Script=Thai}]|[\p{L}\p{N}]+?(?=[\p{Script=Han}\p{Script=Hiragana}\p{Script=Katakana}\p{Script=Thai}]|[^\p{L}\p{N}]|$)/gu) ?? [];

const LEAD = /^(?:[ \t]|>|[-*+](?:[ \t]|$)|\d+[.)](?:[ \t]|$))*/;
/** Quotes, a mark and its box, with nothing after them. */
const isBare = (line: string) => /^(?:\[[ xX]\])?$/.test(bodyOf(line)) && (LEAD.exec(line)?.[0].trim() ?? '') !== '';
/** A line without the marks of what it stands in. */
export const bodyOf = (line: string) => line.replace(LEAD, '').trimEnd();
/** Letters spelled as entities, read; a word with a name nobody here knows says nothing. */
const spelledOut = (line: string) => (line.includes('&') ? decodeEntities(line).replace(/[\p{L}\p{N}]*&\w+;[\p{L}\p{N}]*/gu, ' ') : line);
const lettersIn = (text: string) => wordsIn(text).join('');
/** The words of a line of a file; the cross in a task's box is none. */
const lineWords = (line: string) => wordsIn(spelledOut(line.replace(/^((?:[ \t]|>|[-*+][ \t]|\d+[.)][ \t])*)\[[ xX]\](?=[ \t]|$)/, '$1')));
const isDefinition = (line: string) => /^\[(?!\^)(?:[^\]\\]|\\.)+\]:[ \t]*(?:<[^<>]*>|[^\s<]\S*)?[ \t]*(?:"(?:[^"\\]|\\.)*"|'(?:[^'\\]|\\.)*'|\((?:[^()\\]|\\.)*\))?$/.test(bodyOf(line));

/** What each block, item and row says itself and where it stands, but for its number among others. */
function leavesOf(blocks: readonly JinshuBlock[]): string[] {
  const out: string[] = [];
  const visit = (node: Record<string, unknown>, path: string): void => {
    const { id: _id, blocks: inner, items, rows, columns, ...own } = node;
    out.push(`${path}\n${JSON.stringify(own, (key, value: unknown) => (key === 'id' ? undefined : value))}`);
    const below = `${path}/${String(node.type ?? '')}${String(node.style ?? '')}`;
    const start = node.style === 'ordered' ? Number(node.start ?? 1) : NaN;
    for (const [i, child] of ([inner, items, rows, columns].flat().filter(Boolean) as Record<string, unknown>[]).entries()) {
      visit(child, Number.isNaN(start) ? below : `${below}${start + i}`);
    }
  };
  for (const block of blocks) visit(block as unknown as Record<string, unknown>, '');
  return out;
}

/** All text of `blocks` in a row. */
function textIn(blocks: unknown): string {
  const out: string[] = [];
  JSON.stringify(blocks, (key, value: unknown) => {
    if ((key === 'text' || key === 'code' || key === 'latex' || key === 'alt') && typeof value === 'string') out.push(value);
    else if (key === 'break') out.push('\n');
    return value;
  });
  return out.join('').replace(/\s+/g, ' ');
}

/** The lines of `a` that are not in `b` where they were, by place, each with the line of `b` it belongs after. */
function missingLines(a: readonly string[], b: readonly string[]): { readonly at: number; readonly after: number }[] {
  const out: { at: number; after: number }[] = [];
  const between = (aFrom: number, aTo: number, bFrom: number, bTo: number): void => {
    while (aFrom < aTo && bFrom < bTo && a[aFrom] === b[bFrom]) (aFrom++, bFrom++);
    while (aFrom < aTo && bFrom < bTo && a[aTo - 1] === b[bTo - 1]) (aTo--, bTo--);
    if (aFrom === aTo) return;
    // Divided at a line both have once.
    const count = (list: readonly string[], from: number, to: number) => {
      const places = new Map<string, number>();
      for (let i = from; i < to; i++) places.set(list[i], places.has(list[i]) ? -1 : i);
      return places;
    };
    const inB = count(b, bFrom, bTo);
    const shared = [...count(a, aFrom, aTo)].filter(([line, i]) => i >= 0 && line.trim() !== '' && (inB.get(line) ?? -1) >= 0);
    if (shared.length > 0) {
      const [line, i] = shared[shared.length >> 1];
      const j = inB.get(line)!;
      between(aFrom, i, bFrom, j);
      between(i + 1, aTo, j + 1, bTo);
      return;
    }
    let j = bFrom;
    for (let i = aFrom; i < aTo; i++) {
      const found = b.indexOf(a[i], j);
      if (found >= 0 && found < bTo) j = found + 1;
      else out.push({ at: i, after: j - 1 });
    }
  };
  between(0, a.length, 0, b.length);
  return out;
}

/** Made when first asked for. */
function once<T>(make: () => T): () => T {
  let made: { readonly own: T } | undefined;
  return () => (made ??= { own: make() }).own;
}

/** What some blocks said, by whether it still stands so in the document. */
interface Part {
  /** It is known which blocks the line stands in. */
  readonly isOwn: boolean;
  readonly edited: ReadonlySet<string>;
  readonly same: ReadonlySet<string>;
  readonly letters: () => { readonly inEdited: readonly string[]; readonly inSame: readonly string[] };
}

function partFrom(leaves: readonly { readonly leaf: string; readonly isEdited: boolean }[], isOwn: boolean): Part {
  const [edited, same] = [true, false].map(which => leaves.filter(({ isEdited }) => isEdited === which).map(({ leaf }) => leaf.slice(leaf.indexOf('\n') + 1)));
  // What it is and says: no names of fields or escapes of JSON.
  const words = (list: readonly string[]) => new Set(list.flatMap(own => wordsIn(own.replace(/"(?:[^"\\]|\\.)*":/g, ' ').replace(/\\(?:[nrtbf"\\]|u[\da-f]{4})/g, ' '))));
  let letters: ReturnType<Part['letters']> | undefined;
  return {
    isOwn,
    edited: words(edited),
    same: words(same),
    letters: () => (letters ??= { inEdited: edited.map(own => lettersIn(textIn(JSON.parse(own)))), inSame: same.map(own => lettersIn(textIn(JSON.parse(own)))) }),
  };
}

/** A text that was edited: its letters, and the first and the last of them the edit has to do with. */
interface Edited {
  readonly letters: string;
  readonly from: number;
  readonly to: number;
}

/** The texts, by what they are the text of, that `now` has in another way than `was`. */
function editedTexts(was: readonly JinshuBlock[], now: readonly JinshuBlock[]): Edited[] {
  const textsOf = (blocks: readonly JinshuBlock[]) => {
    const out = new Map<unknown, readonly string[]>();
    JSON.stringify(blocks, (_, value: { id?: unknown; runs?: unknown } | null) => {
      if (value?.id !== undefined && Array.isArray(value.runs)) {
        out.set(value.id, value.runs.flatMap(({ text, ...own }: Record<string, unknown>) => (typeof text === 'string' ? [...text].map(letter => `${letter}${JSON.stringify(own)}`) : [` ${JSON.stringify(own)}`])));
      }
      return value;
    });
    return out;
  };
  const [before, after] = [textsOf(was), textsOf(now)];
  return [...before].flatMap(([id, a]): Edited[] => {
    const b = after.get(id);
    if (!b) return [];
    const most = Math.min(a.length, b.length);
    let [head, tail] = [0, 0];
    while (head < most && a[head] === b[head]) head++;
    while (tail < most - head && a[a.length - 1 - tail] === b[b.length - 1 - tail]) tail++;
    if (head === a.length && head === b.length) return [];
    const lettersOf = (part: readonly string[]) => lettersIn(part.map(letter => String.fromCodePoint(letter.codePointAt(0)!)).join(''));
    const letters = lettersOf(a);
    return [{ letters, from: lettersOf(a.slice(0, head)).length, to: letters.length - lettersOf(a.slice(a.length - tail)).length }];
  });
}

/** `line` up to its letter `count`, or from its last `count` letters on. */
function besideIn(line: string, count: number, isAfter: boolean): string {
  const letters = [...line.matchAll(/[\p{L}\p{N}]/gu)];
  let left = count;
  for (const letter of isAfter ? letters.reverse() : letters) {
    left -= letter[0].length;
    if (left <= 0) return isAfter ? line.slice(letter.index) : line.slice(0, letter.index + letter[0].length);
  }
  return line;
}

export function fileLosses(was: FileState, now: FileState): FileLosses {
  const [a, b] = [was.text, now.text].map(text => text.split(/\r?\n/));
  const missing = missingLines(a, b).filter(({ at }) => a[at].trim() !== '');
  if (missing.length === 0) return { lost: [], rewritten: [] };

  const nowById = new Map(now.blocks.map(block => [block.id, block]));
  const untouched = new Set(was.blocks.filter(block => nowById.get(block.id) === block));
  const left = new Map<string, number>();
  for (const leaf of leavesOf(now.blocks.filter(block => !untouched.has(block)))) left.set(leaf, (left.get(leaf) ?? 0) + 1);
  // Of two that say the same, the one that still says it has it.
  const leaves: (readonly { readonly leaf: string; readonly isEdited: boolean }[])[] = was.blocks.map(block => {
    if (untouched.has(block)) return [];
    const own = nowById.has(block.id) ? leavesOf([nowById.get(block.id)!]) : [];
    return leavesOf([block]).map(leaf => {
      const isKept = own.includes(leaf) && (left.get(leaf) ?? 0) > 0;
      if (isKept) left.set(leaf, left.get(leaf)! - 1);
      return { leaf, isEdited: !isKept };
    });
  });
  leaves.forEach((part, n) => {
    leaves[n] = part.map(own => {
      const count = own.isEdited ? (left.get(own.leaf) ?? 0) : 0;
      if (count === 0) return own;
      left.set(own.leaf, count - 1);
      return { ...own, isEdited: false };
    });
  });
  const leavesAt = (n: number) => (untouched.has(was.blocks[n]) ? leavesOf([was.blocks[n]]).map(leaf => ({ leaf, isEdited: false })) : leaves[n]);
  const partOf = new Map<number, Part>();
  /** What the blocks said that a line stands in, or all of them where that is not known. */
  const partAt = (at: number): Part => {
    let from = 0;
    const n = (was.parts ?? []).findIndex(({ first, last, count }) => (at >= first && at <= last) || ((from += count), false));
    if (!partOf.has(n)) partOf.set(n, partFrom((n < 0 ? was.blocks.map((_, i) => i) : Array.from({ length: was.parts![n].count }, (_, i) => from + i)).flatMap(leavesAt), n >= 0));
    return partOf.get(n)!;
  };
  const lines = new Map<string, number>();
  for (const line of b) lines.set(line, (lines.get(line) ?? 0) + 1);
  for (const line of a) lines.set(line, (lines.get(line) ?? 0) - 1);
  const definitions = once(() => new Set(b.filter(isDefinition).map(bodyOf)));
  const words = once(() => new Set(b.flatMap(lineWords)));
  // Its lines are one text of their own, told apart by nothing but whether they are still wanted.
  const front = /^\ufeff?---[ \t]*\r?\n[\s\S]*?^(?:---|\.\.\.)[ \t]*$/m.exec(was.frontMatter === undefined ? '' : was.text)?.[0].split('\n').length ?? 0;
  const wantedFront = new Set((now.frontMatter ?? '').split(/\r?\n/));
  /** What the document says as text, for a line that only looks like a definition. */
  let said: string | undefined;
  const isSaid = (line: string) => (said ??= textIn(was.blocks)).includes(spelledOut(bodyOf(line)).replace(/\\([!-/:-@[-`{-~]|$)/g, '$1').replace(/\s+/g, ' '));

  const inCode = once(() => {
    const out = new Set<number>();
    let fence: string | undefined;
    a.forEach((line, i) => {
      if (fence === undefined && !line.includes('```') && !line.includes('~~~')) return;
      const mark = /^(`{3,}|~{3,})/.exec(bodyOf(line))?.[1];
      if (fence !== undefined || mark) out.add(i);
      if (fence === undefined) fence = mark;
      else if (mark?.startsWith(fence)) fence = undefined;
    });
    return out;
  });

  const has = once(() => new Set(b));
  const fresh = [...lines].flatMap(([line, more]) => (more > 0 ? [line] : [])).map(line => new Set(lineWords(line)));
  const editedIn = once(() => editedTexts(was.blocks.filter(block => !untouched.has(block)), now.blocks.filter(block => !untouched.has(block))));
  const freshLines = once(() => [...lines].flatMap(([line, more]) => (more > 0 ? [line] : [])));
  /** Whether the new file has `line` as it was on both sides of what was edited in it. */
  const standsBeside = (line: string): boolean => {
    const body = bodyOf(line);
    const letters = lettersIn(body);
    const own = letters === '' ? undefined : editedIn().find(({ letters: all }) => all.includes(letters));
    if (!own) return true;
    const at = own.letters.indexOf(letters);
    return [besideIn(body, own.from - at, false), besideIn(body, at + letters.length - own.to, true)].every((beside, i) => (i === 0 ? own.from <= at : own.to >= at + letters.length) || freshLines().some(fresh => fresh.includes(beside)));
  };
  const isExplained = (line: string, part: Part): boolean => {
    // Images on one line are blocks of their own.
    const images = line.split(/[ \t]+(?=!\[)/);
    if (images.length > 1) return images.every(image => has().has(image) || isExplained(image, part));
    const { edited, same } = part;
    // Nothing of what this part says stands as it was.
    if (part.isOwn && edited.size > 0 && same.size === 0) return true;
    const own = lineWords(line);
    // Words of both what was edited and what was not tell nothing, unless the line has no others.
    const ofEdited = own.filter(word => edited.has(word) && !same.has(word)).length;
    const ofSame = own.filter(word => same.has(word) && !edited.has(word)).length;
    if (own.length === 0 || (ofEdited > 0 ? ofEdited >= ofSame : ofSame === 0 && own.some(word => edited.has(word)))) return true;
    // Or all it has besides stands on one new line.
    const rest = own.filter(word => !edited.has(word));
    if (rest.length < own.length && rest.length > 0 && fresh.some(line => rest.every(word => line.has(word)))) return true;
    // Or a word of the document is written in parts there, each with marks of its own.
    const all = own.join('');
    const { inEdited, inSame } = part.letters();
    return inEdited.some(text => text.includes(all)) && !inSame.some(text => text.includes(all));
  };

  const lost: { line: string; after: number }[] = [];
  const rewritten: string[] = [];
  for (const { at, after } of missing) {
    const line = a[at];
    // It stands elsewhere: moved. Or it is a mark with nothing after it, or opens a formula, which has other marks too.
    if ((lines.get(line) ?? 0) >= 0 || (isBare(line) && !inCode().has(at)) || /^(?:`{3,}|~{3,})[ \t]*math$/.test(bodyOf(line))) continue;
    if (at < front) {
      if (wantedFront.has(line.replace(/\r$/, ''))) lost.push({ line, after });
      continue;
    }
    if (isDefinition(line) && !inCode().has(at) && !isSaid(line)) {
      if (!definitions().has(bodyOf(line))) lost.push({ line, after });
      continue;
    }
    if (isExplained(line, partAt(at))) {
      if (!standsBeside(line)) rewritten.push(line);
      continue;
    }
    if (lineWords(line).some(word => !words().has(word))) lost.push({ line, after });
    else rewritten.push(line);
  }
  return { lost, rewritten };
}
