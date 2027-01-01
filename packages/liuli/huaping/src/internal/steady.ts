import { useRef } from '@lingxia/view';
import type { LiveDrawing } from './useDrawing';

function isAlike(a: object, b: object): boolean {
  if (a === b) return true;
  if (a instanceof Set && b instanceof Set) return a.size === b.size && [...a].every(each => b.has(each));
  const [was, is] = [a, b] as Record<string, unknown>[];
  const keys = Object.keys(is);
  return Array.isArray(a) === Array.isArray(b) && keys.length === Object.keys(was).length && keys.every(key => Object.is(was[key], is[key]));
}

/** The object of the render before as long as it holds the same: whatever was made from it then need not run again. */
export function useSteady<T extends object>(value: T): T {
  const kept = useRef(value);
  if (!isAlike(kept.current, value)) kept.current = value;
  return kept.current;
}

/** The same with functions that stay the same from render to render, each calling the latest one. */
export function useSteadyCalls<T extends object>(calls: T): T {
  type Call = (...args: readonly unknown[]) => unknown;
  const latest = useRef(calls);
  latest.current = calls;
  const standIns = useRef<Record<string, Call>>({});
  return Object.fromEntries(Object.entries(calls).map(([name, value]) => [name, typeof value === 'function' ? (standIns.current[name] ??= (...args) => (latest.current as Record<string, Call | undefined>)[name]?.(...args)) : value])) as T;
}

/** A live drawing that is the same object until something of it changes: a pan or a drag then leaves the bars around the board alone. */
export const useSteadyLive = (live: LiveDrawing): LiveDrawing => useSteady(useSteadyCalls(live));
