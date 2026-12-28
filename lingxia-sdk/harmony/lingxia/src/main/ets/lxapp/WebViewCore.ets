import { NativeDocumentLoad } from './NativeDocumentLoad';
import { endWebDocument, loadWebDocument } from './WebDocumentData';
import { hilog } from '@kit.PerformanceAnalysisKit';
import { webview } from '@kit.ArkWeb';
import { image } from '@kit.ImageKit';
import { util } from '@kit.ArkTS';
import { BusinessError } from '@kit.BasicServicesKit';
import {
  browserTabWebtag,
  getLxappSessionId,
  getPageWebtag,
  onDownloadStart as hostOnDownloadStart,
  onLoadError as hostOnLoadError,
  onNavigationPolicy as hostOnNavigationPolicy,
  onNewWindowPolicy as hostOnNewWindowPolicy,
  onScreenshotResult as hostOnScreenshotResult,
  onWebviewControllerCreated as hostOnWebviewControllerCreated,
  onWebviewControllerDestroyed as hostOnWebviewControllerDestroyed,
  onWebviewDocumentCommit as hostOnWebviewDocumentCommit,
  onWebviewPageBegin as hostOnWebviewPageBegin,
  onWebviewPageEnd as hostOnWebviewPageEnd,
  notifyWebViewState as hostNotifyWebViewState,
  onWebviewLoadingEnded as hostOnWebviewLoadingEnded,
  onWebviewPersonActed as hostOnWebviewPersonActed,
  onWebviewRenderExited as hostOnWebviewRenderExited,
  stepBackPastErrors as hostStepBackPastErrors
} from 'liblingxia.so';

/// Subset of ArkWeb's `webview.SnapshotInfo` that we care about. Declared
/// inline because the namespace type is not always re-exported across SDK
/// versions and ArkTS strict mode forbids untyped object literals.
interface ScreenshotSnapshotSize {
  width: number;
  height: number;
}

interface ScreenshotSnapshotInfo {
  id?: string;
  size?: ScreenshotSnapshotSize;
  pixelMapType?: image.PixelMapFormat;
}

/// Subset of ArkWeb's `webview.SnapshotResult`.
interface ScreenshotSnapshotResult {
  id?: string;
  status?: boolean;
  imagePixelMap?: image.PixelMap;
}

const DOMAIN = 0x0000;
const TAG = 'LingXia.WebView';

/**
 * What the WebView's security profile permits. The table is owned by native
 * and arrives in the create-options token; this side reads it and holds none.
 */
export interface ProfileRules {
  embedMailbox: boolean;
  nativeComponentBridge: boolean;
  newWindowsWithoutHandler: boolean;
  scriptedWindows: boolean;
  downloads: boolean;
  reportsBlockedDownloads: boolean;
  clearsSharedData: boolean;
  siteStorage: boolean;
  scrollbars: boolean;
  whiteGround: boolean;
  provenDocumentBinding: boolean;
  browser: boolean;
}

export interface EffectiveWebViewCreateOptions {
  // Only logged and compared; what the profile permits is in `rules`.
  profile: string;
  rules: ProfileRules;
  dataMode: string;
  hasNewWindowHandler: boolean;
  hasDownloadHandler: boolean;
  hasFileChooserHandler: boolean;
  surfaceOwned: boolean;
  embedPortInit: string;
}

export interface WebViewDownloadRequest {
  webtag: string;
  nativeViewToken: string;
  url: string;
  userAgent: string;
  contentDisposition: string;
  mimetype: string;
  contentLength: number;
  /** What the site would have been sent; empty for a download that is only reported. */
  cookie: string;
}

export interface WebViewLoadError {
  webtag: string;
  // Native-view callback token, not a document generation.
  nativeGeneration: string;
  pageEpoch: string;
  url: string;
  errorCode: number;
  description: string;
}

export interface WebViewHostHooks {
  onControllerCreated?: (webtag: string, nativeViewToken: string) => void;
  onControllerDestroyed?: (webtag: string, nativeViewToken: string) => void;
  onNavigationPolicy?: (
    webtag: string,
    nativeViewToken: string,
    url: string,
    hasUserGesture: boolean,
    isMainFrame: boolean,
    sendsForm: boolean
  ) => boolean;
  onDownloadStart?: (request: WebViewDownloadRequest) => void;
  onLoadError?: (error: WebViewLoadError) => void;
  onPageBegin?: (webtag: string, nativeViewToken: string, pageEpoch: string, url: string) => boolean;
  onDocumentCommit?: (webtag: string, nativeViewToken: string, pageEpoch: string, url: string) => boolean;
  onPageEnd?: (webtag: string, nativeViewToken: string, pageEpoch: string, url: string) => boolean;
  onLoadingEnded?: (webtag: string, nativeViewToken: string) => void;
  onPersonActed?: (webtag: string, nativeViewToken: string, byEngine: boolean) => void;
  onRenderExited?: (webtag: string, nativeViewToken: string) => boolean;
}

interface RawProfileRules {
  embed_mailbox?: boolean;
  native_component_bridge?: boolean;
  new_windows_without_handler?: boolean;
  scripted_windows?: boolean;
  downloads?: boolean;
  reports_blocked_downloads?: boolean;
  clears_shared_data?: boolean;
  site_storage?: boolean;
  scrollbars?: boolean;
  white_ground?: boolean;
  proven_document_binding?: boolean;
  browser?: boolean;
}

interface RawOptionsToken {
  profile?: string;
  rules?: RawProfileRules;
  data_mode?: string;
  has_new_window_handler?: boolean;
  has_download_handler?: boolean;
  has_file_chooser_handler?: boolean;
  surface_owned?: boolean;
  embed_port_init?: string;
}

const DATA_MODE_PROFILE_DEFAULT = 'profile_default';
const DATA_MODE_EPHEMERAL = 'ephemeral';

let hostHooks: WebViewHostHooks = {};
let defaultHostHooksBound = false;

function hasHostHooksConfigured(): boolean {
  return !!(
    hostHooks.onControllerCreated ||
    hostHooks.onControllerDestroyed ||
    hostHooks.onNavigationPolicy ||
    hostHooks.onDownloadStart ||
    hostHooks.onLoadError ||
    hostHooks.onPageBegin ||
    hostHooks.onDocumentCommit ||
    hostHooks.onPageEnd ||
    hostHooks.onLoadingEnded ||
    hostHooks.onPersonActed ||
    hostHooks.onRenderExited
  );
}

function bindDefaultHostHooksIfNeeded(): void {
  if (defaultHostHooksBound || hasHostHooksConfigured()) {
    defaultHostHooksBound = true;
    return;
  }

  hostHooks = {
    onControllerCreated: (webtag: string, nativeViewToken: string): void => {
      hostOnWebviewControllerCreated(webtag, nativeViewToken);
    },
    onControllerDestroyed: (webtag: string, nativeViewToken: string): void => {
      hostOnWebviewControllerDestroyed(webtag, nativeViewToken);
    },
    onNavigationPolicy: (
      webtag: string,
      nativeViewToken: string,
      url: string,
      hasUserGesture: boolean,
      isMainFrame: boolean,
      sendsForm: boolean
    ): boolean => {
      return hostOnNavigationPolicy(webtag, nativeViewToken, url, hasUserGesture, isMainFrame, sendsForm);
    },
    onDownloadStart: (request: WebViewDownloadRequest): void => {
      hostOnDownloadStart(
        request.webtag,
        request.nativeViewToken,
        request.url,
        request.userAgent,
        request.contentDisposition,
        request.mimetype,
        request.contentLength,
        request.cookie
      );
    },
    onLoadError: (error: WebViewLoadError): void => {
      hostOnLoadError(
        error.webtag,
        error.nativeGeneration,
        error.pageEpoch,
        error.url,
        error.errorCode,
        error.description
      );
    },
    onPageBegin: hostOnWebviewPageBegin,
    onDocumentCommit: hostOnWebviewDocumentCommit,
    onPageEnd: hostOnWebviewPageEnd,
    onLoadingEnded: hostOnWebviewLoadingEnded,
    onPersonActed: hostOnWebviewPersonActed,
    onRenderExited: hostOnWebviewRenderExited
  };
  defaultHostHooksBound = true;
}

// Options of a WebView this side does not know: nothing is permitted.
function unconfiguredOptions(): EffectiveWebViewCreateOptions {
  const rules: ProfileRules = {
    embedMailbox: false,
    nativeComponentBridge: false,
    newWindowsWithoutHandler: false,
    scriptedWindows: false,
    downloads: false,
    reportsBlockedDownloads: false,
    clearsSharedData: false,
    siteStorage: false,
    scrollbars: false,
    whiteGround: false,
    provenDocumentBinding: false,
    browser: false
  };
  return {
    profile: '',
    rules,
    dataMode: DATA_MODE_PROFILE_DEFAULT,
    hasNewWindowHandler: false,
    hasDownloadHandler: false,
    hasFileChooserHandler: false,
    surfaceOwned: false,
    embedPortInit: ''
  };
}

// A missing or non-boolean rule rejects the token: no rule has a default.
function decodeProfileRules(raw?: RawProfileRules): ProfileRules | undefined {
  if (!raw) {
    return undefined;
  }
  const embedMailbox = raw.embed_mailbox;
  const nativeComponentBridge = raw.native_component_bridge;
  const newWindowsWithoutHandler = raw.new_windows_without_handler;
  const scriptedWindows = raw.scripted_windows;
  const downloads = raw.downloads;
  const reportsBlockedDownloads = raw.reports_blocked_downloads;
  const clearsSharedData = raw.clears_shared_data;
  const siteStorage = raw.site_storage;
  const scrollbars = raw.scrollbars;
  const whiteGround = raw.white_ground;
  const provenDocumentBinding = raw.proven_document_binding;
  const browser = raw.browser;
  if (typeof embedMailbox !== 'boolean'
    || typeof nativeComponentBridge !== 'boolean'
    || typeof newWindowsWithoutHandler !== 'boolean'
    || typeof scriptedWindows !== 'boolean'
    || typeof downloads !== 'boolean'
    || typeof reportsBlockedDownloads !== 'boolean'
    || typeof clearsSharedData !== 'boolean'
    || typeof siteStorage !== 'boolean'
    || typeof scrollbars !== 'boolean'
    || typeof whiteGround !== 'boolean'
    || typeof provenDocumentBinding !== 'boolean'
    || typeof browser !== 'boolean') {
    return undefined;
  }
  const rules: ProfileRules = {
    embedMailbox,
    nativeComponentBridge,
    newWindowsWithoutHandler,
    scriptedWindows,
    downloads,
    reportsBlockedDownloads,
    clearsSharedData,
    siteStorage,
    scrollbars,
    whiteGround,
    provenDocumentBinding,
    browser
  };
  return rules;
}

function decodeBase64Url(token: string): string {
  const normalized: string = token.replace(/-/g, '+').replace(/_/g, '/');
  const padLen: number = normalized.length % 4 === 0 ? 0 : (4 - (normalized.length % 4));
  const padded: string = normalized + '='.repeat(padLen);
  const chars: string = 'ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/';
  let buffer: number = 0;
  let bits: number = 0;
  let output: string = '';

  for (let i = 0; i < padded.length; i++) {
    const ch: string = padded.charAt(i);
    if (ch === '=') {
      break;
    }
    const val: number = chars.indexOf(ch);
    if (val < 0) {
      throw new Error(`invalid base64 character: ${ch}`);
    }
    buffer = (buffer << 6) | val;
    bits += 6;
    if (bits >= 8) {
      bits -= 8;
      output += String.fromCharCode((buffer >> bits) & 0xff);
    }
  }

  return output;
}

// Nothing in the token has a permissive default: an incomplete one is rejected.
function normalizeDecodedOptions(raw: Object): EffectiveWebViewCreateOptions | undefined {
  const data = raw as RawOptionsToken;
  const normalized: EffectiveWebViewCreateOptions = unconfiguredOptions();

  const profile = data.profile;
  if (typeof profile !== 'string' || profile.length === 0) {
    hilog.error(DOMAIN, TAG, 'Create options name no security profile');
    return undefined;
  }
  normalized.profile = profile;

  const rules = decodeProfileRules(data.rules);
  if (!rules) {
    hilog.error(DOMAIN, TAG, `Create options for profile ${profile} lack a profile rule`);
    return undefined;
  }
  normalized.rules = rules;

  const dataMode = data.data_mode;
  if (dataMode !== undefined) {
    if (typeof dataMode !== 'string'
      || (dataMode !== DATA_MODE_PROFILE_DEFAULT && dataMode !== DATA_MODE_EPHEMERAL)) {
      hilog.error(DOMAIN, TAG, `Unknown data mode in create options: ${dataMode}`);
      return undefined;
    }
    normalized.dataMode = dataMode;
  }

  normalized.hasNewWindowHandler = data.has_new_window_handler === true;
  normalized.hasDownloadHandler = data.has_download_handler === true;
  normalized.hasFileChooserHandler = data.has_file_chooser_handler === true;
  normalized.surfaceOwned = data.surface_owned === true;
  if (rules.embedMailbox) {
    if (typeof data.embed_port_init !== 'string' || data.embed_port_init.length === 0) {
      hilog.error(DOMAIN, TAG, `Create options for profile ${profile} lack embed_port_init`);
      return undefined;
    }
    normalized.embedPortInit = data.embed_port_init;
  }

  return normalized;
}

function decodeOptionsToken(optionsToken?: string): EffectiveWebViewCreateOptions | undefined {
  if (!optionsToken || optionsToken.trim().length === 0) {
    hilog.error(DOMAIN, TAG, 'Create options token is missing');
    return undefined;
  }

  try {
    const json = decodeBase64Url(optionsToken.trim());
    const parsed = JSON.parse(json) as Object;
    return normalizeDecodedOptions(parsed);
  } catch (error) {
    hilog.error(DOMAIN, TAG, `Create options token is not decodable: ${error}`);
    return undefined;
  }
}

function optionsEqual(a: EffectiveWebViewCreateOptions, b: EffectiveWebViewCreateOptions): boolean {
  return a.profile === b.profile
    && a.dataMode === b.dataMode
    && a.hasNewWindowHandler === b.hasNewWindowHandler
    && a.hasDownloadHandler === b.hasDownloadHandler
    && a.hasFileChooserHandler === b.hasFileChooserHandler
    && a.surfaceOwned === b.surfaceOwned;
}

function notifyControllerCreated(webtag: string, nativeViewToken: string): void {
  const callback = hostHooks.onControllerCreated;
  if (!callback) {
    return;
  }
  try {
    callback(webtag, nativeViewToken);
  } catch (error) {
    hilog.error(DOMAIN, TAG, `Host hook onControllerCreated failed for ${webtag}: ${error}`);
  }
}

function notifyControllerDestroyed(webtag: string, nativeViewToken: string): void {
  const callback = hostHooks.onControllerDestroyed;
  if (!callback) {
    return;
  }
  try {
    callback(webtag, nativeViewToken);
  } catch (error) {
    hilog.error(DOMAIN, TAG, `Host hook onControllerDestroyed failed for ${webtag}: ${error}`);
  }
}

/**
 * WebView information for management
 */
export interface WebViewInfo {
  webtag: string;
  controller: webview.WebviewController;
  visible: boolean;
  effectiveOptions: EffectiveWebViewCreateOptions;
}

/**
 * WebView Manager - handles WebView lifecycle management
 * Provides create, find and destroy functionality for WebViews
 */
export class WebViewManager {
  // Map to store WebView controllers by appId:path
  private static controllers: Map<string, webview.WebviewController> = new Map();

  // Native creation generation per webtag. Create/destroy arrive from native
  // on separate ThreadSafe channels with no cross-channel ordering, and tags
  // repeat across generations — a stale destroy must not tear down the
  // successor registered under the same tag.
  private static generations: Map<string, string> = new Map();
  private static documentEpochs: Map<string, number> = new Map();
  private static documentLoads: Map<string, NativeDocumentLoad> = new Map();
  private static documentBegins: Map<string, NativeDocumentLoad> = new Map();
  private static documentEnds: Map<string, NativeDocumentLoad> = new Map();

  // Engine UA captured before the first override for each controller.
  private static defaultUserAgents: Map<string, string> = new Map();

  // Map to store WebView info for UI management
  private static webViewInfos: Map<string, WebViewInfo> = new Map();
  private static fullScreenExitHandlers: Map<string, FullScreenExitHandler> = new Map();
  // Takes the dialogs a mounted WebView shows off the screen.
  private static jsDialogDismissers: Map<string, () => void> = new Map();

  // Multiple callbacks for UI component management
  private static uiCallbacks: Set<(action: string, info: WebViewInfo) => void> = new Set();

  private static resolveLogicalTag(webtag: string): string {
    return webtag;
  }

  /**
   * Get controller for a logical tag
   */
  static getController(logicalTag: string): webview.WebviewController | undefined {
    return WebViewManager.controllers.get(logicalTag);
  }

  /**
   * Add UI callback for WebView management
   */
  static addUiCallback(callback: (action: string, info: WebViewInfo) => void) {
    WebViewManager.uiCallbacks.add(callback);
  }

  /**
   * Remove UI callback for WebView management
   */
  static removeUiCallback(callback: (action: string, info: WebViewInfo) => void) {
    WebViewManager.uiCallbacks.delete(callback);
  }

  /**
   * Create WebView by webtag
   * @param webtag - WebView tag
   * @returns true if created successfully, false if already exists or creation failed
   */
  static createWebview(webtag: string, optionsToken?: string, generation?: string): boolean {
    const logicalTag = webtag;
    const effectiveOptions = decodeOptionsToken(optionsToken);
    if (!effectiveOptions) {
      hilog.error(DOMAIN, TAG, `Rejecting WebView ${webtag}: invalid create options`);
      return false;
    }

    // Check if already exists for this logical page
    if (WebViewManager.controllers.has(logicalTag)) {
      const staleGeneration = WebViewManager.generations.get(logicalTag);
      if (generation !== undefined && staleGeneration !== generation) {
        // A newer native generation claims this tag: the old entry's destroy
        // is still in flight on its own channel. Replace it outright —
        // reusing the doomed controller leaves the new page dead once the
        // stale destroy lands.
        hilog.info(
          DOMAIN,
          TAG,
          `Replacing stale WebView generation ${staleGeneration} -> ${generation} for ${logicalTag}`
        );
        const staleInfo = WebViewManager.webViewInfos.get(logicalTag);
        if (staleInfo) {
          endWebDocument(staleInfo.controller);
        }
        WebViewManager.controllers.delete(logicalTag);
        WebViewManager.documentEpochs.delete(logicalTag);
        WebViewManager.documentLoads.delete(logicalTag);
        WebViewManager.documentBegins.delete(logicalTag);
        WebViewManager.documentEnds.delete(logicalTag);
        WebViewManager.defaultUserAgents.delete(logicalTag);
        WebViewManager.webViewInfos.delete(logicalTag);
        if (staleInfo) {
          WebViewManager.uiCallbacks.forEach(callback => {
            try {
              callback('destroy', staleInfo);
            } catch (error) {
              hilog.error(DOMAIN, TAG, `UI callback error: ${error}`);
            }
          });
        }
      } else {
        const existingInfo = WebViewManager.webViewInfos.get(logicalTag);
        if (existingInfo && optionsEqual(existingInfo.effectiveOptions, effectiveOptions)) {
          hilog.info(DOMAIN, TAG, `Reuse existing WebView for logical tag: ${logicalTag}`);
          return true;
        }
        hilog.error(
          DOMAIN,
          TAG,
          `WebView options conflict for logical tag=${logicalTag}, reject recreate`
        );
        return false;
      }
    }

    // Create new WebView
    try {
      const controller = new webview.WebviewController(webtag);

      // Store in map
      WebViewManager.controllers.set(logicalTag, controller);
      if (generation !== undefined) {
        WebViewManager.generations.set(logicalTag, generation);
      }

      // Create WebView info
      const webViewInfo: WebViewInfo = {
        webtag,
        controller,
        visible: false,
        effectiveOptions
      };
      WebViewManager.webViewInfos.set(logicalTag, webViewInfo);

      // Notify all UI components to create component
      WebViewManager.uiCallbacks.forEach(callback => {
        try {
          callback('create', webViewInfo);
        } catch (error) {
          hilog.error(DOMAIN, TAG, `UI callback error: ${error}`);
        }
      });

      hilog.info(DOMAIN, TAG, `Created new WebView: ${webtag} (logical: ${logicalTag})`);
      return true;
    } catch (error) {
      hilog.error(DOMAIN, TAG, `Failed to create WebView ${webtag}: ${error}`);
      return false;
    }
  }

  static getEffectiveOptions(webtag: string): EffectiveWebViewCreateOptions {
    const logicalTag = WebViewManager.resolveLogicalTag(webtag);
    const info = WebViewManager.webViewInfos.get(logicalTag);
    return info ? info.effectiveOptions : unconfiguredOptions();
  }

  /**
   * Find WebView by appId and path (only find, don't create)
   * @param appId - LxApp ID
   * @param path - Page path
   * @returns WebView controller or null if not found
   */
  // Retiring and current browser controllers may share a route. Only the
  // runtime's current creation identity may be attached, even while pending.
  static findBrowserWebview(tabId: string): webview.WebviewController | null {
    const webtag: string = browserTabWebtag(tabId);
    return webtag ? WebViewManager.controllers.get(webtag) ?? null : null;
  }

  static findWebview(appId: string, path: string): webview.WebviewController | null {
    const logicalTag = toWebTag(appId, path); // appId:path

    // Page webtags are per-instance and a route can have several live
    // instances, so ask the runtime which instance the path resolves to.
    try {
      const sessionId: number = getLxappSessionId(appId);
      if (sessionId > 0) {
        const resolvedTag: string = getPageWebtag(appId, path, sessionId);
        if (resolvedTag.length > 0) {
          const resolved = WebViewManager.controllers.get(resolvedTag);
          if (resolved) {
            hilog.info(DOMAIN, TAG, `Found existing WebView (resolved): ${resolvedTag}`);
            return resolved;
          }
        }
      }
    } catch (error) {
      hilog.warn(DOMAIN, TAG, `findWebview runtime resolution failed for ${logicalTag}: ${error}`);
    }

    // Exact match (browser tabs and other path-tagged webviews)
    const direct = WebViewManager.controllers.get(logicalTag);
    if (direct) {
      hilog.info(DOMAIN, TAG, `Found existing WebView (direct): ${logicalTag}`);
      return direct;
    }

    // Fallback: match any controller whose tag shares the logical prefix
    const entries = WebViewManager.controllers.entries();
    for (let entry of entries) {
      const tag = entry[0];
      const controller = entry[1];
      if (tag === logicalTag || tag.startsWith(`${logicalTag}#`)) {
        hilog.info(DOMAIN, TAG, `Found existing WebView (instance): ${tag} for logical ${logicalTag}`);
        return controller;
      }
    }

    hilog.info(DOMAIN, TAG, `WebView not found for logical tag: ${logicalTag}`);
    return null;
  }

  /**
   * Destroy WebView by appId and path
   * Remove from map and release resources
   * @param webtag - WebView tag
   * @returns true if destroyed successfully, false if not found
   */
  /// Current native generation registered under the tag ('' when unknown).
  static getGeneration(webtag: string): string {
    return WebViewManager.generations.get(webtag) ?? '';
  }

  /// Return the native-issued generation only when this exact controller still
  /// owns the tag. A delayed callback from a retired controller fails closed.
  static getGenerationForController(webtag: string, controller: webview.WebviewController): string {
    return WebViewManager.controllers.get(webtag) === controller
      ? WebViewManager.getGeneration(webtag)
      : '';
  }

  static pageBegin(webtag: string, controller: webview.WebviewController, url: string): string {
    const nativeGeneration = WebViewManager.getGenerationForController(webtag, controller);
    if (!nativeGeneration || !url) {
      return '';
    }
    const nativeLoad = WebViewManager.documentBegins.get(webtag);
    WebViewManager.documentBegins.delete(webtag);
    WebViewManager.documentEnds.delete(webtag);
    const documentUrl = nativeLoad?.beginUrl(url) ?? url;
    if (nativeLoad && documentUrl !== url) WebViewManager.documentEnds.set(webtag, nativeLoad);
    const nextEpoch = (WebViewManager.documentEpochs.get(webtag) ?? 0) + 1;
    if (!Number.isSafeInteger(nextEpoch)) {
      WebViewManager.documentEpochs.delete(webtag);
      return '';
    }
    const pageEpoch = `${nextEpoch}`;
    WebViewManager.documentEpochs.set(webtag, nextEpoch);
    bindDefaultHostHooksIfNeeded();
    return hostHooks.onPageBegin?.(webtag, nativeGeneration, pageEpoch, documentUrl) === true
      ? pageEpoch
      : '';
  }

  static documentCommit(
    webtag: string,
    controller: webview.WebviewController,
    pageEpoch: string,
    url: string
  ): boolean {
    const nativeGeneration = WebViewManager.getGenerationForController(webtag, controller);
    if (!nativeGeneration || !pageEpoch || !url) {
      return false;
    }
    bindDefaultHostHooksIfNeeded();
    return hostHooks.onDocumentCommit?.(webtag, nativeGeneration, pageEpoch, url) === true;
  }

  static pageEnd(
    webtag: string,
    controller: webview.WebviewController,
    pageEpoch: string,
    url: string
  ): boolean {
    const nativeGeneration = WebViewManager.getGenerationForController(webtag, controller);
    if (!nativeGeneration || !pageEpoch || !url) {
      return false;
    }
    bindDefaultHostHooksIfNeeded();
    const nativeLoad = `${WebViewManager.documentEpochs.get(webtag)}` === pageEpoch
      ? WebViewManager.documentEnds.get(webtag) : undefined;
    WebViewManager.documentEnds.delete(webtag);
    const documentUrl = nativeLoad?.endUrl(url) ?? url;
    hilog.info(DOMAIN, TAG, `Native document end normalized=${documentUrl !== url} url=${loggableUrl(url)}`);
    return hostHooks.onPageEnd?.(webtag, nativeGeneration, pageEpoch, documentUrl) === true;
  }

  static loadingEnded(webtag: string, controller: webview.WebviewController): void {
    const nativeGeneration = WebViewManager.getGenerationForController(webtag, controller);
    if (nativeGeneration) {
      bindDefaultHostHooksIfNeeded();
      hostHooks.onLoadingEnded?.(webtag, nativeGeneration);
    }
  }

  static personActed(webtag: string, controller: webview.WebviewController, byEngine: boolean): void {
    const nativeGeneration = WebViewManager.getGenerationForController(webtag, controller);
    if (nativeGeneration) {
      bindDefaultHostHooksIfNeeded();
      hostHooks.onPersonActed?.(webtag, nativeGeneration, byEngine);
    }
  }

  static renderExited(webtag: string, controller: webview.WebviewController): boolean {
    const nativeGeneration = WebViewManager.getGenerationForController(webtag, controller);
    if (!nativeGeneration) {
      return false;
    }
    WebViewManager.documentEpochs.delete(webtag);
    bindDefaultHostHooksIfNeeded();
    return hostHooks.onRenderExited?.(webtag, nativeGeneration) === true;
  }

  /// True when a destroy notification refers to an older native generation
  /// than the WebView currently registered under the tag.
  static isStaleDestroy(webtag: string, generation?: string): boolean {
    const currentGeneration = WebViewManager.generations.get(webtag);
    return generation !== undefined
      && currentGeneration !== undefined
      && currentGeneration !== generation;
  }

  static destroyWebview(webtag: string, generation?: string): boolean {
    const logicalTag = webtag;

    // A destroy that lost the race against its tag's successor is stale:
    // acting on it would tear down the live replacement.
    const currentGeneration = WebViewManager.generations.get(logicalTag);
    if (generation !== undefined && currentGeneration !== undefined && currentGeneration !== generation) {
      hilog.info(
        DOMAIN,
        TAG,
        `Ignoring stale destroy for ${logicalTag}: generation ${generation}, current ${currentGeneration}`
      );
      return true;
    }

    const controller = WebViewManager.controllers.get(logicalTag);
    const webViewInfo = WebViewManager.webViewInfos.get(logicalTag);

    if (!controller || !webViewInfo) {
      hilog.warn(DOMAIN, TAG, `WebView not found for destroy: ${webtag} (logical: ${logicalTag})`);
      return false;
    }

    endWebDocument(controller);
    WebViewManager.controllers.delete(logicalTag);
    WebViewManager.defaultUserAgents.delete(logicalTag);
    WebViewManager.webViewInfos.delete(logicalTag);
    WebViewManager.generations.delete(logicalTag);
    WebViewManager.documentEpochs.delete(logicalTag);
    WebViewManager.documentLoads.delete(logicalTag);
    WebViewManager.documentBegins.delete(logicalTag);
    WebViewManager.documentEnds.delete(logicalTag);
    WebViewManager.fullScreenExitHandlers.delete(logicalTag);
    WebViewManager.uiCallbacks.forEach(callback => {
      try {
        callback('destroy', webViewInfo);
      } catch (error) {
        hilog.error(DOMAIN, TAG, `UI callback error: ${error}`);
      }
    });

    notifyControllerDestroyed(webtag, currentGeneration ?? '');
    hilog.info(DOMAIN, TAG, `WebViewManager.destroyWebview completed -> webtag=${webtag} (logical: ${logicalTag})`);
    return true;
  }

  static consumeDocumentLoad(webtag: string, controller: webview.WebviewController, url: string, isMainFrame: boolean): boolean {
    if (!WebViewManager.getGenerationForController(webtag, controller) || !isMainFrame) return false;
    const pending = WebViewManager.documentLoads.get(webtag);
    WebViewManager.documentLoads.delete(webtag);
    WebViewManager.documentBegins.delete(webtag);
    if (!pending?.consume(url, true)) return false;
    WebViewManager.documentBegins.set(webtag, pending);
    return true;
  }

  static loadData(webtag: string, generation: string, data: string, baseUrl: string, historyUrl: string): boolean {
    const logicalTag = WebViewManager.resolveLogicalTag(webtag);
    const controller = WebViewManager.controllers.get(logicalTag);
    if (!controller || WebViewManager.getGeneration(logicalTag) !== generation) {
      hilog.warn(DOMAIN, TAG, 'Ignoring document load for stale WebView %{public}s generation %{public}s (current %{public}s)', webtag, generation, WebViewManager.getGeneration(logicalTag));
      return false;
    }
    try {
      const base64 = new util.Base64Helper().encodeToStringSync(new util.TextEncoder().encodeInto(data));
      WebViewManager.documentBegins.delete(logicalTag);
      WebViewManager.documentEnds.delete(logicalTag);
      WebViewManager.documentLoads.set(logicalTag, new NativeDocumentLoad(data, base64, historyUrl));
      controller.loadData(data, 'text/html', 'UTF-8', baseUrl, historyUrl);
      hilog.info(DOMAIN, TAG, 'Loaded document in WebView %{public}s (%{public}d chars)', webtag, data.length);
      return true;
    } catch (error) {
      WebViewManager.documentLoads.delete(logicalTag);
      hilog.error(DOMAIN, TAG, 'Failed to load document in WebView %{public}s: %{public}s', webtag, String(error));
      return false;
    }
  }

  /**
   * Load URL in WebView
   * @param webtag - WebView tag
   * @param url - URL to load
   * @returns true if URL loaded successfully, false if WebView not found or load failed
   */
  static loadUrl(webtag: string, url: string): boolean {
    const logicalTag = WebViewManager.resolveLogicalTag(webtag);
    const controller = WebViewManager.controllers.get(logicalTag);
    if (!controller) {
      hilog.warn(DOMAIN, TAG, `WebView not found for loadUrl: ${webtag}`);
      return false;
    }

    try {
      const options = WebViewManager.getEffectiveOptions(logicalTag);
      if (options.rules.clearsSharedData && options.dataMode === DATA_MODE_EPHEMERAL) {
        loadWebDocument(controller, url);
      } else {
        controller.loadUrl(url);
      }
      hilog.info(DOMAIN, TAG, `Loaded URL in WebView ${webtag}: ${loggableUrl(url)}`);
      return true;
    } catch (error) {
      hilog.error(DOMAIN, TAG, `Failed to load URL in WebView ${webtag}: ${loggableUrl(url)}`);
      return false;
    }
  }

  /** Runs `command` on the live controller of `webtag`; false when there is none or it threw. */
  static command(webtag: string, name: string, command: (controller: webview.WebviewController) => void): boolean {
    const controller = WebViewManager.controllers.get(WebViewManager.resolveLogicalTag(webtag));
    if (!controller) {
      hilog.warn(DOMAIN, TAG, `WebView not found for ${name}: ${webtag}`);
      return false;
    }
    try {
      command(controller);
      return true;
    } catch (error) {
      hilog.error(DOMAIN, TAG, `${name} failed in WebView ${webtag}: ${error}`);
      return false;
    }
  }

  static setFullScreenExitHandler(webtag: string, handler: FullScreenExitHandler | null): void {
    const logicalTag = WebViewManager.resolveLogicalTag(webtag);
    if (handler) {
      WebViewManager.fullScreenExitHandlers.set(logicalTag, handler);
    } else {
      WebViewManager.fullScreenExitHandlers.delete(logicalTag);
    }
  }

  static setJsDialogDismisser(webtag: string, dismiss: () => void): void {
    WebViewManager.jsDialogDismissers.set(WebViewManager.resolveLogicalTag(webtag), dismiss);
  }

  static clearJsDialogDismisser(webtag: string, dismiss: () => void): void {
    const logicalTag = WebViewManager.resolveLogicalTag(webtag);
    if (WebViewManager.jsDialogDismissers.get(logicalTag) === dismiss) {
      WebViewManager.jsDialogDismissers.delete(logicalTag);
    }
  }

  static dismissJsDialogs(webtag: string): boolean {
    const dismiss = WebViewManager.jsDialogDismissers.get(WebViewManager.resolveLogicalTag(webtag));
    dismiss?.();
    return dismiss !== undefined;
  }

  static exitFullScreen(webtag: string): boolean {
    const logicalTag = WebViewManager.resolveLogicalTag(webtag);
    const handler = WebViewManager.fullScreenExitHandlers.get(logicalTag);
    if (!handler) {
      return false;
    }
    WebViewManager.fullScreenExitHandlers.delete(logicalTag);
    try {
      handler.exitFullScreen();
      return true;
    } catch (error) {
      hilog.warn(DOMAIN, TAG, `exitFullScreen failed for ${webtag}: ${error}`);
      return false;
    }
  }

  /**
   * Clear browsing data for WebView
   * @param webtag - WebView tag
   * @returns true if clearing succeeded, false if WebView not found or clearing failed
   */
  static clearBrowsingData(webtag: string): boolean {
    const logicalTag = WebViewManager.resolveLogicalTag(webtag);
    const controller = WebViewManager.controllers.get(logicalTag);
    if (!controller) {
      hilog.warn(DOMAIN, TAG, `WebView not found for clearBrowsingData: ${webtag}`);
      return false;
    }

    try {
      controller.clearHistory();
      controller.removeCache(true);
      hilog.info(DOMAIN, TAG, `Cleared browsing data for WebView ${webtag}`);
      return true;
    } catch (error) {
      hilog.error(DOMAIN, TAG, `Failed to clear browsing data for WebView ${webtag}: ${error}`);
      return false;
    }
  }

  /**
   * Override or restore the user agent for a WebView.
   * @param webtag - WebView tag
   * @param mode - "default" restores the engine UA; "custom" replaces it
   * @param userAgent - User agent string
   * @returns true if setting succeeded, false if WebView not found or setting failed
   */
  static setUserAgentOverride(webtag: string, mode: string, userAgent: string): boolean {
    const logicalTag = WebViewManager.resolveLogicalTag(webtag);
    const controller = WebViewManager.controllers.get(logicalTag);
    if (!controller) {
      hilog.warn(DOMAIN, TAG, `WebView not found for setUserAgentOverride: ${webtag}`);
      return false;
    }

    try {
      let defaultUserAgent = WebViewManager.defaultUserAgents.get(logicalTag);
      if (defaultUserAgent === undefined) {
        defaultUserAgent = controller.getUserAgent();
        WebViewManager.defaultUserAgents.set(logicalTag, defaultUserAgent);
      }
      const effectiveUserAgent = mode === 'default' ? defaultUserAgent : userAgent;
      controller.setCustomUserAgent(effectiveUserAgent);
      hilog.info(DOMAIN, TAG, `Updated user-agent override for WebView ${webtag}: ${mode}`);
      return true;
    } catch (error) {
      hilog.error(DOMAIN, TAG, `Failed to update user-agent override for ${webtag}: ${error}`);
      return false;
    }
  }

  /**
   * Capture a PNG screenshot of the WebView and return the bytes asynchronously
   * to the native layer via {@code onScreenshotResult}.
   *
   * @param webtag - WebView tag
   * @param requestIdStr - request id assigned by the native side; round-tripped back
   * @returns true if the snapshot was successfully dispatched, false on synchronous failure
   */
  static captureScreenshot(webtag: string, requestIdStr: string): boolean {
    const logicalTag = WebViewManager.resolveLogicalTag(webtag);
    const controller = WebViewManager.controllers.get(logicalTag);
    const fail = (reason: string): boolean => {
      try {
        hostOnScreenshotResult(requestIdStr, '', reason);
      } catch (callbackError) {
        hilog.error(DOMAIN, TAG, `Failed to deliver screenshot error: ${callbackError}`);
      }
      return false;
    };
    if (!controller) {
      return fail(`WebView not found for captureScreenshot: ${webtag}`);
    }
    try {
      // ArkWeb's `webPageSnapshot` returns "create pixel map error" on
      // Kirin devices when `size` is omitted or zero. Pass a concrete
      // target size; the snapshot is scaled to fit. The 1080x1920 default
      // matches typical phone resolutions and gives a reasonable file size.
      const info: ScreenshotSnapshotInfo = {
        id: webtag,
        size: { width: 1080, height: 1920 },
        pixelMapType: image.PixelMapFormat.RGBA_8888,
      };
      // `webPageSnapshot` is supplied by ArkWeb's WebviewController. If the
      // host SDK version doesn't have it, this call throws — caught below.
      // Using the structural cast instead of `Function.call` keeps ArkTS
      // strict mode happy (arkts-no-func-apply-call).
      (controller as webview.WebviewController).webPageSnapshot(
        info as Object,
        (err: BusinessError | null, data: ScreenshotSnapshotResult) => {
          // Some OHOS callbacks pass `{code:0, message:''}` on success
          // rather than `null`, so check the code, not just truthiness.
          if (err && err.code !== 0) {
            fail(`webPageSnapshot failed: code=${err.code} msg=${err.message}`);
            return;
          }
          const pixelMap: image.PixelMap | undefined = data ? data.imagePixelMap : undefined;
          if (!pixelMap) {
            fail('webPageSnapshot returned no PixelMap');
            return;
          }
          try {
            const packer = image.createImagePacker();
            const opts: image.PackingOption = { format: 'image/png', quality: 100 };
            packer.packing(
              pixelMap,
              opts,
              (packError: BusinessError | null, buffer: ArrayBuffer) => {
                try {
                  if (packError && packError.code !== 0) {
                    fail(`PNG packing failed: code=${packError.code} msg=${packError.message}`);
                    return;
                  }
                  const b64 = new util.Base64Helper().encodeToStringSync(new Uint8Array(buffer));
                  hostOnScreenshotResult(requestIdStr, b64, '');
                } finally {
                  try { packer.release(); } catch (_) { /* ignore */ }
                  try { pixelMap.release(); } catch (_) { /* ignore */ }
                }
              }
            );
          } catch (packerError) {
            fail(`Failed to create image packer: ${packerError}`);
          }
        }
      );
      return true;
    } catch (error) {
      return fail(`captureScreenshot threw: ${error}`);
    }
  }

  /**
   * Get WebView info by webtag (internal use)
   * @param webtag - WebView tag
   * @returns WebView info or null
   */
  static getWebViewInfo(webtag: string): WebViewInfo | null {
    const logicalTag = WebViewManager.resolveLogicalTag(webtag);
    return WebViewManager.webViewInfos.get(logicalTag) || null;
  }

  /**
   * Set WebView visibility
   * @param appId - LxApp ID
   * @param path - Page path
   * @param visible - Whether WebView should be visible
   */
  static setWebViewVisibility(appId: string, path: string, visible: boolean) {
    const webtag = toWebTag(appId, path);
    const webViewInfo = WebViewManager.webViewInfos.get(webtag);

    if (webViewInfo) {
      webViewInfo.visible = visible;

      WebViewManager.uiCallbacks.forEach(callback => {
        try {
          callback('visibility', webViewInfo);
        } catch (error) {
          hilog.error(DOMAIN, TAG, `UI callback error: ${error}`);
        }
      });
      hilog.info(DOMAIN, TAG, `Set WebView ${webtag} visibility: ${visible}`);
    }
  }

  /**
   * Get all WebView infos (for UI rendering)
   * @returns Array of WebView infos
   */
  static getAllWebViewInfos(): WebViewInfo[] {
    return Array.from(WebViewManager.webViewInfos.values());
  }

  /**
   * Enable WebView debugging globally
   * This affects all WebView instances created after this call
   */
  static enableDebugging(): void {
    webview.WebviewController.setWebDebuggingAccess(true);
    hilog.info(DOMAIN, TAG, 'WebView debugging enabled globally');
  }
}

/**
 * Create webtag from appId and path
 * @param appId - LxApp ID
 * @param path - Page path
 * @returns webtag in format "appId:path" or "appId:path#sessionId"
 */
export function toWebTag(appId: string, path: string, sessionId?: string | number): string {
  const base = `${appId}:${path}`;
  if (sessionId === undefined || sessionId === null) {
    return base;
  }
  return `${base}#${sessionId.toString()}`;
}

/**
 * WebTag parts interface
 */
export interface WebTagParts {
  appId: string;
  path: string;
  sessionId?: string;
}

/**
 * Extract appId and path from webtag
 * @param webtag - WebView tag in format "appId:path#instance#session"
 *   (instance and session segments optional)
 * @returns Object with appId, path, and optional sessionId, or null if invalid format
 */
export function extractWebTag(webtag: string): WebTagParts | null {
  const separatorIndex = webtag.indexOf(':');
  if (separatorIndex === -1) {
    return null;
  }

  const appId = webtag.substring(0, separatorIndex);
  const pathWithSuffix = webtag.substring(separatorIndex + 1);
  const hashIndex = pathWithSuffix.indexOf('#');
  const path = hashIndex === -1 ? pathWithSuffix : pathWithSuffix.substring(0, hashIndex);
  // The session is always the LAST segment; anything between the path and it
  // is the page-instance id.
  const lastHashIndex = pathWithSuffix.lastIndexOf('#');
  const sessionId = lastHashIndex === -1 ? undefined : pathWithSuffix.substring(lastHashIndex + 1) || undefined;
  return { appId: appId, path: path, sessionId: sessionId };
}

/**
 * Add UI callback for WebView management
 */
export function addWebViewUiCallback(callback: (action: string, info: WebViewInfo) => void) {
  WebViewManager.addUiCallback(callback);
}

/**
 * Remove UI callback for WebView management
 */
export function removeWebViewUiCallback(callback: (action: string, info: WebViewInfo) => void) {
  WebViewManager.removeUiCallback(callback);
}

/**
 * Create WebView controller
 * @param webtag - WebView tag
 * @returns true if created successfully, false otherwise
 */
export function createWebViewController(webtag: string, optionsToken?: string, generation?: string): boolean {
  return WebViewManager.createWebview(webtag, optionsToken, generation);
}

/**
 * Find WebView controller (only find, don't create)
 * @param appId - LxApp ID
 * @param path - Page path
 * @returns WebView controller or null if not found
 */
export function findWebview(appId: string, path: string): webview.WebviewController | null {
  return WebViewManager.findWebview(appId, path);
}

/**
 * Destroy WebView controller
 * @param webtag - WebView tag
 * @returns true if destroyed successfully
 */
export function destroyWebViewController(webtag: string): boolean {
  const result = WebViewManager.destroyWebview(webtag);
  return result;
}

/**
 * Get WebView info by webtag
 */
export function getWebViewInfo(webtag: string): WebViewInfo | null {
  return WebViewManager.getWebViewInfo(webtag);
}

export function getWebViewCreateOptions(webtag: string): EffectiveWebViewCreateOptions {
  return WebViewManager.getEffectiveOptions(webtag);
}

export function getWebViewProfileRules(webtag: string): ProfileRules {
  return getWebViewCreateOptions(webtag).rules;
}

export function getWebViewEmbedPortInit(webtag: string): string {
  return getWebViewCreateOptions(webtag).embedPortInit;
}

export function isEphemeralDataMode(webtag: string): boolean {
  return getWebViewCreateOptions(webtag).dataMode === DATA_MODE_EPHEMERAL;
}

export function handleWebViewLoadError(
  webtag: string,
  nativeGeneration: string,
  pageEpoch: string,
  url: string,
  errorCode: number,
  description: string
): void {
  bindDefaultHostHooksIfNeeded();
  const callback = hostHooks.onLoadError;
  if (!callback) {
    return;
  }
  try {
    callback({ webtag, nativeGeneration, pageEpoch, url, errorCode, description });
  } catch (error) {
    hilog.error(DOMAIN, TAG, `Host hook onLoadError failed for ${webtag}: ${loggableUrl(url)}`);
  }
}

export function setWebViewHostHooks(hooks: WebViewHostHooks): void {
  hostHooks = {
    onControllerCreated: hooks.onControllerCreated,
    onControllerDestroyed: hooks.onControllerDestroyed,
    onNavigationPolicy: hooks.onNavigationPolicy,
    onDownloadStart: hooks.onDownloadStart,
    onLoadError: hooks.onLoadError,
    onPageBegin: hooks.onPageBegin,
    onDocumentCommit: hooks.onDocumentCommit,
    onPageEnd: hooks.onPageEnd,
    onLoadingEnded: hooks.onLoadingEnded,
    onRenderExited: hooks.onRenderExited,
    onPersonActed: hooks.onPersonActed
  };
  defaultHostHooksBound = true;
}

export function notifyWebViewControllerCreated(webtag: string, nativeViewToken: string): void {
  bindDefaultHostHooksIfNeeded();
  notifyControllerCreated(webtag, nativeViewToken);
}

export function notifyWebViewPageBegin(
  webtag: string,
  controller: webview.WebviewController,
  url: string
): string {
  return WebViewManager.pageBegin(webtag, controller, url);
}

export function notifyWebViewDocumentCommit(
  webtag: string,
  controller: webview.WebviewController,
  pageEpoch: string,
  url: string
): boolean {
  return WebViewManager.documentCommit(webtag, controller, pageEpoch, url);
}

export function notifyWebViewPageEnd(
  webtag: string,
  controller: webview.WebviewController,
  pageEpoch: string,
  url: string
): boolean {
  return WebViewManager.pageEnd(webtag, controller, pageEpoch, url);
}

export function notifyWebViewLoadingEnded(webtag: string, controller: webview.WebviewController): void {
  WebViewManager.loadingEnded(webtag, controller);
}

export function notifyWebViewRenderExited(
  webtag: string,
  controller: webview.WebviewController
): boolean {
  return WebViewManager.renderExited(webtag, controller);
}

export function handleWebViewNavigationPolicy(
  webtag: string,
  nativeViewToken: string,
  url: string,
  hasUserGesture: boolean,
  isMainFrame: boolean,
  sendsForm: boolean
): boolean {
  bindDefaultHostHooksIfNeeded();
  if (url.length === 0) {
    return false;
  }
  const callback = hostHooks.onNavigationPolicy;
  if (!callback) {
    return false;
  }
  try {
    return callback(webtag, nativeViewToken, url, hasUserGesture, isMainFrame, sendsForm) === true;
  } catch (error) {
    hilog.error(DOMAIN, TAG, `Host hook onNavigationPolicy failed for ${webtag}: ${loggableUrl(url)}`);
    return false;
  }
}

export function cookieFor(url: string): string {
  try {
    return webview.WebCookieManager.fetchCookieSync(url);
  } catch (_) {
    return '';
  }
}

export function handleWebViewDownloadStart(
  webtag: string,
  nativeViewToken: string,
  url: string,
  userAgent: string,
  contentDisposition: string,
  mimetype: string,
  contentLength: number
): void {
  bindDefaultHostHooksIfNeeded();
  const options = getWebViewCreateOptions(webtag);
  // Either way the creator is only told; ArkWeb performs no download itself.
  if ((!options.rules.downloads && !options.rules.reportsBlockedDownloads)
    || options.hasDownloadHandler !== true) {
    return;
  }

  const callback = hostHooks.onDownloadStart;
  if (!callback) {
    return;
  }

  const request: WebViewDownloadRequest = {
    webtag,
    nativeViewToken,
    url,
    userAgent,
    contentDisposition,
    mimetype,
    contentLength,
    cookie: options.rules.downloads ? cookieFor(url) : ''
  };

  try {
    callback(request);
  } catch (error) {
    hilog.error(DOMAIN, TAG, `Host hook onDownloadStart failed for ${webtag}: ${loggableUrl(url)}`);
  }
}

/**
 * Get all WebView infos (for UI containers that need to replay existing instances)
 * @returns Array of WebView infos
 */
export function getAllWebViewInfos(): WebViewInfo[] {
  return WebViewManager.getAllWebViewInfos();
}

/**
 * Load URL in WebView
 * @param webtag - WebView tag
 * @param url - URL to load
 * @returns true if URL loaded successfully
 */
export function loadUrl(webtag: string, url: string): boolean {
  return WebViewManager.loadUrl(webtag, url);
}

/**
 * Clear browsing data for WebView
 * @param webtag - WebView tag
 * @returns true if clearing succeeded
 */
export function clearBrowsingData(webtag: string): boolean {
  return WebViewManager.clearBrowsingData(webtag);
}

/**
 * Override or restore the user agent for a WebView.
 * @param webtag - WebView tag
 * @param mode - "default" or "custom"
 * @param userAgent - User agent string
 * @returns true if setting succeeded
 */
export function setUserAgentOverride(webtag: string, mode: string, userAgent: string): boolean {
  return WebViewManager.setUserAgentOverride(webtag, mode, userAgent);
}

/**
 * Capture a PNG screenshot of the WebView.
 * Result is delivered asynchronously via the native `onScreenshotResult` callback.
 */
export function captureScreenshot(webtag: string, requestIdStr: string): boolean {
  return WebViewManager.captureScreenshot(webtag, requestIdStr);
}

export function supportsWebViewNewWindows(webtag: string): boolean {
  const options = getWebViewCreateOptions(webtag);
  return options.rules.newWindowsWithoutHandler || options.hasNewWindowHandler;
}

export function handleWebViewNewWindowPolicy(
  webtag: string,
  nativeViewToken: string,
  url: string
): number {
  const target = url.trim();
  if (target.length === 0 || !supportsWebViewNewWindows(webtag)) {
    return 0;
  }
  try {
    return hostOnNewWindowPolicy(webtag, nativeViewToken, target);
  } catch (error) {
    hilog.error(DOMAIN, TAG, `onNewWindowPolicy failed for ${webtag}: ${loggableUrl(url)}`);
    return 0;
  }
}

export function registerFullScreenExitHandler(
  webtag: string,
  handler: FullScreenExitHandler | null
): void {
  WebViewManager.setFullScreenExitHandler(webtag, handler);
}

export function dismissWebJsDialogs(webtag: string): boolean {
  return WebViewManager.dismissJsDialogs(webtag);
}

export function loggableUrl(url: string): string {
  const parts = url.trim().match(/^([a-zA-Z][a-zA-Z0-9+.-]*):(?:\/\/([^\/?#\\]*))?/);
  if (!parts) {
    return '?';
  }
  const scheme = parts[1].toLowerCase();
  if ((scheme === 'lx' || scheme === 'lingxia') && parts[2] !== undefined) {
    return url.trim().split(/[?#]/, 1)[0];
  }
  if (!parts[2] || scheme === 'file' || scheme === 'data' || scheme === 'blob') {
    return scheme + ':';
  }
  const server = parts[2].slice(parts[2].lastIndexOf('@') + 1);
  const host = server.match(/^(\[[a-fA-F0-9:.]+\]|[^:\s]+)(?::[0-9]*)?$/);
  return host ? `${scheme}://${host[1]}` : scheme + ':';
}

export function exitWebFullscreen(webtag: string): boolean {
  return WebViewManager.exitFullScreen(webtag);
}

export function reloadWebView(webtag: string): boolean {
  return WebViewManager.command(webtag, 'reload', (controller) => controller.refresh());
}

export function webViewBack(webtag: string): boolean {
  return WebViewManager.command(webtag, 'back', (controller) => controller.backward());
}

/** The step of Back in a browser, past the addresses that `failed`; 0 without a page before. */
export function stepBackPastErrors(controller: webview.WebviewController, failed: string[]): number {
  if (failed.length === 0) {
    return controller.accessBackward() ? -1 : 0;
  }
  const entries = controller.getBackForwardEntries();
  const history: string[] = [];
  for (let index = 0; index <= entries.currentIndex; index++) {
    history.push(entries.getItemAtIndex(index).historyRawUrl);
  }
  return hostStepBackPastErrors(history, failed);
}

/** `failed` has one address a line. */
export function webViewBackPastErrors(webtag: string, failed: string): boolean {
  return WebViewManager.command(webtag, 'back', (controller) => {
    const step = stepBackPastErrors(controller, failed.split('\n'));
    if (step < 0) {
      controller.backOrForward(step);
    }
  });
}

/** The history begins with the document now shown. */
export function forgetWebViewHistory(webtag: string): boolean {
  return WebViewManager.command(webtag, 'forgetHistory', (controller) => {
    controller.clearHistory();
    const generation = WebViewManager.getGenerationForController(webtag, controller);
    if (generation) {
      hostNotifyWebViewState(webtag, generation, controller.getUrl() ?? '', controller.getTitle() ?? '', false, false);
    }
  });
}
