import { keepSound } from '../schema/sound';
import { CHANGE_FRAME, clip, firstOf, isLong, shape, shapeOf, type Screen, type Shape } from '../internal/cost';
import { topLevelBlockId } from '../internal/topOwners';
import { diffDocuments } from '../schema/diff';
import { applyOps, inlinesAt } from '../schema/ops';
import { madeOn, rewordingIn } from '../schema/suggestions';
import type { AnyJinshuOp, Inline, JinshuBlock, JinshuDocument, JinshuFormat, SuggestedChange, Suggestion } from '../schema/types';
import type { ChangeEntry } from '../JinshuDiff/DiffEntry';

interface OpParts {
  readonly id?: unknown;
  readonly into?: unknown;
  readonly blocks?: unknown;
  readonly at?: unknown;
  readonly to?: unknown;
  readonly target?: { readonly blockId?: unknown };
}
const isId = (id: unknown): id is string => typeof id === 'string';
/** The ids an op works on. */
const worksOn = ({ id, target }: OpParts) => [id, target?.blockId].filter(isId);
/** The ids an op puts something beside or in. */
const placesOf = ({ at, to }: OpParts) => [at, to].flatMap(place => (place && typeof place === 'object' ? Object.values(place) : [])).filter(isId);

/** Blocks of one change shown at first, and about how many nodes of them; the rest is a press away. */
export const FIRST_BLOCKS = 5;
export const FIRST_ROOM = 600;
/** From this many changes on, only those near the screen are built. */
const MANY_CHANGES = 8;

/** What a change takes to draw, from its ops: working out the change itself is left until it is near the screen. */
function shapeOfOps(ops: readonly AnyJinshuOp[], doc: JinshuDocument | null, screen: Screen, isOpen: boolean): Shape {
  const rows: Shape[] = [];
  let hidden = 0;
  const add = (block: JinshuBlock) => {
    const all = shapeOf(block, screen);
    const first = shapeOf(clip(block, FIRST_ROOM / 2, screen)?.block ?? block, screen);
    if (isOpen || rows.length < 2 * FIRST_BLOCKS) rows.push(shape({ ...CHANGE_FRAME, px: 12 }, { rows: [isOpen ? all : first], hidden: isOpen ? 0 : all.all.nodes - first.all.nodes }));
    else hidden += CHANGE_FRAME.nodes + all.all.nodes;
  };
  for (const op of ops) {
    const parts = op as OpParts & { readonly markup?: unknown };
    let was: JinshuBlock | undefined;
    for (const id of worksOn(parts)) {
      const top = doc && topLevelBlockId(doc, id);
      const block = top ? doc.blocks[indexIn(doc).get(top) ?? -1] : undefined;
      if (block) add((was = block));
    }
    if (Array.isArray(parts.blocks)) for (const block of parts.blocks as readonly JinshuBlock[]) add(block);
    else if (typeof parts.markup === 'string') rows.push(shape({ nodes: Math.min(FIRST_ROOM, parts.markup.length / 5), px: parts.markup.length / 3 }));
    else if (was) add(was);
  }
  return shape(CHANGE_FRAME, { rows, isList: isLong(rows, row => row), hidden });
}

const changeShapes = new WeakMap<SuggestedChange, { readonly doc: JinshuDocument | null; readonly screen: Screen; readonly isOpen: boolean; readonly shape: Shape }>();
/** What one change of a suggestion is called among what the page has opened. */
export const changeName = (sugId: string, changeId: string) => `${sugId}/${changeId}.`;

/** The changes of a suggestion for the page's plan, each worked out again only when what it is for changes. */
export function shapesOfChanges({ id, changes }: Suggestion, doc: JinshuDocument | null, screen: Screen, opened: ReadonlySet<string>): { readonly rows: readonly Shape[]; readonly isList: boolean } {
  const rows = changes.map(change => {
    let known = changeShapes.get(change);
    const isOpen = opened.size > 0 && [...opened].some(name => name.startsWith(changeName(id, change.id)));
    if (known?.doc !== doc || known.screen !== screen || known.isOpen !== isOpen) changeShapes.set(change, (known = { doc, screen, isOpen, shape: shapeOfOps(change.ops, doc, screen, isOpen) }));
    return known.shape;
  });
  return { rows, isList: rows.length >= MANY_CHANGES || isLong(rows, row => row) };
}

/** The nodes that words in new marks take in a card. */
const MARKS_ROOM = 60;
const runNodes = (run: Inline) => ('text' in run ? (run.link === undefined ? 1 : 2) : 3);
/** The first of `runs` in their marks; "…" stands for the rest. */
export function firstRuns(runs: readonly Inline[]): readonly Inline[] {
  const first = firstOf(runs, MARKS_ROOM, runNodes);
  return first === runs ? runs : [...first, { text: '…' }];
}

/** A short preview loses link addresses and the distinction between a formula and its source. */
export function rangePreview(sug: Suggestion, doc: JinshuDocument | null) {
  const word = rewordingIn(sug);
  if (!word || !doc) return word;
  const { blockId, field } = word.target;
  const rich = (run: Inline) => 'math' in run || 'link' in run;
  if (word.insert.some(rich) || inlinesAt(doc, blockId, field)?.some(rich)) return undefined;
  return word;
}

/** What the card of a suggestion takes. */
export function shapeOfCard(sug: Suggestion, doc: JinshuDocument | null, screen: Screen, opened: ReadonlySet<string>): Shape {
  const frame = { nodes: 26, px: 70 };
  const word = rangePreview(sug, madeOn(sug, doc));
  if (word) return shape({ ...frame, nodes: frame.nodes + firstRuns(word.insert).reduce((sum, run) => sum + runNodes(run), 0) });
  return shape(frame, shapesOfChanges(sug, madeOn(sug, doc), screen, opened));
}

export interface ShownChange {
  /** What it does to the document's blocks; none when it no longer fits the text. */
  readonly entries: readonly ChangeEntry[];
  readonly title?: { readonly before: string; readonly after: string };
}

const indexes = new WeakMap<JinshuDocument, ReadonlyMap<string, number>>();
function indexIn(doc: JinshuDocument): ReadonlyMap<string, number> {
  let index = indexes.get(doc);
  if (!index) indexes.set(doc, (index = new Map(doc.blocks.map((block, at) => [block.id, at]))));
  return index;
}

/** The places in `doc` of the top-level blocks `ops` touch, each with the one before and after it. */
function touchedBy(ops: readonly AnyJinshuOp[], doc: JinshuDocument): readonly number[] {
  const last = doc.blocks.length - 1;
  if (ops.some(op => op.op === 'rewrite')) return doc.blocks.map((_, at) => at);
  const kept = new Set<number>();
  const add = (at: number | undefined) => {
    if (at !== undefined) for (const beside of [at - 1, at, at + 1]) if (beside >= 0 && beside <= last) kept.add(beside);
  };
  for (const op of ops) {
    const parts = op as OpParts;
    for (const place of [parts.at, parts.to] as readonly { readonly start?: unknown; readonly end?: unknown }[]) {
      if (place?.start === 'doc') add(0);
      if (place?.end === 'doc') add(last);
    }
    for (const id of [...worksOn(parts), ...placesOf(parts), ...(isId(parts.into) ? [parts.into] : [])]) {
      const top = topLevelBlockId(doc, id);
      if (top !== null) add(indexIn(doc).get(top));
    }
  }
  // A document with no block at all is given one.
  if (kept.size === 0) add(0);
  return [...kept].sort((a, b) => a - b);
}

interface Known {
  readonly blocks: readonly JinshuBlock[];
  readonly title: string | undefined;
  readonly from: readonly number[];
  readonly change: ShownChange;
}
const changeCache = new WeakMap<SuggestedChange, Known>();

/**
 * What a change of a suggestion does to `doc` by itself: worked out from the blocks they touch and those
 * beside them, so an edit elsewhere leaves it, and the object, as it was.
 */
export function shownChange(made: SuggestedChange, doc: JinshuDocument, format: JinshuFormat): ShownChange {
  const { ops } = made;
  const from = touchedBy(ops, doc);
  const blocks = from.map(at => doc.blocks[at]);
  const hit = changeCache.get(made);
  const isSame =
    hit !== undefined &&
    hit.title === doc.title &&
    hit.blocks.length === blocks.length &&
    hit.blocks.every((block, at) => block === blocks[at]) &&
    // A move says from which place to which.
    (hit.from.every((at, i) => at === from[i]) || !hit.change.entries.some(entry => entry.kind === 'moved' || (entry.kind === 'modified' && entry.moved)));
  if (isSame) return hit.change;
  const applied = applyOps(keepSound(doc, { ...doc, blocks }), ops, { format });
  const isRefused = applied.status === 'refused';
  const entries = isRefused ? [] : diffDocuments({ ...doc, blocks }, applied.doc).entries.filter((entry): entry is ChangeEntry => entry.kind !== 'unchanged');
  const [before, after] = [doc.title ?? '', applied.doc.title ?? ''];
  const change: ShownChange = {
    entries: entries.map(entry => inDocument(entry, from, blocks, applied.doc.blocks)),
    ...(!isRefused && before !== after ? { title: { before, after } } : {}),
  };
  changeCache.set(made, { blocks, title: doc.title, from, change });
  return change;
}

/** A move's places counted in the whole document: the blocks left out stand after the one they followed. */
function inDocument(entry: ChangeEntry, from: readonly number[], blocks: readonly JinshuBlock[], after: readonly JinshuBlock[]): ChangeEntry {
  const placed = <T extends { readonly fromIndex: number; readonly toIndex: number }>(move: T): T => {
    let leftOut = from[0];
    const before = new Set(after.slice(0, move.toIndex).map(block => block.id));
    for (let i = 0; i + 1 < from.length; i++) if (before.has(blocks[i].id)) leftOut += from[i + 1] - from[i] - 1;
    return { ...move, fromIndex: from[move.fromIndex], toIndex: move.toIndex + leftOut };
  };
  if (entry.kind === 'moved') return placed(entry);
  return entry.kind === 'modified' && entry.moved ? { ...entry, moved: placed(entry.moved) } : entry;
}
