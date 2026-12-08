import type { LxLeaveHandler } from './leave-guard';

/** The OS ids Logic's `HostOs` uses. */
export type PlatformOS = 'ios' | 'macos' | 'android' | 'windows' | 'harmony' | 'unknown';

export interface BridgeConfig {
  /** The host's OS id; hosts before the lower-case ids send product casing (`'macOS'`). */
  os?: string;
  /**
   * Transport for the host's form factor, read through `isMobile()` /
   * `isDesktop()` rather than directly. Distinct from `os`, which names the
   * actual system: the Runner simulating a phone is still macOS or Windows.
   */
  hostClass?: 'mobile' | 'desktop';
  /** Effective host display language; distinct from the raw system locale. */
  displayLanguage?: string;
  /** `displayLanguage` narrowed to the languages the lxapp is written in. */
  contentLanguage?: string;
  /** The lxapp's adaptive context when this document was built; see `surface-context.ts`. */
  surfaceContext?: unknown;
  /** The host revision of `surfaceContext`, so a later push can supersede it. */
  surfaceContextRevision?: number;
  nonce?: string;
  appleDownstreamURL?: string;
  // Set by the host when attached to a `lingxia dev` session; gates the
  // bridge's own trace logging.
  dev?: boolean;
  // Set by the LingXia Runner (the `lingxia dev` device simulator). Distinct
  // from a real host app in dev mode; apps use it to hide Runner-unavailable
  // affordances (e.g. the terminal surface).
  runner?: boolean;
}

export interface RuntimeConfig {
  error?: ErrorInfo;
}

export interface ErrorInfo {
  failedPath?: string;
  reason?: string;
  code?: number;
}

// Transport codes; a call's own failure (timeout, cancel, internal) carries an `E_*` code.
export const BRIDGE_ERROR = {
  NOT_READY: 'BRIDGE_NOT_READY',
  PROTOCOL_MISMATCH: 'BRIDGE_PROTOCOL_MISMATCH',
  HANDSHAKE_FAILED: 'BRIDGE_HANDSHAKE_FAILED',
  MALFORMED_MESSAGE: 'BRIDGE_MALFORMED_MESSAGE',
  METHOD_NOT_FOUND: 'BRIDGE_METHOD_NOT_FOUND',
  TOPIC_NOT_FOUND: 'BRIDGE_TOPIC_NOT_FOUND',
  CAPABILITY_DENIED: 'BRIDGE_CAPABILITY_DENIED',
  OUTBOX_FULL: 'BRIDGE_OUTBOX_FULL',
  STREAM_OVERFLOW: 'BRIDGE_STREAM_OVERFLOW',
  STREAM_CLOSED: 'BRIDGE_STREAM_CLOSED',
  MESSAGE_TOO_LARGE: 'BRIDGE_MESSAGE_TOO_LARGE',
} as const;

export type BridgeErrorCode = (typeof BRIDGE_ERROR)[keyof typeof BRIDGE_ERROR];

/**
 * What every call a page makes fails with: a Logic action, a native route, a stream or a channel.
 * Branch on `code` (and `reason`), never on `message`, which is English for a log.
 */
export interface LxError<C extends string = string, D = unknown> extends LxFailure<C, D> {
  /** `'AbortError'` for `E_ABORT` and `'TimeoutError'` for `E_TIMEOUT`, as other code recognises them; else `'LxError'`. */
  readonly name: "LxError" | "AbortError" | "TimeoutError";
}

declare const actionErrors: unique symbol;
/** Type-only: what a page action fails with, which `useAction`, `useRequest` and `useChannel` give as `error`. */
export interface ActionFailure<E> {
  readonly [actionErrors]?: E;
}

export interface StateInfo {
  rev: number;
  initial: boolean;
}

export type DataSubscriber = (data: Record<string, unknown>, info: StateInfo) => void;

// Type-safe method map (augment via declaration merging)
export interface LingXiaBridgeMethodMap {}

export type LxMethodParams<M extends keyof LingXiaBridgeMethodMap> =
  LingXiaBridgeMethodMap[M] extends { params: infer P } ? P :
  LingXiaBridgeMethodMap[M] extends { params?: infer P } ? P | undefined : unknown;

export type LxMethodResult<M extends keyof LingXiaBridgeMethodMap> =
  LingXiaBridgeMethodMap[M] extends { result: infer R } ? R : unknown;

export type LxMethodStreamData<M extends keyof LingXiaBridgeMethodMap> =
  LingXiaBridgeMethodMap[M] extends { stream: infer S } ? S : unknown;

export type LxMethod = keyof LingXiaBridgeMethodMap & string;

export interface NativeComponentMessage {
  id: string;
  action?: string;
  [key: string]: unknown;
}

export interface CallOptions {
  cap?: string;
  timeoutMs?: number;
  signal?: AbortSignal;
}

export interface NotifyOptions {
  cap?: string;
}

export interface StreamCallOptions extends CallOptions {}

export interface ChannelOpenOptions {
  cap?: string;
}

/** Read with `for await`; `result` settles with the stream's outcome. Leaving the loop cancels it. */
export interface LxStream<TData = unknown, TResult = unknown> extends AsyncIterable<TData> {
  cancel(): void;
  [Symbol.asyncIterator](): AsyncIterator<TData, TResult, void>;
  readonly id: string;
  readonly result: Promise<TResult>;
}

export interface NativeStream<TEvent = unknown, TResult = void> {
  onEvent(listener: (event: TEvent) => void): () => void;
  onError(listener: (error: LxError) => void): () => void;
  result: Promise<TResult>;
  cancel(): void;
}

/** What a subscription takes: `signal` aborting removes the handler. */
export interface SignalOptions {
  readonly signal?: AbortSignal;
}

/** A failure as it crosses the bridge, the same shape Logic's has: what a channel's `close(error)` takes. */
export interface LxFailure<C extends string = string, D = unknown> {
  readonly code: C;
  readonly message: string;
  readonly reason?: string;
  readonly data?: D;
}

/**
 * A type error unless `C` is a framework `E_` code, or an app's own in upper snake case outside
 * `E_`, `BRIDGE_` and `VIEW_`. A code typed `string` passes.
 */
type FailureCode<C extends string> = string extends C ? unknown
  : C extends `E_${string}` ? unknown
  : C extends `BRIDGE_${string}` | `VIEW_${string}` ? FailureCodeError<C>
  : C extends Uppercase<C> ? unknown : FailureCodeError<C>;
type FailureCodeError<C extends string> = { "LingXia type error": `'${C}' is not an error code: use an E_ code LingXia defines, or the app's own in upper snake case without E_, BRIDGE_ or VIEW_` };

/** How a channel ended: `error` is set when it ended in failure. */
export interface ChannelCloseEvent {
  readonly error?: LxError;
}

/**
 * Read with `for await`, which a close by the other side ends, or rejects with its `error`; leaving
 * the loop closes the channel.
 */
export interface LxChannel<TIn = unknown, TOut = TIn> extends AsyncIterable<TIn> {
  /** Sends one payload; throws `BRIDGE_STREAM_CLOSED` once the channel is closed. */
  send(payload: TOut): void;
  /**
   * Each payload the other side sends; the first handler also receives what arrived before it.
   * Returns a function that removes the handler, as `signal` aborting and the close do.
   */
  onData(listener: (payload: TIn) => void, options?: SignalOptions): () => void;
  /** Settles once, when either side ends the channel. Never rejects. */
  readonly closed: Promise<ChannelCloseEvent>;
  /** Ends the channel; pass `error` when it ends in failure, and the other side's `closed` carries it. */
  close<C extends string>(error?: LxFailure<C> & FailureCode<NoInfer<C>>): void;
  [Symbol.asyncIterator](): AsyncIterator<TIn, void, void>;
  readonly id: string;
}

/** A channel to a native route: sends `TIn` and receives `TOut`. */
export interface NativeChannel<TIn = unknown, TOut = unknown> {
  /** Sends one message; throws `BRIDGE_STREAM_CLOSED` once the channel is closed. */
  send(message: TIn): void;
  /** Each message the route sends; the first handler also receives what arrived before it. */
  onData(listener: (message: TOut) => void, options?: SignalOptions): () => void;
  /** Settles once, when either side ends the channel. Never rejects. */
  readonly closed: Promise<ChannelCloseEvent>;
  /** Ends the channel; pass `error` when it ends in failure. */
  close<C extends string>(error?: LxFailure<C> & FailureCode<NoInfer<C>>): void;
}

declare global {
  interface Window {
    __LX_BRIDGE_CFG?: BridgeConfig;
    /** Host push for a display language changed while the page is open. */
    __lingxiaApplyDisplayLanguage?: (language: string, revision?: number, content?: string) => void;
    /** Host push: the user tried to leave a page that holds the leave guard. */
    __lingxiaDispatchLeaveRequest?: (reason: 'back' | 'home' | 'back:root') => void;
    /** Shared by every copy of the bridge module in this document. */
    __lxDisplayLanguage?: { value: string; revision?: number; content?: string; listeners: Set<() => void> };
    /** Host push for the page's adaptive context; see `surface-context.ts`. */
    __lingxiaApplySurfaceContext?: (context: unknown, revision?: unknown) => void;
    /** Shared by every copy of the bridge module in this document. */
    __lxSurfaceContext?: {
      value: import('./surface-context').SurfaceContext;
      revision: number;
      listeners: Set<() => void>;
    };
    __LX_BRIDGE_INIT_STATE?: 'initializing' | 'initialized';
    __LX_RUNTIME_CONFIG?: RuntimeConfig;
    __pageBridge?: { __names: string[]; [key: string]: unknown };
    __LingXiaRecvMessage?: (message: string) => void;
    /** WebView2 inject script queues inbound payloads here until the bridge binds `__LingXiaRecvMessage`. */
    __LingXiaEarlyNativeMessages?: string[];
    LingXiaBridge?: LingXiaBridgeInterface;
    LingXiaProxy?: {
      supportsMessagePort: () => boolean;
      getPort: (name: string) => string;
      postMessage: (message: string) => void;
      nativeComponentUpdate?:
        | ((payload: string) => void)
        | ((componentId: string, payload: string) => void);
    };
    NativeComponentBridge?: {
      postMessage: (message: string) => void;
    };
    webkit?: {
      messageHandlers: {
        [key: string]: {
          postMessage: (message: unknown) => void;
        };
      };
    };
  }
}

export interface LingXiaBridgeInterface {
  invoke<TResult = unknown, TInput = void>(route: string, input?: TInput, options?: InvokeOptions): Promise<TResult>;
  stream<TEvent = unknown, TResult = void, TInput = void>(route: string, input?: TInput, options?: StreamOptions): NativeStream<TEvent, TResult>;
  notify<TInput = void>(route: string, input?: TInput, options?: NotifyOptions): void;
  channel<TIn = unknown, TOut = unknown>(route: string, input?: unknown, options?: ChannelOptions): Promise<NativeChannel<TIn, TOut>>;
  raw: LingXiaBridgeRawInterface;
  state: {
    subscribe(callback: DataSubscriber): () => void;
  };
  _connectWebMessagePort(port: MessagePort): void;
  _receiveEvaluateMessage(messageString: string): void;
  debug: { data: boolean; proto: boolean; all: boolean };
  host: {
    get(): import('./host').LxHost;
    /** Change-only; read the current value with `get()`. */
    subscribe(listener: () => void): () => void;
  };
  /** Guard this page against being left with unsaved changes; see `leave-guard.ts`. */
  leaveGuard: {
    /** Hold until the returned function is called; `onRequest` answers a leave. */
    hold(onRequest: LxLeaveHandler): () => void;
  };
  platform: {
    isHarmony(): boolean;
    isIOS(): boolean;
    isAndroid(): boolean;
    isMacOS(): boolean;
    isWindows(): boolean;
    isDesktop(): boolean;
    isMobile(): boolean;
    isApple(): boolean;
    isRunner(): boolean;
    getOS(): PlatformOS;
  };
  dom: {
    measureById(id: string): [number, number, number, number, number] | null;
  };
  nativeComponents: {
    send(message: NativeComponentMessage): void;
    hasHandler(): boolean;
    flush(): void;
    register(id: string, handler: (message: NativeComponentMessage) => void): () => void;
    unregister(id: string): void;
  };
  isReady(): boolean;
}

export interface LingXiaBridgeRawInterface {
  call(method: string, params?: unknown, options?: CallOptions): Promise<unknown>;
  call<M extends LxMethod>(method: M, params?: LxMethodParams<M>, options?: CallOptions): Promise<LxMethodResult<M>>;
  stream(method: string, params?: unknown, options?: StreamCallOptions): LxStream<unknown, unknown>;
  stream<M extends LxMethod>(method: M, params?: LxMethodParams<M>, options?: StreamCallOptions): LxStream<LxMethodStreamData<M>, LxMethodResult<M>>;
  notify(method: string, params?: unknown, options?: NotifyOptions): void;
  channel: {
    open<TIn = unknown, TOut = TIn>(topic: string, params?: unknown, options?: ChannelOpenOptions): Promise<LxChannel<TIn, TOut>>;
  };
}

export interface InvokeOptions extends CallOptions {}
export interface StreamOptions extends StreamCallOptions {}
export interface ChannelOptions extends ChannelOpenOptions {}
