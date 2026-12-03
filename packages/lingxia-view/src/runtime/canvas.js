// `useCanvas(name)`: a recorded 2D drawing that a `<canvas>` shows. `draw` records the calls into a
// compact op stream (a Float64Array plus a colour table) that travels beside the frame: the element
// names only its canvas, so drawing again repaints that canvas without rendering the page.
import { local, cellOf, nextHookOrder } from './hooks.js';
import { render, page } from './state.js';
import { noteEnv } from './memo.js';
import { limits } from '../generated/contract.js';
import { parseColor, wireColor } from '../style/css-color.js';
import { parseFont, serializeFont, resolveWeight } from '../style/font.js';
import { COORD, IDENTITY, Path2D, finite, flatten, matrixInit, pathData, pathMethods, pointInPath, pointInStroke, thrown, times } from './canvas-path.js';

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
  CLIP_PATH: 48, LINES: 49, RESET: 50, TEXT_STYLE: 51,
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
const FONT_SIZE = 1e4;
const utf8 = text => { let n = 0; for (const ch of text) { const c = ch.codePointAt(0); n += c < 0x80 ? 1 : c < 0x800 ? 2 : c < 0x10000 ? 3 : 4; } return n; };

// A font as the FONT op carries it: size with its unit (px, em, rem, %) for native to resolve
// against the <canvas> element, declared families and one generic slot.
const FONT_UNITS = { px: 0, em: 1, rem: 2, '%': 3 };
const GENERIC_SLOT = { 'sans-serif': 'sans', 'system-ui': 'sans', 'ui-sans-serif': 'sans', 'ui-rounded': 'sans', emoji: 'sans',
  serif: 'serif', 'ui-serif': 'serif', cursive: 'serif', fantasy: 'serif', math: 'serif', fangsong: 'serif',
  monospace: 'mono', 'ui-monospace': 'mono' };
function canvasFont(parsed) {
  const { size, families } = parsed;
  if (!(size.value <= FONT_SIZE)) return { kind: 'unsupported', message: `UI_FONT: a canvas font is at most ${FONT_SIZE}${size.unit}` };
  const names = families.filter(family => !family.generic).map(family => family.name);
  if (names.some(name => name.includes('\n'))) return { kind: 'invalid', message: 'UI_FONT: a family name has a line break' };
  const generic = GENERIC_SLOT[families.find(family => family.generic)?.name] ?? 'sans';
  return Object.freeze({
    size: size.value, unit: FONT_UNITS[size.unit], weight: resolveWeight(parsed.weight, 400),
    style: parsed.style === 'italic' ? 1 : parsed.style === 'oblique' ? 2 : 0, angle: parsed.obliqueAngle ?? 0,
    family: [...names, generic].join('\n'), relative: size.unit !== 'px',
    shown: serializeFont(parsed, { lineHeight: false, parentWeight: 400 }),
  });
}
const defaultFont = canvasFont(parseFont('10px sans-serif'));
const show = value => { try { return (JSON.stringify(value) ?? typeof value).slice(0, 40); } catch { return typeof value; } };

const handles = new WeakMap(), sources = new WeakMap();

const canvasError = message => thrown('Error', message);

// An ignored colour or font is reported once per distinct value; the web ignores it silently.
let reported = new Set();
const REPORTED = 256;
function ignored(what, value, refusal) {
  const key = `${what}\0${typeof value === 'string' ? value : show(value)}`;
  if (reported.has(key)) return;
  if (reported.size < REPORTED) reported.add(key);
  const why = refusal.kind === 'unsupported' ? 'valid CSS, not supported' : 'invalid';
  fail(`UI_CANVAS: ${what} = ${show(value)} was ignored (${why}); the previous value stays. ${refusal.message}`);
}

/** A colour's wire form, or the refusal; `#rrggbb[aa]` travels inline, the rest in the table. */
function wirePaint(value) {
  if (typeof value !== 'string') return { kind: 'invalid', message: `UI_COLOR: a colour is a string, not ${value === null ? 'null' : typeof value}` };
  const parsed = parseColor(value);
  return wireColor(parsed) ?? parsed;
}
const packed = hex => parseInt(hex.slice(1, 7), 16) * 256 + (hex.length === 9 ? parseInt(hex.slice(7), 16) : 255);
// A fixed colour reads back as the web serialises it: alpha in the fewest digits that keep its byte.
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
function gradient(kind, geometry) {
  const name = `create${kind[0].toUpperCase()}${kind.slice(1)}Gradient`;
  if (geometry.some(v => typeof v !== 'number' || !Number.isFinite(v))) throw thrown('TypeError', `${name} takes finite numbers`);
  if (kind === 'radial' && (geometry[2] < 0 || geometry[5] < 0)) throw thrown('IndexSizeError', `${name} takes radii of 0 or more`);
  if (geometry.some(v => Math.abs(v) > COORD)) throw canvasError(`UI_CANVAS: a gradient's numbers are within ±${COORD}`);
  const data = { kind: KINDS[kind], geometry, stops: [], version: 0 };
  const object = Object.freeze({
    addColorStop(offset, color) {
      if (typeof offset !== 'number' || !Number.isFinite(offset)) throw thrown('TypeError', 'addColorStop takes a finite offset');
      if (offset < 0 || offset > 1) throw thrown('IndexSizeError', 'addColorStop takes an offset from 0 to 1');
      const wire = wirePaint(color);
      if (typeof wire !== 'string') throw thrown('SyntaxError', `addColorStop: ${show(color)} is not a colour the canvas takes. ${wire.message}`);
      if (data.stops.length >= GRADIENT_STOPS) throw canvasError(`UI_CANVAS: a gradient takes at most ${GRADIENT_STOPS} colour stops`);
      data.stops.push([offset, wire]);
      data.version++;
    },
  });
  gradients.set(object, data);
  return object;
}

// The paint state the stream has set natively, which save and restore carry as the context does.
const solid = Object.freeze([]);
const initial = () => ({
  fill: 'currentColor', stroke: 'currentColor', alpha: 1, width: 1, cap: 0, join: 0, miter: 10, dash: solid, dashOffset: 0, matrix: IDENTITY,
  font: defaultFont, align: 0, baseline: 3, direction: 2, rtl: 0, smooth: true, quality: 0, composite: 0,
  letterSpacing: noSpacing, wordSpacing: noSpacing, kerning: 0, stretch: 'normal', caps: 0, rendering: 0,
  // What native starts from: smoothing on at low quality, and no letter or word spacing.
  smoothing: 1, textStyle: '0,0,0,0,0,100,0',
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

/** Records one paint callback from the default paint state; `args` follow the context. */
export function record(paintFn, ...args) {
  // Grown by doubling, so a mark set of a quarter of a million numbers is no boxed array.
  let ops = new Float64Array(256), length = 0;
  const styles = [], styleIndex = new Map();
  const texts = [], textIndex = new Map();
  let textBytes = 0;
  const textOf = value => {
    let index = textIndex.get(value);
    if (index === undefined) {
      textBytes += utf8(value);
      if (textBytes > limits.canvasTextBytes) throw over(`UI_CANVAS: a drawing writes at most ${limits.canvasTextBytes} bytes of text`);
      textIndex.set(value, index = texts.length);
      texts.push(value);
    }
    return index;
  };
  // Gradients this stream defined, by object: the index and version it was sent at.
  const defined = new Map();
  let definitions = 0;
  let commands = 0, marks = 0, styleBytes = 0, depth = 0, relative = false;
  let state = initial(), sent = initial();
  const stack = [];
  // Where the current default path starts in the stream, for the isPointIn* hit tests.
  let pathFrom = { at: 0, matrix: IDENTITY, stack: [] };
  // Path2Ds this stream defined, by object: the index and version it was sent at.
  const paths = new Map();
  let pathCount = 0;
  const command = () => {
    if (++commands > limits.canvasOps) throw over(`UI_CANVAS: a drawing records at most ${limits.canvasOps} commands`);
  };
  // Arrays, not spread arguments: a mark set may hold a quarter of a million numbers.
  const pushAll = values => {
    const end = length + values.length;
    if (end > limits.canvasValues) throw over(`UI_CANVAS: a drawing records at most ${limits.canvasValues} numbers`);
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
      if (styleBytes > limits.canvasStyleBytes) throw over(`UI_CANVAS: a drawing names at most ${limits.canvasStyleBytes} bytes of colours`);
      styleIndex.set(value, index = styles.length);
      styles.push(value);
    }
    return index;
  };
  const version = value => gradients.get(value)?.version;
  // A gradient's definition goes ahead of the first fill that uses it, sorted as it paints.
  const define = value => {
    const data = gradients.get(value), known = defined.get(value);
    if (known?.version === data.version) return known.index;
    const stops = data.stops.map(([offset, color], at) => [offset, at, color]).sort((a, b) => a[0] - b[0] || a[1] - b[1]);
    const values = [OP.GRADIENT, data.kind, ...data.geometry, stops.length];
    // Each stop: offset, then 1 and packed RGBA inline, or 0 and a colour-table index.
    for (const [offset, , color] of stops) values.push(offset, ...(color.startsWith('#') ? [1, packed(color)] : [0, style(color)]));
    command(); pushAll(values);
    const index = definitions++;
    defined.set(value, { index, version: data.version });
    return index;
  };
  const ink = (value, colorOp, gradientOp, rgbaOp) => {
    const [code, arg] = gradients.has(value) ? [gradientOp, define(value)] : value.startsWith('#') ? [rgbaOp, packed(value)] : [colorOp, style(value)];
    command(); push(code, arg);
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
    if (state.alpha !== sent.alpha) { command(); push(OP.ALPHA, sent.alpha = state.alpha); }
    if (state.composite !== sent.composite) { command(); push(OP.COMPOSITE, sent.composite = state.composite); }
    if (!stroking) {
      if (state.fill !== sent.fill || version(state.fill) !== sent.fillVersion) {
        ink(state.fill, OP.FILL_STYLE, OP.FILL_GRADIENT, OP.FILL_RGBA);
        sent.fill = state.fill; sent.fillVersion = version(state.fill);
      }
      return;
    }
    if (state.stroke !== sent.stroke || version(state.stroke) !== sent.strokeVersion) {
      ink(state.stroke, OP.STROKE_STYLE, OP.STROKE_GRADIENT, OP.STROKE_RGBA);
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
  const op = (code, ...args) => { if (all(args)) { command(); push(code, ...args); } };
  const path = pathMethods((code, ...args) => { command(); push(code, ...args); });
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
      throw canvasError(`UI_CANVAS: a transform scales past ${SCALE} or moves past ${COORD}`);
    command(); push(code, ...matrix);
    state.matrix = next;
  };
  const marksOf = (values, stride, what) => {
    if (values === null || typeof values !== 'object' || typeof values.length !== 'number' || values.length % stride)
      throw canvasError(`UI_CANVAS: ${what} takes a flat list of numbers, ${stride} per mark`);
    const out = [];
    for (let i = 0; i < values.length; i += stride) {
      let ok = true;
      for (let j = 0; j < stride; j++) if (!finite(values[i + j])) ok = false;
      if (!ok) continue;
      for (let j = 0; j < stride; j++) out.push(values[i + j]);
    }
    marks += out.length / stride;
    if (marks > limits.canvasMarks) throw over(`UI_CANVAS: a drawing adds at most ${limits.canvasMarks} marks`);
    return out;
  };
  const setPaint = (key, what, value) => {
    if (gradients.has(value)) { state[key] = value; return; }
    const wire = wirePaint(value);
    if (typeof wire === 'string') state[key] = wire; else ignored(what, value, wire);
  };
  const ctx = Object.freeze({
    get fillStyle() { return shownPaint(state.fill); }, set fillStyle(value) { setPaint('fill', 'fillStyle', value); },
    createLinearGradient(x0, y0, x1, y1) { return gradient('linear', [x0, y0, x1, y1]); },
    createRadialGradient(x0, y0, r0, x1, y1, r1) { return gradient('radial', [x0, y0, r0, x1, y1, r1]); },
    createConicGradient(startAngle, x, y) { return gradient('conic', [startAngle, x, y]); },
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
        ? { kind: 'unsupported', message: `UI_CANVAS: '${value}' is a compositing keyword the canvas does not draw` }
        : { kind: 'invalid', message: `UI_CANVAS: ${show(value)} is not a compositing operation` });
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
      while (depth) { depth--; command(); push(OP.RESTORE); }
      stack.length = 0;
      command(); push(OP.RESET);
      state = initial(); sent = initial();
      pathFrom = { at: length, matrix: IDENTITY, stack: [] };
    },
    // The source is an image path or URL, as `<image src>` takes; it draws once loaded.
    drawImage(src, ...args) {
      if (args.length !== 2 && args.length !== 4 && args.length !== 8)
        throw thrown('TypeError', `drawImage takes 3, 5 or 9 arguments; got ${args.length + 1}`);
      if (typeof src !== 'string') throw thrown('TypeError', `UI_CANVAS: drawImage takes an image source string; got ${show(src)}`);
      if (!src.length || utf8(src) > limits.sourceBytes || src.includes('\0')) throw canvasError('UI_CANVAS: drawImage takes a source of 1..8192 bytes');
      if (!all(args)) return;
      if (state.alpha !== sent.alpha) { command(); push(OP.ALPHA, sent.alpha = state.alpha); }
      if (state.composite !== sent.composite) { command(); push(OP.COMPOSITE, sent.composite = state.composite); }
      // 0 draws pixels square; 1 to 3 smooth at the quality's low, medium or high.
      const smoothing = state.smooth ? 1 + state.quality : 0;
      if (smoothing !== sent.smoothing) { command(); push(OP.SMOOTHING, sent.smoothing = smoothing); }
      // Native reads the source rectangle first, then the destination's corner and size.
      command(); push(OP.DRAW_IMAGE, textOf(src), args.length === 2 ? 0 : args.length === 4 ? 1 : 2, ...args);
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
      if (segments.length > DASHES) throw canvasError(`UI_CANVAS: setLineDash takes up to ${DASHES} lengths`);
      if (segments.some(v => typeof v !== 'number' || !Number.isFinite(v) || v < 0 || v > COORD)) return;
      // An odd list repeats once, as on the web.
      const dash = segments.length % 2 ? [...segments, ...segments] : [...segments];
      if (dash.length > DASHES) throw canvasError(`UI_CANVAS: setLineDash takes up to ${DASHES} lengths`);
      state.dash = dash.every(v => v === 0) ? solid : dash;
    },
    save() {
      if (depth >= SAVE_DEPTH) throw canvasError(`UI_CANVAS: save nests at most ${SAVE_DEPTH} deep`);
      depth++;
      stack.push([state, sent]); state = { ...state }; sent = { ...sent };
      command(); push(OP.SAVE);
    },
    restore() {
      // An unmatched restore does nothing, as on the web.
      if (!depth) return;
      depth--; [state, sent] = stack.pop();
      command(); push(OP.RESTORE);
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
      if (shape) { const index = definePath(shape); command(); push(OP.CLIP_PATH, index, rule); }
      else { command(); push(OP.CLIP, rule); }
    },
    fillRect(x, y, w, h) { if (all([x, y, w, h])) { sync(false); op(OP.FILL_RECT, x, y, w, h); } },
    strokeRect(x, y, w, h) { if (all([x, y, w, h])) { sync(true); op(OP.STROKE_RECT, x, y, w, h); } },
    // Neither alpha nor colour applies: it erases to transparent, within the transform and clips.
    clearRect(x, y, w, h) { op(OP.CLEAR_RECT, x, y, w, h); },
    points(xy, radius) {
      if (typeof radius !== 'number' || !Number.isFinite(radius) || radius <= 0 || radius > RADIUS)
        throw canvasError(`UI_CANVAS: points takes a radius above 0, up to ${RADIUS}`);
      const values = marksOf(xy, 2, 'points');
      if (!values.length) return;
      sync(false); command(); push(OP.POINTS, radius, values.length / 2); pushAll(values);
    },
    rects(xywh) {
      const values = marksOf(xywh, 4, 'rects');
      if (!values.length) return;
      sync(false); command(); push(OP.RECTS, values.length / 4); pushAll(values);
    },
  });
  paintFn(ctx, ...args);
  while (depth) { depth--; command(); push(OP.RESTORE); }
  // A copy of the used part: a typed array cannot be frozen, and nothing else holds this one.
  return Object.freeze({ ops: ops.slice(0, length), styles: Object.freeze(styles), texts: Object.freeze(texts), commands, marks, textBytes, relative });
}

// What a drawing adds to `held`, the totals of the drawing it is appended to.
function holding(drawing, held) {
  const names = new Set(held?.names);
  let styleBytes = held?.styleBytes ?? 0;
  for (const name of drawing?.styles ?? []) if (!names.has(name)) { names.add(name); styleBytes += name.length; }
  return {
    commands: (held?.commands ?? 0) + (drawing?.commands ?? 0), values: (held?.values ?? 0) + (drawing?.ops.length ?? 0),
    marks: (held?.marks ?? 0) + (drawing?.marks ?? 0), names, styleBytes,
    textBytes: (held?.textBytes ?? 0) + (drawing?.textBytes ?? 0),
  };
}

const sameDrawing = (a, b) => {
  if (a === b) return true;
  if (!a || !b || a.ops.length !== b.ops.length || a.styles.length !== b.styles.length || a.texts.length !== b.texts.length) return false;
  for (let i = 0; i < a.styles.length; i++) if (a.styles[i] !== b.styles[i]) return false;
  for (let i = 0; i < a.texts.length; i++) if (a.texts[i] !== b.texts[i]) return false;
  for (let i = 0; i < a.ops.length; i++) if (a.ops[i] !== b.ops[i]) return false;
  return true;
};

// Ids are never reused in an isolate, so a drawing for a canvas that is gone cannot reach another.
let nextCanvas = 1;
// Drawings waiting for native, in order: `[id, append, ops, styles, texts]`.
let queue = [], queuedWork = 0;

function enqueue(id, append, drawing) {
  if (!append) {
    // A replacement supersedes whatever this canvas still had waiting.
    queue = queue.filter(entry => entry[0] !== id);
    queuedWork = queue.reduce((sum, entry) => sum + entry[2].length, 0);
  }
  if (queuedWork + drawing.ops.length > limits.canvasWork)
    throw over(`UI_CANVAS: the canvases of one frame send at most ${limits.canvasWork} numbers; draw less before the next frame`);
  queue.push([id, append ? 1 : 0, drawing.ops, drawing.styles, drawing.texts]);
  queuedWork += drawing.ops.length;
  globalThis.__lingxiaCanvasQueued?.();
}

/** The drawings recorded since the last call, for native to decode and paint. */
export function takeCanvas() { const taken = queue; queue = []; queuedWork = 0; return taken; }

// A canvas's own state, on the cell of its handle or of its element: `size` is null until laid
// out; `clock` is its `onFrame` time and the frame time it was last delivered at.
const canvasOf = (cell, name) => cell.canvas ??= { id: nextCanvas++, name, size: null, shown: null, held: holding(), clock: null, waiting: [], warned: false };
const named = canvas => canvas.name === undefined ? 'a canvas' : `canvas ${JSON.stringify(canvas.name)}`;

function replace(canvas, drawing, force = false) {
  // Relative font sizes resolve natively against the element, whose size may have changed.
  if (!force && !drawing.relative && sameDrawing(drawing, canvas.shown)) return;
  enqueue(canvas.id, false, drawing);
  canvas.shown = drawing;
  canvas.held = holding(drawing);
}

function add(canvas, drawing) {
  if (!drawing.ops.length) return;
  const held = holding(drawing, canvas.held);
  const over = held.commands > limits.canvasOps ? `${limits.canvasOps} commands`
    : held.values > limits.canvasValues ? `${limits.canvasValues} numbers`
    : held.marks > limits.canvasMarks ? `${limits.canvasMarks} marks`
    : held.styleBytes > limits.canvasStyleBytes ? `${limits.canvasStyleBytes} bytes of colours`
    : held.textBytes > limits.canvasTextBytes ? `${limits.canvasTextBytes} bytes of text` : '';
  if (over) throw canvasError(`UI_CANVAS: ${named(canvas)} holds at most ${over} across its appends; redraw it with draw`);
  enqueue(canvas.id, true, drawing);
  canvas.shown = null;
  canvas.held = held;
}

const paintNow = (canvas, paintFn, force = false) => replace(canvas, recordFor(canvas, paintFn, canvas.size), force);

// The committed render's canvases (cell → `{ paint, onFrame, rate, failed }`): those whose element
// is on the page. Native hears which of them animate.
let committed = new Map(), sentAnimating = '', lastSkipReport = -Infinity;

const animated = entry => typeof entry?.onFrame === 'function' && !entry.failed;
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
  if (props.ref === undefined) return cellOf(local(identity, null, 'canvas-element')).cell;
  const cell = sources.get(props.ref);
  if (!cell) throw Error('UI_CANVAS: ref takes the handle useCanvas() returns');
  return cell;
}

/** Resolves a `<canvas>` in render: its id on the wire, its props for frames and layout. */
export function resolveCanvas(props, identity) {
  const { paint, onFrame, frameRate } = props;
  if (paint !== undefined && typeof paint !== 'function') throw Error('UI_CANVAS: paint takes a function (ctx, size) => void');
  if (onFrame !== undefined && typeof onFrame !== 'function') throw Error('UI_CANVAS: onFrame takes a function (ctx, frame) => void');
  if (frameRate !== undefined && !(typeof frameRate === 'number' && frameRate > 0 && frameRate <= 1000))
    throw Error('UI_CANVAS: frameRate takes frames a second, above 0');
  const cell = canvasCell(props, identity);
  const canvas = canvasOf(cell, props.ref === undefined ? undefined : cell.canvas?.name);
  const { candidate } = render;
  if (candidate.canvases.has(cell)) throw Error(`UI_CANVAS: ${named(canvas)} is attached to two <canvas> elements; a useCanvas handle shows in one`);
  const held = committed.get(cell);
  // Only a new `onFrame` restarts one that threw.
  const entry = { paint, onFrame, rate: frameRate ?? 0, failed: onFrame !== undefined && held?.onFrame === onFrame && held.failed };
  // Every open component records it, so a subtree recalled without running keeps it.
  for (const set of [candidate.canvases, ...render.frames.map(frame => frame.canvases)]) set.set(cell, entry);
  if (paint) {
    // Text in the picture follows the system text size.
    noteEnv('textScale');
    if (canvas.size && !framing(entry, canvas)) paintNow(canvas, paint);
  }
  return canvas.id;
}

export function commitCanvases(canvases, mounted) {
  const next = new Map();
  for (const [cell, entry] of canvases ?? []) if (mounted.has(cell)) next.set(cell, entry);
  // A canvas that left, or whose `onFrame` went away, starts its clock at 0 again.
  for (const [cell] of committed) if (!animated(next.get(cell))) cell.canvas.clock = null;
  committed = next;
  publishAnimating();
}

/** The content box a canvas was laid out at: `paint` and drawings waiting for a size run now. */
export function canvasLayout(cell, width, height) {
  const canvas = cell?.canvas;
  if (!canvas || !Number.isFinite(width) || !Number.isFinite(height)) return;
  if (canvas.size?.width === width && canvas.size?.height === height) return;
  canvas.size = Object.freeze({ width, height });
  const entry = committed.get(cell) ?? render.candidate?.canvases?.get(cell);
  if (entry?.paint && !framing(entry, canvas)) paintNow(canvas, entry.paint);
  const waiting = canvas.waiting;
  canvas.waiting = [];
  for (const [append, paintFn] of waiting)
    if (append) add(canvas, recordFor(canvas, paintFn, canvas.size)); else paintNow(canvas, paintFn);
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
    const frame = Object.freeze({ width: canvas.size.width, height: canvas.size.height, time: (clock?.time ?? 0) + delta, delta });
    try {
      replace(canvas, recordFor(canvas, entry.onFrame, frame));
    } catch (error) {
      if (error?.[LIMIT]) {
        // The picture stays; the next frame tries again.
        if (time - lastSkipReport >= 1000) { lastSkipReport = time; fail(`UI_CANVAS: a frame of ${named(canvas)} was skipped: ${messageOf(error)}`); }
        if (!firstOnly) due = earliest(due, 0);
        continue;
      }
      entry.failed = stopped = true;
      fail(`UI_CANVAS: onFrame of ${named(canvas)} threw and stopped until a render passes a new one: ${messageOf(error)}`);
      if (entry.paint) {
        try { paintNow(canvas, entry.paint); } catch (cause) { fail(`UI_CANVAS: paint of ${named(canvas)} threw: ${messageOf(cause)}`); }
      }
      continue;
    }
    canvas.clock = { time: frame.time, at: time };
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
    try { paintNow(canvas, entry.paint, true); } catch (error) { fail(`UI_CANVAS: paint of ${named(canvas)} threw: ${messageOf(error)}`); }
  }
}

export function resetCanvas() { queue = []; queuedWork = 0; committed = new Map(); reported = new Set(); publishAnimating(); }

export function useCanvas(name) {
  const given = name;
  if (name === undefined) name = nextHookOrder('canvasOrder', 'UI_SCOPE: useCanvas outside render');
  else if (typeof name !== 'string' || !name.length || name.length > 64) throw Error('UI_CANVAS: useCanvas takes a name of 1..64 characters');
  const binding = local(name, null, 'canvas');
  const { cell } = cellOf(binding);
  let handle = handles.get(cell);
  if (handle) return handle;
  const canvas = canvasOf(cell, given);
  // From handlers only; on a canvas whose element has left, it does nothing.
  const reach = what => {
    if (render.active) throw Error(`UI_CANVAS: ${what} runs in a handler; in render, pass the picture as the <canvas> paint prop`);
    if (committed.has(cell) || render.candidate?.canvases?.has(cell)) return true;
    if (!canvas.warned) {
      canvas.warned = true;
      globalThis.__lingxiaWarn?.(`UI_CANVAS: ${what} on ${named(canvas)} did nothing: its <canvas> is not on the page`);
    }
    return false;
  };
  handle = Object.freeze({
    draw(paintFn) {
      if (typeof paintFn !== 'function') throw Error('UI_CANVAS: draw takes a function (ctx, size) => void');
      if (!reach('draw')) return;
      if (!canvas.size) { canvas.waiting = [[false, paintFn]]; return; }
      paintNow(canvas, paintFn);
    },
    append(paintFn) {
      if (typeof paintFn !== 'function') throw Error('UI_CANVAS: append takes a function (ctx, size) => void');
      if (!reach('append')) return;
      if (!canvas.size) { canvas.waiting.push([true, paintFn]); return; }
      add(canvas, recordFor(canvas, paintFn, canvas.size));
    },
  });
  handles.set(cell, handle); sources.set(handle, cell);
  return handle;
}
