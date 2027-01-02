import { hilog } from '@kit.PerformanceAnalysisKit';
import { LxApp } from '../lxapp/LxApp';
import { Lingxia } from './Lingxia';
import { LxLog } from './LxLog';
import { NativeExtensions } from './NativeExtensions';
import { LxAppDevice } from '../lxapp/APIs/LxAppDevice';
import { LxAppMedia } from '../lxapp/APIs/LxAppMedia';
import { LxAppScan } from '../lxapp/APIs/LxAppScan';
import { LxAppContainer } from '../lxapp/LxAppContainer';
import { LxAppNavigation } from '../lxapp/LxAppNavigation';
import { FloatSurfaceWindowManager } from '../lxapp/APIs/surface/FloatSurfaceWindow';
import { LxAppSurface } from '../lxapp/APIs/LxAppSurface';
import { LxAppBrowserManager } from '../lxapp/LxAppBrowser';
import { LxAppFile } from '../lxapp/APIs/LxAppFile';
import { LxAppShare } from '../lxapp/APIs/LxAppShare';
import { LxAppClipboard } from '../lxapp/APIs/LxAppClipboard';
import { LxAppNotification } from '../lxapp/APIs/LxAppNotification';
import { LxAppWifi } from '../lxapp/APIs/LxAppWifi';
import { LxAppNetwork } from '../lxapp/APIs/LxAppNetwork';
import { LxAppCapsule } from '../lxapp/APIs/LxAppCapsule';
import { LxAppAudio } from '../lxapp/APIs/LxAppAudio';
import {
  createWebViewController,
  destroyWebViewController,
  loadUrl,
  loadData,
  clearBrowsingData,
  setUserAgentOverride,
  captureScreenshot,
  exitWebFullscreen,
  reloadWebView,
  webViewBack,
  webViewBackPastErrors,
  forgetWebViewHistory,
  dismissWebJsDialogs
} from '../lxapp/WebViewBridge';
import { clearSharedWebData } from '../lxapp/WebSharedData';
import { captureAppScreenshot } from './AppScreenshot';
import { setKeepScreenOn } from './DisplayAwake';
import { animationTypeFromInt } from '../lxapp/NavigationBar';
import { PermissionManager } from './PermissionManager';
import { LxNativeVideoPlayer } from '../lxapp/APIs/media/player/LxNativeVideoPlayer';
import { updateNativeComponentProps } from '../lxapp/NativeComponents/NativeBridgeInternal';
import { completeWebFileChooserRequest } from '../lxapp/WebFileChooserBridge';
import { GpuPages } from '../view/GpuPages';
import { GpuOverlays } from '../view/GpuOverlays';
import { HostOverlays } from '../lxapp/HostOverlays';
import { AsideRegionModel } from '../lxapp/AsideRegion';
import { hostRolesChanged } from '../lxapp/HostRole';
import { displayLanguageChanged } from './DisplayLanguageResources';
import { getCurrentLxapp, getLxappSessionId, onCallback, openAsideBrowserTab, openBrowserTab, type CurrentLxApp } from 'liblingxia.so';

const DOMAIN = 0x0000;
const TAG = 'LingXia.NativeBridge';

/**
 * Chrome update arrived before a container was hosting the lxapp. Rust keeps the
 * patch and the first presenter reads it, so this must stay separable from the
 * generic failure code (mirrors PRESENTER_UNAVAILABLE_CODE in rust).
 */
const PRESENTER_UNAVAILABLE = '1001';

// UI Event Constants
export const UI_EVENT_TABBAR_CLICK = 0;
export const UI_EVENT_CAPSULE_CLICK = 1;
export const UI_EVENT_NAVIGATION_CLICK = 2;
export const UI_EVENT_BACK_PRESS = 3;
export const UI_EVENT_PULL_DOWN_REFRESH = 4;

// UI Event Data Constants
export const CAPSULE_ACTION_CLOSE = "close";
export const CAPSULE_ACTION_CLEAN_CACHE_RESTART = "clean_cache_restart";
export const CAPSULE_ACTION_RESTART = "restart";
export const CAPSULE_ACTION_UNINSTALL = "uninstall";
export const NAVIGATION_ACTION_BACK = "back";
export const NAVIGATION_ACTION_HOME = "home";

function parseBoolean(value: Object | undefined, defaultValue: boolean): boolean {
  if (value === undefined || value === null) {
    return defaultValue;
  }
  if (typeof value === 'boolean') {
    return value;
  }
  const normalized = String(value).toLowerCase().trim();
  if (normalized === 'true' || normalized === '1' || normalized === 'yes') {
    return true;
  }
  if (normalized === 'false' || normalized === '0' || normalized === 'no') {
    return false;
  }
  return defaultValue;
}

function parseSessionId(value: Object | undefined): number | null {
  if (value === undefined || value === null) {
    return null;
  }
  const parsed = Number(value);
  if (!Number.isFinite(parsed) || parsed <= 0) {
    return null;
  }
  return Math.trunc(parsed);
}

/**
 * Native Bridge - Internal callback manager
 * Handles all native-to-ArkTS communication
 */
class NativeBridge {
  private static callbacks: Map<string, Function> = new Map();
  private static instance: NativeBridge | null = null;

  private constructor() {
    this.registerDefaultCallbacks();
  }

  public static getInstance(): NativeBridge {
    if (!NativeBridge.instance) {
      NativeBridge.instance = new NativeBridge();
    }
    return NativeBridge.instance;
  }

  /**
   * Register default callbacks that native layer can call
   */
  private registerDefaultCallbacks(): void {
    // Core LxApp functions
    // `webtag` names the page instance to present.
    this.register('openLxApp', (
      appId: string,
      webtag: string,
      sessionIdRaw?: Object,
      openModeRaw?: Object,
      modePayloadRaw?: Object
    ) => {
      const sessionId = parseSessionId(sessionIdRaw);
      if (sessionId === null) {
        LxLog.e(TAG, `openLxApp missing/invalid sessionId: appId=${appId}`);
        return false;
      }
      const openMode = openModeRaw !== undefined ? Number(openModeRaw) : 0;
      const modePayload = typeof modePayloadRaw === 'string' ? modePayloadRaw : '';
      LxApp.showLxApp(appId, webtag, sessionId, Number.isFinite(openMode) ? openMode : 0, modePayload);
      return true;
    });

    this.register('gpuPageEvent', (token: string, kind: string, payload: string) => {
      return GpuPages.event(token, kind, payload);
    });

    this.register('gpuPageWindowOrigin', (webTag: string, callbackId: string): void => {
      const origin = GpuOverlays.pageWindowOrigin(webTag, FloatSurfaceWindowManager.windowForPage(webTag));
      onCallback(callbackId, origin.length > 0, origin);
    });

    this.register('inputReceiverAt', (x: string, y: string, callbackId: string): void => {
      const answer = GpuOverlays.inputReceiverAt(Number(x), Number(y), FloatSurfaceWindowManager.focusedWindow());
      onCallback(callbackId, answer.length > 0, answer);
    });

    this.register('inputWindowAt', (x: string, y: string, callbackId: string): void => {
      const answer = GpuOverlays.inputWindowAt(Number(x), Number(y), FloatSurfaceWindowManager.focusedWindow());
      onCallback(callbackId, answer.length > 0, answer);
    });

    this.register('hostOverlayPress', (key: string) => {
      return HostOverlays.press(key);
    });

    this.register('closeLxApp', (appId: string, sessionIdRaw?: Object) => {
      const sessionId = parseSessionId(sessionIdRaw);
      if (sessionId === null) {
        LxLog.e(TAG, `closeLxApp missing/invalid sessionId: appId=${appId}`);
        return false;
      }
      LxApp.closeLxAppWithSession(appId, sessionId);
      return true;
    });

    this.register('exitApp', () => {
      const context = Lingxia.context;
      if (!context) {
        LxLog.e(TAG, 'exitApp failed: UIAbility context not available');
        return false;
      }

      context.terminateSelf().catch((error: Error) => {
        LxLog.e(TAG, `exitApp failed: ${error.message}`, error);
      });
      return true;
    });

    // Navigate to the page instance `webtag` names, with animation type
    // 0=None, 1=Forward, 2=Backward
    this.register('navigate', (appId: string, webtag: string, animationType: number) => {
      // Use helper function from NavigationBar to convert int to enum
      const animType = animationTypeFromInt(animationType);
      if (animType === null) {
        LxLog.e(TAG, `Invalid animation type: ${animationType}`);
        return false;
      }

      // Call LxApp.navigate with enum
      return LxApp.navigate(appId, webtag, animType);
    });

    this.register('activateBrowserTab', (tabId: string, callbackId: string) => {
      try {
        const shown: boolean = LxAppBrowserManager.show(tabId);
        onCallback(callbackId, shown, shown ? '{}' : '1000');
      } catch (_) {
        onCallback(callbackId, false, '1000');
      }
      return true;
    });

    this.register('openExternal', (url: string, callbackId: string): boolean => {
      return Lingxia.openExternal(url, callbackId);
    });

    this.register('closeBrowserTab', (tabId: string, callbackId: string) => {
      try {
        const known: boolean = LxAppBrowserManager.hasTab(tabId);
        if (known) {
          LxAppBrowserManager.closeTab(tabId);
        }
        onCallback(callbackId, known, known ? '{}' : '1000');
      } catch (_) {
        onCallback(callbackId, false, '1000');
      }
      return true;
    });

    // Open a URL in the in-app browser, or externally when the browser is off.
    // Answers `callbackId` with the opened tab id, or '' when it went external.
    this.register('launchWithUrl', (
      url: string,
      target: string,
      ownerAppId: string,
      ownerSessionIdRaw: Object,
      callbackId: string
    ) => {
      const answer = (tabId: string | null): boolean => {
        if (tabId === null) {
          onCallback(callbackId, false, '1000');
        } else {
          onCallback(callbackId, true, tabId);
        }
        return true;
      };
      // "self", "new_browser_tab" and "aside" open inside the in-app browser;
      // an aside tab carries the flag for compact one-row group chrome.
      const isAside = target === 'aside';
      const inAppBrowserTarget = target === 'self' || target === 'new_browser_tab' || isAside;
      if (!inAppBrowserTarget) {
        Lingxia.launchWithUrl(url);
        return answer('');
      }

      if ((Lingxia.capabilities & Lingxia.CAP_BROWSER) === 0) {
        hilog.info(DOMAIN, TAG, 'launchWithUrl target=in_app: browser capability disabled; opening externally');
        Lingxia.launchWithUrl(url);
        return answer('');
      }

      const normalizedUrl = String(url ?? '').trim();
      if (!normalizedUrl) {
        LxLog.e(TAG, 'launchWithUrl target=in_app failed: empty url');
        return answer(null);
      }

      const current: CurrentLxApp | null = getCurrentLxapp();
      const fallbackOwnerAppId: string = current?.appid ?? '';
      const resolvedOwnerAppId: string = String(ownerAppId ?? '').trim() || fallbackOwnerAppId;
      const parsedOwnerSessionId = parseSessionId(ownerSessionIdRaw);
      const resolvedOwnerSessionId: number = (() => {
        if (parsedOwnerSessionId !== null) {
          return parsedOwnerSessionId;
        }
        if (current && current.appid === resolvedOwnerAppId && Number(current.sessionId) > 0) {
          return Number(current.sessionId);
        }
        return resolvedOwnerAppId ? Number(getLxappSessionId(resolvedOwnerAppId)) : 0;
      })();

      if (!resolvedOwnerAppId || !Number.isFinite(resolvedOwnerSessionId) || resolvedOwnerSessionId <= 0) {
        LxLog.e(TAG, `launchWithUrl target=in_app failed: invalid owner appId=${resolvedOwnerAppId} session=${resolvedOwnerSessionId}`);
        return answer(null);
      }

      const tabId: string | null = isAside
        ? openAsideBrowserTab(resolvedOwnerAppId, Math.trunc(resolvedOwnerSessionId), normalizedUrl)
        : openBrowserTab(resolvedOwnerAppId, Math.trunc(resolvedOwnerSessionId), normalizedUrl);
      if (!tabId || tabId.trim().length === 0) {
        LxLog.e(TAG, 'launchWithUrl target=in_app failed: openBrowserTab returned empty tabId');
        return answer(null);
      }

      if (!LxAppBrowserManager.show(tabId, normalizedUrl)) {
        LxLog.e(TAG, `launchWithUrl target=in_app: tab ${tabId} opened but not shown`);
      }
      return answer(tabId);
    });

    // WebView management
    this.register('createWebViewController', (webtag: string, optionsToken?: string, generation?: string) => {
      return createWebViewController(webtag, optionsToken, generation);
    });

    this.register('destroyWebViewController', (webtag: string, generation?: string) => {
      return destroyWebViewController(webtag, generation);
    });

    this.register('loadData', (webtag: string, generation: string, data: string, baseUrl: string, historyUrl: string) => {
      return loadData(webtag, generation, data, baseUrl, historyUrl);
    });

    // WebView URL loading
    this.register('loadUrl', (webtag: string, url: string) => {
      return loadUrl(webtag, url);
    });

    // WebView data management
    this.register('clearBrowsingData', (webtag: string) => {
      return clearBrowsingData(webtag);
    });

    this.register('clearSharedWebData', (what: string, callbackId: string) => {
      clearSharedWebData(what, callbackId);
      return true;
    });

    // WebView user agent
    this.register('setUserAgentOverride', (webtag: string, mode: string, userAgent: string) => {
      return setUserAgentOverride(webtag, mode, userAgent);
    });

    // WebView screenshot (returns true on dispatch; bytes flow back asynchronously)
    this.register('captureScreenshot', (webtag: string, requestIdStr: string) => {
      return captureScreenshot(webtag, requestIdStr);
    });

    this.register('exitWebFullscreen', (webtag: string) => {
      return exitWebFullscreen(webtag);
    });

    this.register('reloadWebView', (webtag: string) => {
      return reloadWebView(webtag);
    });

    this.register('webViewBack', (webtag: string) => {
      return webViewBack(webtag);
    });

    this.register('webViewBackPastErrors', (webtag: string, failed: string) => {
      return webViewBackPastErrors(webtag, failed);
    });

    this.register('forgetWebViewHistory', (webtag: string) => {
      return forgetWebViewHistory(webtag);
    });

    this.register('dismissWebJsDialogs', (webtag: string) => {
      return dismissWebJsDialogs(webtag);
    });

    // App/window screenshot — entire host window contents, not a single WebView.
    this.register('captureAppScreenshot', (callbackIdStr: string) => {
      return captureAppScreenshot(callbackIdStr);
    });

    this.register('setKeepScreenOn', (on: string) => {
      setKeepScreenOn(on === 'true');
    });

    this.register('completeWebFileChooserRequest', (requestId: string, selectedJson: string): boolean => {
      return completeWebFileChooserRequest(requestId, selectedJson);
    });

    this.register('presentSurface', (
      id: string,
      appId: string,
      ownerSessionId: string,
      content: string,
      webTag: string,
      pageInstanceId: string,
      url: string,
      kind: string,
	      width: string,
	      height: string,
	      widthRatio: string,
	      heightRatio: string,
	      position: string,
	      role: string,
	      closeButton: string,
	      dismissOnOutside: string,
	      modal: string
	    ): boolean => {
	      return LxAppSurface.present(
	        id,
	        appId,
        ownerSessionId,
        content,
        webTag,
        pageInstanceId,
        url,
        kind,
        width,
	        height,
	        widthRatio,
	        heightRatio,
	        position,
	        role,
	        closeButton,
	        dismissOnOutside,
	        modal
	      );
	    });

    this.register('presentLayout', (windowId: string, layoutJson: string): boolean => {
      return LxAppSurface.presentLayout(windowId, layoutJson);
    });

	    this.register('closeSurface', (id: string, appId: string, reason: string): boolean => {
	      return LxAppSurface.close(id, appId, reason);
    });

    this.register('showSurface', (id: string, appId: string): boolean => {
      return LxAppSurface.show(id, appId);
    });

    this.register('hideSurface', (id: string, appId: string): boolean => {
      return LxAppSurface.hide(id, appId);
    });

    this.register('openManagedPanel', (surfaceId: string, appId: string, edge: string, callbackId: string) => {
      let opened: boolean = false;
      try {
        opened = LxAppSurface.openManagedPanel(surfaceId, appId, edge);
      } catch (_) {
        opened = false;
      }
      onCallback(callbackId, opened, opened ? '{}' : '1000');
      return true;
    });

    this.register('closeManagedPanel', (surfaceId: string, callbackId: string) => {
      let closed: boolean = false;
      try {
        closed = LxAppSurface.closeManagedPanel(surfaceId);
      } catch (_) {
        closed = false;
      }
      onCallback(callbackId, closed, closed ? '{}' : '1000');
      return true;
    });

    // Home page first render — dismiss the startup splash layer
    this.register('onHomeFirstReady', (): boolean => {
      LxAppNavigation.dismissSplash();
      return true;
    });

    // Home page first render, with a campaign to show first: the same layer
    // stays up, carrying the host's art and a countdown, then lifts itself.
    this.register('showSplashCampaign', (imagePath: string, durationMs: string): boolean => {
      LxAppNavigation.showCampaign(imagePath, Number.parseInt(durationMs, 10));
      return true;
    });

    // The app's own appearance, pushed down so the *next* launch frame — drawn
    // by the system before any code runs — resolves the same bucket.
    this.register('setHostColorMode', (mode: string): boolean => {
      Lingxia.setHostColorMode(mode);
      return true;
    });

    // Rust's background callbacks for this transition have all returned.
    this.register('endBackgroundGrace', (token: string): boolean => {
      Lingxia.endBackgroundGrace(Number.parseInt(token, 10));
      return true;
    });

    // Update TabBar APIs
    this.register('updateTabBarUI', (appId: string): boolean => {
      try {
        const success = LxAppContainer.updateTabBarUI(appId);
        if (success) {
          hilog.info(DOMAIN, TAG, `TabBar UI updated successfully for ${appId}`);
        } else {
          hilog.warn(DOMAIN, TAG, `Failed to find active container for TabBar update: ${appId}`);
        }
        return success;
      } catch (error) {
        LxLog.e(TAG, `Failed to update TabBar UI: ${error}`);
        return false;
      }
    });

    this.register('updateTabBarUIAsync', (callbackId: string, appId: string): void => {
      try {
        // Completion-gated: the callback fires only after the frame that
        // applied the hide/show has committed, so the JS promise resolves
        // when the TabBar has actually changed on screen.
        LxAppContainer.updateTabBarUIAsync(appId, (updated: boolean): void => {
          if (updated) {
            hilog.info(DOMAIN, TAG, `TabBar UI updated for ${appId}`);
            onCallback(callbackId, true, '{}');
          } else {
            hilog.warn(DOMAIN, TAG, `No active container for TabBar update: ${appId}`);
            onCallback(callbackId, false, PRESENTER_UNAVAILABLE);
          }
        });
      } catch (error) {
        LxLog.e(TAG, `Failed to update TabBar UI: ${error}`);
        onCallback(callbackId, false, '1000');
      }
    });

    // NavigationBar APIs
    this.register('refreshNavBar', (appId: string): boolean => {
      return LxAppContainer.refreshNavBar(appId);
    });

    this.register('applyLxAppAppearance', (appId: string, dark: string): boolean => {
      LxAppBrowserManager.applyAppearance(appId, dark === 'true');
      return LxAppContainer.applyAppearance(appId, dark === 'true');
    });

    this.register('hostRolesChanged', (): boolean => {
      hostRolesChanged();
      AsideRegionModel.hostRolesChanged();
      return true;
    });

    this.register('displayLanguageChanged', (): boolean => {
      displayLanguageChanged();
      return true;
    });

    this.register('updateOrientationUI', (appId: string): boolean => {
      return Lingxia.updateOrientationUI(appId);
    });

    this.register('getScreenInfo', (callbackId: string): void => {
      LxAppDevice.getScreenInfo(callbackId);
    });

    this.register('getCapsuleRect', (callbackId: string, appId: string): void => {
      LxAppCapsule.getCapsuleRect(callbackId, appId);
    });
    this.register('getImmersiveTabBarInset', (callbackId: string, appId: string): void => {
      LxAppCapsule.getImmersiveTabBarInset(callbackId, appId);
    });

    this.register('chooseFile', (
      callbackId: string,
      multiple: string,
      title: string,
      startIn: string,
      filtersJson: string
    ): boolean => {
      return LxAppFile.chooseFile(callbackId, multiple, title, startIn, filtersJson);
    });

    this.register('chooseDirectory', (
      callbackId: string,
      title: string,
      startIn: string
    ): boolean => {
      return LxAppFile.chooseDirectory(callbackId, title, startIn);
    });

    this.register('readFileReference', (
      callbackId: string,
      reference: string,
      destPath: string,
      maxBytes: string
    ): boolean => {
      return LxAppFile.readFileReference(callbackId, reference, destPath, maxBytes);
    });

    this.register('fileHandleCall', (
      callbackId: string,
      op: string,
      argsJson: string
    ): boolean => {
      return LxAppFile.fileHandleCall(callbackId, op, argsJson);
    });

    this.register('share', (
      title: string,
      text: string,
      url: string,
      filesJson: string,
      callbackId: string
    ): boolean => {
      return LxAppShare.share(title, text, url, filesJson, callbackId);
    });

    this.register('clipboardWrite', (kind: string, payload: string, callbackId: string): boolean => {
      return LxAppClipboard.write(kind, payload, callbackId);
    });

    this.register('clipboardRead', (kind: string, imageOutputPath: string, callbackId: string): boolean => {
      return LxAppClipboard.read(kind, imageOutputPath, callbackId);
    });

    this.register('clipboardClear', (callbackId: string): boolean => {
      return LxAppClipboard.clear(callbackId);
    });

    this.register('clipboardTypes', (callbackId: string): boolean => {
      return LxAppClipboard.types(callbackId);
    });

    this.register('notificationPermission', (callbackId: string): void => {
      LxAppNotification.permission(callbackId);
    });

    this.register('notificationRequestPermission', (callbackId: string): void => {
      LxAppNotification.requestPermission(callbackId);
    });

    this.register('devicePermission', (callbackId: string, name: string): void => {
      PermissionManager.getDevicePermissionState(name).then((state: string) => {
        onCallback(callbackId, true, state);
      }).catch((error: Object) => {
        onCallback(callbackId, false, String(error));
      });
    });

    this.register('deviceRequestPermission', (callbackId: string, name: string): void => {
      PermissionManager.requestDevicePermissionState(name).then((state: string) => {
        onCallback(callbackId, true, state);
      }).catch((error: Object) => {
        onCallback(callbackId, false, String(error));
      });
    });

    this.register('openPermissionSettings', (callbackId: string, _name: string): void => {
      PermissionManager.openSettings().then(() => {
        onCallback(callbackId, true, '');
      }).catch((error: Object) => {
        onCallback(callbackId, false, String(error));
      });
    });

    this.register('notificationShow', (
      callbackId: string,
      id: string,
      title: string,
      body: string,
      activationToken: string,
      deliverAtMs: string,
      silent: string,
      postWhenFrontmost: string,
      mayPrompt: string
    ): void => {
      LxAppNotification.show(callbackId, id, title, body, activationToken, deliverAtMs,
        silent === 'true', postWhenFrontmost === 'true', mayPrompt === 'true');
    });

    this.register('setAppBadge', (callbackId: string, text: string): void => {
      LxAppNotification.setAppBadge(callbackId, text);
    });

    this.register('notificationCancel', (callbackId: string, id: string): void => {
      LxAppNotification.cancel(callbackId, id);
    });

    this.register('notificationCancelAll', (callbackId: string): void => {
      LxAppNotification.cancelAll(callbackId);
    });

    // Host audio coordinator backend
    this.register('audioAttach', (callbackId: string): void => {
      LxAppAudio.attach(callbackId);
    });

    this.register('audioSend', (commandJson: string): void => {
      LxAppAudio.send(commandJson);
    });

    // WiFi APIs
    this.register('startWifi', (callbackId: string): void => {
      LxAppWifi.startWifi(callbackId);
    });

    this.register('connectWifi', (callbackId: string, ssid: string, password: string): void => {
      LxAppWifi.connectWifi(callbackId, ssid, password);
    });

    this.register('getWifiList', (callbackId: string): void => {
      LxAppWifi.getWifiList(callbackId);
    });

    this.register('getConnectedWifi', (callbackId: string): void => {
      LxAppWifi.getConnectedWifi(callbackId);
    });

    this.register('addWifiStateListener', (callbackId: string): void => {
      LxAppWifi.addWifiStateListener(callbackId);
    });

    this.register('removeWifiStateListener', (callbackId: string): void => {
      LxAppWifi.removeWifiStateListener(callbackId);
    });

    this.register('nativeExtensionCall', (
      extension: string,
      method: string,
      payload: string,
      callId: string
    ): void => {
      NativeExtensions.call(extension, method, payload, callId);
    });

    this.register('nativeExtensionCancel', (callId: string): void => {
      NativeExtensions.cancel(callId);
    });

    this.register('getNetworkInfo', (callbackId: string): void => {
      LxAppNetwork.getNetworkInfo(callbackId);
    });

    this.register('addNetworkChangeListener', (callbackId: string): void => {
      LxAppNetwork.addNetworkChangeListener(callbackId);
    });

    this.register('removeNetworkChangeListener', (callbackId: string): void => {
      LxAppNetwork.removeNetworkChangeListener(callbackId);
    });

    this.register('haptics', (kind: string): void => {
      LxAppDevice.haptics(kind);
    });

    this.register('makePhoneCall', (phoneNumber: string): void => {
      LxAppDevice.makePhoneCall(phoneNumber);
    });

    this.register('previewMedia', (payload: string): boolean => {
      return LxAppMedia.previewMedia(payload);
    });

    this.register('closePreview', (callbackId: string): boolean => {
      return LxAppMedia.closePreview(callbackId);
    });

    this.register('chooseMedia', (payload: string): boolean => {
      return LxAppMedia.chooseMedia(payload);
    });

    this.register('compressVideo', (payload: string): boolean => {
      return LxAppMedia.compressVideo(payload);
    });

    this.register('saveMedia', (path: string, mediaTypeStr: string, callbackId: string): boolean => {
      const cb = String(callbackId ?? '').trim();
      if (!cb) { return false; }
      const mediaType = Number(mediaTypeStr);
      return LxAppMedia.saveMedia(path, mediaType, cb);
    });

    this.register('openDocument', (filePath: string, mimeType: string = '', showMenu: string = '1'): boolean => {
      const showFlag = parseBoolean(showMenu, true);
      return LxAppFile.openDocument(filePath, mimeType, showFlag);
    });

    this.register('reviewDocument', (filePath: string, mimeType: string = '', showMenu: string = '1'): boolean => {
      const showFlag = parseBoolean(showMenu, true);
      return LxAppFile.reviewDocument(filePath, mimeType, showFlag);
    });

    this.register('openDocumentExternal', (filePath: string, mimeType: string = '', showMenu: string = '1'): boolean => {
      const showFlag = parseBoolean(showMenu, true);
      return LxAppFile.openDocumentExternal(filePath, mimeType, showFlag);
    });

    this.register('scanCode', (payload: string): boolean => {
      return LxAppScan.scanCode(payload);
    });

    // Media preview's OH_AVPlayer reports its state here.
    this.register('videoPlayerEvent', (componentId: string, event: string, payload?: string): boolean => {
      return LxNativeVideoPlayer.handleNativeEvent(componentId, event, payload);
    });

    this.register('nativeComponentPropsUpdate', (webTag: string, componentId: string, propsJson: string): boolean => {
      hilog.info(
        DOMAIN,
        TAG,
        `nativeComponentPropsUpdate webTag=${webTag} componentId=${componentId} propsLen=${propsJson.length}`
      );
      return updateNativeComponentProps(webTag, componentId, propsJson);
    });


    // Pull-to-Refresh APIs: `webtag` names the page instance
    this.register('startPullDownRefresh', (appId: string, webtag: string): void => {
      LxAppContainer.startPullRefresh(appId, webtag);
      hilog.info(DOMAIN, TAG, `startPullDownRefresh called for ${webtag}`);
    });

    this.register('stopPullDownRefresh', (appId: string, webtag: string): void => {
      LxAppContainer.stopPullRefresh(appId, webtag);
      hilog.info(DOMAIN, TAG, `stopPullDownRefresh called for ${webtag}`);
    });

    // The result is reported back to Rust using the shared callback mechanism
    // so that the logic layer can decide whether to proceed with the location
    // request or surface an error.
    this.register('requestLocationPermission', (callbackId: string): boolean => {
      return PermissionManager.requestLocationPermission(callbackId);
    });

    hilog.info(DOMAIN, TAG, `Registered ${NativeBridge.callbacks.size} default callbacks`);
  }

  /**
   * Register a callback function
   */
  public register(name: string, callback: Function): void {
    NativeBridge.callbacks.set(name, callback);
  }

  /**
   * Call a registered callback function
   * This is the main entry point for native layer
   */
  public static call(name: string, ...args: Object[]): Object | null {
    const callback = NativeBridge.callbacks.get(name);
    if (callback) {
      try {
        return callback(...args);
      } catch (error) {
        LxLog.e(TAG, `Error calling callback ${name}: ${error}`);
        return null;
      }
    } else {
      hilog.warn(DOMAIN, TAG, `Callback not found: ${name}`);
      return null;
    }
  }
}

/**
 * Get the callback function for native layer
 * Node-API ThreadSafe Function limitation: can only pass single string
 * Format: JSON string array ["function_name", "arg1", "arg2", ...]
 */
export function getNativeCallbackFunction(): (data: string) => Object | null {
  return (data: string) => {
    let parts: Array<string>;
    try {
      const parsed: Object = JSON.parse(data) as Object;
      if (!Array.isArray(parsed)) {
        return null;
      }
      const rawParts: Array<Object> = parsed as Array<Object>;
      parts = [];
      for (let index = 0; index < rawParts.length; index += 1) {
        const part = rawParts[index];
        if (typeof part !== 'string') {
          return null;
        }
        parts.push(part as string);
      }
    } catch (error) {
      LxLog.e(TAG, `Invalid native callback payload: ${String(error)}`);
      return null;
    }
    if (parts.length >= 1) {
      const functionName = parts[0];
      const rawArgs = parts.slice(1); // Get all arguments after function name

      const result = NativeBridge.call(functionName, ...rawArgs);
      return result;
    }
    return null;
  };
}

/**
 * Initialize the native bridge
 * This should be called during LxApp initialization
 */
export function initNativeBridge(): void {
  NativeBridge.getInstance();
}
