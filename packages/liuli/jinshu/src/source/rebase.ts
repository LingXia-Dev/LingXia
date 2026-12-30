/** Keeps a waiting suggestion on the words it was made for while the document changes around it. */
import { extractOpTargetIds, fieldNameOf } from './targets.ts';
import { currentFields } from '../schema/upgrade.ts';
import { indexOf } from '../schema/holdings.ts';
import { inlinesAt, replayOps } from '../schema/ops.ts';
import { diffWords, inlineLength, plainText, splitInlinesAt } from '../schema/internal.ts';
import { isSame, sameContent } from '../schema/same.ts';
import { columnsIn, placeOf, readPlace, type Place, type World } from './history.ts';
import { headingsOver } from './losses.ts';
import { computeRangeChange, rewordingOf } from './rewording.ts';
import { idsIn } from './together.ts';
import { isRecord } from '../schema/fields.ts';
import { opsOf, rewordingIn } from '../schema/suggestions.ts';
import { noteWordOf } from '../schema/noteWords.ts';
import type { AnyJinshuOp, Inline, JinshuDocument, JinshuFormat, JinshuRegistry, OutdatedReason, Suggestion, TableBlock, TextTarget } from '../schema/types.ts';

type Raw = Readonly<Record<string, unknown>>;

/** The block, list item, column or row called `id`. */
function nodeAt(doc: JinshuDocument, id: string): object | undefined {
  const index = indexOf(doc);
  const top = index.blockOf(id);
  if (!top) return undefined;
  const find = (value: unknown): object | undefined => {
    if (value === null || typeof value !== 'object') return undefined;
    if ((value as { id?: unknown }).id === id) return value;
    for (const inner of Object.values(value)) {
      const found = find(inner);
      if (found) return found;
    }
    return undefined;
  };
  return find(top);
}

function written(runs: readonly Inline[], from: number, to: number, insert: readonly Inline[]) {
  return [...splitInlinesAt(runs, from)[0], ...insert, ...splitInlinesAt(runs, to)[1]];
}

/** Apply our edits where their words survived, with the marks of both writers. */
function mergedRuns(was: readonly Inline[], now: readonly Inline[], ours: readonly Inline[]) {
  if (isSame(now, ours)) return now;
  const changes = (next: readonly Inline[]) => {
    const { words, marks } = rewordingOf(was, next);
    return [...words, ...marks.map(({ from, to, was: at }) => ({
      from: at, to: at + to - from, insert: splitInlinesAt(splitInlinesAt(next, to)[0], from)[1],
    }))];
  };
  const [theirs, own] = [changes(now), changes(ours)];
  if (own.some(a => theirs.some(b => a.from <= b.to && b.from <= a.to))) return null;
  return own.sort((a, b) => b.from - a.from).reduce((runs, { from, to, insert }) => {
    const by = theirs.reduce((n, edit) => edit.to < from ? n + inlineLength(edit.insert) - (edit.to - edit.from) : n, 0);
    return written(runs, from + by, to + by, insert);
  }, now);
}

export function mergedText(was: string, now: string, ours: string): string | null {
  if (ours === was || ours === now) return now;
  if (now === was) return ours;
  const runs = (text: string) => text ? [{ text }] : [];
  const merged = mergedRuns(runs(was), runs(now), runs(ours));
  return merged && plainText(merged);
}

type OffsetOp = Extract<AnyJinshuOp, { readonly op: 'text' | 'mark' }>;
const isOffsetOp = (op: AnyJinshuOp): op is OffsetOp => op.op === 'text' || op.op === 'mark';
const growthOf = (op: OffsetOp) => (op.op === 'text' ? inlineLength(op.insert) - (op.to - op.from) : 0);

/** The same cell in a later revision, provided nobody changed the words underneath the edit. */
export function cellNow(op: OffsetOp | Extract<AnyJinshuOp, { op: 'edit' }>, before: JinshuDocument, after: JinshuDocument, columns: readonly number[] | undefined, typing: boolean): AnyJinshuOp | null {
  const { blockId, field } = op.op === 'edit' ? { blockId: op.id, field: op.field } : op.target;
  if (!field || typeof field !== 'object' || !Array.isArray(field.cell)) return null;
  const [row, index] = field.cell;
  const column = columns ? columns[index] : index;
  if (!(column >= 0)) return null;
  const next = { cell: [row, column] as const };
  const runs = inlinesAt(before, blockId, field);
  const now = inlinesAt(after, blockId, next);
  if (!runs || !now) return null;
  if (!isSame(runs, now)) {
    if (!typing || op.op !== 'text' || op.to > inlineLength(runs)) return null;
    const merged = mergedRuns(runs, now, written(runs, op.from, op.to, op.insert));
    return merged && { ...op, target: { blockId, field: next }, ...computeRangeChange(now, merged) };
  }
  if (column === index) return op;
  return op.op === 'edit' ? { ...op, field: next } : { ...op, target: { blockId, field: next } };
}

interface Placed {
  readonly target: TextTarget;
  readonly from: number;
  readonly to: number;
  /** The earlier ops whose text lies before this one. */
  readonly after: readonly number[];
  /** The earlier op it writes inside the text of, and goes along with. */
  readonly within?: number;
}

/** The column before this step of a proposal, or none for one it adds. */
function columnBefore(op: Extract<AnyJinshuOp, { op: 'table-column' }>, index: number): number | undefined {
  if (op.action === 'move' && index === op.toIndex) return op.index;
  if (op.action === 'insert' && index === op.index) return undefined;
  if (op.action !== 'delete' && index > (op.action === 'move' ? op.toIndex : op.index)) index--;
  if (op.action !== 'insert' && index >= op.index) index++;
  return index;
}

/**
 * Where each offset op works in the document the ops start from: each counts in the text the ones before it
 * left. Undefined for ops without offsets.
 */
function placesOf(ops: readonly AnyJinshuOp[]): readonly (Placed | undefined)[] {
  return ops.map((op, index) => {
    if (!isOffsetOp(op)) return undefined;
    let { from, to, target } = op;
    const after: number[] = [];
    for (let i = index - 1; i >= 0; i--) {
      const prior = ops[i];
      if (prior.op === 'table-column' && prior.id === target.blockId && typeof target.field === 'object') {
        const [row, col] = target.field.cell;
        const original = columnBefore(prior, col);
        if (original === undefined) return undefined;
        target = { ...target, field: { cell: [row, original] } };
      }
      if (!isOffsetOp(prior) || fieldNameOf(prior.target) !== fieldNameOf(target)) continue;
      const growth = growthOf(prior);
      if (to <= prior.from) continue;
      if (from < prior.to + growth) {
        // Marks over marked text change no offsets, so neither depends on the other.
        if (prior.op === 'mark') continue;
        return { target, from, to, after, within: i };
      }
      from -= growth;
      to -= growth;
      after.push(i);
    }
    return { target, from, to, after };
  });
}

/** The top-level blocks holding `ids`, as a document of their own. */
function partOf(doc: JinshuDocument, ids: readonly string[]): JinshuDocument {
  const index = indexOf(doc);
  const tops = new Set(ids.map(id => index.blockOf(id)));
  return { ...doc, blocks: doc.blocks.filter(block => tops.has(block)) };
}

/** The ids an op goes beside, or into. */
export const besideIds = (op: AnyJinshuOp): string[] => {
  if (op.op === 'merge' && op.into) return [op.into];
  const place = op.op === 'insert' ? op.at : op.op === 'move' ? op.to : undefined;
  return place && typeof place === 'object' ? Object.values(place).filter((id): id is string => typeof id === 'string' && id !== 'doc') : [];
};

/** The ids an op leans on: what it works on, and what it goes beside. */
export const leansOn = (op: AnyJinshuOp): string[] => [...new Set([...extractOpTargetIds(op), ...besideIds(op)])];

/** Every word `node` holds, in order. */
function wordsIn(node: unknown): string {
  const words: string[] = [];
  JSON.stringify(node, (key, value) => {
    if (typeof value === 'string' && ['text', 'code', 'latex', 'math'].includes(key)) words.push(value);
    return value;
  });
  return words.join(' ');
}

/** Why taking `was` away, now that it is `now`, would take something its suggestion never saw. */
const lossOf = (was: unknown, now: unknown): OutdatedReason | null =>
  isSame(was, now) ? null : diffWords(wordsIn(was), wordsIn(now)).some(({ kind, text }) => kind === 'insert' && text.trim() !== '') ? 'newer-words' : 'changed';

/** What an op of a suggestion was made for, by names and places that stay the same whatever is written around them. */
interface Hold {
  /** Where it writes, and what that read. */
  readonly place?: Place;
  readonly runs?: readonly Inline[];
  /** The columns of its table. */
  readonly columns?: readonly string[];
  /** The headings over the place it puts something at: as they were, and as other changes of its suggestion leave them. */
  readonly over?: readonly (readonly string[])[];
  /** For what an op before it made or reshaped: the blocks that came from, by which its places count. */
  readonly from?: readonly string[];
}

export type Holds = readonly Hold[];

/** `s` with `ops` in place of its own, one for one. */
function withOps(s: Suggestion, ops: readonly AnyJinshuOp[]): Suggestion['changes'] {
  let at = 0;
  return s.changes.map(change => {
    const own = ops.slice(at, (at += change.ops.length));
    return own.every((op, i) => op === change.ops[i]) ? change : { ...change, ops: own };
  });
}

/** `s` waiting, whatever it was. */
export function pending(s: Suggestion, changes = s.changes): Suggestion {
  const { madeFor: _, reason: _why, ...rest } = s as Suggestion & { readonly madeFor?: JinshuDocument; readonly reason?: OutdatedReason };
  return { ...rest, changes, status: 'pending' };
}

const isTableOp = (op: AnyJinshuOp) => op.op === 'table-row' || op.op === 'table-column';

/** For each op on what one before it made or reshaped, the ids that came from. */
function originsOf(ops: readonly AnyJinshuOp[]): readonly (readonly string[] | undefined)[] {
  const from = new Map<string, readonly string[]>();
  return ops.map(op => {
    const [id] = extractOpTargetIds(op);
    const own = id === undefined ? undefined : from.get(id);
    const reshaped = (made: readonly string[], ...of: readonly string[]) => {
      const all = [...new Set(of.flatMap(each => [each, ...(from.get(each) ?? [])]))];
      for (const each of made) from.set(each, all);
    };
    if (op.op === 'insert') reshaped(idsIn(op.blocks));
    else if (op.op === 'replace') reshaped([op.id, ...idsIn(op.blocks)], op.id);
    else if (op.op === 'split') reshaped([op.id, op.newId], op.id);
    else if (op.op === 'merge' && op.into !== undefined) reshaped([op.into], op.into, op.id);
    else if (op.op === 'set-type') reshaped([op.id, ...(op.childId === undefined ? [] : [op.childId])], op.id);
    return op.op === 'insert' || op.op === 'move' ? undefined : own;
  });
}

/** What `ops`, which fit `doc`, the draft `world` makes, hold on to there. */
export function holdsOf(world: World, ops: readonly AnyJinshuOp[], doc: JinshuDocument): Holds {
  const places = placesOf(ops);
  const origins = originsOf(ops);
  return ops.map((op, i): Hold => {
    const [id] = extractOpTargetIds(op);
    const from = origins[i];
    if (from) return { from };
    if (op.op === 'move' || op.op === 'insert') return { over: [headingsOver(doc, op)] };
    if (isTableOp(op)) return { columns: columnsIn(world, id) };
    const at = op.op === 'split' && !ops.slice(0, i).some(prior => isOffsetOp(prior) && prior.target.blockId === id) ? { from: op.at, to: op.at } : places[i];
    if (!at) return {};
    const target = places[i]?.target ?? { blockId: id };
    const place = placeOf(world, target, at.from, at.to);
    const columns = isRecord(target.field) ? { columns: columnsIn(world, id) } : {};
    return place ? { place, runs: readPlace(world, place, target)?.runs, ...columns } : columns;
  });
}

/** `holds` of `ops`, once other changes of their suggestion are in `doc`. */
export const holdsBeside = (holds: Holds, ops: readonly AnyJinshuOp[], doc: JinshuDocument): Holds =>
  holds.map((hold, i) => (hold.over ? { ...hold, over: [...hold.over, headingsOver(doc, ops[i])] } : hold));

/** Whether nothing of `hold` shows, as someone took it out. */
export const isBare = (world: World, { place, runs }: Hold): boolean =>
  place !== undefined && runs !== undefined && runs.length > 0 && !readPlace(world, place, { blockId: '' })?.runs.length;

/** What an op gives as fields: those of a custom block are all in `attributes`. */
const settingsOf = (block: Raw): Raw => (isRecord(block.attributes) ? block.attributes : block);

/** `op` on the table `was` as it goes on `now`, whose columns may have come, gone or moved; a reason where it has no place there. */
function onColumns(op: Extract<AnyJinshuOp, { readonly op: 'table-row' | 'table-column' }>, had: readonly string[], has: readonly string[]): AnyJinshuOp | null {
  if (isSame(had, has)) return op;
  if (op.op === 'table-row') {
    if (op.action !== 'insert' || !op.cells) return op;
    const cells = op.cells;
    if (had.some((column, i) => !has.includes(column) && (cells[i]?.runs.length ?? 0) > 0)) return null;
    return { ...op, cells: has.map(column => cells[had.indexOf(column)] ?? { runs: [] }) };
  }
  /** The place after the nearest column on the left that is there. */
  const placeIn = (all: readonly string[], left: readonly string[]) => left.reduce((at, column) => Math.max(at, all.indexOf(column) + 1), 0);
  if (op.action === 'insert') return { ...op, index: placeIn(has, had.slice(0, op.index)) };
  const own = had[op.index];
  if (!has.includes(own)) return null;
  const others = (all: readonly string[]) => all.filter(column => column !== own);
  return { ...op, index: has.indexOf(own), ...(op.action === 'move' ? { toIndex: placeIn(others(has), others(had).slice(0, op.toIndex)) } : {}) };
}

/** Follow a row or column by its key, with the same checks as a waiting suggestion. */
export function tableNow(op: Extract<AnyJinshuOp, { op: 'table-row' | 'table-column' }>, before: JinshuDocument, after: JinshuDocument, had: readonly string[], has: readonly string[]) {
  const moved = onColumns(op, had, has);
  return moved && !clashOf(op, moved, before, after) ? moved : null;
}

/** What a document has besides its title and blocks, by name. */
export const settingsOfDoc = ({ lang, meta }: { readonly lang?: string | null; readonly meta?: object }): Raw => ({ ...(meta as Raw | undefined), ...(lang === undefined ? {} : { lang }) });

/** What of the change from `base` to `after` this op cannot stand, `now` being the op on `after`; null when it still fits. */
function clashOf(op: AnyJinshuOp, moved: AnyJinshuOp, base: JinshuDocument, after: JinshuDocument, registry?: JinshuRegistry): OutdatedReason | null {
  if (op.op === 'set-meta') {
    if (op.title !== undefined && base.title !== after.title) return after.title ? 'newer-words' : 'changed';
    const [was, now] = [settingsOfDoc(base), settingsOfDoc(after)];
    return Object.keys(settingsOfDoc(op)).every(name => isSame(was[name], now[name])) ? null : 'changed';
  }
  const [id] = extractOpTargetIds(op);
  if (id === undefined) return null;
  const [was, now] = [nodeAt(base, id), nodeAt(after, id)];
  // In a block another of its ops makes.
  if (!was) return now ? 'changed' : null;
  if (!now) return 'changed';
  if (op.op === 'merge' && op.into) {
    const loss = lossOf(nodeAt(base, op.into), nodeAt(after, op.into));
    if (loss) return loss;
  }
  if (isSame(was, now)) return null;
  switch (op.op) {
    case 'move':
      return null;
    case 'set-type':
      return isSame({ ...was, runs: 0 }, { ...now, runs: 0 }) ? null : lossOf(was, now);
    case 'update': {
      const [old, next] = ([was, now] as Raw[]).map(node => registry ? currentFields(node, registry) : node);
      // What describes a file was not made for another one.
      if ('src' in old && old.src !== next.src && Object.keys(op.attributes).some(key => key !== 'size' && key !== 'display')) return 'changed';
      return old.type === next.type && Object.keys(op.attributes).every(key => isSame(settingsOf(old)[key], settingsOf(next)[key])) ? null : 'changed';
    }
    case 'table-row':
    case 'table-column': {
      const [old, next] = [was, now] as TableBlock[];
      if (old.type !== 'table' || next.type !== 'table') return 'changed';
      if (op.op === 'table-column') {
        const column = (table: TableBlock, at: number) => table.rows.map(row => row.cells[at]);
        return op.action === 'delete' ? lossOf(column(old, op.index), column(next, (moved as typeof op).index)) : null;
      }
      const rowOf = (table: TableBlock, rowId: string | undefined) => table.rows.find(row => row.id === rowId);
      const { before, after: behind } = op as { readonly before?: string; readonly after?: string };
      if ([before, behind, op.action === 'insert' ? undefined : op.rowId].some(row => rowOf(old, row) && !rowOf(next, row))) return 'changed';
      return op.action === 'delete' ? lossOf(rowOf(old, op.rowId), rowOf(next, op.rowId)) : null;
    }
    default:
      return lossOf(was, now);
  }
}

/** Each of `ops`, made for `base`, where it belongs in `after`, which `world` makes, with the reason where it has no place there. */
function placedOn(made: readonly AnyJinshuOp[], holds: Holds, base: JinshuDocument, after: JinshuDocument, world: World): { readonly ops: readonly AnyJinshuOp[]; readonly reasons: readonly (OutdatedReason | null)[] } {
  const places = placesOf(made);
  const ops: AnyJinshuOp[] = [];
  const reasons: (OutdatedReason | null)[] = [];
  /** By how much each op moved, for those inside what it writes. */
  const shifts: number[] = [];
  const isReshaped = (id: string) => made.filter(op => op.op === 'table-column' && op.id === id).length > 0;
  for (const [index, op] of made.entries()) {
    let next = op;
    shifts[index] = 0;
    const reason = ((): OutdatedReason | null => {
      if (op.op === 'rewrite') return sameContent(base, after) ? null : 'changed';
      const { place, runs, columns, over, from } = holds[index] ?? {};
      if (from) return from.every(id => isSame(nodeAt(base, id), nodeAt(after, id))) ? null : 'changed';
      if (besideIds(op).some(id => nodeAt(base, id) && !nodeAt(after, id))) return 'changed';
      // The place went under another heading, and what goes there would with it.
      if (over && !over.some(ids => isSame(ids, headingsOver(after, op)))) return 'changed';
      if (op.op === 'insert') return null;
      const [id] = extractOpTargetIds(op);
      // Its columns count with those another of its ops puts in or takes out.
      if (columns && !isSame(columns, columnsIn(world, id)) && isReshaped(id) && made.length > 1) return 'changed';
      if (op.op === 'table-row' || op.op === 'table-column') {
        const moved = columns ? onColumns(op, columns, columnsIn(world, id)) : op;
        if (!moved) return 'changed';
        next = moved;
        if (op.op === 'table-column' && op.action === 'delete' && index && moved === op) {
          let at = op.index;
          for (let i = index - 1; i >= 0; i--) {
            const prior = made[i];
            if (prior.op !== 'table-column' || prior.id !== id) continue;
            const original = columnBefore(prior, at);
            if (original === undefined) return null;
            at = original;
          }
          const deletion = { ...op, index: at };
          return clashOf(deletion, deletion, base, after);
        }
        return clashOf(op, moved, base, after);
      }
      const placed = places[index];
      if (placed?.within !== undefined && isOffsetOp(op)) {
        const { within } = placed;
        const [holder, was] = [ops[within], made[within]] as OffsetOp[];
        shifts[index] = shifts[within];
        next = { ...op, target: isSame(op.target, was.target) ? holder.target : op.target, from: op.from + shifts[within], to: op.to + shifts[within] };
        return reasons[within];
      }
      if (!place) {
        if (isOffsetOp(op) && !placed) return null;
        if (isOffsetOp(op)) return inlinesAt(base, op.target.blockId, op.target.field) || inlinesAt(after, op.target.blockId, op.target.field) ? 'changed' : null;
        return clashOf(op, op, base, after, world.registry);
      }
      const now = readPlace(world, place, isOffsetOp(op) ? op.target : { blockId: id });
      if (!now || !isSame(now.runs, runs)) return 'changed';
      if (columns && isOffsetOp(op) && placed!.from === 0 && placed!.to === inlineLength(inlinesAt(base, id, placed!.target.field) ?? [])) {
        if (!isSame(runs, inlinesAt(after, id, now.target.field))) return 'changed';
      }
      if (op.op === 'split') {
        if (now.target.blockId !== id) return 'changed';
        next = now.from === op.at ? op : { ...op, at: now.from };
      } else if (isOffsetOp(op)) {
        const shift = (shifts[index] = now.from - placed!.from);
        const target = columns && isReshaped(id) ? op.target : now.target;
        if (shift !== 0 || !isSame(target, op.target)) next = { ...op, target, from: op.from + shift, to: op.to + shift };
      }
      return null;
    })();
    ops.push(next);
    reasons.push(reason);
  }
  return { ops, reasons };
}

/**
 * `s`, made for `before`, as it stands on `after`, the draft of `world`: where its words are, `outdated` while what it
 * changes reads otherwise, and waiting again once that is back. Null when its words went with their block.
 */
export function rebased(s: Suggestion, holds: Holds, before: JinshuDocument, after: JinshuDocument, world: World): Suggestion | null {
  const madeFor = s.status === 'outdated' ? s.madeFor : undefined;
  const base = madeFor ?? before;
  const made = opsOf(s);
  const { ops, reasons } = placedOn(made, holds, base, after, world);
  const why = reasons.includes('newer-words') ? 'newer-words' : reasons.find(reason => reason !== null);
  if (why) {
    const word = rewordingIn(s);
    if (word && !nodeAt(after, word.target.blockId)) return null;
    if (s.status === 'outdated') return why === s.reason ? s : { ...s, reason: why };
    return { ...s, status: 'outdated', reason: why, madeFor: made.some(op => op.op === 'rewrite') ? base : partOf(base, made.flatMap(op => [...leansOn(op), ...headingsOver(base, op)])) };
  }
  const hasMoved = ops.some((op, i) => op !== made[i]);
  if (!madeFor && !hasMoved) return s;
  return pending(s, withOps(s, ops));
}

/** `s`, made for `made`, on `after`, another document: waiting where its places read the same, else outdated; null when its block is not there. */
export function carried(s: Suggestion, made: JinshuDocument, after: JinshuDocument): Suggestion | null {
  const base = s.status === 'outdated' ? s.madeFor : made;
  const outdated: Suggestion = { ...s, status: 'outdated', reason: s.status === 'outdated' ? s.reason : 'changed', madeFor: partOf(base, opsOf(s).flatMap(op => [...leansOn(op), ...headingsOver(base, op)])) };
  if (isBack(outdated, after)) return pending(s);
  const word = rewordingIn(s);
  return word && !nodeAt(after, word.target.blockId) ? null : outdated;
}

/** Whether all that the outdated `s` was made for reads in `doc` as it did then, told from the two documents alone. */
export function isBack(s: Suggestion, doc: JinshuDocument): boolean {
  if (s.status !== 'outdated') return false;
  const { madeFor } = s;
  return opsOf(s).every(op => {
    if (op.op === 'rewrite') return sameContent(madeFor, doc);
    if (op.op === 'set-meta') return clashOf(op, op, madeFor, doc) === null;
    return isSame(headingsOver(madeFor, op), headingsOver(doc, op)) && leansOn(op).every(id => isSame(indexOf(madeFor).blockOf(id), indexOf(doc).blockOf(id)));
  });
}

/** `edit` ops on text as `text` ops over the words they change, so they keep their place as the rest is edited. */
export function withPlaces(doc: JinshuDocument, ops: readonly AnyJinshuOp[], registry: JinshuRegistry, format: JinshuFormat): readonly AnyJinshuOp[] {
  if (!ops.some(op => op.op === 'edit')) return ops;
  let now = doc;
  return ops.map(op => {
    const before = now;
    now = replayOps(before, [op], { format, registry }).doc;
    if (op.op !== 'edit' || op.lineRange) return op;
    const [was, next] = [inlinesAt(before, op.id, op.field), inlinesAt(now, op.id, op.field)];
    if (!was || !next) return op;
    const noteWord = noteWordOf(op);
    // A whole cell replacement holds the whole value, even when 0 becomes 800 and the last digit stays.
    const range = isRecord(op.field) && op.field.cell && op.find === plainText(was)
      ? { from: 0, to: inlineLength(was), insert: next } : computeRangeChange(was, next);
    return { op: 'text', target: { blockId: op.id, ...(op.field ? { field: op.field } : {}) }, ...range, ...(noteWord ? { noteWord } : {}) };
  });
}
