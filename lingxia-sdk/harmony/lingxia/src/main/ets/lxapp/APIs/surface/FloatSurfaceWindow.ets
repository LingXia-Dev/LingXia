/**
 * Sub-window-per-float presentation for lxapp FLOAT surfaces.
 *
 * A kept-alive ArkWeb inside the main window's view tree intercepts touches
 * even while hidden (no ArkUI attribute stops it), so a hidden in-tree float
 * blocks the page underneath. Hosting each float in its own sub-window makes
 * hide() a window operation: `minimize()` hides the sub-window (content and
 * page instance stay alive), `showWindow()` restores it, and a hidden window
 * cannot intercept anything.
 *
 * The float's sole ArkWeb `Web` lives in this window's content page — the
 * main-tree SurfaceManager must never also render float-role surfaces, or the
 * WebviewController double-binds and the sub-window renders blank.
 */
import { hilog } from '@kit.PerformanceAnalysisKit';
import { LxLog } from '../../../app/LxLog';
import { window } from '@kit.ArkUI';
import { webview } from '@kit.ArkWeb';
import { Lingxia } from '../../../app/Lingxia';
import { LingXiaWebView } from '../../LingXiaWebView';
import { PersonActs } from '../../PersonActs';
import { addWebViewUiCallback, extractWebTag, removeWebViewUiCallback, WebViewInfo, WebViewManager } from '../../WebViewBridge';
import { notifyPageInstanceMounted, notifyPageInstanceVisible, urlSurfaceLoads, urlSurfacePersonActed, webviewLoadErrorDocument } from 'liblingxia.so';
import { backInSurface } from './SurfaceBack';
import { backClosesKeyboard } from '../../../view/SoftKeyboard';
import type { SurfaceDimensions, SurfaceLayoutConfig } from './SurfaceModel';
import { floatFloor, surfaceLine, SurfaceCloseButton } from './SurfaceChrome';
import { admitSurfaceDialog, WebJsDialogHost, WebJsDialogs } from '../../WebJsDialogs';
import { surfaceAnswers, WebPermissions } from '../../WebPermissions';
import { localizedString } from '../../../app/DisplayLanguageResources';
import { DevServiceMarkWindow } from '../../DevServiceMarkWindow';
import { GpuPage } from '../../../view/GpuPage';
import { GpuPageModel, GpuPages } from '../../../view/GpuPages';
import { LxAppContainer } from '../../LxAppContainer';

const DOMAIN = 0x0000;
const TAG = 'LingXia.FloatSurfaceWindow';
const FLOAT_ROUTE = 'LingXiaFloatSurface';
const FLOAT_CONTENT_PAGE = 0;
const FLOAT_CONTENT_URL = 1;
const FLOAT_MASK_COLOR = 'rgba(0,0,0,0.45)';
const FLOAT_CORNER_RADIUS = 16;

export interface FloatInputWindow {
  win: window.Window;
  rootId: string;
}

interface FloatSurfaceWindowEntry extends FloatInputWindow {
  layout: SurfaceLayoutConfig;
  onFrame: (frame: SurfaceDimensions) => void;
  sizing?: Promise<void>;
  /** Told by the content page: the window shows, or is hidden with its content alive. */
  onSight: (inSight: boolean) => void;
}

/** Close request raised from float chrome (mask tap / back). */
type FloatSurfaceCloseHandler = (id: string, appId: string, reason: string) => void;
type FloatSurfaceAppearanceHandler = (appId: string, dark: boolean) => void;

export class FloatSurfaceWindowManager {
  private static entries: Map<string, FloatSurfaceWindowEntry> = new Map();
  private static opening: Map<string, number> = new Map();
  private static nextOpenId: number = 0;
  private static closeHandler: FloatSurfaceCloseHandler | null = null;
  private static appearanceByApp: Map<string, boolean> = new Map();
  private static appearanceHandlers: Set<FloatSurfaceAppearanceHandler> = new Set();
  /**
   * Key handoff to the content page: `@Entry({ routeName })` does not receive
   * the LocalStorage passed to loadContentByName, so the page reads the key
   * here in aboutToAppear. Opens are serialized (loadContentByName is awaited
   * before the next open starts), so one slot suffices.
   */
  private static pendingKey: string = '';

  public static takePendingKey(): string {
    const key = FloatSurfaceWindowManager.pendingKey;
    FloatSurfaceWindowManager.pendingKey = '';
    return key;
  }

  public static setCloseHandler(handler: FloatSurfaceCloseHandler): void {
    FloatSurfaceWindowManager.closeHandler = handler;
  }

  public static applyAppearance(appId: string, dark: boolean): void {
    FloatSurfaceWindowManager.appearanceByApp.set(appId, dark);
    FloatSurfaceWindowManager.appearanceHandlers.forEach((handler: FloatSurfaceAppearanceHandler) => {
      handler(appId, dark);
    });
  }

  public static appearanceDarkForWebTag(webTag: string): boolean {
    return FloatSurfaceWindowManager.appearanceDarkForApp(extractWebTag(webTag)?.appId ?? '');
  }

  public static appearanceDarkForApp(appId: string): boolean {
    // No change pushed yet for this app: it draws in the scheme of the lxapp on screen.
    return FloatSurfaceWindowManager.appearanceByApp.get(appId) ?? LxAppContainer.appearanceDarkNow();
  }

  public static addAppearanceHandler(handler: FloatSurfaceAppearanceHandler): void {
    FloatSurfaceWindowManager.appearanceHandlers.add(handler);
  }

  public static removeAppearanceHandler(handler: FloatSurfaceAppearanceHandler): void {
    FloatSurfaceWindowManager.appearanceHandlers.delete(handler);
  }

  public static requestClose(key: string, reason: string): void {
    const entry = FloatSurfaceWindowManager.entries.get(key);
    if (!entry || !FloatSurfaceWindowManager.closeHandler) {
      return;
    }
    FloatSurfaceWindowManager.closeHandler(entry.layout.id, entry.layout.appId, reason);
  }

  public static layoutFor(key: string): SurfaceLayoutConfig | null {
    return FloatSurfaceWindowManager.entries.get(key)?.layout ?? null;
  }

  public static windowForPage(webTag: string): window.Window | undefined {
    return Array.from(FloatSurfaceWindowManager.entries.values())
      .find((entry: FloatSurfaceWindowEntry) => entry.layout.webTag === webTag)?.win;
  }

  public static rootId(key: string): string {
    return `lx-float-root-${key}`;
  }

  /** A minimized float keeps its page, but must never take input from the page beneath. */
  public static focusedWindow(): FloatInputWindow | undefined {
    return Array.from(FloatSurfaceWindowManager.entries.values())
      .find((entry: FloatSurfaceWindowEntry) => entry.win.isWindowShowing() && entry.win.isFocused());
  }

  public static watch(key: string, onFrame: (frame: SurfaceDimensions) => void,
    onSight: (inSight: boolean) => void): void {
    const entry = FloatSurfaceWindowManager.entries.get(key);
    if (entry) {
      entry.onFrame = onFrame;
      entry.onSight = onSight;
    }
  }

  private static async fit(win: window.Window): Promise<void> {
    const rect = Lingxia.windowStage!.getMainWindowSync().getWindowProperties().windowRect;
    await win.resize(rect.width, rect.height);
    await win.moveWindowTo(rect.left, rect.top);
  }

  public static resize(key: string, frame: SurfaceDimensions): void {
    const entry = FloatSurfaceWindowManager.entries.get(key);
    if (!entry) return;
    entry.onFrame(frame);
    // Window operations must wait for content, and a slow resize must not win over a later turn.
    if (entry.sizing) {
      entry.sizing = entry.sizing.then(async () => {
        if (FloatSurfaceWindowManager.entries.get(key) === entry) {
          await FloatSurfaceWindowManager.fit(entry.win);
        }
      }).catch((error: Error) => {
        hilog.warn(DOMAIN, TAG, `float resize failed: ${error}`);
      });
    }
  }

  public static has(key: string): boolean {
    return FloatSurfaceWindowManager.entries.has(key);
  }

  public static isOpening(key: string): boolean {
    return FloatSurfaceWindowManager.opening.has(key);
  }

  /** Create (or re-present) the float's sub-window and show it. */
  public static async open(key: string, layout: SurfaceLayoutConfig): Promise<boolean> {
    const existing = FloatSurfaceWindowManager.entries.get(key);
    if (existing) {
      existing.layout = layout;
      existing.onFrame(layout.frame);
      return FloatSurfaceWindowManager.show(key);
    }
    const stage = Lingxia.windowStage;
    if (!stage) {
      LxLog.e(TAG, 'open failed: windowStage not initialized');
      return false;
    }
    const openId = ++FloatSurfaceWindowManager.nextOpenId;
    FloatSurfaceWindowManager.opening.set(key, openId);
    let entry: FloatSurfaceWindowEntry | undefined = undefined;
    try {
      // zLevel 1 stays under the dev mark (zLevel 10). A plain createSubWindow
      // stacks by show order and paints its ArkWeb over that chip.
      const win = await stage.createSubWindowWithOptions(FloatSurfaceWindowManager.windowName(key), {
        title: 'LingXia',
        decorEnabled: false,
        isModal: false,
        zLevel: 1,
      });
      if (FloatSurfaceWindowManager.opening.get(key) !== openId) {
        await win.destroyWindow().catch(() => {});
        return false;
      }
      FloatSurfaceWindowManager.opening.delete(key);
      entry = {
        win, layout, rootId: FloatSurfaceWindowManager.rootId(key), onSight: () => {}, onFrame: () => {}
      };
      FloatSurfaceWindowManager.entries.set(key, entry);
      FloatSurfaceWindowManager.pendingKey = key;
      await win.loadContentByName(FLOAT_ROUTE);
      if (FloatSurfaceWindowManager.entries.get(key) !== entry) {
        return false;
      }
      // Full-screen: the content page draws the dim mask + the float rect, so
      // tap-outside-to-close matches the in-tree presentation. Window calls
      // must come AFTER loadContentByName or they throw "window state abnormal".
      entry.sizing = FloatSurfaceWindowManager.fit(win);
      await entry.sizing;
      if (FloatSurfaceWindowManager.entries.get(key) !== entry) {
        return false;
      }
      await win.setWindowBackgroundColor('#00000000');
      if (FloatSurfaceWindowManager.entries.get(key) !== entry) {
        return false;
      }
      await win.showWindow();
      if (FloatSurfaceWindowManager.entries.get(key) !== entry) {
        return false;
      }
      await DevServiceMarkWindow.raise();
      if (FloatSurfaceWindowManager.entries.get(key) !== entry) {
        return false;
      }
      hilog.info(DOMAIN, TAG, `float window shown key=${key}`);
      return true;
    } catch (error) {
      const closedWhileOpening = entry === undefined
        ? FloatSurfaceWindowManager.opening.get(key) !== openId
        : FloatSurfaceWindowManager.entries.get(key) !== entry;
      if (FloatSurfaceWindowManager.opening.get(key) === openId) {
        FloatSurfaceWindowManager.opening.delete(key);
      }
      if (closedWhileOpening) {
        return false;
      }
      LxLog.e(TAG, `open failed key=${key}: ${error}`);
      // Never leave a half-created window behind — even unshown it can hold
      // focus and block the app's input.
      await FloatSurfaceWindowManager.close(key);
      return false;
    }
  }

  public static async show(key: string): Promise<boolean> {
    const entry = FloatSurfaceWindowManager.entries.get(key);
    if (!entry) {
      return false;
    }
    try {
      entry.onSight(true);
      await entry.win.showWindow();
      await DevServiceMarkWindow.raise();
      return true;
    } catch (error) {
      LxLog.e(TAG, `show failed key=${key}: ${error}`);
      return false;
    }
  }

  /** Hide the sub-window; the ArkWeb content and page instance stay alive. */
  public static async hide(key: string): Promise<boolean> {
    const entry = FloatSurfaceWindowManager.entries.get(key);
    if (!entry) {
      return false;
    }
    try {
      entry.onSight(false);
      await entry.win.minimize();
      return true;
    } catch (error) {
      LxLog.e(TAG, `hide failed key=${key}: ${error}`);
      return false;
    }
  }

  public static async close(key: string): Promise<void> {
    FloatSurfaceWindowManager.opening.delete(key);
    const entry = FloatSurfaceWindowManager.entries.get(key);
    if (!entry) {
      return;
    }
    FloatSurfaceWindowManager.entries.delete(key);
    try {
      await entry.win.destroyWindow();
    } catch (error) {
      hilog.warn(DOMAIN, TAG, `destroy failed key=${key}: ${error}`);
    }
  }

  private static windowName(key: string): string {
    return `lx_float_${key.replace(/[^0-9A-Za-z]/g, '_')}`;
  }
}

/**
 * Sub-window content: full-screen dim mask (tap closes) + the float rect
 * hosting the surface's sole Web. Mirrors the in-tree float presentation.
 */
@Entry({ routeName: 'LingXiaFloatSurface' })
@Component
struct LingXiaFloatSurfacePage {
  @State lxFloatKey: string = '';
  @State private pageWebTag: string = '';
  @State private layout: SurfaceLayoutConfig | null = null;
  @State private appearanceDark: boolean = false;
  @State private inSight: boolean = true;
  @StorageProp('lxHostRoles') private rolesRevision: number = 0;
  @State private cardDark: boolean = false;
  /** A GPU page shown in this float: its XComponent lives here, not in the main window. */
  @State private gpuPage: GpuPageModel | undefined = undefined;
  private gpuCreated = (page: GpuPageModel): void => {
    if (page.webTag === this.layout?.webTag) this.showGpuPage(page);
  };
  private pageController: webview.WebviewController = new webview.WebviewController();
  private personActs: PersonActs = new PersonActs();
  private webDialogs: WebJsDialogs = new WebJsDialogs(admitSurfaceDialog);
  private webPermissions: WebPermissions = new WebPermissions(
    this.webDialogs,
    (key: string) => localizedString(getContext(this).resourceManager, key),
    surfaceAnswers
  );
  private urlController: webview.WebviewController = new webview.WebviewController();
  private webViewUiCallback = (action: string, info: WebViewInfo): void => {
    if (action === 'create') {
      this.tryAttachPage();
      this.tryAttachUrl();
    }
  };
  private appearanceHandler = (appId: string, dark: boolean): void => {
    // A GPU page has no web view tag; its layout's tag names the app.
    const webTag = this.pageWebTag.length > 0 ? this.pageWebTag : (this.layout?.webTag ?? '');
    if ((extractWebTag(webTag)?.appId ?? '') === appId) this.appearanceDark = dark;
    if (this.layout?.appId === appId) this.cardDark = dark;
  };

  aboutToAppear() {
    this.lxFloatKey = FloatSurfaceWindowManager.takePendingKey();
    this.layout = FloatSurfaceWindowManager.layoutFor(this.lxFloatKey);
    if (!this.layout) {
      LxLog.e(TAG, `float page has no layout key=${this.lxFloatKey}`);
    } else {
      const id = this.layout.id;
      FloatSurfaceWindowManager.watch(this.lxFloatKey, (frame: SurfaceDimensions) => {
        if (this.layout) this.layout.frame = frame;
      }, (inSight: boolean) => {
        this.inSight = inSight;
        this.webDialogs.sees(id, inSight);
      });
      this.cardDark = FloatSurfaceWindowManager.appearanceDarkForApp(this.layout.appId);
    }
    addWebViewUiCallback(this.webViewUiCallback);
    FloatSurfaceWindowManager.addAppearanceHandler(this.appearanceHandler);
    this.tryAttachPage();
    this.tryAttachUrl();
    if (this.layout?.content === FLOAT_CONTENT_PAGE) {
      const page = GpuPages.byWebTag(this.layout.webTag);
      if (page !== undefined) this.showGpuPage(page);
      GpuPages.onCreated(this.gpuCreated);
    }
  }

  aboutToDisappear() {
    GpuPages.off(this.gpuCreated);
    removeWebViewUiCallback(this.webViewUiCallback);
    FloatSurfaceWindowManager.removeAppearanceHandler(this.appearanceHandler);
  }

  onBackPress(): boolean {
    if (backClosesKeyboard(this.getUIContext())) {
      return true;
    }
    const layout = this.layout;
    const close = (): void => FloatSurfaceWindowManager.requestClose(this.lxFloatKey, 'user');
    if (layout !== null && !backInSurface(layout, close)) {
      // Unhandled, Back would close this window and not the app behind it.
      Lingxia.context?.moveAbilityToBackground().catch((error: Error) => {
        LxLog.e(TAG, `moveAbilityToBackground failed: ${error}`);
      });
    }
    return true;
  }

  private tryAttachPage(): void {
    const layout = this.layout;
    if (!layout || layout.content !== FLOAT_CONTENT_PAGE || this.pageWebTag.length > 0) {
      return;
    }
    const infos = WebViewManager.getAllWebViewInfos();
    for (let i = 0; i < infos.length; i++) {
      const info = infos[i];
      if (info.webtag === layout.webTag) {
        this.pageController = info.controller;
        this.pageWebTag = info.webtag;
        this.appearanceDark = FloatSurfaceWindowManager.appearanceDarkForWebTag(info.webtag);
        notifyPageInstanceMounted(layout.pageInstanceId);
        notifyPageInstanceVisible(layout.pageInstanceId);
        hilog.info(DOMAIN, TAG, `attached float page webtag=${info.webtag}`);
        return;
      }
    }
  }

  private tryAttachUrl(): void {
    const layout = this.layout;
    if (!layout || layout.content !== FLOAT_CONTENT_URL || !layout.browserTabId || this.pageWebTag.length > 0) {
      return;
    }
    const controller = WebViewManager.findBrowserWebview(layout.browserTabId);
    if (!controller) return;
    const infos = WebViewManager.getAllWebViewInfos();
    for (let i = 0; i < infos.length; i++) {
      if (infos[i].controller === controller) {
        this.urlController = controller;
        this.pageWebTag = infos[i].webtag;
        this.appearanceDark = FloatSurfaceWindowManager.appearanceDarkForWebTag(infos[i].webtag);
        return;
      }
    }
  }

  /** Nothing is on screen under a float: its page shows from its first frame. */
  private showGpuPage(page: GpuPageModel): void {
    this.appearanceDark = FloatSurfaceWindowManager.appearanceDarkForWebTag(page.webTag);
    this.gpuPage = page;
    GpuPages.reveal(page, () => {});
  }

  private isFullscreen(): boolean {
    return this.layout?.frame.fullWidth === true && this.layout?.frame.fullHeight === true;
  }

  private cardColor(): ResourceColor {
    // A web address expects the browser's.
    if (this.layout!.content === FLOAT_CONTENT_URL) {
      return Color.White;
    }
    return floatFloor(this.layout!, this.cardDark, this.rolesRevision);
  }

  build() {
    Stack() {
      if (this.layout) {
        if (!this.isFullscreen() && (this.layout!.modal || this.layout!.dismissOnOutside)) {
          Column()
            .width('100%')
            .height('100%')
            .backgroundColor(this.layout!.modal ? FLOAT_MASK_COLOR : Color.Transparent)
            .onClick(() => {
              if (this.layout!.dismissOnOutside) {
                FloatSurfaceWindowManager.requestClose(this.lxFloatKey, 'user');
              }
            })
        }
        Column() {
          if (this.layout!.content === FLOAT_CONTENT_URL && this.layout!.browserTabId && this.pageWebTag.length > 0) {
            LingXiaWebView({
              webTag: this.pageWebTag,
              controller: this.urlController,
              appearanceDark: this.appearanceDark,
              inSight: this.inSight,
              renderVisibility: Visibility.Visible,
              renderWidth: '100%',
              renderHeight: '100%',
              renderZIndex: 0
            })
          } else if (this.layout!.content === FLOAT_CONTENT_URL && !this.layout!.browserTabId) {
            Web({
              src: this.layout!.url,
              controller: this.urlController
            })
              .domStorageAccess(true)
              .javaScriptAccess(true)
              .fileAccess(true)
              .mixedMode(MixedMode.None)
              .onErrorReceive((event) => {
                if (!event || !event.request || !event.error || !event.request.isMainFrame()) return;
                const info = (event.error.getErrorInfo() ?? '').toLowerCase();
                if (info === 'err_aborted' || info === 'net::err_aborted') return;
                const failingUrl = event.request.getRequestUrl() ?? this.layout!.url;
                const html: string = webviewLoadErrorDocument(failingUrl);
                this.urlController.loadData(html, 'text/html', 'UTF-8', failingUrl, failingUrl);
              })
              .onLoadIntercept((event) => {
                const targetUrl = event?.data?.getRequestUrl() ?? '';
                if (!targetUrl) return false;
                if (PersonActs.started(event!.data)) {
                  urlSurfacePersonActed(this.layout!.id, true);
                }
                const allowed: boolean = urlSurfaceLoads(this.layout!.id, targetUrl, event!.data.isMainFrame(), false);
                if (allowed && event!.data.isMainFrame()) {
                  this.webDialogs.loads(this.layout!.id, targetUrl);
                }
                return !allowed;
              })
              .onPageBegin(() => this.webDialogs.pageBegins(this.layout!.id))
              .onAlert((event) => this.webDialogs.alert(this.layout!.id, event))
              .onConfirm((event) => this.webDialogs.confirm(this.layout!.id, event))
              .onPrompt((event) => this.webDialogs.prompt(this.layout!.id, event))
              .onBeforeUnload((event) => this.webDialogs.beforeUnload(event))
              .onHttpAuthRequest((event) => this.webDialogs.login(
                this.layout!.id, event, this.urlController.getUrl() ?? ''))
              .onPermissionRequest((event) => this.webPermissions.capture(
                this.layout!.id, event.request, !this.inSight))
              .onGeolocationShow((event) => this.webPermissions.location(
                this.layout!.id, event, !this.inSight))
              .multiWindowAccess(false)
              .allowWindowOpenMethod(false)
              .onTouch((event: TouchEvent) => {
                if (this.personActs.isTap(event)) {
                  urlSurfacePersonActed(this.layout!.id, false);
                }
              })
              .onMouse((event: MouseEvent) => {
                if (this.personActs.isPress(event)) {
                  urlSurfacePersonActed(this.layout!.id, false);
                }
              })
              .onKeyEvent((event: KeyEvent) => {
                if (this.personActs.isKey(event)) {
                  urlSurfacePersonActed(this.layout!.id, false);
                }
              })
              .width('100%')
              .height('100%')
          } else if (this.gpuPage !== undefined) {
            GpuPage({
              page: this.gpuPage,
              pageVisible: true,
              floor: this.cardColor(),
              appearanceDark: this.appearanceDark
            })
          } else if (this.pageWebTag.length > 0) {
            LingXiaWebView({
              webTag: this.pageWebTag,
              controller: this.pageController,
              floor: this.cardColor(),
              appearanceDark: this.appearanceDark,
              renderVisibility: Visibility.Visible,
              renderWidth: '100%',
              renderHeight: '100%',
              renderZIndex: 0
            })
          }
        }
        .width(this.isFullscreen() ? '100%' : `${this.layout!.frame.widthVp}vp`)
        .height(this.isFullscreen() ? '100%' : `${this.layout!.frame.heightVp}vp`)
        .position(this.isFullscreen() ? { x: 0, y: 0 } : { x: this.layout!.frame.leftVp, y: this.layout!.frame.topVp })
        .backgroundColor(this.cardColor())
        .borderRadius(this.isFullscreen() ? 0 : FLOAT_CORNER_RADIUS)
        .clip(!this.isFullscreen())
        .shadow(this.isFullscreen() ? { radius: 0, color: Color.Transparent } :
          { radius: 18, color: '#2E000000', offsetY: 4 })
        if (!this.isFullscreen()) {
          Column()
            .width(this.layout!.frame.widthVp)
            .height(this.layout!.frame.heightVp)
            .position({ x: this.layout!.frame.leftVp, y: this.layout!.frame.topVp })
            .border(surfaceLine(this.cardDark, this.rolesRevision, this.layout!.frame))
            .borderRadius(FLOAT_CORNER_RADIUS)
            .hitTestBehavior(HitTestMode.None)
        }
        if (this.layout!.content === FLOAT_CONTENT_URL && !this.layout!.browserTabId) {
          WebJsDialogHost({ dialogs: this.webDialogs })
        }
        if (this.layout!.closeButton) {
          SurfaceCloseButton({
            surfaceRightVp: this.isFullscreen() ? this.layout!.frame.screenWidthVp : this.layout!.frame.leftVp + this.layout!.frame.widthVp,
            surfaceTopVp: this.isFullscreen() ? 0 : this.layout!.frame.topVp,
            onPressed: () => {
              FloatSurfaceWindowManager.requestClose(this.lxFloatKey, 'user');
            }
          })
        }
      }
    }
    .id(FloatSurfaceWindowManager.rootId(this.lxFloatKey))
    .width('100%')
    .height('100%')
    .backgroundColor(Color.Transparent)
    .expandSafeArea([SafeAreaType.SYSTEM], [SafeAreaEdge.TOP, SafeAreaEdge.BOTTOM])
  }
}
