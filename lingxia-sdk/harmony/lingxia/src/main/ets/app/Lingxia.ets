import { window } from '@kit.ArkUI';
import { webview } from '@kit.ArkWeb';
import { i18n } from '@kit.LocalizationKit';
import { backgroundTaskManager } from '@kit.BackgroundTasksKit';
import { BusinessError, commonEventManager } from '@kit.BasicServicesKit';
import {
  AbilityConstant,
  Want,
  Configuration,
  ConfigurationConstant,
  EnvironmentCallback,
  ApplicationStateChangeCallback,
  bundleManager
} from '@kit.AbilityKit';
import common from '@ohos.app.ability.common';
import deviceInfo from '@ohos.deviceInfo';
import { hilog } from '@kit.PerformanceAnalysisKit';
import { LxApp } from '../lxapp/LxApp';
import { loggableUrl } from '../lxapp/WebViewCore';
import { DevPairingManager } from '../lxapp/DevPairingManager';
import { LxAppPush } from '../lxapp/APIs/LxAppPush';
import { PermissionManager } from './PermissionManager';
import { PermissionGate, PermissionGates } from './PermissionGate';
import { initNativeBridge, getNativeCallbackFunction } from './NativeBridge';
import { LxLog } from './LxLog';
import {
  lingxiaInit,
  setPad,
  registerCustomSchemes,
  getCurrentLxapp,
  getPageOrientation,
  getAppCapabilities,
  getDisplayLanguage as getRuntimeDisplayLanguage,
  isWebViewSupported,
  shouldEnableWebViewDebugging,
  onHostAppearanceChanged,
  onMemoryPressure,
  onHostForegroundChanged,
  onHostLocaleChanged,
  onHostRegionChanged,
  onApplinkReceived,
  onNotificationActivated,
  onCallback,
  CurrentLxApp
} from 'liblingxia.so';

const DOMAIN = 0x0000;
const TAG = 'LingXia.Lingxia';
// API 24 added MEMORY_LEVEL_UI_HIDDEN. Keep building against API 23.
const UI_HIDDEN = 3;

/**
 * Top-level entry point for the LingXia host SDK. Operations scoped to the
 * host application (process, window, capabilities, runtime bootstrap, external
 * URL handoff, applink) live here. LxApp-scope operations (a single lxapp)
 * live in [LxApp].
 *
 * Counterpart of Android's `com.lingxia.app.Lingxia`.
 */
export class Lingxia {
  // Host capabilities, resolved from the native runtime during initializeRuntime.
  public static capabilities: number = 0;
  /**
   * Where a local-notification tap carries its activation token: the Want
   * parameters when they survive, and this envelope on the `uri` when they do
   * not. The envelope is the normative one from `ACTIVATION_ENVELOPE` in
   * `crates/lingxia-platform/src/traits/app_runtime.rs` — keep the two equal.
   */
  public static readonly NOTIFICATION_TOKEN_KEY: string = 'lingxia.notification.token';
  public static readonly ACTIVATION_ENVELOPE: string = 'lxnotify:v1:';

  public static readonly CAP_BROWSER: number = 0x1;
  public static readonly CAP_NOTIFICATIONS: number = 0x2;
  public static readonly CAP_TERMINAL: number = 0x4;
  public static readonly CAP_PROXY: number = 0x8;

  /** Effective display language selected by the initialized runtime. */
  public static getDisplayLanguage(): string {
    if (LxApp.getInstance().getHomeAppId() === null) {
      return Lingxia.getSystemLocale();
    }
    return getRuntimeDisplayLanguage();
  }

  // Host UIAbility context + window stage, registered once during
  // initializeRuntime. Shared with LxApp-scope APIs that need a host context
  // (file/share/scan/media/push) — lxapp code reads these, never owns them.
  public static context: common.UIAbilityContext | null = null;
  public static windowStage: window.WindowStage | null = null;
  /**
   * The ability's main window, for system-bar properties: `getLastWindow` answers the topmost
   * window, which may be a sub-window (the dev mark, a float surface, an overlay).
   */
  public static async mainWindow(context: common.Context): Promise<window.Window> {
    const main = Lingxia.windowStage?.getMainWindowSync();
    return main ?? await window.getLastWindow(context);
  }
  /** True while the application is in the foreground (any ability). */
  public static inForeground: boolean = true;
  private static environmentCallback: EnvironmentCallback | null = null;
  private static regionSubscriber: commonEventManager.CommonEventSubscriber | null = null;
  /** The app's colour mode: under a pin the configuration reports the pin, not the system. */
  private static hostColorMode: string = 'auto';
  private static applicationStateCallback: ApplicationStateChangeCallback | null = null;
  /** Suspend delays held for Rust's background callbacks: token -> requestId. */
  private static backgroundGrace: Map<number, number> = new Map<number, number>();
  private static lastGraceToken: number = 0;
  private static pendingNotificationWant: Want | null = null;
  /** A link the launch carried before the runtime could take it; it opens in place of home. */
  private static pendingLaunchLink: string | null = null;
  // Last orientation asked of the window, and the shape it had when a force replaced the free one.
  private static appliedOrientation: window.Orientation | null = null;
  private static declaredOrientation: window.Orientation | null = null;
  private static freeShape: window.Orientation | null = null;
  private static releaseTimer: number = -1;
  private static releaseListener: ((size: window.Size) => void) | null = null;

  /**
   * Runs [gate] each time an lx API needs a permission it lacks; `null`
   * prompts directly. Last write wins.
   */
  public static setPermissionGate(gate: PermissionGate | null): void {
    PermissionGates.gate = gate;
  }

  private static renderProcessMode: webview.RenderProcessMode | null = null;

  /**
   * Stage product-app startup. LxAppNavigation boots the runtime after
   * its first frame so the OS start window hands off directly to the cover.
   * The default isolates each Web in its own renderer across the process.
   * Pass null to keep the host's existing ArkWeb mode, or supply it explicitly.
   */
  public static quickStart(context: common.UIAbilityContext, windowStage: window.WindowStage,
    renderProcessMode: webview.RenderProcessMode | null = webview.RenderProcessMode.MULTIPLE): void {
    if (LxApp.getInstance().getHomeAppId() !== null) {
      return;
    }
    Lingxia.renderProcessMode = renderProcessMode;
    Lingxia.context = context;
    PermissionManager.initialize(context);
    Lingxia.windowStage = windowStage;
    // Set window to full screen layout. This runs before loadContent and can
    // be dropped by the window manager; LxAppContainer re-asserts it once
    // content is up, so here we only log the failure.
    windowStage.getMainWindowSync().setWindowLayoutFullScreen(true).catch((error: Error) => {
      hilog.warn(DOMAIN, TAG, `setWindowLayoutFullScreen failed: ${error}`);
    });
    initNativeBridge();
  }

  /**
   * Bootstrap the native runtime: register the native bridge, custom schemes,
   * WebEngine, then call into Rust to discover the home LxApp and host
   * capabilities. Idempotent — a second call after the home app is resolved is
   * a no-op.
   */
  public static initializeRuntime(context?: common.UIAbilityContext, windowStage?: window.WindowStage): void {
    if (LxApp.getInstance().getHomeAppId() !== null) {
      hilog.info(DOMAIN, TAG, 'Lingxia already successfully initialized');
      return;
    }

    hilog.info(DOMAIN, TAG, `Lingxia.initializeRuntime called with context: ${context ? 'provided' : 'null'}, windowStage: ${windowStage ? 'provided' : 'null'}`);

    // Store context and windowStage for window/host operations. quickStart
    // may already have staged them; only take what is newly provided.
    if (context && context !== Lingxia.context) {
      Lingxia.context = context;
      PermissionManager.initialize(context);
    }
    context = context ?? Lingxia.context ?? undefined;
    if (!context) {
      LxLog.e(TAG, 'initializeRuntime requires a context (directly or via quickStart)');
      return;
    }
    if (windowStage && windowStage !== Lingxia.windowStage) {
      Lingxia.windowStage = windowStage;
      const mainWindow = windowStage.getMainWindowSync();
      mainWindow.setWindowLayoutFullScreen(true).catch((error: Error) => {
        hilog.warn(DOMAIN, TAG, `setWindowLayoutFullScreen failed: ${error}`);
      });
    }

    // Initialize native bridge
    initNativeBridge();

    // Get application-level file system paths (not module-specific)
    const appContext = context!.getApplicationContext();
    DevPairingManager.bootstrap(appContext);
    DevPairingManager.startBrowsing(appContext);
    const dataDir = appContext.filesDir;
    const cacheDir = appContext.cacheDir;
    const resourceManager = context!.resourceManager;

    hilog.info(DOMAIN, TAG, `Using application context - dataDir: ${dataDir}, cacheDir: ${cacheDir}`);

    const callbackFunction = getNativeCallbackFunction();

    if (isWebViewSupported()) {
      // Register custom schemes BEFORE WebEngine initialization
      const schemesRegistered: boolean = registerCustomSchemes();
      if (!schemesRegistered) {
        LxLog.e(TAG, 'Failed to register custom schemes');
        return;
      }

      // ArkWeb can reuse a closing sheet's renderer for its replacement just
      // before fast shutdown, terminating the new page too. Isolate each Web.
      if (Lingxia.renderProcessMode !== null) {
        webview.WebviewController.setRenderProcessMode(Lingxia.renderProcessMode);
      }
      webview.WebviewController.initializeWebEngine();
    }

    hilog.info(DOMAIN, TAG, `Calling lingxiaInit with callback and file system paths (FIRST AND ONLY TIME)`);

    // Tablets stay mobile for showOn; this only widens the compact tab strip.
    setPad(deviceInfo.deviceType === 'tablet');

    const languages = Lingxia.getPreferredLanguages();

    const hostAppearanceDark = context?.config?.colorMode ===
      ConfigurationConstant.ColorMode.COLOR_MODE_DARK;
    const appId: string | null = lingxiaInit(
      callbackFunction,
      dataDir,
      cacheDir,
      resourceManager,
      languages,
      hostAppearanceDark
    );

    if (appId) {
      hilog.info(DOMAIN, TAG, `Lingxia initialized successfully with home app: ${appId}`);
      LxApp.setHomeAppId(appId);
      Lingxia.capabilities = getAppCapabilities();
      if (isWebViewSupported() && shouldEnableWebViewDebugging()) {
        webview.WebviewController.setWebDebuggingAccess(true);
      }
      Lingxia.observeHostAppearance(appContext);
      Lingxia.observeHostRegion();
      Lingxia.observeHostForeground(appContext);
      Lingxia.flushPendingNotificationWant();
    } else {
      LxLog.e(TAG, 'Failed to get home app details from native init.');
    }

    if ((Lingxia.capabilities & Lingxia.CAP_NOTIFICATIONS) !== 0) {
      try {
        // A push token needs no consent, and declaring the capability must
        // not prompt: the product asks through `lx.host.notification`.
        LxAppPush.initToken();
      } catch (e) {
        LxLog.e(TAG, `Push init error: ${e}`);
      }
    }
  }

  /**
   * Persist the appearance the app draws in, so the *next* launch resolves the
   * same one everywhere it matters: the system-composed start window, the
   * launch face this SDK draws over it, and every resource in between.
   *
   * `auto` clears the override rather than storing today's answer — the launch
   * after it must follow the system as it is then, not as it was here.
   */
  public static setHostColorMode(mode: string): void {
    const context = Lingxia.context;
    if (!context) {
      return;
    }
    let colorMode: ConfigurationConstant.ColorMode = ConfigurationConstant.ColorMode.COLOR_MODE_NOT_SET;
    if (mode === 'dark') {
      colorMode = ConfigurationConstant.ColorMode.COLOR_MODE_DARK;
    } else if (mode === 'light') {
      colorMode = ConfigurationConstant.ColorMode.COLOR_MODE_LIGHT;
    }
    Lingxia.hostColorMode = mode === 'dark' || mode === 'light' ? mode : 'auto';
    try {
      const appContext = context.getApplicationContext();
      appContext.setColorMode(colorMode);
      // Back to following the system: its scheme now, which a pin hid from the callback.
      if (Lingxia.hostColorMode === 'auto' && context.config?.colorMode !== undefined) {
        onHostAppearanceChanged(context.config.colorMode === ConfigurationConstant.ColorMode.COLOR_MODE_DARK);
      }
    } catch (error) {
      LxLog.e(TAG, `setColorMode(${mode}) failed: ${error}`);
    }
  }

  private static observeHostAppearance(appContext: common.ApplicationContext): void {
    if (Lingxia.environmentCallback !== null) {
      return;
    }
    const callback: EnvironmentCallback = {
      onConfigurationUpdated: (config: Configuration): void => {
        onHostLocaleChanged(Lingxia.getPreferredLanguages());
        Lingxia.pushHostRegion();
        // Under a pin the configuration carries the pin; the system's own scheme is unknown.
        if (Lingxia.hostColorMode === 'auto') {
          onHostAppearanceChanged(config.colorMode === ConfigurationConstant.ColorMode.COLOR_MODE_DARK);
        }
      },
      onMemoryLevel: (level: number): void => {
        // Backgrounding already releases idle windows. UI_HIDDEN is not a low-memory warning.
        if (level !== UI_HIDDEN && level >= AbilityConstant.MemoryLevel.MEMORY_LEVEL_LOW) {
          onMemoryPressure();
        }
      }
    };
    Lingxia.environmentCallback = callback;
    appContext.on('environment', callback);
  }

  private static pushHostRegion(): void {
    try {
      const locale = Lingxia.getSystemLocale();
      const timeZone = i18n.getTimeZone().getID();
      const hourCycle = i18n.System.is24HourClock() ? 'h23' : 'h12';
      const firstWeekday = i18n.getCalendar(locale).getFirstDayOfWeek();
      onHostRegionChanged(timeZone, hourCycle, firstWeekday);
    } catch (error) {
      LxLog.w(TAG, `pushHostRegion failed: ${error}`);
    }
  }

  private static observeHostRegion(): void {
    Lingxia.pushHostRegion();
    if (Lingxia.regionSubscriber !== null) {
      return;
    }
    const subscribeInfo: commonEventManager.CommonEventSubscribeInfo = {
      events: [
        commonEventManager.Support.COMMON_EVENT_TIMEZONE_CHANGED,
        commonEventManager.Support.COMMON_EVENT_TIME_CHANGED,
        commonEventManager.Support.COMMON_EVENT_LOCALE_CHANGED,
      ],
    };
    commonEventManager.createSubscriber(subscribeInfo, (err: BusinessError, subscriber: commonEventManager.CommonEventSubscriber) => {
      if (err || !subscriber) {
        LxLog.w(TAG, `observeHostRegion createSubscriber failed: ${err?.message ?? err}`);
        return;
      }
      Lingxia.regionSubscriber = subscriber;
      commonEventManager.subscribe(subscriber, (subErr: BusinessError, data: commonEventManager.CommonEventData) => {
        if (subErr) {
          return;
        }
        if (data?.event === commonEventManager.Support.COMMON_EVENT_LOCALE_CHANGED) {
          onHostLocaleChanged(Lingxia.getPreferredLanguages());
        }
        Lingxia.pushHostRegion();
      });
    });
  }

  /**
   * Process-level foreground for `lingxia::app::is_foreground`: the
   * application state, not one ability's onForeground/onBackground.
   */
  private static observeHostForeground(appContext: common.ApplicationContext): void {
    if (Lingxia.applicationStateCallback !== null) {
      return;
    }
    const callback: ApplicationStateChangeCallback = {
      onApplicationForeground: (): void => {
        Lingxia.inForeground = true;
        onHostForegroundChanged(true, 0);
      },
      onApplicationBackground: (): void => {
        Lingxia.inForeground = false;
        onHostForegroundChanged(false, Lingxia.beginBackgroundGrace());
      }
    };
    Lingxia.applicationStateCallback = callback;
    appContext.on('applicationStateChange', callback);
  }

  /**
   * A transient task so Rust's `watch_foreground` callbacks run before the
   * process is suspended. Rust hands the token back through
   * `endBackgroundGrace` once they have all returned. 0 means none was granted.
   */
  private static beginBackgroundGrace(): number {
    Lingxia.lastGraceToken += 1;
    const token = Lingxia.lastGraceToken;
    try {
      const info = backgroundTaskManager.requestSuspendDelay('LingXia foreground callbacks', (): void => {
        Lingxia.endBackgroundGrace(token);
      });
      Lingxia.backgroundGrace.set(token, info.requestId);
      return token;
    } catch (error) {
      const e = error as BusinessError;
      LxLog.w(TAG, `requestSuspendDelay failed: code=${e.code} msg=${e.message}`);
      return 0;
    }
  }

  /** Ends the delay once, whether Rust or the expiry callback gets here first. */
  public static endBackgroundGrace(token: number): void {
    const requestId = Lingxia.backgroundGrace.get(token);
    if (requestId === undefined) {
      return;
    }
    Lingxia.backgroundGrace.delete(token);
    try {
      backgroundTaskManager.cancelSuspendDelay(requestId);
    } catch (error) {
      const e = error as BusinessError;
      LxLog.w(TAG, `cancelSuspendDelay failed: code=${e.code} msg=${e.message}`);
    }
  }

  /** The user's preferred languages, `,`-joined, the system locale first. */
  private static getPreferredLanguages(): string {
    const first = Lingxia.getSystemLocale();
    const systemLanguage = i18n.System.getSystemLanguage();
    const rest = i18n.System.getPreferredLanguageList()
      .filter((tag: string): boolean => tag !== systemLanguage && tag !== first);
    return [first, ...rest].join(',');
  }

  private static getSystemLocale(): string {
    const systemLanguage = i18n.System.getSystemLanguage();
    const systemRegion = i18n.System.getSystemRegion();
    // Keep script and variant subtags reported by HarmonyOS; stripping them
    // changes the meaning of locales such as zh-Hans and sr-Latn.
    const normalizedLanguage = systemLanguage.replace('_', '-');
    if (systemRegion.length === 0) {
      return normalizedLanguage;
    }
    const subtags = normalizedLanguage.split('-');
    const hasRegion = subtags.some((subtag: string, index: number): boolean =>
      index > 0 && (subtag.length === 2 || (subtag.length === 3 && !Number.isNaN(Number(subtag))))
    );
    return hasRegion ? normalizedLanguage : `${normalizedLanguage}-${systemRegion}`;
  }

  /**
   * Apply the per-page preferred orientation to the host window. Window/display
   * state is host-scope; the page path that drives the choice comes from the
   * active LxApp.
   */
  public static updateOrientationUI(appId: string, pathOverride?: string, displayChanged: boolean = false): boolean {
    if (!Lingxia.windowStage) {
      hilog.warn(DOMAIN, TAG, `updateOrientationUI skipped: windowStage unavailable (${appId})`);
      return false;
    }

    let path: string;
    try {
      // A delayed page show or a video going inline can arrive after another app took over.
      const current: CurrentLxApp = getCurrentLxapp();
      if (!current || current.appid !== appId) {
        return true;
      }
      path = pathOverride || current.path;
    } catch (error) {
      hilog.warn(DOMAIN, TAG, `updateOrientationUI getCurrentLxapp failed: ${error}`);
      return false;
    }

    const orientation: number = getPageOrientation(appId, path);
    let targetOrientation: window.Orientation = Lingxia.hostOrientation();
    if (orientation === 1 || orientation === 3) {
      targetOrientation = window.Orientation.PORTRAIT;
    } else if (orientation === 2 || orientation === 4) {
      targetOrientation = window.Orientation.LANDSCAPE;
    }

    try {
      const mainWindow = Lingxia.windowStage.getMainWindowSync();
      if (!mainWindow) {
        hilog.warn(DOMAIN, TAG, `updateOrientationUI skipped: mainWindow unavailable (${appId})`);
        return false;
      }
      // An overlay frees the window on its own, so a lock asked for again is applied again.
      const free: window.Orientation = Lingxia.hostOrientation();
      if ((displayChanged || (!pathOverride && targetOrientation === free)) && Lingxia.releaseListener === null &&
        targetOrientation === (Lingxia.appliedOrientation ?? free)) {
        return true;
      }
      if (displayChanged) {
        // A fold releases the lock directly. The old shape belonged to another display.
        Lingxia.freeShape = null;
      }
      Lingxia.applyOrientation(mainWindow, targetOrientation);
      return true;
    } catch (error) {
      LxLog.e(TAG, `updateOrientationUI failed: ${error}`);
      return false;
    }
  }

  // A lifted force first turns the window back to the shape it had, since releasing alone leaves a flat phone where the force put it.
  private static applyOrientation(mainWindow: window.Window, target: window.Orientation): void {
    const free: window.Orientation = Lingxia.hostOrientation();
    const wasFree: boolean = (Lingxia.appliedOrientation ?? free) === free;
    if (target !== free) {
      const returning: boolean = Lingxia.releaseListener !== null;
      Lingxia.stopRelease(mainWindow);
      if (wasFree && !returning) {
        Lingxia.freeShape = Lingxia.windowShape(mainWindow);
      }
      Lingxia.setOrientation(mainWindow, target);
      return;
    }
    if (Lingxia.releaseListener !== null) {
      return;
    }
    const recorded: window.Orientation | null = Lingxia.freeShape;
    Lingxia.freeShape = null;
    if (wasFree || recorded === null || Lingxia.windowShape(mainWindow) === recorded) {
      Lingxia.setOrientation(mainWindow, free);
      return;
    }
    const listener = (size: window.Size): void => {
      const shape = size.width > size.height ? window.Orientation.LANDSCAPE : window.Orientation.PORTRAIT;
      if (shape === recorded) {
        Lingxia.release(mainWindow);
      }
    };
    Lingxia.releaseListener = listener;
    mainWindow.on('windowSizeChange', listener);
    Lingxia.releaseTimer = setTimeout(() => Lingxia.release(mainWindow), 1500);
    Lingxia.setOrientation(mainWindow, recorded);
  }

  private static release(mainWindow: window.Window): void {
    Lingxia.stopRelease(mainWindow);
    Lingxia.setOrientation(mainWindow, Lingxia.hostOrientation());
  }

  private static stopRelease(mainWindow: window.Window): void {
    if (Lingxia.releaseListener !== null) {
      try {
        mainWindow.off('windowSizeChange', Lingxia.releaseListener);
      } catch (error) {
        hilog.warn(DOMAIN, TAG, `orientation listener off failed: ${error}`);
      }
      Lingxia.releaseListener = null;
    }
    if (Lingxia.releaseTimer !== -1) {
      clearTimeout(Lingxia.releaseTimer);
      Lingxia.releaseTimer = -1;
    }
  }

  /** What the host's module declares for its ability: where a page without its own lands. */
  public static hostOrientation(): window.Orientation {
    if (Lingxia.declaredOrientation === null) {
      Lingxia.declaredOrientation = Lingxia.windowOrientation(Lingxia.context?.abilityInfo.orientation);
    }
    return Lingxia.declaredOrientation;
  }

  private static windowOrientation(declared?: bundleManager.DisplayOrientation): window.Orientation {
    switch (declared) {
      case bundleManager.DisplayOrientation.PORTRAIT: return window.Orientation.PORTRAIT;
      case bundleManager.DisplayOrientation.LANDSCAPE: return window.Orientation.LANDSCAPE;
      case bundleManager.DisplayOrientation.PORTRAIT_INVERTED: return window.Orientation.PORTRAIT_INVERTED;
      case bundleManager.DisplayOrientation.LANDSCAPE_INVERTED: return window.Orientation.LANDSCAPE_INVERTED;
      case bundleManager.DisplayOrientation.AUTO_ROTATION: return window.Orientation.AUTO_ROTATION;
      case bundleManager.DisplayOrientation.AUTO_ROTATION_PORTRAIT: return window.Orientation.AUTO_ROTATION_PORTRAIT;
      case bundleManager.DisplayOrientation.AUTO_ROTATION_LANDSCAPE: return window.Orientation.AUTO_ROTATION_LANDSCAPE;
      case bundleManager.DisplayOrientation.AUTO_ROTATION_RESTRICTED: return window.Orientation.AUTO_ROTATION_RESTRICTED;
      case bundleManager.DisplayOrientation.AUTO_ROTATION_PORTRAIT_RESTRICTED:
        return window.Orientation.AUTO_ROTATION_PORTRAIT_RESTRICTED;
      case bundleManager.DisplayOrientation.AUTO_ROTATION_LANDSCAPE_RESTRICTED:
        return window.Orientation.AUTO_ROTATION_LANDSCAPE_RESTRICTED;
      case bundleManager.DisplayOrientation.LOCKED: return window.Orientation.LOCKED;
      default: return window.Orientation.UNSPECIFIED;
    }
  }

  private static windowShape(mainWindow: window.Window): window.Orientation {
    const rect = mainWindow.getWindowProperties().windowRect;
    return rect.width > rect.height ? window.Orientation.LANDSCAPE : window.Orientation.PORTRAIT;
  }

  private static setOrientation(mainWindow: window.Window, orientation: window.Orientation): void {
    Lingxia.appliedOrientation = orientation;
    mainWindow.setPreferredOrientation(orientation)
      .catch((error: Error) => {
        const message: string = error?.message ?? String(error);
        LxLog.e(TAG, `updateOrientationUI failed: ${message}`);
      });
  }

  /**
   * Launch external URL with the system default application.
   * @param url The URL to open
   */
  public static launchWithUrl(url: string): void {
    if (!Lingxia.context) {
      LxLog.e(TAG, 'Context not available for launching a URL');
      return;
    }

    Lingxia.context.openLink(url)
      .then(() => {
        hilog.info(DOMAIN, TAG, 'Successfully launched a URL');
      })
      .catch(() => {
        LxLog.e(TAG, `Failed to launch a URL: ${loggableUrl(url)}`);
      });
  }

  /**
   * `lx.openExternal`: answers `callbackId` once the system has opened `url`, or with
   * business code 1006 when no app on this device opens it.
   */
  public static openExternal(url: string, callbackId: string): boolean {
    if (!Lingxia.context) {
      onCallback(callbackId, false, '1000');
      return false;
    }
    Lingxia.context.openLink(url)
      .then(() => {
        onCallback(callbackId, true, '');
      })
      .catch((err: BusinessError) => {
        // 16000019: no ability matches the link.
        const noApp = err?.code === 16000019;
        LxLog.e(TAG, `openExternal failed: code=${err?.code ?? '?'}`);
        onCallback(callbackId, false, noApp ? '1006' : '1000');
      });
    return true;
  }

  /**
   * Hands an inbound https URL to the runtime. Drop the call to take inbound
   * links over natively.
   * @param url The full URL as the system delivered it
   */
  public static handleAppLink(url: string): void {
    try {
      // Call native layer to handle the applink
      const result: number = onApplinkReceived(url);
      hilog.info(DOMAIN, TAG, `AppLink processed with result: ${result}`);
    } catch (error) {
      LxLog.e(TAG, `Error processing AppLink: ${loggableUrl(url)}`);
    }
  }

  /**
   * Opens what a local-notification tap was carrying, on cold start and on
   * re-entry alike. Not gated by App Link delivery: the token is the SDK's
   * own, never an inbound link, and it never reaches the App Link parser.
   * @param want The Want the system delivered for the tap
   */
  public static handleNotificationWant(want: Want): void {
    try {
      if (!want) { return; }
      const token: string = Lingxia.notificationTokenFrom(want);
      if (!token) { return; }
      if (LxApp.getInstance().getHomeAppId() === null) {
        Lingxia.pendingNotificationWant = want;
        return;
      }
      const result: number = onNotificationActivated(token);
      hilog.info(DOMAIN, TAG, `Notification activation processed with result: ${result}`);
    } catch (e) {
      const err: Error = e as Error;
      LxLog.e(TAG, `handleNotificationWant error: ${JSON.stringify(err)}`);
    }
  }

  private static flushPendingNotificationWant(): void {
    const pending = Lingxia.pendingNotificationWant;
    Lingxia.pendingNotificationWant = null;
    if (pending) {
      Lingxia.handleNotificationWant(pending);
    }
  }

  /**
   * A reminder's WantAgent does not always preserve `parameters`, so the token
   * also rides the activation envelope on the `uri`. It is not https and never
   * reaches the App Link parser, so it needs no configured product host.
   */
  private static notificationTokenFrom(want: Want): string {
    const parameters = want.parameters as Record<string, Object> | undefined;
    const carried = parameters?.[Lingxia.NOTIFICATION_TOKEN_KEY];
    if (typeof carried === 'string' && carried.length > 0) {
      return carried;
    }
    const uri = want.uri;
    if (typeof uri === 'string' && uri.startsWith(Lingxia.ACTIVATION_ENVELOPE)) {
      return uri.substring(Lingxia.ACTIVATION_ENVELOPE.length);
    }
    return '';
  }

  /** Deliver before requesting home so the runtime can reserve the first open. */
  public static openLaunchLink(): void {
    const url: string | null = Lingxia.pendingLaunchLink;
    Lingxia.pendingLaunchLink = null;
    if (!url) {
      return;
    }
    try {
      onApplinkReceived(url);
    } catch (error) {
      LxLog.e(TAG, `Error processing launch AppLink: ${loggableUrl(url)}`);
    }
  }

  /**
   * Handle Want from UIAbility - call this in your UIAbility onCreate/onNewWant methods.
   * This provides a simple one-line integration for applink handling.
   * @param want The Want object containing the applink URI
   */
  public static handleWant(want: Want): void {
    try {
      if (!want) { return; }
      if (DevPairingManager.handleWant(want)) {
        return;
      }
      if (want.uri && typeof want.uri === 'string' && want.uri.startsWith('https://')) {
        if (LxApp.getInstance().getHomeAppId() === null) {
          Lingxia.pendingLaunchLink = want.uri;
          return;
        }
        Lingxia.handleAppLink(want.uri);
        return;
      }
    } catch (e) {
      const err: Error = e as Error;
      LxLog.e(TAG, `handleWant error: ${JSON.stringify(err)}`);
    }
  }
}
