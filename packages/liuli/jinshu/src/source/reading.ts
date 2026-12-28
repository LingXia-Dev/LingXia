/** What an agent has read: an edit that names no revision may only be about that. */
import { holdingsOf, indexOf, unshared } from '../schema/holdings.ts';
import type { AgentView } from '../schema/markup.ts';
import type { JinshuBlock, JinshuDocument } from '../schema/types.ts';
import type { AgentReadOptions } from './types.ts';

/** What one handle knows of the document. Kept by the ids of blocks, items, rows, columns and atoms. */
export interface Reading {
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
  /** Notes that the agent made `now` of `was` itself; `before`: when the content had last changed until then. */
  wrote(was: JinshuDocument, now: JinshuDocument, revision: number, before: number): void;
}

function idsIn(block: JinshuBlock): string[] {
  const { ids, rows, atoms } = holdingsOf(block);
  return [...ids, ...rows, ...atoms.map(atom => atom.id)];
}

export function createReading(): Reading {
  const seen = new Map<string, number>();
  const tops = new Set<string>();
  let titleAt: number | undefined;
  let settingsAt: number | undefined;
  let wholeAt: number | undefined;
  /** A reading of all of it that goes on at `next`; void once the content changed after `from`. */
  let part: { readonly next: string; readonly from: number } | undefined;
  return {
    at: id => seen.get(id),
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
      titleAt = revision;
      if (!isOutline && options?.since === undefined) settingsAt = revision;
      const ids = new Set(shown);
      for (const id of shown) seen.set(id, revision);
      if (isOutline) return;
      for (const block of blocks) {
        if (!ids.has(block.id)) continue;
        tops.add(block.id);
        for (const id of idsIn(block)) seen.set(id, revision);
      }
      const isPlain = !options?.search && options?.range?.to === undefined && options?.since === undefined;
      const from = options?.range?.from;
      const begun = !isPlain ? undefined : from === undefined ? revision : part?.next === from && contentAt <= part.from ? part.from : undefined;
      if (next === undefined && (begun !== undefined || isAllSince)) wholeAt = revision;
      if (isPlain) part = begun !== undefined && next !== undefined ? { next, from: begun } : undefined;
    },
    wrote(was, now, revision, before) {
      const [, added] = unshared(was, now);
      for (const block of added) {
        if (!indexOf(was).blockOf(block.id)) tops.add(block.id);
        for (const id of idsIn(block)) if (!indexOf(was).blockOf(id)) seen.set(id, revision);
      }
      if (wholeAt !== undefined && before <= wholeAt) wholeAt = revision;
    },
  };
}
