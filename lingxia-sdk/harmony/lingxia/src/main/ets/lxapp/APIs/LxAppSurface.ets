import { hilog } from '@kit.PerformanceAnalysisKit';
import { LxLog } from '../../app/LxLog';
import { Lingxia } from '../../app/Lingxia';
import { common } from '@kit.AbilityKit';
import { display, window } from '@kit.ArkUI';
import { webview } from '@kit.ArkWeb';
import { LingXiaWebView } from '../LingXiaWebView';
import { PersonActs } from '../PersonActs';
import { loggableUrl } from '../WebViewCore';
import { endWebDocument, incognitoScripts, leaveWebDocument, loadWebDocument } from '../WebDocumentData';
import { addWebViewUiCallback, extractWebTag, removeWebViewUiCallback, WebViewInfo, WebViewManager } from '../WebViewBridge';
import { asideCommand, browserTabClose, closeDeclaredPanel, disposePageInstance, getCurrentLxapp, notifyPageInstanceHidden, notifyPageInstanceMounted, notifyPageInstanceVisible, onSurfaceClosed, openDeclaredPanel, openStandaloneBrowserTab, urlSurfaceCrashed, urlSurfaceLoads, urlSurfacePersonActed, webviewLoadErrorDocument } from 'liblingxia.so';
import { FloatSurfaceWindowManager } from './surface/FloatSurfaceWindow';
import { documentTopVp, followSafeTop, floatFloor, hasDocumentStrip, surfaceLine, SurfaceCloseButton } from './surface/SurfaceChrome';
import { backInSurface } from './surface/SurfaceBack';
import { SurfaceDimensions, SurfaceLayoutConfig, SurfacePosition } from './surface/SurfaceModel';
import { isSupportedUrl } from './surface/SurfaceUrlPolicy';
import { admitSurfaceDialog, WebJsDialogHost, WebJsDialogs } from '../WebJsDialogs';
import { surfaceAnswers, WebPermissions } from '../WebPermissions';
import { localizedString } from '../../app/DisplayLanguageResources';
import { AsidePart, AsideRegionModel, AsideSlotPlan, AsideState, LayerFrame, NO_FRAME, WINDOW_FRAME } from '../AsideRegion';

const DOMAIN = 0x0000;
const TAG = 'LingXia.Surface';
const CONTENT_PAGE = 0;
const CONTENT_URL = 1;
const KIND_WINDOW = 0;
const KIND_POPUP = 1;
const ROLE_MAIN = 0;
const ROLE_ASIDE = 1;
const ROLE_FLOAT = 2;
const SURFACE_NOTIFY_RETRY_DELAY_MS = 32;
const SURFACE_NOTIFY_RETRY_LIMIT = 20;
const SURFACE_CLOSE_FINALIZE_DELAY_MS = 32;
const SURFACE_MASK_COLOR = 'rgba(0,0,0,0.45)';
const SURFACE_CORNER_RADIUS = 16;

enum CornerMaskPosition {
  TopLeft = 0,
  TopRight = 1,
  BottomLeft = 2,
  BottomRight = 3
}

interface SurfacePlanAside {
  id: string;
}

interface SurfacePlanFloat {
  id: string;
}

interface SurfaceLayoutPlan {
  mains?: string[];
  asides?: SurfacePlanAside[];
  asideSlots?: AsideSlotPlan[];
  floats?: SurfacePlanFloat[];
}

export class LxAppSurface {
  private static managerRef: SurfaceManager | null = null;
  private static layouts: Map<string, SurfaceLayoutConfig> = new Map();
  private static visibleSurfaceKeys: Set<string> = new Set();
  private static appearanceByApp: Map<string, boolean> = new Map();

  public static applyAppearance(appId: string, dark: boolean): void {
    LxAppSurface.appearanceByApp.set(appId, dark);
    LxAppSurface.managerRef?.applyAppearance(appId, dark);
    FloatSurfaceWindowManager.applyAppearance(appId, dark);
  }

  public static appearanceDarkForWebTag(webTag: string): boolean {
    const appId = extractWebTag(webTag)?.appId ?? '';
    return LxAppSurface.appearanceByApp.get(appId) ?? false;
  }

  public static resizeFloats(width: number, height: number): void {
    LxAppSurface.layouts.forEach((layout: SurfaceLayoutConfig, key: string) => {
      if (layout.role !== ROLE_FLOAT) return;
      const frame = layout.measure(width, height);
      FloatSurfaceWindowManager.resize(key, frame);
      layout.frame = frame;
    });
  }

  public static setManagerRef(manager: SurfaceManager): void {
    LxAppSurface.managerRef = manager;
  }

  public static clearManagerRef(manager: SurfaceManager): void {
    if (LxAppSurface.managerRef === manager) {
      LxAppSurface.managerRef = null;
    }
  }

  public static present(
    id: string,
    appId: string,
    ownerSessionId: string,
    contentValue: string,
    webTag: string,
    pageInstanceId: string,
    url: string,
    kindValue: string,
    widthValue: string,
	    heightValue: string,
	    widthRatioValue: string,
	    heightRatioValue: string,
	    positionValue: string,
	    roleValue: string,
	    closeButtonValue: string,
	    dismissOnOutsideValue: string,
	    modalValue: string,
	    ephemeralWebDataValue: string,
	    urlCallbackValue: string
	  ): boolean {
	    const content = parseInt(contentValue, 10);
	    const kind = parseInt(kindValue, 10);
    const role = normalizeRole(roleValue);
	    if (!id || !appId || parseInt(ownerSessionId, 10) <= 0) {
	      return false;
	    }
	    if (kind !== KIND_POPUP && kind !== KIND_WINDOW) {
	      return false;
	    }
	    if (content === CONTENT_PAGE && (!webTag || !pageInstanceId)) {
      return false;
    }
    const urlCallback = urlCallbackValue === 'true';
    if (content === CONTENT_URL && !isSupportedUrl(url, urlCallback)) {
      return false;
    }
    if (content !== CONTENT_PAGE && content !== CONTENT_URL) {
      return false;
    }
    if (!LxAppSurface.managerRef) {
      LxLog.e(TAG, 'present failed: SurfaceManager not initialized');
      // The runtime does not get the answer of this call.
      onSurfaceClosed(appId, id, 'failed');
      return false;
    }

    // A URL aside becomes a child of the side panel, which docks or covers the main by the
    // window's size.
    const inAside = role === ROLE_ASIDE && content === CONTENT_URL;
    const position = normalizePosition(positionValue);
    const width = parseSize(widthValue);
    const height = parseSize(heightValue);
    const widthRatio = parseRatio(widthRatioValue);
    const heightRatio = parseRatio(heightRatioValue);
    const measure = (w: number, h: number): SurfaceDimensions =>
      computeDimensions(width, height, widthRatio, heightRatio, position, kind, role, inAside, w, h);

    let browserTabId = '';
    if (content === CONTENT_URL) {
      browserTabId = String(openStandaloneBrowserTab(
        appId,
        Math.trunc(Number(ownerSessionId)),
        url,
        ephemeralWebDataValue === 'true',
        id
      ) ?? '').trim();
    }

    const layout: SurfaceLayoutConfig = {
      id,
      appId,
	      content,
	      webTag,
	      pageInstanceId,
	      url,
      kind,
      role,
	      closeButton: closeButtonValue === 'true',
	      dismissOnOutside: dismissOnOutsideValue === 'true',
	      modal: modalValue === 'true',
      position,
      measure,
      frame: openingFrame(LxAppSurface.managerRef.getUIContext(), measure),
	      ephemeralWebData: ephemeralWebDataValue === 'true',
	      urlCallback,
        browserTabId,
      inAside
    };

    const key = LxAppSurface.surfaceKey(id, appId);
    const previous = LxAppSurface.layouts.get(key) ?? null;
    if (previous?.browserTabId) {
      browserTabClose(previous.browserTabId);
    }
    LxAppSurface.layouts.delete(key);
    LxAppSurface.layouts.set(key, layout);
    LxAppSurface.visibleSurfaceKeys.add(key);

    // Prefer a sub-window; devices that reject it use the main surface tree.
    if (role === ROLE_FLOAT) {
      FloatSurfaceWindowManager.setCloseHandler((closeId: string, closeAppId: string, reason: string) => {
        LxAppSurface.close(closeId, closeAppId, reason);
      });
      FloatSurfaceWindowManager.open(key, layout).then((opened: boolean) => {
        // close/replacement can win while createSubWindow is pending.
        if (LxAppSurface.layouts.get(key) !== layout) {
          if (FloatSurfaceWindowManager.layoutFor(key) === layout) {
            FloatSurfaceWindowManager.close(key);
          }
          return;
        }
        const visible = LxAppSurface.visibleSurfaceKeys.has(key);
        if (opened && !visible) {
          FloatSurfaceWindowManager.hide(key);
        }
        if (!opened) {
          // Some Harmony devices reject app sub-windows for normal-signed
          // applications. Keep FLOAT usable by rendering it in the main
          // SurfaceManager; closing removes it from that tree shortly after
          // the exit transition, so its ArkWeb cannot keep stealing touches.
          const manager = LxAppSurface.managerRef;
          const presented = manager ? manager.present(layout) : false;
          if (presented) {
            if (!visible) {
              manager?.setVisible(appId, false, id);
            } else if (layout.content === CONTENT_PAGE) {
              LxAppSurface.showPageSurfaceWhenReady(layout);
            }
          } else {
            LxAppSurface.failPageSurface(layout);
          }
        }
      });
      return true;
    }

	    const success = LxAppSurface.managerRef.present(layout);
	    if (success) {
      if (content === CONTENT_PAGE) {
	        LxAppSurface.showPageSurfaceWhenReady(layout);
	      }
      if (inAside) {
        const host = hostOf(url);
        AsideRegionModel.adopt(
          id,
          appId,
          true,
          () => LxAppSurface.managerRef?.titleOf(id, appId) || host || id,
          () => {
            LxAppSurface.close(id, appId, 'user');
          }
        );
      }
	    } else {
      LxAppSurface.layouts.delete(key);
      LxAppSurface.visibleSurfaceKeys.delete(key);
	      if (content === CONTENT_PAGE) {
	        disposePageInstance(pageInstanceId, 'failed');
	      }
      if (browserTabId) {
        browserTabClose(browserTabId);
      }
      onSurfaceClosed(appId, id, 'failed');
    }
	    return success;
	  }

  /** Declared lxapp panels: surface id to the lxapp shown for it. */
  private static declaredPanels: Map<string, string> = new Map();

  /**
   * Shows `lingxia.yaml` panel `surfaceId`, whose content is lxapp `appId`: the runtime puts
   * it in the graph and opens the lxapp as that panel.
   */
  public static openManagedPanel(surfaceId: string, appId: string, edge: string): boolean {
    if (surfaceId.length === 0 || appId.length === 0) {
      return false;
    }
    const previous: string | undefined = LxAppSurface.declaredPanels.get(surfaceId);
    LxAppSurface.declaredPanels.set(surfaceId, appId);
    if (openDeclaredPanel(surfaceId, edge)) {
      return true;
    }
    if (previous === undefined) {
      LxAppSurface.declaredPanels.delete(surfaceId);
    } else {
      LxAppSurface.declaredPanels.set(surfaceId, previous);
    }
    return false;
  }

  /**
   * The user closed `appId`: a declared panel showing it leaves the window graph too, as
   * closing the side panel tab does on Android.
   */
  public static releaseDeclaredPanel(appId: string): void {
    const released: string[] = [];
    LxAppSurface.declaredPanels.forEach((panelAppId: string, surfaceId: string) => {
      if (panelAppId === appId) {
        released.push(surfaceId);
      }
    });
    if (released.length === 0) {
      return;
    }
    let graph: string = '';
    try {
      graph = getCurrentLxapp()?.appid ?? '';
    } catch (_) {
      graph = '';
    }
    if (graph.length === 0) {
      graph = appId;
    }
    released.forEach((surfaceId: string) => {
      LxAppSurface.declaredPanels.delete(surfaceId);
      asideCommand(graph, 'unregister', surfaceId);
    });
  }

  /** Ends declared panel `surfaceId`'s lxapp; the plan already dropped the panel. */
  public static closeManagedPanel(surfaceId: string): boolean {
    const appId: string | undefined = LxAppSurface.declaredPanels.get(surfaceId);
    if (appId === undefined) {
      return false;
    }
    LxAppSurface.declaredPanels.delete(surfaceId);
    return closeDeclaredPanel(appId);
  }

  public static presentLayout(windowId: string, layoutJson: string): boolean {
    if (!windowId || !layoutJson) {
      return false;
    }
    let plan: SurfaceLayoutPlan;
    try {
      plan = JSON.parse(layoutJson) as SurfaceLayoutPlan;
    } catch (error) {
      LxLog.e(TAG, `presentLayout failed to parse windowId=${windowId}: ${error}`);
      return false;
    }

    // The side panel follows the plan's `panel` slot; it closes the children the plan dropped.
    AsideRegionModel.applyPlan(plan.asideSlots);

    const desiredIds: Set<string> = new Set();
    const mains = plan.mains ?? [];
    mains.forEach((id: string) => desiredIds.add(id));
    const asides = plan.asides ?? [];
    asides.forEach((aside: SurfacePlanAside) => desiredIds.add(aside.id));
    const floats = plan.floats ?? [];
    floats.forEach((surface: SurfacePlanFloat) => desiredIds.add(surface.id));

    const toDismiss: SurfaceLayoutConfig[] = [];
    LxAppSurface.layouts.forEach((layout: SurfaceLayoutConfig) => {
      const key = LxAppSurface.surfaceKey(layout.id, layout.appId);
      if (
        layout.frame.fullWidth &&
        layout.frame.fullHeight &&
        LxAppSurface.visibleSurfaceKeys.has(key) &&
        !desiredIds.has(layout.id)
      ) {
        toDismiss.push(layout);
      }
    });
    toDismiss.forEach((layout: SurfaceLayoutConfig) => {
      LxAppSurface.close(layout.id, layout.appId, 'programmatic');
    });
    return true;
  }

	  public static close(id: string, appId: string, reason: string): boolean {
	    hilog.info(DOMAIN, TAG, `close requested id=${id} appId=${appId} reason=${reason}`);
	    if (!id || !appId) {
      hilog.warn(DOMAIN, TAG, 'close rejected: empty id or appId');
	      return false;
	    }
	    const normalizedReason = normalizeReason(reason);
    const key = LxAppSurface.surfaceKey(id, appId);
	    const layout = LxAppSurface.layouts.get(key) ?? null;
    if (layout?.inAside) {
      AsideRegionModel.release(id);
    }
	    const manager = LxAppSurface.managerRef;
    if (layout && layout.role === ROLE_FLOAT && FloatSurfaceWindowManager.has(key)) {
      if (layout.content === CONTENT_PAGE) {
        notifyPageInstanceHidden(layout.pageInstanceId, normalizedReason);
      }
      LxAppSurface.layouts.delete(key);
      LxAppSurface.visibleSurfaceKeys.delete(key);
      if (layout.browserTabId) {
        browserTabClose(layout.browserTabId);
      }
      FloatSurfaceWindowManager.close(key).then(() => {
        onSurfaceClosed(layout.appId, layout.id, normalizedReason);
      });
      return true;
    }
	    if (!layout) {
	      hilog.warn(DOMAIN, TAG, `close without matching active layout id=${id} appId=${appId}`);
	      if (manager && manager.hasSurface(id, appId)) {
	        manager.close(id, appId);
        LxAppSurface.visibleSurfaceKeys.delete(key);
	        setTimeout(() => {
	          manager.finishClose(id, appId);
	          onSurfaceClosed(appId, id, normalizedReason);
        }, SURFACE_CLOSE_FINALIZE_DELAY_MS);
        return true;
      }
	      onSurfaceClosed(appId, id, normalizedReason);
	      return true;
	    }
	    const result = manager && manager.hasSurface(id, appId) ? manager.close(id, appId) : true;
	    if (result) {
	      if (layout.content === CONTENT_PAGE) {
	        notifyPageInstanceHidden(layout.pageInstanceId, normalizedReason);
	      }
          if (layout.browserTabId) {
            browserTabClose(layout.browserTabId);
          }
      LxAppSurface.layouts.delete(key);
      LxAppSurface.visibleSurfaceKeys.delete(key);
	      setTimeout(() => {
	        if (LxAppSurface.layouts.has(key)) {
	          return;
	        }
	        if (manager) {
	          manager.finishClose(layout.id, layout.appId);
        }
        onSurfaceClosed(layout.appId, layout.id, normalizedReason);
      }, SURFACE_CLOSE_FINALIZE_DELAY_MS);
	    }
	    return result;
	  }

  /** Back in the top surface, see [backInSurface]; undefined when none is up. */
  public static back(): boolean | undefined {
    const layout = LxAppSurface.getActiveLayout();
    return layout ? LxAppSurface.backIn(layout) : undefined;
  }

  public static backIn(layout: SurfaceLayoutConfig): boolean {
    return backInSurface(layout, () => {
      LxAppSurface.close(layout.id, layout.appId, 'user');
    });
  }

	  /**
	   * Toggle the active surface to visible without tearing it down. Layout state
   * stays cached in the SurfaceManager so re-show restores the same frame,
   * URL, and page instance. Fires the page-side onShow lifecycle so JS
   * observes the visibility transition.
   */
  public static show(id: string, appId: string): boolean {
    hilog.info(DOMAIN, TAG, `show requested id=${id} appId=${appId}`);
	    if (!id || !appId) {
	      return false;
	    }
    const key = LxAppSurface.surfaceKey(id, appId);
	    const layout = LxAppSurface.layouts.get(key) ?? null;
	    if (!layout) {
	      hilog.warn(DOMAIN, TAG, `show: surface not found id=${id} appId=${appId}`);
	      return false;
	    }
    const manager = LxAppSurface.managerRef;
    if (layout.role === ROLE_FLOAT && !FloatSurfaceWindowManager.has(key)
      && !manager?.hasSurface(id, appId)) {
      LxAppSurface.visibleSurfaceKeys.add(key);
      return true;
    }
    if (layout.role === ROLE_FLOAT && FloatSurfaceWindowManager.has(key)) {
      LxAppSurface.visibleSurfaceKeys.add(key);
      FloatSurfaceWindowManager.show(key);
      if (layout.content === CONTENT_PAGE && layout.pageInstanceId) {
        notifyPageInstanceVisible(layout.pageInstanceId);
      }
      return true;
    }
	    if (layout.content === CONTENT_URL) {
	      if (!manager) {
	        return false;
	      }
      const success = manager.setVisible(appId, true, id);
      if (success) {
        LxAppSurface.visibleSurfaceKeys.add(key);
      }
	      return success;
	    } else {
	      if (!manager || !manager.setVisible(appId, true, id)) {
	        return false;
	      }
      LxAppSurface.visibleSurfaceKeys.add(key);
	      LxAppSurface.showPageSurfaceWhenReady(layout);
	      if (layout.pageInstanceId) {
	        notifyPageInstanceVisible(layout.pageInstanceId);
      }
    }
    return true;
  }

  /**
   * Toggle the active surface to hidden without tearing it down. The page
   * instance and WebView stay alive; a subsequent show() restores the same
   * state instead of remounting. Fires the page-side onHide lifecycle so JS
   * can pause timers / save state.
   */
  public static hide(id: string, appId: string): boolean {
    hilog.info(DOMAIN, TAG, `hide requested id=${id} appId=${appId}`);
	    if (!id || !appId) {
	      return false;
	    }
    const key = LxAppSurface.surfaceKey(id, appId);
	    const layout = LxAppSurface.layouts.get(key) ?? null;
	    const manager = LxAppSurface.managerRef;
	    if (!layout) {
	      hilog.warn(DOMAIN, TAG, `hide: surface not found id=${id} appId=${appId}`);
	      return manager ? manager.setVisible(appId, false, id) : false;
	    }
    if (layout.role === ROLE_FLOAT && !FloatSurfaceWindowManager.has(key)
      && !manager?.hasSurface(id, appId)) {
      LxAppSurface.visibleSurfaceKeys.delete(key);
      return true;
    }
    if (layout.role === ROLE_FLOAT && FloatSurfaceWindowManager.has(key)) {
      LxAppSurface.visibleSurfaceKeys.delete(key);
      FloatSurfaceWindowManager.hide(key);
      if (layout.content === CONTENT_PAGE && layout.pageInstanceId) {
        notifyPageInstanceHidden(layout.pageInstanceId, 'hidden');
      }
      return true;
    }
	    if (layout.content === CONTENT_URL) {
	      if (!manager) {
	        return false;
	      }
      const success = manager.setVisible(appId, false, id);
      if (success) {
        LxAppSurface.visibleSurfaceKeys.delete(key);
      }
	      return success;
	    } else {
	      if (!manager || !manager.setVisible(appId, false, id)) {
	        return false;
	      }
      LxAppSurface.visibleSurfaceKeys.delete(key);
	      if (layout.pageInstanceId) {
	        notifyPageInstanceHidden(layout.pageInstanceId, 'hidden');
	      }
    }
    return true;
	  }

	  public static getActiveLayout(): SurfaceLayoutConfig | null {
    let active: SurfaceLayoutConfig | null = null;
    LxAppSurface.layouts.forEach((layout: SurfaceLayoutConfig) => {
      // A side panel's children collapse with the panel rather than close on Back.
      if (!layout.inAside && LxAppSurface.visibleSurfaceKeys.has(LxAppSurface.surfaceKey(layout.id, layout.appId))) {
        active = layout;
      }
    });
	    return active;
	  }

  public static isSurfacePageWebView(appId: string, webTag: string): boolean {
    let matched = false;
    LxAppSurface.layouts.forEach((layout: SurfaceLayoutConfig) => {
      if (!matched && layout.appId === appId && layout.content === CONTENT_PAGE && layout.webTag === webTag) {
        matched = true;
      }
    });
    return matched;
  }

  private static surfaceKey(id: string, appId: string): string {
    return `${appId}::${id}`;
  }

	  private static showPageSurfaceWhenReady(layout: SurfaceLayoutConfig, attempt: number = 0): boolean {
	    if (layout.content !== CONTENT_PAGE) {
	      return true;
	    }
    const current = LxAppSurface.layouts.get(LxAppSurface.surfaceKey(layout.id, layout.appId)) ?? null;
	    if (!current) {
	      return false;
	    }
	    if (LxAppSurface.managerRef && LxAppSurface.managerRef.attachPageSurface(layout)) {
      return true;
    }
    if (attempt < SURFACE_NOTIFY_RETRY_LIMIT) {
      setTimeout(() => {
        LxAppSurface.showPageSurfaceWhenReady(layout, attempt + 1);
      }, SURFACE_NOTIFY_RETRY_DELAY_MS);
      return true;
    }
    LxLog.e(TAG, `showPageSurfaceWhenReady failed id=${layout.id} appId=${layout.appId} webtag=${layout.webTag}`);
    LxAppSurface.failPageSurface(layout);
    return false;
	  }

	  private static failPageSurface(layout: SurfaceLayoutConfig): void {
    const key = LxAppSurface.surfaceKey(layout.id, layout.appId);
	    const current = LxAppSurface.layouts.get(key) ?? null;
	    if (!current) {
	      return;
	    }
    if (layout.role === ROLE_FLOAT) {
      FloatSurfaceWindowManager.close(key);
    }
	    const manager = LxAppSurface.managerRef;
	    if (manager) {
	      manager.close(layout.id, layout.appId);
	    }
	    if (layout.content === CONTENT_PAGE && layout.pageInstanceId) {
	      notifyPageInstanceHidden(layout.pageInstanceId, 'failed');
	      disposePageInstance(layout.pageInstanceId, 'failed');
	    }
    if (layout.browserTabId) {
      browserTabClose(layout.browserTabId);
    }
    LxAppSurface.layouts.delete(key);
    LxAppSurface.visibleSurfaceKeys.delete(key);
	    if (manager) {
	      manager.finishClose(layout.id, layout.appId);
	    }
    onSurfaceClosed(layout.appId, layout.id, 'failed');
  }
}

function parseRatio(value: string): number {
  const parsed = parseFloat(value);
  if (isNaN(parsed) || !isFinite(parsed) || parsed <= 0) {
    return NaN;
  }
  return Math.min(parsed, 1);
}

function parseSize(value: string): number {
  const parsed = parseFloat(value);
  if (isNaN(parsed) || !isFinite(parsed) || parsed <= 0) {
    return NaN;
  }
  return parsed;
}

function finite(value: number): boolean {
  return !isNaN(value) && isFinite(value) && value > 0;
}

function normalizePosition(value: string): SurfacePosition {
  const parsed = parseInt(value, 10);
  if (parsed === SurfacePosition.Bottom) return SurfacePosition.Bottom;
  if (parsed === SurfacePosition.Left) return SurfacePosition.Left;
  if (parsed === SurfacePosition.Right) return SurfacePosition.Right;
  if (parsed === SurfacePosition.Top) return SurfacePosition.Top;
  return SurfacePosition.Center;
}

function normalizeRole(value: string): number {
  const parsed = parseInt(value, 10);
  if (parsed === ROLE_MAIN || parsed === ROLE_ASIDE || parsed === ROLE_FLOAT) {
    return parsed;
  }
  return ROLE_FLOAT;
}

function hostOf(url: string): string {
  const match = /^[a-z][a-z0-9+.-]*:\/\/([^/:?#]+)/i.exec(url);
  const host = match ? match[1] : '';
  return host.startsWith('www.') ? host.substring(4) : host;
}

function openingFrame(context: UIContext, measure: (width: number, height: number) => SurfaceDimensions): SurfaceDimensions {
  try {
    const rect = Lingxia.windowStage?.getMainWindowSync().getWindowProperties().windowRect;
    if (rect && rect.width > 0 && rect.height > 0) {
      return measure(context.px2vp(rect.width), context.px2vp(rect.height));
    }
    const info = display.getDefaultDisplaySync();
    return measure(context.px2vp(info.width), context.px2vp(info.height));
  } catch (error) {
    hilog.warn(DOMAIN, TAG, `failed to read window metrics: ${error}`);
    return measure(360, 640);
  }
}

function computeDimensions(
  widthValue: number,
  heightValue: number,
  widthRatio: number,
  heightRatio: number,
  position: SurfacePosition,
  kind: number,
  role: number,
  inAside: boolean,
  screenWidth: number,
  screenHeight: number
): SurfaceDimensions {
  // The side panel sizes its children; they never take the full-screen treatment.
  if (inAside) {
    return {
      screenWidthVp: screenWidth,
      screenHeightVp: screenHeight,
      widthVp: 0,
      heightVp: 0,
      leftVp: 0,
      topVp: 0,
      bottomInset: 0,
      fullWidth: false,
      fullHeight: false
    };
  }
  if (kind === KIND_WINDOW || role === ROLE_ASIDE) {
    return {
      screenWidthVp: screenWidth,
      screenHeightVp: screenHeight,
      widthVp: screenWidth,
      heightVp: screenHeight,
      leftVp: 0,
      topVp: 0,
      bottomInset: 0,
      fullWidth: true,
      fullHeight: true
    };
  }
  const defaultWidthRatio = 0.90;
  const defaultHeightRatio = 0.55;
  const widthVp = Math.min(screenWidth, Math.max(160, finite(widthValue) ? widthValue : screenWidth * (finite(widthRatio) ? widthRatio : defaultWidthRatio)));
  const heightVp = Math.min(screenHeight, Math.max(160, finite(heightValue) ? heightValue : screenHeight * (finite(heightRatio) ? heightRatio : defaultHeightRatio)));
  let leftVp = (screenWidth - widthVp) / 2;
  let topVp = (screenHeight - heightVp) / 2;
  switch (position) {
    case SurfacePosition.Bottom:
      topVp = screenHeight - heightVp;
      break;
    case SurfacePosition.Left:
      leftVp = 0;
      break;
    case SurfacePosition.Right:
      leftVp = screenWidth - widthVp;
      break;
    case SurfacePosition.Top:
      topVp = 0;
      break;
    default:
      break;
  }

  return {
    screenWidthVp: screenWidth,
    screenHeightVp: screenHeight,
    widthVp,
    heightVp,
    leftVp,
    topVp,
    bottomInset: 0,
    fullWidth: widthVp >= screenWidth,
    fullHeight: heightVp >= screenHeight
  };
}

function normalizeReason(reason: string): string {
  const trimmed = reason.trim();
  if (trimmed === 'user' || trimmed === 'programmatic' || trimmed === 'owner_closed' || trimmed === 'app_closed' || trimmed === 'reclaimed' || trimmed === 'failed') {
    return trimmed;
  }
  return 'unknown';
}

@Component
struct SurfaceCornerMask {
  @Prop radius: number = SURFACE_CORNER_RADIUS
  @Prop cornerPosition: CornerMaskPosition = CornerMaskPosition.TopLeft
  private settings: RenderingContextSettings = new RenderingContextSettings(true);
  private ctx: CanvasRenderingContext2D = new CanvasRenderingContext2D(this.settings);
  private ready: boolean = false;

  aboutToRender() {
    if (this.ready) {
      this.draw();
    }
  }

  private draw(): void {
    const r = Math.max(0, this.radius);
    const ctx = this.ctx;
    ctx.clearRect(0, 0, r, r);
    if (r <= 0) {
      return;
    }
    ctx.beginPath();
    ctx.fillStyle = SURFACE_MASK_COLOR;
    switch (this.cornerPosition) {
      case CornerMaskPosition.TopLeft:
        ctx.moveTo(0, 0);
        ctx.lineTo(r, 0);
        ctx.arc(r, r, r, -Math.PI / 2, Math.PI, true);
        ctx.lineTo(0, 0);
        break;
      case CornerMaskPosition.TopRight:
        ctx.moveTo(r, 0);
        ctx.lineTo(r, r);
        ctx.arc(0, r, r, 0, -Math.PI / 2, true);
        ctx.lineTo(r, 0);
        break;
      case CornerMaskPosition.BottomLeft:
        ctx.moveTo(0, r);
        ctx.lineTo(0, 0);
        ctx.arc(r, 0, r, Math.PI, Math.PI / 2, true);
        ctx.lineTo(0, r);
        break;
      case CornerMaskPosition.BottomRight:
        ctx.moveTo(r, r);
        ctx.lineTo(0, r);
        ctx.arc(0, 0, r, Math.PI / 2, 0, true);
        ctx.lineTo(r, r);
        break;
      default:
        break;
    }
    ctx.closePath();
    ctx.fill();
  }

  build() {
    Canvas(this.ctx)
      .width(`${this.radius}vp`)
      .height(`${this.radius}vp`)
      .backgroundColor(Color.Transparent)
      .hitTestBehavior(HitTestMode.Transparent)
      .onReady(() => {
        this.ready = true;
        this.draw();
      })
  }
}

interface SurfaceRenderState extends SurfaceLayoutConfig {
  isVisible: boolean;
  pageWebTag: string;
  appearanceDark: boolean;
}

function surfaceRenderState(layout: SurfaceLayoutConfig, isVisible: boolean, pageWebTag: string): SurfaceRenderState {
  return {
    id: layout.id,
    appId: layout.appId,
    content: layout.content,
    webTag: layout.webTag,
    pageInstanceId: layout.pageInstanceId,
    url: layout.url,
    kind: layout.kind,
    role: layout.role,
    closeButton: layout.closeButton,
    dismissOnOutside: layout.dismissOnOutside,
    modal: layout.modal,
    position: layout.position,
    measure: layout.measure,
    frame: layout.frame,
    ephemeralWebData: layout.ephemeralWebData,
    urlCallback: layout.urlCallback,
    browserTabId: layout.browserTabId,
    inAside: layout.inAside,
    isVisible,
    pageWebTag,
    appearanceDark: LxAppSurface.appearanceDarkForWebTag(pageWebTag)
  };
}

/** Where `SurfaceManager`'s mount lies; `LxAppNavigation` reads it under this name. */
export const SURFACE_FRAME_KEY = 'lxSurfaceFrame';

@Component
export struct SurfaceManager {
  @State @Watch('shownChanged') private surfaces: SurfaceRenderState[] = [];
  @StorageProp('lxHostRoles') private rolesRevision: number = 0;
  /** Counts the scheme changes, for the strips to follow. */
  @State private appearanceRevision: number = 0;
  /** What the status bar and the notch cover of the screen's top. */
  @State private safeTop: number = 0;
  private stopSafeTop: () => void = () => {};
  @StorageProp('lxAsideState') @Watch('shownChanged') private aside: AsideState = AsideRegionModel.emptyState();
  private pageControllers: Map<string, webview.WebviewController> = new Map();
  private personActs: PersonActs = new PersonActs();
  private webDialogs: WebJsDialogs = new WebJsDialogs(admitSurfaceDialog);
  private webPermissions: WebPermissions = new WebPermissions(
    this.webDialogs,
    (key: string) => localizedString(getContext(this).resourceManager, key),
    surfaceAnswers
  );
  private webControllers: Map<string, webview.WebviewController> = new Map();
  private windowOpVersion: number = 0;
  private fullscreenWindowActive: boolean = false;
  private webViewUiCallback = (action: string, info: WebViewInfo): void => {
    if (action !== 'create') {
      return;
    }
    for (let i = 0; i < this.surfaces.length; i++) {
      const surface = this.surfaces[i];
      if (surface.content === CONTENT_PAGE && surface.webTag === info.webtag) {
        this.attachPageSurface(surface);
      } else if (surface.content === CONTENT_URL) {
        this.attachUrlSurface(surface);
      }
    }
  }

  private mainWindow: window.Window | undefined = undefined;
  private resized = (size: window.Size): void => {
    if (size.width <= 0 || size.height <= 0) return;
    const context = this.getUIContext();
    const width = context.px2vp(size.width);
    const height = context.px2vp(size.height);
    LxAppSurface.resizeFloats(width, height);
    if (this.surfaces.some((surface: SurfaceRenderState) => surface.role === ROLE_FLOAT)) {
      this.surfaces = this.surfaces.map((surface: SurfaceRenderState): SurfaceRenderState => {
        if (surface.role === ROLE_FLOAT) surface.frame = surface.measure(width, height);
        return surface;
      });
      this.syncFullscreenMode();
    }
  };

  aboutToAppear() {
    LxAppSurface.setManagerRef(this);
    try {
      this.mainWindow = Lingxia.windowStage?.getMainWindowSync();
      this.mainWindow?.on('windowSizeChange', this.resized);
    } catch (error) {
      hilog.warn(DOMAIN, TAG, `cannot follow window size: ${error}`);
    }
    addWebViewUiCallback(this.webViewUiCallback);
    this.stopSafeTop = followSafeTop(this.getUIContext(), (safeTop: number) => { this.safeTop = safeTop; });
  }

  aboutToDisappear() {
    LxAppSurface.clearManagerRef(this);
    try {
      this.mainWindow?.off('windowSizeChange', this.resized);
    } catch (error) {
      hilog.warn(DOMAIN, TAG, `cannot stop following window size: ${error}`);
    }
    this.stopSafeTop();
    removeWebViewUiCallback(this.webViewUiCallback);
    this.surfaces.forEach((surface: SurfaceRenderState) => this.endOwnDocument(surface));
    this.surfaces = [];
    this.pageControllers.clear();
    this.webControllers.clear();
    this.exitFullscreenMode();
  }

  public applyAppearance(appId: string, dark: boolean): void {
    const next: SurfaceRenderState[] = [];
    this.surfaces.forEach((surface: SurfaceRenderState) => {
      const webTagAppId = extractWebTag(surface.pageWebTag)?.appId ?? '';
      if (webTagAppId === appId) surface.appearanceDark = dark;
      next.push(surface);
    });
    this.surfaces = next;
    this.appearanceRevision++;
  }

  public present(state: SurfaceLayoutConfig): boolean {
    const key = this.surfaceKey(state.id, state.appId);
    if (state.content === CONTENT_URL && !state.browserTabId && !this.webControllers.has(key)) {
      this.webControllers.set(key, new webview.WebviewController());
    }
    const existing = this.findSurface(state.id, state.appId);
    const pageWebTag = existing ? existing.pageWebTag : '';
    const nextSurface = surfaceRenderState(state, true, pageWebTag);
    const next: SurfaceRenderState[] = [];
    for (let i = 0; i < this.surfaces.length; i++) {
      const surface = this.surfaces[i];
      if (this.surfaceKey(surface.id, surface.appId) !== key) {
        next.push(surface);
      }
    }
    next.push(nextSurface);
    this.surfaces = next;
    if (state.content === CONTENT_URL && state.browserTabId) {
      this.attachUrlSurface(state);
    }
    this.syncFullscreenMode();
    hilog.info(DOMAIN, TAG, `present surface id=${state.id} role=${state.role} content=${state.content} pos=${state.position} webtag=${state.webTag} url=${state.urlCallback ? '(a sign-in)' : loggableUrl(state.url)} frame=${state.frame.leftVp},${state.frame.topVp},${state.frame.widthVp},${state.frame.heightVp}`);
    return true;
  }

  public attachPageSurface(layout: SurfaceLayoutConfig): boolean {
    const key = this.surfaceKey(layout.id, layout.appId);
    const current = this.findSurface(layout.id, layout.appId);
    if (!current) {
      return false;
    }
    const infos = WebViewManager.getAllWebViewInfos();
    for (let i = 0; i < infos.length; i++) {
      const info = infos[i];
      if (info.webtag === layout.webTag) {
        const alreadyAttached = current.pageWebTag === info.webtag;
        this.pageControllers.set(key, info.controller);
        this.replaceSurface(surfaceRenderState(current, true, info.webtag));
        this.syncFullscreenMode();
        if (!alreadyAttached) {
          notifyPageInstanceMounted(layout.pageInstanceId);
          notifyPageInstanceVisible(layout.pageInstanceId);
          hilog.info(DOMAIN, TAG, `attached page surface id=${layout.id} webtag=${info.webtag}`);
        }
        return true;
      }
    }
    hilog.warn(DOMAIN, TAG, `attachPageSurface: WebView not found for ${layout.webTag}`);
    return false;
  }

  private attachUrlSurface(layout: SurfaceLayoutConfig): boolean {
    const key = this.surfaceKey(layout.id, layout.appId);
    const current = this.findSurface(layout.id, layout.appId);
    if (!current || !layout.browserTabId) return false;
    const controller = WebViewManager.findBrowserWebview(layout.browserTabId);
    if (!controller) return false;
    const infos = WebViewManager.getAllWebViewInfos();
    const info = infos.find((candidate: WebViewInfo) => candidate.controller === controller);
    if (!info) return false;
    this.webControllers.set(key, controller);
    if (current.pageWebTag !== info.webtag) {
      this.replaceSurface(surfaceRenderState(current, true, info.webtag));
    }
    return true;
  }

  /** A URL surface's document title, for the side panel's tab. */
  public titleOf(id: string, appId: string): string {
    const controller = this.webControllers.get(this.surfaceKey(id, appId));
    if (!controller) {
      return '';
    }
    try {
      const title = controller.getTitle();
      return title && !title.startsWith('http') ? title : '';
    } catch (error) {
      return '';
    }
  }

  public hasSurface(id: string, appId: string): boolean {
    return this.findSurface(id, appId) !== null;
  }

  public close(id: string, appId: string): boolean {
    const surface = this.findSurface(id, appId);
    if (!surface) {
      hilog.warn(DOMAIN, TAG, `close: surface not found id=${id} appId=${appId}`);
      return false;
    }
    this.replaceSurface(surfaceRenderState(surface, false, surface.pageWebTag));
    this.syncFullscreenMode();
    return true;
  }

  public finishClose(id: string, appId: string): void {
    const key = this.surfaceKey(id, appId);
    const next: SurfaceRenderState[] = [];
    for (let i = 0; i < this.surfaces.length; i++) {
      const surface = this.surfaces[i];
      if (this.surfaceKey(surface.id, surface.appId) !== key) {
        next.push(surface);
      } else {
        this.endOwnDocument(surface);
        this.webDialogs.dismiss(surface.id);
      }
    }
    this.surfaces = next;
    this.pageControllers.delete(key);
    this.webControllers.delete(key);
    this.syncFullscreenMode();
  }

  public setVisible(appId: string, visible: boolean, surfaceId?: string): boolean {
    let found = false;
    const next: SurfaceRenderState[] = [];
    for (let i = 0; i < this.surfaces.length; i++) {
      const surface = this.surfaces[i];
      if (surface.appId === appId && (!surfaceId || surface.id === surfaceId)) {
        next.push(surfaceRenderState(surface, visible, surface.pageWebTag));
        found = true;
      } else {
        next.push(surface);
      }
    }
    if (!found) {
      hilog.warn(DOMAIN, TAG, `setVisible: surface not found appId=${appId} id=${surfaceId ?? ''}`);
      return false;
    }
    this.surfaces = next;
    this.syncFullscreenMode();
    return true;
  }

  build() {
    if (this.surfaces.length > 0) {
      Stack() {
        ForEach(this.surfaces, (surface: SurfaceRenderState) => {
          this.SurfaceLayer(surface)
        }, (surface: SurfaceRenderState) => this.surfaceKey(surface.id, surface.appId))
        WebJsDialogHost({ dialogs: this.webDialogs })
      }
      .width('100%')
      .height('100%')
      .position({ x: 0, y: 0 })
      .hitTestBehavior(this.hasVisibleSurface() ? HitTestMode.Default : HitTestMode.Transparent)
    } else {
      Column()
        .width(0)
        .height(0)
        .hitTestBehavior(HitTestMode.Transparent)
    }
  }

  @Builder
  private SurfaceLayer(surface: SurfaceRenderState): void {
    if (surface.inAside) {
      this.AsideSurfaceLayer(surface)
    } else {
      this.WindowSurfaceLayer(surface)
    }
  }

  /** A side panel child: in the panel's content area while it is the slot's shown child. */
  @Builder
  private AsideSurfaceLayer(surface: SurfaceRenderState): void {
    if (surface.isVisible && (!surface.browserTabId || surface.pageWebTag.length > 0)) {
      Column() {
        this.SurfaceContent(surface)
      }
      .width(this.asideChildShown(surface) ? this.aside.innerWidth : 1)
      .height(this.asideChildShown(surface) ? Math.max(1, this.aside.height - this.aside.contentTop) : 1)
      .backgroundColor(this.aside.colors.panel)
      .position({
        // Alone it fills the mount; beside a window surface the mount is the window.
        x: this.asideChildShown(surface) ? (this.hasVisibleSurface() ? this.aside.innerX : 0) : -10000,
        y: this.asideChildShown(surface) ? (this.hasVisibleSurface() ? this.aside.contentTop : 0) : -10000
      })
      // Default, not Block: Block also keeps the touch from the child's own content.
      .hitTestBehavior(this.asideChildShown(surface) ? HitTestMode.Default : HitTestMode.None)
    }
  }

  /** A sign-in, or a surface out of sight. */
  private takesNoPermission(surface: SurfaceRenderState): boolean {
    return surface.urlCallback || surface.ephemeralWebData || !this.inSight(surface);
  }

  private inSight(surface: SurfaceRenderState): boolean {
    const current = this.surfaces.find((each: SurfaceRenderState) => each.id === surface.id);
    return (current?.isVisible ?? false) && (!surface.inAside || this.asideChildShown(surface));
  }

  private shownChanged(): void {
    this.publishFrame();
    this.surfaces.forEach((surface: SurfaceRenderState) => this.webDialogs.sees(surface.id, this.inSight(surface)));
  }

  private asideChildShown(surface: SurfaceRenderState): boolean {
    return this.aside.shown && this.aside.active === surface.id;
  }

  // ForEach keeps the page mounted by id. Read its latest frame from the observed array.
  private frameOf(surface: SurfaceRenderState): SurfaceDimensions {
    return this.findSurface(surface.id, surface.appId)?.frame ?? surface.frame;
  }

  @Builder
  private WindowSurfaceLayer(surface: SurfaceRenderState): void {
    if ((surface.content === CONTENT_URL && surface.isVisible && (!surface.browserTabId || surface.pageWebTag.length > 0)) || (surface.content === CONTENT_PAGE && surface.pageWebTag.length > 0)) {
      Stack() {
        if (surface.isVisible && (surface.modal || surface.dismissOnOutside)) {
          ForEach([this.frameOf(surface)], (frame: SurfaceDimensions) => {
            this.buildMaskLayer(surface, frame)
          }, (frame: SurfaceDimensions) => JSON.stringify(frame))
        }
        Column() {
          this.SurfaceContent(surface)
        }
        .width(surface.isVisible ? this.frameOf(surface).widthVp : 1)
        .height(surface.isVisible ? this.frameOf(surface).heightVp : 1)
        .padding({ top: this.documentTop(surface) })
        .backgroundColor(this.cardColor(surface))
        .borderRadius(this.getBorderRadius(surface))
        .clip(!this.shouldUseFullscreenWindow(surface))
        .shadow(this.shouldUseFullscreenWindow(surface) ? { radius: 0, color: Color.Transparent } :
          { radius: 18, color: '#2E000000', offsetY: 4 })
        .visibility(Visibility.Visible)
        .hitTestBehavior(surface.isVisible ? HitTestMode.Default : HitTestMode.None)
        .position({ x: surface.isVisible ? this.frameOf(surface).leftVp : -10000, y: surface.isVisible ? this.frameOf(surface).topVp : -10000 })
        .zIndex(1)
        if (surface.isVisible && !this.shouldUseFullscreenWindow(surface)) {
          ForEach([this.frameOf(surface)], (frame: SurfaceDimensions) => {
            this.buildCornerMaskLayer(surface, frame)
            Column()
              .width(frame.widthVp)
              .height(frame.heightVp)
              .position({ x: frame.leftVp, y: frame.topVp })
              .border(surfaceLine(FloatSurfaceWindowManager.appearanceDarkForApp(surface.appId),
                this.rolesRevision + this.appearanceRevision, frame))
              .borderRadius(this.getBorderRadius(surface))
              .hitTestBehavior(HitTestMode.None)
              .zIndex(2)
          }, (frame: SurfaceDimensions) => JSON.stringify(frame))
        }
        // Drill-in asides/windows get a page-like Back affordance. A full-screen
        // float draws no SDK chrome — the lxapp owns its own close UI and the
        // system back gesture goes to its page.
        if (surface.isVisible && this.shouldUseFullscreenWindow(surface) && surface.role !== ROLE_FLOAT) {
          this.buildFullscreenBackButton(surface)
        }
        if (surface.isVisible && surface.closeButton) {
          this.buildSurfaceCloseButton(surface)
        }
      }
      .width(surface.isVisible ? '100%' : 1)
      .height(surface.isVisible ? '100%' : 1)
      .position({ x: 0, y: 0 })
      .hitTestBehavior(surface.isVisible ? HitTestMode.Default : HitTestMode.Transparent)
      .expandSafeArea(
        this.shouldUseFullscreenWindow(surface) ? [SafeAreaType.SYSTEM] : [],
        this.shouldUseFullscreenWindow(surface) ? [SafeAreaEdge.TOP, SafeAreaEdge.BOTTOM] : []
      )
    }
  }

  /** A surface's content: a managed browser tab, a plain web document, or an lxapp page. */
  @Builder
  private SurfaceContent(surface: SurfaceRenderState): void {
    if (surface.content === CONTENT_URL && surface.browserTabId && surface.pageWebTag.length > 0) {
      LingXiaWebView({
        inSight: this.inSight(surface),
        webTag: surface.pageWebTag,
        controller: this.getWebController(surface),
        appearanceDark: surface.appearanceDark,
        renderVisibility: Visibility.Visible,
        renderWidth: '100%',
        renderHeight: '100%',
        renderBorderRadius: this.contentBorderRadius(surface),
        renderClip: true,
        renderZIndex: 0,
        renderHitTest: surface.isVisible ? HitTestMode.Block : HitTestMode.None
      })
    } else if (surface.content === CONTENT_URL && !surface.browserTabId) {
      Web({ src: '', controller: this.getWebController(surface), incognitoMode: surface.ephemeralWebData })
        .javaScriptOnDocumentStart(incognitoScripts(surface.ephemeralWebData))
        .domStorageAccess(true)
        .javaScriptAccess(true)
        .fileAccess(!surface.urlCallback)
        .mixedMode(MixedMode.None)
        .onLoadIntercept((event) => {
          if (!event || !event.data) {
            return false;
          }
          const targetUrl = event.data.getRequestUrl();
          if (!targetUrl) {
            return false;
          }
          if (PersonActs.started(event.data)) {
            urlSurfacePersonActed(surface.id, true);
          }
          const allowed: boolean = urlSurfaceLoads(surface.id, targetUrl, event.data.isMainFrame(), false);
          if (allowed && event.data.isMainFrame()) {
            this.webDialogs.loads(surface.id, targetUrl);
          }
          return !allowed;
        })
        .onShowFileSelector((event) => {
          // A sign-in takes no files; ArkWeb would show a picker of its own.
          if (surface.urlCallback) {
            event?.result.handleFileList([]);
          }
          return surface.urlCallback;
        })
        .onAlert((event) => this.webDialogs.alert(surface.id, event))
        .onConfirm((event) => this.webDialogs.confirm(surface.id, event))
        .onPrompt((event) => this.webDialogs.prompt(surface.id, event))
        .onBeforeUnload((event) => this.webDialogs.beforeUnload(event))
        .onHttpAuthRequest((event) => this.webDialogs.login(
          surface.id, event, this.getWebController(surface).getUrl() ?? ''))
        .onPermissionRequest((event) => this.webPermissions.capture(
          surface.id, event.request, this.takesNoPermission(surface)))
        .onGeolocationShow((event) => this.webPermissions.location(
          surface.id, event, this.takesNoPermission(surface)))
        .multiWindowAccess(surface.urlCallback)
        .allowWindowOpenMethod(false)
        .onTouch((event: TouchEvent) => {
          if (this.personActs.isTap(event)) {
            urlSurfacePersonActed(surface.id, false);
          }
        })
        .onMouse((event: MouseEvent) => {
          if (this.personActs.isPress(event)) {
            urlSurfacePersonActed(surface.id, false);
          }
        })
        .onKeyEvent((event: KeyEvent) => {
          if (this.personActs.isKey(event)) {
            urlSurfacePersonActed(surface.id, false);
          }
        })
        .onRenderExited(() => {
          urlSurfaceCrashed(surface.id);
        })
        .onWindowNew((event) => {
          if (!surface.urlCallback || !event) {
            return;
          }
          try {
            event.handler.setWebController(null);
          } catch (error) {
            hilog.warn(DOMAIN, TAG, `onWindowNew: setWebController(null) failed: ${error}`);
          }
          if (event.isUserTrigger) {
            urlSurfacePersonActed(surface.id, true);
          }
          urlSurfaceLoads(surface.id, event.targetUrl, false, true);
        })
        .onErrorReceive((event) => {
          if (!event || !event.request || !event.error || !event.request.isMainFrame()) {
            return;
          }
          // Cancellation is control flow (superseded load, intercepted
          // handoff), never an application-visible load error. It is
          // reported as exactly ERR_ABORTED — substring matching would
          // also swallow real failures like ERR_CONNECTION_ABORTED.
          const info = (event.error.getErrorInfo() ?? '').toLowerCase();
          if (info === 'err_aborted' || info === 'net::err_aborted') {
            return;
          }
          this.loadWebSurfaceError(
            this.getWebController(surface),
            event.request.getRequestUrl() ?? surface.url
          );
        })
        .width('100%')
        .height('100%')
        .onAppear(() => {
          const url = surface.url;
          const controller = this.getWebController(surface);
          const isEphemeral = surface.ephemeralWebData;
          setTimeout(() => {
            if (!this.findSurface(surface.id, surface.appId)?.isVisible) {
              return; // Closed or hidden first.
            }
            try {
              hilog.info(DOMAIN, TAG, `load surface ${surface.id}`);
              if (isEphemeral) {
                loadWebDocument(controller, url);
              } else {
                controller.loadUrl(url);
              }
            } catch (error) {
              LxLog.e(TAG, `failed to load surface ${surface.id}`);
            }
          }, 0);
        })
        .onDisAppear(this.leavesWebDocument(surface))
        .onPageBegin(() => {
          hilog.info(DOMAIN, TAG, `surface page begin ${surface.id}`);
          this.webDialogs.pageBegins(surface.id);
        })
        .onPageEnd(() => {
          hilog.info(DOMAIN, TAG, `surface page end ${surface.id}`);
        })
        .hitTestBehavior(surface.isVisible ? HitTestMode.Block : HitTestMode.None)
    } else if (surface.pageWebTag.length > 0) {
      LingXiaWebView({
        webTag: surface.pageWebTag,
        controller: this.getPageController(surface),
        appearanceDark: surface.appearanceDark,
        renderVisibility: Visibility.Visible,
        renderWidth: '100%',
        renderHeight: '100%',
        renderBorderRadius: this.contentBorderRadius(surface),
        renderClip: true,
        renderZIndex: 0,
        renderHitTest: surface.isVisible ? HitTestMode.Block : HitTestMode.None
      })
    }
  }

  @Builder
  private buildMaskLayer(surface: SurfaceRenderState, frame: SurfaceDimensions): void {
    Stack() {
      this.buildMaskBlock(surface, 0, 0, frame.screenWidthVp, frame.topVp)
      this.buildMaskBlock(surface, 0, frame.topVp + frame.heightVp, frame.screenWidthVp, this.getBottomMaskHeight(frame))
      this.buildMaskBlock(surface, 0, frame.topVp, frame.leftVp, frame.heightVp)
      this.buildMaskBlock(surface, frame.leftVp + frame.widthVp, frame.topVp, this.getRightMaskWidth(frame), frame.heightVp)
    }
    .width('100%')
    .height('100%')
    .hitTestBehavior(HitTestMode.Transparent)
    .zIndex(0)
  }

  @Builder
  private buildMaskBlock(surface: SurfaceRenderState, x: number, y: number, width: number, height: number): void {
    if (width > 0 && height > 0) {
      Column()
        .width(`${width}vp`)
        .height(`${height}vp`)
        .backgroundColor(surface.modal ? SURFACE_MASK_COLOR : Color.Transparent)
        .position({ x, y })
        .hitTestBehavior(HitTestMode.Default)
        .onClick(() => {
          if (surface.dismissOnOutside) {
            LxAppSurface.close(surface.id, surface.appId, 'user');
          }
        })
    }
  }

  @Builder
  private buildSurfaceCloseButton(surface: SurfaceRenderState): void {
    SurfaceCloseButton({
      documentTop: this.documentTop(surface),
      surfaceRightVp: this.shouldUseFullscreenWindow(surface)
        ? this.frameOf(surface).screenWidthVp
        : this.frameOf(surface).leftVp + this.frameOf(surface).widthVp,
      surfaceTopVp: this.shouldUseFullscreenWindow(surface) ? 0 : this.frameOf(surface).topVp,
      onPressed: () => {
        LxAppSurface.close(surface.id, surface.appId, 'user');
      }
    })
  }

  @Builder
  private buildCornerMaskLayer(surface: SurfaceRenderState, frame: SurfaceDimensions): void {
    if (this.shouldMaskTopLeftCorner(surface)) {
      this.buildCornerMaskBlock(frame.leftVp, frame.topVp, CornerMaskPosition.TopLeft)
    }
    if (this.shouldMaskTopRightCorner(surface)) {
      this.buildCornerMaskBlock(this.getCornerMaskRight(frame), frame.topVp, CornerMaskPosition.TopRight)
    }
    if (this.shouldMaskBottomLeftCorner(surface)) {
      this.buildCornerMaskBlock(frame.leftVp, this.getCornerMaskBottom(frame), CornerMaskPosition.BottomLeft)
    }
    if (this.shouldMaskBottomRightCorner(surface)) {
      this.buildCornerMaskBlock(this.getCornerMaskRight(frame), this.getCornerMaskBottom(frame), CornerMaskPosition.BottomRight)
    }
  }

  @Builder
  private buildCornerMaskBlock(x: number, y: number, cornerPosition: CornerMaskPosition): void {
    SurfaceCornerMask({ radius: SURFACE_CORNER_RADIUS, cornerPosition })
    .position({ x, y })
    .hitTestBehavior(HitTestMode.Transparent)
    .zIndex(2)
  }

  @Builder
  private buildFullscreenBackButton(surface: SurfaceRenderState): void {
    Image($rawfile('icons/icon_back.svg'))
      .width(18)
      .height(18)
      .fillColor('#1A1A1A')
      .padding(9)
      .width(36)
      .height(36)
      .backgroundColor('rgba(255,255,255,0.88)')
      .borderRadius(18)
      .position({ x: 12, y: 10 })
      .zIndex(3)
      .hitTestBehavior(HitTestMode.Default)
      .onClick(() => {
        LxAppSurface.backIn(surface);
      })
  }

  private findSurface(id: string, appId: string): SurfaceRenderState | null {
    for (let i = 0; i < this.surfaces.length; i++) {
      const surface = this.surfaces[i];
      if (surface.id === id && surface.appId === appId) {
        return surface;
      }
    }
    return null;
  }

  private replaceSurface(nextSurface: SurfaceRenderState): void {
    const key = this.surfaceKey(nextSurface.id, nextSurface.appId);
    const next: SurfaceRenderState[] = [];
    for (let i = 0; i < this.surfaces.length; i++) {
      const surface = this.surfaces[i];
      if (this.surfaceKey(surface.id, surface.appId) === key) {
        next.push(nextSurface);
      } else {
        next.push(surface);
      }
    }
    this.surfaces = next;
  }

  private getWebController(surface: SurfaceRenderState): webview.WebviewController {
    const key = this.surfaceKey(surface.id, surface.appId);
    let controller = this.webControllers.get(key) ?? null;
    if (!controller) {
      controller = new webview.WebviewController();
      this.webControllers.set(key, controller);
    }
    return controller;
  }

  /** What to run once the surface's view is gone. By then the controller is no longer its own. */
  private leavesWebDocument(surface: SurfaceRenderState): () => void {
    const controller = this.getWebController(surface);
    return () => leaveWebDocument(controller);
  }

  /** A browser tab's document ends with the tab, and any other with its surface. */
  private endOwnDocument(surface: SurfaceRenderState): void {
    const controller = this.webControllers.get(this.surfaceKey(surface.id, surface.appId));
    if (controller && !surface.browserTabId) {
      endWebDocument(controller);
    }
  }

  private loadWebSurfaceError(controller: webview.WebviewController, failingUrl: string): void {
    try {
      const html: string = webviewLoadErrorDocument(failingUrl);
      controller.loadData(html, 'text/html', 'UTF-8', failingUrl, failingUrl);
    } catch (error) {
      LxLog.e(TAG, `failed to render surface load error: ${error}`);
    }
  }

  private getPageController(surface: SurfaceRenderState): webview.WebviewController {
    return this.pageControllers.get(this.surfaceKey(surface.id, surface.appId)) ?? new webview.WebviewController();
  }

  private surfaceKey(id: string, appId: string): string {
    return `${appId}::${id}`;
  }

  /**
   * The mount's frame, which `LxAppNavigation` applies: the whole window while a window surface
   * shows, the panel's content while a side panel child shows, else none.
   */
  private publishFrame(): void {
    let frame: LayerFrame = NO_FRAME;
    if (this.hasVisibleSurface()) {
      frame = WINDOW_FRAME;
    } else if (this.surfaces.some((surface: SurfaceRenderState) => surface.isVisible && this.asideChildShown(surface))) {
      frame = AsideRegionModel.frame(this.aside, AsidePart.Child);
    }
    AppStorage.setOrCreate<LayerFrame>(SURFACE_FRAME_KEY, frame);
  }

  private hasVisibleSurface(): boolean {
    // A side panel child blocks only its own rect; the main beside it stays touchable.
    for (let i = 0; i < this.surfaces.length; i++) {
      if (this.surfaces[i].isVisible && !this.surfaces[i].inAside) {
        return true;
      }
    }
    return false;
  }

  private getCornerMaskRight(frame: SurfaceDimensions): number {
    return frame.leftVp + frame.widthVp - SURFACE_CORNER_RADIUS;
  }

  private getCornerMaskBottom(frame: SurfaceDimensions): number {
    return frame.topVp + frame.heightVp - SURFACE_CORNER_RADIUS;
  }

  private shouldMaskTopLeftCorner(surface: SurfaceRenderState): boolean {
    return surface.position === SurfacePosition.Center || surface.position === SurfacePosition.Bottom || surface.position === SurfacePosition.Right;
  }

  private shouldMaskTopRightCorner(surface: SurfaceRenderState): boolean {
    return surface.position === SurfacePosition.Center || surface.position === SurfacePosition.Bottom || surface.position === SurfacePosition.Left;
  }

  private shouldMaskBottomLeftCorner(surface: SurfaceRenderState): boolean {
    return surface.position === SurfacePosition.Center || surface.position === SurfacePosition.Top || surface.position === SurfacePosition.Right;
  }

  private shouldMaskBottomRightCorner(surface: SurfaceRenderState): boolean {
    return surface.position === SurfacePosition.Center || surface.position === SurfacePosition.Top || surface.position === SurfacePosition.Left;
  }

  private getRightMaskWidth(frame: SurfaceDimensions): number {
    return Math.max(0, frame.screenWidthVp - frame.leftVp - frame.widthVp);
  }

  private getBottomMaskHeight(frame: SurfaceDimensions): number {
    return Math.max(0, frame.screenHeightVp - frame.topVp - frame.heightVp);
  }

  private getBorderRadius(surface: SurfaceRenderState): BorderRadiuses {
    if (surface.inAside || this.shouldUseFullscreenWindow(surface)) {
      return { topLeft: 0, topRight: 0, bottomLeft: 0, bottomRight: 0 };
    }
    if (surface.frame.widthVp > 0 && surface.frame.heightVp > 0) {
      switch (surface.position) {
        case SurfacePosition.Bottom:
          return { topLeft: SURFACE_CORNER_RADIUS, topRight: SURFACE_CORNER_RADIUS, bottomLeft: 0, bottomRight: 0 };
        case SurfacePosition.Left:
          return { topLeft: 0, topRight: SURFACE_CORNER_RADIUS, bottomLeft: 0, bottomRight: SURFACE_CORNER_RADIUS };
        case SurfacePosition.Right:
          return { topLeft: SURFACE_CORNER_RADIUS, topRight: 0, bottomLeft: SURFACE_CORNER_RADIUS, bottomRight: 0 };
        case SurfacePosition.Top:
          return { topLeft: 0, topRight: 0, bottomLeft: SURFACE_CORNER_RADIUS, bottomRight: SURFACE_CORNER_RADIUS };
        default:
          break;
      }
    }
    return {
      topLeft: SURFACE_CORNER_RADIUS,
      topRight: SURFACE_CORNER_RADIUS,
      bottomLeft: SURFACE_CORNER_RADIUS,
      bottomRight: SURFACE_CORNER_RADIUS
    };
  }

  /** The content's corners: square where a strip lies above it. */
  private contentBorderRadius(surface: SurfaceRenderState): BorderRadiuses {
    const card = this.getBorderRadius(surface);
    if (!hasDocumentStrip(surface)) {
      return card;
    }
    return { topLeft: 0, topRight: 0, bottomLeft: card.bottomLeft, bottomRight: card.bottomRight };
  }

  /** 0 without a strip. */
  private documentTop(surface: SurfaceRenderState): number {
    if (!hasDocumentStrip(surface)) {
      return 0;
    }
    return documentTopVp(this.shouldUseFullscreenWindow(surface) ? 0 : this.frameOf(surface).topVp, this.safeTop);
  }

  private cardColor(surface: SurfaceRenderState): ResourceColor {
    // A web address expects the browser's.
    if (surface.content === CONTENT_URL && !hasDocumentStrip(surface)) {
      return Color.White;
    }
    const dark = FloatSurfaceWindowManager.appearanceDarkForApp(surface.appId);
    return floatFloor(surface, dark, this.rolesRevision + this.appearanceRevision);
  }

  private shouldUseFullscreenWindow(surface: SurfaceRenderState): boolean {
    const frame = this.frameOf(surface);
    return frame.fullWidth && frame.fullHeight;
  }

  private hasVisibleFullscreenSurface(): boolean {
    for (let i = 0; i < this.surfaces.length; i++) {
      const surface = this.surfaces[i];
      if (surface.isVisible && this.shouldUseFullscreenWindow(surface)) {
        return true;
      }
    }
    return false;
  }

  private syncFullscreenMode(): void {
    if (this.hasVisibleFullscreenSurface()) {
      this.enterFullscreenMode();
    } else {
      this.exitFullscreenMode();
    }
  }

  private enterFullscreenMode(): void {
    if (this.fullscreenWindowActive) {
      return;
    }
    this.fullscreenWindowActive = true;
    const opVersion = ++this.windowOpVersion;
    try {
      const context = getContext(this) as common.UIAbilityContext;
      context.windowStage.getMainWindow().then((mainWindow) => {
        if (opVersion !== this.windowOpVersion) {
          return;
        }
        mainWindow.setWindowSystemBarEnable([])
          .then(() => {
            if (opVersion !== this.windowOpVersion) {
              return;
            }
            hilog.info(DOMAIN, TAG, 'Entered fullscreen surface mode');
          })
          .catch(() => {
            if (opVersion !== this.windowOpVersion) {
              return;
            }
            this.fullscreenWindowActive = false;
            LxLog.e(TAG, 'Failed to apply fullscreen surface bars');
          });
      }).catch(() => {
        if (opVersion !== this.windowOpVersion) {
          return;
        }
        this.fullscreenWindowActive = false;
        LxLog.e(TAG, 'Failed to get main window for fullscreen surface');
      });
    } catch {
      this.fullscreenWindowActive = false;
      LxLog.e(TAG, 'Failed to enter fullscreen surface mode');
    }
  }

  private exitFullscreenMode(): void {
    if (!this.fullscreenWindowActive) {
      return;
    }
    this.fullscreenWindowActive = false;
    const opVersion = ++this.windowOpVersion;
    try {
      const context = getContext(this) as common.UIAbilityContext;
      context.windowStage.getMainWindow().then((mainWindow) => {
        if (opVersion !== this.windowOpVersion) {
          return;
        }
        mainWindow.setWindowSystemBarEnable(['status', 'navigation'])
          .then(() => {
            if (opVersion !== this.windowOpVersion) {
              return;
            }
            return mainWindow.setPreferredOrientation(Lingxia.hostOrientation());
          })
          .then(() => {
            if (opVersion !== this.windowOpVersion) {
              return;
            }
            hilog.info(DOMAIN, TAG, 'Exited fullscreen surface mode');
          })
          .catch(() => {
            if (opVersion !== this.windowOpVersion) {
              return;
            }
            LxLog.e(TAG, 'Failed to restore fullscreen surface bars');
          });
      }).catch(() => {
        if (opVersion !== this.windowOpVersion) {
          return;
        }
        LxLog.e(TAG, 'Failed to get main window for fullscreen surface restore');
      });
    } catch {
      LxLog.e(TAG, 'Failed to exit fullscreen surface mode');
    }
  }
}
