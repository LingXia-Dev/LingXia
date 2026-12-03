// `useCanvas(name)`: a recorded 2D drawing that a `<canvas>` shows. `draw` records the calls into a
// compact op stream (a Float64Array plus a colour table) that travels beside the frame: the element
// names only its canvas, so drawing again repaints that canvas without rendering the page.
import { local, cellOf, nextHookOrder } from './hooks.js';
import { render, page } from './state.js';
import { noteRead } from './memo.js';
import { limits } from '../generated/contract.js';
import { isColorName } from '../style/color.js';

/** Op codes of the stream; native decodes the same table. */
export const OP = Object.freeze({
  SAVE: 0, RESTORE: 1, TRANSFORM: 2, SET_TRANSFORM: 3, ALPHA: 4, FILL_STYLE: 5, STROKE_STYLE: 6,
  LINE_WIDTH: 7, LINE_CAP: 8, LINE_JOIN: 9, LINE_DASH: 10, BEGIN_PATH: 11, MOVE: 12, LINE: 13,
  QUAD: 14, CUBIC: 15, ARC: 16, RECT: 17, ROUND_RECT: 18, CLOSE: 19, FILL: 20, STROKE: 21,
  CLIP: 22, FILL_RECT: 23, STROKE_RECT: 24, POINTS: 25, RECTS: 26, ELLIPSE: 27, ARC_TO: 28,
  MITER_LIMIT: 29, CLEAR_RECT: 30, GRADIENT: 31, FILL_GRADIENT: 32, STROKE_GRADIENT: 33, FONT: 34,
  TEXT_ALIGN: 35, TEXT_BASELINE: 36, DIRECTION: 37, FILL_TEXT: 38, STROKE_TEXT: 39, DRAW_IMAGE: 40,
  SMOOTHING: 41,
});

// Coordinates past this are refused natively; the recorder drops such a call as it drops NaN.
const COORD = 1e7;
const SAVE_DEPTH = 64, DASHES = 16, GRADIENT_STOPS = 64, LINE_WIDTH = 1e4, RADIUS = 1e4, SCALE = 1e4;
const IDENTITY = Object.freeze([1, 0, 0, 1, 0, 0]);
// `m` then `n`, as `transform` composes them.
const times = (m, [a, b, c, d, e, f]) => [
  m[0] * a + m[2] * b, m[1] * a + m[3] * b, m[0] * c + m[2] * d, m[1] * c + m[3] * d,
  m[0] * e + m[2] * f + m[4], m[1] * e + m[3] * f + m[5],
];
const caps = ['butt', 'round', 'square'], joins = ['miter', 'round', 'bevel'];
const aligns = ['start', 'end', 'left', 'right', 'center'];
const baselines = ['top', 'hanging', 'middle', 'alphabetic', 'ideographic', 'bottom'];
const directions = ['ltr', 'rtl', 'inherit'];
const FONT_SIZE = 1e4;
const utf8 = text => { let n = 0; for (const ch of text) { const c = ch.codePointAt(0); n += c < 0x80 ? 1 : c < 0x800 ? 2 : c < 0x10000 ? 3 : 4; } return n; };

// The `font` shorthand the text stack draws: `[italic|oblique] [bold|<1..1000>] <n>px[/<lh>]
// <family>[, …]`. The first named family is tried, then the first generic (sans by default).
const generics = { 'sans-serif': 'sans', 'system-ui': 'sans', 'ui-sans-serif': 'sans', serif: 'serif', 'ui-serif': 'serif', monospace: 'mono', 'ui-monospace': 'mono' };
function parseFont(value) {
  if (typeof value !== 'string') return null;
  const match = /^\s*((?:[a-z0-9-]+\s+)*?)(\d*\.?\d+)px(?:\/\S+)?\s+(.+?)\s*$/i.exec(value);
  if (!match) return null;
  let italic = false, weight = 400;
  for (const word of match[1].trim().split(/\s+/).filter(Boolean)) {
    const lower = word.toLowerCase();
    if (lower === 'normal') continue;
    if (lower === 'italic' || lower === 'oblique') italic = true;
    else if (lower === 'bold') weight = 700;
    else if (/^\d+$/.test(word) && +word >= 1 && +word <= 1000) weight = +word;
    else return null;
  }
  const size = +match[2];
  if (!(size > 0 && size <= FONT_SIZE)) return null;
  const families = match[3].split(',').map(name => name.trim().replace(/^(["'])(.*)\1$/, '$2')).filter(Boolean);
  if (!families.length || families.some(name => /["',]/.test(name))) return null;
  const named = families.find(name => !generics[name.toLowerCase()]);
  const generic = generics[families.find(name => generics[name.toLowerCase()])?.toLowerCase()] ?? 'sans';
  const shown = `${italic ? 'italic ' : ''}${weight === 400 ? '' : weight === 700 ? 'bold ' : `${weight} `}${size}px ${families.join(', ')}`;
  return Object.freeze({ size, weight, italic, family: named ? `${named},${generic}` : generic, shown });
}
const defaultFont = parseFont('10px sans-serif');
const hexColor = value => /^#(?:[0-9a-f]{6}|[0-9a-f]{8})$/i.test(value);
const finite = value => typeof value === 'number' && Number.isFinite(value) && Math.abs(value) <= COORD;
const show = value => { try { return (JSON.stringify(value) ?? typeof value).slice(0, 40); } catch { return typeof value; } };

const handles = new WeakMap(), sources = new WeakMap();

const isPaint = value => typeof value === 'string' && (value === 'currentColor' || hexColor(value) || isColorName(value));
function paint(value, what) {
  if (!isPaint(value) && !gradients.has(value))
    throw Error(`UI_CANVAS: ${what} takes a theme colour, a hex colour, 'currentColor' or a gradient; got ${show(value)}`);
  return value;
}

// A gradient's kind, geometry and stops; `version` moves with each stop, so a fill after
// `addColorStop` sends the gradient again, as a live object paints its stops at fill time.
const gradients = new WeakMap();
const KINDS = { linear: 0, radial: 1, conic: 2 };
function gradient(kind, geometry) {
  if (geometry.some(v => typeof v !== 'number' || !Number.isFinite(v)))
    throw TypeError(`create${kind[0].toUpperCase()}${kind.slice(1)}Gradient takes finite numbers`);
  if (geometry.some(v => Math.abs(v) > COORD)) throw Error(`UI_CANVAS: a gradient's numbers are within ±${COORD}`);
  if (kind === 'radial' && (geometry[2] < 0 || geometry[5] < 0)) throw RangeError('createRadialGradient takes radii of 0 or more');
  const data = { kind: KINDS[kind], geometry, stops: [], version: 0 };
  const object = Object.freeze({
    addColorStop(offset, color) {
      if (typeof offset !== 'number' || !Number.isFinite(offset)) throw TypeError('addColorStop takes a finite offset');
      if (offset < 0 || offset > 1) throw RangeError('addColorStop takes an offset from 0 to 1');
      if (!isPaint(color)) throw SyntaxError(`UI_CANVAS: addColorStop takes a theme colour, a hex colour or 'currentColor'; got ${show(color)}`);
      if (data.stops.length >= GRADIENT_STOPS) throw Error(`UI_CANVAS: a gradient takes at most ${GRADIENT_STOPS} colour stops`);
      data.stops.push([offset, color]);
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
  font: defaultFont, align: 0, baseline: 3, direction: 2, rtl: 0, smooth: true,
});

/** Records one `draw` or `append` callback from the default paint state. */
export function record(width, height, paintFn) {
  // Grown by doubling, so a mark set of a quarter of a million numbers is no boxed array.
  let ops = new Float64Array(256), length = 0;
  const styles = [], styleIndex = new Map();
  const texts = [], textIndex = new Map();
  let textBytes = 0;
  const textOf = value => {
    let index = textIndex.get(value);
    if (index === undefined) {
      textBytes += utf8(value);
      if (textBytes > limits.canvasTextBytes) throw Error(`UI_CANVAS: a drawing writes at most ${limits.canvasTextBytes} bytes of text`);
      textIndex.set(value, index = texts.length);
      texts.push(value);
    }
    return index;
  };
  // Gradients this stream defined, by object: the index and version it was sent at.
  const defined = new Map();
  let definitions = 0;
  let commands = 0, marks = 0, styleBytes = 0, depth = 0;
  let state = initial(), sent = initial();
  const stack = [];
  const command = () => {
    if (++commands > limits.canvasOps) throw Error(`UI_CANVAS: a drawing records at most ${limits.canvasOps} commands`);
  };
  // Arrays, not spread arguments: a mark set may hold a quarter of a million numbers.
  const pushAll = values => {
    const end = length + values.length;
    if (end > limits.canvasValues) throw Error(`UI_CANVAS: a drawing records at most ${limits.canvasValues} numbers`);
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
      if (styleBytes > limits.canvasStyleBytes) throw Error(`UI_CANVAS: a drawing names at most ${limits.canvasStyleBytes} bytes of colours`);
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
    for (const [offset, , color] of stops) values.push(offset, style(color));
    command(); pushAll(values);
    const index = definitions++;
    defined.set(value, { index, version: data.version });
    return index;
  };
  const ink = (value, colorOp, gradientOp) => {
    const [code, arg] = gradients.has(value) ? [gradientOp, define(value)] : [colorOp, style(value)];
    command(); push(code, arg);
  };
  // Text state reaches the stream only when text is drawn.
  const syncText = () => {
    if (state.font !== sent.font) {
      const { size, weight, italic, family } = state.font;
      command(); push(OP.FONT, size, weight, italic ? 1 : 0, textOf(family)); sent.font = state.font;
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
    if (!stroking) {
      if (state.fill !== sent.fill || version(state.fill) !== sent.fillVersion) {
        ink(state.fill, OP.FILL_STYLE, OP.FILL_GRADIENT);
        sent.fill = state.fill; sent.fillVersion = version(state.fill);
      }
      return;
    }
    if (state.stroke !== sent.stroke || version(state.stroke) !== sent.strokeVersion) {
      ink(state.stroke, OP.STROKE_STYLE, OP.STROKE_GRADIENT);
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
  // The stream carries each change; the recorder keeps the product for `getTransform`.
  const transform = (code, matrix) => {
    if (!all(matrix)) return;
    const next = code === OP.SET_TRANSFORM ? matrix : times(state.matrix, matrix);
    if (next.slice(0, 4).some(v => Math.abs(v) > SCALE) || Math.abs(next[4]) > COORD || Math.abs(next[5]) > COORD)
      throw Error(`UI_CANVAS: a transform scales past ${SCALE} or moves past ${COORD}`);
    command(); push(code, ...matrix);
    state.matrix = next;
  };
  const marksOf = (values, stride, what) => {
    if (values === null || typeof values !== 'object' || typeof values.length !== 'number' || values.length % stride)
      throw Error(`UI_CANVAS: ${what} takes a flat list of numbers, ${stride} per mark`);
    const out = [];
    for (let i = 0; i < values.length; i += stride) {
      let ok = true;
      for (let j = 0; j < stride; j++) if (!finite(values[i + j])) ok = false;
      if (!ok) continue;
      for (let j = 0; j < stride; j++) out.push(values[i + j]);
    }
    marks += out.length / stride;
    if (marks > limits.canvasMarks) throw Error(`UI_CANVAS: a drawing adds at most ${limits.canvasMarks} marks`);
    return out;
  };
  const ctx = Object.freeze({
    get width() { return width; },
    get height() { return height; },
    get fillStyle() { return state.fill; }, set fillStyle(value) { state.fill = paint(value, 'fillStyle'); },
    createLinearGradient(x0, y0, x1, y1) { return gradient('linear', [x0, y0, x1, y1]); },
    createRadialGradient(x0, y0, r0, x1, y1, r1) { return gradient('radial', [x0, y0, r0, x1, y1, r1]); },
    createConicGradient(startAngle, x, y) { return gradient('conic', [startAngle, x, y]); },
    get strokeStyle() { return state.stroke; }, set strokeStyle(value) { state.stroke = paint(value, 'strokeStyle'); },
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
      const font = parseFont(value);
      if (!font) throw Error(`UI_CANVAS: font takes '[italic] [bold|<weight>] <size>px <family>[, <generic>]'; got ${show(value)}`);
      state.font = font;
    },
    get textAlign() { return aligns[state.align]; },
    set textAlign(value) { const at = aligns.indexOf(value); if (at >= 0) state.align = at; },
    get textBaseline() { return baselines[state.baseline]; },
    set textBaseline(value) { const at = baselines.indexOf(value); if (at >= 0) state.baseline = at; },
    get direction() { return directions[state.direction]; },
    set direction(value) { const at = directions.indexOf(value); if (at >= 0) state.direction = at; },
    get imageSmoothingEnabled() { return state.smooth; },
    set imageSmoothingEnabled(value) { state.smooth = Boolean(value); },
    // The source is an image path or URL, as `<image src>` takes; it draws once loaded.
    drawImage(src, ...args) {
      if (args.length !== 2 && args.length !== 4 && args.length !== 8)
        throw TypeError(`drawImage takes 3, 5 or 9 arguments; got ${args.length + 1}`);
      if (typeof src !== 'string') throw TypeError(`UI_CANVAS: drawImage takes an image source string; got ${show(src)}`);
      if (!src.length || utf8(src) > limits.sourceBytes || src.includes('\0')) throw Error('UI_CANVAS: drawImage takes a source of 1..8192 bytes');
      if (!all(args)) return;
      if (state.alpha !== sent.alpha) { command(); push(OP.ALPHA, sent.alpha = state.alpha); }
      if (state.smooth !== sent.smooth) { command(); push(OP.SMOOTHING, (sent.smooth = state.smooth) ? 1 : 0); }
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
      if (!Array.isArray(segments) || segments.length > DASHES) throw Error(`UI_CANVAS: setLineDash takes up to ${DASHES} lengths`);
      if (segments.some(v => typeof v !== 'number' || !Number.isFinite(v) || v < 0 || v > COORD)) return;
      // An odd list repeats once, as on the web.
      const dash = segments.length % 2 ? [...segments, ...segments] : [...segments];
      if (dash.length > DASHES) throw Error(`UI_CANVAS: setLineDash takes up to ${DASHES} lengths`);
      state.dash = dash.every(v => v === 0) ? solid : dash;
    },
    save() {
      if (depth >= SAVE_DEPTH) throw Error(`UI_CANVAS: save nests at most ${SAVE_DEPTH} deep`);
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
      const pick = (short, long, fallback) => {
        if (a[short] !== undefined && a[long] !== undefined && !Object.is(a[short], a[long]))
          throw TypeError(`setTransform takes ${short} and ${long} equal when both are given`);
        return a[short] ?? a[long] ?? fallback;
      };
      transform(OP.SET_TRANSFORM, [pick('a', 'm11', 1), pick('b', 'm12', 0), pick('c', 'm21', 0), pick('d', 'm22', 1), pick('e', 'm41', 0), pick('f', 'm42', 0)]);
    },
    getTransform() {
      const [a, b, c, d, e, f] = state.matrix;
      return Object.freeze({ a, b, c, d, e, f, m11: a, m12: b, m21: c, m22: d, m41: e, m42: f, is2D: true, isIdentity: a === 1 && b === 0 && c === 0 && d === 1 && e === 0 && f === 0 });
    },
    resetTransform() { transform(OP.SET_TRANSFORM, [...IDENTITY]); },
    beginPath() { command(); push(OP.BEGIN_PATH); },
    closePath() { command(); push(OP.CLOSE); },
    moveTo(x, y) { op(OP.MOVE, x, y); },
    lineTo(x, y) { op(OP.LINE, x, y); },
    quadraticCurveTo(cx, cy, x, y) { op(OP.QUAD, cx, cy, x, y); },
    bezierCurveTo(c1x, c1y, c2x, c2y, x, y) { op(OP.CUBIC, c1x, c1y, c2x, c2y, x, y); },
    arc(x, y, radius, start, end, counterclockwise = false) {
      if (typeof radius === 'number' && radius < 0) throw Error('UI_CANVAS: arc takes a radius of 0 or more');
      if (finite(radius) && radius <= COORD) op(OP.ARC, x, y, radius, start, end, counterclockwise ? 1 : 0);
    },
    ellipse(x, y, radiusX, radiusY, rotation, start, end, counterclockwise = false) {
      if ((typeof radiusX === 'number' && radiusX < 0) || (typeof radiusY === 'number' && radiusY < 0))
        throw Error('UI_CANVAS: ellipse takes radii of 0 or more');
      op(OP.ELLIPSE, x, y, radiusX, radiusY, rotation, start, end, counterclockwise ? 1 : 0);
    },
    arcTo(x1, y1, x2, y2, radius) {
      if (typeof radius === 'number' && radius < 0) throw Error('UI_CANVAS: arcTo takes a radius of 0 or more');
      op(OP.ARC_TO, x1, y1, x2, y2, radius);
    },
    rect(x, y, w, h) { op(OP.RECT, x, y, w, h); },
    roundRect(x, y, w, h, radii = 0) {
      const list = typeof radii === 'number' ? [radii] : Array.isArray(radii) ? radii : null;
      if (!list || !list.length || list.length > 4 || list.some(r => typeof r !== 'number' || r < 0))
        throw Error('UI_CANVAS: roundRect takes a radius or 1..4 radii of 0 or more');
      // CSS order: all; top-left/bottom-right and top-right/bottom-left; …; each corner.
      const [a, b = a, c = a, d = b] = list;
      op(OP.ROUND_RECT, x, y, w, h, ...[a, b, c, d].map(r => Math.min(r, RADIUS)));
    },
    fill(rule = 'nonzero') {
      if (rule !== 'nonzero' && rule !== 'evenodd') throw Error('UI_CANVAS: fill takes "nonzero" or "evenodd"');
      sync(false); command(); push(OP.FILL, rule === 'evenodd' ? 1 : 0);
    },
    stroke() { sync(true); command(); push(OP.STROKE); },
    clip(rule = 'nonzero') {
      if (rule !== 'nonzero' && rule !== 'evenodd') throw Error('UI_CANVAS: clip takes "nonzero" or "evenodd"');
      command(); push(OP.CLIP, rule === 'evenodd' ? 1 : 0);
    },
    fillRect(x, y, w, h) { if (all([x, y, w, h])) { sync(false); op(OP.FILL_RECT, x, y, w, h); } },
    strokeRect(x, y, w, h) { if (all([x, y, w, h])) { sync(true); op(OP.STROKE_RECT, x, y, w, h); } },
    // Neither alpha nor colour applies: it erases to transparent, within the transform and clips.
    clearRect(x, y, w, h) { op(OP.CLEAR_RECT, x, y, w, h); },
    points(xy, radius) {
      if (typeof radius !== 'number' || !Number.isFinite(radius) || radius <= 0 || radius > RADIUS)
        throw Error(`UI_CANVAS: points takes a radius above 0, up to ${RADIUS}`);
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
  paintFn(ctx);
  while (depth) { depth--; command(); push(OP.RESTORE); }
  // A copy of the used part: a typed array cannot be frozen, and nothing else holds this one.
  return Object.freeze({ ops: ops.slice(0, length), styles: Object.freeze(styles), texts: Object.freeze(texts), commands, marks, textBytes });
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
    throw Error(`UI_CANVAS: the canvases of one frame send at most ${limits.canvasWork} numbers; draw less before the next frame`);
  queue.push([id, append ? 1 : 0, drawing.ops, drawing.styles, drawing.texts]);
  queuedWork += drawing.ops.length;
  globalThis.__lingxiaCanvasQueued?.();
}

/** The drawings recorded since the last call, for native to decode and paint. */
export function takeCanvas() { const taken = queue; queue = []; queuedWork = 0; return taken; }

export function resetCanvas() { queue = []; queuedWork = 0; }

export function useCanvas(name) {
  if (name === undefined) name = nextHookOrder('canvasOrder', 'UI_SCOPE: useCanvas outside render');
  else if (typeof name !== 'string' || !name.length || name.length > 64) throw Error('UI_CANVAS: useCanvas takes a name of 1..64 characters');
  const binding = local(name, null, 'canvas');
  const { cell, key } = cellOf(binding);
  let handle = handles.get(cell);
  if (!handle) {
    // `held`: what the shown drawing adds up to across its appends, which the limits bound.
    const canvas = cell.canvas = { id: nextCanvas++, size: { width: 0, height: 0 }, shown: null, held: holding() };
    const mounted = what => {
      // A handler may draw on a canvas the prepared candidate mounts, as a cell set may.
      if (!render.active && page.locals.get(key) !== cell && render.candidate?.locals.get(key) !== cell)
        throw Error(`UI_CANVAS: canvas ${JSON.stringify(name)} is no longer mounted; ${what} reaches only a shown canvas`);
    };
    handle = Object.freeze({
      draw(paintFn) {
        if (typeof paintFn !== 'function') throw Error('UI_CANVAS: draw takes a function (ctx) => void');
        mounted('draw');
        // A render-time drawing fits the laid-out size: a new size runs this component again.
        if (render.active) noteRead(cell);
        const drawing = record(canvas.size.width, canvas.size.height, paintFn);
        if (sameDrawing(drawing, canvas.shown)) return;
        enqueue(canvas.id, false, drawing);
        canvas.shown = drawing;
        canvas.held = holding(drawing);
      },
      append(paintFn) {
        if (typeof paintFn !== 'function') throw Error('UI_CANVAS: append takes a function (ctx) => void');
        if (render.active) throw Error('UI_CANVAS: append runs in a handler; in render, draw the whole picture with draw');
        mounted('append');
        const drawing = record(canvas.size.width, canvas.size.height, paintFn);
        if (!drawing.ops.length) return;
        const held = holding(drawing, canvas.held);
        const over = held.commands > limits.canvasOps ? `${limits.canvasOps} commands`
          : held.values > limits.canvasValues ? `${limits.canvasValues} numbers`
          : held.marks > limits.canvasMarks ? `${limits.canvasMarks} marks`
          : held.styleBytes > limits.canvasStyleBytes ? `${limits.canvasStyleBytes} bytes of colours`
          : held.textBytes > limits.canvasTextBytes ? `${limits.canvasTextBytes} bytes of text` : '';
        if (over) throw Error(`UI_CANVAS: canvas ${JSON.stringify(name)} holds at most ${over} across its appends; redraw it with draw`);
        enqueue(canvas.id, true, drawing);
        canvas.shown = null;
        canvas.held = held;
      },
    });
    handles.set(cell, handle); sources.set(handle, cell);
  }
  return handle;
}

/** The id a `canvas` prop names on the wire; undefined when it is not a handle. */
export function canvasId(handle) { return sources.get(handle)?.canvas.id; }

/** The content box a canvas was laid out at; a change re-runs whoever draws in render so the drawing refits. */
export function canvasLayout(handle, width, height) {
  const cell = sources.get(handle);
  if (!cell || !Number.isFinite(width) || !Number.isFinite(height)) return;
  const { size } = cell.canvas;
  if (size.width === width && size.height === height) return;
  cell.canvas.size = Object.freeze({ width, height });
  page.updates.set(cell, page.updates.has(cell) ? page.updates.get(cell) : cell.value);
}
