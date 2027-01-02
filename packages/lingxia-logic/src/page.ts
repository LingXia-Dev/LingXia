
import type {
  AppConfig,
  AppLifecycleName,
  DeepReadonly,
  JsonData,
  JsonValue,
  NavigationBarPatch,
  UndeclaredParams,
  Live,
  PageEnvContext,
  MessageIn,
  MessageOut,
  PageSurface,
  SignalOptions,
  VideoStreamOptions,
  DeviceOrientation,
} from './generated/logic.js';
import type { AppErrorCode, ErrorCode, LxError, LxErrorCode, LxFailure } from './error.js';

export type { JsonData } from './generated/logic.js';
export { definePlugin } from './plugin.js';
export type {
  PluginAlias,
  PluginAppApi,
  PluginFlowApi,
  PluginFlowResult,
  PluginLx,
  PluginNavApi,
  PluginNavTarget,
  PluginOpenOptions,
  ResolvedPlugin,
} from './plugin.js';
export { defineStore, derive } from './store.js';
export { dateParts, fromDateParts, isTimeZone } from './time.js';
export type { DateParts, TimeZoneOptions, WallTime, Weekday } from './time.js';
export type { PersistedStore, PersistedStoreOptions, PersistResult, Store, StoreOptions, StorePersist } from './store.js';

declare const typeTag: unique symbol;

/** A type a page declares: `params: type<{ id: string }>()`. Nothing at run time. */
export interface Declared<T> {
  readonly [typeTag]?: T;
}

/** Declare a page's `params`, `result`, `messages` or `errors` type. */
export function type<T>(): Declared<T> {
  return undefined as unknown as Declared<T>;
}

/** Lifecycle hook names a page's `setup` may return. */
export type PageHookName = 'onLoad' | 'onParams' | 'onShow' | 'onReady' | 'onHide' | 'onUnload' | 'onRefresh';

type Hook = () => void | Promise<void>;

/** What `setup` returns: lifecycle hooks under their names, and `actions`. */
export interface PageSetup<Params, Actions> {
  /** Runs once with the params the page was opened with. */
  onLoad?: (params: Params) => void | Promise<void>;
  /**
   * Runs each time params are given to the open page, by a tab switch or a `reuse` with `params`.
   * Also when they are the ones it has: the person may have moved on inside the page since. A
   * notification or link reaches it only on a tab, or with the params the page already has; with
   * others it opens a new page on top. `page.params` is new by then. It may come before or after
   * `onShow`.
   */
  onParams?: (params: Params) => void | Promise<void>;
  /** Runs each time the page comes on screen. */
  onShow?: Hook;
  /** Runs once, after the View first rendered. */
  onReady?: Hook;
  /** Runs each time the page leaves the screen but stays alive. */
  onHide?: Hook;
  /** Runs once as the page goes away, after `page.signal` aborts. */
  onUnload?: Hook;
  /** A pull, or `page.refresh()`. The indicator stays until the returned promise settles. */
  onRefresh?: Hook;
  /** The page's whole View-callable surface. Actions are called with `this` undefined. */
  actions?: Actions & ThisType<void>;
}

type ExactSetup<R> = {
  [K in keyof R]: K extends 'onShow' | 'onHide'
    ? R[K] extends () => unknown ? R[K] : { 'LingXia type error': `${K} gets nothing; onParams gets the params given to an open page` }
    : K extends PageHookName | 'actions' ? R[K]
    : Lowercase<K & string> extends Lowercase<PageHookName>
      ? { 'LingXia type error': `'${K & string}' differs only in case from a lifecycle hook` }
      : { 'LingXia type error': `'${K & string}' is not a lifecycle hook; put View-callable functions under actions` };
};

type SyncSetup<R> = R extends PromiseLike<unknown>
  ? { 'LingXia type error': 'setup is synchronous; start async work in onLoad' }
  : unknown;

/**
 * A recipe changes the draft in place. What it returns is ignored, so
 * `d => d.list.push(x)` is fine; a promise, or a new object shaped like the
 * data, is refused.
 */
export type UpdateRecipe<Data, R = unknown> = (draft: Data) => R & RecipeReturn<R, Data>;

type SyncReturn<R> = R extends PromiseLike<unknown>
  ? { 'LingXia type error': 'a recipe is synchronous; await first, then update' }
  : unknown;

// A key's read-only form is accepted: `set` replaces whole keys, so `page.data` values can go back in.
/** The keys `page.set` assigns, each as JSON data in its mutable or read-only form. */
type SetValues<Data> = DeepReadonly<Data> & JsonData<DeepReadonly<Data>>;
/** A page.set patch can omit keys, but every supplied key must have a defined value. */
type SetPatch<Data, Patch> = {
  [K in keyof Patch]: K extends keyof SetValues<Data> ? Exclude<SetValues<Data>[K], undefined> : never;
};

type RecipeReturn<R, Data> = R extends PromiseLike<unknown>
  ? { 'LingXia type error': 'a recipe is synchronous; await first, then update' }
  : R extends readonly unknown[] ? unknown
  : R extends object
    ? R extends DeepReadonly<Data> ? { 'LingXia type error': 'change the draft in place; a returned object is not applied' } : unknown
    : unknown;

/** What a helper in `logic/` needs of a page to read and change its data: `PageApi` without the rest. */
export interface PageLike<Data> {
  /** The page's current data. */
  readonly data: DeepReadonly<Data>;
  /** Change data through a draft, as `page.update` does; the recipe must be synchronous. */
  // Only the synchronous check: one that compares the return with `Data` would refuse a page with more keys.
  update<R>(recipe: (draft: Data) => R & SyncReturn<R>): void;
  /** Assign whole keys, as `page.set` does. */
  set<P extends Partial<SetValues<Data>>>(patch: P & SetPatch<Data, P>): void;
}

/** Augmented by `.lingxia/native.logic.ts` when the host app defines `#[lingxia::native]` routes. */
export interface PageNativeRegistry {}

/** Typed `page.native` client bound to this page instance. */
export type PageNative = PageNativeRegistry extends { native: infer N } ? N : Record<string, never>;

/** One page instance, as `setup` and everything it returns see it. */
export interface PageApi<Data, Params, Result, Messages = never, Follow = {}> {
  /**
   * Host native routes bound to this page instance (for `PageState<T>` and page-scoped
   * cancellation). Available in both `setup` and `actions`.
   */
  readonly native: PageNative;
  /** The current data, with the followed keys. Readonly: change it with `update`. */
  readonly data: DeepReadonly<WithFollowed<Data, Follow>>;
  /**
   * Edit data through a draft: `page.update(d => { d.n += 1; })`. `page.data`
   * changes at once; the View gets the changes once per turn. Throws inside
   * another `update`; ignored after the page unloads.
   */
  update<R>(recipe: UpdateRecipe<Data, R>): void;
  /** Replace whole keys: `page.set({ loading: false })`. Omit unchanged keys. Delete optional keys in `update`. */
  set<P extends Partial<SetValues<Data>>>(patch: P & SetPatch<Data, P>): void;
  /**
   * Resolves when the View has everything updated so far. Call it from a hook or an action.
   * @throws {E_INVALID_STATE} While `setup` runs; or the page unloaded first: `reason` `'pageUnloaded'`.
   */
  flush(): Promise<void>;
  /** This instance's params: what it opened with, until `onParams` hears of others. */
  readonly params: Params;
  /** This page's name in `lxapp.json`. */
  readonly name: string;
  /** Aborted as the page unloads, before `onUnload`. */
  readonly signal: AbortSignal;
  /**
   * Leave, with `value` as the opener's result. A pushed page goes back; a
   * surface page closes its surface.
   * @throws {E_INVALID_STATE} A root or tab page, a pushed page that is not on top, or while `setup` runs.
   */
  close(value?: Result): Promise<void>;
  /**
   * What the opener's result is when this page leaves another way (Back, a dismiss). Throws while
   * `setup` runs. The result settles when the page is closed, so a call from `onUnload` is ignored.
   */
  setResult(value: Result): void;
  /**
   * The page that opened this one, by `lx.nav.open`;
   * absent for a root, a tab, after a restart, and while `setup` runs (read
   * it in a hook or an action).
   */
  readonly opener?: {
    /** Delivers to the opener's `onMessage` handlers; until it first subscribes, messages wait. */
    send(message: MessageOut<Messages>): void;
    /** Receives what the opener sends. Returns a function that removes the handler. */
    onMessage(handler: (message: MessageIn<Messages>) => void, options?: SignalOptions): () => void;
  };
  /** This page's surface when it was opened with `lx.nav.open({ page }, { placement })`; absent while `setup` runs. */
  readonly surface?: Omit<PageSurface, 'opened' | 'result' | 'send' | 'onMessage'>;
  /** This page's navigation bar, reached even while another page is on top. */
  readonly navigationBar: {
    /**
     * Patch it; unset fields stay as they are. On a GPU page the title belongs to the View's `<page title>`.
     * @throws {E_INVALID_STATE} The page has unloaded: `reason` `'pageUnloaded'`.
     * @throws {E_INVALID_ARG} A `title` on a GPU page.
     */
    update(patch: NavigationBarPatch): Promise<void>;
  };
  /**
   * Show the refresh indicator and run `onRefresh`, as a pull would. Resolves when that
   * `onRefresh` settles, and rejects with its failure.
   * @throws {E_INVALID_STATE} The page's `config` does not set `pullToRefresh`, or the page has unloaded (`reason` `'pageUnloaded'`).
   */
  refresh(): Promise<void>;
  /**
   * Registers (or rotates credentials for) a page-scoped pushed stream source and returns an
   * opaque `"lx-stream://<id>"` URL that `<video src>` / `<video sources>` can play.
   */
  videoStream(options: VideoStreamOptions): string;
  /**
   * Lock the window to `portrait` or `landscape` while this page is current.
   * The lock overrides `config.orientation` until the page unloads. A full-screen
   * video overrides the lock on a phone. On a tablet the page keeps its lock.
   */
  readonly orientation: {
    /**
     * Place the lock; replaces one already placed.
     * @throws {E_INVALID_ARG} Anything but `'portrait'` or `'landscape'`.
     */
    lock(orientation: DeviceOrientation): void;
    /** Remove the lock: `config.orientation`, then the app's default, applies again. */
    unlock(): void;
  };
  /**
   * The size class this page lays out for. `watch` delivers it at once, then
   * when `sizeClass` or `canDock` changes (not on every resize), and stops
   * when the page unloads.
   */
  readonly env: Live<PageEnvContext>;
  /** Read sensors while this page is visible. */
  readonly sensors: import('./sensors.js').PageSensors;
  /**
   * Whether the page is on screen: `onShow` and `onHide`, as a value. Already `true` as `setup`
   * runs for a page that opens showing; `false` for a tab preloaded behind another.
   */
  readonly visible: Live<boolean>;
  /**
   * True while this page is visible and its window holds the person's input focus. `watch` delivers
   * the current value at once and stops when the page unloads.
   */
  readonly focused: Live<boolean>;
  /**
   * Run `fn` once after `ms`, shown or not; `cancel()` on the result stops it. Stops when the page
   * unloads, and does not start after. A throw or rejection is reported as an unhandled failure.
   */
  after(ms: number, fn: () => void | Promise<void>): PageTimer;
  /**
   * Run `fn` every `ms`, counted from the end of each run, so a slow run never piles up; `cancel()`
   * on the result stops it. Paused while the page is hidden, and a run missed meanwhile happens when it shows
   * again. A throw or rejection is reported and the timer goes on. Stops when the page unloads.
   */
  every(ms: number, fn: () => void | Promise<void>, options?: PageEveryOptions): PageTimer;
}

/** A `page.after` or `page.every` timer. */
export interface PageTimer {
  /** Stops it; a run in progress finishes. Calling it again does nothing. */
  cancel(): void;
}

/** How `page.every` behaves while the page is hidden. */
export interface PageEveryOptions {
  /**
   * `'run'` keeps it running behind another page or in the background; for the rare timer that must.
   * @default 'pause'
   */
  whenHidden?: 'pause' | 'run';
}

/** Page actions as the View calls them: each resolves to its result. */
type ViewCallable<A> = {
  readonly [K in keyof A]: A[K] extends (...args: infer P) => infer R
    ? R extends AsyncIterable<unknown> ? (...args: ViewArgs<P>) => R : (...args: ViewArgs<P>) => Promise<Awaited<R>>
    : never;
};

/**
 * What an action gets after its payload, from the View's call: `signal` aborts when the View
 * cancels it (`useRead` re-reading, `useAction().cancel()`, its own `{ signal }`, an unmount).
 * Pass it on to `fetch` and `lx.*`, and check it before writing a result back:
 *
 * ```ts
 * import { definePage, type ActionContext } from '@lingxia/logic';
 *
 * export default definePage({
 *   data: { hits: [] as string[] },
 *   setup: (page) => ({
 *     actions: {
 *       async search(query: string, { signal }: ActionContext) {
 *         const res = await fetch(`https://example.com/search?q=${query}`, { signal });
 *         const hits: string[] = await res.json();
 *         if (!signal.aborted) page.set({ hits });
 *       },
 *       // Without a payload, the first parameter is `void`.
 *       async clear(_: void, { signal }: ActionContext) {
 *         if (!signal.aborted) page.set({ hits: [] });
 *       },
 *     },
 *   }),
 * });
 * ```
 */
export interface ActionContext {
  /** Aborts when the View cancels the call; the View's call has already rejected by then. */
  readonly signal: AbortSignal;
}

/** The View's arguments for an action: its payload alone, without the `ActionContext` the runtime adds. */
type ViewArgs<P> = P extends [infer Payload, ActionContext]
  ? (0 extends 1 & Payload ? [payload?: any]
    : [Payload] extends [void] ? [] : undefined extends Payload ? [payload?: Payload] : [payload: Payload])
  : P;

/**
 * What `definePage` returns, the page's type. `View<typeof page>` and
 * `t.app.page<typeof page>()` read `data` and `actions` from it; `lx.nav`
 * reads params and result. `data` holds the initial data at run time; the
 * rest is type-only.
 */
export interface PageDefinition<Data = unknown, Actions = unknown, Params = unknown, Result = unknown, Messages = unknown, Errors = unknown, OwnData = Data, Follow = {}> {
  /** The page's initial data. */
  readonly data: Data;
  /** The page's actions, as the View calls them. */
  readonly actions: ViewCallable<Actions>;
  /** What the page declares, for the type system only. */
  readonly __lxPage: {
    /** What it is opened with. */
    readonly params: Params;
    /** What it closes with. */
    readonly result: Result;
    /** What it sends its opener. */
    readonly messages: Messages;
    /** The actions as written, which `mount` calls directly. */
    readonly actions: Actions;
    /** What its actions fail with: its declared codes, then the framework's; `unknown` for any page. */
    readonly errors: unknown extends Errors ? unknown : PageError<Errors>;
    /** Its `data` without the followed keys, which only `page.update` and `page.set` change. */
    readonly ownData: OwnData;
    /** Its `follow` map. */
    readonly follow: Follow;
  };
}

/**
 * A failure a page's action can reject with, as the View receives it: each code `errors` declares
 * with its `data`, and every framework code. Narrow it with `isLxError(error, code)`.
 */
export type PageError<Errors = {}> =
  | { [C in keyof Errors & string]: Received<DeclaredFailure<C, Errors[C]>> }[keyof Errors & string]
  | { [C in LxErrorCode]: Received<LxFailure<C>> }[LxErrorCode];

type DeclaredFailure<C extends string, D> = Omit<LxFailure<C>, 'data'> &
  ([D] extends [undefined | void] ? { readonly data?: undefined } : { readonly data: D });

/** The View receives a failure as an error object, named as `LxError` names it. */
type Received<F> = F & { readonly name: LxError['name'] };

/** The keys of a page's error map that are not app codes. */
type NotAppCode<Errors> =
  | Exclude<keyof Errors, string>
  | { [K in keyof Errors & string]: [AppErrorCode<K>] extends [never] ? K : never }[keyof Errors & string];

/** The page's error map, as a type error when a key is not an app code. */
type ErrorCodesOnly<Errors> = [NotAppCode<Errors>] extends [never]
  ? unknown
  : { 'LingXia type error': `'${NotAppCode<Errors> & string}' is not an app error code: write upper snake case without E_, BRIDGE_ or VIEW_` };

/**
 * The Logic end of a channel a View opens with `useChannel`: an action
 * `ticker(params, channel: PageChannel<Tick, Command>)` sends `Tick`s and
 * receives `Command`s.
 */
export interface PageChannel<Send = unknown, Receive = unknown> {
  /** Send one payload to the View; throws `BRIDGE_STREAM_CLOSED` once the channel is closed. */
  send(payload: Send): void;
  /**
   * End the channel; pass `error` when it ends in failure, and the View's `closed` carries it.
   * @throws {E_INVALID_ARG} Under `lingxia dev` or the Runner, `error.code` is not an error code.
   */
  close<C extends string>(error?: LxFailure<C> & FailureCode<NoInfer<C>>): void;
  /**
   * Each payload the View sends, to every handler. Returns a function that removes the handler, as
   * `signal` aborting and the close do.
   */
  onData(handler: (payload: Receive) => void, options?: SignalOptions): () => void;
  /** Settles once, when either side ends the channel. Never rejects. */
  readonly closed: Promise<{
    /** The failure it ended in; absent when it ended cleanly. */
    readonly error?: LxError<ErrorCode>;
  }>;
}

/** A type error unless `C` is a framework code or an app's own; a code typed `string` passes. */
type FailureCode<C extends string> = string extends C
  ? unknown
  : C extends LxErrorCode
    ? unknown
    : [AppErrorCode<C>] extends [never]
      ? { 'LingXia type error': `'${C}' is not an error code: use an E_ code LingXia defines, or the app's own in upper snake case without E_, BRIDGE_ or VIEW_` }
      : unknown;

/** The params a page definition declares. */
export type ParamsOf<P> = P extends { readonly __lxPage: { readonly params: infer T } } ? T : never;
/** The result a page definition declares. */
export type ResultOf<P> = P extends { readonly __lxPage: { readonly result: infer T } } ? T : never;
/** The messages a page definition declares. */
export type MessagesOf<P> = P extends { readonly __lxPage: { readonly messages: infer T } } ? T : never;
/** What a page definition's actions fail with: its `PageError`. */
export type ErrorOf<P> = P extends { readonly __lxPage: { readonly errors: infer T } } ? T : never;

/** What every `definePage` form declares besides its behaviour. */
interface PageDeclarations<Data, Params, Result, Messages, Follow, Errors> {
  /** What the page is opened with: `type<{ id: string }>()`. */
  params?: Declared<Params>;
  /** What the page closes with. */
  result?: Declared<Result>;
  /** What the page sends its opener. */
  messages?: Declared<Messages>;
  /**
   * The app codes its actions throw, each with its `data`: `type<{ OUT_OF_STOCK: { sku: string } }>()`.
   * The View's `isLxError(error, 'OUT_OF_STOCK')` then types `data`; throw them as `new LxError(…)`.
   */
  errors?: Declared<Errors> & ErrorCodesOnly<NoInfer<Errors>>;
  /** The initial data, JSON only. */
  data?: Data & JsonData<Data>;
  /**
   * Data keys that show a `Live` (a store, `store.pick(…)`, a host `Live`), current from the first
   * frame until the page unloads: `follow: { plan: session.pick(s => s.plan) }`. Read-only in
   * `update` and `set`; change the source instead.
   */
  // NoInfer: without it, a page with no `data` infers its `Data` from `follow`'s keys.
  follow?: Follow & FollowKeysFree<NoInfer<Data>, Follow>;
}

/** What `follow` takes: data key to `Live`. */
type FollowMap = Record<string, Live<unknown>>;

/** A followed key that is also in `data`, as a type error. */
type FollowKeysFree<Data, Follow> = {
  [K in keyof Follow & keyof Data]: { 'LingXia type error': 'a followed key cannot also be in data' };
};

/** The data keys a page's `follow` adds, each the value its `Live` holds. */
type FollowedData<Follow> = { [K in keyof Follow]: Follow[K] extends Live<infer V> ? V : never };

/** A page's data with its followed keys. */
type WithFollowed<Data, Follow> = [keyof Follow] extends [never] ? Data : Data & FollowedData<Follow>;

/**
 * Define a page. Declare what it takes and returns at the top, then its
 * behaviour in one of two forms. `setup(page)` is the form for lifecycle
 * hooks and per-instance state: it runs once per instance, before `onLoad`,
 * and returns its hooks and `actions`. `actions: page => ({ … })` is the
 * short form for a page with only actions; it also runs once per instance.
 *
 * ```ts
 * export default definePage({
 *   params: type<{ id: string }>(),
 *   data: { order: null as Order | null },
 *   setup(page) {
 *     return {
 *       async onLoad({ id }) { const order = await load(id); page.update(d => { d.order = order; }); },
 *       actions: { close() { return page.close(); } },
 *     };
 *   },
 * });
 *
 * export default definePage({
 *   data: { count: 0 },
 *   actions: page => ({ bump() { page.update(d => { d.count += 1; }); } }),
 * });
 * ```
 */
export function definePage<
  Data extends object = {},
  Params = UndeclaredParams,
  Result = never,
  Messages = never,
  SetupActions extends object = {},
  DirectActions extends object = {},
  R = {},
  Follow extends FollowMap = {},
  Errors extends object = {},
  S = unknown,
  A = unknown,
>(definition: PageDeclarations<Data, Params, Result, Messages, Follow, Errors> & {
  /** Runs once per instance, before `onLoad`, and returns its hooks and `actions`. */
  setup?: S & ((page: PageApi<Data, Params, Result, Messages, Follow>) => ExactSetup<R> & PageSetup<Params, SetupActions> & R & SyncSetup<R>);
  /** Builds the actions once per instance (`page => ({ … })`), or gives a plain object of action functions when they need no `page`. Not with `setup`. */
  actions?: A & PageActionsInput<PageApi<Data, Params, Result, Messages, Follow>, DirectActions>;
} & ForbidSetupAndActions<NoInfer<S>, NoInfer<A>>): PageDefinition<WithFollowed<Data, Follow>, ResolvedPageActions<SetupActions, DirectActions, A>, Params, Result, Messages, Errors, Data, Follow>;
export function definePage(definition: { setup?: unknown; actions?: unknown }): unknown {
  if (definition === null || typeof definition !== 'object') {
    throw new TypeError('definePage takes { params?, result?, messages?, errors?, data?, setup? or actions? }');
  }
  if (definition.setup !== undefined && definition.actions !== undefined) {
    throw new TypeError('definePage: give setup or actions, not both; with setup, return actions from it');
  }
  Object.defineProperty(definition, Symbol.for('lingxia.page'), { value: true });
  return definition;
}

/** An App config with every key checked: a hook keeps its type, any other key becomes a named type error. */
type ExactApp<C> = {
  [K in keyof C]: K extends AppLifecycleName
    ? C[K]
    : Lowercase<K & string> extends Lowercase<AppLifecycleName>
      ? { 'LingXia type error': `'${K & string}' differs only in case from a lifecycle hook` }
      : { 'LingXia type error': `'${K & string}' is not an App hook; keep app state in a module or defineStore` };
};

const APP_HOOKS: readonly string[] = ['onLaunch', 'onOpen', 'onShow', 'onHide', 'onScreenshot', 'onError'];

/**
 * Define the lxapp's application entry (`lxapp.ts`): its lifecycle hooks and nothing else.
 * Hooks run with `this` undefined; state lives in a module or a store.
 *
 * @example
 * ```ts
 * import { defineApp } from '@lingxia/logic';
 *
 * export default defineApp({
 *   onLaunch() {},
 *   onOpen({ page }) {
 *     return page === 'checkout' && !session.get().userId ? { page: 'sign-in' } : undefined;
 *   },
 * });
 * ```
 */
export function defineApp<C extends AppConfig>(config: C & ExactApp<C> & ThisType<void>): AppConfig {
  if (config === null || typeof config !== 'object') {
    throw new TypeError('defineApp takes an app configuration object');
  }
  for (const key of Object.keys(config)) {
    if (!APP_HOOKS.includes(key)) {
      throw new TypeError(`defineApp: '${key}' is not an App hook; keep app state in a module or defineStore`);
    }
  }
  Object.defineProperty(config, Symbol.for('lingxia.app'), { value: true });
  return config;
}

/** Top-level `actions`: a factory taking `page` or a plain map of action functions. */
type PageActionsInput<Page, Actions> =
  | ((page: Page) => Actions & ThisType<void> & SyncActions<Actions>)
  | (Actions & { readonly arguments?: never } & ThisType<void>);

/** Picks `actions` when given directly, else the `actions` returned from `setup`. */
type ResolvedPageActions<SetupActions, DirectActions, A> = unknown extends A
  ? SetupActions
  : A extends (...args: never[]) => unknown
    ? DirectActions
    : A;

/** Rejects an `async` `actions(page)` factory. */
type SyncActions<A> = A extends PromiseLike<unknown>
  ? { 'LingXia type error': 'actions(page) is synchronous; start async work in an action' }
  : unknown;

/** Rejects passing both `setup` and top-level `actions`. */
type ForbidSetupAndActions<S, A> = unknown extends S
  ? unknown
  : unknown extends A
    ? unknown
    : { setup?: { 'LingXia type error': 'give setup or actions, not both; with setup, return actions from it' } };

export type { JsonValue };

export type * from './sensors.js';
