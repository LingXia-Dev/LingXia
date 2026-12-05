import { utf8Bytes, has } from './data.js';
import { limits } from '../generated/contract.js';
import { fieldOptions } from '../generated/wire.js';
import { checkKeys, keyPayload, settled } from './keys.js';
import { lowerColor } from '../style/color.js';
import { dropValue } from './dropped.js';
import { pathSegments, pathSegmentsProblem } from './vector-path.js';

// Per-element value checks; native decoding re-validates everything it receives.
export function label(value, code, required = false) {
  if (value === undefined && !required) return;
  if (typeof value !== 'string' || !value.trim() || utf8Bytes(value, 1025) > 1024 || value.includes('\0'))
    throw Error(`${code}: ${required ? 'aria-label is required' : 'invalid aria-label'}`);
}

const finiteWithin = (value, bound) => typeof value === 'number' && Number.isFinite(value) && Math.abs(value) <= bound;
const pathKeys = ['key', 'd', 'fill', 'stroke', 'strokeWidth', 'strokeDasharray', 'strokeDashoffset', 'strokeLinecap', 'strokeLinejoin', 'transform', 'vectorEffect', 'pathLength'];
const gradientKeys = ['type', 'x1', 'y1', 'x2', 'y2', 'cx', 'cy', 'r', 'fx', 'fy', 'fr', 'from', 'units', 'spread', 'stops'];
const plain = value => value && typeof value === 'object' && !Array.isArray(value);
const show = value => {
  if (typeof value === 'number') return String(value);
  try { return (JSON.stringify(value) ?? typeof value).slice(0, 40); }
  catch { return typeof value; }
};

// A colour the grammar refuses is dropped, as SVG ignores a bad paint, and reported.
function paint(value, where, options) {
  try { return lowerColor(value, where, options); }
  catch (error) { dropValue(`${error.message}; it was left off`); }
}

function vectorGradient(id, gradient) {
  const invalid = () => { throw Error(`VIEW_VECTOR: invalid gradient ${id}`); };
  if (!/^[A-Za-z0-9_-]{1,64}$/.test(id) || !plain(gradient) || Object.keys(gradient).some(k => !gradientKeys.includes(k)) ||
      !['linear', 'radial', 'conic'].includes(gradient.type) ||
      ({ linear: ['cx', 'cy', 'r', 'fx', 'fy', 'fr', 'from'], radial: ['x1', 'y1', 'x2', 'y2', 'from'], conic: ['x1', 'y1', 'x2', 'y2', 'r', 'fx', 'fy', 'fr'] }[gradient.type])
        .some(k => gradient[k] !== undefined) ||
      (gradient.from !== undefined && !finiteWithin(gradient.from, 36000)) ||
      ['x1', 'y1', 'x2', 'y2', 'cx', 'cy', 'fx', 'fy'].some(k => gradient[k] !== undefined && !finiteWithin(gradient[k], 16384)) ||
      ['r', 'fr'].some(k => gradient[k] !== undefined && (!finiteWithin(gradient[k], 16384) || gradient[k] < 0)) ||
      (gradient.units !== undefined && !['objectBoundingBox', 'userSpaceOnUse'].includes(gradient.units)) ||
      (gradient.spread !== undefined && !['pad', 'reflect', 'repeat'].includes(gradient.spread)) ||
      !Array.isArray(gradient.stops) || !gradient.stops.length || gradient.stops.length > 16 ||
      gradient.stops.some(stop => !plain(stop) || Object.keys(stop).some(k => !['offset', 'color', 'opacity'].includes(k)) ||
        !finiteWithin(stop.offset, 1) || stop.offset < 0 ||
        (stop.opacity !== undefined && (!finiteWithin(stop.opacity, 1) || stop.opacity < 0)))) invalid();
}

export function vector(props, fit) {
  const box = props.viewBox ?? [0, 0, 24, 24];
  if (!Array.isArray(box) || box.length !== 4 || box.some(v => !finiteWithin(v, 16384)) || box[2] < 1 / 64 || box[3] < 1 / 64)
    throw Error(`VIEW_VECTOR: viewBox takes [x, y, width, height] with finite numbers within ±16384 and width/height >= 1/64; got ${show(box)}`);
  if (!Array.isArray(props.paths) || !props.paths.length || props.paths.length > 32)
    throw Error(`VIEW_VECTOR: paths takes 1..32 path objects; got ${show(props.paths)}`);
  const gradients = props.gradients ?? {};
  if (!plain(gradients) || Object.keys(gradients).length > 8) throw Error('VIEW_VECTOR: at most 8 gradients');
  for (const [id, gradient] of Object.entries(gradients)) vectorGradient(id, gradient);
  const keys = new Set();
  const paths = [];
  for (const path of props.paths) {
    if (!plain(path) || Object.keys(path).some(k => !pathKeys.includes(k)) ||
        typeof path.d !== 'string' || !path.d.length || path.d.length > limits.vectorPathBytes)
      throw Error(`VIEW_VECTOR: path takes an object with non-empty d (<= ${limits.vectorPathBytes} chars) and valid path props; got ${show(path)}`);
    // A segment takes at least one character, so a short `d` is within the limit uncounted.
    const segments = path.d.length > limits.vectorPathSegments && pathSegmentsProblem(pathSegments(path.d));
    if (segments) throw Error(segments);
    const lowered = { ...path };
    for (const key of ['fill', 'stroke']) {
      const value = path[key];
      if (value === undefined || value === 'none') continue;
      const id = typeof value === 'string' && value.match(/^url\(#(.+)\)$/)?.[1];
      if (!id && typeof value === 'string' && /^url\(/i.test(value)) throw Error(`VIEW_VECTOR: ${key} takes 'none', a colour or url(#id) of one of its gradients; got ${JSON.stringify(value)}`);
      if (id) {
        if (!has(gradients, id)) throw Error(`VIEW_VECTOR: unknown gradient ${id}`);
        continue;
      }
      const wire = paint(value, `a vector ${key}`);
      if (wire === undefined) delete lowered[key];
      else lowered[key] = wire;
    }
    paths.push(lowered);
    if (path.vectorEffect !== undefined && !['none', 'non-scaling-stroke'].includes(path.vectorEffect)) throw Error('VIEW_VECTOR: invalid vector effect');
    if (path.key !== undefined && (typeof path.key !== 'string' || !path.key || path.key.length > 64)) throw Error('VIEW_VECTOR: a path key is 1..64 characters');
    if (path.key !== undefined && keys.has(path.key)) throw Error('VIEW_VECTOR: path keys are unique');
    if (path.key !== undefined) keys.add(path.key);
    if (path.pathLength !== undefined && (!finiteWithin(path.pathLength, 16384) || path.pathLength <= 0)) throw Error('VIEW_VECTOR: invalid pathLength');
    if (path.strokeLinecap !== undefined && !['butt', 'round', 'square'].includes(path.strokeLinecap)) throw Error('VIEW_VECTOR: invalid stroke-linecap');
    if (path.strokeLinejoin !== undefined && !['miter', 'round', 'bevel'].includes(path.strokeLinejoin)) throw Error('VIEW_VECTOR: invalid stroke-linejoin');
    if (path.strokeDashoffset !== undefined && !finiteWithin(path.strokeDashoffset, 16384)) throw Error('VIEW_VECTOR: invalid dash offset');
    if (path.transform !== undefined && (typeof path.transform !== 'string' || path.transform.length > 512 ||
        !/^\s*(?:(?:matrix|translate|scale|rotate|skewX|skewY)\s*\([^()]*\)[\s,]*)+$/.test(path.transform)))
      throw Error(`VIEW_VECTOR: transform takes SVG transform functions (matrix/translate/scale/rotate/skewX/skewY) up to 512 chars; got ${show(path.transform)}`);
    if (path.strokeDasharray !== undefined && (!Array.isArray(path.strokeDasharray) || path.strokeDasharray.length > 16 ||
        path.strokeDasharray.some(v => typeof v !== 'number' || !Number.isFinite(v) || v < 1 / 64 || v > 1024)))
      throw Error(`VIEW_VECTOR: strokeDasharray takes up to 16 numbers from 1/64 to 1024; got ${show(path.strokeDasharray)}`);
    if (path.strokeWidth !== undefined && (typeof path.strokeWidth !== 'number' || !Number.isFinite(path.strokeWidth) || path.strokeWidth < 0 || path.strokeWidth > 1024))
      throw Error(`VIEW_VECTOR: strokeWidth takes a number from 0 to 1024; got ${show(path.strokeWidth)}`);
  }
  const lowered = Object.fromEntries(Object.entries(gradients).map(([id, gradient]) => [id, { ...gradient,
    stops: gradient.stops.flatMap(stop => {
      const color = paint(stop.color, 'a vector gradient stop', { current: false });
      return color === undefined ? [] : [{ ...stop, color }];
    }) }]));
  const source = { viewBox: box, paths, ...(Object.keys(lowered).length ? { gradients: lowered } : {}), ...(fit === undefined ? {} : { fit }) };
  if (JSON.stringify(source).length > limits.vectorSourceBytes) throw Error('VIEW_VECTOR: source too large');
  return source;
}

export function plot(props) {
  if (['smooth', 'area'].some(name => props[name] !== undefined && typeof props[name] !== 'boolean') ||
      (props.kind !== 'line' && (props.smooth || props.area)))
    throw Error('VIEW_PLOT: smooth and area must be booleans on line plots');
  label(props.accessibilityLabel, 'VIEW_PLOT', true);
  if (!['bar', 'line', 'pie'].includes(props.kind) || !Array.isArray(props.values) ||
      props.values.length < 1 || props.values.length > 128 ||
      props.values.some(v => typeof v !== 'number' || !Number.isFinite(v) || Math.abs(v) > 1e9 || (props.kind === 'pie' && v < 0)))
    throw Error('VIEW_PLOT: invalid kind or values');
  if (props.markerEmphasisScale !== undefined && (props.kind !== 'line' || typeof props.markerEmphasisScale !== 'number' ||
      !Number.isFinite(props.markerEmphasisScale) || props.markerEmphasisScale < 1 || props.markerEmphasisScale > 4))
    throw Error('VIEW_PLOT: invalid marker emphasis scale');
  if (props.pieLayout !== undefined) {
    const layout = props.pieLayout;
    if (props.kind !== 'pie' || !layout || typeof layout !== 'object' || Array.isArray(layout) ||
        Object.keys(layout).some(key => !['center', 'innerRadius', 'outerRadius', 'emphasisScale'].includes(key)) ||
        !Array.isArray(layout.center) || layout.center.length !== 2 ||
        [...layout.center, layout.innerRadius, layout.outerRadius].some(value => typeof value !== 'number' || !Number.isFinite(value) || value < 0 || value > 1) ||
        layout.innerRadius >= layout.outerRadius ||
        (layout.emphasisScale !== undefined && (typeof layout.emphasisScale !== 'number' || !Number.isFinite(layout.emphasisScale) || layout.emphasisScale < 0 || layout.emphasisScale > 64)))
      throw Error('VIEW_PLOT: invalid pie layout');
  }
  if (props.domainMin !== undefined || props.domainMax !== undefined) {
    const lo = props.domainMin, hi = props.domainMax;
    if (props.kind === 'pie' || !Number.isFinite(lo) || !Number.isFinite(hi) || lo < -1e9 || hi > 1e9 || lo >= hi || lo > 0 || hi < 0 ||
        props.values.some(value => value < lo || value > hi))
      throw Error('VIEW_PLOT: domain must contain zero and all values');
  }
  if (props.onSelect !== undefined && typeof props.onSelect !== 'function') throw Error('VIEW_PLOT: onSelect must be a function');
  if (props.selectedIndex !== undefined && (!Number.isInteger(props.selectedIndex) || props.selectedIndex < -1 || props.selectedIndex >= props.values.length))
    throw Error('VIEW_PLOT: invalid selected index');
  if (props.colors !== undefined && (!Array.isArray(props.colors) || !props.colors.length || props.colors.length > 16)) throw Error('VIEW_PLOT: expected 1..16 colors');
}

/** A plot's series colours on the wire; a refused one is dropped, and none left is the default series. */
export function plotColors(colors, fallback) {
  if (colors === undefined) return fallback;
  const lowered = colors.map(color => paint(color, 'a plot colour', { current: false })).filter(color => color !== undefined);
  return lowered.length ? lowered : fallback;
}

export function sliderValue({ min, max, step }, value) {
  value = Math.max(min, Math.min(max, value));
  const snapped = Math.max(min, Math.min(max, min + Math.floor((value - min) / step + 0.5) * step));
  return Math.abs(max - value) < Math.abs(snapped - value) ? max : snapped;
}

export function slider(props) {
  for (const [name, fallback] of [['min', 0], ['max', 100], ['step', 1]]) if (props[name] === undefined) props[name] = fallback;
  // Unbound (no value or bind): the core keeps the value, starting at min.
  const { min, max, step, value } = props;
  if (![min, max, step, ...(value === undefined ? [] : [value])].every(v => typeof v === 'number' && Number.isFinite(v) && Math.abs(v) <= 1e9) || max <= min || step <= 0 ||
      step > max - min || (max - min) / step > 1e6 || min + step === min || max - step === max)
    throw Error(`VIEW_SLIDER: range takes finite min < max within ±1e9 and step > 0 (<= max - min, at most 1e6 steps); got min=${show(min)}, max=${show(max)}, step=${show(step)}${value === undefined ? '' : `, value=${show(value)}`}`);
  label(props.accessibilityLabel, 'VIEW_SLIDER', true);
  if (value !== undefined) props.value = sliderValue(props, value);
}

/** Where an unbound slider starts: snapped as its value would be. */
export function sliderDefault(props) {
  const value = props.defaultValue;
  if (typeof value !== 'number' || !Number.isFinite(value) || Math.abs(value) > 1e9) throw Error('VIEW_SLIDER: defaultValue must be a finite number');
  return sliderValue(props, value);
}

/** A second value drawn behind the range, such as buffered media: clamped, never snapped. */
export function sliderSecondary({ min, max, secondaryValue: value }) {
  if (typeof value !== 'number' || !Number.isFinite(value)) throw Error('VIEW_SLIDER: secondaryValue must be a finite number');
  return Math.max(min, Math.min(max, value));
}

export function image(props) {
  if (typeof props.src !== 'string' || !props.src.length || props.src.length > limits.sourceBytes || props.src.includes('\0')) throw Error('VIEW_IMAGE: invalid source');
  if (props.alt !== undefined && (typeof props.alt !== 'string' || utf8Bytes(props.alt, 1024) > 1024 || props.alt.includes('\0') ||
      (props.alt.length > 0 && !props.alt.trim()))) throw Error('VIEW_IMAGE: invalid alternative text');
  if (props.retryKey !== undefined && (typeof props.retryKey !== 'string' || utf8Bytes(props.retryKey, 257) > 256 || props.retryKey.includes('\0')))
    throw Error('VIEW_IMAGE: invalid retry key');
  if (props.placeholder !== undefined && (typeof props.placeholder !== 'string' || !props.placeholder.length || props.placeholder.length > limits.sourceBytes || props.placeholder.includes('\0')))
    throw Error('VIEW_IMAGE: invalid placeholder source');
  for (const name of ['onLoad', 'onError']) if (props[name] !== undefined && typeof props[name] !== 'function') throw Error('VIEW_IMAGE: invalid callback');
}

const source = value => typeof value === 'string' && value.length > 0 && value.length <= limits.sourceBytes && !value.includes('\0');
export function video(props) {
  if (props.src !== undefined && !source(props.src)) throw Error('VIEW_VIDEO: invalid source');
  if (props.poster !== undefined && !source(props.poster)) throw Error('VIEW_VIDEO: invalid poster');
  if (props.sources !== undefined) {
    const labels = new Set();
    if (!Array.isArray(props.sources) || props.sources.length < 1 || props.sources.length > 8) throw Error('VIEW_VIDEO: sources takes 1..8 { src, label } entries');
    for (const entry of props.sources) {
      if (!entry || !source(entry.src)) throw Error('VIEW_VIDEO: each of sources needs a valid src');
      if (typeof entry.label !== 'string' || !/^[^\s].{0,31}$/.test(entry.label) || entry.label === 'auto' || labels.has(entry.label))
        throw Error('VIEW_VIDEO: each of sources needs a unique label of 1..32 characters other than "auto"');
      labels.add(entry.label);
    }
  }
  for (const name of ['autoPlay', 'paused', 'muted', 'loop']) if (props[name] !== undefined && typeof props[name] !== 'boolean') throw Error(`VIEW_VIDEO: ${name} takes a boolean`);
  if (props.playbackRate !== undefined && !(typeof props.playbackRate === 'number' && props.playbackRate >= 0.25 && props.playbackRate <= 4)) throw Error('VIEW_VIDEO: playbackRate takes a number in 0.25..4');
  if (props.volume !== undefined && !(typeof props.volume === 'number' && props.volume >= 0 && props.volume <= 1)) throw Error('VIEW_VIDEO: volume takes a number in 0..1');
  for (const [name, value] of Object.entries(props)) if (/^on[A-Z]/.test(name) && value !== undefined && typeof value !== 'function') throw Error(`VIEW_VIDEO: ${name} takes a function`);
}

export function webview(props) {
  if (props.src !== undefined && !source(props.src)) throw Error('VIEW_WEBVIEW: invalid source');
  label(props.accessibilityLabel, 'VIEW_WEBVIEW', true);
  if (props.handlesDrags !== undefined && typeof props.handlesDrags !== 'boolean') throw Error('VIEW_WEBVIEW: handlesDrags takes a boolean');
  for (const name of ['onFullscreenChange', 'onLoad', 'onMessage', 'onBlocked', 'onError'])
    if (props[name] !== undefined && typeof props[name] !== 'function') throw Error(`VIEW_WEBVIEW: ${name} takes a function`);
}

// `key:"…"` of a key this long is at most 6 bytes per character plus 6, within the limit.
const SHORT_KEY = Math.floor((limits.identifierBytes - 6) / 6);
// Surrogates are checked in full: a lone one is not UTF-8.
const SURROGATE = /[\ud800-\udfff]/;

function checkKey(key, seen) {
  // A short key without surrogates fits the identifier limit escaped: only others are measured.
  if (typeof key !== 'string' || seen.has(key) || ((key.length > SHORT_KEY || SURROGATE.test(key)) &&
      (utf8Bytes(key, limits.identifierBytes) > limits.identifierBytes || utf8Bytes(`key:${JSON.stringify(key)}`, limits.identifierBytes) > limits.identifierBytes)))
    throw Error('VIEW_LIST: invalid or duplicate itemKey');
}

export function listKeys(props) {
  if (!Number.isSafeInteger(props.count) || props.count < 0 || props.count > limits.listRows || typeof props.row !== 'function' ||
      (props.height !== undefined && typeof props.height !== 'function')) throw Error('VIEW_LIST: invalid row description');
  if (props.itemKeys !== undefined) {
    if (!Array.isArray(props.itemKeys) || props.itemKeys.length !== props.count) throw Error('VIEW_LIST: itemKeys must match count');
    // A mutable array is copied so the checked keys are the ones encoded.
    if (!settled(props.itemKeys)) props.itemKeys = Array.from(props.itemKeys);
    checkKeys(props.itemKeys, checkKey);
    if (keyPayload(props.itemKeys).bytes > limits.itemKeyBytes) throw Error('VIEW_LIST: itemKeys budget exceeded');
  }
  if (props.anchor !== undefined && props.anchor !== 'end') {
    const a = props.anchor;
    if (!a || typeof a !== 'object' || Object.keys(a).some(k => !['index', 'align', 'seq', 'duration'].includes(k)) ||
        !Number.isSafeInteger(a.index) || a.index < 0 || !['start', 'end'].includes(a.align) ||
        (a.seq !== undefined && (!Number.isSafeInteger(a.seq) || a.seq < 0)) ||
        (a.duration !== undefined && (!Number.isFinite(a.duration) || a.duration < 0 || a.duration > 60000))) throw Error('VIEW_LIST: invalid anchor');
    props.anchor = { index: a.index, align: a.align, ...(a.seq === undefined ? {} : { seq: a.seq }),
      ...(a.duration ? { duration: a.duration } : {}) };
  }
}

const iso = { date: /^\d{4}-(0[1-9]|1[0-2])-(0[1-9]|[12]\d|3[01])$/, time: /^([01]\d|2[0-3]):[0-5]\d(:[0-5]\d)?$/ };

// A number field takes a decimal point unless its inputMode says digits only (`numeric`).
const inputTypes = { text: 'text', password: 'text', email: 'email', number: 'decimal', tel: 'phone', search: 'search', date: 'date', time: 'time' };
const inputModes = { text: 'text', numeric: 'number', decimal: 'decimal', tel: 'phone', email: 'email' };

/** The wire keyboard and secure flag an editor's `type` and `inputMode` name. */
export function editorKind(tag, props) {
  const { type, inputMode } = props;
  if (type !== undefined && (tag !== 'input' || !Object.hasOwn(inputTypes, type))) {
    const hint = tag === 'input' ? '' : '; set inputMode on <textarea>';
    throw Error(`VIEW_INPUT: type ${JSON.stringify(type)} is not one of ${Object.keys(inputTypes).join(', ')}${hint}`);
  }
  if (inputMode !== undefined && !Object.hasOwn(inputModes, inputMode))
    throw Error(`VIEW_INPUT: inputMode ${JSON.stringify(inputMode)} is not one of ${Object.keys(inputModes).join(', ')}`);
  // A number field may say which number keyboard: digits only, or with a decimal point.
  if (inputMode !== undefined && ['number', 'search', 'date', 'time'].includes(type) && !(type === 'number' && ['numeric', 'decimal'].includes(inputMode)))
    throw Error(`VIEW_INPUT: type="${type}" picks its own keyboard; drop inputMode`);
  const keyboard = inputMode !== undefined ? inputModes[inputMode] : type !== undefined ? inputTypes[type] : undefined;
  return { keyboard, secure: type === 'password', inputFilter: type === 'number' ? 'number' : undefined };
}

/** Editor attributes as wire pairs; native enforces length and range again. */
export function editor(tag, props, keyboard) {
  const out = [];
  if (props.maxLength !== undefined) {
    if (!Number.isInteger(props.maxLength) || props.maxLength < 1 || props.maxLength > 65536) throw Error('VIEW_INPUT: maxLength is an integer 1..65536');
    out.push(['maxLength', props.maxLength]);
  }
  for (const [name, key] of [['autoComplete', 'autoComplete'], ['enterKeyHint', 'enterKeyHint']]) {
    if (props[name] === undefined) continue;
    if (!fieldOptions[key].includes(props[name])) throw Error(`VIEW_INPUT: ${name} must be one of ${fieldOptions[key].join(', ')}`);
    out.push([key, props[name]]);
  }
  if (props.autoCapitalize !== undefined) {
    const value = { off: 'none', on: 'sentences' }[props.autoCapitalize] ?? props.autoCapitalize;
    if (!fieldOptions.autoCapitalize.includes(value)) throw Error('VIEW_INPUT: autoCapitalize');
    out.push(['autoCapitalize', value]);
  }
  if (props.spellCheck !== undefined) {
    if (typeof props.spellCheck !== 'boolean') throw Error('VIEW_INPUT: spellCheck must be boolean');
    out.push(['spellCheck', +props.spellCheck]);
  }
  if (props.readOnly !== undefined) {
    if (typeof props.readOnly !== 'boolean') throw Error('VIEW_INPUT: readOnly must be boolean');
    if (props.readOnly) out.push(['readOnly', 1]);
  }
  const bounded = ['min', 'max', 'step'].filter(name => props[name] !== undefined);
  if (bounded.length) {
    if (tag !== 'input' || !['number', 'date', 'time'].includes(props.type)) throw Error('VIEW_INPUT: min, max and step need type="number", "date" or "time"');
    // The range follows the field's type; a decimal keyboard is still a number field.
    const kind = props.type;
    const valid = value => kind === 'number' ? typeof value === 'number' && Number.isFinite(value) && Math.abs(value) <= 1e15
      : typeof value === 'string' && iso[kind].test(value);
    for (const name of ['min', 'max']) if (props[name] !== undefined && !valid(props[name])) throw Error(`VIEW_INPUT: ${name} must be a ${kind === 'number' ? 'number' : `${kind} in ISO form`}`);
    if (props.min !== undefined && props.max !== undefined && props.min > props.max) throw Error('VIEW_INPUT: min exceeds max');
    // A time's step is in seconds, as in HTML; its picker offers the minutes it allows.
    if (props.step !== undefined && (kind === 'date' || typeof props.step !== 'number' || !(props.step > 0) || props.step > 1e15
      || (kind === 'time' && (!Number.isInteger(props.step) || props.step > 86400))))
      throw Error('VIEW_INPUT: step is a positive number on type="number", or whole seconds up to a day on type="time"');
    for (const [name, key] of [['min', 'inputMin'], ['max', 'inputMax'], ['step', 'inputStep']]) if (props[name] !== undefined) out.push([key, props[name]]);
  }
  return out;
}
