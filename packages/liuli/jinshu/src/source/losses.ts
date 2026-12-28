/**
 * What an undo, a redo or an accepted suggestion would lose, told from the documents alone: what is in them is
 * counted before and after, and set against what the steps themselves wrote and took. It knows nothing of how the
 * new draft was worked out, so that a fault there is found here.
 */
import { fallbackSegmenter } from '../schema/diff.ts';
import { findBlockById, plainText, sideOf } from '../schema/helpers.ts';
import { spanOf, unshared } from '../schema/holdings.ts';
import { upgradeDocument } from '../schema/upgrade.ts';
import type { AnyJinshuOp, JinshuDocument, JinshuRegistry } from '../schema/types.ts';

type Raw = Readonly<Record<string, unknown>>;

/** A change of the document, from `was` to `now`, with only the blocks that differ; see {@link turnOf}. */
export interface Turn {
  readonly was: JinshuDocument;
  readonly now: JinshuDocument;
}

/** What is in one place: how often each word is there, and all of it on end. */
interface Held {
  readonly counts: Map<string, number>;
  text: string;
}

/** A place, by its name: the whole text, a cell under its heading, a link, a mark, or the settings of the blocks. */
type Content = Map<string, Held>;
const [TEXT, SETTINGS] = ['text', 'settings'];
/** Counts how often a link is there, however many words it is on. */
const STRETCH = ' ';

interface Spot {
  readonly place: string;
  readonly word: string;
}

/** A word that would go, or with `isGone` false come where it is not to be. */
export interface Loss extends Spot {
  readonly isGone: boolean;
  /** The word stays, and only a mark on it or the name of its column goes: a loss where someone set that. */
  readonly of?: 'mark' | 'heading';
}

const TEXTS: ReadonlySet<string> = new Set(['runs', 'title', 'summary', 'caption']);
const INSIDE: ReadonlySet<string> = new Set(['blocks', 'items', 'columns', 'transcript', 'rows', 'cells']);

const isRecord = (value: unknown): value is Raw => value !== null && typeof value === 'object' && !Array.isArray(value);
const listOf = (value: unknown): readonly Raw[] => (Array.isArray(value) ? value.filter(isRecord) : []);

function put(content: Content, place: string, words: readonly string[], text = words.join('')): void {
  let held = content.get(place);
  if (!held) content.set(place, (held = { counts: new Map(), text: '' }));
  for (const word of words) held.counts.set(word, (held.counts.get(word) ?? 0) + 1);
  held.text += text;
}

const wordsIn = (text: string) => fallbackSegmenter(text).filter(word => word.trim() !== '');

function putText(content: Content, runs: readonly Raw[], places: readonly string[]): void {
  let text = '';
  /** The links and marks that go on, and the text on each so far. */
  const open = new Map<string, string>();
  const close = (isOver: (name: string) => boolean) => {
    for (const [name, own] of [...open]) {
      if (!isOver(name)) continue;
      put(content, name, name.startsWith('link ') ? [...wordsIn(own), STRETCH] : wordsIn(own), `${own} `);
      open.delete(name);
    }
  };
  for (const run of runs) {
    const on = typeof run.text !== 'string' ? [] : Object.entries(run).flatMap(([name, value]) => (name === 'text' || value === undefined ? [] : [name === 'link' ? `link ${String(value)}` : `mark ${JSON.stringify([name, value])}`]));
    close(name => !on.includes(name));
    for (const name of on) open.set(name, (open.get(name) ?? '') + String(run.text));
    if (typeof run.text === 'string') text += run.text;
    else if (run.break !== true) {
      const own = JSON.stringify(run);
      for (const place of places) put(content, place, [own]);
      text += ' ';
    } else text += ' ';
  }
  close(() => true);
  for (const place of places) put(content, place, wordsIn(text));
}

function readBlock(content: Content, value: Raw, isShared: (part: Raw) => boolean): void {
  // A blank line may stand in for a block that went.
  if (value.type === 'paragraph' && listOf(value.runs).length === 0) return;
  const id = String(value.id);
  // A line of text may go into another, and a list or quote with its last line; the words are counted in the text.
  const isHolder = ['runs', 'blocks', 'items', 'columns'].some(name => Array.isArray(value[name]));
  const settings = isHolder ? `line ${id}` : SETTINGS;
  for (const [name, inner] of Object.entries(value)) {
    if (name === 'id' || name === 'fallback' || inner === undefined || (value.type === 'table' && (name === 'align' || name === 'widths'))) continue;
    if (TEXTS.has(name) && Array.isArray(inner)) putText(content, listOf(inner), [TEXT]);
    else if (typeof inner === 'string' && (name === 'code' || name === 'title')) put(content, TEXT, wordsIn(inner));
    else if (name === 'attributes' && isRecord(inner)) for (const [key, own] of Object.entries(inner)) put(content, SETTINGS, [JSON.stringify([id, name, key, own])]);
    else if (!INSIDE.has(name)) put(content, settings, [JSON.stringify([id, name, inner])]);
    else if (name !== 'rows') for (const part of listOf(inner)) if (!isShared(part)) readBlock(content, part, isShared);
  }
  if (value.type !== 'table') return;
  const heads = headsOf(value);
  listOf(value.rows).forEach((row, r) => {
    if (isShared(row)) return;
    listOf(row.cells).forEach((cell, i) => putText(content, listOf(cell.runs), r > 0 ? [TEXT, `cell ${JSON.stringify([id, row.id, heads?.[i] ?? null])}`] : [TEXT]));
  });
}

/** What the columns of a table are called; null without a row of headings. */
const headsOf = (table: Raw): readonly string[] | null =>
  table.headerRow ? listOf(listOf(table.rows)[0]?.cells).map(cell => listOf(cell.runs).map(run => run.text ?? JSON.stringify(run)).join('')) : null;

/** What of each document the other does not share. */
function readTurn({ was, now }: Turn): readonly [Content, Content] {
  /** The headings over each row, which say what its values are. */
  const headings = new Map<Raw, Set<string>>();
  const partsOf = (doc: JinshuDocument, known?: ReadonlySet<Raw>) => {
    const parts = new Set<Raw>();
    const walk = (part: Raw) => {
      parts.add(part);
      if (part.type === 'table' && !known?.has(part)) for (const row of listOf(part.rows)) headings.set(row, (headings.get(row) ?? new Set()).add(JSON.stringify(headsOf(part))));
      if (!known?.has(part)) for (const name of INSIDE) if (name !== 'cells') listOf(part[name]).forEach(walk);
    };
    (doc.blocks as unknown as readonly Raw[]).forEach(walk);
    return parts;
  };
  const topsOf = (doc: JinshuDocument) => new Set(doc.blocks as unknown as readonly Raw[]);
  const [partsNow, partsWas] = [partsOf(now, topsOf(was)), partsOf(was, topsOf(now))];
  const read = (doc: JinshuDocument, others: ReadonlySet<Raw>): Content => {
    const content: Content = new Map();
    const { blocks, title, version: _, ...rest } = doc as unknown as Raw & JinshuDocument;
    if (title) put(content, TEXT, wordsIn(title));
    for (const [name, value] of Object.entries(isRecord(rest.meta) ? { ...rest, meta: undefined, ...rest.meta } : rest)) if (value !== undefined) put(content, SETTINGS, [JSON.stringify([name, value])]);
    for (const block of blocks as unknown as readonly Raw[]) if (!others.has(block)) readBlock(content, block, part => others.has(part) && (headings.get(part)?.size ?? 0) < 2);
    return content;
  };
  return [read(was, partsNow), read(now, partsWas)];
}

/** How often `text` holds `word`, wherever it stands in it. */
function timesIn(text: string, word: string): number {
  let count = 0;
  for (let at = text.indexOf(word); at >= 0; at = text.indexOf(word, at + 1)) count += 1;
  return count;
}

const read = new WeakMap<Turn, readonly [Content, Content]>();
const contentsOf = (turn: Turn) => {
  let contents = read.get(turn);
  if (!contents) read.set(turn, (contents = readTurn(turn)));
  return contents;
};

export function turnOf(was: JinshuDocument, now: JinshuDocument, registry: JinshuRegistry): Turn {
  const { from, a, b } = spanOf(was.blocks, now.blocks);
  const part = (doc: JinshuDocument, end: number) => upgradeDocument({ ...doc, blocks: doc.blocks.slice(from, end) }, registry);
  return { was: part(was, a), now: part(now, b) };
}

export function reversed(turn: Turn): Turn {
  const [was, now] = contentsOf(turn);
  const back = { was: turn.now, now: turn.was };
  read.set(back, [now, was]);
  return back;
}

const heldIn = (content: Content, { place, word }: Spot) => content.get(place)?.counts.get(word) ?? 0;
const isWord = (word: string) => /[\p{L}\p{N}]/u.test(word);

/**
 * What `turn` would lose, or bring twice, beyond what its `steps` do; with `isWhole`, also what they should bring
 * and do not.
 */
export function lossesOf(turn: Turn, steps: readonly Turn[], isWhole = false): readonly Loss[] {
  const [from, to] = contentsOf(turn);
  const own = steps.map(contentsOf);
  const sum = (count: (content: Content) => number) => own.reduce((all, [was, now]) => all + count(was) - count(now), 0);
  const textIn = (content: Content, place: string) => content.get(place)?.text ?? '';
  const losses: Loss[] = [];
  /** By how much each letter went more than it should. */
  const letters = new Map<string, number>();
  const outOfPlace: Loss[] = [];

  /** Whether a word that stays where it is loses a mark; one that goes takes its marks along. */
  const isUnmarked = ({ place, word }: Spot): boolean => {
    if (!isWord(word)) return false;
    const went = (name: string) => timesIn(textIn(from, name), word) - timesIn(textIn(to, name), word);
    const due = sum(content => timesIn(textIn(content, place), word));
    return timesIn(textIn(to, TEXT), word) > 0 && went(place) - (isWhole ? due : Math.max(due, 0)) > Math.max(went(TEXT), 0);
  };

  for (const [place, words] of [from, to, ...own.flat()].flatMap(content => [...content]).reduce((all, [name, { counts }]) => all.set(name, new Set([...(all.get(name) ?? []), ...counts.keys()])), new Map<string, Set<string>>())) {
    // A line that went: the words themselves are counted in the text.
    if (place.startsWith('line ') && !to.has(place)) continue;
    const isLinkLeft = place.startsWith('link ') && heldIn(to, { place, word: STRETCH }) >= heldIn(from, { place, word: STRETCH });
    for (const word of words) {
      // A word taken out of the middle of a link leaves the link.
      if (word === STRETCH || (isLinkLeft && !isWhole)) continue;
      const loss = { place, word };
      const went = heldIn(from, loss) - heldIn(to, loss);
      const should = sum(content => heldIn(content, loss));
      if (place === TEXT && went !== should) for (const letter of word) letters.set(letter, (letters.get(letter) ?? 0) + went - should);
      const isGone = went > (isWhole ? should : Math.max(should, 0));
      if (isGone || (place === TEXT && -went > Math.max(-should, 0))) outOfPlace.push({ ...loss, isGone });
    }
  }

  for (const loss of outOfPlace) {
    const { place, word, isGone } = loss;
    if (place.startsWith('mark ')) {
      if (isUnmarked(loss)) losses.push(heldIn(from, loss) === 0 ? loss : { ...loss, of: 'mark' });
      continue;
    }
    if (place !== SETTINGS && !place.startsWith('line ')) {
      // Words typed or joined right at each other are another word: each is there still, inside one.
      const times = (content: Content) => timesIn(textIn(content, place), word);
      const [really, due] = [times(from) - times(to), sum(times)];
      if (isGone ? really <= (isWhole ? due : Math.max(due, 0)) : -really <= Math.max(-due, 0)) continue;
      if (isKeptApart(word, place, isGone ? 1 : -1)) continue;
      if (place === TEXT && isWord(word) && isApart(word, isGone ? to : from) && [...word].every(letter => (isGone ? letters.get(letter)! <= 0 : letters.get(letter)! >= 0))) continue;
      if (place.startsWith('cell ')) {
        if (isElsewhere(loss)) losses.push(to.has(place) || heldIn(from, loss) === 0 ? loss : { ...loss, of: 'heading' });
        continue;
      }
    }
    losses.push(loss);
  }
  return losses;

  /**
   * Whether a word that left a cell came into another of its table, or its column is called something else; whether it
   * is there at all is counted in the text.
   */
  function isElsewhere({ place, word }: Spot): boolean {
    const [table, row, head] = JSON.parse(place.slice(5)) as readonly [string, unknown, string | null];
    const isThere = to.has(place);
    if (!isThere && head === null) return false;
    const near = `cell ${JSON.stringify(isThere ? [table] : [table, row]).slice(0, -1)},`;
    return [...to.keys()].some(name => {
      const other = { place: name, word };
      return name !== place && name.startsWith(near) && (isThere || !name.endsWith(',null]')) && heldIn(to, other) - heldIn(from, other) > Math.max(-sum(content => heldIn(content, other)), 0);
    });
  }

  /** Whether `word`, two words joined at each other, is there in its two parts. */
  function isApart(word: string, content: Content): boolean {
    const text = textIn(content, TEXT);
    return Array.from(word).some((_, i) => i > 0 && text.includes(word.slice(0, i)) && text.includes(word.slice(i)));
  }

  /** Whether `word` is one with a word that is to go (or to come, with -1), and the letters around that stay. */
  function isKeptApart(word: string, place: string, sign: 1 | -1): boolean {
    if (!isWord(word)) return false;
    return own.some(turn => [...(turn[sign === 1 ? 0 : 1].get(place)?.counts.keys() ?? [])].some(part => {
      if (part === word || !isWord(part) || !word.includes(part) || sign * sum(content => heldIn(content, { place, word: part })) <= 0) return false;
      const at = word.indexOf(part);
      return [word.slice(0, at), word.slice(at + part.length)].every(rest => rest === '' || textIn(sign === 1 ? to : from, place).includes(rest));
    }));
  }
}

/** Whether `turn` wrote some of what would go, or took out some of what would come. */
export function isAuthorOf(turn: Turn, losses: readonly Loss[]): boolean {
  const [was, now] = contentsOf(turn);
  return losses.some(loss => (loss.isGone ? heldIn(now, loss) > heldIn(was, loss) : heldIn(was, loss) > heldIn(now, loss)));
}

interface Home {
  /** The block, item or column around it. */
  readonly within: string;
  /** The headings it is under there, outermost first. */
  readonly under: string;
}

type Levels = ReadonlyMap<string, number>;

/** Where each block stands; a heading in `levels` counts at the level it has there. */
function homesIn(doc: JinshuDocument, levels?: Levels): { readonly homes: ReadonlyMap<string, Home>; readonly levels: Levels } {
  const homes = new Map<string, Home>();
  const own = new Map<string, number>();
  const walk = (blocks: readonly Raw[], within: string) => {
    let over: readonly { readonly id: string; readonly level: number }[] = [];
    for (const block of blocks) {
      const id = String(block.id);
      const level = Number(block.level);
      if (block.type === 'heading') {
        own.set(id, level);
        over = over.filter(heading => heading.level < (levels?.get(id) ?? level));
      }
      homes.set(id, { within, under: over.map(heading => heading.id).join(' ') });
      if (block.type === 'heading') over = [...over, { id, level: levels?.get(id) ?? level }];
      walk(listOf(block.blocks), id);
      for (const part of [...listOf(block.items), ...listOf(block.columns)]) {
        homes.set(String(part.id), { within: id, under: '' });
        walk(listOf(part.blocks), String(part.id));
      }
    }
  };
  walk(doc.blocks as unknown as readonly Raw[], '');
  return { homes, levels: own };
}

/** The headings over the destination before the move or insert, even when a new heading will end their section. */
export function headingsOver(doc: JinshuDocument, op: AnyJinshuOp): readonly string[] {
  if (op.op !== 'move' && op.op !== 'insert') return [];
  const place = sideOf(op.op === 'move' ? op.to : op.at);
  if (!place) return [];
  let found: readonly string[] = [];
  const { side, id: beside } = place;
  const walk = (blocks: readonly Raw[], within: string, outer: readonly string[]) => {
    let over: readonly { readonly id: string; readonly level: number }[] = [];
    const see = (at: string, id: unknown) => void (at === side && id === beside && (found = [...outer, ...over.map(heading => heading.id)]));
    see('start', within);
    for (const block of blocks) {
      see('before', block.id);
      if (block.type === 'heading') over = [...over.filter(heading => heading.level < Number(block.level)), { id: String(block.id), level: Number(block.level) }];
      see('after', block.id);
      const inner = [...outer, ...over.map(heading => heading.id)];
      if (block.blocks || block.transcript) walk(listOf(block.blocks ?? block.transcript), String(block.id), inner);
      for (const part of [...listOf(block.items), ...listOf(block.columns)]) {
        for (const at of ['before', 'after']) see(at, part.id);
        walk(listOf(part.blocks), String(part.id), inner);
      }
      if (block.items || block.columns) for (const at of ['start', 'end']) see(at, block.id);
    }
    see('end', within);
  };
  walk(doc.blocks as unknown as readonly Raw[], 'doc', []);
  return found;
}

/** Whether what `op` puts there comes under the headings in `now` that stood over its place in `then`, saying what they said; not asked of those that `isKnown` names. */
export function isUnderSame(op: AnyJinshuOp, then: JinshuDocument, now: JinshuDocument, isKnown: (heading: string) => boolean): boolean {
  const over = headingsOver(now, op);
  const saysIn = (doc: JinshuDocument, id: string) => {
    const block = findBlockById(doc, id);
    return block && 'runs' in block ? plainText(block.runs) : '';
  };
  return headingsOver(then, op).join() === over.join() && over.every(id => isKnown(id) || saysIn(then, id) === saysIn(now, id));
}

/** Those of `put`, blocks someone put in their place, that would come into another section or block; not for going along inside one of `moved`. */
export function strayedOf({ was, now }: Turn, put: ReadonlySet<string>, moved: ReadonlySet<string>): readonly string[] {
  if (put.size === 0) return [];
  const { homes: from, levels } = homesIn(was);
  const { homes: to } = homesIn(now, levels);
  return [...put].filter(id => {
    if (!to.has(id)) return false;
    for (let at = id; ;) {
      const [old, next] = [from.get(at), to.get(at)];
      if (!old || !next) return false;
      if (old.within !== next.within || old.under !== next.under) return true;
      at = old.within;
      if (at === '' || moved.has(at)) return false;
    }
  });
}

/** What `part` says, with all inside it or on its `own`; a block without words is told by all it is. */
function wordsOf(part: Raw, isOwn: boolean): readonly string[] {
  const said: string[] = [];
  const shown = JSON.stringify(part, (key, value) => {
    if (key === 'id' || (isOwn && key !== 'cells' && INSIDE.has(key))) return undefined;
    if (typeof value === 'string' && ['text', 'code', 'latex', 'math', 'title', 'caption'].includes(key)) said.push(value);
    return value;
  });
  const words = wordsIn(said.join(' '));
  return words.length > 0 || part.type === undefined || part.type === 'paragraph' ? words : [shown];
}

/** The blocks in `blocks`, and the items and rows, at any depth; those of one depth share no words. */
function partsIn(blocks: readonly Raw[], depth = 0): readonly { readonly part: Raw; readonly isBlock: boolean; readonly depth: number }[] {
  return blocks.flatMap(part => [
    { part, isBlock: true, depth },
    ...partsIn([...listOf(part.blocks), ...listOf(part.transcript), ...listOf(part.columns).flatMap(column => listOf(column.blocks))], depth + 1),
    ...listOf(part.items).flatMap(item => [{ part: item, isBlock: false, depth: depth + 1 }, ...partsIn(listOf(item.blocks), depth + 2)]),
    ...listOf(part.rows).map(row => ({ part: row, isBlock: false, depth: depth + 1 })),
  ]);
}

/**
 * How much of `was` is gone in `now`, from 0 to 1, whatever took it: of its blocks, or of its blocks, items and rows
 * where that is more. What reads otherwise is there, and so is what went when most of its words came in elsewhere. A share of
 * fewer than three says little: those count once no words are left.
 */
export function shareGone(was: JinshuDocument, now: JinshuDocument): number {
  const [before, after] = [was.blocks, now.blocks] as unknown as readonly (readonly Raw[])[];
  const [removed, inserted] = unshared(was, now) as unknown as [Raw[], Raw[]];
  if (removed.length === 0) return 0;
  const changed = partsIn(removed);
  const added = partsIn(inserted);
  const left = new Map(added.map(({ part }) => [part.id, part]));
  const isLeft = (part: Raw) => left.has(part.id) && (wordsOf(part, true).length === 0 || wordsOf(left.get(part.id)!, true).length > 0);
  const fresh = new Map<string, number>();
  const count = (parts: readonly Raw[], by: number) => {
    for (const word of parts.flatMap(part => wordsOf(part, true))) fresh.set(word, (fresh.get(word) ?? 0) + by);
  };
  count(added.map(({ part }) => part), 1);
  count(changed.flatMap(({ part }) => (left.has(part.id) ? [part] : [])), -1);
  // A word that came in stands for one that went, not for each like it.
  const taken = new Map<string, number>();
  const gone = changed.filter(({ part, depth }) => {
    const words = wordsOf(part, false);
    if (words.length === 0 || isLeft(part)) return false;
    const found = new Map<string, number>();
    for (const word of words) if ((fresh.get(word) ?? 0) > (taken.get(`${depth} ${word}`) ?? 0) + (found.get(word) ?? 0)) found.set(word, (found.get(word) ?? 0) + 1);
    if ([...found.values()].reduce((sum, n) => sum + n, 0) < (words.length * 2) / 3) return true;
    for (const [word, n] of found) taken.set(`${depth} ${word}`, (taken.get(`${depth} ${word}`) ?? 0) + n);
    return false;
  });
  if (gone.length === 0) return 0;
  const all = partsIn(before);
  const shareOf = (some: (part: { readonly isBlock: boolean }) => boolean) => {
    const total = all.filter(some).length;
    return total < 3 ? 0 : gone.filter(some).length / total;
  };
  const isEmptied = gone.length > 0 && !partsIn(after).some(({ part }) => wordsOf(part, false).length > 0);
  return isEmptied ? 1 : Math.max(shareOf(({ isBlock }) => isBlock), shareOf(() => true));
}
