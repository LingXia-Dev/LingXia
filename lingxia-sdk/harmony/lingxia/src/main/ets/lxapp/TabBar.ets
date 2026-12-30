import { i18n } from '@kit.LocalizationKit';
import { LxAppDevice } from './APIs/LxAppDevice';
import { accessibility } from '@kit.AccessibilityKit';
import { LengthMetrics } from '@kit.ArkUI';
import { hilog } from '@kit.PerformanceAnalysisKit';
import { HostOverlays } from './HostOverlays';
import { LxLog } from '../app/LxLog';
import { TabBarPosition, type TabBarItem, type TabBarState } from 'liblingxia.so';
import { localizedString } from '../app/DisplayLanguageResources';

// TabBar layout constants
const TAB_BAR_HORIZONTAL_HEIGHT = 72;    // Horizontal TabBar default height
const TAB_BAR_VERTICAL_WIDTH = 64;       // Vertical TabBar default width
const TAB_BAR_BORDER_WIDTH = 0.5;        // TabBar border width
const TAB_BAR_ITEM_SPACING = 16;         // TabBar item spacing
const TAB_BAR_ITEM_PADDING = 4;          // TabBar item internal padding

// TabBar padding configuration
const TAB_BAR_PADDING_HORIZONTAL_TOP = 8;
const TAB_BAR_PADDING_HORIZONTAL_BOTTOM = 12;
const TAB_BAR_PADDING_HORIZONTAL_LEFT = 16;
const TAB_BAR_PADDING_HORIZONTAL_RIGHT = 16;
const TAB_BAR_PADDING_VERTICAL_TOP = 20;     // includes status bar space
const TAB_BAR_PADDING_VERTICAL_BOTTOM = 8;
const TAB_BAR_PADDING_VERTICAL_LEFT = 8;
const TAB_BAR_PADDING_VERTICAL_RIGHT = 8;

// TabBar icon and text constants
const TAB_BAR_ITEM_ICON_SIZE = 24;                    // Tab icon size
const TAB_BAR_ITEM_ICON_CONTAINER_SIZE = 32;          // Badge anchor; never constrains label width
const TAB_BAR_ITEM_CONTENT_HEIGHT = 56;
const TAB_BAR_ITEM_TEXT_SIZE_HORIZONTAL = 10;         // Match the iOS compact strip and overflow labels
const TAB_BAR_ITEM_TEXT_SIZE_VERTICAL = 10;           // Tab text font size - vertical layout
const TAB_BAR_ITEM_ICON_TEXT_SPACING = 4;             // Icon to text spacing
const TAB_BAR_NEUTRAL_ICON_TEXT_SPACING = 3;

// Badge configuration
const TAB_BAR_ITEM_BADGE_FONT_SIZE = 10;
const TAB_BAR_ITEM_BADGE_BORDER_RADIUS = 8;
const TAB_BAR_ITEM_BADGE_PADDING = 6;
const TAB_BAR_ITEM_BADGE_HEIGHT = 16;
const TAB_BAR_ITEM_BADGE_VERTICAL_PADDING = 2;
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
const TAB_BAR_ITEM_TEXT_MAX_LINES_VERTICAL = 2;
const TAB_BAR_ITEM_TEXT_MAX_LINES_HORIZONTAL = 1;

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

// System constants
const SYSTEM_SAFE_AREA_BOTTOM = 24;  // Safe area bottom extra spacing
// How far the item content may dip into the home-indicator gesture zone (vp).
// The zone's tap-eating region starts below its top edge, so a small overlap
// is safe and keeps the bar visually snug to the screen bottom.
const TAB_BAR_GESTURE_ZONE_OVERLAP = 6;

/**
 * Bottom padding of a horizontal TabBar. The home-indicator inset keeps
 * icons/labels above the gesture zone (which eats taps) and REPLACES the
 * regular bottom padding rather than adding to it, so the bar grows only by
 * what the gesture zone actually requires.
 */
export function tabBarBottomPadding(bottomInset: number, transparent: boolean): number {
  // The gesture zone only eats taps in its lower part; overlapping it a
  // little keeps the items visually anchored to the bottom.
  const inset = Math.max(0, bottomInset - TAB_BAR_GESTURE_ZONE_OVERLAP);
  if (transparent) {
    return inset;
  }
  return Math.max(TAB_BAR_PADDING_HORIZONTAL_BOTTOM, inset);
}

// A phone's immersive bar: a centred pill of cells, a margin clear of the screen's sides.
export const TAB_BAR_CAPSULE_HEIGHT = 64;
const TAB_BAR_CAPSULE_MIN_CELL = 56;
const TAB_BAR_CAPSULE_MAX_CELL = 96;
export const TAB_BAR_CAPSULE_PADDING = 4;
const TAB_BAR_CAPSULE_SIDE_MARGIN = 16;
// Clearance kept above the capsule, part of the strip the bar stands in.
export const TAB_BAR_CAPSULE_MARGIN = 12;
const TAB_BAR_CAPSULE_LINE_WIDTH = 0.5;
// The selection pill sits inside the capsule's padding, concentric with it.
const TAB_BAR_PILL_HEIGHT = TAB_BAR_CAPSULE_HEIGHT - 2 * TAB_BAR_CAPSULE_PADDING;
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

/** A capsule's gap to the screen's bottom edge: it overlaps the gesture zone, whose lower part alone eats taps. */
export function capsuleBottomGap(bottomInset: number): number {
  return Math.max(TAB_BAR_CAPSULE_MARGIN, bottomInset - TAB_BAR_GESTURE_ZONE_OVERLAP);
}

/** From the capsule's top edge to the screen's bottom edge. */
export function capsuleOcclusion(bottomInset: number): number {
  return TAB_BAR_CAPSULE_HEIGHT + capsuleBottomGap(bottomInset);
}

/**
 * Cell width and first folded item of a capsule on a screen `widthVp` wide. Cells narrower than
 * the minimum fold into "more", which takes the last cell; the shown cells then share the room.
 * `overflowStart` is the runtime's fold, -1 for none.
 */
export function capsuleCells(widthVp: number, items: number, overflowStart: number, textScale: number = 1): number[] {
  const room = widthVp - 2 * TAB_BAR_CAPSULE_SIDE_MARGIN - 2 * TAB_BAR_CAPSULE_PADDING;
  const slots = overflowStart >= 0 && overflowStart < items ? overflowStart + 1 : items;
  const minimum = Math.min(TAB_BAR_CAPSULE_MAX_CELL, TAB_BAR_CAPSULE_MIN_CELL * Math.max(1, textScale));
  const fits = Math.max(2, Math.floor(room / minimum));
  const shown = Math.max(1, Math.min(slots, fits));
  const cell = Math.min(TAB_BAR_CAPSULE_MAX_CELL, Math.max(TAB_BAR_CAPSULE_MIN_CELL, Math.floor(room / shown)));
  return [cell, shown < items ? shown - 1 : -1];
}

/** The capsule's width: its cells, "more" included, and its padding. */
export function capsulePillWidth(widthVp: number, items: number, overflowStart: number, textScale: number = 1): number {
  const layout = capsuleCells(widthVp, items, overflowStart, textScale);
  const slots = layout[1] >= 0 ? layout[1] + 1 : items;
  return slots * layout[0] + 2 * TAB_BAR_CAPSULE_PADDING;
}

/** Height a horizontal TabBar grows beyond its configured dimension. */
export function tabBarExtraBottomHeight(bottomInset: number, transparent: boolean): number {
  const base = transparent ? 0 : TAB_BAR_PADDING_HORIZONTAL_BOTTOM;
  return Math.max(0, tabBarBottomPadding(bottomInset, transparent) - base);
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
  // Bottom system-gesture inset (vp): the home-indicator zone swallows taps,
  // so the strip grows and the items sit above it.
  @Prop bottomInset: number = 0;
  // A GPU page's open dialog lies over the bar: automation no longer reaches it, and its items
  // take no touches, which belong to the page.
  @Prop @Watch('coveredChanged') covered: boolean = false;
  /** A GPU page's palette (ARGB) over the config's: bar (opaque bars only), items, accent, line; 0 keeps the config. */
  @Prop themeBar: number = 0;
  @Prop themeContent: number = 0;
  @Prop themeMuted: number = 0;
  @Prop themeAccent: number = 0;
  @Prop themeLine: number = 0;
  /** Screen width (vp) a phone capsule centres in; 0 keeps the strip. */
  @Prop @Watch('capsuleSizeChanged') capsuleWidth: number = 0;
  /** The keyboard hides a capsule. */
  @Prop @Watch('keyboardChanged') keyboardUp: boolean = false;
  @Prop viewportHeight: number = 0;
  @Prop lensSlot: number = -1;
  onLensTarget?: (slot: number, duration: number) => void;
  @Prop @Watch('capsuleSizeChanged') textScale: number = 1;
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
    hilog.info(DOMAIN, TAG, `TabBar created: ${this.tabbar.items.length} items, vertical: ${this.isVertical()}, transparent: ${this.isTransparent()}, refreshKey: ${this.refreshKey}`);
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

  /** The items as automation reads them: tab chrome a window tap presses. */
  private chromeSource(): string {
    return `tabbar-${this.appId}-${this.refreshKey}`;
  }

  private pickItem(item: TabBarItem): void {
    if (this.onTabSelected) {
      this.onTabSelected(this.appId, item.index, item);
    }
  }

  private reportLens(duration: number): void {
    this.onLensTarget?.(this.isCapsule() ? this.selectedSlot() : -1, this.motionDuration(duration));
  }

  capsuleSizeChanged(): void {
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
  }

  moreChanged(): void {
    this.reportLens(230);
    HostOverlays.refresh();
  }

  coveredChanged(): void {
    if (this.covered) {
      this.finishScrub(false);
      this.moreVisible = false;
      HostOverlays.hide(this.chromeSource());
    } else {
      HostOverlays.show(this.chromeSource());
    }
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
      if (this.isVertical()) {
        this.buildVerticalTabBar();
      } else if (this.isCapsule()) {
        this.buildCapsuleTabBar();
      } else {
        this.buildHorizontalTabBar();
      }
    }
    .key(`tabbar-${this.refreshKey}`)
    .onAppear(() => this.reportLens(230))
    // A capsule's root hugs the capsule, so touches beside it reach the page.
    .width(this.isVertical() ? this.getTabBarSize() : (this.isCapsule() ? this.capsuleRowWidth() : '100%'))
    .height(this.isVertical() ? '100%' : this.horizontalHeight())
  }

  private motionDuration(ms: number): number {
    return this.reducedMotion ? 0 : ms;
  }

  private selectedSlot(): number {
    const fold = this.overflowStart();
    if (fold >= 0 && this.isMoreSelected()) {
      return fold;
    }
    return this.tabbar.items.findIndex((item: TabBarItem) => item.index === this.tabbar.selectedIndex);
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
    const width = this.capsuleRowWidth();
    const cell = this.capsuleLayout()[0];
    if (cell <= 0) {
      return;
    }
    const x = i18n.isRTL(i18n.System.getSystemLanguage()) ? width - point.localX : point.localX;
    const fold = this.overflowStart();
    const last = fold < 0 ? this.tabbar.items.length - 1 : fold;
    const pos = Math.max(0, Math.min(last, (x - TAB_BAR_CAPSULE_PADDING) / cell - 0.5));
    const slot = Math.round(pos);
    if (this.preview >= 0 && this.preview !== slot) {
      LxAppDevice.haptics('selection');
    }
    this.preview = x >= -12 && x <= width + 12 && point.localY >= -12 &&
      point.localY <= TAB_BAR_CAPSULE_HEIGHT + 12 ? slot : -1;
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
            .width(this.capsuleLayout()[0])
            .height(TAB_BAR_PILL_HEIGHT)
            .borderRadius(TAB_BAR_PILL_RADIUS)
            .backgroundColor(this.pillColor())
            .border({ width: '1px', color: '#2EFFFFFF' })
            .position({ start: LengthMetrics.vp(TAB_BAR_CAPSULE_PADDING + (this.lensSlot < 0 ? this.selectedSlot() : this.lensSlot) * this.capsuleLayout()[0]),
              top: LengthMetrics.vp(TAB_BAR_CAPSULE_PADDING) })
            .hitTestBehavior(HitTestMode.None)
            .accessibilityLevel('no')
        }
        Row() {
          this.buildCenteredHorizontalLayout()
        }
        .width(this.capsuleRowWidth() - 2 * TAB_BAR_CAPSULE_PADDING)
        .height(TAB_BAR_PILL_HEIGHT)
      }
      .width(this.capsuleRowWidth())
      .height(TAB_BAR_CAPSULE_HEIGHT)
      .borderRadius(TAB_BAR_CAPSULE_HEIGHT / 2)
      // Over a GPU page the page draws the plate itself, blurred, in this shape.
      .backgroundColor(this.glassInk() ?
        (this.awaitingFrame ? (this.themeBar | 0xFF000000) >>> 0 : COLOR_TRANSPARENT) : this.plateColor)
      .border(this.glassInk() ? { width: 0 } : { width: TAB_BAR_CAPSULE_LINE_WIDTH, color: this.edgeColor })
      .shadow(this.glassInk() ? { radius: 0, color: COLOR_TRANSPARENT } :
        { radius: 16, color: '#1A000000', offsetX: 0, offsetY: 4 })
      .priorityGesture(PanGesture({ direction: PanDirection.Horizontal, fingers: 1, distance: 8 })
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
        placement: Placement.TopRight,
        enableArrow: false,
        targetSpace: MORE_POPOVER_GAP,
        popupColor: this.plateColor,
        backgroundBlurStyle: BlurStyle.NONE,
        radius: MORE_POPOVER_RADIUS,
        width: this.capsuleRowWidth(),
        shadow: { radius: 16, color: '#1A000000', offsetX: 0, offsetY: 4 },
        onStateChange: (event: PopupStateChangeParam): void => {
          if (!event.isVisible) {
            this.moreVisible = false;
          }
        }
      })
    }
    .width('100%')
    .height(this.horizontalHeight())
    .padding({ top: TAB_BAR_CAPSULE_MARGIN })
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
      this.viewportHeight - this.horizontalHeight() - MORE_POPOVER_GAP - 48) })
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
        .maxFontScale(1.6)
        .fontWeight(item.index === this.tabbar.selectedIndex ? 600 : FontWeight.Medium)
        .fontColor(this.toResourceColor(this.plateInkArgb(item.index === this.tabbar.selectedIndex)))
        .maxLines(1)
        .textOverflow({ overflow: TextOverflow.Ellipsis })
      if (item.badge) {
        Text(item.badge)
          .fontSize(TAB_BAR_ITEM_BADGE_FONT_SIZE)
          .fontColor(COLOR_WHITE)
          .backgroundColor(COLOR_BADGE_RED)
          .borderRadius(TAB_BAR_ITEM_BADGE_BORDER_RADIUS)
          .padding({ left: TAB_BAR_ITEM_BADGE_PADDING, right: TAB_BAR_ITEM_BADGE_PADDING })
          .height(TAB_BAR_ITEM_BADGE_HEIGHT)
          .maxLines(1)
      } else if (item.hasRedDot) {
        Circle()
          .width(TAB_BAR_ITEM_RED_DOT_SIZE)
          .height(TAB_BAR_ITEM_RED_DOT_SIZE)
          .fill(COLOR_RED_DOT)
      }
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
    return this.capsuleWidth > 0 && !this.isVertical();
  }

  /** [cell width, first folded item] of the capsule. */
  private capsuleLayout(): number[] {
    return capsuleCells(this.capsuleWidth, this.tabbar.items.length, this.tabbar.overflowStartIndex ?? -1, this.textScale);
  }

  private capsuleRowWidth(): number {
    return capsulePillWidth(this.capsuleWidth, this.tabbar.items.length, this.tabbar.overflowStartIndex ?? -1, this.textScale);
  }

  /** A horizontal bar's whole height, the system area below it included. */
  private horizontalHeight(): number {
    return this.isCapsule()
      ? TAB_BAR_CAPSULE_MARGIN + capsuleOcclusion(this.bottomInset)
      : this.getTabBarSize() + this.extraBottomHeight();
  }

  @Builder
  private buildVerticalTabBar() {
    Column() {
      this.buildCenteredVerticalLayout()
    }
    .width(this.getTabBarSize())
    .height('100%')
    .backgroundColor(this.getBackgroundColor())
    .justifyContent(FlexAlign.SpaceEvenly)
    .alignItems(HorizontalAlign.Center)
    .padding({
      top: TAB_BAR_PADDING_VERTICAL_TOP,
      bottom: TAB_BAR_PADDING_VERTICAL_BOTTOM + this.bottomInset,
      left: TAB_BAR_PADDING_VERTICAL_LEFT,
      right: TAB_BAR_PADDING_VERTICAL_RIGHT
    })
      .border(this.getVerticalBorder())
      .linearGradient(this.getVerticalGradient())
  }

  @Builder
  private buildHorizontalTabBar() {
    Row() {
      this.buildCenteredHorizontalLayout()
    }
    .width('100%')
    .height(this.getTabBarSize() + this.extraBottomHeight())
    .backgroundColor(this.getBackgroundColor())
    .justifyContent(FlexAlign.SpaceEvenly)
    .alignItems(VerticalAlign.Center)
    .padding(this.getHorizontalPadding())
      .border(this.getHorizontalBorder())
      .linearGradient(this.getHorizontalGradient())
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
            this.buildBadge(item, true)
          }
          .width(TAB_BAR_ITEM_ICON_CONTAINER_SIZE)
          .height(this.neutralSelection() ? TAB_BAR_ITEM_ICON_SIZE : TAB_BAR_ITEM_ICON_CONTAINER_SIZE)

          if (item.text) {
            Text(item.text)
              .width('100%')
              .fontSize(this.isVertical() ? TAB_BAR_ITEM_TEXT_SIZE_VERTICAL : TAB_BAR_ITEM_TEXT_SIZE_HORIZONTAL)
              .maxFontScale(1.6)
              .fontColor(this.toResourceColor(this.barItemArgb(this.lit(index, this.isDirectItemSelected(item)))))
              .margin({ top: this.neutralSelection() ? TAB_BAR_NEUTRAL_ICON_TEXT_SPACING : TAB_BAR_ITEM_ICON_TEXT_SPACING })
              .fontWeight(this.barLabelWeight(this.lit(index, this.isDirectItemSelected(item))))
              .maxLines(this.isVertical() ? TAB_BAR_ITEM_TEXT_MAX_LINES_VERTICAL : TAB_BAR_ITEM_TEXT_MAX_LINES_HORIZONTAL)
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
              .maxFontScale(1.6)
              .fontColor(this.toResourceColor(this.barItemArgb(this.lit(index, this.isDirectItemSelected(item)))))
              .fontWeight(item.text ? this.barLabelWeight(this.lit(index, this.isDirectItemSelected(item))) : 600)
              .maxLines(1)
              .textOverflow({ overflow: TextOverflow.Ellipsis })
              .textAlign(TextAlign.Center)
            this.buildBadge(item, false)
          }
          .constraintSize({ maxWidth: '100%' })
        }
      }
      .justifyContent(FlexAlign.Center)
      .alignItems(HorizontalAlign.Center)
      .width('100%')
      .height(this.isVertical() ? undefined : TAB_BAR_ITEM_CONTENT_HEIGHT)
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
    .width(this.isVertical() ? '100%' : undefined)
    .height(this.isVertical() ? undefined : '100%')
    .padding({
      left: this.neutralSelection() ? 0 : 2,
      right: this.neutralSelection() ? 0 : 2,
      top: 0,
      bottom: 0
    })
    .onAreaChange((_: Area, area: Area) => HostOverlays.place(this.chromeSource(), `item-${index}`, (): string => item.text,
      'tab', area, (): void => this.pickItem(item), 'tabBar', (): boolean => this.isDirectItemSelected(item)))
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

  /** Badge text or a red dot, at the icon slot's corner or (`onIcon` false) the label's. */
  @Builder
  buildBadge(item: TabBarItem, onIcon: boolean) {
    if (item.badge) {
      Text(item.badge)
        .fontSize(TAB_BAR_ITEM_BADGE_FONT_SIZE)
        .fontColor(COLOR_WHITE)
        .backgroundColor(COLOR_BADGE_RED)
        .borderRadius(TAB_BAR_ITEM_BADGE_BORDER_RADIUS)
        .padding({
          left: TAB_BAR_ITEM_BADGE_PADDING,
          right: TAB_BAR_ITEM_BADGE_PADDING,
          top: TAB_BAR_ITEM_BADGE_VERTICAL_PADDING,
          bottom: TAB_BAR_ITEM_BADGE_VERTICAL_PADDING
        })
        .maxLines(1)
        .textOverflow({ overflow: TextOverflow.None })
        .textAlign(TextAlign.Center)
        .position(this.badgeAt(onIcon, TAB_BAR_ITEM_BADGE_POSITION_X, TAB_BAR_ITEM_BADGE_POSITION_Y))
        .zIndex(1)
        .height(TAB_BAR_ITEM_BADGE_HEIGHT)
    } else if (item.hasRedDot) {
      Circle()
        .width(TAB_BAR_ITEM_RED_DOT_SIZE)
        .height(TAB_BAR_ITEM_RED_DOT_SIZE)
        .fill(COLOR_RED_DOT)
        .position(this.badgeAt(onIcon, TAB_BAR_ITEM_RED_DOT_POSITION_X, TAB_BAR_ITEM_RED_DOT_POSITION_Y))
        .zIndex(1)
    }
  }

  private badgeAt(onIcon: boolean, x: number, y: number): Position {
    return onIcon ? { x: x, y: y } : { x: '100%', y: y };
  }

  /**
   * Build centered vertical layout (original behavior)
   */
  @Builder
  buildCenteredVerticalLayout() {
    ForEach(this.tabbar.items, (item: TabBarItem, index: number) => {
      this.buildTabItem(item, index)
    }, (item: TabBarItem) => this.tabItemKey(item))
  }

  /**
   * Build centered horizontal layout. Rust caps how many items a compact strip
   * shows; past that the last slot becomes the overflow affordance.
   */
  @Builder
  buildCenteredHorizontalLayout() {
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
    const start: number = this.isCapsule() ? this.capsuleLayout()[1] : (this.tabbar.overflowStartIndex ?? -1);
    return start >= 0 && start < this.tabbar.items.length ? start : -1;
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
        .fontSize(TAB_BAR_ITEM_TEXT_SIZE_HORIZONTAL)
        .maxFontScale(1.6)
        .fontColor(this.toResourceColor(this.barItemArgb(this.lit(this.overflowStart(), this.isMoreSelected()))))
        .margin({ top: this.neutralSelection() ? TAB_BAR_NEUTRAL_ICON_TEXT_SPACING : TAB_BAR_ITEM_ICON_TEXT_SPACING })
        .textOverflow({ overflow: TextOverflow.Ellipsis })
        .fontWeight(this.barLabelWeight(this.lit(this.overflowStart(), this.isMoreSelected())))
        .maxLines(TAB_BAR_ITEM_TEXT_MAX_LINES_HORIZONTAL)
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
      .height(TAB_BAR_ITEM_CONTENT_HEIGHT)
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
    .height('100%')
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
    .width(this.isCapsule() ? this.capsuleRowWidth() : '100%')
    .height(this.isCapsule() ? TAB_BAR_CAPSULE_HEIGHT : this.getTabBarSize() + this.extraBottomHeight())
    .padding(this.isCapsule() ? { left: TAB_BAR_CAPSULE_PADDING, right: TAB_BAR_CAPSULE_PADDING } :
      this.getHorizontalPadding())
    .margin({ top: this.isCapsule() ? TAB_BAR_CAPSULE_MARGIN : 0,
      bottom: this.isCapsule() ? capsuleBottomGap(this.bottomInset) : 0 })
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

        if (item.badge) {
          Text(item.badge)
            .fontSize(TAB_BAR_ITEM_BADGE_FONT_SIZE)
            .fontColor(COLOR_WHITE)
            .backgroundColor(COLOR_BADGE_RED)
            .borderRadius(TAB_BAR_ITEM_BADGE_BORDER_RADIUS)
            .padding({
              left: TAB_BAR_ITEM_BADGE_PADDING,
              right: TAB_BAR_ITEM_BADGE_PADDING,
              top: TAB_BAR_ITEM_BADGE_VERTICAL_PADDING,
              bottom: TAB_BAR_ITEM_BADGE_VERTICAL_PADDING
            })
            .maxLines(1)
            .textAlign(TextAlign.Center)
            .position({ x: TAB_BAR_ITEM_BADGE_POSITION_X, y: TAB_BAR_ITEM_BADGE_POSITION_Y })
            .zIndex(1)
            .height(TAB_BAR_ITEM_BADGE_HEIGHT)
        } else if (item.hasRedDot) {
          Circle()
            .width(TAB_BAR_ITEM_RED_DOT_SIZE)
            .height(TAB_BAR_ITEM_RED_DOT_SIZE)
            .fill(COLOR_RED_DOT)
            .position({ x: TAB_BAR_ITEM_RED_DOT_POSITION_X, y: TAB_BAR_ITEM_RED_DOT_POSITION_Y })
            .zIndex(1)
        }
      }
      .width(TAB_BAR_ITEM_ICON_CONTAINER_SIZE)
      .height(TAB_BAR_ITEM_ICON_CONTAINER_SIZE)

      if (item.text) {
        Text(item.text)
          .width('100%')
          // Match iOS overflow typography. Six-character labels such as
          // "开通续费管理" fit in one five-column cell at 10vp.
          .fontSize(TAB_BAR_ITEM_TEXT_SIZE_VERTICAL)
          .fontWeight(FontWeight.Medium)
          .fontColor(item.index === this.tabbar.selectedIndex ? this.getSelectedColor() : this.getNormalColor())
          .margin({ top: TAB_BAR_ITEM_ICON_TEXT_SPACING })
          .maxLines(TAB_BAR_ITEM_TEXT_MAX_LINES_HORIZONTAL)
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
    return this.getOverflowPanelHeight() + TAB_BAR_OVERFLOW_BOTTOM_GAP + this.horizontalHeight();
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
    return this.themeContent !== 0 && this.isTransparent() && !this.isVertical();
  }

  private barItemArgb(selected: boolean): number {
    if (this.glassInk()) {
      return selected ? (this.plateAccentArgb || this.selectedArgb()) : this.themeContent;
    }
    if (this.isCapsule()) {
      return this.plateInkArgb(selected);
    }
    return selected ? this.selectedArgb() : this.normalArgb();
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
    return this.toResourceColor(this.withAlpha(this.glassInk() ? this.themeContent : this.plateText(), PILL_ALPHA_LIGHT));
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

  /**
   * Get TabBar size (height for horizontal, width for vertical)
   */
  private getTabBarSize(): number {
    // Use configured dimension (Rust provides default value, but TypeScript interface might be undefined)
    return this.tabbar.dimension ?? (this.isVertical() ? TAB_BAR_VERTICAL_WIDTH : TAB_BAR_HORIZONTAL_HEIGHT);
  }

  /**
   * Check if TabBar is vertical layout (left/right position)
   */
  private isVertical(): boolean {
    return this.tabbar.position === TabBarPosition.Left || this.tabbar.position === TabBarPosition.Right;
  }

  /**
   * Check if TabBar is transparent using bit operations
   */
  private isTransparent(): boolean {
    const bgColor: number = this.tabbar.backgroundColor ?? 0x00000000;
    return ((bgColor >>> 24) & 0xFF) === 0;
  }

  /**
   * Get padding for horizontal layout
   */
  /**
   * The inset keeps icons/labels above the home-indicator gesture zone,
   * which eats taps; the strip still covers the zone so nothing leaks
   * through to the WebView. The inset REPLACES the regular bottom padding
   * (rather than adding to it) so the bar grows only by what the gesture
   * zone actually requires.
   */
  private getBottomPadding(): number {
    return tabBarBottomPadding(this.bottomInset, this.isTransparent());
  }

  private extraBottomHeight(): number {
    return tabBarExtraBottomHeight(this.bottomInset, this.isTransparent());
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

  /**
   * Get border for vertical layout
   */
  private getVerticalBorder(): BorderOptions {
    const position: number = this.tabbar.position;
    if (position === TabBarPosition.Left) {
      return {
        width: { right: this.isTransparent() ? 0 : TAB_BAR_BORDER_WIDTH },
        color: this.getBorderColor()
      };
    } else if (position === TabBarPosition.Right) {
      return {
        width: { left: this.isTransparent() ? 0 : TAB_BAR_BORDER_WIDTH },
        color: this.getBorderColor()
      };
    }
    return {};
  }

  /**
   * Get gradient for horizontal layout
   */
  private getHorizontalGradient(): LinearGradient | undefined {
    if (!this.isTransparent()) return undefined;

    return undefined;
  }

  /**
   * Get gradient for vertical layout
   */
  private getVerticalGradient(): LinearGradient | undefined {
    if (!this.isTransparent()) return undefined;

    return undefined;
  }
}
