import { parseSync, ResolverFactory, existsSync, readFileSync, statSync, dirname, isAbsolute, join, relative, resolve } from './host.mjs';

/** Script modules a page compiles from, whose string literals hold its classes. */
export const scriptModule = /\.(?:[jt]sx?|[cm][jt]s)$/;

/** The loader for a script module: `.mts`/`.cts` are TypeScript, `.mjs`/`.cjs` JavaScript. */
export function scriptLoader(filename) {
  return /\.tsx$/.test(filename) ? 'tsx' : /\.[cm]?ts$/.test(filename) ? 'ts' : /\.jsx$/.test(filename) ? 'jsx' : 'js';
}

const TS_RUNTIME_NODES = new Set([
  'TSAsExpression',
  'TSSatisfiesExpression',
  'TSNonNullExpression',
  'TSTypeAssertion',
  'TSInstantiationExpression',
  'TSEnumDeclaration',
  'TSEnumBody',
  'TSEnumMember',
  'TSModuleDeclaration',
  'TSModuleBlock',
  'TSExportAssignment',
  'TSImportEqualsDeclaration',
  'TSParameterProperty',
]);

/** Whether an Oxc ESTree node is a pure TypeScript type construct (no runtime value). */
export function isTypeNode(node) {
  if (!node || typeof node.type !== 'string') return false;
  if (node.type === 'TSDeclareFunction' || node.type === 'TSEmptyBodyFunctionExpression') return true;
  return node.type.startsWith('TS') && !TS_RUNTIME_NODES.has(node.type);
}

export const isFunctionLike = node => Boolean(
  node && (node.type === 'FunctionDeclaration' || node.type === 'FunctionExpression' || node.type === 'ArrowFunctionExpression'),
);

export const isStringLiteral = node => Boolean(node && node.type === 'Literal' && typeof node.value === 'string');
const isNoSubTemplate = node => Boolean(node && node.type === 'TemplateLiteral' && node.expressions.length === 0);
export const isStringLike = node => isStringLiteral(node) || isNoSubTemplate(node);
export const stringValue = node => isStringLiteral(node)
  ? node.value
  : isNoSubTemplate(node)
    ? (node.quasis[0].value.cooked ?? node.quasis[0].value.raw)
    : undefined;

export const isNumericLiteral = node => Boolean(node && node.type === 'Literal' && typeof node.value === 'number');
export const isBooleanLiteral = node => Boolean(node && node.type === 'Literal' && typeof node.value === 'boolean');
export const isNullLiteral = node => Boolean(node && node.type === 'Literal' && node.value === null && !node.regex && !node.bigint);
export const isRegExpLiteral = node => Boolean(node && node.type === 'Literal' && node.regex);

export function unwrapParens(node) {
  while (node && node.type === 'ParenthesizedExpression') node = node.expression;
  return node;
}

export function unwrapExpression(node) {
  while (
    node && (
      node.type === 'ParenthesizedExpression' ||
      node.type === 'TSAsExpression' ||
      node.type === 'TSSatisfiesExpression' ||
      node.type === 'TSNonNullExpression' ||
      node.type === 'TSTypeAssertion' ||
      node.type === 'TSInstantiationExpression'
    )
  ) {
    node = node.expression;
  }
  return node;
}

export function jsxTagNameText(nameNode) {
  if (!nameNode) return '';
  if (nameNode.type === 'JSXIdentifier') return nameNode.name;
  if (nameNode.type === 'JSXMemberExpression') return `${jsxTagNameText(nameNode.object)}.${nameNode.property.name}`;
  if (nameNode.type === 'JSXNamespacedName') return `${nameNode.namespace.name}:${nameNode.name.name}`;
  return '';
}

export function jsxAttrName(attr) {
  if (!attr?.name) return '';
  return attr.name.type === 'JSXIdentifier' ? attr.name.name : `${attr.name.namespace.name}:${attr.name.name}`;
}

export function propKeyName(key, computed = false) {
  if (!key) return undefined;
  if (!computed && (key.type === 'Identifier' || key.type === 'PrivateIdentifier')) return key.name;
  if (isStringLike(key)) return stringValue(key);
  if (isNumericLiteral(key)) return String(key.value);
  return undefined;
}

export function nodeText(node, file = node?.file) {
  if (!node || !file) return '';
  return file.text.slice(node.start, node.end);
}

export function position(file, nodeOrOffset) {
  const offset = typeof nodeOrOffset === 'number' ? nodeOrOffset : nodeOrOffset.start;
  const { line, character } = file.getLineAndCharacterOfPosition(offset);
  return `${line + 1}:${character + 1}`;
}

export function at(node, offset = node.start) {
  const file = node.file ?? node;
  return `${file.fileName}:${position(file, offset)}`;
}

export function lineOf(node) {
  const file = node.file;
  return file.getLineAndCharacterOfPosition(node.start).line + 1;
}

export function findAncestor(node, predicate) {
  for (let cur = node; cur; cur = cur.parent) {
    if (predicate(cur)) return cur;
  }
  return undefined;
}

const NON_CHILD_KEYS = new Set([
  'type', 'start', 'end', 'loc', 'range', 'parent', 'file',
  'fileName', 'text', 'module', 'comments', 'errors', 'isDeclarationFile', '_lineStarts', 'typescript',
]);
// A node of a JavaScript file lacks the fields TypeScript gives its type.
const TS_CHILD_KEYS = new Map();
const JS_CHILD_KEYS = new Map();

function getChildKeys(node) {
  const known = node.file?.typescript ? TS_CHILD_KEYS : JS_CHILD_KEYS;
  let keys = known.get(node.type);
  if (keys === undefined) {
    keys = Object.keys(node).filter(k => !NON_CHILD_KEYS.has(k));
    known.set(node.type, keys);
  }
  return keys;
}

function bindTree(node, parent, file) {
  node.parent = parent;
  node.file = file;
  const keys = getChildKeys(node);
  for (let k = 0; k < keys.length; k++) {
    const value = node[keys[k]];
    if (!value || typeof value !== 'object') continue;
    if (Array.isArray(value)) {
      for (let i = 0; i < value.length; i++) {
        const item = value[i];
        if (item !== null && typeof item === 'object' && typeof item.type === 'string') bindTree(item, node, file);
      }
    } else if (typeof value.type === 'string') {
      bindTree(value, node, file);
    }
  }
}

/**
 * Walks direct ESTree child nodes of `node`. For shorthand properties (`{ a }`) and unaliased
 * import/export specifiers (`import { a }`, `export { a }`), Oxc creates two distinct Identifier
 * objects over the same source span; skipping the redundant key/imported/exported copy matches
 * single-identifier visits while keeping `.parent` and `.file` bound on both.
 */
export function forEachChild(node, visit) {
  if (!node || typeof node !== 'object') return;
  const type = node.type;
  const skipKey = (type === 'Property' && node.shorthand) ? 'key'
    : (type === 'ImportSpecifier' && node.imported.start === node.local.start && node.imported.end === node.local.end) ? 'imported'
      : (type === 'ExportSpecifier' && node.local.start === node.exported.start && node.local.end === node.exported.end) ? 'exported'
        : '';
  const keys = getChildKeys(node);
  for (let k = 0; k < keys.length; k++) {
    const key = keys[k];
    if (key === skipKey) continue;
    const value = node[key];
    if (!value || typeof value !== 'object') continue;
    if (Array.isArray(value)) {
      for (let i = 0; i < value.length; i++) {
        const item = value[i];
        if (item !== null && typeof item === 'object' && typeof item.type === 'string') visit(item);
      }
    } else if (typeof value.type === 'string') {
      visit(value);
    }
  }
}

function buildLineStarts(text) {
  const starts = [0];
  for (let i = 0; i < text.length; i++) {
    if (text.charCodeAt(i) === 10) starts.push(i + 1);
  }
  return starts;
}

const SourceFileProto = {
  getLineAndCharacterOfPosition(offset) {
    const starts = (this._lineStarts ??= buildLineStarts(this.text));
    const clamped = Math.max(0, Math.min(offset, this.text.length));
    let low = 0, high = starts.length - 1;
    while (low <= high) {
      const mid = (low + high) >>> 1;
      if (starts[mid] <= clamped) low = mid + 1;
      else high = mid - 1;
    }
    return { line: high, character: clamped - starts[high] };
  },
};

export function parseSource(filename, source, options = {}) {
  const lang = options.lang ?? scriptLoader(filename);
  const parsed = parseSync(filename, source, {
    lang,
    sourceType: options.sourceType ?? 'module',
  });
  if (options.throwOnError && parsed.errors?.length) {
    const err = parsed.errors[0];
    const start = err.labels?.[0]?.start ?? 0;
    const temp = Object.assign(Object.create(SourceFileProto), { text: source, _lineStarts: null });
    const { line, character } = temp.getLineAndCharacterOfPosition(start);
    throw Error(`View compiler: built code does not parse at ${line + 1}:${character + 1}: ${err.message}`);
  }
  const file = Object.assign(Object.create(SourceFileProto), parsed.program, {
    fileName: filename,
    text: source,
    module: parsed.module,
    comments: parsed.comments,
    errors: parsed.errors,
    isDeclarationFile: /\.d\.[cm]?ts$/.test(filename),
    typescript: /^tsx?$/.test(lang),
    _lineStarts: null,
  });
  bindTree(file, null, file);
  return file;
}

// ---- Lexical Scope, Cross-Module Symbol Graph & TS-AST Structural Type Inspector ----

class Scope {
  constructor(parent = null, kind = 'block') {
    this.parent = parent;
    this.kind = kind; // 'module' | 'function' | 'block' | 'class'
    this.values = new Map();
    this.types = new Map();
  }

  functionOrModuleScope() {
    let cur = this;
    while (cur.parent && cur.kind !== 'function' && cur.kind !== 'module') cur = cur.parent;
    return cur;
  }

  lookupValue(name) {
    for (let cur = this; cur; cur = cur.parent) {
      const found = cur.values.get(name);
      if (found) return found;
    }
    return undefined;
  }

  lookupType(name) {
    for (let cur = this; cur; cur = cur.parent) {
      const found = cur.types.get(name);
      if (found) return found;
    }
    return undefined;
  }
}

function makeSymbol(props) {
  return {
    exported: false,
    defaultExport: false,
    declare: false,
    members: new Map(),
    ...props,
  };
}

function bindPattern(pattern, targetScope, rootInfo, steps = [], defaults = [], byDeclNode) {
  if (!pattern) return;
  if (pattern.type === 'TSParameterProperty') {
    bindPattern(pattern.parameter, targetScope, rootInfo, steps, defaults, byDeclNode);
    return;
  }
  if (pattern.type === 'AssignmentPattern') {
    const nextDefaults = pattern.right ? [...defaults, pattern.right] : defaults;
    bindPattern(pattern.left, targetScope, rootInfo, steps, nextDefaults, byDeclNode);
    return;
  }
  if (pattern.type === 'Identifier') {
    let sym;
    if (steps.length === 0) {
      sym = makeSymbol({
        ...rootInfo,
        name: pattern.name,
        idNode: pattern,
        initializer: defaults[0] ?? rootInfo.initializer ?? null,
        typeAnnotation: pattern.typeAnnotation?.typeAnnotation ?? rootInfo.typeAnnotation ?? null,
      });
    } else {
      sym = makeSymbol({
        name: pattern.name,
        file: rootInfo.file,
        kind: 'binding',
        varKind: rootInfo.varKind,
        declare: rootInfo.declare,
        node: pattern.parent,
        idNode: pattern,
        root: rootInfo.rootSymbol,
        fn: rootInfo.fn,
        paramIndex: rootInfo.paramIndex,
        steps,
        defaults,
        typeAnnotation: pattern.typeAnnotation?.typeAnnotation ?? null,
      });
    }
    targetScope.values.set(pattern.name, sym);
    byDeclNode.set(pattern, sym);
    if (steps.length === 0 && rootInfo.node) byDeclNode.set(rootInfo.node, sym);
    return;
  }
  if (pattern.type === 'RestElement') {
    const restStep = rootInfo.inArrayPattern ? { kind: 'restArr' } : { kind: 'restObj', exclude: rootInfo.objectKeys ?? [] };
    bindPattern(pattern.argument, targetScope, { ...rootInfo, inArrayPattern: false, objectKeys: undefined }, [...steps, restStep], defaults, byDeclNode);
    return;
  }
  if (pattern.type === 'ObjectPattern') {
    const rootSymbol = rootInfo.rootSymbol ?? makeSymbol({ ...rootInfo, name: null });
    const seenKeys = [];
    for (const prop of pattern.properties) {
      if (prop.type === 'RestElement') {
        bindPattern(prop, targetScope, { ...rootInfo, rootSymbol, inArrayPattern: false, objectKeys: [...seenKeys] }, steps, defaults, byDeclNode);
      } else if (prop.type === 'Property') {
        const key = propKeyName(prop.key, prop.computed);
        if (key !== undefined) seenKeys.push(key);
        const step = key !== undefined ? { kind: 'prop', key } : { kind: 'computedProp', expr: prop.key };
        bindPattern(prop.value, targetScope, { ...rootInfo, rootSymbol, inArrayPattern: false }, [...steps, step], defaults, byDeclNode);
      }
    }
    return;
  }
  if (pattern.type === 'ArrayPattern') {
    const rootSymbol = rootInfo.rootSymbol ?? makeSymbol({ ...rootInfo, name: null });
    pattern.elements.forEach((element, index) => {
      if (!element) return;
      if (element.type === 'RestElement') {
        bindPattern(element, targetScope, { ...rootInfo, rootSymbol, inArrayPattern: true }, steps, defaults, byDeclNode);
      } else {
        bindPattern(element, targetScope, { ...rootInfo, rootSymbol, inArrayPattern: false }, [...steps, { kind: 'index', index }], defaults, byDeclNode);
      }
    });
  }
}

function isDeclarationIdentifier(node) {
  const p = node.parent;
  if (!p) return false;
  if ((p.type === 'FunctionDeclaration' || p.type === 'FunctionExpression' || p.type === 'ClassDeclaration' || p.type === 'ClassExpression' || p.type === 'TSDeclareFunction') && p.id === node) return true;
  if (p.type === 'VariableDeclarator' && p.id === node) return true;
  if ((p.type === 'ImportSpecifier' || p.type === 'ImportDefaultSpecifier' || p.type === 'ImportNamespaceSpecifier') && (p.local === node || p.imported === node)) return true;
  if (p.type === 'ExportSpecifier') return true;
  if ((p.type === 'TSTypeAliasDeclaration' || p.type === 'TSInterfaceDeclaration' || p.type === 'TSEnumDeclaration' || p.type === 'TSTypeParameter') && p.id === node) return true;
  if ((p.type === 'LabeledStatement' || p.type === 'BreakStatement' || p.type === 'ContinueStatement') && p.label === node) return true;
  if (p.type === 'Property' && p.key === node && !p.computed) return true;
  if (p.type === 'MemberExpression' && p.property === node && !p.computed) return true;
  if ((p.type === 'MethodDefinition' || p.type === 'PropertyDefinition' || p.type === 'AccessorProperty' || p.type === 'TSPropertySignature' || p.type === 'TSMethodSignature' || p.type === 'TSEnumMember') && p.key === node && !p.computed) return true;
  if (p.type === 'MetaProperty') return true;
  // Pattern target positions (parameters, destructuring bindings, catch param).
  for (let cur = node; cur.parent; cur = cur.parent) {
    const up = cur.parent;
    if (up.type === 'AssignmentPattern') {
      if (up.right === cur) return false; // Default value expression is a reference!
      continue;
    }
    if (up.type === 'Property') {
      if (up.computed && up.key === cur) return false; // Computed property key is a reference!
      const container = up.parent;
      if (container?.type === 'ObjectPattern') continue;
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

const scopeCache = new WeakMap();

function analyzeFileScopes(file) {
  const cached = scopeCache.get(file);
  if (cached) return cached;

  const moduleScope = new Scope(null, 'module');
  const refToSymbol = new WeakMap();
  const typeRefToSymbol = new WeakMap();
  const byDeclNode = new WeakMap();
  const namedExports = new Map();
  const namedTypeExports = new Map();
  const exportAlls = [];
  let defaultExport = null;

  // Pass 1: Hoist module-level imports, functions, types/interfaces, and var/const/let declarations so
  // forward references between top-level functions/components resolve regardless of declaration order.
  const registerTopStatement = (stmt, exported = false, isDefault = false) => {
    if (!stmt) return;
    if (stmt.type === 'ImportDeclaration') {
      const source = stmt.source.value;
      for (const spec of stmt.specifiers) {
        const isType = stmt.importKind === 'type' || spec.importKind === 'type';
        const importKind = spec.type === 'ImportDefaultSpecifier' ? 'default' : spec.type === 'ImportNamespaceSpecifier' ? 'namespace' : 'named';
        const importedName = importKind === 'default' ? 'default' : importKind === 'namespace' ? '*' : (spec.imported.type === 'Identifier' ? spec.imported.name : spec.imported.value);
        const sym = makeSymbol({
          name: spec.local.name,
          file,
          kind: 'import',
          importKind,
          importedName,
          source,
          isType,
          node: spec,
          idNode: spec.local,
          importDecl: stmt,
        });
        if (!isType) moduleScope.values.set(spec.local.name, sym);
        moduleScope.types.set(spec.local.name, sym);
        byDeclNode.set(spec, sym);
        byDeclNode.set(spec.local, sym);
        if (spec.imported) byDeclNode.set(spec.imported, sym);
      }
      return;
    }
    if ((stmt.type === 'FunctionDeclaration' || stmt.type === 'TSDeclareFunction') && stmt.id) {
      const sym = makeSymbol({
        name: stmt.id.name,
        file,
        kind: 'function',
        declare: Boolean(stmt.declare || stmt.type === 'TSDeclareFunction' || file.isDeclarationFile),
        node: stmt,
        idNode: stmt.id,
        exported: exported || isDefault,
        defaultExport: isDefault,
      });
      moduleScope.values.set(stmt.id.name, sym);
      byDeclNode.set(stmt, sym);
      byDeclNode.set(stmt.id, sym);
      if (exported) namedExports.set(stmt.id.name, { symbol: sym, localName: stmt.id.name, isType: false });
      if (isDefault) defaultExport = { symbol: sym, declaration: stmt };
      return;
    }
    if (stmt.type === 'ClassDeclaration' && stmt.id) {
      const sym = makeSymbol({
        name: stmt.id.name,
        file,
        kind: 'class',
        declare: Boolean(stmt.declare || file.isDeclarationFile),
        node: stmt,
        idNode: stmt.id,
        exported: exported || isDefault,
        defaultExport: isDefault,
      });
      moduleScope.values.set(stmt.id.name, sym);
      moduleScope.types.set(stmt.id.name, sym);
      byDeclNode.set(stmt, sym);
      byDeclNode.set(stmt.id, sym);
      if (exported) namedExports.set(stmt.id.name, { symbol: sym, localName: stmt.id.name, isType: false });
      if (isDefault) defaultExport = { symbol: sym, declaration: stmt };
      return;
    }
    if (stmt.type === 'VariableDeclaration') {
      const declare = Boolean(stmt.declare || file.isDeclarationFile);
      for (const declarator of stmt.declarations) {
        bindPattern(declarator.id, moduleScope, {
          file,
          kind: 'variable',
          varKind: stmt.kind,
          declare,
          node: declarator,
          initializer: declarator.init,
          typeAnnotation: declarator.id.typeAnnotation?.typeAnnotation ?? null,
          exported,
        }, [], [], byDeclNode);
        if (exported) {
          const collectBoundNames = pat => {
            if (!pat) return;
            if (pat.type === 'Identifier') {
              const sym = moduleScope.values.get(pat.name);
              if (sym) {
                sym.exported = true;
                namedExports.set(pat.name, { symbol: sym, localName: pat.name, isType: false });
              }
            } else if (pat.type === 'AssignmentPattern') collectBoundNames(pat.left);
            else if (pat.type === 'RestElement') collectBoundNames(pat.argument);
            else if (pat.type === 'ObjectPattern') pat.properties.forEach(p => collectBoundNames(p.type === 'Property' ? p.value : p));
            else if (pat.type === 'ArrayPattern') pat.elements.forEach(collectBoundNames);
          };
          collectBoundNames(declarator.id);
        }
      }
      return;
    }
    if (stmt.type === 'TSTypeAliasDeclaration' || stmt.type === 'TSInterfaceDeclaration') {
      const sym = makeSymbol({
        name: stmt.id.name,
        file,
        kind: stmt.type === 'TSTypeAliasDeclaration' ? 'typeAlias' : 'interface',
        declare: true,
        node: stmt,
        idNode: stmt.id,
        exported,
      });
      moduleScope.types.set(stmt.id.name, sym);
      byDeclNode.set(stmt, sym);
      byDeclNode.set(stmt.id, sym);
      if (exported) namedTypeExports.set(stmt.id.name, { symbol: sym, localName: stmt.id.name, isType: true });
      return;
    }
    if (stmt.type === 'TSEnumDeclaration' && stmt.id) {
      const sym = makeSymbol({
        name: stmt.id.name,
        file,
        kind: 'enum',
        declare: Boolean(stmt.declare || file.isDeclarationFile),
        node: stmt,
        idNode: stmt.id,
        exported,
      });
      moduleScope.values.set(stmt.id.name, sym);
      moduleScope.types.set(stmt.id.name, sym);
      byDeclNode.set(stmt, sym);
      byDeclNode.set(stmt.id, sym);
      if (exported) namedExports.set(stmt.id.name, { symbol: sym, localName: stmt.id.name, isType: false });
    }
  };

  for (const stmt of file.body) {
    if (stmt.type === 'ExportNamedDeclaration') {
      if (stmt.declaration) registerTopStatement(stmt.declaration, true, false);
    } else if (stmt.type === 'ExportDefaultDeclaration') {
      if (stmt.declaration && (stmt.declaration.type === 'FunctionDeclaration' || stmt.declaration.type === 'ClassDeclaration')) {
        if (stmt.declaration.id) registerTopStatement(stmt.declaration, false, true);
        else defaultExport = { declaration: stmt.declaration };
      }
    } else if (stmt.type === 'ExportAllDeclaration') {
      exportAlls.push({ source: stmt.source.value, isType: stmt.exportKind === 'type', exportedName: stmt.exported ? (stmt.exported.name ?? stmt.exported.value) : null });
    } else {
      registerTopStatement(stmt, false, false);
    }
  }

  // Register `export { A as B }` and `export default expr` after module declarations exist.
  for (const stmt of file.body) {
    if (stmt.type === 'ExportNamedDeclaration' && !stmt.declaration) {
      const reexportSource = stmt.source?.value ?? null;
      for (const spec of stmt.specifiers) {
        const localName = spec.local.type === 'Identifier' ? spec.local.name : spec.local.value;
        const exportedName = spec.exported.type === 'Identifier' ? spec.exported.name : spec.exported.value;
        const isType = stmt.exportKind === 'type' || spec.exportKind === 'type';
        if (reexportSource) {
          const entry = { reexportSource, importedName: localName, isType, node: spec };
          if (!isType) namedExports.set(exportedName, entry);
          namedTypeExports.set(exportedName, entry);
        } else {
          const valSym = !isType ? moduleScope.values.get(localName) : undefined;
          const tySym = moduleScope.types.get(localName);
          if (valSym) {
            if (exportedName === 'default') { valSym.defaultExport = true; defaultExport = { symbol: valSym, declaration: valSym.node }; }
            else { valSym.exported = true; namedExports.set(exportedName, { symbol: valSym, localName, isType: false }); }
            byDeclNode.set(spec, valSym);
            byDeclNode.set(spec.local, valSym);
            byDeclNode.set(spec.exported, valSym);
          }
          if (tySym) {
            namedTypeExports.set(exportedName, { symbol: tySym, localName, isType: true });
          }
        }
      }
    } else if (stmt.type === 'ExportDefaultDeclaration' && !defaultExport) {
      if (stmt.declaration.type === 'Identifier') {
        const sym = moduleScope.values.get(stmt.declaration.name);
        if (sym) sym.defaultExport = true;
        defaultExport = { symbol: sym, expression: stmt.declaration };
      } else {
        defaultExport = { expression: stmt.declaration };
      }
    }
  }

  // Pass 2: Pre-populate block/function declarations and resolve every reference in lexical scope.
  const collectBlockDeclarations = (statements, blockScope) => {
    const fnScope = blockScope.functionOrModuleScope();
    for (const stmt of statements) {
      if ((stmt.type === 'FunctionDeclaration' || stmt.type === 'TSDeclareFunction') && stmt.id) {
        const sym = makeSymbol({ name: stmt.id.name, file, kind: 'function', declare: Boolean(stmt.declare), node: stmt, idNode: stmt.id });
        blockScope.values.set(stmt.id.name, sym);
        byDeclNode.set(stmt, sym);
        byDeclNode.set(stmt.id, sym);
      } else if (stmt.type === 'ClassDeclaration' && stmt.id) {
        const sym = makeSymbol({ name: stmt.id.name, file, kind: 'class', declare: Boolean(stmt.declare), node: stmt, idNode: stmt.id });
        blockScope.values.set(stmt.id.name, sym);
        blockScope.types.set(stmt.id.name, sym);
        byDeclNode.set(stmt, sym);
        byDeclNode.set(stmt.id, sym);
      } else if (stmt.type === 'VariableDeclaration') {
        const target = stmt.kind === 'var' ? fnScope : blockScope;
        for (const declarator of stmt.declarations) {
          bindPattern(declarator.id, target, {
            file,
            kind: 'variable',
            varKind: stmt.kind,
            declare: Boolean(stmt.declare),
            node: declarator,
            initializer: declarator.init,
            typeAnnotation: declarator.id.typeAnnotation?.typeAnnotation ?? null,
          }, [], [], byDeclNode);
        }
      } else if (stmt.type === 'TSTypeAliasDeclaration' || stmt.type === 'TSInterfaceDeclaration') {
        const sym = makeSymbol({ name: stmt.id.name, file, kind: stmt.type === 'TSTypeAliasDeclaration' ? 'typeAlias' : 'interface', declare: true, node: stmt, idNode: stmt.id });
        blockScope.types.set(stmt.id.name, sym);
        byDeclNode.set(stmt, sym);
        byDeclNode.set(stmt.id, sym);
      }
    }
  };

  const walk = (node, scope, inType = false) => {
    if (!node) return;
    if (isFunctionLike(node)) {
      const fnScope = new Scope(scope, 'function');
      if (node.type === 'FunctionExpression' && node.id) {
        const sym = makeSymbol({ name: node.id.name, file, kind: 'function', node, idNode: node.id });
        fnScope.values.set(node.id.name, sym);
        byDeclNode.set(node.id, sym);
      }
      node.params.forEach((param, paramIndex) => {
        const unwrapped = param.type === 'TSParameterProperty' ? param.parameter : param;
        const outerType = unwrapped.typeAnnotation?.typeAnnotation ?? param.typeAnnotation?.typeAnnotation ?? null;
        bindPattern(param, fnScope, {
          file,
          kind: 'parameter',
          node: param,
          fn: node,
          paramIndex,
          typeAnnotation: outerType,
        }, [], [], byDeclNode);
      });
      for (const { name } of node.typeParameters?.params ?? []) {
        fnScope.types.set(name.name ?? name, makeSymbol({ name: name.name ?? name, file, kind: 'typeParameter' }));
      }
      if (node.typeParameters) walk(node.typeParameters, fnScope, true);
      for (const param of node.params) walk(param, fnScope, inType);
      if (node.returnType) walk(node.returnType, fnScope, true);
      if (node.body) {
        if (node.body.type === 'BlockStatement') {
          collectBlockDeclarations(node.body.body, fnScope);
          for (const stmt of node.body.body) walk(stmt, fnScope, false);
        } else {
          walk(node.body, fnScope, false);
        }
      }
      return;
    }
    if (node.type === 'BlockStatement' || node.type === 'StaticBlock') {
      const blockScope = new Scope(scope, 'block');
      collectBlockDeclarations(node.body, blockScope);
      for (const stmt of node.body) walk(stmt, blockScope, false);
      return;
    }
    if (node.type === 'ForStatement' || node.type === 'ForInStatement' || node.type === 'ForOfStatement') {
      const loopScope = new Scope(scope, 'block');
      const init = node.type === 'ForStatement' ? node.init : node.left;
      if (init?.type === 'VariableDeclaration') {
        const target = init.kind === 'var' ? loopScope.functionOrModuleScope() : loopScope;
        for (const declarator of init.declarations) {
          bindPattern(declarator.id, target, {
            file,
            kind: 'variable',
            varKind: init.kind,
            declare: false,
            node: declarator,
            initializer: declarator.init,
            typeAnnotation: declarator.id.typeAnnotation?.typeAnnotation ?? null,
          }, [], [], byDeclNode);
        }
      }
      forEachChild(node, child => walk(child, loopScope, false));
      return;
    }
    if (node.type === 'SwitchStatement') {
      walk(node.discriminant, scope, false);
      const switchScope = new Scope(scope, 'block');
      for (const c of node.cases) collectBlockDeclarations(c.consequent, switchScope);
      for (const c of node.cases) walk(c, switchScope, false);
      return;
    }
    if (node.type === 'CatchClause') {
      const catchScope = new Scope(scope, 'block');
      if (node.param) {
        bindPattern(node.param, catchScope, { file, kind: 'catch', varKind: 'let', node: node.param }, [], [], byDeclNode);
        walk(node.param, catchScope, false);
      }
      collectBlockDeclarations(node.body.body, catchScope);
      for (const stmt of node.body.body) walk(stmt, catchScope, false);
      return;
    }
    if (node.type === 'ClassDeclaration' || node.type === 'ClassExpression') {
      const classScope = new Scope(scope, 'class');
      if (node.type === 'ClassExpression' && node.id) {
        const sym = makeSymbol({ name: node.id.name, file, kind: 'class', node, idNode: node.id });
        classScope.values.set(node.id.name, sym);
        byDeclNode.set(node.id, sym);
      }
      forEachChild(node, child => walk(child, classScope, isTypeNode(child)));
      return;
    }

    // Track expando property assignments like `Root.Part = Part` so `<Root.Part />` resolves cleanly.
    if (!inType && node.type === 'AssignmentExpression' && node.operator === '=' &&
        node.left.type === 'MemberExpression' && !node.left.computed &&
        node.left.object.type === 'Identifier' && node.left.property.type === 'Identifier') {
      const ownerSym = scope.lookupValue(node.left.object.name);
      if (ownerSym) {
        let memberSym = ownerSym.members.get(node.left.property.name);
        if (!memberSym) {
          memberSym = makeSymbol({
            name: node.left.property.name,
            file,
            kind: 'member',
            owner: ownerSym,
            node: node.left,
            idNode: node.left.property,
          });
          ownerSym.members.set(node.left.property.name, memberSym);
        }
        byDeclNode.set(node.left, memberSym);
        byDeclNode.set(node.left.property, memberSym);
      }
    }

    if (node.type === 'TSTypeQuery') {
      // `typeof B`: `exprName` references a value binding even inside a type annotation!
      const rootId = leftMostEntityName(node.exprName);
      if (rootId) {
        const sym = scope.lookupValue(rootId.name);
        if (sym) refToSymbol.set(rootId, sym);
      }
      if (node.typeArguments) walk(node.typeArguments, scope, true);
      return;
    }

    if (node.type === 'TSTypeReference') {
      const rootId = leftMostEntityName(node.typeName);
      if (rootId && node.typeName.type === 'Identifier') {
        const tySym = scope.lookupType(rootId.name);
        if (tySym) typeRefToSymbol.set(node, tySym);
      }
      if (node.typeArguments) walk(node.typeArguments, scope, true);
      return;
    }

    const nextInType = inType || isTypeNode(node);

    if (!nextInType && node.type === 'Identifier' && !isDeclarationIdentifier(node)) {
      const sym = scope.lookupValue(node.name);
      if (sym) refToSymbol.set(node, sym);
    }

    if (!nextInType && node.type === 'JSXIdentifier') {
      const p = node.parent;
      const isComponentTag = (p?.type === 'JSXOpeningElement' || p?.type === 'JSXClosingElement') && p.name === node && /^[A-Z]/.test(node.name);
      const isMemberRoot = p?.type === 'JSXMemberExpression' && p.object === node;
      if (isComponentTag || isMemberRoot) {
        const sym = scope.lookupValue(node.name);
        if (sym) refToSymbol.set(node, sym);
      }
    }

    forEachChild(node, child => walk(child, scope, nextInType));
  };

  for (const stmt of file.body) walk(stmt, moduleScope, isTypeNode(stmt));

  const info = {
    moduleScope,
    refToSymbol,
    typeRefToSymbol,
    byDeclNode,
    namedExports,
    namedTypeExports,
    exportAlls,
    defaultExport,
  };
  scopeCache.set(file, info);
  return info;
}

function leftMostEntityName(node) {
  while (node && (node.type === 'TSQualifiedName' || node.type === 'MemberExpression' || node.type === 'JSXMemberExpression')) {
    node = node.left ?? node.object;
  }
  return node?.type === 'Identifier' || node?.type === 'JSXIdentifier' ? node : undefined;
}

const canonicalPath = p => process.platform === 'win32' ? resolve(p).toLowerCase() : resolve(p);

const resolverCache = new Map();
function getResolver(tsconfigPath) {
  const key = tsconfigPath ?? '';
  let rf = resolverCache.get(key);
  if (!rf) {
    rf = new ResolverFactory({
      extensions: ['.tsx', '.ts', '.mts', '.cts', '.d.ts', '.d.mts', '.d.cts', '.jsx', '.js', '.mjs', '.cjs'],
      extensionAlias: {
        '.js': ['.ts', '.tsx', '.d.ts', '.js'],
        '.jsx': ['.tsx', '.jsx'],
        '.mjs': ['.mts', '.d.mts', '.mjs'],
        '.cjs': ['.cts', '.d.cts', '.cjs'],
      },
      conditionNames: ['types', 'import', 'default'],
      ...(tsconfigPath ? { tsconfig: { configFile: tsconfigPath, references: 'auto' } } : {}),
    });
    resolverCache.set(key, rf);
  }
  return rf;
}

const diskFileCache = new Map();
function loadDiskSource(absPath) {
  let st;
  try { st = statSync(absPath); } catch { return undefined; }
  if (!st.isFile()) return undefined;
  const mtimeMs = st.mtimeMs;
  const cached = diskFileCache.get(absPath);
  if (cached && cached.mtimeMs === mtimeMs) return cached.file;
  let text;
  try { text = readFileSync(absPath, 'utf8'); } catch { return undefined; }
  const file = parseSource(absPath, text);
  if (diskFileCache.size >= 512) diskFileCache.delete(diskFileCache.keys().next().value);
  diskFileCache.set(absPath, { mtimeMs, file });
  return file;
}

const RELATIVE_EXT_PRIORITY = [
  '', '.tsx', '.ts', '.mts', '.cts', '.d.ts', '.d.mts', '.d.cts',
  '.jsx', '.js', '.mjs', '.cjs',
  '/index.tsx', '/index.ts', '/index.mts', '/index.cts', '/index.d.ts', '/index.d.mts', '/index.d.cts',
  '/index.jsx', '/index.js', '/index.mjs', '/index.cjs',
];

function preferCompanionDeclaration(filePath, filesByPath) {
  let dtsPath;
  if (/\.(jsx|js)$/.test(filePath)) dtsPath = filePath.replace(/\.(jsx|js)$/, '.d.ts');
  else if (filePath.endsWith('.mjs')) dtsPath = filePath.slice(0, -4) + '.d.mts';
  else if (filePath.endsWith('.cjs')) dtsPath = filePath.slice(0, -4) + '.d.cts';
  if (!dtsPath) return undefined;
  return filesByPath.get(canonicalPath(dtsPath)) ?? loadDiskSource(dtsPath);
}

const BUILTIN_RECORD_LIKE = new Set(['Record']);
const BUILTIN_PASSTHROUGH_WRAPPERS = new Set(['Partial', 'Required', 'Readonly']);

class OxcChecker {
  constructor(files, { noResolve = false, rootDirs = [], tsconfigPath } = {}) {
    this.noResolve = noResolve;
    this.rootDirs = rootDirs.map(dir => resolve(dir));
    this.tsconfigPath = tsconfigPath;
    this.filesByPath = new Map();
    for (const file of files) {
      this.filesByPath.set(canonicalPath(file.fileName), file);
    }
    this.moduleResolutionCache = new Map();
  }

  resolveModuleFile(fromFile, specifier) {
    if (this.noResolve || !specifier) return undefined;
    const fromDir = dirname(resolve(fromFile.fileName));
    const cacheKey = `${fromDir}\0${specifier}`;
    if (this.moduleResolutionCache.has(cacheKey)) return this.moduleResolutionCache.get(cacheKey);

    let resolvedFile;
    // 1. Check in-memory files first (zero syscalls); only probe companion .d.ts when hit is untyped JS.
    if (specifier.startsWith('.')) {
      const base = resolve(fromDir, specifier);
      const candidates = [];
      if (/\.(m|c)?jsx?$/.test(base)) {
        const stem = base.replace(/\.(m|c)?jsx?$/, '');
        if (base.endsWith('.mjs')) candidates.push(`${stem}.mts`, `${stem}.d.mts`, base);
        else if (base.endsWith('.cjs')) candidates.push(`${stem}.cts`, `${stem}.d.cts`, base);
        else candidates.push(`${stem}.ts`, `${stem}.tsx`, `${stem}.d.ts`, base);
      } else {
        for (const ext of RELATIVE_EXT_PRIORITY) candidates.push(base + ext);
      }
      for (const cand of candidates) {
        const hit = this.filesByPath.get(canonicalPath(cand));
        if (hit) {
          resolvedFile = preferCompanionDeclaration(hit.fileName, this.filesByPath) ?? hit;
          break;
        }
      }
    }
    // 2. Oxc native ResolverFactory (handles package.json exports, node_modules, tsconfig paths & extends).
    if (!resolvedFile) {
      const rf = getResolver(this.tsconfigPath);
      const tryResolveIn = dir => {
        const res = rf.sync(dir, specifier);
        if (res?.path) {
          return preferCompanionDeclaration(res.path, this.filesByPath) ??
            this.filesByPath.get(canonicalPath(res.path)) ??
            loadDiskSource(res.path);
        }
        return undefined;
      };
      resolvedFile = tryResolveIn(fromDir);
      // 3. `rootDirs` fallback (e.g. `.lingxia/types` generated `./$types.d.ts` beside `pages/...`).
      if (!resolvedFile && specifier.startsWith('.') && this.rootDirs.length > 1) {
        for (const srcRoot of this.rootDirs) {
          const rel = relative(srcRoot, fromDir);
          if (rel.startsWith('..') || isAbsolute(rel)) continue;
          for (const otherRoot of this.rootDirs) {
            if (otherRoot === srcRoot) continue;
            const candidateDir = join(otherRoot, rel);
            if (!existsSync(candidateDir)) continue;
            resolvedFile = tryResolveIn(candidateDir);
            if (resolvedFile) break;
          }
          if (resolvedFile) break;
        }
      }
    }

    this.moduleResolutionCache.set(cacheKey, resolvedFile);
    return resolvedFile;
  }

  getLocalSymbol(node) {
    if (!node || !node.file) return undefined;
    const scopes = analyzeFileScopes(node.file);
    let sym = scopes.refToSymbol.get(node) ?? scopes.byDeclNode.get(node);
    if (sym) return sym;
    // Member property / JSXMemberExpression property (`Root.Part`, `<Root.Part />`, `ns.Part`, `<ns.Part />`).
    const p = node.parent;
    if ((p?.type === 'MemberExpression' || p?.type === 'JSXMemberExpression') && p.property === node && !p.computed) {
      return this.getLocalSymbol(p);
    }
    if ((node.type === 'MemberExpression' || node.type === 'JSXMemberExpression') && !node.computed) {
      const objSym = this.resolveSymbol(node.object);
      const propName = node.property.name;
      if (objSym?.members?.has(propName)) return objSym.members.get(propName);
      if (objSym?.kind === 'import' && objSym.importKind === 'namespace' && !this.noResolve) {
        const targetFile = this.resolveModuleFile(objSym.file, objSym.source);
        if (targetFile) return this.resolveExport(targetFile, propName, false);
      }
    }
    // Re-export specifier (`export { Part } from './part'`) in `callIndex`.
    if (p?.type === 'ExportSpecifier' && p.parent?.type === 'ExportNamedDeclaration' && p.parent.source) {
      const importedName = p.local.type === 'Identifier' ? p.local.name : p.local.value;
      const targetFile = this.resolveModuleFile(node.file, p.parent.source.value);
      if (targetFile) return this.resolveExport(targetFile, importedName, false);
    }
    return undefined;
  }

  resolveExport(targetFile, exportName, typeSpace = false, onHop = undefined, seen = new Set()) {
    const key = `${targetFile.fileName}\0${typeSpace ? 'T' : 'V'}\0${exportName}`;
    if (seen.has(key)) return undefined;
    seen.add(key);
    const scopes = analyzeFileScopes(targetFile);
    if (exportName === 'default') {
      const def = scopes.defaultExport;
      if (!def) return undefined;
      if (def.symbol) {
        onHop?.(def.symbol);
        return def.symbol.kind === 'import' ? this.followImport(def.symbol, typeSpace, onHop, seen) : def.symbol;
      }
      return undefined;
    }
    const table = typeSpace ? (scopes.namedTypeExports.get(exportName) ?? scopes.namedExports.get(exportName)) : scopes.namedExports.get(exportName);
    if (table) {
      if (table.symbol) {
        onHop?.(table.symbol);
        return table.symbol.kind === 'import' ? this.followImport(table.symbol, typeSpace, onHop, seen) : table.symbol;
      }
      if (table.reexportSource) {
        onHop?.({ file: targetFile });
        const nextFile = this.resolveModuleFile(targetFile, table.reexportSource);
        return nextFile ? this.resolveExport(nextFile, table.importedName, typeSpace, onHop, seen) : undefined;
      }
    }
    for (const star of scopes.exportAlls) {
      if (!typeSpace && star.isType) continue;
      if (star.exportedName && star.exportedName !== exportName) continue;
      const nextFile = this.resolveModuleFile(targetFile, star.source);
      if (!nextFile) continue;
      onHop?.({ file: targetFile });
      const found = star.exportedName
        ? makeSymbol({ name: exportName, file: nextFile, kind: 'namespace', targetFile: nextFile })
        : this.resolveExport(nextFile, exportName, typeSpace, onHop, seen);
      if (found) return found;
    }
    return undefined;
  }

  followImport(importSym, typeSpace = false, onHop = undefined, seen = new Set()) {
    onHop?.(importSym);
    if (this.noResolve) return importSym;
    const targetFile = this.resolveModuleFile(importSym.file, importSym.source);
    if (!targetFile) return importSym;
    if (importSym.importKind === 'namespace') return importSym;
    return this.resolveExport(targetFile, importSym.importedName, typeSpace || importSym.isType, onHop, seen) ?? importSym;
  }

  /** Resolves `node` to its local symbol (without chasing imports), matching `getSymbolAtLocation`. */
  getSymbolAtLocation(node) {
    return this.getLocalSymbol(node);
  }

  /** Resolves `node` through imports and re-exports, invoking `onHop(sym)` for every module crossed. */
  resolveSymbol(node, onHop) {
    const sym = this.getLocalSymbol(node);
    if (!sym) return undefined;
    onHop?.(sym);
    if (sym.kind === 'import') return this.followImport(sym, false, onHop);
    return sym;
  }

  // ---- Structural TypeScript AST Inspector (for spreads, computed key unions, non-callable slots, canvas, and ./$types) ----

  resolveTypeSymbol(name, fromFile, seen = new Set()) {
    const scopes = analyzeFileScopes(fromFile);
    const local = scopes.moduleScope.lookupType(name);
    if (!local) return undefined;
    if (local.kind === 'import') {
      if (this.noResolve) return undefined;
      const targetFile = this.resolveModuleFile(fromFile, local.source);
      if (!targetFile) return undefined;
      return this.resolveExport(targetFile, local.importedName, true, undefined, seen);
    }
    return local;
  }

  /** What the type reference `node` names in its module; nothing for a type that a function around it declares. */
  resolveTypeReference(node, file) {
    const { typeRefToSymbol, moduleScope } = analyzeFileScopes(file);
    const { name } = node.typeName;
    const inner = typeRefToSymbol.get(node);
    return inner && inner !== moduleScope.types.get(name) ? undefined : this.resolveTypeSymbol(name, file);
  }

  /** The value an import of a default export without a name stands for, as if a const held it. */
  unnamedDefault({ file: from, importedName, source }) {
    const file = importedName === 'default' ? this.resolveModuleFile(from, source) : undefined;
    const value = file && analyzeFileScopes(file).defaultExport;
    const initializer = value && !value.symbol ? value.expression ?? value.declaration : undefined;
    return initializer && makeSymbol({ file, kind: 'variable', varKind: 'const', node: initializer, initializer });
  }

  /**
   * Resolves an Oxc TS type AST node (with its owning `file` and optional generic `typeBindings`)
   * into a normalized descriptor:
   * - `{ kind: 'object', props: Map<string, { type, file, bindings }>, indexOnly?: boolean }`
   * - `{ kind: 'literals', values: string[] }`
   * - `{ kind: 'primitive', name: string }`
   * - `{ kind: 'callable' }`
   * - `{ kind: 'any' }` / `{ kind: 'unknown' }` / `{ kind: 'named', name: string }`
   */
  evaluateTypeNode(typeNode, file = typeNode?.file, bindings = new Map(), seen = new Set()) {
    if (!typeNode || seen.has(typeNode)) return undefined;
    while (typeNode.type === 'TSParenthesizedType' || typeNode.type === 'TSOptionalType') typeNode = typeNode.typeAnnotation;
    switch (typeNode.type) {
      case 'TSAnyKeyword':
        return { kind: 'any', name: 'any' };
      case 'TSUnknownKeyword':
        return { kind: 'unknown', name: 'unknown' };
      case 'TSObjectKeyword':
        return { kind: 'object', props: new Map(), indexOnly: true, name: 'object' };
      case 'TSStringKeyword':
        return { kind: 'primitive', name: 'string' };
      case 'TSNumberKeyword':
        return { kind: 'primitive', name: 'number' };
      case 'TSBooleanKeyword':
        return { kind: 'primitive', name: 'boolean' };
      case 'TSVoidKeyword':
        return { kind: 'primitive', name: 'void' };
      case 'TSUndefinedKeyword':
        return { kind: 'primitive', name: 'undefined' };
      case 'TSNullKeyword':
        return { kind: 'primitive', name: 'null' };
      case 'TSNeverKeyword':
        return { kind: 'primitive', name: 'never' };
      case 'TSFunctionType':
      case 'TSConstructorType':
        return { kind: 'callable' };
      case 'TSLiteralType': {
        const lit = typeNode.literal;
        if (isStringLike(lit)) return { kind: 'literals', values: [stringValue(lit)] };
        if (isNumericLiteral(lit)) return { kind: 'literals', values: [String(lit.value)] };
        if (lit.type === 'UnaryExpression' && lit.operator === '-' && isNumericLiteral(lit.argument)) {
          return { kind: 'literals', values: [String(-lit.argument.value)] };
        }
        if (isBooleanLiteral(lit)) return { kind: 'primitive', name: String(lit.value) };
        return undefined;
      }
      case 'TSUnionType': {
        const parts = typeNode.types.map(part => this.evaluateTypeNode(part, file, bindings, seen));
        if (parts.every(part => part?.kind === 'literals')) {
          return { kind: 'literals', values: [...new Set(parts.flatMap(p => p.values))] };
        }
        return { kind: 'union', parts };
      }
      case 'TSIntersectionType': {
        const props = new Map();
        for (const part of typeNode.types) {
          const inner = this.evaluateTypeNode(part, file, bindings, seen);
          if (inner?.kind === 'object') for (const [k, v] of inner.props) props.set(k, v);
        }
        return { kind: 'object', props };
      }
      case 'TSTypeLiteral':
      case 'TSInterfaceBody': {
        const members = typeNode.type === 'TSTypeLiteral' ? typeNode.members : typeNode.body;
        const props = new Map();
        let callable = false;
        for (const m of members) {
          if (m.type === 'TSCallSignatureDeclaration' || m.type === 'TSConstructSignatureDeclaration') callable = true;
          if (m.type === 'TSPropertySignature' || m.type === 'TSMethodSignature') {
            const name = propKeyName(m.key, m.computed);
            if (name !== undefined) {
              props.set(name, {
                typeNode: m.type === 'TSMethodSignature' ? { type: 'TSFunctionType' } : m.typeAnnotation?.typeAnnotation,
                file,
                bindings,
              });
            }
          }
        }
        if (callable && props.size === 0) return { kind: 'callable' };
        return { kind: 'object', props, callable };
      }
      case 'TSTypeOperator': {
        if (typeNode.operator === 'keyof') {
          const target = this.evaluateTypeNode(typeNode.typeAnnotation, file, bindings, seen);
          if (target?.kind === 'object' && !target.indexOnly && target.props.size > 0) {
            return { kind: 'literals', values: [...target.props.keys()] };
          }
        }
        if (typeNode.operator === 'readonly') return this.evaluateTypeNode(typeNode.typeAnnotation, file, bindings, seen);
        return undefined;
      }
      case 'TSTypeQuery': {
        const rootId = leftMostEntityName(typeNode.exprName);
        if (!rootId) return undefined;
        return this.evaluateExpressionType(rootId, new Set(seen).add(typeNode));
      }
      case 'TSTypeReference': {
        const name = typeNode.typeName.type === 'Identifier' ? typeNode.typeName.name : undefined;
        if (!name) return undefined;
        if (bindings.has(name)) return bindings.get(name);
        if (name === 'Function') return { kind: 'callable' };
        const typeArgs = typeNode.typeArguments?.params ?? [];
        if (BUILTIN_RECORD_LIKE.has(name)) {
          const keyType = typeArgs[0] && this.evaluateTypeNode(typeArgs[0], file, bindings, seen);
          const valNode = typeArgs[1];
          if (keyType?.kind === 'literals') {
            const props = new Map(keyType.values.map(k => [k, { typeNode: valNode, file, bindings }]));
            return { kind: 'object', props };
          }
          return { kind: 'object', props: new Map(), indexOnly: true, name };
        }
        if (BUILTIN_PASSTHROUGH_WRAPPERS.has(name) && typeArgs[0]) {
          return this.evaluateTypeNode(typeArgs[0], file, bindings, seen);
        }
        const tySym = file ? this.resolveTypeReference(typeNode, file) : undefined;
        if (!tySym?.node) return { kind: 'named', name };
        const nextSeen = new Set(seen).add(typeNode).add(tySym.node);
        const nextBindings = new Map();
        const params = tySym.node.typeParameters?.params ?? [];
        params.forEach((param, idx) => {
          const argNode = typeArgs[idx] ?? param.default;
          if (argNode) {
            const evaluated = this.evaluateTypeNode(argNode, typeArgs[idx] ? file : tySym.file, bindings, nextSeen);
            if (evaluated) nextBindings.set(param.name.name ?? param.name, evaluated);
          }
        });
        if (tySym.node.type === 'TSTypeAliasDeclaration') {
          const res = this.evaluateTypeNode(tySym.node.typeAnnotation, tySym.file, nextBindings, nextSeen);
          return res ? { ...res, aliasName: name } : { kind: 'named', name };
        }
        if (tySym.node.type === 'TSInterfaceDeclaration') {
          const body = this.evaluateTypeNode(tySym.node.body, tySym.file, nextBindings, nextSeen);
          const props = new Map(body?.props ?? []);
          for (const ext of tySym.node.extends ?? []) {
            if (ext.expression.type === 'Identifier') {
              const parentRef = { type: 'TSTypeReference', typeName: ext.expression, typeArguments: ext.typeArguments, file: tySym.file };
              const parentEval = this.evaluateTypeNode(parentRef, tySym.file, nextBindings, nextSeen);
              if (parentEval?.kind === 'object') {
                for (const [k, v] of parentEval.props) if (!props.has(k)) props.set(k, v);
              }
            }
          }
          return { kind: 'object', props, name };
        }
        return { kind: 'named', name };
      }
      default:
        return undefined;
    }
  }

  evaluateExpressionType(expr, seen = new Set()) {
    if (!expr || seen.has(expr)) return undefined;
    while (expr.type === 'ParenthesizedExpression' || expr.type === 'TSNonNullExpression') expr = expr.expression;
    if (expr.type === 'TSAsExpression' || expr.type === 'TSTypeAssertion') {
      return this.evaluateTypeNode(expr.typeAnnotation, expr.file, new Map(), seen);
    }
    if (expr.type === 'TSSatisfiesExpression') {
      return this.evaluateExpressionType(expr.expression, seen) ?? this.evaluateTypeNode(expr.typeAnnotation, expr.file, new Map(), seen);
    }
    if (isStringLike(expr)) return { kind: 'literals', values: [stringValue(expr)] };
    if (isNumericLiteral(expr)) return { kind: 'literals', values: [String(expr.value)] };
    if (isBooleanLiteral(expr)) return { kind: 'primitive', name: 'boolean' };
    if (expr.type === 'ObjectExpression') {
      const props = new Map();
      for (const prop of expr.properties) {
        if (prop.type === 'SpreadElement') {
          const inner = this.evaluateExpressionType(prop.argument, new Set(seen).add(expr));
          for (const part of inner?.kind === 'union' ? inner.parts : [inner]) {
            if (part?.kind === 'object') for (const [k, v] of part.props) props.set(k, v);
          }
        } else if (prop.type === 'Property') {
          const name = propKeyName(prop.key, prop.computed);
          if (name !== undefined) props.set(name, { expr: prop.value });
        }
      }
      return { kind: 'object', props };
    }
    // `x && {…}` and `x ? {…} : {…}`: only what an object on either side names.
    if (expr.type === 'LogicalExpression' || expr.type === 'ConditionalExpression') {
      const sides = expr.type === 'ConditionalExpression' ? [expr.consequent, expr.alternate] : expr.operator === '&&' ? [expr.right] : [expr.left, expr.right];
      const parts = sides.map(side => this.evaluateExpressionType(side, new Set(seen).add(expr)))
        .flatMap(side => (side?.kind === 'union' ? side.parts : [side])).filter(side => side?.kind === 'object');
      return parts.length ? { kind: 'union', parts } : undefined;
    }
    if (expr.type === 'Identifier') {
      const sym = this.resolveSymbol(expr);
      if (!sym) return undefined;
      const nextSeen = new Set(seen).add(expr);
      if (sym.typeAnnotation) return this.evaluateTypeNode(sym.typeAnnotation, sym.file, new Map(), nextSeen);
      if (sym.kind === 'binding' && sym.root) {
        let cur = sym.root.typeAnnotation
          ? this.evaluateTypeNode(sym.root.typeAnnotation, sym.root.file, new Map(), nextSeen)
          : sym.root.initializer
            ? this.evaluateExpressionType(sym.root.initializer, nextSeen)
            : undefined;
        for (const step of sym.steps) {
          if (step.kind === 'prop' && cur?.kind === 'object') {
            const entry = cur.props.get(step.key);
            cur = entry?.typeNode
              ? this.evaluateTypeNode(entry.typeNode, entry.file, entry.bindings, nextSeen)
              : entry?.expr
                ? this.evaluateExpressionType(entry.expr, nextSeen)
                : undefined;
          } else if (step.kind === 'restObj' && cur?.kind === 'object') {
            const props = new Map(cur.props);
            for (const ex of step.exclude) props.delete(ex);
            cur = { ...cur, props };
          } else {
            cur = undefined;
            break;
          }
        }
        return cur;
      }
      if (sym.kind === 'variable' && sym.varKind === 'const' && sym.initializer) {
        return this.evaluateExpressionType(sym.initializer, nextSeen);
      }
      return undefined;
    }
    if (expr.type === 'MemberExpression' && !expr.computed) {
      const owner = this.evaluateExpressionType(expr.object, new Set(seen).add(expr));
      if (owner?.kind === 'object') {
        const entry = owner.props.get(expr.property.name);
        if (entry?.typeNode) return this.evaluateTypeNode(entry.typeNode, entry.file, entry.bindings, seen);
        if (entry?.expr) return this.evaluateExpressionType(entry.expr, seen);
      }
      return undefined;
    }
    if (expr.type === 'CallExpression') {
      const callee = unwrapExpression(expr.callee);
      if (callee?.type === 'Identifier') {
        const sym = this.resolveSymbol(callee);
        const fn = sym?.kind === 'function' ? sym.node : (sym?.kind === 'variable' && sym.varKind === 'const' && isFunctionLike(unwrapExpression(sym.initializer))) ? unwrapExpression(sym.initializer) : undefined;
        if (fn?.returnType?.typeAnnotation) {
          return this.evaluateTypeNode(fn.returnType.typeAnnotation, sym.file, new Map(), new Set(seen).add(expr));
        }
      }
    }
    return undefined;
  }

  /** Named properties explicitly declared on `expr` (excluding index signatures like `Record<string, …>`). */
  declaredPropertyNames(expr) {
    const ty = this.evaluateExpressionType(expr);
    if (!ty) return [];
    if (ty.kind === 'object') return [...ty.props.keys()];
    if (ty.kind === 'union') {
      const names = new Set();
      for (const part of ty.parts) if (part?.kind === 'object') for (const k of part.props.keys()) names.add(k);
      return [...names];
    }
    return [];
  }

  /** String/number literal keys `expr`'s declared type permits, or `undefined` when unbounded. */
  literalTypeKeys(expr) {
    const ty = this.evaluateExpressionType(expr);
    return ty?.kind === 'literals' ? ty.values : undefined;
  }

  /** Pretty-prints simple resolved primitive/named types (for type-resolution verification tests). */
  typeStringAt(expr) {
    const ty = this.evaluateExpressionType(expr);
    if (!ty) return 'any';
    if (ty.kind === 'primitive' || ty.kind === 'any' || ty.kind === 'unknown' || ty.kind === 'named') return ty.name;
    if (ty.kind === 'literals') return ty.values.map(v => JSON.stringify(v)).join(' | ');
    if (ty.kind === 'callable') return 'Function';
    if (ty.kind === 'object') return ty.name ?? 'object';
    return 'unknown';
  }

  /** Whether `argNode` is passed to a parameter explicitly typed as a non-callable value (e.g. `unknown`, `object`). */
  isNonCallableArgument(callExpr, argNode) {
    const argIndex = callExpr.arguments.indexOf(argNode);
    if (argIndex < 0) return false;
    const callee = unwrapExpression(callExpr.callee);
    if (callee?.type === 'Identifier') {
      const sym = this.resolveSymbol(callee);
      const fn = sym?.kind === 'function' ? sym.node : (sym?.kind === 'variable' && sym.varKind === 'const' && isFunctionLike(unwrapExpression(sym.initializer))) ? unwrapExpression(sym.initializer) : undefined;
      const param = fn?.params?.[argIndex];
      const rawParam = param?.type === 'TSParameterProperty' ? param.parameter : param;
      const typeAnn = rawParam?.typeAnnotation?.typeAnnotation ?? (rawParam?.type === 'AssignmentPattern' ? rawParam.left.typeAnnotation?.typeAnnotation : undefined);
      if (!typeAnn) return false;
      const ty = this.evaluateTypeNode(typeAnn, sym.file);
      return Boolean(ty && ty.kind !== 'any' && ty.kind !== 'callable' && ty.kind !== 'union' && !(ty.kind === 'object' && ty.callable));
    }
    return false;
  }

  /** Whether `expr` statically names a View `CanvasContext` or `CanvasGradient`. */
  isCanvasTarget(expr, expectedNames) {
    expr = unwrapExpression(expr);
    if (!expr) return false;
    const ty = this.evaluateExpressionType(expr);
    const typeName = ty?.name ?? ty?.aliasName;
    if (typeName && expectedNames.includes(typeName)) return true;
    if (expr.type === 'Identifier') {
      const sym = this.resolveSymbol(expr);
      // 1st parameter of `<canvas paint={ctx => …} paintFrame={ctx => …}/>` or `pad.draw(ctx => …)` / `pad.append(ctx => …)`.
      if (sym?.kind === 'parameter' && sym.paramIndex === 0 && expectedNames.includes('CanvasContext')) {
        const fn = sym.fn;
        const container = fn?.parent;
        if (container?.type === 'JSXExpressionContainer' && container.parent?.type === 'JSXAttribute') {
          const attrName = jsxAttrName(container.parent);
          const opening = container.parent.parent;
          if ((attrName === 'paint' || attrName === 'paintFrame') && opening?.type === 'JSXOpeningElement' && jsxTagNameText(opening.name) === 'canvas') {
            return true;
          }
        }
      }
      // `const g = ctx.createLinearGradient(…)` / `createRadialGradient` / `createConicGradient`.
      if (sym?.kind === 'variable' && sym.varKind === 'const' && sym.initializer && expectedNames.includes('CanvasGradient')) {
        return this.isCanvasTarget(sym.initializer, expectedNames);
      }
    }
    if (expr.type === 'CallExpression' && expr.callee.type === 'MemberExpression' && !expr.callee.computed &&
        ['createLinearGradient', 'createRadialGradient', 'createConicGradient'].includes(expr.callee.property.name) &&
        expectedNames.includes('CanvasGradient')) {
      return this.isCanvasTarget(expr.callee.object, ['CanvasContext']);
    }
    return false;
  }
}

export function sourceChecker(file) {
  return new OxcChecker([file], { noResolve: true });
}

export function moduleChecker(files, extra = {}) {
  return new OxcChecker(files, { noResolve: false, ...extra });
}
