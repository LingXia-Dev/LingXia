import type {
  DeepReadonly,
  DeviceOrientation,
  Lx,
  MessageIn,
  MessageOut,
  NavigationBarPatch,
  NavOutcome,
  PageEnvContext,
  PageSurface,
  SignalOptions,
  UnhandledFailure,
} from "./dist/index.js";
import type { ActionContext, PageApi, PageDefinition } from "@lingxia/logic/page";
import type { LiveValue } from "./dist/testing/mock.js";

export { createChannelMock, createLxMock, liveValue } from "./dist/testing/mock.js";
export type { ChannelMock, LiveValue, LxMockOverrides } from "./dist/testing/mock.js";

/** Replaces the `lx` that Logic modules imported from `@lingxia/logic` see, in a Node test. */
export declare function setLx(value: Lx | undefined): void;

/** Installs or removes (`null`) a mock handler map returned by `requirePlugin(alias)` in Node tests. */
export declare function setPluginMock(
  alias: string,
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  handlers: Record<string, (...args: any[]) => unknown> | null | undefined,
): void;

/** Clears all plugin mocks installed via `setPluginMock` in Node tests. */
export declare function clearPluginMocks(): void;

type Declared<D> = D extends { readonly __lxPage: infer P } ? P : never;
type ParamsOf<D> = Declared<D> extends { readonly params: infer P } ? P : never;
type ResultOf<D> = Declared<D> extends { readonly result: infer R } ? R : never;
type MessagesOf<D> = Declared<D> extends { readonly messages: infer M } ? M : never;
type ActionsOf<D> = Declared<D> extends { readonly actions: infer A } ? { readonly [K in keyof A]: MountedAction<A[K]> } : never;
/** An action as a test calls it: an `ActionContext` it takes second may be left out, and `mount` passes one. */
type MountedAction<F> = F extends (...args: infer P) => infer R
  ? P extends [infer Payload, ActionContext]
    ? ([Payload] extends [void] ? (payload?: Payload, context?: ActionContext) => R : (payload: Payload, context?: ActionContext) => R)
    : F
  : F;
type DataOf<D> = D extends { readonly data: infer Data } ? Data : never;
// The page's own API: `update` and `set` reach its data, never a followed key.
type ApiOf<D> = Declared<D> extends {
  readonly params: infer P; readonly result: infer R; readonly messages: infer M; readonly ownData: infer O; readonly follow: infer F;
}
  ? PageApi<O, P, R, M, F>
  : never;

/** Mock opener handle exposed at `page.opener` when testing a page opened via `lx.nav.open`. */
export interface MountOpener<Messages = never> {
  send?(message: MessageOut<Messages>): void;
  onMessage?(handler: (message: MessageIn<Messages>) => void, options?: SignalOptions): () => void;
}

/** Mock surface handle exposed at `page.surface` when testing a float, aside, or window page. */
export type MountSurface = Partial<Omit<PageSurface, "opened" | "result" | "send" | "onMessage">>;

/** How `mount` opens the page. */
export interface MountOptions<Params, Messages = never> {
  /** What the page is opened with; `onLoad` and `page.params` receive it. */
  params?: Params;
  /**
   * The `lx` the page sees, such as one from `createLxMock`; isolated per mounted page via
   * `AsyncLocalStorage` so concurrent `mount()` calls can use independent mocks, and restored by `unmount`.
   */
  lx?: Lx;
  /**
   * Mocked `requirePlugin(alias)` implementations visible while this page is mounted; removed on
   * `unmount`.
   */
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  plugins?: Record<string, Record<string, (...args: any[]) => unknown>>;
  /**
   * The page name `page.name` reports.
   * @default 'page'
   */
  name?: string;
  /**
   * The `page.env` fields to change from a phone's: `compact`, no dock.
   * @example
   * ```ts
   * await mount(page, { env: { sizeClass: 'regular', canDock: true } });
   * ```
   */
  env?: Partial<PageEnvContext>;
  /**
   * `false` opens it as a preloaded tab: `setup` runs with `page.visible` false, and `onLoad`,
   * `onShow` and `onReady` wait for the first `show()`.
   * @default true
   */
  visible?: boolean;
  /**
   * Whether the host window has focus as the page opens, for `page.focused`; `setFocused` changes it.
   * @default true
   */
  focused?: boolean;
  /** Mock `page.opener` channel for pages opened by another page. */
  opener?: MountOpener<Messages>;
  /** Mock `page.surface` handle for pages presented in an aside, float, or window surface. */
  surface?: MountSurface;
  /**
   * `'allow'` lets `unmount` resolve with timers the page left running; rare, for a test about
   * something else. They are stopped either way.
   * @default 'fail'
   */
  leakedTimers?: "fail" | "allow";
  /**
   * `'allow'` lets `unmount` resolve after unhandled failures, for a test that asserts them through
   * `failures`.
   * @default 'fail'
   */
  unhandled?: "fail" | "allow";
}

/** A page `mount` opened in Node. */
export interface MountedPage<D extends PageDefinition> {
  /** The page's current `data`, after every `page.update` so far. */
  readonly data: DeepReadonly<DataOf<D>>;
  /**
   * The page's actions as it wrote them: a sync action returns, an async generator streams. One
   * called without a second argument gets `{ signal }` as from the View, a signal that never aborts.
   */
  readonly actions: ActionsOf<D>;
  /** The object `setup` received. */
  readonly page: ApiOf<D>;
  /**
   * What `page.env` reads; `set` plays a window resize, and the page's `env.watch` callbacks run.
   * @example
   * ```ts
   * mounted.env.set({ ...mounted.env.get(), sizeClass: 'regular' });
   * ```
   */
  readonly env: LiveValue<PageEnvContext>;
  /** Whether `page.close()` (or `page.surface.close()`) has closed the page. */
  readonly closed: boolean;
  /** Settled opener outcome once the page closes or unmounts, or `null` while still open. */
  readonly result: NavOutcome<[ResultOf<D>] extends [never] ? unknown : ResultOf<D>> | null;
  /** Patches passed to `page.navigationBar.update(...)`, in call order. */
  readonly navigationBar: readonly NavigationBarPatch[];
  /** Current orientation lock set via `page.orientation.lock(...)`, or `null` when unlocked. */
  readonly orientation: DeviceOrientation | null;
  /**
   * Run `onShow`. The first show of a page mounted with `visible: false` enters it: `onLoad`, `onShow`,
   * then `onReady`.
   */
  show(): Promise<void>;
  /**
   * Give the open page `params`, as a tab switch, a `reuse` or a notification does: `onParams` runs.
   * A page mounted with `visible: false` and not shown yet loads with them.
   * @example
   * ```ts
   * await mounted.hide();
   * await mounted.giveParams({ item: '7' });
   * await mounted.show();
   * ```
   */
  giveParams(params: ParamsOf<D>): Promise<void>;
  /** Run `onHide`. */
  hide(): Promise<void>;
  /** Change the host window's focus state for `page.focused` watchers. */
  setFocused(focused: boolean): void;
  /**
   * Pull to refresh: run `onRefresh` as a pull does; rejects with what it throws, and with
   * `E_INVALID_STATE` when the page has no `onRefresh`, as a device does without `pullToRefresh`.
   */
  refresh(): Promise<void>;
  /**
   * Move the page's clock on by `ms`: each `page.after`/`page.every` due by then runs, in order,
   * and settles before the next. `hide()` pauses `every`, `show()` resumes it.
   */
  advance(ms: number): Promise<void>;
  /**
   * Failures this page left unhandled (hooks, page timers), as `App.onError` would get them but
   * never merged. `unmount` rejects listing them unless `unhandled: 'allow'`.
   */
  readonly failures: readonly UnhandledFailure[];
  /**
   * Abort `page.signal`, run `onUnload`, and put back the `lx` that was there before. A timer the
   * page started and left running leaks in the app, so it is stopped and `unmount` rejects naming
   * where it started. A second call does nothing.
   */
  unmount(): Promise<void>;
  /** `unmount`, for `await using mounted = await mount(page)` (Node 20.4+, TS lib `esnext.disposable`). */
  [Symbol.asyncDispose](): Promise<void>;
}

/**
 * Run a `definePage` page in Node with the real page runtime: `setup`, then
 * `onLoad`, `onShow` and `onReady`. The View is not rendered; `page.update`
 * changes `data` at once. If a hook throws, the page is unmounted and the
 * error rethrown.
 * @example
 * ```ts
 * const mounted = await mount(page, { params: { id: '7' }, lx: createLxMock({ pick: { file } }) });
 * await mounted.actions.attach();
 * ```
 */
export declare function mount<D extends PageDefinition>(
  definition: D,
  options?: MountOptions<ParamsOf<D>, MessagesOf<D>>,
): Promise<MountedPage<D>>;
