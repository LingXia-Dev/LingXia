import { at, forEachChild, isBooleanLiteral, isFunctionLike, jsxAttrName, jsxTagNameText, propKeyName, stringValue } from './source.mjs';
import { classPieces, traceClasses } from './class-usage.mjs';
import { glassMergeProblem } from '../src/style/hints.js';

const tagOf = node => jsxTagNameText(node.openingElement.name);
const isComponent = tag => /^[A-Z]/.test(tag) || tag.includes('.');
// The runtime lifts these out of the element they are written in.
const topLayer = tag => tag === 'dialog' || tag === 'popover';

const covers = color => typeof color === 'string' && color !== 'transparent' && !color.includes('/') &&
  !/^#(?:[0-9a-f]{3}[0-9a-e]|[0-9a-f]{6}(?!ff)[0-9a-f]{2})$/i.test(color) && !/^(?:light-dark|color-mix)\(/.test(color);

/** What an element's own classes and style say about glass, each as the class or style key saying it. */
function glassRole(opening, checker, rulesByName) {
  const role = { glass: undefined, group: false, edge: undefined, asks: undefined, cover: undefined, open: false };
  const gradient = { on: undefined, stops: {} };
  const set = (style, name, node) => {
    if (style.glass !== undefined) role.glass = style.glass === 'none' ? undefined : name;
    if (style.glassTint !== undefined) role.asks = { name, node, does: 'colors' };
    if (style.glassMerge !== undefined) role.group = true;
    if (style.scrollEdgeEffect !== undefined && style.scrollEdgeEffect !== 'none') role.edge = { name, node };
    if (style.backgroundColor !== undefined) role.cover = covers(style.backgroundColor) ? { name, node } : undefined;
  };
  // `style` wins over the classes wherever it is written.
  const last = attr => attr.type === 'JSXAttribute' && jsxAttrName(attr) === 'style' ? 1 : 0;
  for (const attr of [...opening.attributes ?? []].sort((a, b) => last(a) - last(b))) {
    if (attr.type !== 'JSXAttribute') { role.open = true; continue; }
    if (!attr.value) continue;
    const name = jsxAttrName(attr);
    const value = attr.value.type === 'JSXExpressionContainer' ? attr.value.expression : attr.value;
    if (!value || value.type === 'JSXEmptyExpression') continue;
    if (name === 'glassId') role.asks ??= { name, node: attr, does: 'moves' };
    if (name === 'className') {
      for (const piece of classPieces(checker, value)) {
        for (const cls of piece.text.split(/\s+/).filter(Boolean)) {
          const rules = (rulesByName.get(cls) ?? []).filter(rule => !rule.error && !Object.keys(rule.when ?? {}).length && rule.style);
          if (piece.maybe) role.open ||= rules.some(rule => rule.style.glass !== undefined || rule.style.backgroundColor !== undefined);
          for (const rule of rules) {
            // A branch may not be taken: it can make the element glass, never prove a mistake.
            if (!piece.maybe) {
              set(rule.style, cls, piece.node);
              if (rule.gradient?.kind) gradient.on = { name: cls, node: piece.node };
              for (const end of ['fromColor', 'viaColor', 'toColor']) if (rule.gradient?.[end]) gradient.stops[end] = rule.gradient[end];
            }
            else if (rule.style.glass && rule.style.glass !== 'none') role.glass ??= cls;
          }
        }
      }
    }
    if (name === 'style') {
      if (value.type !== 'ObjectExpression') { role.open = true; continue; }
      for (const prop of value.properties) {
        if (prop.type !== 'Property' || prop.computed) { role.open = true; continue; }
        const key = propKeyName(prop.key);
        if (['glass', 'glassTint', 'glassMerge', 'scrollEdgeEffect', 'backgroundColor'].includes(key)) {
          const text = stringValue(prop.value);
          if (text === undefined && key === 'backgroundColor') role.open = true;
          else set({ [key]: text ?? 'computed' }, key, prop);
        }
      }
    }
  }
  // A sheen with a translucent stop lets the glass through.
  if (gradient.on && gradient.stops.fromColor && gradient.stops.toColor && Object.values(gradient.stops).every(covers)) role.cover ??= gradient.on;
  return role;
}

/**
 * Elements in the app's files (`isOwn`) that join their children's glass and paint something of their own there, in
 * any look the classes name: found only at run time, a page would fail in dark mode or on a wide window alone.
 */
export function glassMergeConflicts(files, checker, rulesByName, isOwn) {
  const problems = [];
  const visit = node => {
    if (node.type === 'JSXElement' && !isComponent(tagOf(node))) {
      const looks = new Map([['', {}]]);
      for (const { when, style } of ownStyles(node.openingElement, checker, rulesByName)) looks.set(when, { ...looks.get(when), ...style });
      const base = looks.get('');
      for (const [when, style] of looks) {
        const problem = when === '' ? glassMergeProblem(base) : glassMergeProblem(base, { ...(style.glassMerge === undefined ? {} : base), ...style });
        if (problem) { problems.push(`${at(node)}: VIEW_CLASS_ELEMENT: ${problem}`); break; }
      }
    }
    forEachChild(node, visit);
  };
  for (const file of files.filter(isOwn)) visit(file);
  return problems;
}

/** What an element surely says in each look, classes first and then `style`; a branch that may not be taken is left out. */
function ownStyles(opening, checker, rulesByName) {
  const classes = classValue(opening), found = [];
  for (const piece of classes ? classPieces(checker, classes) : []) {
    if (piece.maybe) continue;
    for (const cls of piece.text.split(/\s+/).filter(Boolean)) {
      for (const rule of rulesByName.get(cls) ?? []) {
        if (rule.error || rule.when?.part || rule.when?.children || rule.when?.state === 'backdrop') continue;
        const style = { ...rule.style, ...(rule.gradient?.kind ? { backgroundImage: cls } : {}), ...(rule.backdrop ? { backdropFilter: cls } : {}) };
        if (Object.keys(style).length) found.push({ when: Object.keys(rule.when ?? {}).length ? JSON.stringify(rule.when) : '', style });
      }
    }
  }
  const attr = opening.attributes.find(attr => attr.type === 'JSXAttribute' && jsxAttrName(attr) === 'style');
  const value = attr?.value?.type === 'JSXExpressionContainer' ? attr.value.expression : undefined;
  if (value?.type === 'ObjectExpression') {
    for (const prop of value.properties) {
      if (prop.type !== 'Property' || prop.computed) continue;
      const key = propKeyName(prop.key), text = stringValue(prop.value);
      if (key === 'glassMerge') found.push({ when: '', style: { glassMerge: 0 } });
      else if (['glass', 'backgroundColor'].includes(key)) found.push({ when: '', style: { [key]: text } });
    }
  }
  return found;
}

/** The background that covers the element's glass in one look but not at rest, as `dark:` or `hover:` alone can. */
function coveredLook(opening, checker, rulesByName) {
  const looks = new Map([['', {}]]);
  for (const { when, style } of ownStyles(opening, checker, rulesByName)) looks.set(when, { ...looks.get(when), ...style });
  const base = looks.get('');
  for (const [when, style] of looks) {
    // `disabled:` and `readOnly:` replace every other class rather than add to them.
    if (when === '' || /"(?:disabled|readOnly)"/.test(when)) continue;
    const seen = { ...base, ...style };
    if (seen.glass !== undefined && seen.glass !== 'none' && covers(seen.backgroundColor)) return seen.backgroundColor;
  }
  return undefined;
}

const elements = node => (node.children ?? []).filter(child => child.type === 'JSXElement');

/** Mistakes in the app's files (`isOwn`) that draw something other than the glass the page asked for, as `file:line:col: VIEW_GLASS: …`. */
export function glassProblems(files, checker, rulesByName, isOwn) {
  const warnings = [];
  for (const file of files.filter(isOwn)) {
    const visit = node => {
      if (node.type === 'JSXElement') {
        const opening = node.openingElement, tag = tagOf(node);
        const role = glassRole(opening, checker, rulesByName);
        if (isComponent(tag)) {
          const asks = opening.attributes.some(attr => attr.type !== 'JSXAttribute' ||
            (['glass', 'variant', 'glassTint', 'glassId'].includes(jsxAttrName(attr)) && !(attr.value?.type === 'JSXExpressionContainer' && isBooleanLiteral(attr.value.expression) && !attr.value.expression.value) && !/^(?!glass)./.test(stringValue(attr.value) ?? '')));
          const from = checker.resolveSymbol(opening.name)?.file;
          const packaged = from !== undefined && !isOwn(from);
          const own = role.glass ?? role.asks?.name;
          if (own?.includes('glass-') && packaged && !asks && !role.open && !hasBackground(opening, checker, rulesByName)) {
            const instead = own.startsWith('glass-tint-')
              ? 'pass glassTint to a Button or IconButton with a glass variant instead'
              : `use its glass prop or glass variant if it has one, else keep it solid`;
            warnings.push(`${at(node)}: VIEW_GLASS: ${own} lies under the background ${tag} draws itself; ${instead}`);
          }
        } else {
          if (role.glass && role.cover && !role.open) {
            warnings.push(`${at(role.cover.node)}: VIEW_GLASS: ${role.cover.name} covers the glass of this element; remove it, or color the glass with glass-tint-*`);
          }
          const hidden = !role.open && !(role.glass && role.cover) && coveredLook(opening, checker, rulesByName);
          if (hidden) warnings.push(`${at(node)}: VIEW_GLASS: ${hidden} covers the glass of this element in one of its looks; remove it, or color the glass with glass-tint-*`);
          if (role.asks && !role.glass && !role.open) {
            warnings.push(`${at(role.asks.node)}: VIEW_GLASS: ${role.asks.name} ${role.asks.does} glass, and this element has none; add glass-regular or glass-prominent`);
          }
          const inside = elements(node);
          if (role.edge && !role.glass && !role.group && !role.open && !holdsGlass(node, checker, rulesByName)) {
            warnings.push(`${at(role.edge.node)}: VIEW_GLASS: ${role.edge.name} fades what scrolls under glass, and this element has none; put it on the glass bar`);
          }
          if (role.group && inside.length > 0 && inside.length === (node.children ?? []).filter(child => child.type !== 'JSXText' || child.value.trim()).length &&
              inside.every(child => !isComponent(tagOf(child)) && isPlain(child.openingElement, checker, rulesByName))) {
            warnings.push(`${at(node)}: VIEW_GLASS: ` + (inside.some(child => holdsGlass(child, checker, rulesByName))
              ? 'only direct glass children join, and none of these is glass; move glass-merge to the element that holds them'
              : 'glass-merge joins glass children, and none of these is glass; add glass-regular to each'));
          }
        }
      }
      forEachChild(node, visit);
    };
    visit(file);
  }
  return warnings;
}

const classValue = opening => {
  const attr = opening.attributes.find(attr => attr.type === 'JSXAttribute' && jsxAttrName(attr) === 'className');
  return attr?.value?.type === 'JSXExpressionContainer' ? attr.value.expression : attr?.value;
};

/** No glass, as far as the build can see all of what the element says. */
function isPlain(opening, checker, rulesByName) {
  const role = glassRole(opening, checker, rulesByName), value = classValue(opening);
  return !role.glass && !role.open && (!value || traceClasses(checker, value).untraced.length === 0);
}

function hasBackground(opening, checker, rulesByName) {
  const value = classValue(opening);
  return Boolean(value) && classPieces(checker, value).some(piece => piece.text.split(/\s+/)
    .some(cls => (rulesByName.get(cls) ?? []).some(rule => rule.style?.backgroundColor !== undefined)));
}

/** Whether anything under `node` is glass, or may be: a component's own content is not followed. */
function holdsGlass(node, checker, rulesByName) {
  let found = false;
  const visit = child => {
    if (found) return;
    if (child.type === 'JSXElement') {
      const tag = tagOf(child);
      if (isComponent(tag) || glassRole(child.openingElement, checker, rulesByName).glass) { found = true; return; }
    }
    forEachChild(child, visit);
  };
  for (const child of node.children ?? []) visit(child);
  return found;
}

/** Glass inside glass, and more independent glass than a page scrolls well, as `file:line:col: VIEW_PERF: …`. */
export function glassLayerWarnings(files, checker, rulesByName) {
  const warnings = [];
  // The layers one render of `node` draws: of two branches only one is ever on screen.
  const count = (node, inGlass, inGroup) => {
    if (node.type === 'ConditionalExpression' || node.type === 'IfStatement') {
      const sides = [node.consequent, node.alternate].filter(Boolean).map(side => count(side, inGlass, inGroup));
      return [...sides.sort((a, b) => b.length - a.length)[0] ?? [], ...count(node.test, inGlass, inGroup)];
    }
    if (node.type === 'JSXElement') {
      const tag = tagOf(node);
      // What a component does with its children, and what opens above the page, is not nested here.
      if (isComponent(tag) || topLayer(tag)) inGlass = inGroup = false;
      const { glass, group } = glassRole(node.openingElement, checker, rulesByName);
      if (glass && inGlass) {
        warnings.push(`${at(node)}: VIEW_PERF: glass inside glass is drawn as a plain fill; keep one of the two`);
      }
      const own = !topLayer(tag) && (group || (glass && !inGlass && !inGroup)) ? [node] : [];
      return own.concat((node.children ?? []).flatMap(child => count(child, inGlass || Boolean(glass), inGroup || group)));
    }
    const found = [];
    forEachChild(node, child => { found.push(...count(child, inGlass, inGroup)); });
    // A component's layers are its own page's or its caller's, never its file's neighbors'.
    if (isFunctionLike(node) && node.parent?.type !== 'CallExpression') {
      if (found.length > 4) warnings.push(`${at(found[4])}: VIEW_PERF: ${found.length} separate glass surfaces at once; put neighbors under one glass-merge, or keep cards and rows solid (at most 4)`);
      return [];
    }
    return found;
  };
  for (const file of files) count(file, false, false);
  return warnings;
}
