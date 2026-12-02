import * as React from "react";
import { holdLeaveGuard, type LxChannel, type LxStream } from "@lingxia/bridge";
import { getMethodKey, stableParamKey, toBridgeError } from "@lingxia/bridge/invocation";
import type { DeepReadonly } from "@lingxia/page-runtime";

/** A failed call, stream, channel or leave request, as the GPU View reports it. */
export interface ResourceError {
  readonly code: string;
  readonly message: string;
  readonly reason?: string;
  readonly data?: unknown;
}

function resourceError(error: unknown): ResourceError {
  const bridge = toBridgeError(error);
  return Object.freeze({
    code: bridge.code,
    message: bridge.message ?? "",
    ...(bridge.reason === undefined ? {} : { reason: bridge.reason }),
    ...(bridge.data === undefined ? {} : { data: bridge.data }),
  });
}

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

type Params = [] | [unknown?];

// ---------------------------------------------------------------------------
// useAction
// ---------------------------------------------------------------------------

/** How one `run` settled; an action that returns nothing succeeds with `value` `null`. */
export type ActionOutcome<R> =
  | { readonly ok: true; readonly value: [R] extends [void] ? null : DeepReadonly<R> }
  | { readonly ok: false; readonly error: ResourceError };

export interface ActionResource<P extends unknown[], R> {
  /** The latest `run` is in flight. */
  readonly pending: boolean;
  /** The latest `run`'s failure, or `null`; cleared when the next one starts. */
  readonly error: ResourceError | null;
  /** Calls the action. Never rejects: resolves `{ ok: true, value }` or `{ ok: false, error }`. */
  run(...params: P): Promise<ActionOutcome<R>>;
}

/** One action called from handlers, with its busy and failed state. */
export function useAction<P extends Params, R>(
  action: (...params: P) => Promise<R>,
): ActionResource<P, R> {
  const [state, update] = useResourceState({ pending: false, error: null as ResourceError | null });
  const latest = useLatest(action);
  const ticket = React.useRef(0);
  const run = React.useCallback(
    async (...params: P): Promise<ActionOutcome<R>> => {
      const current = ++ticket.current;
      update({ pending: true, error: null });
      try {
        const value = await latest.current(...params);
        if (current === ticket.current) update({ pending: false });
        return Object.freeze({ ok: true, value: (value ?? null) as never });
      } catch (error) {
        const failure = resourceError(error);
        if (current === ticket.current) update({ pending: false, error: failure });
        return Object.freeze({ ok: false, error: failure });
      }
    },
    [latest, update],
  );
  return { ...state, run };
}

// ---------------------------------------------------------------------------
// useRequest
// ---------------------------------------------------------------------------

export interface RequestResource<T> {
  /** A load is in flight; `value` keeps the previous result until it settles. */
  readonly pending: boolean;
  /** `value` belongs to an earlier load than the one in flight or failed. */
  readonly stale: boolean;
  readonly value: DeepReadonly<T> | null;
  readonly error: ResourceError | null;
  reload(): Promise<void>;
}

/**
 * Loads a unary action on mount and whenever its payload changes. Pass
 * `null` or `false` to pause loading.
 */
export function useRequest<P extends Params, R>(
  action: ((...params: P) => Promise<R>) | null | false,
  ...params: P
): RequestResource<R> {
  const [state, update] = useResourceState({
    pending: false,
    stale: false,
    value: null as DeepReadonly<R> | null,
    error: null as ResourceError | null,
  });
  const paused = action === null || action === false;
  const latest = useLatest({ action, params, value: state.value });
  const ticket = React.useRef(0);
  const reload = React.useCallback(async () => {
    const { action, params } = latest.current;
    if (!action) return;
    const current = ++ticket.current;
    update({ pending: true, stale: latest.current.value !== null, error: null });
    try {
      const value = (await action(...params)) as DeepReadonly<R>;
      if (current === ticket.current) update({ pending: false, stale: false, value, error: null });
    } catch (error) {
      if (current === ticket.current) {
        update({ pending: false, stale: latest.current.value !== null, error: resourceError(error) });
      }
    }
  }, [latest, update]);
  const actionKey = paused ? null : (getMethodKey(action) ?? action);
  const paramsKey = stableParamKey(params[0]);
  React.useEffect(() => {
    if (paused) {
      ticket.current++;
      update({ pending: false });
      return;
    }
    void reload();
    return () => {
      ticket.current++;
    };
  }, [actionKey, paramsKey, paused, reload, update]);
  return { ...state, reload };
}

// ---------------------------------------------------------------------------
// useStream
// ---------------------------------------------------------------------------

export interface StreamResource<P extends unknown[], R, T = unknown> {
  readonly status: "idle" | "streaming" | "completed" | "canceled" | "failed";
  readonly error: ResourceError | null;
  readonly result: DeepReadonly<R> | null;
  /** The latest value the stream yielded; `null` before the first and after a restart. */
  readonly data: DeepReadonly<T> | null;
  start(...params: P): void;
  cancel(): void;
}

/** Runs a streaming action (an `async *` page action) when `start` is called. */
export function useStream<P extends Params, T, R>(
  action: (...params: P) => LxStream<T, R>,
  options?: { onData?: (value: DeepReadonly<T>) => void },
): StreamResource<P, R, T> {
  const [state, update, mounted] = useResourceState({
    status: "idle" as StreamResource<P, R, T>["status"],
    error: null as ResourceError | null,
    result: null as DeepReadonly<R> | null,
    data: null as DeepReadonly<T> | null,
  });
  const latest = useLatest({ action, onData: options?.onData });
  const ticket = React.useRef(0);
  const stream = React.useRef<LxStream<T, R> | undefined>(undefined);

  const cancel = React.useCallback(() => {
    ticket.current++;
    const old = stream.current;
    stream.current = undefined;
    if (old) {
      old.cancel();
      update({ status: "canceled" });
    }
  }, [update]);

  const start = React.useCallback(
    (...params: P) => {
      cancel();
      const current = ++ticket.current;
      const live = () => mounted.current && current === ticket.current;
      const fail = (error: unknown) => {
        stream.current = undefined;
        update({ status: "failed", error: resourceError(error) });
      };
      update({ status: "streaming", error: null, result: null, data: null });
      try {
        const opened = latest.current.action(...params);
        stream.current = opened;
        opened.on("data", (value) => {
          if (!live()) return;
          update({ data: (value ?? null) as DeepReadonly<T> | null });
          latest.current.onData?.(value as DeepReadonly<T>);
        });
        opened.result.then(
          (value) => {
            if (!live()) return;
            stream.current = undefined;
            update({ status: "completed", result: (value ?? null) as DeepReadonly<R> | null });
          },
          (error) => {
            if (!live()) return;
            if (toBridgeError(error).code === "E_ABORT") {
              stream.current = undefined;
              update({ status: "canceled", error: resourceError(error) });
            } else {
              fail(error);
            }
          },
        );
      } catch (error) {
        fail(error);
      }
    },
    [cancel, latest, mounted, update],
  );

  React.useEffect(
    () => () => {
      ticket.current++;
      stream.current?.cancel();
      stream.current = undefined;
    },
    [],
  );
  return { ...state, start, cancel };
}

// ---------------------------------------------------------------------------
// useChannel
// ---------------------------------------------------------------------------

export interface ChannelResource<S = unknown> {
  readonly connecting: boolean;
  readonly connected: boolean;
  readonly error: ResourceError | null;
  /** Opens it again after `close` or a failure. */
  connect(): Promise<void>;
  close(): void;
  /** Throws while disconnected. */
  send(payload: S): void;
}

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

type ChannelOptions<P, T> = { params?: P; onData?: (message: DeepReadonly<T>) => void };

// A page action crosses as JSON, so one passed here is the Logic end of a channel, opened by name.
function openChannel(method: (...args: any[]) => unknown, params: unknown): Promise<LxChannel<unknown, unknown>> {
  const name = (method as { __logicFunc?: unknown }).__logicFunc === true ? getMethodKey(method) : undefined;
  if (name === undefined) {
    return Promise.resolve(params === undefined ? method() : method(params)) as Promise<LxChannel<unknown, unknown>>;
  }
  const channel = window.LingXiaBridge?.raw?.channel;
  if (!channel?.open) return Promise.reject(new Error("LingXiaBridge channel API is not ready"));
  return channel.open(name, params);
}

/** A method that resolves an `LxChannel` (a native route's channel). */
export function useChannel<P, T, S>(
  action: (params: P) => Promise<LxChannel<T, S>>,
  ...args: undefined extends P ? [options?: ChannelOptions<P, T>] : [options: ChannelOptions<P, T>]
): ChannelResource<S>;
/**
 * Opens a two-way channel to a page action written
 * `(params, channel: PageChannel<Send, Receive>)` in Logic, on mount and when
 * `params` change: `onData` hears what Logic sends, `send` takes what it receives.
 */
export function useChannel<P, T, S>(
  action: (params: P, channel: PageChannelEnd<T, S>) => unknown,
  ...args: undefined extends P ? [options?: ChannelOptions<P, T>] : [options: ChannelOptions<P, T>]
): ChannelResource<S>;
export function useChannel(
  action: (...args: any[]) => unknown,
  options?: ChannelOptions<unknown, unknown>,
): ChannelResource<unknown> {
  const [state, update, mounted] = useResourceState({
    connecting: false,
    connected: false,
    error: null as ResourceError | null,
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
    update({ connecting: false, connected: false });
    old?.close();
  }, [update]);

  const connect = React.useCallback(async () => {
    if (busy.current || channel.current) return;
    const current = ++ticket.current;
    const live = () => mounted.current && current === ticket.current;
    busy.current = true;
    update({ connecting: true, connected: false, error: null });
    try {
      const opened = await openChannel(latest.current.action, latest.current.params);
      if (!live()) {
        opened.close();
        return;
      }
      busy.current = false;
      channel.current = opened;
      update({ connecting: false, connected: true });
      opened.on("data", (value) => {
        if (live()) latest.current.onData?.(value as DeepReadonly<unknown>);
      });
      opened.on("close", ({ error }) => {
        if (!live()) return;
        channel.current = undefined;
        update({ connecting: false, connected: false, ...(error ? { error: resourceError(error) } : {}) });
      });
      opened.on("error", (error) => {
        if (live()) update({ error: resourceError(error) });
      });
    } catch (error) {
      if (!live()) return;
      busy.current = false;
      update({ connecting: false, connected: false, error: resourceError(error) });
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

  return { ...state, connect, close, send };
}

// ---------------------------------------------------------------------------
// useLeaveGuard
// ---------------------------------------------------------------------------

export type LeaveReason = "back" | "home";

export interface LeaveGuard {
  /** The request being asked, until `answer` is called. */
  readonly pending: LeaveReason | null;
  /** How many requests reached this guard. */
  readonly requests: number;
  readonly error: ResourceError | null;
  /** `true` lets the user leave, `false` keeps the page. */
  answer(leave: boolean): void;
  /** Asks to leave as the user's back or home would: every guard is asked first. */
  request(reason: LeaveReason): void;
}

type LeaveWindow = Window & { __lingxiaDispatchLeaveRequest?: (reason: LeaveReason) => void };

/**
 * Holds the page against back and home while enabled. A request sets
 * `pending`; show your confirmation and call `answer`.
 */
export function useLeaveGuard(options: boolean | { enabled: boolean }): LeaveGuard {
  const enabled = typeof options === "boolean" ? options : options.enabled;
  const [state, update] = useResourceState({
    pending: null as LeaveReason | null,
    requests: 0,
    error: null as ResourceError | null,
  });
  const resolver = React.useRef<((leave: boolean) => void) | undefined>(undefined);

  const answer = React.useCallback(
    (leave: boolean) => {
      const resolve = resolver.current;
      resolver.current = undefined;
      if (!resolve) return;
      update({ pending: null });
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
          update((prev) => ({ pending: reason, requests: prev.requests + 1 }));
        }),
    );
    return () => {
      release();
      answer(false);
    };
  }, [enabled, answer, update]);

  const request = React.useCallback((reason: LeaveReason) => {
    const dispatch = (window as LeaveWindow).__lingxiaDispatchLeaveRequest;
    if (!dispatch) throw new Error("useLeaveGuard: the page bridge is not ready");
    dispatch(reason);
  }, []);

  return { ...state, answer, request };
}
