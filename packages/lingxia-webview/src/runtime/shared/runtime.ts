import { type ActionFailure, type BridgeErrorCode, type LxError, type StateInfo, type LxStream } from "../../bridge/index.js";

export type ActionMap = Record<string, (...args: never[]) => unknown>;
/**
 * What a call takes after its payload, as `fetch` does. `signal` aborting cancels the call: Logic is
 * told, and the call (a stream's `result` and iteration) rejects with the signal's `reason`; an
 * already aborted signal sends nothing.
 */
export interface CallOptions { readonly signal?: AbortSignal }
/** A call with its payload, then its options: `actions.load({ page }, { signal })`, or `actions.refresh({ signal })` without a payload. */
type Callable<P extends unknown[], T> = ((...args: [...P, options: CallOptions]) => T) & ((...args: P) => T);
/**
 * The View's side of a page action: at most one JSON payload, then `{ signal }`; unary actions
 * acknowledge completion, generators arrive as a stream handle. Each carries
 * `E`, what it fails with, for the resource hooks.
 */
export type PageActions<A extends ActionMap, E = LxError> = {
  readonly [K in keyof A]: A[K] extends (...args: infer P) => infer R
    ? number extends P["length"]
      ? Callable<[payload?: unknown], ViewActionResult<R>> & ActionFailure<E>
      : P extends [] | [unknown] | [unknown?]
        ? Callable<P, ViewActionResult<R>> & ActionFailure<E>
        : P extends [unknown, PageChannelLike]
          ? ((...args: P) => Promise<void>) & ActionFailure<E>
          : (error: "a page action takes at most one JSON payload") => never
    : never;
};
/**
 * A page's View side, as the GPU View's `View`: from its `definePage` type
 * (`View<typeof page>`, with `import type page from './index.ts'`), or from
 * separate action and data types (`View<Actions, Data>`).
 */
export type View<A = ActionMap, D = Snapshot> = A extends {
  readonly __lxPage: infer L;
  readonly data: infer PD;
  readonly actions: infer PA extends ActionMap;
}
  ? { readonly data: DeepReadonly<PD>; readonly actions: PageActions<PA, L extends { readonly errors: infer PE } ? (unknown extends PE ? LxError : PE | TransportError) : LxError> }
  : { readonly data: DeepReadonly<D>; readonly actions: PageActions<A extends ActionMap ? A : ActionMap> };
/** A transport failure, one member per `BRIDGE_*` code, which any action can reject with. */
type TransportError = { [C in BridgeErrorCode]: LxError<C> }[BridgeErrorCode];
/** The Logic end of a channel (`PageChannel`): such an action opens with `useChannel`. */
type PageChannelLike = { send(payload: never): void; close(error?: never): void };
type ViewActionResult<R> =
  R extends LxStream<any, any>
    ? R
    : R extends AsyncGenerator<infer T, infer TReturn, any>
      ? LxStream<T, TReturn>
      : Promise<Awaited<R>>;
export type Snapshot = Record<string, unknown>;

/**
 * What a View reads of its page's data: Logic owns it, so every level is
 * readonly. Keep editable state (a form draft) in the View and send it with
 * an action.
 */
export type DeepReadonly<T> = T extends (...args: never[]) => unknown
  ? T
  : T extends object
    ? { readonly [K in keyof T]: DeepReadonly<T[K]> }
    : T;
export type Listener = () => void;
type BridgeMode = "call" | "stream";
type PageBridgeMetadata = {
  __names: string[];
  __modes?: Record<string, BridgeMode>;
  [key: string]: unknown;
};

let snapshot: Snapshot = {};
let stateInfo: StateInfo = { rev: -1, initial: true };
let subscribed = false;
let subscribeRetryTimer: ReturnType<typeof setTimeout> | null = null;
let snapshotRetryTimer: ReturnType<typeof setTimeout> | null = null;
let snapshotRetries = 0;
/**
 * The host pushes a page's first state at bridge-ready, so the request is only
 * a fallback: a few tries, backing off, then stop. A page with no Logic never
 * answers, and must not be asked for the life of the page.
 */
const MAX_SNAPSHOT_RETRIES = 3;
let initialSnapshotResolved = false;
let actions: ActionMap | null = null;
let snapshotRequestInFlight = false;
const listeners = new Set<Listener>();
/** The state and actions `mockView` stands in for the page's, in a View test; `null` reads the page. */
let mocked: { snapshot: Snapshot; actions: ActionMap } | null = null;

/** Used by `@lingxia/webview/testing`: put `page` in place of the real page's state and actions. */
export function setMockedPage(page: { snapshot: Snapshot; actions: ActionMap } | null): void {
  mocked = page;
  // Leaving the mock re-renders nothing: a component still mounted would read a page no test has.
  if (page) notifyListeners();
}

function notifyListeners(): void {
  listeners.forEach((listener) => {
    try {
      listener();
    } catch {
      // Ignore listener errors to avoid breaking state fanout.
    }
  });
}

/**
 * In a dev session the page data is frozen, so a View that writes to it fails
 * at the write instead of drifting from Logic until the next update. Each
 * push is a fresh copy, so nothing else holds these objects.
 */
function isDevSession(): boolean {
  return typeof window !== "undefined" && window.__LX_BRIDGE_CFG?.dev === true;
}

function deepFreeze(value: unknown): void {
  if (!value || typeof value !== "object" || Object.isFrozen(value)) return;
  Object.freeze(value);
  for (const key of Object.keys(value)) {
    deepFreeze((value as Record<string, unknown>)[key]);
  }
}

function updateSnapshot(next: unknown, info: StateInfo): void {
  snapshot = next && typeof next === "object" ? (next as Snapshot) : {};
  if (isDevSession()) deepFreeze(snapshot);
  stateInfo = info;
  notifyListeners();
}

function scheduleSubscribeRetry(): void {
  if (subscribeRetryTimer !== null || subscribed) return;
  subscribeRetryTimer = setTimeout(() => {
    subscribeRetryTimer = null;
    ensurePageBridgeSubscription();
  }, 10);
}

/**
 * Retry the snapshot request itself. The subscription is already in place, so
 * retrying it (as this used to) returned at once and never asked again; the
 * page then relied on the host's own push at bridge-ready.
 */
function scheduleSnapshotRetry(): void {
  if (snapshotRetryTimer !== null || snapshotRetries >= MAX_SNAPSHOT_RETRIES) return;
  snapshotRetries += 1;
  snapshotRetryTimer = setTimeout(() => {
    snapshotRetryTimer = null;
    requestInitialSnapshot(window.LingXiaBridge);
  }, 250 * 2 ** (snapshotRetries - 1));
}

function requestInitialSnapshot(bridge: Window["LingXiaBridge"] | undefined): void {
  if (stateInfo.rev >= 0) initialSnapshotResolved = true;
  if (initialSnapshotResolved || snapshotRequestInFlight) return;
  if (!bridge?.raw?.call) {
    scheduleSnapshotRetry();
    return;
  }
  snapshotRequestInFlight = true;
  bridge
    .raw.call("state.getSnapshot", { scope: "page" })
    .then(() => {
      initialSnapshotResolved = true;
    })
    .catch(() => {
      scheduleSnapshotRetry();
    })
    .finally(() => {
      snapshotRequestInFlight = false;
    });
}

export function ensurePageBridgeSubscription(): void {
  if (subscribed) return;
  const bridge = window.LingXiaBridge;
  const subscribeState = bridge?.state?.subscribe;
  if (!subscribeState) {
    scheduleSubscribeRetry();
    return;
  }
  subscribeState((next, info) => {
    updateSnapshot(next, info);
  });
  subscribed = true;
  requestInitialSnapshot(bridge);
}

export function subscribePageSnapshot(listener: Listener): () => void {
  if (!mocked) ensurePageBridgeSubscription();
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}

/** Whether the page's first state has arrived. Flips once per document. */
export function isPageReady(): boolean {
  if (mocked) return true;
  ensurePageBridgeSubscription();
  return stateInfo.rev >= 0;
}

/**
 * Resolves once the page's first state has arrived — the host pushes it at
 * bridge-ready, before `onLoad`, carrying the page's `data` defaults — so a
 * page can mount with its data whole. With `timeoutMs`, rejects if Logic has
 * not delivered it by then (it failed to load, or threw first); `null` waits
 * without limit.
 */
export function whenPageReady(options: { timeoutMs?: number | null } = {}): Promise<void> {
  if (isPageReady()) return Promise.resolve();
  const timeoutMs = options.timeoutMs === undefined ? 10_000 : options.timeoutMs;
  return new Promise((resolve, reject) => {
    let timer: ReturnType<typeof setTimeout> | null = null;
    const check = () => {
      if (stateInfo.rev < 0) return;
      if (timer !== null) clearTimeout(timer);
      listeners.delete(check);
      resolve();
    };
    if (timeoutMs !== null) {
      timer = setTimeout(() => {
        listeners.delete(check);
        reject(new Error(`Page Logic did not deliver the page state within ${timeoutMs} ms`));
      }, timeoutMs);
    }
    listeners.add(check);
  });
}

export function getPageSnapshot<TData = Snapshot>(): TData {
  if (mocked) return mocked.snapshot as TData;
  ensurePageBridgeSubscription();
  return snapshot as TData;
}

/**
 * The page's actions: one object for the whole page, so it is a stable
 * dependency. Built on first use — the page's action names arrive with its
 * bridge metadata, after the page module has evaluated.
 */
export function getPageActions<TActions extends ActionMap>(): PageActions<TActions> {
  if (mocked) return mocked.actions as PageActions<TActions>;
  if (actions) return actions as PageActions<TActions>;
  const bridge = window.__pageBridge as PageBridgeMetadata | undefined;
  if (!bridge?.__names) {
    throw new Error("Page actions are not ready. Read useView() during render, or getView() after pageReady(); pass actions into shared helpers.");
  }
  const built: ActionMap = {};
  for (const name of bridge.__names) {
    if (typeof name !== "string") continue;
    const fn = getOrCreatePageAction(bridge, name);
    if (typeof fn === "function") {
      built[name] = fn;
    }
  }
  actions = built;
  return actions as PageActions<TActions>;
}

function getOrCreatePageAction(
  bridge: PageBridgeMetadata,
  name: string,
): ((...args: unknown[]) => unknown) | undefined {
  const existing = bridge[name];
  if (typeof existing === "function") {
    return existing as (...args: unknown[]) => unknown;
  }

  const mode = resolvePageActionMode(bridge, name);
  const created = definePageBridgeAction(name, mode);
  bridge[name] = created;
  return created;
}

function resolvePageActionMode(
  bridge: PageBridgeMetadata,
  name: string,
): BridgeMode {
  const mode = bridge.__modes?.[name];
  if (mode === "call" || mode === "stream") return mode;
  throw new Error(`Invalid bridge mode for page action '${name}'; regenerate the page with the current CLI`);
}

function definePageBridgeAction(
  name: string,
  mode: BridgeMode,
): (...args: unknown[]) => unknown {
  function action(...args: unknown[]): unknown {
    const { payload, signal } = callArguments(name, args);
    const bridge = window.LingXiaBridge;
    if (!bridge) {
      throw new Error(`LingXiaBridge is not ready for page action '${name}'`);
    }
    // A caller's abort is not a failure to report.
    const report = (err: unknown) => {
      if (!signal?.aborted) console.warn(`[PageFunc] ${name} failed:`, err instanceof Error ? err.message : err);
    };
    if (mode === "stream") {
      const handle = signal ? abortableStream(bridge, name, payload, signal) : bridge.raw.stream(name, payload);
      handle.result.catch(report);
      return handle;
    }
    if (mode === "call") {
      const promise = callUnaryPageAction(bridge, name, payload, true, signal);
      promise.catch(report);
      return promise;
    }
    throw new Error(`Invalid bridge mode for page action '${name}'`);
  }

  Object.assign(action, {
    __logicFunc: true,
    __funcName: name,
    __bridgeMode: mode,
  });
  return action;
}

/**
 * The one wire path of a unary action. It has no bridge deadline: an action
 * may wait for a person or poll for minutes, and settles when Logic settles
 * or the document goes away.
 */
async function callUnaryPageAction(
  bridge: NonNullable<Window["LingXiaBridge"]>,
  name: string,
  payload: unknown,
  dropWhenGone = true,
  signal?: AbortSignal,
): Promise<unknown> {
  if (signal?.aborted) throw signal.reason;
  // Native components fire events before the page's first state arrives,
  // and the host refuses calls until then: hold the call instead.
  if (!isPageReady()) {
    await (signal ? Promise.race([whenPageReady({ timeoutMs: null }), abortion(signal)]) : whenPageReady({ timeoutMs: null }));
    if (signal?.aborted) throw signal.reason;
  }
  try {
    return await bridge.raw.call(name, payload, { timeoutMs: 0, signal });
  } catch (error) {
    // The bridge settles an abort as `E_ABORT`/`E_TIMEOUT`; the caller gets its own reason, as in a GPU View.
    if (signal?.aborted) throw signal.reason;
    // Once the page has had its state, a not-ready answer means the host
    // ended this document's session: the page has left, and a native
    // component's late event has no one to report to. Drop it quietly.
    // Automation has a caller waiting, so it gets the error.
    if (dropWhenGone && (error as { code?: unknown } | null)?.code === "BRIDGE_NOT_READY") {
      return new Promise<never>(() => {});
    }
    throw error;
  }
}

/** Rejects with the signal's reason once it aborts. */
function abortion(signal: AbortSignal): Promise<never> {
  return new Promise<never>((_, reject) => {
    signal.addEventListener("abort", () => reject(signal.reason), { once: true });
  });
}

// The bridge's registered stream-tap key: `onStreamData` follows a wrapped stream as it does the bridge's own.
const STREAM_TAP = Symbol.for("lingxia.streamTap");

/**
 * A stream action under a signal: `result` and iteration reject with the signal's `reason` on abort;
 * the bridge still tells Logic to stop.
 */
function abortableStream(
  bridge: NonNullable<Window["LingXiaBridge"]>,
  name: string,
  payload: unknown,
  signal: AbortSignal,
): LxStream {
  if (signal.aborted) {
    const result = Promise.reject(signal.reason);
    result.catch(() => {});
    const stream: LxStream = {
      id: "",
      result,
      cancel() {},
      [Symbol.asyncIterator]: () => ({
        next: () => result,
        return: (value?: unknown) => Promise.resolve({ done: true as const, value }),
      }),
    };
    return Object.defineProperty(stream, STREAM_TAP, { value: () => () => {} });
  }
  const inner = bridge.raw.stream(name, payload, { signal });
  const rethrow = (error: unknown): never => {
    throw signal.aborted ? signal.reason : error;
  };
  const stream: LxStream = {
    id: inner.id,
    result: inner.result.then((value) => value, rethrow),
    cancel: () => inner.cancel(),
    [Symbol.asyncIterator]() {
      const iterator = inner[Symbol.asyncIterator]();
      return {
        next: () => iterator.next().catch(rethrow),
        return: (value?: unknown) => iterator.return?.(value) ?? Promise.resolve({ done: true as const, value }),
      };
    },
  };
  return Object.defineProperty(stream, STREAM_TAP, { value: (inner as unknown as Record<symbol, unknown>)[STREAM_TAP] });
}

/**
 * A DOM or framework event, in this realm or another. A JSON payload never
 * carries methods, so event methods tell the two apart.
 */
function isEventLike(value: unknown): boolean {
  if (typeof Event !== "undefined" && value instanceof Event) return true;
  if (!value || typeof value !== "object") return false;
  const event = value as { preventDefault?: unknown; stopPropagation?: unknown };
  return typeof event.preventDefault === "function" && typeof event.stopPropagation === "function";
}

const PAGE_ACTIONS_NOT_READY = "PAGE_ACTIONS_NOT_READY";

function pageActionError(code: string, message: string): Error {
  return Object.assign(new Error(message), { code });
}

/**
 * Automation entry (`PageDriver.action`): invoke one unary action of this
 * page with a JSON payload, as the View would. The payload is passed as is —
 * no DOM-event repackaging.
 */
function invokePageActionForAutomation(name: unknown, payload?: unknown): Promise<unknown> {
  if (typeof name !== "string" || name === "") {
    return Promise.reject(pageActionError("BRIDGE_MALFORMED_MESSAGE", "Page action name must be a non-empty string"));
  }
  const metadata = window.__pageBridge as PageBridgeMetadata | undefined;
  const bridge = window.LingXiaBridge;
  if (!Array.isArray(metadata?.__names) || !bridge?.raw) {
    return Promise.reject(pageActionError(PAGE_ACTIONS_NOT_READY, "Page actions are not ready yet"));
  }
  if (!metadata.__names.includes(name)) {
    const known = metadata.__names.length ? metadata.__names.join(", ") : "none";
    return Promise.reject(pageActionError(
      "BRIDGE_METHOD_NOT_FOUND",
      `'${name}' is not an action of this page (actions: ${known})`,
    ));
  }
  if (metadata.__modes?.[name] !== "call") {
    return Promise.reject(pageActionError(
      "PAGE_ACTION_NOT_UNARY",
      `Page action '${name}' is a stream action; only unary actions can be invoked`,
    ));
  }
  return callUnaryPageAction(bridge, name, payload, false);
}

declare global {
  interface Window {
    /** Automation-only; see `invokePageActionForAutomation`. */
    __lxInvokePageAction?: (name: string, payload?: unknown) => Promise<unknown>;
  }
}

if (typeof window !== "undefined") {
  Object.defineProperty(window, "__lxInvokePageAction", {
    value: invokePageActionForAutomation,
    configurable: true,
  });
}

const isSignal = (value: unknown): value is AbortSignal =>
  typeof AbortSignal !== "undefined" && value instanceof AbortSignal;
const isPlain = (value: unknown): value is Record<string, unknown> =>
  !!value && typeof value === "object" && Object.getPrototypeOf(value) === Object.prototype;

/**
 * A call's payload and signal. A second argument is `{ signal? }`; a lone one is that only when it is
 * `{ signal }` and nothing else, so a payload with a `signal` field of its own stays a payload.
 */
function callArguments(name: string, args: unknown[]): { payload: unknown; signal?: AbortSignal } {
  let options: unknown;
  const last = args[args.length - 1];
  if ((args.length === 2 && !isEventLike(last)) || (args.length === 1 && isPlain(last) && Object.keys(last).length === 1 && isSignal(last.signal))) {
    options = last;
    args = args.slice(0, -1);
  }
  if (options !== undefined && !(isPlain(options) && Object.keys(options).every((key) => key === "signal") && (options.signal === undefined || isSignal(options.signal)))) {
    throw new Error(`Page action '${name}' takes (payload?, { signal? })`);
  }
  return { payload: filterPayload(name, args), signal: (options as { signal?: AbortSignal } | undefined)?.signal };
}

function filterPayload(name: string, args: unknown[]): unknown {
  const clean: unknown[] = [];
  for (const value of args) {
    // A DOM event bound straight to an action (`onVideoEnded={action}`)
    // crosses as its portable `{ type, detail }`; one without `detail`
    // carries nothing portable. A business payload passes as is, whatever
    // its field names.
    if (isEventLike(value)) {
      const event = value as { type?: unknown; detail?: unknown };
      if (typeof event.type === "string" && "detail" in event) {
        clean.push({ type: event.type, detail: event.detail });
      }
      continue;
    }
    clean.push(value);
  }
  if (clean.length > 1) {
    throw new Error(`Page action '${name}' accepts at most one payload argument`);
  }
  return clean[0];
}
