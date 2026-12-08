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

        /// What `defineApp({...})` takes: the lxapp's lifecycle hooks.
        type AppConfig = r###"{
    /**
     * Runs once when the lxapp starts, before its first page. A returned page or tab is the
     * first page (signed out → onboarding), and the cold `link` then skips `onOpen`. Decide
     * locally: with a cold link's `onOpen` it holds the launch screen at most 1.5 s, after which
     * the start page opens and a late target is navigated to.
     */
    onLaunch?: (launch: LaunchInfo) => NavTarget | void | Promise<NavTarget | void>;
    /**
     * An App Link from outside: cold, when `onLaunch` returned nothing, before the first page
     * (its target is the first page); warm, before `onShow`. Turn its untrusted strings into a
     * target here; returning nothing opens the start page cold and stays where the app is warm.
     */
    onOpen?: (link: OpenLink) => NavTarget | void | Promise<NavTarget | void>;
    /** Runs each time the lxapp comes to the front. */
    onShow?: (args?: AppLifecycleEventArgs) => unknown;
    /** Runs each time the lxapp leaves the front. */
    onHide?: (args?: AppLifecycleEventArgs) => unknown;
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
    kind: 'view_handler';
    /** The handler's prop, such as `onPress`. */
    prop: string;
    /** The element's test id, if it has one. */
    testId: string | null;
    /** The action the handler called that failed, if that is where it came from. */
    action: string | null;
} | {
    /** A page hook or page timer threw or rejected. */
    kind: 'hook';
    /** `onLoad`, `onShow`, `onReady`, `onHide`, `onUnload`, `onRefresh`, `every` or `after`. */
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
     * (`lx.nav.open({ page }).onClose`, `page.opener.onMessage`), or an options
     * type's field (`ShellSidebarAction.onSelect`).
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
        /// and `lx.device.info.osName`. `"unknown"` is a non-product build.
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

        /// What `App` `onLaunch` receives.
        type LaunchInfo = r###"{
    /** The App Link the lxapp was started from, or `null`. */
    link: OpenLink | null;
}"###;

        /// An inbound App Link, as `App.onOpen` receives it.
        type OpenLink = r###"{
    /** The link exactly as the OS delivered it. Untrusted. */
    url: string;
    /** The lxapp page path the link resolved to, if any. */
    path: string;
    /** The link's query parameters. Untrusted. */
    query: Record<string, string>;
}"###;

        /// What `App` `onShow` and `onHide` receive: who moved and why.
        type AppLifecycleEventArgs = r###"{
    /** `host` when the whole app moved; `lxapp` when only this lxapp did. */
    source: 'host' | 'lxapp';
    /** What moved it: the app going to the foreground or background, a screenshot, this lxapp opening or closing, or another lxapp taking or giving back the front. */
    reason: 'foreground' | 'background' | 'screenshot' | 'open' | 'close' | 'switch_back' | 'switch_away';
    /** The page a link or switch-back lands on. */
    path?: string;
    /** That page's query. */
    query?: Record<string, string>;
}"###;

        /// Options for `lx.control.screenshot`.
        type ScreenshotOptions = r###"{
    /**
     * Platform-specific window id to capture (desktop only). Omit to let the
     * platform pick: the key/main window on desktop, the sole window on mobile.
     */
    windowId?: string;
}"###;

        /// The PNG `lx.control.screenshot` wrote.
        type ScreenshotResult = r###"{
    /** `lx://` path of the captured PNG in the lxapp temp directory. */
    path: string;
    /** Image width in pixels, when the runtime could read it from the PNG. */
    width?: number;
    /** Image height in pixels, when the runtime could read it from the PNG. */
    height?: number;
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
        /// is, and `page` and `params` reach its App `onShow` (`reason: 'switch_back'`).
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
     * @platform Android: may fire late, and a reboot drops it.
     * @platform HarmonyOS: needs the agent-reminder privilege.
     */
    schedule?: NotificationSchedule;
    /**
     * No sound. The banner still appears.
     * @platform HarmonyOS: no effect.
     */
    silent?: boolean;
    /**
     * An immediate post while the product is frontmost: `banner` shows it as
     * `lx.host.banner` would, with an Open button that follows `target`;
     * `system` posts it anyway; `suppress` shows nothing. Where there is no
     * banner (phones), `banner` posts it as `system` does.
     * @platform macOS, iOS, HarmonyOS: `banner` and `system` still suppress when no banner is shown.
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
     * @throws {E_PERMISSION_DENIED} A guest lxapp's `target` names anything but itself.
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
    /** Closed by the person, by `durationMs`, or by a banner with the same `id`. */
    reason: 'dismissed' | 'timeout' | 'replaced';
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
     * Close the banner under `id`; it resolves `dismissed`. Unknown ids are fine.
     * @throws {E_INVALID_ARG} An empty `id`.
     * @supports host.banner
     * @throws {E_NOT_SUPPORTED} Off the desktop.
     */
    dismiss(id: string): Promise<void>;
}"###;

        /// Launch-at-startup control for the host app.
        ///
        /// Wherever the host cannot register a startup item every call fails
        /// `E_NOT_SUPPORTED`; ask first:
        ///
        /// ```ts
        /// if (lx.supports('host.autostart')) {
        ///   // render the "Launch at startup" toggle
        /// }
        /// ```
        ///
        /// Requires `capabilities.autostart: true` in `lingxia.yaml`; without it
        /// `lx.supports` says no on all platforms. Declaring the capability never enables
        /// autostart by itself — the SDK registers the app only when `enable()`
        /// is called, so the decision stays with the user (typically a settings-page
        /// toggle, default off).
        ///
        /// Host-app-level capability: like `update.check` and `screenshot`, the methods
        /// are available only to the native-assigned Control app; other lxapps receive
        /// a permission error.
        type AutostartApi = r###"{
    /**
     * Whether the app is registered to launch at startup, read from the OS
     * each time; the user can change it outside the app, so re-read it when
     * the settings screen shows.
     * @platform macOS: login items.
     * @platform Windows: the `Run` registry key.
     * @throws {E_PERMISSION_DENIED} From an lxapp other than the Control app.
     * @supports host.autostart
     * @throws {E_NOT_SUPPORTED} The host cannot register a startup item.
     */
    isEnabled(): Promise<boolean>;
    /**
     * Register the app as a startup item for the current user.
     * Idempotent. Call it only from the person's own action.
     * @platform macOS: the system may tell the user a login item was added.
     * @throws {E_PERMISSION_DENIED} From an lxapp other than the Control app.
     * @supports host.autostart
     * @throws {E_NOT_SUPPORTED} The host cannot register a startup item.
     */
    enable(): Promise<void>;
    /**
     * Unregister the app as a startup item for the current user. Idempotent.
     * @throws {E_PERMISSION_DENIED} From an lxapp other than the Control app.
     * @supports host.autostart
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
        /// has run. Control app only; a guest's call fails `E_PERMISSION_DENIED`.
        type CacheApi = r###"{
    /**
     * Bytes `clear()` would free, estimated; open lxapps' caches and the WebView cache are not counted.
     * @throws {E_PERMISSION_DENIED} From an lxapp other than the Control app.
     */
    size(): Promise<number>;
    /**
     * Clear reclaimable host caches. Control app only. Live session usercache and
     * temp are preserved, including the caller's. Does not restart any lxapp.
     * Userdata, KV, Downloads, cookies, valid installs and host components survive.
     * Per-category failures are reported in `failures`.
     * @throws {E_PERMISSION_DENIED} From an lxapp other than the Control app.
     * @throws {E_IO} The clear could not start.
     */
    clear(): Promise<CacheClearResult>;
}"###;
        /// The terminal's font: family candidates, size, line height and ligatures.
        type TerminalFontSettings = r###"{
    /** Ordered candidates; the first installed monospaced family wins. */
    family: readonly string[];
    /**
     * Font size in points.
     * @default 13
     */
    size: number;
    /**
     * Line height as a multiple of the font size.
     * @default 1
     */
    lineHeight: number;
    /** Draw the font's ligatures. */
    ligatures: boolean;
}"###;

        /// A light scheme and a dark one. Which is in use follows the
        /// product's light/dark setting; the terminal has no switch of its own.
        type TerminalThemeSettings = r###"{
    /** Color scheme name used in light appearance. */
    light: string;
    /** Color scheme name used in dark appearance. */
    dark: string;
}"###;

        /// A complete set of terminal settings: font and theme.
        type TerminalSettingsValue = r###"{
    /** Font settings. */
    font: TerminalFontSettings;
    /** Color scheme per appearance. */
    theme: TerminalThemeSettings;
}"###;

        /// The terminal settings to change; fields left out keep their value.
        type TerminalSettingsPatch = r###"{
    /** Font fields to change; others keep their value. */
    font?: Partial<TerminalFontSettings>;
    /** Scheme names to change; others keep their value. */
    theme?: Partial<TerminalThemeSettings>;
}"###;

        /// A problem with the user's saved terminal settings, reported instead of thrown.
        type TerminalSettingsWarning = r###"{
    /** What is wrong: the user's settings file does not parse, or names a scheme that does not exist. */
    code: 'invalid_user_file' | 'missing_color_scheme';
    /** A sentence for a person. */
    message: string;
}"###;

        /// The terminal settings at one revision: defaults, the user's overrides and what is in effect.
        type TerminalSettingsSnapshot = r###"{
    /** Monotonic process revision used by update/reset compare-and-swap. */
    revision: number;
    /** Framework defaults. */
    defaults: TerminalSettingsValue;
    /** User-authored fields only. */
    overrides: TerminalSettingsPatch;
    /** Resolved configuration after all valid layers. */
    value: TerminalSettingsValue;
    /** What the terminal draws with now. */
    effective: {
        /** The scheme the product is in, and therefore the terminal too. */
        appearance: 'light' | 'dark';
        /** The scheme in use, or `null` when its name resolves to none. */
        colorScheme: string | null;
        /** The font in use. */
        font: {
            /** The family drawn. */
            family: string;
            /** Requested families that are not installed. */
            missing: readonly string[];
            /** None of the requested families is installed, so a system monospace font is drawn. */
            fellBack: boolean;
        };
    };
    /** Problems found while reading the settings; they never block it. */
    warnings: readonly TerminalSettingsWarning[];
}"###;

        /// A terminal color scheme: background, foreground, cursor, selection and the 16 ANSI colors.
        type TerminalColorScheme = r###"{
    /** Display name. */
    name?: string;
    /** Background color, `#rrggbb`. */
    background: string;
    /** Text color when no other is set. */
    foreground: string;
    /** Cursor color; the foreground when absent. */
    cursorColor?: string;
    /** Selection fill. */
    selectionBackground?: string;
    /** Text color inside a selection. */
    selectionForeground?: string;
    /** ANSI color 0. */
    black: string;
    /** ANSI color 1. */
    red: string;
    /** ANSI color 2. */
    green: string;
    /** ANSI color 3. */
    yellow: string;
    /** ANSI color 4. */
    blue: string;
    /** ANSI color 5. */
    purple: string;
    /** ANSI color 6. */
    cyan: string;
    /** ANSI color 7. */
    white: string;
    /** ANSI color 8. */
    brightBlack: string;
    /** ANSI color 9. */
    brightRed: string;
    /** ANSI color 10. */
    brightGreen: string;
    /** ANSI color 11. */
    brightYellow: string;
    /** ANSI color 12. */
    brightBlue: string;
    /** ANSI color 13. */
    brightPurple: string;
    /** ANSI color 14. */
    brightCyan: string;
    /** ANSI color 15. */
    brightWhite: string;
}"###;

        /// A stored terminal color scheme with its name and where it came from.
        type TerminalColorSchemeDetails = r###"{
    /** The name settings refer to it by. */
    name: string;
    /** Shipped with the product, or imported by the user. */
    source: 'built_in' | 'imported';
    /** Its colors. */
    scheme: TerminalColorScheme;
}"###;

        /// A font family installed on this machine.
        type InstalledTerminalFont = r###"{
    /** Family name, as `TerminalFontSettings.family` takes it. */
    family: string;
    /** Every glyph has the same width. */
    monospace: boolean;
    /** The font has programming ligatures. */
    ligatures: boolean;
    /** The font carries Nerd Font icons. */
    nerdIcons: boolean;
}"###;

        /// Shows a color scheme live in open terminals without saving it.
        type TerminalPreviewController = r###"{
    /** Preview a stored name or an unpersisted scheme. Last request wins. */
    show(scheme: string | TerminalColorScheme): Promise<void>;
    /** Restore saved settings only when this controller owns the preview. */
    clear(): Promise<void>;
    /** Idempotently clear and retire this controller. */
    close(): Promise<void>;
}"###;

        /// Read and change the saved terminal settings, checked against a revision.
        type TerminalSettingsApi = r###"{
    /**
     * The settings now: defaults, the user's overrides, and what is in effect.
     * @throws {E_PERMISSION_DENIED} Outside the host's own control surface.
     * @throws {E_IO} The saved settings could not be read.
     */
    get(): Promise<TerminalSettingsSnapshot>;
    /**
     * Save the patched fields.
     * @throws {E_INVALID_STATE} The saved settings moved past `ifRevision`; `reason` is `'revisionOutdated'`.
     */
    update(patch: TerminalSettingsPatch & {
        /** The `revision` the patch was made against. */
        ifRevision: number;
    }): Promise<TerminalSettingsSnapshot>;
    /**
     * Drop the user's overrides.
     * @throws {E_INVALID_STATE} The saved settings moved past `ifRevision`; `reason` is `'revisionOutdated'`.
     */
    reset(options: {
        /** The `revision` the reset was decided against. */
        ifRevision: number;
        /** Reset only the font or only the theme; both when absent. */
        scope?: 'font' | 'theme';
    }): Promise<TerminalSettingsSnapshot>;
    /** Fires after saved settings, effective appearance, or fonts change. */
    onChange(listener: (snapshot: TerminalSettingsSnapshot) => unknown, options?: SignalOptions): () => void;
}"###;

        /// The terminal color schemes: list, import and preview.
        type TerminalColorSchemesApi = r###"{
    /**
     * Every scheme, shipped and imported.
     * @throws {E_PERMISSION_DENIED} Outside the host's own control surface.
     */
    list(): Promise<TerminalColorSchemeDetails[]>;
    /**
     * Add a scheme from its text.
     * @throws {E_INVALID_DATA} The text is not a scheme in any of the three formats.
     * @throws {E_ALREADY_EXISTS} A scheme has that name and `overwrite` is not set.
     * @throws {E_IO} It could not be saved.
     * @throws {E_PERMISSION_DENIED} Outside the host's own control surface.
     */
    import(options: {
        /** A Windows Terminal JSON scheme, or Xresources or kitty `name: value` lines. */
        text: string;
        /** Name to save it under; the scheme's own name, else `imported`, when absent. */
        name?: string;
        /** Existing names are rejected unless overwrite is explicit. */
        overwrite?: boolean;
    }): Promise<TerminalColorSchemeDetails>;
    /**
     * Ask the person for a scheme file and add it, named after the file.
     * Resolves `{ status: 'canceled' }` only when they dismiss the picker.
     * @throws {E_INVALID_DATA} The file is not a scheme in any of the three formats, or not text.
     * @throws {E_ALREADY_EXISTS} A scheme has that name and `overwrite` is not set.
     * @throws {E_IO} The file could not be read, or the scheme saved.
     * @throws {E_PERMISSION_DENIED} Outside the host's own control surface.
     */
    importFile(options?: {
        /** Existing names are rejected unless overwrite is explicit. */
        overwrite?: boolean;
    }): Promise<{
        /** A file was picked and its scheme saved. */
        status: 'ok';
        /** The saved scheme, under the file's name. */
        scheme: TerminalColorSchemeDetails;
    } | CanceledResult>;
    /** A controller that shows a scheme live without saving it. */
    createPreview(): TerminalPreviewController;
}"###;

        /// The font families a terminal can use.
        type TerminalFontsApi = r###"{
    /**
     * The font families installed on this machine.
     * @throws {E_PERMISSION_DENIED} Outside the host's own control surface.
     */
    list(): Promise<InstalledTerminalFont[]>;
}"###;

        /// Whether the Microsoft ConPTY runtime that passes inline images through is installed and selected.
        type ConptyStatus = r###"{
    /** New terminal sessions use the installed runtime. */
    enabled: boolean;
    /** The runtime is installed. */
    installed: boolean;
    /** The one package version this host installs. */
    package: {
        /** Its version. */
        version: string;
        /** Where to download it. */
        url: string | URL;
        /** The SHA-256 digest `install` checks. */
        sha256: string;
        /** Its size in bytes. */
        bytes: number;
    };
}"###;

        /// Install and select the Windows console runtime (ConPTY) a terminal needs for inline images.
        type ConptyApi = r###"{
    /**
     * Whether the runtime is installed and selected.
     * @supports host.terminal.conpty
     * @platform Windows: the only platform that has it.
     * @throws {E_NOT_SUPPORTED} Off Windows.
     * @throws {E_PERMISSION_DENIED} Outside the host's own control surface.
     */
    status(): Promise<ConptyStatus>;
    /**
     * Verify and install the fixed Microsoft ConPTY package from lxapp temp storage.
     * @supports host.terminal.conpty
     * @platform Windows: the only platform that has it.
     * @throws {E_NOT_SUPPORTED} Off Windows.
     * @throws {E_PERMISSION_DENIED} Outside the host's own control surface, or `path` is not this lxapp's temp file.
     * @throws {E_INVALID_DATA} The package fails verification.
     */
    install(options: {
        /** The downloaded package, an `lx://temp/` path. */
        path: ManagedPath;
    }): Promise<ConptyStatus>;
    /**
     * Select the installed runtime for new terminal sessions.
     * @supports host.terminal.conpty
     * @platform Windows: the only platform that has it.
     * @throws {E_NOT_SUPPORTED} Off Windows.
     * @throws {E_PERMISSION_DENIED} Outside the host's own control surface.
     * @throws {E_INVALID_STATE} Enabling before the runtime is installed.
     */
    setEnabled(options: {
        /** Use the runtime for new sessions. */
        enabled: boolean;
    }): Promise<ConptyStatus>;
}"###;

        /// The host terminal's settings, color schemes, fonts and Windows console runtime.
        type TerminalApi = r###"{
    /** Saved terminal settings, revision-checked on write. */
    readonly settings: TerminalSettingsApi;
    /** Installed color schemes, plus import and live preview. */
    readonly colorSchemes: TerminalColorSchemesApi;
    /** Terminal fonts installed on this machine. */
    readonly fonts: TerminalFontsApi;
    /** The Windows console runtime a terminal needs for inline images. */
    readonly conpty: ConptyApi;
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
        type HostAppearancePreferenceApi = r###"Live<AppearancePreference> & {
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
        type HostContrastPreferenceApi = r###"Live<ContrastPreference> & {
    /**
     * Raise every View page to high contrast with `'more'`, or follow the system with
     * `'auto'`. Web pages keep following the system.
     * @throws {E_INVALID_ARG} Any other value.
     * @throws {E_PERMISSION_DENIED} From an lxapp other than the Control app or a control surface.
     */
    set(preference: ContrastPreference): Promise<void>;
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
        /// or a canonical BCP-47 tag; only the Control app and control surfaces get
        /// past it. A system locale change under `'auto'` moves `lx.app.language` and
        /// leaves this quiet.
        type HostLanguagePreferenceApi = r###"Live<LanguagePreference> & {
    /**
     * Persist the product's language.
     * @throws {E_INVALID_ARG} A tag that is not valid BCP-47.
     * @throws {E_PERMISSION_DENIED} From an lxapp other than the Control app or a control surface.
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
     * and `accent`. Raster files (PNG/JPEG/WebP) keep their own colour so a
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
     * The directory the dialog opens in; the platform's choice when absent.
     * @platform Android, HarmonyOS phones and tablets: only a directory in lxapp storage, which opens the in-app chooser.
     */
    defaultPath?: string;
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
    /** Opaque read-only root; pass it to `lx.fs`. */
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

        /// Options for `lx.pick.file` and `lx.pick.files`.
        type PickFileOptions = r###"{
    /** Optional file filters. Empty or omitted means all file types. */
    filters?: readonly FileDialogFilter[];
    /**
     * Initial directory the dialog opens in.
     *
     * When this resolves to an app-local directory, LingXia may use its internal
     * file picker. When omitted, the platform system file picker is used.
     */
    defaultPath?: string;
    /** Aborting it rejects the call at once; a system picker stays until the person closes it, and what it returns is dropped. When its page unloads, it closes as if the person dismissed it. */
    signal?: AbortSignal;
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
    types?: readonly ('image' | 'video')[];
    /** How the camera records when the person takes the camera route; unused for the library. */
    camera?: CameraOptions;
    /** Aborting it takes the source sheet down and rejects the call; a system picker stays until the person closes it, and what it returns is dropped. When its page unloads, it closes as if the person dismissed it. */
    signal?: AbortSignal;
}"###;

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
    type: 'image' | 'video';
    /** Aborting it rejects the call at once; a system picker stays until the person closes it, and what it returns is dropped. When its page unloads, it closes as if the person dismissed it. */
    signal?: AbortSignal;
}"###;

        /// Representations the runtime can round-trip. Closed union.
        type ClipboardType = r###"'text' | 'image'"###;

        /// Options for `lx.clipboard.read`.
        type ClipboardReadOptions = r###"{
    /** Omit to receive every representation the host can surface. */
    type?: ClipboardType;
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

        /// Result of `lx.clipboard.read`. Omit `type` to receive every
        /// representation this host can surface. A requested type that is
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
    type: 'text';
    /** The text. */
    text: string;
} | {
    /** An image. */
    type: 'image';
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
        type CompressVideoTask = r###"CancelableTask<CompressVideoResult>"###;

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
    /** The system took the request; `onConnected` reports the join. */
    status: 'ok';
} | CanceledResult"###;

        /// What a managed path is: a regular file, a directory or a symbolic link.
        type FsEntryKind = r###"'file' | 'directory' | 'symlink'"###;

        /// Why an `lx` call failed, where `code` alone does not say: `e.reason === 'wifiPasswordWrong'`.
        ///
        /// - `noAppForUrl` with `E_NOT_FOUND`
        /// - `userCanceled` with `E_ABORT`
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
        /// - `revisionOutdated` with `E_INVALID_STATE`
        /// - `appClosed` with `E_INVALID_STATE`
        /// - `pageUnloaded` with `E_INVALID_STATE`
        /// - `tabBarNotDeclared` with `E_INVALID_STATE`
        /// - `directoryNotEmpty` with `E_INVALID_STATE`
        /// - `appIncompatible` with `E_NOT_SUPPORTED`
        /// - `audioFormatUnsupported` with `E_NOT_SUPPORTED`
        /// - `audioOutputUnsupported` with `E_NOT_SUPPORTED`
        /// - `audioDisposed` with `E_INVALID_STATE`
        /// - `audioInterrupted` with `E_INVALID_STATE`
        /// - `audioNotLoaded` with `E_INVALID_STATE`
        /// - `sourceInvalid` with `E_INVALID_ARG`
        /// - `sourceNotGranted` with `E_PERMISSION_DENIED`
        /// - `videoFormatUnsupported` with `E_NOT_SUPPORTED`
        /// - `videoDecodeFailed` with `E_INVALID_DATA`
        /// - `videoDecoderMissing` with `E_NOT_SUPPORTED`
        /// - `videoPlayerMissing` with `E_NOT_SUPPORTED`
        /// - `videoSessionLimit` with `E_QUOTA`
        /// - `messageBacklogFull` with `E_QUOTA`
        /// - `storageQuotaExceeded` with `E_QUOTA`
        /// - `storageFull` with `E_IO`
        type LxErrorReason = r###"'noAppForUrl' | 'userCanceled' | 'cameraPermissionDenied' | 'locationPermissionDenied' | 'microphonePermissionDenied' | 'photosPermissionDenied' | 'storagePermissionDenied' | 'clipboardPermissionDenied' | 'locationServicesDisabled' | 'networkUnavailable' | 'serverErrorStatus' | 'connectionFailed' | 'deviceUnsupported' | 'hostUpgradeRequired' | 'wifiSystemError' | 'wifiPasswordWrong' | 'wifiTimedOut' | 'wifiUnsupported' | 'wifiPermissionDenied' | 'wifiDisabled' | 'wifiNetworkNotFound' | 'placementUnsupported' | 'appOpenInOtherRole' | 'rootSurfaceLocked' | 'surfaceClosed' | 'appUnderMaintenance' | 'appSuspended' | 'notControlApp' | 'tabAlreadyOpen' | 'stackFull' | 'revisionOutdated' | 'appClosed' | 'pageUnloaded' | 'tabBarNotDeclared' | 'directoryNotEmpty' | 'appIncompatible' | 'audioFormatUnsupported' | 'audioOutputUnsupported' | 'audioDisposed' | 'audioInterrupted' | 'audioNotLoaded' | 'sourceInvalid' | 'sourceNotGranted' | 'videoFormatUnsupported' | 'videoDecodeFailed' | 'videoDecoderMissing' | 'videoPlayerMissing' | 'videoSessionLimit' | 'messageBacklogFull' | 'storageQuotaExceeded' | 'storageFull'"###;

        /// The reasons each code may carry, for `LxReasonOf<C>`.
        type LxReasonByCode = r###"{
    /** The reasons an error with this code may carry. */
    E_ABORT: 'userCanceled';
    /** The reasons an error with this code may carry. */
    E_ALREADY_EXISTS: never;
    /** The reasons an error with this code may carry. */
    E_INTERNAL: never;
    /** The reasons an error with this code may carry. */
    E_INVALID_ARG: 'sourceInvalid';
    /** The reasons an error with this code may carry. */
    E_INVALID_DATA: 'videoDecodeFailed';
    /** The reasons an error with this code may carry. */
    E_INVALID_STATE: 'locationServicesDisabled' | 'wifiDisabled' | 'appOpenInOtherRole' | 'rootSurfaceLocked' | 'surfaceClosed' | 'tabAlreadyOpen' | 'stackFull' | 'revisionOutdated' | 'appClosed' | 'pageUnloaded' | 'tabBarNotDeclared' | 'directoryNotEmpty' | 'audioDisposed' | 'audioInterrupted' | 'audioNotLoaded';
    /** The reasons an error with this code may carry. */
    E_IO: 'storageFull';
    /** The reasons an error with this code may carry. */
    E_NETWORK: 'networkUnavailable' | 'serverErrorStatus' | 'connectionFailed' | 'wifiSystemError' | 'wifiPasswordWrong';
    /** The reasons an error with this code may carry. */
    E_NOT_FOUND: 'noAppForUrl' | 'wifiNetworkNotFound';
    /** The reasons an error with this code may carry. */
    E_NOT_SUPPORTED: 'deviceUnsupported' | 'hostUpgradeRequired' | 'wifiUnsupported' | 'placementUnsupported' | 'appIncompatible' | 'audioFormatUnsupported' | 'audioOutputUnsupported' | 'videoFormatUnsupported' | 'videoDecoderMissing' | 'videoPlayerMissing';
    /** The reasons an error with this code may carry. */
    E_PERMISSION_DENIED: 'cameraPermissionDenied' | 'locationPermissionDenied' | 'microphonePermissionDenied' | 'photosPermissionDenied' | 'storagePermissionDenied' | 'clipboardPermissionDenied' | 'wifiPermissionDenied' | 'appUnderMaintenance' | 'appSuspended' | 'notControlApp' | 'sourceNotGranted';
    /** The reasons an error with this code may carry. */
    E_QUOTA: 'videoSessionLimit' | 'messageBacklogFull' | 'storageQuotaExceeded';
    /** The reasons an error with this code may carry. */
    E_TIMEOUT: 'wifiTimedOut';
}"###;

        /// `data` of an `E_QUOTA` `storageQuotaExceeded` error: the limit a write would pass.
        type StorageQuotaErrorData = r###"{
    /** Which limit: one session's temp files, this lxapp's usercache or userdata, or every lxapp in the host together. */
    quota: 'temp' | 'usercache' | 'userdata' | 'host';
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
        type PermissionName = r###"'location' | 'camera' | 'photos' | 'notifications'"###;

        /// A permission's state: `prompt` means the person has not been asked yet.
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

        /// The screen's orientation.
        type DeviceOrientation = r###""portrait" | "landscape""###;

        /// Options every download takes: headers and an abort signal.
        type DownloadOptionsBase = r###"{
    /**
     * Optional request headers.
     * Restricted headers such as `Referer` are ignored by the runtime.
     */
    headers?: Record<string, string>;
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
        type GetLocationOptions = r###"{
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

        /// Build-time deployment environment of the host app (`dev` | `prod`).
        ///
        /// Surfaced as {@link HostInfo.buildEnv}. Taken from the `env` field in
        /// the generated `app.json`. Missing `env` is treated as `'prod'`.
        ///
        /// This is the immutable host build axis: package-id suffix, publish
        /// token, signed App Link entitlements, and self-update channel.
        /// In-app App Link hosts follow `lx.control.serviceEnv` on the next
        /// launch; `lx.control.serviceEnv.set` changes it. It is **not** the
        /// lxapp publish channel (`LxAppReleaseType`:
        /// `'release' | 'draft'`). Default channel is `release` and can be
        /// overridden when opening an lxapp.
        ///
        type HostAppEnv = r###"'dev' | 'prod'"###;

        /// A step of applying a host app update: downloading or installing.
        type HostAppUpdateApplyStage = r###"'download' | 'install'"###;

        /// A newer published host app version.
        type HostAppUpdateInfo = r###"{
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
     * @supports host.selfUpdate
     */
    via: 'direct' | 'store';
    /**
     * Apply this checked update.
     *
     * `apply()` is single-use for this update object. It also claims custom
     * host updates for the rest of this process, same as
     * {@link HostUpdateApi.claim}.
     *
     * Await `task.result` when progress is not needed, or iterate the task
     * to render it.
     *
     * On `direct`, downloads and hands off install. On `store`, opens the
     * platform store listing (no package is downloaded) and resolves
     * `store_opened`; whether the user then updates is not reported.
     */
    apply(): HostAppUpdateTask;
}"###;

        /// What applying a host app update did.
        type HostAppUpdateResult = r###"{
    /** `store_opened` via `store`: the listing opened, nothing was installed. */
    state: 'install_requested' | 'store_opened';
}"###;

        /// Handle returned by `apply()`. Its progress is the package download;
        /// `total` is present when the update named its size.
        type HostAppUpdateTask = r###"Task<HostAppUpdateResult>"###;

        /// A hardware key press or release.
        type KeyEvent = r###"{
    /** Key value following W3C naming (e.g. "Enter", "ArrowLeft", "a") */
    key: string;
    /** Physical key code (e.g. "ENTER", "DPAD_LEFT") */
    code: string;
    /** Alt (Option) is held. */
    altKey?: boolean;
    /** Control is held. */
    ctrlKey?: boolean;
    /** Shift is held. */
    shiftKey?: boolean;
    /** Command (macOS) or the Windows key is held. */
    metaKey?: boolean;
    /** The key is held down and this event is a repeat. */
    repeat?: boolean;
}"###;

        /// Receives each hardware key event.
        type KeyEventCallback = r###"(event: KeyEvent) => unknown"###;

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
    params?: PageQuery;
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

        /// Anywhere `lx.nav.go` can go: a page, a tab, another lxapp, or a URL.
        type NavTarget = r###"PageTarget | TabTarget | AppTarget | UrlTarget"###;



        /// Connectivity right now: whether it is up, its type and addresses.
        type NetworkInfo = r###"{
    /** Any network is usable. */
    isConnected: boolean;
    /**
     * `'none'` when offline. `'unknown'` with `isConnected: false` means the
     * platform has not reported yet.
     */
    networkType: NetworkType;
    /** The primary IPv4 address, at most one; empty when not connected. */
    ipv4: readonly string[];
    /** The primary IPv6 address, at most one; empty when not connected. */
    ipv6: readonly string[];
    /** Joined Wi-Fi network's own IPv4 address (independent of any VPN default route), or `null` when not on Wi-Fi. */
    wifi: { readonly ipv4: string | null } | null;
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
    /** The file's type, when its extension does not say. */
    mimeType?: string;
}"###;

        /// Native interaction supplied by the host around page content.
        type SurfaceInteraction = r###"{
    /**
     * Show the standard circular close button.
     * @default false
     */
    closeButton?: boolean;
    /**
     * Whether a tap outside closes it.
     * @default 'tapOutside' for floats, 'manual' for windows
     */
    dismiss?: 'tapOutside' | 'manual';
    /**
     * Block interaction with content below.
     * @default false
     */
    modal?: boolean;
}"###;

        /// A float's size hint.
        type OverlaySurfaceSize = r###"{
    /** Width hint. */
    width?: OverlaySurfaceSizeValue;
    /** Height hint. */
    height?: OverlaySurfaceSizeValue;
}"###;

        /// Size hint for an overlay surface (aside / float).
        ///
        /// - number: absolute px, must be > 0
        /// - `${number}%`: percentage of the container, 0 < N ≤ 100
        ///
        type OverlaySurfaceSizeValue = r###"number | `${number}%`"###;

        /// What `onLoad` receives: each param with the type it was passed with.
        /// Validate a query from outside (an app link, a URL): it is usually
        /// strings.
        type PageLoadOptions = r###"{
    [key: string]: JsonValue | undefined;
}"###;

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
        /// result: `user` (Back, a dismiss, a close), `opener` (the opener went
        /// away, or a newer result promise replaced this one), `reclaimed` (a
        /// hidden surface page unloaded under memory pressure), `app_closed`.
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
        /** Who ended it: the person, the opener, memory pressure, or the app closing. */
        reason: 'user' | 'opener' | 'reclaimed' | 'app_closed';
    }"###;

        /// A page's params, keyed by name.
        type PageQuery = r###"Record<string, PageQueryValue>"###;

        /// A page param: any JSON value. `null` and `undefined` mean absent. The
        /// whole set of non-string params is limited to 8 KB as JSON.
        type PageQueryValue = r###"JsonValue | undefined"###;

        /// What a preview does when an item ends: wait, go to the next, or loop.
        type PreviewMediaAdvance = r###"'manual' | 'next' | 'loop'"###;

        /// One change-stream event / the `current` snapshot.
        type PreviewMediaChange = r###"{
    /** Position of the shown item. */
    index: number;
    /** The shown item. */
    source: PreviewMediaShownSource;
}"###;

        /// Why a media preview closed.
        type PreviewMediaCloseReason = r###"'manual' | 'completed' | 'interrupted' | 'error'"###;

        /// A media session. `presented` tells a rendered first frame from a
        /// session that ended before one. `completed` reports closure;
        /// native playback errors may report reason `error`, while request failures reject.
        type PreviewMediaHandle = r###"{
    /** `true` once the first item is on screen; `false` when the session ended first. */
    readonly presented: Promise<boolean>;
    /** The item on screen now. */
    readonly current: PreviewMediaChange;
    /** Fires when the shown item changes; `current` holds the latest. Returns a function that removes the listener. */
    onChange(listener: (change: PreviewMediaChange) => unknown, options?: SignalOptions): () => void;
    /** Settles when the preview closes. */
    readonly completed: Promise<PreviewMediaResult>;
}"###;

        /// What `lx.media.preview` shows: one path, one source, or a list.
        type PreviewMediaOptions = r###"string | PreviewMediaSingleOptions | PreviewMediaSequenceOptions"###;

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

        /// A media preview of several items, starting at one of them.
        type PreviewMediaSequenceOptions = r###"{
    /**
     * Preview list. Supports images, videos, or a mixed queue.
     */
    sources: readonly PreviewMediaSource[];
    /**
     * Initial item index in `sources`.
     * Must be an integer.
     * Out-of-range values are clamped by runtime.
     * @default 0
     */
    startIndex?: number;
    /**
     * Auto behavior for the preview session.
     *
     * - `manual`: never auto-advance
     * - `next`: advance to the next item; if already on the last item, close the session
     * - `loop`: advance to the next item; if already on the last item, wrap to the first item
     *
     * Default: `manual`
     */
    advance?: PreviewMediaAdvance;
    /**
     * Optional cancellation signal for the preview request.
     *
     * Aborting rejects the returned promise with a cancellation error and requests the active
     * native preview session to close immediately.
     */
    signal?: AbortSignal;
    /**
     * Show the `current/total` indicator at the top.
     * @default true for more than one item
     */
    showIndexIndicator?: boolean;
}"###;

        /// The item the user is (or was) looking at, handed back as the caller
        /// described it — `path` is returned verbatim, so it can be matched against
        /// the caller's own data without re-indexing an array.
        ///
        type PreviewMediaShownSource = r###"{
    /** The path exactly as passed in the request. */
    path: string;
    /** Resolved media kind (after extension inference when `type` was omitted). */
    type: 'image' | 'video';
}"###;

        /// A media preview of one item.
        type PreviewMediaSingleOptions = r###"PreviewMediaSource & {
    /**
     * Auto behavior for the preview session.
     *
     * - `manual`: never auto-advance
     * - `next`: advance to the next item; if already on the last item, close the session
     * - `loop`: advance to the next item; if already on the last item, wrap to the first item
     *
     * Default: `manual`
     */
    advance?: PreviewMediaAdvance;
    /**
     * Optional cancellation signal for the preview request.
     *
     * Aborting rejects the returned promise with a cancellation error and requests the active
     * native preview session to close immediately.
     */
    signal?: AbortSignal;
    /**
     * Show the `current/total` indicator at the top.
     * @default true for more than one item
     */
    showIndexIndicator?: boolean;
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
    type?: 'image' | 'video';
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
     * Effective when preview `advance` is not `manual`.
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

        /// The current page as a share target, with or without a query.
        type SharePage = r###"/**
 * Share the current page.
 */
true
/**
 * Share the current page with query.
 */
 | {
    /**
     * Query appended to the current page. Query belongs to the page target and is
     * encoded into the AppLink URL.
     */
    query?: ShareQuery;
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

        /// Query values appended to a shared page's link.
        type ShareQuery = r###"Record<string, string | number | boolean>"###;

        /// What the share sheet reported.
        type ShareResult = r###"{
    /**
     * What the share sheet reported. Not part of the `canceled` family: some
     * platforms only observe that the system UI opened and closed, so the
     * unknown case is stated rather than hidden in a missing boolean that
     * every call site would read as "not shared".
     */
    outcome: 'completed' | 'dismissed' | 'unknown';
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
} & ({
    /** The question or statement. */
    title: string;
    /** Only with a failure. */
    error?: undefined;
} | {
    /** A caught failure: the words the View's `errorText` gives its code are the title, and a cancel (`E_ABORT`) shows no dialog. */
    error: unknown;
    /** The title instead of the failure's words. */
    title?: string;
    /** The words when the failure's code has none of its own, such as "Couldn't save the note". */
    fallback?: string;
})"###;
        /// A confirmation dialog always permits declining.
        type ConfirmOptions = r###"{
    /** The question. */
    title: string;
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
    headers?: Record<string, string>;
    /**
     * Request body, sent again on every reconnect. A string goes as is; any
     * other JSON value goes as JSON, with `Content-Type: application/json`
     * unless `headers` sets one.
     */
    body?: string | JsonValue;
    /** Aborting it closes the stream and fails a pending read. */
    signal?: AbortSignal;
    /** Milliseconds to wait for the response to start. @default 60000 */
    timeout?: number;
    /**
     * Milliseconds an open stream may send no bytes (heartbeats count) before
     * it counts as dropped. Unset: no limit.
     */
    idleTimeout?: number;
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
        baseDelay?: number;
        /** The longest delay, in milliseconds. @default 30000 */
        maxDelay?: number;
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

        /// What a surface's `onClosed` receives.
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
        /// to opt in still cannot trap the user.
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
    /** True until `close()` fires; afterwards the surface is torn down. */
    readonly alive: boolean;
    /**
     * Last-known visibility, kept in sync with the native side. Safe to bind
     * into declarative UI; for event-driven updates use `onShow` / `onHide`.
     */
    readonly visible: boolean;
    /**
     * Destroy the surface. The stable root main cannot be closed. Repeated
     * calls after a successful close are idempotent.
     */
    close(): Promise<void>;
    /** Fires once when the surface closes, whoever closed it. Returns a function that removes the handler. */
    onClose(handler: (event: SurfaceClosedEvent) => unknown, options?: SignalOptions): () => void;
}"###;

        /// Surfaces the host can hide, focus and restore without losing page state.
        ///
        type SurfaceShowable = r###"{
    /**
     * Restore a hidden surface. The page instance survived, so scroll
     * position, form input, and JS state come back with it. Idempotent.
     */
    show(): Promise<void>;
    /** Bring this surface to the front and expand it if collapsed. Idempotent. */
    focus(): Promise<void>;
    /**
     * Hide without destroying. Main surfaces cannot be hidden and reject.
     * Idempotent.
     */
    hide(): Promise<void>;
    /** Fires on a real transition to visible, whichever side drove it. */
    onShow(handler: (event: SurfaceVisibilityEvent) => unknown, options?: SignalOptions): () => void;
    /** Fires on a real transition to hidden, whichever side drove it. */
    onHide(handler: (event: SurfaceVisibilityEvent) => unknown, options?: SignalOptions): () => void;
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

        /// Another lxapp composed into a shell slot.
        ///
        type AppSurface = r###"SurfaceBase & SurfaceShowable & {
    /** Another lxapp. */
    readonly kind: 'app';
    /** Where it is shown. */
    readonly placement: 'main' | 'aside';
}"###;

        /// Another lxapp opened as a bottom sheet, or as usual where the host has
        /// none. Close it, or learn when it closes: `user` when the user
        /// dismisses it, `programmatic` after `close()`, `replaced` when another
        /// lxapp takes its place, `owner_closed` when the app under it closes.
        ///
        type SheetSurface = r###"SurfaceBase & {
    /** Another lxapp. */
    readonly kind: 'app';
    /** `main` where the host has no sheets (desktop) and opened it as usual. */
    readonly placement: 'sheet' | 'main';
}"###;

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
}) | (Omit<SurfaceBase, 'close' | 'onClose'> & {
    /** In-app browser tabs. */
    readonly kind: 'tab';
    /** Where the browser is shown. */
    readonly placement: 'main' | 'aside';
    /** The handle is the browser's tab group; the shell owns its lifetime. */
    readonly scope: 'group';
})"###;

        /// Every surface handle, narrowable by `kind`.
        ///
        type AnySurface = r###"PageSurface | DeclaredSurface | AppSurface | SheetSurface | TabSurface"###;

        /// Options every page placement of `lx.nav.go({ page }, options)` takes.
        type OpenPageShared = r###"{
    /**
     * A float accepts a percentage; a window is in logical pixels and ignores
     * one.
     */
    size?: OverlaySurfaceSize;
    /** Whether the content behind a float still takes input. */
    interaction?: SurfaceInteraction;
    /** Caller-owned identity, for `lx.nav.surface(key)` later. */
    key?: string;
}"###;

        /// How `lx.nav.go({ page }, options)` opens a page outside the main stack.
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

        /// Where `lx.nav.go({ url }, options)` opens the browser.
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
    size?: OverlaySurfaceSize;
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

        /// How `lx.nav.go({ app }, options)` opens another lxapp as a bottom sheet over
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
    /** `main` takes the primary content area; `aside` a companion region beside it. */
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
     * Open or move another lxapp into the main area or an aside, and resolve to its handle.
     * @throws {E_PERMISSION_DENIED} From an lxapp other than the Control app, or the app is taken down (`reason` is `'appUnderMaintenance'` or `'appSuspended'`).
     * @throws {E_INVALID_ARG} An empty app id, an unknown option, or an unknown `placement`.
     * @throws {E_NOT_FOUND} An lxapp that cannot be installed.
     * @throws {E_NOT_SUPPORTED} The app's package is built for an older runtime line, or has a manifest this runtime refuses: `reason` `'appIncompatible'`.
     * @throws {E_INVALID_STATE} The root main surface asked to change role (`reason` `'rootSurfaceLocked'`), or the lxapp is already open in the other role (`'appOpenInOtherRole'`).
     */
    open(target: AppTarget, options: OpenAppOptions): Promise<AppSurface>;
    /**
     * Open a surface declared in `lingxia.yaml`. A declaration that shows an lxapp
     * resolves to that app's `AppSurface`; narrow on `kind`.
     * @throws {E_NOT_FOUND} `lingxia.yaml` declares no such surface.
     * @throws {E_PERMISSION_DENIED} Options from an lxapp other than the Control app.
     * @throws {E_INVALID_STATE} The root main surface asked to change role: `reason` `'rootSurfaceLocked'`.
     * @throws {E_INVALID_ARG} A `key` on a declaration whose provider cannot make instances.
     */
    openDeclared(id: string, options?: OpenDeclaredOptions): Promise<DeclaredSurface | AppSurface>;
    /** Look up a live lxapp by `{ app }`, or a declaration by `{ declared, key? }`; `lx.nav.surface(key)` finds a keyed page or URL. */
    get<Q extends SurfaceQuery>(query: Q): SurfaceFound<Q>;
    /** List active surfaces managed by the host shell in the current window. */
    list(): WorkspaceSurfaceInfo[];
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

        /// Why a surface closed.
        type SurfaceCloseReason = r###"'user' | 'programmatic' | 'owner_closed' | 'app_closed' | 'failed'
/** A sheet another lxapp took the place of: a new sheet, or one opened full screen. */
 | 'replaced'
/**
 * The host unloaded a hidden surface's page under memory pressure.
 * Treat as a normal close: the page instance is gone; further send /
 * show / hide calls will fail. The opener may immediately reopen if needed.
 */
 | 'reclaimed' | 'unknown'"###;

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
        /// it. Compact Hosts may reproject the same aside as a full-screen overlay.
        type SurfaceEdge = r###"'left' | 'right' | 'top' | 'bottom'"###;

        /// Where a float popup anchors (default `center`).
        type SurfaceFloatPosition = r###"'center' | 'top' | 'bottom' | 'left' | 'right'"###;

        /// Detail payload for `onShow` / `onHide` events. `source` identifies which
        /// Surface object initiated the visibility change so observers can
        /// distinguish self-driven transitions from peer-driven ones (e.g. an opener
        /// UI that wants to update its own button state only when the page side
        /// toggled visibility). `shell` identifies a host-driven main switch.
        ///
        type SurfaceVisibilityEvent = r###"{
    /** Who changed it: the opener's handle, the page itself, or the shell. */
    source: 'opener' | 'page' | 'shell';
}"###;


        /// Native system Downloads path. Do not pass this to `lx.fs`.
        type SystemDownloadsPath = r###"string & {
    readonly [systemDownloadsPathBrand]: 'system-downloads-path';
}"###;

        /// Where `lx.control.badge.set` and `clear` paint.
        type BadgeOptions = r###"{
    /**
     * Where to paint: `auto` is every product-owned surface; `app_icon` or `tray` names one.
     * @default 'auto'
     */
    surface?: 'auto' | 'app_icon' | 'tray';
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
     * @supports host.badge
     * @platform macOS: the dock and the menu-bar item; not painted while the tray item is hidden or notifications are denied.
     * @platform Windows: the taskbar and the notification-area item.
     * @platform iOS: the home-screen icon, numbers only; needs notification permission.
     * @platform HarmonyOS: the home-screen icon.
     * @throws {E_NOT_SUPPORTED} The platform has no badge surface of the requested kind, such as on Android.
     * @throws {E_INVALID_ARG} An empty value, a number that is not a whole count from 0, or text where the platform paints numbers only.
     * @throws {E_PERMISSION_DENIED} From an lxapp other than the Control app.
     */
    set(value: string | number, options?: BadgeOptions): Promise<BadgeResult>;
    /**
     * Remove the badge.
     * @supports host.badge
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
    /** A bundled resource path. */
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

        /// What `lx.app.update.onFailed` receives.
        type UpdateFailedInfo = r###"UpdateReadyInfo & {
    /** What went wrong, for a log line. */
    error?: string;
}"###;

        /// What `lx.app.update.onReady` receives: the downloaded bundle.
        type UpdateReadyInfo = r###"{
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
    headers?: Record<string, string>;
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

        /// The server's answer to `lx.network.upload`; any HTTP status resolves.
        type UploadResult = r###"{
    /** HTTP status code. */
    readonly status: number;
    /** Whether `status` is 2xx. */
    readonly ok: boolean;
    /** Response headers, names lowercased. */
    readonly headers: Readonly<Record<string, string>>;
    /** Response body decoded as UTF-8. */
    readonly text: string;
    /** Parse `text` as JSON. */
    json<T = unknown>(): T;
}"###;

        /// Handle returned by `lx.network.upload`; progress counts request body bytes.
        type UploadTask = r###"CancelableTask<UploadResult>"###;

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

        /// Receives each Wi-Fi connection change.
        type WifiConnectedCallback = r###"(info: WifiConnectedInfo) => unknown"###;

        /// A Wi-Fi network and whether the device is joined to it.
        type WifiConnectedInfo = r###"WifiInfo & {
    /** The device is joined to this network now. */
    connected: boolean;
    /** The platform's own word for the connection state, such as `connected`. */
    state: string;
}"###;

        /// What `lx.fs.write` writes. Text takes an `encoding`; bytes take none.
        type FsWriteOptions = r###"{
    /** The text to write. */
    data: string;
    /**
     * How `data` is read; `base64` decodes it to bytes before writing.
     * @default 'utf8'
     */
    encoding?: 'utf8' | 'base64';
    /**
     * Replace a file already at the path; `false` rejects instead.
     * @default true
     */
    overwrite?: boolean;
} | {
    /** The bytes to write. */
    data: BinaryFileData;
    /** Bytes are written as they are. */
    encoding?: never;
    /**
     * Replace a file already at the path; `false` rejects instead.
     * @default true
     */
    overwrite?: boolean;
}"###;


        // Runtime namespaces are emitted as global interfaces. Re-export their
        // public module types without maintaining a second declaration.
        type ClipboardApi = "globalThis.ClipboardApi";
        type FileSystemApi = "globalThis.FileSystemApi";
        type HostApi = "globalThis.HostApi";
        type ControlApi = "globalThis.ControlApi";
        type ControlPreferencesApi = "globalThis.ControlPreferencesApi";
        type LxAppApi = "globalThis.LxAppApi";
        /// This lxapp's own updates: a newer bundle downloads in the background.
        type LxAppUpdateApi = "globalThis.LxAppUpdateApi";
        /// The actions this lxapp adds to the host's More menu.
        type MoreActionsApi = "globalThis.MoreActionsApi";
        type NavApi = "globalThis.NavApi";
        type DeviceApi = "globalThis.DeviceApi";
        type NetworkApi = "globalThis.NetworkApi";
        type OrientationApi = "globalThis.OrientationApi";
        type WifiApi = "globalThis.WifiApi";
        type MediaApi = "globalThis.MediaApi";
        type PickApi = "globalThis.PickApi";
        type TabBarApi = "globalThis.TabBarApi";
        type TrayApi = "globalThis.TrayApi";
        /// The tray item's dropdown menu.
        type TrayMenuApi = "globalThis.TrayMenuApi";
        /// Check for a newer host app and take over the update flow. Control app only.
        type HostUpdateApi = "globalThis.HostUpdateApi";
        type UiApi = "globalThis.UiApi";

        /// Runtime actions in the desktop sidebar's header or footer. The shell
        /// lays them out and reports activation; the callbacks do the rest.
        type ShellSidebarActionsApi = "globalThis.ShellSidebarActionsApi";

        /// Where an action lives in the desktop sidebar.
        ///
        /// - `header`: the caption row beside the window controls. At most two
        ///   icon-only actions; declaring a third rejects the whole `replace`.
        /// - `footer`: always reachable. Icon buttons, plus a `value` drawn
        ///   beside the icon when the action carries one. Scrolls after five
        ///   rows.
        ///
        /// In the collapsed rail every action is an icon button. Apps cannot
        /// configure cell size, row, weight, color, or selected state.
        type ShellSidebarActionPlacement = r###"'header' | 'footer'"###;

        /// One app-declared shell sidebar action. It is a stateless command, not a
        /// selectable navigation item: the shell invokes `onSelect` once and
        /// does not infer a target or active state.
        ///
        /// `value` is footer-only, so a header action with one does not type-check.
        type ShellSidebarAction = r###"ShellSidebarActionBase & (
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
        type ShellSidebarActionBase = r###"{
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
        type ShellSidebarActionUpdate = r###"{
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
     * @throws {E_INVALID_ARG} Malformed source or options.
     * @throws {E_NOT_FOUND} No file at the local `lx://` path, or the server answered 404.
     * @throws {E_PERMISSION_DENIED} Remote host is not allowed by the network policy.
     * @throws {E_NETWORK} The remote fetch failed.
     * @throws {E_INVALID_ARG} Sound exceeds the 10 MiB cap.
     * @throws {E_QUOTA} Staging the sound would pass the temporary storage limit: `reason` `'storageQuotaExceeded'`, `data` a `StorageQuotaErrorData`.
     * @throws {E_IO} The device is full: `reason` `'storageFull'`, `data` a `StorageFullErrorData`.
     * @throws {E_INVALID_DATA} Decoding failed.
     * @throws {E_ABORT} `signal` aborted while loading.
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
        type AudioPlayerError = r###"{
    /** Host error code describing the failure category. */
    readonly code: LxErrorCode;
    /** Specific audio reason when `code` is shared across causes. */
    readonly reason?: LxErrorReason;
    /** Diagnostic detail for logging. */
    readonly message: string;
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

        /// Cause of an audio interruption.
        type AudioInterruptionReason = r###"'system' | 'call' | 'otherApp' | 'focusTaken' | 'appHidden'"###;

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
     * @throws {E_INVALID_STATE} Nothing loaded (`'audioNotLoaded'`), the lxapp is hidden or another stream took focus (`'audioInterrupted'`), or disposed (`'audioDisposed'`).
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
    /** Aborting cancels a pending load (`E_ABORT`) and disposes the loaded sound. */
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
