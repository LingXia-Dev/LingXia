import type { Live, Lx, SignalOptions } from '../index.js';
import type { PageChannel } from '../page.js';
import { LxError } from '../error.js';
import { LX_MOCK_SHAPE } from './lx-mock-shape.js';

/**
 * `F`, or one function standing in for both of its overloads (`lx.pick.file`'s): each argument
 * takes either overload's, optional where the first overload's is, and it returns either result.
 */
type MockOf<F> = F extends { (...args: infer A1): infer R1; (...args: infer A2): infer R2 }
  ? (...args: { [I in keyof A1]: A1[I] | (I extends keyof A2 ? A2[I] : never) }) => R1 | R2
  : F;

/** `T` with every namespace optional, down to its members; a function is given whole or not at all. */
export type LxMockOverrides<T = Lx> = {
  [K in keyof T]?: T[K] extends (...args: never[]) => unknown ? MockOf<T[K]> : T[K] extends object ? LxMockOverrides<T[K]> : T[K];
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
    // Page snapshots enumerate supplied metadata. Keep absent fields out
    // of the snapshot while preserving diagnostics on direct access.
    ownKeys() {
      return Object.keys(overrides ?? {});
    },
    getOwnPropertyDescriptor(_, key) {
      if (overrides && Object.prototype.propertyIsEnumerable.call(overrides, key)) {
        return { configurable: true, enumerable: true, value: overrides[key as string] };
      }
      return undefined;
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

/** The View's end of a channel `createChannelMock` makes, and what Logic sent through it. */
export interface ChannelMock<Send = unknown, Receive = unknown> {
  /** Logic's end: pass it as the channel action's second argument, `mounted.actions.ticker(params, mock.channel)`. */
  readonly channel: PageChannel<Send, Receive>;
  /** Each payload Logic sent, oldest first. */
  readonly sent: readonly Send[];
  /** The View sends `payload`: every `onData` handler hears it. Throws once the channel is closed. */
  push(payload: Receive): void;
  /** The View closes the channel: `closed` settles without an error. */
  close(): void;
  /** Whether either side ended it. */
  readonly isClosed: boolean;
  /** The failure Logic closed it with, if it did. */
  readonly error: LxError | undefined;
}

/**
 * A channel to test a `PageChannel` action with, played from the View's side.
 *
 * ```ts
 * const mock = createChannelMock<Tick, string>();
 * void mounted.actions.ticker({}, mock.channel);
 * mock.push('AAPL');
 * assert.equal(mock.sent.at(-1)?.symbol, 'AAPL');
 * ```
 */
export function createChannelMock<Send = unknown, Receive = unknown>(): ChannelMock<Send, Receive> {
  const sent: Send[] = [];
  // As the bridge carries a payload: a JSON copy.
  const copy = <T>(value: T): T => (value === undefined ? value : JSON.parse(JSON.stringify(value)));
  const handlers = new Set<(payload: Receive) => void>();
  let isClosed = false;
  let error: LxError | undefined;
  let settle!: (outcome: { readonly error?: LxError }) => void;
  const closed = new Promise<{ readonly error?: LxError }>((resolve) => { settle = resolve; });
  const end = (failure?: LxError) => {
    if (isClosed) return false;
    isClosed = true;
    error = failure;
    handlers.clear();
    settle(Object.freeze(failure === undefined ? {} : { error: failure }));
    return true;
  };
  const refuseClosed = (what: string) => {
    // A transport code, which an app's `new LxError` refuses: built as the host builds it.
    if (isClosed) throw Object.assign(new LxError(`${what}: the channel is closed`, { code: 'E_INVALID_STATE' }), { code: 'BRIDGE_STREAM_CLOSED' });
  };
  const channel = {
    send(payload: Send) {
      refuseClosed('channel.send');
      sent.push(copy(payload));
    },
    close(failure?: { code: string; message?: string; reason?: string; data?: unknown }) {
      end(failure === undefined ? undefined : new LxError(failure.message ?? failure.code, {
        code: failure.code, reason: failure.reason, data: failure.data,
      } as never));
    },
    onData(handler: (payload: Receive) => void, options?: SignalOptions) {
      const signal = options?.signal;
      if (isClosed || signal?.aborted) return () => {};
      const entry = (payload: Receive) => handler(payload);
      const off = () => {
        handlers.delete(entry);
        signal?.removeEventListener('abort', off);
      };
      handlers.add(entry);
      signal?.addEventListener('abort', off, { once: true });
      return off;
    },
    closed,
  } as unknown as PageChannel<Send, Receive>;
  return Object.freeze({
    channel: Object.freeze(channel),
    get sent() { return sent.slice(); },
    push(payload: Receive) {
      refuseClosed('push');
      for (const handler of [...handlers]) handler(copy(payload));
    },
    close() { end(); },
    get isClosed() { return isClosed; },
    get error() { return error; },
  });
}
