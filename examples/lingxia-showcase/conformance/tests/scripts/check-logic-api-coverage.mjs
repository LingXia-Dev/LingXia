import fs from 'node:fs';
import path from 'node:path';
import process from 'node:process';
import ts from 'typescript';
import {
  LX_RETURNED_OBJECT_SURFACES,
  LX_RUNTIME_SURFACES,
} from '@lingxia/test/runner';
import manifest from '../logic-api-coverage.mjs';
import { platforms } from './full-report.mjs';

const root = path.resolve(import.meta.dirname, '../..');
// The Logic it checks is the showcase's; the specs live here.
const showcase = path.resolve(root, '../lxapp');

function program(configPath) {
  const parsed = ts.getParsedCommandLineOfConfigFile(configPath, {}, {
    ...ts.sys,
    onUnRecoverableConfigFileDiagnostic(diagnostic) {
      throw new Error(ts.flattenDiagnosticMessageText(diagnostic.messageText, '\n'));
    },
  });
  if (!parsed) throw new Error(`Cannot read ${configPath}`);
  // The scan walks up through `parent`, which only a host asked for it sets.
  const host = ts.createCompilerHost(parsed.options, true);
  return ts.createProgram({ rootNames: parsed.fileNames, options: parsed.options, host });
}

// The Logic project holds the page sources; the tests project holds the specs.
const programs = [
  program(path.join(showcase, '.lingxia/tsconfig.logic.json')),
  program(path.join(root, 'tests/tsconfig.json')),
];

// The checker of the program the file last read came from.
let checker;

function sourceFile(file) {
  for (const candidate of programs) {
    const ast = candidate.getSourceFile(file);
    if (ast) {
      checker = candidate.getTypeChecker();
      return ast;
    }
  }
  throw new Error(`TypeScript project does not contain ${file}`);
}

// The local names `lx` is imported under from '@lingxia/logic' in this file.
let lxNames = new Set();

function importedLxNames(ast) {
  const names = new Set();
  for (const statement of ast.statements) {
    if (!ts.isImportDeclaration(statement)
      || !ts.isStringLiteral(statement.moduleSpecifier)
      || statement.moduleSpecifier.text !== '@lingxia/logic') continue;
    const bindings = statement.importClause?.namedBindings;
    if (!bindings || !ts.isNamedImports(bindings)) continue;
    for (const element of bindings.elements) {
      if ((element.propertyName ?? element.name).text === 'lx') names.add(element.name.text);
    }
  }
  return names;
}

function logicSource(file) {
  const ast = sourceFile(file);
  lxNames = importedLxNames(ast);
  return ast;
}

function logicFiles() {
  const pages = path.join(showcase, 'pages');
  return [
    path.join(showcase, 'lxapp.ts'),
    ...fs.readdirSync(pages, { withFileTypes: true })
      .filter((entry) => entry.isDirectory())
      .flatMap(({ name }) => fs.readdirSync(path.join(pages, name))
        .filter((file) => file.endsWith('.ts') && !file.endsWith('.d.ts'))
        .map((file) => path.join(pages, name, file))),
  ];
}

function directLxPath(node) {
  const members = [];
  let current = node;
  while (ts.isPropertyAccessExpression(current)) {
    members.unshift(current.name.text);
    current = current.expression;
  }
  return ts.isIdentifier(current) && lxNames.has(current.text)
    ? `lx.${members.join('.')}`
    : null;
}

// A handle factory is an `lx.*` call, or a member of the `page` a page's setup received.
function factoryPath(node) {
  const lxPath = directLxPath(node);
  if (lxPath) return lxPath;
  return ts.isPropertyAccessExpression(node)
    && ts.isIdentifier(node.expression)
    && node.expression.text === 'page'
    ? `page.${node.name.text}`
    : null;
}

// A `Live` a page follows, or a `derive` reads, is used through its `watch`.
function isWatched(node) {
  const parent = node.parent;
  if (ts.isPropertyAssignment(parent) && parent.initializer === node) {
    const owner = parent.parent.parent;
    return ts.isPropertyAssignment(owner) && owner.name.getText() === 'follow';
  }
  return ts.isArrayLiteralExpression(parent)
    && ts.isCallExpression(parent.parent)
    && parent.parent.arguments[0] === parent
    && ts.isIdentifier(parent.parent.expression)
    && parent.parent.expression.text === 'derive';
}

function scan() {
  const usages = new Map();
  for (const file of logicFiles()) {
    const ast = logicSource(file);
    const visit = (node) => {
      if (ts.isPropertyAccessExpression(node)) {
        const isNestedExpression = ts.isPropertyAccessExpression(node.parent)
          && node.parent.expression === node;
        if (!isNestedExpression) {
          const direct = directLxPath(node);
          const api = direct && isWatched(node) ? `${direct}.watch` : direct;
          if (api) {
            const location = ast.getLineAndCharacterOfPosition(node.getStart(ast));
            const relative = path.relative(showcase, file).replaceAll('\\', '/');
            const refs = usages.get(api) ?? [];
            refs.push(`${relative}:${location.line + 1}`);
            usages.set(api, refs);
          }
        }
      }
      node.forEachChild(visit);
    };
    visit(ast);
  }
  return usages;
}

function unsupportedLxSyntax() {
  const issues = [];
  for (const file of logicFiles()) {
    const ast = logicSource(file);
    const visit = (node) => {
      if (ts.isIdentifier(node)
        && lxNames.has(node.text)
        && !ts.isImportSpecifier(node.parent)
        && !(ts.isPropertyAccessExpression(node.parent) && node.parent.expression === node)
        && !(ts.isQualifiedName(node.parent) && node.parent.left === node)) {
        const location = ast.getLineAndCharacterOfPosition(node.getStart(ast));
        issues.push(`${path.relative(showcase, file).replaceAll('\\', '/')}:${location.line + 1}`);
      }
      node.forEachChild(visit);
    };
    visit(ast);
  }
  return issues;
}

const objectSurfaces = [
  ...LX_RETURNED_OBJECT_SURFACES,
  ...LX_RUNTIME_SURFACES
    .filter(({ expression, layer, name }) => layer === 'logic' && name !== 'lx' && expression.endsWith('()'))
    .map((surface) => ({ ...surface, factory: surface.expression.slice(0, -2) })),
];
const surfacesByFactory = new Map();
for (const surface of objectSurfaces) {
  const entries = surfacesByFactory.get(surface.factory) ?? [];
  entries.push(surface);
  surfacesByFactory.set(surface.factory, entries);
}

function unwrapExpression(node) {
  let current = node;
  while (ts.isAwaitExpression(current)
    || ts.isParenthesizedExpression(current)
    || ts.isAsExpression(current)
    || ts.isNonNullExpression(current)) {
    current = current.expression;
  }
  return current;
}

function receiverKey(node, ast) {
  const current = unwrapExpression(node);
  if (ts.isIdentifier(current)) return current.text;
  if (ts.isPropertyAccessExpression(current)
    && (current.expression.kind === ts.SyntaxKind.ThisKeyword || ts.isIdentifier(current.expression))) {
    return current.getText(ast);
  }
  return null;
}

// A page's helpers are called as `helpers.load()` or `load()`: the method name
// alone says which handle comes back.
function methodName(node) {
  const current = unwrapExpression(node);
  if (ts.isPropertyAccessExpression(current)) return current.name.text;
  if (ts.isIdentifier(current)) return current.text;
  return null;
}

// Each handle's declared type, from the `@lingxia/logic` declarations the checker loaded.
const surfaceTypes = new WeakMap();
function declaredSurfaces() {
  let types = surfaceTypes.get(checker);
  if (types) return types;
  types = new Map();
  for (const file of programs.flatMap((candidate) => candidate.getSourceFiles())) {
    if (!/(?:lingxia-logic|@lingxia\/logic)\/(?:src\/generated\/logic\.ts|dist\/generated\/logic\.d\.ts)$/.test(file.fileName.replaceAll('\\', '/'))) continue;
    const module = checker.getSymbolAtLocation(file);
    for (const symbol of module ? checker.getExportsOfModule(module) : []) {
      if (objectSurfaces.some(({ name }) => name === symbol.getName())) types.set(symbol.getName(), checker.getDeclaredTypeOfSymbol(symbol));
    }
  }
  surfaceTypes.set(checker, types);
  return types;
}

// A receiver whose declared type is a handle, such as a `surface: PageSurface` parameter. A
// union alias (`TabSurface`) loses its name once flattened, so its members match it too.
function typedSurfaces(node) {
  if (!ts.isIdentifier(node) && !ts.isPropertyAccessExpression(node)) return null;
  const type = checker.getNonNullableType(checker.getTypeAtLocation(node));
  const members = type.isUnion() ? type.types : [type];
  const types = declaredSurfaces();
  const surfaces = objectSurfaces.filter(({ name }) => members.some((member) => {
    if ((member.aliasSymbol ?? member.getSymbol())?.getName() === name) return true;
    const declared = types.get(name);
    return Boolean(declared?.isUnion()) && declared.types.includes(member);
  }));
  return surfaces.length ? surfaces : null;
}

function scanReturnedObjects() {
  const usages = new Map();
  for (const file of logicFiles()) {
    const ast = logicSource(file);
    const aliases = new Map();
    const methodReturns = new Map();

    // The content source is the function now, so the factory path alone says
    // which handle comes back — no spec-shape guessing.
    const factorySurfaces = (expression) => {
      const current = unwrapExpression(expression);
      if (!ts.isCallExpression(current)) return null;
      const factory = factoryPath(current.expression);
      return factory ? surfacesByFactory.get(factory) ?? null : null;
    };
    const traced = (expression) => {
      const direct = factorySurfaces(expression);
      if (direct) return direct;
      const current = unwrapExpression(expression);
      const key = receiverKey(current, ast);
      if (key && aliases.has(key)) return aliases.get(key);
      if (ts.isCallExpression(current)) {
        const method = methodName(current.expression);
        if (method && methodReturns.has(method)) return methodReturns.get(method);
      }
      return null;
    };
    // Where the value came from, and what its declared type says it is.
    const inferred = (expression) => {
      const found = [...new Set([...(traced(expression) ?? []), ...(typedSurfaces(unwrapExpression(expression)) ?? [])])];
      return found.length ? found : null;
    };
    const assign = (target, value) => {
      const key = receiverKey(target, ast);
      const surfaces = inferred(value);
      if (key && surfaces) aliases.set(key, surfaces);
    };
    // What a function hands back: its `return`s, or an arrow's expression body.
    const learnReturns = (name, body) => {
      if (!body) return;
      if (!ts.isBlock(body)) {
        const surfaces = inferred(body);
        if (surfaces) methodReturns.set(name, surfaces);
        return;
      }
      const inspectReturn = (candidate) => {
        if (ts.isReturnStatement(candidate) && candidate.expression) {
          const surfaces = inferred(candidate.expression);
          if (surfaces) methodReturns.set(name, surfaces);
        }
        // A nested function's returns are its own.
        if (!ts.isFunctionLike(candidate)) candidate.forEachChild(inspectReturn);
      };
      inspectReturn(body);
    };
    const functionBody = (node) => (node && (ts.isFunctionExpression(node) || ts.isArrowFunction(node)) ? node.body : null);
    const assignments = new Set([
      ts.SyntaxKind.EqualsToken,
      ts.SyntaxKind.QuestionQuestionEqualsToken,
      ts.SyntaxKind.BarBarEqualsToken,
      ts.SyntaxKind.AmpersandAmpersandEqualsToken,
    ]);

    for (let pass = 0; pass < 3; pass += 1) {
      const discover = (node) => {
        if (ts.isVariableDeclaration(node) && node.initializer) {
          assign(node.name, node.initializer);
          if (ts.isIdentifier(node.name)) learnReturns(node.name.text, functionBody(node.initializer));
        }
        if (ts.isBinaryExpression(node) && assignments.has(node.operatorToken.kind)) {
          assign(node.left, node.right);
          const name = methodName(node.left);
          if (name) learnReturns(name, functionBody(unwrapExpression(node.right)));
        }
        if ((ts.isMethodDeclaration(node) || ts.isFunctionDeclaration(node)) && node.name) {
          learnReturns(node.name.getText(ast).replaceAll(/["']/g, ''), node.body);
        }
        if (ts.isPropertyAssignment(node)) {
          learnReturns(node.name.getText(ast).replaceAll(/["']/g, ''), functionBody(node.initializer));
        }
        if (ts.isCallExpression(node)) {
          const direct = directLxPath(node.expression);
          const receiver = ts.isPropertyAccessExpression(node.expression)
            ? inferred(node.expression.expression)
            : null;
          if (receiver?.some(({ name }) => name === 'UpdateManager')
            && ts.isPropertyAccessExpression(node.expression)
            && node.expression.name.text === 'onUpdateReady') {
            const callback = node.arguments[0];
            if ((ts.isArrowFunction(callback) || ts.isFunctionExpression(callback)) && callback.parameters[0]) {
              aliases.set(callback.parameters[0].name.getText(ast), [
                objectSurfaces.find(({ name }) => name === 'ControlUpdateInfo'),
              ].filter(Boolean));
            }
          }
        }
        node.forEachChild(discover);
      };
      discover(ast);
    }

    const record = (node) => {
      if (ts.isPropertyAccessExpression(node)) {
        const surfaces = inferred(node.expression);
        if (surfaces) {
          for (const surface of surfaces) {
            if (!surface.members.includes(node.name.text)) continue;
            const api = `${surface.name}.${node.name.text}`;
            const location = ast.getLineAndCharacterOfPosition(node.getStart(ast));
            const relative = path.relative(showcase, file).replaceAll('\\', '/');
            const refs = usages.get(api) ?? [];
            refs.push(`${relative}:${location.line + 1}`);
            usages.set(api, refs);
          }
        }
      }
      node.forEachChild(record);
    };
    record(ast);
  }
  return usages;
}

function filesBelow(directory, suffix) {
  return fs.readdirSync(directory, { withFileTypes: true }).flatMap((entry) => {
    const candidate = path.join(directory, entry.name);
    if (entry.isDirectory()) return filesBelow(candidate, suffix);
    return entry.name.endsWith(suffix) ? [candidate] : [];
  });
}

function specCoverage() {
  const result = new Map();
  // shared.test.ts imports even the specs disabled for GPU pages.
  const shared = fs.realpathSync(path.join(root, 'node_modules/@lingxia/test/showcase'));
  const { skip } = JSON.parse(fs.readFileSync(path.join(root, 'tests/shared-specs.json'), 'utf8'));
  const imported = (file) => programs.some((candidate) => candidate.getSourceFile(file));
  const files = [
    ...filesBelow(path.join(root, 'tests'), '.test.ts'),
    ...filesBelow(shared, '.test.ts').filter(file =>
      imported(file) && !Object.hasOwn(skip, path.relative(shared, file).replaceAll('\\', '/'))),
  ];
  for (const file of files) {
    const ast = sourceFile(file);
    const visit = (node) => {
      if (ts.isCallExpression(node) && node.arguments.length >= 2) {
        const options = node.arguments.find((argument) => ts.isObjectLiteralExpression(argument));
        if (options && ts.isObjectLiteralExpression(options)) {
          const properties = new Map(options.properties
            .filter(ts.isPropertyAssignment)
            .map((property) => [property.name.getText(ast).replaceAll(/["']/g, ''), property.initializer]));
          const idNode = properties.get('id');
          const coversNode = properties.get('covers');
          if (idNode && ts.isStringLiteral(idNode) && coversNode && ts.isArrayLiteralExpression(coversNode)) {
            result.set(idNode.text, new Set(coversNode.elements.filter(ts.isStringLiteral).map((item) => item.text)));
          }
        }
      }
      node.forEachChild(visit);
    };
    visit(ast);
  }
  return result;
}

const scanned = scan();
for (const [api, refs] of scanReturnedObjects()) scanned.set(api, refs);
if (process.argv.includes('--print')) {
  process.stdout.write(`${JSON.stringify(Object.fromEntries(scanned), null, 2)}\n`);
  process.exit(0);
}

const declared = new Map(manifest.apis.map((entry) => [entry.api, entry]));
const specs = specCoverage();
const missing = [...scanned.keys()].filter((api) => !declared.has(api));
const stale = [...declared.keys()].filter((api) => !scanned.has(api));
const invalid = manifest.apis.filter((entry) => (
  !entry.api
  || !['automated', 'external-fixture', 'external-ui', 'destructive'].includes(entry.mode)
  || !entry.owner
  || (entry.owners !== undefined && (entry.mode !== 'automated'
    || Object.entries(entry.owners).some(([platform, owner]) => !platforms.includes(platform) || typeof owner !== 'string' || !owner)))
));
const duplicates = manifest.apis
  .map(({ api }) => api)
  .filter((api, index, all) => all.indexOf(api) !== index);
// A platform's own owner replaces `owner` there; a PEND stub owner (check-backlog-stubs checks it)
// leaves the API pending on that platform.
const ownerErrors = manifest.apis
  .filter(({ mode }) => mode === 'automated')
  .flatMap(({ api, owner, owners = {} }) => [owner, ...Object.values(owners)]
    .filter((id, index, all) => all.indexOf(id) === index && !id.startsWith('PEND-'))
    .flatMap((id) => {
      const covers = specs.get(id);
      if (!covers) return [{ api, owner: id, reason: 'spec id not found' }];
      return covers.has(api) ? [] : [{ api, owner: id, reason: 'spec does not cover API' }];
    }));
const unsupportedSyntax = unsupportedLxSyntax();

if (missing.length || stale.length || invalid.length || duplicates.length || ownerErrors.length || unsupportedSyntax.length) {
  process.stderr.write(`${JSON.stringify({ duplicates, invalid, missing, ownerErrors, stale, unsupportedSyntax }, null, 2)}\n`);
  process.exit(1);
}

const modes = Object.fromEntries(
  ['automated', 'external-fixture', 'external-ui', 'destructive'].map((mode) => [
    mode,
    manifest.apis.filter((entry) => entry.mode === mode).length,
  ]),
);
process.stdout.write(`Showcase Logic lx API inventory: ${scanned.size}/${declared.size} mapped ${JSON.stringify(modes)}\n`);
