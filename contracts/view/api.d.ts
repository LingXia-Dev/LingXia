// Hook, component and data types of the authoring API. The generator appends
// element props and the CSS-named Style from schema.json.

// The project's registries, augmented through `@lingxia/logic`; imported from their own module
// because the View's declarations must not depend on the Logic root.
import type { LxAppMessages, LxAppMessageTags, LxAppPages, LxAppPageTypes, LxAppTabs } from "@lingxia/logic/internal/registry";

/** What a component may render as a child: elements, text, numbers, and arrays of them; booleans and nullish render nothing. */
export type Child = JSX.Element | string | number | boolean | null | undefined | readonly Child[];
/** What `<text>` takes as plain text: strings and numbers, and arrays of them; booleans and nullish render nothing. */
export type TextChild = string | number | boolean | null | undefined | readonly TextChild[];
/** Text content of `<text>` and `<span>`: strings, `<span>` and `<link>` runs, and a message's `t.rich` runs. */
export type RunChild = TextChild | JSX.Element | MessageRuns | readonly RunChild[];
/** A message's runs from `t.rich`: a child of `<text>` or `<span>`, never text for a prop. */
export interface MessageRuns { readonly __runs: unique symbol }
/** A tag's contents in `t.rich`: its text and the runs of tags inside it, for the `<span>` or `<link>` it returns. */
export type TagContents = string | JSX.Element | readonly TagContents[];
/** What a component returns: one element, or nothing. */
export type ComponentResult = JSX.Element | null | undefined | boolean;
/** A function component: props in, an element out. */
export type Component<P = {}> = (props: P) => ComponentResult;
/** The props a component takes: `ComponentProps<typeof Card>`. */
export type ComponentProps<C> = C extends (props: infer P) => unknown ? P : never;
/** A day of the week, 1 = Monday … 7 = Sunday, as Temporal and ISO 8601; `Date.getDay()` counts 0 = Sunday. */
export type Weekday = 1 | 2 | 3 | 4 | 5 | 6 | 7;
/** Groups children without a box: `<>…</>`, or `<Fragment key>` to move a group together in a keyed list. */
export declare function Fragment(props: { key?: string | number; children?: Child }): JSX.Element;
/** `children` flattened to a list: nested arrays spread, booleans and nullish dropped. */
export declare function childrenToArray(children: Child): readonly Exclude<Child, readonly Child[] | boolean | null | undefined>[];
/** What `child` is: an intrinsic tag name, the component it renders, `Fragment`, or undefined for text, null, booleans and arrays. Compare a component by identity: `elementType(c) === Button`. */
export declare function elementType(child: Child): string | Component<any> | undefined;
/** The `key` written on `child`, as a string; undefined for an element without one, text, null, booleans and arrays. Lets a wrapper keep each child's identity: `key={elementKey(child) ?? index}`. */
export declare function elementKey(child: Child): string | undefined;
/** A copy of `element` with `props` merged over its own, in the original's place: its key, children and local state stay. `className` is joined, not replaced. A handler (`on*`) the element already has is replaced only when named in `override`; otherwise it throws `VIEW_PROP`. Anything but one element (text, null, an array) throws `VIEW_PROP`. */
export declare function cloneElement<P = Record<string, unknown>>(
  element: Child,
  props: Partial<P> & { key?: never; children?: never },
  options?: { override?: readonly (keyof P & `on${string}`)[] },
): JSX.Element;

/** `data-*` props, which `data-[state=open]:` class variants read; `false` and nullish leave one out. Lower-case names only. */
export type DataAttributes = { [key: `data-${Lowercase<string>}`]: string | number | boolean | null | undefined };
/** Props every element accepts; `style` is narrowed per element. */
export interface Props extends DataAttributes {
  style?: Style;
  /** Tailwind utilities; join conditional ones with `cx`. */
  className?: string;
  /** Tells siblings apart across renders, so a moved child keeps its state. */
  key?: string | number;
  /** The id a test finds the element by; the page never reads it. */
  "data-testid"?: string;
  /** The inline direction of a subtree; otherwise it follows `env.direction`. `"auto"` takes the first strong character. */
  dir?: "ltr" | "rtl" | "auto";
  children?: Child;
  /** The text in this subtree, its own labels included, reads the same in every language (a name, code, a specimen), so
   * `lingxia check` asks for no catalog key. Build-time only: the page never receives it. */
  translate?: "no";
  /** Unique on the page (`VIEW_ID`); what `popoverTarget` and `aria-actions` name. Build one with `useId()`. */
  id?: string;
  /** Semantic role; controls keep their own. Headings take `aria-level` 1..6; `alertdialog` goes on a `<dialog>` that interrupts.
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
  /** A toggle button's state; leave it out on a button that does not toggle. */
  "aria-pressed"?: boolean;
  /** The selected item of a tab list, list box or grid; leave it out where nothing selects. */
  "aria-selected"?: boolean;
  /** Whether what this control opens or discloses shows; leave it out on a control that opens nothing. */
  "aria-expanded"?: boolean;
  /** The element is still loading or updating; assistive tech waits to read it. */
  "aria-busy"?: boolean;
  /** A field's error state; the error text belongs in `aria-describedby`. */
  "aria-invalid"?: boolean;
  /** A field that must be filled in. */
  "aria-required"?: boolean;
  /** Ids of elements (1..8, space-separated) whose label, else text, is read after the name, as a hint or error. */
  "aria-describedby"?: string;
  /** `-1` makes a non-interactive element programmatically focusable without entering the Tab order. */
  tabIndex?: -1;
  /**
   * A `useElement()` handle to attach: its `focus()`, `reveal()` and `box` then reach this element; an
   * `<input>` or `<textarea>` also takes `useEditor()`, a `<List>` `useList()`. One handle per element;
   * a component forwards its caller's with `ref={props.ref ?? own}`.
   */
  ref?: ElementHandle;
}
/** The props of an element that takes no children. */
export type LeafProps = Omit<Props, "children"> & { children?: never };


/** `T` as the View receives it: deeply read-only, so a render never changes what Logic sent. */
export type ReadonlyData<T> = T extends object ? ReadonlyObject<T> : T;
// A branded primitive (`string & {}`) extends `object` and stays itself. A separate alias keeps
// read-only values covariant, even though writable cells must accept the entire write domain.
type ReadonlyObject<T> = T extends string | number | boolean | bigint | symbol ? T : { readonly [K in keyof T]: ReadonlyData<T[K]> };
/**
 * What every call a page makes fails with: an action, a stream, a channel. Branch on `code` (and
 * `reason`, the business case in camelCase), never on `message`, which is English for a log. In a
 * page, narrow a caught value with `isLxError`, never `instanceof`.
 */
export interface LxError<C extends string = string, D = unknown> extends LxFailure<C, D> {
  /** `'AbortError'` for `E_ABORT` and `'TimeoutError'` for `E_TIMEOUT`, as other code recognizes them; else `'LxError'`. */
  readonly name: "LxError" | "AbortError" | "TimeoutError";
}
/** A failure as it crosses the bridge, the same shape Logic's has: what a channel's `close(error)` takes. */
export interface LxFailure<C extends string = string, D = unknown> {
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
/** Type-only: what a page action fails with, which `useAction`, `useRead` and `useChannel` give as `error`. */
export interface ActionFailure<E> { readonly [actionErrors]?: E }

/** What a subscription takes: `signal` aborting removes the handler. */
export interface SignalOptions { readonly signal?: AbortSignal }
/** Read its items with `for await`; `result` settles with the return value (`null` for none, as a call's), or rejects with the failure. */
export interface Stream<T = unknown, R = unknown> extends AsyncIterable<ReadonlyData<T>> {
  readonly id: string; readonly result: Promise<Settled<R>>; cancel(): void;
}
/**
 * The View side of a channel: receives `T` from Logic and sends `S`. Read it with `for await`, which a
 * close by Logic ends, or rejects with its `error`; leaving the loop closes the channel.
 */
export interface Channel<T = unknown, S = unknown> extends AsyncIterable<ReadonlyData<T>> {
  readonly id: string;
  /** Sends one payload to Logic; throws `BRIDGE_STREAM_CLOSED` once the channel is closed. */
  send(payload: S): void;
  /** Ends the channel; pass `error` when it ends in failure, and Logic's `closed` carries it. */
  close<C extends string>(error?: LxFailure<C> & FailureCode<NoInfer<C>>): void;
  /**
   * Each payload Logic sends; the first handler also receives what arrived before it. Returns a
   * function that removes the handler, as `signal` aborting and the close do.
   */
  onData(handler: (value: ReadonlyData<T>) => void, options?: SignalOptions): () => void;
  /** Settles once, when either side ends the channel; `error` is set when it ended in failure. Never rejects. */
  readonly closed: Promise<{ readonly error?: LxError }>;
}

/** The Logic side of a channel, as `@lingxia/logic` names it: sends `T` to the View and receives `S`. */
export interface PageChannel<T = unknown, S = unknown> {
  send(payload: T): void;
  // Logic's own type checks the code; a second check here would not compare with it.
  close(error?: LxFailure): void;
  onData(handler: (payload: S) => void, options?: SignalOptions): () => void;
  readonly closed: Promise<{ readonly error?: LxError }>;
}
/**
 * A type error unless `C` is a framework `E_` code, or an app's own in upper snake case outside
 * `E_`, `BRIDGE_` and `VIEW_`; a dev build checks the rest at run time. A code typed `string` passes.
 */
type FailureCode<C extends string> = string extends C ? unknown
  : C extends `E_${string}` ? unknown
  : C extends `BRIDGE_${string}` | `VIEW_${string}` ? FailureCodeError<C>
  : C extends Uppercase<C> ? unknown : FailureCodeError<C>;
type FailureCodeError<C extends string> = { "LingXia type error": `'${C}' is not an error code: use an E_ code LingXia defines, or the app's own in upper snake case without E_, BRIDGE_ or VIEW_` };

/**
 * What a call takes after its payload, as `fetch` does. `signal` aborting cancels the call: the
 * signal the Logic action takes in its `ActionContext` aborts, and the call rejects with the signal's `reason`.
 */
export interface CallOptions { readonly signal?: AbortSignal }
/**
 * A call with its payload, then its options: `actions.load({ page }, { signal })`, or `actions.refresh(undefined, { signal })` without a payload.
 * One whose payload is optional is a press handler too: the press is dropped, so it runs without a payload.
 */
// The press signature comes first: the hooks infer `P` from the last one.
type Callable<P extends unknown[], T> = ([] extends P ? (press: ClickEvent) => T : unknown)
  & ((...args: [payload: NotAPress<P>[0], options: CallOptions]) => T) & ((...args: NotAPress<P>) => T);
// The press is dropped, so a required payload a ClickEvent would satisfy refuses the press: only `pressed` marks one.
// `[X]` keeps a union payload (`'light' | 'dark'`) one parameter, not a union of call signatures.
type NotAPress<P extends unknown[]> = P extends [infer X]
  ? (0 extends 1 & X ? P : [X] extends [object] ? (ClickEvent extends X ? [payload: X & { readonly [pressed]?: never }] : P) : P)
  : P;
declare const pressed: unique symbol;
declare const pageActionKind: unique symbol;
type ActionMark<K extends "call" | "stream"> = { readonly [pageActionKind]: K };
/** A unary page action passed to a component, e.g. `CallAction<[id: string], User>`. */
export type CallAction<P extends [] | [unknown?], R, E = LxError> =
  Callable<P, Promise<R>> & ActionFailure<E> & ActionMark<"call">;
/** A streaming page action passed to a component. */
export type StreamAction<P extends [] | [unknown?], T, R, E = LxError> =
  Callable<P, Stream<T, R>> & ActionFailure<E> & ActionMark<"stream">;
/**
 * A page's actions as the View calls them: a Promise of the result, or a `Stream` for an `async *`
 * action. Each carries `E`, what it fails with, for the resource hooks. One without a payload, or with
 * an optional one, is a press handler by itself, `onClick={actions.refresh}`, and is called without the press.
 */
export type ViewActions<A, E = LxError> = { readonly [K in keyof A]:
  JsonPayload<A[K]> extends false ? PayloadNotJson<K>
  : A[K] extends (...args: infer P) => AsyncIterable<infer T>
    ? (P extends [] | [unknown?] ? StreamAction<P, T, StreamReturn<ReturnType<A[K]>>, E> : OnePayload)
  : A[K] extends (...args: infer P) => Promise<infer R>
    ? (ChannelOnly<P> extends true ? ChannelParamsFirst
      : P extends [] | [unknown?] ? CallAction<P, Settled<R>, E>
      : P extends [any, PageChannel<any, any>] ? A[K] & ActionFailure<E> & ChannelMark : OnePayload)
  : A[K] extends (...args: infer P) => unknown
    ? (ChannelOnly<P> extends true ? ChannelParamsFirst
      : P extends [any, PageChannel<any, any>] ? A[K] & ActionFailure<E> & ChannelMark
      : P extends [] | [unknown?] ? A[K] & ActionFailure<E> & ActionMark<"call"> : OnePayload)
  : A[K] };
// A payload crosses the bridge as JSON; one that cannot, a `Date` say, is named at its first call.
type JsonPayload<F> = F extends (...args: infer P) => unknown
  ? (P extends [] ? true : [Exclude<P[0], undefined | void>] extends [LocalData<Exclude<P[0], undefined | void>>] ? true : false)
  : true;
type PayloadNotJson<K> = { "LingXia type error": `${K & string}'s payload is not JSON data: take a timestamp for a Date, an array for a Map or Set, a plain object for a class instance` };
// An `async *` action's return; another async iterable declares none, so it is `unknown`.
type StreamReturn<I> = I extends AsyncGenerator<any, infer R, any> ? (0 extends 1 & R ? unknown : R) : unknown;
declare const channelAction: unique symbol;
type ChannelMark = { readonly [channelAction]: true };
/**
 * A page action taking `(params, channel)` as the View has it, the one kind `useChannel` opens: a
 * component that opens a channel it is given takes this, `channel: ChannelAction<{ doc: string }, Update, Edit>`.
 */
export type ChannelAction<P = unknown, T = unknown, S = unknown, E = LxError> =
  ((params: P, channel: PageChannel<T, S>) => unknown) & ActionFailure<E> & ChannelMark;
// A lone `PageChannel` parameter would otherwise read as a unary action's payload.
type ChannelOnly<P> = P extends [infer C] ? (0 extends 1 & C ? false : [C] extends [PageChannel<any, any>] ? true : false) : false;
type ChannelParamsFirst = { "LingXia type error": "a channel action takes its params first: ticker(_params: unknown, channel: PageChannel<Send, Receive>)" };
type OnePayload = { "LingXia type error": "an action takes one payload: pass several values as one object, rename({ id, title })" };
/** What a page's `render` and `useView()` get: its Logic `data` and `actions`. The environment is `useEnv()`'s. */
export interface PageView<A = {}, D = Record<string, unknown>, E = LxError> {
  readonly data: ReadonlyData<D>; readonly actions: ViewActions<A, E>;
}
/**
 * The View of a page. A page takes it typed from its Logic, `import type { View } from './$types'`;
 * `View<typeof page>` and `View<Actions, Data>` are the same type spelled out.
 */
export type View<A = {}, D = Record<string, unknown>> =
  A extends { readonly __lxPage: unknown; readonly data: infer PD; readonly actions: infer PA }
    ? PageView<PA, PD, ActionErrorOf<A>> : PageView<A, D>;
/**
 * What a page's actions fail with in the View: its declared codes, the framework's and the
 * transport's. A page's `./$types` exports it as `ActionError`, for a `catch` or an error component.
 */
export type ActionErrorOf<P> = P extends { readonly __lxPage: { readonly errors: infer PE } }
  ? (unknown extends PE ? LxError : PE | TransportError) : LxError;
/** The page's environment, the one way to read it: a component re-runs when a field it read changes. */
export declare function useEnv(): Env;
/**
 * The View of the page being rendered. Untyped it has no actions, so a misspelled name fails in tsc:
 * type it with the page's Logic, `useView<typeof page>()` after `import type page from './index'`,
 * or pass a shared component the actions it needs as props.
 */
export declare function useView<A = {}, D = Record<string, unknown>>(): View<A, D>;

declare const localCell: unique symbol;
/**
 * JSON-shaped state; undefined object fields are omitted, including optional fields. An `unknown`
 * value (an open record's `Record<string, unknown>`) is taken as is and checked when it is set.
 */
export type LocalData<T> = unknown extends T ? T : T extends string | number | boolean | null ? T
  : T extends (...args: any[]) => any ? never
  : T extends Date | RegExp | Map<unknown, unknown> | Set<unknown> | PromiseLike<unknown> | symbol | bigint ? never
  : T extends readonly unknown[] ? { [K in keyof T]: LocalData<T[K]> }
  : T extends object ? { [K in keyof T]: LocalData<T[K]> | Extract<T[K], undefined> } : never;
declare const handleKind: unique symbol;
/**
 * What every element handle reaches, from handlers: a call after the element left the page does
 * nothing (dev builds log it).
 */
export interface ElementMembers {
  /**
   * The element's content box as last laid out, or `null` before. Read in render it subscribes: the
   * reader re-renders when the box changes, a frame behind. Read in a handler it is the latest, with no render.
   */
  readonly box: BoxSize | null;
  /** Focuses the element on the next frame: a control, an editor, or a `tabIndex={-1}` element; a tab list, radio group, toolbar, list box or tree passes it to its current item. An element the same handler's render brings on, such as an opening panel's control, takes it as it arrives. */
  focus(): void;
  /** Scrolls the element into view inside its `<scroll>`s once the render the handler causes is on screen. */
  reveal(options?: { block?: 'nearest' | 'start' }): void;
}
/** An element handle from `useElement()`, attached with `ref`; it is never null. */
export interface ElementHandle extends ElementMembers { readonly [handleKind]: "element" }
/** A handle to the element `ref` attaches it to; each handle attaches to one element. */
export declare function useElement(): ElementHandle;
/**
 * `<input>` and `<textarea>`'s own handle, attached with `ref`: the element's members and the
 * editor's commands, whichever of `bind`, `value` with `onChange`, or `defaultValue` holds its text.
 */
export interface Editor extends ElementMembers {
  /**
   * Select `start..end` (UTF-16 offsets, `start <= end`; equal for a caret). A focused editor shows it
   * on the next frame; an unfocused one keeps it for its next focus. An editor the same handler's
   * render brings on takes it as it arrives, checked against the text it opens with. In a handler that
   * also changes the value, it applies to the new value.
   */
  setSelection(start: number, end: number): void;
  /**
   * Replace `start..end` of the text with `text` and leave the caret after it, as typing over a
   * selection would. A `bind` or `defaultValue` text changes at once; a controlled one through
   * `onChange`. The caret moves on the next frame, once the text is back. On a focused editor it is one
   * undo step, a `setSelection` after it in the same handler included; a `set()` of the bound cell
   * while focused starts a new undo history, so a page edit that should undo goes through here.
   */
  replaceRange(start: number, end: number, text: string): void;
  /**
   * Open a date or time editor's picker, as a tap does, on the next frame; nothing while it is
   * disabled or read-only. The picker closes itself.
   */
  showPicker(): void;
  readonly [handleKind]: "editor";
}
/** A handle to the `<input>` or `<textarea>` `ref` attaches it to; each handle attaches to one editor. */
export declare function useEditor(): Editor;
/** `<List>`'s own handle, attached with `ref`. */
export interface ListHandle extends ElementMembers {
  /**
   * Scrolls row `index` to the list's top (`align` `start`, the default) or bottom (`end`) with the
   * frame of the render the handler causes, counting that render's rows: past the last row it goes to
   * the last; an empty list stays. Over `durationMs` it glides; without, it jumps. Moves once; it
   * does not change where the list rests.
   */
  scrollToIndex(index: number, options?: { align?: 'start' | 'end'; durationMs?: number }): void;
  /**
   * Goes to the end; with `anchor="end"` the list then follows. It counts the rows of the render the
   * handler causes; an empty list stays. Over `durationMs` it glides, re-aiming as rows are measured.
   */
  scrollToEnd(options?: { durationMs?: number }): void;
  readonly [handleKind]: "list";
}
/** A handle to the `<List>` `ref` attaches it to; each handle attaches to one list. */
export declare function useList(): ListHandle;

/** A writable cell. Include every possible write in T, e.g. `useLocal<number | null>(1)` for a clearable number. */
export interface Local<T> {
  readonly [localCell]: (value: ReadonlyData<T>) => void;
  readonly value: ReadonlyData<T>;
  /** Sets the value. */
  set(value: ReadonlyData<LocalData<T>>): void;
  /** Derives the value from the latest one: `count.set(n => n + 1)`. */
  set(update: (latest: ReadonlyData<T>) => ReadonlyData<LocalData<T>>): void;
}
/**
 * The second argument of `onChange` on every input and textarea.
 * A new value from the page ends composition without calling `onChange`.
 * Disabling or removing a composing field also skips the final call.
 */
export interface TextChangeEvent extends TimeStamped {
  /** True while an input method composes in the value. The last change reports false even if the text stays the same. */
  readonly composing: boolean;
}
type Binding<T, Change> =
  | { bind: Local<T>; value?: never; defaultValue?: never; onChange?: Change }
  | { bind?: never; value?: T; defaultValue?: never; onChange?: Change }
  | { bind?: never; value?: never; defaultValue: T; onChange?: Change };
/**
 * How a control holds its value: `bind` a local it writes; `value` with `onChange` to control it;
 * or `defaultValue` to start it and let it keep its own. `onChange` takes the value first so
 * a cell setter can take it directly. With `bind`, the field shows what `onChange` leaves in the cell, so
 * setting the cell back refuses the typing. With `value`, a text field keeps the typing until `value`
 * changes, since a value from Logic may come later; to refuse it, use `bind`.
 */
export type BindingProps<T> = Binding<T, (value: T) => void>;
/** The binding forms for an `<input>` or `<textarea>`, including composition changes. */
export type TextBindingProps = Binding<string, (value: string, event: TextChangeEvent) => void>;
/** A two-thumb `<slider>`: `values` (or `bind` a pair) with a label per thumb. */
export type RangeBindingProps =
  | { bind?: never; value?: never; defaultValue?: never; values: readonly [number, number]; thumbLabels: readonly [string, string];
      onChange?: (values: readonly [number, number]) => void; onChangeEnd?: (values: readonly [number, number]) => void }
  | { bind: Local<readonly [number, number]>; value?: never; defaultValue?: never; values?: never; thumbLabels: readonly [string, string];
      onChange?: (values: readonly [number, number]) => void; onChangeEnd?: (values: readonly [number, number]) => void };
/**
 * Whether an overlay shows: `bind` a boolean local it writes, or `open` with `onOpenChange` to follow
 * it. A `<dialog>` takes one of the two; a `<popover>` with neither is opened and closed by its invokers.
 */
export type OpenProps =
  | { bind: Local<boolean>; open?: never }
  | { bind?: never; open: boolean };
type LocalDataGuard<T> = [T] extends [LocalData<T>] ? [] : [local_state_must_be_JSON_data: never];
/** Local state of this call site in the component; it survives reordered calls and hot edits. */
export declare function useLocal<T>(initial: T, ...invalid: LocalDataGuard<T>): Local<T>;

/** A value a `Provider` hands its subtree: plain data, functions or handles such as `Local`. */
export interface Context<T> {
  /** Wraps exactly one element; a changed `value` re-runs only the components that read it. */
  readonly Provider: (props: { value: T; key?: string | number; children?: JSX.Element | null | false }) => JSX.Element;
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
 * (`{ count: 3 }`); a switch of language re-renders the page. A message with tags reads through
 * `t.rich` or `t.plain`. In render or an event handler.
 */
export declare function t(key: BareMessageKey): string;
export declare function t<K extends MessageKey>(key: K, ...args: MessageArgs<K>): string;
export declare namespace t {
  /** The message with its tags dropped and their contents kept: text for `aria-label`, `placeholder` and other props. */
  function plain<K extends MessageKey | RichMessageKey>(key: K, ...args: MessageArgs<K>): string;
  /**
   * A message with tags as runs of a `<text>` or `<span>`: beside its arguments, each tag takes a
   * function from its contents to a `<span>` or `<link>`
   * (`{ link: c => <link onClick={open}>{c}</link> }`). During render only.
   */
  function rich<K extends RichMessageKey>(key: K, args: RichArgs<K>): MessageRuns;
}
/** A component library's words, as `lingxia gen i18n` compiles them: `(args, formatter) => text` per key. */
export interface PackageWords {
  readonly source: string;
  readonly languages: Readonly<Record<string, Readonly<Record<string, (args: any, formatter: any) => unknown>>>>;
  formatter(tag: string, timeZone?: string): unknown;
}
/**
 * A component library's word `key` (`@liuli.dialog.close`) in the page's language: the lxapp's own
 * catalog entry for the key when it has one, else the package's, else the package's source
 * language. In render or an event handler.
 */
export declare function packageText(words: PackageWords, key: string, args?: Readonly<Record<string, unknown>>): string;
/**
 * A failure as text for the person, in the page's language, chosen by its `code` (`E_*`, and a
 * `ImageError`, `VideoError` or `WebViewError` code): a network, timeout, permission, unsupported, not-found or
 * limit failure says what to do; any other reads `fallback`, else "That didn't work. Try again.".
 * `null` for no error (null or undefined) and for `E_ABORT`, a cancel, so `{errorText(error)}` shows
 * nothing for either. `message` stays English for logs. Override a word by naming its `@view.error.*` key in the lxapp's catalog. In render or an
 * event handler.
 */
export declare function errorText(error: { readonly code?: string } | null | undefined, fallback?: string): string | null;

/** A key of a message without tags from the lxapp's `i18n/` catalogs, as `t` takes (or `string` until the build generates `LxAppMessages`). */
export type MessageKey = keyof LxAppMessages extends never ? string : Exclude<keyof LxAppMessages & string, keyof LxAppMessageTags>;
/** A key of a message with tags, as `t.rich` takes. */
export type RichMessageKey = keyof LxAppMessages extends never ? string : keyof LxAppMessageTags & keyof LxAppMessages & string;

/** An untagged key whose message takes no required arguments: `t` takes one a generic lookup picks (`WORDS[value]`). */
export type BareMessageKey = keyof LxAppMessages extends never
  ? string
  : { [K in keyof LxAppMessages & string]: K extends keyof LxAppMessageTags ? never : {} extends LxAppMessages[K] ? K : never }[keyof LxAppMessages & string];

/** The trailing argument tuple for `t(key, ...args)` (empty or optional when the message has no required arguments). */
export type MessageArgs<K extends MessageKey | RichMessageKey> = keyof LxAppMessages extends never
  ? [args?: Readonly<Record<string, unknown>>]
  : K extends keyof LxAppMessages
    ? {} extends LxAppMessages[K]
      ? [args?: LxAppMessages[K]]
      : [args: LxAppMessages[K]]
    : [args?: Readonly<Record<string, unknown>>];

/** A tagged message's arguments, flat beside one function per tag. */
type RichArgs<K extends RichMessageKey> = keyof LxAppMessages extends never
  ? Readonly<Record<string, string | number | Date | ((contents: TagContents) => JSX.Element)>>
  : K extends keyof LxAppMessages & keyof LxAppMessageTags
    ? (string extends keyof LxAppMessages[K] ? {} : LxAppMessages[K])
      & { readonly [Tag in LxAppMessageTags[K] & string]: (contents: TagContents) => JSX.Element }
    : never;

/** What a unary action settles with: `undefined`, or nothing returned, arrives `null`, as JSON carries it. */
export type Settled<R> = [R] extends [void] ? null : ReadonlyData<Exclude<R, undefined | void>> | (undefined extends R ? null : never);
type Unpending<S> = S & { readonly pending: false };
/** Drops `value` from every member of a resource union: what a resource with `onData` gives. */
export type WithoutValue<T> = T extends unknown ? Omit<T, "value"> : never;

/** `useRead` on a unary action; narrow on `status`. `pending`: a load is in flight. */
export type ReadResource<T, E = LxError> = (
  | Unpending<{ readonly status: "idle"; readonly value: Settled<T> | null; readonly stale: false; readonly error: null }>
  | { readonly status: "pending"; readonly pending: true; readonly value: Settled<T> | null; readonly stale: boolean; readonly error: null }
  | Unpending<{ readonly status: "done"; readonly value: Settled<T>; readonly stale: false; readonly error: null }>
  | Unpending<{ readonly status: "failed"; readonly value: Settled<T> | null; readonly stale: boolean; readonly error: E }>
) & {
  /** Load again with the same params; resolves when it settles. */
  reload(): Promise<void>;
};
/** `useRead` on a streaming action: `value` is the latest item, `result` the stream's return once `done`. */
export type StreamReadResource<T, R, E = LxError> = (
  | Unpending<{ readonly status: "idle"; readonly value: ReadonlyData<T> | null; readonly result: null; readonly stale: false; readonly error: null }>
  | { readonly status: "pending"; readonly pending: true; readonly value: ReadonlyData<T> | null; readonly result: null; readonly stale: boolean; readonly error: null }
  | { readonly status: "streaming"; readonly pending: true; readonly value: ReadonlyData<T>; readonly result: null; readonly stale: false; readonly error: null }
  | Unpending<{ readonly status: "done"; readonly value: ReadonlyData<T> | null; readonly result: Settled<R>; readonly stale: boolean; readonly error: null }>
  | Unpending<{ readonly status: "failed"; readonly value: ReadonlyData<T> | null; readonly result: null; readonly stale: boolean; readonly error: E }>
) & { reload(): Promise<void> };
/** Options of `useRead`: the payload (`params`, compared as JSON), and `enabled: false` to hold off loading. */
export type ReadOptions<P extends unknown[]> = { enabled?: boolean } & (P extends [] ? { params?: never } : [] extends P ? { params?: P[0] } : { params: P[0] } | { enabled: false; params?: never });
/** Reads a Logic action: calls it after the frame that declares it commits, and again when `params` change; a reload keeps `value` and sets `stale`. */
export declare function useRead<P extends [] | [unknown?], T, R, E = LxError>(action: ((...params: P) => Stream<T, R>) & ActionFailure<E> & ActionMark<"stream">, ...options: [] extends P ? [options?: ReadOptions<P>] : [options: ReadOptions<P>]): StreamReadResource<T, R, E>;
export declare function useRead<P extends [] | [unknown?], R, E = LxError>(action: ((...params: P) => Promise<R>) & ActionFailure<E> & ActionMark<"call">, ...options: [] extends P ? [options?: ReadOptions<P>] : [options: ReadOptions<P>]): ReadResource<R, E>;

/** How one `run` settled; an action that returns nothing succeeds with `value` `null`, as JSON carries it. */
export type ActionOutcome<R, E = LxError> = { readonly ok: true; readonly value: Settled<R> } | { readonly ok: false; readonly error: E };
/** `useAction` on a unary action; narrow on `status`. `pending`: the latest `run` is in flight. */
export type ActionResource<P extends unknown[], R, E = LxError> = (
  | Unpending<{ readonly status: "idle"; readonly value: null; readonly error: null }>
  | { readonly status: "pending"; readonly pending: true; readonly value: null; readonly error: null }
  | Unpending<{ readonly status: "done"; readonly value: Settled<R>; readonly error: null }>
  | Unpending<{ readonly status: "failed"; readonly value: null; readonly error: E }>
  | Unpending<{ readonly status: "canceled"; readonly value: null; readonly error: null }>
) & {
  /**
   * Calls the action, with `{ signal }` after the payload as an action takes it. Never rejects: resolves
   * `{ ok: true, value }`, or `{ ok: false, error }`: the action's error, which `error` also shows; or
   * `E_ABORT` when canceled, while `status` is `canceled` and `error` stays null; or `E_TIMEOUT`, a
   * failure, when the signal was an `AbortSignal.timeout`.
   * A press handler by itself. Unmounting cancels the call in flight; a call after it resolves `E_ABORT`.
   */
  run: Callable<P, Promise<ActionOutcome<R, E>>>;
  /** Cancels the call in flight: the action's `ActionContext` signal aborts, and `status` is `canceled`. */
  cancel(): void;
};
/** `useAction` on a streaming action: `value` is the latest item, `result` the return once `done`. */
export type StreamActionResource<P extends unknown[], T, R, E = LxError> = (
  | Unpending<{ readonly status: "idle"; readonly value: null; readonly result: null; readonly error: null }>
  | { readonly status: "pending"; readonly pending: true; readonly value: null; readonly result: null; readonly error: null }
  | { readonly status: "streaming"; readonly pending: true; readonly value: ReadonlyData<T>; readonly result: null; readonly error: null }
  | Unpending<{ readonly status: "done"; readonly value: ReadonlyData<T> | null; readonly result: Settled<R>; readonly error: null }>
  | Unpending<{ readonly status: "failed"; readonly value: ReadonlyData<T> | null; readonly result: null; readonly error: E }>
  | Unpending<{ readonly status: "canceled"; readonly value: ReadonlyData<T> | null; readonly result: null; readonly error: null }>
) & {
  /** Starts the stream, canceling one running; `{ signal }` after the payload as for `run` above. Never rejects: resolves with the return value, or the failure (`E_ABORT` when canceled). */
  run: Callable<P, Promise<ActionOutcome<R, E>>>;
  cancel(): void;
};
/**
 * One action run from handlers, with its state. On a stream, `onData` takes each item instead of
 * `value`, so the page does not render per item.
 */
export declare function useAction<P extends [] | [unknown?], T, R, E = LxError>(action: ((...params: P) => Stream<T, R>) & ActionFailure<E> & ActionMark<"stream">, options: { onData: (item: ReadonlyData<T>) => void }): WithoutValue<StreamActionResource<P, T, R, E>>;
export declare function useAction<P extends [] | [unknown?], T, R, E = LxError>(action: ((...params: P) => Stream<T, R>) & ActionFailure<E> & ActionMark<"stream">): StreamActionResource<P, T, R, E>;
export declare function useAction<P extends [] | [unknown?], R, E = LxError>(action: ((...params: P) => Promise<R>) & ActionFailure<E> & ActionMark<"call">): ActionResource<P, R, E>;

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
/**
 * Opens a two-way Logic channel after commit, and again when `params` change; unmounting closes it.
 * New `params` start a new session: from the render that passes them, `value` and `error` are `null`
 * until that session's own message or failure.
 */
export declare function useChannel<P, T, S, E = LxError>(action: ChannelAction<P, T, S, E>, ...options: ChannelDataOptions<P, T>): WithoutValue<ChannelResource<T, S, E>>;
export declare function useChannel<P, T, S, E = LxError>(action: ChannelAction<P, T, S, E>, ...options: ChannelOptions<P>): ChannelResource<T, S, E>;

/** When the host took the event, in epoch ms (the base of `Date.now()`). */
export interface TimeStamped { readonly timeStamp: number }
/** A press of a button or link. */
export interface ClickEvent extends TimeStamped {
  /** Modifier keys held: from the pointer, or the key that pressed it. `metaKey` is Command on Apple. */
  readonly shiftKey: boolean; readonly altKey: boolean; readonly metaKey: boolean; readonly ctrlKey: boolean;
  /**
   * The clicks in a row, as the web's `UIEvent.detail`: 1, then 2, 3… while each lands on the same element within
   * 300 ms and the tap slop of the one before. A key or assistive press is always 1.
   */
  readonly detail: number;
  /** What pressed it: a pointer, Enter or Space (`keyboard`), or a screen reader, switch access or automation's accessibility action (`assistive`). */
  readonly source: "touch" | "mouse" | "pen" | "keyboard" | "assistive";
  /** A `<text>` with an `id` beside or inside the control, under the pointer, and the UTF-16 offset into its shown text a caret there takes; absent for a key or assistive press. */
  readonly text?: { readonly id: string; readonly offset: number };
  /** Type only: a press handler is never an action whose required payload it would fill. */
  readonly [pressed]?: true;
}
/** Focus reaching or leaving an element. `focusVisible`: focus shows, as `focus-visible:` paints it (an editor always; a control when a key, switch or assistive tool moved it). */
export interface FocusChangeEvent extends TimeStamped {
  readonly focusVisible: boolean;
  /** The `id` of the element focus moved to (`onBlur`) or came from (`onFocus`), when the engine moved it straight between
   * two editors or two focus-tracked controls and that element has an `id`. Absent when a platform blurs one editor before
   * focusing the next (Tab on Apple), and across an editor and a control. */
  readonly relatedId?: string;
}
/** PageUp or PageDown on a paging grid: which page it asks for. */
export interface PageTurnEvent extends TimeStamped { readonly direction: "previous" | "next" }
/** Return in an editor: its text then. */
export interface SubmitEvent extends TimeStamped { readonly value: string }
/** A slider's thumb taken or let go. */
export interface PressChangeEvent extends TimeStamped { readonly pressed: boolean }
/** A `drag` element taken by a pointer. */
export interface DragStartEvent extends TimeStamped {}
/** A drag let go: the snap point it heads for and its speed in px per second. */
export interface DragEndEvent extends TimeStamped { readonly index: number; readonly velocity: number }
/** A child of an `onReorder` element dropped at another place: its place before (`fromIndex`) and the place it asks for (`toIndex`), both among the children as they were (on a `<List>`, among its items). */
export interface ReorderEvent extends TimeStamped { readonly fromIndex: number; readonly toIndex: number }
/** Why a player stopped: a framework `code` with its `reason`; `recoverable` errors resume with `retry()`. */
export type VideoError = LxError<VideoErrorCode, never> & { readonly reason?: VideoErrorReason; readonly recoverable: boolean };
/** The framework error codes a player's `VideoError` carries. */
export type VideoErrorCode = "E_INVALID_ARG" | "E_PERMISSION_DENIED" | "E_NETWORK" | "E_NOT_FOUND" | "E_NOT_SUPPORTED" | "E_INVALID_DATA" | "E_QUOTA";
/** `sourceInvalid` (E_INVALID_ARG), `sourceNotGranted` (E_PERMISSION_DENIED), `videoSessionLimit` (E_QUOTA), `videoDecodeFailed` (E_INVALID_DATA); the rest are E_NOT_SUPPORTED. */
export type VideoErrorReason = "sourceInvalid" | "sourceNotGranted" | "videoFormatUnsupported" | "videoDecodeFailed" | "videoDecoderMissing" | "videoPlayerMissing" | "videoSeekUnsupported" | "videoSessionLimit";
/** Why an `<image>` did not load: a framework `code` with its `reason`. A changed `retryKey` loads it again. */
export type ImageError = LxError<ImageErrorCode, never> & { readonly reason?: ImageErrorReason };
/** The framework error codes an `<image>`'s `ImageError` carries. */
export type ImageErrorCode = "E_INVALID_ARG" | "E_NOT_FOUND" | "E_NETWORK" | "E_QUOTA" | "E_NOT_SUPPORTED" | "E_INVALID_DATA";
/** `sourceInvalid` (E_INVALID_ARG: refused or unresolvable), `imageTooLarge` (E_QUOTA), `imageFormatUnsupported` (E_NOT_SUPPORTED; `message` names the formats it takes), `imageDecodeFailed` (E_INVALID_DATA). */
export type ImageErrorReason = "sourceInvalid" | "imageTooLarge" | "imageFormatUnsupported" | "imageDecodeFailed";
/** An `<image>`'s picture loaded. */
export interface ImageLoadEvent extends TimeStamped {}
/** An `<image>`'s picture failed to load: `error` says why. */
export interface ImageErrorEvent extends TimeStamped { readonly error: ImageError }
/** Why a `<webview>` did not load or stopped: a framework `code` with its `reason`; `message` says what to do. `recoverable`: another try, `reload()`, can help. */
export type WebViewError = LxError<WebViewErrorCode, never> & { readonly reason?: WebViewErrorReason; readonly recoverable: boolean };
/** The framework error codes a `<webview>`'s `WebViewError` carries. */
export type WebViewErrorCode = "E_INVALID_ARG" | "E_PERMISSION_DENIED" | "E_NETWORK" | "E_INVALID_STATE" | "E_NOT_SUPPORTED" | "E_QUOTA";
/** `sourceInvalid` (E_INVALID_ARG), `sourceNotGranted` (E_PERMISSION_DENIED for a host outside the granted domains or a native source used twice or on another page), `sourceIsDownload` and `sourceOpensApp` (E_NOT_SUPPORTED: the address answers with a file, or leads to another app), `webviewCrashed` (E_INVALID_STATE), `webviewUnsupported` (E_NOT_SUPPORTED), `messageBacklogFull` (E_QUOTA: past the queued-message limit, the oldest dropped). */
export type WebViewErrorReason = "sourceInvalid" | "sourceNotGranted" | "sourceIsDownload" | "sourceOpensApp" | "webviewCrashed" | "webviewUnsupported" | "messageBacklogFull";
/** What a `<webview>` reports: a load that failed, a page that stopped (both also in `webView.error`), or messages lost to `messageBacklogFull`, which leaves the page as it is. */
export interface WebViewErrorEvent extends TimeStamped { readonly error: WebViewError }
/** A top-level document finished loading; an in-page navigation reports too. */
export interface WebViewLoadEvent extends TimeStamped { readonly url: string; readonly title: string }
/** `data` is what the page passed to `window.lingxia.postMessage`; the host fills `origin` ("lxapp" for a packaged or `lx://` file). */
export interface WebViewMessageEvent extends TimeStamped { readonly data: unknown; readonly origin: string }
/** A navigation the host canceled: an address outside the hosts granted to the lxapp, or a scheme other than https. */
export interface WebViewBlockedEvent extends TimeStamped { readonly url: string }
/**
 * What the box of a `<webview>` shows. `idle`: no `<webview>` shows this handle. `pending`: nothing on screen yet: the
 * first document is on its way, or another try after `failed`. `done`: a document is on screen, also while it goes on to another. `failed`: the box is
 * empty, `error` says why. `closed` means what native code showed here has ended.
 * The box stays empty until `src` changes. Check the action that supplied `src` for the outcome.
 */
export type WebViewStatus = "idle" | "pending" | "done" | "failed" | "closed";
/** A page's embedded web document; narrow on `status`. Pass it as `webView` to each `<webview>` that shows it (for example an inline card and an open `<dialog>` or sheet), so moving between them keeps one live document without reloading. */
export type WebView = (
  | { readonly status: Exclude<WebViewStatus, "failed">; readonly error: null }
  | { readonly status: "failed"; readonly error: WebViewError }
) & {
  /** A top-level load is under way, the first or a later one. */
  readonly loading: boolean;
  /** Host name of the document on screen, ASCII, no port; `''` for a packaged file and while it is not known. */
  readonly host: string;
  /** The document has an earlier page to go back to. */
  readonly canGoBack: boolean;
  /** Address of the document on screen; `''` while the box is empty, and always for a web flow. */
  readonly url: string;
  /** Title of the document on screen; `''` as for `url`. */
  readonly title: string;
  /** Shown full screen: the page draws it in an open `<dialog>` holding a `<webview>` of this handle; without one, the bare page fills the window. */
  readonly fullscreen: boolean;
  /** Loads again what failed, or the current page. Never sends a form again: the page that answered one is loaded by its address, which may show something else, and a form that failed is gone back to. After `sourceOpensApp` it opens that app again. Rejects `E_INVALID_STATE` while `idle` or `closed`. */
  reload(): Promise<void>;
  /** One page back inside the document; after a failed load, the page before it. Does nothing when `canGoBack` is false. */
  goBack(): Promise<void>;
  /** One `<webview>` at a time; Back or `exitFullscreen()` leaves. */
  requestFullscreen(): Promise<void>;
  exitFullscreen(): Promise<void>;
};
/** A web document this page owns, for one or more `<webview webView>` to show. */
export declare function useWebView(): WebView;
/** A video's length and picture size. `duration` is null only for a live stream. Before the first picture, `videoWidth` and `videoHeight` are both 0. */
export interface VideoMetadata { readonly duration: number | null; readonly videoWidth: number; readonly videoHeight: number; readonly live: boolean }
/** A video's metadata became known. */
export interface LoadedMetadataEvent extends VideoMetadata, TimeStamped {}
/** A playback step with nothing more to tell: `onPlay`, `onPlaying`, `onWaiting` and `onEnded` hear it. */
export interface VideoEvent extends TimeStamped {}
/** The playback position, in seconds as `currentTime`: `onTimeUpdate` and `onSeeked` hear it. */
export interface VideoTimeEvent extends TimeStamped { readonly currentTime: number }
/** The playback speed changed. */
export interface RateChangeEvent extends TimeStamped { readonly playbackRate: number }
/** The volume or mute changed. */
export interface VolumeChangeEvent extends TimeStamped { readonly volume: number; readonly muted: boolean }
/** A `<video>` or `<webview>` entered or left full screen. */
export interface FullscreenChangeEvent extends TimeStamped { readonly fullscreen: boolean }
/** A player failed to load or play: `error` says why, as `player.error` then holds. */
export interface VideoErrorEvent extends TimeStamped { readonly error: VideoError }
/** One quality of a `sources` video: `label` is what `setQuality` and `quality` name. */
export interface VideoSource { readonly src: string; readonly label: string }
/** A `<video>`'s source as a forwarding component takes it: spread it whole onto the `<video>`. */
export type VideoSourceProps = { src: string; sources?: never } | { sources: readonly VideoSource[]; src?: never } | { src?: never; sources?: never };
/** `quality` is the label now on screen; `auto` while the player picks it. */
export interface VideoQualityChangeEvent extends TimeStamped { readonly quality: string; readonly auto: boolean }
/** A player paused: by the person (`user`), by `pause()` (`api`), or or by the system: the page hidden or parked, an interruption, another player taking its place. */
export interface VideoPauseEvent extends TimeStamped { readonly reason: "user" | "api" | "hidden" | "interrupted" | "replaced" | "parked" }
/** A page's player: pass it as `player` to each `<video>` that shows it. Reading a field re-renders on its change. */
export interface Video {
  readonly paused: boolean;
  /** It stands at its end, where `play()` starts it over. A seek away makes it false. Never true with `loop`. */
  readonly ended: boolean;
  readonly buffering: boolean;
  /** A seek is on its way, from the call until it lands or ends without landing. `currentTime` already reads its target. */
  readonly seeking: boolean;
  readonly loadState: "empty" | "metadata" | "ready";
  /** Playback position in seconds. */
  readonly currentTime: number;
  /** Length in seconds, or null for a live stream or while the length is unknown. Read `live` to tell which. */
  readonly duration: number | null;
  /** True for a live stream, whose `duration` is null. False until the player knows, and again once the stream has ended and has a length. */
  readonly live: boolean;
  /** False once the player knows this video cannot seek; `seek` then rejects. Stays so through an error or a return into view. True again with a new source or `retry()`, until the player knows. */
  readonly canSeek: boolean;
  /** Seconds ready past `currentTime`. */
  readonly bufferedAhead: number;
  readonly videoWidth: number; readonly videoHeight: number;
  readonly playbackRate: number; readonly volume: number; readonly muted: boolean;
  /** `"auto"` or the label chosen with `setQuality`; `qualities` are the labels to choose from. `"auto"` adapts but never past the smallest rendition that fills the picture (on HarmonyOS the system player chooses); a chosen label is not capped. */
  readonly quality: string; readonly qualities: readonly string[];
  readonly error: VideoError | null;
  /** Shown full screen: the page draws it in an open dialog holding a `<video>` of this player; without one, the bare picture fills the window. */
  readonly fullscreen: boolean;
  /** Plays on from where it is; at the end, from the start again, without an `onSeeked`. Resolves once asked; `onPlaying` tells when it moves. */
  play(): Promise<void>;
  pause(): Promise<void>;
  /** In seconds, the unit of `currentTime`; below 0 it goes to the start. Resolves once asked, even before the video opens or if a later seek replaces it. `onSeeked` tells when it has landed. Rejects with `E_NOT_SUPPORTED` (`videoSeekUnsupported`) when `canSeek` is false, including all live streams on HarmonyOS. On a failed video it rejects with `player.error`; call `retry()` first. */
  seek(seconds: number): Promise<void>;
  setMuted(muted: boolean): Promise<void>; setVolume(volume: number): Promise<void>; setPlaybackRate(rate: number): Promise<void>;
  /** Switches at a keyframe without a restart; resolves once asked, `onQualityChange` fires when on screen. */
  setQuality(quality: string): Promise<void>;
  retry(): Promise<void>;
  /** One player at a time; back or `exitFullscreen()` leaves. */
  requestFullscreen(): Promise<void>; exitFullscreen(): Promise<void>;
}
/**
 * A player this page owns, for one or more `<video player>` to show. With no `<video>` showing it, a
 * command rejects `E_NOT_SUPPORTED` (`videoPlayerMissing`); once the calling component unmounts, a
 * command does nothing and rejects `E_ABORT`. A media key no `useKeyCommand` binds drives the player
 * full screen, else one playing with sound, else the last that did: play/pause (from the start once
 * ended), play, pause, stop pauses, fast forward and rewind seek 10 s and repeat while held, not in a video that cannot seek. A video
 * takes it only while its page shows and its box is in view; otherwise the key goes to the `lx.audio`
 * player that last sounded. With none of these, the key stays the system's.
 */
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
/** This lxapp's tab root pages; any string before the project's registry is generated. */
export type LinkTabName = keyof LxAppPages extends never ? string : keyof LxAppTabs & string;
/** The params page `N` takes, as its Logic declares them. */
export type LinkParams<N> = N extends keyof LxAppPageTypes
  ? LxAppPageTypes[N] extends { readonly __lxPage: { readonly params: infer T } } ? Readonly<T> : Readonly<Record<string, unknown>>
  : Readonly<Record<string, unknown>>;

/** A request for an element's menu: a long press, a secondary click, or the Menu key. */
export interface ContextMenuEvent extends TimeStamped {
  /** The point in px from the top-left of the element's content box; the element's center from the keyboard. */
  readonly x: number; readonly y: number;
  /** The same point on the page, which never scrolls (only a `<scroll>` does), so it is also the web's `clientX`/`clientY`. */
  readonly pageX: number; readonly pageY: number;
  /** What asked: a long press (`touch`), a secondary click (`mouse`), or the Menu key (`keyboard`). */
  readonly source: "touch" | "mouse" | "keyboard";
}

/**
 * Where a pointer is over an `onPointer` element: px from the top-left of its content box
 * (`width` x `height`), not clamped to it and not mirrored in a right-to-left layout. `hover` and
 * `leave` come from a mouse with no button down; `cancel` when a scroll, a pinch or a long press for a
 * menu takes the gesture. With `pointerHold`, `hold` comes at the down point once the pointer rests
 * for the system's long-press time; then `move`s and an `up` without `taps`, or `cancel`.
 * An element hears one pointer at a time; with `multiPointer` it hears every finger on it.
 */
export interface PointerInputEvent extends TimeStamped {
  readonly phase: "down" | "move" | "up" | "hold" | "cancel" | "hover" | "leave";
  /**
   * Which pointer, from its `down` to its `up` or `cancel`: 0 to 9, the lowest number free on the
   * page when it went down. 0 for `hover` and `leave`.
   */
  readonly pointerId: number;
  readonly x: number; readonly y: number; readonly width: number; readonly height: number;
  /**
   * The point on the page, which never scrolls (only a `<scroll>` does), so it is also the web's
   * `clientX`/`clientY`. It stays put while the element moves under the pointer, so drag a resize handle by it.
   */
  readonly pageX: number; readonly pageY: number;
  /** As the web's: a hovering pen reports `pen`; the mouse reports only while a button is down, or on hover. */
  readonly pointerType: "touch" | "mouse" | "pen";
  /** The mouse button. Touch, pen, hover and leave always report `primary`. */
  readonly button: "primary" | "middle";
  /** Pen only: its pressure in `[0, 1]`. */
  readonly pressure?: number;
  /**
   * On `up` after a tap (no movement past the slop, no long press): 1, or 2 for a second tap at
   * the same place within 300 ms; a third starts again at 1.
   */
  readonly taps?: number;
  /** On `up` after a drag: the release speed in px per second, when it was moving. */
  readonly velocityX?: number;
  readonly velocityY?: number;
  /** Modifier keys held. `metaKey` is Command on Apple. */
  readonly shiftKey: boolean; readonly altKey: boolean; readonly metaKey: boolean; readonly ctrlKey: boolean;
  /**
   * On `move`, when the page fell behind: every position since the previous event, oldest first,
   * this one last; at most 64. Draw through them for smooth ink.
   */
  readonly samples?: readonly PointerSample[];
}
/** One position of a coalesced `move`. */
export interface PointerSample extends TimeStamped {
  readonly x: number; readonly y: number; readonly pageX: number; readonly pageY: number;
  readonly pressure?: number;
}
/**
 * A zoom gesture on an `onPinch` element: two or more fingers, a trackpad pinch, Ctrl + wheel
 * (Cmd + wheel on Apple), the `+` and `-` keys, or a screen reader's zoom actions. Every source
 * sends `start`, any number of `move`, then `end` or `cancel`. Positions are px in the
 * element's content box.
 */
export interface PinchEvent extends TimeStamped {
  readonly phase: "start" | "move" | "end" | "cancel";
  /** The center: the middle of the fingers, the cursor, or the element's center from a key. */
  readonly x: number; readonly y: number; readonly width: number; readonly height: number;
  /** The center on the page, as `PointerInputEvent`'s. */
  readonly pageX: number; readonly pageY: number;
  /**
   * The factor since the previous event of this gesture: multiply a zoom by it. Nothing is lost,
   * so the product over a gesture is the fingers' last spread over their spread when the second
   * landed. Above 1 zooms in: fingers apart, the wheel away from the user, `+`. 1 on `start`,
   * `end` and `cancel`.
   */
  readonly scale: number;
  /**
   * How far the center moved since the previous event, in px, positive toward the bottom
   * and the right: add it to a pan. 0 on `start`, `end` and `cancel`.
   */
  readonly panX: number; readonly panY: number;
  /** What zooms: fingers (`touch`), a trackpad pinch, Ctrl + wheel (`mouse`), or keys and a screen reader (`keyboard`). */
  readonly source: "touch" | "trackpad" | "mouse" | "keyboard";
  /** On `end` after fingers: the center's release speed in px per second, when it was moving. */
  readonly velocityX?: number;
  readonly velocityY?: number;
}
/** A mouse wheel or a trackpad's two-finger scroll over an `onWheel` element. */
export interface WheelInputEvent extends TimeStamped {
  /** `end` comes after the glide, or shortly after the fingers lift or the last notch. */
  readonly phase: "start" | "move" | "end";
  /** The pointer, in px from the top-left of the content box, and on the page. */
  readonly x: number; readonly y: number; readonly width: number; readonly height: number;
  readonly pageX: number; readonly pageY: number;
  /**
   * How far a scroll would move, in px, as the web's `deltaX`/`deltaY`: positive toward the bottom and
   * the right, so content panned by the wheel moves by minus it. The system's scroll direction is
   * already applied and never mirrored. A wheel notch is 48. Shift turns a plain wheel sideways. 0 on an
   * axis `pointerAxis` does not keep.
   */
  readonly deltaX: number; readonly deltaY: number;
  /** The glide after the fingers lift, where the platform tells it apart. */
  readonly momentum: boolean;
  /** Modifier keys held. `metaKey` is Command on Apple. */
  readonly shiftKey: boolean; readonly altKey: boolean; readonly metaKey: boolean; readonly ctrlKey: boolean;
}
/**
 * One step of an `onAdjust` element: an arrow key on its axis, or a screen reader's adjust. The
 * element is a keyboard stop when it also gives `aria-valuenow`, the value its steps change.
 */
export interface AdjustEvent extends TimeStamped { readonly direction: "increment" | "decrement" }
/** A mouse, stylus or trackpad pointer entered an element's box. */
export interface PointerEnterEvent extends TimeStamped {}
/** That pointer left the element's box. */
export interface PointerLeaveEvent extends TimeStamped {}
/**
 * An editor's `keys`: the keys it hands to the page first while it keeps the caret. Only the keys listed
 * go to the page. Unless the handler calls `event.preventDefault()`, a listed key does exactly what it does when
 * it is not listed: the caret moves, Tab moves on, Escape closes the topmost overlay, a chord goes on to
 * `useKeyCommand`. Read cells in the handler, not values from the render: several keys can arrive before one
 * render. What is typed behind a listed key waits for the frame its handler makes and goes to the field that has
 * focus then, one the handler just built included. A held key repeats. An input method that
 * composes has its keys first, Return among them. `Backspace`, `Delete`, `ArrowLeft` and `ArrowRight` are heard only at the edge of the text (`EdgeKeyName`),
 * deletes by word or line as `Backspace` and `Delete`; elsewhere the field acts by itself. `Mod` is Cmd on Apple
 * and Ctrl elsewhere, `Alt` is Option on Apple. Undo and redo are no keys: `onUndo` and `onRedo` hear them from
 * everywhere. A listed `Enter` hears Return from every keyboard, whatever its label, before the field breaks
 * the line or calls `onSubmit`. One an input method uses to end a word is not heard; one it
 * lets pass is heard once the word is in the text.
 */
export type EditorKeyName = EditingKeyName | KeyChordName;
/**
 * A key an editor's `keys` take besides every `useKeyCommand` chord. Left out, Shift+Enter breaks a
 * line in a `<textarea>` even when `Enter` is listed: list it only to take it.
 */
export type EditingKeyName =
  | "ArrowUp" | "ArrowDown" | "ArrowLeft" | "ArrowRight" | "Shift+ArrowUp" | "Shift+ArrowDown"
  | "Enter" | "Shift+Enter" | "Escape" | "Home" | "End" | "PageUp" | "PageDown"
  | "Backspace" | "Delete" | "Tab" | "Shift+Tab" | `Mod+Shift+${Exclude<KeyLetter, "Z">}`;
/** A letter key, as a chord names it. */
export type KeyLetter =
  | "A" | "B" | "C" | "D" | "E" | "F" | "G" | "H" | "I" | "J" | "K" | "L" | "M" | "N" | "O" | "P" | "Q"
  | "R" | "S" | "T" | "U" | "V" | "W" | "X" | "Y" | "Z";
/** The arrow chords an editor's `keys` and `useKeyCommand` take: `Mod+Shift+` or `Alt+` with Up or Down. */
export type ArrowChord = "Mod+Shift+ArrowUp" | "Mod+Shift+ArrowDown" | "Alt+ArrowUp" | "Alt+ArrowDown";
/** A plain arrow `useKeyCommand` takes, a viewer's previous and next: only when nothing focused uses it. In an editor, list it in `keys`, where it is heard at the edge. */
export type PlainArrowKey = "ArrowLeft" | "ArrowRight";
/** A key an editor's `keys` lists, before the editor handles it. */
export interface EditorKeyEvent extends CancelableEvent {
  readonly key: EditorKeyName;
  /** The selection when the key arrived, UTF-16 offsets. */
  readonly selection: { readonly start: number; readonly end: number };
  /**
   * The field has nothing left for this key: `start` leads to what is before it in reading order, `end` to what is
   * after. For ArrowUp and ArrowDown, with Shift too, that is the first and the last line as drawn.
   */
  readonly edge?: "start" | "end";
}
/** Heard only where the field has nothing left for the key, so `edge` is always there. */
export type EdgeKeyName = "Backspace" | "Delete" | "ArrowLeft" | "ArrowRight";
/** An `EdgeKeyName` in an editor's `keys`: nothing is selected, and unprevented it does nothing. */
export interface EditorEdgeKeyEvent extends EditorKeyEvent { readonly edge: "start" | "end" }
/** A physical key a focused editor can take until release. */
export type HeldKeyName = "Space";
/** A held key starts once and ends once, even if the field loses focus first. */
export interface HeldKeyEvent extends TimeStamped {
  readonly key: HeldKeyName;
  /** True on press and false on release or interruption. */
  readonly held: boolean;
}
/** An editor's handlers for physical keys that never repeat or insert text. */
export type HeldKeys = { [K in HeldKeyName]?: (event: HeldKeyEvent) => void };
/** An editor's `keys`: a handler per key it hears before the editor. */
export type EditorKeys = {
  [K in EditorKeyName]?: (event: K extends EdgeKeyName ? EditorEdgeKeyEvent : EditorKeyEvent) => void;
};
/**
 * An element's laid-out content box, inside its padding and border, in px, and the widths
 * its content would take at its narrowest (`minContentWidth`: every line broken, as CSS
 * `min-content`) and with no line broken (`maxContentWidth`, as `max-content`). `truncated`:
 * the text it lays out (a `<text>`, a `<button>`'s label) shows less than all of itself, cut with an
 * ellipsis or at its `line-clamp`; show the whole text another way (a hint) only then.
 */
export interface BoxSize {
  readonly width: number; readonly height: number;
  readonly minContentWidth: number; readonly maxContentWidth: number;
  readonly truncated: boolean;
}
/** An element laid out anew: its content box, as `BoxSize`. */
export interface LayoutEvent extends BoxSize, TimeStamped {}
/** A box in px: a caret, a selection line, the host's capsule. */
export interface Rect { readonly x: number; readonly y: number; readonly width: number; readonly height: number }
/**
 * An editor's selection: UTF-16 offsets into its value (`start <= end`; equal for a caret), and where
 * it shows, in page px: `caret` (null while scrolled out of view) and a rect per selected line.
 * `line` is the laid-out line the caret is on, from 0, of `lineCount` (wrapped lines count); both are absent while the editor is scrolled out.
 * Offsets count hidden shorthand; `caret`, `rects`, `line` and `lineCount` describe what is drawn,
 * after the shorthand this selection reveals.
 */
export interface EditorSelection {
  readonly start: number; readonly end: number;
  readonly caret: Rect | null; readonly rects: readonly Rect[];
  readonly line?: number; readonly lineCount?: number;
}
/** An editor's caret or selection moved, or where it shows changed. */
export interface SelectionChangeEvent extends EditorSelection, TimeStamped {}
/**
 * A scroll or list reached (`at: true`) or left an edge. Fires once per change, and on mount with the
 * edges its content starts at: both when the content fits. `reason` is `scroll` only for a change
 * the reader's scrolling made: a drag, wheel, keys, a fling, a snap settling after them, a reveal of
 * the focus they moved by key or assistive tech, and a test's scroll. Anything else is `layout`: the
 * mount, content that changed (also an edge reported again under a scroll still at it, at most once a
 * frame), and the page's own scrolling (`anchor`, `scrollToIndex`, a reveal it asked for).
 */
export interface ScrollEdgeEvent extends TimeStamped { readonly edge: "start" | "end"; readonly at: boolean; readonly reason: "scroll" | "layout" }
/**
 * An event whose default the handler may prevent. Call `preventDefault()` while the handler runs,
 * before any `await`: a later call is too late (dev builds warn). The handler returns nothing.
 */
export interface CancelableEvent extends TimeStamped {
  readonly defaultPrevented: boolean;
  preventDefault(): void;
}
/**
 * A request to close a dialog or popover; `preventDefault()` keeps it open. `reason`: `escape`
 * (Escape, or Left out of a submenu), `back` (Android back), `dismiss` (a screen reader's dismiss),
 * `backdrop` (a dialog's backdrop tapped, with `closedBy="any"`), `outside` (a tap outside an auto
 * popover), `drag` (a sheet dragged off screen).
 */
export interface CloseRequestEvent extends CancelableEvent {
  readonly reason: "escape" | "back" | "dismiss" | "backdrop" | "outside" | "drag";
}
/**
 * A paste into an editor, before anything is inserted. `files` are a pasted picture or copied files,
 * as copies in the lxapp's temp storage; `omitted` names a flavor the platform left out (too large,
 * or files it could not copy). A picture that comes with text is pasted as the text.
 * Text over 64 KiB is for the handler alone: the field does not insert it.
 */
export interface PasteEvent extends CancelableEvent {
  /** `''` when the source gave only `html` or files. */
  readonly text: string;
  readonly html?: string;
  readonly files: readonly PastedFile[];
  /** With `"text"` (over 2 MiB), `text` is `''`; not prevented, nothing is inserted and the selection stays. */
  readonly omitted: readonly ("text" | "html" | "files")[];
  /** The UTF-16 range the paste replaces. */
  readonly selection: { readonly start: number; readonly end: number };
  /** "Paste as plain text" or "Paste and Match Style": no `html`. */
  readonly plain: boolean;
}
/** A command a text field hears before it acts: from a key, a menu, the selection bar or a gesture. */
export interface EditorCommandEvent extends CancelableEvent {
  /** The selection when the command arrived, UTF-16 offsets. */
  readonly selection: { readonly start: number; readonly end: number };
}
/** A pasted or dropped file: an `lx://temp/…` copy (read it with `lx.fs`, upload it by path; copy it into userdata to keep it), its MIME type (`application/octet-stream` when unknown), its original name, and its size in bytes. */
export interface PastedFile { readonly path: string; readonly type: string; readonly name?: string; readonly size: number }
/** Files dropped on an `onDrop` element; `omitted` holds `"files"` when some could not be copied (over 64, too large for temp storage, a folder). */
export interface DropEvent extends TimeStamped { readonly files: readonly PastedFile[]; readonly omitted: readonly "files"[] }
/** A file drag entered an `onDrop` element (`over: true`) or left it, by moving off or by dropping. */
export interface DropOverEvent extends TimeStamped { readonly over: boolean }
/** A child on screen: `top` is its start edge from the viewport's, `ratio` the share of it shown. */
export interface VisibleItem { readonly id: string; readonly index?: number; readonly ratio: number; readonly top: number }
/** The children on screen in order; `current` is the last that reached the top, else the first. */
export interface VisibleChangeEvent extends TimeStamped { readonly items: readonly VisibleItem[]; readonly current?: string }
/** The wall clock in epoch ms, floored to the `second` or `minute`. The page re-renders when it steps, only while shown; a test's pinned `now` holds it. */
export declare function useNow(granularity: "second" | "minute"): number;
/**
 * A one-shot timer the component owns. Time counts only while the page shows; the timer goes
 * with its component. Content a person must read or act on goes with `closeAfterMs`, not a timer.
 */
export interface Timer {
  /**
   * From a handler: run `fn` once, `ms` from now (0 to ten minutes), replacing what this timer had
   * pending. From a timer callback the wait is at least 100 ms. Throws `VIEW_RENDER` in render.
   */
  after(ms: number, fn?: () => void): void;
  /** From a handler: drop what is pending; nothing happens if nothing is. */
  cancel(): void;
  /** True from `after` until it fires or is canceled; read in render, the component re-renders on change. */
  readonly running: boolean;
}
/** A one-shot timer this component owns. */
export declare function useTimer(): Timer;
/**
 * Calls `fn` every `ms` (100 to ten minutes) while the component is rendered, the page shows and
 * `enabled` is not false; the latest render's `fn`, first one interval after it starts. A new `ms`
 * or `enabled` turning true restarts the wait. Repetition faster than 100 ms is motion.
 */
export declare function useEvery(ms: number, callback: () => void, options?: { enabled?: boolean }): void;
/**
 * An `AbortSignal` that aborts when the component unmounts; the same signal on every render, a fresh
 * one when it mounts again. Its `reason` is an `LxError` with `code` `E_ABORT` and `name` `AbortError`,
 * so `isLxError(e, 'E_ABORT')` covers it as every cancel. Pass it to the work a handler starts.
 */
export declare function useAbortSignal(): AbortSignal;

declare global {
  // The WHATWG pair, declared as the DOM library does so a project that also loads it still compiles.
  interface Event { readonly type: string }
  interface EventListener { (evt: Event): void }
  interface EventListenerObject { handleEvent(object: Event): void }
  interface AddEventListenerOptions { once?: boolean; signal?: AbortSignal }
  interface AbortSignalEventMap { "abort": Event }
  /**
   * Tells work to stop. Without a reason, `abort()` gives an `Error` named `AbortError`.
   * `AbortSignal.timeout(ms)` aborts with a `TimeoutError` after `ms` of the page's shown time, not
   * wall time as on the web: it waits while the page is hidden, takes at most ten minutes and holds a
   * timer slot until it fires. An abort listener that throws fails like a handler.
   */
  interface AbortSignal {
    readonly aborted: boolean;
    onabort: ((this: AbortSignal, ev: Event) => any) | null;
    readonly reason: any;
    throwIfAborted(): void;
    addEventListener<K extends keyof AbortSignalEventMap>(type: K, listener: (this: AbortSignal, ev: AbortSignalEventMap[K]) => any, options?: AddEventListenerOptions): void;
    addEventListener(type: string, listener: EventListener | EventListenerObject, options?: AddEventListenerOptions): void;
    removeEventListener<K extends keyof AbortSignalEventMap>(type: K, listener: (this: AbortSignal, ev: AbortSignalEventMap[K]) => any): void;
    removeEventListener(type: string, listener: EventListener | EventListenerObject): void;
  }
  var AbortSignal: {
    prototype: AbortSignal;
    new(): AbortSignal;
    abort(reason?: any): AbortSignal;
    any(signals: AbortSignal[]): AbortSignal;
    timeout(milliseconds: number): AbortSignal;
  };
  interface AbortController {
    readonly signal: AbortSignal;
    abort(reason?: any): void;
  }
  var AbortController: {
    prototype: AbortController;
    new(): AbortController;
  };
}
/**
 * From a handler: scrolls the element with this `id` into view inside its `<scroll>`s, once the
 * render the handler causes is on screen. A `<List>` row that is not rendered has no element; use
 * the list's `anchor`.
 */
export declare function reveal(id: string, options?: { block?: 'nearest' | 'start' }): void;
/**
 * In a handler: a haptic pulse, by default the selection tick for a value that snapped (a segment
 * chosen, a detent, a swipe that came to rest). It plays with the frame the handler's `useLocal`
 * change causes, or right after a handler that changed nothing. A call after an `await` or from a
 * timer plays nothing (a dev build warns); a pulse after a result is Logic's `lx.device.haptics()`,
 * reached through an action. A device or host without haptics ignores it.
 */
export declare function haptics(kind?: HapticKind): void;
/** What `copy` puts on the clipboard: `text` for every app, `html` for those that take formatting. */
export interface ClipboardContent { readonly text: string; readonly html?: string }
/**
 * Puts text on the system clipboard, with `html` for apps that take formatting, up to 2 MiB each; settles
 * once it is there. From a handler; in `onCopy` and `onCut`, call it before the first `await`. Rejects with
 * `E_INVALID_ARG` when both are empty, `E_QUOTA` over the limit and `E_INTERNAL` when the system refuses.
 * `lx.clipboard` is what Logic calls. `copy` is the page's own, and mocks of `lx.clipboard` do not see it.
 */
export declare function copy(content: string | ClipboardContent): Promise<void>;

/** What the person did to leave: Back, or Home. */
export type LeaveReason = "back" | "home";
/** A `useConfirmLeave` guard: which leave is waiting for an answer, and the calls that answer it. */
export interface LeaveGuard {
  readonly leaving: LeaveReason | null; readonly error: LxError | null;
  /** Lets the waiting leave go on. */
  leave(): void;
  /** Keeps the page: the waiting leave is dropped. */
  stay(): void;
  /** Asks as Back or Home would, from the page's own control. */
  request(reason: LeaveReason): void;
}
/**
 * While `enabled` (by default), Back and Home ask before leaving: `leaving` names which, `leave()`
 * lets it go on and `stay()` keeps the page. Nested guards answer newest first.
 */
export declare function useConfirmLeave(options?: { enabled?: boolean }): LeaveGuard;

/** Logical edge insets, px. `inlineStart`/`inlineEnd` mirror `left`/`right` in LTR and flip in RTL. */
export interface Edges {
  readonly top: number;
  readonly right: number;
  readonly bottom: number;
  readonly left: number;
  readonly inlineStart: number;
  readonly inlineEnd: number;
}

/** Physical display hinge/crease intersecting the page, in page px. */
export interface HingeRect extends Rect {
  readonly orientation: "vertical" | "horizontal";
  readonly posture: "flat" | "half-opened";
}

/** Edges on which a direct child of `<page>` extends to the physical screen edge beneath bars and cutouts. */
export type BleedEdge = boolean | "top" | "bottom" | "horizontal";

/** Overrides `env.sizeClass` and `regular:` class matching for its subtree (used by `<ListDetail>` / `<Split>`); `"page"` ends any outer scope, so the subtree reads the page's own. */
export declare function SizeClassScope(props: { value: "compact" | "regular" | "page"; key?: string | number; children?: JSX.Element | null | false }): JSX.Element;

/** While `enabled` (by default), Back calls `onBack` instead of leaving; the newest handler wins, and Home is never caught. */
export declare function useBackHandler(onBack: () => void, options?: { enabled?: boolean }): void;

/** A digit key: a keyboard's top row or numpad, or a remote's number pad. */
export type KeyDigit = "0" | "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9";
/** The ten digit keys, to bind all of them in one `useKeyCommand`. */
export declare const DIGIT_KEYS: readonly KeyDigit[];
/** A key `useKeyCommand` binds after `Mod+`; A, C, V, X and Y stay with editing, and Z binds as undo and redo alone. */
export type KeyCommandKey =
  | "Enter" | "B" | "D" | "E" | "F" | "G" | "H" | "I" | "J" | "K" | "L" | "M" | "N" | "O" | "P" | "Q" | "R" | "S" | "T" | "U" | "W"
  | KeyDigit | "/" | "," | ".";
/**
 * A chord `useKeyCommand` binds and an editor's `keys` may list: `Mod` is ⌘ on Apple and Ctrl elsewhere,
 * `Alt` is ⌥ on Apple; with Shift, C and V bind too (plain ⌘C and ⌘V stay with editing).
 */
export type KeyChordName = `Mod+${KeyCommandKey}` | `Mod+Shift+${KeyCommandKey | "C" | "V"}` | ArrowChord;
/** A TV remote's color, channel, info, guide or subtitle key. Android and HarmonyOS deliver them; Windows only ChannelUp and ChannelDown. */
export type RemoteKeyName =
  | "ColorF0Red" | "ColorF1Green" | "ColorF2Yellow" | "ColorF3Blue"
  | "ChannelUp" | "ChannelDown" | "Info" | "Guide" | "Subtitle";
/**
 * A media key, from a remote, a keyboard or a wired headset button, while the page is in front.
 * Android, HarmonyOS and Windows deliver them; Apple platforms give media keys only to a Now Playing
 * session, so a binding there never runs. A wired headset's button is `MediaPlayPause` only where the
 * page binds it.
 */
export type MediaKeyName =
  | "MediaPlayPause" | "MediaPlay" | "MediaPause" | "MediaStop" | "MediaTrackNext" | "MediaTrackPrevious"
  | "MediaFastForward" | "MediaRewind" | "MediaRecord";
/** A page key command: a chord, or a key bound alone (the Menu key is `ContextMenu`). */
export type KeyCommandName = KeyChordName | "Mod+Z" | "Mod+Shift+Z" | PlainArrowKey | "ContextMenu" | KeyDigit | RemoteKeyName | MediaKeyName;
/** A key as this platform shows it, for `<Kbd>`: `keys` `["⌘", "K"]` or `["Ctrl", "K"]`, `label` "Command K" or "Control K"; an arrow is `↑`, "Up Arrow"; a remote key `["CH+"]`, "Channel Up". */
export interface KeyCaps { readonly keys: readonly string[]; readonly label: string }
/** `useKeyCommand`'s options. */
export interface KeyCommandOptions {
  /** @default true */
  enabled?: boolean;
  /** Runs again while the key is held. @default false */
  repeat?: boolean;
}
/**
 * While mounted and `enabled` (by default), a press of `key`, or of any key listed, calls `run` once;
 * with `repeat`, a held key calls it again at the key-repeat rate, `details.repeat` true. There is no
 * key-up: a command is a press. The newest mounted binding of a key wins.
 * - A keyboard key (a chord, `ArrowLeft`/`ArrowRight`, a digit, `ContextMenu`) goes to the focus first:
 *   an editor, a slider, a menu, list or tree, an `onContextMenu`. The page gets what focus leaves.
 * - In a field, undo is the field's; use its `onUndo`. `useKeyCommand("Mod+Shift+Z")` is redo: outside
 *   Apple, Ctrl+Y runs it too. `enabled: false` grays the Edit menu entry.
 * - A remote or media key means nothing to focus and always reaches the page. A media key no binding
 *   takes goes to the full-screen video, else to the video or `lx.audio` player playing with sound,
 *   else to the one that last did. A video takes it only while its page shows and its box is in view;
 *   otherwise the key goes to the `lx.audio` player that last sounded.
 * @example
 * useKeyCommand("ChannelUp", () => tune(1));
 * useKeyCommand(DIGIT_KEYS, digit => enterChannel(digit));
 */
export declare function useKeyCommand<K extends KeyCommandName>(
  key: K | readonly K[], run: (key: K, details: { readonly repeat: boolean }) => void,
  options?: KeyCommandOptions,
): void;
/** In render: `key`'s caps on this platform, for a `<Kbd>` that shows it. */
export declare function keyCaps(key: KeyCommandName): KeyCaps;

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
  readonly dropped: number; readonly jank: number;
  /** Frames shown after the display refresh they were meant for. */
  readonly late: number;
  readonly cpuMs: Percentiles | null; readonly queueMs: Percentiles | null; readonly gpuMs: Percentiles | null;
  readonly inputToPresent: { readonly count: number; readonly lastMs: number | null; readonly ms: Percentiles | null };
  /** The latest reveal's wait for a frame, whenever it was; `null` before the first. */
  readonly firstPresentMs: number | null;
  /** How the latest reveal showed: `frame` drew a new one, `current` showed the frame already on its surface. */
  readonly firstPresentReason: 'frame' | 'current' | null;
  /** Times this page was revealed since it loaded, not only in the window. */
  readonly reveals: number;
  /** Each reveal's wait for a frame, over the window. */
  readonly revealMs: Percentiles | null;
  /** Renders and `paintFrame` runs that overran the JavaScript budget. */
  readonly overruns: number;
}
/** Measure this page's frames for `ms` (at most 60000) from now; resolves when the window ends. */
export declare function measureFrames(ms: number): Promise<FrameStats>;
/** A `className` value `cx` joins: falsy parts drop out; a map keeps the keys whose value is truthy. */
export type ClassValue = string | number | false | null | undefined | readonly ClassValue[] | { readonly [className: string]: unknown };
/** Joins class text, as `clsx`. The build checks every class it can see in the arguments. */
export declare function cx(...values: ClassValue[]): string;


/** A long list that builds only the rows on screen: `items`, `getKey` and `renderItem`. */
export declare function List<T>(props: ListProps<T>): JSX.Element;
/** One shadow of `boxShadow`, as CSS `box-shadow` takes it. */
export interface BoxShadow { offsetX?: number; offsetY?: number; blur?: number; spread?: number; color?: Color }
/** Strokes around the box (`outer`, after an `offset` gap) and inside its border (`inner`); they never take layout space. */
export interface Ring {
  outer?: { width: number; offset?: number; color?: Color; offsetColor?: Color };
  inner?: { width: number; color?: Color };
}
/** A stop color: any color but `currentColor`. */
export interface GradientStop { offset: number; color: Color }
/** Positions are fractions of the box; conic angles are degrees clockwise from the top. */
export type BackgroundGradient =
  | { kind?: "linear"; direction?: "top" | "right" | "bottom" | "left" | "top-right" | "bottom-right" | "bottom-left" | "top-left"; angle?: number; colorSpace?: "srgb" | "oklab"; stops: ReadonlyArray<GradientStop> }
  | { kind: "radial"; shape?: "circle" | "ellipse"; size?: "closest-side" | "closest-corner" | "farthest-side" | "farthest-corner"; at?: readonly [number, number]; colorSpace?: "srgb" | "oklab"; stops: ReadonlyArray<GradientStop> }
  | { kind: "conic"; from?: number; at?: readonly [number, number]; colorSpace?: "srgb" | "oklab"; stops: ReadonlyArray<GradientStop> };
/** A vector paint: a color, `none`, or `url(#id)` naming one of the vector's `gradients`. */
export type VectorPaint = Color | "none" | `url(#${string})`;
/** One path of a `<vector>`, as an SVG `<path>` takes it. */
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
 * `createPattern`'s image, tiled from its top-left in the user space of the fill. A source string
 * draws nothing until it has loaded, then the canvas repaints; a bitmap or canvas is frozen as it
 * was at `createPattern`.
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
/** `toImage`'s options: `scale` device pixels per px (the device's by default, up to 4), the file type, and the JPEG quality, 0 to 1. */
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
/** How a drawing combines with what is under it, as the canvas `globalCompositeOperation` takes it. */
export type CanvasCompositeOperation = "source-over" | "source-in" | "source-out" | "source-atop" | "destination-over"
  | "destination-in" | "destination-out" | "destination-atop" | "lighter" | "copy" | "xor" | "multiply" | "screen"
  | "overlay" | "darken" | "lighten" | "color-dodge" | "color-burn" | "hard-light" | "soft-light" | "difference"
  | "exclusion" | "hue" | "saturation" | "color" | "luminosity" | "plus-lighter";
/**
 * The recording 2D context a canvas's `paint`, `paintFrame`, `draw` and `append` hand their
 * callback: a subset of the web's `CanvasRenderingContext2D`. A member that exists has the
 * standard's signature and behavior; a missing member does not exist here. The extensions: theme
 * roles and app colors as colors, `drawImage` also taking a source string, `points`, `rects` and
 * `lines`, the size as the callback's second argument, and `currentColor` as the default fill and stroke.
 * A call throws where the standard throws, with its error name and `code: 'VIEW_CANVAS'`; a color
 * or font the canvas cannot take is ignored, as the web ignores it, and reported once. Coordinates
 * are px from the content box's top-left. Each callback starts from the default state; no
 * pixels are read back (`getImageData` does not exist; `toImage` writes the picture to a file).
 */
export interface CanvasContext extends CanvasPathMethods {
  fillStyle: Color | CanvasGradient | CanvasPattern; strokeStyle: Color | CanvasGradient | CanvasPattern;
  createLinearGradient(x0: number, y0: number, x1: number, y1: number): CanvasGradient;
  createRadialGradient(x0: number, y0: number, r0: number, x1: number, y1: number, r1: number): CanvasGradient;
  createConicGradient(startAngle: number, x: number, y: number): CanvasGradient;
  /** `image` is what `drawImage` takes; the pattern exists at once. */
  createPattern(image: string | CanvasImageSource, repetition: "repeat" | "repeat-x" | "repeat-y" | "no-repeat" | "" | null): CanvasPattern;
  /**
   * Drawn under fills, strokes, text and images: a color, offset in canvas px whatever the
   * transform, blurred by `shadowBlur` (a deviation of half of it). A transparent color, or no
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
   * Replaces the pixels of a rectangle, one per px from `(dx, dy)`, ignoring the transform,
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
  /** Hit tests in JS: `(x, y)` is in canvas px, untransformed; the path follows the current transform. */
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
   * The CSS `font` shorthand; it reads back serialized. `px`/`pt` sizes are fixed; `em`, `%`, `rem`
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
  /** Text is shaped when the drawing reaches the canvas, with the fonts loaded then; glyphs draw as outlines, so color emoji draw in the fill. */
  fillText(text: string, x: number, y: number, maxWidth?: number): void;
  strokeText(text: string, x: number, y: number, maxWidth?: number): void;
  /**
   * Draws a source string (the path or URL `<image src>` takes) once it has loaded, then the canvas
   * repaints; a bitmap or canvas draws at once. Sizes and source rectangles are in the image's own
   * pixels, as on the web, so the 3-argument form draws a bitmap or canvas at its pixel size.
   *
   * A bitmap or canvas draws as it is at the call: a later draw into the canvas, or `close()` on
   * the bitmap, changes nothing already drawn, and a canvas draws a copy of itself. A canvas with
   * no context draws transparent black. A closed bitmap or a canvas of zero width or height throws
   * `InvalidStateError`; a WebGPU canvas throws `NotSupportedError`, as View draws none in 2D.
   */
  drawImage(image: string | CanvasImageSource, dx: number, dy: number): void;
  drawImage(image: string | CanvasImageSource, dx: number, dy: number, dw: number, dh: number): void;
  drawImage(image: string | CanvasImageSource, sx: number, sy: number, sw: number, sh: number, dx: number, dy: number, dw: number, dh: number): void;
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
/** A canvas's content box in px. */
export interface CanvasSize { readonly width: number; readonly height: number }
/**
 * One `paintFrame` call: the content box, the canvas's own `timeMs` (0 on its first frame,
 * advancing only by delivered frames) and `deltaMs` since its previous frame (0 first, at most 100).
 */
export interface CanvasFrame extends CanvasSize { readonly timeMs: number; readonly deltaMs: number }
/**
 * A WebGPU canvas's content box changed, or its `scale`: the device pixels per px its drawing
 * buffer takes, at most `maxScale`, which is an engine's `resolution` or pixel ratio. Never for an
 * empty box.
 */
export interface CanvasResizeEvent extends CanvasSize, TimeStamped { readonly scale: number }
/**
 * A `<canvas context="webgpu">` is ready for its next context: configure
 * `canvas.getContext('webgpu')` with a device. The event's canvas always has its context, so it
 * needs no null check. Each call of `onContext` has a new `canvas`. `signal` aborts when this
 * context ends: the canvas closes, its device is lost, or the runtime abandons a pending
 * `onContext`. Hand it to `fetch` and loaders. When a context ends, its device is destroyed after
 * the disposer unless another live WebGPU canvas or a configured `OffscreenCanvas` draws with it:
 * request a device per context. The canvas has no `style`: size an engine with its drawing-buffer
 * call (three's `setDrawingBufferSize`), never one that writes `canvas.style`.
 */
export interface CanvasContextEvent extends CanvasResizeEvent {
  readonly canvas: WebGPUCanvas;
  readonly signal: AbortSignal;
}
/** What `onContext` returns: nothing, or the disposer of what it built, at once or once it is built. */
export type CanvasContextResult = void | (() => void) | Promise<void | (() => void)>;
/**
 * `onContext`'s canvas: the project lib's `OffscreenCanvas` when it has one, else View's.
 * `getContext('webgpu')` answers its context; every other type, `'2d'`, `'webgl'` and `'webgl2'`
 * included, answers null.
 *
 * WebGPU here is the standard, less: no `importExternalTexture`; `copyExternalImageToTexture` takes
 * an `ImageBitmap`, `ImageData` or 2D `OffscreenCanvas` (a WebGPU canvas throws `NotSupportedError`);
 * `display-p3` and `toneMapping: 'extended'` draw as sRGB standard, with a warning; Metal lists no
 * `timestamp-query`; a page holds at most 4 live devices (`OperationError`); `requestDevice()`
 * outside `onContext` or a handler rejects `InvalidStateError`; a canvas texture takes no
 * `STORAGE_BINDING` usage. Without Metal or Vulkan (Direct3D 12 on Windows),
 * `requestAdapter()` resolves null, and where the platform has no WebGPU `navigator.gpu` is
 * absent: read it as `navigator.gpu?.`.
 */
export type WebGPUCanvas = {
  getContext(type: "webgpu", options?: unknown): GPUCanvasContext;
  getContext(type: "2d" | "webgl" | "webgl2" | "experimental-webgl" | "experimental-webgl2" | "bitmaprenderer", options?: unknown): null;
  /** A type known only at run time may be `"webgpu"`. */
  getContext(type: string, options?: unknown): GPUCanvasContext | null;
} & Omit<LibOffscreenCanvas, "getContext">;
/** The lib's `OffscreenCanvas` when the project has one, else View's. */
type LibOffscreenCanvas = typeof globalThis extends { OffscreenCanvas: { prototype: infer C } } ? C : OffscreenCanvas;
/**
 * A 2D `<canvas>` handle for handlers: attach it with `ref`; it is never null. A
 * `context="webgpu"` canvas takes `useElement()` instead: its engine draws through `onContext`.
 */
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
   * pixels at the device scale, keeping its colors through a theme change and its size through
   * a resize. A `paint` prop or the next `paintFrame` replaces what was appended.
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
/** This component's `<canvas>` handle, to give as its `ref`. */
export declare function useCanvas(): Canvas;
/** The standard `performance`, also a global: `now()` in ms since the page's isolate started, never running backwards. */
export declare const performance: { readonly timeOrigin: number; now(): number };
/** The global `Blob`: the web's type when the project's `lib` includes `"webworker"`; without it, its reads. */
type GlobalBlob = typeof globalThis extends { Blob: { prototype: infer T } }
  ? T
  : { readonly size: number; readonly type: string; arrayBuffer(): Promise<ArrayBuffer>; text(): Promise<string> };
/** The standard `Headers`, also a global; names are case-insensitive. */
export declare class Headers {
  constructor(init?: Headers | ReadonlyArray<readonly [string, string]> | Readonly<Record<string, string>>);
  append(name: string, value: string): void;
  set(name: string, value: string): void;
  get(name: string): string | null;
  has(name: string): boolean;
  delete(name: string): void;
  forEach(callback: (value: string, name: string, headers: Headers) => void): void;
  entries(): IterableIterator<[string, string]>;
  keys(): IterableIterator<string>;
  values(): IterableIterator<string>;
  [Symbol.iterator](): IterableIterator<[string, string]>;
}
/** The standard options of `fetch` and `new Request`. */
export interface RequestInit {
  method?: string;
  headers?: Headers | ReadonlyArray<readonly [string, string]> | Readonly<Record<string, string>>;
  signal?: { readonly aborted: boolean; readonly reason: unknown } | null;
  credentials?: string;
  mode?: string;
  cache?: string;
  [option: string]: unknown;
}
/** The standard `Request`, also a global; `url` is resolved against `location.href`. */
export declare class Request {
  constructor(input: string | Request, init?: RequestInit);
  readonly url: string;
  readonly method: string;
  readonly headers: Headers;
  readonly signal: { readonly aborted: boolean; readonly reason: unknown };
  clone(): Request;
}
/** The standard `Response`, also a global. `body` is null: a body arrives whole, never as a stream. */
export declare class Response {
  constructor(body?: ArrayBuffer | ArrayBufferView | GlobalBlob | string | null, init?: { status?: number; statusText?: string; headers?: RequestInit["headers"] });
  readonly ok: boolean;
  readonly status: number;
  readonly statusText: string;
  readonly headers: Headers;
  readonly url: string;
  /** `basic` for a fetched response, `default` for one made with `new`. */
  readonly type: "basic" | "default";
  /** Always false: the host follows redirects and reports the URL asked for. */
  readonly redirected: boolean;
  readonly body: null;
  readonly bodyUsed: boolean;
  arrayBuffer(): Promise<ArrayBuffer>;
  bytes(): Promise<Uint8Array>;
  text(): Promise<string>;
  json(): Promise<any>;
  blob(): Promise<GlobalBlob>;
  clone(): Response;
}
/**
 * The standard `fetch`, also a global, `GET`/`HEAD` only: a package path (`public/a.glb`,
 * `/public/a.glb`) or a URL under `location.href`, the package root; an http(s) URL the app's
 * network policy allows, through the host's HTTP cache; a managed `lx://` URI; a `data:` URL; or a
 * `blob:` URL from `URL.createObjectURL`. A body over 64 MiB rejects with a TypeError; a missing file
 * or an HTTP 404 answers 404; any other failure rejects with a TypeError.
 */
export declare function fetch(input: string | Request, init?: RequestInit): Promise<Response>;
/**
 * The standard `createImageBitmap`, also a global: decodes a `Blob` (PNG, JPEG, WebP, a GIF's
 * first frame) off the page's thread, or copies an `ImageData` or `ImageBitmap`. One bitmap is at
 * most 4096 px a side and 12 megapixels. A page's live bitmaps share 256 MiB: past it the promise
 * rejects with a QuotaExceededError; data that does not decode rejects with an InvalidStateError.
 * `colorSpaceConversion` always behaves as `'none'`: color profiles are not applied.
 */
export declare function createImageBitmap(image: ImageBitmapSource, options?: ImageBitmapOptions): Promise<ImageBitmap>;
export declare function createImageBitmap(image: ImageBitmapSource, sx: number, sy: number, sw: number, sh: number, options?: ImageBitmapOptions): Promise<ImageBitmap>;
/**
 * The standard `ImageBitmap`, also a global: pixels held natively, never in JS; only
 * `createImageBitmap` makes one. `close()` frees them at once: close a bitmap after uploading it,
 * since an engine that keeps it (three's `texture.image`) holds the pixels twice.
 */
export declare class ImageBitmap {
  private constructor();
  readonly width: number;
  readonly height: number;
  close(): void;
}
/** What `createImageBitmap` decodes or copies. */
export type ImageBitmapSource = GlobalBlob | ImageData | ImageBitmap;
/** What a 2D context draws besides a source string. */
export type CanvasImageSource = ImageBitmap | LibOffscreenCanvas;
/** The standard options of `createImageBitmap`. */
export interface ImageBitmapOptions {
  imageOrientation?: "from-image" | "flipY" | "none";
  premultiplyAlpha?: "default" | "premultiply" | "none";
  colorSpaceConversion?: "default" | "none";
  resizeWidth?: number;
  resizeHeight?: number;
  resizeQuality?: "pixelated" | "low" | "medium" | "high";
}
/** The standard `EventTarget`, also a global; the engine's own when it has one. */
export declare class EventTarget {
  addEventListener(type: string, listener: EventListener | EventListenerObject | null, options?: boolean | AddEventListenerOptions): void;
  removeEventListener(type: string, listener: EventListener | EventListenerObject | null, options?: boolean | { capture?: boolean }): void;
  dispatchEvent(event: Event): boolean;
}
/**
 * The 2D rendering context of an `OffscreenCanvas`, also a global: the same drawing surface as
 * `CanvasContext`, plus pixel readback (`getImageData`), `canvas` and a no-op `commit`.
 */
export interface OffscreenCanvasRenderingContext2D extends Omit<CanvasContext, "fillStyle" | "strokeStyle" | "shadowColor"> {
  readonly canvas: OffscreenCanvas;
  /** A CSS color, gradient or pattern; theme tokens throw `TypeError`, and `currentColor` is opaque black, as the canvas has no element. Default `#000000`. */
  fillStyle: string | CanvasGradient | CanvasPattern;
  strokeStyle: string | CanvasGradient | CanvasPattern;
  /** A CSS color. */
  shadowColor: string;
  /** No-op; draws flush to the backing store automatically. */
  commit(): void;
  /** Reads a rectangle of straight RGBA8 pixels in sRGB from the backing store. */
  getImageData(sx: number, sy: number, sw: number, sh: number, settings?: { colorSpace?: "srgb" | "display-p3" }): ImageData;
}
/**
 * The standard `OffscreenCanvas`, also a global. The canvas `onContext` hands stands for its
 * `<canvas>`: its size follows the box at `scale`. `getContext('2d')` returns a CPU-rasterized
 * 2D context (at most 4096 px a side and 12 megapixels, counted in the page's 256 MiB bitmap
 * budget); `getContext('webgpu')` answers a canvas's one WebGPU context; `'webgl'` and `'webgl2'`
 * answer null, as View has no WebGL.
 */
export declare class OffscreenCanvas extends EventTarget {
  constructor(width: number, height: number);
  width: number;
  height: number;
  getContext(type: "2d", options?: { alpha?: boolean; willReadFrequently?: boolean }): OffscreenCanvasRenderingContext2D | null;
  getContext(type: "webgpu", options?: unknown): GPUCanvasContext | null;
  getContext(type: "webgl" | "webgl2" | "experimental-webgl" | "experimental-webgl2" | "bitmaprenderer", options?: unknown): null;
  /** A type known only at run time may be `"2d"` or `"webgpu"`. */
  getContext(type: string, options?: unknown): OffscreenCanvasRenderingContext2D | GPUCanvasContext | null;
  /** Snapshots the canvas's pixels into an `ImageBitmap` and clears the canvas. */
  transferToImageBitmap(): ImageBitmap;
  /** Encodes the canvas as a `Blob` (`image/png` by default, or `image/jpeg`). */
  convertToBlob(options?: { type?: string; quality?: number }): Promise<Blob>;
}
/** The standard `DOMException`, also a global: the errors web APIs throw, told apart by `name`. */
export declare class DOMException extends Error {
  constructor(message?: string, name?: string);
  readonly name: string;
  readonly message: string;
  readonly code: number;
}
/**
 * The standard `scheduler`, also a global. `yield()` resolves on the page's next task, after the
 * frame that is due if one is, and while it is hidden: await it between chunks of long work to stay
 * within the task limit and keep frames presenting.
 */
export declare const scheduler: { yield(): Promise<void> };
/**
 * The standard timers, also globals, with the web's ordering, nesting clamp and ids. A callback runs
 * as a task of the page whose code made the timer, and the page's timers end with it; one made at
 * module scope belongs to the module and outlives a page. While the page is hidden its timers run
 * at most once a second. In a component, prefer `useTimer`/`useEvery`, which follow the page's
 * shown time and end with the component; for motion use the animation API or `requestAnimationFrame`.
 */
export declare function setTimeout<A extends any[]>(handler: (...args: A) => void, timeout?: number, ...args: A): number;
/** Cancels a `setTimeout`. */
export declare function clearTimeout(id?: number): void;
/** Runs `handler` every `timeout` ms until cleared. */
export declare function setInterval<A extends any[]>(handler: (...args: A) => void, timeout?: number, ...args: A): number;
/** Cancels a `setInterval`. */
export declare function clearInterval(id?: number): void;
/** The standard `queueMicrotask`, also a global: runs `callback` before the current task ends. */
export declare function queueMicrotask(callback: () => void): void;
/**
 * The standard `requestAnimationFrame`, also a global: `callback` runs once, at the page's next
 * frame, with that frame's time. A hidden page's callbacks wait until it shows.
 */
export declare function requestAnimationFrame(callback: (time: number) => void): number;
/** Cancels a `requestAnimationFrame` callback that has not run. */
export declare function cancelAnimationFrame(id: number): void;
/**
 * The standard Web Audio `AudioContext`, also a global, for game sound: a graph the host mixes
 * natively, in time with the frame. It belongs to the page whose task makes it, after an `await`
 * or in a timer too: silent while the page is hidden, playing again when it shows, and it dies
 * with the page. At module scope, where no page task runs, the constructor throws an
 * `InvalidStateError`: make it in `onContext` or an event handler. Nodes: gain, stereo panner, panner (equal-power; `HRTF` is accepted and
 * mixed equal-power), biquad filter, dynamics compressor (no lookahead), buffer source and
 * oscillator. No analyser, delay, convolver, worklet, media element source or
 * `OfflineAudioContext`. A node connected to an `AudioParam` (an LFO) modulates it sample by
 * sample on gain, stereo pan and oscillator frequency and detune, once a 128-frame quantum
 * elsewhere. A page holds 128 MiB of decoded audio; long or cross-page music plays through
 * `lx.audio` in Logic. Its state is `interrupted` while the page or lxapp is hidden or the system
 * took the audio; `resume()` then stays pending until it plays again, so never await it before
 * drawing.
 */
export declare class AudioContext extends EventTarget {
  /** Only `latencyHint`; the rate is the device's. */
  constructor(options?: { latencyHint?: "interactive" | "balanced" | "playback" | number });
  readonly sampleRate: number;
  readonly currentTime: number;
  readonly baseLatency: number;
  readonly outputLatency: number;
  readonly state: AudioContextState;
  readonly destination: AudioDestinationNode;
  readonly listener: AudioListener;
  onstatechange: ((this: AudioContext, event: Event) => void) | null;
  resume(): Promise<void>;
  suspend(): Promise<void>;
  close(): Promise<void>;
  createGain(): GainNode;
  createStereoPanner(): StereoPannerNode;
  createPanner(): PannerNode;
  createBiquadFilter(): BiquadFilterNode;
  createDynamicsCompressor(): DynamicsCompressorNode;
  createBufferSource(): AudioBufferSourceNode;
  createOscillator(): OscillatorNode;
  /** One or two channels. */
  createBuffer(numberOfChannels: number, length: number, sampleRate: number): AudioBuffer;
  /** wav, ogg (Vorbis), mp3 or flac, decoded off the View worker and resampled to the context's rate; anything else rejects with `EncodingError`. */
  decodeAudioData(data: ArrayBuffer, success?: (buffer: AudioBuffer) => void, error?: (error: Error) => void): Promise<AudioBuffer>;
}
/** The only context kind there is. */
export type BaseAudioContext = AudioContext;
/** The standard `AudioContext.state`. */
export type AudioContextState = "suspended" | "running" | "interrupted" | "closed";
/** The standard Web Audio node every node of the graph extends. */
export declare class AudioNode extends EventTarget {
  protected constructor();
  readonly context: AudioContext;
  readonly numberOfInputs: number;
  readonly numberOfOutputs: number;
  channelCount: number;
  channelCountMode: "max" | "clamped-max" | "explicit";
  channelInterpretation: "speakers" | "discrete";
  /** A node or param of the same context; the listener's params take no input. */
  connect<T extends AudioNode>(destination: T, output?: number, input?: number): T;
  connect(destination: AudioParam, output?: number): void;
  disconnect(destination?: AudioNode | AudioParam | number): void;
}
/** The standard Web Audio parameter: a value set now or scheduled on the context clock. */
export declare class AudioParam {
  private constructor();
  value: number;
  readonly defaultValue: number;
  readonly minValue: number;
  readonly maxValue: number;
  readonly automationRate: "a-rate" | "k-rate";
  setValueAtTime(value: number, startTime: number): AudioParam;
  linearRampToValueAtTime(value: number, endTime: number): AudioParam;
  exponentialRampToValueAtTime(value: number, endTime: number): AudioParam;
  setTargetAtTime(target: number, startTime: number, timeConstant: number): AudioParam;
  setValueCurveAtTime(values: Float32Array | readonly number[], startTime: number, duration: number): AudioParam;
  cancelScheduledValues(cancelTime: number): AudioParam;
  cancelAndHoldAtTime(cancelTime: number): AudioParam;
}
/** The standard Web Audio output: what reaches it, the host mixes and plays. */
export declare class AudioDestinationNode extends AudioNode {
  readonly maxChannelCount: number;
}
/** The standard Web Audio node that scales its input by `gain`. */
export declare class GainNode extends AudioNode {
  constructor(context: AudioContext, options?: { gain?: number });
  readonly gain: AudioParam;
}
/** The standard Web Audio node that pans its input between left and right. */
export declare class StereoPannerNode extends AudioNode {
  constructor(context: AudioContext, options?: { pan?: number });
  readonly pan: AudioParam;
}
/** The standard Web Audio node that places a sound in space around the listener. */
export declare class PannerNode extends AudioNode {
  constructor(context: AudioContext, options?: Partial<Pick<PannerNode, "panningModel" | "distanceModel" | "refDistance" | "maxDistance" | "rolloffFactor" | "coneInnerAngle" | "coneOuterAngle" | "coneOuterGain">> & { positionX?: number; positionY?: number; positionZ?: number; orientationX?: number; orientationY?: number; orientationZ?: number });
  /** `HRTF` mixes equal-power. */
  panningModel: "equalpower" | "HRTF";
  distanceModel: "linear" | "inverse" | "exponential";
  refDistance: number;
  maxDistance: number;
  rolloffFactor: number;
  coneInnerAngle: number;
  coneOuterAngle: number;
  coneOuterGain: number;
  readonly positionX: AudioParam;
  readonly positionY: AudioParam;
  readonly positionZ: AudioParam;
  readonly orientationX: AudioParam;
  readonly orientationY: AudioParam;
  readonly orientationZ: AudioParam;
  setPosition(x: number, y: number, z: number): void;
  setOrientation(x: number, y: number, z: number): void;
}
/** The standard Web Audio second-order filter. */
export declare class BiquadFilterNode extends AudioNode {
  constructor(context: AudioContext, options?: { type?: BiquadFilterType; frequency?: number; detune?: number; Q?: number; gain?: number });
  type: BiquadFilterType;
  readonly frequency: AudioParam;
  readonly detune: AudioParam;
  readonly Q: AudioParam;
  readonly gain: AudioParam;
}
/** The spec's soft-knee compressor with its makeup gain; no lookahead, so no added latency. */
export declare class DynamicsCompressorNode extends AudioNode {
  constructor(context: AudioContext, options?: { threshold?: number; knee?: number; ratio?: number; attack?: number; release?: number });
  readonly threshold: AudioParam;
  readonly knee: AudioParam;
  readonly ratio: AudioParam;
  readonly attack: AudioParam;
  readonly release: AudioParam;
  /** The gain reduction now, in dB (0 or less). */
  readonly reduction: number;
}
/** The standard `BiquadFilterNode.type`. */
export type BiquadFilterType = "lowpass" | "highpass" | "bandpass" | "lowshelf" | "highshelf" | "peaking" | "notch" | "allpass";
/** The standard Web Audio source started and stopped on the context clock. */
export declare class AudioScheduledSourceNode extends AudioNode {
  protected constructor();
  onended: ((this: AudioScheduledSourceNode, event: Event) => void) | null;
  /** Once per node: make a new source for each play. */
  start(when?: number): void;
  stop(when?: number): void;
}
/** The standard Web Audio node that plays an `AudioBuffer`. */
export declare class AudioBufferSourceNode extends AudioScheduledSourceNode {
  constructor(context: AudioContext, options?: { buffer?: AudioBuffer | null; loop?: boolean; loopStart?: number; loopEnd?: number; playbackRate?: number; detune?: number });
  buffer: AudioBuffer | null;
  loop: boolean;
  loopStart: number;
  loopEnd: number;
  readonly playbackRate: AudioParam;
  readonly detune: AudioParam;
  start(when?: number, offset?: number, duration?: number): void;
}
/** The standard Web Audio periodic waveform source. */
export declare class OscillatorNode extends AudioScheduledSourceNode {
  constructor(context: AudioContext, options?: { type?: Exclude<OscillatorType, "custom">; frequency?: number; detune?: number });
  type: OscillatorType;
  readonly frequency: AudioParam;
  readonly detune: AudioParam;
}
/** `custom` needs `setPeriodicWave`, which View audio lacks. */
export type OscillatorType = "sine" | "square" | "sawtooth" | "triangle" | "custom";
/** Held natively; `getChannelData` hands out a copy whose writes a source takes when it gets or starts the buffer. */
export declare class AudioBuffer {
  constructor(options: { length: number; numberOfChannels?: number; sampleRate: number });
  readonly sampleRate: number;
  readonly length: number;
  readonly duration: number;
  readonly numberOfChannels: number;
  getChannelData(channel: number): Float32Array;
  copyFromChannel(destination: Float32Array, channel: number, startInChannel?: number): void;
  copyToChannel(source: Float32Array, channel: number, startInChannel?: number): void;
}
/** The standard Web Audio listener `PannerNode`s place sounds around. */
export declare class AudioListener {
  private constructor();
  readonly positionX: AudioParam;
  readonly positionY: AudioParam;
  readonly positionZ: AudioParam;
  readonly forwardX: AudioParam;
  readonly forwardY: AudioParam;
  readonly forwardZ: AudioParam;
  readonly upX: AudioParam;
  readonly upY: AudioParam;
  readonly upZ: AudioParam;
  setPosition(x: number, y: number, z: number): void;
  setOrientation(x: number, y: number, z: number, xUp: number, yUp: number, zUp: number): void;
}
/**
 * `navigator.audioSession`, one for the lxapp's View audio; Logic's `lx.audio` players keep their
 * own focus. `auto`: Web Audio mixes with other apps and obeys the silent switch, and a playing
 * `<video>` takes the device. `ambient` is the same. `playback` stops other apps' audio and
 * plays through the silent switch; after another app takes the audio, it asks again when the
 * page shows.
 */
export declare class AudioSession extends EventTarget {
  private constructor();
  type: "auto" | "ambient" | "playback";
  readonly state: "active" | "inactive" | "interrupted";
  onstatechange: ((this: AudioSession, event: Event) => void) | null;
}
/** React's `{ current }`: one per component instance, kept across renders; setting it never renders. */
export declare function useRef<T>(initial: T): { current: T };
/** Days a date picker will not choose: `weekdays` as `Weekday`s (1 = Monday … 7 = Sunday), and `dates` as `YYYY-MM-DD`, up to 366. */
export interface DisabledDays { readonly weekdays?: readonly Weekday[]; readonly dates?: readonly string[] }
/** One choice of a `<select>`. */
export interface ChoiceOption {
  readonly value: string;
  readonly label: string;
  readonly disabled?: boolean;
  readonly "data-testid"?: string;
  /** The heading the picker lists it under; the options of one group sit next to each other. */
  readonly group?: string;
}
/** HTML autocomplete tokens for the system autofill and password manager. */
export type AutoComplete = "off" | "on" | "username" | "current-password" | "new-password" | "one-time-code" | "email" | "tel" | "name" | "given-name" | "family-name" | "street-address" | "postal-code" | "country" | "cc-number" | "cc-exp" | "cc-csc" | "bday";

// Shared sensor declarations
/** How a View reads a sensor; a value out of range throws. */
export interface SensorOptions {
  /**
   * Turn the sensor off without taking the hook away.
   * @default true
   */
  enabled?: boolean
  /**
   * Which x and y the values use.
   * @default 'screen'
   */
  axes?: SensorAxes
  /**
   * The shortest time between two values in ms, 10 to 1000; the device may be slower. 100 by
   * default, and 16 in frame mode.
   */
  intervalMs?: number
  /**
   * Evens out jitter: the time in ms in which the value makes about two thirds of a change, 0 (off) to 2000.
   * @default 0
   */
  smoothingMs?: number
}

/**
 * What a sensor says now. `pending`: no value yet, or none for a while. `paused`: the page is
 * hidden. `idle`: turned off. `failed` stays until `enabled` goes off and on.
 */
export type SensorReading<T> =
  | { readonly status: 'active'; readonly pending: false; readonly value: T; readonly error: null }
  | { readonly status: 'pending'; readonly pending: true; readonly value: null; readonly error: null }
  | { readonly status: 'idle' | 'paused'; readonly pending: false; readonly value: null; readonly error: null }
  | { readonly status: 'failed'; readonly pending: false; readonly value: null; readonly error: LxFailure }
/** A sensor for drawing: a new value does not render the page again. */
export type FrameReading<T> = Readonly<{
  status: SensorReading<T>['status']
  pending: boolean
  error: LxFailure | null
  /** The newest value, or `null`. Read it in `paintFrame` or an event handler, not while rendering. */
  current: T | null
}>

/** How the device is held and moved, for drawing each frame: read `current` in `paintFrame`. */
export declare function useMotion(options: SensorOptions & { mode: 'frame' }): FrameReading<MotionSample>
/** How the device is held and moved, while the page is on screen. */
export declare function useMotion(options?: SensorOptions): SensorReading<MotionSample>
/** Where the top edge points, from magnetic north, for drawing each frame: read `current` in `paintFrame`. */
export declare function useCompass(options: SensorOptions & { mode: 'frame' }): FrameReading<CompassSample>
/** Where the top edge points, from magnetic north, while the page is on screen. */
export declare function useCompass(options?: SensorOptions): SensorReading<CompassSample>
