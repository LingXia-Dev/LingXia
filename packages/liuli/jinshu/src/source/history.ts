/**
 * The draft as the steps that made it, so one can be taken out from under the later ones.
 *
 * Text is kept with what was taken out of it, so a place in it counts the same whichever steps count: a step is
 * played again where it wrote, not where the same letters are. Blocks, items, rows and columns have a key each.
 */
import { currentFields, safeFallback } from '../schema/upgrade.ts';
import { emptyRegistry } from '../schema/registry.ts';
import { normalizeHeading } from '../schema/validate.ts';
import { diffWords, inlineLength, normalizeInlines, plainText, splitInlinesAt } from '../schema/internal.ts';
import { indexOf } from '../schema/holdings.ts';
import { lettersIn, type KeptLetters } from '../schema/inlineEdit.ts';
import { inlinesAt, replayOps } from '../schema/ops.ts';
import { isSame } from '../schema/same.ts';
import { isOneWord, rewordingOf } from './rewording.ts';
import type { AnyJinshuOp, CheckOptions, Inline, JinshuBlock, JinshuDocument, JinshuRegistry, TextTarget } from '../schema/types.ts';

type Raw = Readonly<Record<string, unknown>>;
type Range = readonly [from: number, to: number];

/** Text of one kind, or the start of a field: what follows is that field's until the next one starts. */
interface Seg {
  readonly n: number;
  readonly inline?: Inline;
  readonly place?: string;
  /** Which letters these are, wherever they stand: `own` names what they came in, `first` counts in it. */
  readonly own?: string;
  readonly first?: number;
  /** Not in the draft: taken out, or written by a step that does not count. */
  readonly isOff?: boolean;
}

interface Node {
  /** Its own fields; one held elsewhere, as text or in `kids`, is `true` here. */
  readonly raw: Raw;
  readonly parent: string | null;
  readonly list: string;
  readonly isHere: boolean;
  /** With those that are not here, so that what stood beside one keeps its place. */
  readonly kids: Readonly<Record<string, readonly string[]>>;
}

export interface World {
  readonly registry: JinshuRegistry;
  readonly nodes: Map<string, Node>;
  readonly texts: Map<string, readonly Seg[]>;
  /** The text each field is in. */
  readonly fields: Map<string, string>;
  /** The fields whose text goes on after a field, once merged into it; and the way back. */
  readonly tails: Map<string, readonly string[]>;
  readonly into: Map<string, string>;
  /** Those a step moved that does not count: they stand elsewhere than the steps after it saw them. */
  readonly strays: Set<string>;
  /** The top-level blocks as they read; one a change reached is left out until it is asked for. */
  readonly made: Map<string, JinshuBlock>;
  /** What it started from; its blocks are taken apart once a step needs them. */
  readonly start: JinshuDocument;
}

interface Spot {
  readonly parent: string;
  readonly list: string;
  /** What the list held then, and the place in it. */
  readonly among: readonly string[];
  readonly index: number;
}

export type Change =
  | { readonly do: 'text'; readonly text: string; readonly at: number; readonly cut: readonly Range[]; readonly add: readonly Seg[]; readonly beside: readonly [number, number] }
  | { readonly do: 'mark'; readonly text: string; readonly range: Range; readonly marks: Raw }
  /** The block of `place` goes, and its text goes on after `into`; with `from`, only while it is merged into that. */
  | { readonly do: 'join'; readonly place: string; readonly into: string; readonly from?: string }
  | { readonly do: 'insert'; readonly spot: Spot; readonly lines: readonly Raw[] }
  | { readonly do: 'add'; readonly key: string; readonly spot: Spot; readonly raw: Raw; readonly texts: readonly (readonly [string, readonly Inline[]])[]; readonly isSplit?: boolean }
  /** `saw` is what it held, `texts` where its words are. */
  | { readonly do: 'remove'; readonly key: string; readonly saw: readonly (readonly [string, unknown])[]; readonly texts: readonly (readonly [string, Range])[] }
  | { readonly do: 'move'; readonly key: string; readonly spot: Spot }
  | { readonly do: 'set'; readonly key: string; readonly name: string; readonly sub?: string; readonly was: Raw; readonly next: Raw };

/** A step as the draft had it. */
export interface Step {
  readonly ops: readonly AnyJinshuOp[];
  readonly beforeDoc: JinshuDocument;
  readonly afterDoc: JinshuDocument;
}

const ROOT = 'the document';
const LISTS = ['blocks', 'items', 'columns', 'rows', 'transcript'];
const TEXTS = ['runs', 'title', 'summary', 'caption', 'code'];
const RECORDS = ['attributes', 'meta'];
/** What has nothing to show without one of these. */
const NEEDS: Readonly<Record<string, readonly string[]>> = { list: ['items'], columns: ['columns'], table: ['rows', 'cols'], quote: ['blocks'] };

/** The line that stands in what may not be empty; always the same one, so redo gives back what was there. */
const blankLine = (within: string): JinshuBlock => ({ id: `e-${within}`.slice(0, 32), type: 'paragraph', runs: [] });

const isRecord = (value: unknown): value is Raw => value !== null && typeof value === 'object' && !Array.isArray(value);
const fieldOf = (key: string, field: string) => `${key}/${field}`;
const keyOfField = (place: string) => place.slice(0, place.indexOf('/'));

// ---------------------------------------------------------------------------
// Text
// ---------------------------------------------------------------------------

const segsOf = (runs: readonly Inline[], own: string, first = 0, isOff = false): Seg[] => {
  let next = first;
  return runs.flatMap((inline): Seg[] => {
    const n = 'text' in inline ? inline.text.length : 1;
    if (n === 0) return [];
    next += n;
    return [{ n, inline, own, first: next - n, ...(isOff ? { isOff } : {}) }];
  });
};
const lengthOf = (runs: readonly Inline[]) => runs.reduce((sum, inline) => sum + ('text' in inline ? inline.text.length : 1), 0);

/** All letters steps write are counted on, so that those typed one after the other are one stretch. */
const WRITTEN = '+';
let writtenSoFar = 0;

const sizeOf = (segs: readonly Seg[]) => segs.reduce((sum, seg) => sum + seg.n, 0);

const isOneRun = (a: Seg | undefined, b: Seg | undefined): boolean =>
  a?.inline !== undefined && b?.inline !== undefined && 'text' in a.inline && 'text' in b.inline && !a.isOff === !b.isOff && isSame({ ...a.inline, text: '' }, { ...b.inline, text: '' });

/** The parts of a text put together; what is alike where two meet is one again. */
const glued = (...parts: readonly (readonly Seg[])[]): readonly Seg[] =>
  parts.reduce((all, part) => {
    const [last, first] = [all[all.length - 1], part[0]];
    if (!isOneRun(last, first) || last.own !== first.own || last.first! + last.n !== first.first) return all.length === 0 ? part : [...all, ...part];
    const inline = { ...last.inline, text: (last.inline as { readonly text: string }).text + (first.inline as { readonly text: string }).text } as Inline;
    return [...all.slice(0, -1), { ...last, n: last.n + first.n, inline }, ...part.slice(1)];
  });

/** `segs` in two, at a place counted with all that is off. */
function cutAt(segs: readonly Seg[], at: number): readonly [readonly Seg[], readonly Seg[]] {
  let from = 0;
  for (const [i, seg] of segs.entries()) {
    if (from >= at) return [segs.slice(0, i), segs.slice(i)];
    if (from + seg.n > at) {
      const inline = seg.inline as { readonly text: string };
      const [head, tail] = [inline.text.slice(0, at - from), inline.text.slice(at - from)];
      return [
        [...segs.slice(0, i), { ...seg, n: head.length, inline: { ...inline, text: head } as Inline }],
        [{ ...seg, n: tail.length, ...(seg.first !== undefined ? { first: seg.first + head.length } : {}), inline: { ...inline, text: tail } as Inline }, ...segs.slice(i + 1)],
      ];
    }
    from += seg.n;
  }
  return [segs, []];
}

function changeRange(segs: readonly Seg[], [from, to]: Range, change: (seg: Seg) => Seg): readonly Seg[] {
  const [head, rest] = cutAt(segs, from);
  const [within, tail] = cutAt(rest, to - from);
  return [...head, ...within.map(change), ...tail];
}

/** What shows in `from`–`to`, as ranges. */
function shownIn(segs: readonly Seg[], [from, to]: Range): Range[] {
  const out: Range[] = [];
  let at = 0;
  for (const seg of segs) {
    const [a, b] = [Math.max(from, at), Math.min(to, at + seg.n)];
    at += seg.n;
    if (seg.isOff || a >= b) continue;
    const last = out[out.length - 1];
    if (last?.[1] === a) out[out.length - 1] = [last[0], b];
    else out.push([a, b]);
  }
  return out;
}

/** A stretch of text, from after its start to the next field that shows. */
interface Piece {
  readonly place: string;
  readonly text: string;
  readonly segs: readonly Seg[];
  readonly range: Range;
}

function pieceOf(world: World, place: string): Piece | null {
  const text = world.fields.get(place);
  const segs = text === undefined ? undefined : world.texts.get(text);
  if (text === undefined || !segs) return null;
  let at = 0;
  let from = -1;
  for (const seg of segs) {
    if (seg.place !== undefined && !seg.isOff) {
      if (from >= 0) return { place, text, segs, range: [from, at] };
      if (seg.place === place) from = at + seg.n;
    }
    at += seg.n;
  }
  return from < 0 ? null : { place, text, segs, range: [from, at] };
}

/** What a field reads, in order: its own stretch, then those merged into it. */
function piecesOf(world: World, place: string, isTail = false): readonly Piece[] {
  if (!isTail && world.into.has(place)) return [];
  const own = pieceOf(world, place);
  return [...(own ? [own] : []), ...(world.tails.get(place) ?? []).flatMap(tail => piecesOf(world, tail, true))];
}

const readField = (world: World, place: string): readonly Inline[] =>
  piecesOf(world, place).flatMap(({ segs, range: [from, to] }) => cutAt(cutAt(segs, from)[1], to - from)[0].flatMap(seg => (seg.inline && !seg.isOff ? [seg.inline] : [])));

/** The place after `offset` units that show. */
function spotIn(pieces: readonly Piece[], offset: number): { readonly index: number; readonly at: number } {
  let left = offset;
  for (const [index, { segs, range }] of left > 0 ? pieces.entries() : []) {
    for (const [from, to] of shownIn(segs, range)) {
      if (left <= to - from) return { index, at: from + left };
      left -= to - from;
    }
  }
  return { index: 0, at: pieces[0].range[0] };
}

/** What shows between two offsets, piece by piece. */
function rangesIn(pieces: readonly Piece[], from: number, to: number): readonly { readonly piece: Piece; readonly ranges: readonly Range[] }[] {
  let left = from;
  let count = to - from;
  return pieces.flatMap(piece => {
    const ranges: Range[] = [];
    for (const [a, b] of shownIn(piece.segs, piece.range)) {
      const skip = Math.min(left, b - a);
      const take = Math.min(count, b - a - skip);
      left -= skip;
      count -= take;
      if (take > 0) ranges.push([a + skip, a + skip + take]);
    }
    return ranges.length > 0 ? [{ piece, ranges }] : [];
  });
}

/** The letter that shows beside `at`, and where; none past the end of the field. */
function letterBeside(segs: readonly Seg[], at: number, isBefore: boolean): readonly [string, number] | null {
  const [head, tail] = cutAt(segs, at);
  let place = at;
  for (const seg of isBefore ? [...head].reverse() : tail) {
    if (isBefore) place -= seg.n;
    if (!seg.isOff) {
      if (!seg.inline || !('text' in seg.inline)) return null;
      const i = isBefore ? seg.n - 1 : 0;
      return [seg.inline.text[i], place + i];
    }
    if (!isBefore) place += seg.n;
  }
  return null;
}

/** Where the letters are that make one word with what is put in place of `from`–`to`, or with what is taken out there; -1 for none. */
function besideOf(segs: readonly Seg[], [from, to]: Range, add: readonly Seg[]): readonly [number, number] {
  const within = add.length > 0 ? add : cutAt(cutAt(segs, from)[1], to - from)[0];
  const edge = (seg: Seg | undefined, isFirst: boolean) => (seg?.inline && 'text' in seg.inline ? seg.inline.text[isFirst ? 0 : seg.n - 1] : null);
  const [first, last] = [edge(within[0], true), edge(within[within.length - 1], false)];
  const [before, after] = [letterBeside(segs, from, true), letterBeside(segs, to, false)];
  return [before && first && isOneWord(before[0], first) ? before[1] : -1, after && last && isOneWord(last, after[0]) ? after[1] : -1];
}

// ---------------------------------------------------------------------------
// The draft taken apart
// ---------------------------------------------------------------------------

interface Parts {
  readonly raw: Raw;
  readonly texts: readonly (readonly [string, readonly Inline[]])[];
  readonly lists: readonly (readonly [string, readonly Raw[]])[];
  /** What each column of a table has besides its cells. */
  readonly cols: readonly Raw[];
}

/** Fields that hold a string, not runs: code, and the title of the document or of audio. */
const isPlain = (name: string, { type }: Raw) => (name === 'code' ? type === 'code' : name === 'title' && (type === undefined || type === 'audio'));

function partsOf(value: Raw): Parts {
  const raw: Record<string, unknown> = { ...value };
  const texts: [string, readonly Inline[]][] = [];
  const lists: [string, readonly Raw[]][] = [];
  for (const [name, inner] of Object.entries(value)) {
    if (isPlain(name, value)) texts.push([name, inner ? [{ text: String(inner) }] : []]);
    else if (!Array.isArray(inner)) continue;
    else if (TEXTS.includes(name)) texts.push([name, inner]);
    else if (LISTS.includes(name)) lists.push([name, inner]);
    else if (name !== 'cells') continue;
    raw[name] = true;
  }
  if (value.type !== 'table') return { raw, texts, lists, cols: [] };
  const { align, widths } = value as { readonly align?: readonly unknown[]; readonly widths?: readonly unknown[] };
  if (align) raw.align = true;
  if (widths) raw.widths = true;
  const [first] = (value.rows ?? []) as readonly { readonly cells: readonly unknown[] }[];
  return { raw, texts, lists, cols: (first?.cells ?? []).map((_, i) => ({ align: align?.[i], width: widths?.[i] })) };
}

function freshKey(world: World, id: string): string {
  let key = id;
  for (let n = 1; nodeOf(world, key) || world.made.has(key); n++) key = `${id}#${n}`;
  return key;
}

const startField = (world: World, place: string, runs: readonly Inline[], isOff = false): void => {
  world.fields.set(place, place);
  world.texts.set(place, [{ n: 1, place, ...(isOff ? { isOff } : {}) }, ...segsOf(runs, place, 0, isOff)]);
};

const cellsOf = (row: Raw) => row.cells as readonly { readonly runs: readonly Inline[] }[];

/** Takes `value` apart under the key `key`. */
function takeApart(world: World, key: string, value: Raw, parent: string, list: string): void {
  const { raw, texts, lists, cols } = partsOf(value);
  const kids: Record<string, readonly string[]> = {};
  world.nodes.set(key, { raw, parent, list, isHere: true, kids });
  if (value.type === 'table') {
    kids.cols = cols.map((col, i) => {
      const own = `${key}|${i}`;
      world.nodes.set(own, { raw: col, parent: key, list: 'cols', isHere: true, kids: {} });
      return own;
    });
  }
  for (const [field, runs] of texts) startField(world, fieldOf(key, field), runs);
  for (const [name, children] of lists) {
    kids[name] = children.map(child => {
      const own = freshKey(world, String(child.id));
      takeApart(world, own, child, key, name);
      if (name === 'rows') cellsOf(child).forEach((cell, i) => kids.cols[i] && startField(world, fieldOf(own, kids.cols[i]), cell.runs));
      return own;
    });
  }
}

const startBlock = (world: World, id: string) => indexOf(world.start).blockOf(id);

export function worldOf(start: JinshuDocument, registry = emptyRegistry): World {
  const { raw, texts } = partsOf(start as unknown as Raw);
  const world: World = { registry, nodes: new Map(), texts: new Map(), fields: new Map(), tails: new Map(), into: new Map(), strays: new Set(), made: new Map(), start };
  const blocks = start.blocks.map(block => {
    let key = block.id;
    for (let n = 1; world.made.has(key); n++) key = `${block.id}#${n}`;
    world.made.set(key, block);
    return key;
  });
  world.nodes.set(ROOT, { raw, parent: null, list: '', isHere: true, kids: { blocks } });
  for (const [field, runs] of texts) startField(world, fieldOf(ROOT, field), runs);
  return world;
}

export const copyWorld = (world: World): World => ({
  registry: world.registry,
  nodes: new Map(world.nodes),
  texts: new Map(world.texts),
  fields: new Map(world.fields),
  tails: new Map(world.tails),
  into: new Map(world.into),
  strays: new Set(world.strays),
  made: new Map(world.made),
  start: world.start,
});

/** `world` with each part as `change` gives it back. */
export function mapWorld(world: World, change: <T>(value: T) => T): World {
  const each = <T,>(map: Map<string, T>) => new Map([...map].map(([key, value]) => [key, change(value)]));
  return { ...world, nodes: each(world.nodes), texts: each(world.texts), made: each(world.made), start: change(world.start) };
}

function nodeOf(world: World, key: string): Node | undefined {
  if (!world.nodes.has(key)) {
    const top = world.made.has(key) ? key : startBlock(world, key.replace(/\|.*/, ''))?.id;
    const block = top === undefined || world.nodes.has(top) ? undefined : world.made.get(top);
    if (block) takeApart(world, top!, block as unknown as Raw, ROOT, 'blocks');
  }
  return world.nodes.get(key);
}

/** The text a field is in; one the block has not had yet starts empty. */
function textOf(world: World, place: string): readonly Seg[] {
  nodeOf(world, keyOfField(place));
  if (!world.fields.has(place)) startField(world, place, []);
  return world.texts.get(world.fields.get(place)!)!;
}

/** Whether it shows: it is here, and so is all that holds it. */
function isShown(world: World, key: string | null): boolean {
  const node = key === null ? undefined : nodeOf(world, key);
  return node !== undefined && node.isHere && (key === ROOT || isShown(world, node.parent));
}

/** The field that shows the text of `place`: itself, or what it was merged into. */
const holderOf = (world: World, place: string): string => (world.into.has(place) ? holderOf(world, world.into.get(place)!) : place);

/** Whether a field shows; a cell is in a column as well. */
function isFieldShown(world: World, place: string | null): boolean {
  if (place === null) return false;
  const holder = holderOf(world, place);
  return isShown(world, keyOfField(holder)) && (!holder.includes('|') || isShown(world, holder.slice(holder.indexOf('/') + 1)));
}

const shownKids = (world: World, key: string, list: string): readonly string[] =>
  (world.nodes.get(key)?.kids[list] ?? []).filter(kid => world.nodes.get(kid)?.isHere ?? true);

/** The top-level block that holds `key` reads otherwise. */
function touch(world: World, key: string): void {
  for (let at: string | null = key; at !== null; ) {
    const parent: string | null = world.nodes.get(at)?.parent ?? null;
    if (parent === ROOT) world.made.delete(at);
    at = parent;
  }
}

const touchText = (world: World, text: string): void => {
  for (const seg of world.texts.get(text) ?? []) if (seg.place !== undefined) touch(world, keyOfField(holderOf(world, seg.place)));
};

function putTogether(world: World, key: string): Raw {
  const { raw, kids } = world.nodes.get(key)!;
  const out: Record<string, unknown> = { ...raw };
  if (typeof raw.type === 'string' && raw.type.startsWith('x-')) {
    const spec = world.registry.blocks.get(raw.type);
    if (spec && spec.version === raw.version) out.fallback = safeFallback(spec, raw.attributes, raw.fallback);
  }
  for (const field of TEXTS) {
    const runs = readField(world, fieldOf(key, field));
    if (raw[field] !== true && runs.length === 0) continue;
    out[field] = isPlain(field, raw) ? plainText(runs) : raw.type === 'heading' ? normalizeHeading(runs) : normalizeInlines(runs);
  }
  const cols = shownKids(world, key, 'cols');
  for (const name of LISTS) {
    const within = shownKids(world, key, name).map(kid => {
      const own = putTogether(world, kid);
      return name === 'rows' ? { ...own, cells: cols.map(col => ({ runs: normalizeInlines(readField(world, fieldOf(kid, col))) })) } : own;
    });
    if (raw[name] === true || (kids[name] && within.length > 0)) out[name] = within.filter(hasContent);
  }
  if (Array.isArray(out.blocks) && out.blocks.length === 0 && (raw.type === 'callout' || raw.type === 'details' || world.nodes.get(key)!.list === 'columns')) out.blocks = [blankLine(String(raw.id))];
  for (const [name, own, usual] of raw.type === 'table' ? [['align', 'align', 'start'], ['widths', 'width', 1]] as const : []) {
    if (raw[name]) out[name] = cols.map(col => world.nodes.get(col)!.raw[own] ?? usual);
  }
  return out;
}

const hasContent = (value: Raw): boolean =>
  (NEEDS[String(value.type)] ?? []).every(name => ((name === 'cols' ? (value.rows as readonly Raw[])[0]?.cells : value[name]) as readonly unknown[] | undefined)?.length);

/** The top-level block `key` as it reads. */
function madeOf(world: World, key: string): JinshuBlock {
  const known = world.made.get(key);
  if (known) return known;
  const block = putTogether(world, key) as unknown as JinshuBlock;
  world.made.set(key, block);
  return block;
}

/** The draft it makes; a block that reads as in `like` is that one. */
export function docOf(world: World, like?: World): JinshuDocument {
  const blocks = shownKids(world, ROOT, 'blocks').flatMap(key => {
    const block = madeOf(world, key);
    if (!world.nodes.has(key)) return [block];
    if (!hasContent(block as unknown as Raw)) return [];
    const old = like?.made.get(key);
    if (!old || !isSame(old, block)) return [block];
    world.made.set(key, old);
    return [old];
  });
  const { raw } = world.nodes.get(ROOT)!;
  const title = readField(world, fieldOf(ROOT, 'title'));
  return { ...raw, ...(raw.title === true || title.length > 0 ? { title: plainText(title) } : {}), blocks: blocks.length > 0 ? blocks : [blankLine('doc')] } as unknown as JinshuDocument;
}

/** The block, item or row called `id` that shows. */
function keyOf(world: World, id: string): string | undefined {
  nodeOf(world, id);
  for (let [key, n] = [id, 1]; world.nodes.has(key); key = `${id}#${n++}`) if (isShown(world, key)) return key;
  return undefined;
}

/** The field `target` names. */
function fieldAt(world: World, { blockId, field }: TextTarget): string | undefined {
  const key = keyOf(world, blockId);
  if (key === undefined) return undefined;
  if (!isRecord(field)) return fieldOf(key, field ?? (world.nodes.get(key)!.raw.type === 'code' ? 'code' : 'runs'));
  const [rowId, index] = (field as unknown as { readonly cell: readonly [string, number] }).cell;
  const row = shownKids(world, key, 'rows').find(kid => world.nodes.get(kid)!.raw.id === rowId);
  const col = shownKids(world, key, 'cols')[index];
  return row !== undefined && col !== undefined ? fieldOf(row, col) : undefined;
}

/** What a field reads, as the document has it. */
function shownRuns(world: World, place: string): readonly Inline[] {
  const runs = readField(world, place);
  return world.nodes.get(keyOfField(place))?.raw.type === 'heading' ? normalizeHeading(runs) : normalizeInlines(runs);
}

// ---------------------------------------------------------------------------
// Places others keep
// ---------------------------------------------------------------------------

interface Point {
  readonly text: string;
  readonly at: number;
}

/** A stretch of the draft, or a spot in it, that stays the same one while others write around it. An undo moves none: what it takes away is off, not gone. */
export interface Place {
  readonly from: Point;
  readonly to: Point;
}

/** Of each letter `target` reads in `now`, where the field had it in `was`, an earlier state of the same draft; undefined when the field was not there. */
export function lettersSince(was: World, now: World, target: TextTarget): KeptLetters | undefined {
  const place = fieldAt(now, target);
  if (place === undefined) return undefined;
  textOf(now, place);
  nodeOf(was, keyOfField(place));
  if (!was.fields.has(place)) return undefined;
  const shown = (world: World) =>
    piecesOf(world, place).flatMap(({ segs, range: [from, to] }) => cutAt(cutAt(segs, from)[1], to - from)[0].filter(seg => seg.inline && !seg.isOff));
  const [before, after] = [shown(was), shown(now)];
  const stretches = new Map<string, { readonly first: number; readonly end: number; readonly at: number }[]>();
  let at = 0;
  for (const { own, first, n } of before) {
    stretches.set(own!, [...(stretches.get(own!) ?? []), { first: first!, end: first! + n, at }]);
    at += n;
  }
  const from = after.flatMap(({ own, first, n }) =>
    Array.from({ length: n }, (_, i) => {
      const held = stretches.get(own!)?.find(each => each.first <= first! + i && first! + i < each.end);
      return held && held.at + first! + i - held.first;
    }));
  return { was: lettersIn(before.map(seg => seg.inline!)), now: lettersIn(after.map(seg => seg.inline!)), from };
}

/** Which column of table `id` in `was`, an earlier state of the same draft, is the one at `index` in `now`; undefined for a new one. */
export function columnSince(was: World, now: World, id: string, index: number): number | undefined {
  const key = keyOf(now, id);
  if (key === undefined) return undefined;
  nodeOf(was, key);
  const at = was.nodes.has(key) ? shownKids(was, key, 'cols').indexOf(shownKids(now, key, 'cols')[index]) : -1;
  return at < 0 ? undefined : at;
}

const isSpot = ({ from, to }: Place) => from.text === to.text && from.at === to.at;

export function placeOf(world: World, target: TextTarget, from: number, to: number): Place | null {
  const field = fieldAt(world, target);
  if (field === undefined) return null;
  textOf(world, field);
  const pieces = piecesOf(world, field);
  if (pieces.length === 0) return null;
  const within = rangesIn(pieces, from, to);
  if (within.length === 0) {
    const { index, at } = spotIn(pieces, from);
    const point = { text: pieces[index].text, at };
    return { from: point, to: point };
  }
  const [first, last] = [within[0], within[within.length - 1]];
  return { from: { text: first.piece.text, at: first.ranges[0][0] }, to: { text: last.piece.text, at: last.ranges[last.ranges.length - 1][1] } };
}

/** Where `place` is now, and what it reads; null when it does not show, or not in one field. `target` is the field it was in. */
export function readPlace(world: World, { from, to }: Place, target: TextTarget): { readonly target: TextTarget; readonly from: number; readonly to: number; readonly runs: readonly Inline[] } | null {
  nodeOf(world, keyOfField(from.text));
  const segs = world.texts.get(from.text);
  const owner = segs && ownerOf(segs, from.at);
  if (!owner || !isFieldShown(world, owner)) return null;
  const holder = holderOf(world, owner);
  const pieces = piecesOf(world, holder);
  const offsetOf = ({ text, at }: Point): number | null => {
    let before = 0;
    for (const piece of pieces) {
      const isIn = piece.text === text && piece.range[0] <= at && at <= piece.range[1];
      before += shownIn(piece.segs, isIn ? [piece.range[0], at] : piece.range).reduce((sum, [a, b]) => sum + b - a, 0);
      if (isIn) return before;
    }
    return null;
  };
  const [start, end] = [offsetOf(from), offsetOf(to)];
  if (start === null || end === null) return null;
  return { target: targetOf(world, holder, target), from: start, to: end, runs: normalizeInlines(splitInlinesAt(splitInlinesAt(readField(world, holder), end)[0], start)[1]) };
}

function targetOf(world: World, holder: string, target: TextTarget): TextTarget {
  const [key, field] = [keyOfField(holder), holder.slice(holder.indexOf('/') + 1)];
  const { raw, parent, list } = world.nodes.get(key)!;
  const id = String(raw.id);
  if (list === 'rows') return { blockId: String(world.nodes.get(parent!)!.raw.id), field: { cell: [id, shownKids(world, parent!, 'cols').indexOf(field)] } };
  if (id === target.blockId) return target;
  return field === 'runs' || field === 'code' ? { blockId: id } : { blockId: id, field: field as 'title' };
}

/** `place` after `changes`. What is written right at a spot goes before it; at a stretch that shows nothing (`isBare`), it stands in for that. */
export function followPlace(place: Place, changes: readonly Change[], isBare: boolean): Place {
  const isPoint = isSpot(place);
  let { from, to } = place;
  for (const change of changes) {
    if (change.do !== 'text' || change.add.length === 0) continue;
    const { text, at } = change;
    const n = sizeOf(change.add);
    const isStart = change.add.some(seg => seg.place !== undefined);
    if (to.text === text && at < to.at) to = { text, at: to.at + n };
    if (from.text === text && (at < from.at || (at === from.at && (isPoint ? !isStart : isStart || !isBare)))) from = { text, at: from.at + n };
    if (isPoint) to = from;
  }
  return from === place.from && to === place.to ? place : { from, to };
}

/** The columns of the table `id`, each by a name that stays its own. */
export const columnsIn = (world: World, id: string): readonly string[] => {
  const key = keyOf(world, id);
  return key === undefined ? [] : shownKids(world, key, 'cols');
};

// ---------------------------------------------------------------------------
// Playing a change
// ---------------------------------------------------------------------------

/** All that shows in `key`, piece by piece. */
function contentOf(world: World, key: string): [string, unknown][] {
  const node = nodeOf(world, key);
  if (!node?.isHere) return [];
  const read = (place: string): [string, unknown][] => {
    const runs = readField(world, place);
    return runs.length > 0 ? [[place, normalizeInlines(runs)]] : [];
  };
  const table = node.parent ?? ROOT;
  return [
    [key, node.raw],
    ...TEXTS.flatMap(field => read(fieldOf(key, field))),
    ...(node.list === 'rows' ? shownKids(world, table, 'cols').flatMap(col => read(fieldOf(key, col))) : []),
    ...(node.list === 'cols' ? shownKids(world, table, 'rows').flatMap(row => read(fieldOf(row, key))) : []),
    ...LISTS.flatMap(name => shownKids(world, key, name).flatMap(kid => contentOf(world, kid))),
  ];
}

/** The field that `at` is in: the last start before it that shows. */
function ownerOf(segs: readonly Seg[], at: number): string | null {
  return cutAt(segs, at)[0].filter(seg => seg.place !== undefined && !seg.isOff).pop()?.place ?? null;
}

const hullOf = ({ at, cut }: { readonly at: number; readonly cut: readonly Range[] }): Range => (cut.length > 0 ? [cut[0][0], cut[cut.length - 1][1]] : [at, at]);

/** Whether what this step wrote has no place: others wrote where it did, or what it wrote in is gone. */
function isTextLost(world: World, segs: readonly Seg[], change: Extract<Change, { readonly do: 'text' }>): boolean {
  const { at, cut, add } = change;
  const hull = hullOf(change);
  if (add.length === 0) {
    // Of a word it took out, no part that came back is left standing.
    return shownIn(segs, hull).length > 0 && !isSame(besideOf(segs, hull, add), change.beside);
  }
  if (!isFieldShown(world, ownerOf(segs, at))) return true;
  return !isSame(shownIn(segs, hull), cut) || !isSame(besideOf(segs, hull, add), change.beside);
}

/**
 * The place in `now` with the fewest of `among` on another side than they were of `index`, `strays` last; of those alike,
 * right after the nearest before it.
 */
function slotIn(now: readonly string[], among: readonly string[], index: number, strays: ReadonlySet<string>): number {
  let head = 0;
  while (head < now.length && head < among.length && now[head] === among[head]) head += 1;
  if (index <= head) return index;
  const { from, to, end } = middleOf(among, now);
  if (index > to) return now.length - among.length + index;
  const places = new Map(among.slice(from, to).map((key, i) => [key, from + i]));
  const middle = now.slice(from, end);
  let [near, beside, wrong] = [-1, 0, 0];
  /** What passing each says against the place after it. */
  const steps = middle.map((key, i) => {
    const place = places.get(key);
    if (place === undefined) return 0;
    const weight = strays.has(key) ? 1 : middle.length + 1;
    if (place > index - 1) return weight;
    if (place > near) [near, beside] = [place, i + 1];
    return -weight;
  });
  const counts = [0, ...steps.map(step => (wrong += step))];
  const least = Math.min(...counts);
  return from + (counts[beside] === least ? beside : counts.indexOf(least));
}

/** Puts `key` where `spot` says, by all it stood among: one of them that moved away does not take it along. */
function putIn(world: World, key: string, { parent, list, among, index }: Spot): void {
  const holder = world.nodes.get(parent)!;
  const now = (holder.kids[list] ?? []).filter(kid => kid !== key);
  const own = among.indexOf(key);
  const at = own < 0 ? slotIn(now, among, index, world.strays) : slotIn(now, among.filter(kid => kid !== key), index - (own < index ? 1 : 0), world.strays);
  world.nodes.set(parent, { ...holder, kids: { ...holder.kids, [list]: [...now.slice(0, at), key, ...now.slice(at)] } });
}

const holds = (world: World, key: string, within: string | null): boolean => within !== null && (within === key || holds(world, key, world.nodes.get(within)?.parent ?? null));

/** `lost` when it is on and has no place; `idle` when it changes nothing. A step that does not count still leaves its places. */
export function play(world: World, change: Change, isOn: boolean): 'done' | 'idle' | 'lost' {
  switch (change.do) {
    case 'text': {
      const segs = textOf(world, change.text);
      const isLost = isOn && isTextLost(world, segs, change);
      const isDone = isOn && !isLost;
      const cut = isDone ? change.cut.reduce((now, range) => changeRange(now, range, seg => ({ ...seg, isOff: true })), segs) : segs;
      const [head, tail] = cutAt(cut, change.at);
      world.texts.set(change.text, glued(head, change.add.map(seg => (isDone ? seg : { ...seg, isOff: true })), tail));
      for (const { place } of change.add) if (place !== undefined) world.fields.set(place, change.text);
      if (isLost) return 'lost';
      if (!isDone || (change.add.length === 0 && change.cut.every(range => shownIn(segs, range).length === 0))) return 'idle';
      touchText(world, change.text);
      return 'done';
    }

    case 'mark': {
      const segs = textOf(world, change.text);
      if (!isOn || shownIn(segs, change.range).length === 0) return 'idle';
      world.texts.set(change.text, changeRange(segs, change.range, seg => (seg.inline && 'text' in seg.inline ? { ...seg, inline: withFields(seg.inline as unknown as Raw, change.marks) as unknown as Inline } : seg)));
      touchText(world, change.text);
      return 'done';
    }

    case 'join': {
      const { place, into } = change;
      for (const field of [place, into]) textOf(world, field);
      if (change.from !== undefined && world.into.get(place) !== change.from) return 'idle';
      if (!isOn || !pieceOf(world, place) || !isFieldShown(world, place) || holderOf(world, into) === place || world.into.get(place) === into) return 'idle';
      // The block a split makes comes only after its text.
      if (!pieceOf(world, into) || (nodeOf(world, keyOfField(into)) && !isFieldShown(world, into))) return 'lost';
      touchText(world, world.fields.get(place)!);
      const from = world.into.get(place);
      if (from !== undefined) world.tails.set(from, world.tails.get(from)!.filter(tail => tail !== place));
      const key = keyOfField(place);
      touch(world, key);
      world.nodes.set(key, { ...world.nodes.get(key)!, isHere: false });
      world.into.set(place, into);
      world.tails.set(into, [...(world.tails.get(into) ?? []), place]);
      touchText(world, world.fields.get(place)!);
      return 'done';
    }

    case 'insert': {
      const { lines, spot } = change;
      const { parent, list, index } = spot;
      const holder = nodeOf(world, parent);
      const kids = holder?.kids[list] ?? [];
      const keys = lines.map(line => String(line.id));
      const together = kids === spot.among || (kids.length === spot.among.length && kids.every((key, i) => key === spot.among[i]));
      if (holder && together) {
        const next = [...kids.slice(0, index), ...keys, ...kids.slice(index)];
        world.nodes.set(parent, { ...holder, kids: { ...holder.kids, [list]: next } });
      }
      const lost = isOn && !isShown(world, parent);
      const isHere = isOn && !lost;
      let among = spot.among;
      lines.forEach((line, i) => {
        const key = keys[i];
        const { raw, texts } = partsOf(line);
        world.nodes.set(key, { raw, parent, list, isHere, kids: {} });
        // An earlier move may have been undone. Replay each place as it stood then.
        if (holder && !together) {
          putIn(world, key, { parent, list, among, index: index + i });
          among = [...among.slice(0, index + i), key, ...among.slice(index + i)];
        }
        for (const [field, runs] of texts) startField(world, fieldOf(key, field), runs, !isHere);
        if (isHere) touch(world, key);
      });
      return lost ? 'lost' : isHere ? 'done' : 'idle';
    }

    case 'add': {
      const { key, raw, texts } = change;
      const seated = texts.filter(([place]) => world.fields.has(place));
      let { spot } = change;
      nodeOf(world, spot.parent);
      const isLost = isOn && (!isShown(world, spot.parent) || seated.some(([place]) => !pieceOf(world, place)));
      const isDone = isOn && !isLost;
      if (isDone && change.isSplit) {
        // It follows the block its text was cut from, wherever that is.
        const { segs, range } = pieceOf(world, seated[0][0])!;
        const from = keyOfField(holderOf(world, ownerOf(segs, range[0] - 1) ?? ''));
        const { parent = null, list = '' } = world.nodes.get(from) ?? {};
        const among = parent === null ? [] : world.nodes.get(parent)!.kids[list];
        if (parent !== null && list === spot.list) spot = { parent, list, among, index: among.indexOf(from) + 1 };
      }
      world.nodes.set(key, { raw, parent: spot.parent, list: spot.list, isHere: isDone, kids: {} });
      if (world.nodes.has(spot.parent)) putIn(world, key, spot);
      for (const [place, runs] of texts) if (!world.fields.has(place)) startField(world, place, runs, !isDone);
      if (isDone) touch(world, key);
      return isLost ? 'lost' : isDone ? 'done' : 'idle';
    }

    case 'remove': {
      if (!isOn) return 'idle';
      // Words it took that stand in another block now have not gone with it.
      if (!isShown(world, change.key)) return change.texts.some(([text, range]) => shownIn(textOf(world, text), range).length > 0) ? 'lost' : 'idle';
      const saw = new Map(change.saw);
      // Taking more than it saw would take what someone wrote there.
      if (contentOf(world, change.key).some(([name, value]) => !isSame(value, saw.get(name)))) return 'lost';
      touch(world, change.key);
      world.nodes.set(change.key, { ...world.nodes.get(change.key)!, isHere: false });
      return 'done';
    }

    case 'move': {
      const { key, spot } = change;
      if (!isOn || !isShown(world, key) || !isShown(world, spot.parent) || holds(world, key, spot.parent)) {
        world.strays.add(key);
        return 'idle';
      }
      world.strays.delete(key);
      touch(world, key);
      const node = world.nodes.get(key)!;
      const from = world.nodes.get(node.parent!)!;
      world.nodes.set(node.parent!, { ...from, kids: { ...from.kids, [node.list]: from.kids[node.list].filter(kid => kid !== key) } });
      world.nodes.set(key, { ...node, parent: spot.parent, list: spot.list });
      putIn(world, key, spot);
      touch(world, key);
      return 'done';
    }

    case 'set': {
      if (!isOn) return 'idle';
      const { key, name, sub } = change;
      if (!isShown(world, key)) return 'lost';
      const node = world.nodes.get(key)!;
      const holderIn = (raw: Raw) => (sub === undefined ? raw : ((raw[name] ?? {}) as Raw));
      const raw = node.raw.version === change.was.version ? node.raw : currentFields(node.raw, world.registry);
      if (raw.version !== change.was.version) return 'lost';
      const holder = holderIn(raw);
      const [now, was, value] = [holder, holderIn(change.was), holderIn(change.next)].map(fields => fields[sub ?? name]);
      if (isSame(now, value)) return 'idle';
      if (!isSame(now, was)) return 'lost';
      const like = Object.keys(holderIn(change.next)).filter(field => field in holder || field === (sub ?? name));
      // In the order the step had them, so a redo saves the same text.
      const fields = withFields({ ...Object.fromEntries(like.map(field => [field, holder[field]])), ...holder }, { [sub ?? name]: value });
      world.nodes.set(key, { ...node, raw: sub === undefined ? fields : { ...raw, [name]: fields } });
      touch(world, key);
      return 'done';
    }
  }
}

/** `value` with `fields`, without those that are undefined. */
function withFields(value: Raw, fields: Raw): Raw {
  const out = { ...value, ...fields };
  for (const [name, field] of Object.entries(fields)) if (field === undefined) delete out[name];
  return out;
}

/** The block, item, row or column a move of `changes` brings or puts something beside that does not show, by the place of the move. */
export function adriftOf(world: World, changes: readonly Change[]): ReadonlyMap<number, string> {
  return new Map(changes.flatMap((change, i) => {
    if (change.do !== 'move') return [];
    const { key, spot } = change;
    const missing = [key, spot.parent, ...(spot.index > 0 ? [spot.among[spot.index - 1]] : [])].find(other => !isShown(world, other));
    return missing === undefined ? [] : [[i, String(world.nodes.get(missing)?.raw.id ?? missing)] as const];
  }));
}

const isBlockMove = (change: Change): change is Extract<Change, { readonly do: 'move' }> => change.do === 'move' && change.spot.list === 'blocks';

/** The blocks `changes` moved. */
export const movedBy = (world: World, changes: readonly Change[]): readonly string[] => changes.filter(isBlockMove).map(({ key }) => String(nodeOf(world, key)?.raw.id));

/** The blocks `changes` put where they are, but for the rest of one cut in two, which goes where that goes. */
export const putBy = (world: World, changes: readonly Change[]): readonly string[] =>
  [...movedBy(world, changes), ...changes.flatMap(change => {
    if (change.do === 'insert' && change.spot.list === 'blocks') return change.lines.map(line => String(line.id));
    return change.do === 'add' && change.spot.list === 'blocks' && !change.isSplit ? [String(change.raw.id)] : [];
  })];

// ---------------------------------------------------------------------------
// Reading what a step did
// ---------------------------------------------------------------------------

/** The places in `values` of the longest run that only rises: what need not move. */
function risingOf(values: readonly (number | undefined)[]): ReadonlySet<number> {
  const ends: number[] = [];
  const before: number[] = [];
  values.forEach((value, i) => {
    if (value === undefined) return;
    let [low, high] = [0, ends.length];
    while (low < high) {
      const mid = (low + high) >> 1;
      if (values[ends[mid]]! < value) low = mid + 1;
      else high = mid;
    }
    before[i] = low > 0 ? ends[low - 1] : -1;
    ends[low] = i;
  });
  const out = new Set<number>();
  for (let i = ends.length > 0 ? ends[ends.length - 1] : -1; i >= 0; i = before[i]) out.add(i);
  return out;
}

/** What lies between the items `was` and `next` begin and end with: `from`–`to` in the one, `from`–`end` in the other. */
export function middleOf<T>(was: readonly T[], next: readonly T[]): { readonly from: number; readonly to: number; readonly end: number } {
  let [from, to, end] = [0, was.length, next.length];
  while (from < to && from < end && was[from] === next[from]) from += 1;
  while (to > from && end > from && was[to - 1] === next[end - 1]) [to, end] = [to - 1, end - 1];
  return { from, to, end };
}

const kindOf = (raw: Raw, list: string): string => (raw.type === 'heading' || list === 'items' ? 'paragraph' : String(raw.type ?? list));

/** The one text of a block, by the id of what holds it. */
function onlyText(block: Raw | undefined): readonly [id: string, field: string] | null {
  if (!block) return null;
  if (block.type === 'code') return [String(block.id), 'code'];
  if (Array.isArray(block.runs)) return [String(block.id), 'runs'];
  const within = (block.items ?? block.blocks) as readonly Raw[] | undefined;
  return within?.length === 1 ? onlyText(within[0]) : null;
}

/** `next` after `last`, as typing goes on with a step; text typed on is one with what is before it. */
export function joinChanges(last: readonly Change[], next: readonly Change[]): readonly Change[] {
  const [a, b] = [last[last.length - 1], next[0]];
  if (next.length !== 1 || a?.do !== 'text' || b.do !== 'text' || a.text !== b.text || b.cut.length > 0 || a.add.length !== 1 || b.add.length !== 1 || b.at !== a.at + a.add[0].n) return [...last, ...next];
  const add = glued(a.add, b.add);
  return add.length > 1 ? [...last, b] : [...last.slice(0, -1), { ...a, add, beside: [a.beside[0], b.beside[1] < 0 ? -1 : b.beside[1] - a.add[0].n] }];
}

/** For each column of `next`, the one of `was` it is; -1 where neither its heading nor its values say so for certain. */
export function columnsWere(was: Raw, next: Raw): readonly number[] {
  const rowsOf = (table: Raw) => (table.rows as readonly Raw[]).map(row => ({ id: row.id, cells: cellsOf(row).map(cell => plainText(cell.runs)) }));
  const [old, now] = [rowsOf(was), rowsOf(next)];
  const shared = old.flatMap(row => now.filter(other => other.id === row.id).map(other => [row.cells, other.cells] as const));
  const out = now[0]?.cells.map(() => -1) ?? [];
  const isLeft = (j: number) => !out.includes(j);
  const left = () => (old[0]?.cells ?? []).map((_, j) => j).filter(isLeft);
  const tell = (isKin: (j: number, i: number) => boolean) => {
    const found = out.map((was, i) => (was < 0 ? left().filter(j => isKin(j, i)) : []));
    found.forEach((own, i) => {
      if (own.length === 1 && found.every((others, k) => k === i || !others.includes(own[0]))) out[i] = own[0];
    });
  };
  // A replacement can give a whole new column the same values as a missing one.
  if (was.headerRow && next.headerRow) tell((j, i) => old[0].cells[j] !== '' && old[0].cells[j] === now[0].cells[i]);
  tell((j, i) => (!was.headerRow || !next.headerRow || old[0].cells[j] === now[0].cells[i])
    && shared.some(([a]) => a[j] !== '') && shared.every(([a, b]) => a[j] === b[i]));
  return out;
}

/** What `step` did to `world`, which it is played on as it is read. */
export function changesOf(world: World, step: Step, options?: CheckOptions): readonly Change[] {
  const { registry } = world;
  const out: Change[] = [];
  const emit = (change: Change): void => {
    out.push(change);
    play(world, change, true);
  };
  /** Keys taken for blocks whose text is there already, with the block it was cut from; the block itself follows. */
  const seated = new Map<string, { readonly key: string; readonly from?: string }>();

  const remove = (key: string): void => {
    const saw = contentOf(world, key);
    emit({ do: 'remove', key, saw, texts: saw.flatMap(([place]) => (place.includes('/') ? piecesOf(world, place) : [])).map(({ text, range }) => [text, range]) });
  };
  const spotAfter = (parent: string, list: string, left: string | null): Spot => {
    const among = world.nodes.get(parent)!.kids[list] ?? [];
    return { parent, list, among, index: left === null ? 0 : among.indexOf(left) + 1 };
  };

  const write = (place: string, from: number, to: number, insert: readonly Inline[]): void => {
    textOf(world, place);
    const pieces = piecesOf(world, place);
    const cuts = rangesIn(pieces, from, to);
    const add = segsOf(insert, WRITTEN, writtenSoFar);
    writtenSoFar += sizeOf(add);
    const { index, at } = spotIn(pieces, from);
    const last = cuts[cuts.length - 1] ?? { piece: pieces[index], ranges: [] };
    for (const { piece, ranges } of [...cuts.slice(0, -1), last]) {
      const spot = { at: ranges[ranges.length - 1]?.[1] ?? at, cut: ranges };
      const own = piece === last.piece ? add : [];
      emit({ do: 'text', text: piece.text, ...spot, add: own, beside: besideOf(world.texts.get(piece.text)!, hullOf(spot), own) });
    }
  };
  // Replace All often makes the same word change in many fields.
  let last: { before: string; after: string; diff: ReturnType<typeof diffWords> } | undefined;
  const compare = (before: string, after: string) => {
    if (!last || last.before !== before || last.after !== after) last = { before, after, diff: diffWords(before, after) };
    return last.diff;
  };
  /** Over `from`–`to` alone, `insert` in place of what is there. */
  const reword = (place: string, from: number, to: number, insert: readonly Inline[]): void => {
    textOf(world, place);
    const was = splitInlinesAt(splitInlinesAt(readField(world, place), to)[0], from)[1];
    const { words, marks } = rewordingOf(was, insert, compare);
    for (const word of [...words].reverse()) write(place, from + word.from, from + word.to, word.insert);
    for (const mark of marks) setMarks(place, from + mark.from, from + mark.to, mark.marks);
  };
  const setMarks = (place: string, from: number, to: number, marks: Raw): void => {
    for (const { piece, ranges } of rangesIn(piecesOf(world, place), from, to)) {
      const [start, end] = hullOf({ at: 0, cut: ranges });
      // Only what reads otherwise by it is its work.
      const parts: { readonly range: Range; readonly marks: Raw }[] = [];
      let at = 0;
      for (const { n, inline, isOff } of world.texts.get(piece.text)!) {
        const [a, b] = [Math.max(start, at), Math.min(end, at + n)];
        at += n;
        if (a >= b || isOff || !inline || !('text' in inline)) continue;
        const own = Object.fromEntries(Object.entries(marks).filter(([name, value]) => !isSame((inline as unknown as Raw)[name], value)));
        const last = parts[parts.length - 1];
        if (last && isSame(Object.entries(last.marks), Object.entries(own))) parts[parts.length - 1] = { ...last, range: [last.range[0], b] };
        else parts.push({ range: [a, b], marks: own });
      }
      for (const part of parts) if (Object.keys(part.marks).length > 0) emit({ do: 'mark', text: piece.text, ...part });
    }
  };

  const setFields = (key: string, next: Raw): void => {
    const stored = nodeOf(world, key)!.raw;
    const spec = typeof next.type === 'string' && next.type.startsWith('x-') && registry.blocks.get(next.type);
    // Compare what was shown. Only a surviving edit writes the new version and its fallback.
    const current = spec && spec.version === next.version;
    const raw = current ? currentFields(stored, registry) : stored;
    for (const name of Object.keys({ ...raw, ...next })) {
      if ((current && name === 'fallback') || isSame(raw[name], next[name])) continue;
      const [was, value] = [raw[name], next[name]];
      if (!RECORDS.includes(name) || !isRecord(was) || !isRecord(value)) emit({ do: 'set', key, name, was: raw, next });
      else for (const sub of Object.keys({ ...was, ...value })) if (!isSame(was[sub], value[sub])) emit({ do: 'set', key, name, sub, was: raw, next });
    }
  };

  const followTexts = (wanted: ReadonlyMap<string, readonly Inline[]>): void => {
    for (const [place, runs] of wanted) {
      const was = readField(world, place);
      if (!isSame(was, runs)) reword(place, 0, lengthOf(was), runs);
    }
  };

  /** Turns the draft into `after`, block by block; with `isWhole`, tables came as new ones, their columns in any order. */
  const follow = (after: JinshuDocument, isWhole = false): void => {
    const { raw, texts } = partsOf(after as unknown as Raw);
    setFields(ROOT, raw);
    followTexts(new Map([[fieldOf(ROOT, 'title'), []], ...texts.map(([field, runs]) => [fieldOf(ROOT, field), runs] as const)]));
    const shown = shownKids(world, ROOT, 'blocks');
    const { from, to, end } = middleOf(shown.map(key => madeOf(world, key)), after.blocks);
    if (from === to && from === end) return;
    const blocks = after.blocks.slice(from, end);
    const next = new Map(blocks.map(block => [block.id, block]));
    const tops = new Map<string, string>();
    const still = new Set<string>();
    for (const key of shown.slice(from, to)) {
      const block = madeOf(world, key);
      const same = next.get(block.id);
      // An emptied one shows nothing, so that it is missing in `after` says nothing.
      if (!same && !hasContent(block as unknown as Raw)) continue;
      tops.set(block.id, key);
      if (!same || !isSame(block, same)) continue;
      still.add(key);
      world.made.set(key, same);
    }
    /** What is in the blocks that change, and not found in `after` yet. */
    const left = new Map<string, string>();
    const collect = (key: string): void => {
      const node = nodeOf(world, key)!;
      left.set(String(node.raw.id), key);
      for (const name of LISTS) for (const kid of shownKids(world, key, name)) collect(kid);
    };
    for (const key of tops.values()) if (!still.has(key)) collect(key);

    const followList = (parent: string, list: string, children: readonly Raw[], had = shownKids(world, parent, list), first: string | null = null): void => {
      const keys = children.map(child => {
        const id = String(child.id);
        const top = list === 'blocks' && parent === ROOT ? tops.get(id) : undefined;
        if (top !== undefined && still.has(top)) return top;
        const key = left.get(id);
        const node = key === undefined ? undefined : world.nodes.get(key);
        if (!node || seated.has(id) || kindOf(node.raw, node.list) !== kindOf(child, list)) return undefined;
        if (node.raw.version !== child.version && currentFields(node.raw, registry).version !== child.version) return undefined;
        left.delete(id);
        return key;
      });
      const places = new Map(had.map((key, i) => [key, i]));
      const stays = risingOf(keys.map(key => (key === undefined ? undefined : places.get(key))));
      let before = first;
      // Fresh lines inserted together share one copy of their neighbors.
      const fresh = (i: number): boolean => {
        const child = children[i];
        if (keys[i] !== undefined || !(child.type === 'paragraph' || (list === 'items' && !child.blocks))) return false;
        const id = String(child.id);
        return !seated.has(id) && !world.nodes.has(id) && !world.made.has(id) && !startBlock(world, id);
      };
      for (let i = 0; i < children.length; i++) {
        const child = children[i];
        let end = i;
        while (end < children.length && fresh(end)) end++;
        if (end > i + 1) {
          emit({ do: 'insert', spot: spotAfter(parent, list, before), lines: children.slice(i, end) });
          before = String(children[end - 1].id);
          i = end - 1;
          continue;
        }
        let key = keys[i];
        if (key === undefined) {
          const id = String(child.id);
          const own = seated.get(id);
          seated.delete(id);
          key = own?.key ?? freshKey(world, id);
          const { raw: fields, texts } = partsOf(child);
          emit({ do: 'add', key, spot: spotAfter(parent, list, before), raw: fields, texts: texts.map(([field, runs]) => [fieldOf(key!, field), runs]), ...(own?.from !== undefined && own.from === before ? { isSplit: true } : {}) });
        } else if (!stays.has(i)) emit({ do: 'move', key, spot: spotAfter(parent, list, before) });
        if (!still.has(key)) followNode(key, child);
        before = key;
      }
    };

    const followNode = (key: string, value: Raw): void => {
      const { raw: fields, texts, lists, cols } = partsOf(value);
      setFields(key, fields);
      const node = world.nodes.get(key)!;
      if (value.type === 'table') {
        const had = shownKids(world, key, 'cols');
        const were = isWhole ? columnsWere(putTogether(world, key), value) : cols.map((_, i) => (i < had.length ? i : -1));
        const stays = risingOf(were.map(j => (j < 0 ? undefined : j)));
        let before: string | null = null;
        cols.forEach((col, i) => {
          const own = had[were[i]] ?? freshKey(world, `${key}|${i}`);
          if (were[i] < 0) emit({ do: 'add', key: own, spot: spotAfter(key, 'cols', before), raw: col, texts: [] });
          else if (!stays.has(i)) emit({ do: 'move', key: own, spot: spotAfter(key, 'cols', before) });
          setFields(own, col);
          before = own;
        });
        had.forEach((col, j) => !were.includes(j) && remove(col));
      }
      const wanted = new Map(texts.map(([field, runs]) => [fieldOf(key, field), runs]));
      if (node.list === 'rows') shownKids(world, node.parent!, 'cols').forEach((col, i) => wanted.set(fieldOf(key, col), cellsOf(value)[i]?.runs ?? []));
      else for (const field of TEXTS) if (world.fields.has(fieldOf(key, field)) && !wanted.has(fieldOf(key, field))) wanted.set(fieldOf(key, field), []);
      followTexts(wanted);
      const children = new Map(lists);
      for (const name of new Set([...children.keys(), ...LISTS.filter(list => node.kids[list])])) followList(key, name, children.get(name) ?? []);
    };

    followList(ROOT, 'blocks', blocks as unknown as readonly Raw[], shown.slice(from, to), shown[from - 1] ?? null);
    for (const key of left.values()) if (isShown(world, key)) remove(key);
    for (const block of blocks) {
      const key = keyOf(world, block.id);
      if (key !== undefined && !still.has(key) && world.nodes.get(key)!.parent === ROOT && isSame(madeOf(world, key), block)) world.made.set(key, block);
    }
  };

  /**
   * Starts the field of a block to come after `offset` units of `place`, in the text it takes over. With `isInstead` it
   * stands in for that field.
   */
  const startAt = (place: string, offset: number, [id, field]: readonly [string, string], isInstead = false): void => {
    const pieces = piecesOf(world, place);
    if (pieces.length === 0) return;
    const { index, at } = spotIn(pieces, offset);
    const key = freshKey(world, id);
    const own = fieldOf(key, field);
    // One that takes over no words is a new line like any other.
    seated.set(id, { key, ...(isInstead || offset >= lengthOf(readField(world, place)) ? {} : { from: keyOfField(holderOf(world, place)) }) });
    emit({ do: 'text', text: pieces[index].text, at, cut: isInstead ? [[at - 1, at]] : [], add: [{ n: 1, place: own }], beside: [-1, -1] });
    // What was merged after that place goes on after the new one.
    const before = pieces.slice(0, index + 1).map(piece => piece.place);
    for (const { place: tail } of pieces.slice(index + 1)) {
      const from = world.into.get(tail);
      if (from !== undefined && before.includes(from)) emit({ do: 'join', place: tail, into: own, from });
    }
  };

  let waiting: AnyJinshuOp[] = [];
  const isWholeIn = (ops: readonly AnyJinshuOp[]) => ops.some(op => op.op === 'replace' || op.op === 'rewrite');
  /** The fields written in, each as the step names it. */
  const written = new Map<string, TextTarget>();
  const replayed = (ops: readonly AnyJinshuOp[]): JinshuDocument => replayOps(docOf(world), ops, { ...options, registry }).doc;
  const settle = (): void => {
    if (waiting.length > 0) follow(replayed(waiting), isWholeIn(waiting));
    waiting = [];
  };
  /** The fields that read otherwise after the step, by the id of what holds them. */
  const linesIn = (doc: JinshuDocument, other: JinshuDocument): Map<string, readonly Inline[]> => {
    const lines = new Map<string, readonly Inline[]>();
    const walk = (value: Raw): void => {
      if (Array.isArray(value.runs) && kindOf(value, value.type === undefined ? 'items' : '') === 'paragraph') lines.set(String(value.id), value.runs);
      for (const name of LISTS) if (name !== 'rows' && Array.isArray(value[name])) (value[name] as readonly Raw[]).forEach(walk);
    };
    const { from, to, end } = middleOf(doc.blocks, other.blocks);
    const same = new Set(other.blocks.slice(from, end));
    for (const block of doc.blocks.slice(from, to)) if (!same.has(block)) walk(block as unknown as Raw);
    return lines;
  };
  /** A line cut in two, or put at the end of another, with ops that only write: its words are the same ones. */
  const carryLines = (): boolean => {
    if (step.ops.length === 0 || !step.ops.some(op => op.op === 'insert' || op.op === 'delete' || op.op === 'replace')) return false;
    const [was, now] = [linesIn(step.beforeDoc, step.afterDoc), linesIn(step.afterDoc, step.beforeDoc)];
    const endsWith = (runs: readonly Inline[], tail: readonly Inline[]) => {
      const at = inlineLength(runs) - inlineLength(tail);
      return at >= 0 && isSame(normalizeInlines(splitInlinesAt(runs, at)[1]), normalizeInlines(tail));
    };
    for (const [ids, others] of [[was, now], [now, was]] as const) {
      for (const [other, tail] of others) {
        if (ids.has(other) || tail.length === 0 || LISTS.some(name => nodeOf(world, keyOf(world, other) ?? '')?.kids[name]?.length)) continue;
        const [id, whole] = [...ids].find(([line, runs]) => others.has(line) && endsWith(runs, tail) && !endsWith(others.get(line)!, tail)) ?? [];
        const [key, own] = [id === undefined ? undefined : keyOf(world, id), keyOf(world, other)];
        if (key === undefined) continue;
        if (ids === was) {
          startAt(fieldOf(key, 'runs'), inlineLength(whole!) - inlineLength(tail), [other, 'runs']);
        } else if (own !== undefined) emit({ do: 'join', place: fieldOf(own, 'runs'), into: fieldOf(key, 'runs') });
        return true;
      }
    }
    return false;
  };
  for (const op of carryLines() ? [] : step.ops) {
    if (op.op === 'text' || op.op === 'mark') {
      settle();
      const place = fieldAt(world, op.target);
      if (place === undefined || op.to > lengthOf(readField(world, place))) continue;
      written.set(place, op.target);
      if (op.op === 'text') reword(place, op.from, op.to, op.insert);
      else if (op.to > op.from) setMarks(place, op.from, op.to, { ...op.add, ...Object.fromEntries((op.remove ?? []).map(name => [name, undefined])) });
      continue;
    }
    if (op.op !== 'split' && op.op !== 'merge' && op.op !== 'set-type' && op.op !== 'table-column') {
      waiting.push(op);
      continue;
    }
    settle();
    const key = keyOf(world, op.id);
    if (key === undefined) continue;
    const after = op === step.ops[step.ops.length - 1] ? step.afterDoc : replayed([op]);
    if (op.op === 'split') {
      startAt(fieldOf(key, 'runs'), op.at, [op.newId, 'runs']);
    } else if (op.op === 'merge') {
      const node = world.nodes.get(key)!;
      const siblings = shownKids(world, node.parent!, node.list);
      const into = siblings[siblings.indexOf(key) - 1];
      if (into !== undefined) emit({ do: 'join', place: fieldOf(key, 'runs'), into: fieldOf(into, 'runs') });
    } else if (op.op === 'set-type') {
      const [was, next] = [putTogether(world, key), blockIn(after, op.id)];
      const [from, to] = [onlyText(was), onlyText(next)];
      const holder = from && to && !isSame(from, to) ? keyOf(world, from[0]) : undefined;
      if (from && to && holder !== undefined) startAt(fieldOf(holder, from[1]), 0, to, true);
    } else if (op.action === 'insert') {
      const cols = shownKids(world, key, 'cols');
      emit({ do: 'add', key: freshKey(world, `${key}|${cols.length}`), spot: spotAfter(key, 'cols', cols[op.index - 1] ?? null), raw: { align: undefined, width: undefined }, texts: [] });
    } else {
      const cols = shownKids(world, key, 'cols');
      const col = cols[op.index];
      if (col !== undefined && op.action === 'delete') remove(col);
      else if (col !== undefined) {
        const left = cols.filter(other => other !== col)[(op.action === 'move' ? op.toIndex : 0) - 1] ?? null;
        if (left !== (cols[op.index - 1] ?? null)) emit({ do: 'move', key: col, spot: spotAfter(key, 'cols', left) });
      }
    }
    follow(after);
  }
  const { ops, afterDoc } = step;
  if (ops.length > 0 && ops.every(op => op.op === 'text' || op.op === 'mark') && [...written].every(([place, { blockId, field }]) => isSame(shownRuns(world, place), inlinesAt(afterDoc, blockId, field)))) {
    // Nothing else can have changed, so the rest of a long document is not looked at.
    for (const [place, { blockId }] of written) {
      let top = keyOfField(place);
      for (let up = world.nodes.get(top)!.parent; up !== null && up !== ROOT; up = world.nodes.get(top)!.parent) top = up;
      world.made.set(top, indexOf(afterDoc).blockOf(blockId)!);
    }
  } else follow(afterDoc, ops.length === 0 || isWholeIn(ops));
  return out;
}

// ---------------------------------------------------------------------------
// Letting go of old steps
// ---------------------------------------------------------------------------

/** `at` in a text without the units `gone`. */
const without = (gone: readonly Range[], at: number): number => gone.reduce((left, [from, to]) => left - Math.max(0, Math.min(to, at) - from), at);

/**
 * Takes out of `base` what is off there: no step after it can bring that back. The places of the steps since, in
 * `later`, move along, as do `live`, which has them all, and the places it answers for.
 */
export function dropGone(base: World, live: World, dropped: readonly Change[], later: readonly { changes: readonly Change[] }[]): (place: Place) => Place {
  const goneIn = new Map<string, readonly Range[]>();
  for (const text of new Set(dropped.flatMap(change => (change.do === 'text' ? [change.text] : [])))) {
    let gone: readonly Range[] = [];
    let at = 0;
    for (const { n, isOff, place } of base.texts.get(text) ?? []) {
      if (isOff && place === undefined) gone = [...gone, [at, at + n]];
      at += n;
    }
    if (gone.length === 0) continue;
    const drop = (world: World) => {
      let segs = world.texts.get(text)!;
      for (const [from, to] of [...gone].reverse()) segs = glued(cutAt(segs, from)[0], cutAt(segs, to)[1]);
      world.texts.set(text, segs);
    };
    drop(base);
    const moved = ([from, to]: Range): Range => [without(gone, from), without(gone, to)];
    for (const step of later) {
      step.changes = step.changes.map((change): Change => {
        if (change.do === 'remove') return change.texts.some(([own]) => own === text) ? { ...change, texts: change.texts.map(([own, range]) => [own, own === text ? moved(range) : range]) } : change;
        if ((change.do !== 'text' && change.do !== 'mark') || change.text !== text) return change;
        if (change.do === 'mark') return { ...change, range: moved(change.range) };
        const cut = change.cut.map(moved).reduce<readonly Range[]>((all, [from, to]) => (all.length > 0 && all[all.length - 1][1] === from ? [...all.slice(0, -1), [all[all.length - 1][0], to]] : [...all, [from, to]]), []);
        const [before, after] = change.beside.map(letter => (letter < 0 ? -1 : without(gone, letter)));
        const next: Change = { ...change, at: without(gone, change.at), cut, beside: [before, after] };
        const n = sizeOf(change.add);
        gone = n === 0 ? gone : gone.flatMap(([from, to]): Range[] => (to <= change.at ? [[from, to]] : from >= change.at ? [[from + n, to + n]] : [[from, change.at], [change.at + n, to + n]]));
        return next;
      });
    }
    drop(live);
    goneIn.set(text, gone);
  }
  if (goneIn.size === 0) return place => place;
  const moved = (point: Point): Point => {
    const gone = goneIn.get(point.text);
    return gone ? { ...point, at: without(gone, point.at) } : point;
  };
  return ({ from, to }) => ({ from: moved(from), to: moved(to) });
}

/** The block called `id`, wherever it is. */
function blockIn(doc: JinshuDocument, id: string): Raw | undefined {
  const find = (value: unknown): Raw | undefined => {
    if (Array.isArray(value)) return value.map(find).find(found => found !== undefined);
    if (!isRecord(value)) return undefined;
    return value.id === id ? value : LISTS.map(name => find(value[name])).find(found => found !== undefined);
  };
  return find(indexOf(doc).blockOf(id));
}
