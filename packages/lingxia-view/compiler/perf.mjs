import { readFile, stat, resolve, relative, isAbsolute } from './host.mjs';
import {
  at,
  forEachChild,
  isBooleanLiteral,
  isFunctionLike,
  isNullLiteral,
  isNumericLiteral,
  isStringLike,
  isStringLiteral,
  jsxAttrName,
  jsxTagNameText,
  propKeyName,
  stringValue,
  unwrapExpression,
} from './source.mjs';
import { classPieces, stringLiterals } from './class-usage.mjs';
import { glassLayerWarnings } from './glass.mjs';
import { authored } from './packages.mjs';
import { limits } from '../src/generated/contract.js';

/** Literal rows a page may build outside `<list>` before the build suggests virtualizing. */
const literalRows = 50;
/** Longest side, in pixels, of a bundled image that a phone screen can use. */
const imageSide = 2048;

const tagName = node => (node.type === 'JSXElement' ? node.openingElement : node).name;
const mapper = call =>
  call.callee.type === 'MemberExpression' &&
  !call.callee.computed &&
  ['map', 'flatMap'].includes(call.callee.property.name);
const arrayFrom = call =>
  call.callee.type === 'MemberExpression' &&
  !call.callee.computed &&
  call.callee.property.name === 'from' &&
  call.callee.object.type === 'Identifier' &&
  call.callee.object.name === 'Array';

const yieldsJsx = node => {
  let found = false;
  const visit = child => {
    if (found) return;
    if (child.type === 'JSXElement') found = true;
    else forEachChild(child, visit);
  };
  visit(node);
  return found;
};

/** How many items an expression statically holds: array literals, `Array.from({ length: N })`, `Array(N)`, const bindings. */
function staticLength(checker, node, seen = new Set()) {
  node = unwrapExpression(node);
  if (!node || seen.has(node)) return undefined;
  seen.add(node);
  if (node.type === 'ArrayExpression') {
    return node.elements.some(el => el?.type === 'SpreadElement') ? undefined : node.elements.length;
  }
  if (node.type === 'CallExpression' || node.type === 'NewExpression') {
    const [first] = node.arguments ?? [];
    if (node.type === 'CallExpression' && arrayFrom(node) && first?.type === 'ObjectExpression') {
      const length = first.properties.find(prop => prop.type === 'Property' && !prop.computed && propKeyName(prop.key) === 'length');
      return length && isNumericLiteral(length.value) ? length.value.value : undefined;
    }
    if (node.callee.type === 'Identifier' && node.callee.name === 'Array' && isNumericLiteral(first)) {
      return first.value;
    }
    if (node.callee.type === 'MemberExpression' && !node.callee.computed && ['fill', 'keys'].includes(node.callee.property.name)) {
      return staticLength(checker, node.callee.object, seen);
    }
  }
  if (node.type === 'Identifier') {
    const sym = checker.resolveSymbol(node);
    if (sym?.kind === 'variable' && sym.varKind === 'const' && sym.initializer) {
      return staticLength(checker, sym.initializer, seen);
    }
  }
  return undefined;
}

/** The function a component tag names, through imports. */
function component(checker, tag) {
  const sym = checker.resolveSymbol(tag);
  if (!sym) return undefined;
  if (sym.kind === 'function' && sym.node?.body) return sym.node;
  if (sym.kind === 'variable' && sym.initializer) {
    const init = unwrapExpression(sym.initializer);
    if (isFunctionLike(init)) return init;
  }
  return undefined;
}

/** Callbacks whose JSX is built once per row: `.map`/`Array.from` callbacks, `<List renderItem>`, `<list row>`. */
function rowCallbacks(files, checker) {
  const rows = new Set();
  const add = fn => {
    fn = unwrapExpression(fn);
    if (isFunctionLike(fn)) rows.add(fn);
  };
  // A few items written out are controls, not rows.
  const few = call => (staticLength(checker, arrayFrom(call) ? call : call.callee.object) ?? Infinity) <= 4;
  for (const file of files) {
    const visit = node => {
      if (node.type === 'CallExpression' && (mapper(node) || arrayFrom(node)) && !few(node)) {
        add(node.arguments[arrayFrom(node) ? 1 : 0]);
      }
      if (node.type === 'JSXAttribute' && ['renderItem', 'row'].includes(jsxAttrName(node)) && node.value?.type === 'JSXExpressionContainer') {
        add(node.value.expression);
      }
      forEachChild(node, visit);
    };
    visit(file);
  }
  return rows;
}

const UNKNOWN = undefined;

/**
 * The value of `node` under `props` (binding symbol → literal), as `{ value }`, or undefined when
 * it is not decided statically. Only literals, known props, const bindings to these, `!`, `&&`,
 * `||`, `?:` and (in)equality with literals are evaluated.
 */
function evaluate(checker, node, props, seen = new Set()) {
  node = unwrapExpression(node);
  if (!node || node.type === 'JSXEmptyExpression' || seen.has(node)) return UNKNOWN;
  seen.add(node);
  if (isStringLike(node)) return { value: stringValue(node) };
  if (isNumericLiteral(node)) return { value: node.value };
  if (isBooleanLiteral(node)) return { value: node.value };
  if (isNullLiteral(node)) return { value: null };
  if (node.type === 'Identifier') {
    if (node.name === 'undefined') return { value: undefined };
    const sym = checker.resolveSymbol(node);
    if (sym && props.has(sym)) return props.get(sym);
    if (sym?.kind === 'variable' && sym.varKind === 'const' && sym.initializer) {
      return evaluate(checker, sym.initializer, props, seen);
    }
    return UNKNOWN;
  }
  if (node.type === 'ConditionalExpression') {
    const test = evaluate(checker, node.test, props, seen);
    return test && evaluate(checker, test.value ? node.consequent : node.alternate, props, seen);
  }
  if (node.type === 'UnaryExpression' && node.operator === '!') {
    const operand = evaluate(checker, node.argument, props, seen);
    return operand && { value: !operand.value };
  }
  if (node.type === 'LogicalExpression') {
    const left = evaluate(checker, node.left, props, seen);
    if (node.operator === '&&') return left && (left.value ? evaluate(checker, node.right, props, seen) : left);
    if (node.operator === '||') return left && (left.value ? left : evaluate(checker, node.right, props, seen));
    if (node.operator === '??') return left && (left.value != null ? left : evaluate(checker, node.right, props, seen));
    return UNKNOWN;
  }
  if (node.type === 'BinaryExpression') {
    const op = node.operator;
    if (!['===', '!==', '==', '!='].includes(op)) return UNKNOWN;
    const left = evaluate(checker, node.left, props, seen);
    const right = left && evaluate(checker, node.right, props, seen);
    if (!right) return UNKNOWN;
    const same = op === '===' || op === '!==' ? left.value === right.value : left.value == right.value;
    return { value: op === '===' || op === '==' ? same : !same };
  }
  return UNKNOWN;
}

/** The props a component call site fixes: literal or known attributes, destructuring defaults when no spread could set them. */
function callProps(checker, element, fn, props) {
  let parameter = fn.params?.[0];
  if (parameter?.type === 'AssignmentPattern') parameter = parameter.left;
  if (!parameter || parameter.type !== 'ObjectPattern') return new Map();
  const attributes = (element.type === 'JSXElement' ? element.openingElement : element).attributes;
  const given = new Map();
  let spread = false;
  for (const attribute of attributes) {
    if (attribute.type === 'JSXSpreadAttribute') { spread = true; given.clear(); continue; }
    const init = attribute.value;
    given.set(
      jsxAttrName(attribute),
      !init
        ? { value: true }
        : isStringLiteral(init)
          ? { value: init.value }
          : init.type === 'JSXExpressionContainer'
            ? evaluate(checker, init.expression, props)
            : UNKNOWN,
    );
  }
  const fixed = new Map();
  for (const prop of parameter.properties) {
    if (prop.type === 'RestElement') continue;
    const name = propKeyName(prop.key, prop.computed);
    if (!name || name === 'children') continue;
    const target = prop.value.type === 'AssignmentPattern' ? prop.value.left : prop.value;
    const defaultInit = prop.value.type === 'AssignmentPattern' ? prop.value.right : null;
    if (target.type !== 'Identifier') continue;
    const sym = checker.getSymbolAtLocation(target);
    if (!sym) continue;
    const value = given.has(name)
      ? given.get(name)
      : spread
        ? UNKNOWN
        : defaultInit
          ? evaluate(checker, defaultInit, new Map())
          : { value: undefined };
    if (value) fixed.set(sym, value);
  }
  return fixed;
}

/** Content the runtime lifts into the top layer: every `<dialog>` and `<popover>`. */
function topLayer(node) {
  if (node.type !== 'JSXElement') return false;
  const tag = jsxTagNameText(tagName(node));
  return tag === 'dialog' || tag === 'popover';
}

const terminates = statement =>
  statement.type === 'ReturnStatement' ||
  statement.type === 'ThrowStatement' ||
  (statement.type === 'BlockStatement' && statement.body.length > 0 && terminates(statement.body.at(-1)));

/**
 * Every row callback and the components it renders, each walked once per set of props its call
 * sites fix. `visitRow(node, props)` sees each node a row can build; branches decided by those
 * props and top-layer content are skipped. Calls with props nobody fixes walk everything.
 * `visitRow` also gets the last element of the app's own files (`isOwn`) on the way to the node.
 */
function walkRows(files, checker, isOwn, visitRow) {
  const callbacks = rowCallbacks(files, checker);
  const walked = new Map(), queue = [], ids = new Map();
  const ownNodes = new Set(files.filter(isOwn));
  const own = node => {
    while (node.parent) node = node.parent;
    return ownNodes.has(node);
  };
  const enqueue = (fn, props, site) => {
    const id = binding => ids.get(binding) ?? ids.set(binding, ids.size).get(binding);
    const key = [...props].map(([binding, { value }]) => `${id(binding)}=${JSON.stringify(value) ?? 'undefined'}`).join(',');
    const keys = walked.get(fn) ?? walked.set(fn, new Set()).get(fn);
    if (keys.has(key)) return;
    keys.add(key);
    queue.push([fn, props, site]);
  };
  const walk = (node, props, row, site) => {
    if (!node || topLayer(node)) return;
    if (isFunctionLike(node)) return walk(node.body, props, callbacks.has(node), site);
    if (node.type === 'JSXElement' && own(node)) site = node;
    if (row) visitRow(node, props, own(node) ? undefined : site);
    if (node.type === 'JSXElement' && /^[A-Z]/.test(jsxTagNameText(tagName(node)))) {
      const fn = component(checker, tagName(node));
      if (fn?.body) enqueue(fn, callProps(checker, node, fn, props), site);
    }
    const known = condition => evaluate(checker, condition, props);
    if (node.type === 'ConditionalExpression') {
      const test = known(node.test);
      walk(node.test, props, row, site);
      if (!test || test.value) walk(node.consequent, props, row, site);
      if (!test || !test.value) walk(node.alternate, props, row, site);
      return;
    }
    if (node.type === 'LogicalExpression' && (node.operator === '&&' || node.operator === '||')) {
      const left = known(node.left);
      walk(node.left, props, row, site);
      if (!left || Boolean(left.value) === (node.operator === '&&')) walk(node.right, props, row, site);
      return;
    }
    if (node.type === 'IfStatement') {
      const test = known(node.test);
      walk(node.test, props, row, site);
      if (!test || test.value) walk(node.consequent, props, row, site);
      if (node.alternate && (!test || !test.value)) walk(node.alternate, props, row, site);
      return;
    }
    if (node.type === 'BlockStatement' || node.type === 'Program') {
      for (const statement of node.body) {
        walk(statement, props, row, site);
        // `if (decided) return …`: what follows never runs.
        if (statement.type === 'IfStatement' && terminates(statement.consequent) && known(statement.test)?.value) return;
      }
      return;
    }
    forEachChild(node, child => { walk(child, props, row, site); });
  };
  // A callback inside a component is walked with the props that component is called with; one in
  // a component no row reaches, or in no component, starts with every prop unknown.
  const components = new Set();
  for (const file of files) {
    const visit = node => {
      if (node.type === 'JSXElement' && /^[A-Z]/.test(jsxTagNameText(tagName(node)))) {
        const fn = component(checker, tagName(node));
        if (fn) components.add(fn);
      }
      forEachChild(node, visit);
    };
    visit(file);
  }
  const within = (fn, set) => {
    for (let up = fn.parent; up; up = up.parent) if (set.has(up)) return true;
    return false;
  };
  const drain = () => {
    while (queue.length) {
      const [fn, props, site] = queue.pop();
      walk(fn.body, props, true, site);
    }
  };
  for (const callback of callbacks) if (!within(callback, components)) enqueue(callback, new Map());
  drain();
  for (const callback of callbacks) if (!walked.has(callback) && !within(callback, walked)) enqueue(callback, new Map());
  drain();
}

const composites = rule => !rule.when?.state && (
  // Fully transparent draws nothing, so only a partial opacity composites.
  ((rule.style?.opacity ?? 1) > 0 && (rule.style?.opacity ?? 1) < 1) ||
  Boolean(rule.style?.glass && rule.style.glass !== 'none') ||
  Boolean(rule.backdrop && (rule.backdrop.blur > 0 || (rule.backdrop.saturation ?? 1) !== 1)));

/** PNG and JPEG pixel size from the file header. */
function dimensions(bytes) {
  if (bytes.length > 24 && bytes.readUInt32BE(0) === 0x89504e47) return [bytes.readUInt32BE(16), bytes.readUInt32BE(20)];
  if (bytes[0] !== 0xff || bytes[1] !== 0xd8) return undefined;
  for (let i = 2; i + 9 < bytes.length;) {
    if (bytes[i] !== 0xff) return undefined;
    const marker = bytes[i + 1];
    if (marker >= 0xc0 && marker <= 0xcf && ![0xc4, 0xc8, 0xcc].includes(marker)) return [bytes.readUInt16BE(i + 7), bytes.readUInt16BE(i + 5)];
    i += 2 + bytes.readUInt16BE(i + 2);
  }
  return undefined;
}

// The name a function is declared or bound to.
const declaredName = fn =>
  (fn.type === 'FunctionDeclaration' || fn.type === 'FunctionExpression') && fn.id
    ? fn.id.name
    : fn.parent?.type === 'VariableDeclarator' && fn.parent.init === fn && fn.parent.id.type === 'Identifier'
      ? fn.parent.id.name
      : '';
const timerCall = call => {
  const callee = call.callee;
  const name = callee.type === 'Identifier'
    ? callee.name
    : callee.type === 'MemberExpression' && !callee.computed && callee.object.type === 'Identifier' && callee.object.name === 'globalThis' && callee.property.type === 'Identifier'
      ? callee.property.name
      : '';
  return name === 'setTimeout' || name === 'setInterval' ? name : '';
};

/** `setTimeout`/`setInterval` called straight from a component's or hook's body, which every render runs again. */
function renderTimers(files) {
  const warnings = [];
  for (const file of files) {
    const visit = node => {
      const name = node.type === 'CallExpression' && timerCall(node);
      if (name) {
        let owner = node.parent;
        while (owner && owner.type !== 'Program' && !isFunctionLike(owner)) owner = owner.parent;
        const own = owner && isFunctionLike(owner) ? declaredName(owner) : '';
        if (/^[A-Z]/.test(own) || /^use[A-Z0-9]/.test(own))
          warnings.push(`${at(file, node)}: VIEW_PERF: ${name} in ${own}'s render body starts another timer on every render; use useTimer/useEvery, or start it from a handler or onContext`);
      }
      forEachChild(node, visit);
    };
    visit(file);
  }
  return warnings;
}

const rootOf = node => {
  while (node.parent) node = node.parent;
  return node;
};

/** Whether an element of a package asks for glass of its own: a glass variant, a tint or an id to morph by. */
function packagedGlass(node, checker, isOwn) {
  const opening = node.openingElement;
  if (!/^[A-Z]/.test(jsxTagNameText(opening.name))) return false;
  const from = checker.resolveSymbol(opening.name)?.file;
  return from !== undefined && !isOwn(from) && opening.attributes.some(attr => attr.type === 'JSXAttribute' && attr.value &&
    (['glassTint', 'glassId'].includes(jsxAttrName(attr)) || (jsxAttrName(attr) === 'variant' &&
      stringValue(attr.value.type === 'JSXExpressionContainer' ? attr.value.expression : attr.value)?.startsWith('glass'))));
}

const mib = bytes => `${(bytes / 1048576).toFixed(1)} MiB`;

/**
 * Patterns that build but cost every frame, as `file:line:col: VIEW_PERF: …`: literal row sets above
 * `literalRows` outside `<list>`, opacity or backdrop layers repeated per row, and bundled images
 * too large to load or larger than any screen paints them.
 */
export async function perfWarnings(root, files, checker, rulesByName, trackedFiles = null) {
  const warnings = [], perRow = new Set(), glassRows = new Map();
  const isOwn = file => authored(root, file.fileName);
  walkRows(files, checker, isOwn, (node, props, site) => {
    if (node.type === 'JSXElement' && !site) {
      if (packagedGlass(node, checker, isOwn)) glassRows.set(at(node), `${at(node)}: VIEW_PERF: <${jsxTagNameText(tagName(node))}> draws glass for every row; use a solid variant in rows, or put one glass bar over the list`);
    }
    if (node.type !== 'JSXAttribute' || !node.value) return;
    const name = jsxAttrName(node);
    const rawExpr = node.value.type === 'JSXExpressionContainer' ? node.value.expression : node.value;
    if (!rawExpr || rawExpr.type === 'JSXEmptyExpression') return;
    if (name === 'className') {
      for (const piece of classPieces(checker, rawExpr, condition => evaluate(checker, condition, props))) {
        for (const cls of piece.text.split(/\s+/).filter(Boolean)) {
          if ((rulesByName.get(cls) ?? []).some(composites)) {
            // Inside a package the app can only change the element that chose it, and only if it did.
            if (site && !piece.maybe) perRow.add(`${at(site)}: VIEW_PERF: <${jsxTagNameText(tagName(site))}> draws ${cls} for every row; choose a variant without it, or draw it once around the list`);
            if (site || !isOwn(rootOf(node))) continue;
            perRow.add(`${at(piece.node)}: VIEW_PERF: ${cls} composites a layer for every row; apply it once to the container, or use a translucent color`);
          }
        }
      }
    }
    if (name === 'style' && rawExpr.type === 'ObjectExpression') {
      for (const prop of rawExpr.properties) {
        if (prop.type === 'Property' && !prop.computed && propKeyName(prop.key) === 'opacity' &&
            isNumericLiteral(prop.value) && prop.value.value > 0 && prop.value.value < 1) {
          perRow.add(`${at(prop)}: VIEW_PERF: opacity composites a layer for every row; apply it once to the container, or use a translucent color`);
        }
        if (prop.type === 'Property' && !prop.computed && ['glass', 'glassTint'].includes(propKeyName(prop.key))) {
          const v = stringValue(prop.value);
          if (v && v !== 'none') {
            perRow.add(`${at(prop)}: VIEW_PERF: glass composites a backdrop layer for every row; apply it once to the container, or use a translucent color`);
          }
        }
      }
    }
  });
  // A package that picks its class at run time says nothing above.
  for (const [where, warning] of glassRows) if (![...perRow].some(line => line.startsWith(`${where}: `))) perRow.add(warning);
  const images = [];
  for (const file of files) {
    const visit = node => {
      if (node.type === 'CallExpression' && (mapper(node) || arrayFrom(node))) {
        const callback = unwrapExpression(node.arguments[arrayFrom(node) ? 1 : 0]);
        const count = mapper(node) ? staticLength(checker, node.callee.object) : staticLength(checker, node);
        if (isFunctionLike(callback) && yieldsJsx(callback) && count > literalRows) {
          warnings.push(`${at(node)}: VIEW_PERF: ${count} rows built at once; above ${literalRows} use <List> so only rows near the viewport exist`);
        }
      }
      if (node.type === 'JSXAttribute' && node.value && jsxAttrName(node) === 'src' && jsxTagNameText(node.parent.name) === 'image') {
        const rawExpr = node.value.type === 'JSXExpressionContainer' ? node.value.expression : node.value;
        if (rawExpr && rawExpr.type !== 'JSXEmptyExpression') {
          for (const literal of stringLiterals(checker, rawExpr)) images.push(literal);
        }
      }
      forEachChild(node, visit);
    };
    visit(file);
  }
  warnings.push(...perRow, ...renderTimers(files), ...glassLayerWarnings(files.filter(isOwn), checker, rulesByName));
  for (const literal of images) {
    const src = stringValue(literal);
    if (!src || /^[a-z][a-z0-9+.-]*:/i.test(src) || src.startsWith('/')) continue;
    const path = resolve(root, src), rel = relative(root, path);
    if (rel.startsWith('..') || isAbsolute(rel)) continue;
    trackedFiles?.add(path);
    const size = await stat(path).then(info => info.size, () => undefined);
    if (size === undefined) continue;
    if (size > limits.imageBytes) {
      warnings.push(`${at(literal)}: VIEW_PERF: ${src} is ${mib(size)}; images above ${mib(limits.imageBytes)} fail to load`);
      continue;
    }
    const pixels = dimensions(await readFile(path));
    if (pixels && Math.max(...pixels) > imageSide) {
      warnings.push(`${at(literal)}: VIEW_PERF: ${src} is ${pixels[0]}×${pixels[1]}; every load decodes it, so ship it at most ${imageSide} px on its long side`);
    }
  }
  return warnings;
}
