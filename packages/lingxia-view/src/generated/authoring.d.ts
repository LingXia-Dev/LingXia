// Generated from contracts/view/schema.json; do not edit.

export type Child = JSX.Element | string | number | boolean | null | undefined | readonly Child[];
export type TextChild = string | number | boolean | null | undefined | readonly TextChild[];
/** Text content of `<text>` and `<span>`: strings, `<span>` and `<link>` runs. */
export type RunChild = TextChild | JSX.Element | readonly RunChild[];
export type ComponentResult = JSX.Element | null | undefined | boolean;
export type Component<P = {}> = (props: P) => ComponentResult;
export type ComponentProps<C> = C extends (props: infer P) => unknown ? P : never;
/** A day of the week, 1 = Monday … 7 = Sunday, as Temporal and ISO 8601; `Date.getDay()` counts 0 = Sunday. */
export type Weekday = 1 | 2 | 3 | 4 | 5 | 6 | 7;
/** Groups children without a box: `<>…</>`, or `<Fragment key>` to move a group together in a keyed list. */
export declare function Fragment(props: { key?: string; children?: Child }): JSX.Element;
export declare function childrenToArray(children: Child): readonly Exclude<Child, readonly Child[] | boolean | null | undefined>[];
/** What `child` is: an intrinsic tag name, the component it renders, `Fragment`, or undefined for text, null, booleans and arrays. Compare a component by identity: `elementType(c) === Button`. */
export declare function elementType(child: Child): string | Component<any> | undefined;
/** A copy of `element` with `props` merged over its own, in the original's place: its key, children and local state stay. `className` is joined, not replaced. A handler (`on*`) the element already has is replaced only when named in `override`; otherwise it throws `VIEW_PROP`. Anything but one element (text, null, an array) throws `VIEW_PROP`. */
export declare function cloneElement<P = Record<string, unknown>>(
  element: Child,
  props: Partial<P> & { key?: never; children?: never },
  options?: { override?: readonly (keyof P & `on${string}`)[] },
): JSX.Element;

/** Props every element accepts; `style` is narrowed per element. */
/** `dir` sets the inline direction of a subtree; otherwise it follows `env.direction`. Editors also take `"auto"` (first strong character). */
export interface Props {
  style?: Style; className?: string; key?: string; "data-testid"?: string; dir?: "ltr" | "rtl" | "auto"; children?: Child;
  /** The text in this subtree, its own labels included, reads the same in every language (a name, code, a specimen), so
   * `lingxia check` asks for no catalogue key. Build-time only: the page never receives it. */
  translate?: "no";
  /** Unique on the page (`VIEW_ID`); what `popoverTarget` and `aria-actions` name. Build one with `useId()`. */
  id?: string;
  /** Semantic role; controls keep their own. Headings take `headingLevel` 1..6; `alertdialog` goes on a `<dialog>` that interrupts.
   * Composites move focus among their items with the arrow keys and take one Tab stop: `tablist` › `tab`, `radiogroup` › `radio`,
   * `toolbar` › any control, `listbox` › `option`, `menu` › `menuitem`/`menuitemcheckbox`/`menuitemradio`, `tree` › `treeitem`.
   * Item roles go on a `<button>`. `img` on a `<view>` or `<text>` with an `aria-label` speaks that label in place of its content.
   * `dialog` goes on a popover `<view>` (with `aria-modal` for a modal one); a `<dialog>` has it already. */
  role?: "heading" | "list" | "listitem" | "dialog" | "alert" | "status" | "grid" | "gridcell" | "columnheader" | "rowheader" | "listbox" | "option" | "menu" | "menuitem" | "progressbar" | "alertdialog" | "group" | "tooltip"
    | "tablist" | "tab" | "tabpanel" | "radiogroup" | "radio" | "toolbar" | "tree" | "treeitem" | "row" | "menuitemcheckbox" | "menuitemradio" | "img" | "combobox" | "spinbutton";
  /** Removes the node and its subtree from accessibility. */
  "aria-hidden"?: boolean;
  /** Announce changes; `alert` is assertive and `status` polite unless set. */
  "aria-live"?: "off" | "polite" | "assertive";
  /** States assistive input announces; leave one out when the element has no such state. */
  "aria-pressed"?: boolean; "aria-selected"?: boolean; "aria-expanded"?: boolean; "aria-busy"?: boolean;
  /** A field's error and required states; the error text belongs in `aria-describedby`. */
  "aria-invalid"?: boolean; "aria-required"?: boolean;
  /** Ids of elements (1..8, space-separated) whose text is read after the name, as a hint or error. */
  "aria-describedby"?: string;
  /** `-1` makes a non-interactive element programmatically focusable without entering the Tab order. */
  tabIndex?: -1;
  /** A `useElement()` handle to attach: its `focus()`, `reveal()` and `box` then reach this element. */
  ref?: ElementHandle;
}
export type LeafProps = Omit<Props, "children"> & { children?: never };


export type ReadonlyData<T> = T extends object ? ReadonlyObject<T> : T;
type ReadonlyObject<T> = T extends string | number | boolean | bigint | symbol ? T : { readonly [K in keyof T]: ReadonlyData<T[K]> };
/**
 * What every call a page makes fails with: an action, a stream, a channel. Branch on `code` (and
 * `reason`, the business case in camelCase), never on `message`, which is English for a log. In a
 * page, narrow a caught value with `isLxError`, never `instanceof`.
 */
export interface LxError<C extends string = string, D = unknown> {
  readonly code: C; readonly message: string;
  readonly reason?: string; readonly data?: D;
}
type LxErrorCodeOf<E> = unknown extends E ? string : E extends { readonly code: infer K extends string } ? K : never;
/**
 * Whether `error` is an `LxError`, with `code` when given: `isLxError(e, 'E_NOT_FOUND')`. On a typed
 * error (an action's `error`) the code must be one it can carry, and the match types `data`.
 */
export declare function isLxError<E = unknown, C extends LxErrorCodeOf<E> = LxErrorCodeOf<E>>(error: E, code?: C): error is E & LxError<C>;
/** A transport failure, one member per `BRIDGE_*` code, which any action can reject with. */
type TransportError = { [C in BridgeErrorCode]: LxError<C> }[BridgeErrorCode];
declare const actionErrors: unique symbol;
/** Type-only: what a page action fails with, which `useAction`, `useRequest` and `useChannel` give as `error`. */
export interface ActionFailure<E> { readonly [actionErrors]?: E }

export interface Stream<T = unknown, R = unknown> extends AsyncIterable<ReadonlyData<T>> {
  readonly id: string; readonly result: Promise<ReadonlyData<R>>; cancel(): void;
  on(kind: "data", listener: (value: ReadonlyData<T>) => void): this;
  on(kind: "end", listener: (value: ReadonlyData<R>) => void): this;
  on(kind: "error", listener: (error: LxError) => void): this;
}
export interface Channel<T = unknown, S = unknown> extends AsyncIterable<ReadonlyData<T>> {
  readonly id: string; send(payload: S): void;
  /** Ends the channel; pass `error` when it ends in failure. */
  close(error?: LxError): void;
  on(kind: "data", listener: (value: ReadonlyData<T>) => void): this;
  /** `error` is set when the channel ended in failure. */
  on(kind: "close", listener: (event: { readonly error?: LxError }) => void): this;
  on(kind: "error", listener: (error: LxError) => void): this;
}
export interface Channels { open<T = unknown, S = unknown>(topic: string, params?: unknown): Promise<Channel<T, S>>; }

/** The Logic side of a channel: sends `T` to the View and receives `S`. */
export interface ChannelEndpoint<T = unknown, S = unknown> {
  send(payload: T): void;
  close(error?: LxError): void;
  on(event: "data", handler: (payload: S) => void): () => void;
  on(event: "close", handler: (event: { error?: LxError }) => void): () => void;
}

/**
 * A page's actions as the View calls them: a Promise of the result, or a `Stream` for an `async *`
 * action. Each carries `E`, what it fails with, for the resource hooks.
 */
export type ViewActions<A, E = LxError> = { readonly [K in keyof A]:
  A[K] extends (...args: infer P) => AsyncGenerator<infer T, infer R, any>
    ? (P extends [] | [unknown?] ? ((...args: P) => Stream<T, R>) & ActionFailure<E> : never)
  : A[K] extends (...args: infer P) => Promise<infer R>
    ? (P extends [] | [unknown?] ? ((...args: P) => Promise<ReadonlyData<R>>) & ActionFailure<E>
      : P extends [any, ChannelEndpoint<any, any>] ? A[K] & ActionFailure<E> : never)
  : A[K] extends (...args: infer P) => unknown
    ? (P extends [] | [unknown?] | [any, ChannelEndpoint<any, any>] ? A[K] & ActionFailure<E> : never)
  : A[K] };
export interface PageView<A = Readonly<Record<string, (payload?: unknown) => Promise<unknown>>>, D = Record<string, unknown>, E = LxError> {
  readonly data: ReadonlyData<D>; readonly actions: ViewActions<A, E>; readonly channels: Channels; readonly env: Env;
}
/**
 * The View of a page. A page takes it typed from its Logic, `import type { View } from './$types'`;
 * `View<typeof page>` and `View<Actions, Data>` are the same type spelled out.
 */
export type View<A = Readonly<Record<string, (payload?: unknown) => Promise<unknown>>>, D = Record<string, unknown>> =
  A extends { readonly __lxPage: infer L; readonly data: infer PD; readonly actions: infer PA }
    ? PageView<PA, PD, L extends { readonly errors: infer PE } ? (unknown extends PE ? LxError : PE | TransportError) : LxError> : PageView<A, D>;
/** The page's environment alone: a component that reads only this re-runs when a field it read changes, not when `view.data` does. */
export declare function useEnv(): Env;
/** The View of the page being rendered; components needing typed data take it as props. */
export declare function useView<A = Readonly<Record<string, (payload?: unknown) => Promise<unknown>>>, D = Record<string, unknown>>(): View<A, D>;

declare const localCell: unique symbol;
/**
 * JSON-shaped state; undefined object fields are omitted, including optional fields. An `unknown`
 * value (an open record's `Record<string, unknown>`) is taken as is and checked when it is set.
 */
export type LocalData<T> = unknown extends T ? T : T extends string | number | boolean | null ? T
  : T extends (...args: any[]) => any ? never
  : T extends readonly unknown[] ? { [K in keyof T]: LocalData<T[K]> }
  : T extends object ? { [K in keyof T]: T[K] extends undefined ? undefined : LocalData<T[K]> } : never;
declare const handleKind: unique symbol;
/**
 * What every element handle reaches, from handlers: a call after the element left the page does
 * nothing (dev builds log it).
 */
export interface ElementMembers {
  /** The element's content box as last laid out, or `null` before; reading it never renders. Reported on the elements `onLayout` takes. */
  readonly box: BoxSize | null;
  /** Focuses the element on the next frame: a control, an editor, or a `tabIndex={-1}` element. */
  focus(): void;
  /** Scrolls the element into view inside its `<scroll>`s once the render the handler causes is on screen. */
  reveal(options?: { block?: 'nearest' | 'start' }): void;
}
/** An element handle from `useElement()`, attached with `ref`; it is never null. */
export interface ElementHandle extends ElementMembers { readonly [handleKind]: "element" }
/** A handle to the element `ref` attaches it to; each handle attaches to one element. */
export declare function useElement(): ElementHandle;

/** A cell of component-local state: `useLocal`'s result, and what an element's `bind` takes. */
export interface Local<T> {
  readonly [localCell]: true; readonly value: ReadonlyData<T>;
  /** Sets the value. */
  set(value: ReadonlyData<LocalData<T>>): void;
  /** Derives the value from the latest one: `count.set(n => n + 1)`. */
  set(update: (latest: ReadonlyData<T>) => ReadonlyData<LocalData<T>>): void;
}
/** A text cell (`useLocal('')`): a `Local` an editor can bind, so it can focus that editor. */
export interface LocalText<T extends string = string> extends Local<T> {
  /** Focus the editor this cell is bound to (`bind`), on the next frame. */
  focus(): void;
  /**
   * Open the picker of the date or time editor this cell is bound to, as a tap does, on the next
   * frame; nothing while it is disabled or read-only. The picker closes itself.
   */
  showPicker(): void;
  /**
   * Select `start..end` (UTF-16 offsets, `start <= end`; equal for a caret) in the editor this cell
   * is bound to. A focused editor shows it on the next frame; an unfocused one keeps it for its next focus.
   */
  setSelection(start: number, end: number): void;
  /**
   * Replace `start..end` of the value with `text` and leave the caret after it, as typing over a
   * selection would; the value changes at once, the editor's caret on the next frame.
   */
  replaceRange(start: number, end: number, text: string): void;
}
/** Local state of this call site in the component; it survives reordered calls and hot edits. */
export declare function useLocal<T>(initial: T, ...invalid: [T] extends [LocalData<T>] ? [] : [never]): [T] extends [string] ? LocalText<T & string> : Local<T>;

/** A value a `Provider` hands its subtree: plain data, functions or handles such as `Local`. */
export interface Context<T> {
  /** Wraps exactly one element; a changed `value` re-runs only the components that read it. */
  readonly Provider: (props: { value: T; key?: string; children?: JSX.Element | null | false }) => JSX.Element;
  readonly defaultValue: T;
}
/** Declare as a module-level `const`; the value with no `Provider` above is `defaultValue`. */
export declare function createContext<T>(defaultValue: T): Context<T>;
/** The nearest enclosing `Provider`'s value, during render only. */
export declare function useContext<T>(context: Context<T>): T;
/** An element `id` unique to this component instance (and list row), stable across renders and hot swaps. */
export declare function useId(): string;
/**
 * The lxapp's message `key` from `i18n/<tag>.json` in the page's language, with ICU `args`
 * (`{ count: 3 }`); a switch of language re-renders the page. During render only.
 */
export declare function t(key: PlainMessageKey): string;
export declare function t<K extends MessageKey>(key: K, ...args: MessageArgs<K>): string;
/** A component library's words, as `lingxia gen i18n` compiles them: `(args, formatter) => text` per key. */
export interface PackageWords {
  readonly source: string;
  readonly languages: Readonly<Record<string, Readonly<Record<string, (args: any, formatter: any) => unknown>>>>;
  formatter(tag: string, timeZone?: string): unknown;
}
/**
 * A component library's word `key` (`@liuli.dialog.close`) in the page's language: the lxapp's own
 * catalogue entry for the key when it has one, else the package's, else the package's source
 * language. During render only.
 */
export declare function packageText(words: PackageWords, key: string, args?: Readonly<Record<string, unknown>>): string;
/**
 * A failure as text for the person, in the page's language, chosen by its `code` (`E_*`, and a
 * `ImageError`, `VideoError` or `WebViewError` code): a network, timeout, permission, unsupported, not-found or
 * limit failure says what to do; any other reads `fallback`, else "That didn't work. Try again.".
 * `null` for no error (null or undefined) and for `E_ABORT`, a cancel, so `{errorText(error)}` shows
 * nothing for either. `message` stays English for logs. Override a word by naming its `@view.error.*` key in the lxapp's catalogue. In render or an
 * event handler.
 */
export declare function errorText(error: { readonly code?: string } | null | undefined, fallback?: string): string | null;

declare global {
  /**
   * The lxapp's messages, each with the arguments it takes. Empty here: the build generates the
   * source catalogue's keys into it, and until then any key compiles.
   */
  interface LxAppMessages {}
}

/** A key from the lxapp's `i18n/` catalogues (or `string` until the build generates `LxAppMessages`). */
export type MessageKey = keyof LxAppMessages extends never ? string : keyof LxAppMessages & string;

/** A key whose message takes no required arguments: `t` takes one a generic lookup picks (`WORDS[value]`). */
type PlainMessageKey = keyof LxAppMessages extends never
  ? string
  : { [K in keyof LxAppMessages & string]: {} extends LxAppMessages[K] ? K : never }[keyof LxAppMessages & string];

type MessageArgs<K extends MessageKey> = keyof LxAppMessages extends never
  ? [args?: Readonly<Record<string, unknown>>]
  : K extends keyof LxAppMessages
    ? {} extends LxAppMessages[K]
      ? [args?: LxAppMessages[K]]
      : [args: LxAppMessages[K]]
    : [args?: Readonly<Record<string, unknown>>];

/** What a unary action settles with: `null` for one that returns nothing, as JSON carries it. */
export type Settled<R> = [R] extends [void] ? null : ReadonlyData<R>;
type Unpending<S> = S & { readonly pending: false };
/** Drops `value` from every member of a resource union: what a resource with `onData` gives. */
export type WithoutValue<T> = T extends unknown ? Omit<T, "value"> : never;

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
  | Unpending<{ readonly status: "idle"; readonly value: ReadonlyData<T> | null; readonly result: null; readonly stale: false; readonly error: null }>
  | { readonly status: "pending"; readonly pending: true; readonly value: ReadonlyData<T> | null; readonly result: null; readonly stale: boolean; readonly error: null }
  | { readonly status: "streaming"; readonly pending: true; readonly value: ReadonlyData<T>; readonly result: null; readonly stale: false; readonly error: null }
  | Unpending<{ readonly status: "done"; readonly value: ReadonlyData<T> | null; readonly result: ReadonlyData<R>; readonly stale: boolean; readonly error: null }>
  | Unpending<{ readonly status: "failed"; readonly value: ReadonlyData<T> | null; readonly result: null; readonly stale: boolean; readonly error: E }>
) & { reload(): Promise<void> };
/** Options of `useRequest`: the payload (`params`, compared as JSON), and `enabled: false` to hold off loading. */
export type RequestOptions<P extends unknown[]> = { enabled?: boolean } & (P extends [] ? { params?: never } : [] extends P ? { params?: P[0] } : { params: P[0] });
/** Loads a Logic action after the frame that declares it commits, and again when `params` change; a reload keeps `value` and sets `stale`. */
export declare function useRequest<P extends [] | [unknown?], T, R, E = LxError>(action: ((...params: P) => Stream<T, R>) & ActionFailure<E>, ...options: [] extends P ? [options?: RequestOptions<P>] : [options: RequestOptions<P>]): StreamRequestResource<T, R, E>;
export declare function useRequest<P extends [] | [unknown?], R, E = LxError>(action: ((...params: P) => Promise<R>) & ActionFailure<E>, ...options: [] extends P ? [options?: RequestOptions<P>] : [options: RequestOptions<P>]): RequestResource<R, E>;

/** How one `run` settled; an action that returns nothing succeeds with `value` `null`, as JSON carries it. */
export type ActionOutcome<R, E = LxError> = { readonly ok: true; readonly value: Settled<R> } | { readonly ok: false; readonly error: E };
/** `useAction` on a unary action; narrow on `status`. `pending`: the latest `run` is in flight. */
export type ActionResource<P extends unknown[], R, E = LxError> = (
  | Unpending<{ readonly status: "idle"; readonly value: null; readonly error: null }>
  | { readonly status: "pending"; readonly pending: true; readonly value: null; readonly error: null }
  | Unpending<{ readonly status: "done"; readonly value: Settled<R>; readonly error: null }>
  | Unpending<{ readonly status: "failed"; readonly value: null; readonly error: E }>
) & {
  /** Calls the action. Never rejects: resolves `{ ok: true, value }`, or `{ ok: false, error }` as `error` also shows. Usable as a handler. */
  run(...params: P): Promise<ActionOutcome<R, E>>;
};
/** `useAction` on a streaming action: `value` is the latest item, `result` the return once `done`. */
export type StreamActionResource<P extends unknown[], T, R, E = LxError> = (
  | Unpending<{ readonly status: "idle"; readonly value: null; readonly result: null; readonly error: null }>
  | { readonly status: "pending"; readonly pending: true; readonly value: null; readonly result: null; readonly error: null }
  | { readonly status: "streaming"; readonly pending: true; readonly value: ReadonlyData<T>; readonly result: null; readonly error: null }
  | Unpending<{ readonly status: "done"; readonly value: ReadonlyData<T> | null; readonly result: ReadonlyData<R>; readonly error: null }>
  | Unpending<{ readonly status: "failed"; readonly value: ReadonlyData<T> | null; readonly result: null; readonly error: E }>
  | Unpending<{ readonly status: "canceled"; readonly value: ReadonlyData<T> | null; readonly result: null; readonly error: null }>
) & {
  /** Starts the stream, canceling one running. Never rejects: resolves with the return value, or the failure (`E_ABORT` when canceled). */
  run(...params: P): Promise<ActionOutcome<R, E>>;
  cancel(): void;
};
/**
 * One action run from handlers, with its state. On a stream, `onData` takes each item instead of
 * `value`, so the page does not render per item.
 */
export declare function useAction<P extends [] | [unknown?], T, R, E = LxError>(action: ((...params: P) => Stream<T, R>) & ActionFailure<E>, options: { onData: (item: ReadonlyData<T>) => void }): WithoutValue<StreamActionResource<P, T, R, E>>;
export declare function useAction<P extends [] | [unknown?], T, R, E = LxError>(action: ((...params: P) => Stream<T, R>) & ActionFailure<E>): StreamActionResource<P, T, R, E>;
export declare function useAction<P extends [] | [unknown?], R, E = LxError>(action: ((...params: P) => Promise<R>) & ActionFailure<E>): ActionResource<P, R, E>;

/** A channel opened by `useChannel`; narrow on `status`. `value` is the latest message, absent with `onData`. */
export type ChannelResource<T = unknown, S = unknown, E = LxError> = (
  | Unpending<{ readonly status: "closed"; readonly value: ReadonlyData<T> | null; readonly error: null }>
  | { readonly status: "connecting"; readonly pending: true; readonly value: ReadonlyData<T> | null; readonly error: null }
  | Unpending<{ readonly status: "connected"; readonly value: ReadonlyData<T> | null; readonly error: null }>
  | Unpending<{ readonly status: "failed"; readonly value: ReadonlyData<T> | null; readonly error: E }>
) & {
  connect(): Promise<void>;
  /** Closes the channel and keeps it closed across renders until `connect()`. */
  close(): void;
  send(payload: S): void;
};
type ChannelOptions<P> = undefined extends P ? [options?: { params?: P }] : [options: { params: P }];
type ChannelDataOptions<P, T> = undefined extends P
  ? [options: { params?: P; onData: (message: ReadonlyData<T>) => void }]
  : [options: { params: P; onData: (message: ReadonlyData<T>) => void }];
/** Opens a two-way Logic channel after commit, and again when `params` change; unmounting closes it. */
export declare function useChannel<P, T, S, E = LxError>(action: ((params: P, channel: ChannelEndpoint<T, S>) => unknown) & ActionFailure<E>, ...options: ChannelDataOptions<P, T>): WithoutValue<ChannelResource<T, S, E>>;
export declare function useChannel<P, T, S, E = LxError>(action: ((params: P, channel: ChannelEndpoint<T, S>) => unknown) & ActionFailure<E>, ...options: ChannelOptions<P>): ChannelResource<T, S, E>;

export type VideoErrorCode = "VIDEO_SOURCE" | "VIDEO_NOT_GRANTED" | "VIDEO_NETWORK" | "VIDEO_NOT_FOUND" | "VIDEO_FORMAT" | "VIDEO_DECODE" | "VIDEO_DECODERS" | "VIDEO_NO_PLAYER" | "VIDEO_UNSUPPORTED";
/** When the host took the event, in epoch ms (the base of `Date.now()`). */
export interface TimeStamped { readonly timeStamp: number }
/** A press of a button or link. */
export type PressEvent = TimeStamped;
/** Focus reaching or leaving an element. `focusVisible`: focus shows, as `focus-visible:` paints it (an editor always; a control when a key, switch or assistive tool moved it). */
export interface FocusEvent extends TimeStamped { readonly focusVisible: boolean }
/** Says what to do in `message`; `recoverable` errors resume with `retry()`. */
export interface VideoError { readonly code: VideoErrorCode; readonly message: string; readonly recoverable: boolean }
export type ImageErrorCode = "IMAGE_SOURCE" | "IMAGE_NOT_FOUND" | "IMAGE_NETWORK" | "IMAGE_TOO_LARGE" | "IMAGE_FORMAT" | "IMAGE_DECODE";
/** Why an `<image>` did not load; `IMAGE_FORMAT` names the formats it takes. A changed `retryKey` loads it again. */
export interface ImageError { readonly code: ImageErrorCode; readonly message: string }
export type WebViewErrorCode = "WEBVIEW_SOURCE" | "WEBVIEW_NOT_GRANTED" | "WEBVIEW_NETWORK" | "WEBVIEW_CRASHED" | "WEBVIEW_UNSUPPORTED" | "WEBVIEW_MESSAGE_DROPPED";
export interface WebViewError { readonly code: WebViewErrorCode; readonly message: string }
/** A top-level document finished loading; an in-page navigation reports too. */
export interface WebViewLoad { readonly url: string; readonly title: string }
/** `data` is what the page passed to `window.lingxia.postMessage`; the host fills `origin` ("lxapp" for a packaged or `lx://` file). */
export interface WebViewMessage { readonly data: unknown; readonly origin: string }
/** A navigation the host cancelled: an address outside trustedDomains, or a scheme other than https. */
export interface WebViewBlocked { readonly url: string }
/** A page's embedded web document: pass it as `web` to each `<webview>` that shows it (for example an inline card and an open `<dialog>` or sheet), so moving between them keeps one live document without reloading. */
export interface WebView {
  readonly url: string;
  readonly title: string;
  readonly error: WebViewError | null;
  /** Shown full screen: the page draws it in an open `<dialog>` holding a `<webview>` of this handle; without one, the bare page fills the window. */
  readonly fullscreen: boolean;
  /** One `<webview>` at a time; Back or `exitFullscreen()` leaves. */
  requestFullscreen(): Promise<void>;
  exitFullscreen(): Promise<void>;
}
export declare function useWebView(): WebView;
export interface VideoMetadata { readonly duration: number | null; readonly videoWidth: number; readonly videoHeight: number; readonly live: boolean }
/** One quality of a `sources` video: `label` is what `setQuality` and `quality` name. */
export interface VideoSource { readonly src: string; readonly label: string }
/** A `<video>`'s source as a forwarding component takes it: spread it whole onto the `<video>`. */
export type VideoSourceProps = { src: string; sources?: never } | { sources: readonly VideoSource[]; src?: never } | { src?: never; sources?: never };
/** `quality` is the label now on screen; `auto` while the player picks it. */
export interface VideoQualityChange { readonly quality: string; readonly auto: boolean }
export interface VideoPause { readonly reason: "user" | "api" | "hidden" | "interrupted" | "replaced" | "parked" }
/** A page's player: pass it as `player` to each `<video>` that shows it. Reading a field re-renders on its change. */
export interface Video {
  readonly paused: boolean; readonly ended: boolean; readonly buffering: boolean; readonly seeking: boolean;
  readonly readyState: "empty" | "metadata" | "ready";
  /** Seconds; `duration` is null before metadata and for live streams. `buffered` is seconds ready ahead. */
  readonly currentTime: number; readonly duration: number | null; readonly buffered: number;
  readonly videoWidth: number; readonly videoHeight: number;
  readonly playbackRate: number; readonly volume: number; readonly muted: boolean;
  /** `"auto"` or the label chosen with `setQuality`; `qualities` are the labels to choose from. `"auto"` adapts but never past the smallest rendition that fills the picture (on HarmonyOS the system player chooses); a chosen label is not capped. */
  readonly quality: string; readonly qualities: readonly string[];
  readonly error: VideoError | null;
  /** Shown full screen: the page draws it in an open dialog holding a `<video>` of this player; without one, the bare picture fills the window. */
  readonly fullscreen: boolean;
  play(): Promise<void>; pause(): Promise<void>; seek(seconds: number): Promise<void>;
  setMuted(muted: boolean): Promise<void>; setVolume(volume: number): Promise<void>; setPlaybackRate(rate: number): Promise<void>;
  /** Switches at a keyframe without a restart; resolves once asked, `onQualityChange` fires when on screen. */
  setQuality(quality: string): Promise<void>;
  retry(): Promise<void>;
  /** One player at a time; back or `exitFullscreen()` leaves. */
  requestFullscreen(): Promise<void>; exitFullscreen(): Promise<void>;
}
export declare function useVideo(): Video;

/** Where a `<link to>` goes: a target of `lx.nav.go`, or `{ back: n }`. Logic navigates. */
export type LinkTarget =
  | LinkPageTarget
  | { readonly page: LinkOpenPageName; readonly params?: never; readonly replace?: true }
  | { readonly tab: LinkTabName; readonly replace?: never }
  | { readonly app: string; readonly page?: string; readonly params?: Readonly<Record<string, unknown>>; readonly channel?: "release" | "draft"; readonly version?: string; readonly replace?: never }
  | { readonly url: string; readonly replace?: never }
  | { readonly back: number; readonly replace?: never };

/** A page of this lxapp that is not a tab root; `params` is required when the page requires one. `replace` swaps the current page instead of pushing. */
export type LinkPageTarget<N extends LinkPageName = LinkPageName> = N extends unknown
  ? { readonly page: N; readonly replace?: true } & ({} extends LinkParams<N> ? { readonly params?: LinkParams<N> } : { readonly params: LinkParams<N> })
  : never;
/** Pages that take no required params: a target naming one of several (a union) checks without params. */
export type LinkOpenPageName<N extends LinkPageName = LinkPageName> = N extends unknown ? ({} extends LinkParams<N> ? N : never) : never;
/** This lxapp's page names, tab roots excepted; any string before the project's registry is generated. */
export type LinkPageName = keyof LxAppPages extends never ? string : Exclude<keyof LxAppPages, keyof LxAppTabs> & string;
export type LinkTabName = keyof LxAppPages extends never ? string : keyof LxAppTabs & string;
export type LinkParams<N> = N extends keyof LxAppPageTypes
  ? LxAppPageTypes[N] extends { readonly __lxPage: { readonly params: infer T } } ? Readonly<T> : Readonly<Record<string, unknown>>
  : Readonly<Record<string, unknown>>;

declare global {
  /** The project's page registry, generated into `.lingxia/types/`; empty until then. */
  interface LxAppPages {}
  interface LxAppTabs {}
  interface LxAppPageTypes {}
}

/** A request for an element's menu: a long press, a secondary click, or the Menu key. */
export interface ContextMenuEvent {
  /** The point in page coordinates; the element's centre from the keyboard. */
  readonly x: number;
  readonly y: number;
  readonly pointer: "touch" | "mouse" | "keyboard";
}

/**
 * Where a pointer is over an `onPointer` element: points from the top-left of its content box
 * (`width` x `height`), not clamped to it and not mirrored in a right-to-left layout. `hover` and
 * `leave` come from a mouse with no button down; `cancel` when a scroll, a pinch or a long press for a
 * menu takes the gesture. With `pointerHold`, `hold` comes at the down point once the pointer rests
 * for the system's long-press time; then `move`s and an `up` without `taps`, or `cancel`.
 * An element hears one pointer at a time; with `multiPointer` it hears every finger on it. An element
 * that also gives `aria-valuenow` is a keyboard stop: arrows on its axis and a screen reader's
 * adjust send `increment` or `decrement` with `pointer: "keyboard"` and no position.
 */
export interface PointerEvent extends TimeStamped {
  readonly phase: "down" | "move" | "up" | "hold" | "cancel" | "hover" | "leave" | "increment" | "decrement";
  /**
   * Which pointer, from its `down` to its `up` or `cancel`: 0 to 9, the lowest number free on the
   * page when it went down. 0 for `hover`, `leave`, `increment` and `decrement`.
   */
  readonly pointerId: number;
  readonly x: number; readonly y: number; readonly width: number; readonly height: number;
  /** A hovering pen reports `pen`; the mouse reports only while a button is down, or on hover. */
  readonly pointer: "touch" | "mouse" | "pen" | "keyboard";
  /** Pen only: its pressure in `[0, 1]`. */
  readonly pressure?: number;
  /**
   * On `up` after a tap (no movement past the slop, no long press): 1, or 2 for a second tap at
   * the same place within 300 ms; a third starts again at 1.
   */
  readonly taps?: number;
  /** On `up` after a drag: the release speed in points per second, when it was moving. */
  readonly velocityX?: number;
  readonly velocityY?: number;
  /** Modifier keys held; absent when none is. `meta` is Command on Apple. */
  readonly shift?: boolean;
  readonly alt?: boolean;
  readonly meta?: boolean;
  readonly ctrl?: boolean;
  /**
   * On `move`, when the page fell behind: every position since the previous event, oldest first,
   * this one last; at most 64. Draw through them for smooth ink.
   */
  readonly samples?: readonly PointerSample[];
}
/** One position of a coalesced `move`. */
export interface PointerSample extends TimeStamped {
  readonly x: number; readonly y: number;
  readonly pressure?: number;
}
/**
 * A zoom gesture on an `onPinch` element: two or more fingers, a trackpad pinch, Ctrl + wheel
 * (Cmd + wheel on Apple), the `+` and `-` keys, or a screen reader's zoom actions. Every source
 * sends `start`, any number of `move`, then `end` or `cancel`. Positions are points in the
 * element's content box.
 */
export interface PinchEvent extends TimeStamped {
  readonly phase: "start" | "move" | "end" | "cancel";
  /** The centre: the middle of the fingers, the cursor, or the element's centre from a key. */
  readonly x: number; readonly y: number; readonly width: number; readonly height: number;
  /**
   * The factor since the previous event of this gesture: multiply a zoom by it. Nothing is lost,
   * so the product over a gesture is the fingers' last spread over their spread when the second
   * landed. Above 1 zooms in: fingers apart, the wheel away from the user, `+`. 1 on `start`,
   * `end` and `cancel`.
   */
  readonly scale: number;
  /**
   * How far the centre moved since the previous event, in points, positive toward the bottom
   * and the right: add it to a pan. (A `WheelEvent`'s `dx` is a scroll distance, so a wheel pan
   * subtracts it.)
   */
  readonly dx: number; readonly dy: number;
  readonly pointer: "touch" | "trackpad" | "mouse" | "keyboard";
  /** On `end` after fingers: the centre's release speed in points per second, when it was moving. */
  readonly velocityX?: number;
  readonly velocityY?: number;
}
/** A mouse wheel or a trackpad's two-finger scroll over an `onWheel` element. */
export interface WheelEvent extends TimeStamped {
  /** `end` comes after the glide, or shortly after the fingers lift or the last notch. */
  readonly phase: "start" | "move" | "end";
  readonly x: number; readonly y: number; readonly width: number; readonly height: number;
  /**
   * How far a scroll would move, in points: positive toward the bottom and the right, with the
   * system's scroll direction already applied and never mirrored. A wheel notch is 48. Shift
   * turns a plain wheel sideways. 0 on an axis `pointerAxis` does not keep.
   */
  readonly dx: number; readonly dy: number;
  /** The glide after the fingers lift, where the platform tells it apart. */
  readonly momentum: boolean;
  readonly shift?: boolean;
  readonly alt?: boolean;
  readonly meta?: boolean;
  readonly ctrl?: boolean;
}
/**
 * Keys an editor hands to the page while it keeps the caret. Only the keys listed go to the page.
 * Returning `false` lets the key pass through to the editor's default handling; returning `true`
 * or `undefined` consumes the key. A held key repeats; an input method that is composing keeps
 * every key. `Escape` left out closes the topmost overlay. `Mod` is Cmd on Apple and Ctrl elsewhere.
 */
export type EditorKeyName =
  | "ArrowUp" | "ArrowDown" | "Enter" | "Escape" | "Home" | "End" | "PageUp" | "PageDown"
  | "Backspace" | "Tab" | "Shift+Tab"
  | "Mod+B" | "Mod+I" | "Mod+K" | "Mod+1" | "Mod+2" | "Mod+3" | "Mod+4" | "Mod+0" | "Mod+/";
export type EditorKeys = Partial<Record<EditorKeyName, () => boolean | void>>;
/**
 * An element's laid-out content box, inside its padding and border, in points, and the widths
 * its content would take at its narrowest (`minContentWidth`: every line broken, as CSS
 * `min-content`) and with no line broken (`maxContentWidth`, as `max-content`).
 */
export interface BoxSize {
  readonly width: number; readonly height: number;
  readonly minContentWidth: number; readonly maxContentWidth: number;
}
/** A box in page points. */
export interface TextRect { readonly x: number; readonly y: number; readonly width: number; readonly height: number }
/**
 * An editor's selection: UTF-16 offsets into its value (`start <= end`; equal for a caret), and where
 * it shows, in page points: `caret` (null while scrolled out of view) and a rect per selected line.
 */
export interface EditorSelection {
  readonly start: number; readonly end: number;
  readonly caret: TextRect | null; readonly rects: readonly TextRect[];
}
/** A scroll or list reached (`at: true`) or left an edge. Fires once per change, and on mount with the edges its content starts at: both when the content fits. */
export interface ScrollEdgeEvent { readonly edge: "start" | "end"; readonly at: boolean }
/** A paste into an editor, before anything is inserted. `files` and `omitted` list what a later version copies in or leaves out; today `files` is always empty. */
export interface PasteEvent extends TimeStamped {
  readonly text: string;
  readonly html?: string;
  readonly files: readonly PastedFile[];
  readonly omitted: readonly ("html" | "files")[];
  /** The UTF-16 range the paste replaces. */
  readonly selection: { readonly start: number; readonly end: number };
  /** "Paste as plain text" or "Paste and Match Style": no `html`. */
  readonly plain: boolean;
  readonly defaultPrevented: boolean;
  /** Called synchronously: nothing is inserted, the handler inserts its own result. */
  preventDefault(): void;
}
export interface PastedFile { readonly path: string; readonly type: string; readonly name?: string; readonly size: number }
/** A child on screen: `top` is its start edge from the viewport's, `ratio` the share of it shown. */
export interface VisibleItem { readonly id: string; readonly index?: number; readonly ratio: number; readonly top: number }
/** The children on screen in order; `current` is the last that reached the top, else the first. */
export interface VisibleChangeEvent extends TimeStamped { readonly items: readonly VisibleItem[]; readonly current?: string }
/** The size of the element that takes this handle as `box`; `null` until its first layout, then one render behind a change. */
export interface Box { readonly value: BoxSize | null }
/** Re-renders when the box changes; read a box from a handler with `useElement().box` instead. */
export declare function useBox(): Box;
/** The wall clock in epoch ms, floored to the `second` or `minute`. The page re-renders when it steps, only while shown; a test's pinned `now` holds it. */
export declare function useNow(granularity: "second" | "minute"): number;
/**
 * A one-shot timer the component owns. Time counts only while the page shows; the timer goes
 * with its component. Content a person must read or act on goes with `closeAfter`, not a timer.
 */
export interface Timer {
  /**
   * From a handler: run `fn` once, `ms` from now (0 to ten minutes), replacing what this timer had
   * pending. From a timer callback the wait is at least 100 ms. Throws `VIEW_RENDER` in render.
   */
  after(ms: number, fn?: () => void): void;
  /** From a handler: drop what is pending; nothing happens if nothing is. */
  cancel(): void;
  /** True from `after` until it fires or is cancelled; read in render, the component re-renders on change. */
  readonly running: boolean;
}
export declare function useTimer(): Timer;
/**
 * Calls `fn` every `ms` (100 to ten minutes) while the component is rendered, the page shows and
 * `enabled` is not false; the latest render's `fn`, first one interval after it starts. A new `ms`
 * or `enabled` turning true restarts the wait. Repetition faster than 100 ms is motion.
 */
export declare function useEvery(ms: number, fn: () => void, options?: { enabled?: boolean }): void;
/**
 * From a handler: scrolls the element with this `id` into view inside its `<scroll>`s, once the
 * render the handler causes is on screen. A `<List>` row that is not rendered has no element; use
 * the list's `anchor`.
 */
export declare function reveal(id: string, options?: { block?: 'nearest' | 'start' }): void;

export type LeaveReason = "back" | "home";
export interface LeaveGuard {
  readonly leaving: LeaveReason | null; readonly requests: number; readonly error: LxError | null;
  answer(leave: boolean): void; request(reason: LeaveReason): void;
}
/**
 * While `enabled` (by default), Back and Home ask before leaving: `leaving` names which, and
 * `answer(true)` leaves. Nested guards answer newest first.
 */
export declare function useConfirmLeave(options?: { enabled?: boolean }): LeaveGuard;

/** Logical edge insets (in logical dp/pt). `inlineStart`/`inlineEnd` mirror `left`/`right` in LTR and flip in RTL. */
export interface Edges {
  readonly top: number;
  readonly right: number;
  readonly bottom: number;
  readonly left: number;
  readonly inlineStart: number;
  readonly inlineEnd: number;
}

/** Physical display hinge/crease intersecting the page canvas, in page-local logical coordinates. */
export interface HingeRect {
  readonly x: number;
  readonly y: number;
  readonly width: number;
  readonly height: number;
  readonly orientation: "vertical" | "horizontal";
  readonly posture: "flat" | "half-opened";
}

/** Edges on which a direct child of `<page>` extends to the physical screen edge beneath bars and cutouts. */
export type BleedEdge = boolean | "top" | "bottom" | "horizontal";

/** Overrides `env.sizeClass` and `regular:` class matching for its subtree (used by `<ListDetail>` / `<Split>`). */
export declare function SizeClassScope(props: { value: "compact" | "regular"; key?: string; children?: JSX.Element | null | false }): JSX.Element;

/** While `enabled` (by default), Back calls `onBack` instead of leaving; the newest handler wins, and Home is never caught. */
export declare function useBackHandler(onBack: () => void, options?: { enabled?: boolean }): void;

/** Nearest-rank percentiles, in ms. */
export interface Percentiles { readonly p50: number; readonly p95: number; readonly p99: number; readonly max: number }
/**
 * Frames this page showed in a window. A frame time is the gap between two frames shown back to
 * back; a frame after idle has none. `dropped` counts skipped display refreshes, `jank` frame
 * times over twice the refresh interval. `null` where the window holds no sample.
 */
export interface FrameStats {
  readonly windowMs: number; readonly frames: number; readonly samples: number;
  readonly refreshMs: number | null; readonly frameTimeMs: Percentiles | null; readonly fps: number | null;
  readonly dropped: number; readonly jank: number; readonly late: number;
  readonly cpuMs: Percentiles | null; readonly queueMs: Percentiles | null; readonly gpuMs: Percentiles | null;
  readonly inputToPresent: { readonly count: number; readonly lastMs: number | null; readonly ms: Percentiles | null };
  readonly firstPresentMs: number | null; readonly firstPresentReason: string | null; readonly reveals: number;
  /** Each reveal's wait for a frame, over the window. */
  readonly revealMs: Percentiles | null;
  /** Renders and `onFrame` runs that overran the JavaScript budget. */
  readonly overruns: number;
}
/** Measure this page's frames for `ms` (at most 60000) from now; resolves when the window ends. */
export declare function measureFrames(ms: number): Promise<FrameStats>;
/** A `className` value `cx` joins: falsy parts drop out; a map keeps the keys whose value is truthy. */
export type ClassValue = string | number | false | null | undefined | readonly ClassValue[] | { readonly [className: string]: unknown };
/** Joins class text, as `clsx`. The build checks every class it can see in the arguments. */
export declare function cx(...values: ClassValue[]): string;

export declare function List<T>(props: DataListProps<T>): JSX.Element;
export interface BoxShadow { offsetX?: number; offsetY?: number; blur?: number; spread?: number; color?: Color }
/** Strokes around the box (`outer`, after an `offset` gap) and inside its border (`inner`); they never take layout space. */
export interface Ring {
  outer?: { width: number; offset?: number; color?: Color; offsetColor?: Color };
  inner?: { width: number; color?: Color };
}
/** A stop colour: any colour but `currentColor`. */
export interface GradientStop { offset: number; color: Color }
/** Positions are fractions of the box; conic angles are degrees clockwise from the top. */
export type BackgroundGradient =
  | { kind?: "linear"; direction?: "top" | "right" | "bottom" | "left" | "top-right" | "bottom-right" | "bottom-left" | "top-left"; angle?: number; colorSpace?: "srgb" | "oklab"; stops: ReadonlyArray<GradientStop> }
  | { kind: "radial"; shape?: "circle" | "ellipse"; size?: "closest-side" | "closest-corner" | "farthest-side" | "farthest-corner"; at?: readonly [number, number]; colorSpace?: "srgb" | "oklab"; stops: ReadonlyArray<GradientStop> }
  | { kind: "conic"; from?: number; at?: readonly [number, number]; colorSpace?: "srgb" | "oklab"; stops: ReadonlyArray<GradientStop> };
export interface PieLayout { center: readonly [number, number]; innerRadius: number; outerRadius: number; emphasisScale?: number }
/** A vector paint: a colour, `none`, or `url(#id)` naming one of the vector's `gradients`. */
export type VectorPaint = Color | "none" | `url(#${string})`;
export interface VectorPath {
  /** Pairs this path with the previous source's path of the same key for `transition-[d]`; unkeyed paths pair by position. */
  key?: string;
  /** What the path's whole length counts as for `strokeDasharray`/`strokeDashoffset`: with `1`, a dash of `[1]` offset from 1 to 0 under `transition-[d]` draws the line in. */
  pathLength?: number;
  d: string; fill?: VectorPaint; stroke?: VectorPaint; strokeWidth?: number; strokeDasharray?: readonly number[]; strokeDashoffset?: number;
  strokeLinecap?: "butt" | "round" | "square"; strokeLinejoin?: "miter" | "round" | "bevel";
  /** An SVG transform list: matrix, translate, scale, rotate, skewX, skewY. */
  transform?: string; vectorEffect?: "none" | "non-scaling-stroke";
}
/** SVG gradient; coordinates default to `objectBoundingBox` units. */
export interface VectorGradient {
  type: "linear" | "radial" | "conic"; x1?: number; y1?: number; x2?: number; y2?: number;
  cx?: number; cy?: number; r?: number; fx?: number; fy?: number; fr?: number;
  /** Conic start angle, degrees clockwise from the top. */
  from?: number;
  units?: "objectBoundingBox" | "userSpaceOnUse"; spread?: "pad" | "reflect" | "repeat";
  stops: ReadonlyArray<{ offset: number; color: Color; opacity?: number }>;
}
/** The current transform as `getTransform` reads it: a `DOMMatrix`'s 2D members, frozen. */
export interface CanvasMatrix {
  readonly a: number; readonly b: number; readonly c: number; readonly d: number; readonly e: number; readonly f: number;
  readonly m11: number; readonly m12: number; readonly m21: number; readonly m22: number; readonly m41: number; readonly m42: number;
  readonly is2D: true; readonly isIdentity: boolean;
}
/** A gradient for `fillStyle` or `strokeStyle`, interpolated in sRGB; its stops are read when a fill or stroke uses it. Up to 64 stops. */
export interface CanvasGradient {
  addColorStop(offset: number, color: Color): void;
}
/**
 * `createPattern`'s image, tiled from its top-left in the user space of the fill. Nothing draws
 * until the source has loaded; then the canvas repaints.
 */
export interface CanvasPattern {
  /** `a`..`f` or `m11`..`m42`; a member left out is the identity's. */
  setTransform(matrix?: Partial<CanvasMatrix>): void;
}
/** The standard's `ImageData`, also a global: `width` × `height` RGBA pixels, unpremultiplied, in sRGB. Past `canvasPixelBytes` it throws a RangeError, as an allocation past memory does. */
export declare class ImageData {
  constructor(width: number, height: number);
  constructor(data: Uint8ClampedArray, width: number, height?: number);
  readonly width: number; readonly height: number;
  readonly data: Uint8ClampedArray;
  readonly colorSpace: "srgb";
}
/** `toImage`'s options: `scale` pixels a point (the device's by default, up to 4), the file type, and the JPEG quality, 0 to 1. */
export interface CanvasImageOptions { scale?: number; type?: "png" | "jpeg"; quality?: number }
/** The path-building calls a context and a `Path2D` share. */
export interface CanvasPathMethods {
  closePath(): void;
  moveTo(x: number, y: number): void; lineTo(x: number, y: number): void;
  quadraticCurveTo(cx: number, cy: number, x: number, y: number): void;
  bezierCurveTo(c1x: number, c1y: number, c2x: number, c2y: number, x: number, y: number): void;
  arc(x: number, y: number, radius: number, startAngle: number, endAngle: number, counterclockwise?: boolean): void;
  arcTo(x1: number, y1: number, x2: number, y2: number, radius: number): void;
  ellipse(x: number, y: number, radiusX: number, radiusY: number, rotation: number, startAngle: number, endAngle: number, counterclockwise?: boolean): void;
  rect(x: number, y: number, width: number, height: number): void;
  roundRect(x: number, y: number, width: number, height: number, radii?: number | readonly number[]): void;
}
/**
 * The standard's `Path2D`, also a global: empty, a copy of another, or SVG path data (drawn up to
 * its first error). A drawing sends a path once and names it at each use.
 */
export declare class Path2D implements CanvasPathMethods {
  constructor(path?: Path2D | string);
  /** Appends `path`'s subpaths, placed by `transform` (`a`..`f` or `m11`..`m42`). */
  addPath(path: Path2D, transform?: Partial<CanvasMatrix>): void;
  closePath(): void;
  moveTo(x: number, y: number): void; lineTo(x: number, y: number): void;
  quadraticCurveTo(cx: number, cy: number, x: number, y: number): void;
  bezierCurveTo(c1x: number, c1y: number, c2x: number, c2y: number, x: number, y: number): void;
  arc(x: number, y: number, radius: number, startAngle: number, endAngle: number, counterclockwise?: boolean): void;
  arcTo(x1: number, y1: number, x2: number, y2: number, radius: number): void;
  ellipse(x: number, y: number, radiusX: number, radiusY: number, rotation: number, startAngle: number, endAngle: number, counterclockwise?: boolean): void;
  rect(x: number, y: number, width: number, height: number): void;
  roundRect(x: number, y: number, width: number, height: number, radii?: number | readonly number[]): void;
}
/**
 * What `measureText` reads, as the standard defines each field, from the shaped line in the
 * current font, alignment and baseline. The em box splits the font size in the font's own
 * ascent-to-descent ratio; the hanging baseline is four fifths of the ascent and the ideographic
 * one the descent, as text draws.
 */
export interface TextMetrics {
  readonly width: number;
  readonly actualBoundingBoxLeft: number; readonly actualBoundingBoxRight: number;
  readonly actualBoundingBoxAscent: number; readonly actualBoundingBoxDescent: number;
  readonly fontBoundingBoxAscent: number; readonly fontBoundingBoxDescent: number;
  readonly emHeightAscent: number; readonly emHeightDescent: number;
  readonly hangingBaseline: number; readonly alphabeticBaseline: number; readonly ideographicBaseline: number;
}
export type CanvasCompositeOperation = "source-over" | "source-in" | "source-out" | "source-atop" | "destination-over"
  | "destination-in" | "destination-out" | "destination-atop" | "lighter" | "copy" | "xor" | "multiply" | "screen"
  | "overlay" | "darken" | "lighten" | "color-dodge" | "color-burn" | "hard-light" | "soft-light" | "difference"
  | "exclusion" | "hue" | "saturation" | "color" | "luminosity" | "plus-lighter";
/**
 * The recording 2D context a canvas's `paint`, `onFrame`, `draw` and `append` hand their
 * callback: a subset of the web's `CanvasRenderingContext2D`. A member that exists has the
 * standard's signature and behaviour; a missing member does not exist here. The extensions: theme
 * roles and app colours as colours, `drawImage(src)` taking a source string, `points`, `rects` and
 * `lines`, the size as the callback's second argument, and `currentColor` as the default fill and stroke.
 * A call throws where the standard throws, with its error name and `code: 'VIEW_CANVAS'`; a colour
 * or font the canvas cannot take is ignored, as the web ignores it, and reported once. Coordinates
 * are points from the content box's top-left. Each callback starts from the default state; no
 * pixels are read back (`getImageData` does not exist; `toImage` writes the picture to a file).
 */
export interface CanvasContext extends CanvasPathMethods {
  fillStyle: Color | CanvasGradient | CanvasPattern; strokeStyle: Color | CanvasGradient | CanvasPattern;
  createLinearGradient(x0: number, y0: number, x1: number, y1: number): CanvasGradient;
  createRadialGradient(x0: number, y0: number, r0: number, x1: number, y1: number, r1: number): CanvasGradient;
  createConicGradient(startAngle: number, x: number, y: number): CanvasGradient;
  /** `src` is a source string, as `drawImage` takes; a pattern exists at once and draws once its image has loaded. */
  createPattern(src: string, repetition: "repeat" | "repeat-x" | "repeat-y" | "no-repeat" | "" | null): CanvasPattern;
  /**
   * Drawn under fills, strokes, text and images: a colour, offset in canvas points whatever the
   * transform, blurred by `shadowBlur` (a deviation of half of it). A transparent colour, or no
   * offset and no blur, draws none.
   */
  shadowColor: Color; shadowBlur: number; shadowOffsetX: number; shadowOffsetY: number;
  /**
   * A CSS filter list over each draw: `blur()`, `opacity()` and `drop-shadow()`, up to 8, in
   * absolute lengths. Any other function is ignored as valid CSS the canvas does not draw.
   */
  filter: string;
  createImageData(width: number, height: number): ImageData; createImageData(imageData: ImageData): ImageData;
  /**
   * Replaces the pixels of a rectangle, one a point from `(dx, dy)`, ignoring the transform,
   * alpha, compositing, shadow, filter and clips. A drawing sends at most `canvasPixelBytes`.
   */
  putImageData(imageData: ImageData, dx: number, dy: number): void;
  putImageData(imageData: ImageData, dx: number, dy: number, dirtyX: number, dirtyY: number, dirtyWidth: number, dirtyHeight: number): void;
  globalAlpha: number; lineWidth: number;
  lineCap: "butt" | "round" | "square"; lineJoin: "miter" | "round" | "bevel"; miterLimit: number;
  save(): void; restore(): void;
  translate(x: number, y: number): void; scale(x: number, y: number): void; rotate(radians: number): void;
  transform(a: number, b: number, c: number, d: number, e: number, f: number): void;
  setTransform(a: number, b: number, c: number, d: number, e: number, f: number): void;
  /** `a`..`f` or `m11`..`m42`; a member left out is the identity's. */
  setTransform(matrix?: Partial<CanvasMatrix>): void;
  getTransform(): CanvasMatrix;
  resetTransform(): void;
  /** Up to 16 dash lengths; an empty list draws solid. */
  setLineDash(segments: readonly number[]): void;
  /** A copy; an odd list reads back repeated, as it draws. */
  getLineDash(): number[];
  lineDashOffset: number;
  beginPath(): void;
  fill(fillRule?: "nonzero" | "evenodd"): void; fill(path: Path2D, fillRule?: "nonzero" | "evenodd"): void;
  stroke(path?: Path2D): void;
  clip(fillRule?: "nonzero" | "evenodd"): void; clip(path: Path2D, fillRule?: "nonzero" | "evenodd"): void;
  /** Hit tests in JS: `(x, y)` is in canvas points, untransformed; the path follows the current transform. */
  isPointInPath(x: number, y: number, fillRule?: "nonzero" | "evenodd"): boolean;
  isPointInPath(path: Path2D, x: number, y: number, fillRule?: "nonzero" | "evenodd"): boolean;
  /** As the current line width, caps, joins, miter limit and dashes would stroke it. */
  isPointInStroke(x: number, y: number): boolean;
  isPointInStroke(path: Path2D, x: number, y: number): boolean;
  /**
   * Each draw composes with what the canvas holds; every keyword draws. `clear` and `plus-darker`
   * are ignored and reported.
   */
  globalCompositeOperation: CanvasCompositeOperation;
  /** Clears the canvas and returns every setting, the path and the transform to the defaults. */
  reset(): void;
  fillRect(x: number, y: number, width: number, height: number): void;
  strokeRect(x: number, y: number, width: number, height: number): void;
  /** Erases to transparent, so what lies under the canvas shows; within the transform and clips. */
  clearRect(x: number, y: number, width: number, height: number): void;
  /**
   * The CSS `font` shorthand; it reads back serialised. `px`/`pt` sizes are fixed; `em`, `%`, `rem`
   * and size keywords follow the `<canvas>` element's font size and so the system text size. Up
   * to 4 families the page declared, each drawn once loaded, then the generic; line height is
   * ignored.
   */
  font: string;
  textAlign: "start" | "end" | "left" | "right" | "center";
  textBaseline: "top" | "hanging" | "middle" | "alphabetic" | "ideographic" | "bottom";
  /** `inherit` draws left to right. */
  direction: "ltr" | "rtl" | "inherit";
  /** A CSS length (`'2px'`, `'0.1em'`); `em` follows the font. */
  letterSpacing: string; wordSpacing: string;
  /** `none` turns kerning off. */
  fontKerning: "auto" | "normal" | "none";
  fontStretch: "ultra-condensed" | "extra-condensed" | "condensed" | "semi-condensed" | "normal" | "semi-expanded" | "expanded" | "extra-expanded" | "ultra-expanded";
  /** Drawn with the font's own caps features; a font without them draws normal caps. */
  fontVariantCaps: "normal" | "small-caps" | "all-small-caps" | "petite-caps" | "all-petite-caps" | "unicase" | "titling-caps";
  /** Read back as set; text renders the same for each. */
  textRendering: "auto" | "optimizeSpeed" | "optimizeLegibility" | "geometricPrecision";
  /**
   * Shapes `text` as `fillText` would draw it, synchronously, cached per font and string. A size in
   * `em`, `%` or `rem` follows the element, so measure in `paint`: it runs again when that changes or a font loads.
   */
  measureText(text: string): TextMetrics;
  /** Text is shaped when the drawing reaches the canvas, with the fonts loaded then; glyphs draw as outlines, so colour emoji draw in the fill. */
  fillText(text: string, x: number, y: number, maxWidth?: number): void;
  strokeText(text: string, x: number, y: number, maxWidth?: number): void;
  /**
   * Draws an image by its source, the path or URL `<image src>` takes, not an image object: nothing
   * shows until it has loaded, then the canvas repaints. Sizes and source rectangles are in the
   * image's own pixels, as on the web.
   */
  drawImage(src: string, dx: number, dy: number): void;
  drawImage(src: string, dx: number, dy: number, dw: number, dh: number): void;
  drawImage(src: string, sx: number, sy: number, sw: number, sh: number, dx: number, dy: number, dw: number, dh: number): void;
  imageSmoothingEnabled: boolean;
  /** `high` samples bicubic; `low` and `medium` bilinear. */
  imageSmoothingQuality: "low" | "medium" | "high";
  /** Fills a dot of `radius` at each `[x, y]` pair of `xy`, in `fillStyle`: one mark set, not a path per dot. */
  points(xy: ArrayLike<number>, radius: number): void;
  /** Fills a rectangle for each `[x, y, width, height]` quadruple of `xywh`, in `fillStyle`. */
  rects(xywh: ArrayLike<number>): void;
  /** Strokes one polyline through each `[x, y]` pair of `xy` in one command, as `stroke` would. */
  lines(xy: ArrayLike<number>): void;
}
/** A canvas's content box in points. */
export interface CanvasSize { readonly width: number; readonly height: number }
/**
 * One `onFrame` call: the content box, the canvas's own `time` in ms (0 on its first frame,
 * advancing only by delivered frames) and `delta` since its previous frame (0 first, at most 100).
 */
export interface CanvasFrame extends CanvasSize { readonly time: number; readonly delta: number }
/** A `<canvas>` handle for handlers: attach it with `ref`; it is never null. */
export interface Canvas extends ElementMembers {
  readonly [handleKind]: "canvas";
  /**
   * Records `paint` in place of the picture, from a handler; the page does not render. A
   * `<canvas>` with a `paint` prop is redrawn from it on its next render. Throws in render: there
   * the picture is the `paint` prop. On a canvas no longer on the page it does nothing.
   */
  draw(paint: (ctx: CanvasContext, size: CanvasSize) => void): void;
  /**
   * Records `paint` on top of the picture, sending only the new calls; from handlers only. Limits
   * bound one append: past them, or after many appends, what the canvas shows is flattened into
   * pixels at the device scale, keeping its colours through a theme change and its size through
   * a resize. A `paint` prop or the next `onFrame` replaces what was appended.
   */
  append(paint: (ctx: CanvasContext, size: CanvasSize) => void): void;
  /**
   * The picture as a temporary image file, at the canvas size × `scale`, theme roles as they
   * show now; from handlers only. Resolves to its path once every image it draws has loaded, and
   * rejects with `code: 'VIEW_CANVAS'` if one fails, after 10 s, or while the page is hidden. It
   * waits for this canvas's queued drawings. A JPEG composes onto black.
   */
  toImage(options?: CanvasImageOptions): Promise<string>;
}
export declare function useCanvas(): Canvas;
/** React's `{ current }`: one per component instance, kept across renders; setting it never renders. */
export declare function useRef<T>(initial: T): { current: T };
/** One choice of a `<select>`. */
export interface ChoiceOption { readonly value: string; readonly label: string; readonly disabled?: boolean; readonly "data-testid"?: string }
/** HTML autocomplete tokens; Android maps them to autofill hints. */
export type AutoComplete = "off" | "on" | "username" | "current-password" | "new-password" | "one-time-code" | "email" | "tel" | "name" | "given-name" | "family-name" | "street-address" | "postal-code" | "country" | "cc-number" | "cc-exp" | "cc-csc" | "bday";

/** A transport failure any call can reject with, as the WebView bridge's `BRIDGE_ERROR` defines it. */
export type BridgeErrorCode = "BRIDGE_NOT_READY" | "BRIDGE_PROTOCOL_MISMATCH" | "BRIDGE_HANDSHAKE_FAILED" | "BRIDGE_MALFORMED_MESSAGE" | "BRIDGE_METHOD_NOT_FOUND" | "BRIDGE_TOPIC_NOT_FOUND" | "BRIDGE_CAPABILITY_DENIED" | "BRIDGE_OUTBOX_FULL" | "BRIDGE_STREAM_OVERFLOW" | "BRIDGE_STREAM_CLOSED" | "BRIDGE_MESSAGE_TOO_LARGE";

/** The page's environment (`view.env`): read-only, and a change re-renders the page. */
export interface Env {
  /** The effective appearance: the lxapp's fixed one, else the user's preference, else the product default, else the system. */
  readonly appearance: "light" | "dark";
  /** The page surface in logical pixels. */
  readonly viewport: Readonly<{ width: number; height: number }>;
  /** System bars and host chrome over the surface, logical pixels. */
  readonly insets: Readonly<Edges>;
  /** The system bars alone (status bar, cutout, home indicator), as CSS `env(safe-area-inset-*)`; a dialog covering host chrome pads by these, logical pixels. */
  readonly safeArea: Readonly<Edges>;
  /** Physical display hinge/crease intersecting this page canvas in local logical pixels; null when absent. */
  readonly hinge: Readonly<HingeRect> | null;
  readonly keyboard: Readonly<{ height: number }>;
  /** The host's capsule (the ··· and close control) where it floats over the page, in page coordinates, logical pixels; `null` when the host shows none or it sits in a nav bar. The same box Web pages read as `--lx-page-chrome-capsule-*`. */
  readonly capsule: Readonly<{ x: number; y: number; width: number; height: number }> | null;
  /** `fine` pointers (mouse, trackpad) hover; `coarse` ones (touch) do not. */
  readonly pointer: "fine" | "coarse";
  /** `compact` below 600 logical pixels of page width, else `regular`, with 24 pixels of hysteresis: compact holds until 624, regular until below 576. Near the edge it can disagree with `min-[600px]:`; use `sizeClass` for structure and `min-[…]:` for spacing and type. */
  readonly sizeClass: "compact" | "regular";
  /** The language the page's text is in: the host's display language narrowed to the `languages` its lxapp.json lists. `t`, built-in words, direction and glyph forms follow it. */
  readonly language: string;
  /** The system asks for reduced motion; `motion-reduce:`/`motion-safe:` follow it. */
  readonly reducedMotion: boolean;
  /** The system asks for increased contrast; the palette resolves its high-contrast variant. */
  readonly highContrast: boolean;
  /** The platform's animation duration multiplier (0..10, default 1); 0 also sets `reducedMotion`. */
  readonly animatorDurationScale: number;
  /** 12- or 24-hour clock: the user's system setting, else the custom of the system language. */
  readonly hourCycle: "h12" | "h23";
  /** The device's time zone, an IANA name such as `Europe/Berlin` (`UTC` until the host reports one); pass it as `timeZone` to `dateParts` and `fromDateParts`. */
  readonly timeZone: string;
  /** The first day of the week, a `Weekday` (1 = Monday … 7 = Sunday): the user's system setting, else the custom of the system language. */
  readonly firstWeekday: Weekday;
  /** Inline direction derived from `language`. */
  readonly direction: "ltr" | "rtl";
  /** Whether the window can dock a `placement: 'aside'` beside the main; false until the host reports it. */
  readonly canDock: boolean;
  /** `fallback: "driver"` when this device's GPU driver failed and pages render on the CPU. */
  readonly renderer?: Readonly<{ fallback: "driver" | null }>;
  /** How much the system's text size grows body text: 1 at the default size, 2 when it is twice as large, after the lxapp's `maxTextScale`. Sizes already follow it; read it only for a layout that must change shape, such as fewer columns. */
  readonly textScale: number;
}

/** A theme colour role; it resolves per appearance, so `dark:` is never needed on one. */
export type ColorRole = "canvas" | "surface" | "surface-raised" | "surface-sunken" | "line" | "text" | "text-muted" | "text-faint" | "accent" | "on-accent" | "accent-soft" | "on-accent-soft" | "danger" | "on-danger" | "danger-soft" | "success" | "on-success" | "success-soft" | "warning" | "on-warning" | "warning-soft" | "focus" | "scrim" | "chart-1" | "chart-2" | "chart-3" | "chart-4" | "chart-5" | "line-strong" | "selection" | "shadow" | "media" | "on-media" | "surface-overlay" | "knob" | "success-mark" | "warning-mark" | "danger-mark" | "media-canvas" | "info" | "on-info" | "info-soft" | "info-mark" | "hue-1" | "hue-2" | "hue-3" | "hue-4" | "hue-5" | "hue-6" | "hue-7" | "hue-8" | "hue-1-soft" | "hue-2-soft" | "hue-3-soft" | "hue-4-soft" | "hue-5-soft" | "hue-6-soft" | "hue-7-soft" | "hue-8-soft" | "chart-6" | "chart-7" | "chart-8" | "accent-solid" | "on-accent-solid" | "danger-solid" | "on-danger-solid" | "accent-solid-hover" | "accent-solid-pressed" | "danger-solid-hover" | "danger-solid-pressed" | "neutral-soft";
/** A colour the app's theme names, optionally at an alpha percent (`'app.trend-up'`, `'app.trend-up/40'`). */
export type AppColor = `app.${string}`;
/** A CSS named colour; any case is taken. */
export type NamedColor = "aliceblue" | "antiquewhite" | "aqua" | "aquamarine" | "azure" | "beige" | "bisque" | "black" | "blanchedalmond" | "blue" | "blueviolet" | "brown" | "burlywood" | "cadetblue" | "chartreuse" | "chocolate" | "coral" | "cornflowerblue" | "cornsilk" | "crimson" | "cyan" | "darkblue" | "darkcyan" | "darkgoldenrod" | "darkgray" | "darkgreen" | "darkgrey" | "darkkhaki" | "darkmagenta" | "darkolivegreen" | "darkorange" | "darkorchid" | "darkred" | "darksalmon" | "darkseagreen" | "darkslateblue" | "darkslategray" | "darkslategrey" | "darkturquoise" | "darkviolet" | "deeppink" | "deepskyblue" | "dimgray" | "dimgrey" | "dodgerblue" | "firebrick" | "floralwhite" | "forestgreen" | "fuchsia" | "gainsboro" | "ghostwhite" | "gold" | "goldenrod" | "gray" | "green" | "greenyellow" | "grey" | "honeydew" | "hotpink" | "indianred" | "indigo" | "ivory" | "khaki" | "lavender" | "lavenderblush" | "lawngreen" | "lemonchiffon" | "lightblue" | "lightcoral" | "lightcyan" | "lightgoldenrodyellow" | "lightgray" | "lightgreen" | "lightgrey" | "lightpink" | "lightsalmon" | "lightseagreen" | "lightskyblue" | "lightslategray" | "lightslategrey" | "lightsteelblue" | "lightyellow" | "lime" | "limegreen" | "linen" | "magenta" | "maroon" | "mediumaquamarine" | "mediumblue" | "mediumorchid" | "mediumpurple" | "mediumseagreen" | "mediumslateblue" | "mediumspringgreen" | "mediumturquoise" | "mediumvioletred" | "midnightblue" | "mintcream" | "mistyrose" | "moccasin" | "navajowhite" | "navy" | "oldlace" | "olive" | "olivedrab" | "orange" | "orangered" | "orchid" | "palegoldenrod" | "palegreen" | "paleturquoise" | "palevioletred" | "papayawhip" | "peachpuff" | "peru" | "pink" | "plum" | "powderblue" | "purple" | "rebeccapurple" | "red" | "rosybrown" | "royalblue" | "saddlebrown" | "salmon" | "sandybrown" | "seagreen" | "seashell" | "sienna" | "silver" | "skyblue" | "slateblue" | "slategray" | "slategrey" | "snow" | "springgreen" | "steelblue" | "tan" | "teal" | "thistle" | "tomato" | "turquoise" | "violet" | "wheat" | "white" | "whitesmoke" | "yellow" | "yellowgreen";
/** A CSS system colour; each is a theme role (`Canvas` is `canvas`), so it follows light and dark. */
export type SystemColor = "Canvas" | "CanvasText" | "AccentColor" | "AccentColorText" | "Field" | "FieldText" | "GrayText" | "Highlight" | "HighlightText" | "LinkText" | "VisitedText" | "ActiveText" | "Mark" | "MarkText" | "ButtonFace" | "ButtonText" | "ButtonBorder" | "SelectedItem" | "SelectedItemText";
/**
 * Any CSS colour: hex (3, 4, 6 or 8 digits), a named or system colour, `transparent`,
 * `currentColor`, a colour function, `light-dark()` or `color-mix()`; or a theme role, a role at an
 * alpha percent (`'accent/12'`) or an app colour. A role, an app colour or a `light-dark()` or
 * `color-mix()` of them follows light and dark; a fixed colour paints as written in every look.
 * Wide gamut maps to sRGB. Relative colour syntax is not supported.
 */
export type Color = ColorRole | `${ColorRole}/${number}` | AppColor | NamedColor | SystemColor | "transparent" | "currentColor" | `#${string}`
  | `${"rgb" | "rgba" | "hsl" | "hsla" | "hwb" | "lab" | "lch" | "oklab" | "oklch" | "color" | "color-mix" | "light-dark"}(${string})`;
/** A generic family: `sans-serif`, `serif` and `monospace` are the theme's faces; `system-ui` and `ui-*` the platform's. */
export type GenericFamily = "serif" | "sans-serif" | "monospace" | "cursive" | "fantasy" | "system-ui" | "ui-serif" | "ui-sans-serif" | "ui-monospace" | "ui-rounded" | "emoji" | "math" | "fangsong";
/** 1 to 1000, a keyword, or `bolder`/`lighter` than the parent. */
export type FontWeight = number | "normal" | "bold" | "bolder" | "lighter";
/** Logical pixels, a length (`em` and `%` of the parent's size), or an absolute or relative keyword. */
export type FontSize = number | `${number}${"px" | "pt" | "em" | "rem" | "%"}` | "xx-small" | "x-small" | "small" | "medium" | "large" | "x-large" | "xx-large" | "xxx-large" | "smaller" | "larger";

/** CSS-named style; each element accepts the subset its `*Style` type lists. */
export interface Style {
  /** Width in logical pixels, a percent of the parent, a viewport unit, `ch`, or an intrinsic size. */
  width?: number | `${number}%` | `${number}vw` | `${number}vh` | `${number}ch` | "auto" | "fit-content" | "max-content" | "min-content";
  /** Height in logical pixels, a percent of the parent, a viewport unit, or an intrinsic size. */
  height?: number | `${number}%` | `${number}vw` | `${number}vh` | "auto" | "fit-content" | "max-content" | "min-content";
  /** The smallest width layout may give it. */
  minWidth?: number | `${number}%` | `${number}vw` | `${number}vh` | `${number}ch` | "fit-content" | "max-content" | "min-content";
  /** The smallest height layout may give it. */
  minHeight?: number | `${number}%` | `${number}vw` | `${number}vh` | "fit-content" | "max-content" | "min-content";
  /** The largest width layout may give it. */
  maxWidth?: number | `${number}%` | `${number}vw` | `${number}vh` | `${number}ch` | "fit-content" | "max-content" | "min-content";
  /** Width divided by height, kept when only one of them is set. */
  aspectRatio?: number | "auto";
  /** The largest height layout may give it. */
  maxHeight?: number | `${number}%` | `${number}vw` | `${number}vh` | "fit-content" | "max-content" | "min-content";
  /** Space outside the border on every side; `auto` takes the free space. */
  margin?: number | "auto";
  /** Space outside the top border. */
  marginTop?: number | "auto";
  /** Space outside the right border. */
  marginRight?: number | "auto";
  /** Space outside the bottom border. */
  marginBottom?: number | "auto";
  /** Space outside the left border. */
  marginLeft?: number | "auto";
  /** Space outside the start border: left in left-to-right text, right in right-to-left. */
  marginInlineStart?: number | "auto";
  /** Space outside the end border: right in left-to-right text, left in right-to-left. */
  marginInlineEnd?: number | "auto";
  /** `relative` offsets it from its place; `absolute` places it in its parent; `fixed` in the screen; `sticky` sticks inside its scroll. */
  position?: "relative" | "absolute" | "fixed" | "sticky";
  /** Offset of every edge from the containing box, for a positioned element. */
  inset?: number | `${number}%`;
  /** Offset of the top edge; `anchor(center)` centres an anchored popover on its anchor. */
  top?: number | `${number}%` | "anchor(center)";
  /** Offset of the right edge; `anchor(center)` centres an anchored popover on its anchor. */
  right?: number | `${number}%` | "anchor(center)";
  /** Offset of the bottom edge; `anchor(center)` centres an anchored popover on its anchor. */
  bottom?: number | `${number}%` | "anchor(center)";
  /** Offset of the left edge; `anchor(center)` centres an anchored popover on its anchor. */
  left?: number | `${number}%` | "anchor(center)";
  /** Offset of the start edge, following the text direction. */
  insetInlineStart?: number | `${number}%` | "anchor(center)";
  /** Offset of the end edge, following the text direction. */
  insetInlineEnd?: number | `${number}%` | "anchor(center)";
  /** Paint order among siblings; higher paints over lower. */
  zIndex?: number;
  /** Where an anchored popover sits against its anchor; it flips when that side lacks room. */
  positionArea?: "bottom span-inline-end" | "bottom span-inline-start" | "bottom" | "top span-inline-end" | "top span-inline-start" | "top" | "inline-end span-block-end" | "inline-end span-block-start" | "inline-end" | "inline-start span-block-end" | "inline-start span-block-start" | "inline-start";
  /** Comma-separated fallback position-area list tried in order when `positionArea` lacks room. */
  positionTry?: string;
  /** Whether pointer hit-testing reaches this box and its subtree (`none` passes taps through unless a descendant sets `auto`). */
  pointerEvents?: "auto" | "none";
  /** Share of the free space along the main axis it takes. */
  flexGrow?: number;
  /** Share of the overflow along the main axis it gives up; 0 keeps its size. */
  flexShrink?: number;
  /** Main-axis size before free space is shared out. */
  flexBasis?: number | `${number}%` | "auto";
  /** Cross-axis alignment of this item, overriding its parent's `alignItems`. */
  alignSelf?: "flex-start" | "start" | "center" | "flex-end" | "end" | "stretch" | "baseline" | "safe center" | "safe flex-end" | "safe end";
  /** Grid columns it spans, as `start / end` or `span n`. */
  gridColumn?: number | string;
  /** Grid line its column span starts at. */
  gridColumnStart?: number | string;
  /** Grid line its column span ends at, or `span n`. */
  gridColumnEnd?: number | string;
  /** Grid rows it spans, as `start / end` or `span n`. */
  gridRow?: number | string;
  /** Grid line its row span starts at. */
  gridRowStart?: number | string;
  /** Grid line its row span ends at, or `span n`. */
  gridRowEnd?: number | string;
  /** Inline alignment of this grid item in its cell. */
  justifySelf?: "start" | "center" | "end" | "stretch" | "baseline" | "safe center" | "safe end";
  /** Layout order among flex or grid siblings; lower comes first. */
  order?: number;
  /** Opacity of the element and its subtree, 0..1. */
  opacity?: number;
  /** `hidden` clips the subtree to the border box and its radius. */
  overflow?: "visible" | "hidden";
  /** Fill behind the content. */
  backgroundColor?: Color;
  /** A linear, radial or conic gradient painted behind the content. */
  backgroundImage?: BackgroundGradient | "none";
  /** Corner radius of every corner. */
  borderRadius?: number;
  /** Radius of the top-left corner. */
  borderTopLeftRadius?: number;
  /** Radius of the top-right corner. */
  borderTopRightRadius?: number;
  /** Radius of the bottom-right corner. */
  borderBottomRightRadius?: number;
  /** Radius of the bottom-left corner. */
  borderBottomLeftRadius?: number;
  /** Radius of the top corner on the start side. */
  borderStartStartRadius?: number;
  /** Radius of the top corner on the end side. */
  borderStartEndRadius?: number;
  /** Radius of the bottom corner on the start side. */
  borderEndStartRadius?: number;
  /** Radius of the bottom corner on the end side. */
  borderEndEndRadius?: number;
  /** Border width on every side. */
  borderWidth?: number;
  /** Width of the top border. */
  borderTopWidth?: number;
  /** Width of the right border. */
  borderRightWidth?: number;
  /** Width of the bottom border. */
  borderBottomWidth?: number;
  /** Width of the left border. */
  borderLeftWidth?: number;
  /** Width of the start-side border, following the text direction. */
  borderInlineStartWidth?: number;
  /** Width of the end-side border, following the text direction. */
  borderInlineEndWidth?: number;
  /** Line style of every border. */
  borderStyle?: "solid" | "dashed" | "dotted";
  /** Colour of every border. */
  borderColor?: Color;
  /** Shadows painted outside the border box, up to the first listed on top. */
  boxShadow?: ReadonlyArray<BoxShadow> | "none";
  /** A focus-style outline: an outer ring with an optional gap, and an inner ring. */
  ring?: Ring | "none";
  /** Filter applied to what is behind it, such as `blur(12px)` for frosted glass. */
  backdropFilter?: string;
  /** Moves it without changing layout, in pixels or percents of its own size. */
  translate?: number | `${number}%` | readonly [number | `${number}%`, number | `${number}%`];
  /** Rotation in degrees around `transformOrigin`, without changing layout. */
  rotate?: number;
  /** Scale, uniform or `[x, y]`, around `transformOrigin`, without changing layout. */
  scale?: number | readonly [number, number];
  /** The point `rotate` and `scale` turn around, as fractions `[x, y]` of its box. */
  transformOrigin?: readonly [number, number];
  /** Filter applied to its own pixels, such as `blur(4px)` or `grayscale(1)`. */
  filter?: string;
  /** Space inside the border on every side. */
  padding?: number;
  /** Space inside the top border. */
  paddingTop?: number;
  /** Space inside the right border. */
  paddingRight?: number;
  /** Space inside the bottom border. */
  paddingBottom?: number;
  /** Space inside the left border. */
  paddingLeft?: number;
  /** Space inside the start border, following the text direction. */
  paddingInlineStart?: number;
  /** Space inside the end border, following the text direction. */
  paddingInlineEnd?: number;
  /** `flex` (the default) or `grid` lays out children; `none` removes it from layout. */
  display?: "flex" | "grid" | "none" | "block" | "inline-flex" | "inline-block";
  /** `none` keeps presses to its own box instead of widening it to the platform touch target. */
  touchTarget?: "auto" | "none";
  /** Main axis of a flex container; `<view>` is a column unless set. */
  flexDirection?: "row" | "column" | "row-reverse" | "column-reverse";
  /** Cross-axis alignment of the children. */
  alignItems?: "flex-start" | "start" | "center" | "flex-end" | "end" | "stretch" | "baseline" | "safe center" | "safe flex-end" | "safe end";
  /** Main-axis placement of the children and the space between them. */
  justifyContent?: "flex-start" | "start" | "center" | "flex-end" | "end" | "space-between" | "space-around" | "space-evenly" | "safe center" | "safe flex-end" | "safe end";
  /** Placement of wrapped lines or grid tracks in the cross axis. */
  alignContent?: "flex-start" | "start" | "center" | "flex-end" | "end" | "space-between" | "space-around" | "space-evenly" | "stretch" | "safe center" | "safe flex-end" | "safe end";
  /** Whether children wrap onto more lines when they do not fit. */
  flexWrap?: "nowrap" | "wrap" | "wrap-reverse";
  /** Space between children in both axes. */
  gap?: number;
  /** Space between rows. */
  rowGap?: number;
  /** Space between columns. */
  columnGap?: number;
  /** Column tracks of a grid: a count of equal columns, or a track list. */
  gridTemplateColumns?: number | string;
  /** Row tracks of a grid: a count of equal rows, or a track list. */
  gridTemplateRows?: number | string;
  /** Size of columns the grid creates on its own. */
  gridAutoColumns?: string;
  /** Size of rows the grid creates on its own. */
  gridAutoRows?: string;
  /** Direction items without a place fill the grid in; `dense` fills earlier holes. */
  gridAutoFlow?: "row" | "column" | "row dense" | "column dense";
  /** Inline alignment of every grid item in its cell. */
  justifyItems?: "start" | "center" | "end" | "stretch" | "baseline" | "safe center" | "safe end";
  /** Text and icon colour; inherited. */
  color?: Color;
  /** The CSS `font` shorthand, as in `'600 15px/1.4 Inter, sans-serif'`; it resets the longhands it covers. */
  font?: string;
  /** Font size in logical pixels, `px`, `pt`, `rem`, `em` or `%` of the parent's size, or a keyword such as `large`; scaled by the system text size; inherited. */
  fontSize?: FontSize;
  /** Caps system text scaling (`1` = `text-scale-none`); for text in a graphic or fixed-size control only; inherited. */
  textScaleMax?: number;
  /** Font weight, 1..1000, `normal`, `bold`, or `bolder`/`lighter` than the parent; inherited. */
  fontWeight?: FontWeight;
  /** A CSS family list of up to four faces the app declares and generics; `sans-serif`, `serif` and `monospace` are the theme's faces, `system-ui` and `ui-*` the platform's; inherited. */
  fontFamily?: GenericFamily | (string & {});
  /** Upright, italic, or oblique at an angle; inherited. */
  fontStyle?: "normal" | "italic" | "oblique" | `oblique ${number}deg`;
  /** Width of the face, 50% to 200%, where the font has widths; inherited. */
  fontStretch?: "ultra-condensed" | "extra-condensed" | "condensed" | "semi-condensed" | "normal" | "semi-expanded" | "expanded" | "extra-expanded" | "ultra-expanded" | `${number}%`;
  /** Small capitals from the font's own glyphs; inherited. */
  fontVariantCaps?: "normal" | "small-caps" | "all-small-caps";
  /** Line height as a multiple of the font size, `normal`, or a length (`em` and `%` of its own font size); inherited. */
  lineHeight?: number | "normal" | `${number}${"px" | "em" | "rem" | "%"}`;
  /** Extra space between letters, in pixels or `em`; inherited. */
  letterSpacing?: number | `${number}em`;
  /** Numeric glyph variants such as `tabular-nums`; inherited. */
  fontVariantNumeric?: string;
  /** Whether its text can be selected and copied; inherited. */
  userSelect?: "none" | "text" | "all";
  /** Horizontal alignment of lines; `start` and `end` follow the text direction. */
  textAlign?: "start" | "end" | "left" | "center" | "right" | "justify";
  /** Underline or strike-through. */
  textDecorationLine?: "none" | "line-through" | "underline";
  /** Line style of the decoration. */
  textDecorationStyle?: "solid" | "dashed" | "dotted";
  /** Colour of the decoration. */
  textDecorationColor?: Color;
  /** Case change applied when shown; the text itself is unchanged. */
  textTransform?: "none" | "uppercase" | "lowercase" | "capitalize";
  /** `text` paints the background through the glyphs only. */
  backgroundClip?: "border-box" | "text";
  /** How spaces and newlines collapse and whether lines wrap. */
  whiteSpace?: "normal" | "nowrap" | "pre" | "pre-wrap" | "pre-line";
  /** Where words may break: anywhere (`break-all`), or never inside CJK runs (`keep-all`). */
  wordBreak?: "normal" | "break-all" | "keep-all";
  /** Whether a word longer than the line breaks inside rather than overflowing. */
  overflowWrap?: "normal" | "break-word" | "anywhere";
  /** Lines shown at most; the rest is cut with an ellipsis. */
  lineClamp?: number;
  /** `ellipsis` ends a cut line with an ellipsis. */
  textOverflow?: "clip" | "ellipsis";
  /** `auto` scrolls a `<scroll>` horizontally. */
  overflowX?: "auto";
  /** `auto` scrolls a `<scroll>` vertically. */
  overflowY?: "auto";
  /** `contain` keeps a scroll at its edge from moving an outer one; `none` also drops the bounce. */
  overscrollBehavior?: "auto" | "contain" | "none";
  /** `always` stops a swipe at each snap point instead of skipping past. */
  scrollSnapStop?: "normal" | "always";
  /** Axis a scroll snaps along, to its children's `scrollSnapAlign`. */
  scrollSnapType?: "none" | "x" | "y";
  /** Edge of this child a snapping scroll rests on. */
  scrollSnapAlign?: "none" | "start" | "center" | "end";
  /** Colour of an editor's placeholder. */
  placeholderColor?: Color;
  /** How the picture fills its box: `cover` crops, `contain` letterboxes, `fill` stretches. */
  objectFit?: "cover" | "contain" | "fill";
  /** Where the picture sits in its box when it does not fill it, such as `top` or `25% 75%`. */
  objectPosition?: string;
}

/** Style keys by group; each element's `*Style` joins the groups it accepts. */
export namespace StyleGroup {
  /** Size, margin, position, placement as an item, opacity, background, border, shadow, filters and transforms. */
  export interface Box {
    /** Width in logical pixels, a percent of the parent, a viewport unit, `ch`, or an intrinsic size. */
    width?: number | `${number}%` | `${number}vw` | `${number}vh` | `${number}ch` | "auto" | "fit-content" | "max-content" | "min-content";
    /** Height in logical pixels, a percent of the parent, a viewport unit, or an intrinsic size. */
    height?: number | `${number}%` | `${number}vw` | `${number}vh` | "auto" | "fit-content" | "max-content" | "min-content";
    /** The smallest width layout may give it. */
    minWidth?: number | `${number}%` | `${number}vw` | `${number}vh` | `${number}ch` | "fit-content" | "max-content" | "min-content";
    /** The smallest height layout may give it. */
    minHeight?: number | `${number}%` | `${number}vw` | `${number}vh` | "fit-content" | "max-content" | "min-content";
    /** The largest width layout may give it. */
    maxWidth?: number | `${number}%` | `${number}vw` | `${number}vh` | `${number}ch` | "fit-content" | "max-content" | "min-content";
    /** Width divided by height, kept when only one of them is set. */
    aspectRatio?: number | "auto";
    /** The largest height layout may give it. */
    maxHeight?: number | `${number}%` | `${number}vw` | `${number}vh` | "fit-content" | "max-content" | "min-content";
    /** Space outside the border on every side; `auto` takes the free space. */
    margin?: number | "auto";
    /** Space outside the top border. */
    marginTop?: number | "auto";
    /** Space outside the right border. */
    marginRight?: number | "auto";
    /** Space outside the bottom border. */
    marginBottom?: number | "auto";
    /** Space outside the left border. */
    marginLeft?: number | "auto";
    /** Space outside the start border: left in left-to-right text, right in right-to-left. */
    marginInlineStart?: number | "auto";
    /** Space outside the end border: right in left-to-right text, left in right-to-left. */
    marginInlineEnd?: number | "auto";
    /** `relative` offsets it from its place; `absolute` places it in its parent; `fixed` in the screen; `sticky` sticks inside its scroll. */
    position?: "relative" | "absolute" | "fixed" | "sticky";
    /** Offset of every edge from the containing box, for a positioned element. */
    inset?: number | `${number}%`;
    /** Offset of the top edge; `anchor(center)` centres an anchored popover on its anchor. */
    top?: number | `${number}%` | "anchor(center)";
    /** Offset of the right edge; `anchor(center)` centres an anchored popover on its anchor. */
    right?: number | `${number}%` | "anchor(center)";
    /** Offset of the bottom edge; `anchor(center)` centres an anchored popover on its anchor. */
    bottom?: number | `${number}%` | "anchor(center)";
    /** Offset of the left edge; `anchor(center)` centres an anchored popover on its anchor. */
    left?: number | `${number}%` | "anchor(center)";
    /** Offset of the start edge, following the text direction. */
    insetInlineStart?: number | `${number}%` | "anchor(center)";
    /** Offset of the end edge, following the text direction. */
    insetInlineEnd?: number | `${number}%` | "anchor(center)";
    /** Paint order among siblings; higher paints over lower. */
    zIndex?: number;
    /** Where an anchored popover sits against its anchor; it flips when that side lacks room. */
    positionArea?: "bottom span-inline-end" | "bottom span-inline-start" | "bottom" | "top span-inline-end" | "top span-inline-start" | "top" | "inline-end span-block-end" | "inline-end span-block-start" | "inline-end" | "inline-start span-block-end" | "inline-start span-block-start" | "inline-start";
    /** Comma-separated fallback position-area list tried in order when `positionArea` lacks room. */
    positionTry?: string;
    /** Whether pointer hit-testing reaches this box and its subtree (`none` passes taps through unless a descendant sets `auto`). */
    pointerEvents?: "auto" | "none";
    /** Share of the free space along the main axis it takes. */
    flexGrow?: number;
    /** Share of the overflow along the main axis it gives up; 0 keeps its size. */
    flexShrink?: number;
    /** Main-axis size before free space is shared out. */
    flexBasis?: number | `${number}%` | "auto";
    /** Cross-axis alignment of this item, overriding its parent's `alignItems`. */
    alignSelf?: "flex-start" | "start" | "center" | "flex-end" | "end" | "stretch" | "baseline" | "safe center" | "safe flex-end" | "safe end";
    /** Grid columns it spans, as `start / end` or `span n`. */
    gridColumn?: number | string;
    /** Grid line its column span starts at. */
    gridColumnStart?: number | string;
    /** Grid line its column span ends at, or `span n`. */
    gridColumnEnd?: number | string;
    /** Grid rows it spans, as `start / end` or `span n`. */
    gridRow?: number | string;
    /** Grid line its row span starts at. */
    gridRowStart?: number | string;
    /** Grid line its row span ends at, or `span n`. */
    gridRowEnd?: number | string;
    /** Inline alignment of this grid item in its cell. */
    justifySelf?: "start" | "center" | "end" | "stretch" | "baseline" | "safe center" | "safe end";
    /** Layout order among flex or grid siblings; lower comes first. */
    order?: number;
    /** Opacity of the element and its subtree, 0..1. */
    opacity?: number;
    /** `hidden` clips the subtree to the border box and its radius. */
    overflow?: "visible" | "hidden";
    /** Fill behind the content. */
    backgroundColor?: Color;
    /** A linear, radial or conic gradient painted behind the content. */
    backgroundImage?: BackgroundGradient | "none";
    /** Corner radius of every corner. */
    borderRadius?: number;
    /** Radius of the top-left corner. */
    borderTopLeftRadius?: number;
    /** Radius of the top-right corner. */
    borderTopRightRadius?: number;
    /** Radius of the bottom-right corner. */
    borderBottomRightRadius?: number;
    /** Radius of the bottom-left corner. */
    borderBottomLeftRadius?: number;
    /** Radius of the top corner on the start side. */
    borderStartStartRadius?: number;
    /** Radius of the top corner on the end side. */
    borderStartEndRadius?: number;
    /** Radius of the bottom corner on the start side. */
    borderEndStartRadius?: number;
    /** Radius of the bottom corner on the end side. */
    borderEndEndRadius?: number;
    /** Border width on every side. */
    borderWidth?: number;
    /** Width of the top border. */
    borderTopWidth?: number;
    /** Width of the right border. */
    borderRightWidth?: number;
    /** Width of the bottom border. */
    borderBottomWidth?: number;
    /** Width of the left border. */
    borderLeftWidth?: number;
    /** Width of the start-side border, following the text direction. */
    borderInlineStartWidth?: number;
    /** Width of the end-side border, following the text direction. */
    borderInlineEndWidth?: number;
    /** Line style of every border. */
    borderStyle?: "solid" | "dashed" | "dotted";
    /** Colour of every border. */
    borderColor?: Color;
    /** Shadows painted outside the border box, up to the first listed on top. */
    boxShadow?: ReadonlyArray<BoxShadow> | "none";
    /** A focus-style outline: an outer ring with an optional gap, and an inner ring. */
    ring?: Ring | "none";
    /** Filter applied to what is behind it, such as `blur(12px)` for frosted glass. */
    backdropFilter?: string;
    /** Moves it without changing layout, in pixels or percents of its own size. */
    translate?: number | `${number}%` | readonly [number | `${number}%`, number | `${number}%`];
    /** Rotation in degrees around `transformOrigin`, without changing layout. */
    rotate?: number;
    /** Scale, uniform or `[x, y]`, around `transformOrigin`, without changing layout. */
    scale?: number | readonly [number, number];
    /** The point `rotate` and `scale` turn around, as fractions `[x, y]` of its box. */
    transformOrigin?: readonly [number, number];
    /** Filter applied to its own pixels, such as `blur(4px)` or `grayscale(1)`. */
    filter?: string;
    /** `flex` (the default) or `grid` lays out children; `none` removes it from layout. */
    display?: "flex" | "grid" | "none" | "block" | "inline-flex" | "inline-block";
    /** `none` keeps presses to its own box instead of widening it to the platform touch target. */
    touchTarget?: "auto" | "none";
    /** Edge of this child a snapping scroll rests on. */
    scrollSnapAlign?: "none" | "start" | "center" | "end";
  }
  /** Padding, physical and flow-relative. */
  export interface Padding {
    /** Space inside the border on every side. */
    padding?: number;
    /** Space inside the top border. */
    paddingTop?: number;
    /** Space inside the right border. */
    paddingRight?: number;
    /** Space inside the bottom border. */
    paddingBottom?: number;
    /** Space inside the left border. */
    paddingLeft?: number;
    /** Space inside the start border, following the text direction. */
    paddingInlineStart?: number;
    /** Space inside the end border, following the text direction. */
    paddingInlineEnd?: number;
  }
  /** Whether a flex container wraps. */
  export interface Flex {
    /** Whether children wrap onto more lines when they do not fit. */
    flexWrap?: "nowrap" | "wrap" | "wrap-reverse";
  }
  /** How a container aligns its children. */
  export interface Align {
    /** Cross-axis alignment of the children. */
    alignItems?: "flex-start" | "start" | "center" | "flex-end" | "end" | "stretch" | "baseline" | "safe center" | "safe flex-end" | "safe end";
    /** Main-axis placement of the children and the space between them. */
    justifyContent?: "flex-start" | "start" | "center" | "flex-end" | "end" | "space-between" | "space-around" | "space-evenly" | "safe center" | "safe flex-end" | "safe end";
    /** Placement of wrapped lines or grid tracks in the cross axis. */
    alignContent?: "flex-start" | "start" | "center" | "flex-end" | "end" | "space-between" | "space-around" | "space-evenly" | "stretch" | "safe center" | "safe flex-end" | "safe end";
  }
  /** The main axis of a flex container. */
  export interface Direction {
    /** Main axis of a flex container; `<view>` is a column unless set. */
    flexDirection?: "row" | "column" | "row-reverse" | "column-reverse";
  }
  /** Space between children. */
  export interface Gap {
    /** Space between children in both axes. */
    gap?: number;
    /** Space between rows. */
    rowGap?: number;
    /** Space between columns. */
    columnGap?: number;
  }
  /** Text colour, font, line height, spacing, alignment, decoration, wrapping and selection; inherited. */
  export interface Text {
    /** Text and icon colour; inherited. */
    color?: Color;
    /** The CSS `font` shorthand, as in `'600 15px/1.4 Inter, sans-serif'`; it resets the longhands it covers. */
    font?: string;
    /** Font size in logical pixels, `px`, `pt`, `rem`, `em` or `%` of the parent's size, or a keyword such as `large`; scaled by the system text size; inherited. */
    fontSize?: FontSize;
    /** Caps system text scaling (`1` = `text-scale-none`); for text in a graphic or fixed-size control only; inherited. */
    textScaleMax?: number;
    /** Font weight, 1..1000, `normal`, `bold`, or `bolder`/`lighter` than the parent; inherited. */
    fontWeight?: FontWeight;
    /** A CSS family list of up to four faces the app declares and generics; `sans-serif`, `serif` and `monospace` are the theme's faces, `system-ui` and `ui-*` the platform's; inherited. */
    fontFamily?: GenericFamily | (string & {});
    /** Upright, italic, or oblique at an angle; inherited. */
    fontStyle?: "normal" | "italic" | "oblique" | `oblique ${number}deg`;
    /** Width of the face, 50% to 200%, where the font has widths; inherited. */
    fontStretch?: "ultra-condensed" | "extra-condensed" | "condensed" | "semi-condensed" | "normal" | "semi-expanded" | "expanded" | "extra-expanded" | "ultra-expanded" | `${number}%`;
    /** Small capitals from the font's own glyphs; inherited. */
    fontVariantCaps?: "normal" | "small-caps" | "all-small-caps";
    /** Line height as a multiple of the font size, `normal`, or a length (`em` and `%` of its own font size); inherited. */
    lineHeight?: number | "normal" | `${number}${"px" | "em" | "rem" | "%"}`;
    /** Extra space between letters, in pixels or `em`; inherited. */
    letterSpacing?: number | `${number}em`;
    /** Numeric glyph variants such as `tabular-nums`; inherited. */
    fontVariantNumeric?: string;
    /** Whether its text can be selected and copied; inherited. */
    userSelect?: "none" | "text" | "all";
    /** Horizontal alignment of lines; `start` and `end` follow the text direction. */
    textAlign?: "start" | "end" | "left" | "center" | "right" | "justify";
    /** Underline or strike-through. */
    textDecorationLine?: "none" | "line-through" | "underline";
    /** Line style of the decoration. */
    textDecorationStyle?: "solid" | "dashed" | "dotted";
    /** Colour of the decoration. */
    textDecorationColor?: Color;
    /** Case change applied when shown; the text itself is unchanged. */
    textTransform?: "none" | "uppercase" | "lowercase" | "capitalize";
    /** How spaces and newlines collapse and whether lines wrap. */
    whiteSpace?: "normal" | "nowrap" | "pre" | "pre-wrap" | "pre-line";
    /** Where words may break: anywhere (`break-all`), or never inside CJK runs (`keep-all`). */
    wordBreak?: "normal" | "break-all" | "keep-all";
    /** Whether a word longer than the line breaks inside rather than overflowing. */
    overflowWrap?: "normal" | "break-word" | "anywhere";
  }
  /** Grid tracks and auto placement. */
  export interface Grid {
    /** Column tracks of a grid: a count of equal columns, or a track list. */
    gridTemplateColumns?: number | string;
    /** Row tracks of a grid: a count of equal rows, or a track list. */
    gridTemplateRows?: number | string;
    /** Size of columns the grid creates on its own. */
    gridAutoColumns?: string;
    /** Size of rows the grid creates on its own. */
    gridAutoRows?: string;
    /** Direction items without a place fill the grid in; `dense` fills earlier holes. */
    gridAutoFlow?: "row" | "column" | "row dense" | "column dense";
    /** Inline alignment of every grid item in its cell. */
    justifyItems?: "start" | "center" | "end" | "stretch" | "baseline" | "safe center" | "safe end";
  }
  /** Line clamping, overflow and clipping a background to the text. */
  export interface TextBlock {
    /** `text` paints the background through the glyphs only. */
    backgroundClip?: "border-box" | "text";
    /** Lines shown at most; the rest is cut with an ellipsis. */
    lineClamp?: number;
    /** `ellipsis` ends a cut line with an ellipsis. */
    textOverflow?: "clip" | "ellipsis";
  }
  /** Which axes scroll. */
  export interface Scroll {
    /** `auto` scrolls a `<scroll>` horizontally. */
    overflowX?: "auto";
    /** `auto` scrolls a `<scroll>` vertically. */
    overflowY?: "auto";
  }
  /** Overscroll hand-off and snapping. */
  export interface Overscroll {
    /** `contain` keeps a scroll at its edge from moving an outer one; `none` also drops the bounce. */
    overscrollBehavior?: "auto" | "contain" | "none";
    /** `always` stops a swipe at each snap point instead of skipping past. */
    scrollSnapStop?: "normal" | "always";
    /** Axis a scroll snaps along, to its children's `scrollSnapAlign`. */
    scrollSnapType?: "none" | "x" | "y";
  }
  /** How an image or video fits its box. */
  export interface Media {
    /** How the picture fills its box: `cover` crops, `contain` letterboxes, `fill` stretches. */
    objectFit?: "cover" | "contain" | "fill";
  }
  /** Where a fitted image or video sits in its box. */
  export interface ImagePlacement {
    /** Where the picture sits in its box when it does not fill it, such as `top` or `25% 75%`. */
    objectPosition?: string;
  }
  /** The placeholder colour of an editor. */
  export interface Editor {
    /** Colour of an editor's placeholder. */
    placeholderColor?: Color;
  }
  /** How cut text ends. */
  export interface Ellipsis {
    /** `ellipsis` ends a cut line with an ellipsis. */
    textOverflow?: "clip" | "ellipsis";
  }
  /** The accent colour of a control. */
  export interface Accent {
    /** Text and icon colour; inherited. */
    color?: Color;
  }
  /** Colour, font and decoration of a run inside text. */
  export interface Run {
    /** Text and icon colour; inherited. */
    color?: Color;
    /** The CSS `font` shorthand, as in `'600 15px/1.4 Inter, sans-serif'`; it resets the longhands it covers. */
    font?: string;
    /** Font size in logical pixels, `px`, `pt`, `rem`, `em` or `%` of the parent's size, or a keyword such as `large`; scaled by the system text size; inherited. */
    fontSize?: FontSize;
    /** Caps system text scaling (`1` = `text-scale-none`); for text in a graphic or fixed-size control only; inherited. */
    textScaleMax?: number;
    /** Font weight, 1..1000, `normal`, `bold`, or `bolder`/`lighter` than the parent; inherited. */
    fontWeight?: FontWeight;
    /** A CSS family list of up to four faces the app declares and generics; `sans-serif`, `serif` and `monospace` are the theme's faces, `system-ui` and `ui-*` the platform's; inherited. */
    fontFamily?: GenericFamily | (string & {});
    /** Upright, italic, or oblique at an angle; inherited. */
    fontStyle?: "normal" | "italic" | "oblique" | `oblique ${number}deg`;
    /** Width of the face, 50% to 200%, where the font has widths; inherited. */
    fontStretch?: "ultra-condensed" | "extra-condensed" | "condensed" | "semi-condensed" | "normal" | "semi-expanded" | "expanded" | "extra-expanded" | "ultra-expanded" | `${number}%`;
    /** Small capitals from the font's own glyphs; inherited. */
    fontVariantCaps?: "normal" | "small-caps" | "all-small-caps";
    /** Extra space between letters, in pixels or `em`; inherited. */
    letterSpacing?: number | `${number}em`;
    /** Underline or strike-through. */
    textDecorationLine?: "none" | "line-through" | "underline";
    /** Line style of the decoration. */
    textDecorationStyle?: "solid" | "dashed" | "dotted";
    /** Colour of the decoration. */
    textDecorationColor?: Color;
    /** Numeric glyph variants such as `tabular-nums`; inherited. */
    fontVariantNumeric?: string;
    /** Fill behind the content. */
    backgroundColor?: Color;
  }
}

export type ViewStyle = StyleGroup.Box & StyleGroup.Padding & StyleGroup.Flex & StyleGroup.Align & StyleGroup.Direction & StyleGroup.Gap & StyleGroup.Text & StyleGroup.Grid;
/** The roles a `<view>` takes; reference/elements.md says where the others go. */
export type ViewRole = "heading" | "list" | "listitem" | "alert" | "status" | "grid" | "gridcell" | "columnheader" | "rowheader" | "listbox" | "option" | "menu" | "progressbar" | "group" | "tooltip" | "tablist" | "tabpanel" | "radiogroup" | "toolbar" | "tree" | "row" | "img";
export type ViewProps = Omit<Props, "style" | "children" | "role"> & { role?: ViewRole; style?: ViewStyle; children?: Child;
  /** The box and everything inside it take no taps, focus or keys and are hidden from assistive tech, as a dimmed panel behind a sheet. */ inert?: boolean;
  /** A heading's level, 1..6, with `role="heading"`. */ headingLevel?: 1 | 2 | 3 | 4 | 5 | 6;
  /** The value of a `progressbar`, a `spinbutton` or an `onPointer` element, between `aria-valuemin` and `aria-valuemax`; leave it out while a progressbar's amount is unknown. On an `onPointer` element it is the value arrows and a screen reader step. */ "aria-valuenow"?: number;
  /** The lowest value; 0 unless set. */ "aria-valuemin"?: number;
  /** The highest value; 100 unless set. */ "aria-valuemax"?: number;
  /** Spoken in place of the number, such as "1:20 of 3:05". */ "aria-valuetext"?: string;
  /** On a direct child of `<page>`: extend under the safe-area insets to the screen edge, on every side or the named ones. */ bleed?: BleedEdge;
  /** Called for PageUp and PageDown on a `role="grid"`. */ onPage?: (direction: "previous" | "next") => void;
  /** Called for a long press or a secondary click, with where it happened. */ onContextMenu?: (event: ContextMenuEvent) => void;
  /** Reports a pointer over the element: down, move, up, hold, hover, leave and cancel, with the pointer's `id`. One pointer at a time unless `multiPointer` is set. */ onPointer?: (event: PointerEvent) => void;
  /** The axis the element keeps, for `onPointer` drags and for `onWheel` alike; the other is left to the page's scroll. `none` keeps neither: the element hears down, hold and up. */ pointerAxis?: "x" | "y" | "both" | "none";
  /** With `onPointer`: every finger on the element is reported, told apart by `id`. Cannot be combined with `onPinch`. */ multiPointer?: boolean;
  /** With `onPointer`: a pointer resting on the element for the system's long-press time sends `hold`; the press under it does not click, and the gesture is the element's on both axes. Cannot be combined with `onContextMenu`. */ pointerHold?: boolean;
  /** Takes zoom gestures: two or more fingers, a trackpad pinch, Ctrl + wheel, the `+` and `-` keys and a screen reader's zoom actions, all as one `PinchEvent`. `scale` is the factor since the previous event. Needs `aria-label`. */ onPinch?: (event: PinchEvent) => void;
  /** Takes a mouse wheel and a trackpad's two-finger scroll over the element instead of the scroll around it, in points. `undefined` gives the wheel back to the page. */ onWheel?: (event: WheelEvent) => void;
  /** Called with its laid-out size after each change, one render behind. */ onLayout?: (box: BoxSize) => void;
  /** A `useBox` handle this element fills with its laid-out size. */ box?: Box;
  /** The accessible name, spoken in place of its text. */ "aria-label"?: string;
  /** Ids of buttons (space-separated) a screen reader offers as this element's actions: a swipe row's, or an onPointer surface's. */ "aria-actions"?: string;
  /** Called when a mouse, stylus or trackpad pointer enters it. */ onPointerEnter?: () => void;
  /** Called when that pointer leaves it. */ onPointerLeave?: () => void;
} & ({ 
  /** Lets the finger move it and its subtree along one axis, between its `dragSnapPoints`. */ drag: "x" | "y"; 
  /** Up to 8 offsets, in pixels or percents of its size, a drag comes to rest at. */ dragSnapPoints?: readonly (number | `${number}%`)[]; 
  /** A number `useLocal` cell holding the index of the snap point it rests on. */ snapBind?: Local<number>; 
  /** The index of the snap point it rests on, with `onSnapChange`; not with `snapBind`. */ snapIndex?: number; 
  /** Called with the snap point index it came to rest at after a drag or swipe. */ onSnapChange?: (index: number) => void; 
  /** Called when a drag starts. */ onDragStart?: () => void; 
  /** Called when a drag is released, with the snap index it heads for and its velocity. */ onDragEnd?: (info: { index: number; velocity: number }) => void; } | { 
  /** Lets the finger move it and its subtree along one axis, between its `dragSnapPoints`. */ drag?: undefined; 
  /** Up to 8 offsets, in pixels or percents of its size, a drag comes to rest at. */ dragSnapPoints?: never; 
  /** A number `useLocal` cell holding the index of the snap point it rests on. */ snapBind?: never; 
  /** The index of the snap point it rests on, with `onSnapChange`; not with `snapBind`. */ snapIndex?: never; 
  /** Called with the snap point index it came to rest at after a drag or swipe. */ onSnapChange?: never; 
  /** Called when a drag starts. */ onDragStart?: never; 
  /** Called when a drag is released, with the snap index it heads for and its velocity. */ onDragEnd?: never; }) & ({ 
  /** The index of the snap point it rests on, with `onSnapChange`; not with `snapBind`. */ snapIndex: number; 
  /** Called with the snap point index it came to rest at after a drag or swipe. */ onSnapChange: (index: number) => void; 
  /** A number `useLocal` cell holding the index of the snap point it rests on. */ snapBind?: never; } | { 
  /** A number `useLocal` cell holding the index of the snap point it rests on. */ snapBind: Local<number>;  
  /** The index of the snap point it rests on, with `onSnapChange`; not with `snapBind`. */ snapIndex?: never; 
  /** Called with the snap point index it came to rest at after a drag or swipe. */ onSnapChange?: never; } | { 
  /** A number `useLocal` cell holding the index of the snap point it rests on. */ snapBind?: never; 
  /** The index of the snap point it rests on, with `onSnapChange`; not with `snapBind`. */ snapIndex?: never; 
  /** Called with the snap point index it came to rest at after a drag or swipe. */ onSnapChange?: never; });
export type PopoverStyle = StyleGroup.Box & StyleGroup.Padding & StyleGroup.Flex & StyleGroup.Align & StyleGroup.Direction & StyleGroup.Gap & StyleGroup.Text & StyleGroup.Grid;
/** The roles a `<popover>` takes; reference/elements.md says where the others go. */
export type PopoverRole = "dialog" | "alert" | "status" | "grid" | "listbox" | "menu" | "group" | "tooltip";
export type PopoverProps = Omit<Props, "style" | "children" | "role"> & { role?: PopoverRole; style?: PopoverStyle; children?: Child;
  /** Popover dismissal mode: `auto` (default) light-dismisses, `manual` closes only when told, `hint` for a hover hint. */ mode?: "auto" | "manual" | "hint";
  /** Whether the popover is shown; with `onToggle` to follow its own closing. */ open?: boolean;
  /** Called with the new state when the popover opens or closes. */ onToggle?: (open: boolean) => void;
  /** On a `<popover mode="manual">`: close it this many milliseconds (1..60000) after it opens, as a toast. It counts only while the page shows and is not `still`, and stops while a press, a resting pointer, or keyboard or screen-reader focus is on or inside it; it is never shorter than the system's reading-time setting where the platform has one (Android, Windows). */ closeAfter?: number;
  /** The id of the element a popover is placed against; `<id>:caret` or `<id>:selection` follows an editor's caret or selection each frame. */ anchor?: string;
  /** Called when Escape, back or a screen reader asks the popover to close; return `false` to keep it open. */ onCloseRequest?: () => boolean | void;
  /** On a popover with `role="dialog"`: modal like a `<dialog>`. Tab stays inside, the rest of the page leaves accessibility, and the page shows over the host's bars; without it the popover dialog is non-modal. */ "aria-modal"?: boolean;
  /** The accessible name, spoken in place of its text. */ "aria-label"?: string;
  /** Called with its laid-out size after each change, one render behind. */ onLayout?: (box: BoxSize) => void;
  /** A `useBox` handle this element fills with its laid-out size. */ box?: Box;
  /** Called for a long press or a secondary click, with where it happened. */ onContextMenu?: (event: ContextMenuEvent) => void;
  /** Reports a pointer over the element: down, move, up, hold, hover, leave and cancel, with the pointer's `id`. One pointer at a time unless `multiPointer` is set. */ onPointer?: (event: PointerEvent) => void;
  /** The axis the element keeps, for `onPointer` drags and for `onWheel` alike; the other is left to the page's scroll. `none` keeps neither: the element hears down, hold and up. */ pointerAxis?: "x" | "y" | "both" | "none";
  /** With `onPointer`: every finger on the element is reported, told apart by `id`. Cannot be combined with `onPinch`. */ multiPointer?: boolean;
  /** With `onPointer`: a pointer resting on the element for the system's long-press time sends `hold`; the press under it does not click, and the gesture is the element's on both axes. Cannot be combined with `onContextMenu`. */ pointerHold?: boolean;
  /** Called when a mouse, stylus or trackpad pointer enters it. */ onPointerEnter?: () => void;
  /** Called when that pointer leaves it. */ onPointerLeave?: () => void;
};
export type PageStyle = StyleGroup.Box & StyleGroup.Padding & StyleGroup.Flex & StyleGroup.Align & StyleGroup.Direction & StyleGroup.Gap & StyleGroup.Text & StyleGroup.Grid;
/** The roles a `<page>` takes; reference/elements.md says where the others go. */
export type PageRole = never;
export type PageProps = Omit<Props, "style" | "children" | "role"> & { role?: PageRole; style?: PageStyle; children?: Child;
  /** The title the host navigation bar shows for the page; the page's only title writer, so Logic changes it through page data, not `navigationBar.update`. */ title?: string;
  /** The accessible name, spoken in place of its text. */ "aria-label"?: string;
};
export type TextStyle = StyleGroup.Box & StyleGroup.Padding & StyleGroup.Text & StyleGroup.TextBlock;
/** The roles a `<text>` takes; reference/elements.md says where the others go. */
export type TextRole = "heading" | "listitem" | "alert" | "status" | "gridcell" | "columnheader" | "rowheader" | "option" | "tooltip" | "img";
export type TextProps = Omit<Props, "style" | "children" | "role"> & { role?: TextRole; style?: TextStyle; children?: RunChild;
  /** A heading's level, 1..6, with `role="heading"`. */ headingLevel?: 1 | 2 | 3 | 4 | 5 | 6;
  /** Called for a long press or a secondary click, with where it happened. */ onContextMenu?: (event: ContextMenuEvent) => void;
  /** Called with its laid-out size after each change, one render behind. */ onLayout?: (box: BoxSize) => void;
  /** A `useBox` handle this element fills with its laid-out size. */ box?: Box;
  /** The accessible name, spoken in place of its text. */ "aria-label"?: string;
};
export type ButtonStyle = StyleGroup.Box & StyleGroup.Padding & StyleGroup.Flex & StyleGroup.Align & StyleGroup.Direction & StyleGroup.Gap & StyleGroup.Text & StyleGroup.Grid;
/** The roles a `<button>` takes; reference/elements.md says where the others go. */
export type ButtonRole = "gridcell" | "columnheader" | "rowheader" | "option" | "menuitem" | "tab" | "radio" | "treeitem" | "menuitemcheckbox" | "menuitemradio" | "combobox";
export type ButtonProps = Omit<Props, "style" | "children" | "role"> & { role?: ButtonRole; style?: ButtonStyle; children?: Child;
  /** A `treeitem`'s depth, 1..32; Left and Right walk between levels. */ "aria-level"?: number;
  /** On a `role="combobox"` or an editor whose keys move through a list: the ids (1..8, space-separated) of the list it opens. Assistive tech and automation read them; an id that names no element is left out. */ "aria-controls"?: string;
  /** With `role="combobox"`: what is chosen, spoken after the name. */ "aria-valuetext"?: string;
  /** Checked state of a `radio`, `menuitemcheckbox` or `menuitemradio` item; `"mixed"` on a `menuitemcheckbox` that is partly checked. */ "aria-checked"?: boolean | "mixed";
  /** Called for a long press or a secondary click, with where it happened. */ onContextMenu?: (event: ContextMenuEvent) => void;
  /** Called with its laid-out size after each change, one render behind. */ onLayout?: (box: BoxSize) => void;
  /** A `useBox` handle this element fills with its laid-out size. */ box?: Box;
  /** Reports a pointer over the element: down, move, up, hold, hover, leave and cancel, with the pointer's `id`. One pointer at a time unless `multiPointer` is set. */ onPointer?: (event: PointerEvent) => void;
  /** The axis the element keeps, for `onPointer` drags and for `onWheel` alike; the other is left to the page's scroll. `none` keeps neither: the element hears down, hold and up. */ pointerAxis?: "x" | "y" | "both" | "none";
  /** With `onPointer`: every finger on the element is reported, told apart by `id`. Cannot be combined with `onPinch`. */ multiPointer?: boolean;
  /** With `onPointer`: a pointer resting on the element for the system's long-press time sends `hold`; the press under it does not click, and the gesture is the element's on both axes. Cannot be combined with `onContextMenu`. */ pointerHold?: boolean;
  /** Called when it is pressed: a tap, a click, Enter or Space, or a screen reader's activation. `event.timeStamp` is when the press arrived, in epoch ms. */ onClick?: (event: PressEvent) => void;
  /** Called when it takes focus, from a key, a press or code. `focusVisible` says whether focus shows, as the `focus-visible:` variant: always for an editor, for a control only when a key, switch or assistive tool moved it. */ onFocus?: (event: FocusEvent) => void;
  /** Called when focus leaves it; `focusVisible` is how it showed while it was there. */ onBlur?: (event: FocusEvent) => void;
  /** Refuses input and shows the disabled style; it stays in accessibility, marked unavailable. */ disabled?: boolean;
  /** The accessible name, spoken in place of its text. */ "aria-label"?: string;
  /** The id of a popover a press opens or closes. */ popoverTarget?: string;
  /** The id of a `<popover mode="hint">` shown while the pointer rests on it or it has focus. */ interestFor?: string;
  /** The current item of a set: `"page"` in navigation, `"step"` in a progress of steps, `true` otherwise; `false` or absent for the rest. */ "aria-current"?: "page" | "step" | boolean;
  /** On a menu item: run `onClick` and leave the menu open. */ keepOpen?: boolean;
  /** A press leaves the focused editor editing: its caret, selection and keyboard stay, as a format bar above the keyboard needs. */ keepsFocus?: boolean;
  /** Ids of buttons (space-separated) a screen reader offers as this element's actions: a swipe row's, or an onPointer surface's. */ "aria-actions"?: string;
  /** Called when a mouse, stylus or trackpad pointer enters it. */ onPointerEnter?: () => void;
  /** Called when that pointer leaves it. */ onPointerLeave?: () => void;
} & ({ 
  /** Lets the finger move it and its subtree along one axis, between its `dragSnapPoints`. */ drag: "x" | "y"; 
  /** Up to 8 offsets, in pixels or percents of its size, a drag comes to rest at. */ dragSnapPoints?: readonly (number | `${number}%`)[]; 
  /** A number `useLocal` cell holding the index of the snap point it rests on. */ snapBind?: Local<number>; 
  /** The index of the snap point it rests on, with `onSnapChange`; not with `snapBind`. */ snapIndex?: number; 
  /** Called with the snap point index it came to rest at after a drag or swipe. */ onSnapChange?: (index: number) => void; 
  /** Called when a drag starts. */ onDragStart?: () => void; 
  /** Called when a drag is released, with the snap index it heads for and its velocity. */ onDragEnd?: (info: { index: number; velocity: number }) => void; } | { 
  /** Lets the finger move it and its subtree along one axis, between its `dragSnapPoints`. */ drag?: undefined; 
  /** Up to 8 offsets, in pixels or percents of its size, a drag comes to rest at. */ dragSnapPoints?: never; 
  /** A number `useLocal` cell holding the index of the snap point it rests on. */ snapBind?: never; 
  /** The index of the snap point it rests on, with `onSnapChange`; not with `snapBind`. */ snapIndex?: never; 
  /** Called with the snap point index it came to rest at after a drag or swipe. */ onSnapChange?: never; 
  /** Called when a drag starts. */ onDragStart?: never; 
  /** Called when a drag is released, with the snap index it heads for and its velocity. */ onDragEnd?: never; }) & ({ 
  /** The index of the snap point it rests on, with `onSnapChange`; not with `snapBind`. */ snapIndex: number; 
  /** Called with the snap point index it came to rest at after a drag or swipe. */ onSnapChange: (index: number) => void; 
  /** A number `useLocal` cell holding the index of the snap point it rests on. */ snapBind?: never; } | { 
  /** A number `useLocal` cell holding the index of the snap point it rests on. */ snapBind: Local<number>;  
  /** The index of the snap point it rests on, with `onSnapChange`; not with `snapBind`. */ snapIndex?: never; 
  /** Called with the snap point index it came to rest at after a drag or swipe. */ onSnapChange?: never; } | { 
  /** A number `useLocal` cell holding the index of the snap point it rests on. */ snapBind?: never; 
  /** The index of the snap point it rests on, with `onSnapChange`; not with `snapBind`. */ snapIndex?: never; 
  /** Called with the snap point index it came to rest at after a drag or swipe. */ onSnapChange?: never; });
export type ScrollStyle = StyleGroup.Box & StyleGroup.Padding & StyleGroup.Flex & StyleGroup.Align & StyleGroup.Gap & StyleGroup.Text & StyleGroup.Scroll & StyleGroup.Overscroll;
/** The roles a `<scroll>` takes; reference/elements.md says where the others go. */
export type ScrollRole = "list" | "grid" | "listbox" | "menu" | "group" | "tree";
export type ScrollProps = Omit<Props, "style" | "children" | "role"> & { role?: ScrollRole; style?: ScrollStyle; children?: Child;
  /** On a direct child of `<page>`: extend under the safe-area insets to the screen edge, on every side or the named ones. */ bleed?: BleedEdge;
  /** Called with its laid-out size after each change, one render behind. */ onLayout?: (box: BoxSize) => void;
  /** A `useBox` handle this element fills with its laid-out size. */ box?: Box;
  /** Edges as state: called once on mount with both edges, then when the scroll reaches or leaves either. */ onScrollEdge?: (event: ScrollEdgeEvent) => void;
  /** Called with the children on screen (an element with an `id`, or a `List` row by its key) when that set, a child's ratio by a quarter step, or the current child changes, and once with exact values when the scroll comes to rest. */ onVisibleChange?: (event: VisibleChangeEvent) => void;
} & ({ 
  /** The index of the snap point a `scrollSnapType` scroll rests on, with `onSnapChange`; not with `snapBind`. */ snapIndex: number; 
  /** Called with the snap point index it came to rest at after a drag or swipe. */ onSnapChange: (index: number) => void; 
  /** A number `useLocal` cell holding the index of the snap point a `scrollSnapType` scroll rests on. */ snapBind?: never; } | { 
  /** A number `useLocal` cell holding the index of the snap point a `scrollSnapType` scroll rests on. */ snapBind: Local<number>;  
  /** The index of the snap point a `scrollSnapType` scroll rests on, with `onSnapChange`; not with `snapBind`. */ snapIndex?: never; 
  /** Called with the snap point index it came to rest at after a drag or swipe. */ onSnapChange?: never; } | { 
  /** A number `useLocal` cell holding the index of the snap point a `scrollSnapType` scroll rests on. */ snapBind?: never; 
  /** The index of the snap point a `scrollSnapType` scroll rests on, with `onSnapChange`; not with `snapBind`. */ snapIndex?: never; 
  /** Called with the snap point index it came to rest at after a drag or swipe. */ onSnapChange?: never; });
export type ListStyle = StyleGroup.Box & StyleGroup.Padding & StyleGroup.Gap & StyleGroup.Text & StyleGroup.Overscroll;
/** The roles a `<list>` takes; reference/elements.md says where the others go. */
export type ListRole = "list" | "grid" | "listbox" | "menu" | "group" | "tree";
export type ListProps = Omit<Props, "style" | "children" | "role"> & { role?: ListRole; style?: ListStyle; children?: never;
  /** On a direct child of `<page>`: extend under the safe-area insets to the screen edge, on every side or the named ones. */ bleed?: BleedEdge;
  /** How many rows the list has. */ count: number;
  /** Renders the row at an index; only rows near the screen are rendered. */ row: (index: number) => JSX.Element;
  /** The height of the row at an index, when rows differ; rows are measured otherwise. */ height?: (index: number) => number;
  /** `"end"` starts at the last row; `{ index, align, seq }` scrolls there, again whenever `seq` changes. */ anchor?: "end" | { index: number; align: "start" | "end"; seq?: number; duration?: number };
  /** A stable key per row, so state and position follow an item when rows move. */ itemKeys?: readonly string[];
  /** Edges as state: called once on mount with both edges, then when the scroll reaches or leaves either. */ onScrollEdge?: (event: ScrollEdgeEvent) => void;
  /** Called with the children on screen (an element with an `id`, or a `List` row by its key) when that set, a child's ratio by a quarter step, or the current child changes, and once with exact values when the scroll comes to rest. */ onVisibleChange?: (event: VisibleChangeEvent) => void;
  /** The accessible name, spoken in place of its text. */ "aria-label"?: string;
};
export interface DataListProps<T> extends Omit<ListProps, "count" | "row" | "height" | "itemKeys"> {
  /** The items, one row each; only rows near the screen are rendered. */ items: readonly T[];
  /** A stable, short key for an item, so state and position follow it when items move. */ getKey: (item: T, index: number) => string;
  /** Renders the row for an item. */ renderItem: (item: T, index: number) => JSX.Element;
  /** The height of an item's row, when rows differ; rows are measured otherwise. */ getItemHeight?: (item: T, index: number) => number;
}
export type ImageStyle = StyleGroup.Box & StyleGroup.Media & StyleGroup.ImagePlacement;
/** The roles a `<image>` takes; reference/elements.md says where the others go. */
export type ImageRole = never;
export type ImageProps = Omit<Props, "style" | "children" | "role"> & { role?: ImageRole; style?: ImageStyle; children?: never;
  /** On a direct child of `<page>`: extend under the safe-area insets to the screen edge, on every side or the named ones. */ bleed?: BleedEdge;
  /** The picture: a package path, an `lx://` file, or a URL on an allowed host; PNG or JPEG. */ src: string;
  /** A picture shown until `src` has loaded, and if it fails. */ placeholder?: string;
  /** What the image shows, spoken by a screen reader; empty for a decorative image. */ alt?: string;
  /** Change it to load the same `src` again after an error. */ retryKey?: string;
  /** Called once per `src` and `retryKey`, when the picture has loaded. */ onLoad?: () => void;
  /** Called once per `src` and `retryKey`, when the picture fails to load, with why. */ onError?: (error: ImageError) => void;
};
export type InputStyle = StyleGroup.Box & StyleGroup.Padding & StyleGroup.Text & StyleGroup.Editor & StyleGroup.Ellipsis;
/** The roles a `<input>` takes; reference/elements.md says where the others go. */
export type InputRole = "combobox" | "spinbutton";
export type InputProps = Omit<Props, "style" | "children" | "role"> & { role?: InputRole; style?: InputStyle; children?: never;
  /** The value of a `progressbar`, a `spinbutton` or an `onPointer` element, between `aria-valuemin` and `aria-valuemax`; leave it out while a progressbar's amount is unknown. On an `onPointer` element it is the value arrows and a screen reader step. */ "aria-valuenow"?: number;
  /** The lowest value; 0 unless set. */ "aria-valuemin"?: number;
  /** The highest value; 100 unless set. */ "aria-valuemax"?: number;
  /** Spoken in place of the number, such as "1:20 of 3:05". */ "aria-valuetext"?: string;
  /** The id of the option the editor's keys point at while focus stays in the text; a screen reader hears that option as it changes. */ "aria-activedescendant"?: string;
  /** On a `role="combobox"` or an editor whose keys move through a list: the ids (1..8, space-separated) of the list it opens. Assistive tech and automation read them; an id that names no element is left out. */ "aria-controls"?: string;
  /** With `role="combobox"`: `"list"` when typing filters the list it opens. */ "aria-autocomplete"?: "list" | "none";
  /** Keys the editor handles before typing: a map from key name to a handler returning `true` when it took the key. */ onKeyDown?: EditorKeys;
  /** The text can be selected and copied but not changed. */ readOnly?: boolean;
  /** Called when it takes focus, from a key, a press or code. `focusVisible` says whether focus shows, as the `focus-visible:` variant: always for an editor, for a control only when a key, switch or assistive tool moved it. */ onFocus?: (event: FocusEvent) => void;
  /** Called when focus leaves it; `focusVisible` is how it showed while it was there. */ onBlur?: (event: FocusEvent) => void;
  /** Called at most once a frame when the caret moves, the selection changes or where it shows changes: `start` and `end` are UTF-16 offsets, as `value.slice(start, end)` reads them; `caret` and `rects` are in page points. To place a menu at the caret, anchor a popover to `<id>:caret` instead. Needs `bind` for `setSelection` and `replaceRange` on the cell. */ onSelectionChange?: (selection: EditorSelection) => void;
  /** Called when the user pastes, before anything is inserted: `text` raw, `html` as the source app wrote it (unsanitised; absent for a plain paste or a secure editor). Call `event.preventDefault()` synchronously to insert your own result, usually with `replaceRange(selection.start, selection.end, …)`; otherwise the plain text is inserted, a single-line editor taking newlines as spaces. */ onPaste?: (event: PasteEvent) => void;
  /** The accessible name, spoken in place of its text. */ "aria-label"?: string;
  /** Shown while the value is empty. */ placeholder?: string;
  /** The kind of value: picks the keyboard, masking, and the date or time picker. */ type?: "text" | "password" | "email" | "number" | "tel" | "search" | "date" | "time";
  /** The on-screen keyboard to show, without changing what is accepted. */ inputMode?: "text" | "numeric" | "decimal" | "tel" | "email";
  /** Focus the editor when it first appears. */ autoFocus?: boolean;
  /** Refuses input and shows the disabled style; it stays in accessibility, marked unavailable. */ disabled?: boolean;
  /** Called with the text for the keyboard's action key, or Enter on a single-line editor. */ onSubmit?: (value: string) => void;
  /** The most characters it holds; typing stops there. */ maxLength?: number;
  /** What the value is, so the system can offer saved or received values, such as a one-time code. */ autoComplete?: AutoComplete;
  /** The label of the keyboard's action key. */ enterKeyHint?: "enter" | "done" | "go" | "next" | "previous" | "search" | "send";
  /** Which letters the keyboard capitalises on its own. */ autoCapitalize?: "none" | "sentences" | "words" | "characters" | "off" | "on";
  /** Whether misspellings are marked and corrected. */ spellCheck?: boolean;
  /** The lowest value: a number for `type="number"`, a date or time string for a picker. */ min?: number | string;
  /** The highest value: a number for `type="number"`, a date or time string for a picker. */ max?: number | string;
  /** The interval a number snaps to. */ step?: number;
} & ({ bind: Local<string>; value?: never; defaultValue?: never; onInput?: (value: string) => void } | { bind?: never; value?: string; defaultValue?: never; onInput?: (value: string) => void } | { bind?: never; value?: never; defaultValue: string; onInput?: (value: string) => void });
export type TextareaStyle = StyleGroup.Box & StyleGroup.Padding & StyleGroup.Text & StyleGroup.Editor;
/** The roles a `<textarea>` takes; reference/elements.md says where the others go. */
export type TextareaRole = never;
export type TextareaProps = Omit<Props, "style" | "children" | "role"> & { role?: TextareaRole; style?: TextareaStyle; children?: never;
  /** The id of the option the editor's keys point at while focus stays in the text; a screen reader hears that option as it changes. */ "aria-activedescendant"?: string;
  /** On a `role="combobox"` or an editor whose keys move through a list: the ids (1..8, space-separated) of the list it opens. Assistive tech and automation read them; an id that names no element is left out. */ "aria-controls"?: string;
  /** Keys the editor handles before typing: a map from key name to a handler returning `true` when it took the key. */ onKeyDown?: EditorKeys;
  /** The text can be selected and copied but not changed. */ readOnly?: boolean;
  /** Called when it takes focus, from a key, a press or code. `focusVisible` says whether focus shows, as the `focus-visible:` variant: always for an editor, for a control only when a key, switch or assistive tool moved it. */ onFocus?: (event: FocusEvent) => void;
  /** Called when focus leaves it; `focusVisible` is how it showed while it was there. */ onBlur?: (event: FocusEvent) => void;
  /** Called at most once a frame when the caret moves, the selection changes or where it shows changes: `start` and `end` are UTF-16 offsets, as `value.slice(start, end)` reads them; `caret` and `rects` are in page points. To place a menu at the caret, anchor a popover to `<id>:caret` instead. Needs `bind` for `setSelection` and `replaceRange` on the cell. */ onSelectionChange?: (selection: EditorSelection) => void;
  /** Called when the user pastes, before anything is inserted: `text` raw, `html` as the source app wrote it (unsanitised; absent for a plain paste or a secure editor). Call `event.preventDefault()` synchronously to insert your own result, usually with `replaceRange(selection.start, selection.end, …)`; otherwise the plain text is inserted, a single-line editor taking newlines as spaces. */ onPaste?: (event: PasteEvent) => void;
  /** Lines it shows when empty; it grows with its text up to `maxRows`. */ rows?: number;
  /** Lines it grows to before it scrolls. */ maxRows?: number;
  /** The accessible name, spoken in place of its text. */ "aria-label"?: string;
  /** Shown while the value is empty. */ placeholder?: string;
  /** The on-screen keyboard to show, without changing what is accepted. */ inputMode?: "text" | "numeric" | "decimal" | "tel" | "email";
  /** Focus the editor when it first appears. */ autoFocus?: boolean;
  /** Refuses input and shows the disabled style; it stays in accessibility, marked unavailable. */ disabled?: boolean;
  /** Called with the text for the keyboard's action key, or Enter on a single-line editor. */ onSubmit?: (value: string) => void;
  /** The most characters it holds; typing stops there. */ maxLength?: number;
  /** What the value is, so the system can offer saved or received values, such as a one-time code. */ autoComplete?: AutoComplete;
  /** The label of the keyboard's action key. */ enterKeyHint?: "enter" | "done" | "go" | "next" | "previous" | "search" | "send";
  /** Which letters the keyboard capitalises on its own. */ autoCapitalize?: "none" | "sentences" | "words" | "characters" | "off" | "on";
  /** Whether misspellings are marked and corrected. */ spellCheck?: boolean;
} & ({ bind: Local<string>; value?: never; defaultValue?: never; onInput?: (value: string) => void } | { bind?: never; value?: string; defaultValue?: never; onInput?: (value: string) => void } | { bind?: never; value?: never; defaultValue: string; onInput?: (value: string) => void });
export type CheckboxStyle = StyleGroup.Box & StyleGroup.Padding & StyleGroup.Flex & StyleGroup.Align & StyleGroup.Gap & StyleGroup.Text;
/** The roles a `<checkbox>` takes; reference/elements.md says where the others go. */
export type CheckboxRole = never;
export type CheckboxProps = Omit<Props, "style" | "children" | "role"> & { role?: CheckboxRole; style?: CheckboxStyle; children?: Child;
  /** Shows a mixed state, as for a parent of partly checked items; a press clears it. */ indeterminate?: boolean;
  /** The accessible name, spoken in place of its text. */ "aria-label"?: string;
  /** Refuses input and shows the disabled style; it stays in accessibility, marked unavailable. */ disabled?: boolean;
} & ({ bind: Local<boolean>; value?: never; defaultValue?: never; onChange?: (value: boolean) => void } | { bind?: never; value?: boolean; defaultValue?: never; onChange?: (value: boolean) => void } | { bind?: never; value?: never; defaultValue: boolean; onChange?: (value: boolean) => void });
export type SwitchStyle = StyleGroup.Box & StyleGroup.Padding & StyleGroup.Text;
/** The roles a `<switch>` takes; reference/elements.md says where the others go. */
export type SwitchRole = never;
export type SwitchProps = Omit<Props, "style" | "children" | "role"> & { role?: SwitchRole; style?: SwitchStyle; children?: Child;
  /** The accessible name, spoken in place of its text. */ "aria-label"?: string;
  /** Refuses input and shows the disabled style; it stays in accessibility, marked unavailable. */ disabled?: boolean;
} & ({ bind: Local<boolean>; value?: never; defaultValue?: never; onChange?: (value: boolean) => void } | { bind?: never; value?: boolean; defaultValue?: never; onChange?: (value: boolean) => void } | { bind?: never; value?: never; defaultValue: boolean; onChange?: (value: boolean) => void });
export type SliderStyle = StyleGroup.Box & StyleGroup.Padding & StyleGroup.Accent;
/** The roles a `<slider>` takes; reference/elements.md says where the others go. */
export type SliderRole = never;
export type SliderProps = Omit<Props, "style" | "children" | "role"> & { role?: SliderRole; style?: SliderStyle; children?: never;
  /** The lowest value it accepts. */ min?: number;
  /** The highest value it accepts. */ max?: number;
  /** The interval values snap to. */ step?: number;
  /** A second range drawn behind the value, such as buffered media. */ secondaryValue?: number;
  /** The accessible name, spoken in place of its text. */ "aria-label": string;
  /** Spoken in place of the number, such as "1:20 of 3:05". */ "aria-valuetext"?: string;
  /** Refuses input and shows the disabled style; it stays in accessibility, marked unavailable. */ disabled?: boolean;
  /** Called with `true` when a finger or pointer takes the thumb and `false` when it lets go. */ onPressChange?: (pressed: boolean) => void;
} & ({ bind: Local<number>; value?: never; defaultValue?: never; onChange?: (value: number) => void; onChangeEnd?: (value: number) => void; values?: never; thumbLabels?: never } | { bind?: never; value?: number; defaultValue?: never; onChange?: (value: number) => void; onChangeEnd?: (value: number) => void; values?: never; thumbLabels?: never } | { bind?: never; value?: never; defaultValue: number; onChange?: (value: number) => void; onChangeEnd?: (value: number) => void; values?: never; thumbLabels?: never } | { bind?: never; value?: never; defaultValue?: never; values: readonly [number, number]; thumbLabels: readonly [string, string]; onChange?: (values: readonly [number, number]) => void; onChangeEnd?: (values: readonly [number, number]) => void } | { bind: Local<readonly [number, number]>; value?: never; defaultValue?: never; values?: never; thumbLabels: readonly [string, string]; onChange?: (values: readonly [number, number]) => void; onChangeEnd?: (values: readonly [number, number]) => void });
export type DialogStyle = StyleGroup.Box & StyleGroup.Padding & StyleGroup.Flex & StyleGroup.Align & StyleGroup.Direction & StyleGroup.Gap & StyleGroup.Text & StyleGroup.Grid;
/** The roles a `<dialog>` takes; reference/elements.md says where the others go. */
export type DialogRole = "alertdialog";
export type DialogProps = Omit<Props, "style" | "children" | "role"> & { role?: DialogRole; style?: DialogStyle; children?: Child;
  /** Always true for a `<dialog>`; `false` is refused. */ "aria-modal"?: boolean;
  /** Whether the dialog is shown; with `onClose` to follow a close request. */ open?: boolean;
  /** Called for a request to close: Escape, back, a backdrop tap or a sheet dragged off; it closes when you set `open` to false. */ onClose?: () => void;
  /** The close requests it takes: `closerequest` (default) Escape and back, `any` also a backdrop tap, `none` none. */ closedBy?: "any" | "closerequest" | "none";
  /** The accessible name, spoken in place of its text. */ "aria-label": string;
} & ({ 
  /** Lets the finger move it and its subtree along one axis, between its `dragSnapPoints`. */ drag: "x" | "y"; 
  /** Up to 8 offsets, in pixels or percents of its size, a drag comes to rest at. */ dragSnapPoints?: readonly (number | `${number}%`)[]; 
  /** A number `useLocal` cell holding the index of the snap point it rests on. */ snapBind?: Local<number>; 
  /** The index of the snap point it rests on, with `onSnapChange`; not with `snapBind`. */ snapIndex?: number; 
  /** Called with the snap point index it came to rest at after a drag or swipe. */ onSnapChange?: (index: number) => void; 
  /** Called when a drag starts. */ onDragStart?: () => void; 
  /** Called when a drag is released, with the snap index it heads for and its velocity. */ onDragEnd?: (info: { index: number; velocity: number }) => void; } | { 
  /** Lets the finger move it and its subtree along one axis, between its `dragSnapPoints`. */ drag?: undefined; 
  /** Up to 8 offsets, in pixels or percents of its size, a drag comes to rest at. */ dragSnapPoints?: never; 
  /** A number `useLocal` cell holding the index of the snap point it rests on. */ snapBind?: never; 
  /** The index of the snap point it rests on, with `onSnapChange`; not with `snapBind`. */ snapIndex?: never; 
  /** Called with the snap point index it came to rest at after a drag or swipe. */ onSnapChange?: never; 
  /** Called when a drag starts. */ onDragStart?: never; 
  /** Called when a drag is released, with the snap index it heads for and its velocity. */ onDragEnd?: never; }) & ({ 
  /** The index of the snap point it rests on, with `onSnapChange`; not with `snapBind`. */ snapIndex: number; 
  /** Called with the snap point index it came to rest at after a drag or swipe. */ onSnapChange: (index: number) => void; 
  /** A number `useLocal` cell holding the index of the snap point it rests on. */ snapBind?: never; } | { 
  /** A number `useLocal` cell holding the index of the snap point it rests on. */ snapBind: Local<number>;  
  /** The index of the snap point it rests on, with `onSnapChange`; not with `snapBind`. */ snapIndex?: never; 
  /** Called with the snap point index it came to rest at after a drag or swipe. */ onSnapChange?: never; } | { 
  /** A number `useLocal` cell holding the index of the snap point it rests on. */ snapBind?: never; 
  /** The index of the snap point it rests on, with `onSnapChange`; not with `snapBind`. */ snapIndex?: never; 
  /** Called with the snap point index it came to rest at after a drag or swipe. */ onSnapChange?: never; });
export type PlotStyle = StyleGroup.Box;
/** The roles a `<plot>` takes; reference/elements.md says where the others go. */
export type PlotRole = never;
export type PlotProps = Omit<Props, "style" | "children" | "role"> & { role?: PlotRole; style?: PlotStyle; children?: never;
  /** Called with its laid-out size after each change, one render behind. */ onLayout?: (box: BoxSize) => void;
  /** A `useBox` handle this element fills with its laid-out size. */ box?: Box;
  /** The chart: bars, a line, or a pie. */ kind: "bar" | "line" | "pie";
  /** The data, one number per bar, point or slice. */ values: readonly number[];
  /** Series colours, 1..16, cycled over bars and slices; a line uses the first. `chart-1` to `chart-8` follow the theme. */ colors: readonly Color[];
  /** The accessible name, spoken in place of its text. */ "aria-label": string;
  /** Draw a line chart as a smooth curve. */ smooth?: boolean;
  /** Fill under a line chart. */ area?: boolean;
  /** The highlighted bar, point or slice; pass back what `onSelect` reports. */ selectedIndex?: number;
  /** The lowest value the axis shows; it must contain zero and every value. */ domainMin?: number;
  /** The highest value the axis shows; it must contain zero and every value. */ domainMax?: number;
  /** Called with the index of the bar, point or slice a press picks. */ onSelect?: (index: number) => void;
  /** The pie's centre and radii, as fractions of the box. */ pieLayout?: PieLayout;
  /** How much larger the selected point's marker is drawn. */ markerEmphasisScale?: number;
};
export type VectorStyle = StyleGroup.Box & StyleGroup.Padding & StyleGroup.Accent & StyleGroup.Media;
/** The roles a `<vector>` takes; reference/elements.md says where the others go. */
export type VectorRole = never;
export type VectorProps = Omit<Props, "style" | "children" | "role"> & { role?: VectorRole; style?: VectorStyle; children?: never;
  /** On a direct child of `<page>`: extend under the safe-area insets to the screen edge, on every side or the named ones. */ bleed?: BleedEdge;
  /** Reports a pointer over the element: down, move, up, hold, hover, leave and cancel, with the pointer's `id`. One pointer at a time unless `multiPointer` is set. */ onPointer?: (event: PointerEvent) => void;
  /** The axis the element keeps, for `onPointer` drags and for `onWheel` alike; the other is left to the page's scroll. `none` keeps neither: the element hears down, hold and up. */ pointerAxis?: "x" | "y" | "both" | "none";
  /** With `onPointer`: every finger on the element is reported, told apart by `id`. Cannot be combined with `onPinch`. */ multiPointer?: boolean;
  /** With `onPointer`: a pointer resting on the element for the system's long-press time sends `hold`; the press under it does not click, and the gesture is the element's on both axes. Cannot be combined with `onContextMenu`. */ pointerHold?: boolean;
  /** Takes zoom gestures: two or more fingers, a trackpad pinch, Ctrl + wheel, the `+` and `-` keys and a screen reader's zoom actions, all as one `PinchEvent`. `scale` is the factor since the previous event. Needs `aria-label`. */ onPinch?: (event: PinchEvent) => void;
  /** Takes a mouse wheel and a trackpad's two-finger scroll over the element instead of the scroll around it, in points. `undefined` gives the wheel back to the page. */ onWheel?: (event: WheelEvent) => void;
  /** Called with its laid-out size after each change, one render behind. */ onLayout?: (box: BoxSize) => void;
  /** A `useBox` handle this element fills with its laid-out size. */ box?: Box;
  /** The shapes to draw: SVG path data with a fill and a stroke each. */ paths: ReadonlyArray<VectorPath>;
  /** Up to 8 named gradients the paths use as `fill: 'url(#id)'`. */ gradients?: Readonly<Record<string, VectorGradient>>;
  /** The drawing's coordinate box, `[x, y, width, height]`, scaled to fit the element. */ viewBox?: readonly [number, number, number, number];
};
export type SpanStyle = StyleGroup.Run;
export type SpanProps = Omit<Props, "style" | "children" | "id" | "role" | "aria-live" | "aria-pressed" | "aria-selected" | "aria-expanded" | "aria-busy" | "aria-invalid" | "aria-required" | "aria-describedby" | "tabIndex" | "ref"> & { style?: SpanStyle; children?: RunChild;
};
export type LinkStyle = StyleGroup.Run & StyleGroup.Box & StyleGroup.Padding & StyleGroup.Flex & StyleGroup.Align & StyleGroup.Direction & StyleGroup.Gap & StyleGroup.Text & StyleGroup.Grid;
/** The roles a `<link>` takes; reference/elements.md says where the others go. */
export type LinkRole = "menuitem";
export type LinkProps = Omit<Props, "style" | "children" | "role"> & { role?: LinkRole; style?: LinkStyle; children?: Child;
  /** Called for a long press or a secondary click, with where it happened. */ onContextMenu?: (event: ContextMenuEvent) => void;
  /** Called when it is pressed: a tap, a click, Enter or Space, or a screen reader's activation. `event.timeStamp` is when the press arrived, in epoch ms. */ onClick?: (event: PressEvent) => void;
  /** Called when it takes focus, from a key, a press or code. `focusVisible` says whether focus shows, as the `focus-visible:` variant: always for an editor, for a control only when a key, switch or assistive tool moved it. */ onFocus?: (event: FocusEvent) => void;
  /** Called when focus leaves it; `focusVisible` is how it showed while it was there. */ onBlur?: (event: FocusEvent) => void;
  /** The page a press navigates to, with its params. */ to?: LinkTarget;
  /** The accessible name, spoken in place of its text. */ "aria-label"?: string;
  /** Refuses input and shows the disabled style; it stays in accessibility, marked unavailable. */ disabled?: boolean;
  /** The id of a popover a press opens or closes. */ popoverTarget?: string;
  /** The id of a `<popover mode="hint">` shown while the pointer rests on it or it has focus. */ interestFor?: string;
  /** The current item of a set: `"page"` in navigation, `"step"` in a progress of steps, `true` otherwise; `false` or absent for the rest. */ "aria-current"?: "page" | "step" | boolean;
};
export type SelectStyle = StyleGroup.Box & StyleGroup.Padding & StyleGroup.Text & StyleGroup.TextBlock & StyleGroup.Editor;
/** The roles a `<select>` takes; reference/elements.md says where the others go. */
export type SelectRole = never;
export type SelectProps = Omit<Props, "style" | "children" | "role"> & { role?: SelectRole; style?: SelectStyle; children?: never;
  /** The choices, each a value and a label. */ options: readonly ChoiceOption[];
  /** Shown while the value is empty. */ placeholder?: string;
  /** The accessible name, spoken in place of its text. */ "aria-label"?: string;
  /** Refuses input and shows the disabled style; it stays in accessibility, marked unavailable. */ disabled?: boolean;
} & ({ bind: Local<string>; value?: never; defaultValue?: never; onChange?: (value: string) => void } | { bind?: never; value?: string; defaultValue?: never; onChange?: (value: string) => void } | { bind?: never; value?: never; defaultValue: string; onChange?: (value: string) => void });
export type VideoStyle = StyleGroup.Box & StyleGroup.Media & StyleGroup.ImagePlacement;
/** The roles a `<video>` takes; reference/elements.md says where the others go. */
export type VideoRole = never;
export type VideoProps = Omit<Props, "style" | "children" | "role"> & { role?: VideoRole; style?: VideoStyle; children?: never;
  /** On a direct child of `<page>`: extend under the safe-area insets to the screen edge, on every side or the named ones. */ bleed?: BleedEdge;
  /** A `useVideo` player: control it from code, or show the same player in another `<video>`. */ player?: Video;
  /** An image shown until the first frame. */ poster?: string;
  /** Start playing once it can. */ autoPlay?: boolean;
  /** Pause or play; applies on mount and when it changes. */ paused?: boolean;
  /** Mute or unmute; applies on mount and when it changes. */ muted?: boolean;
  /** Start over at the end. */ loop?: boolean;
  /** Playback speed, 1 normal. */ playbackRate?: number;
  /** Volume, 0..1. */ volume?: number;
  /** The accessible name, spoken in place of its text. */ "aria-label"?: string;
  /** Called when the duration and size are known. */ onLoadedMetadata?: (event: VideoMetadata & TimeStamped) => void;
  /** Called when playback is asked to start. */ onPlay?: (event: TimeStamped) => void;
  /** Called when frames start moving, after a start or a stall. */ onPlaying?: (event: TimeStamped) => void;
  /** Called when playback pauses, with why. */ onPause?: (event: VideoPause & TimeStamped) => void;
  /** Called when playback stalls for data. */ onWaiting?: (event: TimeStamped) => void;
  /** Called when a seek has finished, with the new time. */ onSeeked?: (event: { readonly currentTime: number } & TimeStamped) => void;
  /** Called as the playback time moves, a few times a second. */ onTimeUpdate?: (event: { readonly currentTime: number } & TimeStamped) => void;
  /** Called when playback reaches the end. */ onEnded?: (event: TimeStamped) => void;
  /** Called when the video fails to load or play. */ onError?: (error: VideoError & TimeStamped) => void;
  /** Called when the playback speed changes. */ onRateChange?: (event: { readonly playbackRate: number } & TimeStamped) => void;
  /** Called when the volume or mute changes. */ onVolumeChange?: (event: { readonly volume: number; readonly muted: boolean } & TimeStamped) => void;
  /** Called when a new quality is on screen. */ onQualityChange?: (event: VideoQualityChange & TimeStamped) => void;
  /** Called when it enters or leaves full screen. */ onFullscreenChange?: (event: { readonly fullscreen: boolean }) => void;
} & ({ 
  /** The same video at several qualities; not with `src`. */ sources: readonly VideoSource[];  
  /** The video to play; not with `sources`. */ src?: never; } | { 
  /** The video to play; not with `sources`. */ src: string;  
  /** The same video at several qualities; not with `src`. */ sources?: never; } | { 
  /** The video to play; not with `sources`. */ src?: never; 
  /** The same video at several qualities; not with `src`. */ sources?: never; 
  /** A `useVideo` player: control it from code, or show the same player in another `<video>`. */ player: Video; });
export type WebviewStyle = StyleGroup.Box;
/** The roles a `<webview>` takes; reference/elements.md says where the others go. */
export type WebviewRole = never;
export type WebviewProps = Omit<Props, "style" | "children" | "role"> & { role?: WebviewRole; style?: WebviewStyle; children?: never;
  /** On a direct child of `<page>`: extend under the safe-area insets to the screen edge, on every side or the named ones. */ bleed?: BleedEdge;
  /** The page to load. */ src?: string;
  /** A `useWebView` document: pass the same one to each `<webview>` that shows it, keeping one live page. */ web?: WebView;
  /** The accessible name, spoken in place of its text. */ "aria-label": string;
  /** The web page handles its own drags (a map, a canvas); a drag starting on it never passes to the page. */ handlesDrags?: boolean;
  /** Called when it enters or leaves full screen. */ onFullscreenChange?: (event: { readonly fullscreen: boolean }) => void;
  /** Called when a page has loaded, with its address and title. */ onLoad?: (event: WebViewLoad) => void;
  /** Called with what the web page posts through `window.lingxia.postMessage`. */ onMessage?: (message: WebViewMessage) => void;
  /** Called with a navigation the host cancelled: outside trustedDomains, or not https. */ onBlocked?: (event: WebViewBlocked) => void;
  /** Called when a page fails to load. */ onError?: (error: WebViewError) => void;
};
export type CanvasStyle = StyleGroup.Box & StyleGroup.Padding & StyleGroup.Accent;
/** The roles a `<canvas>` takes; reference/elements.md says where the others go. */
export type CanvasRole = never;
export type CanvasProps = Omit<Props, "style" | "children" | "role" | "ref"> & { role?: CanvasRole; style?: CanvasStyle; children?: never;
  /** On a direct child of `<page>`: extend under the safe-area insets to the screen edge, on every side or the named ones. */ bleed?: BleedEdge;
  /** Reports a pointer over the element: down, move, up, hold, hover, leave and cancel, with the pointer's `id`. One pointer at a time unless `multiPointer` is set. */ onPointer?: (event: PointerEvent) => void;
  /** The axis the element keeps, for `onPointer` drags and for `onWheel` alike; the other is left to the page's scroll. `none` keeps neither: the element hears down, hold and up. */ pointerAxis?: "x" | "y" | "both" | "none";
  /** With `onPointer`: every finger on the element is reported, told apart by `id`. Cannot be combined with `onPinch`. */ multiPointer?: boolean;
  /** With `onPointer`: a pointer resting on the element for the system's long-press time sends `hold`; the press under it does not click, and the gesture is the element's on both axes. Cannot be combined with `onContextMenu`. */ pointerHold?: boolean;
  /** Takes zoom gestures: two or more fingers, a trackpad pinch, Ctrl + wheel, the `+` and `-` keys and a screen reader's zoom actions, all as one `PinchEvent`. `scale` is the factor since the previous event. Needs `aria-label`. */ onPinch?: (event: PinchEvent) => void;
  /** Takes a mouse wheel and a trackpad's two-finger scroll over the element instead of the scroll around it, in points. `undefined` gives the wheel back to the page. */ onWheel?: (event: WheelEvent) => void;
  /** Called with its laid-out size after each change, one render behind. */ onLayout?: (box: BoxSize) => void;
  /** A `useBox` handle this element fills with its laid-out size. */ box?: Box;
  /** Records the picture: on each render, a resize and a text-size change, once laid out; an identical recording changes nothing. */ paint?: (ctx: CanvasContext, size: CanvasSize) => void;
  /** Records a whole picture each presented frame while the page is shown and the canvas is on screen; removing it keeps the last frame. */ onFrame?: (ctx: CanvasContext, frame: CanvasFrame) => void;
  /** The most frames a second `onFrame` runs at; default the display's rate. */ frameRate?: number;
  /** A `useCanvas` handle, for `draw`, `append`, `focus` and `reveal` from handlers. */ ref?: Canvas;
  /** The accessible name, spoken in place of its text. */ "aria-label": string;
};

declare global {
  namespace JSX {
    type ElementType = keyof IntrinsicElements | ((props: any) => ComponentResult);
    interface Element { readonly __ui: unique symbol }
    interface IntrinsicAttributes {
      key?: string;
      /** This subtree reads the same in every language, so it needs no catalogue key; build-time only. */
      translate?: "no";
    }
    interface ElementChildrenAttribute { children: {} }
    interface IntrinsicElements {
      "view": ViewProps;
      "popover": PopoverProps;
      "page": PageProps;
      "text": TextProps;
      "button": ButtonProps;
      "scroll": ScrollProps;
      "image": ImageProps;
      "input": InputProps;
      "textarea": TextareaProps;
      "checkbox": CheckboxProps;
      "switch": SwitchProps;
      "slider": SliderProps;
      "dialog": DialogProps;
      "plot": PlotProps;
      "vector": VectorProps;
      "span": SpanProps;
      "link": LinkProps;
      "select": SelectProps;
      "video": VideoProps;
      "webview": WebviewProps;
      "canvas": CanvasProps;
    }
  }
}
