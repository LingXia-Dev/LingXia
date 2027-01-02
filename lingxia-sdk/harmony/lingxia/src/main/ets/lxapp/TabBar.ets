import { LxAppDevice } from './APIs/LxAppDevice';
import { accessibility } from '@kit.AccessibilityKit';
import { LengthMetrics } from '@kit.ArkUI';
import { hilog } from '@kit.PerformanceAnalysisKit';
import { HostOverlays } from './HostOverlays';
import { LxLog } from '../app/LxLog';
import { type TabBarItem, type TabBarState } from 'liblingxia.so';
import { localizedString } from '../app/DisplayLanguageResources';
import {
  CAPSULE_HEIGHT, CAPSULE_MARGIN, CAPSULE_PADDING, STANDING_WIDTH, TabBarEdge, capsuleLength,
  capsuleOcclusion, cellOf, cellRect
} from './tabBarGeometry';

// TabBar layout constants
const TAB_BAR_HORIZONTAL_HEIGHT = 72;    // Horizontal TabBar default height
const TAB_BAR_BORDER_WIDTH = 0.5;        // TabBar border width
const TAB_BAR_ITEM_SPACING = 16;         // TabBar item spacing
const TAB_BAR_ITEM_PADDING = 4;          // TabBar item internal padding

// TabBar padding configuration
const TAB_BAR_PADDING_HORIZONTAL_TOP = 8;
const TAB_BAR_PADDING_HORIZONTAL_BOTTOM = 12;
const TAB_BAR_PADDING_HORIZONTAL_LEFT = 16;
const TAB_BAR_PADDING_HORIZONTAL_RIGHT = 16;

// TabBar icon and text constants
const TAB_BAR_ITEM_ICON_SIZE = 24;                    // Tab icon size
const TAB_BAR_ITEM_ICON_CONTAINER_SIZE = 32;          // Badge anchor; never constrains label width
const TAB_BAR_ITEM_CONTENT_HEIGHT = 56;
const TAB_BAR_ITEM_TEXT_SIZE = 10;                    // Match the iOS compact strip and overflow labels
// Large text stops growing where a cell would cut it.
const TAB_BAR_ITEM_TEXT_MAX_SCALE = 1.6;
const TAB_BAR_LARGE_TEXT_SIZE = 11;
const TAB_BAR_LARGE_TEXT_MAX_SCALE = 16 / 11;
const TAB_BAR_LARGE_LABEL_ONLY_MAX_SCALE = 22 / 13;
const TAB_BAR_ITEM_ICON_TEXT_SPACING = 4;             // Icon to text spacing
const TAB_BAR_NEUTRAL_ICON_TEXT_SPACING = 3;

// Badge configuration
const TAB_BAR_ITEM_BADGE_FONT_SIZE = 10;
const TAB_BAR_ITEM_BADGE_HEIGHT = 16;
// From 10 past the icon's right edge inwards, this stays inside the narrowest cell.
const TAB_BAR_BADGE_MAX_WIDTH = 50;
const TAB_BAR_BADGE_MAX_SCALE = 1.4;
const TAB_BAR_BADGE_RADIUS = 10;
const TAB_BAR_ITEM_BADGE_POSITION_X = 24;
const TAB_BAR_ITEM_BADGE_POSITION_Y = -8;

// Red dot configuration
const TAB_BAR_ITEM_RED_DOT_SIZE = 8;
const TAB_BAR_ITEM_RED_DOT_POSITION_X = 24;
const TAB_BAR_ITEM_RED_DOT_POSITION_Y = -2;

// Selection belongs to the square icon slot; labels keep their own full width.
const TAB_BAR_ACTIVE_INDICATOR_OPACITY = 0.2;

// Overflow ("more") slot and its popup
const TAB_BAR_MORE_DOT_SIZE = 4;
const TAB_BAR_MORE_DOT_SPACING = 3;
const TAB_BAR_OVERFLOW_COLUMNS = 5;
const TAB_BAR_OVERFLOW_CELL_HEIGHT = 64;
const TAB_BAR_OVERFLOW_PANEL_PADDING = 8;
const TAB_BAR_OVERFLOW_RADIUS = 16;
const TAB_BAR_OVERFLOW_HORIZONTAL_MARGIN = 12;
const TAB_BAR_OVERFLOW_BOTTOM_GAP = 8;

// Text max lines
const TAB_BAR_ITEM_TEXT_MAX_LINES = 1;

// Common colors
const COLOR_WHITE = '#ffffff';
const COLOR_BLACK = '#000000';
const COLOR_TRANSPARENT = Color.Transparent;
const COLOR_LIGHT_BORDER = '#DDDDDD';
const COLOR_BADGE_RED = '#FA5151';
const COLOR_RED_DOT = '#FA5151';
const COLOR_TEXT_SHADOW = 'rgba(255,255,255,0.8)';

// Text shadow configuration
const TEXT_SHADOW_RADIUS = 1;
const TEXT_SHADOW_OFFSET_X = 0;
const TEXT_SHADOW_OFFSET_Y = 1;

/**
 * Bottom padding of a horizontal TabBar. The home-indicator inset keeps
 * icons/labels above the gesture zone (which eats taps) and REPLACES the
 * regular bottom padding rather than adding to it, so the bar grows only by
 * what the gesture zone actually requires.
 */
export function tabBarBottomPadding(bottomClearance: number, transparent: boolean): number {
  if (transparent) {
    return bottomClearance;
  }
  return Math.max(TAB_BAR_PADDING_HORIZONTAL_BOTTOM, bottomClearance);
}

const TAB_BAR_CAPSULE_LINE_WIDTH = 0.5;
// The selection pill sits inside the capsule's padding, concentric with it.
const TAB_BAR_PILL_HEIGHT = CAPSULE_HEIGHT - 2 * CAPSULE_PADDING;
const TAB_BAR_PILL_RADIUS = TAB_BAR_PILL_HEIGHT / 2;
// The selection shades the glass: `text` at 12% in light, black at 24% in dark.
const PILL_ALPHA_LIGHT = 0x1F;
const PILL_ALPHA_DARK = 0x3D;
const TAB_BAR_LABEL_ONLY_SIZE = 13;
const TAB_BAR_MONOGRAM_SIZE = 17;
// The anchored "more" popover.
const MORE_POPOVER_RADIUS = 24;
const MORE_POPOVER_ROW = 48;
const MORE_POPOVER_PADDING = 4;
const MORE_POPOVER_ROW_PILL_RADIUS = 20;
const MORE_POPOVER_GAP = 8;
const MORE_POPOVER_WIDTH = 232;
/** Kept clear above the popover. */
const MORE_POPOVER_TOP_CLEARANCE = 48;

/** Height a horizontal TabBar grows beyond its configured dimension. */
export function tabBarExtraBottomHeight(bottomClearance: number, transparent: boolean): number {
  const base = transparent ? 0 : TAB_BAR_PADDING_HORIZONTAL_BOTTOM;
  return Math.max(0, tabBarBottomPadding(bottomClearance, transparent) - base);
}

const DOMAIN = 0x0000;
const TAG = 'LingXia.TabBar';

/**
 * TabBar component for LxApp
 * Uses cached static tabbar for performance while supporting dynamic updates
 */
@Component
export struct TabBar {
  @Prop tabbar: TabBarState;  // Cached static tabbar for performance
  @Prop appId: string = '';
  @Prop refreshKey: number = 0;  // Force refresh when data changes
  // A transparent/immersive bar has no plate to lend the overflow panel.
  // In that case, mirror the page canvas just like the Apple hosts do.
  @Prop pageCanvasColor: ResourceColor = '#FFFFFF';
  @Prop bottomClearance: number = 0;
  // A GPU page's open dialog lies over the bar: automation no longer reaches it, and its items
  // take no touches, which belong to the page.
  @Prop @Watch('coveredChanged') covered: boolean = false;
  /** A GPU page's palette (ARGB) over the config's: bar (opaque bars only), items, accent, line; 0 keeps the config. */
  @Prop themeBar: number = 0;
  @Prop themeContent: number = 0;
  @Prop themeMuted: number = 0;
  @Prop themeAccent: number = 0;
  @Prop themeLine: number = 0;
  /** One capsule instead of the full-width strip: how it lies, its cell and its first folded item, as `fitTabBar` gives them. */
  @Prop @Watch('capsuleChanged') floating: boolean = false;
  @Prop @Watch('capsuleChanged') edge: TabBarEdge = 'bottom';
  @Prop @Watch('capsuleChanged') cell: number = 0;
  @Prop @Watch('capsuleChanged') fold: number = -1;
  /** A lying capsule's gap to the screen's bottom edge. */
  @Prop bottomGap: number = 0;
  /** The width a capsule is fitted to, 0 for a strip, and the text's scale: a change of either ends what a finger or "more" holds open. */
  @Prop @Watch('capsuleChanged') roomWidth: number = 0;
  @Prop @Watch('capsuleChanged') textScale: number = 1;
  /** A standing capsule's top in the window. */
  @Prop capsuleTop: number = 0;
  /** A regular window on a large screen. */
  @Prop large: boolean = false;
  /** The cells run from the right. */
  @Prop rtl: boolean = false;
  /** The keyboard hides a capsule. */
  @Prop @Watch('keyboardChanged') keyboardUp: boolean = false;
  @Prop viewportHeight: number = 0;
  @Prop lensSlot: number = -1;
  onLensTarget?: (slot: number, duration: number) => void;
  @State private reducedMotion: boolean = false;
  private onMotionChanged: (reduced: boolean) => void = (reduced: boolean): void => {
    this.reducedMotion = reduced;
    if (reduced) {
      this.reportLens(0);
    }
  };
  @State private pressedSlot: number = -1;
  private moreScroll: Scroller = new Scroller();
  /** The GPU page under the bar has no frame on screen yet, so no material under the capsule. */
  @Prop awaitingFrame: boolean = false;
  /** A capsule's plate and edge over a WebView page, which draws no material. */
  @Prop plateColor: ResourceColor = COLOR_WHITE;
  @Prop edgeColor: ResourceColor = COLOR_LIGHT_BORDER;
  /** The theme's `text` and `accent` (ARGB), which ink a capsule's plate and the "more" popover. */
  @Prop plateTextArgb: number = 0;
  @Prop plateAccentArgb: number = 0;
  @Prop dark: boolean = false;
  // Icons that failed to load: their cells show the label alone.
  @State private failedIcons: string[] = [];
  // Whether the overflow panel is open above the "more" slot.
  @State @Watch('moreChanged') private moreVisible: boolean = false;

  // Callback functions
  onTabSelected?: (appId: string, index: number, item: TabBarItem) => void;

  aboutToAppear() {
    try {
      this.reducedMotion = accessibility.isAnimationReduceEnabledSync();
      accessibility.onAnimationReduceStateChange(this.onMotionChanged);
    } catch (_) {
      // Before API 23 the setting is unavailable.
    }
    hilog.info(DOMAIN, TAG, `TabBar created: ${this.tabbar.items.length} items, floating: ${this.floating}, edge: ${this.edge}, transparent: ${this.isTransparent()}, refreshKey: ${this.refreshKey}`);
    this.standingSource = this.isStanding() ? '-standing' : '';
    this.coveredChanged();
  }

  aboutToDisappear() {
    try {
      accessibility.offAnimationReduceStateChange(this.onMotionChanged);
    } catch (_) {
      // The system may not expose this listener.
    }
    HostOverlays.drop(this.chromeSource());
  }

  // A turn mounts the new bar before the old one leaves, so each drops its own items.
  private standingSource: string = '';

  /** The items as automation reads them: tab chrome a window tap presses. */
  private chromeSource(): string {
    return `tabbar-${this.appId}-${this.refreshKey}${this.standingSource}`;
  }

  private pickItem(item: TabBarItem): void {
    if (this.onTabSelected) {
      this.onTabSelected(this.appId, item.index, item);
    }
  }

  private reportLens(duration: number): void {
    this.onLensTarget?.(this.isCapsule() ? this.selectedSlot() : -1, this.motionDuration(duration));
  }

  capsuleChanged(): void {
    this.preview = -1;
    this.scrubSlot = -1;
    this.reportLens(0);
    this.moreVisible = false;
    this.pressedSlot = -1;
  }

  keyboardChanged(): void {
    if (this.keyboardUp) {
      this.finishScrub(false);
      this.moreVisible = false;
      this.pressedSlot = -1;
    }
    this.reportChrome();
  }

  /** Automation presses only what a finger could. */
  private reportChrome(): void {
    if (this.covered || this.keyboardUp) {
      HostOverlays.hide(this.chromeSource());
    } else {
      HostOverlays.show(this.chromeSource());
    }
  }

  moreChanged(): void {
    this.reportLens(230);
    HostOverlays.refresh();
  }

  coveredChanged(): void {
    if (this.covered) {
      this.finishScrub(false);
      this.moreVisible = false;
    }
    this.reportChrome();
  }

  build() {
    // The root hugs the bar strip instead of covering the whole screen: the parent
    // Stack's alignContent places it, touches inside the strip are consumed (even
    // when visually transparent), and the area outside has no node to intercept.
    // A full-screen root with HitTestMode.Transparent would leak item taps to the
    // WebView behind — Transparent ancestors pass touches through unconditionally.
    // refreshKey is part of the identity so a rust text patch remounts the
    // strip. ForEach keyed only by index keeps the previous labels.
    Stack() {
      if (this.isCapsule()) {
        this.buildCapsuleTabBar();
      } else {
        this.buildHorizontalTabBar();
      }
    }
    .key(`tabbar-${this.refreshKey}`)
    .onAppear(() => this.reportLens(230))
    // A capsule's root hugs the capsule, so touches beside it reach the page.
    .width(this.isCapsule() ? this.capsuleWidth() : '100%')
    .height(this.barHeight())
  }

  private motionDuration(ms: number): number {
    return this.reducedMotion ? 0 : ms;
  }

  private selectedSlot(): number {
    const fold = this.overflowStart();
    if (fold >= 0 && this.isMoreSelected()) {
      return fold;
    }
    return cellOf(this.tabbar.items.findIndex((item: TabBarItem) => item.index === this.tabbar.selectedIndex), fold);
  }

  private moreDescription(): string {
    const selected = this.overflowIndices().find((index: number) =>
      this.tabbar.items[index].index === this.tabbar.selectedIndex);
    // "More" speaks for its folded tabs: the selected one, then every badged one.
    const parts: string[] = [this.getMoreLabel()];
    if (selected !== undefined) {
      parts.push(this.spoken(this.tabbar.items[selected]));
    }
    this.overflowIndices().forEach((index: number) => {
      if (index !== selected && this.tabbar.items[index].badge) {
        parts.push(this.spoken(this.tabbar.items[index]));
      }
    });
    return parts.join(', ');
  }

  /** A tab as a screen reader names it, with its badge. */
  private spoken(item: TabBarItem): string {
    const name: string = item.text || item.pagePath || '';
    return item.badge ? `${name}, ${item.badge}` : name;
  }

  private pressScale(slot: number): number {
    return this.isCapsule() && this.pressedSlot === slot && !this.reducedMotion ? 1.045 : 1;
  }

  private pressSlot(slot: number, event: TouchEvent): void {
    if (!this.isCapsule()) {
      return;
    }
    if (event.type === TouchType.Down) {
      this.pressedSlot = slot;
    } else if (event.type !== TouchType.Move) {
      this.pressedSlot = -1;
    }
  }

  private preview: number = -1;
  /** The slot a scrub holds the lens over, which takes the selected ink meanwhile; -1 without one. */
  @State private scrubSlot: number = -1;

  private lit(slot: number, selected: boolean): boolean {
    return this.scrubSlot < 0 ? selected : this.scrubSlot === slot;
  }

  private scrub(event: GestureEvent): void {
    const point = event.fingerList[0];
    if (!point || this.covered || this.keyboardUp || this.selectedSlot() < 0) {
      this.finishScrub(false);
      return;
    }
    const length = this.capsuleSpan();
    if (this.cell <= 0) {
      return;
    }
    const along = this.isStanding() ? point.localY : (this.rtl ? length - point.localX : point.localX);
    const across = this.isStanding() ? point.localX : point.localY;
    const pos = Math.max(0, Math.min(this.slots() - 1, (along - CAPSULE_PADDING) / this.cell - 0.5));
    const slot = Math.round(pos);
    if (this.preview >= 0 && this.preview !== slot) {
      LxAppDevice.haptics('selection');
    }
    this.preview = along >= -12 && along <= length + 12 && across >= -12 &&
      across <= (this.isStanding() ? STANDING_WIDTH : CAPSULE_HEIGHT) + 12 ? slot : -1;
    this.pressedSlot = this.preview;
    this.scrubSlot = slot;
    this.onLensTarget?.(this.reducedMotion ? slot : pos, 0);
  }

  private finishScrub(commit: boolean): void {
    const slot = this.preview;
    this.preview = -1;
    this.scrubSlot = -1;
    this.pressedSlot = -1;
    if (commit && slot >= 0 && !this.covered && !this.keyboardUp) {
      if (slot === this.overflowStart()) {
        this.moreVisible = !this.moreVisible;
      } else {
        this.pickTab(slot);
      }
    }
    this.reportLens(230);
  }

  @Builder
  private buildCapsuleTabBar() {
    Column() {
      Stack() {
        if (this.selectedSlot() >= 0) {
          Row()
            .width(this.isStanding() ? STANDING_WIDTH - 2 * CAPSULE_PADDING : this.cell)
            .height(this.isStanding() ? this.cell : TAB_BAR_PILL_HEIGHT)
            .borderRadius(this.isStanding() ? Math.min(TAB_BAR_PILL_RADIUS, this.cell / 2) : TAB_BAR_PILL_RADIUS)
            .backgroundColor(this.pillColor())
            .border({ width: '1px', color: '#2EFFFFFF' })
            .position(this.pillPlace())
            .hitTestBehavior(HitTestMode.None)
            .accessibilityLevel('no')
        }
        if (this.isStanding()) {
          Column() {
            this.buildCells()
          }
          .width(STANDING_WIDTH - 2 * CAPSULE_PADDING)
          .height(this.capsuleSpan() - 2 * CAPSULE_PADDING)
        } else {
          Row() {
            this.buildCells()
          }
          .direction(this.cellDirection())
          .width(this.capsuleSpan() - 2 * CAPSULE_PADDING)
          .height(TAB_BAR_PILL_HEIGHT)
        }
      }
      .width(this.capsuleWidth())
      .height(this.isStanding() ? this.capsuleSpan() : CAPSULE_HEIGHT)
      .borderRadius((this.isStanding() ? STANDING_WIDTH : CAPSULE_HEIGHT) / 2)
      .backgroundColor(this.capsulePlate())
      .border(this.glassInk() ? { width: 0 } :
        { width: TAB_BAR_CAPSULE_LINE_WIDTH, color: this.isTransparent() ? this.edgeColor : this.getBorderColor() })
      .shadow(this.glassInk() ? { radius: 0, color: COLOR_TRANSPARENT } :
        { radius: 16, color: '#1A000000', offsetX: 0, offsetY: 4 })
      .priorityGesture(PanGesture({ direction: this.isStanding() ? PanDirection.Vertical : PanDirection.Horizontal, fingers: 1, distance: 8 })
        .onActionStart((event: GestureEvent) => this.scrub(event))
        .onActionUpdate((event: GestureEvent) => this.scrub(event))
        .onActionEnd((event: GestureEvent) => {
          if (event.fingerList[0]) {
            this.scrub(event);
          }
          this.finishScrub(true);
        })
        .onActionCancel(() => this.finishScrub(false)))
      .visibility(this.keyboardUp ? Visibility.Hidden : Visibility.Visible)
      .bindPopup(this.moreVisible, {
        builder: this.buildMorePopover,
        placement: this.popoverPlacement(),
        enableArrow: false,
        targetSpace: MORE_POPOVER_GAP,
        popupColor: this.plateColor,
        backgroundBlurStyle: BlurStyle.NONE,
        radius: MORE_POPOVER_RADIUS,
        width: this.popoverWidth(),
        shadow: { radius: 16, color: '#1A000000', offsetX: 0, offsetY: 4 },
        onStateChange: (event: PopupStateChangeParam): void => {
          if (!event.isVisible) {
            this.moreVisible = false;
          }
        }
      })
    }
    .width('100%')
    .height(this.barHeight())
    .padding({ top: this.isStanding() ? 0 : CAPSULE_MARGIN })
    .alignItems(HorizontalAlign.Center)
    .justifyContent(FlexAlign.Start)
  }

  /** The folded items as a list anchored to the capsule, in the bar's solid plate. */
  @Builder
  buildMorePopover() {
    Scroll(this.moreScroll) {
      Column() {
        ForEach(this.overflowIndices(), (index: number) => {
          this.buildMoreRow(this.tabbar.items[index], index)
        }, (index: number) => `more-${this.tabItemKey(this.tabbar.items[index])}`)
      }
      .width('100%')
    }
    .constraintSize({ maxHeight: Math.max(MORE_POPOVER_ROW + 2 * MORE_POPOVER_PADDING,
      this.popoverBottom() - MORE_POPOVER_TOP_CLEARANCE) })
    .onAreaChange((_: Area, area: Area) => {
      const selected = this.overflowIndices().findIndex((index: number) =>
        this.tabbar.items[index].index === this.tabbar.selectedIndex);
      this.moreScroll.scrollTo({ xOffset: 0, yOffset: Math.max(0, (selected + 1) * MORE_POPOVER_ROW + 2 * MORE_POPOVER_PADDING - Number(area.height)) });
    })
    .width('100%')
    .padding(MORE_POPOVER_PADDING)
    .borderRadius(MORE_POPOVER_RADIUS)
    .border({ width: TAB_BAR_CAPSULE_LINE_WIDTH, color: this.toResourceColor(this.withAlpha(this.plateText(), 0x14)) })
  }

  @Builder
  buildMoreRow(item: TabBarItem, index: number) {
    Row({ space: 12 }) {
      if (this.iconShown(item)) {
        this.buildIcon(item, index, this.plateInkArgb(item.index === this.tabbar.selectedIndex))
      }
      Text(this.iconShown(item) || item.text ? item.text : this.monogram(item))
        .layoutWeight(1)
        .fontSize(15)
        .maxFontScale(TAB_BAR_ITEM_TEXT_MAX_SCALE)
        .fontWeight(item.index === this.tabbar.selectedIndex ? 600 : FontWeight.Medium)
        .fontColor(this.toResourceColor(this.plateInkArgb(item.index === this.tabbar.selectedIndex)))
        .maxLines(1)
        .textOverflow({ overflow: TextOverflow.Ellipsis })
      this.buildBadge(item)
    }
    .width('100%')
    .height(MORE_POPOVER_ROW)
    .padding({ left: 12, right: 12 })
    .borderRadius(MORE_POPOVER_ROW_PILL_RADIUS)
    .backgroundColor(item.index === this.tabbar.selectedIndex ? this.pillColor() : COLOR_TRANSPARENT)
    .accessibilityGroup(true)
    .accessibilityText(this.spoken(item))
    .accessibilitySelected(item.index === this.tabbar.selectedIndex)
    .onClick(() => this.pickTab(index))
  }

  /** A see-through strip shadows its labels; glass and the capsule's plate guard them instead. */
  private labelShadowed(): boolean {
    return this.isTransparent() && !this.glassInk() && !this.isCapsule();
  }

  private isCapsule(): boolean {
    return this.floating;
  }

  private isStanding(): boolean {
    return this.floating && this.edge !== 'bottom';
  }

  /** Cells in the capsule, "more" included. */
  private slots(): number {
    const fold = this.overflowStart();
    return fold < 0 ? this.tabbar.items.length : fold + 1;
  }

  /** The capsule's extent along its cells. */
  private capsuleSpan(): number {
    return capsuleLength(this.cell, this.slots());
  }

  private capsuleWidth(): number {
    return this.isStanding() ? STANDING_WIDTH : this.capsuleSpan();
  }

  /** The bar's whole height: a standing capsule's own, else down to the screen's edge. */
  private barHeight(): number {
    if (this.isStanding()) {
      return this.capsuleSpan();
    }
    return this.isCapsule() ? CAPSULE_MARGIN + capsuleOcclusion(this.bottomGap)
      : this.getTabBarSize() + this.extraBottomHeight();
  }

  private pillPlace(): Position | LocalizedEdges {
    const slot = this.lensSlot < 0 ? this.selectedSlot() : this.lensSlot;
    if (this.large) {
      const box = cellRect(this.edge, this.cell, this.slots(), slot, this.rtl);
      const at: Position = { x: box[0], y: box[1] };
      return at;
    }
    const along: LocalizedEdges = {
      start: LengthMetrics.vp(CAPSULE_PADDING + slot * this.cell), top: LengthMetrics.vp(CAPSULE_PADDING)
    };
    return along;
  }

  private cellDirection(): Direction {
    return !this.large ? Direction.Auto : (this.rtl ? Direction.Rtl : Direction.Ltr);
  }

  private capsulePlate(): ResourceColor {
    if (this.glassInk()) {
      // Over a GPU page the page draws the plate itself, blurred, in this shape.
      return this.awaitingFrame ? (this.themeBar | 0xFF000000) >>> 0 : COLOR_TRANSPARENT;
    }
    return this.isTransparent() ? this.plateColor : this.toResourceColor((this.backgroundArgb() | 0xFF000000) >>> 0);
  }

  private popoverPlacement(): Placement {
    if (this.isStanding()) {
      return this.edge === 'left' ? Placement.RightBottom : Placement.LeftBottom;
    }
    return this.large && this.rtl ? Placement.TopLeft : Placement.TopRight;
  }

  private popoverWidth(): number {
    if (this.isStanding()) {
      return MORE_POPOVER_WIDTH;
    }
    return this.large ? Math.min(MORE_POPOVER_WIDTH, this.capsuleSpan()) : this.capsuleSpan();
  }

  /** The popover's bottom edge in the window. */
  private popoverBottom(): number {
    return this.isStanding() ? this.capsuleTop + this.capsuleSpan() : this.viewportHeight - this.barHeight() - MORE_POPOVER_GAP;
  }

  @Builder
  private buildHorizontalTabBar() {
    Row() {
      this.buildCells()
    }
    .width('100%')
    .height(this.getTabBarSize() + this.extraBottomHeight())
    .backgroundColor(this.getBackgroundColor())
    .justifyContent(FlexAlign.SpaceEvenly)
    .alignItems(VerticalAlign.Center)
    .padding(this.getHorizontalPadding())
    .border(this.getHorizontalBorder())
  }

  @Builder
  buildTabItem(item: TabBarItem, index: number) {
    Column() {
      Column() {
        if (this.iconShown(item)) {
          // Tab icon with badge/red dot overlay
          Stack() {
            if (!this.neutralSelection() && this.isDirectItemSelected(item)) {
              Circle()
                .width(TAB_BAR_ITEM_ICON_CONTAINER_SIZE)
                .height(TAB_BAR_ITEM_ICON_CONTAINER_SIZE)
                .fill(this.getSelectedPlateColor())
            }
            this.buildIcon(item, index, this.barItemArgb(this.lit(index, this.isDirectItemSelected(item))))
            this.buildCornerBadge(item, true)
          }
          .width(TAB_BAR_ITEM_ICON_CONTAINER_SIZE)
          .height(this.neutralSelection() ? TAB_BAR_ITEM_ICON_SIZE : TAB_BAR_ITEM_ICON_CONTAINER_SIZE)

          if (item.text) {
            Text(item.text)
              .width('100%')
              .fontSize(this.labelSize())
              .maxFontScale(this.labelMaxScale())
              .fontColor(this.toResourceColor(this.barItemArgb(this.lit(index, this.isDirectItemSelected(item)))))
              .margin({ top: this.neutralSelection() ? TAB_BAR_NEUTRAL_ICON_TEXT_SPACING : TAB_BAR_ITEM_ICON_TEXT_SPACING })
              .fontWeight(this.barLabelWeight(this.lit(index, this.isDirectItemSelected(item))))
              .maxLines(TAB_BAR_ITEM_TEXT_MAX_LINES)
              .textOverflow({ overflow: TextOverflow.Ellipsis })
              .textAlign(TextAlign.Center)
              .textShadow(this.labelShadowed() ? {
                radius: TEXT_SHADOW_RADIUS,
                color: COLOR_TEXT_SHADOW,
                offsetX: TEXT_SHADOW_OFFSET_X,
                offsetY: TEXT_SHADOW_OFFSET_Y
              } : undefined)
          }
        } else {
          // No icon to draw: the label alone, centred, or a monogram without one.
          Stack() {
            Text(item.text ? item.text : this.monogram(item))
              .fontSize(item.text ? TAB_BAR_LABEL_ONLY_SIZE : TAB_BAR_MONOGRAM_SIZE)
              .maxFontScale(this.large && item.text ? TAB_BAR_LARGE_LABEL_ONLY_MAX_SCALE : TAB_BAR_ITEM_TEXT_MAX_SCALE)
              .fontColor(this.toResourceColor(this.barItemArgb(this.lit(index, this.isDirectItemSelected(item)))))
              .fontWeight(item.text ? this.barLabelWeight(this.lit(index, this.isDirectItemSelected(item))) : 600)
              .maxLines(1)
              .textOverflow({ overflow: TextOverflow.Ellipsis })
              .textAlign(TextAlign.Center)
            this.buildCornerBadge(item, false)
          }
          .constraintSize({ maxWidth: '100%' })
        }
      }
      .justifyContent(FlexAlign.Center)
      .alignItems(HorizontalAlign.Center)
      .width('100%')
      .height(this.isStanding() ? '100%' : TAB_BAR_ITEM_CONTENT_HEIGHT)
      .constraintSize({ maxWidth: this.neutralSelection() ? 10000 : 80 })
      .padding({
        left: this.neutralSelection() ? 4 : 0,
        right: this.neutralSelection() ? 4 : 0,
        top: 2,
        bottom: 2
      })
      .borderRadius(this.neutralSelection() ? TAB_BAR_PILL_RADIUS : 0)
      .backgroundColor(!this.isCapsule() && this.neutralSelection() && this.isDirectItemSelected(item) ? this.pillColor() : COLOR_TRANSPARENT)
      .clip(false)
    }
    .justifyContent(FlexAlign.Center)
    .alignItems(HorizontalAlign.Center)
    // Each item gets equal weight to distribute space
    .layoutWeight(1)
    .width(this.isStanding() ? '100%' : undefined)
    .height(this.isStanding() ? undefined : '100%')
    .padding({
      left: this.neutralSelection() ? 0 : 2,
      right: this.neutralSelection() ? 0 : 2,
      top: 0,
      bottom: 0
    })
    .onAreaChange((_: Area, area: Area) => HostOverlays.place(this.chromeSource(), `item-${index}`, (): string => item.text,
      'tab', area, (): void => this.pickItem(item), 'tabBar', (): boolean => this.isDirectItemSelected(item)))
    // A repainted cell leaves too, after its replacement took the name; only a folded one is gone.
    .onDisAppear(() => {
      if (this.stripIndices().indexOf(index) < 0) {
        HostOverlays.forget(this.chromeSource(), `item-${index}`);
      }
    })
    .accessibilityGroup(true)
    .accessibilitySelected(this.isDirectItemSelected(item))
    .accessibilityText(this.spoken(item))
    .opacity(this.isCapsule() && this.pressedSlot === index ? 0.82 : 1)
    .scale({ x: this.pressScale(index), y: this.pressScale(index) })
    .animation({ duration: this.motionDuration(120), curve: Curve.EaseOut })
    .onTouch((event: TouchEvent) => this.pressSlot(index, event))
    .hitTestBehavior(this.covered ? HitTestMode.None : HitTestMode.Default)
    .onClick(() => {
      hilog.info(DOMAIN, TAG, `Tab clicked: ${index}, current: ${this.tabbar.selectedIndex}, appId: ${this.appId}, path: ${item.pagePath}`);

      if (this.moreVisible) {
        this.moreVisible = false;
      }
      // Always trigger callback - let parent decide if action is needed
      if (this.onTabSelected) {
        this.onTabSelected(this.appId, item.index, item);
      }
    })
  }

  /** A tab's icon in `tint`; a load failure drops it for the label alone. */
  @Builder
  buildIcon(item: TabBarItem, index: number, tint: number) {
    if (this.isTemplateTabIcon(item.iconPath)) {
      Image(this.getIconUrl(item))
        .width(TAB_BAR_ITEM_ICON_SIZE)
        .height(TAB_BAR_ITEM_ICON_SIZE)
        .colorFilter(this.iconColorFilter(tint))
        .objectFit(ImageFit.Contain)
        .onError((error: ImageError): void => this.iconFailed(item, index, error))
    } else {
      Image(this.getIconUrl(item))
        .width(TAB_BAR_ITEM_ICON_SIZE)
        .height(TAB_BAR_ITEM_ICON_SIZE)
        .objectFit(ImageFit.Cover)
        .borderRadius(6)
        .onError((error: ImageError): void => this.iconFailed(item, index, error))
    }
  }

  @Builder
  buildBadge(item: TabBarItem) {
    if (item.badge) {
      Text(item.badge)
        .fontSize(TAB_BAR_ITEM_BADGE_FONT_SIZE)
        .maxFontScale(TAB_BAR_BADGE_MAX_SCALE)
        .fontColor(COLOR_WHITE)
        .backgroundColor(COLOR_BADGE_RED)
        .borderRadius(TAB_BAR_BADGE_RADIUS)
        .padding({ left: 5, right: 5, top: 1, bottom: 1 })
        .constraintSize({ minWidth: TAB_BAR_ITEM_BADGE_HEIGHT, minHeight: TAB_BAR_ITEM_BADGE_HEIGHT, maxWidth: TAB_BAR_BADGE_MAX_WIDTH })
        .maxLines(1)
        .textOverflow({ overflow: TextOverflow.Ellipsis })
        .textAlign(TextAlign.Center)
    } else if (item.hasRedDot) {
      Circle()
        .width(TAB_BAR_ITEM_RED_DOT_SIZE)
        .height(TAB_BAR_ITEM_RED_DOT_SIZE)
        .fill(COLOR_RED_DOT)
    }
  }

  @Builder
  private buildCornerBadge(item: TabBarItem, onIcon: boolean) {
    if (item.badge && !this.large) {
      Text(item.badge)
        .fontSize(TAB_BAR_ITEM_BADGE_FONT_SIZE)
        .fontColor(COLOR_WHITE)
        .backgroundColor(COLOR_BADGE_RED)
        .borderRadius(8)
        .padding({ left: 6, right: 6, top: 2, bottom: 2 })
        .height(TAB_BAR_ITEM_BADGE_HEIGHT)
        .maxLines(1)
        .textOverflow({ overflow: TextOverflow.None })
        .textAlign(TextAlign.Center)
        .position(this.badgeAt(onIcon, TAB_BAR_ITEM_BADGE_POSITION_X, TAB_BAR_ITEM_BADGE_POSITION_Y))
        .zIndex(1)
    } else if (item.badge || item.hasRedDot) {
      Stack({ alignContent: Alignment.End }) {
        this.buildBadge(item)
      }
      // Its own width: the icon's box would cut a long badge.
      .width(this.large && item.badge ? TAB_BAR_BADGE_MAX_WIDTH : undefined)
      .direction(Direction.Ltr)
      .hitTestBehavior(HitTestMode.Transparent)
      .position(this.large && (item.badge || !onIcon) ? this.largeBadgeAt(onIcon) :
        this.badgeAt(onIcon, TAB_BAR_ITEM_RED_DOT_POSITION_X, TAB_BAR_ITEM_RED_DOT_POSITION_Y))
      .zIndex(1)
    }
  }

  /** From the icon's or the label's right edge, so that a long badge grows inwards and never leaves the cell. */
  private largeBadgeAt(onIcon: boolean): Edges {
    return onIcon ? { top: -2, right: -10 } : { top: -11, right: -4 };
  }

  private badgeAt(onIcon: boolean, x: number, y: number): Position {
    return onIcon ? { x: x, y: y } : { x: '100%', y: y };
  }

  /** The items with a cell of their own, then "more" for the folded ones. */
  @Builder
  buildCells() {
    ForEach(this.stripIndices(), (index: number) => {
      this.buildTabItem(this.tabbar.items[index], index)
    }, (index: number) => `${this.tabItemKey(this.tabbar.items[index])}|${this.lit(index, this.isDirectItemSelected(this.tabbar.items[index]))}`)
    if (this.overflowStart() >= 0) {
      this.buildMoreItem()
    }
  }

  // The ink is part of the identity: an Image keeps its first colorFilter when only the filter changes.
  private tabItemKey(item: TabBarItem): string {
    return `${item.pagePath}|${item.text}|${this.refreshKey}|${this.themeContent}|${this.normalArgb()}|${this.selectedArgb()}|${this.plateTextArgb}|${this.plateAccentArgb}|${this.tabbar.selectedIndex}`;
  }

  /** First folded item index, or -1 when every item has its own slot. */
  private overflowStart(): number {
    return this.fold >= 0 && this.fold < this.tabbar.items.length ? this.fold : -1;
  }

  /** Item indices that keep a slot of their own in the strip. */
  private stripIndices(): number[] {
    const start: number = this.overflowStart();
    const count: number = start >= 0 ? start : this.tabbar.items.length;
    const indices: number[] = [];
    for (let index = 0; index < count; index++) {
      indices.push(index);
    }
    return indices;
  }

  /** Item indices only the overflow panel can reach. */
  private overflowIndices(): number[] {
    const start: number = this.overflowStart();
    const indices: number[] = [];
    if (start < 0) {
      return indices;
    }
    for (let index = start; index < this.tabbar.items.length; index++) {
      indices.push(index);
    }
    return indices;
  }

  /** The overflow slot stands in for the folded items, selection included. */
  private isDirectItemSelected(item: TabBarItem): boolean {
    return !this.moreVisible && item.index === this.tabbar.selectedIndex;
  }

  private isMoreSelected(): boolean {
    if (this.moreVisible) {
      return true;
    }
    const folded: number[] = this.overflowIndices();
    for (const slot of folded) {
      if (this.tabbar.items[slot].index === this.tabbar.selectedIndex) {
        return true;
      }
    }
    return false;
  }

  /** Folded badges still have to surface, so "more" aggregates them to a dot. */
  private overflowHasNotification(): boolean {
    const indices: number[] = this.overflowIndices();
    for (const index of indices) {
      const item: TabBarItem = this.tabbar.items[index];
      if (item.hasRedDot || (item.badge !== undefined && item.badge !== '')) {
        return true;
      }
    }
    return false;
  }

  @Builder
  buildMoreItem() {
    Column() {
      Column() {
      Stack() {
        if (!this.neutralSelection() && this.isMoreSelected()) {
          Circle()
            .width(TAB_BAR_ITEM_ICON_CONTAINER_SIZE)
            .height(TAB_BAR_ITEM_ICON_CONTAINER_SIZE)
            .fill(this.getSelectedPlateColor())
        }
        Row({ space: TAB_BAR_MORE_DOT_SPACING }) {
          Circle()
            .width(TAB_BAR_MORE_DOT_SIZE)
            .height(TAB_BAR_MORE_DOT_SIZE)
            .fill(this.toResourceColor(this.barItemArgb(this.lit(this.overflowStart(), this.isMoreSelected()))))
          Circle()
            .width(TAB_BAR_MORE_DOT_SIZE)
            .height(TAB_BAR_MORE_DOT_SIZE)
            .fill(this.toResourceColor(this.barItemArgb(this.lit(this.overflowStart(), this.isMoreSelected()))))
          Circle()
            .width(TAB_BAR_MORE_DOT_SIZE)
            .height(TAB_BAR_MORE_DOT_SIZE)
            .fill(this.toResourceColor(this.barItemArgb(this.lit(this.overflowStart(), this.isMoreSelected()))))
        }
        .justifyContent(FlexAlign.Center)
        .alignItems(VerticalAlign.Center)
        .width(TAB_BAR_ITEM_ICON_SIZE)
        .height(TAB_BAR_ITEM_ICON_SIZE)

        if (this.overflowHasNotification()) {
          Circle()
            .width(TAB_BAR_ITEM_RED_DOT_SIZE)
            .height(TAB_BAR_ITEM_RED_DOT_SIZE)
            .fill(COLOR_RED_DOT)
            .position({ x: TAB_BAR_ITEM_RED_DOT_POSITION_X, y: TAB_BAR_ITEM_RED_DOT_POSITION_Y })
            .zIndex(1)
        }
      }
      .width(TAB_BAR_ITEM_ICON_CONTAINER_SIZE)
      .height(this.neutralSelection() ? TAB_BAR_ITEM_ICON_SIZE : TAB_BAR_ITEM_ICON_CONTAINER_SIZE)

      Text(this.getMoreLabel())
        .width('100%')
        .fontSize(this.labelSize())
        .maxFontScale(this.labelMaxScale())
        .fontColor(this.toResourceColor(this.barItemArgb(this.lit(this.overflowStart(), this.isMoreSelected()))))
        .margin({ top: this.neutralSelection() ? TAB_BAR_NEUTRAL_ICON_TEXT_SPACING : TAB_BAR_ITEM_ICON_TEXT_SPACING })
        .textOverflow({ overflow: TextOverflow.Ellipsis })
        .fontWeight(this.barLabelWeight(this.lit(this.overflowStart(), this.isMoreSelected())))
        .maxLines(TAB_BAR_ITEM_TEXT_MAX_LINES)
        .textAlign(TextAlign.Center)
        .textShadow(this.labelShadowed() ? {
          radius: TEXT_SHADOW_RADIUS,
          color: COLOR_TEXT_SHADOW,
          offsetX: TEXT_SHADOW_OFFSET_X,
          offsetY: TEXT_SHADOW_OFFSET_Y
        } : undefined)
      }
      .justifyContent(FlexAlign.Center)
      .alignItems(HorizontalAlign.Center)
      .width('100%')
      .height(this.isStanding() ? '100%' : TAB_BAR_ITEM_CONTENT_HEIGHT)
      .constraintSize({ maxWidth: this.neutralSelection() ? 10000 : 80 })
      .padding({
        left: 0,
        right: 0,
        top: 2,
        bottom: 2
      })
      .borderRadius(this.neutralSelection() ? TAB_BAR_PILL_RADIUS : 0)
      .backgroundColor(!this.isCapsule() && this.neutralSelection() && this.isMoreSelected() ? this.pillColor() : COLOR_TRANSPARENT)
      .clip(false)
    }
    .justifyContent(FlexAlign.Center)
    .alignItems(HorizontalAlign.Center)
    .layoutWeight(1)
    .width(this.isStanding() ? '100%' : undefined)
    .height(this.isStanding() ? undefined : '100%')
    .padding({
      left: this.neutralSelection() ? 0 : 2,
      right: this.neutralSelection() ? 0 : 2,
      top: 0,
      bottom: 0
    })
    .accessibilityGroup(true)
    .accessibilitySelected(this.isMoreSelected())
    .accessibilityText(this.moreDescription())
    .opacity(this.isCapsule() && this.pressedSlot === this.overflowStart() ? 0.82 : 1)
    .scale({ x: this.pressScale(this.overflowStart()), y: this.pressScale(this.overflowStart()) })
    .animation({ duration: this.motionDuration(120), curve: Curve.EaseOut })
    .onTouch((event: TouchEvent) => this.pressSlot(this.overflowStart(), event))
    .hitTestBehavior(this.covered ? HitTestMode.None : HitTestMode.Default)
    .onClick(() => {
      this.moreVisible = !this.moreVisible;
    })
    .onAreaChange((_: Area, area: Area) => HostOverlays.place(this.chromeSource(), 'more', (): string => this.getMoreLabel(),
      'tab', area, (): void => { this.moreVisible = !this.moreVisible; }, 'tabBar', (): boolean => this.isMoreSelected()))
    .onDisAppear(() => HostOverlays.forget(this.chromeSource(), 'more'))
    // A capsule anchors a popover instead.
    .bindSheet(this.moreVisible && !this.isCapsule(), this.buildOverflowSheet(), {
      height: this.getOverflowSheetHeight(),
      width: '100%',
      dragBar: false,
      showClose: false,
      preferType: SheetType.BOTTOM,
      maskColor: COLOR_TRANSPARENT,
      backgroundColor: COLOR_TRANSPARENT,
      onDisappear: (): void => {
        this.moreVisible = false;
      }
    })
  }

  /** Keep the overflow block independent from the transparent strip. */
  @Builder
  buildOverflowSheet() {
    Column() {
      this.buildOverflowPanel()
      Blank()
        .height(TAB_BAR_OVERFLOW_BOTTOM_GAP)
      this.buildOverflowBarHitTargets()
    }
    .width('100%')
    .height(this.getOverflowSheetHeight())
  }

  /** The system sheet consumes bar taps, so mirror only its hit targets. */
  @Builder
  buildOverflowBarHitTargets() {
    Row() {
      ForEach(this.stripIndices(), (index: number) => {
        Blank()
          .layoutWeight(1)
          .height('100%')
          .hitTestBehavior(this.covered ? HitTestMode.None : HitTestMode.Default)
          .onClick(() => {
            this.pickTab(index);
          })
      }, (index: number) => `strip-hit-${index}`)
      Blank()
        .layoutWeight(1)
        .height('100%')
        .hitTestBehavior(this.covered ? HitTestMode.None : HitTestMode.Default)
        .onClick(() => {
          this.moreVisible = false;
        })
    }
    .width('100%')
    .height(this.barHeight())
    .padding(this.getHorizontalPadding())
  }

  /**
   * The folded items as a grid. Rows keep the strip's column count so a short
   * final row stays aligned instead of spreading across the panel.
   */
  @Builder
  buildOverflowPanel() {
    Grid() {
      ForEach(this.overflowIndices(), (index: number) => {
        GridItem() {
          this.buildOverflowCell(this.tabbar.items[index], index)
        }
      }, (index: number) => `overflow-${this.tabItemKey(this.tabbar.items[index])}`)
    }
    .columnsTemplate('1fr 1fr 1fr 1fr 1fr')
    .width(`calc(100% - ${TAB_BAR_OVERFLOW_HORIZONTAL_MARGIN * 2}vp)`)
    .height(this.getOverflowPanelHeight())
    .padding(TAB_BAR_OVERFLOW_PANEL_PADDING)
    .backgroundColor(this.getOverflowPanelColor())
    .borderRadius({
      topLeft: TAB_BAR_OVERFLOW_RADIUS,
      topRight: TAB_BAR_OVERFLOW_RADIUS,
      bottomLeft: TAB_BAR_OVERFLOW_RADIUS,
      bottomRight: TAB_BAR_OVERFLOW_RADIUS
    })
    .shadow({ radius: 12, color: '#29000000', offsetX: 0, offsetY: 4 })
  }

  @Builder
  buildOverflowCell(item: TabBarItem, index: number) {
    Column() {
      Column() {
      Stack() {
        if (item.index === this.tabbar.selectedIndex) {
          Circle()
            .width(TAB_BAR_ITEM_ICON_CONTAINER_SIZE)
            .height(TAB_BAR_ITEM_ICON_CONTAINER_SIZE)
            .fill(this.getSelectedPlateColor())
        }
        if (this.iconShown(item)) {
          this.buildIcon(item, index, item.index === this.tabbar.selectedIndex ? this.selectedArgb() : this.normalArgb())
        } else {
          // The grid cell keeps its label below, so the icon slot takes a monogram.
          Text(this.monogram(item))
            .fontSize(TAB_BAR_MONOGRAM_SIZE)
            .fontWeight(600)
            .fontColor(item.index === this.tabbar.selectedIndex ? this.getSelectedColor() : this.getNormalColor())
        }

        this.buildCornerBadge(item, true)
      }
      .width(TAB_BAR_ITEM_ICON_CONTAINER_SIZE)
      .height(TAB_BAR_ITEM_ICON_CONTAINER_SIZE)

      if (item.text) {
        Text(item.text)
          .width('100%')
          // Match iOS overflow typography. Six-character labels such as
          // "开通续费管理" fit in one five-column cell at 10vp.
          .fontSize(TAB_BAR_ITEM_TEXT_SIZE)
          .fontWeight(FontWeight.Medium)
          .fontColor(item.index === this.tabbar.selectedIndex ? this.getSelectedColor() : this.getNormalColor())
          .margin({ top: TAB_BAR_ITEM_ICON_TEXT_SPACING })
          .maxLines(TAB_BAR_ITEM_TEXT_MAX_LINES)
          .textOverflow({ overflow: TextOverflow.Ellipsis })
          .textAlign(TextAlign.Center)
      }
      }
      .justifyContent(FlexAlign.Center)
      .alignItems(HorizontalAlign.Center)
      // ArkUI otherwise shrink-wraps this Column to the icon's width, and
      // ellipsizes the label even when the grid cell has enough room.
      .width('100%')
      .height(TAB_BAR_ITEM_CONTENT_HEIGHT)
      .padding({
        left: 0,
        right: 0,
        top: 4,
        bottom: 4
      })
      .clip(false)
    }
    .justifyContent(FlexAlign.Center)
    .alignItems(HorizontalAlign.Center)
    .width('100%')
    .height(TAB_BAR_OVERFLOW_CELL_HEIGHT)
    .padding({
      left: 2,
      right: 2,
      top: 0,
      bottom: 0
    })
    .accessibilityGroup(true)
    .accessibilitySelected(item.index === this.tabbar.selectedIndex)
    .accessibilityText(this.spoken(item))
    .hitTestBehavior(this.covered ? HitTestMode.None : HitTestMode.Default)
    .onClick(() => {
      this.pickTab(index);
    })
  }

  /**
   * Fire the tab click before dismissing the overflow sheet. bindSheet tears
   * the builder down as soon as `moreVisible` flips, which otherwise drops
   * the callback — overflow destinations never opened on Harmony.
   */
  private pickTab(index: number): void {
    const item: TabBarItem | undefined = this.tabbar.items[index];
    if (!item) {
      this.moreVisible = false;
      return;
    }
    if (this.onTabSelected) {
      this.onTabSelected(this.appId, item.index, item);
    }
    this.moreVisible = false;
  }

  private getOverflowPanelHeight(): number {
    const rows: number = Math.ceil(this.overflowIndices().length / TAB_BAR_OVERFLOW_COLUMNS);
    return rows * TAB_BAR_OVERFLOW_CELL_HEIGHT + TAB_BAR_OVERFLOW_PANEL_PADDING * 2;
  }

  private getOverflowSheetHeight(): number {
    return this.getOverflowPanelHeight() + TAB_BAR_OVERFLOW_BOTTOM_GAP + this.barHeight();
  }

  /** Host-owned overflow label follows the product display language. */
  private getMoreLabel(): string {
    return localizedString(getContext(this).resourceManager, 'lx_tabbar_more');
  }

  /** Overflow surface colour; keeps the floating block legible. */
  private getOverflowPanelColor(): ResourceColor {
    const background: number = this.backgroundArgb();
    return (background >>> 24) === 0 ? this.pageCanvasColor : this.toResourceColor(background);
  }

  /** SVG is a tinted glyph; raster files keep their own colour. */
  private isTemplateTabIcon(path: string | undefined): boolean {
    if (!path) {
      return true;
    }
    const lower: string = path.toLowerCase();
    return lower.endsWith('.svg') || path.indexOf('SF:') === 0;
  }

  /**
   * Get icon URL with proper file:// prefix for absolute paths
   */
  private getIconUrl(item: TabBarItem): string {
    const iconPath: string | undefined = item.iconPath;

    if (!iconPath) {
      return '';
    }

    // Add file:// prefix for absolute paths
    const fileUrl: string = iconPath.startsWith('/') ? `file://${iconPath}` : iconPath;
    return fileUrl;
  }

  // Tint rendered pixels, preserving stroke-only SVG geometry and alpha.
  private iconColorFilter(color: number): ColorFilter {
    const red: number = ((color >>> 16) & 0xFF) / 255;
    const green: number = ((color >>> 8) & 0xFF) / 255;
    const blue: number = (color & 0xFF) / 255;
    const alpha: number = ((color >>> 24) & 0xFF) / 255;
    return new ColorFilter([
      0, 0, 0, red, 0,
      0, 0, 0, green, 0,
      0, 0, 0, blue, 0,
      0, 0, 0, alpha, 0
    ]);
  }

  private normalArgb(): number {
    return this.themeMuted || (this.tabbar.color ?? 0xFF666666);
  }

  private selectedArgb(): number {
    return this.themeAccent || (this.tabbar.selectedColor ?? 0xFF1677FF);
  }

  /**
   * Items over the page's glass take the theme's text, which the glass is guarded for, and the
   * selected one its accent, as iOS draws them.
   */
  private glassInk(): boolean {
    return this.themeContent !== 0 && this.isTransparent();
  }

  private barItemArgb(selected: boolean): number {
    if (this.glassInk()) {
      return selected ? (this.plateAccentArgb || this.selectedArgb()) : this.themeContent;
    }
    if (this.isCapsule()) {
      return !selected && this.themeContent !== 0 ? this.themeContent : this.plateInkArgb(selected);
    }
    return selected ? this.selectedArgb() : this.normalArgb();
  }

  private labelSize(): number {
    return this.large ? TAB_BAR_LARGE_TEXT_SIZE : TAB_BAR_ITEM_TEXT_SIZE;
  }

  private labelMaxScale(): number {
    return this.large ? TAB_BAR_LARGE_TEXT_MAX_SCALE : TAB_BAR_ITEM_TEXT_MAX_SCALE;
  }

  private barLabelWeight(selected: boolean): FontWeight | number {
    if (this.neutralSelection()) {
      return selected ? 600 : FontWeight.Medium;
    }
    return this.isTransparent() ? FontWeight.Medium : FontWeight.Normal;
  }

  /** Glass bars and the capsule mark selection with a neutral pill, not an accent disc. */
  private neutralSelection(): boolean {
    return this.glassInk() || this.isCapsule();
  }

  private withAlpha(argb: number, alpha: number): number {
    return ((alpha << 24) | (argb & 0xFFFFFF)) >>> 0;
  }

  private plateText(): number {
    return this.plateTextArgb || 0xFF000000;
  }

  /** Ink on a solid plate (a capsule over a WebView page, the popover): `accent` marks selection. */
  private plateInkArgb(selected: boolean): number {
    return selected ? (this.plateAccentArgb || this.selectedArgb()) : this.plateText();
  }

  private pillColor(): ResourceColor {
    if (this.dark) {
      return this.toResourceColor(this.withAlpha(0x000000, PILL_ALPHA_DARK));
    }
    return this.toResourceColor(this.withAlpha(this.barItemArgb(false), PILL_ALPHA_LIGHT));
  }

  private iconShown(item: TabBarItem): boolean {
    return !!item.iconPath && this.failedIcons.indexOf(item.iconPath) < 0;
  }

  private iconFailed(item: TabBarItem, index: number, error: ImageError): void {
    const path: string = item.iconPath ?? '';
    LxLog.w(TAG, `Tab ${index} icon failed to load, showing its label: ${JSON.stringify(error)}, path: ${path}`);
    if (path.length > 0 && this.failedIcons.indexOf(path) < 0) {
      this.failedIcons = this.failedIcons.concat([path]);
    }
  }

  /** A first letter for an item without an icon: its label's, else its page's name's. */
  private monogram(item: TabBarItem): string {
    if (item.text) {
      return item.text.charAt(0).toUpperCase();
    }
    const parts: string[] = (item.pagePath ?? '').split('/').filter((part: string) => part.length > 0);
    let name: string = parts.length > 0 ? parts[parts.length - 1] : '';
    if (name.indexOf('.') >= 0 && parts.length > 1) {
      name = parts[parts.length - 2];
    }
    return name.length > 0 ? name.charAt(0).toUpperCase() : '?';
  }

  /** An opaque bar takes the palette's; a translucent one keeps its plate. */
  private backgroundArgb(): number {
    const bgColor: number = this.tabbar.backgroundColor ?? 0x00000000;
    return this.themeBar !== 0 && ((bgColor >>> 24) & 0xFF) === 0xFF ? this.themeBar : bgColor;
  }

  /** Get normal text/icon color. */
  private getNormalColor(): ResourceColor {
    return this.toResourceColor(this.normalArgb());
  }

  /**
   * Get selected text/icon color
   */
  private getSelectedColor(): ResourceColor {
    return this.toResourceColor(this.selectedArgb());
  }

  /** Selected tint at the same indicator opacity as the other hosts. */
  private getSelectedPlateColor(): ResourceColor {
    const color: number = this.selectedArgb();
    const red: number = (color >>> 16) & 0xFF;
    const green: number = (color >>> 8) & 0xFF;
    const blue: number = color & 0xFF;
    return `rgba(${red}, ${green}, ${blue}, ${TAB_BAR_ACTIVE_INDICATOR_OPACITY})`;
  }

  /**
   * Get background color - immersive (transparent) bars receive the translucent
   * plate (alpha 217) required by the shell spec so scrolled content stays legible.
   */
  private getBackgroundColor(): ResourceColor {
    const bgColor: number = this.backgroundArgb();
    if (((bgColor >>> 24) & 0xFF) === 0) {
      const rgb: number = bgColor & 0x00FFFFFF;
      if (rgb !== 0) {
        return this.toResourceColor((0xD9 << 24) | rgb);
      }
      const labelColor: number = this.themeMuted || (this.tabbar.color ?? 0xFF000000);
      const r: number = (labelColor >>> 16) & 0xFF;
      const g: number = (labelColor >>> 8) & 0xFF;
      const b: number = labelColor & 0xFF;
      const isDark: boolean = (r * 299 + g * 587 + b * 114) / 1000 > 128;
      return this.toResourceColor(isDark ? 0xD91C1C1E : 0xD9FFFFFF);
    }
    return this.toResourceColor(bgColor);
  }

  /**
   * Get border color
   */
  private getBorderColor(): ResourceColor {
    return this.toResourceColor(this.themeLine || (this.tabbar.borderStyle ?? 0xFFF0F0F0));
  }

  /** The strip's height without what it grows by over the gesture zone. */
  private getTabBarSize(): number {
    // Use configured dimension (Rust provides default value, but TypeScript interface might be undefined)
    return this.tabbar.dimension ?? TAB_BAR_HORIZONTAL_HEIGHT;
  }

  /**
   * Check if TabBar is transparent using bit operations
   */
  private isTransparent(): boolean {
    const bgColor: number = this.tabbar.backgroundColor ?? 0x00000000;
    return ((bgColor >>> 24) & 0xFF) === 0;
  }

  /**
   * The inset keeps icons/labels above the home-indicator gesture zone,
   * which eats taps; the strip still covers the zone so nothing leaks
   * through to the WebView. The inset REPLACES the regular bottom padding
   * (rather than adding to it) so the bar grows only by what the gesture
   * zone actually requires.
   */
  private getBottomPadding(): number {
    return tabBarBottomPadding(this.bottomClearance, this.isTransparent());
  }

  private extraBottomHeight(): number {
    return tabBarExtraBottomHeight(this.bottomClearance, this.isTransparent());
  }

  private getHorizontalPadding(): Padding {
    return {
      top: TAB_BAR_PADDING_HORIZONTAL_TOP,
      bottom: this.getBottomPadding(),
      left: TAB_BAR_PADDING_HORIZONTAL_LEFT,
      right: TAB_BAR_PADDING_HORIZONTAL_RIGHT
    };
  }

  /**
   * Convert ARGB color value to ResourceColor
   */
  private toResourceColor(colorValue: number): ResourceColor {
    if (((colorValue >>> 24) & 0xFF) === 0) {
      return COLOR_TRANSPARENT;
    }

    const alpha = (colorValue >>> 24) & 0xFF;
    const red = (colorValue >>> 16) & 0xFF;
    const green = (colorValue >>> 8) & 0xFF;
    const blue = colorValue & 0xFF;

    if (alpha === 255) {
      return `#${red.toString(16).padStart(2, '0')}${green.toString(16).padStart(2, '0')}${blue.toString(16).padStart(2, '0')}`;
    } else {
      return `rgba(${red}, ${green}, ${blue}, ${alpha / 255})`;
    }
  }

  /**
   * Get border for horizontal layout
   */
  private getHorizontalBorder(): BorderOptions {
    return {
      width: { top: this.isTransparent() ? 0 : TAB_BAR_BORDER_WIDTH },
      color: this.getBorderColor()
    };
  }
}
