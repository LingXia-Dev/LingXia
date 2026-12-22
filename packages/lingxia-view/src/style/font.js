// The CSS `font` shorthand and its longhands, one grammar for element styles, classes and canvas.
// Relative sizes (em, %, rem, keywords) stay unresolved: the element's text style resolves them.

export const genericFamilies = Object.freeze(['serif', 'sans-serif', 'monospace', 'cursive', 'fantasy', 'system-ui', 'ui-serif',
  'ui-sans-serif', 'ui-monospace', 'ui-rounded', 'emoji', 'math', 'fangsong']);
const GENERIC = new Set(genericFamilies);
// Generic families on the wire: `sans`, `serif` and `mono` take the theme pack's faces; `system-ui`
// and `ui-*` always mean the platform's own.
export const genericWire = Object.freeze({ 'sans-serif': 'sans', serif: 'serif', monospace: 'mono', 'system-ui': 'ui-sans',
  'ui-sans-serif': 'ui-sans', 'ui-serif': 'ui-serif', 'ui-monospace': 'ui-mono', 'ui-rounded': 'ui-rounded', emoji: 'sans',
  cursive: 'serif', fantasy: 'serif', math: 'serif', fangsong: 'serif' });
const WIDE = new Set(['inherit', 'initial', 'unset', 'revert', 'revert-layer', 'default']);
const SYSTEM = new Set(['caption', 'icon', 'menu', 'message-box', 'small-caption', 'status-bar']);
export const stretchKeywords = Object.freeze({ 'ultra-condensed': 50, 'extra-condensed': 62.5, condensed: 75, 'semi-condensed': 87.5,
  normal: 100, 'semi-expanded': 112.5, expanded: 125, 'extra-expanded': 150, 'ultra-expanded': 200 });
// CSS Fonts 4 absolute sizes as factors of `medium`, which is 1rem.
const SIZE_KEYWORDS = { 'xx-small': 3 / 5, 'x-small': 3 / 4, small: 8 / 9, medium: 1, large: 6 / 5, 'x-large': 3 / 2, 'xx-large': 2, 'xxx-large': 3 };
const ABSOLUTE = { px: 1, pt: 4 / 3, pc: 16, in: 96, cm: 96 / 2.54, mm: 96 / 25.4, q: 96 / 101.6 };
const RELATIVE = new Set(['em', 'rem', '%']);
const ANGLE = { deg: 1, grad: 0.9, rad: 180 / Math.PI, turn: 360 };
const FAMILY_LIMIT = 4;
const DEFAULT_OBLIQUE = 14;

class Refusal extends Error {
  constructor(kind, message) { super(message); this.kind = kind; }
}
const invalid = message => { throw new Refusal('invalid', message); };
const unsupported = message => { throw new Refusal('unsupported', message); };
const refusal = (error, code = 'VIEW_FONT') => {
  if (!(error instanceof Refusal)) throw error;
  return { kind: error.kind, message: `${code}: ${error.message}` };
};

const dimension = text => {
  const match = /^([+-]?(?:\d*\.\d+|\d+)(?:e[+-]?\d+)?)([a-z%]*)$/i.exec(text);
  return match && { value: Number(match[1]), unit: match[2].toLowerCase() };
};

function length(text, what, { unitless = false } = {}) {
  const parsed = dimension(text);
  if (!parsed) return undefined;
  const { value, unit } = parsed;
  if (value < 0) invalid(`${what} cannot be negative: ${text}`);
  if (unit === '') {
    if (unitless) return { value, unit: '' };
    if (value === 0) return { value: 0, unit: 'px' };
    invalid(`${what} needs a unit: ${text}px`);
  }
  if (ABSOLUTE[unit]) return { value: round(value * ABSOLUTE[unit]), unit: 'px' };
  if (RELATIVE.has(unit)) return { value, unit };
  unsupported(`${what} in ${unit} is not supported; use px, pt, em, rem or %`);
}

function sizeOf(text) {
  const word = text.toLowerCase();
  if (SIZE_KEYWORDS[word]) return { value: SIZE_KEYWORDS[word], unit: 'rem', keyword: word };
  if (word === 'smaller') return { value: 1 / 1.2, unit: 'em', keyword: word };
  if (word === 'larger') return { value: 1.2, unit: 'em', keyword: word };
  return length(text, 'a font size');
}

function lineHeightOf(text) {
  if (text.toLowerCase() === 'normal') return 'normal';
  const value = length(text, 'a line height', { unitless: true });
  if (!value) invalid(`'${text}' is not a line height; use normal, a number, a length or a percentage`);
  return value;
}

function weightOf(text) {
  const word = String(text).toLowerCase();
  if (word === 'normal') return 400;
  if (word === 'bold') return 700;
  if (word === 'bolder' || word === 'lighter') return word;
  const parsed = typeof text === 'number' ? { value: text, unit: '' } : dimension(word);
  if (!parsed || parsed.unit) return undefined;
  if (!(parsed.value >= 1 && parsed.value <= 1000)) invalid(`font weight ${text} is outside 1-1000`);
  return parsed.value;
}

function angleOf(text) {
  const parsed = dimension(text);
  if (!parsed || !ANGLE[parsed.unit]) return undefined;
  const degrees = parsed.value * ANGLE[parsed.unit];
  if (degrees < -90 || degrees > 90) invalid(`an oblique angle is -90deg to 90deg, not ${text}`);
  return round(degrees);
}

function stretchOf(text) {
  const word = text.toLowerCase();
  if (word in stretchKeywords) return stretchKeywords[word];
  const parsed = dimension(word);
  if (!parsed || parsed.unit !== '%') return undefined;
  if (parsed.value < 0) invalid(`font stretch cannot be negative: ${text}`);
  return parsed.value;
}

const IDENT = /^-?(?:[a-zA-Z_\u0080-\uffff]|\\.)(?:[\w\u0080-\uffff-]|\\.)*$/;

/** A CSS family list: up to four declared names and generics, in order. */
function familiesOf(text) {
  const entries = [];
  let i = 0;
  const source = text.trim();
  if (!source) invalid('a font needs a family, such as sans-serif');
  while (i <= source.length) {
    while (/\s/.test(source[i] ?? '')) i++;
    let entry;
    if (source[i] === '"' || source[i] === "'") {
      const quote = source[i];
      let end = i + 1, name = '';
      while (end < source.length && source[end] !== quote) { if (source[end] === '\\') end++; name += source[end++] ?? ''; }
      if (end >= source.length) invalid('an unclosed quote in the font family');
      if (!name) invalid('an empty font family name');
      entry = { name, generic: false, quoted: true };
      i = end + 1;
      while (/\s/.test(source[i] ?? '')) i++;
    } else {
      const end = source.indexOf(',', i);
      const words = source.slice(i, end < 0 ? source.length : end).trim().split(/\s+/).filter(Boolean);
      if (!words.length) invalid('an empty entry in the font family list');
      for (const word of words) {
        if (!IDENT.test(word)) invalid(`'${word}' is not a family name; quote it, as in "${words.join(' ')}"`);
        if (WIDE.has(word.toLowerCase())) invalid(`'${word}' cannot be a family name; quote it to mean a font`);
      }
      const lower = words[0].toLowerCase();
      entry = words.length === 1 && GENERIC.has(lower) ? { name: lower, generic: true } : { name: words.join(' '), generic: false };
      i = end < 0 ? source.length : end;
    }
    entries.push(entry);
    if (i >= source.length) break;
    if (source[i] !== ',') invalid(`expected ',' between font families`);
    i++;
    if (i >= source.length || !source.slice(i).trim()) invalid('a trailing comma in the font family list');
  }
  if (entries.length > FAMILY_LIMIT) unsupported(`a font family list takes up to ${FAMILY_LIMIT} entries`);
  return entries;
}

function styleOf(words, at) {
  const word = words[at].toLowerCase();
  if (word === 'italic' || word === 'normal') return { style: word, used: 1 };
  if (word !== 'oblique') return undefined;
  const angle = words[at + 1] !== undefined ? angleOf(words[at + 1]) : undefined;
  return { style: 'oblique', obliqueAngle: angle ?? DEFAULT_OBLIQUE, used: angle === undefined ? 1 : 2 };
}

const CACHE_SIZE = 256;
const cache = new Map();
const remember = (text, result) => {
  Object.freeze(result);
  result.families?.forEach(Object.freeze);
  if (result.families) Object.freeze(result.families);
  if (result.size) Object.freeze(result.size);
  if (typeof result.lineHeight === 'object') Object.freeze(result.lineHeight);
  if (cache.size >= CACHE_SIZE) cache.delete(cache.keys().next().value);
  cache.set(text, result);
  return result;
};

/**
 * The CSS `font` shorthand: `{ kind: 'font', style, obliqueAngle?, variantCaps, weight, stretch,
 * size, lineHeight, families }`, or a refusal `{ kind: 'invalid' | 'unsupported', message }`.
 * `weight` is 1–1000 or `'bolder'`/`'lighter'`; `size` and `lineHeight` keep relative units.
 */
export function parseFont(text) {
  if (typeof text !== 'string') return { kind: 'invalid', message: `VIEW_FONT: a font is a string, not ${typeof text}` };
  const hit = cache.get(text);
  if (hit) return hit;
  let result;
  try {
    result = shorthand(text);
  } catch (error) {
    result = refusal(error);
  }
  return remember(text, result);
}

function shorthand(text) {
  const source = text.trim();
  const single = source.toLowerCase();
  if (SYSTEM.has(single)) unsupported(`the system font '${single}' differs per platform; write a size and family, as in 13px system-ui`);
  if (WIDE.has(single)) invalid(`'${single}' is not a font`);
  // Up to the size the words have no quotes or commas, so split them on space and '/'.
  const head = /^[^"',]*/.exec(source)[0];
  const words = head.split(/\s+|(?=\/)|(?<=\/)/).filter(Boolean);
  const font = { kind: 'font', style: 'normal', variantCaps: 'normal', weight: 400, stretch: 100, size: undefined, lineHeight: 'normal', families: undefined };
  const seen = new Set();
  let at = 0, normals = 0;
  const once = slot => { if (seen.has(slot)) invalid(`the font ${slot} is given twice`); seen.add(slot); };
  for (; at < words.length; at++) {
    const word = words[at], lower = word.toLowerCase();
    if (lower === 'normal') { normals++; continue; }
    const style = styleOf(words, at);
    if (style) { once('style'); font.style = style.style; if (style.obliqueAngle !== undefined) font.obliqueAngle = style.obliqueAngle; at += style.used - 1; continue; }
    if (lower === 'small-caps') { once('variant'); font.variantCaps = 'small-caps'; continue; }
    if (['all-small-caps', 'petite-caps', 'all-petite-caps', 'unicase', 'titling-caps'].includes(lower))
      invalid(`the font shorthand takes small-caps only; set fontVariantCaps: '${lower}' separately`);
    if (lower in stretchKeywords) { once('stretch'); font.stretch = stretchKeywords[lower]; continue; }
    const weight = /^(bold|bolder|lighter)$/.test(lower) || /^[+-]?(?:\d*\.\d+|\d+)(?:e[+-]?\d+)?$/.test(word) && word !== '0' ? weightOf(word) : undefined;
    if (weight !== undefined) { once('weight'); font.weight = weight; continue; }
    break;
  }
  if (seen.size + normals > 4) invalid('the font shorthand takes at most four style, variant, weight and stretch values');
  const sizeWord = words[at];
  if (sizeWord === undefined) invalid(`a font needs a size and a family, as in 16px ${source || 'sans-serif'}`);
  const size = sizeOf(sizeWord);
  if (!size) invalid(`'${sizeWord}' is not a font size; a font is [style] [weight] <size> <family>, as in 16px ${sizeWord}`);
  font.size = size;
  at++;
  if (words[at] === '/') {
    if (words[at + 1] === undefined) invalid('a line height follows the /');
    font.lineHeight = lineHeightOf(words[at + 1]);
    at += 2;
  }
  // The family list is what follows the size (and line height) in the source text.
  const consumed = words.slice(0, at);
  let index = 0;
  for (const word of consumed) index = source.indexOf(word, index) + word.length;
  font.families = familiesOf(source.slice(index));
  if (!/^\s/.test(source.slice(index)) && !/^["']/.test(source.slice(index))) invalid('a space separates the font size from the family');
  return font;
}

const LONGHANDS = {
  fontStyle(value) {
    const words = String(value).trim().split(/\s+/);
    const style = styleOf(words, 0);
    if (!style || style.used !== words.length) invalid(`fontStyle takes normal, italic or oblique [angle], not ${JSON.stringify(value)}`);
    return style.style === 'oblique' ? { style: 'oblique', obliqueAngle: style.obliqueAngle } : { style: style.style };
  },
  fontVariantCaps(value) {
    const word = String(value).trim().toLowerCase();
    if (word === 'normal' || word === 'small-caps' || word === 'all-small-caps') return word;
    if (['petite-caps', 'all-petite-caps', 'unicase', 'titling-caps'].includes(word)) unsupported(`fontVariantCaps '${word}' is not supported; use small-caps or all-small-caps`);
    invalid(`fontVariantCaps takes normal, small-caps or all-small-caps, not ${JSON.stringify(value)}`);
  },
  fontWeight(value) {
    const weight = typeof value === 'number' || typeof value === 'string' ? weightOf(typeof value === 'string' ? value.trim() : value) : undefined;
    if (weight === undefined) invalid(`fontWeight takes 1-1000, normal, bold, bolder or lighter, not ${JSON.stringify(value)}`);
    return weight;
  },
  fontStretch(value) {
    const stretch = typeof value === 'string' ? stretchOf(value.trim()) : undefined;
    if (stretch === undefined) invalid(`fontStretch takes a percentage or a keyword such as condensed, not ${JSON.stringify(value)}`);
    return stretch;
  },
  fontSize(value) {
    if (typeof value === 'number') {
      if (!(value >= 0) || !Number.isFinite(value)) invalid(`fontSize must be a non-negative number of px, not ${value}`);
      return { value, unit: 'px' };
    }
    const size = typeof value === 'string' ? sizeOf(value.trim()) : undefined;
    if (!size) invalid(`fontSize takes px, pt, em, rem, % or a keyword such as large, not ${JSON.stringify(value)}`);
    return size;
  },
  lineHeight(value) {
    if (typeof value === 'number') {
      if (!(value >= 0) || !Number.isFinite(value)) invalid(`lineHeight must be a non-negative number, not ${value}`);
      return { value, unit: '' };
    }
    return lineHeightOf(String(value).trim());
  },
  fontFamily(value) {
    if (typeof value !== 'string') invalid('fontFamily is a string');
    return familiesOf(value);
  },
};

/** One longhand (`fontStyle`, `fontVariantCaps`, `fontWeight`, `fontStretch`, `fontSize`, `lineHeight`, `fontFamily`): `{ kind: 'value', value }` or a refusal. */
export function parseFontLonghand(property, value) {
  const parse = LONGHANDS[property];
  if (!parse) return { kind: 'invalid', message: `VIEW_FONT: ${property} is not a font property` };
  try {
    return { kind: 'value', value: parse(value) };
  } catch (error) {
    return refusal(error, 'VIEW_FONT');
  }
}

/** `bolder` and `lighter` against the parent's weight, by the CSS Fonts table. */
export function resolveWeight(weight, parent = 400) {
  if (weight === 'bolder') return parent < 350 ? 400 : parent < 550 ? 700 : parent < 900 ? 900 : parent;
  if (weight === 'lighter') return parent < 100 ? parent : parent < 550 ? 100 : parent < 750 ? 400 : 700;
  return weight;
}

/** A size in px, given the parent's size (`em`, `%`, smaller/larger) and the root's (`rem`, keywords). */
export function resolveSize(size, emPx, remPx = 16) {
  return size.unit === 'px' ? size.value : size.unit === 'rem' ? size.value * remPx : size.unit === '%' ? size.value / 100 * emPx : size.value * emPx;
}

function round(n) { return Math.round(n * 10000) / 10000; }
const quote = name => `"${name.replace(/(["\\])/g, '\\$1')}"`;
const sizeText = size => size.keyword ?? `${round(size.value)}${size.unit}`;

/**
 * The canonical shorthand, as the web's `ctx.font` getter writes it. `{ lineHeight: false }` leaves
 * the line height out, as canvas does; `emPx` (and `remPx`, `parentWeight`) resolve relative values.
 */
export function serializeFont(font, { lineHeight = true, emPx, remPx = 16, parentWeight } = {}) {
  const parts = [];
  if (font.style === 'italic') parts.push('italic');
  if (font.style === 'oblique') parts.push(font.obliqueAngle === DEFAULT_OBLIQUE ? 'oblique' : `oblique ${font.obliqueAngle}deg`);
  if (font.variantCaps === 'small-caps') parts.push('small-caps');
  const weight = parentWeight === undefined ? font.weight : resolveWeight(font.weight, parentWeight);
  if (weight !== 400) parts.push(weight === 700 ? 'bold' : String(weight));
  if (font.stretch !== 100) {
    const keyword = Object.keys(stretchKeywords).find(name => stretchKeywords[name] === font.stretch);
    parts.push(keyword ?? `${font.stretch}%`);
  }
  let size = emPx === undefined ? sizeText(font.size) : `${round(resolveSize(font.size, emPx, remPx))}px`;
  if (lineHeight && font.lineHeight !== 'normal') size += `/${round(font.lineHeight.value)}${font.lineHeight.unit}`;
  parts.push(size);
  parts.push(font.families.map(family => family.quoted || (!family.generic && GENERIC.has(family.name.toLowerCase())) ? quote(family.name) : family.name).join(', '));
  return parts.join(' ');
}
