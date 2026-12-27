import { hilog } from '@kit.PerformanceAnalysisKit';
import { LxLog } from '../app/LxLog';
import { webview } from '@kit.ArkWeb';
import { display, KeyboardAvoidMode, window } from '@kit.ArkUI';
import { common, ConfigurationConstant } from '@kit.AbilityKit';
import { LxApp } from './LxApp';
import { Lingxia } from '../app/Lingxia';
import { localizedString } from '../app/DisplayLanguageResources';
import { BLANK_PAGE, WebFirstPages } from './WebFirstPage';
import { hasPaintedDocument } from './WebGround';
import { AdmittedDialog, admitWebViewDialog, WebJsDialogHost, WebJsDialogs } from './WebJsDialogs';
import { webViewAnswers, WebPermissions } from './WebPermissions';
import { showWebTargetMenu } from './WebTargetMenu';
import { requestWebFileChooser } from './WebFileChooserBridge';
import { StatusBarArbiter } from './StatusBarArbiter';
import { HostPalette } from './HostRole';
import {
  exitWebFullscreen,
  isEphemeralDataMode,
  handleWebViewDownloadStart,
  handleWebViewLoadError,
  WebViewManager,
  notifyWebViewControllerAttached,
  registerFullScreenExitHandler,
  WebViewInfo
} from './WebViewBridge';
import { cookieFor, loggableUrl, stepBackPastErrors } from './WebViewCore';
import {
  resolveBrowserNavigationPolicy,
  type BrowserNavigationPolicyResponse
} from './BrowserNavigationPolicy';
import {
	  browserTabActivate,
	  browserTabClose,
	  browserTabIsAside,
	  browserTabNavigate,
	  browserTabReload,
	  browserCopyImage,
	  browserUrlIsHidden as nativeBrowserUrlIsHidden,
	  browserSystemPagesEnabled,
	  getBuiltinBrowserAppId,
	  openBrowserSystemPage,
	  getLxappSessionId,
	  notifyWebViewState,
	  openAsideBrowserTab,
	  openBrowserTab,
	  openUserNewBrowserTab,
	  browserTabAtStart,
	  browserTabFailedUrl,
	  browserTabFailedUrls,
	  browserTakeStartFocus,
	  browserAddressBarFocused,
	  createBrowserStartPage,
	  browserStartPageTitle,
	  browserStartPageAlive,
	  browserSubmitAddress,
	  notifyPageInstanceMounted,
	  notifyPageInstanceVisible,
	  notifyPageInstanceHidden,
	  disposePageInstance,
	  gpuPagesReturnFocus
	} from 'liblingxia.so';
import { GpuOverlays } from '../view/GpuOverlays';
import { GpuPage } from '../view/GpuPage';
import { GpuPageModel, GpuPages } from '../view/GpuPages';
import { hideKeyboard } from '../view/SoftKeyboard';

const DOMAIN = 0x0000;
const TAG = 'LingXia.Browser';
const ATTACH_RETRY_DELAY_MS = 100;
const ATTACH_MAX_RETRIES = 8;
const KEYBOARD_MONITOR_INTERVAL_MS = 80;

const NEW_TAB_URL = 'about:blank';
const START_PAGE_ID = 'lx-browser-start-page';
const START_FOCUS_RETRY_MS = 50;
const START_FOCUS_MAX_TRIES = 10;

/** The web UI's start page, shown over the active tab while it is at its start. */
interface StartPageInfo {
  appId: string;
  pageInstanceId: string;
  webTag: string;
}

interface BrowserUrlDisplay {
  text: string;
  iconPath: Resource;
  iconColor: string;
  iconVisible: boolean;
}

/** Chrome colors. */
interface BrowserChromeColors {
  canvas: string;
  bar: string;
  divider: string;
  pill: string;
  icon: string;
  secondaryIcon: string;
  disabledIcon: string;
  text: string;
  placeholder: string;
  warning: string;
  surface: string;
  hairline: string;
  stroke: string;
  title: string;
  inactiveTitle: string;
  scrim: string;
}

const PALETTE: HostPalette<BrowserChromeColors> = new HostPalette<BrowserChromeColors>({
  canvas: '#FFFFFF',
  bar: '#F5F5F7',
  divider: '#E0E0E0',
  pill: '#F0F0F0',
  icon: '#333333',
  secondaryIcon: '#666666',
  disabledIcon: '#CCCCCC',
  text: '#333333',
  placeholder: '#999999',
  warning: '#A15C00',
  surface: '#FFFFFF',
  hairline: '#11000000',
  stroke: '#14000000',
  title: '#1A1A1A',
  inactiveTitle: '#4D4D4D',
  scrim: '#66000000',
}, {
  canvas: '#1C1C1E',
  bar: '#242426',
  divider: '#3A3A3C',
  pill: '#3A3A3C',
  icon: '#E5E5E7',
  secondaryIcon: '#A1A1AA',
  disabledIcon: '#5A5A5E',
  text: '#F2F2F7',
  placeholder: '#8E8E93',
  warning: '#FF9F43',
  surface: '#2C2C2E',
  hairline: '#1FFFFFFF',
  stroke: '#1FFFFFFF',
  title: '#F2F2F7',
  inactiveTitle: '#C7C7CC',
  scrim: '#A6000000',
}, (role: (name: string) => string): BrowserChromeColors => {
  return {
    canvas: role('canvas'),
    bar: role('surface'),
    divider: role('line'),
    pill: role('surface-sunken'),
    icon: role('text'),
    secondaryIcon: role('text-muted'),
    disabledIcon: role('text-faint'),
    text: role('text'),
    placeholder: role('text-muted'),
    warning: role('warning-mark'),
    surface: role('surface-overlay'),
    hairline: role('line-on-overlay'),
    stroke: role('line-on-overlay'),
    title: role('text'),
    inactiveTitle: role('text-muted'),
    scrim: role('scrim'),
  };
});

interface DisplayMetrics {
  heightVp: number;
  density: number;
}

/**
 * A new/blank tab carries no address the user should edit: it reads as an empty
 * start page.
 */
function browserUrlIsHidden(rawUrl: string): boolean {
  const raw = String(rawUrl ?? '');
  try {
    return nativeBrowserUrlIsHidden(raw);
  } catch (error) {
    hilog.warn(DOMAIN, TAG, `browserUrlIsHidden native call failed: ${error}`);
  }
  const trimmed = raw.trim().toLowerCase();
  return !trimmed
    || trimmed.startsWith('lx:')
    || trimmed.startsWith('data:')
    || trimmed.startsWith('javascript:')
    || trimmed.startsWith('blob:')
    || trimmed === 'about:blank';
}

function browserUrlDisplay(rawUrl: string): BrowserUrlDisplay {
  const trimmed = String(rawUrl ?? '').trim();
  if (!trimmed || browserUrlIsHidden(trimmed)) {
    return {
      text: '',
      iconPath: $rawfile('icons/icon_lock.svg'),
      iconColor: '#666666',
      iconVisible: false,
    };
  }
  const fallback: BrowserUrlDisplay = {
    text: 'Web page',
    iconPath: $rawfile('icons/icon_warning.svg'),
    iconColor: '#A15C00',
    iconVisible: true,
  };
  const schemeEnd = trimmed.indexOf(':');
  if (schemeEnd <= 0) {
    return fallback;
  }
  const scheme = trimmed.substring(0, schemeEnd).toLowerCase();
  if (scheme === 'http' || scheme === 'https') {
    const rest = trimmed.substring(schemeEnd + 1);
    if (!rest.startsWith('//')) {
      return fallback;
    }
    const authority = rest.substring(2).split(/[/?#]/)[0] ?? '';
    const hostPort = authority.split('@').pop() ?? authority;
    const host = hostPort.startsWith('[')
      ? (hostPort.split(']')[0] + ']')
      : hostPort.split(':')[0];
    if (!host) {
      return fallback;
    }
    if (scheme === 'http') {
      return {
        text: host,
        iconPath: $rawfile('icons/icon_warning.svg'),
        iconColor: '#A15C00',
        iconVisible: true,
      };
    }
    // Secure is the norm — no padlock (misread as "locked"); only insecure
    // pages get an icon.
    return {
      text: host,
      iconPath: $rawfile('icons/icon_lock.svg'),
      iconColor: '#666666',
      iconVisible: false,
    };
  }
  return fallback;
}

/**
 * Resolve a typed address: a full http(s)/lingxia URL loads as-is, a bare domain
 * gets https. Free-text search belongs to a configurable search provider or
 * the start page, not a hardcoded native fallback.
 * Returns the URL to navigate to, or '' when the input is not a navigable URL.
 */
/** What the core made of a submitted address. */
class AddressSubmit {
  action: string = '';
  url?: string;
}

function resolveAddressInput(input: string): string {
  const trimmed = String(input ?? '').trim();
  if (!trimmed) {
    return '';
  }
  const schemeEnd = trimmed.indexOf(':');
  if (schemeEnd > 0) {
    const scheme = trimmed.substring(0, schemeEnd).toLowerCase();
    if (scheme === 'http' || scheme === 'https' || scheme === 'lingxia') {
      return trimmed;
    }
  }
  if (trimmed.indexOf(' ') < 0 && trimmed.indexOf('.') >= 0) {
    return `https://${trimmed}`;
  }
  return '';
}

/**
 * Browser tab manager - owns the ordered set of open browser tabs and the
 * active tab. Switching tabs swaps the displayed managed webview in place
 * instead of opening another browser surface.
 */
export class LxAppBrowserManager {
  private static showing: boolean = false;
  private static openTabIds: Array<string> = [];
  private static activeTabId: string = '';
  private static initialUrls: Map<string, string> = new Map();
  private static listeners: Set<() => void> = new Set();
  // The built-in browser app's resolved scheme (the product's); null until
  // the runtime first applies it.
  private static appearanceDark: boolean | null = null;

  /** An lxapp's scheme was applied; the browser follows its own built-in app. */
  public static applyAppearance(appId: string, dark: boolean): void {
    let browserAppId = '';
    try {
      browserAppId = String(getBuiltinBrowserAppId() ?? '').trim();
    } catch (error) {
      hilog.warn(DOMAIN, TAG, `applyAppearance: getBuiltinBrowserAppId threw: ${error}`);
    }
    if (appId === browserAppId && LxAppBrowserManager.appearanceDark !== dark) {
      LxAppBrowserManager.appearanceDark = dark;
      LxAppBrowserManager.notifyListeners();
    }
  }

  public static resolvedAppearanceDark(hostDark: boolean): boolean {
    return LxAppBrowserManager.appearanceDark ?? hostDark;
  }

  /**
   * Show the browser displaying `tabId`. Registers + activates the tab, then
   * shows the browser (or swaps the displayed tab if already shown).
   */
  public static show(tabId: string, initialUrl: string = ''): boolean {
    const normalizedTabId = String(tabId ?? '').trim();
    if (!normalizedTabId) {
      LxLog.e(TAG, 'show failed: empty tabId');
      return false;
    }

    LxAppBrowserManager.register(normalizedTabId);
    const trimmedInitial = String(initialUrl ?? '').trim();
    if (trimmedInitial && !LxAppBrowserManager.initialUrls.has(normalizedTabId)) {
      LxAppBrowserManager.initialUrls.set(normalizedTabId, trimmedInitial);
    }

    LxAppBrowserManager.activeTabId = normalizedTabId;
    LxAppBrowserManager.showing = true;
    LxAppBrowserManager.markActive(normalizedTabId);
    LxAppBrowserManager.notifyListeners();
    return true;
  }

  /**
   * Open a fresh built-in start-page tab and switch to it.
   */
  public static openNewTab(): boolean {
    const activeTabId = LxAppBrowserManager.activeTabId;
    if (activeTabId) {
      try {
        if (browserTabIsAside(activeTabId)) {
          return false;
        }
      } catch (error) {
        LxLog.e(TAG, `openNewTab failed: browserTabIsAside threw: ${error}`);
        return false;
      }
    }
    let appId = '';
    try {
      appId = String(LxApp.getInstance().getHomeAppId() ?? '').trim();
    } catch (error) {
      LxLog.e(TAG, `openNewTab failed: getHomeAppId threw: ${error}`);
      return false;
    }
    if (!appId) {
      LxLog.e(TAG, 'openNewTab failed: no home app id');
      return false;
    }

    const sessionId = Number(getLxappSessionId(appId));
    if (!Number.isFinite(sessionId) || sessionId <= 0) {
      LxLog.e(TAG, 'openNewTab failed: no session for host app');
      return false;
    }

    let newTabId: string | null = null;
    try {
      newTabId = openUserNewBrowserTab(appId, Math.trunc(sessionId));
    } catch (error) {
      LxLog.e(TAG, `openNewTab failed: openUserNewBrowserTab threw: ${error}`);
      return false;
    }
    if (!newTabId || newTabId.trim().length === 0) {
      LxLog.e(TAG, 'openNewTab failed: runtime returned no tab id');
      return false;
    }

    return LxAppBrowserManager.show(newTabId, NEW_TAB_URL);
  }

  /**
   * Make an already-open tab the active, displayed one.
   */
  public static activate(tabId: string): void {
    const normalizedTabId = String(tabId ?? '').trim();
    if (!LxAppBrowserManager.openTabIds.includes(normalizedTabId) ||
      LxAppBrowserManager.tabIsAside(normalizedTabId) !== LxAppBrowserManager.activeTabIsAside()) {
      return;
    }
    LxAppBrowserManager.activeTabId = normalizedTabId;
    LxAppBrowserManager.markActive(normalizedTabId);
    LxAppBrowserManager.notifyListeners();
  }

  public static hasTab(tabId: string): boolean {
    return LxAppBrowserManager.openTabIds.includes(String(tabId ?? '').trim());
  }

  /**
   * Close a tab and select a neighbor in its group; hide when that group is
   * empty.
   */
  public static closeTab(tabId: string): void {
    const normalizedTabId = String(tabId ?? '').trim();
    const index = LxAppBrowserManager.openTabIds.indexOf(normalizedTabId);
    if (index < 0) {
      return;
    }
    const closingAside = LxAppBrowserManager.tabIsAside(normalizedTabId);
    const groupIndex = LxAppBrowserManager.tabIdsForMode(closingAside).indexOf(normalizedTabId);

    LxAppBrowserManager.closeRuntimeTab(normalizedTabId);
    LxAppBrowserManager.openTabIds.splice(index, 1);
    LxAppBrowserManager.initialUrls.delete(normalizedTabId);

    const wasActive = LxAppBrowserManager.activeTabId === normalizedTabId;
    if (!wasActive) {
      LxAppBrowserManager.notifyListeners();
      return;
    }

    const remaining = LxAppBrowserManager.tabIdsForMode(closingAside);
    if (remaining.length === 0) {
      LxAppBrowserManager.activeTabId = '';
      LxAppBrowserManager.showing = false;
      LxAppBrowserManager.notifyListeners();
      return;
    }

    const neighborIndex = Math.min(Math.max(groupIndex, 0), remaining.length - 1);
    const neighbor = remaining[neighborIndex];
    LxAppBrowserManager.activeTabId = neighbor;
    LxAppBrowserManager.markActive(neighbor);
    LxAppBrowserManager.notifyListeners();
  }

  /**
   * Navigate the active tab to a URL through the browser runtime.
   */
  public static navigateActiveTab(url: string): boolean {
    const tabId = LxAppBrowserManager.activeTabId;
    const target = String(url ?? '').trim();
    if (!tabId || !target) {
      return false;
    }
    try {
      return Boolean(browserTabNavigate(tabId, target));
    } catch (error) {
      LxLog.e(TAG, `navigateActiveTab failed for tabId=${tabId}: ${loggableUrl(target)}`);
      return false;
    }
  }

  /**
   * Open one of the browser's system pages (`app.lingxia.browser`).
   */
  public static openSystemPage(page: string): boolean {
    try {
      return Boolean(openBrowserSystemPage(page, ''));
    } catch (error) {
      LxLog.e(TAG, `openSystemPage failed for ${page}: ${error}`);
      return false;
    }
  }

  /** Set by the browser on screen: whether Back did something in it. */
  public static backInside: (() => boolean) | null = null;

  /** Back in the browser: its menus, then the page's history, then the browser itself. */
  public static back(): void {
    if (LxAppBrowserManager.backInside?.() !== true) {
      LxAppBrowserManager.hide();
    }
  }

  public static hide(): void {
    LxAppBrowserManager.showing = false;
    LxAppBrowserManager.notifyListeners();
  }

  public static isShowing(): boolean {
    return LxAppBrowserManager.showing;
  }

  public static getActiveTabId(): string {
    return LxAppBrowserManager.activeTabId;
  }

  public static getOpenTabIds(): Array<string> {
    if (!LxAppBrowserManager.activeTabId) {
      return [];
    }
    return LxAppBrowserManager.tabIdsForMode(LxAppBrowserManager.activeTabIsAside());
  }

  public static getTabCount(): number {
    return LxAppBrowserManager.getOpenTabIds().length;
  }

  public static getInitialUrl(tabId: string): string {
    return LxAppBrowserManager.initialUrls.get(tabId) ?? '';
  }

  public static registerListener(listener: () => void): void {
    LxAppBrowserManager.listeners.add(listener);
  }

  public static unregisterListener(listener: () => void): void {
    LxAppBrowserManager.listeners.delete(listener);
  }

  private static register(tabId: string): void {
    if (!LxAppBrowserManager.openTabIds.includes(tabId)) {
      LxAppBrowserManager.openTabIds.push(tabId);
    }
  }

  private static activeTabIsAside(): boolean {
    return LxAppBrowserManager.activeTabId
      ? LxAppBrowserManager.tabIsAside(LxAppBrowserManager.activeTabId)
      : false;
  }

  private static tabIdsForMode(aside: boolean): Array<string> {
    return LxAppBrowserManager.openTabIds.filter((tabId: string) =>
      LxAppBrowserManager.tabIsAside(tabId) === aside);
  }

  private static tabIsAside(tabId: string): boolean {
    try {
      return Boolean(browserTabIsAside(tabId));
    } catch (error) {
      LxLog.e(TAG, `browserTabIsAside failed for tabId=${tabId}: ${error}`);
      return false;
    }
  }

  private static markActive(tabId: string): void {
    try {
      browserTabActivate(tabId);
    } catch (error) {
      hilog.warn(DOMAIN, TAG, `browserTabActivate failed for tabId=${tabId}: ${error}`);
    }
  }

  private static notifyListeners(): void {
    LxAppBrowserManager.listeners.forEach((listener: () => void) => {
      try {
        listener();
      } catch (error) {
        LxLog.e(TAG, `Listener error: ${error}`);
      }
    });
  }

  private static closeRuntimeTab(tabId: string): void {
    if (!tabId) {
      return;
    }
    try {
      const closed: boolean = Boolean(browserTabClose(tabId));
      if (!closed) {
        hilog.warn(DOMAIN, TAG, `browserTabClose returned false for tabId=${tabId}`);
      }
    } catch (error) {
      LxLog.e(TAG, `browserTabClose failed for tabId=${tabId}: ${error}`);
    }
  }

}

interface BrowserTabRow {
  tabId: string;
  label: string;
  isActive: boolean;
}

/**
 * A live, displayable browser tab: its id plus the runtime-managed webview
 * controller and webtag that back it. Each entry renders its own `Web`
 * component; only the active entry is visible. Keeping every tab's `Web`
 * mounted (just hidden) preserves its page the way iOS keeps each tab's
 * WKWebView alive and only re-parents the active one.
 */
interface BrowserTabEntry {
  tabId: string;
  controller: webview.WebviewController;
  webTag: string;
  nativeGeneration: string;
}

/**
 * In-app browser component.
 *
 * Self uses an address row above its actions. Aside uses one action row without
 * address editing, user tab creation, or overflow actions.
 */
@Component
export struct LxAppBrowser {
  @StorageProp('lxDisplayLanguage') languageRevision: number = 0;
  @State @Watch('coverNotices') private isVisible: boolean = false;
  // The displayable tabs (one mounted `Web` each); only the active one shows.
  @State private tabEntries: Array<BrowserTabEntry> = [];
  @State private activeTabId: string = '';
  @State private visibleTabId: string = '';
  /** The tabs, by `entryKey`, a web document has painted in: what it leaves unpainted is white. */
  @State private tabsOnWhite: Array<string> = [];
  @State private url: string = '';
  @State private addressText: string = '';
  @State private addressEditing: boolean = false;
  @State private canGoBack: boolean = false;
  @State private canGoForward: boolean = false;
  // Aside chrome removes the address and actions that create user-managed tabs.
  @State private isAsideActive: boolean = false;
  // Chrome-style history intervention: until the user interacts with a tab
  // (page touch or address navigation), auto-created history (SPA pushState
  // redirects) must not light back/forward.
  private interactedTabIds: Set<string> = new Set();
  @State private bottomSafeAreaHeight: number = 0;
  @State private topSafeAreaHeight: number = 0;
  @State private addressIconPath: Resource = $rawfile('icons/icon_lock.svg');
  @State private addressIconColor: string = '#666666';
  @State private addressIconVisible: boolean = false;
  @State private tabCount: number = 0;
	  @State private showTabSwitcher: boolean = false;
	  @State private showOverflowMenu: boolean = false;
  // Downloads and Settings are the browser's system pages; a host without them has no menu.
  @State private systemPages: boolean = false;
	  @State private tabRows: Array<BrowserTabRow> = [];
  @State private keyboardOffsetVp: number = 0;
  @State private appearanceDark: boolean = false;
  @StorageProp('lxHostRoles') private hostRoles: number = 0;
  /** The start page's GPU page while the active tab is at its start. */
  @State private startGpuPage: GpuPageModel | undefined = undefined;
  @State private startShown: boolean = false;
  private startInfo: StartPageInfo | null = null;
  private startMounted: boolean = false;
  /** None is declared, or making one failed during this showing: the tab shows its blank Web. */
  private startUnavailable: boolean = false;
  /** The window's keyboard avoidance from before the browser showed; null while hidden. */
  private avoidBefore: KeyboardAvoidMode | null = null;
  /** Words went to the web UI: the field keeps them until the tab's address changes. */
  private searchedWords: boolean = false;
  private startCreated = (page: GpuPageModel): void => {
    if (page.webTag === this.startInfo?.webTag) this.applyStartPresentation();
  };

	  private listener: (() => void) | null = null;
	  private attachRetryTimerId: number | null = null;
	  private attachRetryCount: number = 0;
	  // Webtags whose `Web` component has already acked attachment to the runtime.
	  private ackedWebTags: Set<string> = new Set();
  private pageEpochs: Map<string, string> = new Map();
  private firstPages: WebFirstPages = new WebFirstPages();
  /** The web tag of the tab whose page has the whole screen; empty without one. */
  @State @Watch('coverNotices') private fullScreenTag: string = '';
  /** What the bar covers at the window's bottom, px, as last laid out. */
  private barCover: number = 0;
  /** Only the tab on screen asks: a question of another would seem to be this one's. */
  private jsDialogs: WebJsDialogs = new WebJsDialogs((webTag: string, frameUrl: string): AdmittedDialog | null => {
    const entry = this.tabEntries.find((tab: BrowserTabEntry) => tab.webTag === webTag);
    // A first page can ask before its load has taken the start page away.
    this.applyStartPresentation();
    return entry !== undefined && this.onScreen(entry) ? admitWebViewDialog(webTag, entry.controller, frameUrl) : null;
  });
  private permissions: WebPermissions = new WebPermissions(
    this.jsDialogs,
    (key: string) => localizedString(getContext(this).resourceManager, key),
    webViewAnswers((webTag: string) =>
      this.tabEntries.find((tab: BrowserTabEntry) => tab.webTag === webTag)?.nativeGeneration ?? '')
  );
  private keyboardMonitorTimer: number | null = null;
  private keyboardMonitorActive: boolean = false;
  private keyboardWindow: window.Window | null = null;

  aboutToAppear() {
    LxAppBrowserManager.backInside = () => this.backInside();
    this.listener = () => {
      const visible = LxAppBrowserManager.isShowing();
      const shown = visible && !this.isVisible;
      const closed = !visible && this.isVisible;
      this.isVisible = visible;
      if (shown) {
        hideKeyboard();
      }
      if (closed) {
        gpuPagesReturnFocus();
      }
      if (shown && this.avoidBefore === null) {
        // The start page is full height: lifting it would push its field off screen.
        const context = this.getUIContext();
        this.avoidBefore = context.getKeyboardAvoidMode();
        context.setKeyboardAvoidMode(KeyboardAvoidMode.RESIZE);
      }
      if (!visible && this.avoidBefore !== null) {
        this.getUIContext().setKeyboardAvoidMode(this.avoidBefore);
        this.avoidBefore = null;
      }
      if (shown) {
        // The host's configuration is not read yet when this view is made.
        this.systemPages = Boolean(browserSystemPagesEnabled());
        // A start page that could not be made is retried once per showing, and made before
        // the first New Tab so it opens drawn.
        this.startUnavailable = false;
        this.liveStartPage();
      }
      this.tabCount = LxAppBrowserManager.getTabCount();
      this.syncAppearance();
      if (!visible) {
        this.jsDialogs.dismiss();
        this.leaveFullScreen();
        this.clearAttachRetryTimer();
        // Hiding the shell must retain each live Web component. Detaching it
        // discards ArkWeb's document while Rust still owns the browser tab.
        this.showTabSwitcher = false;
        this.showOverflowMenu = false;
        this.addressEditing = false;
        if (this.tabCount === 0) this.resetLocalState();
        return;
      }

      const nextActiveTabId = LxAppBrowserManager.getActiveTabId();
      const activeChanged = nextActiveTabId !== this.activeTabId;
      if (activeChanged) {
        this.jsDialogs.dismiss();
        this.leaveFullScreen();
        // Keep the currently displayed WebView visible until the target tab's
        // managed WebView has resolved (mirrors iOS: no blank flash), but the
        // chrome state switches immediately — address and back/forward are
        // per-tab and must never show the previous tab's values.
        this.activeTabId = nextActiveTabId;
        this.isAsideActive = this.safeTabIsAside(nextActiveTabId);
        if (this.isAsideActive) {
          this.addressEditing = false;
        }
        const initialUrl = LxAppBrowserManager.getInitialUrl(nextActiveTabId);
        this.url = initialUrl;
        if (!this.addressEditing) {
          this.updateAddressDisplay(initialUrl);
        }
        this.canGoBack = false;
        this.canGoForward = false;
      }

      // Re-resolve the open tabs against the runtime-managed webviews. New tabs
      // whose webview isn't ready yet are retried; the active tab is the one
      // whose `Web` becomes visible. On success this also refreshes the chrome
      // (address bar + nav) from the active tab's live controller.
      this.resolveTabEntriesWithRetry();
    };

	    LxAppBrowserManager.registerListener(this.listener!);
	    GpuPages.onCreated(this.startCreated);
	    this.initSafeAreaInsets();
	    this.listener();
	  }

	  aboutToDisappear() {
	    LxAppBrowserManager.backInside = null;
	    StatusBarArbiter.suspend(false);
	    this.clearAttachRetryTimer();
    this.stopKeyboardMonitor();
    GpuPages.off(this.startCreated);
    this.parkStartPage();
    if (this.startInfo) {
      disposePageInstance(this.startInfo.pageInstanceId, 'programmatic');
      this.startInfo = null;
    }
	    GpuOverlays.coverBottom(0);
	    if (this.listener) {
	      LxAppBrowserManager.unregisterListener(this.listener!);
	      this.listener = null;
    }
  }

  // SRC_IN tint for the stroke-only menu icons: fillColor would paint their
  // circles solid. Light keeps the art's own muted ink.
  private menuIconFilter(): ColorFilter {
    return this.tintFilter(this.appearanceDark ? this.colors().text : this.colors().secondaryIcon);
  }

  // fillColor leaves stroke-only art untinted; a SRC_IN matrix recolors it.
  private tintFilter(color: string): ColorFilter {
    const hex = color.replace('#', '');
    const r: number = parseInt(hex.substring(0, 2), 16) / 255;
    const g: number = parseInt(hex.substring(2, 4), 16) / 255;
    const b: number = parseInt(hex.substring(4, 6), 16) / 255;
    return new ColorFilter([
      0, 0, 0, r, 0,
      0, 0, 0, g, 0,
      0, 0, 0, b, 0,
      0, 0, 0, 1, 0
    ]);
  }

  private colors(): BrowserChromeColors {
    return PALETTE.of(this.appearanceDark, this.hostRoles);
  }

  private syncAppearance(): void {
    const context = getContext(this) as common.UIAbilityContext;
    const hostDark = context?.config?.colorMode === ConfigurationConstant.ColorMode.COLOR_MODE_DARK;
    const dark = LxAppBrowserManager.resolvedAppearanceDark(hostDark);
    if (dark !== this.appearanceDark) {
      this.appearanceDark = dark;
    }
    if (this.isVisible) {
      StatusBarArbiter.suspend(true);
      void this.setStatusBarColor(this.appearanceDark ? '#FFFFFF' : '#000000');
    } else {
      StatusBarArbiter.suspend(false);
    }
  }

  private async setStatusBarColor(color: string): Promise<void> {
    try {
      const target = await Lingxia.mainWindow(getContext(this));
      await target.setWindowSystemBarProperties({ statusBarContentColor: color });
    } catch (error) {
      LxLog.e(TAG, `Failed to set browser status bar color: ${error}`);
    }
  }

  private async initSafeAreaInsets(): Promise<void> {
    try {
      const windowClass: window.Window = await window.getLastWindow(getContext());
      const safeArea: window.AvoidArea = await windowClass.getWindowAvoidArea(window.AvoidAreaType.TYPE_SYSTEM);
      this.bottomSafeAreaHeight = safeArea.bottomRect.height || 0;
      this.topSafeAreaHeight = safeArea.topRect.height || 0;
      hilog.info(DOMAIN, TAG, `Safe area top=${this.topSafeAreaHeight} bottom=${this.bottomSafeAreaHeight}`);
    } catch (error) {
	      LxLog.e(TAG, `Failed to get safe area insets: ${error}`);
	    }
	  }

  private startKeyboardMonitor(): void {
    if (this.keyboardMonitorActive) {
      return;
    }
    this.keyboardMonitorActive = true;
    const tick = async () => {
      if (!this.keyboardMonitorActive) {
        return;
      }
      await this.refreshKeyboardOffset();
      if (!this.keyboardMonitorActive) {
        return;
      }
      this.keyboardMonitorTimer = setTimeout(() => {
        tick();
      }, KEYBOARD_MONITOR_INTERVAL_MS);
    };
    void tick();
  }

  private stopKeyboardMonitor(): void {
    this.keyboardMonitorActive = false;
    if (this.keyboardMonitorTimer !== null) {
      clearTimeout(this.keyboardMonitorTimer);
      this.keyboardMonitorTimer = null;
    }
    this.keyboardOffsetVp = 0;
  }

  private async refreshKeyboardOffset(): Promise<void> {
    if (!this.isVisible) {
      if (this.keyboardOffsetVp !== 0) {
        this.keyboardOffsetVp = 0;
      }
      return;
    }
    try {
      let targetWindow = this.keyboardWindow;
      if (!targetWindow) {
        targetWindow = await window.getLastWindow(getContext());
        this.keyboardWindow = targetWindow;
      }
      const avoidArea = await targetWindow.getWindowAvoidArea(window.AvoidAreaType.TYPE_KEYBOARD);
      const bottomHeight = Number(avoidArea.bottomRect?.height ?? 0);
      const nextOffset = this.normalizeKeyboardOffset(bottomHeight);
      if (Math.abs(nextOffset - this.keyboardOffsetVp) >= 1) {
        this.keyboardOffsetVp = nextOffset;
      }
    } catch (_error) {
      if (this.keyboardOffsetVp !== 0) {
        this.keyboardOffsetVp = 0;
      }
    }
  }

  private normalizeKeyboardOffset(rawHeight: number): number {
    const raw = Number(rawHeight) || 0;
    if (raw <= 0) {
      return 0;
    }
    const metrics = this.readDisplayMetrics();
    let offsetVp = raw;
    if (metrics.density > 0 && raw > metrics.heightVp * 0.65) {
      offsetVp = raw / metrics.density;
    }
    const maxOffset = metrics.heightVp > 0 ? metrics.heightVp * 0.48 : 420;
    return Math.max(0, Math.round(Math.min(offsetVp, maxOffset)));
  }

  private readDisplayMetrics(): DisplayMetrics {
    try {
      const displayInfo = display.getDefaultDisplaySync();
      const density = displayInfo.densityPixels || 1;
      return {
        heightVp: Math.max(1, displayInfo.height / density),
        density: density,
      };
    } catch (_error) {
      return {
        heightVp: 0,
        density: 1,
      };
    }
  }

  /**
   * Resolve a single open tab id to its runtime-managed webview controller and
   * webtag, or null when the webview hasn't been created yet.
   */
  private resolveTabEntry(tabId: string): BrowserTabEntry | null {
    if (!tabId) {
      return null;
    }

    const managedController = WebViewManager.findBrowserWebview(tabId);
    if (!managedController) {
      return null;
    }

    let resolvedWebTag = '';
    const infos: WebViewInfo[] = WebViewManager.getAllWebViewInfos();
    for (let i = 0; i < infos.length; i++) {
      if (infos[i].controller === managedController) {
        resolvedWebTag = infos[i].webtag;
        break;
      }
    }
    if (!resolvedWebTag) {
      hilog.warn(DOMAIN, TAG, `resolveTabEntry: cannot resolve webtag for tabId=${tabId}`);
      return null;
    }

    return {
      tabId, controller: managedController, webTag: resolvedWebTag,
      nativeGeneration: WebViewManager.getGenerationForController(resolvedWebTag, managedController)
    };
  }

  /**
   * Rebuild the displayable tab entries from the manager's open tabs. Each
   * resolved tab keeps its own mounted `Web`; the active tab is the visible one.
   * If the active tab's managed webview isn't ready yet, retry until it is.
   */
  private resolveTabEntriesWithRetry(): void {
    if (!this.isVisible) {
      return;
    }

    const openTabIds = LxAppBrowserManager.getOpenTabIds();
    const entries: Array<BrowserTabEntry> = [];
    let activeResolved = false;
    for (let i = 0; i < openTabIds.length; i++) {
      const tabId = openTabIds[i];
      const entry = this.resolveTabEntry(tabId);
      if (entry) {
        entries.push(entry);
        if (tabId === this.activeTabId) {
          activeResolved = true;
        }
      }
    }

    // Only replace the bound array when the resolved set actually changed.
    // Reassigning an equivalent array would re-diff the `ForEach` of `Web`
    // components and repaint the whole Stack — including the bottom bar — which
    // reads as a flicker on a same-tab link navigation.
    if (!this.sameTabEntries(this.tabEntries, entries)) {
      this.tabEntries = entries;
    }

    if (activeResolved) {
      this.clearAttachRetryTimer();
      this.attachRetryCount = 0;
      if (this.visibleTabId !== this.activeTabId) {
        this.visibleTabId = this.activeTabId;
      }
      this.updateActiveState();
      return;
    }

    // The active tab's webview hasn't materialized yet: retry, and only give up
    // (dropping just that tab) after exhausting the budget.
    if (this.attachRetryCount >= ATTACH_MAX_RETRIES) {
      LxLog.e(TAG, `show failed: managed WebView not found for tabId=${this.activeTabId}`);
      this.clearAttachRetryTimer();
      this.attachRetryCount = 0;
      this.interactedTabIds.delete(this.activeTabId);
      LxAppBrowserManager.closeTab(this.activeTabId);
      return;
    }

    this.attachRetryCount += 1;
    const expectedTabId = this.activeTabId;
    this.clearAttachRetryTimer();
    this.attachRetryTimerId = setTimeout(() => {
      this.attachRetryTimerId = null;
      if (!this.isVisible || this.activeTabId !== expectedTabId) {
        return;
      }
      this.resolveTabEntriesWithRetry();
    }, ATTACH_RETRY_DELAY_MS);
  }

  /**
   * Two resolved tab-entry sets are equivalent when they hold the same tab ids
   * (in order) each backed by the same managed controller and webtag. Used to
   * avoid reassigning the bound array — and so re-rendering the Stack — when a
   * navigation event re-resolves to the same live webviews.
   */
  private sameTabEntries(a: Array<BrowserTabEntry>, b: Array<BrowserTabEntry>): boolean {
    if (a.length !== b.length) {
      return false;
    }
    for (let i = 0; i < a.length; i++) {
      if (a[i].tabId !== b[i].tabId
        || a[i].controller !== b[i].controller
        || a[i].webTag !== b[i].webTag) {
        return false;
      }
    }
    return true;
  }

  /**
   * The runtime-managed controller backing the active tab, or null when the
   * active tab has no resolved webview yet.
   */
  private activeController(): webview.WebviewController | null {
    for (let i = 0; i < this.tabEntries.length; i++) {
      if (this.tabEntries[i].tabId === this.activeTabId) {
        return this.tabEntries[i].controller;
      }
    }
    return null;
  }

  private onScreen(entry: BrowserTabEntry): boolean {
    return this.isVisible && !this.startShown && entry.tabId === (this.visibleTabId || this.activeTabId);
  }

  private entryKey(entry: BrowserTabEntry): string {
    return `${entry.tabId}@${entry.nativeGeneration}`;
  }

  private layOnWhite(entry: BrowserTabEntry, paints: boolean = false): void {
    const key = this.entryKey(entry);
    if (this.tabsOnWhite.includes(key)) {
      return;
    }
    hasPaintedDocument(entry.controller, paints).then((painted: boolean) => {
      if (painted && !this.tabsOnWhite.includes(key)) {
        this.tabsOnWhite = [...this.tabsOnWhite, key];
      }
    });
  }

  private clearAttachRetryTimer(): void {
    if (this.attachRetryTimerId !== null) {
      clearTimeout(this.attachRetryTimerId);
      this.attachRetryTimerId = null;
    }
  }

  private resetLocalState(): void {
    this.tabEntries = [];
    this.activeTabId = '';
    this.visibleTabId = '';
    this.tabsOnWhite = [];
    this.url = '';
    this.addressText = '';
    this.addressEditing = false;
    this.canGoBack = false;
    this.canGoForward = false;
    this.attachRetryCount = 0;
    this.ackedWebTags.clear();
    this.pageEpochs.clear();
    this.showTabSwitcher = false;
    this.showOverflowMenu = false;
    this.tabRows = [];
    this.addressIconPath = $rawfile('icons/icon_lock.svg');
    this.addressIconColor = '#666666';
    this.addressIconVisible = false;
    this.isAsideActive = false;
  }

	  build() {
	    if (this.tabEntries.length > 0) {
	      Stack({ alignContent: Alignment.Bottom }) {
	        // One `Web` per open tab, each bound to its own runtime-managed
	        // controller. Only the active tab is visible; the rest stay mounted
	        // (hidden) so their pages survive a switch, mirroring iOS keeping every
	        // tab's WKWebView alive and re-parenting only the active one.
        Column() {
          Stack() {
            ForEach(this.tabEntries, (entry: BrowserTabEntry) => {
              this.TabWeb(entry)
            }, (entry: BrowserTabEntry) => this.entryKey(entry))
            if (this.startGpuPage !== undefined) {
              GpuPage({
                page: this.startGpuPage,
                pageVisible: this.isVisible && this.startShown,
                floor: this.colors().canvas,
                appearanceDark: this.appearanceDark
              })
                .id(START_PAGE_ID)
                .width('100%')
                .height('100%')
                .visibility(this.isVisible && this.startShown ? Visibility.Visible : Visibility.Hidden)
            }
          }
          .width('100%')
          .layoutWeight(1)

          Blank()
            .width('100%')
            .height(this.fullScreenTag.length > 0 ? 0 : this.contentBottomInset())
        }
        .width('100%')
        .height('100%')

        if (this.fullScreenTag.length === 0) {
	        this.BottomBar();
        }

        WebJsDialogHost({ dialogs: this.jsDialogs })

	        // The tab switcher overlays the whole browser, bar included.
	        if (this.showTabSwitcher) {
          this.TabSwitcher();
        }

        // The overflow menu is an overlay layer over the bar so opening it
        // never reflows or shifts the bottom bar.
	        if (this.showOverflowMenu) {
	          this.OverflowMenu();
	        }
      }
      .width(this.isVisible ? '100%' : 0)
      .height(this.isVisible ? '100%' : 0)
      .visibility(this.isVisible ? Visibility.Visible : Visibility.None)
      .hitTestBehavior(this.isVisible ? HitTestMode.Default : HitTestMode.None)
      .padding({ top: this.fullScreenTag.length > 0 ? 0 : px2vp(this.topSafeAreaHeight) })
      .backgroundColor(this.colors().canvas)
      .expandSafeArea([SafeAreaType.SYSTEM], [SafeAreaEdge.TOP, SafeAreaEdge.BOTTOM])
    }
  }

  @Builder
  TabWeb(entry: BrowserTabEntry) {
    Web({ src: BLANK_PAGE, controller: entry.controller })
      .width('100%')
      .height('100%')
      // prefers-color-scheme follows the product; sites without a dark
      // style stay as authored rather than being force-inverted.
      .darkMode(this.appearanceDark ? WebDarkMode.On : WebDarkMode.Off)
      .forceDarkAccess(false)
      .backgroundColor(this.tabsOnWhite.includes(this.entryKey(entry)) ? Color.White : this.colors().canvas)
      .visibility(this.onScreen(entry) ? Visibility.Visible : Visibility.Hidden)
      .hitTestBehavior(this.isVisible ? HitTestMode.Default : HitTestMode.None)
      // Observe-only: the first touch marks the tab as user-interacted for
      // the back/forward history gate; the event passes through to the page.
      .onTouch((event: TouchEvent) => {
        if (event.type === TouchType.Down && entry.tabId === this.activeTabId) {
          this.markActiveTabInteracted();
        }
      })
      .javaScriptAccess(true)
      .domStorageAccess(true)
      .mixedMode(MixedMode.Compatible)
      // Surface target=_blank / window.open as our own managed tab.
      .multiWindowAccess(true)
      .allowWindowOpenMethod(true)
      .onWindowNew((event) => {
        if (!event || !WebViewManager.getGenerationForController(entry.webTag, entry.controller)) {
          return;
        }
        // Decline the native popup window: we don't host an ArkWeb child
        // window, the target is opened as one of our own managed tabs.
        try {
          event.handler.setWebController(null);
        } catch (error) {
          hilog.warn(DOMAIN, TAG, `onWindowNew: setWebController(null) failed: ${error}`);
        }
        this.openTargetInNewTab(event.targetUrl);
      })
      .onControllerAttached(() => {
        const nativeViewToken = WebViewManager.getGenerationForController(entry.webTag, entry.controller);
        const attachKey = `${entry.webTag}@${nativeViewToken}`;
        if (nativeViewToken && !this.ackedWebTags.has(attachKey)) {
          this.ackedWebTags.add(attachKey);
          this.firstPages.open(entry.controller, () => {
            // The tab may be closed by now.
            if (WebViewManager.getGenerationForController(entry.webTag, entry.controller) === nativeViewToken) {
              notifyWebViewControllerAttached(entry.webTag, nativeViewToken);
            }
          });
        }
      })
      .onLoadIntercept((event) => {
        if (!WebViewManager.getGenerationForController(entry.webTag, entry.controller)) {
          return true;
        }
        if (!event || !event.data) {
          return false;
        }
        const request = event.data;
        const targetUrl = request.getRequestUrl();
        if (!targetUrl || (targetUrl === BLANK_PAGE && this.firstPages.isBlank(entry.controller))) {
          return false;
        }

        let hasUserGesture = false;
        let isMainFrame = true;
        try {
          hasUserGesture = request.isRequestGesture();
        } catch {}
        try {
          isMainFrame = request.isMainFrame();
        } catch {}

        if (WebViewManager.consumeDocumentLoad(entry.webTag, entry.controller, targetUrl, isMainFrame)) {
          this.jsDialogs.loads(entry.webTag, targetUrl);
          return false;
        }

        const policy: BrowserNavigationPolicyResponse | null = resolveBrowserNavigationPolicy(
          targetUrl,
          hasUserGesture,
          isMainFrame
        );
        if (!policy) {
          return true;
        }
        if (policy.decision === 'in_webview') {
          if (isMainFrame) {
            this.jsDialogs.loads(entry.webTag, targetUrl);
          }
          return false;
        }
        if (policy.decision === 'open_external') {
          Lingxia.launchWithUrl(targetUrl);
        }
        return true;
      })
      .onShowFileSelector((event) => {
        if (!event) {
          return false;
        }
        return requestWebFileChooser(
          entry.webTag,
          WebViewManager.getGenerationForController(entry.webTag, entry.controller),
          (selectedPaths: Array<string>) => {
            event.result.handleFileList(selectedPaths);
          },
          event.fileSelector.getAcceptType() ?? [],
          event.fileSelector.getMode(),
          event.fileSelector.isCapture(),
          this.url
        );
      })
      .onContextMenuShow((event) => this.onScreen(entry) && showWebTargetMenu(this.getUIContext(), event, {
        openInNewTab: (url: string) => this.openTargetInNewTab(url),
        download: (url: string) => this.download(entry, url),
        copyImage: (url: string): void => {
          browserCopyImage(entry.tabId, url, entry.controller.getUserAgent(), cookieFor(url));
        }
      }))
      .onDownloadStart((event) => {
        if (!event) {
          return;
        }
        this.jsDialogs.loadEnds(entry.webTag);
        handleWebViewDownloadStart(
          entry.webTag,
          WebViewManager.getGenerationForController(entry.webTag, entry.controller),
          event.url ?? '',
          event.userAgent ?? '',
          event.contentDisposition ?? '',
          event.mimetype ?? '',
          event.contentLength ?? -1
        );
      })
      .onErrorReceive((event) => {
        if (!event || !event.request || !event.error || !event.request.isMainFrame()) {
          return;
        }
        if (event.request.getRequestUrl() === BLANK_PAGE && this.firstPages.isBlank(entry.controller)) {
          return;
        }
        handleWebViewLoadError(
          entry.webTag,
          WebViewManager.getGenerationForController(entry.webTag, entry.controller),
          this.pageEpochs.get(entry.webTag) ?? '',
          event.request.getRequestUrl() ?? '',
          event.error.getErrorCode(),
          event.error.getErrorInfo() ?? 'unknown error'
        );
      })
      // A form goes out again only by the person's hand.
      .onDataResubmitted((event) => event.handler.cancel())
      .onPageBegin((event) => {
        if (this.firstPages.begins(entry.controller, event?.url ?? '')) {
          return;
        }
        this.jsDialogs.pageBegins(entry.webTag);
        const pageEpoch = WebViewManager.pageBegin(
          entry.webTag,
          entry.controller,
          event?.url ?? ''
        );
        if (pageEpoch) {
          this.pageEpochs.set(entry.webTag, pageEpoch);
        } else {
          this.pageEpochs.delete(entry.webTag);
        }
      })
      .onFirstContentfulPaint(() => this.layOnWhite(entry, true))
      .onPageVisible((event) => {
        if (this.firstPages.shows(entry.controller, event.url)) {
          return;
        }
        WebViewManager.documentCommit(
          entry.webTag,
          entry.controller,
          this.pageEpochs.get(entry.webTag) ?? '',
          entry.controller.getUrl() ?? ''
        );
      })
      .onPageEnd((event) => {
        if (this.firstPages.ends(entry.controller, event?.url ?? '')) {
          return;
        }
        this.layOnWhite(entry);
        WebViewManager.pageEnd(
          entry.webTag,
          entry.controller,
          this.pageEpochs.get(entry.webTag) ?? '',
          event?.url ?? ''
        );
        this.pushWebViewState(entry);
        if (entry.tabId === this.activeTabId) {
          this.updateActiveState();
        }
        if (this.showTabSwitcher) {
          this.tabRows = this.buildTabRows();
        }
      })
      .onPermissionRequest((event) => {
        this.permissions.capture(entry.webTag, event.request, isEphemeralDataMode(entry.webTag));
      })
      .onGeolocationShow((event) => {
        this.permissions.location(entry.webTag, event, isEphemeralDataMode(entry.webTag));
      })
      .onFullScreenEnter((event) => {
        registerFullScreenExitHandler(entry.webTag, event.handler);
        if (!this.onScreen(entry)) {
          exitWebFullscreen(entry.webTag);
          return;
        }
        this.closeMenus();
        this.fullScreenTag = entry.webTag;
        this.showSystemBars(false);
      })
      .onFullScreenExit(() => this.fullScreenEnded(entry.webTag))
      .onAlert((event) => this.jsDialogs.alert(entry.webTag, event))
      .onConfirm((event) => this.jsDialogs.confirm(entry.webTag, event))
      .onPrompt((event) => this.jsDialogs.prompt(entry.webTag, event))
      .onBeforeUnload((event) => this.jsDialogs.beforeUnload(event))
      .onHttpAuthRequest((event) => this.jsDialogs.login(entry.webTag, event, entry.controller.getUrl() ?? ''))
      .onRenderExited(() => {
        this.jsDialogs.dismiss(entry.webTag);
        this.fullScreenEnded(entry.webTag);
        this.pageEpochs.delete(entry.webTag);
        if (!this.firstPages.crashes(entry.controller)) {
          WebViewManager.renderExited(entry.webTag, entry.controller);
        }
      })
      .onProgressChange((event) => {
        if (this.firstPages.isBlank(entry.controller)) {
          return;
        }
        this.layOnWhite(entry);
        if (event && event.newProgress > 30) {
          this.pushWebViewState(entry);
          if (entry.tabId === this.activeTabId) {
            this.updateActiveState();
          }
        }
      })
  }

  // Reads state directly: a by-value @Builder param is not re-rendered on change.
  @Builder
  ToolbarPlusIcon() {
    Stack({ alignContent: Alignment.Center }) {
      Row()
        .width(14)
        .height(2)
        .backgroundColor(this.colors().icon)
        .borderRadius(1)
      Row()
        .width(2)
        .height(14)
        .backgroundColor(this.colors().icon)
        .borderRadius(1)
    }
    .width(20)
    .height(20)
  }

  @Builder
  ToolbarMenuIcon() {
    Column({ space: 3 }) {
      Row()
        .width(16)
        .height(2)
        .backgroundColor(this.colors().icon)
        .borderRadius(1)
      Row()
        .width(16)
        .height(2)
        .backgroundColor(this.colors().icon)
        .borderRadius(1)
      Row()
        .width(16)
        .height(2)
        .backgroundColor(this.colors().icon)
        .borderRadius(1)
    }
    .width(20)
    .height(20)
    .justifyContent(FlexAlign.Center)
    .alignItems(HorizontalAlign.Center)
  }

	  @Builder
	  BottomBar() {
    // Full-width translucent material panel pinned to the very bottom; its blur
    // extends behind the home indicator so the bottom edge blends instead of
    // exposing a strip of page content. A hairline top border separates it from
    // the page above.
    Column() {
      Divider().color(this.colors().divider).strokeWidth(0.5).width('100%')

      Column() {
        // Compact aside chrome has no address row; desktop's read-only address
        // is a separate projection.
        if (!this.isAsideActive) {
          Row() {
            Image(this.addressIconPath)
              .width(16)
              .height(16)
              .fillColor(this.addressIconColor === '#A15C00' ? this.colors().warning : this.colors().secondaryIcon)
              .visibility((this.addressEditing || !this.addressIconVisible) ? Visibility.Hidden : Visibility.Visible)
              .margin({ left: 12, right: 6 })

            TextInput({ text: this.addressText, placeholder: localizedString(getContext(this).resourceManager, 'lx_browser_address_placeholder') })
              .layoutWeight(1)
              .fontSize(13)
              .fontColor(this.colors().text)
              .placeholderColor(this.colors().placeholder)
              .backgroundColor(Color.Transparent)
              .borderRadius(0)
              .padding({ left: 0, right: 4 })
              .type(InputType.URL)
              .enterKeyType(EnterKeyType.Go)
              .maxLines(1)
              .onChange((value: string) => {
                this.addressText = value;
              })
              .onFocus(() => {
                browserAddressBarFocused();
                this.beginAddressEditing();
              })
              .onBlur(() => {
                this.endAddressEditing();
              })
              .onSubmit(() => {
                this.submitAddressInput();
              })

            Image($rawfile('icons/icon_browser_refresh.svg'))
              .width(16)
              .height(16)
              .fillColor(this.colors().secondaryIcon)
              .padding(8)
              .width(32)
              .height(32)
              .margin({ right: 4 })
              .accessibilityText(this.named('lx_common_refresh'))
              .onClick(() => this.reload())
          }
          .width('100%')
          .height(34)
          .backgroundColor(this.colors().pill)
          .borderRadius(18)
          .alignItems(VerticalAlign.Center)
        }

        // Action row: back / forward / spacer / new-tab / tabs / menu / close.
        Row() {
          Image($rawfile('icons/icon_back.svg'))
            .width(20)
            .height(20)
            .fillColor(this.canGoBack ? this.colors().icon : this.colors().disabledIcon)
            .padding(8)
            .width(40)
            .height(36)
            .enabled(this.canGoBack)
            .accessibilityText(this.named('lx_common_back'))
            .onClick(() => {
              this.goBack();
            })

          Image($rawfile('icons/icon_forward.svg'))
            .width(20)
            .height(20)
            .fillColor(this.canGoForward ? this.colors().icon : this.colors().disabledIcon)
            .padding(8)
            .width(40)
            .height(36)
            .enabled(this.canGoForward)
            .accessibilityText(this.named('lx_common_forward'))
            .onClick(() => {
              const controller = this.activeController();
              if (!controller) {
                return;
              }
              try {
                this.personGoes(controller);
                controller.forward();
              } catch (error) {
                hilog.warn(DOMAIN, TAG, `forward failed: ${error}`);
              }
            })

          if (this.isAsideActive) {
            Image($rawfile('icons/icon_browser_refresh.svg'))
              .width(18)
              .height(18)
              .fillColor(this.colors().icon)
              .padding(8)
              .width(40)
              .height(36)
              .accessibilityText(this.named('lx_common_refresh'))
              .onClick(() => this.reload())
          }

          Blank()

          // New-tab affordance (asides are API-opened; user tabs are self mode).
          if (!this.isAsideActive) {
            Stack({ alignContent: Alignment.Center }) {
              this.ToolbarPlusIcon()
            }
            .width(40)
            .height(36)
            .accessibilityGroup(true)
            .accessibilityText(this.named('lx_browser_new_tab'))
            .onClick(() => {
              this.closeMenus();
              LxAppBrowserManager.openNewTab();
            })
          }

          // Tabs button: draw the numbered overlapping-square icon directly.
          // Harmony can render stroke-only SVGs as solid masks when fillColor is
          // applied, so this mirrors the iOS icon shape without SVG.
          Stack() {
            Stack() {
              Text('')
                .width(14)
                .height(14)
                .border({ width: 1.8, color: this.colors().icon })
                .borderRadius(3)
                .translate({ x: 4.5, y: -4.5 })
              Text(this.tabCountLabel())
                .width(16)
                .height(16)
                .fontSize(10)
                .fontWeight(FontWeight.Medium)
                .fontColor(this.colors().icon)
                .textAlign(TextAlign.Center)
                .border({ width: 1.8, color: this.colors().icon })
                .borderRadius(3)
                .backgroundColor(this.colors().bar)
                .translate({ x: -1.5, y: 1.5 })
            }
            .width(24)
            .height(24)
          }
          .width(40)
          .height(36)
          .accessibilityGroup(true)
          .accessibilityText(this.named('lx_browser_tabs'))
          .onClick(() => {
            this.toggleTabSwitcher();
          })

          // Overflow menu (downloads / settings) — self tabs only.
          if (!this.isAsideActive && this.systemPages) {
            Stack({ alignContent: Alignment.Center }) {
              this.ToolbarMenuIcon()
            }
            .width(40)
            .height(36)
            .accessibilityGroup(true)
            .accessibilityText(this.named('lx_capsule_more'))
            .onClick(() => {
              this.toggleOverflowMenu();
            })
          }

          Image($rawfile('icons/icon_close_x.svg'))
            .width(20)
            .height(20)
            .colorFilter(this.tintFilter(this.colors().icon))
            .padding(8)
            .width(40)
            .height(36)
            .accessibilityText(this.named('lx_common_close'))
            .onClick(() => {
              LxAppBrowserManager.hide();
            })
        }
        .width('100%')
        .height(36)
        .margin({ top: this.isAsideActive ? 0 : 4 })
        .alignItems(VerticalAlign.Center)
      }
      .width('100%')
      .padding({
        left: 8,
        right: 8,
        top: 6,
        bottom: px2vp(this.bottomSafeAreaHeight) + 10
      })
    }
    .width('100%')
    .backgroundColor(this.colors().bar)
    .onAreaChange((_before: Area, area: Area) => {
      if (Number(area.height) > 0) {
        this.barCover = display.getDefaultDisplaySync().height - vp2px(Number(area.globalPosition.y ?? 0));
        this.coverNotices();
      }
    })
	  }

  /** Notices stay above the bar, unless a page fills the screen over it. */
  private coverNotices(): void {
    GpuOverlays.coverBottom(this.isVisible && this.fullScreenTag.length === 0 ? this.barCover : 0);
  }

  /** Total bottom-bar height for content and overlay placement. */
	  private bottomBarHeight(): number {
    const addressHeight = this.isAsideActive ? 0 : 34 + 4;
	    return 0.5 + 6 + addressHeight + 36 + px2vp(this.bottomSafeAreaHeight) + 10;
	  }

  private contentBottomInset(): number {
    return this.bottomBarHeight();
  }

  /** What the screen reader calls a button; reading the revision has it follow the app's language. */
  private named(name: string): string {
    return this.languageRevision >= 0 ? localizedString(getContext(this).resourceManager, name) : '';
  }

  private tabCountLabel(): string {
    if (this.tabCount > 99) {
      return '99+';
    }
    return `${Math.max(0, this.tabCount)}`;
  }

  @Builder
  OverflowMenu() {
    Column() {
      // A tap anywhere outside the menu card dismisses it.
      Column()
        .layoutWeight(1)
        .width('100%')
        .onClick(() => {
          this.closeMenus();
        })

      Row() {
        Blank()
        Column() {
          Row() {
            Image($rawfile('icons/icon_browser_download.svg'))
              .colorFilter(this.menuIconFilter())
              .width(18)
              .height(18)
              .margin({ right: 10 })
            Text(localizedString(getContext(this).resourceManager, 'lx_browser_downloads'))
              .fontSize(15)
              .fontColor(this.colors().text)
          }
          .width('100%')
          .height(48)
          .padding({ left: 16, right: 16 })
          .alignItems(VerticalAlign.Center)
          .onClick(() => {
            this.closeMenus();
            LxAppBrowserManager.openSystemPage('downloads');
          })

          Divider().color(this.colors().hairline)

          Row() {
            Image($rawfile('icons/icon_browser_settings.svg'))
              .colorFilter(this.menuIconFilter())
              .width(18)
              .height(18)
              .margin({ right: 10 })
            Text(localizedString(getContext(this).resourceManager, 'lx_browser_settings'))
              .fontSize(15)
              .fontColor(this.colors().text)
          }
          .width('100%')
          .height(48)
          .padding({ left: 16, right: 16 })
          .alignItems(VerticalAlign.Center)
          .onClick(() => {
            this.closeMenus();
            LxAppBrowserManager.openSystemPage('settings');
          })
        }
        .width('60%')
        .backgroundColor(this.colors().surface)
        .borderRadius(12)
        .border({ width: 0.5, color: this.colors().stroke })
        .shadow({ radius: 18, color: '#22000000', offsetX: 0, offsetY: 4 })
      }
      .width('100%')
	      .padding({ left: 12, right: 12, bottom: this.contentBottomInset() + 6 })
    }
    .width('100%')
    .height('100%')
  }

  @Builder
  TabSwitcher() {
    Column() {
      // A tap on the scrim dismisses the switcher.
      Column()
        .layoutWeight(1)
        .width('100%')
        .onClick(() => {
          this.toggleTabSwitcher();
        })

      Column() {
        Row() {
          Text(localizedString(getContext(this).resourceManager, 'lx_browser_tabs'))
            .fontSize(17)
            .fontWeight(FontWeight.Medium)
            .fontColor(this.colors().title)
            .layoutWeight(1)
          // New tabs are self mode; no affordance while an aside is active.
          if (!this.isAsideActive) {
            Stack({ alignContent: Alignment.Center }) {
              this.ToolbarPlusIcon()
            }
              .width(40)
              .height(36)
              .accessibilityGroup(true)
              .accessibilityText(this.named('lx_browser_new_tab'))
              .onClick(() => {
                this.toggleTabSwitcher();
                LxAppBrowserManager.openNewTab();
              })
          }
        }
        .width('100%')
        .height(52)
        .padding({ left: 20, right: 12 })
        .alignItems(VerticalAlign.Center)

        Divider().color(this.colors().hairline)

        List() {
          ForEach(this.tabRows, (row: BrowserTabRow) => {
            ListItem() {
              Row() {
                Text(row.label)
                  .layoutWeight(1)
                  .fontSize(15)
                  .fontWeight(row.isActive ? FontWeight.Medium : FontWeight.Normal)
                  .fontColor(row.isActive ? this.colors().title : this.colors().inactiveTitle)
                  .maxLines(1)
                  .textOverflow({ overflow: TextOverflow.Ellipsis })
                Image($rawfile('icons/icon_close_x.svg'))
                  .width(16)
                  .height(16)
                  .colorFilter(this.tintFilter(this.colors().secondaryIcon))
                  .padding(10)
                  .width(36)
                  .height(36)
                  .accessibilityText(this.named('lx_surface_close'))
                  .onClick(() => {
                    this.closeTabFromSwitcher(row.tabId);
                  })
              }
              .width('100%')
              .height(56)
              .padding({ left: 20, right: 16 })
              .alignItems(VerticalAlign.Center)
              .onClick(() => {
                this.activateTabFromSwitcher(row.tabId);
              })
            }
          }, (row: BrowserTabRow) => row.tabId)
        }
        // Sized to the rows (56vp each), capped for long lists — one tab
        // must not float in a half-screen sheet.
        .height(Math.min(56 * Math.max(this.tabRows.length, 1), 360))
        .width('100%')
      }
      .width('100%')
      .backgroundColor(this.colors().surface)
      .borderRadius({ topLeft: 16, topRight: 16 })
      .padding({ bottom: px2vp(this.bottomSafeAreaHeight) })
    }
    .width('100%')
    .height('100%')
    .backgroundColor(this.colors().scrim)
  }

  private beginAddressEditing(): void {
    if (this.isAsideActive) {
      return;
    }
    this.addressEditing = true;
    this.closeMenus();
    // Reveal the full URL for editing, except on a blank new tab.
    if (this.url && !browserUrlIsHidden(this.url)) {
      this.addressText = this.url;
    } else {
      this.addressText = '';
    }
  }

  private endAddressEditing(): void {
    this.addressEditing = false;
    if (!this.searchedWords) {
      this.updateAddressDisplay(this.url);
    }
  }

  private submitAddressInput(): void {
    if (this.isAsideActive) {
      this.addressEditing = false;
      this.updateAddressDisplay(this.url);
      return;
    }
    let submitted: AddressSubmit | null = null;
    try {
      const answer: string = browserSubmitAddress(this.addressText, this.url, this.activeTabId);
      submitted = answer.length > 0 ? JSON.parse(answer) as AddressSubmit : null;
    } catch (error) {
      LxLog.e(TAG, 'browserSubmitAddress threw');
    }
    if (submitted?.action === 'search') {
      // The web UI took the words: they stay in the field until the results' address replaces them.
      this.markActiveTabInteracted();
      this.searchedWords = true;
      this.addressEditing = false;
      this.getUIContext().getFocusController().clearFocus();
      return;
    }
    const target = submitted === null ? resolveAddressInput(this.addressText)
      : submitted.action === 'navigate' ? (submitted.url ?? '') : '';
    if (target) {
      // An address-bar navigation is a user interaction.
      this.markActiveTabInteracted();
      LxAppBrowserManager.navigateActiveTab(target);
    }
    this.addressEditing = false;
    this.updateAddressDisplay(this.url);
  }

  private markActiveTabInteracted(): void {
    if (!this.activeTabId || this.interactedTabIds.has(this.activeTabId)) {
      return;
    }
    this.interactedTabIds.add(this.activeTabId);
    this.updateActiveState();
  }

  private safeTabIsAside(tabId: string): boolean {
    if (!tabId) {
      return false;
    }
    try {
      return browserTabIsAside(tabId);
    } catch (error) {
      hilog.warn(DOMAIN, TAG, `browserTabIsAside failed: ${error}`);
      return false;
    }
  }

  private download(entry: BrowserTabEntry, url: string): void {
    handleWebViewDownloadStart(
      entry.webTag,
      WebViewManager.getGenerationForController(entry.webTag, entry.controller),
      url,
      entry.controller.getUserAgent(),
      '',
      '',
      -1
    );
  }

  /**
   * Surface a target=_blank / window.open request as a new managed tab and
   * switch to it (matching iOS). The runtime opens our own browser tab; the
   * native popup the WebView wanted is declined by the caller.
   */
  private openTargetInNewTab(rawUrl: string): void {
    const targetUrl = String(rawUrl ?? '').trim();
    if (!targetUrl) {
      return;
    }

    let appId = '';
    try {
      appId = String(getBuiltinBrowserAppId() ?? '').trim();
    } catch (error) {
      LxLog.e(TAG, `onWindowNew: getBuiltinBrowserAppId threw: ${error}`);
      return;
    }
    if (!appId) {
      LxLog.e(TAG, 'onWindowNew: no builtin browser app id');
      return;
    }

    const sessionId = Number(getLxappSessionId(appId));
    if (!Number.isFinite(sessionId) || sessionId <= 0) {
      LxLog.e(TAG, 'onWindowNew: no session for builtin browser');
      return;
    }

    let newTabId: string | null = null;
    try {
      // A tab spawned from an aside page stays an API-managed aside tab;
      // self tabs keep spawning self tabs.
      newTabId = this.isAsideActive
        ? openAsideBrowserTab(appId, Math.trunc(sessionId), targetUrl)
        : openBrowserTab(appId, Math.trunc(sessionId), targetUrl);
    } catch (error) {
      LxLog.e(TAG, `onWindowNew: openBrowserTab threw: ${loggableUrl(targetUrl)}`);
      return;
    }
    if (!newTabId || newTabId.trim().length === 0) {
      LxLog.e(TAG, 'onWindowNew: runtime returned no tab id');
      return;
    }

    this.closeMenus();
    LxAppBrowserManager.show(newTabId, targetUrl);
  }

  private reload(): void {
    if (this.activeController() !== null) {
      browserTabReload(this.activeTabId);
    }
  }

  /** Tells the page, too: it would go on as if it had the screen. */
  private leaveFullScreen(): boolean {
    const webTag = this.fullScreenTag;
    if (webTag.length === 0) {
      return false;
    }
    exitWebFullscreen(webTag);
    this.fullScreenEnded(webTag);
    return true;
  }

  private fullScreenEnded(webTag: string): void {
    registerFullScreenExitHandler(webTag, null);
    if (this.fullScreenTag === webTag) {
      this.fullScreenTag = '';
      this.showSystemBars(true);
    }
  }

  private showSystemBars(shown: boolean): void {
    Lingxia.mainWindow(getContext(this))
      .then((main: window.Window) => main.setWindowSystemBarEnable(shown ? ['status', 'navigation'] : []))
      .catch((error: Error) => LxLog.e(TAG, `full-screen system bars: ${error.message}`));
  }

  /** The page sees nothing of a button of ours. */
  private personGoes(controller: webview.WebviewController): void {
    const entry = this.tabEntries.find((tab: BrowserTabEntry) => tab.controller === controller);
    if (entry !== undefined) {
      WebViewManager.personActed(entry.webTag, controller, false);
    }
  }

  private goBack(): void {
    try {
      const step = this.stepBack();
      const controller = this.activeController();
      if (step < 0 && controller) {
        this.personGoes(controller);
        controller.backOrForward(step);
      }
    } catch (error) {
      hilog.warn(DOMAIN, TAG, `backward failed: ${error}`);
    }
  }

  /** How far the page before lies back; 0 without one. */
  private stepBack(): number {
    const controller = this.activeController();
    if (!controller) {
      return 0;
    }
    return stepBackPastErrors(controller, browserTabFailedUrls(this.activeTabId));
  }

  /** Asked of the engine: a page that goes on by script tells the bar nothing. */
  private hasPageBefore(): boolean {
    try {
      // History made before the person touched the page is not theirs.
      return this.interactedTabIds.has(this.activeTabId) && this.stepBack() < 0;
    } catch (error) {
      hilog.warn(DOMAIN, TAG, `accessBackward failed: ${error}`);
      return false;
    }
  }

  private backInside(): boolean {
    if (this.leaveFullScreen()) {
      return true;
    }
    if (this.showOverflowMenu || this.showTabSwitcher) {
      this.closeMenus();
      return true;
    }
    // A browser in the side panel's place is left at once; its bar has a button for the history.
    if (!this.isAsideActive && !this.startShown && this.hasPageBefore()) {
      this.goBack();
      return true;
    }
    return false;
  }

  private toggleTabSwitcher(): void {
    this.showOverflowMenu = false;
    const next = !this.showTabSwitcher;
    if (next) {
      this.tabRows = this.buildTabRows();
    }
    this.showTabSwitcher = next;
  }

  private toggleOverflowMenu(): void {
    this.showTabSwitcher = false;
    this.showOverflowMenu = !this.showOverflowMenu;
  }

  private closeMenus(): void {
    this.showOverflowMenu = false;
    this.showTabSwitcher = false;
  }

  private activateTabFromSwitcher(tabId: string): void {
    this.showTabSwitcher = false;
    LxAppBrowserManager.activate(tabId);
  }

  private closeTabFromSwitcher(tabId: string): void {
    this.interactedTabIds.delete(tabId);
    LxAppBrowserManager.closeTab(tabId);
    if (LxAppBrowserManager.getTabCount() === 0) {
      this.showTabSwitcher = false;
      return;
    }
    this.tabRows = this.buildTabRows();
  }

  /**
   * Resolve a display label for a tab from its managed webview title/host,
   * falling back to a generic label so the switcher always has something to show.
   */
  private buildTabRows(): Array<BrowserTabRow> {
    const activeTabId = LxAppBrowserManager.getActiveTabId();
    return LxAppBrowserManager.getOpenTabIds().map((tabId: string): BrowserTabRow => {
      return {
        tabId,
        label: this.resolveTabLabel(tabId),
        isActive: tabId === activeTabId,
      };
    });
  }

  private resolveTabLabel(tabId: string): string {
    const startTitle = this.startPageTitle(tabId);
    if (startTitle) {
      return startTitle;
    }
    try {
      const managedController = WebViewManager.findBrowserWebview(tabId);
      if (managedController && !this.firstPages.isBlank(managedController)) {
        const title = String(managedController.getTitle() ?? '').trim();
        if (title) {
          return title;
        }
        const currentUrl = String(managedController.getUrl() ?? '').trim();
        if (currentUrl && !browserUrlIsHidden(currentUrl)) {
          const display = browserUrlDisplay(currentUrl);
          if (display.text) {
            return display.text;
          }
        }
      }
    } catch (error) {
      hilog.warn(DOMAIN, TAG, `resolveTabLabel failed for tabId=${tabId}: ${error}`);
    }
    return localizedString(getContext(this).resourceManager, 'lx_browser_new_tab');
  }

  /**
   * Pull url + nav state from the active tab's managed controller into the
   * chrome (address bar / back / forward), mirroring iOS updateAddressBar +
   * updateNavigationButtons after a swap or page load.
   */
  private updateActiveState(): void {
    this.applyStartPresentation();
    const controller = this.activeController();
    if (!controller || this.firstPages.isBlank(controller)) {
      return;
    }
    try {
      // Refresh url + nav state in place, writing each @State only when the
      // value actually changed. onProgressChange fires this repeatedly while a
      // page loads; reassigning identical @State each time would repaint the
      // address bar and make it flicker on a same-tab link navigation.
      const currentUrl: string = browserTabFailedUrl(this.activeTabId) ?? controller.getUrl();
      if (currentUrl && currentUrl !== this.url) {
        this.url = currentUrl;
        this.searchedWords = false;
        if (!this.addressEditing) {
          this.updateAddressDisplay(currentUrl);
        }
      }
      // Pre-interaction history is auto-created (redirects/pushState) and
      // must not light the affordances.
      const interacted = this.interactedTabIds.has(this.activeTabId);
      const canGoBack = this.hasPageBefore();
      if (canGoBack !== this.canGoBack) {
        this.canGoBack = canGoBack;
      }
      const canGoForward = controller.accessForward() && interacted;
      if (canGoForward !== this.canGoForward) {
        this.canGoForward = canGoForward;
      }
    } catch (error) {
      hilog.warn(DOMAIN, TAG, `updateActiveState failed: ${error}`);
    }
  }

  /** The live start page: made on first use, and again once the web UI's session restarted. */
  private liveStartPage(): StartPageInfo | null {
    const info = this.startInfo;
    if (info) {
      if (browserStartPageAlive(info.appId, info.pageInstanceId)) return info;
      disposePageInstance(info.pageInstanceId, 'programmatic');
      this.startInfo = null;
      this.startGpuPage = undefined;
      this.startMounted = false;
      this.startShown = false;
    }
    if (this.startUnavailable) return null;
    let made: StartPageInfo | null = null;
    try {
      const json: string | null = createBrowserStartPage();
      if (json) {
        const parsed = JSON.parse(json) as Record<string, Object>;
        made = {
          appId: String(parsed['appId']),
          pageInstanceId: String(parsed['pageInstanceId']),
          webTag: String(parsed['webTag'])
        };
      }
    } catch (error) {
      LxLog.e(TAG, `createBrowserStartPage threw: ${error}`);
    }
    if (!made) {
      this.startUnavailable = true;
      LxLog.i(TAG, 'No start page: a tab at its start shows a blank page');
      return null;
    }
    this.startInfo = made;
    return made;
  }

  /** Level-triggered: reads whether the active tab is at its start, so a repeat is harmless. */
  private applyStartPresentation(): void {
    const tabId = this.activeTabId;
    let atStart = false;
    try {
      atStart = tabId.length > 0 && !this.isAsideActive && browserTabAtStart(tabId);
    } catch (error) {
      LxLog.e(TAG, `browserTabAtStart threw: ${error}`);
    }
    const info = atStart ? this.liveStartPage() : null;
    if (!info) {
      this.parkStartPage();
      return;
    }
    // Its page comes with the core's create; `startCreated` applies again then.
    const page = GpuPages.byWebTag(info.webTag);
    if (page === undefined) return;
    if (this.startGpuPage !== page) {
      this.startGpuPage = page;
      GpuPages.reveal(page, () => {});
    }
    if (!this.startMounted) {
      this.startMounted = true;
      notifyPageInstanceMounted(info.pageInstanceId);
    }
    if (!this.startShown) {
      this.startShown = true;
      notifyPageInstanceVisible(info.pageInstanceId);
      // What the tab loads from here is the user's own navigation, so Back may return.
      this.markActiveTabInteracted();
      this.url = '';
      if (!this.addressEditing) this.updateAddressDisplay('');
    }
    // A user's New Tab hands it focus.
    if (browserTakeStartFocus(tabId)) {
      this.focusStartPage(tabId, 0);
    }
  }

  /** The start page shows on the next render; its component takes focus once it exists. */
  private focusStartPage(tabId: string, attempt: number): void {
    if (!this.startShown || this.activeTabId !== tabId) return;
    try {
      this.getUIContext().getFocusController().requestFocus(START_PAGE_ID);
    } catch (error) {
      if (attempt < START_FOCUS_MAX_TRIES) {
        setTimeout(() => this.focusStartPage(tabId, attempt + 1), START_FOCUS_RETRY_MS);
      } else {
        LxLog.w(TAG, `start page never took focus: ${error}`);
      }
    }
  }

  private parkStartPage(): void {
    if (!this.startShown || !this.startInfo) return;
    this.startShown = false;
    // Hidden while focused, the start page would hand its focus to the address field.
    if (!this.addressEditing) {
      this.getUIContext().getFocusController().clearFocus();
    }
    notifyPageInstanceHidden(this.startInfo.pageInstanceId, 'parked');
  }

  /** A tab at its start is named by the start page. */
  private startPageTitle(tabId: string): string | null {
    const info = this.startInfo;
    if (!info) return null;
    try {
      if (!browserTabAtStart(tabId)) return null;
      const title: string = browserStartPageTitle(info.appId, info.pageInstanceId);
      return title.length > 0 ? title : null;
    } catch (error) {
      return null;
    }
  }

  /**
   * Sample this tab's observable WebView state and push it into the Rust
   * delegate: ArkWeb exposes URL/title/back-forward only on the ArkTS
   * controller, so the ets layer is the sampling half of the Harmony
   * adapter. Local @State updates stay presentation-only.
   */
  private pushWebViewState(entry: BrowserTabEntry): void {
    try {
      notifyWebViewState(
        entry.webTag,
        WebViewManager.getGenerationForController(entry.webTag, entry.controller),
        entry.controller.getUrl() ?? '',
        entry.controller.getTitle() ?? '',
        entry.controller.accessBackward(),
        entry.controller.accessForward()
      );
    } catch (error) {
      hilog.warn(DOMAIN, TAG, `notifyWebViewState failed for tab ${entry.tabId}: ${error}`);
    }
  }

  private updateAddressDisplay(rawUrl: string): void {
    const display = browserUrlDisplay(rawUrl);
    // Only touch the @State when the resolved display changed: keeps repeated
    // calls during a load from repainting an unchanged address pill.
    if (display.text === this.addressText
      && display.iconColor === this.addressIconColor
      && display.iconVisible === this.addressIconVisible) {
      return;
    }
    this.addressText = display.text;
    this.addressIconPath = display.iconPath;
    this.addressIconColor = display.iconColor;
    this.addressIconVisible = display.iconVisible;
  }
}
