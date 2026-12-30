import { elements, limits, style } from '../generated/contract.js';

/** A unitless lineHeight past the multiplier cap: almost always px written without a unit. */
export function lineHeightProblem(value) {
  if (typeof value !== 'number' || !(value > limits.lineHeightMultiplier)) return undefined;
  return `VIEW_STYLE_VALUE: lineHeight ${value} is a multiple of the font size (${value}×), not a length; write "${value}px", or a leading-* class`;
}

const unsignedStyleNumber = new Set(['dimension', 'length', 'number', 'basis']);
const signedStyleNumber = new Set(['margin', 'inset']);

/** Build-time range check for a numeric style literal governed by `limits.styleNumber` or `limits.lineHeightMultiplier`. */
export function styleValueProblem(name, value) {
  const entry = style[name];
  if (!entry || typeof value !== 'number' || !Number.isFinite(value)) return undefined;
  if (entry.lower === 'line-height') {
    if (value > limits.lineHeightMultiplier) return lineHeightProblem(value);
    if (value <= 0) return `VIEW_STYLE_VALUE: ${name} takes a multiplier above 0 up to ${limits.lineHeightMultiplier}, or <n>px; got ${value}`;
    return undefined;
  }
  if (entry.lower === 'font-size') {
    if (value <= 0) return `VIEW_STYLE_VALUE: ${name} takes a number above 0; got ${value}`;
    if (value > limits.styleNumber) return `VIEW_STYLE_VALUE: ${name} takes a number from 0 to ${limits.styleNumber}; got ${value}`;
    return undefined;
  }
  if (name === 'glassMerge') {
    if (value < 0 || value > 32) return `VIEW_STYLE_VALUE: glassMerge takes a number from 0 to 32; got ${value}`;
    return undefined;
  }
  if (unsignedStyleNumber.has(entry.lower)) {
    if (value < 0 || value > limits.styleNumber) return `VIEW_STYLE_VALUE: ${name} takes a number from 0 to ${limits.styleNumber}; got ${value}`;
    return undefined;
  }
  if (signedStyleNumber.has(entry.lower)) {
    if (value < -limits.styleNumber || value > limits.styleNumber) return `VIEW_STYLE_VALUE: ${name} takes a number from ${-limits.styleNumber} to ${limits.styleNumber}; got ${value}`;
    return undefined;
  }
  return undefined;
}

const container = new Set(['alignItems', 'alignContent', 'justifyContent', 'justifyItems', 'flexDirection', 'flexWrap',
  'gap', 'rowGap', 'columnGap', 'gridTemplateColumns', 'gridTemplateRows', 'gridAutoColumns', 'gridAutoRows', 'gridAutoFlow']);
const layouts = new Set(['view', 'scroll', 'list', 'button', 'checkbox', 'page']);
// HTML tags the View lacks, and what replaces each.
const boxes = { column: '<view>', row: '<view className="flex-row">', grid: '<view className="grid">',
  stack: '<view className="grid *:col-start-1 *:row-start-1">', spacer: '<view>', iframe: '<webview>',
  details: '<button aria-expanded> and a body shown from useLocal state', summary: '<button aria-expanded> and a body shown from useLocal state',
  progress: '<view role="progressbar" aria-valuenow>',
  div: '<view>', section: '<view>', header: '<view>', footer: '<view>', nav: '<view>', main: '<view>', article: '<view>',
  aside: '<view>', form: '<view>', li: '<view>', ul: '<view>, or <List> for a long list', ol: '<view>, or <List> for a long list',
  table: '<view className="grid">', p: '<text>', label: '<text>', pre: '<text className="font-mono whitespace-pre">',
  code: '<span className="font-mono"> inside <text>', strong: '<span className="font-bold"> inside <text>',
  b: '<span className="font-bold"> inside <text>', em: '<span className="italic"> inside <text>', i: '<span className="italic"> inside <text>',
  a: '<button to> for a block that navigates, or <link> inside <text>', img: '<image>', svg: '<vector>', hr: '<view className="h-px bg-line">',
  br: '"\\n" inside <text className="whitespace-pre-line">', audio: 'lx.audio from Logic' };
for (let level = 1; level <= 6; level++) boxes[`h${level}`] = `<text role="heading" aria-level={${level}}>`;

/** `; use …` for an HTML tag the View replaces, else nothing. */
export function tagHint(tag) {
  return Object.hasOwn(boxes, tag) ? `; use ${boxes[tag]}` : '';
}

// Props from HTML and other UI frameworks, and what the View calls them.
const renamed = { class: 'className', onPress: 'onClick', onTap: 'onClick' };
const spelling = name => name.toLowerCase().replace(/-/g, '');

/**
 * What a misspelt prop is written as: `testId` and friends, camel-case `data*` attributes, and a
 * prop of `accepted` (what the element takes) under another name or case (`onclick`, `ariaLabel`).
 */
export function propHint(prop, accepted = []) {
  if (/^(data-?)?test-?id$/i.test(prop)) return '; a test id is data-testid (`id` names popover and aria targets)';
  if (/^data[A-Z]/.test(prop)) return `; data attributes are written ${prop.replace(/[A-Z]/g, c => `-${c.toLowerCase()}`)}`;
  const names = [...accepted];
  const named = Object.hasOwn(renamed, prop) && names.includes(renamed[prop]) ? renamed[prop]
    : names.find(name => spelling(name) === spelling(prop));
  return named ? `; write ${named}` : '';
}

// Flex-only properties a grid refuses, with the grid way to say it.
const gridOnly = {
  flexWrap: '; grid items wrap into rows by themselves (use grid-cols-[repeat(auto-fit,minmax(…,1fr))])',
  flexDirection: '; use grid-flow-col to fill columns first',
};

/** The flex-only property among `props` that a grid refuses, if any. */
export const gridRefuses = props => props.find(prop => Object.hasOwn(gridOnly, prop));

/** `VIEW_CLASS_ELEMENT` for class `name` setting flex-only `prop` on a grid. */
export function gridProblem(name, prop) {
  return `VIEW_CLASS_ELEMENT: ${name} does not apply to <view className="grid">${gridOnly[prop]}`;
}

const clear = color => color === 'transparent' || /^#(?:[0-9a-f]{3}0|[0-9a-f]{6}00)$/i.test(color);

/**
 * What keeps an element whose `style` (with `over` laid on it) has `glassMerge` from joining its children's
 * glass, or nothing. That glass is drawn on the element itself: whatever else it paints would hide it, and
 * would come and go as the children join and part.
 */
export function glassMergeProblem(style, over = style) {
  if ((over?.glassMerge ?? style?.glassMerge) === undefined) return undefined;
  if (over.glass !== undefined && over.glass !== 'none') return 'glass-merge joins the glass of an element\'s children, and this element is glass itself; put the glass or the glass-merge on an element of its own';
  const paint = over.backgroundColor !== undefined && !clear(over.backgroundColor) ? 'a background' : over.backgroundImage !== undefined && over.backgroundImage !== 'none' ? 'a gradient' : over.backdropFilter !== undefined ? 'a backdrop filter' : undefined;
  return paint && `glass-merge draws its children's glass on this element, and ${paint} would cover it; put that on an element around it`;
}

/** The glass property among `props`, which nothing fades between looks as an element enters or leaves. */
export const glassPresence = props => props.find(prop => prop === 'glass' || prop === 'glassTint');
export const glassBackdropProblem = 'a backdrop covers the whole page, which glass is not for; use a color or backdrop-blur-*';
export const glassPresenceProblem = 'glass and its tint do not change as an element enters or leaves; fade the element with opacity';

/** `VIEW_CLASS_ELEMENT` for class `name` setting `prop`, which `<tag>` does not render. */
export function classElementProblem(name, prop, tag) {
  let hint = '';
  // Flex elements center with the flex pair; `place-items-*` and `justify-items-*` are grid-only.
  if (prop === 'justifyItems' && layouts.has(tag)) hint = '; on a flex element center with items-center justify-center';
  else if (prop === 'flexDirection' && tag === 'scroll') hint = '; a <scroll> lays its children in a column: scroll sideways with overflow-x-auto and put a <view className="flex-row"> inside';
  else if (container.has(prop) && !layouts.has(tag)) hint = '; layout classes go on the element that holds it';
  else hint = appliesTo(prop);
  return `VIEW_CLASS_ELEMENT: ${name} does not apply to <${tag}>${hint}`;
}

/** `; it applies to <a>, <b>` when only a few elements render `prop`, else nothing. */
export function appliesTo(prop) {
  const takers = Object.keys(elements).filter(name => elements[name].style.includes(prop));
  return takers.length && takers.length <= 3 ? `; it applies to ${takers.map(name => `<${elements[name].component ?? name}>`).join(', ')}` : '';
}
