/**
 * Custom drawable components for LingXia navigation buttons
 */

import { noteCapsuleFrame } from './capsuleGeometry';
import { HostOverlays } from './HostOverlays';
import { localizedString } from '../app/DisplayLanguageResources';

// Capsule button constants
const CAPSULE_BUTTON_TOTAL_WIDTH = 84.5;
// The home glyph is an outline (Android draws the same paths as strokes).
const HOME_ICON_HOUSE = 'M4 12L14 4L24 12V23C24 23.5304 23.7893 24.0391 23.4142 24.4142C23.0391 24.7893 22.5304 25 22 25H6C5.46957 25 4.96086 24.7893 4.58579 24.4142C4.21071 24.0391 4 23.5304 4 23V12Z';
const HOME_ICON_DOOR = 'M10 25V15H18V25';
const HOME_ICON_VIEWBOX = 28;
const HOME_ICON_SIZE = 20;
const HOME_ICON_STROKE = 2;

/** Path commands are in px; scale the 28-unit glyph to the drawn size. */
function scaleSvgPath(commands: string, factor: number): string {
  return commands.replace(/-?\d+(\.\d+)?/g, (value: string) => (parseFloat(value) * factor).toFixed(2));
}
const CAPSULE_BUTTON_HEIGHT = 32;
const CAPSULE_BUTTON_BUTTON_WIDTH = 38;
const CAPSULE_BUTTON_EDGE_PADDING = 4;
const CAPSULE_BUTTON_DIVIDER_WIDTH = 0.5;
const CAPSULE_BUTTON_DIVIDER_HEIGHT = 20;
const CAPSULE_BUTTON_BORDER_RADIUS = 16;
const CAPSULE_BUTTON_BORDER_WIDTH = 0.5;
const CAPSULE_BUTTON_Z_INDEX = 9999;
const CAPSULE_TRAILING_MARGIN = 12;
let capsuleSerial: number = 0;
/** The standalone capsule's shift from the right edge; a translate, so window offsets leave it out. */
const STANDALONE_SHIFT_X = -(CAPSULE_BUTTON_TOTAL_WIDTH + CAPSULE_TRAILING_MARGIN);
/** The standalone capsule and its button row, for the container's bar copy. */
export const CAPSULE_ID = 'lx-capsule';
export const CAPSULE_ROW_ID = 'lx-capsule-row';
// Keep in sync with NavigationBar.NAVIGATION_BAR_CONTENT_HEIGHT.
const NAV_BAR_CONTENT_HEIGHT = 44;

// Capsule centerY matches the navbar title centerY:
// top = statusBar + (navBarContentHeight - capsuleHeight) / 2
export function calculateCapsuleTop(statusBarHeight: number): number {
  return statusBarHeight + (NAV_BAR_CONTENT_HEIGHT - CAPSULE_BUTTON_HEIGHT) / 2;
}

// Common colors
const COLOR_TRANSPARENT = Color.Transparent;

// System constants
const SYSTEM_STATUS_BAR_HEIGHT = 44;

function argbColor(colorValue: number): ResourceColor {
  const alpha = (colorValue >>> 24) & 0xFF;
  const red = (colorValue >>> 16) & 0xFF;
  const green = (colorValue >>> 8) & 0xFF;
  const blue = colorValue & 0xFF;
  if (alpha === 255) {
    return `#${red.toString(16).padStart(2, '0')}${green.toString(16).padStart(2, '0')}${blue.toString(16).padStart(2, '0')}`;
  }
  return `rgba(${red}, ${green}, ${blue}, ${alpha / 255})`;
}


/**
 * Navigation button component
 */
@Component
export struct NavigationButton {
  @Prop isBackButton: boolean = true
  @Prop color: number = 0xFF000000
  /** What the screen reader calls it. */
  @Prop name: string = ''
  onPressed?: () => void
  @State isPressed: boolean = false

  build() {
    Column() {
      if (this.isBackButton) {
        Image($rawfile('icons/icon_back.svg'))
          .width(20)
          .height(20)
          .objectFit(ImageFit.Contain)
          .fillColor(argbColor(this.color))
      } else {
        // fillColor tints by filling, which turns an outline into a solid
        // blob; stroke the outline instead.
        Stack() {
          this.homeIconPath(HOME_ICON_HOUSE)
          this.homeIconPath(HOME_ICON_DOOR)
        }
        .width(HOME_ICON_SIZE)
        .height(HOME_ICON_SIZE)
      }
    }
    .width('100%')
    .height('100%')
    .backgroundColor(Color.Transparent)
    .justifyContent(FlexAlign.Center)
    .alignItems(HorizontalAlign.Center)
    .scale({
      x: this.isPressed ? 0.95 : 1.0,
      y: this.isPressed ? 0.95 : 1.0
    })
    .animation({
      duration: 100,
      curve: Curve.EaseInOut
    })
    .onTouch((event: TouchEvent) => {
      if (event.type === TouchType.Down) {
        this.isPressed = true
      } else if (event.type === TouchType.Up || event.type === TouchType.Cancel) {
        this.isPressed = false
      }
    })
    // Name, role and click on one node: a double tap of the screen reader presses the node it reads.
    .accessibilityGroup(true)
    .accessibilityRole(AccessibilityRoleType.BUTTON)
    .accessibilityText(this.name)
    .onClick(() => {
      if (this.onPressed) {
        this.onPressed()
      }
    })
    .hitTestBehavior(HitTestMode.Block)
  }

  @Builder
  homeIconPath(commands: string) {
    Path()
      .commands(scaleSvgPath(commands, this.getUIContext().vp2px(HOME_ICON_SIZE) / HOME_ICON_VIEWBOX))
      .width(HOME_ICON_SIZE)
      .height(HOME_ICON_SIZE)
      .fill(Color.Transparent)
      .stroke(argbColor(this.color))
      .strokeWidth(HOME_ICON_STROKE * HOME_ICON_SIZE / HOME_ICON_VIEWBOX)
      .strokeLineCap(LineCapStyle.Round)
      .strokeLineJoin(LineJoinStyle.Round)
  }
}

/**
 * Three dots icon component for capsule button
 */
@Component
export struct ThreeDotsIcon {
  @Prop color: number = 0xFF000000

  build() {
    Image($rawfile('icons/icon_capsule_menu.svg'))
      .width(28)
      .height(20)
      .objectFit(ImageFit.Contain)
      .fillColor(argbColor(this.color))
  }
}

/**
 * Close icon component for capsule button
 */
@Component
export struct CloseIcon {
  @Prop color: number = 0xFF000000

  build() {
    // Image.fillColor also fills the SVG's hollow outer circle on Harmony.
    Stack() {
      Circle()
        .width(15)
        .height(15)
        .fill(Color.Transparent)
        .stroke(argbColor(this.color))
        .strokeWidth(1.5)
      Circle()
        .width(4.75)
        .height(4.75)
        .fill(argbColor(this.color))
    }
    .width(28)
    .height(20)
  }
}

/**
 * Capsule button component with more and close buttons
 * Used for non-home apps
 */
@Component
export struct CapsuleButton {
  onMorePressed?: () => void
  onClosePressed?: () => void
  @Prop statusBarHeight: number = SYSTEM_STATUS_BAR_HEIGHT
  @Prop standalone: boolean = false
  @Prop capsuleBackgroundColor: number = 0xFFFFFFFF
  @Prop capsuleForegroundColor: number = 0xFF000000
  @Prop capsuleDividerColor: number = 0xFFD1D1D6
  @Prop capsuleInteractionColor: number = 0xFFE5E5EA
  @State morePressed: boolean = false
  @State closePressed: boolean = false
  /** A modal top layer is open: the page draws this capsule, dimmed, in its bar copy; this one
   *  stays in place, invisible, to take taps. */
  @Prop underTopLayer: boolean = false
  @StorageProp('lxDisplayLanguage') languageRevision: number = 0
  /** Its container is out of sight: automation reads none of its buttons. */
  @Prop @Watch('chromeChanged') hidden: boolean = false
  /** The buttons as automation reads them: `capsule` chrome a window tap presses. */
  private chromeSource: string = ''

  aboutToAppear(): void {
    this.chromeSource = `capsule-${++capsuleSerial}`;
    this.chromeChanged();
  }

  aboutToDisappear(): void {
    HostOverlays.drop(this.chromeSource);
  }

  chromeChanged(): void {
    if (this.hidden) {
      HostOverlays.hide(this.chromeSource);
    } else {
      HostOverlays.show(this.chromeSource);
    }
  }

  /** What to add to a window or global x of this capsule's parts: both leave out the
   *  standalone capsule's translate. Pages and automation read the capsule through it alike. */
  private shiftX(): number {
    return this.standalone ? STANDALONE_SHIFT_X : 0;
  }

  /** Button `id`'s rect in window vp now: an ancestor moving (a sheet rising) sends no area. */
  private measure(id: string): number[] | null {
    try {
      const ui = this.getUIContext();
      const rect = ui.getComponentUtils().getRectangleById(`${this.chromeSource}-${id}`);
      return [ui.px2vp(rect.windowOffset.x) + this.shiftX(), ui.px2vp(rect.windowOffset.y),
        ui.px2vp(rect.size.width), ui.px2vp(rect.size.height)];
    } catch (_) {
      return null;
    }
  }

  private named(name: string): string {
    return localizedString(getContext(this).resourceManager, name);
  }

  private pressMore(): void {
    if (this.onMorePressed) {
      this.onMorePressed()
    }
  }

  private pressClose(): void {
    if (this.onClosePressed) {
      this.onClosePressed()
    }
  }

  build() {
    if (this.standalone) {
      this.buildStandaloneCapsule()
    } else {
      this.buildInlineCapsule()
    }
  }

  @Builder
  buildStandaloneCapsule(): void {
    Stack() {
      Row() {
        this.buildCapsuleRow()
      }
      .id(CAPSULE_ROW_ID)
    }
    .id(CAPSULE_ID)
    .opacity(this.underTopLayer ? 0 : 1)
    .position({ x: '100%', y: calculateCapsuleTop(this.statusBarHeight) })
    .translate({ x: STANDALONE_SHIFT_X, y: 0 })
    .width(CAPSULE_BUTTON_TOTAL_WIDTH)
    .height(CAPSULE_BUTTON_HEIGHT)
    .zIndex(CAPSULE_BUTTON_Z_INDEX)
  }

  @Builder
  buildInlineCapsule(): void {
    Row() {
      Blank()

      this.buildCapsuleRow(calculateCapsuleTop(this.statusBarHeight), CAPSULE_TRAILING_MARGIN)
    }
    .opacity(this.underTopLayer ? 0 : 1)
    .width('100%')
    .height(CAPSULE_BUTTON_HEIGHT) // Just the button height, not including margin
    .backgroundColor(COLOR_TRANSPARENT)
    .zIndex(CAPSULE_BUTTON_Z_INDEX) // High zIndex to ensure it's always on top
    .position({ x: 0, y: 0 }) // Position absolutely
  }

  @Builder
  buildCapsuleRow(marginTop: number = 0, marginRight: number = 0): void {
    Row() {
      Button() {
        ThreeDotsIcon({ color: this.capsuleForegroundColor })
      }
      .width(CAPSULE_BUTTON_BUTTON_WIDTH)
      .height(CAPSULE_BUTTON_HEIGHT)
      .padding(0)
      .backgroundColor(this.morePressed ? argbColor(this.capsuleInteractionColor) : COLOR_TRANSPARENT)
      .onTouch((event: TouchEvent) => {
        this.morePressed = event.type === TouchType.Down
      })
      // Reading the revision has a change of the app's language build the row anew.
      .accessibilityText(this.languageRevision >= 0 ? this.named('lx_capsule_more') : '')
      .onClick(() => this.pressMore())
      .id(`${this.chromeSource}-more`)
      .onAreaChange((_: Area, area: Area) => HostOverlays.place(this.chromeSource, 'more',
        (): string => this.named('lx_capsule_more'), 'button', area,
        (): void => this.pressMore(), 'capsule', () => false, (): number[] | null => this.measure('more')))

      Column()
        .width(CAPSULE_BUTTON_DIVIDER_WIDTH)
        .height(CAPSULE_BUTTON_DIVIDER_HEIGHT)
        .backgroundColor(argbColor(this.capsuleDividerColor))

      Button() {
        CloseIcon({ color: this.capsuleForegroundColor })
      }
      .width(CAPSULE_BUTTON_BUTTON_WIDTH)
      .height(CAPSULE_BUTTON_HEIGHT)
      .padding(0)
      .backgroundColor(this.closePressed ? argbColor(this.capsuleInteractionColor) : COLOR_TRANSPARENT)
      .onTouch((event: TouchEvent) => {
        this.closePressed = event.type === TouchType.Down
      })
      .accessibilityText(this.languageRevision >= 0 ? this.named('lx_common_close') : '')
      .onClick(() => this.pressClose())
      .id(`${this.chromeSource}-close`)
      .onAreaChange((_: Area, area: Area) => HostOverlays.place(this.chromeSource, 'close',
        (): string => this.named('lx_common_close'), 'button', area,
        (): void => this.pressClose(), 'capsule', () => false, (): number[] | null => this.measure('close')))
    }
    .padding({
      left: CAPSULE_BUTTON_EDGE_PADDING,
      right: CAPSULE_BUTTON_EDGE_PADDING
    })
    .backgroundColor(argbColor(this.capsuleBackgroundColor))
    .borderRadius(CAPSULE_BUTTON_BORDER_RADIUS)
    .border({
      width: CAPSULE_BUTTON_BORDER_WIDTH,
      color: argbColor(this.capsuleDividerColor)
    })
    .margin({
      top: marginTop,
      right: marginRight
    })
    .onAreaChange((_, area) => {
      noteCapsuleFrame(
        Number((area.globalPosition?.x as number) ?? 0) + this.shiftX(),
        Number((area.globalPosition?.y as number) ?? 0),
        Number(area.width),
        Number(area.height)
      )
    })
  }
}
