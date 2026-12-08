import * as React from "react";
import { holdLeaveGuard, type ActionFailure, type LxChannel, type LxError, type LxStream } from "../bridge/index.js";
import { getMethodKey, stableParamKey, toLxError } from "../bridge/invocation.js";
import type { DeepReadonly } from "../runtime/index.js";

function resourceError(error: unknown): LxError {
  const lx = toLxError(error);
  return Object.freeze({
    name: lx.name,
    code: lx.code,
    message: lx.message,
    ...(lx.reason === undefined ? {} : { reason: lx.reason }),
    ...(lx.data === undefined ? {} : { data: lx.data }),
  });
}

const ABORTED: LxError = Object.freeze({ name: "AbortError", code: "E_ABORT", message: "canceled" });

/** Keeps a resource's state and whether its component is still mounted. */
function useResourceState<S>(initial: S) {
  const [state, setState] = React.useState(initial);
  const mounted = React.useRef(false);
  React.useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
    };
  }, []);
  const update = React.useCallback((patch: Partial<S> | ((prev: S) => Partial<S>)) => {
    if (!mounted.current) return;
    setState((prev) => ({ ...prev, ...(typeof patch === "function" ? patch(prev) : patch) }));
  }, []);
  return [state, update, mounted] as const;
}

/** The latest value, read from callbacks that must not change identity. */
function useLatest<T>(value: T) {
  const ref = React.useRef(value);
  ref.current = value;
  return ref;
}

function isStream(value: unknown): value is LxStream<unknown, unknown> {
  const candidate = value as { on?: unknown; cancel?: unknown; result?: unknown } | null;
  return (
    typeof candidate === "object" &&
    candidate !== null &&
    typeof candidate.on === "function" &&
    typeof candidate.cancel === "function" &&
    candidate.result instanceof Promise
  );
}

// A page action takes at most one JSON payload; an absent one is not sent as `undefined`.
function call(action: (...args: any[]) => unknown, params: unknown): unknown {
  return params === undefined ? action() : action(params);
}

type Params = [] | [unknown?];
type Pending = "pending" | "streaming";
const isPending = (status: string) => status === "pending" || status === "streaming";

/** What a unary action settles with: `null` for one that returns nothing, as JSON carries it. */
type Settled<R> = [R] extends [void] ? null : DeepReadonly<R>;
type Unpending<S> = S & { readonly pending: false };
/** Drops `value` from every member of a resource union: what a resource with `onData` gives. */
type WithoutValue<T> = T extends unknown ? Omit<T, "value"> : never;

// ---------------------------------------------------------------------------
// useRequest
// ---------------------------------------------------------------------------

/** `useRequest` on a unary action; narrow on `status`. `pending`: a load is in flight. */
export type RequestResource<T, E = LxError> = (
  | Unpending<{ readonly status: "idle"; readonly value: Settled<T> | null; readonly stale: false; readonly error: null }>
  | { readonly status: "pending"; readonly pending: true; readonly value: Settled<T> | null; readonly stale: boolean; readonly error: null }
  | Unpending<{ readonly status: "done"; readonly value: Settled<T>; readonly stale: false; readonly error: null }>
  | Unpending<{ readonly status: "failed"; readonly value: Settled<T> | null; readonly stale: boolean; readonly error: E }>
) & {
  /** Load again with the same params; resolves when it settles. */
  reload(): Promise<void>;
};

/** `useRequest` on a streaming action: `value` is the latest item, `result` the stream's return once `done`. */
export type StreamRequestResource<T, R, E = LxError> = (
  | Unpending<{ readonly status: "idle"; readonly value: DeepReadonly<T> | null; readonly result: null; readonly stale: false; readonly error: null }>
  | { readonly status: "pending"; readonly pending: true; readonly value: DeepReadonly<T> | null; readonly result: null; readonly stale: boolean; readonly error: null }
  | { readonly status: "streaming"; readonly pending: true; readonly value: DeepReadonly<T>; readonly result: null; readonly stale: false; readonly error: null }
  | Unpending<{ readonly status: "done"; readonly value: DeepReadonly<T> | null; readonly result: DeepReadonly<R>; readonly stale: boolean; readonly error: null }>
  | Unpending<{ readonly status: "failed"; readonly value: DeepReadonly<T> | null; readonly result: null; readonly stale: boolean; readonly error: E }>
) & { reload(): Promise<void> };

/** Options of `useRequest`: the payload (`params`, compared as JSON), and `enabled: false` to hold off loading. */
export type RequestOptions<P extends unknown[]> = { enabled?: boolean } & (P extends []
  ? { params?: never }
  : [] extends P
    ? { params?: P[0] }
    : { params: P[0] });

type RequestStatus = "idle" | "pending" | "streaming" | "done" | "failed";

/** Loads an action on mount and again when `params` change; a reload keeps `value` and sets `stale`. */
export function useRequest<P extends Params, T, R, E = LxError>(
  action: ((...params: P) => LxStream<T, R>) & ActionFailure<E>,
  ...options: [] extends P ? [options?: RequestOptions<P>] : [options: RequestOptions<P>]
): StreamRequestResource<T, R, E>;
export function useRequest<P extends Params, R, E = LxError>(
  action: ((...params: P) => Promise<R>) & ActionFailure<E>,
  ...options: [] extends P ? [options?: RequestOptions<P>] : [options: RequestOptions<P>]
): RequestResource<R, E>;
export function useRequest(
  action: (...params: any[]) => unknown,
  options?: { params?: unknown; enabled?: boolean },
): RequestResource<unknown> | StreamRequestResource<unknown, unknown> {
  const [state, update] = useResourceState({
    status: "idle" as RequestStatus,
    stream: false,
    value: null as unknown,
    result: null as unknown,
    stale: false,
    error: null as LxError | null,
  });
  const enabled = options?.enabled ?? true;
  const latest = useLatest({ action, params: options?.params, enabled });
  const ticket = React.useRef(0);
  const running = React.useRef<LxStream<unknown, unknown> | undefined>(undefined);

  const stop = React.useCallback(() => {
    ticket.current++;
    const old = running.current;
    running.current = undefined;
    old?.cancel();
  }, []);

  const reload = React.useCallback(async () => {
    if (!latest.current.enabled) return;
    stop();
    const current = ticket.current;
    const live = () => current === ticket.current;
    update((prev) => ({ status: "pending", stale: prev.value !== null, result: null, error: null }));
    let fresh = false;
    try {
      const pending = call(latest.current.action, latest.current.params);
      if (!isStream(pending)) {
        const value = (await pending) ?? null;
        if (live()) update({ status: "done", stream: false, value, stale: false });
        return;
      }
      running.current = pending;
      update({ stream: true });
      pending.on("data", (item) => {
        if (!live()) return;
        fresh = true;
        update({ status: "streaming", value: item ?? null, stale: false });
      });
      const result = (await pending.result) ?? null;
      if (!live()) return;
      running.current = undefined;
      update((prev) => ({ status: "done", result, stale: !fresh && prev.value !== null }));
    } catch (error) {
      if (!live()) return;
      running.current = undefined;
      update((prev) => ({
        status: "failed",
        stale: !fresh && prev.value !== null,
        error: resourceError(error),
      }));
    }
  }, [latest, stop, update]);

  const actionKey = getMethodKey(action) ?? action;
  const paramsKey = stableParamKey(options?.params);
  React.useEffect(() => {
    if (!enabled) {
      stop();
      update((prev) => (isPending(prev.status) ? { status: "idle", stale: false, error: null } : {}));
      return;
    }
    void reload();
    return stop;
  }, [actionKey, paramsKey, enabled, reload, stop, update]);

  const { stream, result, ...shown } = state;
  return {
    ...shown,
    ...(stream ? { result } : {}),
    pending: isPending(state.status),
    reload,
  } as RequestResource<unknown>;
}

// ---------------------------------------------------------------------------
// useAction
// ---------------------------------------------------------------------------

/** How one `run` settled; an action that returns nothing succeeds with `value` `null`, as JSON carries it. */
export type ActionOutcome<R, E = LxError> =
  | { readonly ok: true; readonly value: Settled<R> }
  | { readonly ok: false; readonly error: E };

/** `useAction` on a unary action; narrow on `status`. `pending`: the latest `run` is in flight. */
export type ActionResource<P extends unknown[], R, E = LxError> = (
  | Unpending<{ readonly status: "idle"; readonly value: null; readonly error: null }>
  | { readonly status: "pending"; readonly pending: true; readonly value: null; readonly error: null }
  | Unpending<{ readonly status: "done"; readonly value: Settled<R>; readonly error: null }>
  | Unpending<{ readonly status: "failed"; readonly value: null; readonly error: E }>
) & {
  /** Calls the action. Never rejects: resolves `{ ok: true, value }`, or `{ ok: false, error }` as `error` also shows. */
  run(...params: P): Promise<ActionOutcome<R, E>>;
};

/** `useAction` on a streaming action: `value` is the latest item, `result` the return once `done`. */
export type StreamActionResource<P extends unknown[], T, R, E = LxError> = (
  | Unpending<{ readonly status: "idle"; readonly value: null; readonly result: null; readonly error: null }>
  | { readonly status: "pending"; readonly pending: true; readonly value: null; readonly result: null; readonly error: null }
  | { readonly status: "streaming"; readonly pending: true; readonly value: DeepReadonly<T>; readonly result: null; readonly error: null }
  | Unpending<{ readonly status: "done"; readonly value: DeepReadonly<T> | null; readonly result: DeepReadonly<R>; readonly error: null }>
  | Unpending<{ readonly status: "failed"; readonly value: DeepReadonly<T> | null; readonly result: null; readonly error: E }>
  | Unpending<{ readonly status: "canceled"; readonly value: DeepReadonly<T> | null; readonly result: null; readonly error: null }>
) & {
  /** Starts the stream, canceling one running. Never rejects: resolves with the return value, or the failure (`E_ABORT` when canceled). */
  run(...params: P): Promise<ActionOutcome<R, E>>;
  cancel(): void;
};

type ActionStatus = "idle" | Pending | "done" | "failed" | "canceled";
type Outcome = ActionOutcome<unknown>;

/**
 * One action run from handlers, with its state. On a stream, `onData` takes each item instead of
 * `value`, so the page does not render per item.
 */
export function useAction<P extends Params, T, R, E = LxError>(
  action: ((...params: P) => LxStream<T, R>) & ActionFailure<E>,
  options: { onData: (item: DeepReadonly<T>) => void },
): WithoutValue<StreamActionResource<P, T, R, E>>;
export function useAction<P extends Params, T, R, E = LxError>(
  action: ((...params: P) => LxStream<T, R>) & ActionFailure<E>,
): StreamActionResource<P, T, R, E>;
export function useAction<P extends Params, R, E = LxError>(
  action: ((...params: P) => Promise<R>) & ActionFailure<E>,
): ActionResource<P, R, E>;
export function useAction(
  action: (...params: any[]) => unknown,
  options?: { onData?: (item: unknown) => void },
): ActionResource<Params, unknown> | WithoutValue<StreamActionResource<Params, unknown, unknown>> {
  const [state, update] = useResourceState({
    status: "idle" as ActionStatus,
    stream: false,
    value: null as unknown,
    result: null as unknown,
    error: null as LxError | null,
  });
  const latest = useLatest({ action, onData: options?.onData });
  const ticket = React.useRef(0);
  const running = React.useRef<{ stream: LxStream<unknown, unknown>; settle: (outcome: Outcome) => void } | undefined>(
    undefined,
  );

  // Stops the running stream; its `run` resolves `E_ABORT` even if the stream never reports one.
  const abort = React.useCallback(() => {
    const old = running.current;
    running.current = undefined;
    if (!old) return false;
    old.stream.cancel();
    old.settle(Object.freeze({ ok: false, error: ABORTED }));
    return true;
  }, []);

  const cancel = React.useCallback(() => {
    ticket.current++;
    if (abort()) update({ status: "canceled" });
  }, [abort, update]);

  const run = React.useCallback(
    (...params: Params): Promise<Outcome> => {
      abort();
      const current = ++ticket.current;
      const live = () => current === ticket.current;
      const fail = (error: unknown): Outcome => {
        const failure = resourceError(error);
        if (live()) update({ status: "failed", error: failure });
        return Object.freeze({ ok: false, error: failure });
      };
      update({ status: "pending", value: null, result: null, error: null });
      let pending: unknown;
      try {
        pending = call(latest.current.action, params[0]);
      } catch (error) {
        return Promise.resolve(fail(error));
      }
      if (!isStream(pending)) {
        return Promise.resolve(pending).then(
          (value) => {
            const settled = value ?? null;
            if (live()) update({ status: "done", stream: false, value: settled });
            return Object.freeze({ ok: true, value: settled as never });
          },
          fail,
        );
      }
      const stream = pending;
      update({ stream: true });
      return new Promise<Outcome>((resolve) => {
        let settled = false;
        const settle = (outcome: Outcome) => {
          if (settled) return;
          settled = true;
          if (running.current?.stream === stream) running.current = undefined;
          resolve(outcome);
        };
        running.current = { stream, settle };
        let streaming = false;
        stream.on("data", (item) => {
          if (!live()) return;
          const onData = latest.current.onData;
          if (!onData) {
            update({ status: "streaming", value: item ?? null });
            return;
          }
          if (!streaming) update({ status: "streaming" });
          streaming = true;
          onData(item);
        });
        stream.result.then(
          (value) => {
            const result = value ?? null;
            if (live()) update({ status: "done", result });
            settle(Object.freeze({ ok: true, value: result as never }));
          },
          (error) => {
            const failure = resourceError(error);
            if (live()) {
              update(failure.code === "E_ABORT" ? { status: "canceled" } : { status: "failed", error: failure });
            }
            settle(Object.freeze({ ok: false, error: failure }));
          },
        );
      });
    },
    [abort, latest, update],
  );

  React.useEffect(
    () => () => {
      ticket.current++;
      abort();
    },
    [abort],
  );

  const { stream, value, result, ...shown } = state;
  return {
    ...shown,
    ...(stream && options?.onData ? {} : { value }),
    ...(stream ? { result } : {}),
    pending: isPending(state.status),
    run,
    cancel,
  } as ActionResource<Params, unknown>;
}

// ---------------------------------------------------------------------------
// useChannel
// ---------------------------------------------------------------------------

/** A channel opened by `useChannel`; narrow on `status`. `value` is the latest message, absent with `onData`. */
export type ChannelResource<T = unknown, S = unknown, E = LxError> = (
  | Unpending<{ readonly status: "closed"; readonly value: DeepReadonly<T> | null; readonly error: null }>
  | { readonly status: "connecting"; readonly pending: true; readonly value: DeepReadonly<T> | null; readonly error: null }
  | Unpending<{ readonly status: "connected"; readonly value: DeepReadonly<T> | null; readonly error: null }>
  | Unpending<{ readonly status: "failed"; readonly value: DeepReadonly<T> | null; readonly error: E }>
) & {
  connect(): Promise<void>;
  /** Closes the channel and keeps it closed across renders until `connect()`. */
  close(): void;
  /** Throws while not connected. */
  send(payload: S): void;
};

/** The Logic end of a page channel, shaped as `PageChannel<Send, Receive>`. */
interface PageChannelEnd<Send, Receive> {
  send(payload: Send): void;
  close(error?: { code: string; message: string; reason?: string; data?: unknown }): void;
  on(event: "data", handler: (payload: Receive) => void): () => void;
  on(
    event: "close",
    handler: (event: { error?: { code: string; message: string; reason?: string; data?: unknown } }) => void,
  ): () => void;
}

type ChannelOptions<P> = undefined extends P ? [options?: { params?: P }] : [options: { params: P }];
type ChannelDataOptions<P, T> = undefined extends P
  ? [options: { params?: P; onData: (message: DeepReadonly<T>) => void }]
  : [options: { params: P; onData: (message: DeepReadonly<T>) => void }];

// A page action crosses as JSON, so one passed here is the Logic end of a channel, opened by name.
function openChannel(method: (...args: any[]) => unknown, params: unknown): Promise<LxChannel<unknown, unknown>> {
  const name = (method as { __logicFunc?: unknown }).__logicFunc === true ? getMethodKey(method) : undefined;
  if (name === undefined) {
    return Promise.resolve(call(method, params)) as Promise<LxChannel<unknown, unknown>>;
  }
  const channel = window.LingXiaBridge?.raw?.channel;
  if (!channel?.open) return Promise.reject(new Error("LingXiaBridge channel API is not ready"));
  return channel.open(name, params);
}

/** A method that resolves an `LxChannel` (a native route's channel). */
export function useChannel<P, T, S>(
  action: (params: P) => Promise<LxChannel<T, S>>,
  ...options: ChannelDataOptions<P, T>
): WithoutValue<ChannelResource<T, S>>;
export function useChannel<P, T, S>(
  action: (params: P) => Promise<LxChannel<T, S>>,
  ...options: ChannelOptions<P>
): ChannelResource<T, S>;
/**
 * Opens a two-way channel to a page action written `(params, channel: PageChannel<Send, Receive>)`
 * in Logic after commit, and again when `params` change; unmounting closes it.
 */
export function useChannel<P, T, S, E = LxError>(
  action: ((params: P, channel: PageChannelEnd<T, S>) => unknown) & ActionFailure<E>,
  ...options: ChannelDataOptions<P, T>
): WithoutValue<ChannelResource<T, S, E>>;
export function useChannel<P, T, S, E = LxError>(
  action: ((params: P, channel: PageChannelEnd<T, S>) => unknown) & ActionFailure<E>,
  ...options: ChannelOptions<P>
): ChannelResource<T, S, E>;
export function useChannel(
  action: (...args: any[]) => unknown,
  options?: { params?: unknown; onData?: (message: unknown) => void },
): ChannelResource | WithoutValue<ChannelResource> {
  const [state, update, mounted] = useResourceState({
    status: "closed" as "closed" | "connecting" | "connected" | "failed",
    value: null as unknown,
    error: null as LxError | null,
  });
  const latest = useLatest({ action, params: options?.params, onData: options?.onData });
  const ticket = React.useRef(0);
  const channel = React.useRef<LxChannel<unknown, unknown> | undefined>(undefined);
  const busy = React.useRef(false);

  const close = React.useCallback(() => {
    ticket.current++;
    busy.current = false;
    const old = channel.current;
    channel.current = undefined;
    update({ status: "closed", error: null });
    old?.close();
  }, [update]);

  const connect = React.useCallback(async () => {
    if (busy.current || channel.current) return;
    const current = ++ticket.current;
    const live = () => mounted.current && current === ticket.current;
    const fail = (error: unknown) => update({ status: "failed", error: resourceError(error) });
    busy.current = true;
    update({ status: "connecting", error: null });
    try {
      const opened = await openChannel(latest.current.action, latest.current.params);
      if (!live()) {
        opened.close();
        return;
      }
      busy.current = false;
      channel.current = opened;
      update({ status: "connected" });
      opened.on("data", (message) => {
        if (!live()) return;
        const onData = latest.current.onData;
        if (onData) onData(message);
        else update({ value: message ?? null });
      });
      opened.on("close", ({ error }) => {
        if (!live()) return;
        channel.current = undefined;
        if (error) fail(error);
        else update({ status: "closed" });
      });
      opened.on("error", (error) => {
        if (!live()) return;
        // A failed channel is done: drop it so `connect()` opens a fresh one.
        ticket.current++;
        channel.current = undefined;
        fail(error);
        opened.close();
      });
    } catch (error) {
      if (!live()) return;
      busy.current = false;
      fail(error);
    }
  }, [latest, mounted, update]);

  const send = React.useCallback((payload: unknown) => {
    if (!channel.current) throw new Error("useChannel: the channel is not connected");
    channel.current.send(payload);
  }, []);

  const actionKey = getMethodKey(action) ?? action;
  const paramsKey = stableParamKey(options?.params);
  React.useEffect(() => {
    void connect();
    return close;
  }, [actionKey, paramsKey, connect, close]);

  const { value, ...shown } = state;
  return {
    ...shown,
    ...(options?.onData ? {} : { value }),
    pending: state.status === "connecting",
    connect,
    close,
    send,
  } as ChannelResource;
}

// ---------------------------------------------------------------------------
// useConfirmLeave
// ---------------------------------------------------------------------------

export type LeaveReason = "back" | "home";

export interface LeaveGuard {
  /** The request being asked, until `answer` is called. */
  readonly leaving: LeaveReason | null;
  /** How many requests reached this guard. */
  readonly requests: number;
  readonly error: LxError | null;
  /** `true` lets the user leave, `false` keeps the page. */
  answer(leave: boolean): void;
  /** Asks to leave as the user's back or home would: every guard is asked first. */
  request(reason: LeaveReason): void;
}

type LeaveWindow = Window & { __lingxiaDispatchLeaveRequest?: (reason: LeaveReason) => void };

/**
 * While `enabled` (by default), Back and Home ask before leaving: `leaving` names which, and
 * `answer(true)` leaves. Nested guards answer newest first.
 */
export function useConfirmLeave(options?: { enabled?: boolean }): LeaveGuard {
  const enabled = options?.enabled ?? true;
  const [state, update] = useResourceState({
    leaving: null as LeaveReason | null,
    requests: 0,
    error: null as LxError | null,
  });
  const resolver = React.useRef<((leave: boolean) => void) | undefined>(undefined);

  const answer = React.useCallback(
    (leave: boolean) => {
      const resolve = resolver.current;
      resolver.current = undefined;
      if (!resolve) return;
      update({ leaving: null });
      resolve(leave);
    },
    [update],
  );

  React.useEffect(() => {
    if (!enabled) return undefined;
    const release = holdLeaveGuard(
      ({ reason }) =>
        new Promise<boolean>((resolve) => {
          resolver.current = resolve;
          update((prev) => ({ leaving: reason, requests: prev.requests + 1 }));
        }),
    );
    return () => {
      release();
      answer(false);
    };
  }, [enabled, answer, update]);

  const request = React.useCallback((reason: LeaveReason) => {
    const dispatch = (window as LeaveWindow).__lingxiaDispatchLeaveRequest;
    if (!dispatch) throw new Error("useConfirmLeave: the page bridge is not ready");
    dispatch(reason);
  }, []);

  return { ...state, answer, request };
}
