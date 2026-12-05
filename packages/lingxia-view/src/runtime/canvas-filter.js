// The canvas `filter`: a CSS filter list, parsed to the steps the renderer draws faithfully.
import { parseColor, wireColor } from '../style/css-color.js';

/** Step kinds on the wire. */
export const FILTER = Object.freeze({ BLUR: 0, OPACITY: 1, DROP_SHADOW: 2 });
export const FILTER_STEPS = 8;

const ABSOLUTE = { px: 1, pt: 4 / 3, pc: 16, in: 96, cm: 96 / 2.54, mm: 96 / 25.4, q: 96 / 101.6 };
const RELATIVE = new Set(['em', 'rem', 'ex', 'ch', 'cap', 'ic', 'lh', 'rlh', 'vw', 'vh', 'vmin', 'vmax', 'vi', 'vb']);
const COLOR_MATRIX = new Set(['brightness', 'contrast', 'grayscale', 'hue-rotate', 'invert', 'saturate', 'sepia']);

const invalid = message => ({ kind: 'invalid', message: `VIEW_CANVAS: ${message}` });
const unsupported = message => ({ kind: 'unsupported', message: `VIEW_CANVAS: ${message}` });

// Top-level tokens: words and whole functions, split on whitespace outside parentheses.
function tokens(text) {
  const out = [];
  let depth = 0, start = -1;
  for (let i = 0; i <= text.length; i++) {
    const c = text[i];
    if (c === undefined || (/\s/.test(c) && depth === 0)) {
      if (start >= 0) { out.push(text.slice(start, i)); start = -1; }
      continue;
    }
    if (start < 0) start = i;
    if (c === '(') depth++;
    else if (c === ')') {
      if (--depth < 0) return null;
      // A function ends its token: `blur(2px)opacity(.5)` is two.
      if (depth === 0) { out.push(text.slice(start, i + 1)); start = -1; }
    }
  }
  return depth === 0 ? out : null;
}

/** A length in px, or a refusal; unitless 0 is a length. */
function length(token) {
  const match = /^([+-]?(?:\d+\.?\d*|\.\d+)(?:e[+-]?\d+)?)([a-z]*)$/i.exec(token);
  if (!match) return invalid(`${JSON.stringify(token)} is not a length`);
  const value = Number(match[1]), unit = match[2].toLowerCase();
  if (!unit) return value === 0 ? 0 : invalid(`${JSON.stringify(token)} needs a unit`);
  if (ABSOLUTE[unit]) return value * ABSOLUTE[unit];
  if (RELATIVE.has(unit)) return unsupported(`a filter length in ${unit} is not drawn; use px`);
  return invalid(`${JSON.stringify(token)} is not a length`);
}

/** `<number> | <percentage>` as a fraction, or a refusal. */
function amount(token) {
  const match = /^((?:\d+\.?\d*|\.\d+)(?:e[+-]?\d+)?)(%?)$/i.exec(token);
  if (!match) return invalid(`${JSON.stringify(token)} is not a number or percentage`);
  return Number(match[1]) / (match[2] ? 100 : 1);
}

const refused = value => typeof value === 'object';

function step(fn) {
  const open = fn.indexOf('(');
  if (open <= 0 || !fn.endsWith(')')) return invalid(`${JSON.stringify(fn)} is not a filter function`);
  const name = fn.slice(0, open).toLowerCase();
  const args = tokens(fn.slice(open + 1, -1).trim());
  if (!args) return invalid(`${JSON.stringify(fn)} is not a filter function`);
  if (name === 'blur') {
    if (args.length > 1) return invalid('blur() takes one length');
    const radius = args.length ? length(args[0]) : 0;
    if (refused(radius)) return radius;
    if (radius < 0) return invalid('blur() takes a length of 0 or more');
    return [FILTER.BLUR, radius];
  }
  if (name === 'opacity') {
    if (args.length > 1) return invalid('opacity() takes one amount');
    const value = args.length ? amount(args[0]) : 1;
    return refused(value) ? value : [FILTER.OPACITY, Math.min(value, 1)];
  }
  if (name === 'drop-shadow') {
    const lengths = [], colors = [];
    for (const arg of args) {
      const value = /^[+-]?[\d.]/.test(arg) ? length(arg) : arg;
      if (refused(value)) return value;
      (typeof value === 'number' ? lengths : colors).push(value);
    }
    // The lengths run together, the colour before or after them.
    const colorAt = args.findIndex(arg => !/^[+-]?[\d.]/.test(arg));
    const apart = colorAt > 0 && colorAt < args.length - 1;
    if (lengths.length < 2 || lengths.length > 3 || colors.length > 1 || apart) return invalid('drop-shadow() takes 2 or 3 lengths and a colour before or after them');
    if (lengths[2] < 0) return invalid('drop-shadow() takes a blur of 0 or more');
    const color = colors.length ? wireColor(parseColor(colors[0])) ?? parseColor(colors[0]) : 'currentColor';
    if (typeof color !== 'string') return color.kind === 'unsupported' ? color : invalid(`${JSON.stringify(colors[0])} is not a colour`);
    return [FILTER.DROP_SHADOW, lengths[0], lengths[1], lengths[2] ?? 0, color];
  }
  if (COLOR_MATRIX.has(name) || name === 'url') return unsupported(`${name}() is a CSS filter the canvas does not draw`);
  return invalid(`${JSON.stringify(name)} is not a filter function`);
}

/** `{ shown, steps }` for a filter value, or a refusal `{ kind, message }` as colours give. */
export function parseFilter(value) {
  if (typeof value !== 'string') return invalid(`a filter is a string, not ${value === null ? 'null' : typeof value}`);
  const text = value.trim();
  if (text.toLowerCase() === 'none') return { shown: 'none', steps: [] };
  const list = tokens(text);
  if (!list || !list.length) return invalid(`${JSON.stringify(value)} is not a filter list`);
  const steps = [];
  for (const fn of list) {
    const parsed = step(fn);
    if (!Array.isArray(parsed)) return parsed;
    steps.push(parsed);
  }
  if (steps.length > FILTER_STEPS) return unsupported(`a filter draws at most ${FILTER_STEPS} functions`);
  return { shown: text, steps };
}
