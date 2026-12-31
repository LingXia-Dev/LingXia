// `useCanvas()`: a recorded 2D drawing that a `<canvas>` shows. `draw` records the calls into a
// compact op stream (a Float64Array plus a color table) that travels beside the frame: the element
// names only its canvas, so drawing again repaints that canvas without rendering the page.
import { local, cellOf, hookKey, siteName } from './hooks.js';
import { elementMembers, registerHandle, canvasSource } from './element.js';
import { render, page } from './state.js';
import { noteEnv } from './memo.js';
import { limits } from '../generated/contract.js';
import { parseColor, wireColor } from '../style/css-color.js';
import { genericWire, parseFont, serializeFont, resolveWeight } from '../style/font.js';
import { COORD, IDENTITY, Path2D, finite, flatten, matrixInit, pathData, pathMethods, pointInPath, pointInStroke, thrown, times } from './canvas-path.js';
import { parseFilter } from './canvas-filter.js';
import { commitGpuCanvases, gpuCanvasLayout, resetGpuCanvases, OffscreenCanvas, canvasContextOf } from './gpu-canvas.js';
import { OffscreenCanvasRenderingContext2D, bitmapIdOf2D } from './offscreen-canvas-2d.js';
import { ImageBitmap, bitmapId } from './image-bitmap.js';
import { DOMException } from './events.js';
import { utf8Length as utf8 } from './data.js';

export { Path2D };

/** Op codes of the stream; native decodes the same table. */
export const OP = Object.freeze({
  SAVE: 0, RESTORE: 1, TRANSFORM: 2, SET_TRANSFORM: 3, ALPHA: 4, FILL_STYLE: 5, STROKE_STYLE: 6,
  LINE_WIDTH: 7, LINE_CAP: 8, LINE_JOIN: 9, LINE_DASH: 10, BEGIN_PATH: 11, MOVE: 12, LINE: 13,
  QUAD: 14, CUBIC: 15, ARC: 16, RECT: 17, ROUND_RECT: 18, CLOSE: 19, FILL: 20, STROKE: 21,
  CLIP: 22, FILL_RECT: 23, STROKE_RECT: 24, POINTS: 25, RECTS: 26, ELLIPSE: 27, ARC_TO: 28,
  MITER_LIMIT: 29, CLEAR_RECT: 30, GRADIENT: 31, FILL_GRADIENT: 32, STROKE_GRADIENT: 33, FONT: 34,
  TEXT_ALIGN: 35, TEXT_BASELINE: 36, DIRECTION: 37, FILL_TEXT: 38, STROKE_TEXT: 39, DRAW_IMAGE: 40,
  SMOOTHING: 41, FILL_RGBA: 42, STROKE_RGBA: 43, COMPOSITE: 44, PATH: 45, FILL_PATH: 46, STROKE_PATH: 47,
  CLIP_PATH: 48, LINES: 49, RESET: 50, TEXT_STYLE: 51, SHADOW_STYLE: 52, SHADOW_RGBA: 53, SHADOW: 54,
  FILTER: 55, PATTERN: 56, FILL_PATTERN: 57, STROKE_PATTERN: 58, PUT_IMAGE: 59, DRAW_BITMAP: 60,
  BITMAP_PATTERN: 61,
});

const SAVE_DEPTH = 64, DASHES = 16, GRADIENT_STOPS = 64, LINE_WIDTH = 1e4, RADIUS = 1e4, SCALE = 1e4;
const caps = ['butt', 'round', 'square'], joins = ['miter', 'round', 'bevel'];
const aligns = ['start', 'end', 'left', 'right', 'center'];
const baselines = ['top', 'hanging', 'middle', 'alphabetic', 'ideographic', 'bottom'];
const directions = ['ltr', 'rtl', 'inherit'];
// In the native table's order; every one draws.
const composites = ['source-over', 'source-in', 'source-out', 'source-atop', 'destination-over', 'destination-in',
  'destination-out', 'destination-atop', 'lighter', 'copy', 'xor', 'multiply', 'screen', 'overlay', 'darken', 'lighten',
  'color-dodge', 'color-burn', 'hard-light', 'soft-light', 'difference', 'exclusion', 'hue', 'saturation', 'color',
  'luminosity', 'plus-lighter'];
// Valid compositing keywords the canvas cannot draw.
const unsupportedComposites = ['clear', 'plus-darker'];
const kernings = ['auto', 'normal', 'none'];
const stretches = { 'ultra-condensed': 50, 'extra-condensed': 62.5, condensed: 75, 'semi-condensed': 87.5, normal: 100,
  'semi-expanded': 112.5, expanded: 125, 'extra-expanded': 150, 'ultra-expanded': 200 };
const variantCaps = ['normal', 'small-caps', 'all-small-caps', 'petite-caps', 'all-petite-caps', 'unicase', 'titling-caps'];
const renderings = ['auto', 'optimizeSpeed', 'optimizeLegibility', 'geometricPrecision'];
const qualities = ['low', 'medium', 'high'];
// A spacing as CSS writes it; absolute units travel as px, `em`/`rem` resolve natively.
const ABSOLUTE = { px: 1, pt: 4 / 3, pc: 16, in: 96, cm: 96 / 2.54, mm: 96 / 25.4, q: 96 / 101.6 };
function spacing(value) {
  const match = typeof value === 'string' && /^\s*([+-]?(?:\d+\.?\d*|\.\d+)(?:e[+-]?\d+)?)(px|pt|pc|in|cm|mm|q|em|rem)?\s*$/i.exec(value);
  if (!match) return null;
  const number = Number(match[1]), unit = match[2]?.toLowerCase() ?? (number === 0 ? 'px' : null);
  if (!unit || !Number.isFinite(number) || Math.abs(number) > 1e4) return null;
  const px = ABSOLUTE[unit];
  return Object.freeze({ value: px ? number * px : number, unit: px ? 0 : unit === 'em' ? 1 : 2, shown: `${number}${unit}` });
}
const noSpacing = spacing('0px');
const noFilter = Object.freeze({ shown: 'none', steps: Object.freeze([]) });
const FONT_SIZE = 1e4;

// A font as the FONT op carries it: size with its unit (px, em, rem, %) for native to resolve
// against the <canvas> element, declared families and one generic slot.
const FONT_UNITS = { px: 0, em: 1, rem: 2, '%': 3 };
function canvasFont(parsed) {
  const { size, families } = parsed;
  if (!(size.value <= FONT_SIZE)) return { kind: 'unsupported', message: `VIEW_FONT: a canvas font is at most ${FONT_SIZE}${size.unit}` };
  const names = families.filter(family => !family.generic).map(family => family.name);
  if (names.some(name => name.includes('\n'))) return { kind: 'invalid', message: 'VIEW_FONT: a family name has a line break' };
  const generic = genericWire[families.find(family => family.generic)?.name] ?? 'sans';
  return Object.freeze({
    size: size.value, unit: FONT_UNITS[size.unit], weight: resolveWeight(parsed.weight, 400),
    style: parsed.style === 'italic' ? 1 : parsed.style === 'oblique' ? 2 : 0, angle: parsed.obliqueAngle ?? 0,
    family: [...names, generic].join('\n'), relative: size.unit !== 'px',
    shown: serializeFont(parsed, { lineHeight: false, parentWeight: 400 }),
  });
}
const defaultFont = canvasFont(parseFont('10px sans-serif'));
const show = value => { try { return (JSON.stringify(value) ?? typeof value).slice(0, 40); } catch { return typeof value; } };


const canvasError = message => thrown('Error', message);

// An ignored color or font is reported once per distinct value; the web ignores it silently.
let reported = new Set();
const REPORTED = 256;
function ignored(what, value, refusal) {
  const key = `${what}\0${typeof value === 'string' ? value : show(value)}`;
  if (reported.has(key)) return;
  if (reported.size < REPORTED) reported.add(key);
  const why = refusal.kind === 'unsupported' ? 'valid CSS, not supported' : 'invalid';
  fail(`VIEW_CANVAS: ${what} = ${show(value)} was ignored (${why}); the previous value stays. ${refusal.message}`);
}

/**
 * A color for an OffscreenCanvas: CSS only. It has no element, so `currentColor` is opaque black,
 * as the HTML standard has it; a theme token throws.
 */
function offscreenWire(wire, raw) {
  if (typeof wire !== 'string' || wire.startsWith('#')) return wire;
  if (wire === 'currentColor') return '#000000';
  throw TypeError(`OffscreenCanvasRenderingContext2D: '${raw}' is a theme token; OffscreenCanvas takes CSS colors only`);
}

/** A color's wire form, or the refusal; `#rrggbb[aa]` travels inline, the rest in the table. */
function wirePaint(value) {
  if (typeof value !== 'string') return { kind: 'invalid', message: `VIEW_COLOR: a color is a string, not ${value === null ? 'null' : typeof value}` };
  const parsed = parseColor(value);
  return wireColor(parsed) ?? parsed;
}
const packed = hex => parseInt(hex.slice(1, 7), 16) * 256 + (hex.length === 9 ? parseInt(hex.slice(7), 16) : 255);
// A fixed color reads back as the web serializes it: alpha in the fewest digits that keep its byte.
function shownPaint(value) {
  if (typeof value !== 'string' || !value.startsWith('#') || value.length === 7) return value;
  const [r, g, b, a] = value.slice(1).match(/../g).map(pair => parseInt(pair, 16));
  let alpha = a / 255;
  for (const digits of [1, 2, 3]) if (Math.round(Number(alpha.toFixed(digits)) * 255) === a) { alpha = Number(alpha.toFixed(digits)); break; }
  return `rgba(${r}, ${g}, ${b}, ${Number(alpha.toFixed(3))})`;
}

// A gradient's kind, geometry and stops; `version` moves with each stop, so a fill after
// `addColorStop` sends the gradient again, as a live object paints its stops at fill time.
const gradients = new WeakMap();
const KINDS = { linear: 0, radial: 1, conic: 2 };
function gradient(kind, geometry, cssOnly = false) {
  const name = `create${kind[0].toUpperCase()}${kind.slice(1)}Gradient`;
  if (geometry.some(v => typeof v !== 'number' || !Number.isFinite(v))) throw thrown('TypeError', `${name} takes finite numbers`);
  if (kind === 'radial' && (geometry[2] < 0 || geometry[5] < 0)) throw thrown('IndexSizeError', `${name} takes radii of 0 or more`);
  if (geometry.some(v => Math.abs(v) > COORD)) throw canvasError(`VIEW_CANVAS: a gradient's numbers are within ±${COORD}`);
  const data = { kind: KINDS[kind], geometry, stops: [], version: 0 };
  const object = Object.freeze({
    addColorStop(offset, color) {
      if (typeof offset !== 'number' || !Number.isFinite(offset)) throw thrown('TypeError', 'addColorStop takes a finite offset');
      if (offset < 0 || offset > 1) throw thrown('IndexSizeError', 'addColorStop takes an offset from 0 to 1');
      const wire = wirePaint(color);
      if (typeof wire !== 'string') throw thrown('SyntaxError', `addColorStop: ${show(color)} is not a color the canvas takes. ${wire.message}`);
      const stop = cssOnly ? offscreenWire(wire, color) : wire;
      if (data.stops.length >= GRADIENT_STOPS) throw canvasError(`VIEW_CANVAS: a gradient takes at most ${GRADIENT_STOPS} color stops`);
      data.stops.push([offset, stop]);
      data.version++;
    },
  });
  gradients.set(object, data);
  return object;
}

// A bitmap or canvas source's pixels as they are now, held natively until a stream that draws
// them crosses (or, `pinned`, until released): its token, 0 for a canvas with no context.
function holdImage(image, what, pinned = false) {
  let id;
  if (image instanceof ImageBitmap) {
    id = bitmapId(image);
    if (!id) throw new DOMException(`${what}: the ImageBitmap is closed`, 'InvalidStateError');
  } else if (image instanceof OffscreenCanvas) {
    if (!image.width || !image.height) throw new DOMException(`${what}: the OffscreenCanvas has no pixels`, 'InvalidStateError');
    const ctx = canvasContextOf(image);
    if (ctx && !(ctx instanceof OffscreenCanvasRenderingContext2D)) {
      throw new DOMException(`${what}: View draws no WebGPU canvas in 2D; read it back with copyTextureToBuffer, or draw it with WebGPU`, 'NotSupportedError');
    }
    // A 2D source flushes first, so a canvas drawing itself copies what it holds.
    id = ctx ? bitmapIdOf2D(ctx) : 0;
  } else {
    throw thrown('TypeError', `VIEW_CANVAS: ${what} takes an image source string, an ImageBitmap or an OffscreenCanvas; got ${show(image)}`);
  }
  return id ? globalThis.__lingxiaBitmapHold?.(id, pinned) ?? 0 : 0;
}
const releaseHeld = tokens => { for (const token of tokens) globalThis.__lingxiaBitmapRelease?.(token); };

// A pattern's source, repetition and transform; `version` moves with `setTransform`.
const patterns = new WeakMap();
const REPETITIONS = { repeat: 0, 'repeat-x': 1, 'repeat-y': 2, 'no-repeat': 3 };
// A bitmap pattern holds its pixels from `createPattern` until it is collected.
const heldPatterns = typeof FinalizationRegistry === 'function' ? new FinalizationRegistry(token => releaseHeld([token])) : null;
function pattern(src, repetition) {
  const repeat = repetition === null || repetition === '' ? 0 : REPETITIONS[repetition];
  let token = null;
  if (typeof src !== 'string') token = holdImage(src, 'createPattern', true);
  else if (!src.length || utf8(src) > limits.sourceBytes || src.includes('\0')) throw canvasError('VIEW_CANVAS: createPattern takes a source of 1..8192 bytes');
  if (repeat === undefined) {
    if (token) releaseHeld([token]);
    throw thrown('SyntaxError', `createPattern: ${show(repetition)} is not a repetition`);
  }
  const data = { src, token, repeat, matrix: IDENTITY, version: 0 };
  const object = Object.freeze({
    setTransform(matrix = {}) {
      const next = matrixInit(matrix);
      if (!next.every(Number.isFinite)) return;
      data.matrix = next;
      data.version++;
    },
  });
  patterns.set(object, data);
  if (token) heldPatterns?.register(object, token);
  return object;
}

// The largest rectangle one putImageData sends, a side.
const PUT_SIDE = 4096;

/** The standard's `ImageData`: `width` × `height` RGBA pixels, unpremultiplied, in sRGB. */
export class ImageData {
  constructor(...args) {
    let data, width, height;
    const settings = args[0] instanceof Uint8ClampedArray ? args[3] : args[2];
    const space = settings?.colorSpace;
    if (space !== undefined && space !== 'srgb') {
      if (space !== 'display-p3') throw TypeError(`ImageData: '${space}' is not a color space`);
      throw thrown('NotSupportedError', "ImageData: View's pixels are sRGB; 'display-p3' is not supported");
    }
    if (args[0] instanceof Uint8ClampedArray) {
      [data, width, height] = args;
      if (!data.length || data.length % 4) throw thrown('InvalidStateError', 'ImageData takes a data length that is a nonzero multiple of 4');
      width = width >>> 0;
      if (!width || (data.length / 4) % width) throw thrown('IndexSizeError', 'ImageData takes a width that divides the pixels');
      const rows = data.length / 4 / width;
      if (height !== undefined && height >>> 0 !== rows) throw thrown('IndexSizeError', 'ImageData takes a height that matches the pixels');
      height = rows;
    } else {
      [width, height] = args.map(value => Math.trunc(Number(value)));
      if (!width || !height || !Number.isFinite(width) || !Number.isFinite(height)) throw thrown('IndexSizeError', 'ImageData takes a nonzero width and height');
      width = Math.abs(width); height = Math.abs(height);
      // An allocation the runtime refuses is a RangeError, as an ArrayBuffer past memory is.
      if (width * height * 4 > limits.canvasPixelBytes) throw thrown('RangeError', `ImageData holds at most ${limits.canvasPixelBytes} bytes`);
      data = new Uint8ClampedArray(width * height * 4);
    }
    Object.defineProperties(this, {
      width: { value: width, enumerable: true }, height: { value: height, enumerable: true },
      data: { value: data, enumerable: true }, colorSpace: { value: 'srgb', enumerable: true },
    });
    Object.freeze(this);
  }
}

// The paint state the stream has set natively, which save and restore carry as the context does.
const solid = Object.freeze([]);
const initial = (paint = 'currentColor') => ({
  fill: paint, stroke: paint, alpha: 1, width: 1, cap: 0, join: 0, miter: 10, dash: solid, dashOffset: 0, matrix: IDENTITY,
  font: defaultFont, align: 0, baseline: 3, direction: 2, rtl: 0, smooth: true, quality: 0, composite: 0,
  letterSpacing: noSpacing, wordSpacing: noSpacing, kerning: 0, stretch: 'normal', caps: 0, rendering: 0,
  // What native starts from: smoothing on at low quality, and no letter or word spacing.
  smoothing: 1, textStyle: '0,0,0,0,0,100,0',
  shadowColor: '#00000000', shadowBlur: 0, shadowX: 0, shadowY: 0, filter: noFilter,
});
// The text style the TEXT_STYLE op carries, as one comparable key.
const textStyleOf = state => [state.letterSpacing.value, state.letterSpacing.unit, state.wordSpacing.value, state.wordSpacing.unit,
  state.kerning, stretches[state.stretch], state.caps];

// The canvas a recording is for: `measureText` resolves relative sizes against its element.
let recordingCanvas = 0;
const recordFor = (canvas, paintFn, arg) => {
  const outer = recordingCanvas;
  recordingCanvas = canvas.id;
  try { return record(paintFn, arg); } finally { recordingCanvas = outer; }
};

// Native measures with the drawing's shaper; without it (node tests) an estimate stands in.
function measured(font, style, rtl, text) {
  const spec = [recordingCanvas, font.size, font.unit, font.weight, font.style, font.angle, ...style, rtl, font.family].join('|');
  const raw = globalThis.__lingxiaCanvasMeasure?.(spec, text);
  if (typeof raw === 'string') return JSON.parse(raw);
  const size = font.unit === 0 ? font.size : font.unit === 3 ? font.size / 100 * 14 : font.size * (font.unit === 2 ? 16 : 14);
  const width = 0.6 * size * [...text].length;
  return [width, 0, width, 0.7 * size, 0, 0.8 * size, 0.2 * size, size];
}

/** `TextMetrics` from the line's raw measure, placed by the alignment and baseline as it draws. */
function metrics(raw, state) {
  const [width, x0, x1, top, bottom, ascent, descent, size] = raw;
  const rtl = state.direction === 1;
  const left = state.align === 2 || (state.align === 0 && !rtl) || (state.align === 1 && rtl) ? 0 : state.align === 4 ? -width / 2 : -width;
  const drop = [ascent, ascent * 0.8, (ascent - descent) / 2, 0, -descent, -descent][state.baseline];
  const em = ascent + descent > 0 ? size / (ascent + descent) : 0;
  return Object.freeze({
    width,
    actualBoundingBoxLeft: -(left + x0), actualBoundingBoxRight: left + x1,
    actualBoundingBoxAscent: top - drop, actualBoundingBoxDescent: bottom + drop,
    fontBoundingBoxAscent: ascent - drop, fontBoundingBoxDescent: descent + drop,
    emHeightAscent: ascent * em - drop, emHeightDescent: descent * em + drop,
    hangingBaseline: ascent * 0.8 - drop, alphabeticBaseline: 0 - drop, ideographicBaseline: -descent - drop,
  });
}

// A recording past a limit: a frame that hits one is skipped, not stopped.
const LIMIT = Symbol('canvas limit');
const over = message => Object.assign(Error(message), { [LIMIT]: true });

const isIdentity = m => m[0] === 1 && m[1] === 0 && m[2] === 0 && m[3] === 1 && m[4] === 0 && m[5] === 0;

/**
 * Shared 2D context recorder for both `<canvas>` callbacks (`record`) and persistent
 * `OffscreenCanvasRenderingContext2D` instances (flushed in batches via `take()`).
 */
export function createRecorder({ defaultPaint = 'currentColor', target = null, onCommand = null, cssOnly = false } = {}) {
  // Grown by doubling, so a mark set of a quarter of a million numbers is no boxed array.
  let ops = new Float64Array(256), length = 0;
  let styles = [], styleIndex = new Map();
  let texts = [], textIndex = new Map();
  let textBytes = 0;
  const textOf = value => {
    let index = textIndex.get(value);
    if (index === undefined) {
      textBytes += utf8(value);
      if (textBytes > limits.canvasTextBytes) throw over(`VIEW_CANVAS: a drawing writes at most ${limits.canvasTextBytes} bytes of text`);
      textIndex.set(value, index = texts.length);
      texts.push(value);
    }
    return index;
  };
  // ImageData pixels `putImageData` sent, cropped to the dirty rectangle.
  let pixels = [];
  let pixelBytes = 0;
  // Held pixels the stream draws, by token; `owned` are the ones it releases if it never crosses.
  let holds = [], holdIndex = new Map(), owned = [], bitmapsHeld = new Map();
  const heldSlot = token => {
    let index = holdIndex.get(token);
    if (index === undefined) { holdIndex.set(token, index = holds.length); holds.push(token); }
    return index;
  };
  // Gradients this stream defined, by object: the index and version it was sent at.
  let defined = new Map();
  let definitions = 0;
  let commands = 0, marks = 0, styleBytes = 0, depth = 0, nativeDepth = 0, relative = false;
  let matrixDirty = false, clipsDirty = false;
  let state = initial(defaultPaint), sent = initial(defaultPaint);
  const stack = [];
  // Active clips across flushes, each `{ ops, matrix, rule }`; stack entries record `clips.length`.
  const clips = [];
  // Default path ops in canvas space, for replaying `clip()` across flushes.
  let defaultPath = [], defaultPathMatrix = IDENTITY;
  // Where the current default path starts in the stream, for the isPointIn* hit tests.
  let pathFrom = { at: 0, matrix: IDENTITY, stack: [] };
  // Path2Ds this stream defined, by object: the index and version it was sent at.
  let paths = new Map();
  let pathCount = 0;
  const command = () => {
    if (++commands > limits.canvasOps) throw over(`VIEW_CANVAS: a drawing records at most ${limits.canvasOps} commands`);
    onCommand?.();
  };
  const replayClip = clip => {
    command(); push(OP.PATH, clip.ops.length); pushAll(clip.ops);
    const index = pathCount++;
    command(); push(OP.SET_TRANSFORM, ...clip.matrix);
    command(); push(OP.CLIP_PATH, index, clip.rule);
  };
  const ensureMatrix = () => {
    if (clipsDirty) {
      clipsDirty = false;
      // Re-establish the save/restore stack and its clips before emitting the next draw.
      let at = 0;
      for (let i = 0; i < stack.length; i++) {
        const until = stack[i][2];
        while (at < until) replayClip(clips[at++]);
        command(); push(OP.SAVE); nativeDepth++;
      }
      while (at < clips.length) replayClip(clips[at++]);
      matrixDirty = true;
    }
    if (!matrixDirty) return;
    matrixDirty = false;
    command(); push(OP.SET_TRANSFORM, ...state.matrix);
  };
  // Arrays, not spread arguments: a mark set may hold a quarter of a million numbers.
  const pushAll = values => {
    const end = length + values.length;
    if (end > limits.canvasValues) throw over(`VIEW_CANVAS: a drawing records at most ${limits.canvasValues} numbers`);
    if (end > ops.length) {
      const grown = new Float64Array(Math.min(limits.canvasValues, Math.max(end, ops.length * 2)));
      grown.set(ops.subarray(0, length));
      ops = grown;
    }
    for (let i = 0; i < values.length; i++) ops[length++] = values[i];
  };
  const push = (...values) => pushAll(values);
  const style = value => {
    let index = styleIndex.get(value);
    if (index === undefined) {
      styleBytes += value.length;
      if (styleBytes > limits.canvasStyleBytes) throw over(`VIEW_CANVAS: a drawing names at most ${limits.canvasStyleBytes} bytes of colors`);
      styleIndex.set(value, index = styles.length);
      styles.push(value);
    }
    return index;
  };
  const version = value => (gradients.get(value) ?? patterns.get(value))?.version;
  // A pattern's definition goes ahead of the first fill that uses it, again once transformed.
  let patternsSent = new Map();
  let patternCount = 0;
  const definePattern = value => {
    const data = patterns.get(value), known = patternsSent.get(value);
    if (known?.version === data.version) return known.index;
    command();
    if (data.token === null) push(OP.PATTERN, textOf(data.src), data.repeat, ...data.matrix);
    else {
      // The stream's own hold: the pattern may be collected, releasing its own, before the host reads it.
      const token = globalThis.__lingxiaBitmapHoldAgain?.(data.token) ?? 0;
      if (token) owned.push(token);
      push(OP.BITMAP_PATTERN, heldSlot(token), data.repeat, ...data.matrix);
    }
    const index = patternCount++;
    patternsSent.set(value, { index, version: data.version });
    return index;
  };
  // A gradient's definition goes ahead of the first fill that uses it, sorted as it paints.
  const define = value => {
    const data = gradients.get(value), known = defined.get(value);
    if (known?.version === data.version) return known.index;
    const stops = data.stops.map(([offset, color], at) => [offset, at, color]).sort((a, b) => a[0] - b[0] || a[1] - b[1]);
    const values = [OP.GRADIENT, data.kind, ...data.geometry, stops.length];
    // Each stop: offset, then 1 and packed RGBA inline, or 0 and a color-table index.
    for (const [offset, , color] of stops) values.push(offset, ...(color.startsWith('#') ? [1, packed(color)] : [0, style(color)]));
    command(); pushAll(values);
    const index = definitions++;
    defined.set(value, { index, version: data.version });
    return index;
  };
  const ink = (value, colorOp, gradientOp, rgbaOp, patternOp) => {
    const [code, arg] = gradients.has(value) ? [gradientOp, define(value)] : patterns.has(value) ? [patternOp, definePattern(value)]
      : value.startsWith('#') ? [rgbaOp, packed(value)] : [colorOp, style(value)];
    command(); push(code, arg);
  };
  // Shadow and filter reach the stream with the draw they apply to.
  const syncEffects = () => {
    if (state.alpha !== sent.alpha) { command(); push(OP.ALPHA, sent.alpha = state.alpha); }
    if (state.composite !== sent.composite) { command(); push(OP.COMPOSITE, sent.composite = state.composite); }
    if (state.shadowColor !== sent.shadowColor) {
      ink(state.shadowColor, OP.SHADOW_STYLE, -1, OP.SHADOW_RGBA, -1);
      sent.shadowColor = state.shadowColor;
    }
    if (state.shadowBlur !== sent.shadowBlur || state.shadowX !== sent.shadowX || state.shadowY !== sent.shadowY) {
      command(); push(OP.SHADOW, sent.shadowBlur = state.shadowBlur, sent.shadowX = state.shadowX, sent.shadowY = state.shadowY);
    }
    if (state.filter !== sent.filter) {
      const values = [OP.FILTER, state.filter.steps.length];
      // Each step: its kind and numbers; a drop-shadow's color inline as packed RGBA or by table index.
      for (const [kind, ...args] of state.filter.steps) {
        values.push(kind);
        for (const arg of args) {
          if (typeof arg === 'number') values.push(arg);
          else values.push(...(arg.startsWith('#') ? [1, packed(arg)] : [0, style(arg)]));
        }
      }
      command(); pushAll(values); sent.filter = state.filter;
    }
  };
  // A Path2D goes ahead of the first use, again once changed, as a table entry the uses name.
  const definePath = path => {
    const data = pathData(path), known = paths.get(path);
    if (known?.version === data.version) return known.index;
    command(); push(OP.PATH, data.ops.length); pushAll(data.ops);
    const index = pathCount++;
    paths.set(path, { index, version: data.version });
    return index;
  };
  // Text state reaches the stream only when text is drawn.
  const syncText = () => {
    if (state.font !== sent.font) {
      const { size, unit, weight, style: slant, angle, family } = state.font;
      command(); push(OP.FONT, size, unit, weight, slant, angle, textOf(family)); sent.font = state.font;
      relative ||= state.font.relative;
    }
    const style = textStyleOf(state);
    if (style.join() !== sent.textStyle) {
      command(); push(OP.TEXT_STYLE, ...style); sent.textStyle = style.join();
      relative ||= style[1] !== 0 || style[3] !== 0;
    }
    if (state.align !== sent.align) { command(); push(OP.TEXT_ALIGN, sent.align = state.align); }
    if (state.baseline !== sent.baseline) { command(); push(OP.TEXT_BASELINE, sent.baseline = state.baseline); }
    // `inherit` draws left to right: the canvas does not read its element's direction.
    const rtl = state.direction === 1 ? 1 : 0;
    if (rtl !== sent.rtl) { command(); push(OP.DIRECTION, sent.rtl = rtl); }
  };
  const text = (code, value, x, y, maxWidth) => {
    if (!all(maxWidth === undefined ? [x, y] : [x, y, maxWidth])) return;
    if (maxWidth !== undefined && maxWidth <= 0) return;
    // As the context does, each ASCII whitespace character draws as a space.
    const shown = String(value).replace(/[\t\n\f\r]/g, ' ');
    if (!shown.length) return;
    sync(code === OP.STROKE_TEXT); syncText();
    command(); push(code, textOf(shown), x, y, ...(maxWidth === undefined ? [0] : [1, maxWidth]));
  };
  // Paint state reaches the stream only when a fill or stroke needs it.
  const sync = (stroking) => {
    ensureMatrix();
    syncEffects();
    if (!stroking) {
      if (state.fill !== sent.fill || version(state.fill) !== sent.fillVersion) {
        ink(state.fill, OP.FILL_STYLE, OP.FILL_GRADIENT, OP.FILL_RGBA, OP.FILL_PATTERN);
        sent.fill = state.fill; sent.fillVersion = version(state.fill);
      }
      return;
    }
    if (state.stroke !== sent.stroke || version(state.stroke) !== sent.strokeVersion) {
      ink(state.stroke, OP.STROKE_STYLE, OP.STROKE_GRADIENT, OP.STROKE_RGBA, OP.STROKE_PATTERN);
      sent.stroke = state.stroke; sent.strokeVersion = version(state.stroke);
    }
    if (state.width !== sent.width) { command(); push(OP.LINE_WIDTH, sent.width = state.width); }
    if (state.cap !== sent.cap) { command(); push(OP.LINE_CAP, sent.cap = state.cap); }
    if (state.join !== sent.join) { command(); push(OP.LINE_JOIN, sent.join = state.join); }
    if (state.miter !== sent.miter) { command(); push(OP.MITER_LIMIT, sent.miter = state.miter); }
    if (state.dash !== sent.dash || state.dashOffset !== sent.dashOffset) {
      command(); push(OP.LINE_DASH, state.dashOffset, state.dash.length); pushAll(state.dash);
      sent.dash = state.dash; sent.dashOffset = state.dashOffset;
    }
  };
  const all = values => { for (let i = 0; i < values.length; i++) if (!finite(values[i])) return false; return true; };
  const op = (code, ...args) => { if (all(args)) { ensureMatrix(); command(); push(code, ...args); } };
  const sameMatrix = (a, b) => a === b || (a[0] === b[0] && a[1] === b[1] && a[2] === b[2] && a[3] === b[3] && a[4] === b[4] && a[5] === b[5]);
  const path = pathMethods((code, ...args) => {
    ensureMatrix(); command(); push(code, ...args);
    if (!sameMatrix(defaultPathMatrix, state.matrix)) {
      defaultPath.push(OP.SET_TRANSFORM, ...state.matrix);
      defaultPathMatrix = state.matrix;
    }
    defaultPath.push(code, ...args);
  });
  const ruleOf = (rule, what) => {
    if (rule !== 'nonzero' && rule !== 'evenodd') throw thrown('TypeError', `${what} takes "nonzero" or "evenodd"`);
    return rule === 'evenodd' ? 1 : 0;
  };
  // The subpaths a hit test reads: the default path where it was built, or `path` under the transform.
  const hitPath = path => path ? flatten(pathData(path).ops, 0, pathData(path).ops.length, state.matrix)
    : flatten(ops, pathFrom.at, length, pathFrom.matrix, pathFrom.stack);
  // `(x, y, rule?)` or `(path, x, y, rule?)`, as the overloads take them.
  const hitArgs = (args, what) => {
    const path = args[0] instanceof Path2D ? args[0] : null;
    if (args[0] !== undefined && typeof args[0] === 'object' && args[0] !== null && !path) throw thrown('TypeError', `${what} takes a Path2D`);
    const [x, y, rule = 'nonzero'] = path ? args.slice(1) : args;
    return { path, x, y, rule };
  };
  // The stream carries each change; the recorder keeps the product for `getTransform`.
  const transform = (code, matrix) => {
    if (!all(matrix)) return;
    const next = code === OP.SET_TRANSFORM ? matrix : times(state.matrix, matrix);
    if (next.slice(0, 4).some(v => Math.abs(v) > SCALE) || Math.abs(next[4]) > COORD || Math.abs(next[5]) > COORD)
      throw canvasError(`VIEW_CANVAS: a transform scales past ${SCALE} or moves past ${COORD}`);
    if (code === OP.SET_TRANSFORM || matrixDirty) {
      matrixDirty = false;
      command(); push(OP.SET_TRANSFORM, ...next);
    } else {
      command(); push(code, ...matrix);
    }
    state.matrix = next;
  };
  const marksOf = (values, stride, what) => {
    if (values === null || typeof values !== 'object' || typeof values.length !== 'number' || values.length % stride)
      throw canvasError(`VIEW_CANVAS: ${what} takes a flat list of numbers, ${stride} per mark`);
    const out = [];
    for (let i = 0; i < values.length; i += stride) {
      let ok = true;
      for (let j = 0; j < stride; j++) if (!finite(values[i + j])) ok = false;
      if (!ok) continue;
      for (let j = 0; j < stride; j++) out.push(values[i + j]);
    }
    marks += out.length / stride;
    if (marks > limits.canvasMarks) throw over(`VIEW_CANVAS: a drawing adds at most ${limits.canvasMarks} marks`);
    return out;
  };
  const css = (wire, raw) => (cssOnly ? offscreenWire(wire, raw) : wire);
  const setPaint = (key, what, value) => {
    if (gradients.has(value) || patterns.has(value)) { state[key] = value; return; }
    const wire = css(wirePaint(value), value);
    if (typeof wire === 'string') state[key] = wire; else ignored(what, value, wire);
  };
  const members = {
    get fillStyle() { return shownPaint(state.fill); }, set fillStyle(value) { setPaint('fill', 'fillStyle', value); },
    createLinearGradient(x0, y0, x1, y1) { return gradient('linear', [x0, y0, x1, y1], cssOnly); },
    createRadialGradient(x0, y0, r0, x1, y1, r1) { return gradient('radial', [x0, y0, r0, x1, y1, r1], cssOnly); },
    createConicGradient(startAngle, x, y) { return gradient('conic', [startAngle, x, y], cssOnly); },
    // The image draws once loaded; until then a fill with the pattern draws nothing.
    createPattern(src, repetition) { return pattern(src, repetition); },
    get shadowColor() { return shownPaint(state.shadowColor); },
    set shadowColor(value) {
      const wire = gradients.has(value) || patterns.has(value) ? { kind: 'invalid', message: 'VIEW_CANVAS: a shadow takes a color' } : css(wirePaint(value), value);
      if (typeof wire === 'string') state.shadowColor = wire; else ignored('shadowColor', value, wire);
    },
    get shadowBlur() { return state.shadowBlur; },
    set shadowBlur(value) { if (finite(value) && value >= 0) state.shadowBlur = value; },
    get shadowOffsetX() { return state.shadowX; },
    set shadowOffsetX(value) { if (finite(value)) state.shadowX = value; },
    get shadowOffsetY() { return state.shadowY; },
    set shadowOffsetY(value) { if (finite(value)) state.shadowY = value; },
    get filter() { return state.filter.shown; },
    set filter(value) {
      const parsed = parseFilter(value);
      if (parsed.kind) { ignored('filter', value, parsed); return; }
      if (cssOnly) {
        for (const step of parsed.steps) for (const arg of step.slice(1)) css(arg, value);
      }
      state.filter = Object.freeze(parsed);
    },
    createImageData(...args) {
      if (args[0] instanceof ImageData) return new ImageData(args[0].width, args[0].height);
      if (args.length < 2) throw thrown('TypeError', 'createImageData takes a width and height, or an ImageData');
      return new ImageData(args[0], args[1]);
    },
    // Pixels land at canvas points, one per pixel, ignoring the transform, alpha, compositing, shadow, filter and clip.
    putImageData(image, dx, dy, ...dirty) {
      if (!(image instanceof ImageData)) throw thrown('TypeError', 'putImageData takes an ImageData');
      if (dirty.length !== 0 && dirty.length !== 4) throw thrown('TypeError', 'putImageData takes 3 or 7 arguments');
      if (!all([dx, dy, ...dirty])) return;
      let [x, y, w, h] = dirty.length ? dirty.map(Math.trunc) : [0, 0, image.width, image.height];
      if (w < 0) { x += w; w = -w; }
      if (h < 0) { y += h; h = -h; }
      if (x < 0) { w += x; x = 0; }
      if (y < 0) { h += y; y = 0; }
      w = Math.min(w, image.width - x); h = Math.min(h, image.height - y);
      if (w <= 0 || h <= 0) return;
      if (w > PUT_SIDE || h > PUT_SIDE) throw over(`VIEW_CANVAS: putImageData puts at most ${PUT_SIDE} pixels a side`);
      pixelBytes += w * h * 4;
      if (pixelBytes > limits.canvasPixelBytes) throw over(`VIEW_CANVAS: a drawing puts at most ${limits.canvasPixelBytes} bytes of pixels`);
      const crop = new Uint8ClampedArray(w * h * 4);
      for (let row = 0; row < h; row++) {
        const from = ((y + row) * image.width + x) * 4;
        crop.set(image.data.subarray(from, from + w * 4), row * w * 4);
      }
      command(); push(OP.PUT_IMAGE, pixels.length, Math.trunc(dx) + x, Math.trunc(dy) + y, w, h);
      pixels.push(crop);
    },
    get strokeStyle() { return shownPaint(state.stroke); }, set strokeStyle(value) { setPaint('stroke', 'strokeStyle', value); },
    get globalAlpha() { return state.alpha; },
    set globalAlpha(value) { if (typeof value === 'number' && value >= 0 && value <= 1) state.alpha = value; },
    get lineWidth() { return state.width; },
    set lineWidth(value) { if (typeof value === 'number' && value > 0 && value <= LINE_WIDTH) state.width = value; },
    get lineCap() { return caps[state.cap]; },
    set lineCap(value) { const at = caps.indexOf(value); if (at >= 0) state.cap = at; },
    get lineJoin() { return joins[state.join]; },
    set lineJoin(value) { const at = joins.indexOf(value); if (at >= 0) state.join = at; },
    get font() { return state.font.shown; },
    set font(value) {
      const parsed = parseFont(value);
      const font = parsed.kind === 'font' ? canvasFont(parsed) : parsed;
      if (font.kind) { ignored('font', value, font); return; }
      // The shorthand also sets the stretch and caps it names, as the standard's font setter does.
      state.font = font;
      state.stretch = Object.keys(stretches).find(key => stretches[key] === parsed.stretch) ?? 'normal';
      state.caps = parsed.variantCaps === 'small-caps' ? 1 : 0;
    },
    get textAlign() { return aligns[state.align]; },
    set textAlign(value) { const at = aligns.indexOf(value); if (at >= 0) state.align = at; },
    get textBaseline() { return baselines[state.baseline]; },
    set textBaseline(value) { const at = baselines.indexOf(value); if (at >= 0) state.baseline = at; },
    get direction() { return directions[state.direction]; },
    set direction(value) { const at = directions.indexOf(value); if (at >= 0) state.direction = at; },
    get imageSmoothingEnabled() { return state.smooth; },
    set imageSmoothingEnabled(value) { state.smooth = Boolean(value); },
    get imageSmoothingQuality() { return qualities[state.quality]; },
    set imageSmoothingQuality(value) { const at = qualities.indexOf(value); if (at >= 0) state.quality = at; },
    get globalCompositeOperation() { return composites[state.composite]; },
    set globalCompositeOperation(value) {
      const at = composites.indexOf(value);
      if (at >= 0) state.composite = at;
      else ignored('globalCompositeOperation', value, unsupportedComposites.includes(value)
        ? { kind: 'unsupported', message: `VIEW_CANVAS: '${value}' is a compositing keyword the canvas does not draw` }
        : { kind: 'invalid', message: `VIEW_CANVAS: ${show(value)} is not a compositing operation` });
    },
    get letterSpacing() { return state.letterSpacing.shown; },
    set letterSpacing(value) { const parsed = spacing(value); if (parsed) state.letterSpacing = parsed; },
    get wordSpacing() { return state.wordSpacing.shown; },
    set wordSpacing(value) { const parsed = spacing(value); if (parsed) state.wordSpacing = parsed; },
    get fontKerning() { return kernings[state.kerning]; },
    set fontKerning(value) { const at = kernings.indexOf(value); if (at >= 0) state.kerning = at; },
    get fontStretch() { return state.stretch; },
    set fontStretch(value) { if (Object.hasOwn(stretches, value)) state.stretch = value; },
    get fontVariantCaps() { return variantCaps[state.caps]; },
    set fontVariantCaps(value) { const at = variantCaps.indexOf(value); if (at >= 0) state.caps = at; },
    get textRendering() { return renderings[state.rendering]; },
    set textRendering(value) { const at = renderings.indexOf(value); if (at >= 0) state.rendering = at; },
    measureText(value) {
      const text = String(value).replace(/[\t\n\f\r]/g, ' ');
      return metrics(measured(state.font, textStyleOf(state), state.direction === 1 ? 1 : 0, text), state);
    },
    isPointInPath(...args) {
      const { path, x, y, rule } = hitArgs(args, 'isPointInPath');
      const evenodd = ruleOf(rule, 'isPointInPath');
      if (!Number.isFinite(x) || !Number.isFinite(y)) return false;
      return pointInPath(hitPath(path), x, y, evenodd === 1);
    },
    isPointInStroke(...args) {
      const { path, x, y } = hitArgs(args, 'isPointInStroke');
      if (!Number.isFinite(x) || !Number.isFinite(y)) return false;
      const { width, cap, join, miter, dash, dashOffset } = state;
      return pointInStroke(hitPath(path), x, y, { width, cap, join, miter, dash, dashOffset }, state.matrix);
    },
    // A LingXia extension: one polyline of `[x, y, …]` in one command, stroked as it stands.
    lines(xy) {
      const values = marksOf(xy, 2, 'lines');
      if (values.length < 4) return;
      sync(true); command(); push(OP.LINES, values.length / 2); pushAll(values);
    },
    reset() {
      while (nativeDepth) { nativeDepth--; command(); push(OP.RESTORE); }
      depth = 0; stack.length = 0; clips.length = 0; matrixDirty = false; clipsDirty = false;
      defaultPath = []; defaultPathMatrix = IDENTITY;
      command(); push(OP.RESET);
      state = initial(defaultPaint); sent = initial(defaultPaint);
      pathFrom = { at: length, matrix: IDENTITY, stack: [] };
    },
    // A string is an image path or URL, as `<image src>` takes, and draws once loaded; a bitmap
    // or canvas draws its pixels as they are at the call.
    drawImage(src, ...args) {
      if (args.length !== 2 && args.length !== 4 && args.length !== 8)
        throw thrown('TypeError', `drawImage takes 3, 5 or 9 arguments; got ${args.length + 1}`);
      const named = typeof src === 'string';
      if (!named && !(src instanceof ImageBitmap || src instanceof OffscreenCanvas))
        throw thrown('TypeError', `VIEW_CANVAS: drawImage takes an image source string, an ImageBitmap or an OffscreenCanvas; got ${show(src)}`);
      if (named && (!src.length || utf8(src) > limits.sourceBytes || src.includes('\0'))) throw canvasError('VIEW_CANVAS: drawImage takes a source of 1..8192 bytes');
      if (!all(args)) return;
      let slot;
      if (!named) {
        // A bitmap's pixels never change: one hold serves the stream.
        const known = src instanceof ImageBitmap && bitmapId(src) ? bitmapsHeld.get(src) : undefined;
        if (known !== undefined) slot = known;
        else {
          const token = holdImage(src, 'drawImage');
          // A canvas with no context is transparent black: over the destination it changes
          // nothing; other operators (copy, source-in, destination-in…) still act on its rectangle.
          if (!token) {
            if (state.composite !== 0) {
              const [dx, dy, dw, dh] = args.length === 2 ? [args[0], args[1], src.width, src.height]
                : args.length === 4 ? args : args.slice(4);
              this.save();
              this.fillStyle = '#00000000';
              this.fillRect(dx, dy, dw, dh);
              this.restore();
            }
            return;
          }
          owned.push(token);
          slot = heldSlot(token);
          if (src instanceof ImageBitmap) bitmapsHeld.set(src, slot);
        }
      }
      ensureMatrix();
      syncEffects();
      // 0 draws pixels square; 1 to 3 smooth at the quality's low, medium or high.
      const smoothing = state.smooth ? 1 + state.quality : 0;
      if (smoothing !== sent.smoothing) { command(); push(OP.SMOOTHING, sent.smoothing = smoothing); }
      // Native reads the source rectangle first, then the destination's corner and size.
      const form = args.length === 2 ? 0 : args.length === 4 ? 1 : 2;
      command(); push(named ? OP.DRAW_IMAGE : OP.DRAW_BITMAP, named ? textOf(src) : slot, form, ...args);
    },
    fillText(value, x, y, maxWidth) { text(OP.FILL_TEXT, value, x, y, maxWidth); },
    strokeText(value, x, y, maxWidth) { text(OP.STROKE_TEXT, value, x, y, maxWidth); },
    get miterLimit() { return state.miter; },
    set miterLimit(value) { if (finite(value) && value > 0) state.miter = value; },
    get lineDashOffset() { return state.dashOffset; },
    set lineDashOffset(value) { if (finite(value)) state.dashOffset = value; },
    getLineDash() { return [...state.dash]; },
    setLineDash(segments) {
      if (!Array.isArray(segments)) throw thrown('TypeError', 'setLineDash takes an array of lengths');
      if (segments.length > DASHES) throw canvasError(`VIEW_CANVAS: setLineDash takes up to ${DASHES} lengths`);
      if (segments.some(v => typeof v !== 'number' || !Number.isFinite(v) || v < 0 || v > COORD)) return;
      // An odd list repeats once, as on the web.
      const dash = segments.length % 2 ? [...segments, ...segments] : [...segments];
      if (dash.length > DASHES) throw canvasError(`VIEW_CANVAS: setLineDash takes up to ${DASHES} lengths`);
      state.dash = dash.every(v => v === 0) ? solid : dash;
    },
    save() {
      if (depth >= SAVE_DEPTH) throw canvasError(`VIEW_CANVAS: save nests at most ${SAVE_DEPTH} deep`);
      ensureMatrix();
      depth++; nativeDepth++;
      stack.push([state, sent, clips.length]); state = { ...state }; sent = { ...sent };
      command(); push(OP.SAVE);
    },
    restore() {
      // An unmatched restore does nothing, as on the web.
      if (!depth) return;
      depth--;
      const [prevState, prevSent, savedClips] = stack.pop();
      state = prevState;
      clips.length = savedClips;
      if (nativeDepth > 0) {
        nativeDepth--;
        command(); push(OP.RESTORE);
        if (prevSent) sent = prevSent;
        else { sent = initial(defaultPaint); matrixDirty = true; }
      } else {
        sent = initial(defaultPaint);
        matrixDirty = !isIdentity(state.matrix);
        clipsDirty = clips.length > 0;
      }
    },
    translate(x, y) { transform(OP.TRANSFORM, [1, 0, 0, 1, x, y]); },
    scale(x, y) { transform(OP.TRANSFORM, [x, 0, 0, y, 0, 0]); },
    rotate(angle) { if (finite(angle)) transform(OP.TRANSFORM, [Math.cos(angle), Math.sin(angle), -Math.sin(angle), Math.cos(angle), 0, 0]); },
    transform(a, b, c, d, e, f) { transform(OP.TRANSFORM, [a, b, c, d, e, f]); },
    setTransform(a = {}, b, c, d, e, f) {
      if (typeof a !== 'object' || a === null) { transform(OP.SET_TRANSFORM, [a, b, c, d, e, f]); return; }
      // A 2D matrix init: `a`..`f` or their `m11`..`m42` names, the identity where left out.
      transform(OP.SET_TRANSFORM, matrixInit(a));
    },
    getTransform() {
      const [a, b, c, d, e, f] = state.matrix;
      return Object.freeze({ a, b, c, d, e, f, m11: a, m12: b, m21: c, m22: d, m41: e, m42: f, is2D: true, isIdentity: a === 1 && b === 0 && c === 0 && d === 1 && e === 0 && f === 0 });
    },
    resetTransform() { transform(OP.SET_TRANSFORM, [...IDENTITY]); },
    beginPath() {
      command(); push(OP.BEGIN_PATH);
      defaultPath = []; defaultPathMatrix = IDENTITY;
      pathFrom = { at: length, matrix: state.matrix, stack: stack.map(([saved]) => saved.matrix) };
    },
    ...path,
    fill(...args) {
      const shape = args[0] instanceof Path2D ? args.shift() : null;
      const rule = ruleOf(args[0] ?? 'nonzero', 'fill');
      sync(false);
      if (shape) { const index = definePath(shape); command(); push(OP.FILL_PATH, index, rule); }
      else { command(); push(OP.FILL, rule); }
    },
    stroke(shape) {
      if (shape !== undefined && !(shape instanceof Path2D)) throw thrown('TypeError', 'stroke takes a Path2D');
      sync(true);
      if (shape) { const index = definePath(shape); command(); push(OP.STROKE_PATH, index); }
      else { command(); push(OP.STROKE); }
    },
    clip(...args) {
      const shape = args[0] instanceof Path2D ? args.shift() : null;
      const rule = ruleOf(args[0] ?? 'nonzero', 'clip');
      ensureMatrix();
      if (shape) {
        const index = definePath(shape); command(); push(OP.CLIP_PATH, index, rule);
        clips.push({ ops: pathData(shape).ops.slice(), matrix: state.matrix, rule });
      } else {
        command(); push(OP.CLIP, rule);
        clips.push({ ops: defaultPath.slice(), matrix: IDENTITY, rule });
      }
    },
    fillRect(x, y, w, h) { if (all([x, y, w, h])) { sync(false); op(OP.FILL_RECT, x, y, w, h); } },
    strokeRect(x, y, w, h) { if (all([x, y, w, h])) { sync(true); op(OP.STROKE_RECT, x, y, w, h); } },
    // Neither alpha nor color applies: it erases to transparent, within the transform and clips.
    clearRect(x, y, w, h) { op(OP.CLEAR_RECT, x, y, w, h); },
    points(xy, radius) {
      if (typeof radius !== 'number' || !Number.isFinite(radius) || radius <= 0 || radius > RADIUS)
        throw canvasError(`VIEW_CANVAS: points takes a radius above 0, up to ${RADIUS}`);
      const values = marksOf(xy, 2, 'points');
      if (!values.length) return;
      sync(false); command(); push(OP.POINTS, radius, values.length / 2); pushAll(values);
    },
    rects(xywh) {
      const values = marksOf(xywh, 4, 'rects');
      if (!values.length) return;
      sync(false); command(); push(OP.RECTS, values.length / 4); pushAll(values);
    },
  };
  const ctx = target ? Object.defineProperties(target, Object.getOwnPropertyDescriptors(members)) : Object.freeze(members);
  const clearStream = (discard = true) => {
    if (discard) releaseHeld(owned);
    holds = []; holdIndex = new Map(); owned = []; bitmapsHeld = new Map();
    ops = new Float64Array(256); length = 0;
    styles = []; styleIndex = new Map();
    texts = []; textIndex = new Map(); textBytes = 0;
    pixels = []; pixelBytes = 0;
    defined = new Map(); definitions = 0;
    patternsSent = new Map(); patternCount = 0;
    paths = new Map(); pathCount = 0;
    commands = 0; marks = 0; styleBytes = 0; relative = false;
    pathFrom = { at: 0, matrix: state.matrix, stack: stack.map(([saved]) => saved.matrix) };
  };
  const take = () => {
    if (!length) return null;
    while (nativeDepth) { nativeDepth--; command(); push(OP.RESTORE); }
    const out = Object.freeze({ ops: ops.slice(0, length), styles: Object.freeze(styles), texts: Object.freeze(texts), pixels: Object.freeze(pixels), held: Float64Array.from(holds), owned: Object.freeze(owned), commands, marks, textBytes, relative });
    clearStream(false);
    sent = initial(defaultPaint);
    for (let i = 0; i < stack.length; i++) stack[i][1] = null;
    matrixDirty = !isIdentity(state.matrix);
    clipsDirty = clips.length > 0;
    return out;
  };
  const resetAll = () => {
    depth = 0; nativeDepth = 0; stack.length = 0; clips.length = 0;
    matrixDirty = false; clipsDirty = false;
    defaultPath = []; defaultPathMatrix = IDENTITY;
    state = initial(defaultPaint); sent = initial(defaultPaint);
    clearStream();
  };
  return { ctx, take, resetAll, hasPending: () => length > 0 };
}

/** Records one paint callback from the default paint state; `args` follow the context. */
export function record(paintFn, ...args) {
  const { ctx, take, resetAll } = createRecorder();
  try {
    paintFn(ctx, ...args);
    return take() ?? Object.freeze({ ops: new Float64Array(0), styles: Object.freeze([]), texts: Object.freeze([]), pixels: Object.freeze([]), held: new Float64Array(0), owned: Object.freeze([]), commands: 0, marks: 0, textBytes: 0, relative: false });
  } catch (error) {
    resetAll();
    throw error;
  }
}

const sameDrawing = (a, b) => {
  if (a === b) return true;
  if (!a || !b || a.ops.length !== b.ops.length || a.styles.length !== b.styles.length || a.texts.length !== b.texts.length) return false;
  // Pixels are never compared: a put or a held bitmap sends again.
  if (a.pixels.length || b.pixels.length || a.held.length || b.held.length) return false;
  for (let i = 0; i < a.styles.length; i++) if (a.styles[i] !== b.styles[i]) return false;
  for (let i = 0; i < a.texts.length; i++) if (a.texts[i] !== b.texts[i]) return false;
  for (let i = 0; i < a.ops.length; i++) if (a.ops[i] !== b.ops[i]) return false;
  return true;
};

// Ids are never reused in an isolate, so a drawing for a canvas that is gone cannot reach another.
let nextCanvas = 1;
// Drawings waiting for native, in order: `[id, append, ops, styles, texts, pixels, held, owned]`.
let queue = [], queuedWork = 0;
// A pixel weighs a sixteenth of a number against the frame's budget: it is copied, not decoded.
const workOf = entry => entry[2].length + entry[5].reduce((sum, bytes) => sum + bytes.length / 64, 0);
// What may wait across frames before a drawing is refused, not deferred.
const QUEUED = 8;

function enqueue(id, append, drawing) {
  if (!append) {
    // A replacement supersedes whatever this canvas still had waiting.
    for (const entry of queue) if (entry[0] === id) releaseHeld(entry[7]);
    queue = queue.filter(entry => entry[0] !== id);
    queuedWork = queue.reduce((sum, entry) => sum + workOf(entry), 0);
  }
  const entry = [id, append ? 1 : 0, drawing.ops, drawing.styles, drawing.texts, drawing.pixels, drawing.held, drawing.owned];
  if (queuedWork + workOf(entry) > limits.canvasWork * QUEUED) {
    releaseHeld(drawing.owned);
    throw over(`VIEW_CANVAS: more than ${QUEUED} frames of canvas drawing are waiting`);
  }
  queue.push(entry);
  queuedWork += workOf(entry);
  globalThis.__lingxiaCanvasQueued?.();
}

/**
 * The drawings recorded since the last call, for native to decode and paint: those within the
 * frame's `canvasWork`, at least one. The rest wait, in order, for the next frame.
 */
export function takeCanvas() {
  let work = 0, count = 0;
  while (count < queue.length && (count === 0 || work + workOf(queue[count]) <= limits.canvasWork)) work += workOf(queue[count++]);
  const taken = queue.slice(0, count);
  queue = queue.slice(count);
  queuedWork = queue.reduce((sum, entry) => sum + workOf(entry), 0);
  if (queue.length) globalThis.__lingxiaCanvasQueued?.();
  // A picture waits for its canvas's own drawings: the ones taken now land before it is asked.
  const ready = held.filter(([id]) => !queue.some(entry => entry[0] === id));
  if (ready.length) {
    held = held.filter(picture => !ready.includes(picture));
    for (const [, send] of ready) send();
  }
  return taken;
}

// A canvas's own state, on the cell of its handle or of its element: `size` is null until laid
// out; `clock` is its `paintFrame` time and the frame time it was last delivered at.
const canvasOf = (cell, name) => cell.canvas ??= { id: nextCanvas++, name, size: null, shown: null, clock: null, waiting: [], warned: false };
// A site keyed by position (`#1`) or call order (`~1`) has no name worth showing.
const named = canvas => canvas.name === undefined || /^[#~]/.test(canvas.name.split('/').pop()) ? 'a canvas' : `canvas ${JSON.stringify(canvas.name)}`;

function replace(canvas, drawing, force = false) {
  // Relative font sizes resolve natively against the element, whose size may have changed.
  if (!force && !drawing.relative && sameDrawing(drawing, canvas.shown)) return;
  enqueue(canvas.id, false, drawing);
  canvas.shown = drawing;
}

// Limits bound one append: native flattens what the canvas already shows.
function add(canvas, drawing) {
  if (!drawing.ops.length) return;
  enqueue(canvas.id, true, drawing);
  canvas.shown = null;
}

// A recording past a limit keeps the previous picture and is reported once; it never throws
// into render or a handler. Author errors and the standard's throws still throw.
function withinLimits(canvas, what, run) {
  try { run(); } catch (error) {
    if (!error?.[LIMIT]) throw error;
    const key = `limit\0${canvas.id}\0${what}\0${error.message}`;
    if (reported.has(key)) return;
    if (reported.size < REPORTED) reported.add(key);
    fail(`VIEW_CANVAS: ${what} of ${named(canvas)} was not shown, the previous picture stays: ${error.message}`);
  }
}

const paintNow = (canvas, paintFn, force = false, what = 'paint') =>
  withinLimits(canvas, what, () => replace(canvas, recordFor(canvas, paintFn, canvas.size), force));
const appendNow = (canvas, paintFn) => withinLimits(canvas, 'append', () => add(canvas, recordFor(canvas, paintFn, canvas.size)));

// The committed render's canvases (cell → `{ paint, paintFrame, rate, failed }`): those whose element
// is on the page. Native hears which of them animate.
let committed = new Map(), sentAnimating = '';

const animated = entry => typeof entry?.paintFrame === 'function' && !entry.failed;
// A frame shows instead of `paint` once one was delivered.
const framing = (entry, canvas) => animated(entry) && canvas.clock !== null;

function publishAnimating() {
  const ids = [];
  for (const [cell, entry] of committed) if (animated(entry)) ids.push(cell.canvas.id);
  const sent = ids.join(',');
  if (sent === sentAnimating) return;
  sentAnimating = sent;
  globalThis.__lingxiaCanvasAnimating?.(sent);
}

const fail = message => globalThis.__lingxiaCanvasFailed?.(message.slice(0, 2048));
const messageOf = error => error instanceof Error ? error.message : String(error);

/** The cell a `<canvas>` element draws through: its `ref` handle's, else one of its own. */
export function canvasCell(props, identity) {
  // A WebGPU canvas's ref is a useElement handle, which holds no canvas state.
  return canvasSource(props.ref) ?? cellOf(local(identity, null, 'canvas-element')).cell;
}

/** Resolves a `<canvas>` in render: its id on the wire, its props for frames and layout. */
export function resolveCanvas(props, identity, gpu) {
  const { paint, paintFrame, frameRate } = props;
  if (paint !== undefined && typeof paint !== 'function') throw Error('VIEW_CANVAS: paint takes a function (ctx, size) => void');
  if (paintFrame !== undefined && typeof paintFrame !== 'function') throw Error('VIEW_CANVAS: paintFrame takes a function (ctx, frame) => void');
  if (frameRate !== undefined && !(typeof frameRate === 'number' && frameRate > 0 && frameRate <= 1000))
    throw Error('VIEW_CANVAS: frameRate takes frames a second, above 0');
  const cell = canvasCell(props, identity);
  const canvas = canvasOf(cell, props.ref === undefined ? undefined : cell.canvas?.name);
  const { candidate } = render;
  const held = committed.get(cell);
  // Only a new `paintFrame` restarts one that threw.
  // A WebGPU canvas's frames reach the compositor under its id.
  if (gpu) gpu.id = canvas.id;
  const entry = { paint, paintFrame, rate: frameRate ?? 0, failed: paintFrame !== undefined && held?.paintFrame === paintFrame && held.failed, gpu };
  // Every open component records it, so a subtree recalled without running keeps it.
  for (const set of [candidate.canvases, ...render.frames.map(frame => frame.canvases)]) set.set(cell, entry);
  if (paint) {
    // Text in the picture follows the system text size.
    noteEnv('textScale');
    if (canvas.size && !framing(entry, canvas)) paintNow(canvas, paint);
  }
  return canvas.id;
}

/** Takes the waiting drawings of canvases that are not on the page out of the queue. */
function dropLeft() {
  if (!queue.length) return;
  const ids = new Set();
  for (const [cell] of committed) ids.add(cell.canvas.id);
  const kept = queue.filter(entry => ids.has(entry[0]));
  if (kept.length === queue.length) return;
  for (const entry of queue) if (!ids.has(entry[0])) releaseHeld(entry[7]);
  queue = kept;
  queuedWork = queue.reduce((sum, entry) => sum + workOf(entry), 0);
}

export function commitCanvases(candidates, mounted) {
  const next = new Map();
  for (const [cell, entry] of candidates ?? []) if (mounted.has(cell)) next.set(cell, entry);
  // A canvas that left, or whose `paintFrame` went away, starts its clock at 0 again.
  for (const [cell] of committed) if (!animated(next.get(cell))) cell.canvas.clock = null;
  // Native keeps nothing of a canvas that left, so it paints anew if it comes back.
  for (const canvases of [committed, candidates ?? []]) for (const [cell] of canvases) if (!next.has(cell) && cell.canvas) cell.canvas.shown = null;
  committed = next;
  dropLeft();
  commitGpuCanvases(next);
  publishAnimating();
}

/** The content box a canvas was laid out at: `paint` and drawings waiting for a size run now. */
export function canvasLayout(cell, width, height, scale) {
  if (cell?.canvasKind === 'webgpu') return gpuCanvasLayout(cell, width, height, scale);
  const canvas = cell?.canvas;
  if (!canvas || !Number.isFinite(width) || !Number.isFinite(height)) return;
  if (canvas.size?.width === width && canvas.size?.height === height) return;
  canvas.size = Object.freeze({ width, height });
  const entry = committed.get(cell) ?? render.candidate?.canvases?.get(cell);
  if (entry?.paint && !framing(entry, canvas)) paintNow(canvas, entry.paint);
  const waiting = canvas.waiting;
  canvas.waiting = [];
  for (const [append, paintFn] of waiting)
    if (append) appendNow(canvas, paintFn); else paintNow(canvas, paintFn, false, 'draw');
}

const SLACK_MS = 2, DELTA_MS = 100;
const earliest = (due, at) => due < 0 ? at : Math.min(due, at);

/**
 * Native, before each frame: `time` is the frame's time in ms, `ids` the animated canvases it
 * shows. With `firstOnly` (a still test page) only a canvas that never had a frame gets one.
 * Answers when a frame is next due in the same time, 0 for the next frame, -1 for none.
 */
export function canvasFrame(time, ids, firstOnly = false) {
  let due = -1, stopped = false;
  if (render.active || typeof time !== 'number' || !Number.isFinite(time) || !Array.isArray(ids) || !ids.length) return due;
  const shown = new Set(ids);
  for (const [cell, entry] of committed) {
    const canvas = cell.canvas;
    if (!animated(entry) || !shown.has(canvas.id)) continue;
    // Its first frame waits for a size.
    if (!canvas.size) { due = earliest(due, 0); continue; }
    const { clock } = canvas;
    if (clock && firstOnly) continue;
    const period = entry.rate ? 1000 / entry.rate : 0;
    if (clock && period && time < clock.at + period - SLACK_MS) { due = earliest(due, clock.at + period - SLACK_MS); continue; }
    const delta = clock ? Math.min(Math.max(time - clock.at, 0), DELTA_MS) : 0;
    const frame = Object.freeze({ width: canvas.size.width, height: canvas.size.height, timeMs: (clock?.time ?? 0) + delta, deltaMs: delta });
    try {
      replace(canvas, recordFor(canvas, entry.paintFrame, frame));
    } catch (error) {
      if (error?.[LIMIT]) {
        // The picture stays; the next frame tries again.
        withinLimits(canvas, 'paintFrame', () => { throw error; });
        if (!firstOnly) due = earliest(due, 0);
        continue;
      }
      entry.failed = stopped = true;
      fail(`VIEW_CANVAS: paintFrame of ${named(canvas)} threw and stopped until a render passes a new one: ${messageOf(error)}`);
      if (entry.paint) {
        try { paintNow(canvas, entry.paint); } catch (cause) { fail(`VIEW_CANVAS: paint of ${named(canvas)} threw: ${messageOf(cause)}`); }
      }
      continue;
    }
    canvas.clock = { time: frame.timeMs, at: time };
    if (!firstOnly) due = earliest(due, period ? time + period - SLACK_MS : 0);
  }
  if (stopped) publishAnimating();
  return due;
}

/**
 * Native, outside render: repaints from `paint` the canvases in `ids` (all with `null`) once a font
 * loaded or a canvas's font size changed, so text and measurements follow; sent even if unchanged.
 */
export function canvasRepaint(ids) {
  if (render.active) return;
  const wanted = Array.isArray(ids) ? new Set(ids) : null;
  for (const [cell, entry] of committed) {
    const canvas = cell.canvas;
    if (wanted && !wanted.has(canvas.id)) continue;
    if (!entry.paint || !canvas.size || framing(entry, canvas)) continue;
    try { paintNow(canvas, entry.paint, true); } catch (error) { fail(`VIEW_CANVAS: paint of ${named(canvas)} threw: ${messageOf(error)}`); }
  }
}

export function resetCanvas() {
  for (const entry of queue) releaseHeld(entry[7]);
  queue = []; queuedWork = 0; held = []; committed = new Map(); reported = new Set(); publishAnimating();
  resetGpuCanvases();
  for (const [, pending] of pictures) pending.reject(Object.assign(Error('VIEW_CANVAS: the page was reset before the picture was ready'), { code: 'VIEW_CANVAS' }));
  pictures.clear();
}

// `toImage` requests waiting for native, by token; `[id, send]` for those whose canvas still has
// drawings queued, sent once those are taken.
const pictures = new Map();
let held = [];
let nextPicture = 1;
const PICTURE_TYPES = { png: 0, jpeg: 1 };

/** Native: a picture was written to `path`, or failed with `error`. */
export function canvasPicture(token, path, error) {
  const pending = pictures.get(token);
  if (!pending) return;
  pictures.delete(token);
  if (typeof path === 'string') pending.resolve(path);
  else pending.reject(Object.assign(Error(String(error ?? 'VIEW_CANVAS: the picture failed')), { code: 'VIEW_CANVAS' }));
}

function toImage(canvas, options = {}) {
  if (options === null || typeof options !== 'object') throw thrown('TypeError', 'toImage takes { scale?, type?, quality? }');
  const { scale, type = 'png', quality = 0.92 } = options;
  if (scale !== undefined && !(typeof scale === 'number' && scale > 0 && scale <= 4)) throw thrown('RangeError', 'toImage takes a scale above 0, up to 4');
  if (!Object.hasOwn(PICTURE_TYPES, type)) throw thrown('TypeError', `toImage takes type 'png' or 'jpeg'; got ${show(type)}`);
  if (!(typeof quality === 'number' && quality >= 0 && quality <= 1)) throw thrown('RangeError', 'toImage takes a quality from 0 to 1');
  const ask = globalThis.__lingxiaCanvasToImage;
  if (typeof ask !== 'function') return Promise.reject(Object.assign(Error('VIEW_CANVAS: toImage needs the native renderer'), { code: 'VIEW_CANVAS' }));
  const token = nextPicture++;
  const promise = new Promise((resolve, reject) => pictures.set(token, { resolve, reject }));
  const send = () => {
    if (ask(token, canvas.id, scale ?? 0, PICTURE_TYPES[type], quality) === false)
      canvasPicture(token, null, 'VIEW_CANVAS: toImage: the page is hidden');
  };
  if (queue.some(entry => entry[0] === canvas.id)) held.push([canvas.id, send]);
  else send();
  return promise;
}

export function useCanvas() {
  if (arguments.length) throw Error('VIEW_CANVAS: useCanvas takes no arguments');
  const key = hookKey('useCanvas');
  const binding = local(key, null, 'canvas');
  const { cell } = cellOf(binding);
  if (cell.handle) return cell.handle;
  const canvas = canvasOf(cell, key);
  cell.elementName = siteName(key);
  // From handlers only; on a canvas whose element has left, it does nothing.
  const reach = what => {
    if (render.active) throw Error(`VIEW_CANVAS: ${what} runs in a handler; in render, pass the picture as the <canvas> paint prop`);
    if (committed.has(cell) || render.candidate?.canvases?.has(cell)) return true;
    if (!canvas.warned) {
      canvas.warned = true;
      globalThis.__lingxiaWarn?.(`VIEW_CANVAS: ${what} on ${named(canvas)} did nothing: its <canvas> is not on the page`);
    }
    return false;
  };
  const handle = cell.handle = Object.freeze(Object.defineProperties({
    draw(paintFn) {
      if (typeof paintFn !== 'function') throw Error('VIEW_CANVAS: draw takes a function (ctx, size) => void');
      if (!reach('draw')) return;
      if (!canvas.size) { canvas.waiting = [[false, paintFn]]; return; }
      paintNow(canvas, paintFn, false, 'draw');
    },
    append(paintFn) {
      if (typeof paintFn !== 'function') throw Error('VIEW_CANVAS: append takes a function (ctx, size) => void');
      if (!reach('append')) return;
      if (!canvas.size) { canvas.waiting.push([true, paintFn]); return; }
      appendNow(canvas, paintFn);
    },
    // The picture as an image file, once every image it draws has loaded.
    toImage(options) {
      if (render.active) throw Error('VIEW_CANVAS: toImage runs in a handler, not in render');
      return toImage(canvas, options);
    },
  }, elementMembers(cell, () => named(canvas))));
  registerHandle(handle, cell, 'canvas');
  return handle;
}
