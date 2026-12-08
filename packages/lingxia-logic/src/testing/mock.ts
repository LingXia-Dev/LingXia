import type { Live, Lx, SignalOptions } from '../index.js';
import { LxError } from '../error.js';
import { LX_MOCK_SHAPE } from './lx-mock-shape.js';

/** `T` with every namespace optional, down to its members; a function is given whole or not at all. */
export type LxMockOverrides<T = Lx> = {
  [K in keyof T]?: T[K] extends (...args: never[]) => unknown ? T[K] : T[K] extends object ? LxMockOverrides<T[K]> : T[K];
};

function notSupported(path: string): LxError {
  return new LxError(`${path} is not mocked: give it in createLxMock({ ... })`, { code: 'E_NOT_SUPPORTED' });
}

function stand(path: string, overrides: Record<string, unknown> | undefined): unknown {
  return new Proxy(Object.create(null) as Record<string, unknown>, {
    get(_, key) {
      if (typeof key !== 'string') return undefined;
      const member = `${path}.${key}`;
      const given = overrides?.[key];
      const kind = LX_MOCK_SHAPE[member];
      if (given !== undefined) {
        // A namespace given in part still stands in for the members it leaves out.
        if (kind === 'namespace' && typeof given === 'object' && given !== null) {
          return stand(member, given as Record<string, unknown>);
        }
        return given;
      }
      switch (kind) {
        case 'namespace':
          return stand(member, undefined);
        case 'async':
          return () => Promise.reject(notSupported(member));
        case 'sync':
          return () => {
            throw notSupported(member);
          };
        case 'value':
          throw notSupported(member);
        default:
          return undefined;
      }
    },
    has(_, key) {
      return typeof key === 'string' && (`${path}.${key}` in LX_MOCK_SHAPE || (overrides !== undefined && key in overrides));
    },
  });
}

/**
 * An `lx` for a Node test. Members you give answer as given; any other member
 * rejects (a synchronous one throws, a property read throws) `E_NOT_SUPPORTED`
 * naming itself. Install it with `setLx` from `@lingxia/logic/testing`, or pass
 * it to `mount`.
 * @example
 * ```ts
 * const lx = createLxMock({ pick: { file: async () => ({ status: 'ok', file }) } });
 * ```
 */
export function createLxMock(overrides: LxMockOverrides = {}): Lx {
  return stand('lx', overrides as Record<string, unknown>) as Lx;
}

/** A `Live` a test drives: `set` changes it and calls each watcher. */
export interface LiveValue<T> extends Live<T> {
  /** Change the value; watchers are called when it differs from the current one (`Object.is`). */
  set(value: T): void;
}

/**
 * A `Live<T>` to hand `createLxMock` for a member such as `lx.device.timeZone`; `set` plays
 * the host reporting a change.
 * @example
 * ```ts
 * const zone = liveValue('Asia/Shanghai');
 * const lx = createLxMock({ device: { timeZone: zone } });
 * zone.set('Europe/Berlin');
 * ```
 */
export function liveValue<T>(initial: T): LiveValue<T> {
  let value = initial;
  const watchers = new Set<(value: T) => void>();
  return Object.freeze({
    get: () => value,
    watch(callback: (value: T) => void, options?: SignalOptions) {
      if (typeof callback !== 'function') throw new TypeError('watch takes a callback');
      const signal = options?.signal;
      if (signal?.aborted) return () => {};
      // Its own entry, so one callback watching twice is two watchers.
      const entry = (next: T) => callback(next);
      const stop = () => {
        watchers.delete(entry);
        signal?.removeEventListener('abort', stop);
      };
      watchers.add(entry);
      signal?.addEventListener('abort', stop, { once: true });
      callback(value);
      return stop;
    },
    set(next: T) {
      if (Object.is(next, value)) return;
      value = next;
      for (const entry of [...watchers]) if (watchers.has(entry)) entry(value);
    },
  });
}
