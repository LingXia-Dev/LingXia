import { hilog } from '@kit.PerformanceAnalysisKit';
import { DevServiceMarkWindow } from './DevServiceMarkWindow';
import { common, ConfigurationConstant } from '@kit.AbilityKit';
import { image } from '@kit.ImageKit';
import { LxLog } from '../app/LxLog';
import { Lingxia } from '../app/Lingxia';
import { LxApp } from './LxApp';
import { LxAppContainer, RunOnFrame } from './LxAppContainer';
import { HostOverlays } from './HostOverlays';
import { HostPalette, floorColor } from './HostRole';
import { CapsuleMenuBottomSheetComponent } from './CapsuleMenuBottomSheet';
import { SplashResources } from './SplashOverlay';
import { extractWebTag, pauseAllComponentsByAppId } from './WebViewBridge';
import { openInitialHome, onLxappOpened, onLxappClosed, onLxappSheetPresented, getTabBar, TabBarItem, TabBarState, getCurrentLxapp, CurrentLxApp, onLxappEvent, UiEventType, splashMarkLaunchFace, gpuPagesCancelTouches } from 'liblingxia.so';
import { AnimatorResult, window } from '@kit.ArkUI';
import { LxAppSurface, SurfaceManager } from './APIs/LxAppSurface';
import { surfaceLine } from './APIs/surface/SurfaceChrome';
import { AsidePart, AsideRegion, AsideRegionModel, AsideState, LayerFrame, NO_FRAME } from './AsideRegion';
import { MediaPreviewOverlay, MediaPreviewOverlayManager } from './APIs/media/MediaPreviewOverlay';
import { CameraCaptureOverlay, CameraCaptureOverlayManager } from './APIs/media/CameraCaptureOverlay';
import { PdfSinglePageViewerOverlay, PdfSingleViewerOverlayManager } from './APIs/document/PdfSinglePageViewerOverlay';
import { LocalFileChooserOverlay, LocalFileChooserOverlayManager } from './APIs/file/LocalFileChooserOverlay';
import { LxAppBrowser, LxAppBrowserManager } from './LxAppBrowser';
import { backClosesKeyboard } from '../view/SoftKeyboard';

const DOMAIN = 0xA000;
const TAG = 'LingXia.Navigation';
const CLOSE_ACCEPTED = 1;
const CLOSE_GONE = 2;
// Far enough below any phone screen that a sheet translated by it is out of view.
const SHEET_OFFSCREEN_VP: number = 1200;
// Sheet geometry and motion shared with Android, iOS and the Runner.
const SHEET_CORNER_VP: number = 16;
const SHEET_GRABBER_WIDTH_VP: number = 36;
const SHEET_GRABBER_HEIGHT_VP: number = 5;
const SHEET_GRABBER_TOP_VP: number = 5;
// A gap above the expanded sheet, so the opener still shows there.
const SHEET_EXPANDED_TOP_GAP_VP: number = 10;
const SHEET_MIN_HEIGHT_VP: number = 240;
// Only this band at the sheet's top drags it, so page content keeps its own scrolling.
const SHEET_DRAG_BAND_VP: number = 48;
// How far ahead a release's speed carries the sheet when it picks a detent.
const SHEET_FLING_PROJECTION_S: number = 0.2;
const SHEET_ENTER_MS: number = 300;
const SHEET_EXIT_MS: number = 220;
const SHEET_MIN_EXIT_MS: number = 80;
const SHEET_SETTLE_MS: number = 260;
const SHEET_MIN_SETTLE_MS: number = 120;
// Material's emphasized decelerate and accelerate curves, as Android uses.
const SHEET_EASE_DECELERATE: string = 'cubic-bezier(0.05, 0.7, 0.1, 1.0)';
const SHEET_EASE_ACCELERATE: string = 'cubic-bezier(0.3, 0.0, 0.8, 0.15)';
const SHEET_SURFACE_LIGHT: string = '#FFFFFFFF';
const SHEET_SURFACE_DARK: string = '#FF1C1C1E';

interface SheetPalette {
  scrim: string;
  grabber: string;
}

const SHEET_PALETTE: HostPalette<SheetPalette> = new HostPalette<SheetPalette>(
  { scrim: '#66000000', grabber: '#4D3C3C43' },
  { scrim: '#99000000', grabber: '#4DEBEBF5' },
  (role: (name: string) => string): SheetPalette => {
    return { scrim: role('scrim'), grabber: role('line-strong-on-overlay') };
  });

/** The card in the page's own floor, so the two are one surface. */
function sheetSurface(appId: string, dark: boolean, revision: number): string {
  const color: string = floorColor(appId, '', dark, revision);
  return color.length > 0 ? color : (dark ? SHEET_SURFACE_DARK : SHEET_SURFACE_LIGHT);
}

function rubberBand(distance: number): number {
  return distance / (1 + distance / 120);
}

function clamp(value: number, min: number, max: number): number {
  return Math.min(Math.max(value, min), max);
}

/** One guest slot: which lxapp it holds and how it draws. Replaced, never mutated. */
class GuestSlot {
  readonly appId: string;
  readonly webTag: string;
  readonly visible: boolean;
  readonly sheet: boolean;
  readonly sessionId: number;
  /** A sheet sliding out after its close: still drawn, no longer the sheet. */
  readonly closing: boolean;

  constructor(appId: string = '', webTag: string = '', visible: boolean = false, sheet: boolean = false,
    closing: boolean = false, sessionId: number = 0) {
    this.appId = appId;
    this.webTag = webTag;
    this.visible = visible;
    this.sheet = sheet;
    this.sessionId = sessionId;
    this.closing = closing;
  }

  with(visible: boolean): GuestSlot {
    return new GuestSlot(this.appId, this.webTag, visible, this.sheet, false, this.sessionId);
  }

  exiting(): GuestSlot {
    return new GuestSlot(this.appId, this.webTag, this.visible, this.sheet, true, this.sessionId);
  }

  at(webTag: string): GuestSlot {
    return new GuestSlot(this.appId, webTag, this.visible, this.sheet, this.closing, this.sessionId);
  }
}

// Back handling
/// Clears the status bar the launch layer draws under, so the skip control
/// never lands on the clock: the platform's own bar height plus the same 12
/// Android and iOS inset theirs by, so the control sits in one place across
/// the three.
const SPLASH_SKIP_TOP: number = 44 + 12;
const KEYCODE_BACK: number = 2;
const BACK_PRESS_THROTTLE_MS: number = 200;
// A system Back this soon after our edge swipe popped is the same gesture: the system
// recognises the swipe at its end, ours mid-move.
const SYSTEM_BACK_AFTER_EDGE_SWIPE_MS: number = 500;
const EDGE_SWIPE_MAX_HOLD_MS: number = 3000;

// Edge-swipe back gesture area (system gesture-back is disabled in LingxiaBaseAbility).
// Exported: each lxapp container lays the same strip over its own Web.
export const EDGE_BACK_SWIPE_ZONE_WIDTH_VP: number = 40;
// A swipe that starts within this goes back over anything that scrolls.
const EDGE_BACK_SYSTEM_ZONE_VP: number = 16;
const EDGE_BACK_SWIPE_TRIGGER_DISTANCE_VP: number = 18;
const EDGE_BACK_SWIPE_MAX_VERTICAL_DRIFT_VP: number = 200;
const EDGE_BACK_SWIPE_VERTICAL_CANCEL_MARGIN_VP: number = 8;
const EDGE_BACK_SWIPE_LEFT_DRIFT_CANCEL_VP: number = 4;
const EDGE_BACK_SWIPE_TRIGGER_HORIZONTAL_BIAS_VP: number = 6;

/**
 * Animation type enum for page transitions
 */
export enum AnimationType {
  None = 0,      // No animation (used for Launch/Replace/SwitchTab semantics)
  Forward = 1,   // Forward animation (push-style)
  Backward = 2   // Backward animation (pop-style)
}

/**
 * LxApp Navigation with pure Rust stack management
 * - Completely relies on Rust stack for LxApp management
 * - Only manages UI state for current visible LxApp
 */
@Component
export struct LxAppNavigation {
  @State isReady: boolean = false
  @State homeAppId: string = ''
  // Webtag of the page instance the home container presents.
  @State homeWebTag: string = ''
  private homeSessionId: number = 0
  @State errorMessage: string = ''

  // The touch areas of the full-window layers above the app containers.
  @StorageProp('lxAsideState') private asideState: AsideState = AsideRegionModel.emptyState()
  @StorageProp('lxSurfaceFrame') private surfaceFrame: LayerFrame = NO_FRAME
  // Splash: the launch face. Rendered as this component's very first frame —
  // before the runtime boots — so the OS start window exits straight onto
  // the cover.
  @State private splashVisible: boolean = false
  private plainBackground: boolean = false
  @State private splashOpacity: number = 1
  @State private splashScale: number = 1
  @State private splashBackground: number = 0xFFFFFFFF
  @State private splashImage: image.PixelMap | null = null
  @State private splashIsMark: boolean = false
  // Campaign: the host's own screen, handed the launch layer once the launch
  // face has done its job. Its own art, its own countdown, skippable.
  @State private campaignImage: image.PixelMap | null = null
  @State private campaignOpacity: number = 0
  @State private campaignSeconds: number = 0
  private campaignTimer: number = -1
  private campaignDismissTimer: number = -1
  private splashTimeout: number = -1
  private static current: LxAppNavigation | null = null

  /// Left-edge swipe from a container-local strip. The navigation-level strip
  /// is covered once a second lxapp's Web is on screen.
  static dispatchEdgeBackSwipe(event: TouchEvent): void {
    LxAppNavigation.current?.handleEdgeBackSwipeTouch(event);
  }

  /// System Back from the entry page's `onBackPress`: true when the app handled it.
  static handleSystemBack(): boolean {
    const navigation = LxAppNavigation.current;
    return navigation !== null && navigation.handleEntryBackPress();
  }

  // One slot per opened guest lxapp over home. An lxapp keeps its own slot
  // (one container, so one owner of its WebViews) for as long as it is mounted;
  // full screen or sheet is only how the slot draws. Unmounting a container
  // destroys its ArkWeb instances while Rust still holds their webtags, so
  // closed guests stay hidden in their own slot instead of being overwritten.
  @State private guests: GuestSlot[] = []
  @State private sheetExpanded: boolean = false
  @State private sheetHeightRatio: number = 0.7
  @State private sheetExpandable: boolean = true
  @State private sheetDismissible: boolean = true
  /** Per guest slot: reports its sheet presented once its rise ends or is cut short. */
  private sheetPresentedReports: Map<number, () => void> = new Map()
  // Each slot's sheet offset, so one sliding out never moves the next.
  @State private drags: number[] = []
  // Each slot's sheet height while a drag, settle or exit overrides its detent, else -1.
  @State private sheetHeights: number[] = []
  // Per slot, set while the sheet's height moves: its app reads the size once it rests.
  @State private sheetMovings: boolean[] = []
  // Height of the area a guest slot fills, in vp; 0 until measured.
  @State private slotHeight: number = 0
  // Top system-bar/cutout inset in vp; the window lays out full screen, so the
  // expanded sheet has to clear it itself.
  @State private sheetTopInset: number = 0
  private avoidAreaWindow: window.Window | null = null
  private onAvoidAreaChange: ((options: window.AvoidAreaOptions) => void) | null = null
  // The scheme of the lxapp on screen, the sheet's while one is up.
  @StorageProp('lxAppearanceDark') private appearanceDark: boolean = false
  @StorageProp('lxHostRoles') private hostRoles: number = 0
  private sheetDragStartTop: number = Number.NaN
  // Where the current touch went down, in the card's coordinates; -1 when unknown.
  private sheetTouchDownY: number = -1
  private sheetAnimators: (AnimatorResult | null)[] = []
  // The downward speed of the drag that dismissed the sheet, for its slide-out.
  private sheetReleaseVelocity: number = 0
  private keyboardWindow: window.Window | null = null
  private onKeyboardHeight: ((height: number) => void) | null = null
  // Per slot, bumped by each show and hide, so an exit animation that finishes
  // after the slot's next open does not hide it.
  private closeTokens: number[] = []

  // Navigation state for triggering path changes
  @State private navigationTrigger: number = 0

  private isBackHandling: boolean = false
  private lastBackHandledAt: number = 0

  private edgeBackSwipeTracking: boolean = false
  private edgeBackSwipeHeld: boolean = false
  private edgeBackSwipePoppedAt: number = 0
  private edgeBackSwipeEndedAt: number = 0
  private edgeBackSwipeTriggered: boolean = false
  private edgeBackSwipeFingerId: number = -1
  private edgeBackSwipeStartX: number = 0
  private edgeBackSwipeStartY: number = 0
  private edgeBackSwipeTriggerDistancePx: number = 0
  private edgeBackSwipeMaxVerticalDriftPx: number = 0
  private edgeBackSwipeVerticalCancelMarginPx: number = 0
  private edgeBackSwipeHorizontalTriggerBiasPx: number = 0
  private edgeBackSwipeLeftCancelThresholdPx: number = 0

  aboutToAppear() {
    hilog.info(DOMAIN, TAG, 'LxAppNavigation starting with WebView preservation');
    LxApp.setNavigationInstance(this);
    LxAppNavigation.current = this;
    this.readSheetAvoidArea();
    AsideRegionModel.watchWindow();

    if (LxApp.getInstance().getHomeAppId() !== null) {
      this.initializeLxApp();
      return;
    }

    // Cold start: put the cover on screen first, boot the runtime under it.
    this.showSplash();
    // The boot blocks this thread, so anything earlier would block the very
    // frame the start window is waiting to reveal; two frames give the
    // cover time to reach the screen.
    setTimeout(() => {
      Lingxia.initializeRuntime();
      this.initializeLxApp();
    }, 32);
  }

  /** Back in what lies over the page: whether it was handled, or undefined when nothing is there. */
  private backInActiveOverlay(): boolean | undefined {
    // Keep ordering aligned with zIndex (topmost first).
    try {
      if (LxAppBrowserManager.isShowing()) {
        hilog.info(DOMAIN, TAG, 'BackPress: in LxAppBrowser');
        LxAppBrowserManager.back();
        return true;
      }
    } catch (error) {
      LxLog.e(TAG, `Error closing LxAppBrowser: ${error}`);
    }

    try {
      if (PdfSingleViewerOverlayManager.isShowing()) {
        hilog.info(DOMAIN, TAG, 'BackPress: closing overlay PdfSinglePageViewerOverlay');
        PdfSingleViewerOverlayManager.hide();
        return true;
      }
    } catch (error) {
      LxLog.e(TAG, `Error closing overlay PdfSinglePageViewerOverlay: ${error}`);
    }

    try {
      if (LocalFileChooserOverlayManager.isShowing()) {
        hilog.info(DOMAIN, TAG, 'BackPress: closing overlay LocalFileChooserOverlay');
        LocalFileChooserOverlayManager.cancel();
        return true;
      }
    } catch (error) {
      LxLog.e(TAG, `Error closing overlay LocalFileChooserOverlay: ${error}`);
    }

    try {
      if (CameraCaptureOverlayManager.isShowing()) {
        hilog.info(DOMAIN, TAG, 'BackPress: closing overlay CameraCaptureOverlay');
        CameraCaptureOverlayManager.hide();
        return true;
      }
    } catch (error) {
      LxLog.e(TAG, `Error closing overlay CameraCaptureOverlay: ${error}`);
    }

	    try {
	      if (MediaPreviewOverlayManager.isOverlayShowing()) {
	        hilog.info(DOMAIN, TAG, 'BackPress: closing overlay MediaPreviewOverlay');
	        MediaPreviewOverlayManager.closeOverlay();
	        return true;
	      }
	    } catch (error) {
	      LxLog.e(TAG, `Error closing overlay MediaPreviewOverlay: ${error}`);
	    }

    try {
      const inSurface = LxAppSurface.back();
      if (inSurface !== undefined) {
        hilog.info(DOMAIN, TAG, `BackPress: in the top surface, handled=${inSurface}`);
        return inSurface;
      }
    } catch (error) {
      LxLog.e(TAG, `Error handling back in LxAppSurface: ${error}`);
    }

    // A side panel over the main is put away whole; its children stay open.
    if (AsideRegionModel.isOverlay()) {
      hilog.info(DOMAIN, TAG, 'BackPress: collapsing the side panel');
      AsideRegionModel.collapse();
      return true;
    }

	    return undefined;
	  }

  private handleEntryBackPress(): boolean {
    const now = Date.now();
    const held = this.edgeBackSwipeHeld && (now - this.edgeBackSwipePoppedAt) < EDGE_SWIPE_MAX_HOLD_MS;
    if (held || (now - this.edgeBackSwipeEndedAt) < SYSTEM_BACK_AFTER_EDGE_SWIPE_MS) {
      hilog.info(DOMAIN, TAG, 'BackPress: taken by the edge swipe that just popped');
      return true;
    }
    return this.handleSystemBackPress();
  }

  private handleSystemBackPress(): boolean {
    const now = Date.now();
    if (this.isBackHandling) {
      return true;
    }

    if ((now - this.lastBackHandledAt) < BACK_PRESS_THROTTLE_MS) {
      return true;
    }

    if (backClosesKeyboard(this.getUIContext())) {
      this.lastBackHandledAt = now;
      return true;
    }

    // Overlays come before the LxApp stack.
    const inOverlay = this.backInActiveOverlay();
    if (inOverlay !== undefined) {
      if (inOverlay) {
        this.lastBackHandledAt = now;
      }
      return inOverlay;
    }

    this.isBackHandling = true;
    try {
      // A sheet is off the lxapp stack but on top of its opener, so Back is its first.
      const sheetAppId: string = this.sheetAppId();
      const appId: string = sheetAppId.length > 0 ? sheetAppId : (getCurrentLxapp()?.appid ?? '');
      if (appId.length > 0) {
        if (LxAppContainer.closeGpuTopLayer(appId)) {
          hilog.info(DOMAIN, TAG, 'BackPress: closing the GPU page top layer');
          this.lastBackHandledAt = now;
          return true;
        }
        hilog.info(DOMAIN, TAG, `Forwarding system back press to ${appId}`);
        const handled: boolean = onLxappEvent(appId, UiEventType.BackPress, '');
        if (handled) {
          this.lastBackHandledAt = now;
        }
        return handled;
      }
    } catch (error) {
      LxLog.e(TAG, `Error handling system back press: ${error}`);
    } finally {
      this.isBackHandling = false;
    }
    return false;
  }

  private resetEdgeBackSwipe(): void {
    this.edgeBackSwipeTracking = false;
    this.edgeBackSwipeTriggered = false;
    this.edgeBackSwipeFingerId = -1;
    this.edgeBackSwipeStartX = 0;
    this.edgeBackSwipeStartY = 0;
  }

  private updateEdgeBackSwipeMetrics(): void {
    if (this.edgeBackSwipeTriggerDistancePx > 0) {
      return;
    }
    this.edgeBackSwipeTriggerDistancePx = vp2px(EDGE_BACK_SWIPE_TRIGGER_DISTANCE_VP);
    this.edgeBackSwipeMaxVerticalDriftPx = vp2px(EDGE_BACK_SWIPE_MAX_VERTICAL_DRIFT_VP);
    this.edgeBackSwipeVerticalCancelMarginPx = vp2px(EDGE_BACK_SWIPE_VERTICAL_CANCEL_MARGIN_VP);
    this.edgeBackSwipeHorizontalTriggerBiasPx = vp2px(EDGE_BACK_SWIPE_TRIGGER_HORIZONTAL_BIAS_VP);
    this.edgeBackSwipeLeftCancelThresholdPx = vp2px(EDGE_BACK_SWIPE_LEFT_DRIFT_CANCEL_VP);
  }

  private getTouchByFingerId(event: TouchEvent, fingerId: number): TouchObject | null {
    if (!event || !event.changedTouches) {
      return null;
    }
    for (let i = 0; i < event.changedTouches.length; i++) {
      const touch: TouchObject = event.changedTouches[i];
      if (touch.id === fingerId) {
        return touch;
      }
    }
    return null;
  }

  /** The page keeps the swipe: at the screen's very edge for a pinch or a pen, elsewhere also for a scroller. */
  private gpuPageKeepsSwipe(touch: TouchObject, startX: number): boolean {
    const sheetAppId: string = this.sheetAppId();
    const appId: string = sheetAppId.length > 0 ? sheetAppId : (getCurrentLxapp()?.appid ?? '');
    if (appId.length === 0) {
      return false;
    }
    return startX < EDGE_BACK_SYSTEM_ZONE_VP ? LxAppContainer.gpuHoldsTouches(appId)
      : LxAppContainer.gpuScrollsRightAt(appId, touch.displayX, touch.displayY);
  }

  private handleEdgeBackSwipeTouch(event: TouchEvent): void {
    if (!event) {
      return;
    }

    if ((event.type === TouchType.Up || event.type === TouchType.Cancel) && this.edgeBackSwipeHeld) {
      this.edgeBackSwipeHeld = false;
      this.edgeBackSwipeEndedAt = Date.now();
    }

    if (event.type === TouchType.Cancel) {
      this.resetEdgeBackSwipe();
      return;
    }

    if (!event.changedTouches || event.changedTouches.length === 0) {
      return;
    }

    const firstTouch: TouchObject = event.changedTouches[0];

    if (event.type === TouchType.Down) {
      if (this.gpuPageKeepsSwipe(firstTouch, firstTouch.windowX)) {
        this.resetEdgeBackSwipe();
        return;
      }
      this.updateEdgeBackSwipeMetrics();
      this.edgeBackSwipeTracking = true;
      this.edgeBackSwipeTriggered = false;
      this.edgeBackSwipeFingerId = firstTouch.id;
      this.edgeBackSwipeStartX = firstTouch.windowX;
      this.edgeBackSwipeStartY = firstTouch.windowY;
      return;
    }

    if (!this.edgeBackSwipeTracking || this.edgeBackSwipeTriggered) {
      return;
    }

    const trackingTouch: TouchObject | null = this.getTouchByFingerId(event, this.edgeBackSwipeFingerId);

    if (event.type === TouchType.Move) {
      if (!trackingTouch) {
        return;
      }
      const deltaX: number = trackingTouch.windowX - this.edgeBackSwipeStartX;
      const deltaY: number = trackingTouch.windowY - this.edgeBackSwipeStartY;

      // Swiping left (or drifting left) should not be considered for back.
      if (deltaX < -this.edgeBackSwipeLeftCancelThresholdPx) {
        this.resetEdgeBackSwipe();
        return;
      }

      // If user is clearly doing vertical scroll, abandon tracking.
      if (
        Math.abs(deltaY) > this.edgeBackSwipeMaxVerticalDriftPx &&
        Math.abs(deltaY) > (Math.abs(deltaX) + this.edgeBackSwipeVerticalCancelMarginPx)
      ) {
        this.resetEdgeBackSwipe();
        return;
      }

      if (
        deltaX >= this.edgeBackSwipeTriggerDistancePx &&
        Math.abs(deltaY) <= this.edgeBackSwipeMaxVerticalDriftPx &&
        deltaX > (Math.abs(deltaY) + this.edgeBackSwipeHorizontalTriggerBiasPx)
      ) {
        if (this.gpuPageKeepsSwipe(trackingTouch, this.edgeBackSwipeStartX)) {
          this.resetEdgeBackSwipe();
          return;
        }
        this.edgeBackSwipeTriggered = true;
        event.stopPropagation();
        if (this.handleSystemBackPress()) {
          this.edgeBackSwipeHeld = true;
          this.edgeBackSwipePoppedAt = Date.now();
        }
        this.resetEdgeBackSwipe();
      }
      return;
    }

    if (event.type === TouchType.Up) {
      if (trackingTouch) {
        this.resetEdgeBackSwipe();
      }
    }
  }

  // Bubbles up from the focused page, so every other key reaches the page first.
  private handleKeyEvent(event: KeyEvent): void {
    if (event && event.keyCode === KEYCODE_BACK && event.type === KeyType.Down && this.handleSystemBackPress()) {
      event.stopPropagation();
    }
  }

  private at(frame: LayerFrame): Position {
    return { x: frame.x, y: frame.y };
  }

  // It takes touches in the whole zone but lies on the edge alone: see `AsideRegionModel.frame`.
  @Builder
  private buildEdgeBackSwipeZone(): void {
    Column()
      .width(1)
      .height('100%')
      .responseRegion({ x: 0, y: 0, width: EDGE_BACK_SWIPE_ZONE_WIDTH_VP, height: '100%' })
      .position({ x: 0, y: 0 })
      .backgroundColor(Color.Transparent)
      .zIndex(20000)
      // Allow taps/clicks (e.g. navbar back button, PDF viewer back button) to pass through.
      .hitTestBehavior(HitTestMode.Transparent)
      .onTouch((event: TouchEvent) => {
        this.handleEdgeBackSwipeTouch(event);
      })
  }

  private async initializeLxApp(): Promise<void> {
    this.refreshDevServiceMark();
    try {
      const instance = LxApp.getInstance();
      const homeAppId = instance.getHomeAppId();

      if (homeAppId) {
        this.homeAppId = homeAppId;
        this.isReady = true;
        hilog.info(DOMAIN, TAG, `LxApp Navigation ready: ${this.homeAppId}`);

        Lingxia.openLaunchLink();
        if (openInitialHome()) {
          return;
        }
        const sessionId: number = LxApp.getRuntimeSessionId(homeAppId);
        if (!Number.isFinite(sessionId) || sessionId <= 0) {
          this.errorMessage = `Invalid home app session: ${homeAppId}`;
          LxLog.e(TAG, this.errorMessage);
          return;
        }
        this.openLxAppWithSession(homeAppId, "", sessionId);
      } else {
        this.errorMessage = 'LxApp not initialized. Please call Lingxia.quickStart() in EntryAbility first.';
        LxLog.e(TAG, 'LxApp not initialized');
      }
    } catch (error) {
      this.errorMessage = `Initialization error: ${error}`;
      LxLog.e(TAG, `Initialization error: ${error}`);
    }
  }

  private refreshDevServiceMark(): void {
    DevServiceMarkWindow.open();
  }

  public openLxApp(appId: string, path: string): void {
    const sessionId: number = LxApp.getRuntimeSessionId(appId);
    this.openLxAppWithSession(appId, path, sessionId);
  }

  public openLxAppWithSession(appId: string, path: string, sessionId: number): void {
    this.openAndPresent(appId, path, sessionId, '');
  }

  /** Show an lxapp presenting the page instance the runtime named by `webtag`. */
  public showLxApp(
    appId: string,
    webtag: string,
    sessionId: number,
    openMode: number = 0,
    modePayload: string = ''
  ): void {
    const route: string = extractWebTag(webtag)?.path ?? '';
    if (route.length === 0) {
      LxLog.e(TAG, `showLxApp requires a page webtag for ${appId}: ${webtag}`);
      return;
    }
    this.openAndPresent(appId, route, sessionId, webtag, openMode, modePayload);
  }

  /** `reopening`: the sheet showing is opened again and keeps its detent where it can. */
  private applySheetOptions(modePayload: string, reopening: boolean): void {
    let ratio: number = 0.7;
    let expandable: boolean = true;
    let dismissible: boolean = true;
    if (modePayload.length > 0) {
      try {
        const parsed: Record<string, Object> = JSON.parse(modePayload) as Record<string, Object>;
        const rawRatio = parsed['heightRatio'];
        if (typeof rawRatio === 'number' && Number.isFinite(rawRatio)) {
          ratio = Math.min(Math.max(rawRatio, 0.4), 0.9);
        }
        if (typeof parsed['expandable'] === 'boolean') {
          expandable = parsed['expandable'] as boolean;
        }
        if (typeof parsed['dismissible'] === 'boolean') {
          dismissible = parsed['dismissible'] as boolean;
        }
      } catch (_err) {
        // Fall back to default 70% sheet configuration.
      }
    }
    if (!reopening || !expandable) {
      this.sheetExpanded = false;
    }
    this.sheetHeightRatio = ratio;
    this.sheetExpandable = expandable;
    this.sheetDismissible = dismissible;
  }

  private guest(index: number): GuestSlot {
    return this.guests[index];
  }

  private setGuest(index: number, slot: GuestSlot): void {
    this.guests[index] = slot;
  }

  private drag(index: number): number {
    return this.drags[index] ?? 0;
  }

  private setDrag(index: number, value: number): void {
    this.drags[index] = value;
  }

  private sheetHeightOverride(index: number): number {
    return this.sheetHeights[index] ?? -1;
  }

  private setSheetHeightOverride(index: number, value: number): void {
    this.sheetHeights[index] = value;
  }

  private sheetMoving(index: number): boolean {
    return this.sheetMovings[index] ?? false;
  }

  private setSheetMoving(index: number, moving: boolean): void {
    this.sheetMovings[index] = moving;
  }

  private guestIndexOf(appId: string): number {
    return this.guests.findIndex((slot: GuestSlot) => slot.appId === appId);
  }

  /** The lxapp shown as the sheet, or ''. */
  private sheetAppId(): string {
    for (const slot of this.guests) {
      if (slot.visible && slot.sheet && !slot.closing) {
        return slot.appId;
      }
    }
    return '';
  }

  private fullGuestVisible(): boolean {
    return this.guests.some((slot: GuestSlot) => slot.visible && !slot.sheet);
  }

  /** Return `appId`'s dedicated slot, allocating a new one so no hidden guest's WebViews are torn down. */
  private ensureGuestSlot(appId: string): number {
    const own: number = this.guestIndexOf(appId);
    if (own >= 0) {
      return own;
    }
    this.drags.push(0);
    this.sheetHeights.push(-1);
    this.sheetMovings.push(false);
    this.sheetAnimators.push(null);
    this.closeTokens.push(0);
    this.guests.push(new GuestSlot(appId));
    return this.guests.length - 1;
  }

  private showGuest(appId: string, webtag: string, sheet: boolean, sessionId: number): void {
    const index: number = this.ensureGuestSlot(appId);
    for (let other = 0; other < this.guests.length; other++) {
      if (other === index) {
        continue;
      }
      const under: GuestSlot = this.guests[other];
      if (under.visible && (under.closing || (!sheet && !under.sheet) || (sheet && under.sheet))) {
        // One full-screen guest and one sheet at a time; hidden guests keep their WebViews.
        // A sheet still sliding out goes at once rather than over what replaces it.
        this.closeTokens[other]++;
        this.stopSheetAnimation(other);
        this.setGuest(other, under.with(false));
        this.setDrag(other, 0);
        this.setSheetHeightOverride(other, -1);
        this.setSheetMoving(other, false);
      }
    }
    const current: GuestSlot = this.guest(index);
    const alreadyShown: boolean =
      current.appId === appId && current.visible && current.sheet === sheet && !current.closing;
    this.closeTokens[index]++;
    this.setGuest(index, new GuestSlot(appId, webtag, true, sheet, false, sessionId));
    if (!alreadyShown && current.appId === appId && current.webTag === webtag) {
      // The container keeps the page it had, so nothing else reports it.
      LxAppContainer.notifyForeground(appId);
    }
    // `opened` settles on this: the sheet laid out and done rising, not the open taken.
    const presented = (): void => this.afterLayout(() => {
      if (sheet && sessionId > 0) {
        onLxappSheetPresented(appId, sessionId);
      }
    });
    if (sheet && alreadyShown) {
      presented();
      return;
    }
    this.stopSheetAnimation(index);
    this.setSheetHeightOverride(index, -1);
    this.setSheetMoving(index, false);
    if (!sheet) {
      this.setDrag(index, 0);
      return;
    }
    this.watchKeyboard();
    if (this.slotHeight <= 0) {
      this.setDrag(index, SHEET_OFFSCREEN_VP);
      animateTo({ duration: SHEET_ENTER_MS, curve: Curve.EaseOut, onFinish: presented }, () => {
        this.setDrag(index, 0);
      });
      return;
    }
    // Rise from below the bottom edge with the scrim.
    const compactTop: number = this.slotHeight - this.sheetCompactHeight();
    this.placeSheetTop(index, this.slotHeight);
    this.animateSheet(index, this.slotHeight, compactTop, SHEET_ENTER_MS, SHEET_EASE_DECELERATE, (top: number) => {
      this.placeSheetTop(index, top);
    }, () => {
      this.setSheetHeightOverride(index, -1);
      this.setDrag(index, 0);
      this.reportSheetPresented(index);
    });
    this.sheetPresentedReports.set(index, presented);
  }

  private hideGuest(index: number): void {
    const slot: GuestSlot = this.guest(index);
    if (!slot.sheet) {
      this.setGuest(index, slot.with(false));
      return;
    }
    this.sheetDragStartTop = Number.NaN;
    const velocity: number = this.sheetReleaseVelocity;
    this.sheetReleaseVelocity = 0;
    const token: number = ++this.closeTokens[index];
    this.setGuest(index, slot.exiting());
    this.setSheetMoving(index, false);
    const finish = (): void => {
      if (token === this.closeTokens[index] && this.guest(index).appId === slot.appId) {
        this.setGuest(index, this.guest(index).with(false));
        this.setDrag(index, 0);
        this.setSheetHeightOverride(index, -1);
      }
    };
    if (this.slotHeight <= 0) {
      this.stopSheetAnimation(index);
      animateTo({ duration: SHEET_EXIT_MS, curve: Curve.EaseIn, onFinish: finish }, () => {
        this.setDrag(index, SHEET_OFFSCREEN_VP);
      });
      return;
    }
    // The whole card slides out at the height it has now, from wherever a drag left it.
    const height: number = this.sheetCardHeight(index);
    this.setSheetHeightOverride(index, height);
    const from: number = this.drag(index);
    const remaining: number = Math.max(height - from, 0);
    let duration: number = SHEET_EXIT_MS * remaining / Math.max(height, 1);
    if (velocity > 0) {
      duration = Math.min(duration, remaining / velocity * 1000);
    }
    duration = clamp(duration, SHEET_MIN_EXIT_MS, SHEET_EXIT_MS);
    // A flung sheet keeps the finger's pace; one let go of or closed accelerates out.
    this.animateSheet(index, from, height, duration, velocity > 0 ? 'linear' : SHEET_EASE_ACCELERATE,
      (drag: number) => this.setDrag(index, drag), finish);
  }

  /**
   * Report the open to the runtime, then present `namedWebTag`; when it is
   * empty the open came from this side by route, and the runtime says which
   * page instance that route landed on.
   */
  private openAndPresent(
    appId: string,
    path: string,
    sessionId: number,
    namedWebTag: string,
    openMode: number = 0,
    modePayload: string = ''
  ): void {
    if (!Number.isFinite(sessionId) || sessionId <= 0) {
      LxLog.e(TAG, `Opening an lxapp requires a valid sessionId for ${appId}`);
      return;
    }
    hilog.info(DOMAIN, TAG, `Opening lxapp: ${appId}:${path} (session=${sessionId}, openMode=${openMode})`);

    try {
      const openedWebTag: string = onLxappOpened(appId, path, sessionId, namedWebTag.length > 0);
      if (!openedWebTag || openedWebTag.length === 0) {
        hilog.warn(DOMAIN, TAG, `onLxappOpened rejected open request (stale session?): ${appId} (session=${sessionId})`);
        return;
      }
      const webtag: string = namedWebTag.length > 0 ? namedWebTag : openedWebTag;

      if (openMode === 2) {
        hilog.info(DOMAIN, TAG, `Showing sheet LxApp page: ${webtag}`);
        // Opened again while it shows: it moves from where it is to the new presentation.
        const shown: number = this.sheetAppId() === appId ? this.guestIndexOf(appId) : -1;
        const fromTop: number = shown >= 0 && this.slotHeight > 0 ? this.sheetTop(shown) : Number.NaN;
        this.applySheetOptions(modePayload, shown >= 0);
        this.showGuest(appId, webtag, true, sessionId);
        if (shown >= 0 && !Number.isNaN(fromTop)) {
          this.sheetDragStartTop = Number.NaN;
          this.placeSheetTop(shown, fromTop);
          this.settleSheet(shown, this.sheetExpanded, 0);
        }
        return;
      }

      if (appId === this.homeAppId) {
        hilog.info(DOMAIN, TAG, `Showing home app page: ${webtag}`);
        for (let index = 0; index < this.guests.length; index++) {
          if (this.guests[index].visible && !this.guests[index].sheet) {
            this.setGuest(index, this.guests[index].with(false));
          }
        }
        this.homeSessionId = sessionId;
        this.presentHomePage(webtag);
        return;
      }

      hilog.info(DOMAIN, TAG, `Showing modal LxApp page: ${webtag}`);
      this.showGuest(appId, webtag, false, sessionId);
    } catch (error) {
      LxLog.e(TAG, `Failed to open LxApp ${appId}: ${error}`);
    }
  }

  /** Point the home container at `webtag`; the trigger re-presents a page it already targets. */
  private presentHomePage(webtag: string): void {
    const presented: boolean = this.homeAppId.length > 0 && LxAppContainer.present(this.homeAppId, webtag);
    if (this.homeWebTag !== webtag) {
      this.homeWebTag = webtag;
    } else if (!presented) {
      this.navigationTrigger++;
    }
  }

  public closeLxApp(appId: string): void {
    const sessionId: number = LxApp.getRuntimeSessionId(appId);
    this.closeLxAppWithSession(appId, sessionId);
  }

  public closeLxAppWithSession(appId: string, sessionId: number): void {
    if (!Number.isFinite(sessionId) || sessionId <= 0) {
      hilog.warn(DOMAIN, TAG, `Ignoring close without valid session: ${appId}`);
      return;
    }
    hilog.info(DOMAIN, TAG, `Closing lxapp: ${appId} (session=${sessionId})`);

    try {
      // Call native close handler first - this removes the app from Rust stack
      const result: number = onLxappClosed(appId, sessionId);
      const index: number = this.guestIndexOf(appId);
      const guest = index >= 0 ? this.guest(index) : undefined;
      const shown = guest && guest.visible && !guest.closing ? guest.sessionId :
        (appId === this.homeAppId ? this.homeSessionId : 0);
      if (result !== CLOSE_ACCEPTED && !(result === CLOSE_GONE && shown === sessionId)) {
        hilog.warn(DOMAIN, TAG, `Ignoring stale close callback: ${appId} (session=${sessionId})`);
        return;
      }
      // A programmatic panel close forgot its panel first, so this is the user's close.
      LxAppSurface.releaseDeclaredPanel(appId);

      // Pause native components (video players, etc.) after close is accepted.
      pauseAllComponentsByAppId(appId);
      // A sheet never took its opener off screen, so nothing reopens under it.
      if (guest && guest.visible && guest.sheet) {
        hilog.info(DOMAIN, TAG, `Closing sheet LxApp: ${appId}`);
        this.hideGuest(index);
        return;
      }
      if (appId === this.homeAppId) {
        hilog.info(DOMAIN, TAG, `Hiding home app: ${appId}`);
        if (result === CLOSE_GONE) {
          this.homeSessionId = 0;
          this.homeWebTag = '';
        }
      } else if (index >= 0) {
        // Only hide: the WebViews stay attached for the next open. Rust
        // destroys them via destroyWebViewController.
        hilog.info(DOMAIN, TAG, `Closing modal LxApp and hiding container: ${appId}`);
        this.hideGuest(index);
        if (this.homeAppId) {
          LxAppContainer.notifyForeground(this.homeAppId);
        }
      }

      // Get next LxApp from Rust stack and open it
      const currentLxApp: CurrentLxApp = getCurrentLxapp();
      if (currentLxApp.appid && currentLxApp.appid.length > 0) {
        // The page may have changed since the stack read. Naming its old path would push it again.
        this.openLxAppWithSession(currentLxApp.appid, '', currentLxApp.sessionId);
      } else {
        hilog.info(DOMAIN, TAG, `No more LxApps in Rust stack - showing empty state`);
        if (this.homeAppId) {
          LxAppContainer.notifyForeground(this.homeAppId);
        }
      }
    } catch (error) {
      LxLog.e(TAG, `Failed to close LxApp ${appId}: ${error}`);
    }
  }

  /**
   * Navigate to page with animation type behavior
   * @param appId - LxApp ID
   * @param webtag - Webtag of the page instance to navigate to
   * @param animationType - Type of animation
   * @returns boolean - True if navigation was successful, false otherwise
   */
  public navigate(appId: string, webtag: string, animationType: AnimationType): boolean {
    const typeName = AnimationType[animationType];
    hilog.info(DOMAIN, TAG, `navigate: ${webtag} (${typeName})`);

    try {
      // Execute navigation with animation type information
      return this.navigateToPage(appId, webtag, animationType);
    } catch (error) {
      LxLog.e(TAG, `Navigation failed: ${error}`);
      return false;
    }
  }

  /**
   * Required by NavigationInstance interface
   * Tabbar visibility is handled by navigation type in LxAppContainer
   */
  public isTabBarHidden(appId: string): boolean {
    return false;
  }

  /**
   * Check if a path is a tabbar item - public for reuse
   */
  public isTabBarItem(appId: string, path: string): boolean {
    try {
      const tabBarState: TabBarState | null = getTabBar(appId);
      if (!tabBarState || !tabBarState.items || tabBarState.items.length === 0) {
        return false;
      }

      const tabIndex: number = tabBarState.items.findIndex((item: TabBarItem): boolean =>
        item.pagePath === path || item.pagePath.includes(path)
      );

      return tabIndex >= 0;
    } catch (error) {
      LxLog.e(TAG, `Error checking if path is tabbar item: ${error}`);
      return false;
    }
  }

  /**
   * Navigate to a specific page within an LxApp
   * @param appId - LxApp ID
   * @param webtag - Webtag of the page instance to navigate to
   * @param animationType - Animation type for animation control
   * @returns boolean - True if navigation was successful, false otherwise
   */
  private navigateToPage(appId: string, webtag: string, animationType: AnimationType = AnimationType.None): boolean {
    hilog.info(DOMAIN, TAG, `Navigating to page: ${webtag}`);

    // For home app, update the target page and trigger navigation
    if (appId === this.homeAppId) {
      hilog.info(DOMAIN, TAG, `Navigating page in home app to ${webtag} with type: ${AnimationType[animationType]}`);
      // Pass animation type to container for animation control
      LxAppContainer.setAnimationType(appId, animationType);
      this.presentHomePage(webtag);
      return true;
    }

    const index: number = this.guestIndexOf(appId);
    if (index >= 0 && this.guest(index).visible) {
      hilog.info(DOMAIN, TAG, `Navigating page in guest app to ${webtag} with type: ${AnimationType[animationType]}`);
      LxAppContainer.setAnimationType(appId, animationType);
      this.setGuest(index, this.guest(index).at(webtag));
      return true;
    }

    hilog.warn(DOMAIN, TAG, `LxApp ${appId} not found or not currently visible for page navigation`);
    return false;
  }

  /**
   * A guest slot. Its tree never changes shape between full screen and sheet,
   * so moving an lxapp between the two keeps its container and WebViews.
   */
  @Builder
  buildGuestSlot(index: number): void {
    Stack({ alignContent: Alignment.Bottom }) {
      Column()
        .width('100%')
        .height('100%')
        .backgroundColor(SHEET_PALETTE.of(this.appearanceDark, this.hostRoles).scrim)
        .opacity(this.sheetScrimOpacity(index))
        .visibility(this.guest(index).sheet ? Visibility.Visible : Visibility.None)
        .expandSafeArea([SafeAreaType.SYSTEM], [SafeAreaEdge.TOP, SafeAreaEdge.BOTTOM])
        .onClick(() => {
          const slot: GuestSlot = this.guest(index);
          if (this.sheetDismissible && slot.visible && slot.sheet && !slot.closing) {
            this.closeLxApp(slot.appId);
          }
        })

      Stack({ alignContent: Alignment.Top }) {
        // Keyed by app: a slot handed to another lxapp gets a fresh container.
        ForEach([this.guest(index).appId], (appId: string) => {
          LxAppContainer({
            appId: appId,
            targetWebTag: this.guest(index).webTag,
            navigationMode: true,
            closeCallback: 'navigation',
            navigationTrigger: 0,
            hidden: !this.guest(index).visible,
            holdsSurfaceReports: this.sheetMoving(index),
            inSheet: this.guest(index).sheet
          })
          .width('100%')
          .height('100%')
        }, (appId: string) => appId)

        if (this.guest(index).sheet) {
          Column()
            .width('100%')
            .height('100%')
            .border(surfaceLine(this.appearanceDark, this.hostRoles))
            .borderRadius({ topLeft: SHEET_CORNER_VP, topRight: SHEET_CORNER_VP })
            .hitTestBehavior(HitTestMode.None)
        }
        // The grabber only marks the drag band; touches pass to the bar under it.
        Column()
          .width(SHEET_GRABBER_WIDTH_VP)
          .height(SHEET_GRABBER_HEIGHT_VP)
          .borderRadius(SHEET_GRABBER_HEIGHT_VP / 2)
          .backgroundColor(SHEET_PALETTE.of(this.appearanceDark, this.hostRoles).grabber)
          .margin({ top: SHEET_GRABBER_TOP_VP })
          .hitTestBehavior(HitTestMode.Transparent)
          .visibility(this.guest(index).sheet ? Visibility.Visible : Visibility.None)
      }
      .width('100%')
      .height(this.slotCardHeight(index))
      .backgroundColor(this.guest(index).sheet
        ? sheetSurface(this.guest(index).appId, this.appearanceDark, this.hostRoles) : Color.White)
      .borderRadius(this.guest(index).sheet ? { topLeft: SHEET_CORNER_VP, topRight: SHEET_CORNER_VP } : 0)
      .clip(true)
      .shadow(this.guest(index).sheet ? { radius: 18, color: '#2E000000', offsetY: 0 } :
        { radius: 0, color: Color.Transparent })
      .expandSafeArea(
        [SafeAreaType.SYSTEM],
        this.guest(index).sheet ? [SafeAreaEdge.BOTTOM] : [SafeAreaEdge.TOP, SafeAreaEdge.BOTTOM]
      )
      .translate({ y: this.guest(index).sheet ? this.drag(index) : 0 })
      // A vertical drag from the top band moves the sheet; taps there still reach the bar.
      .priorityGesture(
        PanGesture({ direction: PanDirection.Vertical })
          .onActionStart(() => this.beginSheetDrag(index))
          .onActionUpdate((event: GestureEvent) => this.dragSheet(index, event.offsetY))
          .onActionEnd((event: GestureEvent) => this.endSheetDrag(index, event.velocityY))
          // A drag the system took away carries no intent.
          .onActionCancel(() => this.endSheetDrag(index, 0))
      )
      .onTouch((event: TouchEvent) => this.noteSheetTouch(event))
      .onGestureJudgeBegin((info: GestureInfo, event: BaseGestureEvent): GestureJudgeResult => {
        if (info.type !== GestureControl.GestureType.PAN_GESTURE) {
          return GestureJudgeResult.CONTINUE;
        }
        const slot: GuestSlot = this.guest(index);
        const finger: FingerInfo | undefined = event.fingerList.length > 0 ? event.fingerList[0] : undefined;
        // Prefer the recorded touch-down point: a pan may be judged before its offset exists.
        const offsetY: number = (event as PanGestureEvent).offsetY ?? 0;
        const downY: number = this.sheetTouchDownY >= 0
          ? this.sheetTouchDownY
          : (finger !== undefined && Number.isFinite(offsetY) ? finger.localY - offsetY : Number.NaN);
        const inBand: boolean = Number.isFinite(downY) && downY <= SHEET_DRAG_BAND_VP;
        return slot.sheet && slot.visible && !slot.closing && inBand && this.slotHeight > 0
          ? GestureJudgeResult.CONTINUE : GestureJudgeResult.REJECT;
      })
    }
    .width('100%')
    .height('100%')
    .zIndex(this.guest(index).sheet ? 1001 : 1000)
    .visibility(this.guest(index).visible ? Visibility.Visible : Visibility.Hidden)
    .hitTestBehavior(this.guest(index).visible && !this.guest(index).closing ? HitTestMode.Default : HitTestMode.None)
    .onAreaChange((_old: Area, area: Area) => {
      const height: number = Number(area.height);
      if (height > 0 && height !== this.slotHeight) {
        this.slotHeight = height;
      }
    })
  }

  /** Expanded height: below the top inset with a gap, so the opener still shows above. */
  private sheetMaxHeight(): number {
    return Math.max(this.slotHeight - this.sheetTopInset - SHEET_EXPANDED_TOP_GAP_VP, 0);
  }

  private sheetCompactHeight(): number {
    const max: number = this.sheetMaxHeight();
    return Math.min(Math.max(Math.round(max * this.sheetHeightRatio), SHEET_MIN_HEIGHT_VP), max);
  }

  /** The detent's height, or the height a drag, settle or exit holds the card at. */
  private sheetCardHeight(index: number): number {
    const override: number = this.sheetHeightOverride(index);
    if (override >= 0) {
      return override;
    }
    return this.sheetExpanded ? this.sheetMaxHeight() : this.sheetCompactHeight();
  }

  private slotCardHeight(index: number): Length {
    if (!this.guest(index).sheet) {
      return '100%';
    }
    if (this.slotHeight <= 0) {
      return `${Math.round(this.sheetHeightRatio * 100)}%`;
    }
    return this.sheetCardHeight(index);
  }

  /** The scrim fades with how much of the card is up; growing above compact keeps it full. */
  private sheetScrimOpacity(index: number): number {
    const height: number = this.slotHeight > 0 ? this.sheetCardHeight(index) : SHEET_OFFSCREEN_VP / 2;
    return clamp(1 - this.drag(index) / Math.max(height, 1), 0, 1);
  }

  private sheetTop(index: number): number {
    return this.slotHeight - this.sheetCardHeight(index) + this.drag(index);
  }

  /** Above the compact detent the sheet grows to the bottom edge; below it, it slides down. */
  private placeSheetTop(index: number, top: number): void {
    const compact: number = this.sheetCompactHeight();
    const compactTop: number = this.slotHeight - compact;
    this.setSheetHeightOverride(index, top < compactTop ? this.slotHeight - top : compact);
    this.setDrag(index, Math.max(top - compactTop, 0));
  }

  private stopSheetAnimation(index: number): void {
    const running: AnimatorResult | null = this.sheetAnimators[index];
    this.sheetAnimators[index] = null;
    running?.cancel();
    // A rise cut short by a drag, a settle or a close still put the sheet up.
    this.reportSheetPresented(index);
  }

  /**
   * Runs `run` once the state set this frame has laid out, after re-measuring the chrome
   * automation reads: a sheet moving carries its capsule along without an area change.
   */
  private afterLayout(run: () => void = () => {}): void {
    const finish = (): void => {
      HostOverlays.refresh();
      run();
    };
    try {
      const ui = this.getUIContext();
      ui.postFrameCallback(new RunOnFrame(() => ui.postFrameCallback(new RunOnFrame(finish))));
    } catch (_) {
      finish();
    }
  }

  private reportSheetPresented(index: number): void {
    const report: (() => void) | undefined = this.sheetPresentedReports.get(index);
    if (report !== undefined) {
      this.sheetPresentedReports.delete(index);
      report();
    }
  }

  /**
   * Drives `apply` from `from` to `to` frame by frame, so a drag that catches the sheet
   * starts where it is on screen.
   */
  private animateSheet(index: number, from: number, to: number, duration: number, easing: string,
    apply: (value: number) => void, done: () => void): void {
    this.stopSheetAnimation(index);
    const result: AnimatorResult = this.getUIContext().createAnimator({
      duration: Math.max(Math.round(duration), 1),
      easing: easing,
      delay: 0,
      fill: 'forwards',
      direction: 'normal',
      iterations: 1,
      begin: from,
      end: to
    });
    result.onFrame = (value: number) => {
      if (this.sheetAnimators[index] === result) {
        apply(value);
      }
    };
    result.onFinish = () => {
      if (this.sheetAnimators[index] === result) {
        this.sheetAnimators[index] = null;
        apply(to);
        done();
      }
    };
    this.sheetAnimators[index] = result;
    result.play();
  }

  /** Records where a touch starts so the drag band is judged from the press, not the pan. */
  private noteSheetTouch(event: TouchEvent): void {
    if (event.type === TouchType.Down) {
      const touch: TouchObject | undefined = event.changedTouches.length > 0
        ? event.changedTouches[0]
        : (event.touches.length > 0 ? event.touches[0] : undefined);
      this.sheetTouchDownY = touch !== undefined ? touch.y : -1;
    } else if (event.type === TouchType.Up || event.type === TouchType.Cancel) {
      this.sheetTouchDownY = -1;
    }
  }

  /** Up and not moving under a finger or sliding out. */
  private sheetSettledOnScreen(index: number): boolean {
    const slot: GuestSlot = this.guest(index);
    return slot.sheet && slot.visible && !slot.closing && this.slotHeight > 0;
  }

  private beginSheetDrag(index: number): void {
    if (!this.sheetSettledOnScreen(index)) {
      return;
    }
    this.stopSheetAnimation(index);
    // The pages under the finger stop following it.
    try {
      gpuPagesCancelTouches();
    } catch (error) {
      hilog.warn(DOMAIN, TAG, `gpuPagesCancelTouches failed: ${error}`);
    }
    this.sheetDragStartTop = this.sheetTop(index);
    this.setSheetMoving(index, true);
  }

  private dragSheet(index: number, offsetY: number): void {
    if (Number.isNaN(this.sheetDragStartTop) || !this.sheetSettledOnScreen(index)) {
      return;
    }
    const compactTop: number = this.slotHeight - this.sheetCompactHeight();
    const highest: number = this.slotHeight -
      (this.sheetExpandable ? this.sheetMaxHeight() : this.sheetCompactHeight());
    let top: number = this.sheetDragStartTop + offsetY;
    if (top < highest) {
      top = highest - rubberBand(highest - top);
    }
    if (!this.sheetDismissible && top > compactTop) {
      top = compactTop + rubberBand(top - compactTop);
    }
    this.placeSheetTop(index, top);
  }

  /** Settles on the detent nearest where the fling would carry the sheet. */
  private endSheetDrag(index: number, velocityY: number): void {
    if (Number.isNaN(this.sheetDragStartTop)) {
      return;
    }
    this.sheetDragStartTop = Number.NaN;
    const slot: GuestSlot = this.guest(index);
    if (!this.sheetSettledOnScreen(index)) {
      return;
    }
    const projected: number = this.sheetTop(index) + velocityY * SHEET_FLING_PROJECTION_S;
    const stops: number[] = [this.slotHeight - this.sheetCompactHeight()];
    if (this.sheetExpandable) {
      stops.push(this.slotHeight - this.sheetMaxHeight());
    }
    if (this.sheetDismissible) {
      stops.push(this.slotHeight);
    }
    let target: number = 0;
    for (let i = 1; i < stops.length; i++) {
      if (Math.abs(stops[i] - projected) < Math.abs(stops[target] - projected)) {
        target = i;
      }
    }
    if (stops[target] === this.slotHeight && this.sheetDismissible) {
      this.sheetReleaseVelocity = Math.max(velocityY, 0);
      this.closeLxApp(slot.appId);
      this.sheetReleaseVelocity = 0;
      if (!this.sheetSettledOnScreen(index)) {
        return;
      }
      // The close was refused: the sheet goes back up rather than stay where it was let go.
      target = 0;
    }
    this.settleSheet(index, this.sheetExpandable && target === 1, velocityY);
  }

  /** Moves the sheet from where it is to its detent; a release toward it arrives at its speed. */
  private settleSheet(index: number, expand: boolean, velocityY: number): void {
    this.sheetExpanded = expand;
    const from: number = this.sheetTop(index);
    const to: number = this.slotHeight -
      (expand ? this.sheetMaxHeight() : this.sheetCompactHeight());
    const distance: number = Math.abs(to - from);
    const towardTarget: number = to > from ? velocityY : -velocityY;
    const duration: number = towardTarget > 0 && distance > 0
      ? clamp(2 * distance / towardTarget * 1000, SHEET_MIN_SETTLE_MS, SHEET_SETTLE_MS)
      : SHEET_SETTLE_MS;
    this.setSheetMoving(index, true);
    this.animateSheet(index, from, to, duration, SHEET_EASE_DECELERATE, (top: number) => {
      this.placeSheetTop(index, top);
    }, () => {
      this.setSheetHeightOverride(index, -1);
      this.setDrag(index, 0);
      this.setSheetMoving(index, false);
      this.afterLayout();
    });
  }

  private applySheetAvoidArea(win: window.Window): void {
    const system = win.getWindowAvoidArea(window.AvoidAreaType.TYPE_SYSTEM);
    const cutout = win.getWindowAvoidArea(window.AvoidAreaType.TYPE_CUTOUT);
    const top: number = Math.round(this.getUIContext().px2vp(Math.max(system.topRect.height, cutout.topRect.height)));
    if (top !== this.sheetTopInset) {
      this.sheetTopInset = top;
    }
  }

  private readSheetAvoidArea(): void {
    try {
      const win: window.Window | undefined = Lingxia.windowStage?.getMainWindowSync();
      if (win === undefined) {
        return;
      }
      this.applySheetAvoidArea(win);
      if (this.avoidAreaWindow !== win || this.onAvoidAreaChange === null) {
        if (this.avoidAreaWindow !== null && this.onAvoidAreaChange !== null) {
          try {
            this.avoidAreaWindow.off('avoidAreaChange', this.onAvoidAreaChange);
          } catch (_) {
          }
        }
        const onAvoidArea = (_options: window.AvoidAreaOptions): void => {
          try {
            this.applySheetAvoidArea(win);
          } catch (error) {
            hilog.warn(DOMAIN, TAG, `sheet avoid area failed: ${error}`);
          }
        };
        win.on('avoidAreaChange', onAvoidArea);
        this.avoidAreaWindow = win;
        this.onAvoidAreaChange = onAvoidArea;
      }
    } catch (error) {
      hilog.warn(DOMAIN, TAG, `sheet avoid area unavailable: ${error}`);
    }
  }

  /** A field focused in a compact sheet leaves little room above the keyboard. */
  private watchKeyboard(): void {
    if (this.onKeyboardHeight !== null) {
      return;
    }
    try {
      const win: window.Window | undefined = Lingxia.windowStage?.getMainWindowSync();
      if (win === undefined) {
        return;
      }
      const onKeyboardHeight = (height: number): void => {
        if (height <= 0 || !this.sheetExpandable || this.sheetExpanded ||
          !Number.isNaN(this.sheetDragStartTop)) {
          return;
        }
        const appId: string = this.sheetAppId();
        const index: number = appId.length > 0 ? this.guestIndexOf(appId) : -1;
        if (index >= 0 && this.sheetSettledOnScreen(index) && this.sheetAnimators[index] === null) {
          this.settleSheet(index, true, 0);
        }
      };
      win.on('keyboardHeightChange', onKeyboardHeight);
      this.keyboardWindow = win;
      this.onKeyboardHeight = onKeyboardHeight;
    } catch (error) {
      hilog.warn(DOMAIN, TAG, `keyboardHeightChange unavailable: ${error}`);
    }
  }

  aboutToDisappear(): void {
    for (let index = 0; index < this.sheetAnimators.length; index++) {
      this.stopSheetAnimation(index);
    }
    if (this.keyboardWindow !== null && this.onKeyboardHeight !== null) {
      try {
        this.keyboardWindow.off('keyboardHeightChange', this.onKeyboardHeight);
      } catch (_) {
      }
    }
    this.keyboardWindow = null;
    this.onKeyboardHeight = null;
    if (this.avoidAreaWindow !== null && this.onAvoidAreaChange !== null) {
      try {
        this.avoidAreaWindow.off('avoidAreaChange', this.onAvoidAreaChange);
      } catch (_) {
      }
    }
    this.avoidAreaWindow = null;
    this.onAvoidAreaChange = null;
    // A successor may already watch its own window.
    if (LxAppNavigation.current === this) {
      AsideRegionModel.unwatchWindow();
    }
  }

  build() {
    Stack() {
      // Backing surface so the window is never empty while a guest mounts.
      Column()
        .width('100%')
        .height('100%')
        .backgroundColor(Color.White)
        .zIndex(0)

      if (this.isReady && this.homeAppId && this.homeWebTag) {
        LxAppContainer({
          appId: this.homeAppId,
          targetWebTag: this.homeWebTag,
          navigationMode: false,
          closeCallback: undefined,
          navigationTrigger: this.navigationTrigger,
          hidden: this.fullGuestVisible()
        })
        .width('100%')
        .height('100%')
        .zIndex(1)
        // Keep home painted under the guest. Do not hit-test it while covered.
        .hitTestBehavior(this.fullGuestVisible() ? HitTestMode.None : HitTestMode.Default)
      } else if (this.errorMessage) {
        this.buildErrorPage()
      } else {
        this.buildLoadingPage()
      }

      ForEach(this.guests, (slot: GuestSlot, index: number) => {
        this.buildGuestSlot(index);
      }, (slot: GuestSlot) => slot.appId)


      // Surfaces and the side panel sit above the app containers and below toast and dialogs,
      // so a toast or modal raised from a page in them shows over it. The panel's chrome is
      // under its children, which render in SurfaceManager; the divider is above them.
      // Each mount lies only where it draws something, see `AsideRegionModel.frame`.
      AsideRegion()
        .width(AsideRegionModel.frame(this.asideState, AsidePart.Chrome).width)
        .height(AsideRegionModel.frame(this.asideState, AsidePart.Chrome).height)
        .position(this.at(AsideRegionModel.frame(this.asideState, AsidePart.Chrome)))
        .zIndex(9000)

      SurfaceManager()
        .width(this.surfaceFrame.width)
        .height(this.surfaceFrame.height)
        .position(this.at(this.surfaceFrame))
        .zIndex(9001)

      AsideRegion({ dividerOnly: true })
        .width(AsideRegionModel.frame(this.asideState, AsidePart.Divider).width)
        .height(AsideRegionModel.frame(this.asideState, AsidePart.Divider).height)
        .position(this.at(AsideRegionModel.frame(this.asideState, AsidePart.Divider)))
        .zIndex(9002)

      // Integrated media preview overlay
      MediaPreviewOverlay()
        .zIndex(10005)

      // Integrated camera capture overlay
      CameraCaptureOverlay()
        .zIndex(10006)

      // Integrated PDF single-page viewer (closed, safe-area aware)
      PdfSinglePageViewerOverlay()
        .zIndex(10007)

      LocalFileChooserOverlay()
        .zIndex(10008)

      // In-app browser
      LxAppBrowser()
        .zIndex(10009)

      // Capsule menu bottom sheet: once at window level so a hidden guest
      // container never steals the singleton ref or clips the scrim to a sheet.
      CapsuleMenuBottomSheetComponent()
        .zIndex(15000)

      // Custom edge-swipe back gesture zone
      this.buildEdgeBackSwipeZone()

      // Splash layer: the launch face, above everything until the home page
      // first renders (or the timeout), then fades.
      if (this.splashVisible) {
        Stack() {
          if (this.splashImage && this.splashIsMark) {
            // No launch art configured: the start window's own mark, unscaled
            // and centered — pixel-identical to the frame it replaces.
            Image(this.splashImage)
              .width(this.getUIContext().px2vp(this.splashImage.getImageInfoSync().size.width))
              .height(this.getUIContext().px2vp(this.splashImage.getImageInfoSync().size.height))
              .objectFit(ImageFit.Contain)
          } else if (this.splashImage) {
            // The launch face: full bleed, opaque from the first frame — the
            // start window's exit is the transition onto it.
            Image(this.splashImage)
              .width('100%')
              .height('100%')
              .objectFit(ImageFit.Cover)
          }
          if (this.campaignImage) {
            // The campaign fades in over the launch face rather than cutting:
            // a cut here is exactly what a mid-launch swap looks like, and
            // this beat is content arriving, not the launch continuing.
            Image(this.campaignImage)
              .width('100%')
              .height('100%')
              .objectFit(ImageFit.Cover)
              .opacity(this.campaignOpacity)
            Column() {
              Row() {
                Text($r('app.string.lx_splash_skip'))
                  .fontSize(13)
                  .fontColor(Color.White)
                Text(` ${this.campaignSeconds}`)
                  .fontSize(13)
                  .fontColor(Color.White)
              }
              .padding({ left: 12, right: 12, top: 6, bottom: 6 })
              .backgroundColor('#66000000')
              .borderRadius(14)
              .onClick(() => this.hideSplash())
            }
            .width('100%')
            .height('100%')
            .alignItems(HorizontalAlign.End)
            // The layer covers the status bar, so the pill clears it itself.
            .padding({ top: SPLASH_SKIP_TOP, right: 16 })
            .opacity(this.campaignOpacity)
          }
        }
        .width('100%')
        .height('100%')
        .backgroundColor(this.splashBackground)
        .opacity(this.splashOpacity)
        .scale({ x: this.splashScale, y: this.splashScale })
        // Swallows taps so nothing underneath is reachable while the layer is
        // up — but by consuming them itself, not by blocking hit testing:
        // `HitTestMode.Block` never lets the skip control see a touch either,
        // which makes a countdown the user cannot actually skip.
        .onClick(() => {})
        .expandSafeArea([SafeAreaType.SYSTEM, SafeAreaType.CUTOUT], [SafeAreaEdge.TOP, SafeAreaEdge.BOTTOM])
        .zIndex(20000)
      }

    }
    .width('100%')
    .height('100%')
    .onAreaChange((_: Area, area: Area) => AsideRegionModel.areaChanged(area))
    .focusable(true)
    .onKeyEvent((event: KeyEvent): void => this.handleKeyEvent(event))
  }

  @Builder
  buildFixedCapsuleButton(appId: string): void {
    if (appId !== LxApp.getInstance().getHomeAppId()) {
      Stack() {
        Row() {
          Button() {
            this.buildThreeDots()
          }
          .width(44)
          .height(36)
          .backgroundColor(Color.Transparent)
          .onClick(() => {
            hilog.info(DOMAIN, TAG, 'Capsule more button pressed');
          })

          Column()
            .width(0.5)
            .height(18)
            .backgroundColor('#DDDDDD')

          Button() {
            this.buildCloseIcon()
          }
          .width(44)
          .height(36)
          .backgroundColor(Color.Transparent)
          .onClick(() => {
            hilog.info(DOMAIN, TAG, `Capsule close button pressed for appId: ${appId}`);
            this.closeLxApp(appId);
          })
        }
        .backgroundColor('rgba(255,255,255,0.9)')
        .borderRadius(20)
        .border({ width: 0.5, color: '#DDDDDD' })
        .margin({ top: 52, right: 12 })
      }
      .width('100%')
      .height('100%')
      .backgroundColor(Color.Transparent)
      .zIndex(9999)
      .alignContent(Alignment.TopEnd)
    }
  }

  /**
   * Build three dots icon
   */
  @Builder
  buildThreeDots(): void {
    Row() {
      Circle().width(3).height(3).fill('#000000')
      Circle().width(5).height(5).fill('#000000').margin({ left: 4 })
      Circle().width(3).height(3).fill('#000000').margin({ left: 4 })
    }
    .justifyContent(FlexAlign.Center)
    .alignItems(VerticalAlign.Center)
  }

  /**
   * Build close icon
   */
  @Builder
  buildCloseIcon(): void {
    Stack() {
      Circle()
        .width(16)
        .height(16)
        .fillOpacity(0)
        .stroke('#000000')
        .strokeWidth(2.5)
      Circle()
        .width(6.5)
        .height(6.5)
        .fill('#000000')
    }
  }

  @Builder
  buildErrorPage() {
    Column() {
      Text('⚠️')
        .fontSize(32)
    }
    .justifyContent(FlexAlign.Center)
    .alignItems(HorizontalAlign.Center)
    .width('100%')
    .height('100%')
  }

  /** Keep the start window's background until the first page draws. */
  private showSplash(): void {
    if (SplashResources.shownThisProcess || SplashResources.homeReadySeen) {
      return;
    }
    const context = this.getUIContext().getHostContext() as common.UIAbilityContext;
    if (!context) {
      return;
    }
    const background = SplashResources.resolveBackground(context);
    SplashResources.shownThisProcess = true;
    this.splashVisible = true;
    this.splashTimeout = setTimeout(() => this.hideSplash(), 6000);
    if (background === null) {
      this.plainBackground = true;
      try {
        this.splashBackground = context.resourceManager.getColorByNameSync('start_window_background');
      } catch (_error) {
        // A custom host may have no start window colour.
      }
      return;
    }
    this.splashBackground = background;
    // The launch face is build-time art, and the only art that can be
    // identical to the frame the start window already drew — so it is what
    // this layer shows, full bleed and opaque in its very first frame. With
    // no art configured the layer instead reproduces the start window
    // exactly: the same mark, centered at its own pixels.
    //
    // The appearance is the platform's: resources here resolve out of the same
    // bucket the start window already resolved, which is what lets this frame
    // be identical to the one it replaces. The runtime is only told which
    // bucket won, so a campaign can match it.
    const dark: boolean =
      context.config?.colorMode === ConfigurationConstant.ColorMode.COLOR_MODE_DARK;
    splashMarkLaunchFace(dark);
    const cover: image.PixelMap | null = SplashResources.loadImage(context);
    if (cover) {
      this.splashImage = cover;
      this.splashIsMark = false;
    } else {
      this.splashImage = SplashResources.loadMark(context);
      this.splashIsMark = true;
    }
  }

  /// Hand the launch layer to the host's campaign: same layer, new art, and a
  /// countdown the user can skip. Called by the runtime instead of the
  /// dismissal, so there is no gap between the two screens.
  public static showCampaign(imagePath: string, durationMs: number): void {
    LxAppNavigation.current?.startCampaign(imagePath, durationMs);
  }

  private startCampaign(imagePath: string, durationMs: number): void {
    const art: image.PixelMap | null = SplashResources.loadImageFile(imagePath);
    if (!this.splashVisible || !art) {
      // Unreadable art is not worth a stuck launch: go straight to the app.
      this.hideSplash();
      return;
    }
    // The campaign owns the screen from here, so the launch face's own
    // watchdog must not fire underneath it.
    if (this.splashTimeout !== -1) {
      clearTimeout(this.splashTimeout);
      this.splashTimeout = -1;
    }
    this.campaignImage = art;
    this.campaignSeconds = Math.max(1, Math.ceil(durationMs / 1000));
    animateTo({ duration: 200, curve: Curve.EaseOut }, () => {
      this.campaignOpacity = 1;
    });
    this.campaignTimer = setInterval(() => {
      if (this.campaignSeconds > 1) {
        this.campaignSeconds -= 1;
      }
    }, 1000);
    // The label counts whole seconds, but the public duration is milliseconds;
    // keep the exact dismissal deadline independent from the display tick.
    this.campaignDismissTimer = setTimeout(
      () => this.hideSplash(),
      Math.max(0, durationMs)
    );
  }

  /**
   * Runtime signal (via NativeBridge): the home page finished its first
   * render — fade the splash layer out.
   */
  public static dismissSplash(): void {
    SplashResources.homeReadySeen = true;
    LxAppNavigation.current?.hideSplash();
  }

  private hideSplash(): void {
    if (!this.splashVisible || this.splashOpacity === 0) {
      return;
    }
    if (this.campaignTimer !== -1) {
      clearInterval(this.campaignTimer);
      this.campaignTimer = -1;
    }
    if (this.campaignDismissTimer !== -1) {
      clearTimeout(this.campaignDismissTimer);
      this.campaignDismissTimer = -1;
    }
    if (this.splashTimeout !== -1) {
      clearTimeout(this.splashTimeout);
      this.splashTimeout = -1;
    }
    if (this.plainBackground) {
      this.splashVisible = false;
      return;
    }
    // The cover lifts away: a slight zoom under the fade reads as depth —
    // the home page is beneath it, not after it.
    animateTo({
      duration: 300,
      curve: Curve.EaseOut,
      onFinish: () => {
        this.splashVisible = false;
        this.splashImage = null;
        this.campaignImage = null;
      }
    }, () => {
      this.splashOpacity = 0;
      this.splashScale = 1.06;
    });
  }

  /**
   * Build clean loading page
   */
  @Builder
  buildLoadingPage() {
    Column() {
      LoadingProgress()
        .width(24)
        .height(24)
        .color('#1677FF')
    }
    .justifyContent(FlexAlign.Center)
    .alignItems(HorizontalAlign.Center)
    .width('100%')
    .height('100%')
  }
}

/** Call from the entry page's `onBackPress()`: pops an lxapp page or closes an overlay; false on the home root, so the app goes to the background. */
export function handleSystemBack(): boolean {
  return LxAppNavigation.handleSystemBack();
}
