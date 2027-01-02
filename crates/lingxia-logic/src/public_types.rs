//! Public TypeScript-only API types consumed by `rong-typegen`.
//! Runtime-backed structs and classes are extracted from their Rust definitions;
//! semantic unions, callbacks, and handles live here as the remaining source metadata.

use rong::{JSContext, JSResult};

pub(crate) fn init(ctx: &JSContext) -> JSResult<()> {
    register_public_types(ctx)
}

rong::js_api! {
    fn register_public_types(ctx) {
        namespace Lx = ctx.global().get::<_, rong::JSObject>("lx")?;

        /// The `{ signal }` every subscription (`watch`, `on<Event>`) takes. Aborting
        /// it unsubscribes; `{ signal: page.signal }` ends it with the page.
        type SignalOptions = r###"{
    /** Aborting it ends the call or subscription. */
    signal?: AbortSignal;
}"###;

        /// The user dismissed the operation. Never an error.
        ///
        type CanceledResult = r###"{
    /** The person dismissed it. */
    status: 'canceled';
}"###;

        /// Result of `lx.ui.actionSheet`. Branch on `status` before reading
        /// the selected item id.
        type ActionSheetResult = r###"{
    /** An action was picked. */
    status: 'ok';
    /** Stable id of the selected action. */
    id: string;
} | CanceledResult"###;

        /// What `defineApp({...})` takes: the lxapp's lifecycle hooks. What is asked for opens by
        /// itself. `onOpen` hears it first and may answer something else. `onShow` and `onHide`
        /// only say whether a person can see the lxapp, strictly in turn.
        type AppConfig = r###"{
    /**
     * Runs once before pages load. Return the start page or tab here. If this hook throws or is late,
     * the declared or initial page remains the start page.
     * At startup, stack moves fail while `onLaunch` and `onOpen` decide (up to 1.5 s together): return the page instead.
     * After the decision, moves wait for the first page.
     * Anything shown over a page brings up the start page at once, as do other lxapps, declared surfaces and URLs.
     * A late choice opens over it. A toast waits for the first page.
     * Without a window, page UI (including location prompts and toasts) fails with `appClosed`. Ask in `onShow`.
     * Control Logic can still open other lxapps, declared surfaces and URLs.
     */
    onLaunch?: () => PageTarget | TabTarget | void | Promise<PageTarget | TabTarget | void>;
    /**
     * A page, params or a link was asked of the lxapp from outside: an App Link, a notification,
     * `lx.nav.go({ app, page })`. Return nothing to open it, a target to open that instead,
     * `'handled'` to open nothing. If it throws, nothing asked for opens. An open lxapp comes forward as it is.
     * At startup, stack moves fail while `onLaunch` and `onOpen` decide (up to 1.5 s together): return the page instead.
     * After the decision, moves wait for the first page.
     * Anything shown over a page brings up the start page at once, as do other lxapps, declared surfaces and URLs.
     * A late choice opens over it. A toast waits for the first page.
     */
    onOpen?: (request: OpenRequest) => OpenAnswer | Promise<OpenAnswer>;
    /** A person can see the lxapp now. A cover, float or sheet over it does not count as out of sight. */
    onShow?: (event: AppShowEvent) => unknown;
    /** A person can no longer see it. Save here: there may be no second one before it ends. */
    onHide?: (event: AppHideEvent) => unknown;
    /** Runs after the person takes a screenshot while the lxapp is in front. */
    onScreenshot?: () => unknown;
    /**
     * Sees each failure nothing handled, one call at a time and never inside the failing stack;
     * it observes only (the return is ignored). Development builds still fail loudly. Its own
     * throw is logged, not reported again.
     */
    onError?: (failure: UnhandledFailure) => unknown;
}"###;

        /// A failure nothing handled, as `App.onError` receives it. A rejected promise nothing
        /// awaited (`app` with `hook: null`) is reported only on an engine that tracks rejections,
        /// so its silence elsewhere does not mean there were none.
        type UnhandledFailure = r###"{
    /** What was thrown; a non-`Error` value is wrapped, the original in `cause`. */
    error: Error;
    /** The page it belongs to, also after that page unloaded; `null` for app-level failures. */
    page: {
        /** The page's name, as in `lx.nav.go({ page })`. */
        name: string;
        /** The page instance, one per open. */
        instance: string;
    } | null;
    /** Where it went unhandled. */
    source: UnhandledFailureSource;
    /** Failures of the same kind merged into this one since the last report. */
    repeated: number;
}"###;

        /// Where an unhandled failure happened.
        type UnhandledFailureSource = r###"{
    /** A View event handler threw or its promise rejected. */
    kind: 'viewHandler';
    /** The handler's prop, such as `onPress`. */
    prop: string;
    /** The element's test id, if it has one. */
    testId: string | null;
    /** The action the handler called that failed, if that is where it came from. */
    action: string | null;
} | {
    /** A page hook or page timer threw or rejected. */
    kind: 'hook';
    /** `onLoad`, `onParams`, `onShow`, `onReady`, `onHide`, `onUnload`, `onRefresh`, `every` or `after`. */
    hook: string;
} | {
    /** An App hook, a store callback, module code, or a promise nothing awaited or caught. */
    kind: 'app';
    /** `onLaunch`, `onShow`, `onHide`, `onOpen`, `onScreenshot` or `store`; `null` when it cannot be placed. */
    hook: string | null;
} | {
    /** A callback the framework calls (a listener, an `onSelect`) threw or its promise rejected. */
    kind: 'callback';
    /**
     * Where the developer passed it, as written: an `lx` function's path
     * (`lx.app.language.watch`), a method of the handle a call returned
     * (`lx.nav.open({ page }).visible.watch`, `page.opener.onMessage`), or an options
     * type's field (`SidebarAction.onSelect`).
     */
    api: string;
}"###;

        /// Runtime-managed app download path, usually under `lx://userdata`.
        type AppDownloadFilePath = r###"string & {
    readonly [appDownloadPathBrand]: 'app-download-file-path';
}"###;

        /// Options for a download into this lxapp's own storage.
        type AppDownloadOptions = r###"DownloadOptionsBase & {
    /**
     * Durable output path under `lx://userdata`; relative paths resolve there.
     * The file must not exist yet. Omit for a temporary file. `'downloads'`
     * is the user's Downloads folder instead (`DownloadsDownloadOptions`).
     */
    to?: ManagedPath;
    suggestedName?: never;
}"###;

        /// Where a download into this lxapp's storage landed: a temporary file, or the `to` path under `lx://userdata`.
        type AppDownloadResult = r###"{
    /** The temporary file. */
    path: AppDownloadFilePath;
    /** A temporary file this lxapp owns. */
    storage: 'temp';
    /** MIME type from the response, when it named one. */
    type?: string;
    /** Bytes written. */
    size: number;
} | {
    /** The `to` path. */
    path: AppDownloadFilePath;
    /** A durable file under `lx://userdata`. */
    storage: 'userdata';
    /** MIME type from the response, when it named one. */
    type?: string;
    /** Bytes written. */
    size: number;
}"###;

        /// Canonical platform-family label shared by `lx.host.info.os`
        /// and `lx.device.info.os`. `"unknown"` is a non-product build.
        type HostOs = r###"'ios' | 'macos' | 'android' | 'windows' | 'harmony' | 'unknown'"###;

        /// Which kind of machine the host is, the value tab-bar `showOn` matches. A tablet is
        /// `mobile`; a narrow desktop window is `desktop`. The Runner reports the simulated frame's.
        type HostFormFactor = r###"'mobile' | 'desktop'"###;

        /// Configured page name from `lxapp.json` / `lingxia.yaml`. JavaScript
        /// navigation accepts only this name; full routes such as
        /// `/pages/home/index` are internal runtime details. Discover names
        /// with `lxdev page list`.
        ///
        /// Narrows to the project's own names once `lingxia dev` or
        /// `lingxia build` has generated them; plain `string` before that, so
        /// a project that never ran a build still compiles.
        type ConfiguredPageName = r###"keyof LxAppPages extends never ? string : keyof LxAppPages"###;

        /// Configured page name belonging to *another* lxapp. This app's own
        /// page union cannot check it, so it stays a plain string and the
        /// target runtime rejects a name it does not have.
        type ExternalPageName = r###"string"###;

        /// What `App` `onOpen` hears. Bringing the lxapp up with neither page, params nor link
        /// asks for nothing.
        type OpenRequest = r###"{
    /** The App Link it came by, or `null`. */
    link: OpenLink | null;
    /** The page that opens when `onOpen` answers nothing; `null` when none was named. */
    page: string | null;
    /** That page's params, or a link's query; `{}` without any. From outside, they are untrusted. */
    params: PageParams;
}"###;

        /// What `App` `onOpen` returns: nothing, a target in place of the page asked for (`reuse`
        /// as in `lx.nav.go`), or `'handled'`.
        type OpenAnswer = r###"NavTarget | (PageTarget & { reuse: true }) | 'handled' | void"###;

        /// An inbound App Link.
        type OpenLink = r###"{
    /** The link exactly as the OS delivered it. Untrusted. */
    url: string;
    /** The lxapp page path the link resolved to, if any. */
    path: string;
    /** The link's query parameters. Untrusted. */
    query: Record<string, string>;
}"###;

        /// Why the lxapp can be seen now, as `App` `onShow` receives it.
        type AppShowEvent = r###"{
    /** It was opened, another lxapp gave back the front, or the whole app came to the foreground. */
    reason: 'open' | 'switchBack' | 'foreground';
}"###;

        /// Why the lxapp can no longer be seen, as `App` `onHide` receives it.
        type AppHideEvent = r###"{
    /** It was closed, another lxapp took the front, or the whole app went to the background. */
    reason: 'close' | 'switchAway' | 'background';
}"###;

        /// Options for `lx.control.screenshot`.
        type ScreenshotOptions = r###"{
    /**
     * Platform-specific window id to capture (desktop only). Omit to let the
     * platform pick: the key/main window on desktop, the sole window on mobile.
     */
    windowId?: string;
    /**
     * Quality preset. Defaults to `'low'` (fast, compact JPEG capped at 1280px).
     * `'medium'` writes a full-resolution JPEG; `'high'` writes a lossless PNG.
     */
    quality?: 'low' | 'medium' | 'high';
}"###;

        /// The image `lx.control.screenshot` wrote.
        type ScreenshotResult = r###"{
    /** `lx://` path of the captured image in the lxapp temp directory. */
    path: string;
    /** Image width in pixels. */
    width: number;
    /** Image height in pixels. */
    height: number;
}"###;

        /// A JSON value: what a navigation route parameter may hold. Not a way
        /// to smuggle a payload — every route declares its own parameter
        /// schema, and the framework caps size, count, and nesting.
        type JsonValue = r###"
    | null
    | boolean
    | number
    | string
    | JsonValue[]
    | { [key: string]: JsonValue }"###;

        /// Where a notification tap or a banner action goes: a page, tab or
        /// lxapp as `lx.nav.go` takes it, or `{ activate }`, `{ route }`,
        /// `{ appLink }`. One destination per target; a mix is a parameter error.
        /// An lxapp already open, such as docked as an aside, comes back where it
        /// is, and the page opens there: see `App` `onOpen`.
        type HostTarget = r###"PageTarget | (TabTarget & { params?: never }) | Omit<AppTarget, 'channel' | 'version'> | ActivateTarget | RouteTarget | AppLinkTarget"###;

        /// A target that only brings the product forward.
        type ActivateTarget = r###"{
    /** Bring the product forward, nothing else. */
    activate: true;
    page?: never;
    tab?: never;
    app?: never;
    route?: never;
    appLink?: never;
}"###;

        /// A target that opens a location the host registered, not a page.
        type RouteTarget = r###"{
    /** A location the host registered at startup that is not a page. */
    route: string;
    /** Values for the route's declared params. */
    params?: Record<string, JsonValue>;
    page?: never;
    tab?: never;
    app?: never;
    appLink?: never;
}"###;

        /// A target that opens an inbound App Link URL.
        type AppLinkTarget = r###"{
    /** An `https://` URL that is also an inbound App Link. */
    appLink: string;
    page?: never;
    tab?: never;
    app?: never;
    route?: never;
}"###;

        /// When `lx.host.notification.show` presents a scheduled notification.
        type NotificationSchedule = r###"{
    /** Epoch milliseconds. */
    at: number;
} | {
    /** Milliseconds from now. */
    delayMs: number;
}"###;

        /// Options for `lx.host.notification.show`.
        type NotificationOptions = r###"{
    /** Replace key: what is pending or delivered under it is replaced and its tap target retired. Generated when absent. */
    id?: string;
    /** First line. */
    title: string;
    /** Text below the title. */
    message?: string;
    /**
     * Where a tap goes; absent brings the product forward, nothing else.
     * A guest lxapp may only target itself: `{ page }`, `{ tab }` or `{ app }` with its own id.
     */
    target?: HostTarget;
    /**
     * When to present; a time not in the future posts now.
     * @platform Android: may fire late. After a restart, overdue notifications post after unlock.
     * @platform HarmonyOS: needs the agent-reminder privilege.
     */
    schedule?: NotificationSchedule;
    /**
     * No sound. The banner still appears.
     * @platform HarmonyOS: shown in the notification panel only, without a banner.
     */
    silent?: boolean;
    /**
     * An immediate post while the product is frontmost: `banner` shows it as
     * `lx.host.banner` would, with an Open button that follows `target`;
     * `system` posts it anyway; `suppress` shows nothing. Where there is no
     * banner (phones), `banner` posts it as `system` does.
     * @default 'banner'
     */
    whenFrontmost?: 'banner' | 'system' | 'suppress';
}"###;

        /// Outcome of `lx.host.notification.show`.
        type NotificationResult = r###"{
    /** The replace key, generated when none was given. */
    id: string;
    /**
     * `posted`: the OS took it for display, not proof anyone saw it. `scheduled`:
     * queued for `schedule`, and shown even if the product is frontmost then.
     * `presented`: the product was frontmost, so it shows as a banner instead.
     * `suppressed`: frontmost and nothing shown. Neither needs permission.
     */
    delivery: 'posted' | 'scheduled' | 'presented' | 'suppressed';
}"###;

        /// Local notifications as a resume affordance.
        ///
        /// Without `capabilities.notifications`, or where the platform has no
        /// local API, every call fails `E_NOT_SUPPORTED`; ask
        /// `lx.supports('host.notification')` first.
        /// Declaring the capability never prompts; permission runs on
        /// `lx.device.permission.request('notifications')` or the first `show()`
        /// that reaches the OS.
        ///
        /// Every lxapp may call it. The Control app speaks for the product; a
        /// guest lxapp speaks only for itself: its ids are its own (it cannot
        /// replace or cancel another app's), a tap can only open itself, it
        /// may hold 32 live notifications, and it may cause at most one
        /// permission prompt per launch, only while it is open on screen.
        type NotificationApi = r###"{
    /**
     * Post a local notification now or at `schedule`, replacing any under the same `id`.
     * An invalid target, unknown page or route, or an unconfigured host rejects here,
     * before anything is posted. A tap whose target is gone by then brings the
     * product forward and says it is unavailable.
     * @example
     * ```ts
     * await lx.host.notification.show({ title: 'Upload finished', target: { page: 'files' } });
     * ```
     * @throws {E_PERMISSION_DENIED} A guest lxapp's `target` names anything but itself, or its post would prompt for the permission while it is off screen or a second time this launch.
     */
    show(options: NotificationOptions): Promise<NotificationResult>;
    /**
     * Remove what is pending or delivered under `id`, and retire its tap
     * target. Unknown ids are fine.
     * @throws {E_INVALID_ARG} An empty `id`.
     * @supports host.notification
     * @throws {E_NOT_SUPPORTED} The host does not declare notifications.
     */
    cancel(id: string): Promise<void>;
    /**
     * Remove every local notification this API posted or scheduled. A guest
     * lxapp's call removes only its own.
     * @supports host.notification
     * @throws {E_NOT_SUPPORTED} The host does not declare notifications.
     */
    cancelAll(): Promise<void>;
}"###;

        /// A button on a desktop banner shown by `lx.host.banner.show`.
        type BannerAction = r###"{
    /** What `action` reports when this button is picked. */
    id: string;
    /** Button text. */
    label: string;
    /** Emphasis: `primary` for the expected choice, `danger` for a destructive one. */
    tone?: 'default' | 'primary' | 'danger';
    /**
     * Where picking this action goes, as a notification target, checked
     * before the banner shows; absent, picking it only resolves `show`.
     */
    target?: HostTarget;
}"###;

        /// Options for `lx.host.banner.show`.
        type BannerOptions = r###"{
    /**
     * Replace key, 1 to 64 characters: showing the same `id` again replaces that banner, which
     * resolves `replaced`. Different ids queue, one on screen at a time.
     */
    id?: string;
    /** First line. */
    title: string;
    /** Text below the title. */
    message?: string;
    /** Buttons, at most two; with any, the banner waits for a choice instead of closing by itself. */
    actions?: readonly BannerAction[];
    /**
     * Close after this many milliseconds; a guest's banners close after 60000 at most.
     * @default 5000 without buttons; with buttons, it waits for a choice
     */
    durationMs?: number;
    /** Omit/`auto` follows the OS. `light`/`dark` force chrome. `#RGB`/`#RRGGBB`/`#RRGGBBAA` is a solid fill. */
    background?: 'auto' | 'light' | 'dark' | (string & {});
}"###;

        /// Outcome of `lx.host.banner.show`.
        type BannerResult = r###"| {
    /** A button was picked. */
    status: 'ok';
    /** The banner's replace key. */
    id: string;
    /** The picked button's `id`. */
    action: string;
}
| {
    /** It closed without a choice. */
    status: 'canceled';
    /** The banner's replace key. */
    id: string;
    /** Closed by the person, by `dismiss(id)`, by `durationMs`, or by a banner with the same `id`. */
    reason: Extract<CloseReason, 'user' | 'api' | 'timeout' | 'replaced'>;
}"###;

        /// Product-drawn desktop banner, top-right. Not an OS notification and
        /// not bound to App Link. Desktop only, in every lxapp: elsewhere every
        /// call fails `E_NOT_SUPPORTED`, so ask `lx.supports('host.banner')` first.
        /// Needs no `capabilities` entry in `lingxia.yaml`. The card is 328 pt wide.
        ///
        /// A guest lxapp's banner carries its name and icon, so
        /// it cannot pass as the product's. Its ids are its own, it may have
        /// three banners showing or waiting, each closes after 60s at most
        /// (`durationMs` is capped), and the product's banners go first.
        ///
        /// No buttons: an informational card that auto-dismisses (5s unless
        /// `durationMs` is set). With buttons: a gate that waits for a choice,
        /// dismiss, timeout, or replace. User outcomes resolve; presentation
        /// failures reject.
        type BannerApi = r###"{
    /**
     * Show a banner, or replace the one with the same `id`; resolves with what the person did.
     * @example
     * ```ts
     * const picked = await lx.host.banner.show({
     *   title: 'Run finished',
     *   actions: [{ id: 'open', label: 'Open', target: { page: 'run', params: { id: '42' } } }],
     * });
     * ```
     * @throws {E_INVALID_ARG} No `title`, more than two actions, a bad `background`, or an invalid action `target`.
     * @supports host.banner
     * @throws {E_NOT_SUPPORTED} Off the desktop.
     */
    show(options: BannerOptions): Promise<BannerResult>;
    /**
     * Close the banner under `id`; its `show` resolves `canceled` with reason `api`. Unknown ids are fine.
     * @throws {E_INVALID_ARG} An empty `id`.
     * @supports host.banner
     * @throws {E_NOT_SUPPORTED} Off the desktop.
     */
    dismiss(id: string): Promise<void>;
}"###;

        /// Whether the host app launches when the user signs in. Only the Control app may call
        /// it. It needs `capabilities.autostart: true` in `lingxia.yaml`, and
        /// `lx.supports('control.autostart')` says whether this host can do it. Declaring the
        /// capability registers nothing: only `enable()` does, so offer it as a toggle that is
        /// off by default.
        type AutostartApi = r###"{
    /**
     * Whether the app is registered to launch at startup, read from the OS
     * each time; the user can change it outside the app, so re-read it when
     * the settings screen shows.
     * @platform macOS: login items.
     * @platform Windows: the `Run` registry key.
     * @throws {E_PERMISSION_DENIED} From an lxapp other than the Control app.
     * @supports control.autostart
     * @throws {E_NOT_SUPPORTED} The host cannot register a startup item.
     */
    isEnabled(): Promise<boolean>;
    /**
     * Register the app as a startup item for the current user.
     * Idempotent. Call it only from the person's own action.
     * @platform macOS: the system may tell the user a login item was added.
     * @throws {E_PERMISSION_DENIED} From an lxapp other than the Control app.
     * @supports control.autostart
     * @throws {E_NOT_SUPPORTED} The host cannot register a startup item.
     */
    enable(): Promise<void>;
    /**
     * Unregister the app as a startup item for the current user. Idempotent.
     * @throws {E_PERMISSION_DENIED} From an lxapp other than the Control app.
     * @supports control.autostart
     * @throws {E_NOT_SUPPORTED} The host cannot register a startup item.
     */
    disable(): Promise<void>;
}"###;

        /// Outcome of `lx.control.cache.clear`.
        type CacheClearResult = r###"{
    /** Estimated file bytes successfully removed; excludes WebView cache. */
    freedBytes: number;
    /** Protected usercache/session paths skipped, not a count of apps. */
    skippedActivePaths: number;
    /** What happened to the WebView's own cache. */
    webview: 'cleared' | 'unsupported' | 'failed';
    /** Categories that could not be cleared. */
    failures: readonly string[];
}"###;

        /// The product-wide cache a settings screen reports and clears.
        ///
        /// App-scoped, not lxapp-scoped: the figure covers every lxapp the host
        /// has run.
        type CacheApi = r###"{
    /**
     * Bytes `clear()` would free, estimated; open lxapps' caches and the WebView cache are not counted.
     * @throws {E_PERMISSION_DENIED} From an lxapp other than the Control app.
     */
    size(): Promise<number>;
    /**
     * Clear reclaimable host caches. Live session usercache and
     * temp are preserved, including the caller's. Does not restart any lxapp.
     * Userdata, KV, Downloads, cookies, valid installs and host components survive.
     * Per-category failures are reported in `failures`.
     * @throws {E_PERMISSION_DENIED} From an lxapp other than the Control app.
     * @throws {E_IO} The clear could not start.
     */
    clear(): Promise<CacheClearResult>;
}"###;
        /// The host terminal, which the Control app opens.
        type TerminalApi = r###"{
    /**
     * Open the host terminal surface where its declaration places it, unless `placement` says otherwise.
     * The handle comes back at once; `opened` settles once the terminal shows.
     * @example
     * ```ts
     * const terminal = lx.control.terminal.open({ placement: 'aside' });
     * await terminal.opened;
     * ```
     * @supports control.terminal
     * @throws {E_INVALID_ARG} An unknown option, or an invalid `key` or `placement`.
     * @throws {E_NOT_FOUND} On `opened`: the host does not declare a terminal surface.
     * @throws {E_INVALID_STATE} On `opened`, this app's pending open failed (`'appClosed'`).
     */
    open(options?: OpenDeclaredOptions): DeclaredSurface;
}"###;

        /// Bytes `lx.fs.write` and the clipboard accept.
        type BinaryFileData = r###"ArrayBuffer | ArrayBufferView"###;

        /// What the product's light/dark scheme is set to. `'auto'` follows
        /// the system.
        type AppearancePreference = r###"'auto' | 'light' | 'dark'"###;

        /// `lx.app.appearance` — the scheme this lxapp renders in: the one its
        /// `lxapp.json` pins, else the product's.
        type AppAppearanceApi = r###"Live<ResolvedAppearance>"###;

        /// `lx.control.preferences.appearance` — the product's scheme preference; only the Control
        /// app and control surfaces get past it. A system flip under `'auto'` moves
        /// `lx.app.appearance` and leaves this quiet.
        type AppearancePreferenceApi = r###"Live<AppearancePreference> & {
    /**
     * Pin the product to `'light'` or `'dark'`, or follow the system with
     * `'auto'`. An lxapp that pinned a scheme in its manifest keeps it. Resolves
     * once this lxapp's own `lx.app.appearance` follows.
     * @throws {E_INVALID_ARG} Any other value.
     * @throws {E_PERMISSION_DENIED} From an lxapp other than the Control app or a control surface.
     */
    set(preference: AppearancePreference): Promise<void>;
}"###;

        /// What the product's contrast is set to: `'auto'` follows the system, `'more'` is
        /// high contrast whatever the system says.
        type ContrastPreference = r###"'auto' | 'more'"###;

        /// `lx.control.preferences.contrast` — the product's contrast preference; only the Control
        /// app and control surfaces get past it. Pages read the contrast in effect as
        /// `env.highContrast`.
        type ContrastPreferenceApi = r###"Live<ContrastPreference> & {
    /**
     * Raise every View page to high contrast with `'more'`, or follow the system with
     * `'auto'`. Web pages keep following the system.
     * @throws {E_INVALID_ARG} Any other value.
     * @throws {E_PERMISSION_DENIED} From an lxapp other than the Control app or a control surface.
     */
    set(preference: ContrastPreference): Promise<void>;
}"###;

        /// The person's changes over the product's theme. An empty choice reads back as `'auto'`.
        type ThemePreference = r###"'auto' | ThemeFile"###;

        /// One of the two looks a theme supplies.
        type ThemeLook = r###"'light' | 'dark'"###;

        /// A flat color name such as `accent`, `canvas`, `chart-3`, `coral` or `on-coral`.
        type ThemeColorName = r###"ThemeRole | (string & {})"###;

        /// The resolved roles and any colors of your own.
        type ThemeColors = r###"Readonly<Record<ThemeRole, `#${string}`>> & { readonly [name: string]: `#${string}` | undefined }"###;

        /// A color in one look.
        type ThemeColorPlace = r###"{
    /** The color by its flat name. */
    color: ThemeWritableColor;
    /** The look of this color. */
    look: ThemeLook;
}"###;

        /// The color to change in one or both looks.
        type ThemeColorEdit = r###"{
    /** The color by its flat name. */
    color: ThemeWritableColor;
    /** Leave this out for both looks. A color that needs only one is then fitted to each. */
    look?: ThemeLook;
}"###;

        /// A choice that prevents applying the theme.
        type ThemeProblem = r###"{
    /** What a settings page can explain in its own words. */
    reason: 'invalid' | 'contrast' | 'pressed' | 'selection';
    /** The checker's explanation for developers. */
    message: string;
} & (
    | {
        /** The color to change. It may be the ground, so name the pair. */
        color: ThemeColorName;
        /** The look that needs the change. */
        look: ThemeLook;
        /** The other color of the pair. */
        against?: ThemeColorName;
        /** The nearest color that passes, when there is one. */
        suggested?: `#${string}`;
        setting?: never;
    }
    | {
        /** The path in the file, such as `radius.lg` or `font.sans`. */
        setting: string;
        color?: never;
        look?: never;
        against?: never;
        suggested?: never;
    }
)"###;

        /// The accent resembles a status color.
        type ThemeWarning = r###"{
    /** The two colors look alike. */
    reason: 'alike';
    /** The checker's explanation for developers. */
    message: string;
    /** The accent. */
    color: ThemeColorName;
    /** The look in which the colors are alike. */
    look: ThemeLook;
    /** The status color. */
    against: ThemeColorName;
}"###;

        /// A preview as plain data that a page can display directly.
        type ThemeCheck = r###"{
    /** Every color as it would appear without high contrast. */
    colors: {
        /** The light palette. */
        light: ThemeColors;
        /** The dark palette. */
        dark: ThemeColors;
    };
    /** Every other setting, with all steps filled in. */
    settings: ThemeSettings;
    /** Lists only colors the choice writes itself, excluding those computed from it or reset by `*` alone. */
    changed: {
        /** Changes in light. */
        light: readonly ThemeColorName[];
        /** Changes in dark. */
        dark: readonly ThemeColorName[];
    };
    /** Empty when the theme can be applied. */
    problems: readonly ThemeProblem[];
    /** Advice that never prevents applying the theme. */
    warnings: readonly ThemeWarning[];
}"###;

        /// A written color or setting changed by a repair.
        type ThemeMove = r###"(ThemeColorPlace & { setting?: never }) | {
    /** The setting's path in the file, such as `radius.lg`. */
    setting: string;
    color?: never;
    look?: never;
}"###;

        /// A passing theme and the changes needed to make it pass.
        type ThemeRepair = r###"{
    /** The choice to pass to `set`. */
    theme: ThemeFile;
    /** What the repair changed or took out, in reading order: grounds, texts, the accent, the rest. Empty when nothing was wrong. */
    moved: readonly ThemeMove[];
}"###;

        /// Options for repairing a theme.
        type ThemeRepairOptions = r###"{
    /** Hold this color exactly in the given look. */
    keep?: ThemeColorPlace;
}"###;

        /// The person's theme over the product's. An lxapp with its own `theme.json` keeps it.
        /// If a product update breaks the choice, the product's theme shows until the choice is repaired.
        type ThemePreferenceApi = r###"Omit<Live<ThemePreference>, 'get'> & {
    /**
     * What was set. It has no name or id: keep those in your app.
     * @throws {E_PERMISSION_DENIED} Outside the Control app and control surfaces.
     */
    get(): ThemePreference;
    /**
     * Preview a theme and what stops it without applying or saving it.
     * @example
     * ```ts
     * import type { ThemeFile } from '@lingxia/logic';
     * const theme = lx.control.preferences.theme;
     * const choice: ThemeFile = { accent: '#0f766e', colors: { '*': 'auto' } };
     * const sample = theme.check(choice);
     * if (!sample.problems.length) await theme.set(choice);
     * ```
     * @throws {E_INVALID_ARG} Expected a theme object or 'auto'.
     * @throws {E_PERMISSION_DENIED} Outside the Control app and control surfaces.
     */
    check(preference: ThemePreference): ThemeCheck;
    /**
     * Return a passing theme and what had to change for it.
     * Return `undefined` when a value is no color or the chosen color cannot be kept exactly.
     * @throws {E_INVALID_ARG} Expected a theme object or 'auto' and a valid color and look for `keep`.
     * @throws {E_PERMISSION_DENIED} Outside the Control app and control surfaces.
     */
    repair(preference: ThemePreference, options?: ThemeRepairOptions): ThemeRepair | undefined;
    /**
     * Copy the theme with one color changed in one or both looks. Use `null` to take the change out.
     * A look taken out alone may then follow the other one. Leave `look` out to reset both.
     * The rest of a list and what a color of your own is for stay as they are.
     * @throws {E_INVALID_ARG} Invalid preference or place, a value that is no string, or a color the file cannot write. `check` reports a string that is no color.
     * @throws {E_PERMISSION_DENIED} Outside the Control app and control surfaces.
     */
    withColor(preference: ThemePreference, place: ThemeColorEdit, value: ThemePaint | null): ThemeFile;
    /**
     * Save it as given and show it on open pages. The last of several calls wins.
     * Use `'auto'` or `{}` to return to the product's theme.
     * @throws {E_INVALID_ARG} The theme has problems or the preference is invalid.
     * @throws {E_PERMISSION_DENIED} Outside the Control app and control surfaces.
     */
    set(preference: ThemePreference): Promise<void>;
}"###;

        /// What the product's language is set to: `'auto'` follows the system,
        /// or any canonical BCP-47 tag. `string & {}` keeps `'auto'` in
        /// autocomplete while still accepting a tag.
        type LanguagePreference = r###"'auto' | (string & {})"###;

        /// `lx.app.language` — the language this lxapp renders in, as a BCP-47 tag:
        /// the product's language narrowed to the `languages` its lxapp.json lists
        /// (the exact tag, else the same language, else the first). Pages read it
        /// as `env.language`; `watch` fires only when the narrowed value changes.
        /// Logic follows it for text it hands to native chrome, which nothing
        /// re-renders on its behalf.
        type AppLanguageApi = r###"Live<string>"###;

        /// `lx.control.preferences.language` — the product's language preference: `'auto'`
        /// or a canonical BCP-47 tag. The Control app and control surfaces can use it.
        /// So can a plugin page that native code opened; its watches end with the page.
        type LanguagePreferenceApi = r###"Live<LanguagePreference> & {
    /**
     * Persist the product's language.
     * @throws {E_INVALID_ARG} A tag that is not valid BCP-47.
     * @throws {E_PERMISSION_DENIED} From any other caller.
     */
    set(preference: LanguagePreference): Promise<void>;
}"###;

        /// The scheme in effect: light or dark.
        type ResolvedAppearance = r###"'light' | 'dark'"###;
        /// Whether a piece of page chrome shows: `auto` leaves it to the runtime, `hidden` hides it.
        type VisibilityPreference = r###"'auto' | 'hidden'"###;
        /// Whether the tab bar shows: `auto` leaves it to the runtime, or always `visible` or `hidden`.
        type TabBarVisibilityPreference = r###"'auto' | 'visible' | 'hidden'"###;

        /// Navigation bar fields to change; fields left out keep their value.
        type NavigationBarPatch = r###"{
    /** Title text; `null` restores the declared one. */
    title?: string | null;
    /** Whether the home button may show. */
    homeButton?: VisibilityPreference;
}"###;

        /// One tab's label, icons and badge to change.
        type TabBarItemPatch = r###"{
    /** Label text; `null` restores the declared one. */
    label?: string | null;
    /**
     * Package-relative path, or an `lx://temp` / `lx://usercache` /
     * `lx://userdata` path from a LingXia file API. Network URLs are rejected —
     * download first (`lx.network.download`) and pass the returned path.
     *
     * SVG (and SF Symbols) are template-tinted with the theme's `text-muted`
     * and `accent`, or with `text` and `accent` on an immersive bar over a
     * GPU page. Raster files (PNG/JPEG/WebP) keep their own colour so a
     * brand mark is not flattened into a solid square.
     */
    icon?: string | null;
    /** Text in a badge, `true` for a dot without text, `null` to remove either. */
    badge?: string | true | null;
}"###;

        /// Patch for `lx.app.tabBar.update()`. Items, badges, and
        /// visibility; the bar's colours are the theme's roles.
        ///
        /// @example
        /// ```ts
        /// await lx.app.tabBar.update({ items: { home: { badge: '3' } } });
        /// ```
        type TabBarPatch = r###"{
    /** Show or hide the bar. */
    visibility?: TabBarVisibilityPreference;
    /** Changes per tab, keyed by the tab's page name. */
    items?: { readonly [K in TabName]?: TabBarItemPatch };
}"###;

        /// One app-declared action shown in the host-provided More affordance.
        /// Mobile hosts render these in the capsule sheet; desktop hosts render
        /// them in the lxapp context menu. The native menu is fully dismissed
        /// before `onClick` runs.
        type MoreAction = r###"{
    /** Bundled resource path or an app-accessible local `lx://` path. */
    icon: string;
    /** Visible action label. */
    label: string;
    /** Runs when the person picks it, after the menu has closed. */
    onSelect: () => unknown;
}"###;

        /// Options for `lx.pick.directory`.
        type PickDirectoryOptions = r###"{
    /**
     * Directory the dialog opens in: a path in lxapp storage, or a directory picked this session (`PickedDirectory.path`, or a folder in it). A hint: omitted, or once that pick's session has ended, the dialog opens at the platform's choice.
     * @platform Android, HarmonyOS phones and tablets: only a `ManagedPath` in lxapp storage, which opens the in-app chooser.
     */
    startIn?: ManagedPath;
    /** Aborting it rejects the call at once; a system picker stays until the person closes it, and what it returns is dropped. When its page unloads, it closes as if the person dismissed it. */
    signal?: AbortSignal;
}"###;

        /// One file the user picked. `path` is opaque: never parse it; pass it
        /// to LingXia APIs (`lx.fs`, `lx.openFile`, `lx.share`, uploads). It is
        /// read-only and valid for this session only; `lx.fs.copy` it to keep
        /// the file. Whether the host copied the file is host-specific: desktop
        /// grants the live original, iOS hands over a copy, Android and
        /// HarmonyOS a reference to the original.
        ///
        /// `name` is one path component and always has an extension; `type` is
        /// derived from that extension, so both are the same on every platform
        /// (`application/octet-stream` when unknown). A capture with no name of
        /// its own is named `IMG_YYYYMMDD_HHMMSS.jpg` / `VID_…` (UTC). `name` is
        /// display-only and not unique.
        type PickedFile = r###"{
    /** `lx://temp/…`, or from `pick.file`/`files` the platform's reference to the original (`content://` on Android, `datashare://` on HarmonyOS), granted for this session. */
    path: string;
    /** The file's name as the person saw it. */
    name: string;
    /** Bytes. */
    size: number;
    /** MIME type, e.g. `application/pdf`, `image/jpeg`. */
    type: string;
}"###;

        /// A picked directory. `path` is a read-only root: `lx.fs.exists`,
        /// `stat`, `readDir` and `file()` reads, and `lx.fs.copy` as a source,
        /// also take `<path>/<relative>` with each segment percent-encoded.
        /// Empty, `.` or `..` segments, `:`, a backslash, and any path that leaves the
        /// directory through a symlink do not resolve; writes are rejected.
        type PickedDirectory = r###"{
    /** Opaque read-only root; pass it to `lx.fs`. Valid for this session only. */
    path: string;
    /** The directory's own name, for display. */
    name: string;
}"###;

        /// Result of `lx.pick.directory`.
        type PickDirectoryResult = r###"{
    /** A directory was picked. */
    status: 'ok';
    /** The picked directory. */
    directory: PickedDirectory;
} | CanceledResult"###;

        /// Options for `lx.pick.file` (read-only) and `lx.pick.files`.
        type PickFileOptions = r###"{
    /** Optional file filters. Empty or omitted means all file types. */
    filters?: readonly FileDialogFilter[];
    /** Directory the dialog opens in: a path in lxapp storage, or a directory picked this session (`PickedDirectory.path`, or a folder in it). A hint: omitted, or once that pick's session has ended, the dialog opens at the platform's choice. */
    startIn?: ManagedPath;
    /** Aborting it rejects the call at once; a system picker stays until the person closes it, and what it returns is dropped. When its page unloads, it closes as if the person dismissed it. */
    signal?: AbortSignal;
    /** Omit for read-only picking; pass `'readwrite'` to `lx.pick.file` for an editable `FileHandle`. */
    mode?: never;
}"###;

        /// Options for `lx.pick.file` in in-place read-write mode.
        type PickEditableFileOptions = r###"{
    /** Grants in-place read and write access, returning a `FileHandle`. */
    mode: 'readwrite';
    /** File types offered; all types when omitted. */
    filters?: readonly FileDialogFilter[];
    /** Directory the dialog opens in: a path in lxapp storage, or a directory picked this session (`PickedDirectory.path`, or a folder in it). A hint: omitted, or once that pick's session has ended, the dialog opens at the platform's choice. A `FileHandle` opens its folder. */
    startIn?: ManagedPath | FileHandle;
    /** Aborting rejects at once; a late system-dialog choice is dropped. */
    signal?: AbortSignal;
}"###;

        /// Result of `lx.pick.file({ mode: 'readwrite' })`: one editable file handle.
        type PickEditableFileResult = r###"{
    /** A file was chosen. */
    status: 'ok';
    /** Handle to the chosen file. */
    file: FileHandle;
} | CanceledResult"###;

        /// Shared dialog options for `lx.pick.saveFile`.
        type SaveFileBaseOptions = r###"{
    /** File name proposed in the dialog, including its extension; the person may change it. */
    suggestedName: string;
    /** File types offered; all types when omitted. */
    filters?: readonly FileDialogFilter[];
    /** Directory the dialog opens in: a path in lxapp storage, or a directory picked this session (`PickedDirectory.path`, or a folder in it). A hint: omitted, or once that pick's session has ended, the dialog opens at the platform's choice. A `FileHandle` opens its folder. */
    startIn?: ManagedPath | FileHandle;
    /** Aborting rejects at once; a late system-dialog choice is dropped. */
    signal?: AbortSignal;
}"###;

        /// Options for `lx.pick.saveFile`: write `data` from memory, or stream from a managed `from` path.
        type SaveFileOptions = r###"SaveFileBaseOptions & (
    | {
        /** Content written to the new file (up to 16 MiB). @default '' */
        data?: string | BinaryFileData;
        /** Omit when providing in-memory `data`. */
        from?: never;
      }
    | {
        /** Managed `lx://` or picked path streamed into the destination without the 16 MiB JS cap. */
        from: ManagedPath;
        /** Omit when streaming from `from`. */
        data?: never;
      }
)"###;

        /// Result of `lx.pick.saveFile`.
        type SaveFileResult = r###"{
    /** The file was saved. */
    status: 'ok';
    /** Handle to the saved file. */
    file: FileHandle;
    /** Version of the file as just written. */
    version: string;
} | CanceledResult"###;

        /// Metadata of a `FileHandle` as observed by `stat()`.
        type FileHandleStats = r###"{
    /** Current file name. */
    readonly name: string;
    /** Current size in bytes. */
    readonly size: number;
    /** Last modification time in epoch milliseconds, when the provider reports one. Display only. */
    readonly modifiedAt?: number;
    /** Opaque version token: equal values mean the file did not change. Compare, never parse. */
    readonly version: string;
    /** False when the file or provider refuses writes. */
    readonly writable: boolean;
    /** Display-only folder (desktop) or provider name (mobile); never a usable path. */
    readonly location?: string;
}"###;

        /// Complete UTF-8 text of a `FileHandle` paired atomically with its version and writability.
        type FileHandleTextResult = r###"{
    /** Complete UTF-8 text of the file. */
    readonly text: string;
    /** Version the text was read at. */
    readonly version: string;
    /** False when the file or provider refuses writes. */
    readonly writable: boolean;
}"###;

        /// Complete raw bytes of a `FileHandle` paired atomically with its version and writability.
        type FileHandleBytesResult = r###"{
    /** Complete raw bytes of the file. */
    readonly bytes: Uint8Array;
    /** Version the bytes were read at. */
    readonly version: string;
    /** False when the file or provider refuses writes. */
    readonly writable: boolean;
}"###;

        /// Optimistic concurrency guard for `FileHandle.write`: match `baseVersion`, or pass `overwrite: true` on purpose.
        type FileHandleWriteOptions = r###"
    | {
        /** Version the new content was based on; any other version on disk resolves `'conflict'`. */
        baseVersion: string;
        /** Omit when guarding with `baseVersion`. */
        overwrite?: never;
      }
    | {
        /** Replace the file without checking its current version. */
        overwrite: true;
        /** Omit when replacing unconditionally. */
        baseVersion?: never;
      }"###;

        /// Result of `FileHandle.write`.
        type FileHandleWriteResult = r###"{
    /** `'saved'` when written; `'conflict'` when the file differed from `baseVersion` and was left alone. */
    readonly outcome: 'saved' | 'conflict';
    /** New version after writing (`'saved'`), or the version currently on disk (`'conflict'`). */
    readonly version: string;
}"###;

        /// Result of `lx.pick.file` and `lx.pick.capture`: one file.
        type PickFileResult = r###"{
    /** A file was picked. */
    status: 'ok';
    /** The picked file. */
    file: PickedFile;
} | CanceledResult"###;

        /// Result of `lx.pick.files` and `lx.pick.media`: at least one file.
        /// From `lx.pick.media` on mobile, each file is a copy in the lxapp
        /// temp directory, counted against its quota.
        type PickFilesResult = r###"{
    /** At least one file was picked. */
    status: 'ok';
    /** The picked files, in the order chosen. */
    files: readonly [PickedFile, ...PickedFile[]];
} | CanceledResult"###;

        /// Options for `lx.pick.media`: where from, how many and which kinds.
        type PickMediaOptions = r###"{
    /**
     * Where the person may get media. With more than one choice, they choose first, in a sheet
     * the host draws.
     * @default ['library']
     */
    sources?: readonly PickMediaSource[];
    /**
     * Most files to return from the library; the camera route returns one. Where the system
     * picker cannot enforce it (desktop), files beyond it are dropped from the result.
     * @default 9
     */
    limit?: number;
    /**
     * Kinds to offer. A camera that may record both is offered as two choices, a photo and a
     * video, since one camera session records one kind.
     * @default ['image', 'video']
     */
    kinds?: readonly MediaKind[];
    /** How the camera records when the person takes the camera route; unused for the library. */
    camera?: CameraOptions;
    /** Aborting it takes the source sheet down and rejects the call; a system picker stays until the person closes it, and what it returns is dropped. When its page unloads, it closes as if the person dismissed it. */
    signal?: AbortSignal;
}"###;

        /// An image or a video.
        type MediaKind = r###"'image' | 'video'"###;

        /// Where `lx.pick.media` may get media: the photo library or the camera.
        type PickMediaSource = r###"'library' | 'camera'"###;

        /// How the camera records, for `lx.pick.capture` and the camera route of `lx.pick.media`.
        type CameraOptions = r###"{
    /**
     * Which camera.
     * @default 'back'
     */
    facing?: 'back' | 'front';
    /** Longest video to record, in milliseconds; rounded up to whole seconds. */
    maxDurationMs?: number;
}"###;

        /// Options for `lx.pick.capture`: what the camera records.
        type CaptureOptions = r###"CameraOptions & {
    /** A photo or a video. */
    kind: MediaKind;
    /** Aborting it rejects the call at once; a system picker stays until the person closes it, and what it returns is dropped. When its page unloads, it closes as if the person dismissed it. */
    signal?: AbortSignal;
}"###;

        /// Representations the runtime can round-trip. Closed union.
        type ClipboardKind = r###"'text' | 'image'"###;

        /// Options for `lx.clipboard.read`.
        type ClipboardReadOptions = r###"{
    /** Omit to receive every representation the host can surface. */
    kind?: ClipboardKind;
}"###;

        /// Result of `lx.clipboard.readText`. Branch on `status`.
        /// A copied empty string is `{ status: 'ok', text: '' }`;
        /// an image-only clipboard has no `text`.
        type ClipboardTextResult = r###"{
    /** The clipboard was read. */
    status: 'ok';
    /** The text; absent when the clipboard holds none. */
    text?: string;
} | CanceledResult"###;

        /// Result of `lx.clipboard.read`. Omit `kind` to receive every
        /// representation this host can surface. A requested kind that is
        /// absent leaves `items` empty, not an error.
        type ClipboardReadResult = r###"{
    /** The clipboard was read. */
    status: 'ok';
    /** One entry per representation; empty when nothing matched. */
    items: readonly ClipboardItem[];
} | CanceledResult"###;

        /// One clipboard representation: text, or an image file. `read` returns them and `write`
        /// takes one, so an item read can be written back.
        type ClipboardItem = r###"{
    /** Plain text, at most 1 MiB to write. */
    kind: 'text';
    /** The text. */
    text: string;
} | {
    /** An image. */
    kind: 'image';
    /**
     * Read: a temporary `lx://temp` PNG, session-scoped and auto-cleaned; move or copy it with
     * `lx.fs` to keep it. Write: a PNG or JPEG at a managed `lx://` path or one `lx.pick`
     * returned (the same file rules as `lx.share`), re-encoded as the platform's image format;
     * rejects `E_INVALID_ARG` when it is not a decodable image.
     */
    path: string;
}"###;


        /// How `lx.media.compressImage` re-encodes the image.
        type CompressImageOptions = r###"{
    /**
     * JPEG quality, an integer from 0 to 100; values outside are clamped.
     * @default 80
     */
    quality?: number;
    /** Largest output width in pixels; the aspect ratio is kept. */
    maxWidth?: number;
    /** Largest output height in pixels; the aspect ratio is kept. */
    maxHeight?: number;
}"###;

        /// The image `lx.media.compressImage` wrote.
        type CompressImageResult = r###"{
    /** The compressed JPEG, a temporary `lx://` path. */
    path: string;
}"###;

        /// Where `lx.media.compressVideo` writes and how hard it compresses.
        type CompressVideoOptions = r###"{
    /** Aborting it stops the compression. */
    signal?: AbortSignal;
    /** Where to write it: an `lx://userdata`, `lx://usercache` or `lx://temp` path, or a path relative to `lx://userdata`. A temporary file when omitted. */
    to?: ManagedPath;
} & (
    | {
    /**
     * Compression quality preset.
     * Mutually exclusive with `bitrate`, `fps`, and `resolution`.
     */
    quality: VideoCompressQuality;
    bitrate?: never;
    fps?: never;
    resolution?: never;
}
    | {
    quality?: never;
    /**
     * Preferred target video bitrate in bits per second, as `VideoInfo.bitrate`.
     * May be adjusted or ignored by platform codec/runtime limitations.
     */
    bitrate?: number;
    /**
     * Preferred target frame rate in fps.
     * Some platforms may ignore this option.
     */
    fps?: number;
    /**
     * Target resolution scale ratio relative to source size, in range `(0, 1]`.
     * May be approximated or ignored by platform transcoder capabilities.
     */
    resolution?: number;
}
)"###;

        /// The smaller video `lx.media.compressVideo` wrote.
        type CompressVideoResult = r###"{
    /** The compressed video, an `lx://` path. */
    path: string;
    /** Width in pixels. */
    width: number;
    /** Height in pixels. */
    height: number;
    /** Duration in milliseconds. */
    durationMs: number;
    /**
     * Output file size in bytes.
     * Could be close to source size when platform falls back to source content.
     */
    size: number;
    /** MIME type, e.g. `video/mp4`. */
    type: string;
}"###;

        /// Handle returned by `lx.media.compressVideo`. Its progress counts the
        /// fraction done out of a `total` of 1.
        type CompressVideoTask = r###"CancelableTask<TransferProgress, CompressVideoResult>"###;

        /// The network `lx.network.wifi.connect` joins.
        type ConnectWifiOptions = r###"{
    /** Network name. */
    ssid: string;
    /** Omit for an open network. */
    password?: string;
    /** Aborting it stops waiting for the system, and the call rejects. */
    signal?: AbortSignal;
}"###;

        /// Result of `lx.network.wifi.connect`: the request was submitted, or the person
        /// declined the system prompt.
        type ConnectWifiResult = r###"{
    /** The system took the request; `onChange` reports the join. */
    status: 'ok';
} | CanceledResult"###;

        /// What a managed path is: a regular file, a directory or a symbolic link.
        type FsEntryKind = r###"'file' | 'directory' | 'symlink'"###;

        /// Why an `lx` call failed, where `code` alone does not say: `e.reason === 'wifiPasswordWrong'`.
        ///
        /// - `noAppForUrl` with `E_NOT_FOUND`
        /// - `cameraPermissionDenied` with `E_PERMISSION_DENIED`
        /// - `locationPermissionDenied` with `E_PERMISSION_DENIED`
        /// - `microphonePermissionDenied` with `E_PERMISSION_DENIED`
        /// - `photosPermissionDenied` with `E_PERMISSION_DENIED`
        /// - `storagePermissionDenied` with `E_PERMISSION_DENIED`
        /// - `clipboardPermissionDenied` with `E_PERMISSION_DENIED`
        /// - `locationServicesDisabled` with `E_INVALID_STATE`
        /// - `networkUnavailable` with `E_NETWORK`
        /// - `serverErrorStatus` with `E_NETWORK`
        /// - `connectionFailed` with `E_NETWORK`
        /// - `connectionClosed` with `E_NETWORK`
        /// - `deviceUnsupported` with `E_NOT_SUPPORTED`
        /// - `hostUpgradeRequired` with `E_NOT_SUPPORTED`
        /// - `wifiSystemError` with `E_NETWORK`
        /// - `wifiPasswordWrong` with `E_NETWORK`
        /// - `wifiTimedOut` with `E_TIMEOUT`
        /// - `wifiUnsupported` with `E_NOT_SUPPORTED`
        /// - `wifiPermissionDenied` with `E_PERMISSION_DENIED`
        /// - `wifiDisabled` with `E_INVALID_STATE`
        /// - `wifiNetworkNotFound` with `E_NOT_FOUND`
        /// - `placementUnsupported` with `E_NOT_SUPPORTED`
        /// - `appOpenInOtherRole` with `E_INVALID_STATE`
        /// - `rootSurfaceLocked` with `E_INVALID_STATE`
        /// - `surfaceClosed` with `E_INVALID_STATE`
        /// - `appUnderMaintenance` with `E_PERMISSION_DENIED`
        /// - `appSuspended` with `E_PERMISSION_DENIED`
        /// - `notControlApp` with `E_PERMISSION_DENIED`
        /// - `tabAlreadyOpen` with `E_INVALID_STATE`
        /// - `stackFull` with `E_INVALID_STATE`
        /// - `appClosed` with `E_INVALID_STATE`
        /// - `pageUnloaded` with `E_INVALID_STATE`
        /// - `tabBarNotDeclared` with `E_INVALID_STATE`
        /// - `directoryNotEmpty` with `E_INVALID_STATE`
        /// - `appIncompatible` with `E_NOT_SUPPORTED`
        /// - `appNotInstalled` with `E_NOT_FOUND`
        /// - `audioFormatUnsupported` with `E_NOT_SUPPORTED`
        /// - `audioOutputUnsupported` with `E_NOT_SUPPORTED`
        /// - `audioDisposed` with `E_INVALID_STATE`
        /// - `audioInterrupted` with `E_INVALID_STATE`
        /// - `audioNotLoaded` with `E_INVALID_STATE`
        /// - `microphoneInUse` with `E_INVALID_STATE`
        /// - `appHidden` with `E_INVALID_STATE`
        /// - `sourceInvalid` with `E_INVALID_ARG`
        /// - `sourceNotGranted` with `E_PERMISSION_DENIED`
        /// - `sourceIsDownload` with `E_NOT_SUPPORTED`
        /// - `sourceOpensApp` with `E_NOT_SUPPORTED`
        /// - `videoFormatUnsupported` with `E_NOT_SUPPORTED`
        /// - `videoDecodeFailed` with `E_INVALID_DATA`
        /// - `videoDecoderMissing` with `E_NOT_SUPPORTED`
        /// - `videoPlayerMissing` with `E_NOT_SUPPORTED`
        /// - `videoSeekUnsupported` with `E_NOT_SUPPORTED`
        /// - `videoSessionLimit` with `E_QUOTA`
        /// - `imageTooLarge` with `E_QUOTA`
        /// - `imageFormatUnsupported` with `E_NOT_SUPPORTED`
        /// - `imageDecodeFailed` with `E_INVALID_DATA`
        /// - `webviewCrashed` with `E_INVALID_STATE`
        /// - `webviewUnsupported` with `E_NOT_SUPPORTED`
        /// - `messageBacklogFull` with `E_QUOTA`
        /// - `storageQuotaExceeded` with `E_QUOTA`
        /// - `storageFull` with `E_IO`
        /// - `elementNotFound` with `E_NOT_FOUND`
        /// - `automationWaitTimedOut` with `E_TIMEOUT`
        /// - `evalTimedOut` with `E_TIMEOUT`
        /// - `webviewNotReady` with `E_INVALID_STATE`
        /// - `ambiguousTarget` with `E_INVALID_ARG`
        /// - `staleTarget` with `E_NOT_FOUND`
        /// - `desktopUnavailable` with `E_INVALID_STATE`
        /// - `pageNotFound` with `E_NOT_FOUND`
        /// - `hostRunRequired` with `E_INVALID_STATE`
        /// - `accessRevoked` with `E_PERMISSION_DENIED`
        /// - `fileReadOnly` with `E_PERMISSION_DENIED`
        /// - `fileTooLarge` with `E_QUOTA`
        /// - `handleForgotten` with `E_NOT_FOUND`
        /// - `pickerOpen` with `E_INVALID_STATE`
        type LxErrorReason = r###"'noAppForUrl' | 'cameraPermissionDenied' | 'locationPermissionDenied' | 'microphonePermissionDenied' | 'photosPermissionDenied' | 'storagePermissionDenied' | 'clipboardPermissionDenied' | 'locationServicesDisabled' | 'networkUnavailable' | 'serverErrorStatus' | 'connectionFailed' | 'connectionClosed' | 'deviceUnsupported' | 'hostUpgradeRequired' | 'wifiSystemError' | 'wifiPasswordWrong' | 'wifiTimedOut' | 'wifiUnsupported' | 'wifiPermissionDenied' | 'wifiDisabled' | 'wifiNetworkNotFound' | 'placementUnsupported' | 'appOpenInOtherRole' | 'rootSurfaceLocked' | 'surfaceClosed' | 'appUnderMaintenance' | 'appSuspended' | 'notControlApp' | 'tabAlreadyOpen' | 'stackFull' | 'appClosed' | 'pageUnloaded' | 'tabBarNotDeclared' | 'directoryNotEmpty' | 'appIncompatible' | 'appNotInstalled' | 'audioFormatUnsupported' | 'audioOutputUnsupported' | 'audioDisposed' | 'audioInterrupted' | 'audioNotLoaded' | 'microphoneInUse' | 'appHidden' | 'sourceInvalid' | 'sourceNotGranted' | 'sourceIsDownload' | 'sourceOpensApp' | 'videoFormatUnsupported' | 'videoDecodeFailed' | 'videoDecoderMissing' | 'videoPlayerMissing' | 'videoSeekUnsupported' | 'videoSessionLimit' | 'imageTooLarge' | 'imageFormatUnsupported' | 'imageDecodeFailed' | 'webviewCrashed' | 'webviewUnsupported' | 'messageBacklogFull' | 'storageQuotaExceeded' | 'storageFull' | 'elementNotFound' | 'automationWaitTimedOut' | 'evalTimedOut' | 'webviewNotReady' | 'ambiguousTarget' | 'staleTarget' | 'desktopUnavailable' | 'pageNotFound' | 'hostRunRequired' | 'accessRevoked' | 'fileReadOnly' | 'fileTooLarge' | 'handleForgotten' | 'pickerOpen'"###;

        /// The reasons each code may carry, for `LxReasonOf<C>`.
        type LxReasonByCode = r###"{
    /** The reasons an error with this code may carry. */
    E_ABORT: never;
    /** The reasons an error with this code may carry. */
    E_ALREADY_EXISTS: never;
    /** The reasons an error with this code may carry. */
    E_INTERNAL: never;
    /** The reasons an error with this code may carry. */
    E_INVALID_ARG: 'sourceInvalid' | 'ambiguousTarget';
    /** The reasons an error with this code may carry. */
    E_INVALID_DATA: 'videoDecodeFailed' | 'imageDecodeFailed';
    /** The reasons an error with this code may carry. */
    E_INVALID_STATE: 'locationServicesDisabled' | 'wifiDisabled' | 'appOpenInOtherRole' | 'rootSurfaceLocked' | 'surfaceClosed' | 'tabAlreadyOpen' | 'stackFull' | 'appClosed' | 'pageUnloaded' | 'tabBarNotDeclared' | 'directoryNotEmpty' | 'audioDisposed' | 'audioInterrupted' | 'audioNotLoaded' | 'microphoneInUse' | 'appHidden' | 'webviewCrashed' | 'webviewNotReady' | 'desktopUnavailable' | 'hostRunRequired' | 'pickerOpen';
    /** The reasons an error with this code may carry. */
    E_IO: 'storageFull';
    /** The reasons an error with this code may carry. */
    E_NETWORK: 'networkUnavailable' | 'serverErrorStatus' | 'connectionFailed' | 'connectionClosed' | 'wifiSystemError' | 'wifiPasswordWrong';
    /** The reasons an error with this code may carry. */
    E_NOT_FOUND: 'noAppForUrl' | 'wifiNetworkNotFound' | 'appNotInstalled' | 'elementNotFound' | 'staleTarget' | 'pageNotFound' | 'handleForgotten';
    /** The reasons an error with this code may carry. */
    E_NOT_SUPPORTED: 'deviceUnsupported' | 'hostUpgradeRequired' | 'wifiUnsupported' | 'placementUnsupported' | 'appIncompatible' | 'audioFormatUnsupported' | 'audioOutputUnsupported' | 'sourceIsDownload' | 'sourceOpensApp' | 'videoFormatUnsupported' | 'videoDecoderMissing' | 'videoPlayerMissing' | 'videoSeekUnsupported' | 'imageFormatUnsupported' | 'webviewUnsupported';
    /** The reasons an error with this code may carry. */
    E_PERMISSION_DENIED: 'cameraPermissionDenied' | 'locationPermissionDenied' | 'microphonePermissionDenied' | 'photosPermissionDenied' | 'storagePermissionDenied' | 'clipboardPermissionDenied' | 'wifiPermissionDenied' | 'appUnderMaintenance' | 'appSuspended' | 'notControlApp' | 'sourceNotGranted' | 'accessRevoked' | 'fileReadOnly';
    /** The reasons an error with this code may carry. */
    E_QUOTA: 'videoSessionLimit' | 'imageTooLarge' | 'messageBacklogFull' | 'storageQuotaExceeded' | 'fileTooLarge';
    /** The reasons an error with this code may carry. */
    E_TIMEOUT: 'wifiTimedOut' | 'automationWaitTimedOut' | 'evalTimedOut';
}"###;

        /// `data` of an `E_QUOTA` `storageQuotaExceeded` error: the limit a write would pass.
        type StorageQuotaErrorData = r###"{
    /** Which limit: one session's temp files, this lxapp's usercache or userdata, every lxapp in the host together, or this lxapp's `lx.storage`. */
    quota: 'temp' | 'usercache' | 'userdata' | 'host' | 'storage';
    /** The limit in bytes. */
    limitBytes: number;
    /** Bytes counted toward the limit when the write was refused. Absent for `host`, mostly other lxapps' bytes. */
    usedBytes?: number;
    /** Size of the file being written, when known. */
    requestedBytes?: number;
}"###;

        /// `data` of an `E_IO` `storageFull` error: the device is full even after LingXia gave up its caches. Ask the person to free space on the device.
        type StorageFullErrorData = r###"{
    /** Bytes the person must still free, when LingXia could measure it. */
    bytesToFree?: number;
}"###;

        /// A permission `lx.device.permission.get` reads and `lx.device.permission.request` asks for.
        type PermissionName = r###"'location' | 'camera' | 'photos' | 'microphone' | 'notifications'"###;

        /// A permission's state: `prompt` means asking would show the system's prompt; `denied`, that only the app's settings can change it.
        type PermissionState = r###"'granted' | 'denied' | 'prompt'"###;

        /// Where `lx.fs.copy` puts the copy.
        type FsCopyOptions = r###"{
    /** The destination file path. */
    to: ManagedPath;
    /**
     * Replace a file already at `to`.
     * @default false
     */
    overwrite?: boolean;
}"###;

        /// A haptic pulse for `lx.device.haptics`: `selection` is the light tick a View plays
        /// from its handlers; `short` and `long` are vibrations.
        type HapticKind = r###"'selection' | 'short' | 'long'"###;

        /// The screen's orientation.
        type DeviceOrientation = r###""portrait" | "landscape""###;

        /// Options every download takes: headers and an abort signal.
        type DownloadOptionsBase = r###"{
    /**
     * Optional request headers.
     * Restricted headers such as `Referer` are ignored by the runtime.
     */
    headers?: Readonly<Record<string, string>>;
    /** Aborting it cancels the download, and the task's `result` rejects. */
    signal?: AbortSignal;
}"###;

        /// Where any download landed.
        type DownloadResult = r###"AppDownloadResult | DownloadsDownloadResult"###;

        /// Options for a download into the user's Downloads folder.
        type DownloadsDownloadOptions = r###"DownloadOptionsBase & {
    /** The user's Downloads folder. Needs the host's downloads grant. */
    to: 'downloads';
    /** Filename hint; the host picks a free name next to it. */
    suggestedName?: string;
}"###;

        /// Where a download into the user's Downloads folder landed.
        type DownloadsDownloadResult = r###"{
    /** Where the file landed in the user's Downloads folder. */
    path: SystemDownloadsPath;
    /** The Downloads folder. */
    storage: 'downloads';
    /** MIME type from the response, when it named one. */
    type?: string;
    /** File size in bytes. */
    size: number;
}"###;

        /// Which frame `lx.media.videoThumbnail` takes and where it writes it.
        type VideoThumbnailOptions = r###"{
    /**
     * The frame's position from the start, in milliseconds.
     * @default 0
     */
    positionMs?: number;
    /** Where to write it: an `lx://userdata`, `lx://usercache` or `lx://temp` path, or a path relative to `lx://userdata`. A temporary file when omitted. */
    to?: ManagedPath;
    /** Largest output width in pixels; the aspect ratio is kept, nothing is cropped. */
    maxWidth?: number;
    /** Largest output height in pixels; the aspect ratio is kept, nothing is cropped. */
    maxHeight?: number;
    /**
     * JPEG quality, an integer from 0 to 100; values outside are clamped.
     * @default 80
     */
    quality?: number;
}"###;

        /// The image `lx.media.videoThumbnail` wrote.
        type VideoThumbnailResult = r###"{
    /** The thumbnail: the `to` path when it was an `lx://` path, else the `lx://` path written. */
    path: string;
    /**
     * Output image width in pixels.
     */
    width: number;
    /**
     * Output image height in pixels.
     */
    height: number;
    /**
     * Output MIME type, usually `image/jpeg`.
     */
    type: string;
}"###;

        /// One file type a file picker offers.
        type FileDialogFilter = r###"{
    /** Optional label shown in the native dialog (desktop only). */
    name?: string;
    /** Allowed extensions without dots, e.g. ['pdf', 'txt']. */
    extensions: readonly string[];
}"###;

        /// Options for `lx.device.location`.
        type LocationOptions = r###"{
    /**
     * Coordinate system of the result.
     * @default 'wgs84'
     */
    coordinates?: 'wgs84' | 'gcj02';
    /**
     * `high` asks for a precise fix; slower and costs more power.
     * @default 'balanced'
     */
    accuracy?: 'balanced' | 'high';
    /** Aborting it stops waiting for a fix, and the call rejects. */
    signal?: AbortSignal;
}"###;

        /// Which build of the host app is running, as `lx.host.info.buildEnv` reports it: a
        /// `dev` build or the `prod` one. Fixed for the build; an lxapp's own channel is
        /// `LxAppReleaseType`.
        type HostEnv = r###"'dev' | 'prod'"###;

        /// A step of applying a host app update: downloading or installing.
        type ControlUpdateApplyStage = r###"'download' | 'install'"###;

        /// A newer published host app version.
        type ControlUpdateInfo = r###"{
    /** The newer version. */
    version: string;
    /** Package size in bytes, when the feed names it. */
    size?: number;
    /** Release notes, one entry per line. */
    releaseNotes?: readonly string[];
    /**
     * How this update is applied. `store` opens the platform marketplace;
     * `direct` downloads and self-installs, the only case where
     * self-update is supported.
     * @supports control.update
     */
    via: 'direct' | 'store';
    /**
     * Apply this checked update.
     *
     * `apply()` is single-use for this update object. It also claims custom
     * host updates for the rest of this process, same as
     * {@link ControlUpdateApi.claim}.
     *
     * Await `task.result` when progress is not needed, or iterate the task
     * to render it.
     *
     * On `direct`, downloads and hands off install. On `store`, opens the
     * platform store listing (no package is downloaded) and resolves
     * `storeOpened`; whether the user then updates is not reported.
     */
    apply(): ControlUpdateTask;
}"###;

        /// What applying a host app update did.
        type ControlUpdateResult = r###"{
    /** `storeOpened` via `store`: the listing opened, nothing was installed. */
    outcome: 'installRequested' | 'storeOpened';
}"###;

        /// Handle returned by `apply()`. Its progress is the package download;
        /// `total` is present when the update named its size.
        type ControlUpdateTask = r###"Task<TransferProgress, ControlUpdateResult>"###;

        /// Which channel an lxapp build came from: a release or a draft.
        type LxAppReleaseType = r###"'release' | 'draft'"###;

        /// How media fills its box: crop, letterbox, stretch, or fit.
        type MediaObjectFit = r###"'cover' | 'contain' | 'fill' | 'fit'"###;

        /// A clockwise rotation in degrees.
        type MediaRotation = r###"0 | 90 | 180 | 270"###;

        /// Options for `lx.fs.mkdir`.
        type FsMkdirOptions = r###"{
    /**
     * Create missing parents too; no error when it exists.
     * @default false
     */
    recursive?: boolean;
}"###;

        /// A tab root of this lxapp.
        type TabName = r###"keyof LxAppPages extends never ? string : keyof LxAppTabs & string"###;

        /// Another lxapp, optionally at one of its pages.
        type AppTarget = r###"{
    /** The lxapp's id. */
    app: string;
    /** A page name of that lxapp; omit for its initial page. */
    page?: ExternalPageName;
    tab?: never;
    url?: never;
    declared?: never;
    /** The page's params. */
    params?: PageParams;
    /**
     * Lxapp publish channel.
     * @default 'release'
     */
    channel?: LxAppReleaseType;
    /** Install this version first if it is newer than the installed one; older versions are refused. */
    version?: string;
}"###;

        /// A web page, opened in the in-app browser. `lx.openExternal` hands a URL to the system.
        type UrlTarget = r###"{
    /** An `https` URL. */
    url: string | URL;
    page?: never;
    tab?: never;
    app?: never;
    declared?: never;
    params?: never;
}"###;

        /// A surface `lingxia.yaml` declares, by id, for `lx.nav.go`. Any lxapp may go to one
        /// marked `guests: true`; the Control app to every one.
        type DeclaredTarget = r###"{
    /** The declaration's id: its `lxapp`, `url` or `native` value. */
    declared: string;
    page?: never;
    tab?: never;
    app?: never;
    url?: never;
    params?: never;
}"###;

        /// Anywhere `lx.nav.go` and `lx.nav.open` take you: a page, a tab, another lxapp, or a URL.
        type NavTarget = r###"PageTarget | TabTarget | AppTarget | UrlTarget"###;



        /// Connectivity right now: whether it is up, its type and addresses.
        type NetworkInfo = r###"{
    /** Any network is usable. */
    connected: boolean;
    /**
     * `'none'` when offline. `'unknown'` with `connected: false` means the
     * platform has not reported yet.
     */
    networkType: NetworkType;
    /** The primary IPv4 address; `null` when not connected or the network has none. */
    ipv4: string | null;
    /** The primary IPv6 address; `null` when not connected or the network has none. */
    ipv6: string | null;
    /** The joined Wi-Fi network, or `null` when not on Wi-Fi. */
    wifi: {
        /** The device's own address on that network, whatever route a VPN sets; `null` before it has one. */
        readonly ipv4: string | null;
    } | null;
}"###;

        /// The kind of network the device is on.
        type NetworkType = r###"'none' | 'unknown' | 'wifi' | '2g' | '3g' | '4g' | '5g' | 'ethernet'"###;

        /// How `lx.openFile` shows the file.
        type OpenFileOptions = r###"{
    /**
     * Who shows it: `app` is the host's in-app viewer, and rejects when it cannot
     * show the type; `system` the OS's default app for the file; `auto` the
     * in-app viewer where it can, else the OS app.
     * @default 'auto'
     */
    viewer?: 'auto' | 'app' | 'system';
    /** The file's MIME type, when its extension does not say. */
    type?: string;
}"###;

        /// Native interaction supplied by the host around page content.
        type SurfaceInteraction = r###"{
    /**
     * Show the standard circular close button.
     * @default false
     */
    closeButton?: boolean;
    /**
     * What closes it besides its own controls: `tapOutside`, or `none`.
     * @default 'tapOutside' for floats, 'none' for windows
     */
    dismiss?: 'tapOutside' | 'none';
    /**
     * Block interaction with content below.
     * @default false
     */
    modal?: boolean;
}"###;

        /// The size a float, aside or window asks for.
        type SurfaceSize = r###"{
    /** Width hint. */
    width?: SurfaceSizeValue;
    /** Height hint. */
    height?: SurfaceSizeValue;
}"###;

        /// One side of a `SurfaceSize`.
        ///
        /// - number: absolute px, must be > 0
        /// - `${number}%`: percentage of the container, 0 < N ≤ 100
        ///
        type SurfaceSizeValue = r###"number | `${number}%`"###;

        /// A pushed page's line to the page that opened it (`page.opener`).
        type PageMessagePort = r###"{
    /**
     * Delivers `message` to the other side's `onMessage` handlers, at once and
     * as the same value (both sides share this Logic context; nothing is
     * copied). Until the other side first subscribes, messages wait for it.
     */
    send(message: unknown): void;
    /** Receives what the other side sends. Returns a function that removes the handler. */
    onMessage(handler: (message: unknown) => unknown, options?: SignalOptions): () => void;
}"###;

        /// A pushed or surface page's outcome. `canceled` means it left without a
        /// result: `user` (Back, a dismiss), `api` (closed by code, or `close()` before it
        /// opened), `opener` (the opener went away, or a newer result promise replaced this
        /// one), `reclaimed` (a hidden surface page unloaded under memory pressure), `appClosed`.
        type PageResult = r###"
    | {
        /** The page gave a result. */
        status: 'ok';
        /** What it set by `setResult` or `close(value)`. */
        value: JsonValue;
    }
    | {
        /** It left without a result. */
        status: 'canceled';
        /** Who ended it: the person, code, the opener, memory pressure, or the app closing. */
        reason: Extract<CloseReason, 'user' | 'api' | 'opener' | 'reclaimed' | 'appClosed'>;
    }"###;

        /// A page's params, keyed by name: what `lx.nav` passes and `onLoad` receives, each
        /// with the type it was passed with. Params from outside (an app link, a URL) are
        /// usually strings; validate them.
        type PageParams = r###"Record<string, PageParamValue>"###;

        /// A page param: any JSON value. `null` and `undefined` mean absent. The
        /// whole set of non-string params is limited to 8 KB as JSON.
        type PageParamValue = r###"JsonValue | undefined"###;

        /// What a preview does when an item ends: wait, go to the next, or loop.
        type PreviewMediaAdvance = r###"'wait' | 'next' | 'loop'"###;

        /// Why a media preview closed: the person, the last item ending, the system taking the
        /// screen, or playback failing.
        type PreviewMediaCloseReason = r###"Extract<CloseReason, 'user' | 'completed' | 'interrupted' | 'failed'>"###;

        /// How `lx.media.preview` shows its items.
        type PreviewMediaOptions = r###"{
    /**
     * The item shown first, by its index in the list; an index past either end shows the
     * nearest item. Must be an integer.
     * @default 0
     */
    startIndex?: number;
    /**
     * What happens when an item ends: `wait` stays on it, `next` moves on and closes after the
     * last, `loop` moves on and wraps to the first, so the preview closes only by `signal`,
     * the person or the system.
     * @default 'wait'
     */
    advance?: PreviewMediaAdvance;
    /**
     * Closes the preview; the returned Promise rejects with the signal's reason.
     */
    signal?: AbortSignal;
    /**
     * Show the `current/total` indicator at the top.
     * @default true for more than one item
     */
    showIndexIndicator?: boolean;
}"###;

        /// How a media preview ended.
        type PreviewMediaResult = r###"{
    /**
     * Why the preview session finished.
     */
    reason: PreviewMediaCloseReason;
    /**
     * Index of the item on screen when the session closed.
     */
    index: number;
    /**
     * The item on screen when the session closed — "what the user just
     * viewed/played", without mapping `index` back yourself.
     */
    source: PreviewMediaShownSource;
}"###;

        /// The item the user is (or was) looking at, handed back as the caller
        /// described it — `path` is returned verbatim, so it can be matched against
        /// the caller's own data without re-indexing an array.
        ///
        type PreviewMediaShownSource = r###"{
    /** The path exactly as passed in the request. */
    path: string;
    /** The media's kind: as passed, or guessed from the path when `kind` was omitted. */
    kind: MediaKind;
}"###;

        /// One image or video in a media preview.
        type PreviewMediaSource = r###"{
    /**
     * Media source path.
     *
     * Accepts an `https://` (or `http://`) URL for a remote image or video —
     * the host loads it directly, so no prior `lx.network.download` is required,
     * and its domain must be permitted by the app's network policy — an
     * `lx://` path (for example `lx://usercache/...`), or a sandbox-local path
     * that can be resolved by runtime access rules.
    */
    path: string;
    /** Image or video; guessed from the path when absent. */
    kind?: MediaKind;
    /**
     * Clockwise rotation in degrees.
     * @default the rotation the media's metadata records
     */
    rotation?: MediaRotation;
    /**
     * How a video fits the screen.
     * @default 'contain'
     */
    objectFit?: MediaObjectFit;
    /**
     * Display duration in milliseconds.
     * Effective when preview `advance` is not `wait`.
     */
    durationMs?: number;
}"###;



        /// Options for `lx.fs.remove`.
        type FsRemoveOptions = r###"{
    /**
     * Remove a directory and everything in it.
     * @default false
     */
    recursive?: boolean;
}"###;

        /// Where `lx.fs.rename` moves the file or directory.
        type FsRenameOptions = r###"{
    /** The new path. */
    to: ManagedPath;
    /**
     * Replace a file already at `to`; a directory is never replaced.
     * @default false
     */
    overwrite?: boolean;
}"###;


        /// Barcode symbology names aligned with the Web `BarcodeDetector` API.
        type BarcodeFormat = r###"'aztec' | 'code_128' | 'code_39' | 'code_93' | 'codabar' | 'data_matrix' | 'ean_13' | 'ean_8' | 'itf' | 'pdf417' | 'qr_code' | 'upc_a' | 'upc_e'"###;

        /// Options for `lx.pick.code`.
        type PickCodeOptions = r###"{
    /**
     * Read only from the camera; `false` also lets the person pick a picture.
     * @default true
     */
    onlyFromCamera?: boolean;
    /** Symbologies to read; every one when absent. */
    formats?: readonly BarcodeFormat[];
    /** Aborting it rejects the call at once; a system picker stays until the person closes it, and what it returns is dropped. When its page unloads, it closes as if the person dismissed it. */
    signal?: AbortSignal;
}"###;

        /// Result of `lx.pick.code`. `format` is the symbology that was read.
        type PickCodeResult = r###"{
    /** A code was read. */
    status: 'ok';
    /** Its decoded text. */
    value: string;
    /** The symbology that was read, or `'unknown'` when unrecognized. */
    format: BarcodeFormat | 'unknown';
} | CanceledResult"###;

        /// Share images, PDFs, or other files.
        ///
        type ShareFilesOptions = r###"ShareTitleOptions & {
    /**
     * File paths returned by LingXia APIs to share. Images, PDFs, and other
     * documents are all represented as file paths.
     *
     * Use `lx.pick.files` for system files and `lx.pick.media` for picked media;
     * pass the returned path here without parsing it.
     * Some platforms or receivers may limit multi-file shares. Share files one
     * at a time when targeting those receivers.
     *
     * `files` and `page` are mutually exclusive.
     * `text` is intentionally not supported for file shares because system
     * receivers handle text+attachment inconsistently.
     */
    files: readonly ManagedPath[];
    page?: never;
    text?: never;
}"###;

        /// What `lx.share` hands to the share sheet: text, the current page, or files.
        type ShareOptions = r###"ShareTextOptions | SharePageOptions | ShareFilesOptions"###;

        /// The current page as a share target, with or without params.
        type SharePage = r###"/**
 * Share the current page.
 */
true
/**
 * Share the current page with params.
 */
 | {
    /**
     * The page's params, encoded into the AppLink URL; they reach the receiver's
     * page as strings.
     */
    params?: Record<string, string | number | boolean>;
}"###;

        /// Share the current page as an AppLink.
        ///
        type SharePageOptions = r###"ShareTextBaseOptions & {
    /**
     * Share the current page. The runtime uses the current appId and page path
     * implicitly and shares it through the host AppLink configuration.
     *
     * Rejects when the host app has no `appLinks.hosts` configuration because
     * receivers would not be able to open the shared page.
     *
     * `title` and `text` are presentation hints. Platforms and receivers may
     * ignore them; on iOS the URL is shared by itself so receivers can render it
     * as a webpage card when they support that.
     *
     * `page` and `files` are mutually exclusive.
     */
    page: SharePage;
    files?: never;
}"###;

        /// What the share sheet reported.
        type ShareResult = r###"{
    /**
     * `completed` when shared, `user` when the person closed the sheet without sharing, and
     * `unknown` where the platform only sees the sheet open and close. Not part of the
     * `canceled` family, so "cannot tell" is never read as "not shared".
     */
    outcome: Extract<CloseReason, 'completed' | 'user' | 'unknown'>;
}"###;

        /// The title and text every share may carry.
        type ShareTextBaseOptions = r###"ShareTitleOptions & {
    /**
     * Share text body.
     */
    text?: string;
}"###;

        /// Share title/text only. Receiver support is platform/app dependent; some
        /// share extensions may reject text-only shares.
        ///
        type ShareTextOptions = r###"ShareTextBaseOptions & {
    page?: never;
    files?: never;
}"###;

        /// The title every share may carry.
        type ShareTitleOptions = r###"{
    /**
     * Share title.
     */
    title?: string;
}"###;

        /// The choices `lx.ui.actionSheet` shows.
        type ActionSheetOptions = r###"{
    /** The choices, in order. */
    items: readonly {
        /** What the result's `id` reports when this one is picked. */
        id: string;
        /** Text shown. */
        label: string;
    }[];
    /** `'danger'` draws the items as destructive. */
    tone?: 'default' | 'danger';
    /** Aborting it closes the sheet, and the call rejects. When its page unloads, it closes as if the person dismissed it. */
    signal?: AbortSignal;
}"###;

        /// An acknowledgement dialog has no cancel button.
        type AlertOptions = r###"{
    /** Detail below the title. */
    message?: string;
    /** Label of the only button. */
    confirmText?: string;
    /** Aborting it closes the dialog, and the call rejects. When its page unloads, it closes as if the person dismissed it. */
    signal?: AbortSignal;
}"###;
        /// A confirmation dialog always permits declining.
        type ConfirmOptions = r###"{
    /** Detail below the title. */
    message?: string;
    /** `'danger'` draws the confirm button as destructive. */
    tone?: 'default' | 'danger';
    /** Label of the accepting button. */
    confirmText?: string;
    /** Label of the declining button. */
    cancelText?: string;
    /** Aborting it closes the dialog, and the call rejects. When its page unloads, it closes as if the person dismissed it. */
    signal?: AbortSignal;
}"###;
        /// The toast `lx.ui.toast` returned.
        type ToastHandle = r###"{
    /**
     * Dismiss this toast only; harmless after a newer toast replaces it.
     * Before it shows, this cancels it.
     */
    dismiss(): void;
}"###;

        /// How `lx.ui.toast` looks and how long it stays.
        type ToastOptions = r###"{
    /**
     * `success` and `danger` add a matching icon above the text.
     * @default 'default'
     */
    tone?: 'default' | 'success' | 'danger';
    /** Show a spinner above the text instead of a tone icon. */
    loading?: boolean;
    /**
     * How long it stays, in milliseconds.
     * @default 1500
     */
    durationMs?: number;
    /**
     * Where it appears.
     * @default 'center'
     */
    position?: 'top' | 'center' | 'bottom';
    /**
     * Block taps on the page while it shows, so a running operation cannot be
     * started twice. Use it with `loading` when no button shows the wait.
     * @default false
     */
    modal?: boolean;
    /** Aborting it dismisses the toast. */
    signal?: AbortSignal;
}"###;

        /// One event of an `lx.network.sse` stream.
        type SseMessage = r###"{
    /** The `event:` field. @default 'message' */
    event: string;
    /** The `data:` lines, joined with `\n`. */
    data: string;
    /** The last `id:` the server sent; absent before the first. */
    id?: string;
}"###;

        /// Options for `lx.network.sse`.
        type SseOptions = r###"{
    /** HTTP method. @default 'GET' */
    method?: string;
    /** Request headers. */
    headers?: Readonly<Record<string, string>>;
    /**
     * Request body, sent again on every reconnect. A string goes as is; any
     * other JSON value goes as JSON, with `Content-Type: application/json`
     * unless `headers` sets one.
     */
    body?: string | JsonValue;
    /** Aborting it closes the stream and fails a pending read. */
    signal?: AbortSignal;
    /**
     * Milliseconds each connection waits for its response to start; a `signal`
     * bounds the whole stream instead.
     * @default 60000
     */
    startTimeoutMs?: number;
    /**
     * Milliseconds an open stream may send no bytes (heartbeats count) before
     * it counts as dropped. Unset: no limit.
     */
    idleTimeoutMs?: number;
    /** Sent as `Last-Event-ID` on the first connection, to resume a stream. */
    lastEventId?: string;
    /**
     * Retry a failed connection or a dropped stream; `true` works with any
     * method, and an object turns it on with its own delays. While on, a clean
     * close by the server reconnects too; a `204` ends iteration.
     * @default true for GET, false otherwise
     */
    reconnect?: boolean | {
        /** Milliseconds before the first retry, doubling after each. @default 1000 */
        baseDelayMs?: number;
        /** The longest delay, in milliseconds. @default 30000 */
        maxDelayMs?: number;
        /** Failed attempts in a row before the error is thrown. @default unlimited */
        maxRetries?: number;
    };
}"###;

        /// What `lx.network.sse` returns: iterate it with `for await`.
        type SseStream = r###"AsyncIterable<SseMessage> & {
    /** End iteration quietly and close the connection. */
    close(): void;
    /** The URL the stream connects to. */
    readonly url: string;
}"###;

        /// Current persistent-storage usage and configured limits.
        ///
        type StorageInfo = r###"{
    /** Stored data, in bytes. */
    usedBytes: number;
    /** The configured ceiling, in bytes. */
    limitBytes: number;
    /** Number of stored keys; `list()` names them. */
    keys: number;
}"###;

        /// What a surface's `closed` settles with.
        type SurfaceClosedEvent = r###"{
    /** Why it closed. */
    reason: SurfaceCloseReason;
}"###;

        /// Where the content came from. The discriminant on every surface
        /// handle, so `AnySurface` narrows without a runtime `typeof` check.
        ///
        type SurfaceKind = r###"'page' | 'declared' | 'app' | 'tab'"###;

        /// Where a surface is shown: with an ordered preference, the one the host
        /// chose.
        ///
        type SurfacePlacement = r###"'main' | 'aside' | 'float' | 'window' | 'sheet'"###;

        /// Window decoration. `system` is the standard title bar. `full`
        /// extends the page to the window edge while keeping the system
        /// minimize, maximize, resize, and drag affordances — the runtime owns
        /// a native drag strip across the top and publishes its height as
        /// `topInset` on the page-chrome snapshot, so a page that does nothing
        /// to opt in still cannot trap the user. A host without
        /// `nav.window.fullChrome` shows the standard title bar for it.
        ///
        type WindowChrome = r###"'system' | 'full'"###;

        /// What every surface handle carries, whatever opened it.
        ///
        type SurfaceBase = r###"{
    /** Which kind of surface this is; narrows the handle. */
    readonly kind: SurfaceKind;
    /** The caller-supplied identity, when this surface was opened with one. */
    readonly key?: string;
    /** Where it is shown now; live rather than a snapshot. */
    readonly placement: SurfacePlacement;
    /** True until the surface closes, or fails to open. */
    readonly alive: boolean;
    /** Whether it is shown, whichever side shows or hides it. Stays `true` while its lxapp is not in front. */
    readonly visible: Live<boolean>;
    /**
     * Settles when the surface is on screen; rejects when it could not open. Opening a live
     * surface again returns the same handle, and this is that request's. A handle found by
     * lookup has opened.
     * @throws {E_ABORT} `close()` came first.
     */
    readonly opened: Promise<void>;
    /**
     * Settles once, when the surface closes, whoever closed it; also when it never opened:
     * `reason: 'failed'`, or `'opener'` when its opener closed first. Never rejects.
     */
    readonly closed: Promise<SurfaceClosedEvent>;
    /**
     * Destroy the surface. Called before `opened` settles, it stops the open. Repeated calls
     * are idempotent.
     * @throws {E_INVALID_STATE} The stable root main: `reason` `'rootSurfaceLocked'`.
     */
    close(): Promise<void>;
}"###;

        /// Surfaces the host can hide, focus and restore without losing page state.
        ///
        type SurfaceShowable = r###"{
    /**
     * Restore a hidden surface. The page instance survived, so scroll
     * position, form input, and JS state come back with it. Idempotent.
     * @throws {E_INVALID_STATE} The surface has closed: `reason` `'surfaceClosed'`.
     */
    show(): Promise<void>;
    /**
     * Bring this surface to the front and expand it if collapsed. Idempotent.
     * @throws {E_INVALID_STATE} The surface has closed: `reason` `'surfaceClosed'`.
     */
    focus(): Promise<void>;
    /**
     * Hide without destroying. Idempotent.
     * @throws {E_INVALID_STATE} A main surface (`reason` `'rootSurfaceLocked'`), or a closed one (`'surfaceClosed'`).
     */
    hide(): Promise<void>;
}"###;

        /// Two-way messaging, available when both sides are lxapp pages.
        ///
        type SurfaceMessaging = r###"{
    /**
     * Sends to the other side: from the opener to the opened page, from the
     * page (`page.surface`) to its opener. Delivered at once and uncopied to
     * the other side's `onMessage` handlers; until it first subscribes,
     * messages wait for it.
     */
    send(message: unknown): void;
    /** Receives what the other side sends. Returns a function that removes the handler. */
    onMessage(handler: (message: unknown) => unknown, options?: SignalOptions): () => void;
}"###;


        /// A surface declared by the host in `lingxia.yaml`. A declaration that
        /// shows an lxapp is that app's `AppSurface` instead.
        ///
        type DeclaredSurface = r###"SurfaceBase & SurfaceShowable & {
    /** A surface `lingxia.yaml` declares. */
    readonly kind: 'declared';
}"###;

        /// Another lxapp: in the main area or an aside, or as a bottom sheet over its opener.
        /// Narrow on `placement`: a sheet is shown until it closes, so it has no
        /// `show`, `hide` or `focus`. A sheet asked for where the host has none is `'main'`.
        ///
        type AppSurface = r###"(SurfaceBase & SurfaceShowable & {
    /** Another lxapp. */
    readonly kind: 'app';
    /** Where it is shown. */
    readonly placement: 'main' | 'aside';
}) | (SurfaceBase & {
    /** Another lxapp. */
    readonly kind: 'app';
    /** A bottom sheet over the lxapp that opened it. */
    readonly placement: 'sheet';
})"###;

        /// External content in the in-app browser.
        ///
        type TabSurface = r###"(SurfaceBase & {
    /** An in-app browser tab. */
    readonly kind: 'tab';
    /** Where the browser is shown. */
    readonly placement: 'main' | 'aside';
    /** The handle is one tab, which it can activate and close. */
    readonly scope: 'tab';
    /** Brings this tab to the front. Rejects with `closed` once the tab is gone. */
    activate(): Promise<void>;
}) | (Omit<SurfaceBase, 'close' | 'closed'> & {
    /** In-app browser tabs. */
    readonly kind: 'tab';
    /** Where the browser is shown. */
    readonly placement: 'main' | 'aside';
    /** The handle is the browser's tab group; the shell owns its lifetime. */
    readonly scope: 'group';
})"###;

        /// Every surface handle, narrowable by `kind`.
        ///
        type AnySurface = r###"PageSurface | DeclaredSurface | AppSurface | TabSurface"###;

        /// Options every page placement of `lx.nav.open({ page }, options)` takes.
        type OpenPageShared = r###"{
    /**
     * A float accepts a percentage; a window is in logical pixels and ignores
     * one.
     */
    size?: SurfaceSize;
    /** Whether the content behind a float still takes input. */
    interaction?: SurfaceInteraction;
    /** Caller-owned identity, for `lx.nav.surface(key)` later. */
    key?: string;
}"###;

        /// How `lx.nav.open({ page }, options)` opens a page outside the main stack.
        /// A single placement is required: where the host cannot make it, the call
        /// fails `E_NOT_SUPPORTED`. An ordered array is the fallback, and
        /// `handle.placement` says which the host chose.
        type OpenPageOptions = r###"(OpenPageShared & {
    /** Floating over the page that opened it. */
    placement: 'float';
    /** Where the float anchors. */
    position?: SurfaceFloatPosition;
    chrome?: never;
}) | (OpenPageShared & {
    /** A desktop window of its own. */
    placement: 'window';
    /** Window decoration. */
    chrome?: WindowChrome;
    position?: never;
}) | (OpenPageShared & {
    /** The first placement the host can make, in order: `['window', 'float']`. */
    placement: readonly ('float' | 'window')[];
    chrome?: WindowChrome;
    position?: SurfaceFloatPosition;
})"###;

        /// Where `lx.nav.open({ url }, options)` opens the browser.
        type OpenUrlOptions = r###"{
    /**
     * `main` is a browser tab in the main area; `aside` docks the browser beside
     * it (a compact layout shows it through the browser's own chrome).
     * @default 'main'
     */
    placement?: 'main' | 'aside';
    /** Preferred docking side, with `placement: 'aside'`. */
    edge?: SurfaceEdge;
    /** Aside width. */
    size?: SurfaceSize;
    /** Stable identity for `lx.nav.surface(key)`. */
    key?: string;
}"###;

        /// Options of `lx.control.workspace.openDeclared` and `lx.control.terminal.open`.
        ///
        type OpenDeclaredOptions = r###"{
    /**
     * Which instance of the declaration: a declaration can be opened more than
     * once, and a new key creates one. Find it again with
     * `lx.control.workspace.get({ declared, key })`. 1 to 128 UTF-8 bytes.
     */
    key?: string;
    /** Open with a placement other than the declaration's, or move the live instance to it. */
    placement?: 'main' | 'aside' | 'float';
    /** Preferred docking side when the effective placement is `aside`. */
    edge?: SurfaceEdge;
}"###;

        /// What `lx.control.appDisplay.update` changes. Each key it carries is set;
        /// `undefined`, `null` or `''` restores the default, and a key left out
        /// keeps its value.
        type AppDisplayPatch = r###"{
    /** One line, 1 to 64 characters after trimming; blank restores the default. */
    name?: string | null;
    /**
     * A bundled path or `lx://` file: PNG, JPEG, WebP or SVG of at most 1 MiB,
     * raster images at most 4096 px on a side; SVG content is not validated.
     * Copied, so the source may go.
     */
    icon?: string | null;
}"###;

        /// How `lx.nav.open({ app }, options)` opens another lxapp as a bottom sheet over
        /// this one. Any lxapp may.
        type OpenAppSheetOptions = r###"{
    /**
     * Rises from the bottom over this app on phones and in the Runner; elsewhere
     * (desktop) the app opens as usual and the sheet options are ignored.
     */
    placement: 'sheet';
    /** How tall it rises. */
    size?: {
        /**
         * Height as a share of the window, a percentage only: `'40%'` to `'90%'`.
         * @default '70%'
         */
        height?: `${number}%`;
    };
    /**
     * Let the user drag it up to full screen.
     * @default true
     */
    expandable?: boolean;
    /**
     * Let the user dismiss it by dragging it down or tapping above it. Back still
     * navigates the sheet's lxapp, and closes it from its first page.
     * @default true
     */
    dismissible?: boolean;
}"###;

        /// Where `lx.control.workspace.open` shows another lxapp.
        type OpenAppOptions = r###"{
    /**
     * `main` takes the primary content area; `aside` a companion region beside it. An lxapp that
     * is new in either brings a window that is on screen in front of other programs. One
     * that shows there already does not, and neither does `lx.nav.go({ app })`;
     * `lx.control.activate()` brings it in front at any time. Under `lingxia dev` the app stays
     * behind in all these cases.
     */
    placement: 'main' | 'aside';
    /** Preferred docking side, with `placement: 'aside'`. */
    edge?: SurfaceEdge;
}"###;

        /// Snapshot item returned by `lx.control.workspace.list()`.
        type WorkspaceSurfaceInfo = r###"{
    /** Runtime or declaration identifier of the live surface. */
    readonly id: string;
    /** Content kind hosted by this surface. */
    readonly kind: SurfaceKind;
    /** Effective placement currently occupied by this surface. */
    readonly placement: SurfacePlacement;
    /** True when the surface is currently visible on screen. */
    readonly visible: boolean;
}"###;

        /// `lx.control.workspace`: the surfaces the product's shell shows.
        type WorkspaceApi = r###"{
    /**
     * Open or move another lxapp into the main area or an aside, and return its handle at once;
     * `opened` settles once it shows, and rejects with what the host refused. Opening a live
     * lxapp returns its handle and applies the new options.
     * @example
     * ```ts
     * const docs = lx.control.workspace.open({ app: 'com.example.docs' }, { placement: 'aside' });
     * await docs.opened;
     * ```
     * @throws {E_PERMISSION_DENIED} From an lxapp other than the Control app; on `opened`, the app is taken down (`reason` is `'appUnderMaintenance'` or `'appSuspended'`).
     * @throws {E_INVALID_ARG} An empty app id, an unknown option, or an unknown `placement`.
     * @throws {E_NOT_FOUND} On `opened`: an lxapp that cannot be installed.
     * @throws {E_NOT_SUPPORTED} On `opened`: the app's package is built for an older runtime line, or has a manifest this runtime refuses: `reason` `'appIncompatible'`.
     * @throws {E_INVALID_STATE} On `opened`: the root main surface asked to change role (`reason` `'rootSurfaceLocked'`), the lxapp is already open in the other role (`'appOpenInOtherRole'`), or this app's pending open failed (`'appClosed'`).
     */
    open(target: AppTarget, options: OpenAppOptions): AppSurface;
    /**
     * Open a surface declared in `lingxia.yaml`. A declaration that shows an lxapp
     * resolves to that app's `AppSurface`; narrow on `kind`. One that is
     * new in the main area or the side panel brings the window in front, as with `open`.
     * @throws {E_NOT_FOUND} `lingxia.yaml` declares no such surface.
     * @throws {E_PERMISSION_DENIED} Options from an lxapp other than the Control app.
     * @throws {E_INVALID_STATE} The root main surface asked to change role (`'rootSurfaceLocked'`), or this app's pending open failed (`'appClosed'`).
     * @throws {E_INVALID_ARG} A `key` on a declaration whose provider cannot make instances.
     */
    openDeclared(id: string, options?: OpenDeclaredOptions): Promise<DeclaredSurface | AppSurface>;
    /** Look up a live lxapp by `{ app }`, or a declaration by `{ declared, key? }`; `lx.nav.surface(key)` finds a keyed page or URL. */
    get<Q extends SurfaceQuery>(query: Q): SurfaceFound<Q>;
    /** List active surfaces managed by the host shell in the current window. */
    list(): readonly WorkspaceSurfaceInfo[];
    /**
     * Collapse an aside slot: `panel`, the side panel pages, apps and tabs share,
     * or `native`, the host's native view (the terminal).
     * @throws {E_PERMISSION_DENIED} From an lxapp other than the Control app.
     * @throws {E_INVALID_ARG} An unknown slot name.
     */
    collapse(slot?: 'panel' | 'native'): Promise<void>;
    /**
     * Show a collapsed aside slot again.
     * @throws {E_PERMISSION_DENIED} From an lxapp other than the Control app.
     * @throws {E_INVALID_ARG} An unknown slot name.
     */
    restore(slot?: 'panel' | 'native'): Promise<void>;
    /**
     * Move a live surface between `'main'` and `'aside'`.
     * @throws {E_PERMISSION_DENIED} From an lxapp other than the Control app.
     * @throws {E_INVALID_ARG} An empty id or unknown target placement.
     * @throws {E_INVALID_STATE} The stable root main surface asked to move out of main: `reason` `'rootSurfaceLocked'`.
     */
    move(id: string, options: {
        /** The placement it moves to. */
        to: 'main' | 'aside';
    }): Promise<void>;
}"###;

        /// Why something closed: one vocabulary, and each close takes the words that apply.
        type CloseReason = r###"
/** The person closed it. */
 | 'user'
/** Code closed it, by `close()`. */
 | 'api'
/** The lxapp or page that opened it went away. */
 | 'opener'
/** Its lxapp closed. */
 | 'appClosed'
/** Another took its place: a new sheet or banner, or one opened full screen. */
 | 'replaced'
/**
 * The host unloaded a hidden surface's page under memory pressure.
 * Treat as a normal close: the page instance is gone; further send /
 * show / hide calls will fail. The opener may immediately reopen if needed.
 */
 | 'reclaimed'
/** Its time ran out. */
 | 'timeout'
/** It ran to its end. */
 | 'completed'
/** The system took the screen. */
 | 'interrupted'
/** It failed, or never opened. */
 | 'failed'
 | 'unknown'"###;

        /// Why a surface closed.
        type SurfaceCloseReason = r###"Extract<CloseReason, 'user' | 'api' | 'opener' | 'appClosed' | 'replaced' | 'reclaimed' | 'failed' | 'unknown'>"###;

        /// `page.env`: the size class Logic acts on. Pixels and insets stay in
        /// the View's `env`.
        ///
        type PageEnvContext = r###"{
    /**
     * Whether the window currently has a dock region, so `placement: 'aside'` docks
     * beside the main instead of being reprojected as an overlay. A capability
     * of the window, not where this lxapp is presented.
     */
    readonly canDock: boolean;
    /** `compact` below 600 logical pixels of the page's width, `regular` from 600. */
    readonly sizeClass: 'compact' | 'regular';
}"###;

        /// Preferred docking side for an aside when the Host has room for a docked
        /// layout. `aside` selects the companion region; `edge` selects a side within
        /// it. `start` and `end` follow the display language: `end` is the right in a
        /// left-to-right language and the left in a right-to-left one (the default is
        /// `end`). Compact Hosts may reproject the same aside as a full-screen overlay.
        type SurfaceEdge = r###"'start' | 'end' | 'top' | 'bottom'"###;

        /// Where a float popup anchors (default `center`). `start` and `end` follow the display
        /// language, as `SurfaceEdge` does.
        type SurfaceFloatPosition = r###"'center' | 'top' | 'bottom' | 'start' | 'end'"###;

        /// Native system Downloads path. Do not pass this to `lx.fs`.
        type SystemDownloadsPath = r###"string & {
    readonly [systemDownloadsPathBrand]: 'system-downloads-path';
}"###;

        /// Where `lx.control.badge.set` and `clear` paint.
        type BadgeOptions = r###"{
    /**
     * Where to paint: `auto` is every product-owned surface; `appIcon` or `tray` names one.
     * @default 'auto'
     */
    surface?: 'auto' | 'appIcon' | 'tray';
}"###;

        /// What a badge call changed.
        type BadgeResult = r###"{
    /** Whether any surface took the change; `false` when one exists but declined, such as a hidden tray item. */
    painted: boolean;
}"###;

        /// A mark on the product's own system chrome, such as an unread count. A badge never
        /// prompts, and a notification never sets one.
        type BadgeApi = r###"{
    /**
     * Show `value` on the badge, such as an unread count; a count of `0` clears it. Above 99,
     * Windows paints `99+`; the other platforms draw the count as their system does for any app.
     * @supports control.badge
     * @platform macOS: the dock and the menu-bar item; not painted while the tray item is hidden or notifications are denied.
     * @platform Windows: the taskbar and the notification-area item; not painted there while that item is hidden.
     * @platform iOS: the home-screen icon, numbers only; needs notification permission.
     * @platform HarmonyOS: the home-screen icon.
     * @throws {E_NOT_SUPPORTED} The platform has no badge surface of the requested kind, such as on Android.
     * @throws {E_INVALID_ARG} An empty value, a number that is not a whole count from 0, or text where the platform paints numbers only.
     * @throws {E_PERMISSION_DENIED} From an lxapp other than the Control app.
     */
    set(value: string | number, options?: BadgeOptions): Promise<BadgeResult>;
    /**
     * Remove the badge.
     * @supports control.badge
     * @throws {E_NOT_SUPPORTED} The platform has no badge surface of the requested kind, such as on Android.
     * @throws {E_PERMISSION_DENIED} From an lxapp other than the Control app.
     */
    clear(options?: BadgeOptions): Promise<BadgeResult>;
}"###;

        /// One row of the tray item's menu.
        type TrayMenuItem = r###"{
    /** Text shown. */
    label: string;
    /** Runs when the person picks this item. */
    onSelect?: () => unknown;
    /** Greys it out. */
    disabled?: boolean;
    /** Draw a check mark. */
    checked?: boolean;
}"###;

        /// What `lx.control.tray.update` changes; an absent key is left as it is.
        type TrayPatch = r###"{
    /** A file in your bundle, or an `lx://` file. */
    icon?: string;
    /** Text beside the icon (macOS); `null` or `''` clears it. */
    title?: string | null;
    /** Show or hide the item. */
    visible?: boolean;
}"###;

        /// A line between rows of the tray item's menu.
        type TrayMenuSeparator = r###"{
    /** A line between items. */
    separator: true;
}"###;

        /// What `lx.app.update.pending` holds, and an `onError` failure's `data`: the bundle.
        type AppUpdateInfo = r###"{
    /** The downloaded bundle's version. */
    version?: string;
    /** The channel it came from. */
    channel?: "release" | "draft" | (string & {});
}"###;

        /// Upload options. The file streams from disk, so the size ceiling is
        /// the remote's, not memory.
        ///
        /// `bodyMode` picks the body shape, and with it which of the other
        /// fields apply:
        ///
        /// - `multipart` (default) wraps the file in a `multipart/form-data`
        ///   envelope beside the `fields` text fields — what an ordinary form
        ///   endpoint parses. `field`, `fileName`, and `fields` describe that
        ///   envelope. `fields`, when present, must contain at least one entry.
        /// - `raw` sends the file bytes as the entire body. Presigned
        ///   object-storage URLs (S3, OSS, Azure Blob) need this: a multipart
        ///   envelope would be stored verbatim as the object's contents,
        ///   boundary lines and all. `field`, `fields`, and `fileName` are
        ///   then rejected rather than silently dropped.
        ///
        /// @example
        /// ```ts
        /// // A presigned URL is signed for one method and one Content-Type,
        /// // so both have to match whatever the signer used.
        /// const task = lx.network.upload(presignedUrl, {
        ///   path: 'lx://media/clip.mp4',
        ///   method: 'PUT',
        ///   bodyMode: 'raw',
        ///   type: 'video/mp4',
        /// });
        /// for await (const { fraction } of task) render(fraction);
        /// const { ok, status } = await task.result;
        /// ```
        ///
        type UploadOptions = r###"{
    /** The file to send: an `lx://` path from a LingXia API, or a path relative to `lx://userdata`. */
    path: ManagedPath;
    /**
     * HTTP method.
     * A presigned URL is signed for exactly one method, usually `PUT`.
     * @default 'POST'
     */
    method?: 'POST' | 'PUT' | 'PATCH';
    /**
     * Optional request headers.
     * Restricted headers such as `Referer` are ignored by the runtime.
     * `Content-Type` is yours to set only under `bodyMode: 'raw'`, where it
     * wins over `type`; a multipart body owns the header, because it
     * carries the part boundary.
     */
    headers?: Readonly<Record<string, string>>;
    /**
     * The file's MIME type: the file part's type under `multipart`, the
     * request's `Content-Type` under `raw`.
     * @default 'application/octet-stream' under `raw`
     */
    type?: string;
    /** Aborting it cancels the upload, and the task's `result` rejects. */
    signal?: AbortSignal;
} & (
    | {
    /**
     * How the file bytes are framed.
     * @default 'multipart'
     */
    bodyMode?: 'multipart';
    /**
     * Name of the multipart part carrying the file.
     * @default 'file'
     */
    field?: string;
    /** Text fields sent alongside the file. Must be non-empty when set. */
    fields?: Record<string, string>;
    /** Filename announced for the file part. Defaults to the file's own name. */
    fileName?: string;
}
    | {
    /** Send the file bytes as the whole body. Multipart fields are rejected. */
    bodyMode: 'raw';
    field?: never;
    fields?: never;
    fileName?: never;
}
)"###;

        /// Handle returned by `lx.network.upload`; progress counts request body bytes. `result` is
        /// the server's answer as a `Response`: any HTTP status resolves.
        type UploadTask = r###"CancelableTask<TransferProgress, Response>"###;

        /// A preset size for `lx.media.compressVideo`.
        type VideoCompressQuality = r###"'low' | 'medium' | 'high'"###;

        /// Options for `page.videoStream(options)`: registers a page-scoped pushed stream
        /// and returns an opaque `"lx-stream://<id>"` URL for `<video src>` / `<video sources>`.
        type VideoStreamOptions = r###"{
    /** The name the Rust host registered the provider under. */
    provider: string;
    /** Stream identity (no secrets): canonical JSON equality determines deduplication. */
    params?: Record<string, unknown>;
    /** Auth credentials (e.g. token): stays in Logic/Rust; updating keeps the same src. */
    credentials?: Record<string, unknown>;
}"###;

        /// Local video metadata for client-side upload preflight and presentation.
        ///
        /// Track-level codec and audio fields are best-effort. The receiving service
        /// must still validate the uploaded bytes; this result does not indicate
        /// whether the file already exists in cloud storage.
        type VideoInfo = r###"{
    /**
     * Encoded display width in pixels.
     */
    width: number;
    /**
     * Encoded display height in pixels.
     */
    height: number;
    /**
     * Video duration in milliseconds.
     */
    durationMs: number;
    /**
     * Exact local file size in bytes.
     */
    size: number;
    /**
     * Clockwise rotation in degrees (usually `0 | 90 | 180 | 270`).
     */
    rotation?: number;
    /**
     * Average bitrate in bits per second (bps).
     */
    bitrate?: number;
    /**
     * Frame rate in frames per second (fps).
     */
    fps?: number;
    /**
     * Best-effort container MIME type, e.g. `video/mp4`.
     * It may be inferred from the file extension when the platform does not expose it.
     */
    type?: string;
    /**
     * Normalized video-track codec MIME type. Known values include `video/avc`,
     * `video/hevc`, `video/x-vnd.on2.vp8`, `video/x-vnd.on2.vp9`, `video/av01`,
     * `video/mp4v-es`, `video/mpeg2`, and `video/mjpeg`. Other valid `video/*`
     * values may be returned for codecs added by the platform. Omitted when the
     * platform cannot determine it.
     */
    videoCodec?: string;
    /**
     * Whether an audio track was detected. Omitted when the platform cannot determine it.
     */
    hasAudio?: boolean;
    /**
     * Best-effort audio-track codec MIME type, e.g. `audio/mp4a-latm` or `audio/opus`.
     * Omitted when there is no audio track or the platform cannot determine it.
     */
    audioCodec?: string;
    /**
     * Resolved path used by runtime (typically `lx://...`).
     */
    path: string;
}"###;

        /// A Wi-Fi network the device joined or left.
        type WifiChange = r###"WifiInfo & {
    /** The device is joined to this network now. */
    connected: boolean;
}"###;

        /// How `lx.fs.write` writes: how text is read, and whether to replace a file.
        type FsWriteOptions = r###"{
    /**
     * How text `data` is read; `base64` decodes it to bytes before writing. Bytes are written
     * as they are.
     * @default 'utf8'
     */
    encoding?: 'utf8' | 'base64';
    /**
     * Replace a file already at the path; `false` rejects instead.
     * @default true
     */
    overwrite?: boolean;
}"###;

        /// One app-declared shell sidebar action. It is a stateless command, not a
        /// selectable navigation item: the shell invokes `onSelect` once and
        /// does not infer a target or active state.
        ///
        /// `value` is footer-only, so a header action with one does not type-check. In the
        /// collapsed rail every action is an icon button; cell size, row, weight, color and
        /// selected state are the shell's.
        type SidebarAction = r###"SidebarActionBase & (
    | {
        /** Caption row: at most two, icon-only. */
        placement: 'header';
        value?: never;
      }
    | {
        /** Always reachable; scrolls after five rows. */
        placement: 'footer';
        /**
         * The action's current value: a fact that changes with the scene,
         * such as the working brand, store, or account. Drawn beside the icon,
         * tail-truncated, on the rest of its row. Absent or empty, the action
         * is an icon button. At most two footer actions may carry one.
         */
        value?: string;
      }
)"###;

        /// Fields shared by both sidebar action placements.
        type SidebarActionBase = r###"{
    /** Stable, non-empty id; unique across both header and footer actions. */
    id: string;
    /**
     * Local lxapp-accessible icon. Use a bundled relative path such as
     * `public/settings.svg`, or an `lx://temp`, `lx://usercache`, or
     * `lx://userdata` path returned by LingXia file APIs. Native absolute paths,
     * parent traversal, `file:` URLs, and network URLs are rejected; download a
     * remote icon before registration.
     *
     * SVG is a template glyph tinted by the host. Raster PNG/JPEG/WebP retains
     * its colour and is center-cropped to the square icon slot, which is suitable
     * for a brand logo; provide square artwork when the crop matters. A path in
     * `lx://temp` is temporary, so download and register it again after the next
     * Logic launch rather than persisting it.
     *
     * Icon-only actions are told apart by their icon alone: give each one a
     * distinct icon.
     */
    icon: string;
    /**
     * Stable name, such as "Brand". The tooltip and accessibility name; it is
     * never drawn in the sidebar. Put a changing fact in `value` instead.
     */
    label: string;
    /** Visible but non-activatable when true. Defaults to false. */
    disabled?: boolean;
    /**
     * Called once for each enabled mouse, keyboard, accessibility, shortcut, or
     * automation activation. Explicitly open or navigate to the desired content.
     */
    onSelect: () => unknown;
}"###;

        /// Mutable presentation fields for an existing sidebar action. The patch
        /// must contain at least one field. A key that is present is set; a key
        /// that is absent is left unchanged. Use `replace` to change `placement`
        /// or `onSelect`.
        type SidebarActionUpdate = r###"{
    /** Replacement local icon, with the same path rules as registration. */
    icon?: string;
    /** Replacement non-empty tooltip/accessibility name. */
    label?: string;
    /**
     * Replacement footer value. `undefined`, `null`, or `''` clears it, so
     * `{ value: brand?.name }` clears the value when there is no brand.
     */
    value?: string | null;
    /** Whether the action remains visible but rejects activation. */
    disabled?: boolean;
}"###;

        /// Audio playback owned by Logic: long-form players, short effects, and the output route.
        type AudioApi = r###"{
    /**
     * Record the microphone while the lxapp is shown, asking for permission first. The app's players pause; those with `resumeAfterInterruption` resume after.
     * @supports audio.record
     * @example
     * ```ts
     * const recording = lx.audio.record({ signal: page.signal });
     * stop = () => recording.stop(); // for your Stop button
     * const { path } = await recording.result;
     * ```
     * @throws {E_INVALID_ARG} Malformed options.
     * @throws {E_NOT_SUPPORTED} `capabilities.audioRecord` does not let this lxapp record, or the host has no audio backend.
     */
    record(options?: AudioRecordOptions): AudioRecording;
    /**
     * Create a foreground long-form player. With `signal` it ends with the page; without one it
     * lives until the lxapp is destroyed, so a player created in a shared module serves every page.
     * @example
     * ```ts
     * // shared/player.ts
     * export const player = lx.audio.createPlayer();
     * // a page
     * definePage({ follow: { audio: player.state }, setup: () => ({ actions: { play: () => player.play() } }) });
     * ```
     * @supports audio
     * @throws {E_NOT_SUPPORTED} This host has no audio backend.
     * @throws {E_INVALID_ARG} Malformed player options.
     */
    createPlayer(options?: AudioPlayerOptions): AudioPlayer;
    /**
     * Preload a short effect for low-latency, polyphonic playback; a remote URL is fetched once into the HTTP cache.
     * @supports audio
     * @throws {E_NOT_SUPPORTED} This host has no audio backend, or the format cannot be decoded (`reason: 'audioFormatUnsupported'`).
     * @throws {E_INVALID_ARG} Malformed source or options, or a sound over the 10 MiB cap.
     * @throws {E_NOT_FOUND} No file at the local `lx://` path, or the server answered 404.
     * @throws {E_PERMISSION_DENIED} Remote host is not allowed by the network policy.
     * @throws {E_NETWORK} The remote fetch failed.
     * @throws {E_QUOTA} Staging the sound would pass the temporary storage limit: `reason` `'storageQuotaExceeded'`, `data` a `StorageQuotaErrorData`.
     * @throws {E_IO} The device is full: `reason` `'storageFull'`, `data` a `StorageFullErrorData`.
     * @throws {E_INVALID_DATA} Decoding failed.
     */
    loadSound(source: AudioSource | AudioBytes, options?: LoadSoundOptions): Promise<Sound>;
    /** Where audio plays now: read it with `get()`, or `watch`/`follow` it across changes. */
    readonly route: AudioRouteApi;
}"###;

        /// Reactive handle for the host's current audio output route.
        type AudioRouteApi = r###"Live<AudioRoute>"###;

        /// How a participant shares audio focus: `exclusive` pauses other exclusive streams, `duck` lowers them, and `mix` plays alongside.
        type AudioFocus = r###"'exclusive' | 'duck' | 'mix'"###;

        /// Requested output on the built-in route; external wired, Bluetooth, USB, and AirPlay devices always take precedence.
        type AudioOutput = r###"'auto' | 'speaker' | 'earpiece'"###;

        /// Remote or local audio source: an `http(s)` URL under the network grant, or an `lx://lxapp/`, `lx://userdata/`, `lx://usercache/`, or `lx://temp/` path.
        type AudioSource = r###"string | URL | AudioRequestSource"###;

        /// Audio source with request headers or a container MIME hint.
        type AudioRequestSource = r###"{
    /** Remote `http(s)` URL or managed `lx://` path; relative and native paths are rejected. */
    url: string | URL;
    /**
     * Request headers for a remote source.
     * @platform iOS, macOS, Android, HarmonyOS: sent with the media request.
     * @platform Windows: rejected because the platform player cannot attach custom headers.
     */
    headers?: Readonly<Record<string, string>>;
    /** Container MIME hint when the URL has no extension, such as `application/x-mpegURL`. */
    type?: string;
}"###;

        /// Encoded audio bytes held in memory for `lx.audio.loadSound`.
        type AudioBytes = r###"{
    /** Encoded audio bytes, at most 10 MiB. */
    bytes: BinaryFileData;
    /** Container MIME type, such as `audio/wav` or `audio/mpeg`. */
    type: string;
}"###;

        /// Queue repeat mode: stop after the last item, loop the current item, or wrap the queue.
        type AudioRepeat = r###"'off' | 'one' | 'all'"###;

        /// Configuration for `lx.audio.createPlayer`.
        type AudioPlayerOptions = r###"{
    /**
     * Focus mode requested while playing.
     * @default 'exclusive'
     */
    focus?: AudioFocus;
    /**
     * Silence playback when the hardware silent switch is on (`true` when `focus` is `'mix'`, `false` otherwise).
     * @platform iOS: follows the ring/silent switch.
     */
    obeySilentSwitch?: boolean;
    /**
     * Preferred built-in output route; `'earpiece'` requires `audio.output.earpiece`.
     * @supports audio.output.earpiece
     * @default 'auto'
     */
    output?: AudioOutput;
    /**
     * Switch to the earpiece and dim the screen when held to the ear; ignored without a sensor.
     * @supports audio.proximity
     * @default false
     */
    proximity?: boolean;
    /**
     * Resume automatically when an external interruption ends with `shouldResume`.
     * @default false
     */
    resumeAfterInterruption?: boolean;
    /**
     * Initial linear gain from `0` to `1`.
     * @default 1
     */
    volume?: number;
    /**
     * Initial pitch-preserving playback rate from `0.5` to `2`.
     * @default 1
     */
    playbackRate?: number;
    /**
     * Initial queue repeat mode.
     * @default 'off'
     */
    repeat?: AudioRepeat;
    /**
     * How often `state` reports the position while playing, in milliseconds; `0` reports it only on transitions.
     * @default 250
     */
    timeUpdateIntervalMs?: number;
    /** Aborting disposes the player; pass `page.signal` to tie it to a page. */
    signal?: AbortSignal;
}"###;

        /// Lifecycle state of an `AudioPlayer`: `stopped` rewinds and releases focus, while `ended` marks the end of the queue.
        type AudioPlaybackState = r###"'idle' | 'loading' | 'paused' | 'playing' | 'stopped' | 'ended' | 'failed' | 'disposed'"###;

        /// Active physical or virtual audio output route.
        type AudioRoute = r###"{
    /** Active output device category. */
    output: 'speaker' | 'earpiece' | 'headphones' | 'bluetooth' | 'usb' | 'hdmi' | 'airplay' | 'other';
    /** Human-readable device name when reported by the OS. */
    name?: string;
}"###;

        /// Failure snapshot on `AudioPlayerState.error` and `onError`.
        type AudioPlayerError = r###"LxFailure<LxErrorCode> & {
    /** Queue index that failed, or `null` when no item was active. */
    readonly index: number | null;
}"###;

        /// Immutable snapshot of an `AudioPlayer`; `follow` or `watch` it to draw the whole player.
        type AudioPlayerState = r###"{
    /** Current playback lifecycle state. */
    readonly playback: AudioPlaybackState;
    /** Decoder is stalled waiting for media data. */
    readonly buffering: boolean;
    /** Seek operation is in flight. */
    readonly seeking: boolean;
    /** Playback position in milliseconds: delivered every `timeUpdateIntervalMs` while playing, extrapolated by `get()`. */
    readonly positionMs: number;
    /** Item duration in milliseconds, or `null` while unknown or live. */
    readonly durationMs: number | null;
    /** Buffered media position in milliseconds. */
    readonly bufferedMs: number;
    /** The loaded queue in playback order; empty before `load`. */
    readonly queue: readonly AudioQueueItem[];
    /** Active zero-based queue index, or `null` before loading. */
    readonly index: number | null;
    /** Active queue item, or `null` before loading. */
    readonly item: AudioQueueItem | null;
    /** Configured linear volume from `0` to `1`. */
    readonly volume: number;
    /** Whether output is muted independently of `volume`. */
    readonly muted: boolean;
    /** Pitch-preserving playback rate from `0.5` to `2`. */
    readonly playbackRate: number;
    /** Active repeat mode. */
    readonly repeat: AudioRepeat;
    /** Requested built-in output route; `lx.audio.route` is where audio actually plays. */
    readonly output: AudioOutput;
    /** Last playback or load error, or `null` when healthy. */
    readonly error: AudioPlayerError | null;
}"###;

        /// One entry in an `AudioPlayer` queue; every field comes back verbatim on `state.queue` and `state.item`.
        type AudioQueueItem = r###"{
    /** Media source for this item. */
    source: AudioSource;
    /** Caller-owned identifier. */
    id?: string;
    /** Track title. */
    title?: string;
    /** Performing artist. */
    artist?: string;
    /** Album or collection name. */
    album?: string;
    /** Cover image: an `http(s)` URL or `lx://` path. */
    artwork?: string;
    /**
     * Initial start offset in milliseconds on first load.
     * @default 0
     */
    startMs?: number;
}"###;

        /// Options for `AudioPlayer.load`.
        type AudioLoadOptions = r###"{
    /**
     * Start playback immediately once loaded, staying `loading` until audio renders.
     * @default false
     */
    autoplay?: boolean;
    /**
     * Zero-based queue index to load first.
     * @default 0
     */
    startIndex?: number;
}"###;

        /// Cause of an audio interruption; `recording` is this app using the microphone.
        type AudioInterruptionReason = r###"'system' | 'call' | 'otherApp' | 'focusTaken' | 'appHidden' | 'recording'"###;

        /// Audio interruption lifecycle event (`began` when paused, `ended` when the interruption clears).
        type AudioInterruption = r###"{
    /** Whether the interruption just started or just cleared. */
    phase: 'began' | 'ended';
    /** What caused the interruption. */
    reason: AudioInterruptionReason;
    /** OS hint on `ended` indicating playback may resume. */
    shouldResume: boolean;
    /** Whether the player resumed playback automatically. */
    resumed: boolean;
}"###;

        /// Queue item transition payload delivered to `AudioPlayer.onItemChange`.
        type AudioItemChange = r###"{
    /** New zero-based queue index. */
    index: number;
    /** Queue item at `index`. */
    item: AudioQueueItem;
    /** What triggered the change: `load`, the previous item ending (`auto`), or a command. */
    reason: 'load' | 'auto' | 'next' | 'previous' | 'skip';
}"###;

        /// Foreground long-form audio player. Commands settle after the `state` transition they cause; one replaced by a later command rejects `E_ABORT`, which needs no handling.
        type AudioPlayer = r###"{
    /** Everything the player shows, position included: `get()` reads it, `watch()` or `follow` keeps a page current. */
    readonly state: Live<AudioPlayerState>;
    /**
     * Replace the queue and load it: one source or item, or a list starting at `startIndex`.
     * @throws {E_INVALID_ARG} Empty queue, out-of-range `startIndex`, or invalid source.
     * @throws {E_NOT_FOUND} Local `lx://` file does not exist.
     * @throws {E_PERMISSION_DENIED} Remote host is not allowed by the network policy.
     * @throws {E_NETWORK} Remote media request failed.
     * @throws {E_INVALID_DATA} Media stream could not be decoded.
     * @supports audio
     * @throws {E_NOT_SUPPORTED} Container or codec is unsupported (`reason: 'audioFormatUnsupported'`).
     * @throws {E_ABORT} A later `load` or `stop` took over.
     * @throws {E_INVALID_STATE} Player disposed (`reason: 'audioDisposed'`).
     */
    load(target: AudioSource | AudioQueueItem | readonly AudioQueueItem[], options?: AudioLoadOptions): Promise<void>;
    /**
     * Start or resume playback; resolves once audio renders and restarts from item 0 after `ended`.
     * @supports audio.output.earpiece
     * @throws {E_NOT_SUPPORTED} Earpiece output requested on a device without a receiver (`reason: 'audioOutputUnsupported'`).
     * @throws {E_ABORT} A later `pause`, `stop` or `load` took over.
     * @throws {E_INVALID_STATE} Nothing loaded (`'audioNotLoaded'`), the lxapp is hidden (`'appHidden'`), another stream took focus (`'audioInterrupted'`), or disposed (`'audioDisposed'`).
     */
    play(): Promise<void>;
    /**
     * Pause playback at the current position and release audio focus.
     * @throws {E_INVALID_STATE} Player is disposed (`reason: 'audioDisposed'`).
     */
    pause(): Promise<void>;
    /**
     * Pause, rewind to `0`, and release the native decoder and audio focus.
     * @throws {E_INVALID_STATE} Player is disposed (`reason: 'audioDisposed'`).
     */
    stop(): Promise<void>;
    /**
     * Seek to `positionMs` within the active item.
     * @throws {E_INVALID_ARG} Negative position.
     * @throws {E_ABORT} A later `seek` or `load` took over.
     * @throws {E_INVALID_STATE} No item ready to seek (`'audioNotLoaded'`) or disposed (`'audioDisposed'`).
     */
    seek(positionMs: number): Promise<void>;
    /**
     * Advance to the next item in the queue (wrapping when `repeat` is `'all'`).
     * @throws {E_INVALID_ARG} Already at the last item with `repeat` not `'all'`.
     * @throws {E_ABORT} A later command took over.
     * @throws {E_INVALID_STATE} Nothing loaded (`'audioNotLoaded'`) or disposed (`'audioDisposed'`).
     */
    next(): Promise<void>;
    /**
     * Restart the current item when past 3 s or at item 0 (with `repeat` not `'all'`); otherwise step to the previous item (wrapping when `repeat` is `'all'`).
     * @throws {E_ABORT} A later command took over.
     * @throws {E_INVALID_STATE} Nothing loaded (`'audioNotLoaded'`) or disposed (`'audioDisposed'`).
     */
    previous(): Promise<void>;
    /**
     * Jump to the queue item at zero-based `index`.
     * @throws {E_INVALID_ARG} `index` is outside the queue.
     * @throws {E_ABORT} A later command took over.
     * @throws {E_INVALID_STATE} Player disposed (`reason: 'audioDisposed'`).
     */
    skipTo(index: number): Promise<void>;
    /**
     * Set linear playback volume (`0` to `1`); `state` shows it at once.
     * @throws {E_INVALID_ARG} Out of range.
     * @throws {E_INVALID_STATE} Player is disposed (`reason: 'audioDisposed'`).
     */
    setVolume(volume: number): void;
    /**
     * Mute or unmute output while preserving `volume`.
     * @throws {E_INVALID_STATE} Player is disposed (`reason: 'audioDisposed'`).
     */
    setMuted(muted: boolean): void;
    /**
     * Set pitch-preserving playback rate (`0.5` to `2`).
     * @throws {E_INVALID_ARG} Out of range.
     * @throws {E_INVALID_STATE} Player is disposed (`reason: 'audioDisposed'`).
     */
    setPlaybackRate(rate: number): void;
    /**
     * Set the queue repeat mode.
     * @throws {E_INVALID_STATE} Player is disposed (`reason: 'audioDisposed'`).
     */
    setRepeat(mode: AudioRepeat): void;
    /**
     * Request a built-in output route (`'auto'`, `'speaker'`, or `'earpiece'`).
     * @throws {E_INVALID_ARG} Invalid output mode, or `'earpiece'` on a `'mix'` player.
     * @supports audio.output.earpiece
     * @throws {E_NOT_SUPPORTED} `'earpiece'` on a device without a receiver (`reason: 'audioOutputUnsupported'`).
     * @throws {E_INVALID_STATE} Player is disposed (`reason: 'audioDisposed'`).
     */
    setOutput(output: AudioOutput): Promise<void>;
    /** Subscribe to queue item transitions. */
    onItemChange(listener: (event: AudioItemChange) => unknown, options?: SignalOptions): () => void;
    /** Subscribe to load and playback failures. */
    onError(listener: (event: AudioPlayerError) => unknown, options?: SignalOptions): () => void;
    /** Subscribe to calls, other apps, focus loss, and the lxapp hiding, as they pause and release this player. */
    onInterruption(listener: (event: AudioInterruption) => unknown, options?: SignalOptions): () => void;
    /** Release the native player and its focus; idempotent. */
    dispose(): void;
}"###;

        /// Options for `lx.audio.loadSound`.
        type LoadSoundOptions = r###"{
    /**
     * Focus mode while a voice is playing; sounds mix or duck and never take exclusive focus.
     * @default 'mix'
     */
    focus?: 'duck' | 'mix';
    /**
     * Silence voices when the hardware silent switch is on (`true` when `focus` is `'mix'`, `false` otherwise).
     * @platform iOS: follows the ring/silent switch.
     */
    obeySilentSwitch?: boolean;
    /**
     * Maximum simultaneous voices (`1` to `16`); starting one more stops the oldest voice.
     * @default 4
     */
    maxVoices?: number;
    /**
     * Aborting cancels a pending load and disposes the loaded sound.
     * @throws {E_ABORT} Aborted while loading.
     * @throws {E_TIMEOUT} An `AbortSignal.timeout` ran out while loading.
     */
    signal?: AbortSignal;
}"###;

        /// Per-voice playback parameters for `Sound.play`.
        type SoundPlayOptions = r###"{
    /**
     * Voice linear gain from `0` to `1`.
     * @default 1
     */
    volume?: number;
    /**
     * Playback rate multiplier from `0.5` to `2`.
     * @default 1
     */
    playbackRate?: number;
    /**
     * Stereo balance from `-1` (left) to `1` (right).
     * @default 0
     */
    pan?: number;
    /**
     * Repeat the voice continuously until stopped or stolen.
     * @default false
     */
    loop?: boolean;
}"###;

        /// Handle to a single playing voice started by `Sound.play`.
        type SoundVoice = r###"{
    /** Stop this voice immediately; idempotent. */
    stop(): void;
    /** Resolves when the voice finishes naturally, is stopped, or its sound is disposed. Never rejects. */
    readonly ended: Promise<void>;
}"###;

        /// Preloaded low-latency sound effect capable of polyphonic playback.
        type Sound = r###"{
    /** Decoded clip duration in milliseconds. */
    readonly durationMs: number;
    /**
     * Start a new independent voice with optional gain, rate, pan, and loop settings.
     * @throws {E_INVALID_ARG} Out-of-range `volume`, `playbackRate`, or `pan`.
     * @throws {E_INVALID_STATE} Sound is disposed (`reason: 'audioDisposed'`).
     */
    play(options?: SoundPlayOptions): SoundVoice;
    /** Stop every currently playing voice of this sound. */
    stopAll(): void;
    /** Stop all voices and release the decoded buffer; idempotent. */
    dispose(): void;
}"###;

    }
}
