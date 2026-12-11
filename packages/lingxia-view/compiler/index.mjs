import { build } from 'esbuild';
import ts from 'typescript';
import { collectClassAnalysis, elementKind, stringLiterals } from './class-usage.mjs';
import { admissionProblems } from './admission.mjs';
import { perfWarnings } from './perf.mjs';
import { eraseTranslate, hardcodedTextWarnings } from './text.mjs';
import { stabilizeClosures, volatileComponent, ownDeclarations } from './stable-closures.mjs';
import { spliceInserts, insertionMapComment } from './insertion-map.mjs';
import { staticStyleWarnings } from './static-style.mjs';
import { inertControlWarnings } from './inert-controls.mjs';
import { moduleJsxProblems } from './module-jsx.mjs';
import { vectorPathProblems } from './vector-paths.mjs';
import { transformedHolderProblems } from './transformed-holders.mjs';
import { sourceChecker, moduleChecker, parseSource, scriptModule, scriptLoader } from './source.mjs';
import { moduleManifest, wrapScript, PREFIX_LINES } from './compatibility.mjs';
import { insertCheckpoints, reservedNames } from './checkpoints.mjs';
import { discoverSharedPackages, buildSharedChunk, packageProxySource, viewImport, viewModule } from './chunks.mjs';
import { compileUtilities, tailwindWarm, appColorTheme, appColorClashes } from './tailwind.mjs';
import { gradientTextProblems } from './gradient-text.mjs';
import { nearestSupported } from './suggest.mjs';
import postcss from 'postcss';
import { loadStylesheet, validateTokens, fontFaces } from './stylesheets.mjs';
import { checkerOptions, viewTsconfig } from './tsconfig.mjs';
import { appLogic, appSettings, authored, packageOf, sourceLabel, peerTokenPackages, viewPackage } from './packages.mjs';
import { existsSync, readFileSync, readdirSync, realpathSync, statSync } from 'node:fs';
import { colorProblem } from '../src/style/color.js';
import { parseFont, parseFontLonghand } from '../src/style/font.js';
import { readFile, mkdir, writeFile, realpath, rename, rm } from 'node:fs/promises';
import { resolve, dirname, join, relative, isAbsolute, sep, basename } from 'node:path';
import { fileURLToPath } from 'node:url';
import { elements, kindOf, style as styleTable, commonProps, limits } from '../src/generated/contract.js';
import { classElementProblem, appliesTo, gridProblem, gridRefuses, propHint, tagHint, styleValueProblem } from '../src/style/hints.js';

const runtime = fileURLToPath(new URL('../src/internal.js', import.meta.url));
const publicEntry = fileURLToPath(new URL('../src/index.js', import.meta.url));
const jsx = fileURLToPath(new URL('../src/runtime/jsx.js', import.meta.url));
const host = fileURLToPath(new URL('../src/host.js', import.meta.url));
const runtimeRoot = dirname(runtime).toLowerCase();
const has = (object, key) => Object.prototype.hasOwnProperty.call(object, key);

// Several dev sessions build one project at once: a reader sees the old file or the new one, never half of each.
let temps = 0;
async function writeAtomic(path, contents) {
  const temp = `${path}.${process.pid}.${++temps}.tmp`;
  try {
    await writeFile(temp, contents);
    await renameOver(temp, path);
  } catch (error) {
    await rm(temp, { force: true });
    throw error;
  }
}

// On Windows a scanner or indexer briefly holds a file it just saw written, and a rename over
// it fails EPERM/EBUSY until it lets go; retry for up to a second, as npm's graceful-fs does.
async function renameOver(from, to) {
  for (let delay = 10; ; delay *= 2) {
    try { return await rename(from, to); }
    catch (error) {
      if (process.platform !== 'win32' || !['EPERM', 'EBUSY', 'EACCES'].includes(error.code) || delay > 640) throw error;
      await new Promise(resolve => setTimeout(resolve, delay));
    }
  }
}

// The inputs record is a cache: one that does not parse is rebuilt from this build's pages.
async function readRecord(path) {
  try {
    const record = JSON.parse(await readFile(path, 'utf8'));
    return record && typeof record === 'object' && !Array.isArray(record) ? record : {};
  } catch { return {}; }
}
const common = new Set(commonProps);
const editors = new Set(['input', 'textarea']);
const controls = new Set(['button', 'checkbox', 'switch', 'link', 'slider']);
const focusables = new Set([...editors, ...controls, 'select', 'slider']);
// Elements that take input of their own; they may sit inside a pressable control.
const interactiveTags = new Set(['button', 'link', 'checkbox', 'switch', 'input', 'textarea', 'select', 'slider', 'webview']);

export function acceptsProp(tag, key) {
  const element = elements[tag];
  // data-* props carry nothing but what `data-*` variants match.
  return common.has(key) || has(element.props, key) || /^data-[a-z][a-z0-9-]*$/.test(key) ||
    Boolean(element.binding && (key === 'bind' || key === 'value' || key === 'defaultValue' || [element.binding.event, element.binding.end, element.binding.pair?.values, element.binding.pair?.labels].includes(key)))
    || Boolean(element.open && key === 'bind');
}

// Every prop name `tag` takes, for a misspelling's hint.
const acceptedProps = tag => {
  const { props, binding, open } = elements[tag];
  return [...common, ...Object.keys(props), ...(binding ? ['bind', 'value', 'defaultValue', binding.event, binding.end, binding.pair?.values, binding.pair?.labels] : []), ...(open ? ['bind'] : [])].filter(Boolean);
};

export function styleProblem(tag, name) {
  if (!has(styleTable, name) || styleTable[name].internal) return `VIEW_STYLE: unknown style property ${name}`;
  if (!kindOf(tag).style.includes(name)) return `VIEW_STYLE: ${name} is not supported on <${tag}>${appliesTo(name)}`;
}

const position = (file, node) => {
  const { line, character } = file.getLineAndCharacterOfPosition(node.getStart(file));
  return `${line + 1}:${character + 1}`;
};

/** Every authoring problem in one module, as `file:line:col: CODE: message`. */
// Controls a screen reader announces need a name; the fix is named in the message.
const labeled = new Set(['input', 'textarea', 'slider', 'select', 'dialog', 'webview', 'canvas']);
const contentNamed = new Set(['button', 'link', 'checkbox', 'switch']);
function unnamed(tag, node, file) {
  const attributes = node.attributes.properties;
  if (attributes.some(ts.isJsxSpreadAttribute)) return undefined;
  const has = name => attributes.some(prop => prop.name?.getText(file) === name);
  if (tag === 'image' && !has('alt')) return 'VIEW_A11Y: <image> needs alt (describe it, or alt="" when decorative)';
  if (labeled.has(tag) && !has('aria-label'))
    return `VIEW_A11Y: <${tag}> needs an accessible name; add aria-label="…"${editors.has(tag) ? ' (a placeholder is a hint, not a name)' : ''}`;
  if (contentNamed.has(tag) && !has('aria-label') && ts.isJsxOpeningElement(node) && !spoken(node.parent))
    return `VIEW_A11Y: <${tag}> has no text to name it; add text or aria-label="…"`;
  if (contentNamed.has(tag) && !has('aria-label') && ts.isJsxSelfClosingElement(node))
    return `VIEW_A11Y: <${tag}> has no text to name it; add text or aria-label="…"`;
  return undefined;
}
// Whether children may produce text: literal text, an expression, or a text element.
function spoken(element) {
  return element.children.some(child => {
    if (ts.isJsxText(child)) return child.text.trim() !== '';
    if (ts.isJsxExpression(child)) return Boolean(child.expression);
    if (ts.isJsxElement(child)) {
      const name = child.openingElement.tagName.getText();
      return ['text', 'span'].includes(name) || /^[A-Z]/.test(name) || spoken(child);
    }
    if (ts.isJsxSelfClosingElement(child)) return /^[A-Z]/.test(child.tagName.getText());
    return false;
  });
}

function numericStyleLiterals(checker, node, seen = new Set()) {
  while (node && (ts.isParenthesizedExpression(node) || ts.isAsExpression(node) || ts.isSatisfiesExpression(node) || ts.isNonNullExpression(node)))
    node = node.expression;
  if (!node || seen.has(node)) return [];
  seen = new Set(seen).add(node);
  if (ts.isNumericLiteral(node)) return [Number(node.text)];
  if (ts.isPrefixUnaryExpression(node) && (node.operator === ts.SyntaxKind.MinusToken || node.operator === ts.SyntaxKind.PlusToken)) {
    let inner = node.operand;
    while (inner && ts.isParenthesizedExpression(inner)) inner = inner.expression;
    if (inner && ts.isNumericLiteral(inner)) return [node.operator === ts.SyntaxKind.MinusToken ? -Number(inner.text) : Number(inner.text)];
  }
  if (ts.isConditionalExpression(node)) return [...numericStyleLiterals(checker, node.whenTrue, seen), ...numericStyleLiterals(checker, node.whenFalse, seen)];
  if (ts.isIdentifier(node)) {
    let sym = checker.getSymbolAtLocation(node);
    if (sym && (sym.flags & ts.SymbolFlags.Alias)) sym = checker.getAliasedSymbol(sym);
    const decl = sym?.valueDeclaration;
    if (decl && ts.isVariableDeclaration(decl) && (decl.parent.flags & ts.NodeFlags.Const) && decl.initializer)
      return numericStyleLiterals(checker, decl.initializer, seen);
  }
  return [];
}

// Whether a fragment is what the exported `render` returns: the page root must be one box.
function pageRoot(node) {
  let at = node;
  while (ts.isParenthesizedExpression(at.parent) || ts.isConditionalExpression(at.parent) || ts.isBinaryExpression(at.parent)) at = at.parent;
  const owner = ts.isReturnStatement(at.parent) ? ts.findAncestor(at.parent, ts.isFunctionLike) : ts.isArrowFunction(at.parent) && at.parent.body === at ? at.parent : undefined;
  if (!owner) return false;
  const name = owner.name?.getText() ?? (ts.isVariableDeclaration(owner.parent) ? owner.parent.name.getText() : undefined);
  return name === 'render';
}

const fontLonghands = new Set(['fontStyle', 'fontVariantCaps', 'fontWeight', 'fontStretch', 'fontSize', 'lineHeight', 'fontFamily']);
function fontProblem(name, text) {
  const parsed = name === 'font' ? parseFont(text) : parseFontLonghand(name, text);
  return parsed.kind === 'invalid' || parsed.kind === 'unsupported' ? parsed.message.replace(/^VIEW_FONT: /, `VIEW_FONT: ${name}: `) : undefined;
}

// Targets only Logic can open: they need its caller identity (`lx.nav.go` reads them).
const logicTargets = ['app', 'url', 'declared'];
// Pure subpaths of `@lingxia/logic` that carry neither `lx` nor Logic state containers, so Views share them.
const sharedLogicSubpaths = new Set(['@lingxia/logic/error', '@lingxia/logic/time', '@lingxia/logic/format']);
const isLogicOnlyModule = spec =>
  spec === '@lingxia/native' || spec.startsWith('@lingxia/native/') ||
  ((spec === '@lingxia/logic' || spec.startsWith('@lingxia/logic/')) && !sharedLogicSubpaths.has(spec));
const logicOnlyMessage = spec => spec === '@lingxia/native' || spec.startsWith('@lingxia/native/')
  ? `VIEW_LX: ${spec} is Logic-only; a GPU View cannot call native routes directly, call them from a Logic action`
  : `VIEW_LX: ${spec} is Logic-only; a View imports its types with \`import type\`, and does a call in a Logic action`;
// The object literals a `to={…}` expression may evaluate to, through parentheses, casts and branches.
function literalTargets(node, found = []) {
  if (ts.isParenthesizedExpression(node) || ts.isAsExpression(node) || ts.isSatisfiesExpression(node) || ts.isNonNullExpression(node)) literalTargets(node.expression, found);
  else if (ts.isConditionalExpression(node)) { literalTargets(node.whenTrue, found); literalTargets(node.whenFalse, found); }
  else if (ts.isObjectLiteralExpression(node)) found.push(node);
  return found;
}

function localFunctionTarget(checker, expr) {
  const symbol = checker.getSymbolAtLocation(expr);
  for (const decl of symbol?.declarations ?? []) {
    if (ts.isFunctionDeclaration(decl) && decl.body) return decl;
    if (ts.isVariableDeclaration(decl) && decl.initializer && isFunctionValue(decl.initializer)) return decl.initializer;
  }
  return undefined;
}

function collectHookCallers(file, checker) {
  const hookByFn = new Map();
  const edges = new Map();
  const scan = node => {
    if (ts.isFunctionLike(node) && node.body) {
      const walkBody = inner => {
        if (inner !== node && ts.isFunctionLike(inner)) return;
        const hook = keyedHook(inner);
        if (hook && !hookByFn.has(node)) hookByFn.set(node, hook);
        else if (ts.isCallExpression(inner) && !inner.questionDotToken) {
          const target = localFunctionTarget(checker, inner.expression);
          if (target) {
            if (!edges.has(node)) edges.set(node, new Set());
            edges.get(node).add(target);
          }
        }
        ts.forEachChild(inner, walkBody);
      };
      walkBody(node.body);
    }
    ts.forEachChild(node, scan);
  };
  scan(file);
  for (let changed = true; changed;) {
    changed = false;
    for (const [caller, callees] of edges) {
      if (hookByFn.has(caller)) continue;
      for (const callee of callees) {
        if (hookByFn.has(callee)) {
          hookByFn.set(caller, hookByFn.get(callee));
          changed = true;
          break;
        }
      }
    }
  }
  return hookByFn;
}

export function audit(source, filename, { appColors, logic = true } = {}) {
  const file = parseSource(filename, source);
  const checker = sourceChecker(file);
  const hookByFn = collectHookCallers(file, checker);
  const problems = [];
  const report = (node, message) => problems.push(`${filename}:${position(file, node)}: ${message}`);
  // `color`, `offsetColor`, `fill` and `stroke` string literals anywhere in a style or prop value.
  const literalColorsIn = (node, where, visitLiteral) => {
    const walk = child => {
      if (ts.isPropertyAssignment(child) && ['color', 'offsetColor', 'fill', 'stroke'].includes(child.name.getText(file).replace(/['"]/g, '')))
        for (const literal of stringLiterals(checker, child.initializer)) visitLiteral(child.name.getText(file).replace(/['"]/g, ''), literal);
      ts.forEachChild(child, walk);
    };
    walk(node);
  };
  const nestedColors = (node, where, stops) => literalColorsIn(node, where, (_, literal) => {
    const problem = colorProblem(literal.text, where, appColors, { current: !stops });
    if (problem) report(literal, problem);
  });
  const vectorColors = node => literalColorsIn(node, 'vector', (key, literal) => {
    if ((key === 'fill' || key === 'stroke') && (literal.text === 'none' || /^url\(#.+\)$/.test(literal.text))) return;
    const problem = colorProblem(literal.text, `a vector ${key === 'color' ? 'gradient stop' : key}`, appColors, { current: key !== 'color' });
    if (problem) report(literal, problem);
  });
  // `ctx.fillStyle = …`, `ctx.font = …` and `gradient.addColorStop(…, color)` on the View's canvas types.
  const canvasTarget = (node, names) => {
    const type = checker.getTypeAtLocation(node);
    const symbol = type.getSymbol() ?? type.aliasSymbol;
    return symbol && names.includes(symbol.getName());
  };
  const visit = node => {
    if (ts.isBinaryExpression(node) && node.operatorToken.kind === ts.SyntaxKind.EqualsToken && ts.isPropertyAccessExpression(node.left)
        && ['fillStyle', 'strokeStyle', 'shadowColor', 'font'].includes(node.left.name.text) && canvasTarget(node.left.expression, ['CanvasContext']))
      for (const literal of stringLiterals(checker, node.right)) {
        const property = node.left.name.text;
        const problem = property === 'font' ? fontProblem('font', literal.text) : colorProblem(literal.text, `ctx.${property}`, appColors);
        if (problem) report(literal, problem);
      }
    if (ts.isCallExpression(node) && ts.isPropertyAccessExpression(node.expression) && node.expression.name.text === 'addColorStop'
        && node.arguments[1] && canvasTarget(node.expression.expression, ['CanvasGradient']))
      for (const literal of stringLiterals(checker, node.arguments[1])) {
        const problem = colorProblem(literal.text, 'addColorStop', appColors);
        if (problem) report(literal, problem);
      }
    if (ts.isJsxFragment(node) && pageRoot(node)) report(node, 'VIEW_FRAGMENT: a page returns one layout node; put the fragment inside <page>');
    if (ts.isJsxElement(node) && ['button', 'checkbox'].includes(node.openingElement.tagName.getText(file))) {
      const content = node.children.filter(child => !(ts.isJsxText(child) && !child.text.trim()));
      const only = content.length === 1 && (ts.isJsxElement(content[0]) || ts.isJsxSelfClosingElement(content[0])) ? content[0] : undefined;
      const inner = only && (ts.isJsxElement(only) ? only.openingElement.tagName : only.tagName).getText(file);
      if (inner && interactiveTags.has(inner))
        report(node.openingElement, `VIEW_BUTTON: <${node.openingElement.tagName.getText(file)}> holds only a <${inner}>; put the action on that control`);
    }
    if ((ts.isJsxOpeningElement(node) || ts.isJsxSelfClosingElement(node)) && ts.isIdentifier(node.tagName) && /^[A-Z]/.test(node.tagName.text)) {
      // `<Part key={Part.name}>`: release builds rename functions, so the key and every local
      // state under it would change between builds.
      for (const prop of node.attributes.properties) {
        const value = ts.isJsxAttribute(prop) && prop.name.getText(file) === 'key' && prop.initializer && ts.isJsxExpression(prop.initializer) && prop.initializer.expression;
        if (value && ts.isPropertyAccessExpression(value) && value.name.text === 'name' && ts.isIdentifier(value.expression) && value.expression.text === node.tagName.text)
          report(prop, `VIEW_KEY: ${node.tagName.text}.name is not a stable key; release builds rename functions, so key by a label or index`);
      }
    }
    if ((ts.isJsxOpeningElement(node) || ts.isJsxSelfClosingElement(node)) && ts.isIdentifier(node.tagName) && /^[a-z]/.test(node.tagName.text)) {
      const tag = node.tagName.text;
      // An element behind a component (`<list>` behind `<List>`) is not written as JSX.
      const intrinsic = has(elements, tag) && !elements[tag].component;
      const problem = intrinsic && unnamed(tag, node, file);
      if (problem) report(node, problem);
      if (intrinsic) for (const [at, message] of admissionProblems(node, file)) report(at, message);
      if (tag === 'link') {
        const named = name => node.attributes.properties.some(prop => ts.isJsxSpreadAttribute(prop) || prop.name.getText(file) === name);
        if (!named('to') && !named('onClick') && !named('popoverTarget') && !named('interestFor')) report(node, 'VIEW_LINK: a <link> needs to, onClick, popoverTarget or interestFor, disabled or not; disabled only stops the press');
      }
      if (!intrinsic) report(node, `VIEW_TAG: unsupported tag <${tag}>${tag === 'list' ? '; use <List> from @lingxia/view' : tagHint(tag)}`);
      else for (const prop of node.attributes.properties) {
        if (ts.isJsxSpreadAttribute(prop)) {
          for (const symbol of checker.getTypeAtLocation(prop.expression).getProperties())
            if (!acceptsProp(tag, symbol.getName())) report(prop, `VIEW_PROP: ${symbol.getName()} is not a property of <${tag}> (spread)${propHint(symbol.getName(), acceptedProps(tag))}`);
          continue;
        }
        const key = prop.name.getText(file);
        if (!acceptsProp(tag, key))
          report(prop, `VIEW_PROP: ${key} is not a property of <${tag}>${propHint(key, acceptedProps(tag))}`);
        // The build erases it, so only the literal it can see is meaningful.
        if (key === 'translate' && !(prop.initializer && ts.isStringLiteral(prop.initializer) && prop.initializer.text === 'no'))
          report(prop, 'VIEW_PROP: translate is written translate="no"; the build reads it and the page never receives it');
        const expression = prop.initializer && ts.isJsxExpression(prop.initializer) && prop.initializer.expression;
        // Without Logic nothing can open another lxapp, a URL or a declared surface; a target
        // the build cannot see is still refused when pressed.
        if (!logic && key === 'to' && expression) for (const target of literalTargets(expression)) {
          const named = target.properties.find(entry => (ts.isPropertyAssignment(entry) || ts.isShorthandPropertyAssignment(entry))
            && logicTargets.includes(entry.name.getText(file).replace(/['"]/g, '')));
          if (named) {
            const kind = named.name.getText(file).replace(/['"]/g, '');
            report(named, `VIEW_LINK: to={{ ${kind} }} needs Logic, and lxapp.json sets "logic": false; link to one of this lxapp's pages ({ page }), tabs ({ tab }) or { back }, or turn Logic on and do it from Logic`);
          }
        }
        if (tag === 'vector' && (key === 'paths' || key === 'gradients') && expression) vectorColors(expression);
        const style = key === 'style' && prop.initializer && ts.isJsxExpression(prop.initializer) && prop.initializer.expression;
        if (style && ts.isObjectLiteralExpression(style)) for (const entry of style.properties) {
          if (!ts.isPropertyAssignment(entry) && !ts.isShorthandPropertyAssignment(entry)) continue;
          const name = entry.name.getText(file).replace(/['"]/g, '');
          if (name === 'animation') report(entry, 'VIEW_ANIMATION: inline animation is not supported; use animate-* utilities');
          else { const problem = styleProblem(elementKind(node), name); if (problem) report(entry, problem); }
          const valueExpr = ts.isPropertyAssignment(entry) ? entry.initializer : entry.name;
          if (styleTable[name]?.lower === 'color') for (const literal of stringLiterals(checker, valueExpr)) {
            const problem = colorProblem(literal.text, name, appColors);
            if (problem) report(literal, problem);
          }
          if (name === 'boxShadow' || name === 'ring' || name === 'backgroundGradient') nestedColors(valueExpr, name, name === 'backgroundGradient');
          // A number is already px (or a weight, or a line-height multiplier).
          if (name === 'font' || fontLonghands.has(name)) for (const literal of stringLiterals(checker, valueExpr)) {
            if (ts.isNumericLiteral(literal)) continue;
            const problem = fontProblem(name, literal.text);
            if (problem) report(literal, problem);
          }
          for (const number of numericStyleLiterals(checker, valueExpr)) {
            const valueIssue = styleValueProblem(name, number);
            if (valueIssue) report(entry, valueIssue);
          }
          for (const strNode of stringLiterals(checker, valueExpr)) {
            const match = strNode.text.trim().match(/^(-?(?:\d+(?:\.\d+)?|\.\d+))%$/);
            if (match) {
              const valueIssue = styleValueProblem(name, Number(match[1]));
              if (valueIssue) report(entry, valueIssue);
            }
          }
        }
      }
    }
    const hook = keyedHook(node);
    if (hook && inLoop(node)) report(node, `VIEW_HOOK: ${hook} runs in a loop, so its passes would share one state; render each item as a keyed component that calls it`);
    else if (ts.isCallExpression(node) && !node.questionDotToken) {
      if (inLoop(node)) {
        const target = localFunctionTarget(checker, node.expression);
        const indirect = target && hookByFn.get(target);
        if (indirect) report(node, `VIEW_HOOK: ${node.expression.getText(file)} calls ${indirect} in a loop, so its passes would share one state; render each item as a keyed component that calls it`);
      }
      if (ts.isPropertyAccessExpression(node.expression) && iterating.has(node.expression.name.text)) {
        for (const arg of node.arguments) {
          const target = localFunctionTarget(checker, arg);
          const indirect = target && hookByFn.get(target);
          if (indirect) report(arg, `VIEW_HOOK: ${arg.getText(file)} calls ${indirect} in a loop, so its passes would share one state; render each item as a keyed component that calls it`);
        }
      }
    }
    if (contextCall(node) && !moduleContext(node.parent)) report(node, 'VIEW_CONTEXT: createContext belongs at module top level, as a const');
    if (ts.isIdentifier(node) && ['window', 'document', 'HTMLElement', 'localStorage'].includes(node.text)) {
      const parent = node.parent;
      const propertyName = parent.name === node && !ts.isShorthandPropertyAssignment(parent);
      const symbol = ts.isShorthandPropertyAssignment(parent) ? checker.getShorthandAssignmentValueSymbol(parent) : checker.getSymbolAtLocation(node);
      if (!propertyName && !symbol) report(node, `VIEW_DOM: ${node.text} is unavailable in GPU Views`);
    }
    // `@lingxia/logic` (except its shared pure subpaths) and `@lingxia/native` belong to Logic; a View imports only types.
    if ((ts.isImportDeclaration(node) || ts.isExportDeclaration(node)) && node.moduleSpecifier && ts.isStringLiteral(node.moduleSpecifier)) {
      const spec = node.moduleSpecifier.text;
      const values = ts.isImportDeclaration(node)
        ? (node.importClause ? (!node.importClause.isTypeOnly && Boolean(node.importClause.name || (node.importClause.namedBindings && (ts.isNamespaceImport(node.importClause.namedBindings) || node.importClause.namedBindings.elements.some(element => !element.isTypeOnly))))) : true)
        : (!node.isTypeOnly && (!node.exportClause || !ts.isNamedExports(node.exportClause) || (node.exportClause.elements.length > 0 && node.exportClause.elements.some(element => !element.isTypeOnly))));
      if (values && isLogicOnlyModule(spec)) report(node, logicOnlyMessage(spec));
    }
    if (ts.isCallExpression(node) && node.expression.kind === ts.SyntaxKind.ImportKeyword && node.arguments[0] && ts.isStringLiteralLike(node.arguments[0])) {
      const spec = node.arguments[0].text;
      if (isLogicOnlyModule(spec)) report(node, logicOnlyMessage(spec));
    }
    // `lx` is Logic's; a View reaches it only through an action. A local binding named lx is fine.
    if (ts.isIdentifier(node) && node.text === 'lx') {
      const parent = node.parent;
      const propertyName = parent.name === node && !ts.isShorthandPropertyAssignment(parent);
      const symbol = ts.isShorthandPropertyAssignment(parent) ? checker.getShorthandAssignmentValueSymbol(parent) : checker.getSymbolAtLocation(node);
      const ambient = !symbol || (symbol.declarations ?? []).every(declaration => declaration.getSourceFile().isDeclarationFile);
      if (!propertyName && ambient) report(node, 'VIEW_LX: lx is Logic-only; do the call in a Logic action and call the action from the View');
    }
    ts.forEachChild(node, visit);
  };
  visit(file);
  for (const { node, message } of reservedNames(file)) report(node, message);
  return problems;
}

const contextCall = node => ts.isCallExpression(node) && ts.isIdentifier(node.expression) && node.expression.text === 'createContext';
// `const X = createContext(…)` directly in a module: the only form with a stable identity to stamp.
const moduleContext = declaration => ts.isVariableDeclaration(declaration) && ts.isIdentifier(declaration.name) &&
  ts.isVariableStatement(declaration.parent.parent) && ts.isSourceFile(declaration.parent.parent.parent) &&
  Boolean(declaration.parent.flags & ts.NodeFlags.Const);

// In dev builds each JSX site carries its source position so runtime errors name the line that built the node.
export function annotate(source, filename, label, log) {
  const file = parseSource(filename, source);
  const inserts = [];
  const visit = node => {
    if (ts.isJsxOpeningElement(node) || ts.isJsxSelfClosingElement(node)) {
      const at = (node.typeArguments ?? node.tagName).end;
      inserts.push([at, ` __loc={${JSON.stringify(`${label}:${position(file, node)}`)}}`]);
    }
    ts.forEachChild(node, visit);
  };
  visit(file);
  return spliceInserts(source, inserts.sort((a, b) => b[0] - a[0]), log);
}

// Hooks that hold nothing per call site take no key.
const keyless = new Set(['useContext', 'useView', 'useEnv', 'useNow']);
const hookName = callee => ts.isIdentifier(callee) ? callee.text
  : ts.isPropertyAccessExpression(callee) && ts.isIdentifier(callee.expression) ? callee.name.text : undefined;
/** The name of the keyed hook `node` calls (`useX(…)`, `ns.useX(…)`), or undefined. */
export function keyedHook(node) {
  if (!ts.isCallExpression(node) || node.questionDotToken) return undefined;
  const name = hookName(node.expression);
  return name && /^use[A-Z0-9]/.test(name) && !keyless.has(name) ? name : undefined;
}
const unwrapped = node => {
  while (ts.isParenthesizedExpression(node.parent) || ts.isAsExpression(node.parent) || ts.isSatisfiesExpression(node.parent) || ts.isNonNullExpression(node.parent)) node = node.parent;
  return node;
};
// A destructured result is named by what it takes, so `{ pending, run }` does not move with the calls before it.
const patternName = name => {
  if (ts.isIdentifier(name)) return name.text;
  const object = ts.isObjectBindingPattern(name);
  if (!object && !ts.isArrayBindingPattern(name)) return undefined;
  const parts = [];
  for (const element of name.elements) {
    if (ts.isOmittedExpression(element)) { parts.push(''); continue; }
    const property = object && !element.dotDotDotToken && element.propertyName;
    const key = property ? (ts.isIdentifier(property) ? property.text : undefined) : patternName(element.name);
    if (key === undefined) return undefined;
    parts.push(element.dotDotDotToken ? `...${key}` : key);
  }
  return object ? `{${parts.sort().join(',')}}` : `[${parts.join(',')}]`;
};
const assignedName = call => {
  const outer = unwrapped(call);
  return ts.isVariableDeclaration(outer.parent) && outer.parent.initializer === outer ? patternName(outer.parent.name) : undefined;
};

/**
 * Keys each hook call by its site: what it is assigned to (a variable, or a destructuring pattern's
 * names) when that is unique in its function, else `#<ordinal>` there. The call runs inside
 * `__lxIn(key)`/`__lxOut(…)`, so the keys of a custom hook's own calls nest under its call site's.
 */
export function stampHooks(source, filename, log) {
  if (!/\buse[A-Z0-9]/.test(source)) return source;
  const file = parseSource(filename, source);
  const owners = new Map();
  const visit = node => {
    if (keyedHook(node)) {
      const owner = ts.findAncestor(node.parent, ts.isFunctionLike);
      if (owner) {
        if (!owners.has(owner)) owners.set(owner, []);
        owners.get(owner).push(node);
      }
    }
    ts.forEachChild(node, visit);
  };
  visit(file);
  const inserts = [];
  for (const calls of owners.values()) {
    const counts = new Map();
    for (const call of calls) { const name = assignedName(call); if (name) counts.set(name, (counts.get(name) ?? 0) + 1); }
    calls.forEach((call, ordinal) => {
      const name = assignedName(call);
      const key = name && counts.get(name) === 1 ? name : `#${ordinal}`;
      inserts.push([call.getStart(file), `(__lxIn(${JSON.stringify(key)}), __lxOut(`], [call.end, '))']);
    });
  }
  // From the end; at one position a call's close goes before an enclosing call's.
  return spliceInserts(source, inserts.sort((a, b) => b[0] - a[0] || (a[1] === '))' ? -1 : 1)), log);
}

const signed = name => capitalized(name) || name === 'render' || /^use[A-Z0-9]/.test(name);
/**
 * Dev builds: stamps each component, custom hook and the page's `render` with `__lxsig`, the hook
 * calls in its body in order (each hook, what its result is assigned to, and `useLocal`'s initial
 * value), and `__lxhooks`, the module-level hooks it calls, whose signatures join its own. A hot
 * swap remounts a component whose signature changed.
 */
export function signHooks(file) {
  const moduleNames = ownDeclarations(file);
  const functions = [];
  const member = (path, value) => { if (isFunctionValue(value) || (value && ts.isMethodDeclaration(value))) functions.push([path, value]); };
  for (const statement of file.statements) {
    if (ts.isFunctionDeclaration(statement) && statement.name && signed(statement.name.text) && statement.body) functions.push([statement.name.text, statement]);
    if (ts.isVariableStatement(statement) && (statement.declarationList.flags & ts.NodeFlags.Const))
      for (const declaration of statement.declarationList.declarations) {
        if (!ts.isIdentifier(declaration.name) || !declaration.initializer) continue;
        const name = declaration.name.text, value = declaration.initializer;
        if (signed(name) && isFunctionValue(value)) functions.push([name, value]);
        else if (capitalized(name) && ts.isObjectLiteralExpression(value))
          for (const property of value.properties)
            if (property.name && ts.isIdentifier(property.name) && capitalized(property.name.text))
              member(`${name}.${property.name.text}`, ts.isPropertyAssignment(property) ? property.initializer : property);
      }
    if (ts.isExpressionStatement(statement) && ts.isBinaryExpression(statement.expression) &&
        statement.expression.operatorToken.kind === ts.SyntaxKind.EqualsToken) {
      const { left, right } = statement.expression;
      if (ts.isPropertyAccessExpression(left) && ts.isIdentifier(left.expression) && capitalized(left.name.text))
        member(`${left.expression.text}.${left.name.text}`, right);
    }
  }
  const text = node => node.getText(file).replace(/\s+/g, ' ');
  const lines = [];
  for (const [path, fn] of functions) {
    const calls = [], hooks = new Set();
    const visit = node => {
      const name = keyedHook(node);
      if (name) {
        const assigned = assignedName(node);
        calls.push(`${name}${assigned === undefined ? '' : `{${assigned}}`}${name === 'useLocal' ? `(${node.arguments.map(text).join(', ')})` : ''}`);
        let root = node.expression;
        while (ts.isPropertyAccessExpression(root)) root = root.expression;
        const declared = ts.isIdentifier(root) ? moduleNames.get(root.text) : undefined;
        // The View's own hooks carry no signature.
        if (declared && !(ts.isImportDeclaration(declared.declaration) && viewImport.test(declared.declaration.moduleSpecifier.text))) hooks.add(text(node.expression));
      }
      ts.forEachChild(node, visit);
    };
    ts.forEachChild(fn, visit);
    if (!calls.length) continue;
    lines.push(`${path}.__lxsig = ${JSON.stringify(calls.join(' '))};`);
    if (hooks.size) lines.push(`${path}.__lxhooks = () => [${[...hooks].join(', ')}];`);
  }
  return lines.length ? `\n${lines.join('\n')}\n` : '';
}

const iterating = new Set(['map', 'forEach', 'flatMap', 'filter', 'reduce', 'reduceRight', 'some', 'every', 'find', 'findIndex', 'findLast', 'findLastIndex', 'sort', 'from']);
/** Whether a hook call runs once per pass of a loop: in a loop body, or in an iteration callback. */
function inLoop(call) {
  for (let node = call; node.parent; node = node.parent) {
    const parent = node.parent;
    if ((ts.isForStatement(parent) && node !== parent.initializer) || ((ts.isForOfStatement(parent) || ts.isForInStatement(parent)) && node === parent.statement)
        || ts.isWhileStatement(parent) || ts.isDoStatement(parent)) return true;
    if (ts.isFunctionLike(node)) {
      const host = unwrapped(node).parent;
      return Boolean(host && ts.isCallExpression(host) && host.arguments.includes(unwrapped(node)) && ts.isPropertyAccessExpression(host.expression) && iterating.has(host.expression.name.text));
    }
  }
  return false;
}

const capitalized = name => /^[A-Z]/.test(name);
const isFunctionValue = node => node && (ts.isArrowFunction(node) || ts.isFunctionExpression(node));

/**
 * Stamps each top-level component and each module-level context with `__lxid`,
 * `<module path without extension>#<name>`: local state and context lookup are keyed by it, so
 * minified and dev builds of one source agree. A component is a capitalized function declaration,
 * a const bound to a function or to what a factory returns (`withTheme(Card)`), or a capitalized
 * member set on one at top level (`Tabs.Panel = …`, `const Tabs = { Panel: … }`).
 */
export function identify(source, filename, label) {
  const file = parseSource(filename, source);
  const module = label.replace(scriptModule, '');
  const names = [], made = [], volatile = [], moduleNames = ownDeclarations(file);
  const member = (path, value) => {
    if (isFunctionValue(value) || (value && ts.isMethodDeclaration(value))) names.push(path);
  };
  for (const statement of file.statements) {
    if (ts.isFunctionDeclaration(statement) && statement.name && capitalized(statement.name.text) && statement.body) {
      names.push(statement.name.text);
      if (volatileComponent(statement, moduleNames)) volatile.push(statement.name.text);
    }
    if (ts.isVariableStatement(statement) && (statement.declarationList.flags & ts.NodeFlags.Const))
      for (const declaration of statement.declarationList.declarations) {
        if (!ts.isIdentifier(declaration.name) || !declaration.initializer) continue;
        const name = declaration.name.text, value = declaration.initializer;
        if (capitalized(name) && isFunctionValue(value)) {
          names.push(name);
          if (volatileComponent(value, moduleNames)) volatile.push(name);
        } else if (contextCall(value) && moduleContext(declaration)) names.push(name);
        else if (capitalized(name) && ts.isCallExpression(value)) made.push(name);
        else if (capitalized(name) && ts.isObjectLiteralExpression(value))
          for (const property of value.properties)
            if (property.name && ts.isIdentifier(property.name) && capitalized(property.name.text))
              member(`${name}.${property.name.text}`, ts.isPropertyAssignment(property) ? property.initializer : property);
      }
    if (ts.isExpressionStatement(statement) && ts.isBinaryExpression(statement.expression) &&
        statement.expression.operatorToken.kind === ts.SyntaxKind.EqualsToken) {
      const { left, right } = statement.expression;
      if (ts.isPropertyAccessExpression(left) && ts.isIdentifier(left.expression) && capitalized(left.name.text))
        member(`${left.expression.text}.${left.name.text}`, right);
    }
  }
  if (!names.length && !made.length) return source;
  const id = name => JSON.stringify(`${module}#${name}`);
  // A factory may hand back a value that is not a function, is frozen, or already has its own id.
  return `${source}\n${names.map(name => `${name}.__lxid = ${id(name)};`).join('\n')}\n` +
    made.map(name => `if (typeof ${name} === 'function' && Object.isExtensible(${name}) && !Object.prototype.hasOwnProperty.call(${name}, '__lxid')) ${name}.__lxid = ${id(name)};\n`).join('') +
    // A component that reads the clock, randomness or a module `let` re-runs on every render.
    volatile.map(name => `${name}.__lxVolatile = true;\n`).join('');
}

// An edge tinted from a non-line role misses the high-contrast boost the line roles carry.
const edgeColor = /^(?:border\w*|outline\w*|ring|insetRing)Color$/;
// `on-media` edges sit over video or a picture, where the theme's line roles do not apply.
const lineRoles = new Set(['line', 'line-strong', 'on-media']);
function edgeRole(style) {
  for (const key in style) {
    const value = style[key];
    if (value && typeof value === 'object') { const found = edgeRole(value); if (found) return found; }
    else if (edgeColor.test(key) && typeof value === 'string') {
      const role = value.match(/^((?:app\.)?[a-z][a-z0-9-]*)\/\d+$/)?.[1];
      if (role && !lineRoles.has(role)) return value;
    }
  }
  return undefined;
}

// A disabled control's edge may stay faint (WCAG 1.4.11 exempts inactive components), by variant or by a `disabled` slot.
// A tone's edge over that tone's soft fill (a status panel, a selection or drop-zone tint): the fill carries the boundary.
const tones = new Set(['accent', 'info', 'success', 'warning', 'danger']);
const softFilled = (tint, names, rulesByName) => {
  const tone = tint.split('/')[0];
  return tones.has(tone) && names.some(name => (rulesByName.get(name) ?? []).some(rule => !Object.keys(rule.when ?? {}).length && rule.style?.backgroundColor === `${tone}-soft`));
};
// A wide inset ring is a pressed fill (`active:inset-ring-[999px] inset-ring-text/7`), not an edge.
const pressedFill = (names, rulesByName) => names.some(name => (rulesByName.get(name) ?? []).some(rule => (rule.shadow?.insetRingWidth ?? 0) >= 100));
// A 1 px fill (`h-px bg-text/8`) is a divider drawn as a box; it takes the edge rule.
const unconditioned = (names, rulesByName) => names.flatMap(name => (rulesByName.get(name) ?? []).filter(rule => rule && !rule.error && !Object.keys(rule.when ?? {}).length).map(rule => ({ name, rule })));
function dividerFill(names, rulesByName) {
  const rules = unconditioned(names, rulesByName);
  if (!rules.some(({ rule }) => rule.style?.height === 1 || rule.style?.width === 1)) return undefined;
  for (const { name, rule } of rules) {
    const role = rule.style?.backgroundColor?.match?.(/^((?:app\.)?[a-z][a-z0-9-]*)\/\d+$/)?.[1];
    if (role && !lineRoles.has(role)) return { name, tint: rule.style.backgroundColor };
  }
  return undefined;
}
const disabledEdge = (rule, name) => rule.when?.state === 'disabled' || rule.when?.state === 'hasDisabled' || /(?:^|:)aria-disabled:/.test(name);

function classProblems(rule, name, tag, suggestions, grid, focusable = false) {
  if (!rule) {
    const nearest = suggestions.get(name);
    return [`VIEW_CLASS_UNKNOWN: ${name} is not a Tailwind utility${nearest && nearest !== name ? `; nearest supported: ${nearest}` : ''}`];
  }
  if (rule.error?.category === 'color') return [`VIEW_COLOR: ${name}: ${rule.error.message}`];
  if (rule.error) return [`VIEW_CLASS_UNSUPPORTED: ${name}: the native renderer does not support ${rule.error.message}`];
  if (!kindOf(tag) || rule.when?.children) return [];
  // A part's properties were checked when it compiled; it needs a control that draws it.
  if (rule.when?.part) {
    const { part, checked } = rule.when;
    if (tag === 'switch' && (part === 'track' || part === 'thumb')) return [];
    if (tag !== 'slider') return [`VIEW_CLASS_ELEMENT: ${name} styles ${part === 'track' || part === 'thumb' ? 'a <slider> or <switch>' : 'a <slider>'}'s ${part}, not <${tag}>`];
    if (checked) return [`VIEW_CLASS_ELEMENT: ${name}: a <slider> is never checked; checked: goes on a <switch> part`];
    return part === 'track' && rule.style?.width !== undefined ? [`VIEW_CLASS_ELEMENT: ${name}: a <slider> track spans the slider; size the slider instead`] : [];
  }
  const runs = tag === 'span' || tag === 'link';
  const props = [...Object.keys(rule.style ?? {}).filter(prop => !(runs && rule.pairedLeading && prop === 'lineHeight')), ...(rule.gradient ? ['backgroundImage'] : []),
    ...(rule.transform?.translate ? ['translate'] : []), ...(rule.transform?.scale ? ['scale'] : []),
    ...(rule.numeric ? ['fontVariantNumeric'] : []),
    ...(rule.shadow ? ['boxShadow'] : []), ...(rule.backdrop ? ['backdropFilter'] : [])];
  const state = rule.when?.state;
  const unsupported = props.find(prop => !kindOf(tag).style.includes(prop));
  const problems = unsupported ? [classElementProblem(name, unsupported, tag)] : [];
  const flexOnly = grid && !Object.keys(rule.when ?? {}).length && gridRefuses(props);
  if (flexOnly) problems.push(gridProblem(name, flexOnly));
  if (state === 'focus' && !editors.has(tag) && tag !== 'select') problems.push(`VIEW_CLASS_ELEMENT: ${name} needs an editor or <select>; <${tag}> never takes focus`);
  if (state === 'focusVisible' && !focusables.has(tag) && !focusable) problems.push(`VIEW_CLASS_ELEMENT: ${name} needs an element that takes focus; <${tag}> never does`);
  // `active:cursor-*` shows while any element holds a press or drag; the cursor follows a hovering pointer already.
  const cursorOnly = props.length > 0 && props.every(prop => prop === 'cursor');
  if (state === 'active' && !controls.has(tag) && !cursorOnly) problems.push(`VIEW_CLASS_ELEMENT: ${name} needs a control; <${tag}> is never pressed`);
  if (state && state !== 'active' && state !== 'disabled' && state !== 'readOnly' && props.includes('cursor'))
    problems.push(`VIEW_CLASS_ELEMENT: ${name}: the cursor follows the pointer already; put cursor-* on the element, or active:cursor-* for a press or drag`);
  const layout = state && state !== 'disabled' && state !== 'readOnly' ? props.filter(prop => !styleTable[prop]?.paint && !(prop === 'cursor')) : [];
  if (layout.length) problems.push(`VIEW_CLASS_ELEMENT: ${name}: ${state} styles change paint only, not ${layout.join(', ')}`);
  if (state === 'disabled' && !has(kindOf(tag).props, 'disabled')) problems.push(`VIEW_CLASS_ELEMENT: ${name} needs a disableable element, not <${tag}>`);
  if (state === 'readOnly' && !has(kindOf(tag).props, 'readOnly')) problems.push(`VIEW_CLASS_ELEMENT: ${name} needs an editor, <checkbox> or <switch>, which take readOnly; <${tag}> is never read-only`);
  return problems;
}

// Problems read top-down: the page first, then the files it imports, each in
// line order; one message found in several places is listed once with every place.
function report(problems, page) {
  const located = [], loose = [];
  for (const line of new Set(problems)) {
    const match = line.match(/^(.*?):(\d+):(\d+): (.*)$/s);
    if (match) located.push({ file: match[1], line: Number(match[2]), column: Number(match[3]), message: match[4] });
    else loose.push(line);
  }
  const files = [...new Set([page, ...located.map(problem => problem.file)])];
  located.sort((a, b) => files.indexOf(a.file) - files.indexOf(b.file) || a.line - b.line || a.column - b.column);
  const grouped = new Map();
  for (const problem of located) {
    const key = `${problem.file}\u0000${problem.message}`;
    if (!grouped.has(key)) grouped.set(key, { ...problem, places: [] });
    grouped.get(key).places.push(`${problem.line}:${problem.column}`);
  }
  const text = [...loose, ...[...grouped.values()].map(({ file, places, message }) => `${file}:${places.join(', ')}: ${message}`)];
  return { count: text.length, text: text.join('\n') };
}

// A warm dev compiler rebuilds the files of one page per save; unchanged ones keep their analysis.
/** Whether a callee is `cx` from `@lingxia/view` in `file`, under any local or namespace name. */
function cxCallee(file) {
  const named = new Set(), namespaces = new Set();
  for (const statement of file.statements) {
    if (!ts.isImportDeclaration(statement) || !ts.isStringLiteral(statement.moduleSpecifier) || statement.moduleSpecifier.text !== '@lingxia/view') continue;
    const bindings = statement.importClause?.namedBindings;
    if (bindings && ts.isNamespaceImport(bindings)) namespaces.add(bindings.name.text);
    else if (bindings) for (const element of bindings.elements) if ((element.propertyName ?? element.name).text === 'cx') named.add(element.name.text);
  }
  return callee => ts.isIdentifier(callee) ? named.has(callee.text)
    : ts.isPropertyAccessExpression(callee) && ts.isIdentifier(callee.expression) && namespaces.has(callee.expression.text) && callee.name.text === 'cx';
}

// Identifier and shorthand keys of `cx` maps are class names no string literal spells; a computed key is run-time.
function cxMapKeys(node, names) {
  while (ts.isParenthesizedExpression(node) || ts.isAsExpression(node) || ts.isSatisfiesExpression(node) || ts.isNonNullExpression(node)) node = node.expression;
  if (ts.isArrayLiteralExpression(node)) for (const element of node.elements) cxMapKeys(element, names);
  else if (ts.isConditionalExpression(node)) { cxMapKeys(node.whenTrue, names); cxMapKeys(node.whenFalse, names); }
  else if (ts.isBinaryExpression(node) && [ts.SyntaxKind.AmpersandAmpersandToken, ts.SyntaxKind.BarBarToken, ts.SyntaxKind.QuestionQuestionToken].includes(node.operatorToken.kind)) {
    cxMapKeys(node.left, names); cxMapKeys(node.right, names);
  } else if (ts.isObjectLiteralExpression(node))
    for (const property of node.properties)
      if ((ts.isPropertyAssignment(property) || ts.isShorthandPropertyAssignment(property)) && ts.isIdentifier(property.name)) names.add(property.name.text);
}

const pageConfig = node => ts.isVariableStatement(node) && ts.isSourceFile(node.parent) &&
  node.modifiers?.some(modifier => modifier.kind === ts.SyntaxKind.ExportKeyword) &&
  node.declarationList.declarations.some(declaration => ts.isIdentifier(declaration.name) && declaration.name.text === 'config');

const analyses = new Map();
let analysisHits = 0, analysisMisses = 0;
// `label` names the file in source positions, `id` in component and closure ids.
// `dev` builds map the transformed text back to the author's for esbuild's source map.
function analyze(path, contents, label, id, loader, dev, appColors, logic = true) {
  const key = `${dev}\0${logic}\0${[...appColors ?? []]}\0${label}\0${id}\0${path}`;
  const cached = analyses.get(key);
  if (cached?.contents === contents) { analysisHits++; return cached; }
  analysisMisses++;
  const file = parseSource(path, contents);
  const names = new Set();
  const cx = cxCallee(file);
  const collect = node => {
    // The page's `config` is chrome the CLI reads, never class names.
    if (pageConfig(node)) return;
    if (ts.isStringLiteralLike(node) || ts.isTemplateHead(node) || ts.isTemplateMiddle(node) || ts.isTemplateTail(node))
      for (const name of node.text.split(/\s+/)) if (name) names.add(name);
    if (ts.isCallExpression(node) && cx(node.expression)) for (const argument of node.arguments) cxMapKeys(argument, names);
    ts.forEachChild(node, collect);
  };
  collect(file);
  const stages = dev ? [] : undefined;
  const stamped = stampHooks(eraseTranslate(contents, path), path, stages);
  // Source positions serve only error text, so release pages go without them.
  const sited = dev ? annotate(stamped, path, id, stages) : stamped;
  const transformed = stabilizeClosures(sited, path, id, stages, !loader.endsWith('x'));
  const annotated = identify(transformed, path, id) + (dev ? signHooks(file) : '');
  const analyzed = {
    contents, file, names, problems: audit(contents, path, { appColors, logic }),
    annotated: dev ? annotated + insertionMapComment(contents, annotated, stages, basename(path)) : annotated,
  };
  analyses.delete(key);
  if (analyses.size >= 512) analyses.delete(analyses.keys().next().value);
  analyses.set(key, analyzed);
  return analyzed;
}

// Problems name a file as runtime errors do: the lxapp's by path, another package's by its name.
function packageRelative(root, line) {
  const match = /^(.+?\.(?:[cm]?[jt]sx?|css)):(\d+)/.exec(line);
  return match && isAbsolute(match[1]) ? sourceLabel(root, match[1]) + line.slice(match[1].length) : line;
}

/**
 * The colors the lxapp's `theme.json` names, with `on-<name>` for each fill's label: their class
 * names, their `@theme`, and each name that a color utility already completes.
 */
async function appColorNames(root) {
  const path = join(root, 'theme.json');
  const colors = existsSync(path) ? JSON.parse(await readFile(path, 'utf8')).colors ?? {} : {};
  const list = Object.entries(colors).flatMap(([name, color]) => color?.use === 'fill' ? [name, `on-${name}`] : [name]);
  const problems = (await appColorClashes(list))
    .map(({ name, utility }) => `theme.json: VIEW_COLOR: color ${name} would make ${utility}, which Tailwind already defines; rename it`);
  return { list, names: new Set(list), theme: appColorTheme(list), problems };
}

/**
 * The `@theme` tokens of each package a page bundles that declares them (`"lingxia": { "tokens": … }`),
 * in package-name order. A package adds scale and motion tokens and `@utility` classes; colors are
 * the app's theme pack, and two packages may not give one token different values.
 */
async function packageTokens(root, packages, problems) {
  const sheets = [], owners = new Map();
  for (const { dir, name, tokens } of packages.values()) {
    const path = typeof tokens === 'string' ? resolve(dir, tokens) : '';
    const inside = relative(dir, path);
    if (!path || inside.startsWith('..') || isAbsolute(inside) || !existsSync(path)) {
      problems.push(`${name}/package.json: VIEW_CSS: lingxia.tokens names a stylesheet inside the package that exists, not ${JSON.stringify(tokens)}`);
      continue;
    }
    const label = sourceLabel(root, path);
    let sheet;
    try {
      sheet = await loadStylesheet(path);
      validateTokens(sheet);
    } catch (error) {
      problems.push(`${label}:${error.line ?? 1}: ${error.reason ?? error.message}`);
      continue;
    }
    let clean = true;
    for (const node of sheet.nodes) {
      if (node.type === 'comment' || (node.type === 'atrule' && ['theme', 'utility'].includes(node.name))) continue;
      problems.push(`${label}:${node.source?.start?.line ?? 1}: VIEW_CSS: a package's tokens are @theme and @utility only; colors and faces belong to the app`);
      clean = false;
    }
    sheet.walkAtRules('theme', rule => rule.each(decl => {
      if (decl.type !== 'decl') return;
      const other = owners.get(decl.prop);
      if (other && other.value !== decl.value) {
        problems.push(`${label}:${decl.source?.start?.line ?? 1}: VIEW_CSS: ${decl.prop} is ${decl.value} here and ${other.value} in ${other.name}; set it once in the app's stylesheet`);
        clean = false;
      }
      owners.set(decl.prop, { name, value: decl.value });
    }));
    if (clean) sheets.push(sheet.toString());
  }
  return sheets;
}

/**
 * An app stylesheet that sets a package's step alias (`--radius-control: var(--radius-lg)`) to a literal:
 * the literal does not follow the theme. One hint per declaration, as `label:line: VIEW_SCALE: …`.
 */
export function literalAliasHints(packageSheets, appSheets, labelOf = path => path) {
  const aliases = new Map();
  for (const text of packageSheets) postcss.parse(text).walkAtRules('theme', rule => rule.each(decl => {
    if (decl.type === 'decl' && /var\(--[a-z0-9-]+\)/.test(decl.value)) aliases.set(decl.prop, decl.value.trim());
  }));
  const hints = [];
  for (const [path, text] of appSheets) postcss.parse(text).walkAtRules('theme', rule => rule.each(decl => {
    if (decl.type !== 'decl' || !aliases.has(decl.prop) || /var\(--/.test(decl.value)) return;
    hints.push(`${labelOf(path)}:${decl.source?.start?.line ?? 1}: VIEW_SCALE: ${decl.prop} is ${decl.value.trim()}, which does not follow the theme; point it at a step, as the package does: ${aliases.get(decl.prop)}`);
  }));
  return hints;
}

/**
 * Compiles GPU pages. `pages` are page source paths relative to `root`, the pages of an lxapp whose
 * Views export `render`. Output is `<base>.js` beside a copy of the page config,
 * when the page has one; a page config naming a renderer is refused.
 * Returns the `VIEW_PERF`, `VIEW_STYLE_STATIC`, `VIEW_INERT` and entering/leaving `VIEW_TRANSFORM` warnings (also printed; they never stop the build), whether Tailwind ran
 * warm, how many files were analyzed afresh, `inputs` (each page's files outside node_modules, relative
 * to `root`), and `untracedClasses`: each place a className cannot be followed to literals
 * (`{ location, expression, reason }`).
 */
/**
 * Required: `messages`, the compiled i18n `index.js` to bundle
 * (`null` without catalogues), and `inputsRecord`, the file a dev build records its inputs in.
 * `looks`, the theme's four resolved looks as wire color names to hex, lets text on a gradient
 * be measured against its stops. `minify` defaults to release builds with a shared chunk.
 */
// A page renamed only in case still "exists" on a case-insensitive disk under its old name.
function existsExactly(root, page) {
  let dir = root;
  for (const part of page.split('/')) {
    try { if (!readdirSync(dir).includes(part)) return false; } catch { return false; }
    dir = resolve(dir, part);
  }
  return true;
}

export { lxappPages } from './pages.mjs';

/** The line of `importer` that imports `specifier`, for a problem that names it. */
function importLine(importer, specifier) {
  let lines = [];
  try { lines = readFileSync(importer, 'utf8').split('\n'); } catch {}
  const quoted = [`'${specifier}'`, `"${specifier}"`];
  const index = lines.findIndex(line => quoted.some(text => line.includes(text)));
  return index < 0 ? 1 : index + 1;
}

// Lines a dev session already showed; the compiler lives as long as the session.
const devTextReported = new Set();

export async function buildPages(root, pages, output, catalogs = {}, { dev = false, messages: messagesPath, inputsRecord, chunks = true, looks, minify, languages = [] } = {}) {
  if (messagesPath === undefined || (messagesPath !== null && typeof messagesPath !== 'string')) throw TypeError('buildPages: `messages` is required: the compiled i18n index.js, or null');
  if (typeof inputsRecord !== 'string') throw TypeError('buildPages: `inputsRecord` is required: the file a dev build records its inputs in');
  const { version } = JSON.parse(await readFile(new URL('../package.json', import.meta.url), 'utf8'));
  root = await realpath(resolve(root)); output = resolve(output);
  const { strictClasses } = appSettings(root);
  // A `logic: false` lxapp: links only Logic could follow are build errors.
  const logic = appLogic(root);
  const analyzeFile = (path, contents, label, id, loader, dev, colors) => analyze(path, contents, label, id, loader, dev, colors, logic);
  // Every page's authoring problems are collected, so one build names all of them.
  const inputs = {}, warnings = [], failures = [];
  // A component several pages import is reported once.
  if (languages !== undefined && !Array.isArray(languages)) throw TypeError('buildPages: `languages` is the lxapp\'s declared languages');
  const appColors = await appColorNames(root);
  if (appColors.problems.length) failures.push(appColors.problems.join('\n'));
  // Each place a className cannot be followed to literals, once per build.
  const untracedClasses = new Map();
  const aliasHints = new Set();
  const tsconfig = viewTsconfig(root);
  // Whether the theme's Tailwind compile was warm, and how many files needed fresh analysis.
  let warm = true;
  analysisHits = analysisMisses = 0;
  // The lxapp build compiles i18n/ here; registering it before the page module loads lets
  // `t` run in the first render.
  const compiledMessages = messagesPath === null ? null : resolve(root, messagesPath);
  if (compiledMessages && !existsSync(compiledMessages)) throw Error(`buildPages: no compiled messages at ${compiledMessages}`);
  const recordPath = resolve(root, inputsRecord);
  let chunk = null;
  if (chunks) {
    // In incremental dev swaps, `pages` may be a subset; union with the recorded built GPU pages
    // so `_view/dev.js` keeps sibling pages' shared/Liuli modules and stable `chunkBuildId`.
    let scanPages = pages;
    if (dev) {
      const prior = await readRecord(recordPath);
      const known = Object.keys(prior).filter(p => p !== 'lx:view' && existsExactly(root, p));
      scanPages = [...new Set([...known, ...pages])];
      // A moved chunk rebuilds every page; one rebuilt without its catalog would lose its actions.
      const missing = known.filter(page => !pages.includes(page) && !catalogs[page]);
      if (missing.length) throw Error(`pass the action catalogs of every built page; missing ${missing.join(', ')}`);
    }
    const sharedPackages = await discoverSharedPackages(root, scanPages, {
      tsconfig, runtimeRoot, publicEntry, jsx, compiledMessages,
    });
    chunk = await buildSharedChunk(root, output, {
      version, dev, appColors: appColors.names, tsconfig, runtime, publicEntry, host, jsx, runtimeRoot,
      compiledMessages, sharedPackages, analyze: analyzeFile, writeAtomic, shimDir: dirname(recordPath),
    });
    if (dev && chunk.chunkInputs.length) inputs['lx:view'] = chunk.chunkInputs;
    // Pages built against the chunk this one replaced would fail to load; build them too.
    if (chunk.replacedBuildId) pages = scanPages;
  }
  // The lxapp's one hand-written stylesheet; every page gets it, so no page imports it.
  const themeEntry = existsSync(join(root, 'theme', 'index.css')) ? join(root, 'theme', 'index.css') : null;
  const themeImport = themeEntry ? `import ${JSON.stringify(themeEntry)}; ` : '';
  const themeReal = themeEntry && realpathSync(themeEntry);
  // Every page depends on the theme and the catalogues, whether or not it bundles them.
  const appInputs = ['theme.json', ...(existsSync(join(root, 'i18n')) ? readdirSync(join(root, 'i18n')).map(name => `i18n/${name}`) : [])]
    .filter(path => existsSync(join(root, path)) && statSync(join(root, path)).isFile());
  const messages = !chunk && compiledMessages
    ? `import * as messages from ${JSON.stringify(compiledMessages)}; import { registerCatalogues } from ${JSON.stringify(runtime)}; registerCatalogues(messages);`
    : '';
  for (const page of pages) {
    const source = resolve(root, page);
    const rel = relative(root, source);
    const base = page.replace(/\.[jt]sx?$/, '');
    if (rel.startsWith('..') || isAbsolute(rel) || base === page) throw Error(`Invalid GPU page path: ${page}`);
    const catalog = catalogs[page] ?? { __names: [], __modes: {} };
    if (!Array.isArray(catalog.__names) || catalog.__names.some(name => typeof name !== 'string' || !['call', 'stream'].includes(catalog.__modes?.[name])))
      throw Error(`${page}: invalid GPU action metadata`);
    const candidates = new Set(), themes = new Map(), themeInputs = new Set(), sourceFiles = [], problems = [], fonts = [], bundledPackages = new Map(), sharedModules = new Set();
    let bundled;
    const pageEntry = themeImport + (chunk
      ? `import { render } from ${JSON.stringify(source)}; import { publishHost } from ${JSON.stringify(chunk.specifier)}; publishHost(render, ${JSON.stringify(catalog)}, ${JSON.stringify(base.split('\\').join('/'))});`
      : `${messages}import { render } from ${JSON.stringify(source)}; import { publishHost } from ${JSON.stringify(host)}; export { configureClasses, configureFonts, configureI18n, configureRelease, configureSourceMap, enableHotSwap } from ${JSON.stringify(runtime)}; publishHost(render, ${JSON.stringify(catalog)}, ${JSON.stringify(base.split('\\').join('/'))});`);
    const reimports = new Set();
    try {
      bundled = await build({
        stdin: { contents: pageEntry, resolveDir: root },
        bundle: true, write: false, format: 'cjs', target: 'es2020', jsxFactory: 'h', jsxFragment: 'Fragment',
        inject: [chunk ? chunk.jsxShim : jsx],
        ...(chunk ? { external: ['lx:view/*'] } : {}),
        minify: minify ?? (!!chunk && !dev),
        logLevel: 'silent',
        tsconfigRaw: tsconfig,
        // Dev builds keep a source map so runtime errors name the author's line.
        metafile: true,
        ...(dev ? { sourcemap: 'external', absWorkingDir: root, outfile: join(root, 'page.js') } : {}),
        plugins: [{ name: 'lingxia-view-language', setup(builder) {
          // Any re-resolve carries pluginData; answering only the author's import keeps it from looping.
          if (themeEntry) builder.onResolve({ filter: /\.css$/ }, async args => {
            if (args.pluginData || !args.importer || args.importer === '<stdin>') return;
            const resolved = await builder.resolve(args.path, { resolveDir: args.resolveDir, kind: args.kind, pluginData: { themeEntry: true } });
            if (resolved.path !== themeEntry || reimports.has(args.importer)) return;
            reimports.add(args.importer);
            problems.push(`${args.importer}:${importLine(args.importer, args.path)}: VIEW_CSS: the build applies theme/index.css to every page; remove this import`);
          });
          builder.onResolve({ filter: viewImport }, ({ path }) => chunk ? { path: chunk.specifier, external: true } : { path: viewModule(publicEntry, path) });
          if (chunk) {
            if (chunk.sharedByPath.size) {
              builder.onResolve({ filter: /.*/ }, async args => {
                if (args.pluginData?.skipShared || args.path.startsWith('lx:view/') || args.namespace === 'lx-pkg') return;
                const resolved = await builder.resolve(args.path, {
                  resolveDir: args.resolveDir,
                  kind: args.kind,
                  pluginData: { skipShared: true },
                });
                if (!resolved.path) return;
                const key = resolved.path.toLowerCase();
                if (chunk.sharedByPath.has(key)) return { path: key, namespace: 'lx-pkg' };
              });
              builder.onLoad({ filter: /.*/, namespace: 'lx-pkg' }, ({ path }) => {
                const entry = chunk.sharedByPath.get(path);
                // The page is checked and styled as if it bundled every chunk module it reaches.
                for (const module of chunk.closure(entry.abs)) {
                  if (sharedModules.has(module.path)) continue;
                  sharedModules.add(module.path);
                  for (const name of module.names) candidates.add(name);
                  if (module.file) sourceFiles.push(module.file);
                  problems.push(...module.problems);
                  if (module.owner) bundledPackages.set(module.owner.name, module.owner);
                }
                return { contents: packageProxySource(chunk.specifier, entry), loader: 'js' };
              });
            }
          }
          builder.onLoad({ filter: /\.css$/ }, async ({ path }) => {
            const loaded = new Set();
            const stylesheet = await loadStylesheet(path, [], { files: 0 }, loaded);
            for (const file of loaded) themeInputs.add(file);
            if (themeReal && realpathSync(path) !== themeReal && loaded.has(themeReal))
              problems.push(`${path}: VIEW_CSS: the build applies theme/index.css to every page; remove its @import here`);
            validateTokens(stylesheet);
            themes.set(path, stylesheet.toString());
            // Declared faces ship in the lxapp and load by their lxapp path.
            for (const face of fontFaces(stylesheet)) {
              const file = isAbsolute(face.url) ? face.url : resolve(dirname(path), face.url);
              const inside = relative(root, file).split('\\').join('/');
              if (inside.startsWith('..') || isAbsolute(inside)) problems.push(`${path}:${face.line}: VIEW_FONT: ${inside} is outside the lxapp; bundle the face file with it`);
              else if (!existsSync(file)) problems.push(`${path}:${face.line}: VIEW_FONT: ${inside} is declared by @font-face but missing`);
              // Faces load through the image transport and share its per-file cap.
              else if (statSync(file).size > limits.imageBytes) problems.push(`${path}:${face.line}: VIEW_FONT: ${inside} is over ${limits.imageBytes >> 20} MiB; subset the face`);
              else fonts.push({ family: face.family, src: inside, ...(face.weight ? { weight: face.weight } : {}), ...(face.style ? { style: face.style } : {}) });
            }
            return { contents: '', loader: 'js' };
          });
          // A JSON file the page imports can hold class names; esbuild still loads it.
          builder.onLoad({ filter: /\.json$/ }, async ({ path }) => {
            const walk = value => {
              if (typeof value === 'string') { for (const name of value.split(/\s+/)) if (name) candidates.add(name); }
              else if (value && typeof value === 'object') Object.values(value).forEach(walk);
            };
            // Malformed JSON is esbuild's to report.
            try { walk(JSON.parse(await readFile(path, 'utf8'))); } catch {}
            return undefined;
          });
          builder.onLoad({ filter: scriptModule }, async ({ path }) => {
            if (path.toLowerCase().startsWith(runtimeRoot) || (compiledMessages && dirname(path) === dirname(compiledMessages))) return;
            const contents = await readFile(path, 'utf8');
            if (!authored(root, path)) {
              const owner = packageOf(path);
              // Plain JavaScript from a package not written for the View (three.js) bundles as it is.
              if (owner && !viewPackage(owner.dir) && /\.[cm]?js$/.test(path) && !contents.includes('@lingxia/view')) return;
              if (owner) bundledPackages.set(owner.name, owner);
            }
            const loader = scriptLoader(path);
            const label = relative(root, path).split('\\').join('/');
            const analyzed = analyzeFile(path, contents, label, sourceLabel(root, path), loader, dev, appColors.names);
            problems.push(...analyzed.problems);
            sourceFiles.push(analyzed.file);
            for (const name of analyzed.names) candidates.add(name);
            return { contents: analyzed.annotated, loader, resolveDir: dirname(path) };
          });
        } }],
      });
    } catch (error) {
      if (!problems.length) throw error;
    }
    // The injected entry aside, a page keeps its one stylesheet of its own.
    if ([...themes.keys()].filter(path => !themeReal || realpathSync(path) !== themeReal).length > 1)
      problems.push(`${page}: VIEW_CSS: import one shared @theme stylesheet per page`);
    const tokenPackages = peerTokenPackages(root, bundledPackages, problems);
    // Packages' tokens sit below the app's own, so the app's stylesheet overrides any of them.
    const packageSheets = await packageTokens(root, tokenPackages, problems);
    for (const hint of literalAliasHints(packageSheets, themes, path => sourceLabel(root, path))) aliasHints.add(hint);
    const theme = [...packageSheets, ...themes.values(), appColors.theme].join('\n');
    warm &&= tailwindWarm(theme);
    const checker = moduleChecker(sourceFiles, checkerOptions(root));
    const { usages, untraced } = collectClassAnalysis(sourceFiles, checker);
    for (const place of untraced) {
      const location = packageRelative(root, place.location);
      untracedClasses.set(`${location}\0${place.reason}`, { ...place, location });
    }
    // A className followed to literals adds the classes it traced, though no single string spells them
    // (a template over known parts, a cx map passed by name); an untraced part is left to run time.
    for (const { value } of usages) for (const name of value.split(/\s+/)) if (name) candidates.add(name);
    // `font-sans` lowers the theme's `--font-sans`; a non-default one is the page's family.
    const classes = await compileUtilities(new Set([...candidates, 'font-sans']), theme);
    const sans = classes.find(rule => rule.name === 'font-sans');
    if (sans?.error && !candidates.has('font-sans')) problems.push(`${page}: VIEW_FONT: --font-sans: ${sans.error.message}`);
    const pageFamily = sans?.style?.fontFamily === 'sans-serif' ? undefined : sans?.style?.fontFamily;
    const rulesByName = new Map();
    for (const rule of classes) rulesByName.set(rule.name, [...(rulesByName.get(rule.name) ?? []), rule]);
    const unknown = [...new Set(usages.flatMap(({ value }) => value.split(/\s+/)).filter(name => name && !rulesByName.has(name)))];
    const suggestions = await nearestSupported(unknown, theme);
    for (const { value, location, tag, focusable, disabled } of usages) {
      const names = value.split(/\s+/).filter(Boolean);
      const grid = names.includes('grid');
      for (const name of names) {
        const found = rulesByName.get(name) ?? [undefined];
        for (const problem of new Set(found.flatMap(rule => classProblems(rule, name, tag, suggestions, grid, focusable)))) problems.push(`${location}: ${problem}`);
        const tint = !disabled && found.map(rule => rule && !rule.error && !disabledEdge(rule, name) && edgeRole({ ...rule.style, ...rule.shadow })).find(Boolean);
        const fill = tint && found.some(rule => rule?.shadow?.insetRingColor) && pressedFill(names, rulesByName);
        if (tint && !fill && !softFilled(tint, names, rulesByName)) problems.push(`${location}: VIEW_CLASS_EDGE: ${name} tints an edge ${tint}, which high contrast does not strengthen; use a line role: border-line or ring-line for a separator, border-line-strong or ring-line-strong for an interactive boundary`);
      }
      const divider = !disabled && dividerFill(names, rulesByName);
      if (divider) problems.push(`${location}: VIEW_CLASS_EDGE: ${divider.name} fills a 1 px divider ${divider.tint}, which high contrast does not strengthen; use bg-line`);
      for (const problem of gradientTextProblems(names, rulesByName, looks)) problems.push(`${location}: ${problem}`);
    }
    const ownFile = file => !file.fileName.includes(`${sep}node_modules${sep}`);
    const transformed = transformedHolderProblems(sourceFiles, checker, rulesByName, ownFile);
    problems.push(...transformed.errors);
    problems.push(...moduleJsxProblems(sourceFiles.filter(ownFile)));
    problems.push(...vectorPathProblems(sourceFiles.filter(ownFile)));
    // Only the lxapp's own files: a package's text is the package's to translate.
    const text = languages.length > 1
      ? hardcodedTextWarnings(sourceFiles.filter(file => ownFile(file) && resolve(file.fileName).startsWith(root + sep)), languages)
      : [];
    if (!dev) problems.push(...text);
    if (problems.length) {
      const lines = report(problems.map(line => packageRelative(root, line)), rel);
      failures.push(`${page}: ${lines.count} authoring problem${lines.count === 1 ? '' : 's'}\n${lines.text}`);
      continue;
    }
    const perf = await perfWarnings(root, sourceFiles, checker, rulesByName);
    if (perf.length) {
      const lines = report(perf.map(line => packageRelative(root, line)), rel);
      warnings.push(...lines.text.split('\n'));
      console.warn(`${page}: ${lines.count} performance warning${lines.count === 1 ? '' : 's'}\n${lines.text}`);
    }
    const own = sourceFiles.filter(ownFile);
    const inert = [...inertControlWarnings(own), ...transformed.warnings];
    if (inert.length) {
      const lines = report(inert.map(line => packageRelative(root, line)), rel);
      warnings.push(...lines.text.split('\n'));
      console.warn(`${page}: ${lines.count} control warning${lines.count === 1 ? '' : 's'}\n${lines.text}`);
    }
    const statics = staticStyleWarnings(own);
    if (statics.length) {
      const lines = report(statics.map(line => packageRelative(root, line)), rel);
      warnings.push(...lines.text.split('\n'));
      console.warn(`${page}: ${lines.count} style warning${lines.count === 1 ? '' : 's'}\n${lines.text}`);
    }
    // A dev session only warns, once per line: text is translated after it reads right.
    if (dev && text.length) {
      const fresh = text.filter(line => !devTextReported.has(line));
      for (const line of fresh) devTextReported.add(line);
      if (fresh.length) {
        const lines = report(fresh.map(line => packageRelative(root, line)), rel);
        warnings.push(...lines.text.split('\n'));
        console.warn(`${page}: ${lines.count} text warning${lines.count === 1 ? '' : 's'}\n${lines.text}`);
      }
    }
    const dest = join(output, `${base}.js`);
    await mkdir(dirname(dest), { recursive: true });
    const code = bundled.outputFiles.find(file => !file.path.endsWith('.map'));
    const map = bundled.outputFiles.find(file => file.path.endsWith('.map'));
    const spliced = insertCheckpoints(code.text.replace(/\n\/\/# sourceMappingURL=.*\n?$/, '\n'));
    // Reached through the chunk's exports or the page's own: esbuild drops the entry's unused imports, and minifying renames locals.
    let module = spliced.code +
      `var __lxView = ${chunk ? `require(${JSON.stringify(chunk.specifier)})` : 'module.exports'};\n` +
      `__lxView.configureClasses(${JSON.stringify(classes)});\n` +
      (fonts.length || pageFamily ? `__lxView.configureFonts(${JSON.stringify(fonts)}${pageFamily ? `, ${JSON.stringify(pageFamily)}` : ''});\n` : '');
    if (map) {
      const { sources, mappings: built } = JSON.parse(map.text);
      const mappings = spliced.remap(built, PREFIX_LINES);
      // The lxapp's files and other packages' are named as in build problems; the View runtime stays anonymous.
      const named = sources.map(path => {
        const file = resolve(root, path);
        return path === '<stdin>' || file.toLowerCase().startsWith(runtimeRoot) ? null : sourceLabel(root, file);
      });
      module += `__lxView.configureSourceMap(${JSON.stringify({ sources: named, mappings })});\n`;
      module += `__lxView.enableHotSwap();\n`;
    } else if (!dev) {
      module += `__lxView.configureI18n(false);\n__lxView.configureRelease();\n`;
    }
    const manifest = moduleManifest(version, {
      checkpoints: spliced.count,
      ...(chunk ? {
        chunkBuildId: chunk.chunkBuildId, catalogueChunk: chunk.catalogueChunk,
        catalogueSource: chunk.catalogueSource, catalogueLanguages: chunk.catalogueLanguages,
      } : {}),
    });
    await writeAtomic(dest, wrapScript(manifest, module));
    // Dev builds record each page's inputs so `lingxia dev` can rebuild only the pages an edit touches:
    // the lxapp's files, a linked package's sources and token file (`../kit/src/x.tsx`), and a linked
    // View runtime's. Installed packages, the View included, do not change under a session.
    {
      const tokenFiles = [...tokenPackages.values()].filter(owner => typeof owner.tokens === 'string').map(owner => relative(root, resolve(owner.dir, owner.tokens)));
      const themeFiles = [...new Set([...themes.keys(), ...themeInputs])].map(path => relative(root, path));
      // esbuild names inputs from its working directory: the root in dev, else the process's.
      const bundledFiles = Object.keys(bundled.metafile.inputs).filter(path => path !== '<stdin>').map(path => relative(root, resolve(dev ? root : process.cwd(), path)));
      inputs[page] = [...new Set([...bundledFiles, ...themeFiles, ...tokenFiles, ...appInputs])]
        .filter(path => !path.split(/[\\/]/).includes('node_modules'))
        .map(path => path.split('\\').join('/'));
    }
  }
  // A value built at run time may name classes the table lacks; strictClasses also names each className not followed to literals.
  const classWarnings = [...untracedClasses.values()].filter(place => place.built || strictClasses)
    .map(place => `${place.location}: VIEW_CLASS: ${place.reason}; ${place.built ? 'its classes exist only at run time, so the table may lack them' : 'write it where the build can follow it to literals'}`);
  if (classWarnings.length) {
    const lines = report(classWarnings, '');
    warnings.push(...lines.text.split('\n'));
    console.warn(`${lines.count} class warning${lines.count === 1 ? '' : 's'}\n${lines.text}`);
  }
  if (aliasHints.size) {
    const lines = report([...aliasHints], '');
    warnings.push(...lines.text.split('\n'));
    console.warn(`${lines.count} theme warning${lines.count === 1 ? '' : 's'}\n${lines.text}`);
  }
  if (failures.length) throw Error(failures.join('\n'));
  if (dev && Object.keys(inputs).length) {
    const path = recordPath;
    // A page deleted since its last build leaves the record; an edit it shared would plan it again.
    const previous = Object.fromEntries(Object.entries(await readRecord(path))
      .filter(([page, files]) => Array.isArray(files) && (page === 'lx:view' || existsSync(resolve(root, page)))));
    await mkdir(dirname(path), { recursive: true });
    await writeAtomic(path, JSON.stringify({ ...previous, ...inputs }, null, 1) + '\n');
  }
  return { warnings, warm, analyzed: analysisMisses, pages, inputs, untracedClasses: [...untracedClasses.values()] };
}
