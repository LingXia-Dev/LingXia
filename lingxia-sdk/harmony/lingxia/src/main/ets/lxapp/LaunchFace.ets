/** What the launch shows in one window. */
export enum LaunchFace {
  IMAGE = 'image',
  LANDSCAPE = 'landscape',
  /** The ground with the centred icon. */
  ICON = 'icon'
}

/** The share of an image, in tenths, that filling the window must leave in sight, unless it is an upright phone's. */
const MIN_VISIBLE_TENTHS: number = 7;
const WIDE_VP: number = 600;

/** Elsewhere than on a tablet the start window has already drawn the image, and the cover keeps it. */
export function chooseLaunchFace(deviceType: string, width: number, height: number, scale: number,
  imageWidth: number, imageHeight: number, hasLandscape: boolean): LaunchFace | null {
  const hasImage = imageWidth > 0 && imageHeight > 0;
  if (deviceType !== 'tablet' && hasImage) {
    return LaunchFace.IMAGE;
  }
  if (width <= 0 || height <= 0) {
    return null;
  }
  if (hasLandscape && width > height) {
    return LaunchFace.LANDSCAPE;
  }
  if (!hasImage) {
    return LaunchFace.ICON;
  }
  if (width <= height && width / scale < WIDE_VP) {
    return LaunchFace.IMAGE;
  }
  // Whole numbers, so that exactly 70 % counts on every platform.
  const a: number = width * imageHeight;
  const b: number = height * imageWidth;
  return 10 * Math.min(a, b) >= MIN_VISIBLE_TENTHS * Math.max(a, b) ? LaunchFace.IMAGE : LaunchFace.ICON;
}
