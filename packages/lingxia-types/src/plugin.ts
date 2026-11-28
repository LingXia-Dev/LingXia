import type {
  ConfiguredPageName,
  JsonData,
  JsonValue,
  Live,
  NavCurrent,
  NavMessages,
  NavParams,
  NavResult,
  PageHandle,
  PageTarget,
} from './generated/logic.js';

declare global {
  /** Augmented in `.lingxia/logic-types/pages.generated.d.ts` inside `lxplugin` projects. */
  // eslint-disable-next-line @typescript-eslint/no-empty-object-type
  interface LxRuntimeScope {}

  /** Augmented in `.lingxia/logic-types/pages.generated.d.ts` from `lxapp.json` `"plugins"`. */
  // eslint-disable-next-line @typescript-eslint/no-empty-object-type
  interface LxAppPlugins {}
}

/** Alias names declared under `"plugins"` in `lxapp.json`, or `string` before type generation. */
export type PluginAlias = keyof LxAppPlugins extends never
  ? string
  : Extract<keyof LxAppPlugins, string>;

/** Exported API surface of a declared plugin alias. */
export type ResolvedPlugin<Alias extends string> = Alias extends keyof LxAppPlugins
  ? LxAppPlugins[Alias]
  : // eslint-disable-next-line @typescript-eslint/no-explicit-any
    Record<string, (...args: any[]) => Promise<any>>;

/** Defines the public API exported by an `lxplugin`'s `lxplugin.ts` default export. */
export function definePlugin<T extends object>(api: T): T {
  return api;
}

/** Standard cancellation value returned by `lx.plugin.open` when a flow ends without a result. */
export interface PluginCanceledResult {
  /** Fixed cancellation marker (`'canceled'`). */
  readonly status: 'canceled';
}

/**
 * Type guard that checks whether a plugin flow result resolved as canceled (`{ status: 'canceled' }`).
 * Useful when the plugin's own result object does not define a `status` discriminant.
 */
export function isPluginCanceled(value: unknown): value is PluginCanceledResult {
  return (
    typeof value === 'object' &&
    value !== null &&
    (value as { status?: unknown }).status === 'canceled'
  );
}

/** Launch options passed to `lx.plugin.open(page, options)`. */
export interface PluginOpenOptions<Params = Record<string, JsonValue>> {
  /** Initial parameters delivered to the plugin entry page's `onLoad`. */
  readonly params?: Params;
}

type PluginOpenRest<N extends ConfiguredPageName> = {} extends NavParams<N>
  ? [options?: PluginOpenOptions<NavParams<N>>]
  : [options: {
      /** Initial parameters delivered to the plugin entry page's `onLoad`. */
      readonly params: NavParams<N>;
    }];

type PluginFlowResult<N extends ConfiguredPageName> = [NavResult<N>] extends [never]
  ? JsonValue
  : [NavResult<N>] extends [void]
    ? JsonValue
    : NavResult<N>;

/** Flow lifecycle API exposed at `lx.plugin` inside an `lxplugin`. */
export interface PluginFlowApi {
  /**
   * Pushes a page owned by this plugin onto the host lxapp's navigation stack and resolves when
   * the flow closes (`lx.plugin.close(result)`) or cancels (`{ status: 'canceled' }`).
   *
   * When `page` declares `result: type<T>()` in `definePage(...)`, the resolved value type is
   * inferred automatically from that page.
   *
   * @throws {E_INVALID_STATE} The host lxapp is hidden or another plugin flow is already open.
   * @throws {E_NOT_FOUND} `page` is not declared in `lxplugin.json`.
   */
  open<N extends ConfiguredPageName>(
    page: N,
    ...options: PluginOpenRest<N>
  ): Promise<PluginFlowResult<N> | PluginCanceledResult>;

  /**
   * Explicit result-type overload for `lx.plugin.open<Result>(page, options)` when the entry page
   * does not declare `result: type<...>()` or a custom flow result type is preferred.
   */
  open<Result, N extends ConfiguredPageName = ConfiguredPageName>(
    page: N,
    ...options: PluginOpenRest<N>
  ): Promise<Result | PluginCanceledResult>;

  /**
   * Pops all pages of this plugin's active flow from the host stack and settles the `open()`
   * promise (`result` when provided, or `{ status: 'canceled' }` when omitted).
   * @throws {E_INVALID_ARG} `result` is not JSON-serializable.
   */
  close<Result = JsonValue>(result?: Result & JsonData<Result>): Promise<void>;
}

/** Target passed to `lx.nav.go` inside an `lxplugin` (scoped strictly to this plugin's pages). */
export type PluginNavTarget<N extends ConfiguredPageName = ConfiguredPageName> = PageTarget<N>;

/** Scoped navigation namespace exposed at `lx.nav` inside an `lxplugin`. */
export interface PluginNavApi {
  /** Push a page owned by this plugin while its flow is open. */
  go<N extends ConfiguredPageName>(target: PageTarget<N>): PageHandle<NavResult<N>, NavMessages<N>>;
  /** Return to the topmost open instance of a plugin page within the active flow, or open it. */
  go<N extends ConfiguredPageName>(
    target: PageTarget<N>,
    options: {
      /** Return to the topmost open instance within this plugin's flow. */
      readonly reuse: true;
      /** With no open instance, replace the current plugin page instead of pushing. */
      readonly replace?: boolean;
    },
  ): Promise<void>;
  /** Replace the current plugin page within the active flow. */
  go<N extends ConfiguredPageName>(
    target: PageTarget<N>,
    options: {
      /** Replace instead of push. */
      readonly replace: true;
    },
  ): Promise<void>;
  /** Pop `n` pages within this plugin's active flow, stopping at the flow's entry page. */
  back(n?: number): Promise<void>;
  /** Topmost active page of this plugin, or `null` when no page of this plugin is on top. */
  readonly current: Live<NavCurrent | null>;
}

/** App metadata and plugin-catalogue localization exposed at `lx.app` inside an `lxplugin`. */
export type PluginAppApi = Omit<globalThis.Lx['app'], 'update' | 'tabBar' | 'moreActions'>;

/** Scoped `lx` runtime surface seen by code inside an `lxplugin`. */
export type PluginLx = Omit<
  globalThis.Lx,
  'nav' | 'app' | 'surface' | 'shell' | 'host' | 'automation' | 'terminal'
> & {
  /** Plugin page flow control (`open` and `close`). */
  readonly plugin: PluginFlowApi;
  /** Plugin-scoped page stack navigation. */
  readonly nav: PluginNavApi;
  /** Host app metadata (`info`, `language`, `appearance`) and plugin `i18n/` (`t`). */
  readonly app: PluginAppApi;
};

/** Active `lx` runtime type for the current project (`PluginLx` in an `lxplugin`, `Lx` in an `lxapp`). */
export type LxResolvedScope = 'plugin' extends keyof LxRuntimeScope ? PluginLx : globalThis.Lx;
