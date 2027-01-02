import { hilog } from '@kit.PerformanceAnalysisKit';
import { display, window } from '@kit.ArkUI';
import { i18n } from '@kit.LocalizationKit';
import { BusinessError } from '@kit.BasicServicesKit';
import { localizedString } from '../app/DisplayLanguageResources';
import { Lingxia } from '../app/Lingxia';
import { observeFoldStatus } from '../view/GpuFoldAdapter';
import { REGULAR_MIN, isRegularWidth, systemInsets } from './tabBarGeometry';
import { HostPalette, hostRolesRevision } from './HostRole';
import { asideCommand, getCurrentLxapp, getLxAppInfo, getTabBar, LxAppInfo, TabBarState } from 'liblingxia.so';

const DOMAIN = 0x0000;
const TAG = 'LingXia.Aside';

const STATE_KEY = 'lxAsideState';
const RATIO_KEY = 'lxAsideDockRatio';
const STRIP_VP = 44;
const TAB_VP = 32;
const CONTROL_VP = 36;
const CLOSE_VP = 28;
const GLOBE_VP = 16;
/** A control's icon is inset by its size over this, as Android's strip does. */
const ICON_INSET_DIVISOR = 4.4;
const SIDE_MIN_VP = 320;
const DEFAULT_RATIO = 0.5;
const SNAP_VP = 24;
const MIN_TRAVEL_VP = 48;
const DIVIDER_HIT_VP = 24;
const HAIRLINE_VP = 0.5;
const TONGUE_HIT_W_VP = 28;
const TONGUE_HIT_W_COUNT_VP = 32;
const TONGUE_HIT_H_VP = 88;
/** What a page's navigation or tab bar may take at either end of the edge, kept from the tongue. */
const BAR_RESERVE_VP = 56;
const TONGUE_MARGIN_VP = 8;
const PULL_VP = 16;
const STRIP_PAD_START_VP = 8;
const STRIP_PAD_END_VP = 6;
const CHIP_GAP_VP = 4;
/** Globe, gaps, a few glyphs of title and the close: below this a chip says nothing. */
const CHIP_MIN_VP = 96;
/** Android's widest natural chip: a 120-vp title with its globe and close. */
const CHIP_MAX_VP = 186;
/** Narrower than this, a chip that is not selected gives its close's room to the title. */
const CHIP_CLOSE_MIN_VP = 140;
const TONGUE_ICON_VP = 18;
const DEFAULT_ACCENT = 'rgba(22,119,255,1)';

function argbCss(color: number): string {
  const c = color >>> 0;
  const alpha = ((c >>> 24) & 0xFF) / 255;
  return `rgba(${(c >>> 16) & 0xFF},${(c >>> 8) & 0xFF},${c & 0xFF},${alpha})`;
}

/** The core plan's aside slot, as `presentLayout` hands it over. */
export interface AsideSlotPlan {
  kind: string;
  children: string[];
  activeChild?: string | null;
  visible: boolean;
  overlay: boolean;
  collapsed: boolean;
  maximized?: boolean;
}

export interface AsideTab {
  id: string;
  title: string;
  isUrl: boolean;
}

/** Everything the region and the surfaces in it draw from; replaced whole on every change. */
export interface AsideState {
  shown: boolean;
  overlay: boolean;
  /** The docked width the main gives up; zero when nothing docks. */
  dockWidth: number;
  panelX: number;
  panelWidth: number;
  /** The panel's strip and content, clear of a side cutout or navigation bar. */
  innerX: number;
  innerWidth: number;
  /** The tongue's hit box, flush with the edge where clear. */
  tongueX: number;
  tongueY: number;
  tongueWidth: number;
  stripTop: number;
  contentTop: number;
  height: number;
  active: string;
  tabs: AsideTab[];
  maximizeVisible: boolean;
  maximized: boolean;
  canResize: boolean;
  tongueShown: boolean;
  tongueCount: number;
  /** The title of what the tongue brings back. */
  tongueTitle: string;
  /** The app's accent, which the tongue takes. */
  accent: string;
  windowWidth: number;
  /** A regular window on a large screen: its tabs float in any presentation. */
  large: boolean;
  /** Window insets before subtracting each container's origin. */
  insetTop: number;
  insetLeft: number;
  insetRight: number;
  insetBottom: number;
  /** The part of the bottom that is system buttons, tapped rather than swiped. */
  insetButtons: number;
  /** In the scheme of the lxapp on screen, which the panel's chrome takes. */
  colors: AsidePalette;
}

/** The panel's chrome colours. */
interface AsidePalette {
  panel: string;
  line: string;
  title: string;
  muted: string;
  chip: string;
  grip: string;
  tongue: string;
  tongueEdge: string;
}

const PALETTE: HostPalette<AsidePalette> = new HostPalette<AsidePalette>({
  panel: '#FFFFFF', line: '#1F000000', title: '#E6000000', muted: '#99000000', chip: '#0F000000',
  grip: '#59000000', tongue: '#FFFFFF', tongueEdge: 'rgba(0,0,0,0.14)'
}, {
  panel: '#1C1C1E', line: '#2EFFFFFF', title: '#E6FFFFFF', muted: '#99FFFFFF', chip: '#1FFFFFFF',
  grip: '#66FFFFFF', tongue: '#2C2C2E', tongueEdge: 'rgba(255,255,255,0.18)'
}, (role: (name: string) => string): AsidePalette => {
  return {
    panel: role('surface'), line: role('line'), title: role('text'), muted: role('text-muted'), chip: role('neutral-soft'),
    grip: role('line-strong'), tongue: role('surface-overlay'), tongueEdge: role('line-on-overlay')
  };
});

/**
 * Where the tongue goes along an edge `length` long: the top of the clear position nearest the
 * middle, or null when no clear stretch holds it and it insets instead. `blocked` are [from, to]
 * stretches a cutout or bar covers, kept `margin` clear; `start` and `end` are reserved at the ends.
 */
export function placeTongue(length: number, blocked: number[][], start: number, end: number, size: number,
  margin: number): number | null {
  const middle = (length - size) / 2;
  const clear: number[][] = [];
  let from = start;
  for (const block of blocked.slice().sort((a: number[], b: number[]) => a[0] - b[0])) {
    if (block[0] - margin > from) {
      clear.push([from, block[0] - margin]);
    }
    from = Math.max(from, block[1] + margin);
  }
  clear.push([from, length - end]);
  let best = -1;
  let found = false;
  for (const range of clear) {
    if (range[1] - range[0] < size) {
      continue;
    }
    const at = Math.min(Math.max(middle, range[0]), range[1] - size);
    if (!found || Math.abs(at - middle) < Math.abs(best - middle)) {
      best = at;
      found = true;
    }
  }
  return found ? best : null;
}

const CAPABILITY_NOT_SUPPORTED = 801;

/**
 * The tongue's top, null where the edge holds none, and its width. Tabs standing at its edge from
 * `tabs[0]` to `tabs[1]` block it too; when they fill the edge it lies over them, never wide, so a
 * touch's room is left of every cell.
 */
export function fitTongue(length: number, blocked: number[][], tabs: number[] | null, start: number, end: number,
  count: number): [number | null, number] {
  const clear = tabs === null ? null
    : placeTongue(length, blocked.concat([tabs]), start, end, TONGUE_HIT_H_VP, TONGUE_MARGIN_VP);
  const at = clear ?? placeTongue(length, blocked, start, end, TONGUE_HIT_H_VP, TONGUE_MARGIN_VP);
  const wide = count > 1 && (tabs === null || clear !== null);
  return [at, wide ? TONGUE_HIT_W_COUNT_VP : TONGUE_HIT_W_VP];
}

// fillColor repaints only SVG fills and the design icons are strokes; a SRC_IN
// matrix recolors any art, like a template image. Takes '#AARRGGBB'.
function iconTint(color: string): ColorFilter {
  const hex = color.replace('#', '').padStart(8, 'f');
  return tintMatrix(parseInt(hex.substring(2, 4), 16) / 255, parseInt(hex.substring(4, 6), 16) / 255,
    parseInt(hex.substring(6, 8), 16) / 255, parseInt(hex.substring(0, 2), 16) / 255);
}

/** The same tint from a CSS `rgba(r,g,b,a)`, the form the accent is kept in. */
function cssTint(rgba: string): ColorFilter {
  const parts = rgba.replace(/[^0-9.,]/g, '').split(',').map((v: string) => Number(v));
  return tintMatrix(parts[0] / 255, parts[1] / 255, parts[2] / 255, parts.length > 3 ? parts[3] : 1);
}

function tintMatrix(r: number, g: number, b: number, a: number): ColorFilter {
  return new ColorFilter([
    0, 0, 0, r, 0,
    0, 0, 0, g, 0,
    0, 0, 0, b, 0,
    0, 0, 0, a, 0
  ]);
}

/** The layers the side panel draws in: its chrome and tongue, its shown child, its divider. */
export enum AsidePart { Chrome, Child, Divider }

/** Where a layer over the page lies in the window. */
export interface LayerFrame {
  x: number;
  y: number;
  width: Length;
  height: Length;
}

/** For a layer with nothing to show. */
export const NO_FRAME: LayerFrame = { x: 0, y: 0, width: 0, height: 0 };

/** For a layer that covers the window. */
export const WINDOW_FRAME: LayerFrame = { x: 0, y: 0, width: '100%', height: '100%' };

function emptyState(): AsideState {
  return {
    shown: false,
    overlay: false,
    dockWidth: 0,
    panelX: 0,
    panelWidth: 0,
    innerX: 0,
    innerWidth: 0,
    tongueX: 0,
    tongueY: 0,
    tongueWidth: 0,
    stripTop: 0,
    contentTop: 0,
    height: 0,
    active: '',
    tabs: [],
    maximizeVisible: false,
    maximized: false,
    canResize: false,
    tongueShown: false,
    tongueCount: 0,
    tongueTitle: '',
    accent: DEFAULT_ACCENT,
    windowWidth: 0,
    large: false,
    insetTop: 0,
    insetLeft: 0,
    insetRight: 0,
    insetBottom: 0,
    insetButtons: 0,
    colors: PALETTE.of(false, hostRolesRevision())
  };
}

/** A child the surface layer owns and closes, such as a URL surface. */
class AsideChild {
  id: string;
  ownerAppId: string;
  isUrl: boolean;
  title: () => string;
  close: () => void;

  constructor(id: string, ownerAppId: string, isUrl: boolean, title: () => string, close: () => void) {
    this.id = id;
    this.ownerAppId = ownerAppId;
    this.isUrl = isUrl;
    this.title = title;
    this.close = close;
  }
}

/**
 * The side panel, as the core's plan places it: docked beside the main where the window's
 * short side is regular (an unfolded foldable, a tablet), over it otherwise (a phone, or a
 * maximized slot). The same model as Android's `AsideRegion` and the desktop's aside slot.
 */
export class AsideRegionModel {
  private static children: Map<string, AsideChild> = new Map();
  /** Children a plan has listed: one missing from a later plan was taken out of the slot. */
  private static placed: Set<string> = new Set();
  private static dark: boolean = false;
  private static mediaFullscreen: boolean = false;
  private static slot: AsideSlotPlan | null = null;
  private static width: number = 0;
  private static height: number = 0;
  private static statusTop: number = 0;
  private static insetTop: number = 0;
  private static insetLeft: number = 0;
  private static insetRight: number = 0;
  private static insetBottom: number = 0;
  private static insetButtons: number = 0;
  /** Stretches of the right edge, top to bottom in vp, that a cutout or system bar covers. */
  private static rightBlocks: number[][] = [];
  private static ratio: number = DEFAULT_RATIO;
  private static regular: boolean = false;
  /** The window as the system last sized it; a window with a title bar is larger than its content. */
  private static windowSize: number[] = [0, 0];
  /** Top and bottom of the tabs standing at the tongue's edge. */
  private static tabs: number[] | null = null;
  private static tabsOwner: string = '';

  static emptyState(): AsideState {
    return emptyState();
  }

  /**
   * Where a part's layer lies: only where it draws. A layer blocks every touch under it, and the
   * system refuses its paste button under any other component, even one that draws nothing.
   */
  static frame(state: AsideState, part: AsidePart): LayerFrame {
    if (part === AsidePart.Divider) {
      if (!state.shown || state.overlay) {
        return NO_FRAME;
      }
      const width = state.canResize ? DIVIDER_HIT_VP : HAIRLINE_VP;
      return {
        x: state.panelX - width / 2, y: state.stripTop,
        width: width, height: Math.max(0, state.height - state.stripTop)
      };
    }
    if (part === AsidePart.Child) {
      return state.shown ? {
        x: state.innerX, y: state.contentTop,
        width: state.innerWidth, height: Math.max(0, state.height - state.contentTop)
      } : NO_FRAME;
    }
    if (state.shown) {
      return { x: state.panelX, y: 0, width: state.panelWidth, height: state.height };
    }
    return state.tongueShown ? {
      x: state.tongueX, y: state.tongueY,
      width: state.tongueWidth, height: TONGUE_HIT_H_VP
    } : NO_FRAME;
  }

  /**
   * The window's size in vp, its status bar inset, its side insets in landscape, its bottom inset,
   * and the stretches of the right edge a cutout or system bar covers.
   */
  static setWindow(width: number, height: number, statusTop: number, insetLeft: number, insetRight: number,
    insetBottom: number, rightBlocks: number[][]): void {
    if (width === AsideRegionModel.width && height === AsideRegionModel.height &&
      statusTop === AsideRegionModel.statusTop && insetLeft === AsideRegionModel.insetLeft &&
      insetRight === AsideRegionModel.insetRight && insetBottom === AsideRegionModel.insetBottom &&
      JSON.stringify(rightBlocks) === JSON.stringify(AsideRegionModel.rightBlocks)) {
      return;
    }
    AsideRegionModel.insetBottom = insetBottom;
    AsideRegionModel.rightBlocks = rightBlocks;
    AsideRegionModel.width = width;
    AsideRegionModel.regular = isRegularWidth(width, AsideRegionModel.regular);
    AsideRegionModel.height = height;
    AsideRegionModel.statusTop = statusTop;
    AsideRegionModel.insetLeft = insetLeft;
    AsideRegionModel.insetRight = insetRight;
    AsideRegionModel.publish();
  }

  /** The region's area, the whole window, changed. */
  static areaChanged(area: Area): void {
    AsideRegionModel.areaTop = Math.max(0, Math.round(Number(area.globalPosition?.y ?? 0)));
    AsideRegionModel.watchWindow();
    AsideRegionModel.setWindow(Number(area.width) || 0, Number(area.height) || 0, AsideRegionModel.statusTop,
      AsideRegionModel.insetLeft, AsideRegionModel.insetRight, AsideRegionModel.insetBottom,
      AsideRegionModel.rightBlocks);
  }

  /** Follows the window's size and insets, from before its first layout. */
  static watchWindow(): void {
    try {
      const win: window.Window | undefined = Lingxia.windowStage?.getMainWindowSync();
      if (win === undefined) {
        return;
      }
      if (AsideRegionModel.insetsWindow !== null && AsideRegionModel.insetsWindow !== win) {
        AsideRegionModel.unwatchWindow();
      }
      if (AsideRegionModel.width <= 0) {
        const rect = win.getWindowProperties().windowRect;
        AsideRegionModel.windowSize = [px2vp(rect.width), px2vp(rect.height)];
        AsideRegionModel.width = AsideRegionModel.windowSize[0];
        AsideRegionModel.height = AsideRegionModel.windowSize[1];
        AsideRegionModel.regular = isRegularWidth(AsideRegionModel.width, false);
        AsideRegionModel.publish();
      }
      AsideRegionModel.readInsets(win);
      if (AsideRegionModel.insetsWindow !== win) {
        // After a rotation the window may answer with the old insets until it tells of the new ones.
        win.on('avoidAreaChange', AsideRegionModel.insetsChanged);
        win.on('windowSizeChange', AsideRegionModel.windowSized);
        AsideRegionModel.insetsWindow = win;
        AsideRegionModel.unwatchFold = observeFoldStatus(AsideRegionModel.displayChanged);
        display.on('change', AsideRegionModel.displayChanged);
      }
    } catch (error) {
      hilog.warn(DOMAIN, TAG, `no window avoid area: ${error}`);
    }
  }

  private static unwatchFold: (() => void) | null = null;
  private static readonly displayChanged = (): void => {
    AsideRegionModel.rereadInsets();
    AsideRegionModel.publish();
  };

  /** The window goes: the next one is measured from nothing. */
  static unwatchWindow(): void {
    const win = AsideRegionModel.insetsWindow;
    AsideRegionModel.insetsWindow = null;
    try {
      win?.off('avoidAreaChange', AsideRegionModel.insetsChanged);
    } catch (_) {
      // A destroyed window has dropped it.
    }
    try {
      win?.off('windowSizeChange', AsideRegionModel.windowSized);
    } catch (_) {
      // A destroyed window has dropped it.
    }
    try {
      display.off('change', AsideRegionModel.displayChanged);
    } catch (_) {
      // Never subscribed.
    }
    AsideRegionModel.unwatchFold?.();
    AsideRegionModel.unwatchFold = null;
    AsideRegionModel.width = 0;
    AsideRegionModel.height = 0;
    AsideRegionModel.windowSize = [0, 0];
    AsideRegionModel.regular = false;
    AsideRegionModel.tabs = null;
    AsideRegionModel.mediaFullscreen = false;
  }

  /** Ahead of the layout for the new size, so that one layout places the bars and the page. */
  private static readonly windowSized: (size: window.Size) => void = (size: window.Size): void => {
    const last = AsideRegionModel.windowSize;
    AsideRegionModel.windowSize = [px2vp(size.width), px2vp(size.height)];
    const filled = Math.abs(last[0] - AsideRegionModel.width) < 1 && Math.abs(last[1] - AsideRegionModel.height) < 1;
    if (filled && size.width > 0 && size.height > 0) {
      AsideRegionModel.setWindow(AsideRegionModel.windowSize[0], AsideRegionModel.windowSize[1],
        AsideRegionModel.statusTop, AsideRegionModel.insetLeft, AsideRegionModel.insetRight,
        AsideRegionModel.insetBottom, AsideRegionModel.rightBlocks);
    }
  };

  /** Tabs of `owner` stand from `top` to `bottom` at the window's right; the tongue keeps clear of them. */
  static setTabs(owner: string, top: number, bottom: number): void {
    const was = AsideRegionModel.tabs;
    AsideRegionModel.tabsOwner = owner;
    if (was !== null && was[0] === top && was[1] === bottom) {
      return;
    }
    AsideRegionModel.tabs = [top, bottom];
    AsideRegionModel.publish();
  }

  static dropTabs(owner: string): void {
    if (AsideRegionModel.tabs !== null && AsideRegionModel.tabsOwner === owner) {
      AsideRegionModel.tabs = null;
      AsideRegionModel.publish();
    }
  }

  /** The screen may still tell its folded size when the window has unfolded, so either counts. */
  private static isLargeScreen(): boolean {
    let screen = 0;
    try {
      const shown = display.getDefaultDisplaySync();
      screen = Math.min(shown.width, shown.height) / shown.densityPixels;
    } catch (error) {
      hilog.warn(DOMAIN, TAG, `no display size: ${error}`);
    }
    return Math.max(screen, Math.min(AsideRegionModel.width, AsideRegionModel.height)) >= REGULAR_MIN;
  }

  private static areaTop: number = 0;
  private static insetsWindow: window.Window | null = null;
  private static readonly insetsChanged: (options: window.AvoidAreaOptions) => void =
    (_options: window.AvoidAreaOptions): void => AsideRegionModel.rereadInsets();

  private static rereadInsets(): void {
    try {
      if (AsideRegionModel.insetsWindow !== null) {
        AsideRegionModel.readInsets(AsideRegionModel.insetsWindow);
      }
    } catch (error) {
      hilog.warn(DOMAIN, TAG, `no window avoid area: ${error}`);
    }
  }

  /** Keep the bars' space while a full-screen overlay hides them. */
  private static barArea(win: window.Window, type: window.AvoidAreaType): window.AvoidArea {
    try {
      return win.getWindowAvoidAreaIgnoringVisibility(type);
    } catch (error) {
      if ((error as BusinessError).code !== CAPABILITY_NOT_SUPPORTED) {
        throw error as Error;
      }
      return win.getWindowAvoidArea(type);
    }
  }

  private static readInsets(win: window.Window): void {
    const top = AsideRegionModel.areaTop;
    const system = AsideRegionModel.barArea(win, window.AvoidAreaType.TYPE_SYSTEM);
    const cutout = win.getWindowAvoidArea(window.AvoidAreaType.TYPE_CUTOUT);
    const navigation = AsideRegionModel.barArea(win, window.AvoidAreaType.TYPE_NAVIGATION_INDICATOR);
    const insets = systemInsets(Math.round(px2vp(system.topRect.height)), Math.round(px2vp(cutout.topRect.height)),
      top, Math.round(px2vp(navigation.bottomRect.height)), Math.round(px2vp(system.bottomRect.height)));
    const changed = insets.rawTop !== AsideRegionModel.insetTop || insets.buttons !== AsideRegionModel.insetButtons;
    AsideRegionModel.insetTop = insets.rawTop;
    AsideRegionModel.insetButtons = insets.buttons;
    AsideRegionModel.setWindow(AsideRegionModel.width, AsideRegionModel.height, insets.top,
      Math.round(px2vp(Math.max(system.leftRect.width, cutout.leftRect.width, navigation.leftRect.width))),
      Math.round(px2vp(Math.max(system.rightRect.width, cutout.rightRect.width, navigation.rightRect.width))),
      insets.bottom,
      [system.rightRect, cutout.rightRect, navigation.rightRect]
        .filter((rect: window.Rect) => rect.width > 0 && rect.height > 0)
        .map((rect: window.Rect): number[] => [px2vp(rect.top) - top, px2vp(rect.top + rect.height) - top]));
    if (changed) {
      AsideRegionModel.publish();
    }
  }

  /** The lxapp on screen changed scheme. */
  static setDark(dark: boolean): void {
    if (AsideRegionModel.dark === dark) {
      return;
    }
    AsideRegionModel.dark = dark;
    AsideRegionModel.publish();
  }

  static hostRolesChanged(): void {
    AsideRegionModel.publish();
  }

  static restoreRatio(saved: number | undefined): void {
    if (saved !== undefined && saved > 0 && saved < 1) {
      AsideRegionModel.ratio = saved;
    }
  }

  static applyPlan(slots: AsideSlotPlan[] | undefined): void {
    let next: AsideSlotPlan | null = null;
    for (const slot of slots ?? []) {
      if (slot.kind === 'panel') {
        next = slot;
        break;
      }
    }
    AsideRegionModel.slot = next;
    const listed: string[] = next?.children ?? [];
    listed.forEach((id: string) => {
      if (AsideRegionModel.children.has(id)) {
        AsideRegionModel.placed.add(id);
      }
    });
    // The plan dropped a child: the surface layer closes it.
    const dropped: string[] = [];
    AsideRegionModel.placed.forEach((id: string) => {
      if (listed.indexOf(id) < 0) {
        dropped.push(id);
      }
    });
    dropped.forEach((id: string) => {
      AsideRegionModel.placed.delete(id);
      AsideRegionModel.children.get(id)?.close();
    });
    AsideRegionModel.publish();
  }

  /** Hosts a surface as the child [id]; the core's next plan places it. */
  static adopt(id: string, ownerAppId: string, isUrl: boolean, title: () => string, close: () => void): void {
    AsideRegionModel.children.set(id, new AsideChild(id, ownerAppId, isUrl, title, close));
    AsideRegionModel.publish();
  }

  /** Lets go of a child; the surface layer tears its view down. */
  static release(id: string): void {
    if (!AsideRegionModel.children.delete(id)) {
      return;
    }
    AsideRegionModel.placed.delete(id);
    AsideRegionModel.publish();
  }

  static hosts(id: string): boolean {
    return AsideRegionModel.children.has(id);
  }

  /** Whether the window keeps the slot beside the main; a phone shows it over the main. */
  private static canDock(): boolean {
    return Math.min(AsideRegionModel.width, AsideRegionModel.height) >= REGULAR_MIN;
  }

  /** A page shows media full screen: the panel and its tongue step aside until it ends. */
  static setMediaFullscreen(on: boolean): void {
    if (AsideRegionModel.mediaFullscreen === on) {
      return;
    }
    AsideRegionModel.mediaFullscreen = on;
    AsideRegionModel.publish();
  }

  private static showing(): boolean {
    if (AsideRegionModel.mediaFullscreen) {
      return false;
    }
    const slot = AsideRegionModel.slot;
    if (slot === null || !slot.visible || slot.collapsed || !slot.activeChild) {
      return false;
    }
    return AsideRegionModel.children.has(slot.activeChild);
  }

  /** Shown over the main: a phone's slot, or a maximized one. */
  static isOverlay(): boolean {
    const slot = AsideRegionModel.slot;
    if (slot === null || !AsideRegionModel.showing()) {
      return false;
    }
    return slot.overlay || slot.maximized === true || !AsideRegionModel.canDock();
  }

  private static canResize(): boolean {
    return AsideRegionModel.width - 2 * SIDE_MIN_VP >= MIN_TRAVEL_VP;
  }

  private static clampWidth(width: number): number {
    const window = AsideRegionModel.width;
    if (window < 2 * SIDE_MIN_VP) {
      return Math.round(window / 2);
    }
    return Math.round(Math.min(Math.max(width, SIDE_MIN_VP), window - SIDE_MIN_VP));
  }

  private static dockedWidth(): number {
    return AsideRegionModel.clampWidth(AsideRegionModel.width * AsideRegionModel.ratio);
  }

  /** A drag puts the divider at [x] vp from the window's left; it snaps to the middle near it. */
  static dragDividerTo(x: number): void {
    const window = AsideRegionModel.width;
    if (window <= 0) {
      return;
    }
    let width = AsideRegionModel.clampWidth(window - x);
    if (Math.abs(width - window / 2) < SNAP_VP) {
      width = Math.round(window / 2);
    }
    AsideRegionModel.ratio = width / window;
    AsideRegionModel.publish();
  }

  static ratioValue(): number {
    return AsideRegionModel.ratio;
  }

  static resetRatio(): void {
    AsideRegionModel.ratio = DEFAULT_RATIO;
    AsideRegionModel.publish();
  }

  static close(id: string): void {
    AsideRegionModel.children.get(id)?.close();
  }

  static collapse(): void {
    if (AsideRegionModel.slot?.maximized === true) {
      AsideRegionModel.command('unmaximize', 'panel');
    }
    AsideRegionModel.command('collapse', 'panel');
  }

  static restore(): void {
    AsideRegionModel.command('restore', 'panel');
  }

  static focus(id: string): void {
    AsideRegionModel.command('focus', id);
  }

  static toggleMaximized(): void {
    AsideRegionModel.command(AsideRegionModel.slot?.maximized === true ? 'unmaximize' : 'maximize', 'panel');
  }

  /** The window's graph, which any of its lxapps reaches. */
  private static graphAppId(): string {
    let graph = '';
    try {
      graph = getCurrentLxapp()?.appid ?? '';
    } catch (error) {
      hilog.warn(DOMAIN, TAG, `no current lxapp: ${error}`);
    }
    if (!graph) {
      AsideRegionModel.children.forEach((child: AsideChild) => {
        if (!graph) {
          graph = child.ownerAppId;
        }
      });
    }
    return graph;
  }

  private static command(name: string, arg: string): void {
    const graph = AsideRegionModel.graphAppId();
    if (!graph) {
      return;
    }
    if (!asideCommand(graph, name, arg)) {
      hilog.warn(DOMAIN, TAG, `aside command ${name}(${arg}) refused for ${graph}`);
    }
  }

  private static titleOf(id: string): string {
    const child = AsideRegionModel.children.get(id);
    if (child) {
      return child.title();
    }
    const info: LxAppInfo | null = getLxAppInfo(id);
    const name: string = info ? info.appName : '';
    return name.length > 0 ? name : id;
  }

  private static isRtl(): boolean {
    try {
      return i18n.isRTL(i18n.System.getSystemLanguage());
    } catch {
      return false;
    }
  }

  private static publish(): void {
    const state = emptyState();
    const slot = AsideRegionModel.slot;
    const width = AsideRegionModel.width;
    const height = AsideRegionModel.height;
    const shown = AsideRegionModel.showing();
    const over = AsideRegionModel.isOverlay();
    state.windowWidth = width;
    state.height = height;
    state.large = AsideRegionModel.regular && AsideRegionModel.isLargeScreen();
    state.insetTop = AsideRegionModel.insetTop;
    state.insetLeft = AsideRegionModel.insetLeft;
    state.insetRight = AsideRegionModel.insetRight;
    state.insetBottom = AsideRegionModel.insetBottom;
    state.insetButtons = AsideRegionModel.insetButtons;
    state.colors = PALETTE.of(AsideRegionModel.dark, hostRolesRevision());
    state.shown = shown;
    state.overlay = over;
    state.stripTop = AsideRegionModel.statusTop;
    state.contentTop = AsideRegionModel.statusTop + STRIP_VP;
    state.active = slot?.activeChild ?? '';
    state.maximized = slot?.maximized === true;
    state.maximizeVisible = (AsideRegionModel.canDock() && slot?.overlay !== true) || state.maximized;
    state.canResize = AsideRegionModel.canResize();
    if (shown) {
      // The panel lies at the right in either direction, as its divider and tongue do.
      state.panelWidth = over ? width : AsideRegionModel.dockedWidth();
      state.panelX = width - state.panelWidth;
      state.dockWidth = over ? 0 : state.panelWidth;
      const leading = over ? AsideRegionModel.insetLeft : 0;
      state.innerX = state.panelX + leading;
      state.innerWidth = Math.max(0, state.panelWidth - leading - AsideRegionModel.insetRight);
    }
    const ids = (slot?.children ?? []).filter((id: string) => AsideRegionModel.children.has(id));
    state.tabs = ids.map((id: string): AsideTab => {
      return { id: id, title: AsideRegionModel.titleOf(id), isUrl: AsideRegionModel.children.get(id)?.isUrl === true };
    });
    state.tongueShown = !shown && !AsideRegionModel.mediaFullscreen && !!slot?.activeChild
      && (slot?.collapsed === true || slot?.visible === false);
    state.tongueCount = ids.length;
    const tongue = fitTongue(height, AsideRegionModel.rightBlocks, AsideRegionModel.tabs,
      AsideRegionModel.statusTop + BAR_RESERVE_VP, AsideRegionModel.insetBottom + BAR_RESERVE_VP, ids.length);
    state.tongueWidth = tongue[1];
    state.tongueX = !state.large && AsideRegionModel.isRtl()
      ? (tongue[0] === null ? AsideRegionModel.insetLeft : 0)
      : width - tongue[1] - (tongue[0] === null ? AsideRegionModel.insetRight : 0);
    state.tongueY = tongue[0] ?? (height - TONGUE_HIT_H_VP) / 2;
    if (state.tongueShown) {
      state.tongueTitle = AsideRegionModel.titleOf(slot?.activeChild ?? '');
      const graph = AsideRegionModel.graphAppId();
      const tabBar: TabBarState | null = graph ? getTabBar(graph) : null;
      const selected: number | undefined = tabBar?.selectedColor;
      if (selected !== undefined) {
        state.accent = argbCss(selected);
      }
    }
    AppStorage.setOrCreate<AsideState>(STATE_KEY, state);
  }
}

/** The region's chrome: the panel's backing and strip, the docked divider, and the tongue. It fills
 *  its mount, which `AsideRegionModel.frame` places. */
@Component
export struct AsideRegion {
  @StorageProp('lxAsideState') @Watch('revealActive') state: AsideState = emptyState();
  /** The divider is its own layer above the panel's content, so its whole grip takes a drag. */
  @Prop dividerOnly: boolean = false;
  @StorageProp('lxDisplayLanguage') languageRevision: number = 0;
  private dividerDragging: boolean = false;
  private chipScroller: Scroller = new Scroller();
  private revealed: string = '';

  /** The strip's width left of its controls, which the chips share. */
  private chipRoom(): number {
    const controls = CONTROL_VP * (this.state.maximizeVisible ? 2 : 1);
    return this.state.innerWidth - STRIP_PAD_START_VP - STRIP_PAD_END_VP - controls;
  }

  /** How many whole chips the room holds at the minimum width. */
  private chipsInView(): number {
    return Math.max(1, Math.floor((this.chipRoom() + CHIP_GAP_VP) / (CHIP_MIN_VP + CHIP_GAP_VP)));
  }

  /**
   * An equal share of the room up to Android's natural width. When the chips do not fit, they
   * are sized so a whole number fills the room, and scrolling snaps to them: no chip is cut.
   */
  private chipWidth(): number {
    const count = Math.max(1, this.state.tabs.length);
    const shown = Math.min(count, this.chipsInView());
    const share = (this.chipRoom() - CHIP_GAP_VP * (shown - 1)) / shown;
    return count > shown ? share : Math.min(CHIP_MAX_VP, share);
  }

  /** When the chips scroll, keeps the selected one, and so its close, in view. */
  revealActive(): void {
    const count = this.state.tabs.length;
    const index = this.state.tabs.findIndex((tab: AsideTab) => tab.id === this.state.active);
    const key = `${this.state.active}:${count}:${this.state.panelWidth}`;
    if (count < 2 || index < 0 || key === this.revealed) {
      return;
    }
    this.revealed = key;
    const shown = this.chipsInView();
    const first = Math.max(0, Math.min(count - shown, index - Math.floor(shown / 2)));
    this.chipScroller.scrollTo({ xOffset: first * (this.chipWidth() + CHIP_GAP_VP), yOffset: 0 });
  }

  aboutToAppear(): void {
    if (this.dividerOnly) {
      return;
    }
    PersistentStorage.persistProp(RATIO_KEY, DEFAULT_RATIO);
    AsideRegionModel.restoreRatio(AppStorage.get<number>(RATIO_KEY));
  }

  private label(name: string): string {
    return this.languageRevision >= 0 ? localizedString(getContext(this).resourceManager, name) : '';
  }

  private saveRatio(): void {
    AppStorage.setOrCreate<number>(RATIO_KEY, AsideRegionModel.ratioValue());
  }

  build() {
    Stack() {
      if (this.dividerOnly) {
        if (this.state.shown && !this.state.overlay) {
          this.Divider()
        }
      } else {
        if (this.state.shown) {
          this.Panel()
        }
        if (this.state.tongueShown) {
          this.Tongue()
        }
      }
    }
    .width('100%')
    .height('100%')
    .alignContent(Alignment.TopStart)
    .hitTestBehavior(HitTestMode.Transparent)
  }

  @Builder
  Panel() {
    Column() {
      Row() {
        if (this.state.tabs.length === 1) {
          this.HeaderTab(this.state.tabs[0])
        } else {
          Scroll(this.chipScroller) {
            Row({ space: CHIP_GAP_VP }) {
              ForEach(this.state.tabs, (tab: AsideTab) => {
                this.TabChip(tab)
              }, (tab: AsideTab) => `${tab.id}:${tab.title}:${tab.id === this.state.active}`)
            }
            .height('100%')
            // A Scroll centres content narrower than itself; the chips start at the leading edge.
            .constraintSize({ minWidth: '100%' })
            .justifyContent(FlexAlign.Start)
            .alignItems(VerticalAlign.Center)
          }
          .scrollable(ScrollDirection.Horizontal)
          .scrollBar(BarState.Off)
          .scrollSnap({ snapAlign: ScrollSnapAlign.START, snapPagination: this.chipWidth() + CHIP_GAP_VP })
          .layoutWeight(1)
          .height('100%')
          .onAppear(() => {
            this.revealed = '';
            setTimeout(() => this.revealActive(), 0);
          })
        }
        if (this.state.maximizeVisible) {
          // Two buttons: what a builder gets by value is not redrawn when it changes.
          if (this.state.maximized) {
            this.ControlIcon($rawfile('icons/icon_fullscreen_exit.svg'), CONTROL_VP, 1,
              'lx_aside_restore', () => AsideRegionModel.toggleMaximized())
          } else {
            this.ControlIcon($rawfile('icons/icon_fullscreen_enter.svg'), CONTROL_VP, 1,
              'lx_aside_maximize', () => AsideRegionModel.toggleMaximized())
          }
        }
        // The panel stays at the right edge in either layout direction, so its arrows never flip.
        this.ControlIcon($rawfile('icons/icon_aside_collapse.svg'), CONTROL_VP, 1,
          'lx_aside_collapse', () => AsideRegionModel.collapse())
      }
      .width('100%')
      .height(STRIP_VP)
      .padding({
        left: STRIP_PAD_START_VP + this.state.innerX - this.state.panelX,
        right: STRIP_PAD_END_VP + this.state.panelX + this.state.panelWidth - this.state.innerX - this.state.innerWidth
      })
      .alignItems(VerticalAlign.Center)
      .border({ width: { bottom: 0.5 }, color: { bottom: this.state.colors.line } })
    }
    .width('100%')
    .height('100%')
    .padding({ top: this.state.stripTop })
    .backgroundColor(this.state.colors.panel)
    .shadow(this.state.overlay ? { radius: 24, color: '#2E000000', offsetX: 0, offsetY: 0 } : { radius: 0, color: Color.Transparent })
    // Default, not Block: Block also keeps the touch from the strip's own buttons.
    .hitTestBehavior(HitTestMode.Default)
  }

  @Builder
  HeaderTab(tab: AsideTab) {
    Row({ space: 6 }) {
      if (tab.isUrl) {
        this.Globe()
      }
      Text(tab.title)
        .fontSize(15)
        .fontWeight(FontWeight.Medium)
        .fontColor(this.state.colors.title)
        .maxLines(1)
        .textOverflow({ overflow: TextOverflow.Ellipsis })
        .layoutWeight(1)
      this.CloseButton(tab.id, true)
    }
    .layoutWeight(1)
    .height(TAB_VP)
    .alignItems(VerticalAlign.Center)
  }

  @Builder
  TabChip(tab: AsideTab) {
    Row({ space: 6 }) {
      if (tab.isUrl) {
        this.Globe()
      }
      Text(tab.title)
        .fontSize(13)
        .fontWeight(tab.id === this.state.active ? FontWeight.Medium : FontWeight.Normal)
        .fontColor(tab.id === this.state.active ? this.state.colors.title : this.state.colors.muted)
        .maxLines(1)
        .textOverflow({ overflow: TextOverflow.Ellipsis })
        .layoutWeight(1)
      if (tab.id === this.state.active || this.chipWidth() >= CHIP_CLOSE_MIN_VP) {
        this.CloseButton(tab.id, tab.id === this.state.active)
      }
    }
    .width(this.chipWidth())
    .padding({ left: 10, right: tab.id === this.state.active || this.chipWidth() >= CHIP_CLOSE_MIN_VP ? 0 : 10 })
    .height(TAB_VP)
    .borderRadius(8)
    .backgroundColor(tab.id === this.state.active ? this.state.colors.chip : Color.Transparent)
    .alignItems(VerticalAlign.Center)
    .onClick(() => {
      if (tab.id !== this.state.active) {
        AsideRegionModel.focus(tab.id);
      }
    })
  }

  /** A strip control drawn from the design icon set, at Android's size and inset. */
  @Builder
  ControlIcon(src: Resource, size: number, opacity: number, name: string, action: () => void) {
    Image(src)
      .width(size)
      .height(size)
      .padding(size / ICON_INSET_DIVISOR)
      .objectFit(ImageFit.Contain)
      .colorFilter(iconTint(this.state.colors.muted))
      .opacity(opacity)
      .accessibilityText(this.label(name))
      .onClick(action)
  }

  @Builder
  Globe() {
    Image($rawfile('icons/icon_globe.svg'))
      .width(GLOBE_VP)
      .height(GLOBE_VP)
      .objectFit(ImageFit.Contain)
      .colorFilter(iconTint(this.state.colors.muted))
  }

  @Builder
  CloseButton(id: string, selected: boolean) {
    this.ControlIcon($rawfile('icons/icon_close_x.svg'), CLOSE_VP, selected ? 1 : 0.65,
      'lx_common_close', () => AsideRegionModel.close(id))
  }

  @Builder
  Divider() {
    AsideDivider({ resizable: this.state.canResize, colors: this.state.colors })
      .width('100%')
      .height('100%')
      .hitTestBehavior(this.state.canResize ? HitTestMode.Block : HitTestMode.Transparent)
      .onTouch((event: TouchEvent) => {
        if (!this.state.canResize || !event.touches || event.touches.length === 0) {
          return;
        }
        const x = event.touches[0].windowX;
        if (event.type === TouchType.Down) {
          this.dividerDragging = true;
        } else if (event.type === TouchType.Move && this.dividerDragging) {
          AsideRegionModel.dragDividerTo(x);
        } else if (event.type === TouchType.Up || event.type === TouchType.Cancel) {
          this.dividerDragging = false;
          this.saveRatio();
        }
      })
      .gesture(TapGesture({ count: 2 }).onAction(() => {
        AsideRegionModel.resetRatio();
        this.saveRatio();
      }))
  }

  @Builder
  Tongue() {
    AsideTongue({ count: this.state.tongueCount, hitWidth: this.state.tongueWidth, accent: this.state.accent, colors: this.state.colors })
      .width('100%')
      .height('100%')
      .accessibilityText(this.label('lx_aside_show_content').replace('%1$s', this.state.tongueTitle))
      .hitTestBehavior(HitTestMode.Block)
      .onClick(() => AsideRegionModel.restore())
      .gesture(PanGesture({ direction: PanDirection.Left, distance: PULL_VP }).onActionStart(() => {
        AsideRegionModel.restore();
      }))
  }
}

/** The docked divider: a hairline with a grip, dragged to size the slot. */
@Component
struct AsideDivider {
  @Prop resizable: boolean = true;
  @Prop colors: AsidePalette;

  build() {
    Stack() {
      Column()
        .width(HAIRLINE_VP)
        .height('100%')
        .backgroundColor(this.colors.line)
      if (this.resizable) {
        Column()
          .width(4)
          .height(36)
          .borderRadius(2)
          .backgroundColor(this.colors.grip)
      }
    }
    .width('100%')
    .height('100%')
  }
}

/**
 * The desktop's collapsed-slot tongue: a trapezoid whose long side lies on the edge, with a
 * chevron toward the main and, from two children, their count.
 */
@Component
struct AsideTongue {
  @Prop @Watch('redraw') count: number = 0;
  @Prop hitWidth: number = TONGUE_HIT_W_VP;
  @Prop @Watch('redraw') accent: string = DEFAULT_ACCENT;
  @Prop @Watch('redraw') colors: AsidePalette;
  private settings: RenderingContextSettings = new RenderingContextSettings(true);
  private ctx: CanvasRenderingContext2D = new CanvasRenderingContext2D(this.settings);

  redraw(): void {
    this.draw();
  }

  private draw(): void {
    const ctx = this.ctx;
    const w = ctx.width;
    const h = ctx.height;
    if (!w || !h) {
      return;
    }
    ctx.clearRect(0, 0, w, h);
    const counted = this.count > 1;
    const outer = w;
    const inner = outer - (counted ? 18 : 14);
    const top = (h - 64) / 2;
    const bottom = top + 64;
    const slope = 10;
    ctx.beginPath();
    ctx.moveTo(outer, top);
    ctx.arcTo(inner, top + slope, inner, bottom - slope, 3);
    ctx.arcTo(inner, bottom - slope, outer, bottom, 3);
    ctx.lineTo(outer, bottom);
    ctx.closePath();
    ctx.shadowBlur = 4;
    ctx.shadowOffsetX = -1;
    ctx.shadowColor = 'rgba(0,0,0,0.16)';
    ctx.fillStyle = this.colors.tongue;
    ctx.fill();
    ctx.shadowBlur = 0;
    ctx.shadowOffsetX = 0;
    ctx.shadowColor = 'rgba(0,0,0,0)';
    ctx.lineWidth = 0.75;
    ctx.strokeStyle = this.colors.tongueEdge;
    ctx.stroke();

    const cx = (inner + outer) / 2;
    if (counted) {
      ctx.fillStyle = this.accent;
      ctx.font = 'bold 11vp sans-serif';
      ctx.textAlign = 'center';
      ctx.textBaseline = 'middle';
      ctx.fillText(this.count > 9 ? '9+' : `${this.count}`, cx, h / 2 + 11);
    }
  }

  build() {
    Stack({ alignContent: Alignment.TopStart }) {
      Canvas(this.ctx)
        .width('100%')
        .height('100%')
        .onReady(() => this.draw())
      // Centred on the tongue's face; with a count it rises to leave the number room.
      Image($rawfile('icons/icon_aside_expand.svg'))
        .width(TONGUE_ICON_VP)
        .height(TONGUE_ICON_VP)
        .objectFit(ImageFit.Contain)
        .colorFilter(cssTint(this.accent))
        .position({
          x: this.faceCenter() - TONGUE_ICON_VP / 2,
          y: TONGUE_HIT_H_VP / 2 - (this.count > 1 ? 7 : 0) - TONGUE_ICON_VP / 2
        })
    }
    .width('100%')
    .height('100%')
  }

  /** The middle of the tongue's face, between its slanted inner side and the window edge. */
  private faceCenter(): number {
    return this.hitWidth - (this.count > 1 ? 18 : 14) / 2;
  }
}
