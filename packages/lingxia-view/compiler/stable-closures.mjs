import { forEachChild, isFunctionLike, isTypeNode, parseSource, unwrapParens } from './source.mjs';
import { spliceInserts } from './insertion-map.mjs';

function bindingNames(pattern, into, declaration, kind) {
  if (!pattern) return;
  if (pattern.type === 'TSParameterProperty') {
    bindingNames(pattern.parameter, into, declaration, kind);
  } else if (pattern.type === 'AssignmentPattern') {
    bindingNames(pattern.left, into, declaration, kind);
  } else if (pattern.type === 'Identifier') {
    into.set(pattern.name, { declaration, kind });
  } else if (pattern.type === 'RestElement') {
    bindingNames(pattern.argument, into, declaration, kind);
  } else if (pattern.type === 'ObjectPattern') {
    for (const prop of pattern.properties) {
      bindingNames(prop.type === 'Property' ? prop.value : prop, into, declaration, kind);
    }
  } else if (pattern.type === 'ArrayPattern') {
    for (const element of pattern.elements) {
      if (element) bindingNames(element, into, declaration, kind);
    }
  }
}

function isPatternTargetIdentifier(node) {
  for (let cur = node; cur.parent; cur = cur.parent) {
    const up = cur.parent;
    if (up.type === 'AssignmentPattern') {
      if (up.right === cur) return false;
      continue;
    }
    if (up.type === 'Property') {
      if (up.computed && up.key === cur) return false;
      if (up.parent?.type === 'ObjectPattern') continue;
      return false;
    }
    if (up.type === 'ObjectPattern' || up.type === 'ArrayPattern' || up.type === 'RestElement' || up.type === 'TSParameterProperty') continue;
    if (up.type === 'VariableDeclarator' && up.id === cur) return true;
    if (isFunctionLike(up) && up.params.includes(cur)) return true;
    if (up.type === 'CatchClause' && up.param === cur) return true;
    return false;
  }
  return false;
}

// One tree asks for a scope's declarations and reassignments once per closure inside it.
const declarationsOf = new WeakMap();
const reassignedIn = new WeakMap();

/** Names `scope` (a function or the module) declares itself, not inside the functions it holds. */
function ownDeclarations(scope) {
  let names = declarationsOf.get(scope);
  if (!names) declarationsOf.set(scope, names = scopeDeclarations(scope));
  return names;
}

function scopeDeclarations(scope) {
  const names = new Map();
  for (const parameter of scope.params ?? []) bindingNames(parameter, names, parameter, 'parameter');
  const visit = node => {
    if (node.type === 'VariableDeclaration') {
      for (const declaration of node.declarations) {
        bindingNames(declaration.id, names, declaration, node.kind);
      }
    }
    if ((node.type === 'FunctionDeclaration' || node.type === 'ClassDeclaration') && node.id) {
      names.set(node.id.name, { declaration: node, kind: node.type === 'FunctionDeclaration' ? 'function' : 'class' });
    }
    if (node.type === 'CatchClause' && node.param) {
      bindingNames(node.param, names, node.param, 'let');
    }
    if (node.type === 'ImportDeclaration') {
      if (node.importKind !== 'type') {
        for (const spec of node.specifiers) {
          if (spec.importKind !== 'type') names.set(spec.local.name, { declaration: node, kind: 'import' });
        }
      }
      return;
    }
    if (node !== scope && (isFunctionLike(node) || node.type === 'ClassDeclaration' || node.type === 'ClassExpression')) return;
    forEachChild(node, visit);
  };
  if (scope.type === 'Program') {
    for (const stmt of scope.body) visit(stmt);
  } else if (scope.body) {
    visit(scope.body);
  }
  return names;
}

/** Identifiers `fn` reads that it does not declare itself; `null` when it reads `this` or `arguments`. */
function freeNames(fn) {
  const own = new Set(), free = new Map();
  let impure = false;
  const collect = scope => { for (const name of ownDeclarations(scope).keys()) own.add(name); };
  collect(fn);
  const visit = node => {
    if (impure || isTypeNode(node)) return;
    if (node.type === 'ThisExpression' || node.type === 'Super') { impure = true; return; }
    if (isFunctionLike(node)) collect(node);
    if (node.type === 'Identifier') {
      const parent = node.parent;
      const named =
        (parent.type === 'MemberExpression' && parent.property === node && !parent.computed) ||
        (parent.type === 'Property' && parent.key === node && !parent.computed) ||
        ((parent.type === 'MethodDefinition' || parent.type === 'PropertyDefinition' || parent.type === 'AccessorProperty') && parent.key === node && !parent.computed) ||
        ((parent.type === 'FunctionDeclaration' || parent.type === 'FunctionExpression' || parent.type === 'ClassDeclaration' || parent.type === 'ClassExpression') && parent.id === node) ||
        isPatternTargetIdentifier(node) ||
        ((parent.type === 'LabeledStatement' || parent.type === 'BreakStatement' || parent.type === 'ContinueStatement') && parent.label === node) ||
        parent.type === 'MetaProperty' ||
        parent.type === 'ImportSpecifier' || parent.type === 'ImportDefaultSpecifier' || parent.type === 'ImportNamespaceSpecifier' ||
        parent.type === 'ExportSpecifier';
      if (node.name === 'arguments' && !named) impure = true;
      else if (!named && !own.has(node.name) && !free.has(node.name)) free.set(node.name, node);
    }
    if (node.type === 'JSXIdentifier') {
      const parent = node.parent;
      const tagRef = (parent.type === 'JSXOpeningElement' && parent.name === node && !/^[a-z]/.test(node.name)) ||
        (parent.type === 'JSXMemberExpression' && parent.object === node);
      if (tagRef && !own.has(node.name) && !free.has(node.name)) free.set(node.name, node);
    }
    forEachChild(node, visit);
  };
  forEachChild(fn, visit);
  return impure ? null : free;
}

/** Whether `name` is assigned anywhere inside `scope`. */
function reassigned(scope, name) {
  let answers = reassignedIn.get(scope);
  if (!answers) reassignedIn.set(scope, answers = new Map());
  let found = answers.get(name);
  if (found === undefined) answers.set(name, found = assignedIn(scope, name));
  return found;
}

function assignedIn(scope, name) {
  let found = false;
  const target = node => {
    node = unwrapParens(node);
    if (!node) return false;
    if (node.type === 'Identifier') return node.name === name;
    if (node.type === 'AssignmentPattern') return target(node.left);
    if (node.type === 'RestElement' || node.type === 'SpreadElement') return target(node.argument);
    if (node.type === 'ArrayPattern' || node.type === 'ArrayExpression') {
      return node.elements.some(element => element && target(element));
    }
    if (node.type === 'ObjectPattern' || node.type === 'ObjectExpression') {
      return node.properties.some(property =>
        property.type === 'RestElement' || property.type === 'SpreadElement'
          ? target(property.argument)
          : property.shorthand
            ? property.key.name === name
            : target(property.value));
    }
    return false;
  };
  const visit = node => {
    if (found || isTypeNode(node)) return;
    if (node.type === 'AssignmentExpression' && target(node.left)) found = true;
    else if (node.type === 'UpdateExpression' && (node.operator === '++' || node.operator === '--') && target(node.argument)) found = true;
    else if ((node.type === 'ForOfStatement' || node.type === 'ForInStatement') && node.left.type !== 'VariableDeclaration' && target(node.left)) found = true;
    else forEachChild(node, visit);
  };
  visit(scope);
  return found;
}

/**
 * What a closure created during render captures from its enclosing render, or `null` when its
 * identity cannot stand for its behavior: it reads `this` or `arguments`, or a captured binding is
 * reassigned or not yet initialized where the closure is made. Module `let`/`var` bindings count as
 * captures; module constants, imports and globals do not.
 */
function captures(fn, moduleNames) {
  const free = freeNames(fn);
  if (!free) return null;
  const scopes = [];
  for (let owner = fn.parent; owner && owner.type !== 'Program'; owner = owner.parent) {
    if (isFunctionLike(owner)) scopes.push([owner, ownDeclarations(owner)]);
  }
  const names = [];
  for (const name of free.keys()) {
    const found = scopes.find(([, declared]) => declared.has(name));
    if (!found) {
      const binding = moduleNames.get(name);
      if (binding && (binding.kind === 'let' || binding.kind === 'var')) names.push(name);
      continue;
    }
    const [scope, declared] = found, { declaration, kind } = declared.get(name);
    if (kind !== 'function' && kind !== 'parameter' && declaration.end > fn.start) return null;
    if (kind !== 'const' && kind !== 'function' && kind !== 'class' && reassigned(scope, name)) return null;
    names.push(name);
  }
  return names;
}

// The name a function is declared or bound to.
const declaredName = fn =>
  (fn.type === 'FunctionDeclaration' || fn.type === 'FunctionExpression') && fn.id
    ? fn.id.name
    : fn.parent?.type === 'VariableDeclarator' && fn.parent.init === fn && fn.parent.id.type === 'Identifier'
      ? fn.parent.id.name
      : '';
const isHook = fn => /^use[A-Z0-9]/.test(declaredName(fn));
const isHookOrComponent = fn => isHook(fn) || /^[A-Z]/.test(declaredName(fn));
const enclosing = node => {
  for (let cur = node.parent; cur && cur.type !== 'Program'; cur = cur.parent) {
    if (isFunctionLike(cur)) return cur;
  }
  return undefined;
};

// Where a closure made during render is handed on: a JSX attribute's value (or a branch of it, or a
// literal there), a JSX child, a `const` a render function declares, and what a hook returns; never a
// call's argument (`items.map(x => …)`), which runs and is not kept. A script module (`hooksOnly`)
// has only the closures a hook or a component makes itself.
function handedOn(fn, hooksOnly) {
  // An object/class method or accessor (`{ m() {} }`, `{ get x() {} }`) wraps a FunctionExpression, not a standalone expression to wrap.
  if ((fn.parent?.type === 'Property' && (fn.parent.method || fn.parent.kind !== 'init')) || fn.parent?.type === 'MethodDefinition') return false;
  let node = fn, parent = fn.parent;
  while (
    parent && (
      parent.type === 'ParenthesizedExpression' ||
      (parent.type === 'ConditionalExpression' && parent.test !== node) ||
      (parent.type === 'LogicalExpression' && ['&&', '||', '??'].includes(parent.operator)) ||
      parent.type === 'TSAsExpression' ||
      parent.type === 'TSSatisfiesExpression' ||
      (parent.type === 'Property' && parent.value === node && parent.parent?.type === 'ObjectExpression') ||
      parent.type === 'ObjectExpression' ||
      parent.type === 'ArrayExpression'
    )
  ) {
    node = parent;
    parent = parent.parent;
  }
  const maker = enclosing(fn);
  if (!maker || (hooksOnly && !isHookOrComponent(maker))) return false;
  if (parent?.type === 'JSXExpressionContainer' &&
      (parent.parent?.type === 'JSXAttribute' || parent.parent?.type === 'JSXElement' || parent.parent?.type === 'JSXFragment')) {
    return true;
  }
  if (parent?.type === 'VariableDeclarator' && parent.init === node && parent.id.type === 'Identifier' &&
      parent.parent?.type === 'VariableDeclaration' && parent.parent.kind === 'const') {
    return true;
  }
  const returner = parent?.type === 'ReturnStatement' ? enclosing(parent) : parent?.type === 'ArrowFunctionExpression' && parent.body === node ? parent : undefined;
  return returner === maker && isHook(maker);
}

/**
 * Wraps each closure a render hands on in `__lxFn(site, fn, captures)`: while its captures are
 * the same values, a render gets back the function an earlier render made, so props holding it
 * compare equal and the subtree built from them can stand. `hooksOnly` is for a module without JSX.
 */
export function stabilizeClosures(source, filename, label, log, hooksOnly = false) {
  if (!/=>|function/.test(source)) return source;
  const file = parseSource(filename, source);
  const moduleNames = ownDeclarations(file), edits = [];
  const visit = node => {
    if ((node.type === 'ArrowFunctionExpression' || node.type === 'FunctionExpression') && handedOn(node, hooksOnly)) {
      const names = captures(node, moduleNames);
      if (names) edits.push([node.start, node.end, `${label}:${node.start}`, names]);
    }
    forEachChild(node, visit);
  };
  visit(file);
  // Inner closures sit inside outer ones' text: splice from the end; where an inner and an outer
  // closure end together, the outer's close goes in first so the inner's lands before it.
  const splices = [];
  for (const [start, end, site, names] of edits) {
    splices.push({ at: start, rank: 1, order: -start, text: `__lxFn(${JSON.stringify(site)}, (` });
    splices.push({ at: end, rank: 0, order: start, text: `), [${names.join(', ')}])` });
  }
  splices.sort((a, b) => b.at - a.at || a.rank - b.rank || a.order - b.order);
  return spliceInserts(source, splices.map(({ at, text }) => [at, text]), log);
}

const volatileGlobals = new Set(['Date', 'performance']);

/** Whether a component reads what its props and state cannot tell: the clock, randomness or a module `let`. */
export function volatileComponent(fn, moduleNames) {
  let found = false;
  const visit = node => {
    if (found || isTypeNode(node)) return;
    if (node.type === 'Identifier' &&
        !(node.parent?.type === 'MemberExpression' && node.parent.property === node && !node.parent.computed) &&
        !(node.parent?.type === 'Property' && node.parent.key === node && !node.parent.computed)) {
      const binding = moduleNames.get(node.name);
      if (volatileGlobals.has(node.name) && !binding) found = true;
      if (binding && (binding.kind === 'let' || binding.kind === 'var')) found = true;
    }
    if (node.type === 'MemberExpression' && !node.computed &&
        node.object.type === 'Identifier' && node.object.name === 'Math' &&
        node.property.type === 'Identifier' && node.property.name === 'random') {
      found = true;
    }
    forEachChild(node, visit);
  };
  visit(fn);
  return found;
}

export { ownDeclarations };
