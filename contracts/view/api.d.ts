// Hook, component and data types of the authoring API. The generator appends
// element props and the CSS-named Style from schema.json.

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
// A branded primitive (`string & {}`) extends `object` and stays itself. A separate alias keeps
// `ReadonlyData` covariant, so a `Local<'a' | 'b'>` still binds where a `Local<string>` is taken.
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
