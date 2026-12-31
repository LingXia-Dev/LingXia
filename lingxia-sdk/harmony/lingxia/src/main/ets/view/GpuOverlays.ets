import { display, FrameNode, window } from '@kit.ArkUI';
import { gpuOverlayEscape, gpuOverlayPlace } from 'liblingxia.so';
import { Lingxia } from '../app/Lingxia';
import { LxLog } from '../app/LxLog';
import { GpuPage } from './GpuPage';
import { GpuPageModel, GpuPages } from './GpuPages';
import { backClosesKeyboard, hideKeyboard } from './SoftKeyboard';
import type { FloatInputWindow } from '../lxapp/APIs/surface/FloatSurfaceWindow';
import { CAPSULE_ID, CAPSULE_ROW_ID } from '../lxapp/LxAppDrawables';

const TAG = 'LingXia.Overlay';
const ROUTE = 'LingXiaGpuOverlay';
const PREFIX = 'lx_gpu_overlay_';

class InputWindow {
  id: number = 0;
  left: number = 0;
  top: number = 0;
  density: number = 1;
}

class ReceiverJson {
  kind: string = '';
  label: string = '';
  app_id?: string;
  page_instance_id?: string;
  webtag?: string;
}

function who(kind: string, label: string, appId?: string, pageInstanceId?: string): ReceiverJson {
  const out = new ReceiverJson();
  out.kind = kind;
  out.label = label;
  out.app_id = appId;
  out.page_instance_id = pageInstanceId;
  return out;
}

class ReceiverAnswer {
  windowPoint: number[] = [];
  receiver: ReceiverJson = new ReceiverJson();
  localPoint?: number[];
}

class Overlay {
  readonly page: GpuPageModel;
  win: window.Window | null = null;
  blocking: boolean = false;
  focused: boolean = false;
  closed: boolean = false;
  /** Kept for a later show: a new sub-window costs the system a surface. */
  hidden: boolean = false;
  ready: boolean = false;
  minimizing: boolean = false;
  /** The page its glass shows, by token. */
  beneath: number | undefined = undefined;
  /** The display its window was sized for, in px. */
  size: number[] = [0, 0];
  /** Follows the main window: a turn, a fold or a split moves the page under this one. */
  follow: (() => void) | undefined = undefined;

  constructor(page: GpuPageModel) {
    this.page = page;
  }
}

/**
 * Window overlays: a see-through GPU page in a sub-window over the main window, which Rust knows
 * as window 1. Rust owns the page; this makes only the sub-window and its `GpuPage`. A toast's
 * window takes no touches and no focus; a dialog's takes both, and Back cancels it.
 */
export class GpuOverlays {
  private static overlays: Map<number, Overlay> = new Map();
  private static coveredBottom: number = 0;

  /** A bar covers the main window's bottom `height` px, 0 once it is gone: a notice stays above it. */
  static coverBottom(height: number): void {
    GpuOverlays.coveredBottom = height;
    GpuOverlays.overlays.forEach((overlay: Overlay) => GpuOverlays.clearBar(overlay));
  }

  /** A dialog lies over the bar and keeps the whole window. */
  private static clearBar(overlay: Overlay): void {
    overlay.page.coveredBottom = overlay.blocking ? 0 : GpuOverlays.coveredBottom;
  }

  /**
   * The app window a real touch at main-window point (x, y) vp reaches: the newest shown overlay
   * that takes touches over it, then the focused float, then the main window. JSON for the window injector.
   */
  static inputWindowAt(x: number, y: number, float: FloatInputWindow | undefined): string {
    const stage = Lingxia.windowStage;
    if (!stage) {
      return '';
    }
    const main = stage.getMainWindowSync().getWindowProperties();
    const density = display.getDefaultDisplaySync().densityPixels;
    const px = main.windowRect.left + x * density;
    const py = main.windowRect.top + y * density;
    const accepts = (own: window.WindowProperties): boolean => {
      const r = own.windowRect;
      return own.touchable && px >= r.left && px < r.left + r.width && py >= r.top && py < r.top + r.height;
    };
    const panel = float?.win.getWindowProperties();
    let chosen = panel !== undefined && accepts(panel) ? panel : main;
    const overlays = Array.from(GpuOverlays.overlays.values()).reverse();
    for (const overlay of overlays) {
      if (overlay.win === null || overlay.closed || overlay.hidden) {
        continue;
      }
      const own = overlay.win.getWindowProperties();
      if (accepts(own)) {
        chosen = own;
        break;
      }
    }
    return JSON.stringify({
      id: chosen.id,
      left: chosen.windowRect.left - main.windowRect.left,
      top: chosen.windowRect.top - main.windowRect.top,
      density: density,
      displayLeft: main.windowRect.left,
      displayTop: main.windowRect.top
    });
  }

  /**
   * Where a GPU page's view sits in its window now, in vp, as `[x, y]` JSON; empty for no such page.
   * Read from the node: a window offset (the keyboard's) moves it without a layout change of its own.
   */
  static pageWindowOrigin(webTag: string, float: window.Window | undefined): string {
    const page = GpuPages.byWebTag(webTag);
    if (page === undefined) {
      return '';
    }
    const stage = Lingxia.windowStage;
    if (stage && !GpuOverlays.overlays.has(page.token)) {
      const main = stage.getMainWindowSync();
      const node = (float ?? main).getUIContext().getAttachedFrameNodeById(`lx-gpu-page-${page.token}`);
      const at = node?.getPositionToWindowWithTransform();
      const x = at?.x ?? page.origin[0];
      const y = at?.y ?? page.origin[1];
      if (float === undefined) {
        return JSON.stringify([x, y]);
      }
      const own = float.getWindowProperties().windowRect;
      const base = main.getWindowProperties().windowRect;
      const density = display.getDefaultDisplaySync().densityPixels;
      return JSON.stringify([x + (own.left - base.left) / density, y + (own.top - base.top) / density]);
    }
    return JSON.stringify(page.origin);
  }

  /**
   * Who takes a touch at window point (x, y) vp: the window `inputWindowAt` picks, then in the
   * main window the topmost shown node under the point, as ArkUI's default hit test blocks the
   * siblings behind a hit node. `{windowPoint, receiver, localPoint?}`, receiver tagged by `kind`.
   */
  static inputReceiverAt(x: number, y: number, float: FloatInputWindow | undefined): string {
    const stage = Lingxia.windowStage;
    if (!stage) {
      return '';
    }
    const answer = (receiver: ReceiverJson, local?: number[]): string => {
      const out = new ReceiverAnswer();
      out.windowPoint = [x, y];
      out.receiver = receiver;
      out.localPoint = local;
      return JSON.stringify(out);
    };
    const main = stage.getMainWindowSync();
    const chosen = JSON.parse(GpuOverlays.inputWindowAt(x, y, float)) as InputWindow;
    const localX = x - chosen.left / chosen.density;
    const localY = y - chosen.top / chosen.density;
    const panel = float !== undefined && chosen.id === float.win.getWindowProperties().id ? float : undefined;
    const target = panel?.win ?? main;
    if (chosen.id !== target.getWindowProperties().id) {
      return answer(who('feedback', 'feedback layer'), [localX, localY]);
    }
    // A system window (a permission sheet, an alert) over ours holds the focus and takes the touch.
    if (!target.isFocused()) {
      return answer(who('system', 'a window over the app'));
    }
    const ui = target.getUIContext();
    let root: FrameNode | null = null;
    // ArkUI can find another window's page by id. A float has its own unique root.
    if (panel !== undefined) {
      root = ui.getAttachedFrameNodeById(panel.rootId);
    } else {
      const anchors: string[] = GpuPages.all()
        .filter((page: GpuPageModel) => !GpuOverlays.overlays.has(page.token))
        .map((page: GpuPageModel) => `lx-gpu-page-${page.token}`);
      anchors.push(CAPSULE_ID);
      for (const id of anchors) {
        root = ui.getAttachedFrameNodeById(id);
        if (root !== null) {
          break;
        }
      }
    }
    if (root === null) {
      return answer(who('other', 'no laid-out view'));
    }
    for (let up = root.getParent(); up !== null; up = up.getParent()) {
      root = up;
    }
    const density = chosen.density;
    const within = (node: FrameNode): boolean => {
      const at = node.getPositionToWindowWithTransform();
      const size = node.getMeasuredSize();
      const left = at.x ?? 0;
      const top = at.y ?? 0;
      return localX >= left && localY >= top && localX < left + (size.width ?? 0) / density && localY < top + (size.height ?? 0) / density;
    };
    // ArkUI's own dispatch skips a None node and passes a Transparent one through to its siblings.
    const behavior = (node: FrameNode): string => {
      const match = /"hitTestBehavior":"(?:HitTestMode\.)?(\w+)"/.exec(JSON.stringify(node.getInspectorInfo()));
      return match === null ? 'Default' : match[1];
    };
    const handles = (node: FrameNode): boolean => {
      const id = node.getId();
      if (id.startsWith('lx-gpu-page-') || node.getNodeType() === 'Web' || node.getNodeType() === 'XComponent') {
        return true;
      }
      const bound = node.getInteractionEventBindingInfo(EventQueryType.ON_CLICK);
      return bound !== undefined
        && (bound.baseEventRegistered || bound.nodeEventRegistered || bound.nativeEventRegistered);
    };
    const hit = (node: FrameNode): FrameNode | null => {
      if (!node.isVisible() || !within(node)) {
        return null;
      }
      const mode = behavior(node);
      if (mode === 'None') {
        return null;
      }
      for (let i = node.getChildrenCount() - 1; i >= 0; i--) {
        const child = node.getChild(i);
        const found = child === null ? null : hit(child);
        if (found !== null) {
          return found;
        }
      }
      // Only a node that handles input takes the touch; a bare wrapper lets it fall through.
      return mode === 'Block' || (mode !== 'Transparent' && handles(node)) ? node : null;
    };
    const deepest = hit(root);
    if (deepest === null) {
      return answer(who('other', 'nothing takes the touch'));
    }
    for (let node: FrameNode | null = deepest; node !== null; node = node.getParent()) {
      const id = node.getId();
      if (id.startsWith('lx-gpu-page-')) {
        const token = Number(id.substring('lx-gpu-page-'.length));
        if (GpuOverlays.overlays.has(token)) {
          return answer(who('feedback', 'feedback layer'), [localX, localY]);
        }
        const page = GpuPages.byToken(token);
        if (page === undefined || page.pageInstanceId.length === 0) {
          return answer(who('other', 'a GPU view of no page'));
        }
        const at = node.getPositionToWindowWithTransform();
        return answer(who('page', 'GPU page', page.appId, page.pageInstanceId),
          [localX - (at.x ?? 0), localY - (at.y ?? 0)]);
      }
      if (node.getNodeType() === 'Web') {
        // A page's WebView carries its webtag in its id; the core names the page from it.
        const web = who('webview', 'WebView page');
        web.webtag = id.startsWith('lx-web-') ? id.substring('lx-web-'.length) : '';
        return answer(web);
      }
      if (id === CAPSULE_ID || id === CAPSULE_ROW_ID || id.startsWith('lx-bar-')) {
        return answer(who('chrome', id));
      }
    }
    return answer(who('other', `${deepest.getNodeType()} ${deepest.getId()} in the window`.replace('  ', ' ')));
  }

  static open(page: GpuPageModel): void {
    GpuPages.moved = GpuOverlays.pageMoved;
    const overlay = new Overlay(page);
    GpuOverlays.clearBar(overlay);
    GpuOverlays.overlays.set(page.token, overlay);
    GpuOverlays.create(overlay).catch((error: Error) => {
      if (overlay.closed) {
        return;
      }
      LxLog.e(TAG, `open failed: ${error.message}`);
    });
  }

  private static async create(overlay: Overlay): Promise<void> {
    const stage = Lingxia.windowStage;
    if (!stage) {
      throw new Error('windowStage missing');
    }
    const win = await stage.createSubWindowWithOptions(`${PREFIX}${overlay.page.token}`, {
      title: '',
      decorEnabled: false,
      isModal: false,
      // Above float sub-windows (zLevel 1), below the dev mark (10).
      zLevel: 5,
    });
    if (overlay.closed) {
      await win.destroyWindow();
      return;
    }
    overlay.win = win;
    // Overlap independent window setup with content loading; background color needs loaded content.
    await Promise.all([
      win.loadContentByName(ROUTE),
      GpuOverlays.fit(overlay),
      win.setWindowLayoutFullScreen(true),
      win.setWindowFocusable(overlay.focused),
      win.setWindowTouchable(overlay.blocking),
    ]);
    if (overlay.closed) {
      return;
    }
    await win.setWindowBackgroundColor('#00000000');
    if (overlay.closed) {
      return;
    }
    overlay.follow = () => {
      GpuOverlays.fit(overlay)
        .then(() => GpuOverlays.place(overlay))
        .catch((error: Error) => LxLog.w(TAG, `fit: ${error.message}`));
    };
    stage.getMainWindowSync().on('windowRectChange', overlay.follow);
    // ArkUI creates the XComponent surface only on show. Present the empty,
    // transparent page once without taking touches or focus.
    if (!overlay.hidden) {
      GpuOverlays.place(overlay);
    }
    await win.showWindow();
    if (overlay.closed) {
      return;
    }
    overlay.ready = true;
    if (overlay.hidden) {
      GpuPages.reveal(overlay.page, () => {
        if (!overlay.closed && overlay.hidden) {
          GpuOverlays.minimize(overlay);
        }
      });
      return;
    }
    GpuOverlays.place(overlay);
    if (overlay.focused) {
      GpuOverlays.shiftFocus(overlay, true);
    }
  }

  /** Sizes the window to the display. */
  private static async fit(overlay: Overlay): Promise<void> {
    const info = display.getDefaultDisplaySync();
    const win = overlay.win;
    if (win === null || (overlay.size[0] === info.width && overlay.size[1] === info.height)) {
      return;
    }
    overlay.size = [info.width, info.height];
    await Promise.all([
      win.resize(info.width, info.height),
      win.moveWindowTo(0, 0),
    ]);
  }

  /** Page `token` was laid out: an overlay's own, or one that overlays look at. */
  private static pageMoved(token: number): void {
    GpuOverlays.overlays.forEach((overlay: Overlay) => {
      if (overlay.page.token === token || overlay.beneath === token) {
        GpuOverlays.place(overlay);
      }
    });
  }

  static look(token: number, page: number | undefined): void {
    const overlay = GpuOverlays.overlays.get(token);
    if (overlay !== undefined) {
      overlay.beneath = page;
      GpuOverlays.place(overlay);
    }
  }

  /** Tells the renderer where the page lies on the overlay, whose window is the whole display. */
  private static place(overlay: Overlay): void {
    const stage = Lingxia.windowStage;
    const own = overlay.win?.getWindowProperties().windowRect;
    if (!stage || overlay.beneath === undefined || own === undefined || own.width <= 0 || own.height <= 0) {
      return;
    }
    const main = stage.getMainWindowSync();
    const node = main.getUIContext().getAttachedFrameNodeById(`lx-gpu-page-${overlay.beneath}`);
    if (node === null) {
      return;
    }
    const density = display.getDefaultDisplaySync().densityPixels;
    const at = node.getPositionToWindowWithTransform();
    const size = node.getMeasuredSize();
    const rect = main.getWindowProperties().windowRect;
    gpuOverlayPlace(overlay.page.token,
      (rect.left + (at.x ?? 0) * density - own.left) / own.width,
      (rect.top + (at.y ?? 0) * density - own.top) / own.height,
      (size.width ?? 0) / own.width,
      (size.height ?? 0) / own.height);
  }

  static input(token: number, block: boolean): void {
    const overlay = GpuOverlays.overlays.get(token);
    if (overlay === undefined || overlay.blocking === block) {
      return;
    }
    overlay.blocking = block;
    GpuOverlays.clearBar(overlay);
    overlay.win?.setWindowTouchable(block).catch((error: Error) => LxLog.e(TAG, `touchable: ${error.message}`));
  }

  static focus(token: number, focused: boolean): void {
    const overlay = GpuOverlays.overlays.get(token);
    if (overlay === undefined || overlay.focused === focused) {
      return;
    }
    overlay.focused = focused;
    if (focused) {
      hideKeyboard();
    }
    const win = overlay.win;
    if (win === null) {
      return;
    }
    win.setWindowFocusable(focused)
      .then(() => GpuOverlays.shiftFocus(overlay, focused))
      .catch((error: Error) => LxLog.e(TAG, `focusable: ${error.message}`));
  }

  /** Hides the window, keeping it and its page; it passes input and focus back first. */
  static hide(token: number): void {
    const overlay = GpuOverlays.overlays.get(token);
    if (overlay === undefined || overlay.hidden) {
      return;
    }
    GpuOverlays.input(token, false);
    GpuOverlays.focus(token, false);
    overlay.hidden = true;
    GpuOverlays.minimize(overlay);
  }

  private static minimize(overlay: Overlay): void {
    const win = overlay.win;
    if (!overlay.ready || overlay.minimizing || win === null) {
      return;
    }
    // A real toast can arrive while the empty window is being minimized.
    overlay.minimizing = true;
    win.minimize().catch((error: Error) => LxLog.e(TAG, `hide: ${error.message}`)).finally(() => {
      overlay.minimizing = false;
      if (!overlay.closed && !overlay.hidden) {
        GpuOverlays.showReady(overlay);
      }
    });
  }

  static show(token: number): void {
    const overlay = GpuOverlays.overlays.get(token);
    if (overlay === undefined || !overlay.hidden) {
      return;
    }
    overlay.hidden = false;
    if (overlay.ready && !overlay.minimizing) {
      GpuOverlays.showReady(overlay);
    }
  }

  private static showReady(overlay: Overlay): void {
    GpuOverlays.place(overlay);
    overlay.win?.showWindow()
      .then(() => GpuOverlays.place(overlay))
      .catch((error: Error) => LxLog.e(TAG, `show: ${error.message}`));
  }

  /** Moves key focus to the overlay, or back to the main window. */
  private static shiftFocus(overlay: Overlay, focused: boolean): void {
    const stage = Lingxia.windowStage;
    const win = overlay.win;
    if (!stage || win === null) {
      return;
    }
    try {
      const main = stage.getMainWindowSync().getWindowProperties().id;
      const own = win.getWindowProperties().id;
      window.shiftAppWindowFocus(focused ? main : own, focused ? own : main)
        .catch((error: Error) => LxLog.w(TAG, `focus shift: ${error.message}`));
    } catch (error) {
      LxLog.w(TAG, `focus shift: ${error}`);
    }
  }

  static close(token: number): void {
    const overlay = GpuOverlays.overlays.get(token);
    if (overlay === undefined) {
      return;
    }
    GpuOverlays.overlays.delete(token);
    overlay.closed = true;
    if (overlay.focused) {
      GpuOverlays.shiftFocus(overlay, false);
    }
    if (overlay.follow !== undefined) {
      try {
        Lingxia.windowStage?.getMainWindowSync().off('windowRectChange', overlay.follow);
      } catch (error) {
        LxLog.w(TAG, `the main window is gone: ${error}`);
      }
      overlay.follow = undefined;
    }
    overlay.win?.destroyWindow().catch((error: Error) => LxLog.e(TAG, `close failed: ${error.message}`));
    overlay.win = null;
  }

  /** The page an overlay window shows, by its window's name. */
  static pageOf(windowName: string | undefined): GpuPageModel | undefined {
    if (windowName === undefined || !windowName.startsWith(PREFIX)) {
      return undefined;
    }
    return GpuOverlays.overlays.get(Number.parseInt(windowName.substring(PREFIX.length)))?.page;
  }

  static focused(token: number): boolean {
    return GpuOverlays.overlays.get(token)?.focused ?? false;
  }
}

@Entry({ routeName: ROUTE })
@Component
struct GpuOverlayPage {
  @State page: GpuPageModel | undefined = undefined;
  /** The window's appearance: the lxapp on screen's. */
  @StorageProp('lxAppearanceDark') dark: boolean = false;

  aboutToAppear(): void {
    try {
      this.page = GpuOverlays.pageOf(this.getUIContext().getWindowName());
    } catch (error) {
      LxLog.e(TAG, `no overlay page: ${error}`);
    }
  }

  onBackPress(): boolean {
    const page = this.page;
    if (page === undefined || !GpuOverlays.focused(page.token)) {
      return false;
    }
    if (!backClosesKeyboard(this.getUIContext())) {
      gpuOverlayEscape(page.token);
    }
    return true;
  }

  build() {
    Stack() {
      if (this.page !== undefined) {
        GpuPage({ page: this.page as GpuPageModel, floor: Color.Transparent, appearanceDark: this.dark })
      }
    }
    .width('100%')
    .height('100%')
    .padding({ bottom: px2vp(this.page?.coveredBottom ?? 0) })
    .backgroundColor(Color.Transparent)
  }
}
