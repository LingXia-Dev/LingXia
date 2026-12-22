// Generated from contracts/view/schema.json; do not edit.
// The View's canvas and color types, so a draw function typed against either runs in both.
/** A theme color role; it resolves per appearance, so `dark:` is never needed on one. */
export type ColorRole = "canvas" | "surface" | "surface-raised" | "surface-sunken" | "line" | "text" | "text-muted" | "text-faint" | "accent" | "on-accent" | "accent-soft" | "on-accent-soft" | "danger" | "on-danger" | "danger-soft" | "success" | "on-success" | "success-soft" | "warning" | "on-warning" | "warning-soft" | "focus" | "scrim" | "chart-1" | "chart-2" | "chart-3" | "chart-4" | "chart-5" | "line-strong" | "selection" | "shadow" | "media" | "on-media" | "surface-overlay" | "knob" | "success-mark" | "warning-mark" | "danger-mark" | "media-canvas" | "info" | "on-info" | "info-soft" | "info-mark" | "hue-1" | "hue-2" | "hue-3" | "hue-4" | "hue-5" | "hue-6" | "hue-7" | "hue-8" | "hue-1-soft" | "hue-2-soft" | "hue-3-soft" | "hue-4-soft" | "hue-5-soft" | "hue-6-soft" | "hue-7-soft" | "hue-8-soft" | "chart-6" | "chart-7" | "chart-8" | "accent-solid" | "on-accent-solid" | "danger-solid" | "on-danger-solid" | "accent-solid-hover" | "accent-solid-pressed" | "danger-solid-hover" | "danger-solid-pressed" | "neutral-soft";
/** A color the app's theme names, optionally at an alpha percent (`'app.trend-up'`, `'app.trend-up/40'`). */
export type AppColor = `app.${string}`;
/** A CSS named color; any case is taken. */
export type NamedColor = "aliceblue" | "antiquewhite" | "aqua" | "aquamarine" | "azure" | "beige" | "bisque" | "black" | "blanchedalmond" | "blue" | "blueviolet" | "brown" | "burlywood" | "cadetblue" | "chartreuse" | "chocolate" | "coral" | "cornflowerblue" | "cornsilk" | "crimson" | "cyan" | "darkblue" | "darkcyan" | "darkgoldenrod" | "darkgray" | "darkgreen" | "darkgrey" | "darkkhaki" | "darkmagenta" | "darkolivegreen" | "darkorange" | "darkorchid" | "darkred" | "darksalmon" | "darkseagreen" | "darkslateblue" | "darkslategray" | "darkslategrey" | "darkturquoise" | "darkviolet" | "deeppink" | "deepskyblue" | "dimgray" | "dimgrey" | "dodgerblue" | "firebrick" | "floralwhite" | "forestgreen" | "fuchsia" | "gainsboro" | "ghostwhite" | "gold" | "goldenrod" | "gray" | "green" | "greenyellow" | "grey" | "honeydew" | "hotpink" | "indianred" | "indigo" | "ivory" | "khaki" | "lavender" | "lavenderblush" | "lawngreen" | "lemonchiffon" | "lightblue" | "lightcoral" | "lightcyan" | "lightgoldenrodyellow" | "lightgray" | "lightgreen" | "lightgrey" | "lightpink" | "lightsalmon" | "lightseagreen" | "lightskyblue" | "lightslategray" | "lightslategrey" | "lightsteelblue" | "lightyellow" | "lime" | "limegreen" | "linen" | "magenta" | "maroon" | "mediumaquamarine" | "mediumblue" | "mediumorchid" | "mediumpurple" | "mediumseagreen" | "mediumslateblue" | "mediumspringgreen" | "mediumturquoise" | "mediumvioletred" | "midnightblue" | "mintcream" | "mistyrose" | "moccasin" | "navajowhite" | "navy" | "oldlace" | "olive" | "olivedrab" | "orange" | "orangered" | "orchid" | "palegoldenrod" | "palegreen" | "paleturquoise" | "palevioletred" | "papayawhip" | "peachpuff" | "peru" | "pink" | "plum" | "powderblue" | "purple" | "rebeccapurple" | "red" | "rosybrown" | "royalblue" | "saddlebrown" | "salmon" | "sandybrown" | "seagreen" | "seashell" | "sienna" | "silver" | "skyblue" | "slateblue" | "slategray" | "slategrey" | "snow" | "springgreen" | "steelblue" | "tan" | "teal" | "thistle" | "tomato" | "turquoise" | "violet" | "wheat" | "white" | "whitesmoke" | "yellow" | "yellowgreen";
/** A CSS system color; each is a theme role (`Canvas` is `canvas`), so it follows light and dark. */
export type SystemColor = "Canvas" | "CanvasText" | "AccentColor" | "AccentColorText" | "Field" | "FieldText" | "GrayText" | "Highlight" | "HighlightText" | "LinkText" | "VisitedText" | "ActiveText" | "Mark" | "MarkText" | "ButtonFace" | "ButtonText" | "ButtonBorder" | "SelectedItem" | "SelectedItemText";
/**
 * Any CSS color: hex (3, 4, 6 or 8 digits), a named or system color, `transparent`,
 * `currentColor`, a color function, `light-dark()` or `color-mix()`; or a theme role, a role at an
 * alpha percent (`'accent/12'`) or an app color. A role, an app color or a `light-dark()` or
 * `color-mix()` of them follows light and dark; a fixed color paints as written in every look.
 * Wide gamut maps to sRGB. Relative color syntax is not supported.
 */
export type Color = ColorRole | `${ColorRole}/${number}` | AppColor | NamedColor | SystemColor | "transparent" | "currentColor" | `#${string}`
  | `${"rgb" | "rgba" | "hsl" | "hsla" | "hwb" | "lab" | "lch" | "oklab" | "oklch" | "color" | "color-mix" | "light-dark"}(${string})`;
/** The current transform as `getTransform` reads it: a `DOMMatrix`'s 2D members, frozen. */
export interface CanvasMatrix {
  readonly a: number; readonly b: number; readonly c: number; readonly d: number; readonly e: number; readonly f: number;
  readonly m11: number; readonly m12: number; readonly m21: number; readonly m22: number; readonly m41: number; readonly m42: number;
  readonly is2D: true; readonly isIdentity: boolean;
}
/** A gradient for `fillStyle` or `strokeStyle`, interpolated in sRGB; its stops are read when a fill or stroke uses it. Up to 64 stops. */
export interface CanvasGradient {
  addColorStop(offset: number, color: Color): void;
}
/**
 * `createPattern`'s image, tiled from its top-left in the user space of the fill. A source string
 * draws nothing until it has loaded, then the canvas repaints; a bitmap or canvas is frozen as it
 * was at `createPattern`.
 */
export interface CanvasPattern {
  /** `a`..`f` or `m11`..`m42`; a member left out is the identity's. */
  setTransform(matrix?: Partial<CanvasMatrix>): void;
}
/** The standard's `ImageData`, also a global: `width` × `height` RGBA pixels, unpremultiplied, in sRGB. Past `canvasPixelBytes` it throws a RangeError, as an allocation past memory does. */
export declare class ImageData {
  constructor(width: number, height: number);
  constructor(data: Uint8ClampedArray, width: number, height?: number);
  readonly width: number; readonly height: number;
  readonly data: Uint8ClampedArray;
  readonly colorSpace: "srgb";
}
/** `toImage`'s options: `scale` device pixels per px (the device's by default, up to 4), the file type, and the JPEG quality, 0 to 1. */
export interface CanvasImageOptions { scale?: number; type?: "png" | "jpeg"; quality?: number }
/** What a 2D context draws besides a source string. */
export type CanvasImageSource = ImageBitmap | LibOffscreenCanvas;
/** The lib's `OffscreenCanvas` when the project has one, else View's. */
type LibOffscreenCanvas = typeof globalThis extends { OffscreenCanvas: { prototype: infer C } } ? C : OffscreenCanvas;
/** The path-building calls a context and a `Path2D` share. */
export interface CanvasPathMethods {
  closePath(): void;
  moveTo(x: number, y: number): void; lineTo(x: number, y: number): void;
  quadraticCurveTo(cx: number, cy: number, x: number, y: number): void;
  bezierCurveTo(c1x: number, c1y: number, c2x: number, c2y: number, x: number, y: number): void;
  arc(x: number, y: number, radius: number, startAngle: number, endAngle: number, counterclockwise?: boolean): void;
  arcTo(x1: number, y1: number, x2: number, y2: number, radius: number): void;
  ellipse(x: number, y: number, radiusX: number, radiusY: number, rotation: number, startAngle: number, endAngle: number, counterclockwise?: boolean): void;
  rect(x: number, y: number, width: number, height: number): void;
  roundRect(x: number, y: number, width: number, height: number, radii?: number | readonly number[]): void;
}
/**
 * The standard's `Path2D`, also a global: empty, a copy of another, or SVG path data (drawn up to
 * its first error). A drawing sends a path once and names it at each use.
 */
export declare class Path2D implements CanvasPathMethods {
  constructor(path?: Path2D | string);
  /** Appends `path`'s subpaths, placed by `transform` (`a`..`f` or `m11`..`m42`). */
  addPath(path: Path2D, transform?: Partial<CanvasMatrix>): void;
  closePath(): void;
  moveTo(x: number, y: number): void; lineTo(x: number, y: number): void;
  quadraticCurveTo(cx: number, cy: number, x: number, y: number): void;
  bezierCurveTo(c1x: number, c1y: number, c2x: number, c2y: number, x: number, y: number): void;
  arc(x: number, y: number, radius: number, startAngle: number, endAngle: number, counterclockwise?: boolean): void;
  arcTo(x1: number, y1: number, x2: number, y2: number, radius: number): void;
  ellipse(x: number, y: number, radiusX: number, radiusY: number, rotation: number, startAngle: number, endAngle: number, counterclockwise?: boolean): void;
  rect(x: number, y: number, width: number, height: number): void;
  roundRect(x: number, y: number, width: number, height: number, radii?: number | readonly number[]): void;
}
/**
 * What `measureText` reads, as the standard defines each field, from the shaped line in the
 * current font, alignment and baseline. The em box splits the font size in the font's own
 * ascent-to-descent ratio; the hanging baseline is four fifths of the ascent and the ideographic
 * one the descent, as text draws.
 */
export interface TextMetrics {
  readonly width: number;
  readonly actualBoundingBoxLeft: number; readonly actualBoundingBoxRight: number;
  readonly actualBoundingBoxAscent: number; readonly actualBoundingBoxDescent: number;
  readonly fontBoundingBoxAscent: number; readonly fontBoundingBoxDescent: number;
  readonly emHeightAscent: number; readonly emHeightDescent: number;
  readonly hangingBaseline: number; readonly alphabeticBaseline: number; readonly ideographicBaseline: number;
}
/** How a drawing combines with what is under it, as the canvas `globalCompositeOperation` takes it. */
export type CanvasCompositeOperation = "source-over" | "source-in" | "source-out" | "source-atop" | "destination-over"
  | "destination-in" | "destination-out" | "destination-atop" | "lighter" | "copy" | "xor" | "multiply" | "screen"
  | "overlay" | "darken" | "lighten" | "color-dodge" | "color-burn" | "hard-light" | "soft-light" | "difference"
  | "exclusion" | "hue" | "saturation" | "color" | "luminosity" | "plus-lighter";
/**
 * The recording 2D context a canvas's `paint`, `paintFrame`, `draw` and `append` hand their
 * callback: a subset of the web's `CanvasRenderingContext2D`. A member that exists has the
 * standard's signature and behavior; a missing member does not exist here. The extensions: theme
 * roles and app colors as colors, `drawImage` also taking a source string, `points`, `rects` and
 * `lines`, the size as the callback's second argument, and `currentColor` as the default fill and stroke.
 * A call throws where the standard throws, with its error name and `code: 'VIEW_CANVAS'`; a color
 * or font the canvas cannot take is ignored, as the web ignores it, and reported once. Coordinates
 * are px from the content box's top-left. Each callback starts from the default state; no
 * pixels are read back (`getImageData` does not exist; `toImage` writes the picture to a file).
 */
export interface CanvasContext extends CanvasPathMethods {
  fillStyle: Color | CanvasGradient | CanvasPattern; strokeStyle: Color | CanvasGradient | CanvasPattern;
  createLinearGradient(x0: number, y0: number, x1: number, y1: number): CanvasGradient;
  createRadialGradient(x0: number, y0: number, r0: number, x1: number, y1: number, r1: number): CanvasGradient;
  createConicGradient(startAngle: number, x: number, y: number): CanvasGradient;
  /** `image` is what `drawImage` takes; the pattern exists at once. */
  createPattern(image: string | CanvasImageSource, repetition: "repeat" | "repeat-x" | "repeat-y" | "no-repeat" | "" | null): CanvasPattern;
  /**
   * Drawn under fills, strokes, text and images: a color, offset in canvas px whatever the
   * transform, blurred by `shadowBlur` (a deviation of half of it). A transparent color, or no
   * offset and no blur, draws none.
   */
  shadowColor: Color; shadowBlur: number; shadowOffsetX: number; shadowOffsetY: number;
  /**
   * A CSS filter list over each draw: `blur()`, `opacity()` and `drop-shadow()`, up to 8, in
   * absolute lengths. Any other function is ignored as valid CSS the canvas does not draw.
   */
  filter: string;
  createImageData(width: number, height: number): ImageData; createImageData(imageData: ImageData): ImageData;
  /**
   * Replaces the pixels of a rectangle, one per px from `(dx, dy)`, ignoring the transform,
   * alpha, compositing, shadow, filter and clips. A drawing sends at most `canvasPixelBytes`.
   */
  putImageData(imageData: ImageData, dx: number, dy: number): void;
  putImageData(imageData: ImageData, dx: number, dy: number, dirtyX: number, dirtyY: number, dirtyWidth: number, dirtyHeight: number): void;
  globalAlpha: number; lineWidth: number;
  lineCap: "butt" | "round" | "square"; lineJoin: "miter" | "round" | "bevel"; miterLimit: number;
  save(): void; restore(): void;
  translate(x: number, y: number): void; scale(x: number, y: number): void; rotate(radians: number): void;
  transform(a: number, b: number, c: number, d: number, e: number, f: number): void;
  setTransform(a: number, b: number, c: number, d: number, e: number, f: number): void;
  /** `a`..`f` or `m11`..`m42`; a member left out is the identity's. */
  setTransform(matrix?: Partial<CanvasMatrix>): void;
  getTransform(): CanvasMatrix;
  resetTransform(): void;
  /** Up to 16 dash lengths; an empty list draws solid. */
  setLineDash(segments: readonly number[]): void;
  /** A copy; an odd list reads back repeated, as it draws. */
  getLineDash(): number[];
  lineDashOffset: number;
  beginPath(): void;
  fill(fillRule?: "nonzero" | "evenodd"): void; fill(path: Path2D, fillRule?: "nonzero" | "evenodd"): void;
  stroke(path?: Path2D): void;
  clip(fillRule?: "nonzero" | "evenodd"): void; clip(path: Path2D, fillRule?: "nonzero" | "evenodd"): void;
  /** Hit tests in JS: `(x, y)` is in canvas px, untransformed; the path follows the current transform. */
  isPointInPath(x: number, y: number, fillRule?: "nonzero" | "evenodd"): boolean;
  isPointInPath(path: Path2D, x: number, y: number, fillRule?: "nonzero" | "evenodd"): boolean;
  /** As the current line width, caps, joins, miter limit and dashes would stroke it. */
  isPointInStroke(x: number, y: number): boolean;
  isPointInStroke(path: Path2D, x: number, y: number): boolean;
  /**
   * Each draw composes with what the canvas holds; every keyword draws. `clear` and `plus-darker`
   * are ignored and reported.
   */
  globalCompositeOperation: CanvasCompositeOperation;
  /** Clears the canvas and returns every setting, the path and the transform to the defaults. */
  reset(): void;
  fillRect(x: number, y: number, width: number, height: number): void;
  strokeRect(x: number, y: number, width: number, height: number): void;
  /** Erases to transparent, so what lies under the canvas shows; within the transform and clips. */
  clearRect(x: number, y: number, width: number, height: number): void;
  /**
   * The CSS `font` shorthand; it reads back serialized. `px`/`pt` sizes are fixed; `em`, `%`, `rem`
   * and size keywords follow the `<canvas>` element's font size and so the system text size. Up
   * to 4 families the page declared, each drawn once loaded, then the generic; line height is
   * ignored.
   */
  font: string;
  textAlign: "start" | "end" | "left" | "right" | "center";
  textBaseline: "top" | "hanging" | "middle" | "alphabetic" | "ideographic" | "bottom";
  /** `inherit` draws left to right. */
  direction: "ltr" | "rtl" | "inherit";
  /** A CSS length (`'2px'`, `'0.1em'`); `em` follows the font. */
  letterSpacing: string; wordSpacing: string;
  /** `none` turns kerning off. */
  fontKerning: "auto" | "normal" | "none";
  fontStretch: "ultra-condensed" | "extra-condensed" | "condensed" | "semi-condensed" | "normal" | "semi-expanded" | "expanded" | "extra-expanded" | "ultra-expanded";
  /** Drawn with the font's own caps features; a font without them draws normal caps. */
  fontVariantCaps: "normal" | "small-caps" | "all-small-caps" | "petite-caps" | "all-petite-caps" | "unicase" | "titling-caps";
  /** Read back as set; text renders the same for each. */
  textRendering: "auto" | "optimizeSpeed" | "optimizeLegibility" | "geometricPrecision";
  /**
   * Shapes `text` as `fillText` would draw it, synchronously, cached per font and string. A size in
   * `em`, `%` or `rem` follows the element, so measure in `paint`: it runs again when that changes or a font loads.
   */
  measureText(text: string): TextMetrics;
  /** Text is shaped when the drawing reaches the canvas, with the fonts loaded then; glyphs draw as outlines, so color emoji draw in the fill. */
  fillText(text: string, x: number, y: number, maxWidth?: number): void;
  strokeText(text: string, x: number, y: number, maxWidth?: number): void;
  /**
   * Draws a source string (the path or URL `<image src>` takes) once it has loaded, then the canvas
   * repaints; a bitmap or canvas draws at once. Sizes and source rectangles are in the image's own
   * pixels, as on the web, so the 3-argument form draws a bitmap or canvas at its pixel size.
   *
   * A bitmap or canvas draws as it is at the call: a later draw into the canvas, or `close()` on
   * the bitmap, changes nothing already drawn, and a canvas draws a copy of itself. A canvas with
   * no context draws transparent black. A closed bitmap or a canvas of zero width or height throws
   * `InvalidStateError`; a WebGPU canvas throws `NotSupportedError`, as View draws none in 2D.
   */
  drawImage(image: string | CanvasImageSource, dx: number, dy: number): void;
  drawImage(image: string | CanvasImageSource, dx: number, dy: number, dw: number, dh: number): void;
  drawImage(image: string | CanvasImageSource, sx: number, sy: number, sw: number, sh: number, dx: number, dy: number, dw: number, dh: number): void;
  imageSmoothingEnabled: boolean;
  /** `high` samples bicubic; `low` and `medium` bilinear. */
  imageSmoothingQuality: "low" | "medium" | "high";
  /** Fills a dot of `radius` at each `[x, y]` pair of `xy`, in `fillStyle`: one mark set, not a path per dot. */
  points(xy: ArrayLike<number>, radius: number): void;
  /** Fills a rectangle for each `[x, y, width, height]` quadruple of `xywh`, in `fillStyle`. */
  rects(xywh: ArrayLike<number>): void;
  /** Strokes one polyline through each `[x, y]` pair of `xy` in one command, as `stroke` would. */
  lines(xy: ArrayLike<number>): void;
}
/** A canvas's content box in px. */
export interface CanvasSize { readonly width: number; readonly height: number }
/**
 * One `paintFrame` call: the content box, the canvas's own `timeMs` (0 on its first frame,
 * advancing only by delivered frames) and `deltaMs` since its previous frame (0 first, at most 100).
 */
export interface CanvasFrame extends CanvasSize { readonly timeMs: number; readonly deltaMs: number }
