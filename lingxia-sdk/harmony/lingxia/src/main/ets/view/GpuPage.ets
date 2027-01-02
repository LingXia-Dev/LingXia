import { KeyboardAvoidMode, PathShape, window } from '@kit.ArkUI';
import { pointer } from '@kit.InputKit';
import { webview } from '@kit.ArkWeb';
import { hilog } from '@kit.PerformanceAnalysisKit';
import { common, Configuration, EnvironmentCallback } from '@kit.AbilityKit';
import { accessibility } from '@kit.AccessibilityKit';
import { autoFillManager } from '@kit.AbilityKit';
import { Lingxia } from '../app/Lingxia';
import {
  GpuAutofillField, GpuClipMount, GpuFeedback, GpuPageModel, GpuPages, GpuRecovery, GpuSelectionHandles,
  GpuWebViewMount,
} from './GpuPages';
import { GpuFrameTextMenu } from './generated/GpuFrame';
import { HostOverlays } from '../lxapp/HostOverlays';
import { localizedString } from '../app/DisplayLanguageResources';
import { closedByBack } from './SoftKeyboard';
import { LingXiaWebView } from '../lxapp/LingXiaWebView';
import { WebViewInfo, WebViewManager } from '../lxapp/WebViewBridge';
import { GpuRect, sampleFacts } from './GpuEnvironment';
import { ChromeWait, PageChrome, menuFrame } from '../lxapp/tabBarGeometry';
import { observeFoldStatus } from './GpuFoldAdapter';
import { carriesFiles, droppedFiles, withOpenFiles } from './GpuFiles';
import {
  gpuPageMount,
  gpuPageMeasured,
  gpuPageCover,
  gpuPageSetVisible,
  gpuPageWindowVisible,
  gpuPageWindowFocus,
  gpuPageRetry,
  gpuPageBack,
  gpuPageWebHandoff,
  gpuPageAccessibilityStrings,
  gpuPageInputBlocked,
  gpuPageFileDrag,
  gpuPageFileDrop,
  gpuPageTextMenuAction,
  gpuPageTextMenuDismissed,
  gpuPageTextHandleDrag,
  gpuPageMoveTextSelection,
  gpuPageAutofillText,
  gpuPageAutofillSubmit,
  gpuPageAutofillBlurred,
  gpuPageKeyboardReturns,
  getDisplayLanguage,
} from 'liblingxia.so';

/** How an autofill proxy shows over its GPU field. The GPU field draws the text, caret and
 *  selection; the proxy only needs to exist for Password Vault, so it paints nothing. */
const AUTOFILL_PROXY_OPACITY = 0;
/** Frames to wait for a proxy to become focusable. */
const PROXY_FOCUS_TRIES = 10;

function autofillContentType(kind: string): ContentType {
  switch (kind) {
    case 'password': return ContentType.PASSWORD;
    case 'newPassword': return ContentType.NEW_PASSWORD;
    default: return ContentType.USER_NAME;
  }
}

function autofillEnterKey(enter: string): EnterKeyType {
  switch (enter) {
    case 'next': return EnterKeyType.Next;
    case 'go': return EnterKeyType.Go;
    case 'send': return EnterKeyType.Send;
    case 'search': return EnterKeyType.Search;
    case 'previous': return EnterKeyType.PREVIOUS;
    default: return EnterKeyType.Done;
  }
}

function autofillCapitalize(capitalize: string): AutoCapitalizationMode {
  switch (capitalize) {
    case 'sentences': return AutoCapitalizationMode.SENTENCES;
    case 'words': return AutoCapitalizationMode.WORDS;
    case 'characters': return AutoCapitalizationMode.ALL_CHARACTERS;
    default: return AutoCapitalizationMode.NONE;
  }
}

/** The component key of page `token`'s proxy for credential field `id`. */
function autofillKey(token: number, id: string): string {
  return `lx-autofill-${token}-${id}`;
}

/** One credential field's ArkUI input, over the GPU field; see `GpuAutofillField`. */
@Component
struct GpuAutofillProxy {
  @ObjectLink @Watch('fieldChanged') page: GpuPageModel;
  /** The field's identity. `ForEach` does not hand a changed item to a component whose key stays,
   *  so its current state is read from the page; see `field`. */
  fieldId: string = '';
  onFocused: () => void = () => {};
  onLeft: () => void = () => {};
  /** What the input shows. While it has the focus, what is typed and filled into it leads: a
   *  frame still showing the field's older value must not overwrite a keystroke. */
  @State text: string = '';
  private holds: boolean = false;
  /** The text this component last set itself: its change event is an echo, not an edit. */
  private applied: string | null = null;

  private field(): GpuAutofillField | undefined {
    return this.page.autofill.find((field: GpuAutofillField) => field.id === this.fieldId);
  }

  aboutToAppear(): void {
    this.apply(this.field()?.value ?? this.text);
  }

  fieldChanged(): void {
    if (!this.holds) {
      this.apply(this.field()?.value ?? this.text);
    }
  }

  private apply(value: string): void {
    if (value !== this.text) {
      this.applied = value;
      this.text = value;
    }
  }

  build() {
    TextInput({ text: this.text })
      .id(autofillKey(this.page.token, this.fieldId))
      .type(this.field()?.secure ?? false ? InputType.Password : InputType.Normal)
      .contentType(autofillContentType(this.field()?.kind ?? 'username'))
      .enableAutoFill(true)
      // Its animation writes a password about a second late: a submit meanwhile sent none.
      .enableAutoFillAnimation(false)
      // Only the field the core focused: ArkUI passes a lost focus on to the next focusable input,
      // which would raise the keyboard and make what was entered count as already saved.
      .focusable(this.field()?.focused ?? false)
      .enterKeyType(autofillEnterKey(this.field()?.enter ?? ''))
      .autoCapitalizationMode(autofillCapitalize(this.field()?.capitalize ?? ''))
      .showPasswordIcon(false)
      .selectionMenuHidden(true)
      .opacity(AUTOFILL_PROXY_OPACITY)
      .position({ x: this.field()?.rect[0] ?? 0, y: this.field()?.rect[1] ?? 0 })
      .width(this.field()?.rect[2] ?? 0)
      .height(this.field()?.rect[3] ?? 0)
      .padding(0)
      // Touches reach the GPU field; the core decides focus and the proxy follows it.
      .hitTestBehavior(HitTestMode.None)
      .accessibilityLevel('no-hide-descendants')
      .onFocus(() => {
        this.holds = true;
        this.onFocused();
      })
      .onBlur(() => {
        this.holds = false;
        this.onLeft();
        this.apply(this.field()?.value ?? this.text);
        // A blur the core asked for has already cleared the field's focus.
        if (this.field()?.focused === true) {
          gpuPageAutofillBlurred(this.page.token, this.fieldId);
        }
      })
      .onChange((text: string) => {
        if (text === this.applied) {
          this.applied = null;
          return;
        }
        this.applied = null;
        this.text = text;
        // Sent even when it matches `field.value`: that may still be a frame behind, so an edit
        // landing back on it (the last letter deleted) would otherwise never reach the core.
        gpuPageAutofillText(this.page.token, this.fieldId, text);
      })
      .onSubmit(() => {
        gpuPageAutofillSubmit(this.page.token, this.fieldId);
      })
  }
}

/** Core menu actions in `MenuAction` order, and their labels. */
const MENU_ACTIONS: string[] = ['cut', 'copy', 'paste', 'selectAll', 'undo', 'redo'];
const MENU_LABELS: Resource[] = [$r('app.string.lx_text_menu_cut'), $r('app.string.lx_text_menu_copy'),
  $r('app.string.lx_text_menu_paste'), $r('app.string.lx_text_menu_select_all'),
  $r('app.string.lx_text_menu_undo'), $r('app.string.lx_text_menu_redo')];
/** Text menu height and its gap to the selection, vp. */
const MENU_HEIGHT = 40;
const MENU_GAP = 8;
const PASTE = 'paste';

enum PastePlace {
  /** In the bar with the other actions. */
  BAR,
  /** In a row of the page's own above the keyboard, where nothing floats, while the bar is open. */
  ROW,
  /** Nowhere: Ctrl+V and the keyboard's own Paste remain. */
  NONE
}

/** The system lets the page read the clipboard only after a press of its own button, and it judges
 *  where that button stands. */
class PasteEntry {
  static readonly place: PastePlace = PastePlace.BAR;
}
/** A handle's knob radius, and the touch target around it, vp. */
const KNOB = 7;
// Window stop/start lines sit with the container's in the device log.
const LOG_DOMAIN = 0x0000;
const LOG_TAG = 'LingXia.Container';
const HANDLE_TOUCH = 40;
/** How long the keyboard may take to come back as another kind, ms. */
const KEYBOARD_CHANGE_MS = 500;

interface GpuWebEntry {
  webTag: string;
  controller: webview.WebviewController;
  generation: string;
}

/** One embedded `<webview>` slot positioned underneath `ContentSlot` in `GpuPage`. */
@Component
struct GpuWebSlot {
  @ObjectLink page: GpuPageModel;
  @Prop webTag: string = '';
  @Prop appearanceDark: boolean = false;
  @Prop pageVisible: boolean = true;
  controller: webview.WebviewController = new webview.WebviewController();

  private findMount(): GpuWebViewMount | null {
    for (let i = 0; i < this.page.webViews.length; i++) {
      if (this.page.webViews[i].webTag === this.webTag) {
        return this.page.webViews[i];
      }
    }
    return null;
  }

  private shown(mount: GpuWebViewMount | null): boolean {
    return mount !== null
      && this.pageVisible
      && !mount.degraded
      && mount.visibleBounds[2] > 0
      && mount.visibleBounds[3] > 0;
  }

  private outerPosition(mount: GpuWebViewMount | null): Position {
    if (mount === null) {
      return { x: 0, y: 0 };
    }
    const vis = this.shown(mount);
    return {
      x: vis ? mount.visibleBounds[0] : mount.bounds[0],
      y: vis ? mount.visibleBounds[1] : mount.bounds[1],
    };
  }

  private outerWidth(mount: GpuWebViewMount | null): number {
    if (mount === null) {
      return 1;
    }
    return Math.max(1, this.shown(mount) ? mount.visibleBounds[2] : mount.bounds[2]);
  }

  private outerHeight(mount: GpuWebViewMount | null): number {
    if (mount === null) {
      return 1;
    }
    return Math.max(1, this.shown(mount) ? mount.visibleBounds[3] : mount.bounds[3]);
  }

  private innerPosition(mount: GpuWebViewMount | null): Position {
    if (mount === null || !this.shown(mount)) {
      return { x: 0, y: 0 };
    }
    return {
      x: mount.bounds[0] - mount.visibleBounds[0],
      y: mount.bounds[1] - mount.visibleBounds[1],
    };
  }

  private innerWidth(mount: GpuWebViewMount | null): number {
    return mount !== null ? Math.max(1, mount.bounds[2]) : 1;
  }

  private innerHeight(mount: GpuWebViewMount | null): number {
    return mount !== null ? Math.max(1, mount.bounds[3]) : 1;
  }

  private radii(mount: GpuWebViewMount | null): BorderRadiuses {
    if (mount === null) {
      return { topLeft: 0, topRight: 0, bottomLeft: 0, bottomRight: 0 };
    }
    if (mount.radii !== null && mount.radii !== undefined && mount.radii.length >= 4) {
      return {
        topLeft: Math.min(mount.radii[0][0], mount.radii[0][1]),
        topRight: Math.min(mount.radii[1][0], mount.radii[1][1]),
        bottomRight: Math.min(mount.radii[2][0], mount.radii[2][1]),
        bottomLeft: Math.min(mount.radii[3][0], mount.radii[3][1]),
      };
    }
    const r = mount.radius > 0 ? mount.radius : 0;
    return { topLeft: r, topRight: r, bottomRight: r, bottomLeft: r };
  }

  /**
   * ArkWeb's own pan yields a drag of `dx`, `dy` vp when its page cannot scroll that way, so
   * the View page takes it. ArkWeb reports no page width: sideways, only the start edge yields.
   */
  private yieldsPan(dx: number, dy: number): boolean {
    const mount = this.findMount();
    if (mount === null || mount.handlesDrags === true || gpuPageInputBlocked(this.page.token)) {
      return false;
    }
    try {
      // Over-scroll excluded; ArkWeb signs it by direction, so only its size counts.
      const offset = this.controller.getPageOffset();
      if (Math.abs(dy) >= Math.abs(dx)) {
        // A finger moving down scrolls the content toward its top.
        return dy > 0 ? Math.abs(offset.y) <= 0.5
          : Math.abs(offset.y) + mount.bounds[3] >= this.controller.getPageHeight() - 0.5;
      }
      return dx > 0 && Math.abs(offset.x) <= 0.5;
    } catch (error) {
      return false;
    }
  }

  /** Feeds a yielded drag to the page from where the finger went down, in page vp. */
  private handOff(phase: number, event: GestureEvent): void {
    const mount = this.findMount();
    const finger = event.fingerList.length > 0 ? event.fingerList[0] : undefined;
    if (mount === null || finger === undefined) {
      if (phase >= 2) {
        gpuPageWebHandoff(this.page.token, 3, 0, 0, 0, 0);
      }
      return;
    }
    const origin = this.outerPosition(mount);
    const x = Number(origin.x ?? 0) + finger.localX;
    const y = Number(origin.y ?? 0) + finger.localY;
    if (phase === 0) {
      gpuPageWebHandoff(this.page.token, 0, x - event.offsetX, y - event.offsetY, 0, 0);
      gpuPageWebHandoff(this.page.token, 1, x, y, 0, 0);
      return;
    }
    gpuPageWebHandoff(this.page.token, phase, x, y, event.velocityX, event.velocityY);
  }

  private hasRadius(mount: GpuWebViewMount | null): boolean {
    if (mount === null) {
      return false;
    }
    if (mount.radius > 0) {
      return true;
    }
    if (mount.radii !== null && mount.radii !== undefined && mount.radii.length >= 4) {
      return mount.radii[0][0] > 0 || mount.radii[1][0] > 0
        || mount.radii[2][0] > 0 || mount.radii[3][0] > 0;
    }
    return false;
  }

  /**
   * Builds a winding-reversed PathShape (in px) that punches out `mount.occluders` painted above
   * this `<webview>` (e.g. a later `<webview>` or top-layer overlay). Returns `undefined` when
   * no occluder intersects the slot so plain `.clip(true)` is used.
   */
  private occluderClipShape(mount: GpuWebViewMount | null): PathShape | undefined {
    if (mount === null || !this.shown(mount) || mount.occluders === undefined || mount.occluders.length === 0) {
      return undefined;
    }
    const ox = mount.visibleBounds[0];
    const oy = mount.visibleBounds[1];
    const ow = Math.max(1, mount.visibleBounds[2]);
    const oh = Math.max(1, mount.visibleBounds[3]);
    let holes = '';
    for (let i = 0; i < mount.occluders.length; i++) {
      const occ: GpuClipMount = mount.occluders[i];
      const lx0 = Math.max(0, occ.bounds[0] - ox);
      const ly0 = Math.max(0, occ.bounds[1] - oy);
      const lx1 = Math.min(ow, occ.bounds[0] + occ.bounds[2] - ox);
      const ly1 = Math.min(oh, occ.bounds[1] + occ.bounds[3] - oy);
      if (lx1 <= lx0 || ly1 <= ly0) {
        continue;
      }
      const x0 = vp2px(lx0);
      const y0 = vp2px(ly0);
      const x1 = vp2px(lx1);
      const y1 = vp2px(ly1);
      const r = Math.min(vp2px(Math.max(0, occ.radius)), (x1 - x0) * 0.5, (y1 - y0) * 0.5);
      // Counter-clockwise sub-path punches a hole inside the clockwise outer rect under nonzero winding.
      if (r > 0.5) {
        holes += ` M${x0 + r} ${y0} A${r} ${r} 0 0 0 ${x0} ${y0 + r} L${x0} ${y1 - r} A${r} ${r} 0 0 0 ${x0 + r} ${y1} L${x1 - r} ${y1} A${r} ${r} 0 0 0 ${x1} ${y1 - r} L${x1} ${y0 + r} A${r} ${r} 0 0 0 ${x1 - r} ${y0} Z`;
      } else {
        holes += ` M${x0} ${y0} L${x0} ${y1} L${x1} ${y1} L${x1} ${y0} Z`;
      }
    }
    if (holes.length === 0) {
      return undefined;
    }
    const W = vp2px(ow);
    const H = vp2px(oh);
    return new PathShape({ commands: `M0 0 L${W} 0 L${W} ${H} L0 ${H} Z${holes}` });
  }

  build() {
    Stack({ alignContent: Alignment.TopStart }) {
      Column() {
        LingXiaWebView({
          webTag: this.webTag,
          controller: this.controller,
          syncRender: true,
          appearanceDark: this.findMount()?.dark ?? this.appearanceDark,
          renderVisibility: Visibility.Visible,
          renderWidth: this.innerWidth(this.findMount()),
          renderHeight: this.innerHeight(this.findMount()),
          renderBorderRadius: this.radii(this.findMount()),
          renderClip: this.hasRadius(this.findMount()),
          renderHitTest: this.shown(this.findMount()) ? HitTestMode.Default : HitTestMode.None,
          yieldsPan: (dx: number, dy: number): boolean => this.yieldsPan(dx, dy),
        })
      }
      .position(this.innerPosition(this.findMount()))
      .width(this.innerWidth(this.findMount()))
      .height(this.innerHeight(this.findMount()))
    }
    .position(this.outerPosition(this.findMount()))
    .width(this.outerWidth(this.findMount()))
    .height(this.outerHeight(this.findMount()))
    .clip(true)
    .clipShape(this.occluderClipShape(this.findMount()))
    // Wins only once ArkWeb's own pan rejected the drag.
    .gesture(PanGesture()
      .onActionStart((event: GestureEvent) => this.handOff(0, event))
      .onActionUpdate((event: GestureEvent) => this.handOff(1, event))
      .onActionEnd((event: GestureEvent) => this.handOff(2, event))
      .onActionCancel(() => gpuPageWebHandoff(this.page.token, 3, 0, 0, 0, 0)))
    .opacity(this.shown(this.findMount()) ? 1 : 0)
    .hitTestBehavior(this.shown(this.findMount()) ? HitTestMode.Default : HitTestMode.None)
    .accessibilityLevel((!this.shown(this.findMount()) || (this.findMount()?.accessibilityHidden === true))
      ? 'no-hide-descendants' : 'auto')
  }
}

/**
 * A GPU page: the `ContentSlot` Rust mounts its XComponent node into, and the chrome a
 * native renderer cannot draw itself (press feedback, selection handles and text menu,
 * recovery). Spans the window; host bars overlap it and arrive as `chrome` in device
 * pixels.
 */
@Component
export struct GpuPage {
  @ObjectLink page: GpuPageModel;
  /** The host's bars over the page. */
  @Prop @Watch('remeasure') chrome: PageChrome = new PageChrome();
  refitChrome: (width: number, height: number) => PageChrome = () => new PageChrome();
  @Prop @Watch('visibilityChanged') pageVisible: boolean = true;
  /** The page floor, shown until the surface holds a frame: an empty surface is black. */
  @Prop floor: ResourceColor = Color.White;
  /** The lxapp's resolved scheme, as its chrome draws it: a pin or Auto changes it at once,
   *  where the window configuration lags or hides the system's own. */
  @Prop @Watch('remeasure') appearanceDark: boolean = false;
  private rect: GpuRect = new GpuRect();
  /** How far pull-to-refresh has the page moved down now, in vp. */
  pulled: () => number = (): number => 0;
  /** `rect` without the pull: a pulled page keeps its insets, or its content would jump. */
  private rest: GpuRect | null = null;
  private win: window.Window | null = null;
  /** This page's own window listeners: `off` without them drops every page's on the window. */
  private onAvoidArea: ((options: window.AvoidAreaOptions) => void) | null = null;
  private onWindowEvent: (event: window.WindowEventType) => void = (event: window.WindowEventType): void => {
    if (event === window.WindowEventType.WINDOW_INACTIVE || event === window.WindowEventType.WINDOW_ACTIVE) {
      gpuPageWindowFocus(this.page.token, event === window.WindowEventType.WINDOW_ACTIVE);
    }
  };
  private onWindowVisible: ((visible: boolean) => void) | null = null;
  private onKeyboardShown: ((info: window.KeyboardInfo) => void) | null = null;
  private onKeyboardHidden: ((info: window.KeyboardInfo) => void) | null = null;
  /** The top of the keyboard panel on screen, device pixels; `null` while it is hidden. */
  @State keyboardTop: number | null = null;
  /** The keyboard is away between two fields: a finger on its keys must not press the page. */
  @State keyboardChanges: boolean = false;
  private keyboardChange: number = -1;
  /** Set once the page goes, so a window lookup still in flight subscribes nothing. */
  private gone: boolean = false;
  /** The newest system configuration (font size, appearance) and the subscription that brings it. */
  private config: Configuration | null = null;
  private environment: number = -1;
  /** Half-folding moves `env.hinge`'s posture without resizing the window. */
  private unsubscribeFold: (() => void) | null = null;
  /** The failure whose action was pressed: its button waits for the next report. */
  @State retried: GpuRecovery | null = null;
  @State backed: GpuRecovery | null = null;
  /** The system's overlap with the page's bottom edge (navigation indicator), in px. */
  @State systemBottom: number = 0;
  @State menuWidth: number = 0;
  @State private measuredActions: string = '';
  /** The page's size, vp, for keeping the menu on screen. */
  @State pageWidth: number = 0;
  @State pageHeight: number = 0;
  /** Bumped when child WebView controllers attach or detach so `renderableWebEntries` refreshes. */
  @State childWebRev: number = 0;
  private webViewUiCallback: (action: string, info: WebViewInfo) => void = (_action: string, info: WebViewInfo) => {
    if (info.webtag.indexOf('~child~') >= 0) {
      this.childWebRev += 1;
    }
  };
  /** The grabbed handle: which end, and the finger's offset from its line middle. */
  private grabbed: number = -1;
  private grabOffset: number[] = [0, 0];
  /** Recovery strings by name, read in the app's display language as the page is. */
  private messages: string[] = ['lx_gpu_update_required', 'lx_gpu_session_failed', 'lx_gpu_update_failed',
    'lx_gpu_display_failed', 'lx_gpu_slow_load'];
  private actions: string[] = ['lx_gpu_retry', 'lx_gpu_reload', 'lx_gpu_keep_waiting'];
  private static readonly KEEP_WAITING = 2;

  private keyboardFocus: () => boolean = () => this.getUIContext().getFocusController().isActive();
  private cursor: (name: string) => void = (name: string) => {
    const cursors = this.getUIContext().getCursorController();
    const style = pointerStyle(name);
    if (style === undefined) {
      cursors.restoreDefault();
    } else {
      cursors.setCursor(style);
    }
  };
  /** The system's reduce-motion setting changed: the page's `reducedMotion` follows. */
  private onReduceMotion: (reduced: boolean) => void = (_reduced: boolean) => this.remeasure();

  /** Focuses the proxy of field `id`. It mounts, or becomes focusable, in the same update that names
   *  it focused, and `requestFocus` throws until that is laid out: ask again on the next frames. */
  private focusProxy(id: string, tries: number): void {
    const wanted = this.page.autofill.find((field: GpuAutofillField) => field.id === id);
    if (this.gone || wanted?.focused !== true) {
      return;
    }
    try {
      this.getUIContext().getFocusController().requestFocus(autofillKey(this.page.token, id));
    } catch (e) {
      if (tries < PROXY_FOCUS_TRIES) {
        setTimeout(() => this.focusProxy(id, tries + 1), 16);
      } else {
        hilog.warn(0x0000, 'LingXia', `autofill field cannot take focus: ${JSON.stringify(e)}`);
      }
    }
  }

  private autofillFocus: (id: string | null) => void = (id: string | null) => {
    const context = this.getUIContext();
    if (id !== null) {
      // The core scrolls the field above the keyboard; ArkUI lifting the window for the proxy
      // too would move the page twice.
      if (this.avoidBefore === null) {
        this.avoidBefore = context.getKeyboardAvoidMode();
        context.setKeyboardAvoidMode(KeyboardAvoidMode.NONE);
      }
      setTimeout(() => this.focusProxy(id, 0), 0);
      return;
    }
    if (this.autofillHolder !== null) {
      this.autofillHolder = null;
      context.getFocusController().clearFocus();
    }
    if (this.avoidBefore !== null) {
      context.setKeyboardAvoidMode(this.avoidBefore);
      this.avoidBefore = null;
    }
  };
  /** The fields leave the page, their proxies still mounted: offer to save what those hold. A
   *  submit does not: the page may refuse what was entered. */
  private autofillSave: () => void = () => {
    try {
      autoFillManager.requestAutoSave(this.getUIContext(), {
        onSuccess: () => hilog.info(0x0000, 'LingXia', 'autofill save request handled'),
        onFailure: () => hilog.info(0x0000, 'LingXia', 'autofill save request declined'),
      });
    } catch (e) {
      hilog.warn(0x0000, 'LingXia', `autofill save request failed: ${JSON.stringify(e)}`);
    }
  };
  /** The field whose proxy has the window's focus. */
  private autofillHolder: string | null = null;
  /** The window's keyboard avoidance while a proxy holds the keyboard; null otherwise. */
  private avoidBefore: KeyboardAvoidMode | null = null;

  aboutToAppear(): void {
    this.gone = false;
    this.page.keyboardFocus = this.keyboardFocus;
    this.page.cursor = this.cursor;
    this.page.autofillFocus = this.autofillFocus;
    this.page.autofillSave = this.autofillSave;
    WebViewManager.addUiCallback(this.webViewUiCallback);
    if (!this.page.mounted) {
      this.page.mounted = gpuPageMount(this.page.token, this.page.content);
    }
    // The host starts hidden; `@Watch` only reports later changes.
    gpuPageSetVisible(this.page.token, this.pageVisible);
    this.accessibilityStrings();
    const context = Lingxia.context as common.UIAbilityContext;
    // A system font size change reaches the page as new text-scale facts.
    const callback: EnvironmentCallback = {
      onConfigurationUpdated: (config: Configuration): void => {
        this.config = config;
        this.accessibilityStrings();
        this.remeasure();
      },
      onMemoryLevel: (_level: number): void => {}
    };
    this.environment = context.getApplicationContext().on('environment', callback);
    try {
      accessibility.onAnimationReduceStateChange(this.onReduceMotion);
    } catch (_) {
      // Before API 23 there is no such setting to follow.
    }
    this.unsubscribeFold = observeFoldStatus((): void => this.remeasure());
    // This component's own window: the last-created one is a float's sub-window while it exists.
    const named: window.Window | undefined = this.ownWindow();
    (named !== undefined ? Promise.resolve(named) : window.getLastWindow(context)).then((win: window.Window) => {
      if (this.gone) {
        return;
      }
      this.win = win;
      const onAvoidArea = (_options: window.AvoidAreaOptions): void => {
        this.remeasure();
      };
      const onWindowVisible = (visible: boolean): void => {
        hilog.info(LOG_DOMAIN, LOG_TAG, `gpu window visible token=${this.page.token} visible=${visible}`);
        // System events can be missed while the app is suspended.
        if (visible) {
          this.remeasure();
        }
        gpuPageWindowVisible(this.page.token, visible);
      };
      // Both fire again when the panel changes height: a candidate row, another input method.
      const onKeyboardShown = (info: window.KeyboardInfo): void => {
        this.endKeyboardChange();
        this.keyboardTop = info.endRect.height > 0 ? info.endRect.top : null;
        hilog.info(LOG_DOMAIN, LOG_TAG,
          `gpu keyboard panel token=${this.page.token} top=${info.endRect.top} height=${info.endRect.height}`);
        this.remeasure();
      };
      const hidden = (): void => {
        this.endKeyboardChange();
        this.keyboardTop = null;
        this.remeasure();
      };
      const onKeyboardHidden = (_info: window.KeyboardInfo): void => {
        if (closedByBack() || !gpuPageKeyboardReturns(this.page.token)) {
          hidden();
        } else if (!this.keyboardChanges) {
          this.keyboardChanges = true;
          this.keyboardChange = setTimeout(hidden, KEYBOARD_CHANGE_MS);
        }
      };
      this.onAvoidArea = onAvoidArea;
      this.onWindowVisible = onWindowVisible;
      this.onKeyboardShown = onKeyboardShown;
      this.onKeyboardHidden = onKeyboardHidden;
      win.on('avoidAreaChange', onAvoidArea);
      win.on('windowVisibilityChange', onWindowVisible);
      win.on('windowEvent', this.onWindowEvent);
      try {
        win.on('keyboardWillShow', onKeyboardShown);
        win.on('keyboardDidShow', onKeyboardShown);
        win.on('keyboardWillHide', onKeyboardHidden);
      } catch (_) {
        // A device without these events keeps the avoid area alone.
      }
      this.remeasure();
    });
  }

  private endKeyboardChange(): void {
    clearTimeout(this.keyboardChange);
    this.keyboardChanges = false;
  }

  private ownWindow(): window.Window | undefined {
    try {
      const name: string | undefined = this.getUIContext().getWindowName();
      return name ? window.findWindow(name) : undefined;
    } catch (_) {
      return undefined;
    }
  }

  aboutToDisappear(): void {
    WebViewManager.removeUiCallback(this.webViewUiCallback);
    try {
      accessibility.offAnimationReduceStateChange(this.onReduceMotion);
    } catch (_) {
    }
    this.unsubscribeFold?.();
    this.unsubscribeFold = null;
    if (this.environment >= 0) {
      (Lingxia.context as common.UIAbilityContext).getApplicationContext().off('environment', this.environment);
      this.environment = -1;
    }
    this.gone = true;
    this.layoutWait.reset();
    this.endKeyboardChange();
    // A replacement component may already have set its own.
    if (this.page.keyboardFocus === this.keyboardFocus) {
      this.page.keyboardFocus = null;
    }
    if (this.page.cursor === this.cursor) {
      this.page.cursor = null;
    }
    if (this.page.autofillFocus === this.autofillFocus) {
      this.page.autofillFocus = null;
    }
    if (this.page.autofillSave === this.autofillSave) {
      this.page.autofillSave = null;
    }
    if (this.avoidBefore !== null) {
      this.getUIContext().setKeyboardAvoidMode(this.avoidBefore);
      this.avoidBefore = null;
    }
    const win = this.win;
    const onAvoidArea = this.onAvoidArea;
    const onWindowVisible = this.onWindowVisible;
    if (win !== null && onAvoidArea !== null) {
      win.off('avoidAreaChange', onAvoidArea);
    }
    if (win !== null && onWindowVisible !== null) {
      win.off('windowVisibilityChange', onWindowVisible);
      win.off('windowEvent', this.onWindowEvent);
    }
    if (win !== null && this.onKeyboardShown !== null && this.onKeyboardHidden !== null) {
      try {
        win.off('keyboardWillShow', this.onKeyboardShown);
        win.off('keyboardDidShow', this.onKeyboardShown);
        win.off('keyboardWillHide', this.onKeyboardHidden);
      } catch (_) {
        // Never subscribed on this device.
      }
    }
    this.onKeyboardShown = null;
    this.onKeyboardHidden = null;
    this.onAvoidArea = null;
    this.onWindowVisible = null;
    this.win = null;
    this.page.onScreen = null;
  }

  visibilityChanged(): void {
    gpuPageSetVisible(this.page.token, this.pageVisible);
    this.trackOnScreen();
  }

  private trackOnScreen(): void {
    this.page.onScreen = this.pageVisible && this.rect.width > 0 ? this.rect : null;
  }

  private layoutWait: ChromeWait = new ChromeWait();

  remeasure(): void {
    if (this.gone || this.win === null || this.rect.width <= 0 || this.rect.height <= 0) {
      return;
    }
    const chrome = this.layoutWait.measure(this.chrome, this.rect.width, this.rect.height,
      (): void => this.remeasure(), this.refitChrome);
    if (chrome === null) return;
    const context = Lingxia.context as common.UIAbilityContext;
    const facts = sampleFacts(context, this.win, this.rest ?? this.rect, chrome.insets, getDisplayLanguage(), this.config,
      this.keyboardTop, chrome.capsule);
    facts.dark = this.appearanceDark;
    this.systemBottom = facts.system_insets[2];
    gpuPageMeasured(this.page.token, JSON.stringify(facts), this.rect.x, this.rect.y);
    if (this.page.schemeCoverFor === facts.dark) {
      this.page.schemeCoverFor = null;
      gpuPageCover(this.page.token);
    }
  }

  /** The recovery panel as automation reads it: window chrome a tap reaches. Per panel, so
   *  one leaving after the next appeared does not take the next one's elements along. */
  private recoverySource(recovery: GpuRecovery): string {
    return `gpu-recovery-${this.page.token}-${recovery.serial}`;
  }

  /** Phrases the native accessibility provider speaks, in the current language. */
  private accessibilityStrings(): void {
    const phrases: Record<string, string> = {
      'suggestions': this.text($r('app.string.lx_gpu_a11y_suggestions')),
      'level': this.text($r('app.string.lx_gpu_a11y_level')),
      'mixed': this.text($r('app.string.lx_gpu_a11y_mixed')),
      'expanded': this.text($r('app.string.lx_gpu_a11y_expanded')),
      'collapsed': this.text($r('app.string.lx_gpu_a11y_collapsed')),
      'sortedAscending': this.text($r('app.string.lx_gpu_a11y_sorted_ascending')),
      'sortedDescending': this.text($r('app.string.lx_gpu_a11y_sorted_descending')),
      'currentPage': this.text($r('app.string.lx_gpu_a11y_current_page')),
      'currentStep': this.text($r('app.string.lx_gpu_a11y_current_step')),
      'currentLocation': this.text($r('app.string.lx_gpu_a11y_current_location')),
      'currentDate': this.text($r('app.string.lx_gpu_a11y_current_date')),
      'current': this.text($r('app.string.lx_gpu_a11y_current')),
      'readOnly': this.text($r('app.string.lx_gpu_a11y_read_only')),
    };
    gpuPageAccessibilityStrings(JSON.stringify(phrases));
  }

  private appText(name: string): string {
    const resources = this.getUIContext().getHostContext()?.resourceManager;
    return resources ? localizedString(resources, name) : name;
  }

  private text(resource: Resource): string {
    return this.getUIContext().getHostContext()?.resourceManager.getStringSync(resource.id) ?? '';
  }

  private retry(recovery: GpuRecovery): void {
    if (this.retried === recovery) {
      return;
    }
    this.retried = recovery;
    gpuPageRetry(this.page.token);
  }

  private recoveryBack(recovery: GpuRecovery): void {
    if (this.backed === recovery) {
      return;
    }
    this.backed = recovery;
    if (!gpuPageBack(this.page.token)) {
      this.backed = null;
    }
  }

  /** The panel sits on the page's own canvas, in its text and accent colours, once the
   *  palette is known. */
  private recoveryCanvas(): ResourceColor {
    // Before the page ever showed, the floor is what the user has seen: the panel keeps it.
    if (!this.page.revealed || this.page.holdSurface) {
      return this.floor;
    }
    return this.page.chrome ? this.page.chrome.canvas : Color.White;
  }

  /** A banner over the kept page is a plate of its own, set off by the bars' hairline. */
  private recoveryPlate(recovery: GpuRecovery): ResourceColor {
    return recovery.retained && this.page.chrome ? this.page.chrome.bar : this.recoveryCanvas();
  }

  private recoveryText(): ResourceColor {
    return this.page.chrome ? this.page.chrome.content : '#202226';
  }

  private recoveryAccent(): ResourceColor {
    return this.page.chrome ? this.page.chrome.accent : '#007AFF';
  }

  /** A text button, as every platform's panel draws it: no plate, the accent colour. */
  @Builder
  recoveryButton(recovery: GpuRecovery, label: ResourceStr, enabled: boolean, press: () => void, part: string,
    read: () => string) {
    // Message 17, buttons 16 medium: the panel reads the same on every platform.
    Button(label, { type: ButtonType.Normal, stateEffect: true })
      .fontSize(16)
      .fontWeight(FontWeight.Medium)
      .fontColor(this.recoveryAccent())
      .backgroundColor(Color.Transparent)
      .padding({ left: 16, right: 16, top: 8, bottom: 8 })
      .constraintSize({ minWidth: 44, minHeight: 44 })
      .enabled(enabled)
      .onClick(press)
      .onAreaChange((_: Area, area: Area) => HostOverlays.place(this.recoverySource(recovery), part, read, 'button', area,
        press))
  }

  @Builder
  recoveryPanel(recovery: GpuRecovery) {
    // Host-owned: page content cannot replace its action. A failure over a kept frame sits at
    // the bottom; one with nothing worth showing covers the page, its message centred.
    Column() {
      if (recovery.retained) {
        Divider()
          .strokeWidth(px2vp(1))
          .color(this.page.chrome ? this.page.chrome.barLine : '#DCDEE2')
      }
      Column({ space: 4 }) {
        Text(this.appText(this.messages[recovery.message] ?? this.messages[3]))
          .fontSize(17)
          .fontColor(this.recoveryText())
          .textAlign(TextAlign.Center)
          .onAreaChange((_: Area, area: Area) => HostOverlays.place(this.recoverySource(recovery), 'message',
            () => this.appText(this.messages[recovery.message] ?? this.messages[3]), 'text', area))
        if (recovery.detail.length > 0) {
          // A dev build's error itself: small, monospaced, selectable, a few lines.
          Text(recovery.detail)
            .fontSize(12)
            .fontFamily('monospace')
            .fontColor(this.recoveryText())
            .opacity(0.72)
            .textAlign(TextAlign.Center)
            .maxLines(6)
            .textOverflow({ overflow: TextOverflow.Ellipsis })
            .copyOption(CopyOptions.LocalDevice)
            .margin({ top: 4 })
            .id('lx-recovery-detail')
        }
        if (recovery.back || recovery.action >= 0) {
          Row() {
            if (recovery.back) {
              this.recoveryButton(recovery, this.appText('lx_gpu_back'), this.backed !== recovery,
                () => this.recoveryBack(recovery), 'back', () => this.appText('lx_gpu_back'))
            }
            if (recovery.action >= 0) {
              this.recoveryButton(recovery, this.retried === recovery && recovery.action !== GpuPage.KEEP_WAITING
                ? this.appText('lx_gpu_retrying') : this.appText(this.actions[recovery.action]),
                this.retried !== recovery, () => this.retry(recovery), 'action',
                () => this.appText(this.actions[recovery.action]))
            }
          }
          .justifyContent(FlexAlign.Center)
        }
      }
      .width('100%')
      // A banner's plate runs to the screen's edge, its buttons above the bars and the
      // navigation indicator.
      .padding({ left: 16, right: 16, top: 16,
        bottom: 16 + (recovery.retained ? px2vp(Math.max(this.chrome.insets[2], this.systemBottom)) : 0) })
      .alignItems(HorizontalAlign.Center)
      .backgroundColor(this.recoveryPlate(recovery))
    }
    .width('100%')
    .height('100%')
    .justifyContent(recovery.retained ? FlexAlign.End : FlexAlign.Center)
    .backgroundColor(recovery.retained ? Color.Transparent : this.recoveryCanvas())
    .hitTestBehavior(recovery.retained ? HitTestMode.Transparent : HitTestMode.Default)
    .padding({
      top: px2vp(this.chrome.insets[0]), right: px2vp(this.chrome.insets[1]),
      bottom: recovery.retained ? 0 : px2vp(this.chrome.insets[2]), left: px2vp(this.chrome.insets[3]),
    })
    .onAppear(() => HostOverlays.show(this.recoverySource(recovery)))
    .onDisAppear(() => HostOverlays.drop(this.recoverySource(recovery)))
  }

  @Builder
  feedback(shape: GpuFeedback) {
    // Shapes are 12 floats each: x, y, width, height, then four corner radii pairs; the
    // first is the node, the rest clip it.
    Rect()
      .position({ x: shape.shape[0], y: shape.shape[1] })
      .width(shape.shape[2])
      .height(shape.shape[3])
      .radius([[shape.shape[4], shape.shape[5]], [shape.shape[6], shape.shape[7]],
        [shape.shape[8], shape.shape[9]], [shape.shape[10], shape.shape[11]]])
      .fill(shape.ring ? Color.Transparent : shape.color)
      .stroke(shape.ring ? shape.color : Color.Transparent)
      .strokeWidth(shape.width)
      .hitTestBehavior(HitTestMode.None)
  }

  /** Where the page ends or the keyboard begins, page vp. */
  private openBottom(): number {
    return this.keyboardTop === null ? this.pageHeight
      : Math.min(this.pageHeight, px2vp(this.keyboardTop - this.rect.y));
  }

  /** A large window is often typed in with no keyboard on screen, and its tab bar then stays over the page's end. */
  private pasteRowTop(): number {
    const bar = this.chrome.large ? px2vp(this.chrome.insets[2]) : 0;
    return Math.min(this.openBottom(), this.pageHeight - bar) - MENU_HEIGHT;
  }

  private pasteInRow(menu: GpuFrameTextMenu): boolean {
    return PasteEntry.place === PastePlace.ROW && menu.actions.indexOf(PASTE) >= 0;
  }

  private barActions(menu: GpuFrameTextMenu): string[] {
    return menu.actions.filter((action: string) => MENU_ACTIONS.indexOf(action) >= 0
      && (action !== PASTE || PasteEntry.place === PastePlace.BAR));
  }

  private menuFrame(menu: GpuFrameTextMenu): number[] {
    return menuFrame(menu.anchor[0] + menu.anchor[2] / 2, this.menuWidth, this.pageWidth,
      px2vp(this.chrome.insets[3]), px2vp(this.chrome.insets[1]), this.chrome.large);
  }

  private menuPosition(menu: GpuFrameTextMenu): Position {
    const y = menu.anchor[1], height = menu.anchor[3];
    const top = px2vp(this.chrome.insets[0]);
    const above = y - MENU_GAP - MENU_HEIGHT;
    const left = this.menuFrame(menu)[0];
    const below = y + height + MENU_GAP;
    const fits = below + MENU_HEIGHT <= this.openBottom();
    return { x: left, y: above >= top ? above : fits ? below : top + MENU_GAP };
  }

  private menuContains(menu: GpuFrameTextMenu, x: number, y: number): boolean {
    if (this.pasteInRow(menu) && y >= this.pasteRowTop()) {
      return true;
    }
    const at = this.menuPosition(menu);
    const left = Number(at.x), top = Number(at.y);
    return x >= left && x <= left + this.menuFrame(menu)[1] && y >= top && y <= top + MENU_HEIGHT;
  }

  private menuColor(): ResourceColor {
    return this.page.chrome?.dark ? '#2C2E33' : Color.White;
  }

  private menuTextColor(): ResourceColor {
    return this.page.chrome?.dark ? Color.White : '#202226';
  }

  /** The system refuses a button it finds hard to read or covered, so it has the bar's own opaque
   *  colours and nothing over it. */
  @Builder
  pasteButton() {
    PasteButton({ text: PasteDescription.PASTE, buttonType: ButtonType.Normal })
      .fontSize(14)
      .fontWeight(FontWeight.Normal)
      .fontColor(this.menuTextColor())
      .backgroundColor(this.menuColor())
      .padding({ left: 12, right: 12 })
      .height(MENU_HEIGHT)
      .borderRadius(MENU_HEIGHT / 2)
      .onClick((_: ClickEvent, result: PasteButtonOnClickResult) => {
        if (result === PasteButtonOnClickResult.SUCCESS) {
          gpuPageTextMenuAction(this.page.token, MENU_ACTIONS.indexOf(PASTE));
        } else {
          hilog.warn(LOG_DOMAIN, LOG_TAG, 'the system refused the paste button');
        }
      })
  }

  /** Shown when the bar must not hold the system's paste button. */
  @Builder
  pasteRow() {
    Row() {
      this.pasteButton()
    }
    .width('100%')
    .height(MENU_HEIGHT)
    .justifyContent(FlexAlign.End)
    .backgroundColor(this.menuColor())
    .padding({ left: px2vp(this.chrome.insets[3]), right: px2vp(this.chrome.insets[1]) })
    .position({ x: 0, y: this.pasteRowTop() })
  }

  @Builder
  private menuRow(menu: GpuFrameTextMenu) {
    Row() {
      ForEach(this.barActions(menu), (action: string) => {
        if (action === PASTE) {
          this.pasteButton()
        } else {
          Text(MENU_LABELS[MENU_ACTIONS.indexOf(action)])
            .fontSize(14)
            .fontColor(this.menuTextColor())
            .padding({ left: 12, right: 12 })
            .height(MENU_HEIGHT)
            .onClick(() => gpuPageTextMenuAction(this.page.token, MENU_ACTIONS.indexOf(action)))
        }
      }, (action: string) => action)
    }
    .onAreaChange((_: Area, area: Area) => {
      this.measuredActions = menu.actions.join();
      this.menuWidth = Number(area.width);
    })
  }

  @Builder
  textMenu(menu: GpuFrameTextMenu) {
    Stack() {
      // The system may refuse Paste inside a clipped Scroll.
      if (this.measuredActions === menu.actions.join() && this.menuWidth > this.menuFrame(menu)[1]) {
        Scroll() {
          this.menuRow(menu)
        }
        .scrollable(ScrollDirection.Horizontal)
        .scrollBar(BarState.Off)
        .constraintSize({ maxWidth: this.menuFrame(menu)[1] })
        .height(MENU_HEIGHT)
      } else {
        this.menuRow(menu)
      }
    }
    .height(MENU_HEIGHT)
    .borderRadius(MENU_HEIGHT / 2)
    .backgroundColor(this.menuColor())
    .shadow(ShadowStyle.OUTER_DEFAULT_SM)
    .position(this.menuPosition(menu))
  }

  @Builder
  handle(handles: GpuSelectionHandles, which: number, end: number[]) {
    // The knob hangs below the line end; the touch target is centred on the knob.
    Stack() {
      Column()
        .width(2)
        .height(KNOB + 1)
        .backgroundColor(handles.color)
        .position({ x: HANDLE_TOUCH / 2 - 1, y: HANDLE_TOUCH / 2 - KNOB - 9 })
      Circle()
        .width(KNOB * 2)
        .height(KNOB * 2)
        .fill(handles.color)
        .position({ x: HANDLE_TOUCH / 2 - KNOB, y: HANDLE_TOUCH / 2 - KNOB })
    }
    .width(HANDLE_TOUCH)
    .height(HANDLE_TOUCH)
    .position({ x: end[0] - HANDLE_TOUCH / 2, y: end[1] + 8 - HANDLE_TOUCH / 2 })
    .onTouch((event: TouchEvent) => this.dragHandle(which, end, event))
  }

  /** A drag from another app is over the page and may carry files. */
  private filesOver: boolean = false;

  private dragPoint(event: DragEvent): number[] {
    return [event.getWindowX() - px2vp(this.rect.x), event.getWindowY() - px2vp(this.rect.y)];
  }

  private fileDrag(event: DragEvent): void {
    const at = this.dragPoint(event);
    const taken: boolean = this.filesOver && gpuPageFileDrag(this.page.token, true, at[0], at[1]);
    event.dragBehavior = DragBehavior.COPY;
    event.setResult(taken ? DragResult.DROP_ENABLED : DragResult.DROP_DISABLED);
  }

  private fileDragLeft(): void {
    this.filesOver = false;
    gpuPageFileDrag(this.page.token, false, 0, 0);
  }

  private fileDrop(event: DragEvent): void {
    const at = this.dragPoint(event);
    const taken: boolean = this.filesOver && gpuPageFileDrag(this.page.token, true, at[0], at[1]);
    const handed = taken ? droppedFiles(event) : [];
    if (handed.length === 0) {
      event.setResult(DragResult.DRAG_FAILED);
      this.fileDragLeft();
      return;
    }
    this.filesOver = false;
    event.setResult(DragResult.DRAG_SUCCESSFUL);
    // The target keeps its drag-over look until the copies exist and the drop lands.
    withOpenFiles(handed, (files, omitted): void => {
      gpuPageFileDrop(this.page.token, at[0], at[1], files, omitted);
    });
  }

  /** A touch in page vp, whichever component reports it. */
  private pagePoint(touch: TouchObject): number[] {
    return [touch.windowX - px2vp(this.rect.x), touch.windowY - px2vp(this.rect.y)];
  }

  private dragHandle(which: number, end: number[], event: TouchEvent): void {
    event.stopPropagation();
    const touch = event.touches[0];
    if (touch === undefined) {
      return;
    }
    const point = this.pagePoint(touch);
    const x = point[0], y = point[1];
    switch (event.type) {
      case TouchType.Down:
        this.grabbed = which;
        this.grabOffset = [x - end[0], y - end[2]];
        gpuPageTextHandleDrag(this.page.token, true);
        break;
      case TouchType.Move:
        if (this.grabbed >= 0) {
          gpuPageMoveTextSelection(this.page.token, this.grabbed, x - this.grabOffset[0], y - this.grabOffset[1]);
        }
        break;
      case TouchType.Up:
      case TouchType.Cancel:
        if (this.grabbed >= 0) {
          this.grabbed = -1;
          gpuPageTextHandleDrag(this.page.token, false);
        }
        break;
    }
  }

  private renderableWebEntries(): GpuWebEntry[] {
    void this.childWebRev;
    const entries: GpuWebEntry[] = [];
    for (let i = 0; i < this.page.webViews.length; i++) {
      const mount = this.page.webViews[i];
      if (!mount.webTag) {
        continue;
      }
      const controller = WebViewManager.getController(mount.webTag);
      if (!controller) {
        continue;
      }
      const generation = WebViewManager.getGenerationForController(mount.webTag, controller);
      entries.push({ webTag: mount.webTag, controller: controller, generation: generation });
    }
    return entries;
  }

  build() {
    Stack() {
      ForEach(this.renderableWebEntries(), (entry: GpuWebEntry) => {
        GpuWebSlot({
          page: this.page,
          webTag: entry.webTag,
          controller: entry.controller,
          appearanceDark: this.page.chrome?.dark ?? false,
          pageVisible: this.pageVisible,
        })
      }, (entry: GpuWebEntry) => `${entry.webTag}@${entry.generation}`)
      // Unmounting the slot destroys the XComponent's surface; remounting creates a new one.
      if (this.page.surfaceKept) {
        ContentSlot(this.page.content)
      }
      ForEach(this.page.autofill, (field: GpuAutofillField) => {
        GpuAutofillProxy({
          page: this.page,
          fieldId: field.id,
          onFocused: () => { this.autofillHolder = field.id; },
          // By then another page may have the focus, which is not this one's to clear.
          onLeft: () => {
            if (this.autofillHolder === field.id) {
              this.autofillHolder = null;
            }
          }
        })
      }, (field: GpuAutofillField) => field.id)
      if (!this.page.revealed || this.page.holdSurface) {
        Column()
          .width('100%')
          .height('100%')
          .backgroundColor(this.floor)
          .hitTestBehavior(HitTestMode.None)
      }
      // Keyed by its shape: a builder's by-value argument is not redrawn when the feedback moves
      // from one node to another without clearing in between, as a focus ring does on each Tab.
      ForEach([this.page.press, this.page.focusRing], (shown: GpuFeedback | null) => {
        if (shown !== null) {
          this.feedback(shown)
        }
      }, (shown: GpuFeedback | null, which: number) =>
        shown === null ? `${which}` : `${which}:${shown.color}:${shown.width}:${shown.shape.join(',')}`)
      if (this.page.handles !== null) {
        ForEach(this.page.handles.ends, (end: number[] | null, which: number) => {
          if (end !== null) {
            this.handle(this.page.handles as GpuSelectionHandles, which, end)
          }
        }, (end: number[] | null, which: number) => `${which}:${end?.join(',') ?? ''}`)
      }
      // Keyed as the feedback is: another selection moves the bar and may change its actions.
      ForEach(this.page.textMenu !== null ? [this.page.textMenu] : [], (menu: GpuFrameTextMenu) => {
        if (this.barActions(menu).length > 0) {
          this.textMenu(menu)
        }
        if (this.pasteInRow(menu)) {
          this.pasteRow()
        }
      }, (menu: GpuFrameTextMenu) => `${menu.actions.join(',')}@${menu.anchor.join(',')}`)
      if (this.keyboardChanges) {
        Column()
          .width('100%')
          .height(Math.max(0, this.pageHeight - this.openBottom()))
          .position({ x: 0, y: this.openBottom() })
          .hitTestBehavior(HitTestMode.Block)
      }
      // Keyed by panel: a new one gets new nodes, so its areas and presses are its own.
      ForEach(this.page.recovery !== null ? [this.page.recovery] : [], (recovery: GpuRecovery) => {
        this.recoveryPanel(recovery)
      }, (recovery: GpuRecovery) => `${recovery.serial}`)
    }
    .id(`lx-gpu-page-${this.page.token}`)
    .width('100%')
    .height('100%')
    .onTouch((event: TouchEvent) => {
      // A touch outside the menu closes it, as the system's floating menus do.
      const menu = this.page.textMenu;
      const touch = event.touches[0];
      if (event.type === TouchType.Down && menu !== null && touch !== undefined
        && !this.menuContains(menu, this.pagePoint(touch)[0], this.pagePoint(touch)[1])) {
        // The core takes a reported dismissal as already closed and sends no update.
        this.page.textMenu = null;
        gpuPageTextMenuDismissed(this.page.token);
      }
    })
    .onDragEnter((event: DragEvent) => {
      this.filesOver = carriesFiles(event);
      this.fileDrag(event);
    })
    .onDragMove((event: DragEvent) => this.fileDrag(event))
    .onDragLeave(() => this.fileDragLeft())
    .onDrop((event: DragEvent) => this.fileDrop(event))
    .onAreaChange((_: Area, area: Area) => {
      const vp2px = (v: Length) => this.getUIContext().vp2px(Number(v));
      this.rect.x = vp2px(area.globalPosition.x ?? 0);
      this.rect.y = vp2px(area.globalPosition.y ?? 0);
      this.rect.width = vp2px(area.width);
      this.rect.height = vp2px(area.height);
      const pulled = this.pulled();
      const rest = new GpuRect();
      rest.x = this.rect.x;
      rest.width = this.rect.width;
      rest.height = this.rect.height;
      const last = this.rest;
      // A sheet that grows, or a turn, moves the page's place under the pull.
      const kept = last !== null && last.width === rest.width && last.height === rest.height;
      rest.y = pulled <= 0 ? this.rect.y : kept && last !== null ? last.y : this.rect.y - vp2px(pulled);
      this.rest = rest;
      const x = Number(area.globalPosition.x ?? 0);
      const y = Number(area.globalPosition.y ?? 0);
      if (this.page.origin[0] !== x || this.page.origin[1] !== y) {
        this.page.origin = [x, y];
      }
      this.pageWidth = Number(area.width);
      this.pageHeight = Number(area.height);
      this.trackOnScreen();
      this.remeasure();
      GpuPages.moved(this.page.token);
    })
  }
}

/** A `cursor` wire name as a system pointer style; empty and `default` restore the default. */
function pointerStyle(name: string): pointer.PointerStyle | undefined {
  switch (name) {
    case 'pointer': return pointer.PointerStyle.HAND_POINTING;
    case 'text': return pointer.PointerStyle.TEXT_CURSOR;
    case 'grab': return pointer.PointerStyle.HAND_OPEN;
    case 'grabbing': return pointer.PointerStyle.HAND_GRABBING;
    case 'crosshair': return pointer.PointerStyle.CROSS;
    case 'col-resize': return pointer.PointerStyle.RESIZE_LEFT_RIGHT;
    case 'row-resize': return pointer.PointerStyle.RESIZE_UP_DOWN;
    default: return undefined;
  }
}
