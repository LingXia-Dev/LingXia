import {
  at,
  forEachChild,
  isBooleanLiteral,
  isFunctionLike,
  isNullLiteral,
  isNumericLiteral,
  isStringLike,
  isTypeNode,
  jsxAttrName,
  jsxTagNameText,
  nodeText,
  propKeyName,
  stringValue,
  unwrapExpression,
} from './source.mjs';

// Follow lexical bindings, never identifier spelling: nested components may
// reuse a name for an unrelated value. This analysis does not execute app code.
/** The string literals an expression can evaluate to, through const bindings and object maps. */
export function stringLiterals(checker, node) {
  return trace(checker, node, false).pieces.map(piece => piece.node);
}

/** The class text an expression can evaluate to: `stringLiterals`, plus template pieces and the
 * arguments of `cx` from `@lingxia/view`. Each piece is `{ text, node }`. `known(node)` may name a
 * condition's or map key's value (`{ value }`) so only the branch or key it selects is followed;
 * a piece that is one of several left open has `maybe`. */
export function classPieces(checker, node, known = () => undefined) {
  return trace(checker, node, true, known).pieces;
}

/** `classPieces`, plus `untraced`: each sub-expression whose value the build cannot follow to
 * literals, as `{ node, reason }`. With `calls` (`callIndex`), parameters are followed to the
 * arguments of every call and element that uses their function. Tracing never throws. */
export function traceClasses(checker, node, known = () => undefined, calls) {
  return trace(checker, node, true, known, calls);
}

const NO_KNOWN = () => undefined;
const MAX_COMBINATIONS = 64;
// Array methods whose callback's first parameter is an element of the array.
const ELEMENT_CALLBACKS = new Set(['map', 'forEach', 'filter', 'flatMap', 'find', 'findLast', 'some', 'every']);
// Array methods whose result holds only the array's own elements.
const SAME_ELEMENTS = new Set(['filter', 'slice', 'sort', 'reverse', 'toSorted', 'toReversed', 'concat', 'flat']);

const literalPieceText = node => isNumericLiteral(node) ? String(node.value) : stringValue(node);

function trace(checker, root, classes, known = NO_KNOWN, calls) {
  const pieces = [], untraced = [];
  const miss = (node, reason, built = false) => untraced.push({ node, reason, built });
  const flow = calls?.flow ?? new Flow(checker, calls);
  let open = 0;
  const add = (text, node) => pieces.push({ text, node, ...(open && { maybe: true }) });
  const either = follow => { open++; try { follow(); } finally { open--; } };
  const visit = (node, seen, k) => {
    if (!node || node.type === 'JSXEmptyExpression') return;
    // A value met again on its own path adds nothing new: a component forwarding to itself.
    if (seen.has(node)) return;
    seen = new Set(seen).add(node);
    const next = (child, nextKnown = k) => visit(child, seen, nextKnown);
    const elsewhere = child => visit(child, seen, NO_KNOWN);
    // `cx` and a template take numbers as class text.
    if (isStringLike(node) || isNumericLiteral(node)) {
      add(literalPieceText(node), node);
      return;
    }
    if (
      node.type === 'ParenthesizedExpression' ||
      node.type === 'TSAsExpression' ||
      node.type === 'TSSatisfiesExpression' ||
      node.type === 'TSNonNullExpression' ||
      node.type === 'TSTypeAssertion' ||
      node.type === 'TSInstantiationExpression' ||
      node.type === 'ChainExpression'
    ) {
      return next(node.expression);
    }
    if (empty(checker, node)) return;
    if (node.type === 'ConditionalExpression') {
      const test = k(node.test);
      if (test) return next(test.value ? node.consequent : node.alternate);
      return either(() => { next(node.consequent); next(node.alternate); });
    }
    if (node.type === 'LogicalExpression') {
      const left = k(node.left);
      const op = node.operator;
      if (op === '&&') return left ? (left.value ? next(node.right) : undefined) : either(() => next(node.right));
      if (left && op === '||') return next(left.value ? node.left : node.right);
      if (op === '||' || op === '??') {
        return either(() => { next(node.left); next(node.right); });
      }
    }
    if (node.type === 'BinaryExpression') {
      return miss(node, `${quote(node)} is computed with \`${node.operator}\` at run time`, true);
    }
    if (
      node.type === 'Identifier' ||
      node.type === 'MemberExpression' ||
      (node.type === 'CallExpression' && !isCx(checker, node.callee))
    ) {
      if (!classes && node.type === 'CallExpression') return;
      const found = flow.values(node, k);
      if (found.why) return miss(found.at ?? node, found.why, found.built);
      const follow = () => { for (const value of found.values) (value.crossed ? elsewhere : next)(value.node); };
      if (found.values.length > 1) either(follow);
      else follow();
      return;
    }
    if (!classes) return;
    if (node.type === 'TemplateLiteral') return template(node, k);
    if (node.type === 'CallExpression') {
      for (const argument of node.arguments) {
        if (argument.type === 'SpreadElement') cx(argument.argument, seen, k);
        else cx(argument, seen, k);
      }
      return;
    }
    if (node.type === 'ObjectExpression' || node.type === 'ArrayExpression') {
      return miss(node, `${quote(node)} is ${node.type === 'ArrayExpression' ? 'an array' : 'an object'}, not class text`);
    }
    if (node.type === 'JSXOpeningElement') {
      return miss(node, `${quote(node)} is a props object, not class text`);
    }
    return miss(node, `${quote(node)} is ${describe(node)}, which the build does not follow`);
  };

  // `cx` arguments: class text, arrays of it, and `{ 'class names': condition }` maps, also by name.
  const cx = (node, seen, k) => {
    node = unwrap(node);
    if (!node || node.type === 'JSXEmptyExpression' || empty(checker, node)) return;
    if (node.type === 'ArrayExpression') {
      for (const element of node.elements) {
        if (!element) continue;
        if (element.type === 'SpreadElement') cx(element.argument, seen, k);
        else cx(element, seen, k);
      }
      return;
    }
    if (node.type === 'ObjectExpression') {
      for (const property of node.properties) {
        if (property.type === 'SpreadElement') {
          cx(property.argument, seen, k);
          continue;
        }
        if (property.type !== 'Property' || property.method || property.kind !== 'init') {
          miss(property, `${quote(property)} in a cx map is ${describe(property)}, which the build does not follow`);
          continue;
        }
        const on = !property.shorthand ? k(property.value) : undefined;
        if (on && !on.value) continue;
        if (!property.computed) {
          const keyText = propKeyName(property.key, false);
          if (keyText !== undefined) on ? add(keyText, property.key) : either(() => add(keyText, property.key));
          else miss(property, `${quote(property)} in a cx map is ${describe(property)}, which the build does not follow`);
        } else {
          visit(property.key, seen, k);
        }
      }
      return;
    }
    if (node.type === 'ConditionalExpression') {
      const test = k(node.test);
      if (test) return cx(test.value ? node.consequent : node.alternate, seen, k);
      return either(() => { cx(node.consequent, seen, k); cx(node.alternate, seen, k); });
    }
    if (node.type === 'LogicalExpression') {
      const left = k(node.left);
      if (node.operator === '&&') return left ? (left.value ? cx(node.right, seen, k) : undefined) : either(() => cx(node.right, seen, k));
      if (left && node.operator === '||') return cx(left.value ? node.left : node.right, seen, k);
      return either(() => { cx(node.left, seen, k); cx(node.right, seen, k); });
    }
    if (node.type === 'Identifier' || node.type === 'MemberExpression') {
      // A map or array bound elsewhere is still a cx argument; plain class text goes through `visit`.
      const found = flow.values(node, k);
      if (!found.why && found.values.every(({ node: value }) => isLiteralContainer(unwrap(value)))) {
        for (const value of found.values) cx(value.node, seen, value.crossed ? NO_KNOWN : k);
        return;
      }
    }
    visit(node, seen, k);
  };

  // A template whose holes join words expands to every combination when each hole is a known set.
  const template = (node, k) => {
    const parts = node.quasis;
    const partText = part => part.value.cooked ?? part.value.raw;
    const joins = node.expressions.map((_, index) => {
      const before = partText(parts[index]), after = partText(parts[index + 1]);
      const last = index === node.expressions.length - 1;
      return (before && !/\s$/.test(before)) || (!before && index > 0) || (after && !/^\s/.test(after)) || (!after && !last);
    });
    if (joins.some(Boolean)) {
      // Only holes that join words need their values; a hole between words is traced on its own.
      const sets = node.expressions.map((expression, index) => joins[index] ? texts(checker, expression, k, calls) : [' ']);
      const count = sets.reduce((product, set) => product * (set ? set.length : Infinity), 1);
      if (sets.every(Boolean) && count <= MAX_COMBINATIONS) {
        let combos = [partText(parts[0])];
        node.expressions.forEach((_, index) => {
          const suffix = partText(parts[index + 1]);
          combos = combos.flatMap(prefix => sets[index].map(text => prefix + text + suffix));
        });
        const texts = [...new Set(combos)];
        const follow = () => { for (const text of texts) add(text, node); };
        if (texts.length > 1) either(follow);
        else follow();
        node.expressions.forEach((expression, index) => { if (!joins[index]) visit(expression, new Set([node]), k); });
        return;
      }
      node.expressions.forEach((expression, index) => {
        if (!joins[index]) return;
        miss(expression, sets[index] && count > MAX_COMBINATIONS
          ? `${quote(node)} expands to ${count} class names (limit ${MAX_COMBINATIONS})`
          : `${quote(expression)} is joined into a class name at run time${sets[index] ? '' : ', and its values are not known to the build'}`, true);
      });
    }
    for (const [index, part] of parts.entries()) {
      const raw = partText(part);
      const words = raw.split(/(\s+)/);
      if (index > 0 && !/^\s/.test(raw)) words[0] = '';
      if (index < parts.length - 1 && !/\s$/.test(raw)) words[words.length - 1] = '';
      add(words.join(''), part);
    }
    node.expressions.forEach((expression, index) => { if (!joins[index]) visit(expression, new Set([node]), k); });
  };

  try {
    visit(root, new Set(), known);
  } catch (error) {
    // Whatever the tracer cannot follow is reported, never a build error.
    miss(root, `the class tracer failed on ${quote(root)}: ${error?.message ?? error}`);
  }
  return { pieces, untraced };
}

/** The texts a template hole can be: strings and numbers, or undefined when any value is unknown. */
function texts(checker, node, known, calls) {
  const out = new Set();
  const flow = calls?.flow ?? new Flow(checker, calls);
  const walk = (node, seen, k) => {
    node = unwrap(node);
    if (!node || seen.has(node)) return true;
    seen = new Set(seen).add(node);
    if (isStringLike(node) || isNumericLiteral(node)) {
      out.add(literalPieceText(node));
      return true;
    }
    if (node.type === 'ConditionalExpression') {
      const test = k(node.test);
      if (test) return walk(test.value ? node.consequent : node.alternate, seen, k);
      return walk(node.consequent, seen, k) && walk(node.alternate, seen, k);
    }
    if (node.type === 'Identifier' || node.type === 'MemberExpression' || node.type === 'CallExpression') {
      const found = flow.values(node, k);
      return !found.why && found.values.every(value => walk(value.node, seen, value.crossed ? NO_KNOWN : k));
    }
    return false;
  };
  return walk(node, new Set(), known) ? [...out] : undefined;
}

const isLiteralContainer = node => Boolean(node && (node.type === 'ObjectExpression' || node.type === 'ArrayExpression'));

function unwrap(node) {
  node = unwrapExpression(node);
  while (node && node.type === 'ChainExpression') node = unwrapExpression(node.expression);
  return node;
}

/** `undefined`, `null` and `false`: no class at all. */
function empty(checker, node) {
  if (!node || node.type === 'JSXEmptyExpression') return true;
  if (isNullLiteral(node) || (isBooleanLiteral(node) && node.value === false)) return true;
  if (node.type === 'UnaryExpression' && node.operator === 'void') return true;
  if (node.type !== 'Identifier' || node.name !== 'undefined') return false;
  const symbol = checker.getSymbolAtLocation(node);
  dependOn(symbol);
  return !symbol || symbol.declare;
}

/**
 * Where values flow from: a binding to what initializes it, a parameter to the arguments of each
 * call or element that uses its function, a member read to the members of the written objects it
 * reads, a call to its function's returns. Each answer is `{ values: [{ node, crossed }] }` or
 * `{ why, at }`; `crossed` marks a value from another function, where the reader's conditions mean nothing.
 */
class Flow {
  constructor(checker, calls) {
    this.checker = checker;
    this.calls = calls;
    // A parameter's values are the same for every read; one met again while being worked out
    // (a part forwarding to itself) answers nothing new, and what depended on it is not kept.
    this.known = new Map();
    this.active = new Set();
    this.cyclic = false;
  }

  values(node, known, seen = new Set()) {
    node = unwrap(node);
    if (!node || seen.has(node)) return { values: [] };
    seen = new Set(seen).add(node);
    const { checker } = this;
    if (node.type === 'Identifier') {
      if (empty(checker, node)) return { values: [] };
      const symbol = valueSymbol(checker, node);
      if (!symbol) return { why: bindingReason(node, undefined) };
      if (symbol.kind === 'variable') {
        if (symbol.varKind !== 'const') return { why: `${quote(node)} is a \`${symbol.varKind}\` binding, which can be reassigned` };
        if (symbol.initializer) return { values: [{ node: symbol.initializer }] };
        if (symbol.typeAnnotation?.type === 'TSLiteralType' && (isStringLike(symbol.typeAnnotation.literal) || isNumericLiteral(symbol.typeAnnotation.literal))) {
          return { values: [{ node: symbol.typeAnnotation.literal }] };
        }
        return { why: `${quote(node)} is declared without a value` };
      }
      if (symbol.kind === 'parameter') return this.parameter(symbol, [], node);
      if (symbol.kind === 'binding') return this.binding(symbol, node);
      return { why: bindingReason(node, symbol) };
    }
    if (node.type === 'MemberExpression') {
      const keys = memberKeys(node, known);
      const owners = this.objects(node.object, known, seen);
      if (owners.array) return { why: `${quote(node)} is an array element, which the build does not follow` };
      if (owners.why) return { why: owners.why, at: owners.at ?? node.object, built: owners.built };
      if (keys !== BY_KEY) return this.members(owners.values, keys, node, seen);
      // A computed key may read any member, so every one is checked: all of a map of class text,
      // or all of a map of maps that is indexed again.
      const all = this.members(owners.values, undefined, node, seen);
      const indexed = node.parent?.type === 'MemberExpression' && node.parent.object === node;
      if (!all.why && (indexed || all.values.every(({ node: value }) => isStringLike(value) || isNumericLiteral(value)))) return all;
      // Otherwise the members its values name, or failing those, the members its type allows.
      const named = texts(checker, node.property, known, this.calls);
      return this.members(owners.values, named?.length ? named : typeKeys(checker, node.property), node, seen);
    }
    if (node.type === 'CallExpression') {
      const fn = localFunction(checker, node.callee);
      if (!fn) return { why: `${quote(node)} is the result of a call the build does not follow` };
      if (!fn.body) return { why: `${quote(node)} calls a function declared without a body` };
      return { values: returnExpressions(fn).map(value => ({ node: value, crossed: true })) };
    }
    return { values: [{ node }] };
  }

  /** The written objects (object literals, an element's attributes) `node` can be. */
  objects(node, known, seen = new Set()) {
    node = unwrap(node);
    if (!node || seen.has(node)) return { values: [] };
    const outer = seen;
    seen = new Set(seen).add(node);
    if (node.type === 'ObjectExpression' || node.type === 'JSXOpeningElement') return { values: [{ node }] };
    if (node.type === 'ArrayExpression') return { why: `${quote(node)} is an array, not an object the build can read`, at: node, array: true };
    if (empty(this.checker, node)) return { values: [] };
    if (node.type === 'ConditionalExpression') {
      const test = known(node.test);
      if (test) return this.objects(test.value ? node.consequent : node.alternate, known, seen);
      return merge([this.objects(node.consequent, known, seen), this.objects(node.alternate, known, seen)]);
    }
    if (node.type === 'LogicalExpression' && node.operator === '&&') return this.objects(node.right, known, seen);
    if (node.type === 'LogicalExpression' && (node.operator === '||' || node.operator === '??')) {
      return merge([this.objects(node.left, known, seen), this.objects(node.right, known, seen)]);
    }
    if (node.type === 'Identifier' || node.type === 'MemberExpression' || node.type === 'CallExpression') {
      const found = this.values(node, known, outer);
      if (found.why) return found;
      if (found.values.length === 1 && found.values[0].node === node) return { why: `${quote(node)} is not an object the build can read`, at: node };
      return merge(found.values.map(value => this.objects(value.node, value.crossed ? NO_KNOWN : known, seen)));
    }
    return { why: `${quote(node)} is ${describe(node)}, not an object the build can read`, at: node };
  }

  /** The elements an array expression can hold. */
  elements(node, seen = new Set()) {
    node = unwrap(node);
    if (!node || seen.has(node)) return { values: [] };
    const outer = seen;
    seen = new Set(seen).add(node);
    if (node.type === 'ArrayExpression') {
      return merge(
        node.elements
          .filter(Boolean)
          .map(element => element.type === 'SpreadElement' ? this.elements(element.argument, seen) : { values: [{ node: element }] }),
      );
    }
    if (node.type === 'CallExpression' && node.callee.type === 'MemberExpression' && !node.callee.computed && SAME_ELEMENTS.has(node.callee.property.name)) {
      const own = this.elements(node.callee.object, seen);
      if (node.callee.property.name !== 'concat') return own;
      return merge([own, ...node.arguments.map(argument => this.elements(argument.type === 'SpreadElement' ? argument.argument : argument, seen))]);
    }
    if (node.type === 'Identifier' || node.type === 'MemberExpression') {
      const found = this.values(node, NO_KNOWN, outer);
      if (found.why) return found;
      if (found.values.length === 1 && found.values[0].node === node) return { why: `${quote(node)} is not an array the build can read`, at: node };
      return merge(found.values.map(value => this.elements(value.node, seen)));
    }
    return { why: `${quote(node)} is not an array the build can read`, at: node };
  }

  /** The `index`th element of the arrays `node` can be. */
  item(node, index, seen = new Set()) {
    node = unwrap(node);
    if (!node || seen.has(node)) return { values: [] };
    const outer = seen;
    seen = new Set(seen).add(node);
    if (node.type === 'ArrayExpression') {
      if (node.elements.slice(0, index + 1).some(el => el?.type === 'SpreadElement')) {
        return { why: `${quote(node)} spreads before element ${index}`, at: node };
      }
      return { values: node.elements[index] ? [{ node: node.elements[index] }] : [] };
    }
    if (node.type === 'Identifier' || node.type === 'MemberExpression' || node.type === 'CallExpression') {
      const found = this.values(node, NO_KNOWN, outer);
      if (found.why) return found;
      if (found.values.length === 1 && found.values[0].node === node) return { why: `${quote(node)} is not an array the build can read`, at: node };
      return merge(found.values.map(value => this.item(value.node, index, seen)));
    }
    return { why: `${quote(node)} is not an array the build can read`, at: node };
  }

  members(owners, keys, at, seen) {
    const out = [];
    for (const { node: owner, crossed } of owners) {
      const found = this.member(owner, keys, seen);
      if (found.why) return { why: found.why, at, built: found.built };
      out.push(...found.values.map(value => ({ node: value.node, crossed: crossed || value.crossed })));
    }
    return { values: out };
  }

  /** The values `owner` writes for `keys` (undefined: any key); an absent member is no value. */
  member(owner, keys, seen) {
    const out = [];
    const take = key => keys === undefined || keys.includes(key);
    const found = new Set();
    const properties = owner.type === 'JSXOpeningElement' ? owner.attributes : owner.properties;
    for (const property of [...properties].reverse()) {
      if (property.type === 'SpreadElement' || property.type === 'JSXSpreadAttribute') {
        const expr = property.argument;
        // A spread may write any key: its own members join the earlier ones.
        const inner = this.objects(expr, NO_KNOWN, seen);
        if (inner.why) {
          // As on an element, an unread spread writes only the keys its type declares, not an index signature's.
          if (keys && !declares(this.checker, expr, keys)) continue;
          return { why: inner.why, built: inner.built };
        }
        const values = this.members(inner.values, keys, property, seen);
        if (values.why) return values;
        out.push(...values.values);
        continue;
      }
      if (property.type === 'JSXAttribute') {
        const name = jsxAttrName(property);
        if (!take(name) || found.has(name)) continue;
        found.add(name);
        const value = property.value;
        if (value?.type === 'JSXExpressionContainer') {
          if (value.expression.type !== 'JSXEmptyExpression') out.push({ node: value.expression });
        } else if (value) {
          out.push({ node: value });
        }
        continue;
      }
      if (property.type === 'Property') {
        if (property.method || property.kind !== 'init') {
          const name = propKeyName(property.key, property.computed);
          if (name !== undefined && !take(name)) continue;
          return { why: `${quote(property)} is ${describe(property)}, whose value the build does not follow` };
        }
        const name = propKeyName(property.key, property.computed);
        if (name === undefined) {
          if (property.computed) return { why: `${quote(property.key)} names a member only at run time` };
          continue;
        }
        if (!take(name) || found.has(name)) continue;
        found.add(name);
        out.push({ node: property.value });
        continue;
      }
      return { why: `${quote(property)} is ${describe(property)}, whose value the build does not follow` };
    }
    return { values: out };
  }

  /** A parameter's values at `path`: the matching argument of every use of its function. */
  parameter(paramSymbol, path, at) {
    const key = `${paramSymbol.node.start}:${paramSymbol.file.fileName}\0${JSON.stringify(path)}`;
    const kept = this.known.get(key);
    if (kept) return replay(kept.reads), kept.result;
    if (this.active.has(key)) {
      this.cyclic = true;
      return { values: [] };
    }
    const outer = this.cyclic;
    this.active.add(key);
    this.cyclic = false;
    const [result, reads] = reading(() => this.arguments(paramSymbol, path, at));
    this.active.delete(key);
    if (!this.cyclic && !result.why) this.known.set(key, { result, reads });
    this.cyclic ||= outer;
    return result;
  }

  arguments(paramSymbol, path, at) {
    const fn = paramSymbol.fn;
    const index = paramSymbol.paramIndex;
    const rawParam = fn.params[index];
    const defaultInit = rawParam?.type === 'AssignmentPattern' ? rawParam.right : paramSymbol.initializer;
    const defaults = defaultInit ? [{ node: defaultInit }] : [];
    const callback = elementCallback(fn);
    if (callback) {
      if (index !== 0) return { why: `${quote(at)} is the index or array argument of a \`${callback.method}\` callback` };
      const elements = this.elements(callback.array);
      if (elements.why) return { why: `${quote(at)} is an element of ${quote(callback.array)}, which the build cannot read`, at, built: elements.built };
      return this.path(elements.values.map(value => ({ node: value.node, crossed: true })), path, at);
    }
    const uses = this.calls?.uses(fn);
    if (!uses) return { why: `${quote(at)} is a parameter; its value comes from each caller` };
    if (uses.runtime) return { why: `${quote(at)} comes from the page's View, known only at run time`, at, built: true };
    if (uses.escape) return { why: `${quote(at)} is a parameter of a function that is also used as a value (${location(uses.escape)}), so its callers are not known`, at };
    const roots = [...defaults];
    for (const use of uses.sites) {
      if (use.type === 'JSXOpeningElement') {
        if (index === 0) roots.push({ node: use, crossed: true });
        continue;
      }
      const spread = use.arguments.findIndex(arg => arg.type === 'SpreadElement');
      if (spread !== -1 && spread <= index) return { why: `${quote(at)} receives a spread argument at ${location(use)}`, at };
      if (use.arguments[index]) roots.push({ node: use.arguments[index], crossed: true });
    }
    return this.path(roots, path, at);
  }

  /** A destructured binding: its root's values, read along the property path to it. */
  binding(bindingSym, at) {
    const path = [];
    for (const step of bindingSym.steps) {
      if (step.kind === 'restArr') return { why: `${quote(at)} is the rest of an array, which the build does not follow` };
      if (step.kind === 'computedProp') return { why: `${quote(at)} is destructured under a name known only at run time` };
      if (step.kind === 'index') path.push({ index: step.index });
      else if (step.kind === 'prop') path.push(step.key);
      // `restObj` (`const { id, ...rest } = props`) keeps the root object along the current path.
    }
    const defaults = (bindingSym.defaults ?? []).map(d => ({ node: d }));
    const root = bindingSym.root;
    let found;
    if (root?.kind === 'parameter') found = this.parameter(root, path, at);
    else if (root?.kind === 'variable' && root.varKind === 'const' && root.initializer && !root.declare) {
      found = this.path([{ node: root.initializer }], path, at);
    } else {
      return { why: `${quote(at)} is destructured from a value the build does not follow` };
    }
    return found.why ? found : { values: [...found.values, ...defaults] };
  }

  path(roots, path, at) {
    let values = roots;
    for (const key of path) {
      if (typeof key === 'object') {
        const items = merge(values.map(value => {
          const found = this.item(value.node, key.index);
          return found.why ? found : { values: found.values.map(item => ({ ...item, crossed: item.crossed || value.crossed })) };
        }));
        if (items.why) return { why: items.why, at: items.at ?? at, built: items.built };
        values = items.values;
        continue;
      }
      const owners = merge(values.map(value => {
        const found = this.objects(value.node, NO_KNOWN);
        return found.why ? found : { values: found.values.map(owner => ({ ...owner, crossed: owner.crossed || value.crossed })) };
      }));
      if (owners.why) return { why: owners.why, at: owners.at ?? at, built: owners.built };
      const next = this.members(owners.values, [key], at, new Set());
      if (next.why) return next;
      values = next.values;
    }
    return { values };
  }
}

/** Whether `node`'s type declares any of `keys`; an index signature declares none. */
function declares(checker, node, keys) {
  opaque();
  const declared = new Set(checker.declaredPropertyNames(node));
  return keys.some(key => declared.has(key));
}

function merge(results) {
  const failed = results.find(result => result.why);
  return failed ?? { values: results.flatMap(result => result.values) };
}

/** The member names an access reads: a literal key or a known one; `BY_KEY` when the key is computed. */
function memberKeys(node, known) {
  if (!node.computed) return [node.property.name];
  const argument = node.property;
  if (isStringLike(argument)) return [stringValue(argument)];
  const key = known(argument);
  if (key && (typeof key.value === 'string' || typeof key.value === 'number')) return [String(key.value)];
  return BY_KEY;
}
const BY_KEY = Symbol('by key');

/** The literal members a key's type allows; undefined for any member. */
function typeKeys(checker, argument) {
  opaque();
  return checker.literalTypeKeys(argument);
}

/** The array a callback walks, when it is the element callback of an array method. */
function elementCallback(fn) {
  if (!(fn.type === 'ArrowFunctionExpression' || fn.type === 'FunctionExpression')) return undefined;
  let cur = fn;
  while (cur.parent?.type === 'ParenthesizedExpression') cur = cur.parent;
  const call = cur.parent;
  if (call?.type !== 'CallExpression' || call.arguments[0] !== cur || call.callee.type !== 'MemberExpression' || call.callee.computed) {
    return undefined;
  }
  const method = call.callee.property.name;
  return ELEMENT_CALLBACKS.has(method) ? { array: call.callee.object, method } : undefined;
}

/** The function a callee names in this program: a declaration or a const bound to one. */
function localFunction(checker, callee) {
  callee = unwrap(callee);
  if (!callee || (callee.type !== 'Identifier' && callee.type !== 'MemberExpression')) return undefined;
  const sym = valueSymbol(checker, callee);
  if (!sym) return undefined;
  if (sym.kind === 'function' && sym.node?.body) return sym.node;
  if (sym.kind === 'variable' && sym.varKind === 'const' && sym.initializer) {
    const value = unwrap(sym.initializer);
    if (value && (value.type === 'ArrowFunctionExpression' || value.type === 'FunctionExpression')) return value;
  }
  return undefined;
}

function returnExpressions(fn) {
  if (fn.body.type !== 'BlockStatement') return [fn.body];
  const out = [];
  const walk = node => {
    if (node.type === 'ReturnStatement') { if (node.argument) out.push(node.argument); return; }
    if (isFunctionLike(node)) return;
    forEachChild(node, walk);
  };
  forEachChild(fn.body, walk);
  return out;
}

/** The binding an identifier reads: through imports and re-exports. */
function valueSymbol(checker, node) {
  const symbol = checker.resolveSymbol(node, hop => dependOn(hop));
  if (!symbol) opaque();
  dependOn(symbol);
  return symbol;
}

// What a trace read, so a later build can tell whether its answer still holds: the files whose
// declarations it resolved, the names whose uses it searched, and whether it asked for a type.
let reads = null;
const newReads = () => ({ files: new Set(), names: new Set(), opaque: false });
function dependOn(symbol) {
  if (reads && symbol?.file) reads.files.add(symbol.file);
}
function searched(name) { reads?.names.add(name); }
// A type can come from any file, so an answer that asked for one is not kept.
function opaque() { if (reads) reads.opaque = true; }
function replay(kept) {
  if (!reads) return;
  for (const file of kept.files) reads.files.add(file);
  for (const name of kept.names) reads.names.add(name);
  reads.opaque ||= kept.opaque;
}
/** Runs `work`, returning its result and what it read; the outer reader sees the same reads. */
function reading(work) {
  const outer = reads;
  reads = newReads();
  try {
    const result = work();
    return [result, reads];
  } finally {
    const inner = reads;
    reads = outer;
    replay(inner);
  }
}

/**
 * Every use of each function in `files`, found once per build: elements and calls that use it,
 * through imports, re-exports and namespace members; a use as a plain value is an escape, after
 * which its callers are not known. Type positions are not uses.
 */
function callIndex(files, checker) {
  const indexes = files.map(fileIndex);
  const defaultNames = new Set(indexes.flatMap(index => index.defaultNames));
  const references = name => indexes.flatMap(index => index.byName.get(name) ?? []);
  const naming = new Map();
  const cache = new Map();
  const target = fn => {
    const id = fn.type === 'FunctionDeclaration'
      ? fn.id
      : fn.parent?.type === 'VariableDeclarator' && fn.parent.id.type === 'Identifier'
        ? fn.parent.id
        : undefined;
    return id && valueSymbol(checker, id);
  };
  return {
    files: new Set(files),
    filesNaming(name) {
      let found = naming.get(name);
      if (!found) naming.set(name, found = files.filter((_, at) => indexes[at].byName.has(name)));
      return found;
    },
    uses(fn) {
      const kept = cache.get(fn);
      if (kept) return replay(kept.reads), kept.result;
      const [result, reads] = reading(() => this.search(fn));
      cache.set(fn, { result, reads });
      return result;
    },
    search(fn) {
      const symbol = target(fn);
      let result;
      if (!symbol) result = { sites: [], escape: fn };
      // A page's `render` is called by the View runtime with the page's View.
      else if (symbol.name === 'render' && symbol.exported) {
        result = { sites: [], escape: fn, runtime: true };
      } else {
        const names = new Set([symbol.name]), symbols = new Set([symbol]), sites = [], counted = new Set();
        // A default export is imported under any name.
        const byDefault = () => { for (const name of defaultNames) names.add(name); };
        if (symbol.defaultExport) byDefault();
        let escape;
        for (let grew = true; grew;) {
          grew = false;
          for (const name of [...names]) {
            searched(name);
            for (const reference of references(name)) {
              if (counted.has(reference)) continue;
              let resolved;
              try { resolved = valueSymbol(checker, reference); } catch { resolved = undefined; }
              if (!symbols.has(resolved)) continue;
              counted.add(reference);
              const use = classifyUse(reference, checker);
              if (use.alias === 'default' || use.exportDefault) {
                const before = names.size;
                byDefault();
                grew ||= names.size > before;
              } else if (use.alias && !names.has(use.alias)) {
                names.add(use.alias);
                grew = true;
              }
              if (use.member) {
                const alias = valueSymbol(checker, use.member);
                if (alias && !symbols.has(alias)) { symbols.add(alias); grew = true; }
                if (!names.has(use.member.name)) { names.add(use.member.name); grew = true; }
              }
              if (use.site) sites.push(use.site);
              if (use.escape) escape ??= use.escape;
            }
          }
        }
        result = { sites, escape };
      }
      return result;
    },
  };
}

// A parsed file is reused while its text is unchanged, so what syntax alone says about it is kept with it.
const fileIndexes = new WeakMap();
/** A file's identifiers by name, its default-import names, and its className attributes and spreads. */
function fileIndex(file) {
  let index = fileIndexes.get(file);
  if (index) return index;
  index = { byName: new Map(), defaultNames: [], classNames: [], spreads: [] };
  const addName = (name, node) => {
    const list = index.byName.get(name);
    if (list) list.push(node);
    else index.byName.set(name, [node]);
  };
  const collect = node => {
    if (isTypeNode(node)) return;
    if (node.type === 'ImportDefaultSpecifier') index.defaultNames.push(node.local.name);
    if (node.type === 'Identifier') {
      addName(node.name, node);
    } else if (node.type === 'JSXIdentifier') {
      const p = node.parent;
      if (p?.type !== 'JSXAttribute' && p?.type !== 'JSXNamespacedName' && p?.type !== 'JSXClosingElement') {
        addName(node.name, node);
      }
    }
    if (node.type === 'JSXAttribute' && jsxAttrName(node) === 'className' && node.value) {
      index.classNames.push({
        expression: node.value.type === 'JSXExpressionContainer' ? node.value.expression : node.value,
        tag: elementKind(node.parent),
        focusable: takesFocus(node.parent),
      });
    }
    if (node.type === 'JSXSpreadAttribute') {
      const attributes = node.parent.attributes;
      const overridden = attributes.slice(attributes.indexOf(node) + 1).some(prop => prop.type === 'JSXAttribute' && jsxAttrName(prop) === 'className');
      if (!overridden) index.spreads.push({ node, tag: elementKind(node.parent), at: index.classNames.length });
    }
    forEachChild(node, collect);
  };
  collect(file);
  fileIndexes.set(file, index);
  return index;
}

// An element its props make a keyboard stop: a drag element, or one that hears the pointer and
// reports a value. A spread may carry either.
function takesFocus(openingElement) {
  const attributes = openingElement.attributes;
  const names = new Set(attributes.filter(prop => prop.type === 'JSXAttribute').map(jsxAttrName));
  return names.has('drag') || names.has('tabIndex') || (names.has('onAdjust') && names.has('aria-valuenow')) ||
    attributes.some(prop => prop.type === 'JSXSpreadAttribute');
}

function classifyUse(reference, checker) {
  let node = reference;
  const parent = node.parent;
  if (!parent) return {};
  if ((parent.type === 'FunctionDeclaration' || parent.type === 'FunctionExpression') && parent.id === node) return {};
  if (parent.type === 'VariableDeclarator' && parent.id === node) return {};
  if (parent.type === 'ImportSpecifier' || parent.type === 'ImportDefaultSpecifier' || parent.type === 'ImportNamespaceSpecifier') {
    return { alias: parent.local?.name };
  }
  if (parent.type === 'ExportSpecifier') {
    return { alias: parent.exported.type === 'Identifier' ? parent.exported.name : parent.exported.value };
  }
  if (parent.type === 'ExportDefaultDeclaration' || parent.type === 'TSExportAssignment') return { exportDefault: true };
  if (parent.type === 'ExportNamedDeclaration') return {};
  if (isTypeNode(parent)) return {};
  if ((parent.type === 'MemberExpression' || parent.type === 'JSXMemberExpression') && parent.property === node && !parent.computed) {
    node = parent;
  }
  let owner = node.parent;
  while (owner?.type === 'ParenthesizedExpression' || owner?.type === 'ChainExpression') {
    node = owner;
    owner = node.parent;
  }
  if (!owner) return {};
  if (owner.type === 'JSXOpeningElement' && owner.name === node) return { site: owner };
  if (owner.type === 'JSXClosingElement') return {};
  if (owner.type === 'JSXMemberExpression' && owner.object === node) return {};
  if (owner.type === 'CallExpression' && owner.callee === node) return { site: owner };
  // `Part.displayName = …` reads the function without passing it on.
  if (owner.type === 'MemberExpression' && owner.object === node) return {};
  if (owner.type === 'UnaryExpression' && owner.operator === 'typeof') return {};
  if (owner.type === 'AssignmentExpression' && owner.operator === '=' && owner.left === node) return {};
  // `Parent.Part = Part`: uses of `Parent.Part` are uses of `Part`.
  if (owner.type === 'AssignmentExpression' && owner.operator === '=' && owner.right === node &&
      owner.left.type === 'MemberExpression' && !owner.left.computed && owner.left.property.type === 'Identifier') {
    return { member: owner.left.property };
  }
  // Passed where its type cannot be called (`unknown`, a non-function), it is only held, never called.
  if (owner.type === 'CallExpression' && owner.arguments.includes(node)) {
    opaque();
    if (checker.isNonCallableArgument(owner, node)) return {};
  }
  return { escape: node };
}

/** `cx` imported from `@lingxia/view`, under any local name. */
function isCx(checker, callee) {
  callee = unwrap(callee);
  if (!callee) return false;
  if (callee.type === 'Identifier') {
    const symbol = checker.getSymbolAtLocation(callee);
    dependOn(symbol);
    return Boolean(symbol?.kind === 'import' && symbol.importKind === 'named' && symbol.importedName === 'cx' && symbol.source === '@lingxia/view');
  }
  if (callee.type === 'MemberExpression' && !callee.computed && callee.object.type === 'Identifier' && callee.property.name === 'cx') {
    const symbol = checker.getSymbolAtLocation(callee.object);
    dependOn(symbol);
    return Boolean(symbol?.kind === 'import' && symbol.importKind === 'namespace' && symbol.source === '@lingxia/view');
  }
  return false;
}

// Reasons are built on paths that often discard them, so each node's text is read once.
const quotes = new WeakMap();
function quote(node) {
  let quoted = quotes.get(node);
  if (quoted === undefined) {
    const text = nodeText(node).replace(/\s+/g, ' ');
    quoted = `\`${text.length > 60 ? `${text.slice(0, 57)}...` : text}\``;
    quotes.set(node, quoted);
  }
  return quoted;
}

function describe(node) {
  const words = node.type
    .replace(/^TS/, '')
    .replace(/(Expression|Literal|Statement|Declaration|Pattern|Element)$/, ' $1')
    .replace(/([a-z])([A-Z])/g, '$1 $2')
    .toLowerCase()
    .trim();
  return `${/^[aeiou]/.test(words) ? 'an' : 'a'} ${words}`;
}

function bindingReason(node, symbol) {
  const name = quote(node);
  if (!symbol) return `${name} cannot be resolved`;
  if (symbol.kind === 'parameter') return `${name} is a parameter; its value comes from each caller`;
  if (symbol.kind === 'function' || symbol.kind === 'class') return `${name} is a ${symbol.kind}, not class text`;
  if (symbol.kind === 'variable') return `${name} is declared without a value`;
  if (symbol.kind === 'import') return `${name} is an import, not a local constant`;
  return `${name} is ${symbol.node ? describe(symbol.node) : 'a binding'}, not a constant`;
}

/** The intrinsic elements around `element`, innermost first, within the function that builds it;
 * a `.map(item => …)` callback inside JSX is part of that function. */
export function enclosingTags(element) {
  const tags = [];
  let node = (element.type === 'JSXOpeningElement' ? element.parent : element)?.parent;
  while (node && node.type !== 'Program') {
    if (node.type === 'JSXElement') tags.push(jsxTagNameText(node.openingElement.name));
    if (isFunctionLike(node)) {
      let fnExpr = node;
      while (fnExpr.parent?.type === 'ParenthesizedExpression') fnExpr = fnExpr.parent;
      if (!(fnExpr.parent?.type === 'CallExpression' && fnExpr.parent.arguments.includes(fnExpr))) break;
    }
    node = node.parent;
  }
  return tags;
}

/** The element kind a tag lowers to. */
export function elementKind(element) {
  const opening = element.type === 'JSXElement' ? element.openingElement : element;
  return jsxTagNameText(opening.name);
}

const location = node => at(node);

// A literal held under a key that names a disabled look (`disabled`, `offDisabled`).
function disabledLook(node) {
  for (let cur = node; cur && cur.type !== 'Program'; cur = cur.parent) {
    if (cur.type === 'Property' && !cur.computed) {
      const key = propKeyName(cur.key);
      if (key && /^disabled$|Disabled$/.test(key)) return true;
    }
  }
  return false;
}

/** Every `className` in `file` as checked usages; what the build cannot follow goes to `untraced`.
 * A usage is `complete` when its whole className was followed to literals. */
function collectClassUsage(file, checker, untraced, calls) {
  const usages = [];
  const record = (expression, tag, focusable) => {
    const result = answer(expression, calls, () => traceClasses(checker, expression, NO_KNOWN, calls));
    const complete = result.untraced.length === 0;
    for (const { text, node } of result.pieces) {
      usages.push({ value: text, tag, focusable, location: location(node), complete, disabled: disabledLook(node) });
    }
    untraced.push(...result.untraced);
  };
  const spread = ({ node, tag }) => {
    const expr = node.argument;
    const values = answer(node, calls, () => {
      const owners = calls.flow.objects(expr, NO_KNOWN);
      return owners.why ? owners : calls.flow.members(owners.values, ['className'], expr, new Set());
    });
    // An unread spread carries classes only through a declared `className`, not an index signature.
    if (!values.why) for (const value of values.values) record(value.node, tag, true);
    else if (declares(checker, expr, ['className'])) {
      untraced.push({ node: values.at ?? expr, reason: `the spread ${quote(expr)} may carry a className: ${values.why}`, built: Boolean(values.built) });
    }
  };
  try {
    const { classNames, spreads } = fileIndex(file);
    let next = 0;
    // In source order, as a reader meets them.
    classNames.forEach(({ expression, tag, focusable }, index) => {
      while (next < spreads.length && spreads[next].at <= index) spread(spreads[next++]);
      record(expression, tag, focusable);
    });
    while (next < spreads.length) spread(spreads[next++]);
  } catch (error) {
    untraced.push({ node: file, reason: `the class tracer failed in this file: ${error?.message ?? error}` });
  }
  return usages;
}

// Answers kept across pages and builds, by the className or spread they answer; a parsed file is
// reused while its text is unchanged, so an answer holds while every file it read is still the same.
const answers = new WeakMap();
function answer(root, calls, work) {
  if (!root) return work();
  const kept = answers.get(root);
  if (kept && holds(kept, calls)) return kept.result;
  const [result, read] = reading(work);
  if (!read.opaque) answers.set(root, { result, files: read.files, names: [...read.names].map(name => [name, calls.filesNaming(name)]) });
  return result;
}
function holds(kept, calls) {
  for (const file of kept.files) if (!calls.files.has(file)) return false;
  for (const [name, files] of kept.names) {
    const now = calls.filesNaming(name);
    if (now.length !== files.length || now.some(file => !files.includes(file))) return false;
  }
  return true;
}

/** Class usages across `files`, and each place the build cannot follow a className to literals,
 * as `{ location, expression, reason, built }`, once per place and reason. `built` marks a value
 * assembled at run time (concatenation, a joined template hole, the page's data), whose classes the
 * table may lack; any other place is whole words the tracer could not follow. */
export function collectClassAnalysis(files, checker) {
  const untraced = [];
  const calls = callIndex(files, checker);
  calls.flow = new Flow(checker, calls);
  const usages = files.flatMap(file => collectClassUsage(file, checker, untraced, calls));
  const seen = new Set(), places = [];
  for (const { node, reason, built = false } of untraced) {
    const loc = location(node), key = `${loc}\0${reason}`;
    if (seen.has(key)) continue;
    seen.add(key);
    places.push({ location: loc, expression: nodeText(node).replace(/\s+/g, ' '), reason, built });
  }
  return { usages, untraced: places };
}
