import { hilog } from '@kit.PerformanceAnalysisKit';
import { webview } from '@kit.ArkWeb';
import {
  handleWebViewDownloadStart as coreHandleWebViewDownloadStart,
  handleWebViewLoadError as coreHandleWebViewLoadError,
  handleWebViewNavigationPolicy as coreHandleWebViewNavigationPolicy,
  handleWebViewNewWindowPolicy as coreHandleWebViewNewWindowPolicy,
  supportsWebViewNewWindows as coreSupportsWebViewNewWindows,
  registerFullScreenExitHandler as coreRegisterFullScreenExitHandler,
  exitWebFullscreen as coreExitWebFullscreen,
  reloadWebView as coreReloadWebView,
  webViewBack as coreWebViewBack,
  webViewBackPastErrors as coreWebViewBackPastErrors,
  forgetWebViewHistory as coreForgetWebViewHistory,
  dismissWebJsDialogs as coreDismissWebJsDialogs,
  notifyWebViewControllerCreated as coreNotifyWebViewControllerAttached,
  notifyWebViewDocumentCommit as coreNotifyWebViewDocumentCommit,
  notifyWebViewPageBegin as coreNotifyWebViewPageBegin,
  notifyWebViewPageEnd as coreNotifyWebViewPageEnd,
  notifyWebViewLoadingEnded as coreNotifyWebViewLoadingEnded,
  notifyWebViewRenderExited as coreNotifyWebViewRenderExited,
  WebViewInfo,
  WebTagParts,
  WebViewManager as CoreWebViewManager,
  extractWebTag,
  isEphemeralDataMode as coreIsEphemeralDataMode,
  getWebViewEmbedPortInit as coreGetWebViewEmbedPortInit,
  getWebViewProfileRules as coreGetWebViewProfileRules,
  ProfileRules,
  toWebTag
} from './WebViewCore';
import {
  getOrCreateEmbedManager,
  setEmbedController,
  teardownEmbedManager,
  pauseAllComponents,
  resumeAllComponents
} from './NativeComponents/NativeBridgeInternal';
import { NativeComponentEmbedManager } from './NativeComponents/NativeComponentEmbed';

const DOMAIN = 0x0000;
const TAG = 'LingXia.WebView';

export { WebViewInfo, WebTagParts, extractWebTag, toWebTag };

/**
 * SDK-side WebView manager adapter.
 * Core lifecycle/registry lives in WebViewCore (generated from lingxia-webview),
 * while embed manager wiring remains in lxapp SDK.
 */
export class WebViewManager {
  static getController(logicalTag: string): webview.WebviewController | undefined {
    return CoreWebViewManager.getController(logicalTag);
  }

  static addUiCallback(callback: (action: string, info: WebViewInfo) => void): void {
    CoreWebViewManager.addUiCallback(callback);
  }

  static removeUiCallback(callback: (action: string, info: WebViewInfo) => void): void {
    CoreWebViewManager.removeUiCallback(callback);
  }

  static createWebview(webtag: string, optionsToken?: string, generation?: string): boolean {
    return CoreWebViewManager.createWebview(webtag, optionsToken, generation);
  }

  static findBrowserWebview(tabId: string): webview.WebviewController | null {
    return CoreWebViewManager.findBrowserWebview(tabId);
  }

  static findWebview(appId: string, path: string): webview.WebviewController | null {
    return CoreWebViewManager.findWebview(appId, path);
  }

  static setJsDialogDismisser(webtag: string, dismiss: () => void): void {
    CoreWebViewManager.setJsDialogDismisser(webtag, dismiss);
  }

  static clearJsDialogDismisser(webtag: string, dismiss: () => void): void {
    CoreWebViewManager.clearJsDialogDismisser(webtag, dismiss);
  }

  static getGenerationForController(webtag: string, controller: webview.WebviewController): string {
    return CoreWebViewManager.getGenerationForController(webtag, controller);
  }

  static pageBegin(webtag: string, controller: webview.WebviewController, url: string): string {
    return coreNotifyWebViewPageBegin(webtag, controller, url);
  }

  static documentCommit(
    webtag: string,
    controller: webview.WebviewController,
    pageEpoch: string,
    url: string
  ): boolean {
    return coreNotifyWebViewDocumentCommit(webtag, controller, pageEpoch, url);
  }

  static pageEnd(
    webtag: string,
    controller: webview.WebviewController,
    pageEpoch: string,
    url: string
  ): boolean {
    return coreNotifyWebViewPageEnd(webtag, controller, pageEpoch, url);
  }

  static loadingEnded(webtag: string, controller: webview.WebviewController): void {
    coreNotifyWebViewLoadingEnded(webtag, controller);
  }

  static personActed(webtag: string, controller: webview.WebviewController, byEngine: boolean): void {
    CoreWebViewManager.personActed(webtag, controller, byEngine);
  }

  static renderExited(webtag: string, controller: webview.WebviewController): boolean {
    return coreNotifyWebViewRenderExited(webtag, controller);
  }

  static destroyWebview(webtag: string, generation?: string): boolean {
    // A stale destroy must leave the successor's embed manager alone too.
    if (!CoreWebViewManager.isStaleDestroy(webtag, generation)) {
      const extracted = extractWebTag(webtag);
      const logicalTag = extracted ? toWebTag(extracted.appId, extracted.path) : webtag;
      teardownEmbedManager(logicalTag);
    }
    return CoreWebViewManager.destroyWebview(webtag, generation);
  }

  static consumeDocumentLoad(webtag: string, controller: webview.WebviewController, url: string, isMainFrame: boolean): boolean {
    return CoreWebViewManager.consumeDocumentLoad(webtag, controller, url, isMainFrame);
  }

  static loadUrl(webtag: string, url: string): boolean {
    return CoreWebViewManager.loadUrl(webtag, url);
  }

  static clearBrowsingData(webtag: string): boolean {
    return CoreWebViewManager.clearBrowsingData(webtag);
  }

  static setUserAgentOverride(webtag: string, mode: string, userAgent: string): boolean {
    return CoreWebViewManager.setUserAgentOverride(webtag, mode, userAgent);
  }

  static captureScreenshot(webtag: string, requestIdStr: string): boolean {
    return CoreWebViewManager.captureScreenshot(webtag, requestIdStr);
  }

  static getWebViewInfo(webtag: string): WebViewInfo | null {
    return CoreWebViewManager.getWebViewInfo(webtag);
  }

  static setWebViewVisibility(appId: string, path: string, visible: boolean): boolean {
    const webtag = toWebTag(appId, path);
    const info = CoreWebViewManager.getWebViewInfo(webtag);
    if (!info) {
      return false;
    }

    CoreWebViewManager.setWebViewVisibility(appId, path, visible);

    if (visible) {
      resumeAllComponents(webtag);
    } else {
      pauseAllComponents(webtag);
    }
    return true;
  }

  static pauseAllComponentsByAppId(appId: string): void {
    hilog.info(DOMAIN, TAG, `pauseAllComponentsByAppId: ${appId}`);
    const infos = CoreWebViewManager.getAllWebViewInfos();
    infos.forEach((info: WebViewInfo) => {
      const extracted = extractWebTag(info.webtag);
      if (extracted && extracted.appId === appId) {
        hilog.info(DOMAIN, TAG, `Pausing components for webtag: ${info.webtag}`);
        pauseAllComponents(info.webtag);
      }
    });
  }

  static getAllWebViewInfos(): WebViewInfo[] {
    return CoreWebViewManager.getAllWebViewInfos();
  }

  static enableDebugging(): void {
    CoreWebViewManager.enableDebugging();
  }
}

export function addWebViewUiCallback(callback: (action: string, info: WebViewInfo) => void): void {
  WebViewManager.addUiCallback(callback);
}

export function removeWebViewUiCallback(callback: (action: string, info: WebViewInfo) => void): void {
  WebViewManager.removeUiCallback(callback);
}

export function createWebViewController(webtag: string, optionsToken?: string, generation?: string): boolean {
  return WebViewManager.createWebview(webtag, optionsToken, generation);
}

export function findWebview(appId: string, path: string): webview.WebviewController | null {
  return WebViewManager.findWebview(appId, path);
}

export function destroyWebViewController(webtag: string, generation?: string): boolean {
  return WebViewManager.destroyWebview(webtag, generation);
}

export function getWebviewGeneration(webtag: string): string {
  return CoreWebViewManager.getGeneration(webtag);
}

export function getWebViewInfo(webtag: string): WebViewInfo | null {
  return WebViewManager.getWebViewInfo(webtag);
}

export function profileRules(webtag: string): ProfileRules {
  return coreGetWebViewProfileRules(webtag);
}

export function embedPortInit(webtag: string): string {
  return coreGetWebViewEmbedPortInit(webtag);
}

export function isEphemeralDataMode(webtag: string): boolean {
  return coreIsEphemeralDataMode(webtag);
}

export function handleWebViewNavigationPolicy(
  webtag: string,
  nativeViewToken: string,
  url: string,
  hasUserGesture: boolean,
  isMainFrame: boolean,
  sendsForm: boolean
): boolean {
  return coreHandleWebViewNavigationPolicy(webtag, nativeViewToken, url, hasUserGesture, isMainFrame, sendsForm);
}

export function handleWebViewLoadError(
  webtag: string,
  nativeGeneration: string,
  pageEpoch: string,
  url: string,
  errorCode: number,
  description: string
): void {
  coreHandleWebViewLoadError(webtag, nativeGeneration, pageEpoch, url, errorCode, description);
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
  coreHandleWebViewDownloadStart(
    webtag,
    nativeViewToken,
    url,
    userAgent,
    contentDisposition,
    mimetype,
    contentLength
  );
}

export function notifyWebViewControllerAttached(webtag: string, nativeViewToken: string): void {
  coreNotifyWebViewControllerAttached(webtag, nativeViewToken);
}

export function getAllWebViewInfos(): WebViewInfo[] {
  return WebViewManager.getAllWebViewInfos();
}

export function loadData(webtag: string, generation: string, data: string, baseUrl: string, historyUrl: string): boolean {
  return CoreWebViewManager.loadData(webtag, generation, data, baseUrl, historyUrl);
}

export function loadUrl(webtag: string, url: string): boolean {
  return WebViewManager.loadUrl(webtag, url);
}

export function clearBrowsingData(webtag: string): boolean {
  return WebViewManager.clearBrowsingData(webtag);
}

export function setUserAgentOverride(webtag: string, mode: string, userAgent: string): boolean {
  return WebViewManager.setUserAgentOverride(webtag, mode, userAgent);
}

export function captureScreenshot(webtag: string, requestIdStr: string): boolean {
  return WebViewManager.captureScreenshot(webtag, requestIdStr);
}

export function supportsWebViewNewWindows(webtag: string): boolean {
  return coreSupportsWebViewNewWindows(webtag);
}

export function handleWebViewNewWindowPolicy(
  webtag: string,
  nativeViewToken: string,
  url: string
): number {
  return coreHandleWebViewNewWindowPolicy(webtag, nativeViewToken, url);
}

export function registerFullScreenExitHandler(
  webtag: string,
  handler: FullScreenExitHandler | null
): void {
  coreRegisterFullScreenExitHandler(webtag, handler);
}

export function dismissWebJsDialogs(webtag: string): boolean {
  return coreDismissWebJsDialogs(webtag);
}

export function exitWebFullscreen(webtag: string): boolean {
  return coreExitWebFullscreen(webtag);
}

export function reloadWebView(webtag: string): boolean {
  return coreReloadWebView(webtag);
}

export function webViewBack(webtag: string): boolean {
  return coreWebViewBack(webtag);
}

export function webViewBackPastErrors(webtag: string, failed: string): boolean {
  return coreWebViewBackPastErrors(webtag, failed);
}

export function forgetWebViewHistory(webtag: string): boolean {
  return coreForgetWebViewHistory(webtag);
}

export function getWebViewEmbedManager(webtag: string): NativeComponentEmbedManager {
  const extracted = extractWebTag(webtag);
  const logicalTag = extracted ? toWebTag(extracted.appId, extracted.path) : webtag;
  const manager = getOrCreateEmbedManager(logicalTag);

  const controller = CoreWebViewManager.getController(logicalTag);
  if (controller) {
    setEmbedController(logicalTag, controller);
  }

  return manager;
}

export function pauseWebViewComponents(webtag: string): void {
  const extracted = extractWebTag(webtag);
  const logicalTag = extracted ? toWebTag(extracted.appId, extracted.path) : webtag;
  pauseAllComponents(logicalTag);
}

export function resumeWebViewComponents(webtag: string): void {
  const extracted = extractWebTag(webtag);
  const logicalTag = extracted ? toWebTag(extracted.appId, extracted.path) : webtag;
  resumeAllComponents(logicalTag);
}

export function pauseAllComponentsByAppId(appId: string): void {
  WebViewManager.pauseAllComponentsByAppId(appId);
}
