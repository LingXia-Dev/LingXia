/** What an agent has read: an edit that names no revision may only be about that. */
import { plainText } from '../schema/helpers.ts';
import { holdingsOf, indexOf, unshared } from '../schema/holdings.ts';
import type { AgentView } from '../schema/markup.ts';
import { inlinePlainProjection, inlinesAt } from '../schema/ops.ts';
import type { AnyJinshuOp, EditField, JinshuBlock } from '../schema/types.ts';
import type { Step } from './history.ts';
import type { AgentReadOptions } from './types.ts';

/** What one handle knows of the document. Kept by the ids of blocks, items, rows, columns and atoms. */
export interface Reading {
  snapshot(): Reading;
  readonly isSnapshot?: true;
  readonly outlineAt: number | undefined;
  /** The revision at which `id` was last read or written; undefined when it never was. */
  at(id: string): number | undefined;
  /** The same for the title, which every reading has, and for the settings beside it. */
  readonly titleAt: number | undefined;
  readonly settingsAt: number | undefined;
  /** The last revision at which nothing of the document was unread. */
  readonly wholeAt: number | undefined;
  /** Top-level blocks it knew that `isThere` no longer finds; from now on it knows that they went. */
  takeGone(isThere: (id: string) => boolean): readonly string[];
  /** Notes a reading made at `revision`; `isAllSince` when it told all that changed since a revision it knew whole. `contentAt`: when the content last changed. */
  read(view: AgentView, blocks: readonly JinshuBlock[], options: AgentReadOptions | undefined, revision: number, contentAt: number, isAllSince: boolean): void;
  movedColumns(id: string, was: readonly string[], now: readonly string[]): void;
  readonly shifted: ReadonlyMap<string, Shift>;
  wrote(step: Step, revision: number, before: number): void;
}

// A partial write advances the block revision without showing the agent its new numbering.
interface Shift {
  readonly columns?: { readonly was: readonly string[]; readonly now: readonly string[] };
  readonly line?: number;
  readonly offsets?: ReadonlyMap<string, number>;
}

const fieldKey = (field?: EditField) => typeof field === 'object' ? JSON.stringify(field) : !field || field === 'code' ? 'runs' : field;

export function movedNumber(read: Reading, id: string, ops: readonly AnyJinshuOp[], index: number): string | undefined {
  const shift = read.shifted.get(id);
  if (!shift) return;
  const op = ops[index];
  const earlier = ops.slice(0, index);
  if (earlier.some(p => p.op === 'rewrite' || (p.op === 'replace' && p.id === id))) return;
  const field = op.op === 'edit' ? op.field : op.op === 'text' || op.op === 'mark' ? op.target.field : undefined;
  if (shift.columns) {
    const { was, now } = shift.columns;
    // Within a batch each number counts in the table the preceding ops left.
    const changedAt = Array.from({ length: Math.max(was.length, now.length) }, (_, i) => was[i] !== now[i]);
    for (const p of earlier) {
      if (p.op !== 'table-column' || p.id !== id) continue;
      if (p.action === 'insert') changedAt.splice(p.index, 0, false);
      else if (p.action === 'delete') changedAt.splice(p.index, 1);
      else changedAt.splice(p.toIndex, 0, ...changedAt.splice(p.index, 1));
    }
    const moved = (i: number) => changedAt[i];
    const changed = op.op === 'table-column' ? moved(op.index) || (op.action === 'move' && moved(op.toIndex))
      : op.op === 'table-row' && op.action === 'insert' ? Array.isArray(op.cells) && op.cells.some((cell, i) => cell?.runs?.length && moved(i))
      : field && typeof field === 'object' && field.cell && moved(field.cell[1]);
    if (changed) return `The columns of table "${id}" moved with your last edit. Read the table again and retry.`;
  }
  if (op.op === 'edit' && op.lineRange && shift.line !== undefined && op.lineRange[1] >= shift.line) {
    return `The lines of code block "${id}" moved with your last edit. Read the block again and retry.`;
  }
  const end = op.op === 'split' ? op.at : op.op === 'text' || op.op === 'mark' ? op.to : undefined;
  if (end !== undefined && end >= (shift.offsets?.get(fieldKey(field)) ?? Infinity)) {
    return `Text offsets in "${id}" moved with your last edit. Read the block again and retry.`;
  }
}

function idsIn(block: JinshuBlock): string[] {
  const { ids, rows, atoms } = holdingsOf(block);
  return [...ids, ...rows, ...atoms.map(atom => atom.id)];
}

export function createReading(): Reading {
  const seen = new Map<string, number>();
  const tops = new Set<string>();
  const shifted = new Map<string, Shift>();
  function saw(block: JinshuBlock, revision: number) {
    for (const id of idsIn(block)) {
      seen.set(id, revision);
      shifted.delete(id);
    }
  }
  let snapshot: Reading | undefined;
  let outlineAt: number | undefined;
  let titleAt: number | undefined;
  let settingsAt: number | undefined;
  let wholeAt: number | undefined;
  /** A reading of all of it that goes on at `next`; void once the content changed after `from`. */
  let part: { readonly next: string; readonly from: number } | undefined;
  return {
    shifted,
    movedColumns(id, was, now) {
      snapshot = undefined;
      const prior = shifted.get(id);
      shifted.set(id, { ...prior, columns: { was: prior?.columns?.was ?? was, now } });
    },
    snapshot() {
      if (snapshot) return snapshot;
      const was = new Map(seen);
      return snapshot = { ...this, isSnapshot: true, shifted: new Map(shifted), at: id => was.get(id) };
    },
    at: id => seen.get(id),
    get outlineAt() {
      return outlineAt;
    },
    get titleAt() {
      return titleAt;
    },
    get settingsAt() {
      return settingsAt;
    },
    get wholeAt() {
      return wholeAt;
    },
    takeGone(isThere) {
      const gone = [...tops].filter(id => !isThere(id));
      for (const id of gone) tops.delete(id);
      return gone;
    },
    read({ shown, next, isOutline }, blocks, options, revision, contentAt, isAllSince) {
      snapshot = undefined;
      titleAt = revision;
      if (isOutline && !next && !options?.range && !options?.search) outlineAt = revision;
      if (!isOutline && options?.since === undefined) settingsAt = revision;
      const ids = new Set(shown);
      for (const id of shown) seen.set(id, revision);
      if (isOutline) return;
      for (const block of blocks) {
        if (!ids.has(block.id)) continue;
        tops.add(block.id);
        saw(block, revision);
      }
      const isPlain = !options?.search && options?.range?.to === undefined && options?.since === undefined;
      const from = options?.range?.from;
      const begun = !isPlain ? undefined : from === undefined ? revision : part?.next === from && contentAt <= part.from ? part.from : undefined;
      if (next === undefined && (begun !== undefined || isAllSince)) outlineAt = wholeAt = revision;
      if (isPlain) part = begun !== undefined && next !== undefined ? { next, from: begun } : undefined;
    },
    wrote({ ops, beforeDoc: was, afterDoc: now }, revision, before) {
      snapshot = undefined;
      for (const op of ops) {
        if (op.op === 'rewrite') {
          shifted.clear();
          for (const block of now.blocks) saw(block, revision);
        }
        if (op.op === 'replace') for (const block of op.blocks ?? []) saw(block as JinshuBlock, revision);
        if (op.op !== 'edit' && op.op !== 'text') continue;
        const { blockId: id, field } = op.op === 'text' ? op.target : { blockId: op.id, field: op.field };
        const old = inlinesAt(was, id, field);
        const next = inlinesAt(now, id, field);
        if (!old || !next) continue;
        const text = inlinePlainProjection(old);
        const after = inlinePlainProjection(next);
        const prior = shifted.get(id);
        const at = op.op === 'text' ? op.from : Math.max(0, text.indexOf(op.find));
        const offsets = new Map(prior?.offsets);
        const name = fieldKey(field);
        if (text.length !== after.length) offsets.set(name, Math.min(at, offsets.get(name) ?? Infinity));
        let line = prior?.line;
        const removed = op.op === 'edit' ? op.find : text.slice(op.from, op.to);
        const added = op.op === 'edit' ? op.replace : op.insert;
        if (removed.split('\n').length !== (typeof added === 'string' ? added : plainText(added)).split('\n').length) {
          const first = op.op === 'edit' && op.lineRange ? op.lineRange[0] : text.slice(0, at).split('\n').length;
          line = Math.min(first, line ?? Infinity);
        }
        if (line !== undefined || offsets.size) shifted.set(id, { ...prior, line, offsets });
      }
      if (outlineAt !== undefined && before <= outlineAt) outlineAt = revision;
      const [, added] = unshared(was, now);
      for (const block of added) {
        if (!indexOf(was).blockOf(block.id)) tops.add(block.id);
        for (const id of idsIn(block)) if (!indexOf(was).blockOf(id) || Math.max(wholeAt ?? -1, seen.get(id) ?? -1) >= before) seen.set(id, revision);
      }
      if (wholeAt !== undefined && before <= wholeAt) wholeAt = revision;
    },
  };
}
