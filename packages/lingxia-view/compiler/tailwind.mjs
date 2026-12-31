import { compile, __unstable__loadDesignSystem as loadDesignSystem } from 'tailwindcss';
import postcss from 'postcss';
import { createHash, tailwindTheme } from './host.mjs';
import { tokenSelectorTheme, validateTokens, fontFaces, classRulesAsUtilities } from './stylesheets.mjs';
import { lowerAnimation, transitionEasing as lowerEasing } from './animation.mjs';
import { css as cssStyle, keywords, style as styleTable, limits, roles, hostRoles, scales, scaleDefaults } from '../src/generated/contract.js';
import { parseColor as parseCssColor, wireColor } from '../src/style/css-color.js';
import { parseFontLonghand } from '../src/style/font.js';

// Tailwind owns utility expansion and cascade order; this module lowers each
// rule's declarations to the CSS-named style the native renderer accepts and
// reports everything else instead of quietly producing a different design.

class Unsupported extends Error {}
// A color the grammar refuses; reported as VIEW_COLOR rather than unsupported.
class ColorError extends Unsupported {}
const unsupported = message => { throw new Unsupported(message); };

// calc() arithmetic over px, rem, em, %, vw and vh; rem resolves to 16px.
function evaluate(text) {
  const source = text.trim(); let i = 0;
  const space = () => { while (/\s/.test(source[i] ?? '')) i++; };
  const expect = char => { space(); if (source[i] !== char) unsupported(`unsupported value: ${text}`); i++; };
  const primary = () => {
    space();
    if (source.startsWith('calc(', i) || source[i] === '(') {
      i += source[i] === '(' ? 1 : 5;
      const value = sum(); expect(')'); return value;
    }
    // `<page>` already pads by the safe-area insets, so content inside it sees none left.
    const env = source.slice(i).match(/^env\(\s*safe-area-inset-(?:top|right|bottom|left)\s*(?:,[^()]*)?\)/);
    if (env) { i += env[0].length; return { value: 0, unit: 'px' }; }
    // `scale(space)`: one of a pack step, resolved by the host; it rides as a unit of its own.
    const step = source.slice(i).match(/^scale\(\s*([\w.]+)\s*\)/);
    if (step) {
      if (!scales.some(slot => slot.name === step[1])) unsupported(`unknown scale step ${step[1]}`);
      i += step[0].length; return { value: 1, unit: `@${step[1]}`, plus: 0 };
    }
    const extreme = source.slice(i).match(/^(max|min)\(/);
    if (extreme) {
      i += extreme[0].length;
      const values = [sum()];
      for (space(); source[i] === ','; space()) { i++; values.push(sum()); }
      expect(')');
      if (values.some(v => v.unit?.startsWith('@'))) scaled(text, 'min() or max()');
      const units = new Set(values.filter(v => v.value !== 0).map(v => v.unit));
      if (units.size > 1) unsupported(`unsupported calculation: ${text}`);
      const pick = Math[extreme[1]](...values.map(v => v.value));
      return { value: pick, unit: [...units][0] ?? 'px' };
    }
    const match = source.slice(i).match(/^(-?(?:\d*\.)?\d+(?:e[+-]?\d+)?)(px|rem|em|%|[dsl]?vw|[dsl]?vh)?/i);
    if (!match) unsupported(`unsupported value: ${text}`);
    i += match[0].length;
    // The View viewport has no browser chrome, so dynamic, small and large units coincide.
    const unit = match[2]?.toLowerCase().replace(/^[dsl](v[wh])$/, '$1') ?? '';
    if (unit === 'em') return { value: Number(match[1]), unit: '@em', plus: 0 };
    return unit === 'rem' ? { value: Number(match[1]) * 16, unit: 'px' } : { value: Number(match[1]), unit };
  };
  const product = () => {
    let left = primary();
    for (;;) {
      space();
      const op = source[i];
      if (op !== '*' && op !== '/') return left;
      i++;
      const right = primary();
      if (op === '*') {
        if (left.unit?.startsWith('@') && right.unit?.startsWith('@')) scaled(text, 'a product of two steps');
        if (left.unit && right.unit) unsupported(`unsupported calculation: ${text}`);
        const by = left.unit ? right.value : left.value, of = left.unit ? left : right;
        left = { value: left.value * right.value, unit: left.unit || right.unit, plus: (of.plus ?? 0) * by };
      } else {
        if (right.unit?.startsWith('@')) scaled(text, 'a division by a step');
        if (right.unit) unsupported(`unsupported calculation: ${text}`);
        left = { value: left.value / right.value, unit: left.unit, plus: (left.plus ?? 0) / right.value };
      }
    }
  };
  const sum = () => {
    let left = product();
    for (;;) {
      space();
      const op = source[i];
      if ((op !== '+' && op !== '-') || !/\s/.test(source[i + 1] ?? '')) return left;
      i++;
      const right = product(), sign = op === '+' ? 1 : -1;
      // n x step + px folds to [step, n, px]; two different steps do not fold.
      const step = [left, right].find(v => v.unit?.startsWith('@'));
      if (step) {
        const other = step === left ? right : left;
        if (other.unit?.startsWith('@') && other.unit !== step.unit) scaled(text, `two scale steps (${left.unit.slice(1)}, ${right.unit.slice(1)})`);
        if (other.unit !== step.unit && other.unit !== 'px' && other.value !== 0) unsupported(`unsupported calculation: ${text}`);
        const times = (left.unit === step.unit ? left.value : 0) + sign * (right.unit === step.unit ? right.value : 0);
        const plus = (left.plus ?? 0) + (left.unit === 'px' ? left.value : 0) + sign * ((right.plus ?? 0) + (right.unit === 'px' ? right.value : 0));
        left = { value: times, unit: step.unit, plus };
        continue;
      }
      if (left.unit !== right.unit && left.value !== 0 && right.value !== 0) unsupported(`unsupported calculation: ${text}`);
      left = { value: op === '+' ? left.value + right.value : left.value - right.value, unit: left.unit || right.unit };
    }
  };
  const result = sum(); space();
  if (i !== source.length || !Number.isFinite(result.value)) unsupported(`unsupported value: ${text}`);
  return result;
}

class ScaleError extends Unsupported {}
const scaled = (text, op) => { throw new ScaleError(`VIEW_SCALE: "${text}" combines a scale step with ${op}; write the step, a multiple of the spacing unit, or a fixed length`); };

// A step reference on the wire: `[slot, times, plus]`, resolved by the host against the pack.
const reference = ({ value, unit, plus }) => [scales.findIndex(slot => slot.name === unit.slice(1)), value || 0, plus || 0];
// Only the fields a step family lists follow the pack; elsewhere (transforms, borders, shadows)
// a step takes the built-in pack's value at build time.
let stepping = false;
function folded({ value, unit, plus }) {
  const slot = scales.findIndex(entry => entry.name === unit.slice(1));
  if (scaleDefaults[slot] === null) unsupported(`${unit.slice(1)} sizes only width, height, padding, margin, gap and inset`);
  return { value: value * scaleDefaults[slot] + plus, unit: 'px' };
}

// A length in pixels, or with `fraction` a unitless number where `%` means /100.
function number(value, length = false) {
  let result = evaluate(value);
  if (result.unit?.startsWith('@')) {
    if (length && stepping) return reference(result);
    result = folded(result);
  }
  const { value: amount, unit } = result;
  if (unit === 'px' || (unit === '' && (!length || amount === 0))) return amount;
  if (unit === '%' && !length) return amount / 100;
  return unsupported(`unsupported ${length ? 'length' : 'number'}: ${value}`);
}

function dimension(value) {
  if (['auto', 'fit-content', 'max-content', 'min-content'].includes(value)) return value;
  // `ch` resolves natively against the advance of "0" in the node's font.
  const ch = value.match(/^((?:\d*\.)?\d+)ch$/);
  if (ch) return `${Number(ch[1])}ch`;
  let result = evaluate(value);
  if (result.unit?.startsWith('@')) {
    if (stepping) return reference(result);
    result = folded(result);
  }
  const { value: amount, unit } = result;
  if (unit === '%' || unit === 'vw' || unit === 'vh') return `${Math.round(amount * 1e6) / 1e6}${unit}`;
  if (unit === 'px' || (unit === '' && amount === 0)) return amount;
  return unsupported(`unsupported length: ${value}`);
}

function values(value, count, lower) {
  const parts = postcss.list.space(value);
  if (!parts.length || parts.length > count) unsupported(`unsupported shorthand: ${value}`);
  const [top, right = top, bottom = top, left = right] = parts.map(lower);
  return count === 4 ? [top, right, bottom, left] : count === 2 ? [top, right] : [top];
}

// One color through the shared grammar; Tailwind's `role(x)` theme values are the role itself.
function parsed(value) {
  const result = parseCssColor(value.replace(/\brole\(((?:app\.)?[a-z0-9-]+)\)/g, '$1'));
  if (result.kind === 'invalid' || result.kind === 'unsupported') throw new ColorError(result.message.replace(/^VIEW_COLOR: /, ''));
  return result;
}

/** A color as the wire carries it: `#rrggbb[aa]`, a role or app color, `light-dark()`, a live `color-mix()`. */
const color = value => wireColor(parsed(value));
const isColor = value => { try { parsed(value); return true; } catch { return false; } };

/** The Tailwind color names for the roles: `text-muted` is `muted`, so the class reads `text-muted`. */
// The View's own variants and utility: `exit:` styles a removed element's ghost; `track:`, `range:`,
// `secondary:` and `thumb:` style a slider's parts; `transition-layout`
// adds FLIP position motion to whatever `transition-*` sets; `ease-spring*` time a transition by a spring;
// `touch-target-none` keeps a finger to the element's own box.
export const viewExtensions = `@custom-variant exit (&:where(.lx-exit));
@custom-variant side-top (&:where(.lx-side-top));
@custom-variant side-bottom (&:where(.lx-side-bottom));
@custom-variant side-start (&:where(.lx-side-start));
@custom-variant side-end (&:where(.lx-side-end));
@custom-variant regular (&:where(.lx-regular));
@custom-variant track (&::-lx-track);
@custom-variant range (&::-lx-range);
@custom-variant secondary (&::-lx-secondary);
@custom-variant thumb (&::-lx-thumb);
@theme {
  --font-sans: sans-serif;
  --font-serif: serif;
  --font-mono: monospace;
  --ease-spring: spring(0);
  --ease-spring-bouncy: spring(0.25);
}
@utility touch-target-none {
  --lx-touch-target: none;
}
@utility touch-target-auto {
  --lx-touch-target: auto;
}
@utility text-scale-none {
  --lx-text-scale-max: 1;
}
@utility text-scale-max-* {
  --lx-text-scale-max: --value(number, [number]);
}
@utility transition-layout {
  --lx-transition-layout: 1;
  transition-timing-function: var(--tw-ease, var(--default-transition-timing-function));
  transition-duration: var(--tw-duration, var(--default-transition-duration));
}
@utility transition-size {
  --lx-transition-size: 1;
  transition-timing-function: var(--tw-ease, var(--default-transition-timing-function));
  transition-duration: var(--tw-duration, var(--default-transition-duration));
}
@utility text-autospace {
  text-autospace: normal;
}
@utility text-no-autospace {
  text-autospace: no-autospace;
}
@utility glass-none {
  --lx-glass: none;
}
@utility glass-regular {
  --lx-glass: regular;
}
@utility glass-clear {
  --lx-glass: clear;
}
@utility glass-prominent {
  --lx-glass: prominent;
}
@utility glass-tint-* {
  --lx-glass-tint: --value(--color-*, [color]);
  --lx-glass-tint: --alpha(--value(--color-*, [color]) / calc(--modifier(integer) * 1%));
}
@utility scroll-edge-none {
  --lx-scroll-edge: none;
}
@utility scroll-edge-auto {
  --lx-scroll-edge: auto;
}
@utility glass-merge {
  --lx-glass-merge: calc(var(--spacing) * 3);
}
@utility glass-merge-* {
  --lx-glass-merge: --spacing(--value(number));
  --lx-glass-merge: --value([length]);
}`;
/** The `@theme` for an app's own colors: `bg-trend-up` lowers to `app.trend-up`. */
export const appColorTheme = names => names.length ? `@theme inline {\n${names.map(name => `  --color-${name}: role(app.${name});`).join('\n')}\n}` : '';

const colorTheme = names => `@theme inline {\n${names.map(role => `  --color-${role.replace(/^text-/, '')}: role(${role});`).join('\n')}\n}`;
export const roleTheme = colorTheme(roles);
// Only so `bg-shell` is refused as a color, by name, rather than as an unknown class. An app's own
// theme comes after and may take the name.
const hostRoleTheme = colorTheme(hostRoles);

// Steps stay symbolic: the host's pack decides their values at run time, as for colors.
const themeName = { type: name => `--text-${name}`, leading: name => `--text-${name}--line-height`, radius: name => name === 'DEFAULT' ? '--radius' : `--radius-${name}`, space: () => '--spacing', duration: name => `--transition-duration-${name}`, ease: name => `--ease-${name}` };
export const scaleTheme = `@theme inline {\n${scales.filter(slot => themeName[slot.family]).flatMap(slot => {
  const name = themeName[slot.family](slot.name.split('.').slice(1).join('.'));
  return [`  ${name}: scale(${slot.name});`];
}).join('\n')}\n}`;

function variables(value, vars, depth = 0) {
  if (depth > 32) unsupported('cyclic CSS variable');
  for (let start; (start = value.indexOf('var(')) !== -1;) {
    let end = start + 4, balance = 1;
    for (; end < value.length && balance; end++) {
      if (value[end] === '(') balance++;
      if (value[end] === ')') balance--;
    }
    if (balance) unsupported(`invalid CSS variable: ${value}`);
    const body = value.slice(start + 4, end - 1), comma = body.indexOf(',');
    const name = (comma < 0 ? body : body.slice(0, comma)).trim();
    const fallback = comma < 0 ? undefined : body.slice(comma + 1).trim();
    if (!(name in vars) && fallback === undefined) unsupported(`unresolved ${name}`);
    value = value.slice(0, start) + variables(vars[name] ?? fallback, vars, depth + 1) + value.slice(end);
  }
  return value;
}

// Families the theme declared with `@font-face`, by name, for the compile in progress.
let declaredFaces = new Set();

// The first generic ends a CSS family list: it always matches, so what follows never shows. Every
// name before it must be a face the theme declared.
function fontFamily(value) {
  const list = parseFontLonghand('fontFamily', value);
  if (list.kind !== 'value') unsupported(`font-family: ${list.message.replace(/^VIEW_FONT: /, '')}`);
  const end = list.value.findIndex(entry => entry.generic);
  const faces = end < 0 ? list.value : list.value.slice(0, end);
  const missing = faces.find(entry => !declaredFaces.has(entry.name));
  if (missing) unsupported(`unsupported font-family: ${missing.name} is not declared with @font-face in the theme (declare a bundled face, or use font-sans, font-serif, font-mono or a generic such as system-ui)`);
  const name = entry => /^-?[a-z_][\w-]*(?: -?[a-z_][\w-]*)*$/i.test(entry.name) ? entry.name : JSON.stringify(entry.name);
  return [...faces.map(name), end < 0 ? 'sans-serif' : list.value[end].name].join(', ');
}

// A font longhand kept as authored once the shared grammar takes it; the element lowers it in place.
function fontText(key, value) {
  const checked = parseFontLonghand(key, value.trim());
  if (checked.kind !== 'value') unsupported(`${key}: ${checked.message.replace(/^VIEW_FONT: /, '')}`);
  return value.trim();
}

function degrees(text) {
  const match = text.match(/^(-?(?:\d*\.)?\d+)(deg|turn|rad|grad)$/);
  if (!match) unsupported(`unsupported gradient angle: ${text}`);
  const value = Number(match[1]) * { deg: 1, turn: 360, rad: 180 / Math.PI, grad: 0.9 }[match[2]];
  if (Math.abs(value) > 36000) unsupported('gradient angle exceeds native bounds');
  return value;
}

// `at` positions as box fractions; keywords may come in either order, as in CSS.
function gradientCenter(text) {
  const parts = text.trim().split(/\s+/);
  const horizontal = { left: 0, right: 1 }, vertical = { top: 0, bottom: 1 };
  const fraction = part => part === 'center' ? .5 : /^-?(?:\d*\.)?\d+%$/.test(part) ? number(part)
    : unsupported(`unsupported gradient position: ${text}`);
  if (parts.length === 1) {
    const [part] = parts;
    if (part in vertical) return [.5, vertical[part]];
    return [part in horizontal ? horizontal[part] : fraction(part), .5];
  }
  if (parts.length !== 2) unsupported(`unsupported gradient position: ${text}`);
  let [x, y] = parts;
  if (x in vertical || y in horizontal) [x, y] = [y, x];
  const at = [x in horizontal ? horizontal[x] : fraction(x), y in vertical ? vertical[y] : fraction(y)];
  if (at.some(v => Math.abs(v) > 16)) unsupported('gradient position exceeds native bounds');
  return at;
}

/** Gradient geometry from a CSS prelude: `to right`, `45deg`, `circle closest-side at top`, `from 90deg`, each optionally `in oklab`. */
function gradientPosition(text) {
  const match = text.trim().match(/^([\s\S]*?)(?:\s*\bin (srgb|oklab))?$/);
  let rest = match[1].trim();
  const out = { colorSpace: match[2] ?? 'srgb' };
  const at = rest.match(/(?:^|\s)at\s+(.+)$/);
  if (at) { out.at = gradientCenter(at[1]); rest = rest.slice(0, at.index).trim(); }
  const from = rest.match(/^from\s+(\S+)$/);
  if (from) out.from = degrees(from[1]);
  else if (/^-?(?:\d*\.)?\d+(?:deg|turn|rad|grad)$/.test(rest)) out.angle = degrees(rest);
  else if (rest.startsWith('to ')) {
    const directions = { 'to top':'top', 'to right':'right', 'to bottom':'bottom', 'to left':'left',
      'to top right':'top-right', 'to right top':'top-right', 'to bottom right':'bottom-right', 'to right bottom':'bottom-right',
      'to bottom left':'bottom-left', 'to left bottom':'bottom-left', 'to top left':'top-left', 'to left top':'top-left' };
    out.direction = directions[rest.replace(/\s+/g, ' ')] ?? unsupported(`unsupported gradient direction: ${text}`);
  } else if (/^(?:\d*\.)?\d+%\s+(?:\d*\.)?\d+%$/.test(rest)) out.radii = rest.split(/\s+/).map(part => number(part));
  else for (const token of rest.split(/\s+/).filter(Boolean)) {
    if (['circle', 'ellipse'].includes(token) && !out.shape) out.shape = token;
    else if (['closest-side', 'closest-corner', 'farthest-side', 'farthest-corner'].includes(token) && !out.size) out.size = token;
    else unsupported(`unsupported gradient shape: ${text}`);
  }
  return out;
}

const geometryKeys = { linear: ['direction', 'angle'], radial: ['shape', 'size', 'radii', 'at'], conic: ['from', 'at'] };
// Any gradient may be laid out as a sized, positioned layer.
for (const keys of Object.values(geometryKeys)) keys.push('layerSize', 'layerPosition');

/** The wire gradient for a kind, rejecting geometry CSS would drop the declaration for. */
function gradientValue(kind, position, stops) {
  const { colorSpace = 'srgb', ...geometry } = position ?? {};
  for (const key of Object.keys(geometry))
    if (!geometryKeys[kind].includes(key)) unsupported(`${kind} gradients do not take ${key}`);
  if (kind === 'linear' && geometry.angle === undefined && geometry.direction === undefined) geometry.direction = 'bottom';
  const [low, high] = kind === 'linear' ? [-16, 16] : kind === 'radial' ? [0, 16] : [0, 1];
  if (stops.some(stop => stop.offset < low || stop.offset > high)) unsupported(`${kind} gradient stop outside ${low * 100}%..${high * 100}%`);
  return { ...(kind === 'linear' ? {} : { kind }), ...geometry, colorSpace, stops };
}

// A complete `linear-|radial-|conic-gradient(...)` value, as authored in arbitrary values and theme tokens.
function cssGradient(value) {
  const match = value.trim().match(/^(linear|radial|conic)-gradient\(([\s\S]*)\)$/);
  if (!match) unsupported(`unsupported background-image: ${value}`);
  const kind = match[1], args = postcss.list.comma(match[2]);
  const isStop = text => isColor(postcss.list.space(text)[0] ?? '');
  const position = args.length && !isStop(args[0]) ? gradientPosition(args.shift()) : undefined;
  const offset = token => {
    if (/^-?(?:\d*\.)?\d+%$/.test(token)) return number(token);
    if (kind === 'conic' && /(?:deg|turn|rad|grad)$/.test(token)) return degrees(token) / 360;
    if (token === '0') return 0;
    return unsupported(`gradient stop positions must be percentages: ${token}`);
  };
  const stops = [];
  for (const arg of args) {
    const [tint, ...positions] = postcss.list.space(arg);
    if (!isStop(tint) || positions.length > 2) unsupported(`unsupported gradient stop: ${arg}`);
    const hex = color(tint);
    if (hex === 'currentColor') unsupported('currentColor in a gradient stop (name the color)');
    if (!positions.length) stops.push({ color: hex });
    for (const position of positions) stops.push({ color: hex, offset: offset(position) });
  }
  if (stops.length < 2 || stops.length > 16) unsupported('gradients need 2..16 stops');
  // CSS stop fixup: ends default to 0 and 1, later stops clamp to earlier ones, gaps spread evenly.
  stops[0].offset ??= 0;
  stops[stops.length - 1].offset ??= 1;
  for (let i = 1; i < stops.length; i++) {
    if (stops[i].offset === undefined) {
      let j = i; while (stops[j].offset === undefined) j++;
      const start = stops[i - 1].offset, end = Math.max(start, stops[j].offset);
      for (let k = i; k < j; k++) stops[k].offset = start + (end - start) * (k - i + 1) / (j - i + 1);
    }
    stops[i].offset = Math.max(stops[i - 1].offset, stops[i].offset);
  }
  return gradientValue(kind, position, stops.map(({ offset, color }) => ({ offset, color })));
}

// `<position> [/ <size>]` of a background layer: percentages (or 0 and keywords) as fractions.
function backgroundLayer(text) {
  const [position, size] = text.split('/').map(part => part.trim());
  const keyword = { left: 0, top: 0, center: .5, right: 1, bottom: 1 };
  const fraction = token => token in keyword ? keyword[token] : token === '0' ? 0
    : /^-?(?:\d*\.)?\d+%$/.test(token) ? number(token) : unsupported(`background position and size take percentages: ${token}`);
  const pair = part => { const tokens = part.split(/\s+/).filter(Boolean); return [fraction(tokens[0]), fraction(tokens[1] ?? (tokens[0] in keyword ? 'center' : tokens[0]))]; };
  const layer = {};
  if (position) layer.layerPosition = pair(position);
  if (size) {
    layer.layerSize = pair(size);
    if (layer.layerSize.some(v => v <= 0 || v > 16)) unsupported(`background size out of range: ${size}`);
  }
  return layer;
}

function gradientDeclaration(prop, raw, local, gradient) {
  if (prop === 'background-image') {
    const variable = raw.replace(/\s/g, '').match(/^(linear|radial|conic)-gradient\(var\(--tw-gradient-stops(?:,[^()]*)?\)\)$/);
    if (raw === 'none') gradient.enabled = false;
    else if (variable) Object.assign(gradient, { enabled: true, kind: variable[1], fixed: null });
    else Object.assign(gradient, { enabled: true, fixed: cssGradient(variables(raw, local)) });
    return;
  }
  if (prop === '--tw-gradient-stops') {
    const expression = raw.replace(/\s/g, '');
    if (expression === 'var(--tw-gradient-via-stops)') gradient.source = 'via';
    else if (expression === 'var(--tw-gradient-via-stops,var(--tw-gradient-position),var(--tw-gradient-from)var(--tw-gradient-from-position),var(--tw-gradient-to)var(--tw-gradient-to-position))') gradient.source = 'fallback';
    else unsupported(`unsupported gradient stops: ${raw}`);
    return;
  }
  if (prop === '--tw-gradient-via-stops') {
    const expression = raw.replace(/\s/g, '');
    if (expression === 'initial') gradient.via = false;
    else if (expression === 'var(--tw-gradient-position),var(--tw-gradient-from)var(--tw-gradient-from-position),var(--tw-gradient-via)var(--tw-gradient-via-position),var(--tw-gradient-to)var(--tw-gradient-to-position)') gradient.via = true;
    else unsupported(`unsupported gradient via stops: ${raw}`);
    return;
  }
  const value = variables(raw, local);
  if (prop === '--tw-gradient-position') gradient.position = gradientPosition(value);
  else {
    const match = prop.match(/^--tw-gradient-(from|via|to)(-position)?$/);
    if (!match) unsupported(`unsupported gradient property: ${prop}`);
    if (match[2]) {
      if (!/^-?(?:\d*\.)?\d+%$/.test(value)) unsupported(`unsupported gradient stop position: ${value}`);
      const offset = number(value);
      if (Math.abs(offset) > 16) unsupported('gradient stop exceeds native bounds');
      gradient[`${match[1]}Offset`] = offset;
    } else gradient[`${match[1]}Color`] = color(value);
  }
}

// Tailwind's elevation layers are black at a low alpha; they take the theme's shadow ink instead.
function shadowInk(value) {
  const black = /^#000000([0-9a-f]{2})?$/i.exec(value);
  const alpha = black ? parseInt(black[1] ?? 'ff', 16) : 0;
  // A transparent layer stays transparent: it is an off state, not an ink.
  return alpha > 0 ? `shadow/${Math.max(1, Math.round(alpha / 2.55))}` : value;
}

function shadowLayers(value, local) {
  if (value === 'none') return [];
  // A variable may hold several layers, so split again after substitution.
  const layers = postcss.list.comma(value).flatMap(layer => {
    const useColor = layer.includes('var(--tw-shadow-color,');
    return postcss.list.comma(variables(layer, local)).filter(part => part !== 'none').map(part => [part, useColor]);
  }).map(([layer, useColor]) => {
    const tokens = postcss.list.space(layer);
    const lengths = [], colors = [];
    for (const token of tokens) {
      if (/^-?(?:\d*\.)?\d+(?:px|rem)?$/.test(token)) {
        if (!/px|rem/.test(token) && Number(token) !== 0) unsupported(`shadow length needs a unit: ${token}`);
        lengths.push(number(token, true));
      }
      else if (token === 'inset') unsupported('inset shadows are not supported yet');
      else colors.push(token);
    }
    if (lengths.length < 2 || lengths.length > 4 || colors.length > 1) unsupported(`unsupported box-shadow: ${layer}`);
    const [offsetX,offsetY,blur=0,spread=0] = lengths;
    if ([offsetX,offsetY,spread].some(value => Math.abs(value)>1024) || blur<0 || blur>256) unsupported('shadow exceeds native bounds');
    const tint = colors[0] ?? 'currentColor';
    return {offsetX,offsetY,blur,spread,color:tint.toLowerCase()==='currentcolor'?'currentColor':shadowInk(color(tint)),useColor};
  });
  if (layers.length > 8) unsupported('too many box shadows');
  return layers;
}

function shadowDeclaration(prop, raw, local, shadow) {
  if (prop === '--tw-shadow') shadow.layers = shadowLayers(raw, local);
  else if (prop === '--tw-shadow-color') shadow.color = color(variables(raw,local));
  else if (prop === '--tw-ring-color') shadow.ringColor = color(variables(raw,local));
  else if (prop === '--tw-ring-shadow') {
    const match = raw.match(/^var\(--tw-ring-inset,\)\s+0 0 0 calc\((.+?) \+ var\(--tw-ring-offset-width\)\) var\(--tw-ring-color, currentcolor\)$/i);
    if (!match) unsupported(`unsupported ring geometry: ${raw}`);
    const width = number(variables(match[1],local),true);
    if (width < 0 || width > 1024) unsupported('ring exceeds native bounds');
    shadow.ringWidth = width;
  }
  else if (prop === '--tw-ring-offset-width') {
    const offset = number(variables(raw,local),true);
    if (offset < 0 || offset > 1024) unsupported('ring offset exceeds native bounds');
    shadow.ringOffset = offset;
  }
  else if (prop === '--tw-ring-offset-color') shadow.ringOffsetColor = color(variables(raw,local));
  else if (prop === '--tw-ring-offset-shadow') {
    // The band CSS paints in the offset color; the native ring leaves a gap unless a role fills it.
    if (!/^var\(--tw-ring-inset,\)\s+0 0 0 var\(--tw-ring-offset-width\) var\(--tw-ring-offset-color\)$/i.test(raw)) unsupported(`unsupported ring offset: ${raw}`);
  }
  else if (prop === '--tw-inset-ring-color') shadow.insetRingColor = color(variables(raw,local));
  else if (prop === '--tw-inset-ring-shadow') {
    const match = raw.match(/^inset 0 0 0 (.+?) var\(--tw-inset-ring-color, currentcolor\)$/i);
    if (!match) unsupported(`unsupported inset ring geometry: ${raw}`);
    const width = number(variables(match[1],local),true);
    if (width < 0 || width > 1024) unsupported('inset ring exceeds native bounds');
    shadow.insetRingWidth = width;
  }
  else if (prop === '--tw-ring-inset') unsupported('ring-inset (use inset-ring-*)');
  else if (prop === 'box-shadow') {
    shadow.enabled = true;
    const composite = 'var(--tw-inset-shadow),var(--tw-inset-ring-shadow),var(--tw-ring-offset-shadow),var(--tw-ring-shadow),var(--tw-shadow)';
    shadow.composite = raw.replace(/\s/g,'') === composite;
    if (!shadow.composite) {
      if (raw.includes('var(--tw-')) unsupported(`unsupported shadow composition: ${raw}`);
      shadow.fixedLayers = shadowLayers(raw, local);
    }
  } else unsupported(`unsupported shadow property: ${prop}`);
}

function backdropValue(name, raw, vars) {
  const value = variables(raw, vars).trim();
  if (!value) return null;
  const match = value.match(name === 'blur' ? /^blur\(([^()]*)\)$/ : /^saturate\(([^()]*)\)$/);
  if (!match) unsupported(`unsupported backdrop ${name}: ${value}`);
  const argument = match[1].trim();
  const n = name === 'blur' ? number(argument, true) : argument.endsWith('%') ? number(argument.slice(0,-1)) / 100 : number(argument);
  if (!Number.isFinite(n) || n < 0 || n > (name === 'blur' ? 64 : 16)) unsupported(`unsupported backdrop ${name}: ${value}`);
  return n;
}

// `mask-image` fades: Tailwind's edge masks (`mask-t-from-*` …) and arbitrary linear gradients
// to a side, as alpha stops the renderer intersects. Radial and conic masks are refused.
function maskPosition(text) {
  let result = evaluate(text);
  if (result.unit?.startsWith('@')) result = folded(result);
  const { value, unit } = result;
  if (unit === '%') return { offset: value / 100 };
  if (unit === 'px' || (unit === '' && value === 0)) return { px: value };
  return unsupported(`unsupported mask position: ${text}`);
}
// A fade reads only the color's alpha: a role's `/NN`, or a fixed color's own.
function maskAlpha(text) {
  const value = parsed(text.trim());
  if (value.kind === 'rgba') return value.rgba[3] / 255;
  if (value.kind === 'role' || value.kind === 'app') return value.alpha / 100;
  return unsupported(`mask color ${text} (a mask reads only alpha; write black/NN or transparent)`);
}
function maskLayer(source) {
  const match = source.trim().match(/^linear-gradient\(([\s\S]*)\)$/);
  if (!match) unsupported(`mask-image: ${source} (only linear-gradient fades to a side are drawn)`);
  const args = postcss.list.comma(match[1]);
  const side = args[0].match(/^to\s+(top|bottom|left|right)$/)?.[1];
  if (!side) {
    // Tailwind's neutral layer: an opaque gradient masks nothing.
    if (args.every(arg => maskAlpha(arg) === 1)) return null;
    unsupported(`mask-image: ${source} (a fade needs a side: to top, to bottom, to left or to right)`);
  }
  const stops = args.slice(1).map(arg => {
    const [tint, position, ...rest] = postcss.list.space(arg);
    if (rest.length) unsupported(`unsupported mask stop: ${arg}`);
    return { alpha: maskAlpha(tint), ...(position === undefined ? {} : maskPosition(position)) };
  });
  if (stops.length < 2 || stops.length > 16) unsupported('mask fades need 2..16 stops');
  if (stops[0].offset === undefined && stops[0].px === undefined) stops[0].offset = 0;
  const last = stops[stops.length - 1];
  if (last.offset === undefined && last.px === undefined) last.offset = 1;
  if (stops.some(stop => stop.offset === undefined && stop.px === undefined)) unsupported('mask stops between ends need positions');
  return { to: side, stops };
}
function maskDeclaration(prop, raw, local, mask) {
  const value = variables(raw, local).trim();
  if (prop === 'mask-composite' || prop === '-webkit-mask-composite') {
    if (!['intersect', 'source-in'].includes(value)) unsupported(`mask-composite: ${value} (masks intersect)`);
    return;
  }
  if (prop === 'mask-image' || prop === '-webkit-mask-image') {
    if (raw.replace(/\s/g, '') === 'var(--tw-mask-linear),var(--tw-mask-radial),var(--tw-mask-conic)') Object.assign(mask, { edges: true, fixed: null, none: false });
    else if (value === 'none') Object.assign(mask, { none: true, edges: false, fixed: null });
    else {
      const layers = postcss.list.comma(value).map(maskLayer).filter(Boolean);
      if (layers.length > 4) unsupported('at most 4 mask layers');
      Object.assign(mask, { fixed: layers, edges: false, none: false });
    }
    return;
  }
  if (prop === '--tw-mask-linear') {
    if (raw.replace(/\s/g, '') !== 'var(--tw-mask-left),var(--tw-mask-right),var(--tw-mask-bottom),var(--tw-mask-top)') unsupported(`mask-linear: ${raw} (use the mask-t/b/l/r edge fades)`);
    return;
  }
  if (prop.startsWith('--tw-mask-radial') || prop.startsWith('--tw-mask-conic')) unsupported('radial and conic masks (use the mask-t/b/l/r edge fades)');
  const edge = prop.match(/^--tw-mask-(top|bottom|left|right)$/);
  if (edge) { mask[edge[1]] = true; return; }
  const part = prop.match(/^--tw-mask-(top|bottom|left|right)-(from|to)-(position|color)$/);
  if (!part) unsupported(`mask property ${prop}`);
  mask[`${part[1]}-${part[2]}-${part[3]}`] = part[3] === 'position' ? maskPosition(value) : maskAlpha(value);
}

function backdropDeclaration(prop, raw, vars, backdrop) {
  if (prop.startsWith('--tw-backdrop-')) {
    const name = {'--tw-backdrop-blur':'blur', '--tw-backdrop-saturate':'saturation'}[prop];
    if (!name) unsupported(`unsupported backdrop property: ${prop}`);
    backdrop[name] = backdropValue(name === 'blur' ? 'blur' : 'saturate', raw, vars);
  } else if (raw.trim() === 'none') backdrop.mode = 'none';
  else if (raw.includes('var(--tw-backdrop-')) {
    // Tailwind composes independently cascading filter variables in this order.
    const remainder = raw.replace(/var\(--tw-backdrop-(?:blur|brightness|contrast|grayscale|hue-rotate|invert|opacity|saturate|sepia),\)/g, '').trim();
    if (remainder) unsupported(`unsupported backdrop filter: ${raw}`);
    backdrop.mode = 'variables';
  } else {
    const value = variables(raw, vars).trim();
    const match = value.match(/^(blur\([^()]*\))?\s*(saturate\([^()]*\))?$/);
    if (!match || (!match[1] && !match[2])) unsupported(`unsupported backdrop filter: ${value}`);
    backdrop.mode = 'fixed';
    backdrop.fixed = {blur:match[1] ? backdropValue('blur',match[1],vars) : 0,
      saturation:match[2] ? backdropValue('saturate',match[2],vars) : 1};
  }
}

const supportedConditions = ['(color: color-mix(in lab, red, red))', '(background-image: linear-gradient(in lab, red, red))'];

// CSS shorthands expand to longhands in top, right, bottom, left order; the
// contract names which author style key each longhand sets.
const edges = ['top', 'right', 'bottom', 'left'];
const shorthands = {
  'border-width': edges.map(edge => `border-${edge}-width`),
  'border-inline-width': ['border-left-width', 'border-right-width'],
  'border-block-width': ['border-top-width', 'border-bottom-width'],
  inset: edges, 'inset-inline': ['left', 'right'], 'inset-block': ['top', 'bottom'],
};
for (const family of ['padding', 'margin']) {
  shorthands[family] = edges.map(edge => `${family}-${edge}`);
  shorthands[`${family}-inline`] = [`${family}-left`, `${family}-right`];
  shorthands[`${family}-block`] = [`${family}-top`, `${family}-bottom`];
}

// One CSS longhand value lowered by the author style key it sets.
const stepKinds = new Set(['dimension', 'basis', 'margin', 'inset', 'length', 'font-size', 'line-height']);
function longhand(prop, value) {
  const key = cssStyle[prop];
  stepping = stepKinds.has(styleTable[key].lower) && !/^border(?:-[a-z]+)*-width$/.test(prop);
  try { return lowered(prop, key, value); } finally { stepping = false; }
}

function lowered(prop, key, value) {
  switch (styleTable[key].lower) {
    case 'dimension': return dimension(value);
    case 'basis': return value === 'auto' ? 'auto' : dimension(value);
    case 'margin': return value === 'auto' ? 'auto' : number(value, true);
    case 'inset': {
      // `anchor(center)` puts this edge on the center line of the anchor of the popover it sits in.
      if (/^anchor\(/.test(value)) {
        if (/^anchor\(\s*center\s*\)$/.test(value)) return 'anchor(center)';
        unsupported(`inset ${value} (only anchor(center) is supported, on an absolutely positioned element inside an anchored popover)`);
      }
      const lowered = dimension(value);
      if (typeof lowered === 'string' && !lowered.endsWith('%')) unsupported(`unsupported inset: ${value}`);
      return lowered;
    }
    // The native radius is bounded and clamps to half the shorter box edge.
    case 'length': return prop.endsWith('radius') && /^calc\(infinity\s*\*\s*1px\)$/.test(value) ? 16384 : number(value, true);
    // `em` and `%` of a font size are the parent's, which only the element's place in the tree knows.
    case 'font-size': return /^-?(?:\d*\.)?\d+(?:em|%)$/.test(value.trim()) ? fontText('fontSize', value) : number(value, true);
    case 'font-weight': return /^(?:normal|bold|bolder|lighter)$/i.test(value.trim()) ? fontText('fontWeight', value) : number(value);
    case 'font-style': case 'font-stretch': case 'font-variant-caps': return fontText(key, value);
    case 'number': case 'opacity': return number(value);
    case 'color': return ['borderColor', 'backgroundColor', 'textDecorationColor'].includes(key) && value.toLowerCase() === 'currentcolor' ? 'currentColor' : color(value);
    case 'aspect-ratio': {
      if (value === 'auto') return value;
      const ratio = value.match(/^((?:\d*\.)?\d+)\s*(?:\/\s*((?:\d*\.)?\d+))?$/);
      if (!ratio || !(Number(ratio[2] ?? 1) > 0)) unsupported(`aspect-ratio: ${value}`);
      return Number(ratio[1]) / Number(ratio[2] ?? 1);
    }
    case 'family': return fontFamily(value);
    case 'z-index':
      if (!/^-?\d+$/.test(value)) unsupported(`z-index: ${value}`);
      return Number(value);
    case 'grid-template': case 'grid-auto': {
      if (/\[|subgrid|masonry|calc\(|var\(/.test(value)) unsupported(`${prop}: ${value} (named lines, subgrid and calc are not supported)`);
      // Lengths reach native in pixels; the track grammar itself is checked there.
      return value.replace(/(-?(?:\d*\.)?\d+)rem\b/g, (_, n) => `${Number(n) * 16}px`).replace(/\s+/g, ' ').trim();
    }
    case 'grid-line': case 'object-position': return value.replace(/\s+/g, ' ').trim();
    case 'grid-flow': return value.replace(/\s+/g, ' ').trim();
    case 'order': {
      if (/^calc\(-infinity\)$/.test(value)) return -10000;
      if (/^calc\(infinity\)$/.test(value)) return 10000;
      if (!/^-?\d+$/.test(value)) unsupported(`order: ${value}`);
      return Number(value);
    }
    case 'snap-type': {
      // Every snap is mandatory natively: the strictness Tailwind appends is dropped.
      const axis = value.trim().split(/\s+/)[0];
      if (!keywords[key]?.includes(axis)) unsupported(`${prop}: ${value}`);
      return axis;
    }
    case 'line-clamp':
      if (!/^\d+$/.test(value)) unsupported(`line clamp: ${value}`);
      return Number(value);
    case 'letter-spacing': {
      const em = value.match(/^(-?(?:\d*\.)?\d+)em$/);
      return em ? `${Number(em[1])}em` : value === 'normal' ? 0 : number(value, true);
    }
    case 'line-height': {
      if (/^(?:normal|-?(?:\d*\.)?\d+(?:em|%))$/.test(value.trim())) return fontText('lineHeight', value);
      const result = evaluate(value), { value: amount, unit } = result;
      if (unit?.startsWith('@')) return reference(result);
      if (unit === 'px') return `${amount}px`;
      if (unit === '') return amount;
      return unsupported(`line-height: ${value}`);
    }
    default:
      // `justify-self-start|end` emit the flex spellings, which mean start/end on a grid item.
      if (prop === 'justify-self' && (value === 'flex-start' || value === 'flex-end')) return value.slice(5);
      if (prop === 'justify-self' && value === 'safe flex-end') return 'safe end';
      if (!keywords[key]?.includes(value)) unsupported(`${prop}: ${value}`);
      return value;
  }
}
// Properties with no native counterpart, each naming what to write instead.
const undrawn = [
  [/^animation-[a-z-]+$/, 'animation longhands (use an animate-* utility)'],
  [/^outline/, 'outline (use ring-* for a focus ring)'],
];

function angle(text) {
  const negated = text.match(/^calc\(([\s\S]+?)\s*\*\s*-1\)$/);
  return negated ? -angle(negated[1]) : degrees(text);
}

function translateLength(text) {
  let result = evaluate(text);
  if (result.unit?.startsWith('@')) result = folded(result);
  const { value, unit } = result;
  if (unit === '%') return `${Math.round(value * 1e6) / 1e6}%`;
  if (unit === 'px' || (unit === '' && value === 0)) return value;
  return unsupported(`unsupported translate: ${text}`);
}

// Tailwind composes translate and scale from per-axis variables that cascade independently.
function transformDeclaration(prop, raw, local, style, transform) {
  const value = variables(raw, local).trim();
  const axis = prop.match(/^--tw-(translate|scale)-(x|y)$/);
  if (axis) {
    const parts = postcss.list.space(value);
    // `translate-[x_y]` writes both axes into each variable.
    const part = parts.length === 2 ? parts[axis[2] === 'x' ? 0 : 1] : value;
    transform[`${axis[1]}${axis[2].toUpperCase()}`] = axis[1] === 'translate' ? translateLength(part) : number(part);
    return;
  }
  if (prop === 'rotate') { style.rotate = value === 'none' ? 0 : angle(value); return; }
  if (prop === 'transform-origin') {
    style.transformOrigin = gradientCenter(value.replace(/(^|\s)0(?=\s|$)/g, '$10%'));
    return;
  }
  if (prop === 'transform') {
    if (value) unsupported(`transform: ${value} (only translate, rotate and scale)`);
    return;
  }
  const kind = prop === 'translate' ? 'translate' : 'scale';
  if (raw.includes(`var(--tw-${kind}-z)`)) unsupported(`${kind}-z (3D transforms; use ${kind}-x-* or ${kind}-y-*)`);
  transform[kind] = true;
  if (raw.replace(/\s/g, '') === `var(--tw-${kind}-x)var(--tw-${kind}-y)`) return;
  const [x, y] = postcss.list.space(value);
  const lower = kind === 'translate' ? translateLength : number;
  transform[`${kind}X`] = lower(x);
  transform[`${kind}Y`] = y === undefined ? (kind === 'scale' ? transform.scaleX : 0) : lower(y);
}

// CSS transition properties onto the painted properties a transition may animate.
const transitionTargets = {
  opacity: ['opacity'], transform: ['transform'], translate: ['transform'], scale: ['transform'], rotate: ['transform'],
  width: ['size'], height: ['size'],
  color: ['fg'], fill: ['fg'], stroke: ['fg'], 'text-decoration-color': ['fg'], 'background-color': ['bg'],
  '--tw-gradient-from': ['bg'], '--tw-gradient-via': ['bg'], '--tw-gradient-to': ['bg'], 'border-color': ['border'], 'box-shadow': ['shadow'],
  // `transition-[d]`: a <vector>'s paths, strokes and solid colors move between sources of the same shape.
  d: ['d'],
  all: ['opacity', 'transform', 'bg', 'fg', 'border', 'shadow'],
};
// Listed by Tailwind's defaults but without a native paint to animate; they never animate in CSS terms here either.
const transitionInert = new Set(['outline-color', 'filter', '-webkit-backdrop-filter', 'backdrop-filter', 'display', 'content-visibility', 'overlay', 'pointer-events']);
const layoutProperty = /^(?:width|height|min-|max-|padding|margin|inset|top|right|bottom|left|gap|row-gap|column-gap|flex|grid|font-size|line-height|letter-spacing|border(?:-[a-z]+)?-width|border-radius)/;

function transitionMs(value) {
  const step = value.trim().match(/^scale\((duration\.\w+)\)$/);
  if (step) return reference({ value: 1, unit: `@${step[1]}`, plus: 0 });
  const match = value.trim().match(/^((?:\d*\.)?\d+)(ms|s)$/);
  if (!match) unsupported(`unsupported transition time: ${value}`);
  const ms = Number(match[1]) * (match[2] === 's' ? 1000 : 1);
  if (ms > limits.transitionMs) unsupported(`transition time over ${limits.transitionMs}ms: ${value}`);
  return ms;
}

function easing(value) {
  const step = value.trim().match(/^scale\((ease\.\w+)\)$/);
  return step ? reference({ value: 1, unit: `@${step[1]}`, plus: 0 }) : lowerEasing(value);
}

function transitionDeclaration(prop, raw, local, motion) {
  const value = variables(raw, local).trim();
  if (prop === 'transition') unsupported(`transition: ${raw} (use transition-*, duration-*, delay-* and ease-* utilities)`);
  if (prop === 'transition-property') {
    const properties = new Set();
    for (const name of value === 'none' ? [] : postcss.list.comma(value)) {
      if (transitionTargets[name]) transitionTargets[name].forEach(target => properties.add(target));
      else if (layoutProperty.test(name)) unsupported(`transition of ${name} animates layout; nearest supported: transition-size (width and height), transition-layout (position), transition-transform or transition-opacity`);
      else if (!transitionInert.has(name)) unsupported(`transition of ${name}`);
    }
    motion.properties = [...properties];
  } else if (prop === '--lx-transition-layout') motion.layout = true;
  else if (prop === '--lx-transition-size') motion.size = true;
  else if (prop === '--tw-duration') motion.duration = transitionMs(value);
  else if (prop === 'transition-duration') {
    // `var(--tw-duration, default)` follows whichever duration-* utility applies.
    if (raw.includes('var(--tw-duration')) motion.durationDefault = transitionMs(value);
    else motion.duration = transitionMs(value);
  } else if (prop === 'transition-delay') motion.delay = transitionMs(value);
  else if (prop === '--tw-ease') motion.easing = easing(value);
  else if (prop === 'transition-timing-function') {
    if (raw.includes('var(--tw-ease')) motion.easingDefault = easing(value);
    else motion.easing = easing(value);
  } else unsupported(`${prop}: ${raw}`);
}

function declarations(nodes, vars, root) {
  nodes = nodes.flatMap(node => node.type === 'atrule' && node.name === 'supports' && supportedConditions.includes(node.params) ? node.nodes : [node]);
  const style = {}, gradient = {}, shadow = {}, backdrop = {}, transform = {}, variant = {}, motion = {}, mask = {}, local = { ...vars };
  let pairedLeading = false;
  for (const node of nodes) if (node.type === 'decl' && node.prop.startsWith('--')) local[node.prop] = node.value;
  const clamp = nodes.some(node => node.type === 'decl' && node.prop === '-webkit-line-clamp');
  for (const node of nodes) {
    if (node.type === 'comment') continue;
    if (node.type !== 'decl') unsupported(`nested rule ${node.toString().split('{')[0].trim()}`);
    const { prop } = node;
    if (node.important) unsupported('!important utilities');
    if (prop === 'animation') {
      style.animation = lowerAnimation(node.value, root, value => variables(value, local));
      continue;
    }
    if (/^transition(?:-property|-duration|-delay|-timing-function)?$/.test(prop) || ['--tw-duration', '--tw-ease', '--lx-transition-layout', '--lx-transition-size'].includes(prop)) {
      transitionDeclaration(prop, node.value, local, motion); continue;
    }
    // Of the filter functions only blur is drawn; the others leave the rule with nothing to draw.
    if (prop === '--tw-blur') { const value = variables(node.value, local).trim(); style.filter = value || 'none'; continue; }
    if (prop === 'filter') {
      if (/^var\(--tw-blur,\)/.test(node.value.replace(/\s/g, ''))) continue;
      const value = variables(node.value, local).trim();
      if (!/^blur\([^()]*\)$|^none$/.test(value)) unsupported(`filter: ${value} (only blur(…) is drawn)`);
      style.filter = value; continue;
    }
    if (prop.startsWith('--tw-mask-') || /^(?:-webkit-)?mask-(?:image|composite)$/.test(prop)) { maskDeclaration(prop, node.value, local, mask); continue; }
    if (prop.startsWith('--tw-backdrop-') || prop === 'backdrop-filter' || prop === '-webkit-backdrop-filter') { backdropDeclaration(prop, node.value, local, backdrop); continue; }
    if (prop.startsWith('--tw-shadow') || prop.startsWith('--tw-ring-') || prop.startsWith('--tw-inset-') || prop === 'box-shadow') { shadowDeclaration(prop, node.value, local, shadow); continue; }
    if (prop.startsWith('--tw-gradient-') || prop === 'background-image') { gradientDeclaration(prop, node.value, local, gradient); continue; }
    // `background: <gradient>, <color>`: one image layer over the base color.
    if (prop === 'background') {
      const layers = postcss.list.comma(variables(node.value, local).trim());
      const base = /gradient\(/.test(layers.at(-1)) ? undefined : layers.pop();
      if (layers.length > 1) unsupported('background with more than one image layer');
      if (layers.length) {
        // `<gradient> <position> / <size>`: the image laid out in its own rect, for a sweep.
        const layer = layers[0].trim();
        let end = layer.indexOf('(') + 1, depth = 1;
        if (!/^(?:linear|radial|conic)-gradient\(/.test(layer)) unsupported(`background: ${layer}`);
        for (; end < layer.length && depth; end++) depth += layer[end] === '(' ? 1 : layer[end] === ')' ? -1 : 0;
        gradientDeclaration('background-image', layer.slice(0, end), local, gradient);
        if (layer.slice(end).trim()) Object.assign(gradient.fixed, backgroundLayer(layer.slice(end)));
      }
      if (base !== undefined) style.backgroundColor = longhand('background-color', base);
      continue;
    }
    if (prop === 'border') {
      const parts = postcss.list.space(variables(node.value, local).trim());
      const width = parts.find(part => /^(?:\d*\.)?\d+(?:px|rem)?$/.test(part));
      const kind = parts.find(part => ['solid', 'dashed', 'dotted'].includes(part));
      const tint = parts.filter(part => part !== width && part !== kind);
      if (tint.length > 1 || parts.includes('none')) unsupported(`border: ${node.value}`);
      const lowered = number(width ?? '3px', true);
      for (const edge of edges) style[cssStyle[`border-${edge}-width`]] = lowered;
      if (kind) style.borderStyle = longhand('border-style', kind);
      if (tint.length) style.borderColor = longhand('border-color', tint[0]);
      continue;
    }
    const numeric = { '--tw-ordinal': 'ordinal', '--tw-slashed-zero': 'slashedZero', '--tw-numeric-figure': 'figure', '--tw-numeric-spacing': 'spacing', '--tw-numeric-fraction': 'fraction' }[prop];
    if (numeric) { variant[numeric] = variables(node.value, local).trim(); continue; }
    if (prop === 'font-variant-numeric') {
      const value = variables(node.value, local).trim();
      if (node.value.includes('var(--tw-')) variant.enabled = true;
      else Object.assign(variant, { normal: value === 'normal', fixed: value === 'normal' ? undefined : value });
      continue;
    }
    if (/^--tw-(?:translate|scale)-[xy]$/.test(prop) || ['translate', 'scale', 'rotate', 'transform', 'transform-origin'].includes(prop)) {
      transformDeclaration(prop, node.value, local, style, transform); continue;
    }
    // Border styles follow --tw-border-style, which only `border-solid|dashed|dotted` set.
    if (prop === '--tw-border-style') { style.borderStyle = longhand('border-style', variables(node.value, local).trim()); continue; }
    if (prop === '--lx-touch-target') { style.touchTarget = variables(node.value, local).trim(); continue; }
    if (prop === '--lx-glass') { style.glass = variables(node.value, local).trim(); continue; }
    if (prop === '--lx-glass-tint') {
      style.glassTint = color(variables(node.value, local).replace(/calc\((\d+) \* 1%\)/, '$1%').trim());
      continue;
    }
    if (prop === '--lx-scroll-edge') { style.scrollEdgeEffect = variables(node.value, local).trim(); continue; }
    if (prop === '--lx-glass-merge') {
      const text = variables(node.value, local).trim(), distance = number(text, true);
      if (distance < 0 || distance > 32) unsupported(`a merge distance of ${distance}px: it is 32px at most, glass-merge-8`);
      stepping = true;
      try { style.glassMerge = number(text, true); } finally { stepping = false; }
      continue;
    }
    if (prop === '--lx-text-scale-max') {
      const value = Number(variables(node.value, local).trim());
      if (!Number.isFinite(value) || value < 1 || value > 10) unsupported(`text-scale-max (${node.value})`);
      style.maxTextScale = value;
      continue;
    }
    if (prop.startsWith('--')) continue;
    // Tailwind writes the prefixed twin of user-select; it carries nothing more.
    if (prop === '-webkit-user-select') continue;
    if (prop === 'user-select' && node.value.trim() === 'auto') unsupported('select-auto (text is unselectable by default; use select-text or select-none)');
    if (prop === 'text-wrap' && node.value.trim() === 'nowrap') unsupported('text-nowrap (use whitespace-nowrap)');
    if (prop === 'cursor') {
      const value = node.value.trim();
      const nearest = { 'ew-resize': 'col-resize', 'ns-resize': 'row-resize', 'e-resize': 'col-resize', 'w-resize': 'col-resize', 'n-resize': 'row-resize', 's-resize': 'row-resize', move: 'grab' }[value];
      if (!keywords.cursor?.includes(value)) unsupported(`cursor: ${value} (${nearest ? `use cursor-${nearest}` : `cursors are ${keywords.cursor.map(name => `cursor-${name}`).join(', ')}`})`);
    }
    // `sr-only`: clipped to nothing, still read by assistive technology (opacity leaves semantics).
    if (prop === 'clip-path' || prop === 'clip') {
      const value = node.value.replace(/\s/g, '');
      if (value === 'inset(50%)' || value === 'rect(0,0,0,0)') { style.opacity = 0; continue; }
      if (value === 'auto' || value === 'none') { style.opacity = 1; continue; }
    }
    const missing = undrawn.find(([test]) => test.test(prop));
    if (missing) unsupported(missing[1]);
    const value = variables(node.value, local).trim();
    if (prop in shorthands) {
      const longhands = shorthands[prop];
      const lowered = values(value, longhands.length, part => longhand(longhands[0], part));
      longhands.forEach((name, index) => { style[cssStyle[name]] = lowered[index]; });
    }
    else if (/^border(?:-(?:top|right|bottom|left|inline|block|x|y)(?:-start|-end)?)?-style$/.test(prop) && node.value.replace(/\s/g, '') === 'var(--tw-border-style)') { /* set by --tw-border-style */ }
    else if (/^border-(?:top|right|bottom|left|inline|block|x|y)(?:-start|-end)?-style$/.test(prop)) {
      if (value !== 'solid') unsupported(`${prop}: ${value} (per-edge border styles)`);
    }
    else if (['place-items', 'place-content', 'place-self'].includes(prop)) {
      // `place-items: safe center` is one safe value for both axes.
      const [block, inline = block] = value.startsWith('safe ') ? [value] : postcss.list.space(value);
      const [first, second] = { 'place-items': ['align-items', 'justify-items'], 'place-content': ['align-content', 'justify-content'], 'place-self': ['align-self', 'justify-self'] }[prop];
      style[cssStyle[first]] = longhand(first, block);
      style[cssStyle[second]] = longhand(second, inline);
    }
    else if (prop === 'gap') {
      stepping = true;
      const [row, column = row] = postcss.list.space(value).map(part => number(part, true));
      stepping = false;
      if (row === column) style.gap = row; else Object.assign(style, { rowGap: row, columnGap: column });
    }
    else if (prop === 'flex') {
      if (value === 'auto') Object.assign(style, { flexGrow: 1, flexShrink: 1, flexBasis: 'auto' });
      else if (value === 'none') Object.assign(style, { flexGrow: 0, flexShrink: 0, flexBasis: 'auto' });
      else if (value === 'initial' || value === '0 auto') Object.assign(style, { flexGrow: 0, flexShrink: 1, flexBasis: 'auto' });
      else if (/^(?:\d+(?:\.\d+)?|\.\d+)$/.test(value)) Object.assign(style, { flexGrow: number(value), flexShrink: 1, flexBasis: '0%' });
      else {
        const parts = value.split(/\s+/);
        if (parts.length !== 3) unsupported(`flex: ${value}`);
        Object.assign(style, { flexGrow: number(parts[0]), flexShrink: number(parts[1]), flexBasis: parts[2] === 'auto' ? 'auto' : dimension(parts[2]) });
      }
    }
    else if (clamp && ((prop === 'display' && value === '-webkit-box') || (prop === '-webkit-box-orient' && value === 'vertical'))) { /* The line clamp owns these. */ }
    else if (prop in cssStyle) {
      style[cssStyle[prop]] = longhand(prop, value);
      // `text-sm` pairs a line height with its size; a text run takes the size and leaves the leading.
      if (prop === 'line-height' && /^var\(--tw-leading,/.test(node.value.trim())) pairedLeading = true;
    }
    else unsupported(`${prop}: ${value}`);
  }
  return { style, ...(pairedLeading ? { pairedLeading } : {}), ...(Object.keys(motion).length ? { motion } : {}), ...(Object.keys(transform).length ? { transform } : {}), ...(Object.keys(variant).length ? { numeric: variant } : {}), ...(Object.keys(backdrop).length ? { backdrop } : {}), ...(Object.keys(gradient).length ? { gradient } : {}), ...(Object.keys(shadow).length ? { shadow } : {}), ...(Object.keys(mask).length ? { mask } : {}) };
}

function conditions(rule) {
  const result = {};
  for (let parent = rule.parent; parent?.type !== 'root'; parent = parent.parent) {
    if (parent.type === 'atrule' && (parent.name === 'layer' || (parent.name === 'supports' && supportedConditions.includes(parent.params)))) continue;
    // `starting:` is Tailwind's @starting-style: the values an element enters from.
    if (parent.type === 'atrule' && parent.name === 'starting-style') { result.starting = true; continue; }
    if (parent.type !== 'atrule' || parent.name !== 'media') unsupported('nested selector');
    if (parent.params === '(prefers-color-scheme: dark)') result.appearance = 'dark';
    else if (parent.params === '(hover: hover)') result.hoverMedia = true;
    else if (parent.params === '(prefers-reduced-motion: reduce)') result.reducedMotion = true;
    else if (parent.params === '(prefers-reduced-motion: no-preference)') result.reducedMotion = false;
    else if (parent.params === '(prefers-contrast: more)') result.highContrast = true;
    else if (parent.params === '(prefers-contrast: no-preference)') result.highContrast = false;
    else {
      const match = parent.params.match(/^\(width (>=|<) ([\d.]+(?:rem|px))\)$/);
      if (!match) unsupported(`media query ${parent.params}`);
      const key = match[1] === '>=' ? 'minWidth' : 'maxWidth';
      const value = number(match[2], true);
      result[key] = key === 'minWidth' ? Math.max(result[key] ?? 0, value) : Math.min(result[key] ?? Infinity, value);
    }
  }
  return result;
}

// What `*:` may set on every child: its grid area, as a stack of overlapping children needs.
const placement = new Set(['gridColumn', 'gridColumnStart', 'gridColumnEnd', 'gridRow', 'gridRowStart', 'gridRowEnd']);

// A CSS identifier with escapes; `\\32 xl` is how `2xl:` starts.
const ident = String.raw`(?:\\[0-9a-fA-F]{1,6}\s?|\\[^0-9a-fA-F]|[^\s:.>+~[\\()])+`;

// Each relative variant names the TS-side way to say the same.
function relatives(selector) {
  if (/^:is\(\.\S+ > \*\)$/.test(selector)) return 'child variants (put the classes on each child, e.g. when mapping the children in TS)';
  if (/^:is\(\.\S+ \*\)$/.test(selector)) return 'descendant variants (put the classes on the descendants that need them)';
  if (/^:where\(:[a-z-]+\) \./.test(selector)) return 'ancestor-state variants (in-*; use focus-within: on the ancestor, or track the state in TS and choose the classes from it)';
  if (/\.(?:group|peer)\b/.test(selector)) return 'group-*/peer-* variants (hold the shared state in TS and choose both elements\' classes from it)';
  return undefined;
}

const unescape = name => name.replace(/\\([0-9a-f]{1,6})\s?|\\(.)/gi, (_, hex, char) => hex ? String.fromCodePoint(parseInt(hex, 16)) : char);

// `.name`, `.name:state`, `.name::placeholder` and `:where(.name > :not(:last-child))`.
function selectorTarget(source) {
  // `rtl:`/`ltr:` match the node's inherited direction at runtime, like `dark:` does the theme.
  const dir = source.match(/:where\(:dir\((ltr|rtl)\), \[dir="\1"\], \[dir="\1"\] \*\)/);
  let selector = dir ? source.replace(dir[0], '') : source;
  // `regular:` matches the nearest SizeClassScope (or env.sizeClass) at runtime.
  const regular = selector.includes(':where(.lx-regular)');
  if (regular) selector = selector.replace(':where(.lx-regular)', '');
  const target = selectorParts(selector);
  if (!target) return target;
  return {
    ...target,
    ...(dir ? { direction: dir[1] } : {}),
    ...(regular ? { sizeClass: 'regular' } : {}),
  };
}

// Variants that test DOM state the View does not have; name the TS-side way to say the same.
function alternative(rest) {
  if (rest.includes(':has(')) return ' (has-* supports :checked, :disabled and :focus of a descendant, alone: has-checked:, has-[:disabled]:, has-focus:; compute anything else in TS)';
  if (rest.startsWith('[data-')) return ' (data-* matches a data-* prop of the element itself, then optionally first:/last:/odd:/even:/only:/empty: and one state)';
  if (rest.startsWith('[aria-')) return ' (aria-*: choose classes from the state in TS and set aria-* props separately)';
  return '';
}

const stateNames = { 'focus-visible': 'focusVisible', 'read-only': 'readOnly' };

function selectorParts(selector) {
  const children = selector.match(new RegExp(`^:where\\(\\.(${ident}) > :not\\(:last-child\\)\\)$`));
  if (children) return { name: unescape(children[1]), children: true };
  const every = selector.match(new RegExp(`^:is\\(\\.(${ident}) > \\*\\)$`));
  if (every) return { name: unescape(every[1]), every: true };
  const match = selector.match(new RegExp(`^\\.(${ident})(.*)$`));
  if (!match) {
    // Variants that style relatives (`*:`, `**:`, `in-*:`, `group-*:`, `peer-*:`) put the class elsewhere in the selector.
    const relative = selector.match(new RegExp(`\\.(${ident})`));
    return relative && { name: unescape(relative[1]), error: relatives(selector) ?? `selector ${selector}` };
  }
  const name = unescape(match[1]), rest = match[2];
  if (!rest) return { name };
  if (rest === '::placeholder') return { name, placeholder: true };
  // A control part: `thumb:` alone, after one interaction state (`active:thumb:`), or after
  // `checked:`, which a switch resolves at render.
  const part = rest.match(/::-lx-(track|range|secondary|thumb)(.*)$/);
  if (part) {
    if (part[2]) return { name, error: `selector ${rest} (a state goes before the part: ${part[2].slice(1)}:${part[1]}:)` };
    const before = rest.slice(0, part.index);
    const checked = /:checked(?![\w-])/.test(before);
    const state = before.replace(/:checked(?![\w-])/, '').match(/^(?::(focus-visible|active|hover|disabled|read-only))?$/);
    if (!state) return { name, error: `selector ${rest} (a part takes checked: and one of active:, hover:, focus-visible:, disabled: or read-only: before it)` };
    return { name, part: part[1], ...(checked ? { checked: true } : {}), ...(state[1] ? { state: stateNames[state[1]] ?? state[1] } : {}) };
  }
  if (rest === '::backdrop') return { name, state: 'backdrop' };
  // `backdrop:exit:` (or `exit:backdrop:`): the values a dialog's backdrop leaves toward.
  if (rest === '::backdrop:where(.lx-exit)' || rest === ':where(.lx-exit)::backdrop') return { name, state: 'backdrop', presence: 'exit' };
  let remaining = rest, structure, data, has;
  // `data-*` matches the element's own data-* props, resolved at render like a media query.
  const attribute = remaining.match(/^\[data-([a-z][a-z0-9-]*)(?:="([^"\\]*)")?\]/);
  if (attribute) { data = attribute[2] === undefined ? [attribute[1]] : [attribute[1], attribute[2]]; remaining = remaining.slice(attribute[0].length); }
  // `has-*` of a descendant's checked, disabled or focused state; `focus-within:` is `has-focus:` including itself.
  const descendant = remaining.match(/^:has\((?::is\()?:(checked|disabled|focus)\)?\)/) ?? remaining.match(/^:(focus)-within/);
  if (descendant) { has = { checked: 'hasChecked', disabled: 'hasDisabled', focus: 'focusWithin' }[descendant[1]]; remaining = remaining.slice(descendant[0].length); }
  // Structural pseudo-classes resolve against the node's position among its siblings.
  const structures = { ':first-child': 'first', ':last-child': 'last', ':only-child': 'only', ':nth-child(odd)': 'odd', ':nth-child(even)': 'even', ':empty': 'empty' };
  for (const [pseudo, kind] of Object.entries(structures))
    if (remaining.startsWith(pseudo) && !structure) { structure = kind; remaining = remaining.slice(pseudo.length); }
  // `indeterminate:` follows a checkbox's own mixed state, resolved at render.
  let indeterminate = false;
  if (remaining.startsWith(':indeterminate')) { indeterminate = true; remaining = remaining.slice(':indeterminate'.length); }
  const extra = { ...(structure ? { structure } : {}), ...(data ? { data } : {}), ...(indeterminate ? { indeterminate: true } : {}) };
  if (has && remaining) return { name, error: `selector ${rest} (has-* and focus-within: stand alone, without another state variant)` };
  if (has) return { name, state: has, ...extra };
  // `exit:` is LingXia's presence variant: the values a removed element leaves toward.
  if (remaining === ':where(.lx-exit)') return { name, state: 'exit', ...extra };
  // `side-*:` paints while the anchored popover the element is (or sits in) ended on that side of its anchor.
  const side = remaining.match(/^:where\(\.lx-side-(top|bottom|start|end)\)$/)?.[1];
  if (side) return { name, state: `side${side[0].toUpperCase()}${side.slice(1)}`, ...extra };
  // `group-active:` paints while the control the element sits in is pressed.
  if (remaining === ':is(:where(.group):active *)') return { name, state: 'groupActive', ...extra };
  const matched = remaining.match(/^:(focus-visible|focus|active|hover|disabled|read-only)$/)?.[1];
  const state = stateNames[matched] ?? matched;
  if (!remaining || state) return { name, ...(state ? { state } : {}), ...extra };
  return { name, error: relatives(selector) ?? `selector ${rest}${alternative(rest)}` };
}

const radii = ['borderRadius', 'borderTopLeftRadius', 'borderTopRightRadius', 'borderBottomRightRadius', 'borderBottomLeftRadius'];
const lineKeys = new Set(['backgroundColor', 'height', ...radii]);
const partKeys = {
  // A switch track also takes a width; a slider refuses one where the element is known.
  track: new Set([...lineKeys, 'width']), range: lineKeys, secondary: lineKeys,
  thumb: new Set(['backgroundColor', 'width', 'height', ...radii, 'borderWidth', 'borderTopWidth', 'borderRightWidth', 'borderBottomWidth', 'borderLeftWidth', 'borderColor', 'glass']),
};
// A part takes the few properties its native drawing has; the thumb also takes shadows, rings and scale.
function partProblem(part, result) {
  if (result.motion) unsupported(`${part}: eases its own state changes over 150 ms; drop transition-*, duration-* and ease-*`);
  const extra = Object.keys(result).filter(key => key !== 'style' && !(part === 'thumb' && (key === 'shadow' || key === 'transform')));
  const stray = Object.keys(result.style).filter(key => !partKeys[part].has(key));
  if (part === 'thumb' && !['none', 'clear', undefined].includes(result.style.glass)) unsupported('thumb: takes glass-clear or glass-none, a lens while it is held');
  if (extra.length || stray.length) unsupported(`${part}: takes ${part === 'thumb' ? 'bg-*, size-*/w-*/h-*, rounded-*, border-*, shadow-*, ring-*, scale-* and glass-clear' : part === 'track' ? 'bg-*, h-*, rounded-* and, on a switch, w-*' : 'bg-*, h-* and rounded-*'}, not ${[...stray, ...extra].join(', ')}`);
}

// Utilities that lower to nothing drawn are refused, never compiled to a no-op.
function inert(name) {
  const base = name.slice(name.lastIndexOf(':') + 1).replace(/^-/, '');
  const families = [
    [/^(?:space|divide)-[xy]-reverse$/, 'reversed space/divide order (use gap-* with flex-row-reverse or flex-col-reverse)'],
    [/^drop-shadow/, 'drop-shadow colors (filter drop shadows are not drawn; use shadow-* with shadow-<color>)'],
    [/^text-shadow/, 'text shadows (not drawn; use a contrasting text-* color)'],
    [/^mask/, 'masks (not drawn; use rounded-* with overflow-hidden, or a bg-linear-* overlay)'],
    [/^transform/, 'transform (translate-*, rotate-* and scale-* apply without it; remove it)'],
    [/^snap-proximity$/, 'proximity snapping (snap points here are always mandatory; drop snap-proximity)'],
  ];
  return families.find(([test]) => test.test(base))?.[1] ?? `${base} (it sets nothing the native renderer draws)`;
}

// Keys the core resolves against the palette at paint; gradients and vectors take literals.
const lookKey = /^(color|[a-z]+Color)$/;
const lookFree = new Set(['gradient', 'backgroundImage', 'maskImage', 'fill', 'stroke']);

/** `light` and `dark` as one value whose differing colors become `light-dark(…)`, so an
 * appearance switch repaints without a rerun; undefined when anything else differs. */
function pairLooks(light, dark, key = '') {
  if (JSON.stringify(light) === JSON.stringify(dark)) return light;
  if (typeof light === 'string' && typeof dark === 'string')
    return lookKey.test(key) && ![light, dark].some(side => side === 'currentColor' || side.startsWith('light-dark(')) ? `light-dark(${light},${dark})` : undefined;
  if (!light || !dark || typeof light !== 'object' || typeof dark !== 'object' || lookFree.has(key)) return undefined;
  if (Array.isArray(light) !== Array.isArray(dark)) return undefined;
  const keys = Object.keys(light);
  if (keys.length !== Object.keys(dark).length || !keys.every(k => Object.hasOwn(dark, k))) return undefined;
  const out = Array.isArray(light) ? [] : {};
  for (const k of keys) {
    const value = pairLooks(light[k], dark[k], Array.isArray(light) ? key : k);
    if (value === undefined) return undefined;
    out[k] = value;
  }
  return out;
}

// A role already follows appearance, so `dark:` on one is a mistake; a fixed color may pair by look.
const themed = value => typeof value === 'string' && value !== 'currentColor' && !value.startsWith('#');
const paintsRole = result => Object.entries(result.style).some(([key, value]) => styleTable[key]?.lower === 'color' && themed(value)) ||
  ['fromColor', 'viaColor', 'toColor'].some(key => themed(result.gradient?.[key])) ||
  ['color', 'ringColor', 'ringOffsetColor', 'insetRingColor'].some(key => themed(result.shadow?.[key]));

// A warm dev compiler rebuilds one page per save; Tailwind's compile of the theme is the slow part.
const compilers = new Map();
// Most recently used last. Past the cap, only a theme this process has not used is evicted, so a
// project with more themes than the cap keeps all of them instead of evicting what it builds next.
const persistedThemes = new Map();
const usedThemes = new Set();
const MAX_PERSISTED_THEMES = 4;
let tailwindCacheDirty = false;
const themeHashOf = theme => createHash('sha256').update(theme).digest('hex');
const rememberTheme = (hash, entry) => {
  persistedThemes.delete(hash);
  if (persistedThemes.size >= MAX_PERSISTED_THEMES) {
    const idle = [...persistedThemes.keys()].find(key => !usedThemes.has(key));
    if (idle !== undefined) persistedThemes.delete(idle);
  }
  persistedThemes.set(hash, entry);
};
const useTheme = hash => {
  usedThemes.add(hash);
  const entry = persistedThemes.get(hash);
  if (entry) rememberTheme(hash, entry);
  return entry;
};

/** Whether `theme` already has a warm Tailwind compile or hydrated rule cache. */
export const tailwindWarm = theme => compilers.has(theme) || persistedThemes.has(themeHashOf(theme));

/** Hydrates lowered Tailwind utility rules and cascade order from `.lingxia/compile-cache.json`. */
export function hydrateTailwindCache(raw) {
  if (!raw || typeof raw !== 'object') return;
  for (const [hash, entry] of Object.entries(raw)) {
    if (!entry || typeof entry !== 'object' || !Array.isArray(entry.markers) || !entry.candidates) continue;
    let target = persistedThemes.get(hash);
    if (!target) {
      target = {
        faces: new Set(Array.isArray(entry.faces) ? entry.faces : []),
        markers: new Set(entry.markers),
        rulesByCandidate: new Map(),
        orderByCandidate: new Map(),
      };
      rememberTheme(hash, target);
    }
    for (const [name, item] of Object.entries(entry.candidates)) {
      if (!target.rulesByCandidate.has(name) && item && Array.isArray(item.rules)) {
        target.rulesByCandidate.set(name, item.rules);
        target.orderByCandidate.set(name, typeof item.order === 'string' ? BigInt(item.order) : null);
      }
    }
  }
}

/** Snapshots lowered Tailwind utility rules for `.lingxia/compile-cache.json`. */
export function snapshotTailwindCache() {
  const dirty = tailwindCacheDirty;
  tailwindCacheDirty = false;
  const data = {};
  for (const [hash, entry] of persistedThemes) {
    const candidates = {};
    for (const [name, rules] of entry.rulesByCandidate) {
      const ord = entry.orderByCandidate.get(name);
      candidates[name] = { order: typeof ord === 'bigint' ? ord.toString() : null, rules };
    }
    data[hash] = { faces: [...entry.faces], markers: [...entry.markers], candidates };
  }
  return { dirty, data };
}

function compilerFor(theme) {
  let compiler = compilers.get(theme);
  if (!compiler) {
    compiler = tailwindTheme()
      .then(defaults => compile(`${defaults}\n${viewExtensions}\n${hostRoleTheme}\n${theme}\n${roleTheme}\n${scaleTheme}\n@tailwind utilities;`));
    compiler.catch(() => compilers.delete(theme));
    if (compilers.size >= 8) compilers.delete(compilers.keys().next().value);
    compilers.set(theme, compiler);
  }
  return compiler;
}

// Per-theme cache of parsed theme metadata and lowered rules per candidate class name.
// A multi-page build (e.g. liuli-gallery's 132 pages) shares one theme and ~95% of its utility
// classes, so caching per (theme, candidate) avoids reparsing CSS and re-lowering identical rules.
const themeStates = new Map();

function themeStateFor(theme) {
  let pending = themeStates.get(theme);
  if (pending) return pending;
  pending = (async () => {
    const tokens = postcss.parse(theme);
    const converted = classRulesAsUtilities(tokens);
    validateTokens(tokens);
    const faces = new Set(fontFaces(tokens).map(face => face.family));
    // An empty `@utility` names a class the theme keeps for its web build (a density scope, a
    // focus marker); it lowers to nothing instead of an unknown class.
    // Tailwind's `group`/`peer` markers carry no style either.
    // `snap-mandatory` names what every snap already is.
    const markers = new Set(['group', 'peer', 'snap-mandatory']);
    tokens.walkAtRules('utility', rule => { if (!rule.nodes?.some(node => node.type === 'decl')) { markers.add(rule.params); rule.remove(); } });
    const compiledTheme = markers.size > 3 || converted ? tokens.toString() : theme;
    const defaults = await tailwindTheme();
    const fullSheet = `${defaults}\n${viewExtensions}\n${hostRoleTheme}\n${compiledTheme}\n${roleTheme}\n${scaleTheme}\n@tailwind utilities;`;
    const [compiler, designSystem] = await Promise.all([
      compilerFor(compiledTheme),
      loadDesignSystem(fullSheet),
    ]);
    return {
      hash: themeHashOf(theme),
      faces,
      markers,
      compiler,
      designSystem,
      rulesByCandidate: new Map(),
      orderByCandidate: new Map(),
    };
  })();
  pending.catch(() => themeStates.delete(theme));
  if (themeStates.size >= 8) themeStates.delete(themeStates.keys().next().value);
  themeStates.set(theme, pending);
  return pending;
}

function assembleRules(candidates, markers, rulesByCandidate, orderByCandidate) {
  const ordered = [];
  for (const name of candidates) {
    if (!markers.has(name) && rulesByCandidate.get(name)?.length) {
      ordered.push([name, orderByCandidate.get(name) ?? null]);
    }
  }
  ordered.sort((a, b) => {
    if (a[1] === b[1]) return 0;
    if (a[1] === null) return 1;
    if (b[1] === null) return -1;
    return a[1] < b[1] ? -1 : 1;
  });
  const rules = [];
  for (const [name] of ordered) rules.push(...rulesByCandidate.get(name));
  for (const name of markers) if (candidates.has(name)) rules.push({ name, when: {}, style: {} });
  return rules;
}

/** Lowered rules for every candidate Tailwind generates; unsupported ones carry an error. */
export async function compileUtilities(candidates, theme = '') {
  candidates = candidates instanceof Set ? candidates : new Set(candidates);
  const hash = themeHashOf(theme);
  if (!themeStates.has(theme)) {
    const persisted = useTheme(hash);
    if (persisted) {
      let allCached = true;
      for (const name of candidates) {
        if (!persisted.markers.has(name) && !persisted.rulesByCandidate.has(name)) {
          allCached = false;
          break;
        }
      }
      if (allCached) {
        declaredFaces = persisted.faces;
        return assembleRules(candidates, persisted.markers, persisted.rulesByCandidate, persisted.orderByCandidate);
      }
    }
  }

  const state = await themeStateFor(theme);
  declaredFaces = state.faces;
  const { markers, compiler, designSystem, rulesByCandidate, orderByCandidate } = state;
  const persisted = useTheme(hash);
  if (persisted) {
    for (const [name, rules] of persisted.rulesByCandidate) {
      if (!rulesByCandidate.has(name)) {
        rulesByCandidate.set(name, rules);
        orderByCandidate.set(name, persisted.orderByCandidate.get(name) ?? null);
      }
    }
  }

  const missing = [];
  for (const name of candidates) {
    if (!markers.has(name) && !rulesByCandidate.has(name)) missing.push(name);
  }
  if (missing.length) {
    const missingSet = new Set(missing);
    const root = postcss.parse(compiler.build(missing));
    const palettes = { light: Object.create(null), dark: Object.create(null) };
    const fresh = new Map();
    for (const name of missing) fresh.set(name, []);
    root.walkAtRules('property', rule => {
      for (const decl of rule.nodes ?? []) if (decl.type === 'decl' && decl.prop === 'initial-value')
        for (const palette of Object.values(palettes)) palette[rule.params] = decl.value;
    });
    root.walkRules(rule => {
      const ruleTheme = tokenSelectorTheme(rule.selector);
      if (!ruleTheme) return;
      for (const name of ruleTheme === 'all' ? ['light', 'dark'] : [ruleTheme])
        for (const decl of rule.nodes) if (decl.type === 'decl' && decl.prop.startsWith('--')) palettes[name][decl.prop] = decl.value;
    });
    root.walkRules(rule => {
      const target = selectorTarget(rule.selector);
      if (!target || !missingSet.has(target.name) || markers.has(target.name)) return;
      const { name } = target;
      const bucket = fresh.get(name);
      try {
        if (target.error) unsupported(target.error);
        const { hoverMedia, starting, ...media } = conditions(rule);
        if (starting && target.state && (target.state !== 'backdrop' || target.presence)) unsupported('starting: with another state variant');
        if (starting && target.state === 'backdrop') target.presence = 'starting';
        else if (starting) target.state = 'starting';
        if (hoverMedia && target.state !== 'hover') unsupported('(hover: hover) outside a hover variant');
        if (target.part && (starting || media.reducedMotion !== undefined)) unsupported(`${target.part}: with starting: or motion-*`);
        const when = { ...media, ...(target.state ? { state: target.state } : {}), ...(target.presence ? { presence: target.presence } : {}), ...(target.part ? { part: target.part } : {}), ...(target.checked ? { checked: true } : {}), ...(target.children ? { children: true } : {}), ...(target.every ? { every: true } : {}),
          ...(target.direction ? { direction: target.direction } : {}), ...(target.sizeClass ? { sizeClass: target.sizeClass } : {}), ...(target.structure ? { structure: target.structure } : {}), ...(target.data ? { data: target.data } : {}), ...(target.indeterminate ? { indeterminate: true } : {}) };
        const lower = vars => {
          const result = declarations(rule.nodes, vars, root);
          if (!Object.keys(result.style).length && Object.keys(result).length === 1) unsupported(inert(name));
          // Native drops plain animations under reduced motion; ones authored under motion-reduce:/motion-safe: say so.
          if (result.style.animation) result.style.animation.whenReduced = when.reducedMotion === undefined ? 'base' : 'keep';
          if (target.every && (Object.keys(result).some(key => key !== 'style') || !Object.keys(result.style).every(key => placement.has(key))))
            unsupported('*: places grid children only (col-start-*, col-end-*, col-span-*, row-start-*, row-end-*, row-span-*); put other classes on each child');
          if (target.part) partProblem(target.part, result);
          if (!target.placeholder) return result;
          if (Object.keys(result).some(key => key !== 'style') || Object.keys(result.style).some(key => key !== 'color') || !result.style.color)
            unsupported('placeholder supports only color');
          return { style: { placeholderColor: result.style.color } };
        };
        const light = when.appearance === 'dark' ? undefined : lower(palettes.light);
        const dark = lower(palettes.dark);
        if (when.appearance === 'dark' && paintsRole(dark)) throw new ColorError('roles follow appearance; drop dark:');
        const looks = when.appearance ? undefined : pairLooks(light, dark);
        if (when.appearance || JSON.stringify(light) === JSON.stringify(dark)) bucket.push({ name, when, ...dark });
        else if (looks) bucket.push({ name, when, ...looks });
        else bucket.push({ name, when: { ...when, appearance: 'light' }, ...light }, { name, when: { ...when, appearance: 'dark' }, ...dark });
      } catch (error) {
        if (!(error instanceof Unsupported) && !String(error.message).startsWith('VIEW_ANIMATION')) throw error;
        bucket.push({ name, error: { category: error instanceof ColorError ? 'color' : 'unsupported', message: error.message } });
      }
    });
    let hasFreshRules = false;
    for (const [name, bucket] of fresh) {
      rulesByCandidate.set(name, bucket);
      if (!markers.has(name) && bucket.length) hasFreshRules = true;
      else orderByCandidate.set(name, null);
    }
    if (hasFreshRules) {
      const allNonMarkers = [];
      for (const [name, bucket] of rulesByCandidate) {
        if (!markers.has(name) && bucket.length) allNonMarkers.push(name);
      }
      orderByCandidate.clear();
      for (const [name, ord] of designSystem.getClassOrder(allNonMarkers)) {
        orderByCandidate.set(name, ord);
      }
    }
    tailwindCacheDirty = true;
    usedThemes.add(hash);
    rememberTheme(hash, {
      faces: state.faces,
      markers: state.markers,
      rulesByCandidate: new Map(rulesByCandidate),
      orderByCandidate: new Map(orderByCandidate),
    });
  }
  return assembleRules(candidates, markers, rulesByCandidate, orderByCandidate);
}
