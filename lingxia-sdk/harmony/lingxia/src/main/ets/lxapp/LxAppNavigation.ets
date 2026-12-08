import { hilog } from '@kit.PerformanceAnalysisKit';
import { DevServiceMarkWindow } from './DevServiceMarkWindow';
import { common, ConfigurationConstant } from '@kit.AbilityKit';
import { image } from '@kit.ImageKit';
import { LxLog } from '../app/LxLog';
import { Lingxia } from '../app/Lingxia';
import { LxApp } from './LxApp';
import { LxAppContainer } from './LxAppContainer';
import { SplashResources } from './SplashOverlay';
import { extractWebTag, pauseAllComponentsByAppId } from './WebViewBridge';
import { onLxappOpened, onLxappClosed, getTabBar, TabBarItem, TabBarState, getCurrentLxapp, CurrentLxApp, onLxappEvent, UiEventType, splashMarkLaunchFace } from 'liblingxia.so';
import { LxAppSurface, SurfaceManager } from './APIs/LxAppSurface';
import { AsidePart, AsideRegion, AsideRegionModel, AsideState, NO_TOUCH } from './AsideRegion';
import { MediaPreviewOverlay, MediaPreviewOverlayManager } from './APIs/media/MediaPreviewOverlay';
import { CameraCaptureOverlay, CameraCaptureOverlayManager } from './APIs/media/CameraCaptureOverlay';
import { PdfSinglePageViewerOverlay, PdfSingleViewerOverlayManager } from './APIs/document/PdfSinglePageViewerOverlay';
import { LocalFileChooserOverlay, LocalFileChooserOverlayManager } from './APIs/file/LocalFileChooserOverlay';
import { LxAppBrowser, LxAppBrowserManager } from './LxAppBrowser';

const DOMAIN = 0xA000;
const TAG = 'LingXia.Navigation';
// Far enough below any phone screen that a sheet translated by it is out of view.
const SHEET_OFFSCREEN_VP: number = 1200;

/** One guest slot: which lxapp it holds and how it draws. Replaced, never mutated. */
class GuestSlot {
  readonly appId: string;
  readonly webTag: string;
  readonly visible: boolean;
  readonly sheet: boolean;
  /** A sheet sliding out after its close: still drawn, no longer the sheet. */
  readonly closing: boolean;

  constructor(appId: string = '', webTag: string = '', visible: boolean = false, sheet: boolean = false,
    closing: boolean = false) {
    this.appId = appId;
    this.webTag = webTag;
    this.visible = visible;
    this.sheet = sheet;
    this.closing = closing;
  }

  with(visible: boolean): GuestSlot {
    return new GuestSlot(this.appId, this.webTag, visible, this.sheet);
  }

  exiting(): GuestSlot {
    return new GuestSlot(this.appId, this.webTag, this.visible, this.sheet, true);
  }

  at(webTag: string): GuestSlot {
    return new GuestSlot(this.appId, webTag, this.visible, this.sheet, this.closing);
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
// Within the system's own edge zone back always wins; past it a page scroll under the finger does.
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
  @State errorMessage: string = ''

  // The touch areas of the full-window layers above the app containers.
  @StorageProp('lxAsideState') private asideState: AsideState = AsideRegionModel.emptyState()
  @StorageProp('lxSurfaceTouchArea') private surfaceTouchArea: Rectangle[] = NO_TOUCH
  // Splash: the launch face. Rendered as this component's very first frame —
  // before the runtime boots — so the OS start window exits straight onto
  // the cover.
  @State private splashVisible: boolean = false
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

  // Two guest slots over home: an opener shown full screen and a sheet above it.
  // An lxapp keeps one slot (one container, so one owner of its WebViews) for
  // as long as it is mounted; full screen or sheet is only how the slot draws.
  // Unmounting a container destroys its WebViews, so a closed guest is hidden.
  @State private guestA: GuestSlot = new GuestSlot()
  @State private guestB: GuestSlot = new GuestSlot()
  @State private sheetExpanded: boolean = false
  @State private sheetHeightRatio: number = 0.7
  @State private sheetExpandable: boolean = true
  @State private sheetDismissible: boolean = true
  // Each slot's sheet offset, so one sliding out never moves the next.
  @State private dragA: number = 0
  @State private dragB: number = 0
  // Per slot, bumped by each show and hide, so an exit animation that finishes
  // after the slot's next open does not hide it.
  private closeTokens: number[] = [0, 0]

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

  private closeActiveOverlayIfAny(): boolean {
    // Keep ordering aligned with zIndex (topmost first).
    try {
      if (LxAppBrowserManager.isShowing()) {
        hilog.info(DOMAIN, TAG, 'BackPress: closing LxAppBrowser');
        LxAppBrowserManager.hide();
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
      if (LxAppSurface.closeTopmostVisible('user')) {
        hilog.info(DOMAIN, TAG, 'BackPress: closing overlay LxAppSurface');
        return true;
      }
    } catch (error) {
      LxLog.e(TAG, `Error closing overlay LxAppSurface: ${error}`);
    }

    // A side panel over the main is put away whole; its children stay open.
    if (AsideRegionModel.isOverlay()) {
      hilog.info(DOMAIN, TAG, 'BackPress: collapsing the side panel');
      AsideRegionModel.collapse();
      return true;
    }

	    return false;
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

    // Overlays should be closed before forwarding BackPress into the LxApp stack.
    if (this.closeActiveOverlayIfAny()) {
      this.lastBackHandledAt = now;
      return true;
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

  private gpuPageScrollsRightAt(touch: TouchObject): boolean {
    const sheetAppId: string = this.sheetAppId();
    const appId: string = sheetAppId.length > 0 ? sheetAppId : (getCurrentLxapp()?.appid ?? '');
    return appId.length > 0 && LxAppContainer.gpuScrollsRightAt(appId, touch.displayX, touch.displayY);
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
      if (firstTouch.windowX >= EDGE_BACK_SYSTEM_ZONE_VP && this.gpuPageScrollsRightAt(firstTouch)) {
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

  @Builder
  private buildEdgeBackSwipeZone(): void {
    Column()
      .width(EDGE_BACK_SWIPE_ZONE_WIDTH_VP)
      .height('100%')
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

        // A launch link opens in place of home, so home is not stacked under it.
        if (Lingxia.openLaunchLink()) {
          return;
        }
        hilog.info(DOMAIN, TAG, 'Auto-opening home app');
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

  private applySheetOptions(modePayload: string): void {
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
    this.sheetExpanded = false;
    this.sheetHeightRatio = ratio;
    this.sheetExpandable = expandable;
    this.sheetDismissible = dismissible;
  }

  private guest(index: number): GuestSlot {
    return index === 0 ? this.guestA : this.guestB;
  }

  private setGuest(index: number, slot: GuestSlot): void {
    if (index === 0) {
      this.guestA = slot;
    } else {
      this.guestB = slot;
    }
  }

  private drag(index: number): number {
    return index === 0 ? this.dragA : this.dragB;
  }

  private setDrag(index: number, value: number): void {
    if (index === 0) {
      this.dragA = value;
    } else {
      this.dragB = value;
    }
  }

  private guestIndexOf(appId: string): number {
    return this.guestA.appId === appId ? 0 : (this.guestB.appId === appId ? 1 : -1);
  }

  /** The lxapp shown as the sheet, or ''. */
  private sheetAppId(): string {
    for (const slot of [this.guestA, this.guestB]) {
      if (slot.visible && slot.sheet && !slot.closing) {
        return slot.appId;
      }
    }
    return '';
  }

  private fullGuestVisible(): boolean {
    return (this.guestA.visible && !this.guestA.sheet) || (this.guestB.visible && !this.guestB.sheet);
  }

  /**
   * The slot `appId` goes in: its own when mounted, else a hidden one, else a
   * sheet sliding out; with both showing, the slot being replaced (the sheet
   * the runtime is closing), never a live full-screen guest.
   */
  private pickGuestSlot(appId: string, sheet: boolean): number {
    const own: number = this.guestIndexOf(appId);
    if (own >= 0) {
      return own;
    }
    if (!this.guestA.visible) {
      return 0;
    }
    if (!this.guestB.visible) {
      return 1;
    }
    if (this.guestA.closing || this.guestB.closing) {
      return this.guestA.closing ? 0 : 1;
    }
    if (sheet) {
      return this.guestA.sheet ? 0 : 1;
    }
    return this.guestA.sheet ? 1 : 0;
  }

  private showGuest(appId: string, webtag: string, sheet: boolean): void {
    const index: number = this.pickGuestSlot(appId, sheet);
    const other: number = 1 - index;
    const under: GuestSlot = this.guest(other);
    if (under.visible && (under.closing || (!sheet && !under.sheet))) {
      // One full-screen guest at a time; the one under keeps its WebViews. A sheet
      // still sliding out goes at once rather than over what replaces it.
      this.closeTokens[other]++;
      this.setGuest(other, under.with(false));
      this.setDrag(other, 0);
    }
    const current: GuestSlot = this.guest(index);
    const alreadyShown: boolean =
      current.appId === appId && current.visible && current.sheet === sheet && !current.closing;
    this.closeTokens[index]++;
    this.setGuest(index, new GuestSlot(appId, webtag, true, sheet));
    if (sheet && !alreadyShown) {
      this.setDrag(index, SHEET_OFFSCREEN_VP);
      animateTo({ duration: 220, curve: Curve.EaseOut }, () => {
        this.setDrag(index, 0);
      });
    } else if (!sheet) {
      this.setDrag(index, 0);
    }
  }

  private hideGuest(index: number): void {
    const slot: GuestSlot = this.guest(index);
    if (!slot.sheet || this.sheetExpanded) {
      this.setGuest(index, slot.with(false));
      if (slot.sheet) {
        this.sheetExpanded = false;
      }
      return;
    }
    const token: number = ++this.closeTokens[index];
    this.setGuest(index, slot.exiting());
    animateTo({
      duration: 200,
      curve: Curve.EaseIn,
      onFinish: () => {
        if (token === this.closeTokens[index] && this.guest(index).appId === slot.appId) {
          this.setGuest(index, this.guest(index).with(false));
          this.setDrag(index, 0);
        }
      }
    }, () => {
      this.setDrag(index, SHEET_OFFSCREEN_VP);
    });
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
      const openedWebTag: string = onLxappOpened(appId, path, sessionId);
      if (!openedWebTag || openedWebTag.length === 0) {
        hilog.warn(DOMAIN, TAG, `onLxappOpened rejected open request (stale session?): ${appId} (session=${sessionId})`);
        return;
      }
      const webtag: string = namedWebTag.length > 0 ? namedWebTag : openedWebTag;

      if (openMode === 2) {
        hilog.info(DOMAIN, TAG, `Showing sheet LxApp page: ${webtag}`);
        this.applySheetOptions(modePayload);
        this.showGuest(appId, webtag, true);
        return;
      }

      if (appId === this.homeAppId) {
        hilog.info(DOMAIN, TAG, `Showing home app page: ${webtag}`);
        for (const index of [0, 1]) {
          if (this.guest(index).visible && !this.guest(index).sheet) {
            this.setGuest(index, this.guest(index).with(false));
          }
        }
        this.presentHomePage(webtag);
        return;
      }

      hilog.info(DOMAIN, TAG, `Showing modal LxApp page: ${webtag}`);
      this.showGuest(appId, webtag, false);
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
      const accepted: boolean = onLxappClosed(appId, sessionId);
      if (!accepted) {
        hilog.warn(DOMAIN, TAG, `Ignoring stale close callback: ${appId} (session=${sessionId})`);
        return;
      }
      // A programmatic panel close forgot its panel first, so this is the user's close.
      LxAppSurface.releaseDeclaredPanel(appId);

      // Pause native components (video players, etc.) after close is accepted.
      pauseAllComponentsByAppId(appId);
      const index: number = this.guestIndexOf(appId);
      // A sheet never took its opener off screen, so nothing reopens under it.
      if (index >= 0 && this.guest(index).visible && this.guest(index).sheet) {
        hilog.info(DOMAIN, TAG, `Closing sheet LxApp: ${appId}`);
        this.hideGuest(index);
        return;
      }
      if (appId === this.homeAppId) {
        hilog.info(DOMAIN, TAG, `Hiding home app: ${appId}`);
        // Home app should never be closed, but if it happens, don't hide the container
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
        this.openLxAppWithSession(currentLxApp.appid, currentLxApp.path, currentLxApp.sessionId);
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
        .backgroundColor('#80000000')
        .opacity(Math.max(0, 1 - this.drag(index) / 600))
        .visibility(this.guest(index).sheet && !this.sheetExpanded ? Visibility.Visible : Visibility.None)
        .onClick(() => {
          const slot: GuestSlot = this.guest(index);
          if (this.sheetDismissible && slot.visible && slot.sheet && !slot.closing) {
            this.closeLxApp(slot.appId);
          }
        })

      Column() {
        Row() {
          Column()
            .width(36)
            .height(4)
            .borderRadius(2)
            .backgroundColor('#6E808080')
        }
        .width('100%')
        .height(24)
        .justifyContent(FlexAlign.Center)
        .alignItems(VerticalAlign.Center)
        .visibility(this.guest(index).sheet && !this.sheetExpanded ? Visibility.Visible : Visibility.None)
        .gesture(
          PanGesture({ direction: PanDirection.Vertical })
            .onActionUpdate((event: GestureEvent) => {
              if (event.offsetY > 0 && this.sheetDismissible) {
                this.setDrag(index, event.offsetY);
              }
            })
            .onActionEnd((event: GestureEvent) => {
              const slot: GuestSlot = this.guest(index);
              if (event.offsetY > 84 && this.sheetDismissible && slot.visible && !slot.closing) {
                this.closeLxApp(slot.appId);
                return;
              }
              animateTo({ duration: 160 }, () => {
                this.setDrag(index, 0);
              });
              if (event.offsetY < -84 && this.sheetExpandable) {
                this.sheetExpanded = true;
              }
            })
        )

        // Keyed by app: a slot handed to another lxapp gets a fresh container.
        ForEach([this.guest(index).appId], (appId: string) => {
          LxAppContainer({
            appId: appId,
            targetWebTag: this.guest(index).webTag,
            navigationMode: true,
            closeCallback: 'navigation',
            navigationTrigger: 0,
            hidden: !this.guest(index).visible
          })
          .width('100%')
          .layoutWeight(1)
        }, (appId: string) => appId)
      }
      .width('100%')
      .height(this.isSheetDrawn(index) ? `${Math.round(this.sheetHeightRatio * 100)}%` : '100%')
      .backgroundColor(Color.White)
      .borderRadius(this.isSheetDrawn(index) ? { topLeft: 16, topRight: 16 } : 0)
      .clip(true)
      .expandSafeArea(
        this.isSheetDrawn(index) ? [] : [SafeAreaType.SYSTEM],
        this.isSheetDrawn(index) ? [] : [SafeAreaEdge.TOP, SafeAreaEdge.BOTTOM]
      )
      .translate({ y: this.guest(index).sheet ? this.drag(index) : 0 })
    }
    .width('100%')
    .height('100%')
    .zIndex(this.guest(index).sheet ? 1001 : 1000)
    .visibility(this.guest(index).visible ? Visibility.Visible : Visibility.Hidden)
    .hitTestBehavior(this.guest(index).visible && !this.guest(index).closing ? HitTestMode.Default : HitTestMode.None)
  }

  private isSheetDrawn(index: number): boolean {
    return this.guest(index).sheet && !this.sheetExpanded;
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

      if (this.guestA.appId.length > 0) {
        this.buildGuestSlot(0);
      }
      if (this.guestB.appId.length > 0) {
        this.buildGuestSlot(1);
      }


      // Surfaces and the side panel sit above the app containers and below toast and dialogs,
      // so a toast or modal raised from a page in them shows over it. The panel's chrome is
      // under its children, which render in SurfaceManager; the divider is above them.
      // Each mount fills the window and blocks every layer under it, so each takes touches
      // only where it draws something.
      AsideRegion()
        .zIndex(9000)
        .responseRegion(AsideRegionModel.touchArea(this.asideState, AsidePart.Chrome))

      SurfaceManager()
        .zIndex(9001)
        .responseRegion(this.surfaceTouchArea)

      AsideRegion({ dividerOnly: true })
        .zIndex(9002)
        .responseRegion(AsideRegionModel.touchArea(this.asideState, AsidePart.Divider))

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

  /**
   * Cover the cold start until the home page first renders. Skipped entirely
   * when the generated splash resources are absent. Needs no runtime: the
   * cover decodes from module resources, and the hook selection runs on the
   * host-provided data dir.
   */
  private showSplash(): void {
    if (SplashResources.shownThisProcess || SplashResources.homeReadySeen) {
      return;
    }
    const context = this.getUIContext().getHostContext() as common.UIAbilityContext;
    if (!context) {
      return;
    }
    const background = SplashResources.resolveBackground(context);
    if (background === null) {
      return;
    }
    SplashResources.shownThisProcess = true;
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
    this.splashVisible = true;
    // Timeout fallback: a broken page must never leave the launch face stuck.
    this.splashTimeout = setTimeout(() => this.hideSplash(), 6000);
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
