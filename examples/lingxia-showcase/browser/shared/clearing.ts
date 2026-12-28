import type { ClearBrowsingDataInput, TimeRange } from '@lingxia/native';

export type ClearingKind = 'history' | 'cache' | 'siteData';

/** A call for each kind, so that one which fails is known. Only the history keeps its range everywhere. */
export function clearingCalls(kinds: readonly ClearingKind[], timeRange: TimeRange, allTimeOnly: boolean): ClearBrowsingDataInput[] {
  return kinds.map((kind) => ({
    timeRange: allTimeOnly && kind !== 'history' ? 'allTime' : timeRange,
    history: kind === 'history',
    cache: kind === 'cache',
    siteData: kind === 'siteData',
  }));
}

export interface Cleared {
  /** How many visits of the history went. */
  historyRemoved: number;
  failed: ClearingKind[];
}

/** Clears one kind after the other; one that fails keeps no other from going. */
export async function clearInTurn(
  calls: readonly ClearBrowsingDataInput[],
  clear: (input: ClearBrowsingDataInput) => Promise<{ historyRemoved: number }>,
): Promise<Cleared> {
  const cleared: Cleared = { historyRemoved: 0, failed: [] };
  for (const call of calls) {
    try {
      cleared.historyRemoved += (await clear(call)).historyRemoved;
    } catch (error) {
      const kind = call.history ? 'history' : call.cache ? 'cache' : 'siteData';
      console.warn(`clearing ${kind} failed`, error);
      cleared.failed.push(kind);
    }
  }
  return cleared;
}
