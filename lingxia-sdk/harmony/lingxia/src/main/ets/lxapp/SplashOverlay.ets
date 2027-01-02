import { common } from '@kit.AbilityKit';
import { image } from '@kit.ImageKit';
import deviceInfo from '@ohos.deviceInfo';
import { chooseLaunchFace, LaunchFace } from './LaunchFace';

/** One picture of the launch, and the size it is drawn at; a width of zero fills the window. */
export class LaunchPicture {
  readonly pixels: image.PixelMap;
  readonly width: number;
  readonly height: number;
  readonly radius: number;

  constructor(pixels: image.PixelMap, width: number = 0, height: number = 0, radius: number = 0) {
    this.pixels = pixels;
    this.width = width;
    this.height = height;
    this.radius = radius;
  }
}

const COVER: string = 'lingxia_splash';
const LANDSCAPE: string = 'lingxia_splash_landscape';
const MARK: string = 'lingxia_splash_mark';
/** The app icon as the project's start window has it. */
const APP_ICON: string = 'startIcon';
/** As on Android and iOS: the app icon's side and corner, and three pixels to a vp for a mark. */
const APP_ICON_VP: number = 96;
const APP_ICON_RADIUS_VP: number = 21;
const MARK_PX_PER_VP: number = 3;

/**
 * Runtime half of the launch screen: resource loading and process-wide state
 * for the splash layer LxAppContainer renders over the home app until its
 * page first renders (or a timeout). Everything decodes synchronously — the
 * layer must be complete in the container's very first frame, because that
 * frame is what the OS start window's exit reveals.
 *
 * Resources are looked up by the names the CLI generates
 * (`lingxia_splash_background` color, `lingxia_splash` and
 * `lingxia_splash_landscape` art, `lingxia_splash_mark` icon).
 */
export class SplashResources {
  public static shownThisProcess: boolean = false;
  public static homeReadySeen: boolean = false;
  private static sources: Map<string, image.ImageSource | null> = new Map();

  public static resolveBackground(context: common.UIAbilityContext): number | null {
    try {
      return context.resourceManager.getColorByNameSync('lingxia_splash_background');
    } catch (_error) {
      return null;
    }
  }

  /** The face of a window this large, in px with `scale` of them to a vp. */
  public static faceFor(context: common.UIAbilityContext, width: number, height: number, scale: number): LaunchFace | null {
    try {
      const cover: image.Size | undefined = SplashResources.open(context, COVER)?.getImageInfoSync().size;
      return chooseLaunchFace(deviceInfo.deviceType, width, height, scale, cover?.width ?? 0, cover?.height ?? 0,
        SplashResources.open(context, LANDSCAPE) !== null);
    } catch (_error) {
      return null;
    }
  }

  public static load(context: common.UIAbilityContext, face: LaunchFace,
    px2vp: (px: number) => number): LaunchPicture | null {
    if (face !== LaunchFace.ICON) {
      const art = SplashResources.decode(context, face === LaunchFace.IMAGE ? COVER : LANDSCAPE);
      return art ? new LaunchPicture(art) : null;
    }
    const mark = SplashResources.decode(context, MARK);
    const icon = mark ?? SplashResources.decode(context, APP_ICON);
    if (!icon) {
      return null;
    }
    const size = icon.getImageInfoSync().size;
    if (SplashResources.open(context, COVER) === null && SplashResources.open(context, LANDSCAPE) === null) {
      // Without art the start window draws this icon, at its own pixels.
      return new LaunchPicture(icon, px2vp(size.width), px2vp(size.height));
    }
    return mark
      ? new LaunchPicture(icon, size.width / MARK_PX_PER_VP, size.height / MARK_PX_PER_VP)
      : new LaunchPicture(icon, APP_ICON_VP, APP_ICON_VP, APP_ICON_RADIUS_VP);
  }

  /** Once the launch layer is gone. */
  public static release(): void {
    SplashResources.sources.clear();
  }

  private static open(context: common.UIAbilityContext, name: string): image.ImageSource | null {
    const known = SplashResources.sources.get(name);
    if (known !== undefined) {
      return known;
    }
    let source: image.ImageSource | null = null;
    try {
      const data = context.resourceManager.getMediaByNameSync(name);
      const buffer = data.buffer.slice(data.byteOffset, data.byteOffset + data.byteLength);
      source = image.createImageSource(buffer as ArrayBuffer) ?? null;
    } catch (_error) {
      // not configured
    }
    SplashResources.sources.set(name, source);
    return source;
  }

  private static decode(context: common.UIAbilityContext, name: string): image.PixelMap | null {
    try {
      return SplashResources.open(context, name)?.createPixelMapSync() ?? null;
    } catch (_error) {
      return null;
    }
  }

  /** A cover the host's splash hook picked at runtime — a plain file path. */
  public static loadImageFile(path: string): image.PixelMap | null {
    try {
      const source = image.createImageSource(path);
      if (source) {
        return source.createPixelMapSync();
      }
    } catch (_error) {
      // unreadable cover file; fall back to the default launch
    }
    return null;
  }
}
