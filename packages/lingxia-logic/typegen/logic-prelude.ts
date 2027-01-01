// Keep generic TypeScript-only aliases, correlated overloads, and types owned
// by external Rong modules in this generated prelude.
import type { LxErrorCode, LxFailure } from '../error.js';
import type { LxAppMessages, LxAppPageTypes, LxAppPages, LxAppTabs, LxStorageSchema } from '../internal/registry.js';
declare const appDownloadPathBrand: unique symbol;
declare const systemDownloadsPathBrand: unique symbol;
declare const undeclaredParamsBrand: unique symbol;
/** Managed paths and relative userdata paths; system Downloads references are excluded. */
export type ManagedPath = string & { readonly [systemDownloadsPathBrand]?: never };

/** Lifecycle hook names a `defineApp({...})` config may declare. */
export type AppLifecycleName = keyof AppConfig;

type PageReadonlyDepth = [never, 0, 1, 2, 3, 4, 5, 6];

type PagePrimitive = string | number | boolean | bigint | symbol | null | undefined;

/**
 * Deep readonly view of page `data`. Static only — the runtime object is not
 * frozen.
 */
export type DeepReadonly<T, D extends number = 6> = [D] extends [never]
  ? T
  : T extends PagePrimitive
    ? T
    : T extends Function
      ? T
      : T extends readonly unknown[]
        ? { readonly [K in keyof T]: DeepReadonly<T[K], PageReadonlyDepth[D]> }
        : T extends object
          ? { readonly [K in keyof T]: DeepReadonly<T[K], PageReadonlyDepth[D]> }
          : T;

/** A value that changes. `watch` calls back with the current value at once, then on changes. A nested store write supersedes any remaining notifications for the previous value. */
export interface Live<T> {
  /** The value now. */
  get(): T;
  /**
   * Follow it, starting with the current value; returns an unsubscribe. The
   * first callback runs before `watch` returns, so the unsubscribe is not yet
   * bound inside it.
   */
  watch(callback: (value: T) => unknown, options?: SignalOptions): () => void;
}

/**
 * Where `lx.network.download` writes, chosen by `to`:
 *
 * - omitted: a temporary file this lxapp owns
 * - a path: durable output under `lx://userdata` (relative paths resolve there)
 * - `'downloads'`: the user's Downloads folder, which needs the host's
 *   downloads grant
 */
export type DownloadOptions = AppDownloadOptions | DownloadsDownloadOptions;

/** A download into a temporary file this lxapp owns. */
export type AppTempDownloadResult = Extract<AppDownloadResult, { storage: 'temp' }>;
/** A download into a durable file under `lx://userdata`. */
export type AppPersistedDownloadResult = Extract<AppDownloadResult, { storage: 'userdata' }>;

/** How far a task has got. */
export interface TransferProgress {
  /** Units done: bytes for a transfer. */
  readonly loaded: number;
  /** Units in all, when known. */
  readonly total?: number;
  /** `loaded / total`, `0` to `1`; present only when `total` is known. */
  readonly fraction?: number;
}

/**
 * A running operation. Iterate it for progress; the iteration returns the
 * result, so a streaming page action can `return yield* task`. One consumer
 * iterates; leaving the iteration early cancels a task that can be canceled.
 */
export interface Task<P = TransferProgress, R = unknown> extends AsyncIterable<P> {
  /**
   * Resolves with the result; rejects with the failure.
   * @throws {E_ABORT} The task was canceled.
   */
  readonly result: Promise<R>;
  [Symbol.asyncIterator](): AsyncIterator<P, R, undefined>;
}

/** A task the caller can cancel. */
export interface CancelableTask<P = TransferProgress, R = unknown> extends Task<P, R> {
  /** Requests cancellation; `result` then rejects as canceled, unless the task already ended. */
  cancel(): void;
}

/** A running download: progress, its result, and pause, resume and cancel. */
export interface DownloadTask<TResult extends DownloadResult = DownloadResult>
  extends CancelableTask<TransferProgress, TResult> {
  /** Pauses a running download; does nothing in any other state. Rejects when the platform cannot pause. */
  pause(): Promise<void>;
  /** Resumes a paused download from where it stopped; does nothing in any other state. */
  resume(): Promise<void>;
}

/**
 * What `onLoad` of a page that declares no `params` receives: whatever query arrived (an App
 * Link's, say). Navigation inside the lxapp passes it none.
 */
export type UndeclaredParams = PageParams & { readonly [undeclaredParamsBrand]?: never };

/** What page `N` loads with, an undeclared App Link query included; `NavParams<N>` is what navigation may pass. */
export type PageParamsOf<N> = N extends keyof LxAppPageTypes
    ? LxAppPageTypes[N] extends { readonly __lxPage: { readonly params: infer T } } ? T : PageParams
    : PageParams;

/** What navigation may pass page `N`: none when it declares none, where `PageParamsOf<N>` still takes a query. */
export type NavParams<N> = typeof undeclaredParamsBrand extends keyof PageParamsOf<N> ? Record<string, never> : PageParamsOf<N>;

/** The result page `N` declares; any JSON value before the registry exists. */
export type NavResult<N> = N extends keyof LxAppPageTypes
    ? LxAppPageTypes[N] extends { readonly __lxPage: { readonly result: infer T } } ? T : JsonValue
    : JsonValue;

/** The messages page `N` declares as `{ in, out }`; undeclared when it has none. */
export type NavMessages<N> = N extends keyof LxAppPageTypes
    ? LxAppPageTypes[N] extends { readonly __lxPage: { readonly messages: infer M } } ? M : never
    : never;

/** What the opener sends to a page declaring `messages: type<{ in; out }>()`; anything when undeclared. */
export type MessageIn<M> = [M] extends [never] ? unknown : M extends { in: infer I } ? I : never;
/** What such a page sends back to its opener; anything when undeclared. */
export type MessageOut<M> = [M] extends [never] ? unknown : M extends { out: infer O } ? O : never;

/** How `lx.nav.go` moves the main stack to a page; any combination is allowed. */
export type GoOptions = {
    /**
     * Return to the page's topmost open instance: the pages above it close as `back(n)` closes
     * them (`onUnload`, results canceled), and `params` become its params and reach its
     * `onParams`, also when it is on top already. With none open, the page opens as the other
     * options say. The instance keeps its opener.
     */
    reuse?: boolean;
    /** Replace the current page instead of pushing; the new page inherits its opener and pending result. With `reuse`, only when no instance is open. */
    replace?: boolean;
};

/** A page to push or replace. `params` is required when the page's declared params have a required key. */
export type PageTarget<N = ConfiguredPageName> = {
    /** A page this lxapp declares. */
    page: N;
    tab?: never;
    app?: never;
    url?: never;
    declared?: never;
}
    & ({} extends NavParams<N> ? {
        /** The page's params, as its `definePage` declares them. */
        params?: NavParams<N>;
    } : {
        /** The page's params, as its `definePage` declares them. */
        params: NavParams<N>;
    });

/** `lx.nav.current`: a page and its params, one member per configured page. */
export type NavCurrent = { [N in ConfiguredPageName]: {
    /** The page's name in `lxapp.json`. */
    page: N;
    /** The instance's current params. */
    params: PageParamsOf<N>;
} }[ConfiguredPageName];

/** A navigation target that switches to one of this lxapp's tabs. */
export type TabTarget<N = TabName> = {
    /** A tab root of this lxapp. */
    tab: N;
    page?: never;
    app?: never;
    url?: never;
    declared?: never;
    /** The tab page's params from now on: its `onParams` hears them, or its `onLoad` on the first visit. */
    params?: TabParams<N>;
};

/** A tab page's params; a tab whose page declares a required one cannot be switched to with them. */
export type TabParams<N> = {} extends NavParams<N> ? NavParams<N>
    : { 'LingXia type error': `tab '${N & string}' declares a required param; a tab's params must all be optional` };

/**
 * A page's handle, returned at once by `lx.nav.open`.
 * It is not a promise: await `.opened` to wait for the page.
 */
export type PageHandle<R = JsonValue, M = never> = {
    /**
     * Settles when the page is on screen; rejects when it could not open.
     * @throws {E_ABORT} `close()` was called first.
     */
    readonly opened: Promise<void>;
    /**
     * Settles once, when the page is closed (before its `onUnload`); `canceled` when it never
     * opened because of `close()`. Rejects with `opened`'s error when the page could not open.
     */
    readonly result: Promise<{
        /** The page gave a result. */
        status: 'ok';
        /** What it set by `setResult` or `close(value)`. */
        value: R;
    } | Extract<PageResult, { status: 'canceled' }>>;
    /**
     * Delivers `message` to the page's `page.opener.onMessage` handlers, at
     * once and uncopied. Until the page first subscribes, messages wait for it.
     */
    send(message: MessageIn<M>): void;
    /** Receives what the page sends with `page.opener.send`. Returns a function that removes the handler. */
    onMessage(handler: (message: MessageOut<M>) => unknown, options?: SignalOptions): () => void;
    /**
     * Leave the page. Called before `opened` settles, it stops the open instead.
     * @throws {E_INVALID_STATE} A pushed page that is not on top.
     */
    close(): Promise<void>;
};

/** A page opened as a float or a window: its handle plus the surface's controls. */
export type PageSurface<R = JsonValue, M = never> = PageHandle<R, M> & Omit<SurfaceBase, 'close' | 'opened'> & SurfaceShowable & {
    /** One of this lxapp's pages. */
    readonly kind: 'page';
    /** Where it is shown. */
    readonly placement: 'float' | 'window';
};

/** How `lx.control.workspace.get` finds a live surface: by an lxapp's id or a declaration. */
export type SurfaceQuery = {
    /** An lxapp live as a surface of its own, declared or not. */
    app: string;
    key?: never;
    declared?: never;
} | {
    /** A declaration's id. */
    declared: string;
    /** Which instance, as `openDeclared(id, { key })` named it. */
    key?: string;
    app?: never;
};

/** What `lx.control.workspace.get` finds for query `Q`, or `undefined` when it is not live. */
export type SurfaceFound<Q> = (Q extends { declared: string } ? DeclaredSurface | AppSurface : AppSurface) | undefined;

/** A key from the lxapp's `i18n/` catalogues (or `string` until the build generates `LxAppMessages`). */
export type MessageKey = keyof LxAppMessages extends never ? string : keyof LxAppMessages & string;
/** Alias for {@link MessageKey}. */
export type LxAppMessageKey = MessageKey;

/** A key from `LxAppMessages` that takes no required ICU arguments (safe for dynamic 1-arg `lx.app.t(key)`). */
export type PlainMessageKey = keyof LxAppMessages extends never
  ? string
  : {
      [K in keyof LxAppMessages & string]: {} extends LxAppMessages[K] ? K : never;
    }[keyof LxAppMessages & string];

/** `lx.app.t`'s key and arguments, checked against `LxAppMessages` once the build generates it. */
export type LxAppMessageCall = keyof LxAppMessages extends never
  ? readonly [key: string, args?: Readonly<Record<string, unknown>>]
  :
      | {
          [K in keyof LxAppMessages & string]: {} extends LxAppMessages[K]
            ? readonly [key: K, args?: LxAppMessages[K]]
            : readonly [key: K, args: LxAppMessages[K]];
        }[keyof LxAppMessages & string]
      | readonly [key: PlainMessageKey];

export interface LxAppApi {
  /** The language this lxapp renders in: the product's, narrowed to its lxapp.json `languages`. */
  readonly language: AppLanguageApi;
  /** The light/dark scheme this lxapp renders in. */
  readonly appearance: AppAppearanceApi;
}

/** `lx.nav`: move this lxapp's page stack, or open pages, apps and URLs in shell placements. */
/**
 * At startup, stack moves fail with `E_INVALID_STATE` while `onLaunch` and `onOpen` decide (up to 1.5 s together): return the page instead.
 * After the decision, moves wait for the first page.
 *
 * Stack moves (`go` to a page or tab, `open` to a page, `back`, `reset`, a handle's `close`) run
 * one at a time in the order issued, each on the stack the earlier ones left. A move identical to
 * the one waiting just before it returns that move's handle or promise; one more past 8 waiting
 * throws `E_INVALID_STATE`. Closing a page an earlier move closed does nothing.
 *
 * `go` goes there and settles once it is done; `open` returns a handle at once, whose `opened`
 * settles when it is on screen.
 */
export interface NavApi {
  /**
   * Go to a page on the main stack and settle once it is on screen: pushed, or as `options` say.
   * For the page's result, messages, or a float/window placement, use `lx.nav.open`.
   * @example
   * ```ts
   * await lx.nav.go({ page: 'order-detail', params: { id: '42' } });
   * await lx.nav.go({ page: 'orders' }, { reuse: true });
   * ```
   * @throws {E_INVALID_ARG} An unknown key, `placement` (use `lx.nav.open`), or params over 8 KB as JSON.
   * @throws {E_NOT_FOUND} A page the app does not declare.
   * @throws {E_INVALID_STATE} No page to move from yet, a failed open (`'appClosed'`), a tab already on the stack (`'tabAlreadyOpen'`), ten pages stacked (`'stackFull'`), or 8 moves waiting.
   */
  go<N extends ConfiguredPageName>(target: PageTarget<N>, options?: GoOptions): Promise<void>;
  /**
   * Switch tabs; `params` become the tab's params and reach its `onParams`, or `onLoad` on the first visit.
   * @throws {E_NOT_FOUND} An undeclared tab.
   * @throws {E_INVALID_STATE} No page to move from yet, or this app's pending open failed (`'appClosed'`).
   */
  go<T extends TabName>(target: TabTarget<T>): Promise<void>;
  /**
   * Show another lxapp, or a URL in the in-app browser, in the main area; or show a surface
   * `lingxia.yaml` declares, where it declares it. Settles once it is shown. For a handle, or
   * another lxapp as a sheet, use `lx.nav.open`.
   * @example
   * ```ts
   * await lx.nav.go({ declared: 'terminal' });
   * ```
   * @throws {E_INVALID_ARG} Any option, or a URL the in-app browser does not take.
   * @throws {E_NOT_FOUND} An lxapp that cannot be installed, or a surface `lingxia.yaml` does not declare.
   * @throws {E_PERMISSION_DENIED} A declared surface not marked `guests: true`, from an lxapp other than the Control app (`reason` `'notControlApp'`); or the lxapp is taken down (`'appUnderMaintenance'` or `'appSuspended'`).
   * @throws {E_NETWORK} The first install could not reach the update provider.
   * @throws {E_TIMEOUT} The update provider reported a timeout during first install.
   * @throws {E_INVALID_STATE} The target is open as an aside or a sheet (`'appOpenInOtherRole'`), or this app's pending open failed (`'appClosed'`).
   */
  go(target: AppTarget | UrlTarget | DeclaredTarget): Promise<void>;
  /**
   * Push a page onto the main stack and return its handle at once: `opened` settles when the
   * page is on screen, `result` when it leaves. Use `lx.nav.go` for plain navigation.
   * @example
   * ```ts
   * const picker = lx.nav.open({ page: 'pick-contact' });
   * const contact = await picker.result;
   * ```
   * @throws {E_INVALID_ARG} `replace`/`reuse` (use `lx.nav.go`), or params over 8 KB as JSON.
   * @throws {E_NOT_FOUND} A page the app does not declare.
   * @throws {E_INVALID_STATE} No page to move from yet, or 8 moves waiting.
   *   On `opened`, this app's pending open failed (`'appClosed'`), a tab is already on the stack (`'tabAlreadyOpen'`) or ten pages are stacked (`'stackFull'`).
   */
  open<N extends ConfiguredPageName>(target: PageTarget<N>): PageHandle<NavResult<N>, NavMessages<N>>;
  /**
   * Open one of this lxapp's pages as a float or a window of its own, and return its handle at
   * once. A `key` that names a live page returns that page's handle, brought forward.
   * @example
   * ```ts
   * const player = lx.nav.open({ page: 'player' }, { placement: ['window', 'float'], key: 'player' });
   * await player.opened;
   * ```
   * @supports nav.window
   * @throws {E_NOT_SUPPORTED} `placement: 'window'` where the host has no windows; `reason` is `'placementUnsupported'`. Pass `['window', 'float']` to fall back.
   * @throws {E_INVALID_ARG} An option the placement does not take, or `replace` / `reuse`.
   * @throws {E_NOT_FOUND} A page the app does not declare.
   * @throws {E_INVALID_STATE} `key` names a live tab. On `opened`, this app never opened or closed first (`'appClosed'`).
   */
  open<N extends ConfiguredPageName>(target: PageTarget<N>, options: OpenPageOptions): PageSurface<NavResult<N>, NavMessages<N>>;
  /**
   * Open another lxapp as a bottom sheet over this one, and return its handle at once. One
   * sheet shows at a time: opening another lxapp, as a sheet or in the main area, closes this
   * one. Opening the same lxapp again returns the same handle and applies the new options.
   * Without sheets (desktop) the app opens as usual and `placement` is `'main'`. The sheet
   * belongs to this app: if this app closes before it shows, it never shows, and `closed`
   * settles with `reason: 'opener'`.
   * @example
   * ```ts
   * const cart = lx.nav.open({ app: 'com.example.shop', page: 'cart' }, { placement: 'sheet' });
   * cart.closed.then(() => refreshTotals());
   * ```
   * @supports nav.appSheet
   * @throws {E_INVALID_ARG} `size.height` outside `'40%'` to `'90%'`, or an option a sheet does not take.
   * @throws {E_NETWORK} On `opened`, the first install could not reach the update provider.
   * @throws {E_TIMEOUT} On `opened`, the update provider reported a timeout during first install.
   * @throws {E_INVALID_STATE} On `opened`: on a host with sheets, the lxapp is already open in the main area or an aside; close it first: `reason` `'appOpenInOtherRole'`. This app closed before the sheet showed: `reason` `'appClosed'`.
   */
  open(target: AppTarget, options: OpenAppSheetOptions): AppSurface;
  /**
   * Open a URL in the in-app browser, as a main tab or docked beside the main area, and return
   * its handle at once. A `key` that names a live tab returns that tab's handle, brought forward.
   * @example
   * ```ts
   * const docs = lx.nav.open({ url: 'https://example.com/docs' }, { placement: 'aside', key: 'docs' });
   * ```
   * @throws {E_INVALID_ARG} A URL the in-app browser does not take, an unknown option, or `edge` without `placement: 'aside'`.
   * @throws {E_INVALID_STATE} `key` names a live page. On `opened`, this app's pending open failed or a docked aside needs an open app (`'appClosed'`).
   */
  open(target: UrlTarget, options?: OpenUrlOptions): TabSurface;
  /** Find a live page or tab this lxapp opened with `{ key }`. A tab of `scope: 'group'` has no `close`: the browser owns it. */
  surface(key: string): PageSurface | TabSurface | undefined;
  /**
   * Whether `name` is one of this lxapp's pages; narrows a name from outside (an App Link) for
   * `go` without a cast.
   */
  isPage(name: unknown): name is ConfiguredPageName;
  /**
   * Pop `n` pages, stopping at the root. Resolves once the revealed page is ready.
   * @param [n=1] How many pages to pop.
   * @throws {E_INVALID_ARG} `n` is not a positive whole number.
   */
  back(n?: number): Promise<void>;
  /**
   * Clear the stack and start at a page or tab; every discarded page's result settles canceled.
   * @throws {E_INVALID_ARG} A target that is neither `{ page }` nor `{ tab }`.
   * @throws {E_NOT_FOUND} A page or tab the app does not declare.
   * @throws {E_INVALID_STATE} No page to move from yet, or this app's pending open failed (`'appClosed'`).
   */
  reset<N extends ConfiguredPageName, T extends TabName>(target: PageTarget<N> | TabTarget<T>): Promise<void>;
  /**
   * Back to the lxapp that opened this one.
   * @throws {E_INVALID_STATE} There is no lxapp to go back to, or it could not be shown.
   */
  leaveApp(): Promise<void>;
  /**
   * The page on top of this lxapp's main page stack, with its current params; `null` only
   * before the first page. It changes once per navigation: a back over several pages reports
   * where it lands. Narrow on `page` to get that page's params.
   * @example
   * ```ts
   * lx.nav.current.watch((current) => console.log(current?.page));
   * ```
   */
  readonly current: Live<NavCurrent | null>;
}

// HostApi/ControlApi/FileSystemApi members are emitted from the Rust js_api
// metadata; these merges only add what Rong cannot express — the
// capability members' docs and doc comments (js_api consts cannot carry docs).
// fs.userData and fs.userCache re-declare the generated members doc-only;
// tsc rejects the merge if the types drift.
/** `lx.host`: the product this lxapp runs in — what it is, and how it gets a person's attention. */
export interface HostApi {
  /**
   * Local notifications, posted now or scheduled.
   * @supports host.notification
   * @throws {E_NOT_SUPPORTED} The host cannot post them.
   */
  readonly notification: NotificationApi;

  /**
   * A banner the product draws at the top right of the desktop. Phones have
   * none by design: use `lx.ui.toast` for a notice and a modal for a choice.
   * @supports host.banner
   * @throws {E_NOT_SUPPORTED} Off the desktop.
   */
  readonly banner: BannerApi;

  /** The product's identity: OS, name, version, runtime version and build environment. */
  readonly info: Readonly<HostInfo>;
}

/**
 * `lx.control`: the Control app runs the product. Control surfaces also have
 * access to `preferences`, and a plugin page that native code opened to its
 * `language`. Any other lxapp's call fails `E_PERMISSION_DENIED` with `reason`
 * `'notControlApp'`. `lx.app.info.role` tells an lxapp which one it is.
 */
export interface ControlApi {
  /**
   * Launch the product when the user signs in.
   * @supports control.autostart
   * @throws {E_NOT_SUPPORTED} The host cannot register a startup item.
   */
  readonly autostart: AutostartApi;

  /**
   * A mark on the product's own system chrome, such as an unread count.
   * @supports control.badge
   */
  readonly badge: BadgeApi;

  /** The product's language, light/dark, contrast and theme preferences. */
  readonly preferences: ControlPreferencesApi;

  /** The product-wide cache, reported and cleared for a settings screen. */
  readonly cache: CacheApi;

  /** The host terminal. */
  readonly terminal: TerminalApi;

  /**
   * The surfaces the product's shell shows: open lxapps and declared surfaces into
   * the main area or an aside, find, list, collapse, restore and move them.
   */
  readonly workspace: WorkspaceApi;

  /**
   * Newer product versions: `check()` finds one, `claim()` takes over the
   * built-in auto-flow.
   */
  readonly update: ControlUpdateApi;

  /**
   * The menu-bar (macOS) or system-tray (Windows) item `lingxia.yaml` declares.
   * @supports control.tray
   * @throws {E_NOT_SUPPORTED} Off the desktop.
   */
  readonly tray: TrayApi;

  /** The action rows the desktop sidebar shows. */
  readonly sidebarActions: SidebarActionsApi;

  /** The name and icon the host shows for the product. */
  readonly appDisplay: AppDisplayApi;
}

/**
 * `lx.control.preferences`: what the person chose for the whole product. A control
 * surface, such as a settings page the host opens, reads and sets them too.
 */
export interface ControlPreferencesApi {
  /** The product's language; an lxapp reads the language it renders in from `lx.app.language`. */
  readonly language: LanguagePreferenceApi;
  /** The product's light/dark preference; an lxapp reads its scheme from `lx.app.appearance`. */
  readonly appearance: AppearancePreferenceApi;
  /** The product's contrast preference; a page reads the contrast in effect from `env.highContrast`. */
  readonly contrast: ContrastPreferenceApi;
  /** The saved changes. If an update makes them invalid, the product theme shows.
   * @example
   * ```ts
   * const theme = lx.control.preferences.theme;
   * const usingFallback = theme.check(theme.get()).problems.length > 0;
   * ```
   */
  readonly theme: ThemePreferenceApi;
}

/** `lx.app`: this lxapp: its identity, tab bar, updates and More actions. */
export interface LxAppApi {
  /** This lxapp's identity: id, name, version and channel. */
  readonly info: Readonly<AppInfo>;

  /** This lxapp's tab bar: items, badges and visibility. */
  readonly tabBar: TabBarApi;

  /** This lxapp's own updates: follow a downloaded bundle and restart onto it. */
  readonly update: LxAppUpdateApi;

  /** The actions this lxapp adds to the host's More menu. */
  readonly moreActions: MoreActionsApi;
}

/** `lx.app.update`: this lxapp's downloaded update and the restart onto it. */
export interface LxAppUpdateApi {
  /** The downloaded update waiting for `apply()`, or `null`: read it and follow it. */
  readonly pending: Live<AppUpdateInfo | null>;
}

/**
 * `lx.control.tray`: the menu-bar (macOS) or system-tray (Windows) item `lingxia.yaml`
 * declares. Off the desktop every call rejects.
 */
export interface TrayApi {
  /** The dropdown menu under the tray item. */
  readonly menu: TrayMenuApi;
}

/** `lx.device`: the device: identity, screen, location, keys and haptics. */
export interface DeviceApi {
  /** The device's maker, model and OS. */
  readonly info: Readonly<DeviceInfo>;

  /** Device permissions: read one without prompting, ask for it, or open its system settings. */
  readonly permission: PermissionApi;

  /** The device's IANA time zone (e.g. `'Asia/Shanghai'`), the one `Intl` uses when given none: read it and follow it. */
  readonly timeZone: Live<string>;

  /** The user's clock, 12- or 24-hour: `format` and View pages follow it. */
  readonly hourCycle: Live<'h12' | 'h23'>;

  /** The screen's size in logical pixels and its density: read it and follow it. */
  readonly screen: Live<ScreenInfo>;
}

/** `lx.clipboard`: the system clipboard: text, images, and what it holds. */
export interface ClipboardApi {}

/** `lx.media`: inspect, compress and preview images and videos. */
export interface MediaApi {}

/** `lx.pick`: let the person choose files, a folder, photos and videos, or scan a code. */
export interface PickApi {}

/** `lx.app.tabBar`: this lxapp's tab bar: items, badges and visibility. */
export interface TabBarApi {}

/** `lx.device.permission`: read a device permission without prompting, ask for it, or open its system settings. */
export interface PermissionApi {}

/** `lx.control.appDisplay`: the name and icon the host shows for the product. */
export interface AppDisplayApi {}

/** `lx.ui`: the system's own dialogs, sheets and toasts. */
export interface UiApi {}

/** `lx.network.wifi`: scan, join and follow Wi-Fi networks; the radio starts on the first call. */
export interface WifiApi {}

/** The actions this lxapp adds to the host's More menu. */
export interface MoreActionsApi {}

/** The tray item's dropdown menu. */
export interface TrayMenuApi {}

/** Check for a newer host app and take over the update flow. */
export interface ControlUpdateApi {}

/**
 * Runtime actions in the desktop sidebar's header or footer. The shell lays them out and reports
 * activation; the callbacks do the rest.
 */
export interface SidebarActionsApi {}

/** `lx.fs`: read and write files under this lxapp's managed `lx://` paths. */
export interface FileSystemApi {
  /** The root of this lxapp's durable files; a relative path resolves here. */
  readonly userData: 'lx://userdata';
  /** The root of this lxapp's cache, which the host may clear. */
  readonly userCache: 'lx://usercache';
}

/** How `lx.audio.record` records. */
export interface AudioRecordOptions {
  /**
   * Samples per second.
   * @default 16000
   */
  sampleRate?: 16000 | 24000;
  /**
   * Finish by itself after this many milliseconds, at most 600000.
   * @default 60000
   */
  maxDurationMs?: number;
  /** Aborting it discards the recording. */
  signal?: AbortSignal;
}

/** What a recording shows, updated every 50 ms while it records. */
export interface AudioRecordingState {
  /** `opening` covers the permission prompt; show "recording" only on `recording`. */
  readonly phase: 'opening' | 'recording' | 'ended';
  /** Milliseconds recorded. */
  readonly durationMs: number;
  /** Linear peak since the last update, `0` to `1`; `0` unless recording. */
  readonly level: number;
}

/** A microphone recording: a WAV file, and the same samples as a stream. */
export interface AudioRecording {
  /** Samples per second. */
  readonly sampleRate: 16000 | 24000;
  /** Its phase, length and level, for a button and a meter. */
  readonly state: Live<AudioRecordingState>;
  /**
   * The samples for one reader, from the first even when read late: mono signed 16-bit
   * little-endian PCM, 100 ms each, the last shorter. Leaving the loop keeps recording;
   * it throws what `result` rejects with.
   * @throws {E_INVALID_STATE} A second reader.
   */
  readonly chunks: AsyncIterable<Uint8Array>;
  /**
   * The finished clip. Anything that ends a recording except `cancel()` or `signal` keeps what
   * was recorded.
   * @supports audio.record
   * @throws {E_PERMISSION_DENIED} `reason` `'microphonePermissionDenied'`.
   * @throws {E_INVALID_STATE} Another recording is live (`'microphoneInUse'`), the lxapp is hidden (`'appHidden'`), or a call or another app holds the microphone (`'audioInterrupted'`).
   * @throws {E_NOT_SUPPORTED} No microphone: `'deviceUnsupported'`.
   * @throws {E_QUOTA} No temp room to start: `'storageQuotaExceeded'`.
   * @throws {E_IO} The device was full before anything was recorded (`'storageFull'`), or the microphone or the file failed.
   * @throws {E_ABORT} `cancel()`, `signal`, or `stop()` before the first sample.
   * @throws {E_TIMEOUT} `signal` came from `AbortSignal.timeout`.
   */
  readonly result: Promise<AudioClip>;
  /** Finish and keep the file. */
  stop(): void;
  /** Discard the file; `result` and `chunks` reject as aborted. */
  cancel(): void;
}

/** A finished recording, in temp storage until the lxapp closes. Copy it to keep it. */
export interface AudioClip {
  /** The WAV file, an `lx://temp` path. */
  readonly path: string;
  /** Its MIME type. */
  readonly type: 'audio/wav';
  /** File size in bytes, the 44-byte header included. */
  readonly size: number;
  /** Milliseconds recorded. */
  readonly durationMs: number;
  /** Samples per second. */
  readonly sampleRate: 16000 | 24000;
  /**
   * What ended it: `appHidden` is, on macOS, also other windows covering it entirely; `interrupted` is a call or another app taking the audio, `inputLost` the
   * microphone unplugged or its permission turned off, `storageFull` no room to record more.
   */
  readonly endedBy: 'stop' | 'maxDuration' | 'appHidden' | 'interrupted' | 'inputLost' | 'storageFull';
}

/** Options for `lx.network.webSocket`. */
export interface WebSocketOptions {
  /** Subprotocols offered, in preference order. The handshake fails if the server picks none. */
  protocols?: readonly string[];
  /** Extra handshake headers, such as `Authorization`. */
  headers?: Readonly<Record<string, string>>;
  /**
   * Milliseconds for the whole handshake: DNS, TLS and the upgrade.
   * @default 15000
   */
  startTimeoutMs?: number;
  /**
   * Milliseconds without a byte from the server before `messages` times out and the
   * connection is dropped. A ping goes out halfway, so a healthy idle one stays.
   * @default 60000
   */
  idleTimeoutMs?: number;
  /** Aborting it fails the handshake or drops the socket at once; the server gets a 1001 close. */
  signal?: AbortSignal;
}

/** How a WebSocket ended. */
export interface WebSocketCloseInfo {
  /** The close code: 1005 when the peer gave none, 1006 when the connection was lost, 1009 when a message over 4 MiB came in. */
  readonly code: number;
  /** The reason in the close frame, empty when there was none. */
  readonly reason: string;
  /** Whether both sides exchanged close frames. */
  readonly wasClean: boolean;
}

/** A connected socket. Read `messages`: past 16 MiB unread it stops receiving, pings included. */
export interface WebSocketConnection {
  /** The address it was opened with. */
  readonly url: string;
  /** The subprotocol the server picked, empty if none was offered. */
  readonly protocol: string;
  /** `closing` from your `close()` until the connection has ended. */
  readonly state: Live<'open' | 'closing' | 'closed'>;
  /** How it ended. Never rejects. */
  readonly closed: Promise<WebSocketCloseInfo>;
  /**
   * Incoming messages, for one reader. Ends after your `close()` or a normal peer close (1000, 1005). Leaving the loop closes the socket.
   * @throws {E_NETWORK} Closed with any other code, by the peer or over a message we cannot take (`reason` `'connectionClosed'`, `data` a `WebSocketCloseInfo`), or lost (`'connectionFailed'`).
   * @throws {E_TIMEOUT} Lost to `idleTimeoutMs`.
   * @throws {E_INVALID_STATE} A second reader.
   * @throws {E_ABORT} `signal` was aborted.
   */
  readonly messages: AsyncIterable<string | Uint8Array>;
  /**
   * Send one message, in call order, at most 4 MiB. Resolves once handed to the network; await it for backpressure.
   * @throws {E_INVALID_ARG} Over 4 MiB, or not text or bytes.
   * @throws {E_QUOTA} Over 16 MiB is already waiting: `reason` `'messageBacklogFull'`.
   * @throws {E_INVALID_STATE} After your `close()`.
   * @throws {E_NETWORK} The connection ended; the same error `messages` throws.
   * @throws {E_TIMEOUT} It was lost to `idleTimeoutMs`.
   * @throws {E_ABORT} `signal` was aborted.
   */
  send(data: string | BinaryFileData): Promise<void>;
  /** Close after the waiting sends. Code 1000 or 3000–4999, reason at most 123 bytes. */
  close(code?: number, reason?: string): void;
}

/** `lx.network`: connectivity, transfers and Wi-Fi. */
export interface NetworkApi {
  /**
   * Connect to a `wss` URL; a dev session also accepts `ws`. Resolves once the socket can send. Redirects are not followed.
   * @example
   * ```ts
   * const socket = await lx.network.webSocket('wss://example.com/chat');
   * await socket.send('hello');
   * for await (const message of socket.messages) console.log(message);
   * ```
   * @throws {E_INVALID_ARG} A URL that is not absolute ws or wss, or bad options.
   * @throws {E_PERMISSION_DENIED} The host does not let the lxapp reach the URL.
   * @throws {E_TIMEOUT} No handshake within `startTimeoutMs`, or an `AbortSignal.timeout` fired.
   * @throws {E_NETWORK} The server answered with another status (`reason` `'serverErrorStatus'`, `data: { status, headers, body }` with at most 64 KiB of body), or no connection: DNS, TLS, refused, no subprotocol picked (`'connectionFailed'`).
   * @throws {E_ABORT} `signal` was aborted.
   */
  webSocket(url: string | URL, options?: WebSocketOptions): Promise<WebSocketConnection>;

  /** Wi-Fi: scan, connect and follow the connected network. */
  readonly wifi: WifiApi;

  /**
   * Connectivity: whether it is up, its type and addresses. `get()` returns
   * the last value the platform reported, with no native round trip.
   * @example
   * ```ts
   * const { connected, networkType } = lx.network.status.get();
   * ```
   */
  readonly status: Live<NetworkInfo>;

  /**
   * Download over HTTP(S) to disk; the task's `result` settles once, iterating it streams progress.
   * @throws {E_INVALID_ARG} A URL that is not absolute http(s), malformed options, or a `to` already in use.
   * @throws {E_PERMISSION_DENIED} `to: 'downloads'` without the host's Downloads grant.
   * @throws {E_ABORT} `cancel()` was called or `signal` was aborted (on `result`).
   * @throws {E_NETWORK} The server answered with an error status (`reason` `'serverErrorStatus'`, the status in `data.status`) or did not answer (`'connectionFailed'`), on `result`.
   * @throws {E_TIMEOUT} The server stopped answering, or `signal` came from `AbortSignal.timeout` and its time ran out (on `result`).
   * @throws {E_ALREADY_EXISTS} A file already at `to`.
   * @throws {E_QUOTA} Over a storage limit LingXia keeps: `reason` `'storageQuotaExceeded'`, `data` a `StorageQuotaErrorData`, on `result`.
   * @throws {E_IO} The device is full: `reason` `'storageFull'`, `data` a `StorageFullErrorData`, on `result`.
   */
  download(url: string | URL, options: DownloadsDownloadOptions): DownloadTask<DownloadsDownloadResult>;
  /**
   * Download to a durable path under `lx://userdata`, named by `to`.
   * @throws {E_INVALID_ARG} A URL that is not absolute http(s), malformed options, or a `to` already in use.
   * @throws {E_ALREADY_EXISTS} A file already at `to`.
   * @throws {E_ABORT} On `result`: `cancel()` was called or `signal` was aborted.
   * @throws {E_NETWORK} On `result`: an error status (`reason` `'serverErrorStatus'`) or no answer (`'connectionFailed'`).
   * @throws {E_TIMEOUT} On `result`: the server stopped answering, or the `signal`'s time ran out.
   * @throws {E_QUOTA} On `result`: over a storage limit LingXia keeps (`reason` `'storageQuotaExceeded'`).
   * @throws {E_IO} On `result`: the device is full (`reason` `'storageFull'`).
   */
  download(
    url: string | URL,
    options: AppDownloadOptions & { to: string },
  ): DownloadTask<AppPersistedDownloadResult>;
  /**
   * Download to a temporary file this lxapp owns.
   * @throws {E_INVALID_ARG} A URL that is not absolute http(s), or malformed options.
   * @throws {E_ABORT} On `result`: `cancel()` was called or `signal` was aborted.
   * @throws {E_NETWORK} On `result`: an error status (`reason` `'serverErrorStatus'`) or no answer (`'connectionFailed'`).
   * @throws {E_TIMEOUT} On `result`: the server stopped answering, or the `signal`'s time ran out.
   * @throws {E_QUOTA} On `result`: over a storage limit LingXia keeps (`reason` `'storageQuotaExceeded'`).
   * @throws {E_IO} On `result`: the device is full (`reason` `'storageFull'`).
   */
  download(
    url: string | URL,
    options?: AppDownloadOptions & { to?: undefined },
  ): DownloadTask<AppTempDownloadResult>;
  /**
   * Download where `to` says, when it is not known until run time.
   * @throws {E_INVALID_ARG} A URL that is not absolute http(s), malformed options, or a `to` already in use.
   * @throws {E_ALREADY_EXISTS} A file already at `to`.
   * @throws {E_ABORT} On `result`: `cancel()` was called or `signal` was aborted.
   * @throws {E_NETWORK} On `result`: an error status (`reason` `'serverErrorStatus'`) or no answer (`'connectionFailed'`).
   * @throws {E_TIMEOUT} On `result`: the server stopped answering, or the `signal`'s time ran out.
   * @throws {E_QUOTA} On `result`: over a storage limit LingXia keeps (`reason` `'storageQuotaExceeded'`).
   * @throws {E_IO} On `result`: the device is full (`reason` `'storageFull'`).
   */
  download(url: string | URL, options?: AppDownloadOptions): DownloadTask<AppDownloadResult>;
  /**
   * Download where `to` says, `'downloads'` included, when it is not known until run time.
   * @throws {E_INVALID_ARG} A URL that is not absolute http(s), malformed options, or a `to` already in use.
   * @throws {E_PERMISSION_DENIED} `to: 'downloads'` without the host's Downloads grant.
   * @throws {E_ALREADY_EXISTS} A file already at `to`.
   * @throws {E_ABORT} On `result`: `cancel()` was called or `signal` was aborted.
   * @throws {E_NETWORK} On `result`: an error status (`reason` `'serverErrorStatus'`) or no answer (`'connectionFailed'`).
   * @throws {E_TIMEOUT} On `result`: the server stopped answering, or the `signal`'s time ran out.
   * @throws {E_QUOTA} On `result`: over a storage limit LingXia keeps (`reason` `'storageQuotaExceeded'`).
   * @throws {E_IO} On `result`: the device is full (`reason` `'storageFull'`).
   */
  download(url: string | URL, options?: DownloadOptions): DownloadTask<DownloadResult>;
}

export interface PickApi {
  /**
   * Pick one file to read in this session (attach, upload, share or import).
   *
   * @example
   * ```ts
   * const picked = await lx.pick.file({ filters: [{ extensions: ['json'] }] });
   * if (picked.status === 'ok') {
   *   const config = await lx.fs.file(picked.file.path).json();
   * }
   * ```
   *
   * @throws {E_INVALID_ARG} A `startIn` that is neither a path in lxapp storage nor a directory picked this session, or a filter without `extensions`.
   * @throws {E_INVALID_STATE} Another system picker is open: `reason` `'pickerOpen'`.
   * @throws {E_ABORT} `signal` aborted.
   * @throws {E_TIMEOUT} `signal` came from `AbortSignal.timeout` and its time ran out.
   * @throws {E_IO} The picker failed or returned a file the lxapp cannot read.
   */
  file(options?: PickFileOptions): Promise<PickFileResult>;

  /**
   * Pick one existing file to read and write in place during this launch.
   *
   * @example
   * ```ts
   * const picked = await lx.pick.file({
   *   mode: 'readwrite',
   *   filters: [{ name: 'Markdown', extensions: ['md', 'markdown'] }],
   * });
   * if (picked.status === 'ok') {
   *   const { text, version, writable } = await picked.file.readText();
   * }
   * ```
   *
   * @throws {E_INVALID_ARG} A `startIn` that is neither a path in lxapp storage nor a directory picked this session, an unknown `startIn` handle, or a filter without `extensions`.
   * @throws {E_INVALID_STATE} Another system picker is open: `reason` `'pickerOpen'`.
   * @throws {E_ABORT} `signal` aborted.
   * @throws {E_TIMEOUT} `signal` came from `AbortSignal.timeout` and its time ran out.
   * @throws {E_IO} The picker failed.
   */
  file(options: PickEditableFileOptions): Promise<PickEditableFileResult>;
}

export interface UiApi {
  /**
   * Show a short message, or a caught failure in the words the View's `errorText` gives its code. A failure is
   * `danger` unless `options.tone` says otherwise; a cancel (`E_ABORT`) shows nothing and returns
   * a handle that does nothing.
   *
   * @example
   * ```ts
   * try { await save(); } catch (e) { lx.ui.toast(e); }
   * ```
   * @throws {E_INVALID_STATE} The app is closed with no open in progress (`'appClosed'`).
   */
  toast<E>(
    error: unknown extends E ? E : E extends Error | { readonly code: string } ? E : never,
    options?: ToastOptions & {
      /** The words when the failure's code has none of its own, such as "Couldn't save the note". */
      fallback?: string;
    },
  ): ToastHandle;

  /**
   * Acknowledge a caught failure: its words (what the View's `errorText` gives its code) are the
   * title, and a cancel (`E_ABORT`) shows no dialog and resolves at once.
   *
   * @example
   * ```ts
   * try { await save(); } catch (e) { await lx.ui.alert(e, { fallback: "Couldn't save the note" }); }
   * ```
   * @throws {E_ABORT} `signal` aborted; the dialog is closed.
   * @throws {E_TIMEOUT} `signal` came from `AbortSignal.timeout` and its time ran out.
   * @throws {E_INVALID_STATE} No dialog can show now. If the app never opens or closes first, `reason` is `'appClosed'`.
   */
  alert<E>(
    error: unknown extends E ? E : E extends Error | { readonly code: string } ? E : never,
    options?: AlertOptions & {
      /** The words when the failure's code has none of its own, such as "Couldn't save the note". */
      fallback?: string;
    },
  ): Promise<void>;
}

/**
 * The `lx` global: every Logic API, by the subject it acts on. A plugin or a host's Logic
 * extension adds its own member by augmenting it from a file that imports the package.
 * @example
 * ```ts
 * import type {} from '@lingxia/logic';
 * declare module '@lingxia/logic' {
 *   interface Lx { readonly acme: { ping(): Promise<string> } }
 * }
 * const pong: string = await lx.acme.ping();
 * ```
 */
export interface Lx {
  /** The product this lxapp runs in: its identity, notifications and banners. */
  readonly host: HostApi;
  /** Running the product, for the Control app: exit, updates, preferences, tray, badge and the workspace. */
  readonly control: ControlApi;
  /**
   * Audio playback owned by Logic: long-form players, short effects, and the output route.
   * @supports audio
   * @throws {E_NOT_SUPPORTED} This host has no audio backend.
   */
  readonly audio: AudioApi;
  /** Read and write the system clipboard. */
  readonly clipboard: ClipboardApi;
  /** The device: identity, screen, location, keys and haptics. */
  readonly device: DeviceApi;
  /** Network status, downloads, uploads and Wi-Fi. */
  readonly network: NetworkApi;
  /** This lxapp's files under `lx://` paths. */
  readonly fs: FileSystemApi;
  /** This lxapp: identity, tab bar, More actions and its own updates. */
  readonly app: LxAppApi;
  /** Image and video information, compression, preview and saving to the library. */
  readonly media: MediaApi;
  /** Ask the person for files, a directory, photos or videos, or a scanned code. */
  readonly pick: PickApi;
  /** Move between pages, tabs, apps and URLs across main, aside, float and window placements. */
  readonly nav: NavApi;
  /** Dialogs, action sheets and toasts. */
  readonly ui: UiApi;

  /**
   * This lxapp's persistent key-value store. Values are JSON; declare each
   * key's shape once in `LxStorageSchema`, or every key holds any `JsonValue`.
   * Use `lx.fs` for path-based data.
   * An unencrypted plain file in the app's data.
   * Credentials and sign-in belong to the host app, which handles them natively
   * (Keychain, Keystore and the like).
   * @example
   * ```ts
   * declare module '@lingxia/logic' { interface LxStorageSchema { lastTab: string } }
   * await lx.storage.set('lastTab', 'orders');
   * ```
   */
  readonly storage: Storage<LxStorageValues>;
}

/** The schema `lx.storage` uses: the app's `LxStorageSchema`, or any key with a JSON value. */
export type LxStorageValues = keyof LxStorageSchema extends never ? Record<string, JsonValue> : LxStorageSchema;

/**
 * `T` where every value survives a JSON round trip; a function, Date, Map,
 * Set, promise or class instance becomes `never`, so it does not compile.
 * `undefined` members are allowed: serialization drops them, as an optional
 * member reads.
 */
export type JsonData<T> =
  0 extends 1 & T ? any
    : unknown extends T ? unknown
    : T extends string | number | boolean | null | undefined ? T
    : T extends (...args: never[]) => unknown ? never
    : T extends Date | RegExp | Map<unknown, unknown> | Set<unknown> | PromiseLike<unknown> | symbol | bigint ? never
    : T extends readonly unknown[] ? { [K in keyof T]: JsonData<T[K]> }
    : T extends object ? { [K in keyof T]: JsonData<T[K]> }
    : never;

type StorageKey<S extends object> = Extract<keyof S, string>;
/**
 * `set`'s arguments. A schema pins each key's value, and the tuple keeps a
 * union key correlated with its value; without one, any JSON-safe value fits.
 */
type StorageEntry<S extends object, T> = string extends keyof S
  ? [key: string, value: T & JsonData<T>]
  : { [K in StorageKey<S>]: [key: K, value: JsonData<S[K]> | DeepReadonly<JsonData<S[K]>>] }[StorageKey<S>];

/** How `lx.storage.get` turns the stored value into its result. */
export type StorageGetOptions<T> = {
  /** Checks the stored value and returns it typed; whatever it throws rejects the read. Not called for a missing key. */
  decode: (value: unknown) => T;
};

/**
 * A persistent key-value store of JSON values, typed by a schema.
 *
 * The schema constrains what this handle reads and writes, not what the store
 * holds: an earlier app version can have written other keys, so `list`
 * resolves plain strings and `get` takes a `decode` option to check a value.
 */
export type Storage<S extends object = Record<string, JsonValue>> = {
  /**
   * Reads a value; a missing key resolves `undefined`, which a stored `null` never does.
   * @throws {E_INVALID_DATA} The stored value could not be decoded.
   * @throws {E_INVALID_STATE} The host configured no store for this lxapp.
   * @throws {E_IO} The database could not be read or written.
   */
  get<K extends StorageKey<S>>(key: K): Promise<S[K] | undefined>;
  /**
   * Reads a value and passes it through `options.decode`, which checks the stored shape and gives the result its type.
   * @throws {E_INVALID_DATA} The stored value could not be decoded.
   * @throws {E_INVALID_STATE} The host configured no store for this lxapp.
   * @throws {E_IO} The database could not be read or written.
   */
  get<K extends StorageKey<S>, T>(key: K, options: StorageGetOptions<T>): Promise<T | undefined>;
  /**
   * Stores a JSON value under `key`, replacing any value there.
   * @throws {E_INVALID_ARG} The key is over 1 KiB, or the value is over 5 MiB or not JSON.
   * @throws {E_QUOTA} The store would pass 20 MiB: `reason` `'storageQuotaExceeded'`, `data` a `StorageQuotaErrorData` with `quota` `'storage'`.
   * @throws {E_INVALID_STATE} The host configured no store for this lxapp.
   * @throws {E_IO} The database could not be read or written; a full device is `reason` `'storageFull'`, `data` a `StorageFullErrorData`.
   */
  set<T>(...entry: Readonly<StorageEntry<S, T>>): Promise<void>;
  /**
   * Resolves whether the key exists, without reading its value.
   * @throws {E_INVALID_STATE} The host configured no store for this lxapp.
   * @throws {E_IO} The database could not be read or written.
   */
  has(key: StorageKey<S>): Promise<boolean>;
  /**
   * Removes the key; a missing key is fine.
   * @throws {E_INVALID_STATE} The host configured no store for this lxapp.
   * @throws {E_IO} The database could not be read or written; a full device is `reason` `'storageFull'`, `data` a `StorageFullErrorData`.
   */
  delete(key: StorageKey<S>): Promise<void>;
  /**
   * Removes every key, including ones outside the schema.
   * @throws {E_INVALID_STATE} The host configured no store for this lxapp.
   * @throws {E_IO} The database could not be read or written; a full device is `reason` `'storageFull'`, `data` a `StorageFullErrorData`.
   */
  clear(): Promise<void>;
  /**
   * Resolves every stored key, optionally filtered by prefix.
   * @throws {E_INVALID_STATE} The host configured no store for this lxapp.
   * @throws {E_IO} The database could not be read or written.
   */
  list(prefix?: string): Promise<readonly string[]>;
  /**
   * Resolves how much is stored, the limit, and the key count.
   * @throws {E_INVALID_STATE} The host configured no store for this lxapp.
   * @throws {E_IO} The database could not be read or written.
   */
  info(): Promise<StorageInfo>;
};
