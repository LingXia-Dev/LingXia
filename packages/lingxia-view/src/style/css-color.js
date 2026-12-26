// The one `<color>` grammar: CSS Color 4/5 plus theme roles, `role/NN` and `app.<name>[/NN]`.
// `parseColor` normalizes authored text; `wireColor` writes what native resolves at paint.
import { hostRoles, roles } from '../generated/contract.js';
import { mix, polarSpaces, spaceNames, toRgba8 } from './colorspace.js';

/** The 148 CSS named colors, `name → rrggbb`. */
export const namedColors = Object.freeze(Object.fromEntries(('aliceblue f0f8ff antiquewhite faebd7 aqua 00ffff aquamarine 7fffd4 azure f0ffff beige f5f5dc bisque ffe4c4 black 000000 ' +
  'blanchedalmond ffebcd blue 0000ff blueviolet 8a2be2 brown a52a2a burlywood deb887 cadetblue 5f9ea0 chartreuse 7fff00 chocolate d2691e ' +
  'coral ff7f50 cornflowerblue 6495ed cornsilk fff8dc crimson dc143c cyan 00ffff darkblue 00008b darkcyan 008b8b darkgoldenrod b8860b ' +
  'darkgray a9a9a9 darkgreen 006400 darkgrey a9a9a9 darkkhaki bdb76b darkmagenta 8b008b darkolivegreen 556b2f darkorange ff8c00 ' +
  'darkorchid 9932cc darkred 8b0000 darksalmon e9967a darkseagreen 8fbc8f darkslateblue 483d8b darkslategray 2f4f4f darkslategrey 2f4f4f ' +
  'darkturquoise 00ced1 darkviolet 9400d3 deeppink ff1493 deepskyblue 00bfff dimgray 696969 dimgrey 696969 dodgerblue 1e90ff ' +
  'firebrick b22222 floralwhite fffaf0 forestgreen 228b22 fuchsia ff00ff gainsboro dcdcdc ghostwhite f8f8ff gold ffd700 goldenrod daa520 ' +
  'gray 808080 green 008000 greenyellow adff2f grey 808080 honeydew f0fff0 hotpink ff69b4 indianred cd5c5c indigo 4b0082 ivory fffff0 ' +
  'khaki f0e68c lavender e6e6fa lavenderblush fff0f5 lawngreen 7cfc00 lemonchiffon fffacd lightblue add8e6 lightcoral f08080 ' +
  'lightcyan e0ffff lightgoldenrodyellow fafad2 lightgray d3d3d3 lightgreen 90ee90 lightgrey d3d3d3 lightpink ffb6c1 lightsalmon ffa07a ' +
  'lightseagreen 20b2aa lightskyblue 87cefa lightslategray 778899 lightslategrey 778899 lightsteelblue b0c4de lightyellow ffffe0 ' +
  'lime 00ff00 limegreen 32cd32 linen faf0e6 magenta ff00ff maroon 800000 mediumaquamarine 66cdaa mediumblue 0000cd mediumorchid ba55d3 ' +
  'mediumpurple 9370db mediumseagreen 3cb371 mediumslateblue 7b68ee mediumspringgreen 00fa9a mediumturquoise 48d1cc ' +
  'mediumvioletred c71585 midnightblue 191970 mintcream f5fffa mistyrose ffe4e1 moccasin ffe4b5 navajowhite ffdead navy 000080 ' +
  'oldlace fdf5e6 olive 808000 olivedrab 6b8e23 orange ffa500 orangered ff4500 orchid da70d6 palegoldenrod eee8aa palegreen 98fb98 ' +
  'paleturquoise afeeee palevioletred db7093 papayawhip ffefd5 peachpuff ffdab9 peru cd853f pink ffc0cb plum dda0dd powderblue b0e0e6 ' +
  'purple 800080 rebeccapurple 663399 red ff0000 rosybrown bc8f8f royalblue 4169e1 saddlebrown 8b4513 salmon fa8072 sandybrown f4a460 ' +
  'seagreen 2e8b57 seashell fff5ee sienna a0522d silver c0c0c0 skyblue 87ceeb slateblue 6a5acd slategray 708090 slategrey 708090 ' +
  'snow fffafa springgreen 00ff7f steelblue 4682b4 tan d2b48c teal 008080 thistle d8bfd8 tomato ff6347 turquoise 40e0d0 violet ee82ee ' +
  'wheat f5deb3 white ffffff whitesmoke f5f5f5 yellow ffff00 yellowgreen 9acd32').split(' ').reduce((pairs, word, i, all) => (i % 2 ? pairs : [...pairs, [word, all[i + 1]]]), [])));
const NAMED = namedColors;

/** CSS system colors mean "the platform's color for this job", which in LingXia is the theme. */
export const systemColors = Object.freeze({
  canvas: 'canvas', canvastext: 'text', accentcolor: 'accent-solid', accentcolortext: 'on-accent-solid',
  field: 'surface', fieldtext: 'text', graytext: 'text-faint', highlight: 'selection', highlighttext: 'text',
  linktext: 'accent', visitedtext: 'accent', activetext: 'accent', mark: 'warning-soft', marktext: 'text',
  buttonface: 'neutral-soft', buttontext: 'text', buttonborder: 'line-strong', selecteditem: 'accent-solid',
  selecteditemtext: 'on-accent-solid',
});
const DEPRECATED_SYSTEM = new Set(['activeborder', 'activecaption', 'appworkspace', 'background', 'buttonhighlight', 'buttonshadow',
  'captiontext', 'inactiveborder', 'inactivecaption', 'inactivecaptiontext', 'infobackground', 'infotext', 'menu', 'menutext',
  'scrollbar', 'threeddarkshadow', 'threedface', 'threedhighlight', 'threedlightshadow', 'threedshadow', 'window', 'windowframe', 'windowtext']);
const ROLES = new Set(roles), HOST_ROLES = new Set(hostRoles);
const KEBAB = /^[a-z][a-z0-9]*(?:-[a-z0-9]+)*$/;
const ANGLE = { deg: 1, grad: 0.9, rad: 180 / Math.PI, turn: 360 };
const MIX_SPACES = new Set([...spaceNames, 'xyz']);

class Refusal extends Error {
  constructor(kind, message) { super(message); this.kind = kind; }
}
const invalid = message => { throw new Refusal('invalid', message); };
const unsupported = message => { throw new Refusal('unsupported', message); };

// CSS tokens, enough for color values: ident, function, hash, number/percentage/dimension, delims.
function tokenize(text) {
  const tokens = [];
  let i = 0;
  while (i < text.length) {
    const rest = text.slice(i), ch = text[i];
    let m;
    if (/\s/.test(ch)) { if (tokens.at(-1)?.t !== 'ws') tokens.push({ t: 'ws', at: i }); i++; continue; }
    if (rest.startsWith('/*')) { const end = text.indexOf('*/', i + 2); if (end < 0) invalid('an unclosed comment'); i = end + 2; continue; }
    if ((m = /^[+-]?(?:\d*\.\d+|\d+)(?:[eE][+-]?\d+)?/.exec(rest))) {
      const after = text.slice(i + m[0].length);
      const unit = after[0] === '%' ? '%' : /^-?[a-zA-Z_][a-zA-Z0-9_-]*/.exec(after)?.[0] ?? '';
      tokens.push({ t: 'num', v: Number(m[0]), unit: unit.toLowerCase(), integer: /^\d+$/.test(m[0]), at: i, end: i + m[0].length + unit.length });
      i += m[0].length + unit.length;
      continue;
    }
    if ((m = /^#([a-zA-Z0-9_-]*)/.exec(rest))) { tokens.push({ t: 'hash', v: m[1], at: i }); i += m[0].length; continue; }
    if ((m = /^-{0,2}[a-zA-Z_][a-zA-Z0-9_.-]*/.exec(rest))) {
      const fn = text[i + m[0].length] === '(';
      tokens.push({ t: fn ? 'fn' : 'ident', v: m[0].toLowerCase(), raw: m[0], at: i, end: i + m[0].length });
      i += m[0].length + (fn ? 1 : 0);
      continue;
    }
    tokens.push({ t: ch, at: i, end: i + 1 });
    i++;
  }
  return tokens;
}

class Cursor {
  constructor(tokens) { this.tokens = tokens; this.i = 0; }
  peek() { while (this.tokens[this.i]?.t === 'ws') this.i++; return this.tokens[this.i]; }
  next() { const token = this.peek(); this.i++; return token; }
  expect(t, what) { const token = this.next(); if (token?.t !== t) invalid(`expected ${what}`); return token; }
}

const hexTable = { 3: 1, 4: 1, 6: 2, 8: 2 };
function hexColor(digits) {
  const width = hexTable[digits.length];
  if (!width || !/^[0-9a-f]+$/i.test(digits)) invalid(`#${digits} is not a hex color; write #rgb, #rgba, #rrggbb or #rrggbbaa`);
  const parts = digits.match(width === 1 ? /./g : /../g).map(part => parseInt(part.repeat(3 - width), 16) / 255);
  return fixed('srgb', parts.slice(0, 3), parts[3] ?? 1);
}
const fixed = (space, c, alpha) => ({ kind: 'fixed', color: { space, c, alpha } });

function distance(a, b) {
  const row = Array.from({ length: b.length + 1 }, (_, i) => i);
  for (let i = 1; i <= a.length; i++) {
    let diagonal = row[0];
    row[0] = i;
    for (let j = 1; j <= b.length; j++) {
      const above = row[j];
      row[j] = Math.min(row[j] + 1, row[j - 1] + 1, diagonal + (a[i - 1] === b[j - 1] ? 0 : 1));
      diagonal = above;
    }
  }
  return row[b.length];
}
function nearest(word) {
  let best, score = Infinity;
  for (const name of [...roles, ...Object.keys(NAMED), 'transparent', 'currentColor']) {
    const d = distance(word, name.toLowerCase());
    if (d < score) { best = name; score = d; }
  }
  return score <= Math.max(1, Math.floor(word.length / 3)) ? `; did you mean '${best}'?` : '';
}

// `role/NN`: the slash and digits must touch the name, as Tailwind writes it.
function alphaSuffix(cursor, name) {
  const slash = cursor.tokens[cursor.i];
  if (slash?.t !== '/' || slash.at !== name.end) return 100;
  const number = cursor.tokens[cursor.i + 1];
  if (number?.t !== 'num' || number.at !== slash.end || number.unit || !number.integer || number.v > 100)
    invalid(`${name.raw}/… takes an alpha percent 0-100, as in ${name.raw}/40`);
  cursor.i += 2;
  return number.v;
}

function identColor(cursor, token) {
  const word = token.v;
  if (word === 'currentcolor') return { kind: 'current' };
  if (word === 'transparent') return fixed('srgb', [0, 0, 0], 0);
  if (word.startsWith('app.')) {
    const name = word.slice(4);
    if (!KEBAB.test(name)) invalid(`${token.raw} is not an app color name; app colors are kebab-case, as in app.trend-up`);
    return { kind: 'app', app: name, alpha: alphaSuffix(cursor, token) };
  }
  const role = systemColors[word] ?? (ROLES.has(word) ? word : undefined);
  if (role) return { kind: 'role', role, alpha: alphaSuffix(cursor, token) };
  if (HOST_ROLES.has(word)) unsupported(`${word} belongs to the host's theme; a page paints its floor with 'canvas' and what lies on it with 'surface'`);
  if (NAMED[word]) return hexColor(NAMED[word]);
  if (DEPRECATED_SYSTEM.has(word)) unsupported(`${token.raw} is a deprecated CSS system color; use a role such as 'surface' or 'text'`);
  invalid(`'${token.raw}' is not a color${nearest(word)}`);
}

// The arguments of a color function up to its `)`: values, and whether commas or `/` split them.
function functionArgs(cursor, name) {
  const items = [];
  let commas = 0, slash = -1;
  for (;;) {
    const token = cursor.next();
    if (!token) invalid(`${name}() is not closed`);
    if (token.t === ')') break;
    if (token.t === ',') { commas++; items.push(','); continue; }
    if (token.t === '/') { if (slash >= 0) invalid(`${name}() takes one '/'`); slash = items.length; items.push('/'); continue; }
    if (token.t === 'fn') {
      if (['calc', 'min', 'max', 'clamp', 'var', 'env', 'attr', 'round', 'mod', 'rem', 'abs', 'sign', 'sin', 'cos', 'tan', 'pow', 'sqrt', 'exp', 'log', 'hypot', 'atan2', 'asin', 'acos', 'atan'].includes(token.v))
        unsupported(`${token.v}() inside ${name}() is not supported; write the number`);
      invalid(`${token.raw}() is not a ${name}() argument`);
    }
    if (token.t === 'ident' && token.v === 'from' && !items.length) unsupported('relative color syntax (from …) is valid CSS but not supported; use a role with /NN for alpha, or color-mix()');
    if (token.t !== 'num' && token.t !== 'ident') invalid(`unexpected '${token.t === 'hash' ? '#' + token.v : token.t}' in ${name}()`);
    items.push(token);
  }
  return { items, commas, slash };
}

// Split arguments into the three channels and optional alpha, legacy (commas) or modern (spaces).
function channels(name, { items, commas, slash }, legacyAllowed) {
  if (commas) {
    if (!legacyAllowed) invalid(`${name}() separates values with spaces, not commas`);
    if (slash >= 0) invalid(`${name}() with commas takes alpha as a fourth value, not after '/'`);
    const values = [];
    for (let i = 0; i < items.length; i += 2) {
      values.push(items[i]);
      if (i + 1 < items.length && items[i + 1] !== ',') invalid(`${name}() with commas needs a comma between every value`);
    }
    if (items.length % 2 === 0 || (values.length !== 3 && values.length !== 4) || values.some(v => v === ',' || v === undefined)) invalid(`${name}() takes three values and an optional alpha`);
    if (values.some(v => v.t === 'ident')) invalid(`${name}() with commas does not take 'none'`);
    return { legacy: true, values: values.slice(0, 3), alpha: values[3] };
  }
  const values = slash >= 0 ? items.slice(0, slash) : items;
  const alpha = slash >= 0 ? items.slice(slash + 1) : [];
  if (values.length !== 3 || (slash >= 0 && alpha.length !== 1)) invalid(`${name}() takes three values and an optional '/ alpha'`);
  return { legacy: false, values, alpha: alpha[0] };
}

function component(token, name, { percent, number = 1, angle = false, none = true }) {
  if (token.t === 'ident') {
    if (token.v === 'none' && none) return null;
    invalid(`'${token.raw}' is not a ${name}() value`);
  }
  if (token.unit === '%') { if (percent === undefined) invalid(`${name}() does not take a percentage here`); return token.v / 100 * percent; }
  if (token.unit === '') { if (number === null) invalid(`${name}() needs a percentage here`); return token.v * number; }
  if (angle && ANGLE[token.unit]) return token.v * ANGLE[token.unit];
  invalid(`${name}() does not take ${token.v}${token.unit}`);
}
const alphaOf = (token, name, legacy) => {
  if (!token) return 1;
  const value = component(token, name, { percent: 1, none: !legacy });
  return value === null ? null : Math.min(1, Math.max(0, value));
};
const clamp = (v, lo, hi) => v === null ? null : Math.min(hi, Math.max(lo, v));

function colorFunction(cursor, token) {
  const name = token.v;
  const args = functionArgs(cursor, name);
  if (name === 'rgb' || name === 'rgba') {
    const { legacy, values, alpha } = channels(name, args, true);
    if (legacy && new Set(values.map(v => v.unit)).size !== 1) invalid(`${name}() with commas takes three numbers or three percentages`);
    const c = values.map(v => clamp(component(v, name, { percent: 1, number: 1 / 255, none: !legacy }), 0, 1));
    return fixed('srgb', c, alphaOf(alpha, name, legacy));
  }
  if (name === 'hsl' || name === 'hsla' || name === 'hwb') {
    const { legacy, values, alpha } = channels(name, args, name !== 'hwb');
    const hue = component(values[0], name, { angle: true, none: !legacy });
    const [x, y] = values.slice(1).map(v => component(v, name, { percent: 1, number: legacy ? null : 1 / 100, none: !legacy }));
    const space = name === 'hwb' ? 'hwb' : 'hsl';
    return fixed(space, [hue, space === 'hsl' ? clamp(x, 0, Infinity) : x, y], alphaOf(alpha, name, legacy));
  }
  if (name === 'lab' || name === 'oklab') {
    const { values, alpha } = channels(name, args, false);
    const [l, a, b] = name === 'lab'
      ? [clamp(component(values[0], name, { percent: 100 }), 0, 100), ...values.slice(1).map(v => component(v, name, { percent: 125 }))]
      : [clamp(component(values[0], name, { percent: 1 }), 0, 1), ...values.slice(1).map(v => component(v, name, { percent: 0.4 }))];
    return fixed(name, [l, a, b], alphaOf(alpha, name));
  }
  if (name === 'lch' || name === 'oklch') {
    const { values, alpha } = channels(name, args, false);
    const lab = name === 'lch';
    const l = clamp(component(values[0], name, { percent: lab ? 100 : 1 }), 0, lab ? 100 : 1);
    const c = clamp(component(values[1], name, { percent: lab ? 150 : 0.4 }), 0, Infinity);
    return fixed(name, [l, c, component(values[2], name, { angle: true })], alphaOf(alpha, name));
  }
  // color(<space> c1 c2 c3 [/ a])
  const [space, ...rest] = args.items;
  if (space?.t !== 'ident') invalid('color() names a color space first, as in color(display-p3 1 0 0)');
  const known = space.v === 'xyz' ? 'xyz-d65' : space.v;
  if (!spaceNames.includes(known) || polarSpaces.has(known) || known === 'lab' || known === 'lch' || known === 'oklab' || known === 'oklch') {
    if (space.v.startsWith('--')) unsupported(`color(${space.raw} …) needs @color-profile, which is not supported`);
    invalid(`${space.raw} is not a color() space; use srgb, srgb-linear, display-p3, a98-rgb, prophoto-rgb, rec2020, xyz, xyz-d50 or xyz-d65`);
  }
  const slash = args.slash >= 0 ? args.slash - 1 : -1;
  const { values, alpha } = channels('color', { items: rest, commas: args.commas, slash }, false);
  return fixed(known, values.map(v => component(v, 'color', { percent: 1 })), alphaOf(alpha, 'color'));
}

function lightDark(cursor, token) {
  const light = operand(cursor, 'light-dark()');
  cursor.expect(',', 'two colors in light-dark()');
  const dark = operand(cursor, 'light-dark()');
  if (cursor.next()?.t !== ')') invalid('light-dark() takes exactly two colors');
  return look(side(light, 0), side(dark, 1));
}
// A light-dark() inside one side of another collapses to that side.
const side = (value, index) => value.kind === 'look' ? (index ? value.dark : value.light) : value;
function look(light, dark) {
  if (light.kind === 'mix') light = pickSides(light, 0);
  if (dark.kind === 'mix') dark = pickSides(dark, 1);
  return { kind: 'look', light, dark };
}
const pickSides = (node, index) => mixNode(node.space, node.hue, { ...node.a, color: side(node.a.color, index) }, { ...node.b, color: side(node.b.color, index) });

function operand(cursor, where) {
  const value = colorAt(cursor);
  if (value.kind === 'current') unsupported(`currentColor inside ${where} is valid CSS but not supported`);
  return value;
}

function colorMix(cursor) {
  let space = 'oklab', hue = 'shorter';
  if (cursor.peek()?.t === 'ident' && cursor.peek().v === 'in') {
    cursor.next();
    const name = cursor.next();
    if (name?.t !== 'ident' || !MIX_SPACES.has(name.v)) {
      if (name?.t === 'ident' && name.v.startsWith('--')) unsupported(`color-mix(in ${name.raw}) needs @color-profile, which is not supported`);
      invalid(`color-mix() mixes in srgb, srgb-linear, display-p3, a98-rgb, prophoto-rgb, rec2020, lab, oklab, xyz, xyz-d50, xyz-d65, hsl, hwb, lch or oklch`);
    }
    space = name.v === 'xyz' ? 'xyz-d65' : name.v;
    if (cursor.peek()?.t === 'ident') {
      const method = cursor.next();
      if (!polarSpaces.has(space)) invalid(`a hue method needs a polar space (hsl, hwb, lch, oklch), not ${space}`);
      if (!['shorter', 'longer', 'increasing', 'decreasing'].includes(method.v)) invalid(`${method.raw} is not a hue method; use shorter, longer, increasing or decreasing`);
      const word = cursor.next();
      if (word?.t !== 'ident' || word.v !== 'hue') invalid(`write the hue method as '${method.v} hue'`);
      hue = method.v;
    }
    cursor.expect(',', "',' after the color space");
  }
  const sides = [];
  for (;;) {
    let percent;
    const take = () => {
      const token = cursor.peek();
      if (token?.t !== 'num' || token.unit !== '%') return false;
      if (percent !== undefined) invalid('a color-mix() color takes one percentage');
      cursor.next();
      if (token.v < 0 || token.v > 100) invalid('color-mix() percentages are 0%-100%');
      percent = token.v;
      return true;
    };
    take();
    const color = operand(cursor, 'color-mix()');
    take();
    sides.push({ color, percent });
    const token = cursor.next();
    if (token?.t === ')') break;
    if (token?.t !== ',') invalid('color-mix() separates its colors with commas');
    if (sides.length === 2) unsupported('color-mix() of more than two colors is not supported');
  }
  if (sides.length !== 2) unsupported('color-mix() of one color is not supported; write the color');
  let [{ percent: p }, { percent: q }] = sides;
  if (p === undefined && q === undefined) p = q = 50;
  else if (p === undefined) p = 100 - q;
  else if (q === undefined) q = 100 - p;
  if (p + q === 0) invalid('color-mix() percentages cannot both be 0%');
  if (p + q > 100) { const sum = p + q; p = p * 100 / sum; q = q * 100 / sum; }
  return mixNode(space, hue, { color: sides[0].color, percent: p }, { color: sides[1].color, percent: q });
}

function mixNode(space, hue, a, b) {
  const kinds = [a.color.kind, b.color.kind];
  if (kinds.includes('mix')) unsupported('a color-mix() of a theme color cannot be mixed again');
  if (kinds.every(kind => kind === 'fixed')) return { kind: 'fixed', color: mix(space, hue, a.color.color, a.percent, b.color.color, b.percent) };
  const fixedLook = value => value.kind === 'look' && value.light.kind === 'fixed' && value.dark.kind === 'fixed';
  if (kinds.every((kind, i) => kind === 'fixed' || fixedLook([a, b][i].color)))
    return look(...[0, 1].map(index => mixNode(space, hue, { ...a, color: side(a.color, index) }, { ...b, color: side(b.color, index) })));
  // `X p%` with transparent is X at p% alpha, which the wire already says.
  for (const [live, other] of [[a, b], [b, a]]) {
    const clear = other.color.kind === 'fixed' && other.color.color.alpha === 0;
    const alpha = live.color.alpha * live.percent / 100;
    if (clear && (live.color.kind === 'role' || live.color.kind === 'app') && a.percent + b.percent === 100 && Number.isInteger(alpha))
      return { ...live.color, alpha };
  }
  return { kind: 'mix', space, hue, a, b };
}

function colorAt(cursor) {
  const token = cursor.next();
  if (!token) invalid('expected a color');
  if (token.t === 'hash') return hexColor(token.v);
  if (token.t === 'ident') return identColor(cursor, token);
  if (token.t === 'fn') {
    switch (token.v) {
      case 'rgb': case 'rgba': case 'hsl': case 'hsla': case 'hwb': case 'lab': case 'lch': case 'oklab': case 'oklch': case 'color':
        return colorFunction(cursor, token);
      case 'light-dark': return lightDark(cursor, token);
      case 'color-mix': return colorMix(cursor);
      case 'var': case 'env': case 'attr': unsupported(`${token.v}() is not a color here; the stylesheet resolves var()`);
      case 'device-cmyk': case 'contrast-color': case 'color-contrast': unsupported(`${token.v}() is valid CSS but not supported`);
      default: invalid(`${token.raw}() is not a color function`);
    }
  }
  if (token.t === 'num') invalid(`${token.v}${token.unit} is not a color`);
  invalid(`unexpected '${token.t}'`);
}

// Fixed colors leave the parser as 8-bit sRGB; theme-dependent ones keep their structure.
function finish(value) {
  switch (value.kind) {
    case 'fixed': return { kind: 'rgba', rgba: toRgba8(value.color) };
    case 'look': return { kind: 'light-dark', light: finish(value.light), dark: finish(value.dark) };
    case 'mix': return { kind: 'mix', space: value.space, hue: value.hue, a: { color: finish(value.a.color), percent: value.a.percent }, b: { color: finish(value.b.color), percent: value.b.percent } };
    case 'role': return { kind: 'role', role: value.role, alpha: value.alpha };
    case 'app': return { kind: 'app', app: value.app, alpha: value.alpha };
    default: return value;
  }
}

const deepFreeze = value => {
  if (value && typeof value === 'object') { Object.values(value).forEach(deepFreeze); Object.freeze(value); }
  return value;
};

const CACHE_SIZE = 512;
const cache = new Map();

/**
 * One authored color, normalized. Results: `{ kind: 'rgba', rgba: [r, g, b, a] }` (sRGB, each 0–255),
 * `{ kind: 'role', role, alpha }`, `{ kind: 'app', app, alpha }` (alpha percent 0–100),
 * `{ kind: 'light-dark', light, dark }`, `{ kind: 'current' }`,
 * `{ kind: 'mix', space, hue, a: { color, percent }, b: { color, percent } }` for a mix native
 * resolves at paint, or a refusal `{ kind: 'invalid' | 'unsupported', message }`.
 */
export function parseColor(text) {
  if (typeof text !== 'string') return { kind: 'invalid', message: `a color is a string, not ${typeof text}` };
  const hit = cache.get(text);
  if (hit) return hit;
  let result;
  try {
    const cursor = new Cursor(tokenize(text));
    const value = colorAt(cursor);
    const extra = cursor.peek();
    if (extra) invalid(`unexpected text after the color in ${JSON.stringify(text.trim())}`);
    result = finish(value);
  } catch (error) {
    if (!(error instanceof Refusal)) throw error;
    result = { kind: error.kind, message: `VIEW_COLOR: ${error.message}` };
  }
  deepFreeze(result);
  if (cache.size >= CACHE_SIZE) cache.delete(cache.keys().next().value);
  cache.set(text, result);
  return result;
}

const hex2 = n => n.toString(16).padStart(2, '0');
const number = n => String(Math.round(n * 1000) / 1000);
const withAlpha = (name, alpha) => alpha === 100 ? name : `${name}/${alpha}`;

/**
 * The wire form of a parsed color: `#rrggbb[aa]`, `role[/NN]`, `app.x[/NN]`, `light-dark(a,b)`,
 * `currentColor`, or `color-mix(in <space>[ <hue> hue], a p%, b q%)` with wire operands and both
 * percentages written (their sum below 100 scales alpha). Undefined for a refusal.
 */
export function wireColor(parsed) {
  switch (parsed?.kind) {
    case 'rgba': { const [r, g, b, a] = parsed.rgba; return `#${hex2(r)}${hex2(g)}${hex2(b)}${a === 255 ? '' : hex2(a)}`; }
    case 'role': return withAlpha(parsed.role, parsed.alpha);
    case 'app': return withAlpha(`app.${parsed.app}`, parsed.alpha);
    case 'current': return 'currentColor';
    case 'light-dark': return `light-dark(${wireColor(parsed.light)},${wireColor(parsed.dark)})`;
    case 'mix': {
      const method = parsed.hue === 'shorter' ? '' : ` ${parsed.hue} hue`;
      return `color-mix(in ${parsed.space}${method}, ${wireColor(parsed.a.color)} ${number(parsed.a.percent)}%, ${wireColor(parsed.b.color)} ${number(parsed.b.percent)}%)`;
    }
    default: return undefined;
  }
}
