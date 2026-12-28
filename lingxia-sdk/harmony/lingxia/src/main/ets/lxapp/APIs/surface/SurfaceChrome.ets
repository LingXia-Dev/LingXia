import { window } from '@kit.ArkUI';
import { hilog } from '@kit.PerformanceAnalysisKit';
import { Lingxia } from '../../../app/Lingxia';
import { floorColor, hostRole } from '../../HostRole';
import type { SurfaceDimensions, SurfaceLayoutConfig } from './SurfaceModel';

/** The strip above a web document native code owns; the close button's touch area too. */
const DOCUMENT_STRIP_HEIGHT = 48;

/** Native code's document has the strip, so that the close button lies on nothing of the page. */
export function hasDocumentStrip(layout: SurfaceLayoutConfig): boolean {
  return layout.urlCallback;
}

/**
 * Where the document starts in a surface at `surfaceTop`: under the strip, which itself starts
 * under what the status bar and the notch cover down to `safeTop`.
 */
export function documentTopVp(surfaceTop: number, safeTop: number): number {
  return DOCUMENT_STRIP_HEIGHT + Math.max(0, safeTop - surfaceTop);
}

/** Tells where the main window's status bar and notch end, now and after each change; the result ends that. */
export function followSafeTop(context: UIContext, tell: (safeTop: number) => void): () => void {
  try {
    const win: window.Window | undefined = Lingxia.windowStage?.getMainWindowSync();
    if (win === undefined) {
      return () => {};
    }
    const read = (): void => {
      const system = win.getWindowAvoidArea(window.AvoidAreaType.TYPE_SYSTEM);
      const cutout = win.getWindowAvoidArea(window.AvoidAreaType.TYPE_CUTOUT);
      tell(Math.round(context.px2vp(Math.max(system.topRect.height, cutout.topRect.height))));
    };
    const changed = (_options: window.AvoidAreaOptions): void => read();
    read();
    win.on('avoidAreaChange', changed);
    return () => win.off('avoidAreaChange', changed);
  } catch (error) {
    hilog.warn(0x0000, 'LingXia.SurfaceChrome', `safe top unavailable: ${error}`);
    return () => {};
  }
}

/** The card of a float: the floor of what it holds; `revision` is the theme's, for a component to follow. */
export function floatFloor(layout: SurfaceLayoutConfig, dark: boolean, revision: number): ResourceColor {
  return floorColor(layout.appId, layout.id, dark, revision) || (dark ? '#2C2C2E' : '#FFFFFF');
}

/** Drawn above the page. An app sheet has only its top edge exposed. */
export function surfaceLine(dark: boolean, _revision: number, frame?: SurfaceDimensions): BorderOptions {
  const color = hostRole('line-on-overlay', dark) || (dark ? '#3A3A3C' : '#E0E0E0');
  if (!frame) return { width: { top: '1px' }, color };
  return {
    width: {
      left: frame.leftVp > 0 ? '1px' : 0,
      top: frame.topVp > 0 ? '1px' : 0,
      right: frame.leftVp < frame.screenWidthVp - frame.widthVp ? '1px' : 0,
      bottom: frame.topVp < frame.screenHeightVp - frame.heightVp ? '1px' : 0
    },
    color
  };
}

/** Shared close control for in-tree and sub-window surface presentations. */
@Component
export struct SurfaceCloseButton {
  /** Where the document starts, from the surface's top; 0 when the button lies on the page. */
  @Prop documentTop: number = 0;
  @Prop surfaceRightVp: number = 0;
  @Prop surfaceTopVp: number = 0;
  onPressed?: () => void;
  @State private isPressed: boolean = false;

  build() {
    Stack() {
      Stack() {
        Column()
          .width('12vp')
          .height('1.5vp')
          .borderRadius('1vp')
          .backgroundColor('rgba(255,255,255,0.96)')
          .rotate({ angle: 45 })
        Column()
          .width('12vp')
          .height('1.5vp')
          .borderRadius('1vp')
          .backgroundColor('rgba(255,255,255,0.96)')
          .rotate({ angle: -45 })
      }
      .width('28vp')
      .height('28vp')
      .borderRadius('14vp')
      .backgroundColor('rgba(0,0,0,0.72)')
      .scale({ x: this.isPressed ? 0.92 : 1, y: this.isPressed ? 0.92 : 1 })
      .opacity(this.isPressed ? 0.78 : 1)
      .animation({ duration: 100, curve: Curve.EaseInOut })
    }
    .width('48vp')
    .height('48vp')
    .backgroundColor(Color.Transparent)
    .position({
      x: this.surfaceRightVp - (this.documentTop > 0 ? DOCUMENT_STRIP_HEIGHT : 50),
      y: this.surfaceTopVp + (this.documentTop > 0 ? this.documentTop - DOCUMENT_STRIP_HEIGHT : 2)
    })
    .zIndex(3)
    .hitTestBehavior(HitTestMode.Block)
    .onTouch((event: TouchEvent) => {
      if (event.type === TouchType.Down) {
        this.isPressed = true;
      } else if (event.type === TouchType.Up || event.type === TouchType.Cancel) {
        this.isPressed = false;
      }
    })
    .onClick(() => {
      this.isPressed = false;
      if (this.onPressed) {
        this.onPressed();
      }
    })
  }
}
