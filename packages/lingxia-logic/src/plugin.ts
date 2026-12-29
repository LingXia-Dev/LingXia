import type {
  ConfiguredPageName,
  GoOptions,
  JsonData,
  JsonValue,
  Live,
  Lx,
  NavCurrent,
  NavMessages,
  NavResult,
  SurfaceSize,
  PageHandle,
  PageTarget,
  SurfaceFloatPosition,
  SurfaceInteraction,
  WindowChrome,
} from './generated/logic.js';
import type { LxAppPlugins, LxRuntimeScope } from './internal/registry.js';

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
  if (api === null || typeof api !== 'object' || Array.isArray(api)) {
    throw new TypeError('definePlugin takes an object of plugin methods');
  }
  for (const [key, value] of Object.entries(api)) {
    if (typeof value !== 'function') {
      throw new TypeError(`definePlugin: '${key}' must be a function`);
    }
  }
  Object.defineProperty(api, Symbol.for('lingxia.plugin'), { value: true });
  return Object.freeze(api);
}

/** How a plugin entry page is shown by `lx.plugin.open`: as `placement` takes it in `lx.nav.open`. */
export type PluginPlacement = 'main' | 'float' | 'window';

/** Where `lx.plugin.open` shows the flow's entry page: pushed on the main stack, a float, or a window. */
export type PluginOpenOptions =
  | {
      /** Push onto the host lxapp's main stack (default). */
      readonly placement?: 'main';
      readonly position?: never;
      readonly size?: never;
      readonly interaction?: never;
      readonly chrome?: never;
    }
  | {
      /** Present as a floating overlay over the host lxapp. */
      readonly placement: 'float';
      /** Where the float anchors (`'center' | 'bottom' | 'left' | 'right' | 'top'`). */
      readonly position?: SurfaceFloatPosition;
      /** Float size hint (logical px or percentage). */
      readonly size?: SurfaceSize;
      /** Backdrop / dismissal interaction rules. */
      readonly interaction?: SurfaceInteraction;
      readonly chrome?: never;
    }
  | {
      /**
       * A separate desktop window. Where the host has no windows it throws `E_NOT_SUPPORTED`
       * (`reason: 'placementUnsupported'`); pass `['window', 'float']` to fall back.
       */
      readonly placement: 'window';
      /** Window decoration (`'system'` or `'full'`). */
      readonly chrome?: WindowChrome;
      /** Window size in logical pixels. */
      readonly size?: SurfaceSize;
      /** Window interaction rules. */
      readonly interaction?: SurfaceInteraction;
      readonly position?: never;
    }
  | {
      /**
       * An ordered preference: the first placement the host can realize wins.
       * Placement-specific options that do not apply to the chosen placement are ignored.
       */
      readonly placement: readonly PluginPlacement[];
      readonly position?: SurfaceFloatPosition;
      readonly size?: SurfaceSize;
      readonly interaction?: SurfaceInteraction;
      readonly chrome?: WindowChrome;
    };

type PluginFlowValue<N extends ConfiguredPageName> = [NavResult<N>] extends [never]
  ? JsonValue
  : [NavResult<N>] extends [void]
    ? JsonValue
    : NavResult<N>;

/** How a plugin flow ended: `ok` with what `lx.plugin.close(value)` gave, or `canceled` without one. */
export type PluginFlowResult<R = JsonValue> =
  | {
      /** The flow closed with a value. */
      readonly status: 'ok';
      /** What `lx.plugin.close(value)` passed. */
      readonly value: R;
    }
  | {
      /** The flow ended without a value: closed without one, or its pages left another way. */
      readonly status: 'canceled';
    };

/** Flow lifecycle API exposed at `lx.plugin` inside an `lxplugin`. */
export interface PluginFlowApi {
  /**
   * Show a page owned by this plugin, as `options.placement` says, and settle when the flow ends:
   * `ok` with `lx.plugin.close(value)`'s value, or `canceled`. When `page` declares
   * `result: type<T>()` in `definePage(...)`, `value` is typed from it.
   * @example
   * ```ts
   * const outcome = await lx.plugin.open({ page: 'confirm', params: { amount: 12 } }, { placement: 'float' });
   * if (outcome.status === 'ok') use(outcome.value);
   * ```
   * @throws {E_INVALID_STATE} The host lxapp is hidden or another plugin flow is already open.
   * @throws {E_NOT_FOUND} `page` is not declared in `lxplugin.json`.
   * @supports nav.window
   * @throws {E_NOT_SUPPORTED} `placement: 'window'` where the host has no windows: `reason` `'placementUnsupported'`.
   */
  open<N extends ConfiguredPageName>(
    target: PageTarget<N>,
    options?: PluginOpenOptions,
  ): Promise<PluginFlowResult<PluginFlowValue<N>>>;

  /** As above, with the flow's value type given when the entry page declares none. */
  open<Result, N extends ConfiguredPageName = ConfiguredPageName>(
    target: PageTarget<N>,
    options?: PluginOpenOptions,
  ): Promise<PluginFlowResult<Result>>;

  /**
   * Ends this plugin's flow in front, closing all its pages, and settles what opened it: `ok`
   * with `result` when given, `canceled` without. A page the host opened over the plugin's own
   * flow is in front of it.
   * @throws {E_INVALID_ARG} `result` is not JSON-serializable.
   */
  close<Result = JsonValue>(result?: Result & JsonData<Result>): Promise<void>;
}

/** Target passed to `lx.nav.go` and `lx.plugin.open` inside an `lxplugin` (scoped strictly to this plugin's pages). */
export type PluginNavTarget<N extends ConfiguredPageName = ConfiguredPageName> = PageTarget<N>;

/** Scoped navigation namespace exposed at `lx.nav` inside an `lxplugin`: `lx.nav` limited to this plugin's pages. */
export interface PluginNavApi {
  /**
   * Go to a page owned by this plugin while its flow is open, and settle once it is on screen:
   * pushed, or as `options` say. `reuse` and `replace` stay within the flow.
   */
  go<N extends ConfiguredPageName>(target: PageTarget<N>, options?: GoOptions): Promise<void>;
  /** Push a page owned by this plugin and return its handle at once (`.opened`, `.result`, `.send`, `.onMessage`, `.close`). */
  open<N extends ConfiguredPageName>(target: PageTarget<N>): PageHandle<NavResult<N>, NavMessages<N>>;
  /** Pop `n` pages within this plugin's active flow, stopping at the flow's entry page. */
  back(n?: number): Promise<void>;
  /** Topmost active page of this plugin, or `null` when no page of this plugin is on top. */
  readonly current: Live<NavCurrent | null>;
}

/** App metadata and plugin-catalogue localization exposed at `lx.app` inside an `lxplugin`. */
export type PluginAppApi = Omit<Lx['app'], 'update' | 'tabBar' | 'moreActions'>;

/** Scoped `lx` runtime surface seen by code inside an `lxplugin`. */
export type PluginLx = Omit<
  Lx,
  'nav' | 'app' | 'host' | 'control'
> & {
  /** `undefined`, except from `setup` on in a page of this plugin that native code opened. */
  readonly control?: {
    /** The saved language preference for the whole product. */
    readonly preferences: Pick<Lx['control']['preferences'], 'language'>;
  };
  /** Plugin page flow control (`open` and `close`). */
  readonly plugin: PluginFlowApi;
  /** Plugin-scoped page stack navigation. */
  readonly nav: PluginNavApi;
  /** Host app metadata (`info`, `language`, `appearance`) and plugin `i18n/` (`t`). */
  readonly app: PluginAppApi;
};

/** Active `lx` runtime type for the current project (`PluginLx` in an `lxplugin`, `Lx` in an `lxapp`). */
export type LxResolvedScope = 'plugin' extends keyof LxRuntimeScope ? PluginLx : Lx;
