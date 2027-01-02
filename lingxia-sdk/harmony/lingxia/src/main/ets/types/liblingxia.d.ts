/**
 * TypeScript definitions for liblingxia.so native functions
 * This file provides type definitions for the Rust native functions
 */

import { resourceManager } from '@kit.LocalizationKit';

declare module 'liblingxia.so' {
  /**
   * LxApp information structure
   */
  export interface LxAppInfo {
    appName: string;
    version: string;
    releaseType: 'release' | 'draft';
    cacheDir: string;
  }

  /**
   * Current LxApp information structure
   */
  export interface CurrentLxApp {
    appid: string;
    path: string;
    /** napi-ohos exports `#[napi(object)]` fields in camelCase. */
    sessionId: number;
  }

  export type BrowserNavigationPolicyDecision = 'in_webview' | 'open_external' | 'deny';

  export interface BrowserNavigationPolicyRequest {
    raw_url: string;
    has_user_gesture?: boolean;
    is_main_frame?: boolean;
  }

  export interface BrowserNavigationPolicyResponse {
    decision: BrowserNavigationPolicyDecision;
    reason?: string | null;
  }

  /**
   * App lifecycle notifications from host UIAbility.
   */
  export function onAppShow(lxappid: string): void;
  export function onAppHide(lxappid: string): void;
  export function onUserCaptureScreen(lxappid: string): void;
  export function onDeviceOrientationChanged(appid: string, session_id: number, value: string): boolean;

  /**
   * TabBar position enum
   */
  export enum TabBarPosition {
    Bottom = 0,
    Left = 1,
    Right = 2
  }

  /**
   * UI event type enum
   */
  export enum UiEventType {
    TabBarClick = 0,
    CapsuleClick = 1,
    NavigationClick = 2,
    BackPress = 3,
    PullDownRefresh = 4
  }

  /**
   * TabBar item structure
   */
  export interface TabBarItem {
    /** Index in lxapp.json; only shown items are sent, so not a position. */
    index: number;
    pagePath: string;
    text: string;
    iconPath: string;
    selected: boolean;
    badge?: string;         // Badge text (e.g., "99+", "NEW")
    hasRedDot?: boolean;    // Show red dot indicator
  }

  /**
   * TabBar state structure with items array
   */
  export interface TabBarState {
    color: number;
    selectedColor: number;
    backgroundColor: number;
    borderStyle: number;
    position: TabBarPosition;
    dimension: number;
    isVisible: boolean;
    items: TabBarItem[];
    selectedIndex: number;
    /** First item folded into the overflow menu, or -1 when all items fit. */
    overflowStartIndex: number;
  }

  /**
   * NavigationBar state structure
   */
  export interface NavigationBarState {
    navigationBarBackgroundColor: number;
    navigationBarTextStyle: string;
    navigationBarTitleText: string;
    showNavbar: boolean;
    showBackButton: boolean;
    showHomeButton: boolean;
    appearanceDark: boolean;
  }

  /**
   * Check if pull-down refresh is enabled for a specific page
   */
  export function isPullDownRefreshEnabled(appid: string, path: string): boolean;

  /**
   * Report the presented page's pull-to-refresh indicator for automation; an empty phase means none
   */
  export function reportPullRefreshIndicator(appid: string, webtag: string, phase: string, offset: number): void;

  /**
   * Report the host's toast, modal and action-sheet elements (`[{key,label,role,bounds}]`, window vp) for automation
   */
  export function reportHostOverlays(elements: string): void;

  /**
   * Register custom schemes (must be called before WebEngine initialization)
   * @returns true if schemes registered successfully, false otherwise
   */
  export function registerCustomSchemes(): boolean;

  /**
   * Initialize LxApp with callback function and system paths
   * @param callbackFunction - Callback function for native-to-JS communication
   * @param dataDir - Data directory path
   * @param cacheDir - Cache directory path
   * @param resourceManager - HarmonyOS resource manager (optional)
   * @param languages - The user's preferred languages, `,`-joined, most preferred first
   * @returns Home LxApp ID or null if failed
   */
  export function lingxiaInit(
    callbackFunction: (name: string, ...args: Object[]) => Object | null,
    dataDir: string,
    cacheDir: string,
    resourceManager: resourceManager.ResourceManager | null,
    languages: string,
    hostAppearanceDark: boolean
  ): string | null;

  export function onHostAppearanceChanged(dark: boolean): void;

  /** The system runs low on memory; hidden GPU pages give up their surfaces. */
  export function onMemoryPressure(): void;

  /** `graceToken` names a suspend delay to end via `endBackgroundGrace`; 0 for none. */
  export function onHostForegroundChanged(foreground: boolean, graceToken: number): void;

  /** `languages`: the user's preferred languages, `,`-joined, most preferred first. */
  export function onHostLocaleChanged(languages: string): void;

  export function onHostRegionChanged(timeZone: string, hourCycle: string, firstWeekday: number): void;

  /**
   * Effective display language after resolving a Runner session override,
   * saved preference, and current system locale.
   */
  export function getDisplayLanguage(): string;

  /**
   * The launch face is on screen, in the appearance the start window resolved.
   * Called before the launch layer attaches and before runtime initialization.
   */
  export function splashMarkLaunchFace(dark: boolean): void;

  /**
   * A theme role as `#rrggbb` or `#aarrggbb`: `appId`'s theme, or the host's for an empty `appId`.
   * Empty when there is no host theme or the role is unknown.
   */
  export function themeRole(appId: string, role: string, dark: boolean): string;
  /** What lies under a page (`shown`: its instance id or webtag) or a float (its surface id); empty once it is gone. */
  export function floorOf(appId: string, shown: string): string;

  /**
   * Get LxApp information for a specific app
   * @param appid - LxApp ID
   * @returns LxApp information or null if not found
   */
  export function getLxAppInfo(appid: string): LxAppInfo | null;

  /** App-declared More actions as a generation-scoped JSON snapshot. */
  export function getLxAppMoreActions(appid: string): string;

  /**
   * Resolve a lx:// URI or sandbox path to a native-consumable URL/path.
   *
   * Returns `file://...` for local filesystem paths, or null if not accessible.
   * Passes through `http(s)://...` unchanged.
   */
  export function resolveLxUri(appid: string, input: string): string | null;

  /**
   * Forward a host-side log entry into the Rust log pipeline.
   *
   * level: 0=verbose, 1=debug, 2=info, 3=warn, 4=error.
   * Returns false when the native log pipeline is not initialized or level is invalid.
   */
  export function forwardHostLog(
    level: number,
    category: string,
    appid: string,
    path: string,
    message: string
  ): boolean;

  /** Set the runtime log threshold (0=verbose … 4=error). */
  export function setLogLevel(level: number): void;

  /** Whether a host log at `level` (0=verbose … 4=error) would be recorded. */
  export function hostLogEnabled(level: number): boolean;

  /**
   * Run the shared browser navigation policy classifier.
   *
   * Returns a decision: in_webview | open_external | deny.
   */
  export function handleBrowserNavigationPolicy(requestJson: string): string | null;

  /**
   * Whether the URL surface's own Web component loads `url`. The runtime has already acted when
   * it does not: it took a callback, or asked the system to open the address elsewhere.
   */
  export function urlSurfaceLoads(surfaceId: string, url: string, mainFrame: boolean, newWindow: boolean): boolean;
  export function urlSurfacePersonActed(surfaceId: string, byEngine: boolean): void;
  /** Who asks for a user name and a password. */
  export interface LoginServer {
    name: string;
    /** It is not the server of the page. */
    elsewhere: boolean;
    /** The connection is known to be plain http. */
    unprotected: boolean;
  }

  /** `host` asks in a view at `page`, the address that loads in it if one does. */
  export function loginServer(host: string, page: string): LoginServer;

  /** The title of a dialog the frame opens in the URL surface; '' answers it as Cancel, unseen. */
  export function urlSurfaceDialogTitle(surfaceId: string, frameUrl: string): string;
  /** Owed once for each dialog that showed. */
  export function urlSurfaceDialogClosed(surfaceId: string): void;
  /** What the person answered to `question` about `origin` in this surface; null before that. */
  export function urlSurfaceSiteAnswer(surfaceId: string, origin: string, question: string): boolean | null;
  export function urlSurfaceKeepSiteAnswer(surfaceId: string, origin: string, question: string, yes: boolean): void;

  /**
   * Render the shared WebView load-error document for a failed URL.
   */
  export function webviewLoadErrorDocument(url: string): string;

  /**
   * Open or navigate a managed internal browser tab and return tabId.
   */
  export function openBrowserTab(appid: string, sessionId: number, url: string): string | null;
  /** Whether the host bundles the browser's system pages; chrome hides their entries otherwise. */
  export function browserSystemPagesEnabled(): boolean;
  /** Browser chrome only: open a browser system page with a JSON object query, or '' for none. */
  export function openBrowserSystemPage(page: string, queryJson: string): boolean;
  export function openStandaloneBrowserTab(appid: string, sessionId: number, url: string): string | null;

  /**
   * Open a tab in the shared browser's API-managed compact aside group.
   */
  export function openAsideBrowserTab(appid: string, sessionId: number, url: string): string | null;

  /**
   * Whether the tab belongs to the API-managed aside browser group.
   */
  export function browserTabIsAside(tabId: string): boolean;

  /** The user's New Tab: the start page over it is owed focus. Null on failure. */
  export function openUserNewBrowserTab(appid: string, sessionId: number): string | null;

  /** Whether the tab is at its start, where the start page shows over it. */
  export function browserTabAtStart(tabId: string): boolean;

  /** The address that failed or crashed, while the error page stands for it. */
  export function browserTabFailedUrl(tabId: string): string | null;

  /** The step of Back in `history`, which ends with the page shown; 0 without a page before. */
  export function stepBackPastErrors(history: string[], failed: string[]): number;

  /** The addresses that failed in the tab's history. */
  export function browserTabFailedUrls(tabId: string): string[];

  /** True once after the user's New Tab: the start page takes focus. */
  export function browserTakeStartFocus(tabId: string): boolean;

  /** The address field took focus; a later start-page focus claim is refused. */
  export function browserAddressBarFocused(): void;

  /** A new start page as JSON `{appId, sessionId, pageInstanceId, iconPath, webTag}`, or null. */
  export function createBrowserStartPage(): string | null;

  /** The start page's title; empty once the instance is gone. */
  export function browserStartPageTitle(appid: string, pageInstanceId: string): string;

  /** Whether the start page instance still lives; untitled is still alive. */
  export function browserStartPageAlive(appid: string, pageInstanceId: string): boolean;

  /** The address bar's submit as JSON `{action, url?}`; empty when the host resolves it itself. */
  export function browserSubmitAddress(raw: string, currentUrl: string, tabId: string): string;

  /**
   * Run a side panel command on the lxapp's window graph: `focus` (arg: child id),
   * `collapse` / `restore` / `maximize` / `unmaximize` (arg: slot kind), `unregister`.
   */
  export function asideCommand(appid: string, command: string, arg: string): boolean;

  /**
   * Show `lingxia.yaml` panel `surfaceId` (lxapp content) in the window graph and open its
   * lxapp as that panel. False when it is not such a panel.
   */
  export function openDeclaredPanel(surfaceId: string, edge: string): boolean;

  /** End the lxapp a declared panel showed. */
  export function closeDeclaredPanel(appid: string): boolean;

  /**
   * Close a managed internal browser tab.
   */
  export function browserTabClose(tabId: string): boolean;

  /**
   * Navigate an existing managed internal browser tab to a URL through the
   * browser runtime, which swaps the lxapp start page for a web view as needed.
   */
  export function browserTabNavigate(tabId: string, url: string): boolean;

  /** The person's Reload. */
  export function browserTabReload(tabId: string): boolean;
  /** Puts the image at `url` on the clipboard; a failure shows on screen. */
  export function browserCopyImage(tabId: string, url: string, userAgent: string, cookie: string): void;

  /**
   * Sync the Rust-side active browser tab when switching to an already-live tab.
   */
  export function browserTabActivate(tabId: string): void;

  /**
   * Get the built-in browser lxapp id.
   */
  export function getBuiltinBrowserAppId(): string;

  /**
   * Resolve managed browser tab path from tabId.
   */
  export function browserTabWebtag(tabId: string): string;
  export function browserTabPathForId(tabId: string): string;

  /**
   * Whether browser chrome should hide a raw URL from the address field.
   */
  export function browserUrlIsHidden(rawUrl: string): boolean;

  /**
   * Update the shared surface arbiter with the current host width in vp.
   */
  export function setSurfaceWidth(appid: string, width: number): boolean;

  /**
   * Return the current derived surface layout plan as JSON, or "null".
   */
  export function surfaceDerivedLayout(appid: string): string;

  /**
   * Get TabBar state for a specific LxApp with complete items array
   * @param appid - LxApp ID
   * @returns TabBar state or null if not found
   */
  export function getTabBar(appid: string): TabBarState | null;
  /** Whether the tab bar shows over the page at `path`, whichever page is current. */
  export function tabBarVisibleOn(appid: string, path: string): boolean;

  /**
   * Get navigation bar state for a specific LxApp page
   * @param appid - LxApp ID
   * @param path - Page path
   * @returns NavigationBar state with boolean controls
   */
  export function getNavigationBarState(appid: string, path: string): NavigationBarState;

  export function openInitialHome(): boolean;

  /**
   * Notify that LxApp was opened
   * @param appid - LxApp ID
   * @param path - Page path
   * @param session_id - Runtime session id used to guard stale callbacks
   * @param runtime_named - The runtime named `path`; the host only says that it shows it
   * @returns Webtag of the page instance the open landed on; empty when rejected
   */
  export function onLxappOpened(appid: string, path: string, session_id: number, runtime_named: boolean): string;

  /**
   * Notify that LxApp was closed
   * @param appid - LxApp ID
   * @param session_id - Runtime session id used to guard stale callbacks
   * @returns 0 for a stale callback, 1 for the current session, 2 when the app is gone
   */
  export function onLxappClosed(appid: string, session_id: number): number;

  /** The app sheet of `session_id` is laid out and done rising. */
  export function onLxappSheetPresented(appid: string, session_id: number): void;

  /**
   * Notify that a page is being shown (WebView becomes visible)
   * @param appid - LxApp ID
   * @param path - The page's webtag without its `appid:` prefix (`route#instance#session`)
   * @returns Status code (0 for success, -1 for error)
   */
  export function onPageShow(appid: string, path: string): number;

  /**
   * Handle AppLink (https) received by platform
   * @param applinkUrl - Full https URL
   * @returns 1 = handled, 0 = ignored, -1 = rejected
   */
  export function onApplinkReceived(applinkUrl: string): number;

  /**
   * Open what a local-notification tap was carrying
   * @param activationToken - Opaque token from the notification payload
   * @returns 1 = dispatched, 0 = the token no longer resolves
   */
  export function onNotificationActivated(activationToken: string): number;

  /**
   * Handle UI events from ArkTS
   * @param appid - LxApp ID
   * @param eventType - UI event type enum
   * @param data - Event data (e.g., tab index, action name; for Back the float it was pressed in)
   * @returns true if handled; false otherwise, and where Back sends the app to the background
   */
  export function onLxappEvent(appid: string, eventType: UiEventType, data: string): boolean;

  /**
   * Get current active LxApp ID and path from Rust stack
   * @returns Current LxApp information
   */
  export function getCurrentLxapp(): CurrentLxApp;

  /**
   * Dev mark state: 0=hidden, 1=DEV, 2=PAIR, 3=disconnected, 4=connected.
   */
  export function devMark(): number;

  /**
   * Get runtime session id for a specific LxApp.
   * Returns 0 when not available.
   */
  export function getLxappSessionId(appid: string): number;

  /**
   * Re-measure host chrome and publish the Page Chrome snapshot the View reads.
   */
  export function syncLxappHostUI(appid: string): boolean;

  /**
   * Resolve runtime page instance id for app/path/session.
   * Returns empty string when not available.
   */
  export function getPageInstanceId(appid: string, path: string, session_id: number): string;
  /** Full webtag of the live page instance a path currently resolves to ('' when none). */
  export function getPageWebtag(appid: string, path: string, session_id: number): string;

  export function notifyPageInstanceMounted(page_instance_id: string): boolean;

  export function notifyPageInstanceVisible(page_instance_id: string): boolean;

  export function notifyPageInstanceHidden(page_instance_id: string, reason: string): boolean;

  export function disposePageInstance(page_instance_id: string, reason: string): boolean;

  export function onSurfaceClosed(appid: string, id: string, reason: string): boolean;

  /**
   * Get page orientation for a specific page.
   * Returns: 0=auto, 1=portrait, 2=landscape, 3=reverse-portrait, 4=reverse-landscape
   */
  export function getPageOrientation(appid: string, path: string): number;

  /** Recorded 48 kHz mono 16-bit samples; false once nothing records. */
  export function onAudioPcm(id: string, bytes: Uint8Array): boolean;

  /**
   * Callback function for async operations (modal, etc.)
   * @param id - Callback ID as string for correlating with pending operation
   * @param success - Whether the operation completed successfully
   * @param data - When success=true: JSON payload; when success=false: error code string
   * @returns true if callback was handled successfully, false otherwise
   */
  export function onCallback(id: string, success: boolean, data: string): boolean;
  /** A native extension module's answer to `nativeExtensionCall`; false when nothing waits. */
  export function nativeExtensionResolve(callId: string, json: string): boolean;
  /** A native extension module's refusal of `nativeExtensionCall`. */
  export function nativeExtensionReject(callId: string, code: string, message: string): boolean;
  export function onWebFileChooserRequested(
    requestId: string,
    webtag: string,
    nativeViewToken: string,
    sourceUrl: string,
    acceptTypesJson: string,
    allowMultiple: boolean,
    allowDirectories: boolean,
    capture: boolean
  ): boolean;

  /**
   * Push: deliver device token from ArkTS to native
   * @param token - Push device token string
   * @returns 0 on success
   */
  export function onPushTokenReceived(token: string): number;

  /**
   * Push: deliver push link/message to native with trigger
   * @param url - App link or message target URL
   * @param trigger - 0=Background, 1=Tap, 2=Launch
   * @returns 0 on success
   */
  export function onPushlinkReceived(url: string, trigger: number): number;

  /**
   * Initialize camera with surface ID and facing preference
   * @param surfaceId - XComponent surface ID for camera preview
   * @param facing - Camera facing preference ("front" or "back")
   * @returns true if initialization successful, false otherwise
   */
  export function cameraInit(surfaceId: string, facing: string): boolean;

  /**
   * Release camera resources and stop preview
   */
  export function cameraRelease(): void;

  /**
   * Switch camera facing
   * @param isBack - true for back camera, false for front camera
   * @returns true if switch successful, false otherwise
   */
  export function cameraSwitchFacing(isBack: boolean): boolean;

  /**
   * Set camera flash mode
   * @param flashOn - true to enable flash, false to disable
   * @returns true if flash mode was set successfully
   */
  export function cameraSetFlashMode(flashOn: boolean): boolean;

  /**
   * Take a photo (notifies via callback when done)
   * @returns true if capture started successfully
   */
  export function cameraTakePhoto(): boolean;

  /**
   * Start photo capture with dedicated surface, callback and cache dir
   * @param surfaceId - Surface ID for photo capture
   * @param callbackId - Callback ID for photo result
   * @param cacheDir - Directory to save captured photo
   * @returns true if photo capture setup successful, false otherwise
   */
  export function cameraStartPhotoWithSurface(surfaceId: string, callbackId: string, cacheDir: string): boolean;

  /**
   * Start video recording with dedicated surface
   * @param surfaceId - Surface ID for video recording
   * @returns true if video recording setup successful, false otherwise
   */
  export function cameraStartVideoWithSurface(surfaceId: string): boolean;

  /**
   * Start video output recording
   * @returns true if video output started successfully, false otherwise
   */
  export function cameraVideoOutputStart(): boolean;

  /**
   * Stop video output and release resources
   * @returns true if video output stopped successfully, false otherwise
   */
  export function cameraVideoOutputStopAndRelease(): boolean;

  /**
   * Notify native layer that a WebView controller finished creation.
   */
  export function onWebviewControllerCreated(webtag: string, nativeViewToken: string): boolean;

  /**
   * Notify native layer that a WebView controller finished destruction.
   */
  export function onWebviewControllerDestroyed(webtag: string, nativeViewToken: string): boolean;

  export function onWebviewPageBegin(
    webtag: string,
    nativeViewToken: string,
    pageEpoch: string,
    url: string
  ): boolean;

  export function onWebviewDocumentCommit(
    webtag: string,
    nativeViewToken: string,
    pageEpoch: string,
    url: string
  ): boolean;

  export function onWebviewPageEnd(
    webtag: string,
    nativeViewToken: string,
    pageEpoch: string,
    url: string
  ): boolean;

  /** The progress of the engine reached its end after a load set out. */
  export function onWebviewLoadingEnded(webtag: string, nativeViewToken: string): void;
  export function onWebviewPersonActed(webtag: string, nativeViewToken: string, byEngine: boolean): void;

  export function onWebviewRenderExited(webtag: string, nativeViewToken: string): boolean;

  /**
   * Ask native layer whether current navigation should be intercepted.
   */
  export function onNavigationPolicy(
    webtag: string,
    nativeViewToken: string,
    url: string,
    hasUserGesture: boolean,
    isMainFrame: boolean,
    sendsForm: boolean
  ): boolean;

  export function onNewWindowPolicy(
    webtag: string,
    nativeViewToken: string,
    url: string
  ): number;

  export function onWebFullscreenChanged(
    webtag: string,
    nativeViewToken: string,
    fullscreen: boolean
  ): boolean;

  /** The title of a JavaScript dialog that may show; `''` answers it as Cancel, unseen. */
  export function admitJsDialog(
    webtag: string,
    nativeViewToken: string,
    frameUrl: string
  ): string;

  /** An admitted JavaScript dialog was answered. */
  export function onJsDialogClosed(webtag: string, nativeViewToken: string): boolean;

  /** What the person answered to `question` about `origin` in this view; null before that. */
  export function siteAnswer(
    webtag: string,
    nativeViewToken: string,
    origin: string,
    question: string
  ): boolean | null;

  export function keepSiteAnswer(
    webtag: string,
    nativeViewToken: string,
    origin: string,
    question: string,
    yes: boolean
  ): void;

  export function checkWebPermissionPolicy(
    webtag: string,
    nativeViewToken: string,
    origin: string,
    microphone: boolean
  ): boolean;

  /**
   * Forward Web download-start event to native layer.
   */
  export function onDownloadStart(
    webtag: string,
    nativeViewToken: string,
    url: string,
    userAgent: string,
    contentDisposition: string,
    mimeType: string,
    contentLength: number,
    cookie: string
  ): boolean;

  /**
   * Push ArkTS-sampled state for one concrete native WebView generation.
   */
  export function notifyWebViewState(
    webTag: string,
    nativeGeneration: string,
    url: string,
    title: string,
    canGoBack: boolean,
    canGoForward: boolean
  ): void;

  /**
   * Forward main-frame Web load error to native layer.
   */
  export function onLoadError(
    webtag: string,
    nativeGeneration: string,
    pageEpoch: string,
    url: string,
    errorCode: number,
    description: string
  ): boolean;

  /**
   * Register native host addon (bootstrap hooks, services, JS APIs, etc.)
   * Must be called before lingxiaInit()
   */
  export function lingxiaRegisterHostAddon(): void;

  /** Returns a bitmask of host app capabilities. */
  export function getAppCapabilities(): number;

  /** Returns true when the current runtime config should enable WebView debugging. */
  export function shouldEnableWebViewDebugging(): boolean;

  /** Returns true when the native library was built with WebView support enabled. */
  export function isWebViewSupported(): boolean;

  // GPU pages. Tokens name one page from creation to disposal.
  /** Mount the page's XComponent node into its `ContentSlot` content; false when the page is gone. */
  export function gpuPageMount(token: number, content: Object): boolean;
  /** The page's facts (`GpuFacts` JSON) and its top-left on screen, device pixels. */
  export function gpuPageMeasured(token: number, facts: string, originX: number, originY: number): void;
  export function gpuPageSetVisible(token: number, visible: boolean): void;
  /** A host bar's premultiplied RGBA rows under the open top layer, surface pixels; edge 0 top, 1 bottom. Returns its generation, or 0. */
  export function gpuPageChromeSnapshot(token: number, edge: number, rows: ArrayBuffer, width: number, height: number, x: number, y: number, w: number, h: number): number;
  export function gpuPageDeclineChromeSnapshot(token: number): void;
  /** A PNG of a GPU page's `<webview>`, answering its `pictureWebviews` event. */
  export function gpuPageWebViewPicture(token: number, webId: string, png: ArrayBuffer): void;
  export function gpuPageWindowVisible(token: number, visible: boolean): void;
  export function gpuPageWindowFocus(token: number, focused: boolean): void;
  /** The wall clock was set or the time zone changed. */
  export function gpuPagesTimeChanged(): void;
  /** A sheet drag took the touches: GPU pages end theirs as cancels. */
  export function gpuPagesCancelTouches(): void;
  /** Answers a `focusGained` event whose focus a key moved: keyboard focus walks into the page. */
  export function gpuPageFocusByKey(token: number): void;
  /** What covered the pages closed: the hardware keys go back to the field that was edited. */
  export function gpuPagesReturnFocus(): void;
  export function gpuPageReveal(token: number, surfaceHoldsFrame: boolean): void;
  /** The container holds a picture over the page until its `uncover` event. */
  export function gpuPageCover(token: number): void;
  /** The page's newest frame: width, height (u32 LE), then straight RGBA rows; undefined when none. */
  export function gpuPageFrame(token: number): Uint8Array | null;
  /** The container's push or pop slide of the page: start, each rendered frame with how far it has moved, end. */
  export function gpuPageTransitionStart(token: number, pop: boolean): void;
  export function gpuPageTransitionFrame(token: number, at: number): void;
  export function gpuPageTransitionEnd(token: number): void;
  /** The recovery panel's button: runs the action the page's last failure offered. */
  export function gpuPageRetry(token: number): void;
  /** The recovery panel's Back; false when the page could not leave. */
  export function gpuPageBack(token: number): boolean;
  /** The localized phrases GPU page accessibility speaks: a JSON object by phrase name. */
  export function gpuPageAccessibilityStrings(phrases: string): void;
  /** A drag ArkWeb yielded at its page's edge: phase 0 down, 1 move, 2 up, 3 cancel; vp, vp/s. */
  export function gpuPageWebHandoff(token: number, phase: number, x: number, y: number, vx: number, vy: number): void;
  /** Back: true when the page closed its own top layer. */
  export function gpuPageCloseRequest(token: number): boolean;
  export function gpuPageCanScrollVertically(token: number, x: number, y: number, direction: number): boolean;
  /** Edge back: whether a rightward drag from a screen point (device pixels) scrolls the page. */
  export function gpuPageScrollsRightAt(token: number, screenX: number, screenY: number): boolean;
  /** Edge back: whether a pinch, or a pen beside other contacts, is under way on the page. */
  export function gpuPageHoldsTouches(token: number): boolean;
  export function gpuPageTextMenuAction(token: number, action: number): boolean;
  export function gpuPageTextMenuDismissed(token: number): void;
  /** A pasted or dropped file, open for the length of the call it is passed to. */
  export interface GpuPageFile {
    fd: number;
    name: string;
    mime: string;
  }
  /** Answers a `readClipboard` event, whose token is the request's id: whether the clipboard says it holds something to
   *  paste, and what it handed over; `omitted` when a file of it could not be opened. */
  export function gpuPageClipboardRead(requestId: string, offered: boolean, text: string, html: string,
    files: GpuPageFile[], omitted: boolean): void;
  /** Answers a `copy` event, whose token is the request's id: whether the clipboard took it. */
  export function gpuPageCopied(requestId: string, written: boolean): void;
  /** A file drag from another app over a point of the page (vp), or `inside` no more; whether an
   *  element there takes a drop. */
  export function gpuPageFileDrag(token: number, inside: boolean, x: number, y: number): boolean;
  export function gpuPageFileDrop(token: number, x: number, y: number, files: GpuPageFile[], omitted: boolean): void;
  export function gpuPageAutofillText(token: number, identity: string, text: string): void;
  export function gpuPageAutofillSubmit(token: number, identity: string): void;
  export function gpuPageKeyboardReturns(token: number): boolean;
  export function gpuPageAutofillBlurred(token: number, identity: string): void;
  export function gpuPageTextHandleDrag(token: number, active: boolean): void;
  export function gpuPageMoveTextSelection(token: number, which: number, x: number, y: number): void;
  export function gpuPageInputBlocked(token: number): boolean;
  /** Back while a window overlay's dialog holds focus: Escape for its page; false when nothing took it. */
  export function gpuOverlayEscape(token: number): boolean;
  /** The page under a window overlay covers this share of it: a page can sit in a pane or a split. */
  export function gpuOverlayPlace(token: number, x: number, y: number, width: number, height: number): void;
  /** Completes a composited GPU page screenshot requested via `gpuPageEvent(token, 'screenshot', id)`. */
  export function gpuPageScreenshotReply(requestId: string, pngBase64: string): void;
  /** The GPU token of a page instance, or 0 for a WebView page. */
  export function gpuPageToken(pageInstanceId: string): number;
}
