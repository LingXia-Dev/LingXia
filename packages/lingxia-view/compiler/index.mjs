import { build, copyFile, createHash, existsSync, readFileSync, readdirSync, realpathSync, statSync, readFile, mkdir, writeFile, realpath, rename, rm, resolve, dirname, join, relative, isAbsolute, sep, basename, packagePath } from './host.mjs';
import { collectClassAnalysis, elementKind, stringLiterals } from './class-usage.mjs';
import { admissionProblems } from './admission.mjs';
import { perfWarnings } from './perf.mjs';
import { eraseTranslate, hardcodedTextWarnings } from './text.mjs';
import { stabilizeClosures, volatileComponent, ownDeclarations } from './stable-closures.mjs';
import { spliceInserts, insertionMapComment } from './insertion-map.mjs';
import { staticStyleWarnings } from './static-style.mjs';
import { glassMergeConflicts, glassProblems } from './glass.mjs';
import { inertControlWarnings } from './inert-controls.mjs';
import { moduleJsxProblems } from './module-jsx.mjs';
import { vectorPathProblems } from './vector-paths.mjs';
import { transformedHolderProblems } from './transformed-holders.mjs';
import {
  findAncestor,
  forEachChild,
  isFunctionLike,
  isNumericLiteral,
  isStringLike,
  isStringLiteral,
  isTypeNode,
  jsxAttrName,
  jsxTagNameText,
  moduleChecker,
  nodeText,
  parseSource,
  position,
  propKeyName,
  scriptLoader,
  scriptModule,
  sourceChecker,
  stringValue,
  unwrapExpression,
  unwrapParens,
} from './source.mjs';
import { moduleManifest, wrapScript, PREFIX_LINES } from './compatibility.mjs';
import { boundedRuntime, insertCheckpoints, patternSites, reservedNames } from './checkpoints.mjs';
import { discoverSharedPackages, buildSharedChunk, packageProxySource, viewImport, viewModule } from './chunks.mjs';
import { compileUtilities, tailwindWarm, hydrateTailwindCache, snapshotTailwindCache, appColorTheme } from './tailwind.mjs';
import { gradientTextProblems } from './gradient-text.mjs';
import { nearestSupported, wrongPropHint } from './suggest.mjs';
import { componentPropProblems } from './component-props.mjs';
import postcss from 'postcss';
import { loadStylesheet, validateTokens, fontFaces } from './stylesheets.mjs';
import { checkerOptions, viewTsconfig } from './tsconfig.mjs';
import { deniedGlobal } from './worker-scope.mjs';
import { appLogic, appSettings, authored, namedSources, packageOf, sourceLabel, peerTokenPackages, viewPackage } from './packages.mjs';
import { colorProblem } from '../src/style/color.js';
import { parseFont, parseFontLonghand } from '../src/style/font.js';
import { elements, kindOf, style as styleTable, commonProps, limits, authoringRules } from '../src/generated/contract.js';
import { classElementProblem, appliesTo, glassBackdropProblem, glassPresence, glassPresenceProblem, gridProblem, gridRefuses, tagHint, styleValueProblem } from '../src/style/hints.js';
import { AUDIO_NODES, AUDIO_MISSING_CONSTRUCTORS, AUDIO_MISSING_MEMBERS } from '../src/runtime/audio-nodes.js';

const runtime = packagePath('src/internal.js');
const publicEntry = packagePath('src/index.js');
const jsx = packagePath('src/runtime/jsx.js');
const host = packagePath('src/host.js');
const runtimeRoot = dirname(runtime).toLowerCase();
const has = (object, key) => Object.prototype.hasOwnProperty.call(object, key);
const literalText = node => isNumericLiteral(node) ? String(node.value) : (stringValue(node) ?? '');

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

async function copyAtomic(src, path) {
  const temp = `${path}.${process.pid}.${++temps}.tmp`;
  try {
    await copyFile(src, temp);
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
// Controls whose children are part of their press (`children: content`).
const pressableTags = new Set(['button', 'checkbox', 'switch']);

// What written inside a pressable control fails at run time, with the runtime's words. A
// component's own output is its own, but for `<List>`, which is a list; a popover counts only
// when its mode is written or absent.
function refusedInControl(node, report, isList) {
  if (node.type !== 'JSXElement') return forEachChild(node, child => refusedInControl(child, report, isList));
  const tag = jsxTagNameText(node.openingElement.name);
  if (isList(tag)) return report(node.openingElement, refusalInControl('list', []));
  if (!/^[a-z][a-z0-9-]*$/.test(tag) || pressableTags.has(tag)) return;
  const problem = refusalInControl(tag, node.openingElement.attributes);
  if (problem) report(node.openingElement, problem);
  for (const child of node.children) refusedInControl(child, report, isList);
}

function refusalInControl(tag, attributes) {
  const beside = 'cannot sit inside a pressable control; put it beside the control';
  if (tag === 'dialog') return `VIEW_BUTTON: a <dialog> ${beside}`;
  if (tag === 'scroll' || tag === 'webview') return `VIEW_BUTTON: a <${tag}> ${beside}`;
  if (tag === 'list') return `VIEW_BUTTON: a <List> ${beside}`;
  if (tag !== 'popover') return undefined;
  const mode = attributes.find(prop => prop.type === 'JSXAttribute' && jsxAttrName(prop) === 'mode');
  if (!mode && attributes.some(prop => prop.type === 'JSXSpreadAttribute')) return undefined;
  let value = mode?.value;
  if (value?.type === 'JSXExpressionContainer') value = unwrapParens(value.expression);
  const kind = !mode ? 'auto' : value && isStringLike(value) ? stringValue(value) : undefined;
  return kind === 'auto' || kind === 'manual'
    ? `VIEW_BUTTON: a <popover mode="${kind}"> cannot sit inside a pressable control; put it beside the control (a mode="hint" may stay)`
    : undefined;
}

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
  return [...common, 'data-testid', ...Object.keys(props), ...(binding ? ['bind', 'value', 'defaultValue', binding.event, binding.end, binding.pair?.values, binding.pair?.labels] : []), ...(open ? ['bind'] : [])].filter(Boolean);
};

export function styleProblem(tag, name) {
  if (!has(styleTable, name) || styleTable[name].internal) return `VIEW_STYLE: unknown style property ${name}`;
  if (!kindOf(tag).style.includes(name)) return `VIEW_STYLE: ${name} is not supported on <${tag}>${appliesTo(name)}`;
}

/** Every authoring problem in one module, as `file:line:col: CODE: message`. */
// Controls a screen reader announces need a name; the fix is named in the message.
const labeled = new Set(['input', 'textarea', 'slider', 'select', 'dialog', 'webview', 'canvas']);
const contentNamed = new Set(['button', 'link', 'checkbox', 'switch']);
function unnamed(tag, node) {
  const attributes = node.attributes;
  if (attributes.some(attr => attr.type === 'JSXSpreadAttribute')) return undefined;
  const hasAttr = name => attributes.some(prop => prop.type === 'JSXAttribute' && jsxAttrName(prop) === name);
  if (tag === 'image' && !hasAttr('alt')) return 'VIEW_A11Y: <image> needs alt (describe it, or alt="" when decorative)';
  if (labeled.has(tag) && !hasAttr('aria-label'))
    return `VIEW_A11Y: <${tag}> needs an accessible name; add aria-label="…"${editors.has(tag) ? ' (a placeholder is a hint, not a name)' : ''}`;
  if (contentNamed.has(tag) && !hasAttr('aria-label') && (node.selfClosing || !spoken(node.parent)))
    return `VIEW_A11Y: <${tag}> has no text to name it; add text or aria-label="…"`;
  return undefined;
}
// Whether children may produce text: literal text, an expression, or a text element.
function spoken(element) {
  return element.children.some(child => {
    if (child.type === 'JSXText') return child.value.trim() !== '';
    if (child.type === 'JSXExpressionContainer') return child.expression.type !== 'JSXEmptyExpression';
    if (child.type === 'JSXElement') {
      const name = jsxTagNameText(child.openingElement.name);
      return ['text', 'span'].includes(name) || /^[A-Z]/.test(name) || (!child.openingElement.selfClosing && spoken(child));
    }
    return false;
  });
}

function numericStyleLiterals(checker, node, seen = new Set()) {
  node = unwrapExpression(node);
  if (!node || seen.has(node)) return [];
  seen = new Set(seen).add(node);
  if (isNumericLiteral(node)) return [node.value];
  if (node.type === 'UnaryExpression' && (node.operator === '-' || node.operator === '+')) {
    const inner = unwrapParens(node.argument);
    if (isNumericLiteral(inner)) return [node.operator === '-' ? -inner.value : inner.value];
  }
  if (node.type === 'ConditionalExpression') {
    return [...numericStyleLiterals(checker, node.consequent, seen), ...numericStyleLiterals(checker, node.alternate, seen)];
  }
  if (node.type === 'Identifier') {
    const sym = checker.resolveSymbol(node);
    if (sym?.kind === 'variable' && sym.varKind === 'const' && sym.initializer && !sym.declare) {
      return numericStyleLiterals(checker, sym.initializer, seen);
    }
  }
  return [];
}

// Whether a fragment is what the exported `render` returns: the page root must be one box.
function pageRoot(node) {
  let cur = node;
  while (
    cur.parent && (
      cur.parent.type === 'ParenthesizedExpression' ||
      cur.parent.type === 'ConditionalExpression' ||
      cur.parent.type === 'LogicalExpression' ||
      cur.parent.type === 'BinaryExpression'
    )
  ) {
    cur = cur.parent;
  }
  const owner = cur.parent?.type === 'ReturnStatement'
    ? findAncestor(cur.parent, isFunctionLike)
    : cur.parent?.type === 'ArrowFunctionExpression' && cur.parent.body === cur
      ? cur.parent
      : undefined;
  if (!owner) return false;
  const name = owner.id?.name ?? (owner.parent?.type === 'VariableDeclarator' && owner.parent.id.type === 'Identifier' ? owner.parent.id.name : undefined);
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
  node = unwrapExpression(node);
  if (!node) return found;
  if (node.type === 'ConditionalExpression') {
    literalTargets(node.consequent, found);
    literalTargets(node.alternate, found);
  } else if (node.type === 'ObjectExpression') {
    found.push(node);
  }
  return found;
}

const isOptionalCall = call => Boolean(call.optional || (call.callee?.type === 'MemberExpression' && call.callee.optional));

function localFunctionTarget(checker, expr) {
  expr = unwrapExpression(expr);
  if (!expr) return undefined;
  const sym = checker.resolveSymbol(expr);
  if (!sym) return undefined;
  if (sym.kind === 'function' && sym.node?.body) return sym.node;
  if (sym.kind === 'variable' && sym.initializer) {
    const init = unwrapExpression(sym.initializer);
    if (isFunctionValue(init)) return init;
  }
  return undefined;
}

function collectHookCallers(file, checker) {
  const hookByFn = new Map();
  const edges = new Map();
  const scan = node => {
    if (isFunctionLike(node) && node.body) {
      const walkBody = inner => {
        if (inner !== node && isFunctionLike(inner)) return;
        const hook = keyedHook(inner);
        if (hook && !hookByFn.has(node)) hookByFn.set(node, hook);
        else if (inner.type === 'CallExpression' && !isOptionalCall(inner)) {
          const target = localFunctionTarget(checker, inner.callee);
          if (target) {
            if (!edges.has(node)) edges.set(node, new Set());
            edges.get(node).add(target);
          }
        }
        forEachChild(inner, walkBody);
      };
      walkBody(node.body);
    }
    forEachChild(node, scan);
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

function isNonReferenceIdentifier(node) {
  const p = node.parent;
  if (!p) return false;
  if (p.type === 'Property' && p.key === node && !p.computed) return true;
  if (p.type === 'MemberExpression' && p.property === node && !p.computed) return true;
  if ((p.type === 'MethodDefinition' || p.type === 'PropertyDefinition' || p.type === 'AccessorProperty') && p.key === node && !p.computed) return true;
  if ((p.type === 'LabeledStatement' || p.type === 'BreakStatement' || p.type === 'ContinueStatement') && p.label === node) return true;
  if (p.type === 'ImportSpecifier' || p.type === 'ImportDefaultSpecifier' || p.type === 'ImportNamespaceSpecifier' || p.type === 'ExportSpecifier') return true;
  if (p.type === 'MetaProperty') return true;
  return false;
}

function nodePathFrom(root, target) {
  const path = [];
  for (let cur = target; cur && cur !== root; cur = cur.parent) path.push(cur);
  path.push(root);
  path.reverse();
  return path;
}

function alwaysExits(node) {
  if (!node) return false;
  if (node.type === 'ReturnStatement' || node.type === 'ThrowStatement') return true;
  if (node.type === 'BlockStatement') {
    return node.body.some(alwaysExits);
  }
  if (node.type === 'IfStatement') {
    return Boolean(node.alternate) && alwaysExits(node.consequent) && alwaysExits(node.alternate);
  }
  return false;
}

function mutuallyExclusiveCalls(ownerBody, earlier, later) {
  const pathA = nodePathFrom(ownerBody, earlier);
  const pathB = nodePathFrom(ownerBody, later);
  let i = 0;
  while (i < pathA.length && i < pathB.length && pathA[i] === pathB[i]) i++;
  if (i === 0 || i >= pathA.length || i >= pathB.length) return false;
  const lca = pathA[i - 1], childA = pathA[i], childB = pathB[i];
  if (lca.type === 'IfStatement' || lca.type === 'ConditionalExpression') {
    return (childA === lca.consequent && childB === lca.alternate) || (childA === lca.alternate && childB === lca.consequent);
  }
  if (lca.type === 'SwitchStatement') return childA !== childB;
  if (lca.type === 'BlockStatement') {
    // If `earlier` is inside a branch of `childA` that always exits (e.g. `if (c) { return makeField(); }`),
    // execution cannot reach `later` in the same block.
    for (let k = i; k < pathA.length; k++) {
      const step = pathA[k];
      if (step.type === 'ReturnStatement' || step.type === 'ThrowStatement') return true;
      if (step.type === 'BlockStatement' && k > i && alwaysExits(step)) return true;
    }
  }
  return false;
}

export function audit(source, filename, { appColors, logic = true, file: parsedFile } = {}) {
  const file = parsedFile ?? parseSource(filename, source);
  const checker = sourceChecker(file);
  const isListTag = listTagOf(file);
  const isKeyCommand = viewCallee(file, 'useKeyCommand');
  const hookByFn = collectHookCallers(file, checker);
  const hookHelperCalls = new Map();
  const problems = [];
  const reportNode = (node, message) => problems.push(`${filename}:${position(file, node)}: ${message}`);
  // `color`, `offsetColor`, `fill` and `stroke` string literals anywhere in a style or prop value.
  const literalColorsIn = (node, where, visitLiteral) => {
    const walk = child => {
      if (child.type === 'Property' && !child.computed && !child.method) {
        const key = propKeyName(child.key);
        if (['color', 'offsetColor', 'fill', 'stroke'].includes(key)) {
          for (const literal of stringLiterals(checker, child.value)) visitLiteral(key, literal);
        }
      }
      forEachChild(child, walk);
    };
    walk(node);
  };
  const nestedColors = (node, where, stops) => literalColorsIn(node, where, (_, literal) => {
    const problem = colorProblem(literalText(literal), where, appColors, { current: !stops });
    if (problem) reportNode(literal, problem);
  });
  const vectorColors = node => literalColorsIn(node, 'vector', (key, literal) => {
    const text = literalText(literal);
    if ((key === 'fill' || key === 'stroke') && (text === 'none' || /^url\(#.+\)$/.test(text))) return;
    const problem = colorProblem(text, `a vector ${key === 'color' ? 'gradient stop' : key}`, appColors, { current: key !== 'color' });
    if (problem) reportNode(literal, problem);
  });
  // `ctx.fillStyle = …`, `ctx.font = …` and `gradient.addColorStop(…, color)` on the View's canvas types.
  const canvasTarget = (node, names) => checker.isCanvasTarget(node, names);
  const isAsNever = expr => {
    while (expr?.type === 'ParenthesizedExpression') expr = expr.expression;
    return expr?.type === 'TSAsExpression' && expr.typeAnnotation?.type === 'TSNeverKeyword';
  };

  const visit = node => {
    if (isTypeNode(node)) return;
    if (node.type === 'CallExpression' && node.arguments[0] && isKeyCommand(node.callee)) {
      for (const literal of stringLiterals(checker, node.arguments[0])) {
        const refused = authoringRules.key.useKeyCommand, key = literalText(literal);
        if (has(refused, key)) reportNode(literal, `VIEW_KEY_COMMAND: ${refused[key]}`);
      }
    }
    if (
      node.type === 'AssignmentExpression' &&
      node.operator === '=' &&
      node.left.type === 'MemberExpression' &&
      !node.left.computed &&
      ['fillStyle', 'strokeStyle', 'shadowColor', 'font'].includes(node.left.property.name) &&
      !isAsNever(node.right) &&
      canvasTarget(node.left.object, ['CanvasContext'])
    ) {
      for (const literal of stringLiterals(checker, node.right)) {
        const property = node.left.property.name;
        const text = literalText(literal);
        const problem = property === 'font' ? fontProblem('font', text) : colorProblem(text, `ctx.${property}`, appColors);
        if (problem) reportNode(literal, problem);
      }
    }
    if (
      node.type === 'CallExpression' &&
      node.callee.type === 'MemberExpression' &&
      !node.callee.computed &&
      node.callee.property.name === 'addColorStop' &&
      node.arguments[1] &&
      !isAsNever(node.arguments[1]) &&
      canvasTarget(node.callee.object, ['CanvasGradient'])
    ) {
      for (const literal of stringLiterals(checker, node.arguments[1])) {
        const problem = colorProblem(literalText(literal), 'addColorStop', appColors);
        if (problem) reportNode(literal, problem);
      }
    }
    if (node.type === 'JSXFragment' && pageRoot(node)) {
      reportNode(node, 'VIEW_FRAGMENT: a page returns one layout node; put the fragment inside <page>');
    }
    if (node.type === 'JSXElement' && pressableTags.has(jsxTagNameText(node.openingElement.name))) {
      const content = node.children.filter(child => !(child.type === 'JSXText' && !child.value.trim()));
      const only = content.length === 1 && content[0].type === 'JSXElement' ? content[0] : undefined;
      const inner = only && jsxTagNameText(only.openingElement.name);
      if (inner && interactiveTags.has(inner)) {
        reportNode(node.openingElement, `VIEW_BUTTON: <${jsxTagNameText(node.openingElement.name)}> holds only a <${inner}>; put the action on that control`);
      } else for (const child of node.children) refusedInControl(child, reportNode, isListTag);
    }
    if (node.type === 'JSXOpeningElement' && node.name.type === 'JSXIdentifier' && /^[A-Z]/.test(node.name.name)) {
      // `<Part key={Part.name}>`: release builds rename functions, so the key and every local
      // state under it would change between builds.
      for (const prop of node.attributes) {
        const value = prop.type === 'JSXAttribute' && jsxAttrName(prop) === 'key' && prop.value?.type === 'JSXExpressionContainer' && prop.value.expression;
        if (value && value.type === 'MemberExpression' && !value.computed && value.property.name === 'name' &&
            value.object.type === 'Identifier' && value.object.name === node.name.name) {
          reportNode(prop, `VIEW_KEY: ${node.name.name}.name is not a stable key; release builds rename functions, so key by a label or index`);
        }
      }
    }
    if (node.type === 'JSXOpeningElement' && node.name.type === 'JSXIdentifier' && /^[a-z]/.test(node.name.name)) {
      const tag = node.name.name;
      // An element behind a component (`<list>` behind `<List>`) is not written as JSX.
      const intrinsic = has(elements, tag) && !elements[tag].component;
      const problem = intrinsic && unnamed(tag, node);
      if (problem) reportNode(node, problem);
      if (intrinsic) for (const [atNode, message] of admissionProblems(node)) reportNode(atNode, message);
      if (tag === 'link') {
        const named = name => node.attributes.some(prop => prop.type === 'JSXSpreadAttribute' || jsxAttrName(prop) === name);
        if (!named('to') && !named('onClick') && !named('popoverTarget') && !named('interestFor')) {
          reportNode(node, 'VIEW_LINK: a <link> needs to, onClick, popoverTarget or interestFor, disabled or not; disabled only stops the press');
        }
      }
      if (!intrinsic) {
        reportNode(node, `VIEW_TAG: unsupported tag <${tag}>${tag === 'list' ? '; use <List> from @lingxia/view' : tagHint(tag)}`);
      } else {
        for (const prop of node.attributes) {
          if (prop.type === 'JSXSpreadAttribute') {
            for (const propName of checker.declaredPropertyNames(prop.argument)) {
              if (!acceptsProp(tag, propName)) {
                reportNode(prop, `VIEW_PROP: ${propName} is not a property of <${tag}> (spread)${wrongPropHint(propName, acceptedProps(tag))}`);
              }
            }
            continue;
          }
          const key = jsxAttrName(prop);
          if (!acceptsProp(tag, key)) {
            reportNode(prop, `VIEW_PROP: ${key} is not a property of <${tag}>${wrongPropHint(key, acceptedProps(tag))}`);
          }
          // The build erases it, so only the literal it can see is meaningful.
          if (key === 'translate' && !(isStringLiteral(prop.value) && prop.value.value === 'no')) {
            reportNode(prop, 'VIEW_PROP: translate is written translate="no"; the build reads it and the page never receives it');
          }
          const rawExpr = prop.value?.type === 'JSXExpressionContainer' ? prop.value.expression : undefined;
          const expression = rawExpr?.type === 'JSXEmptyExpression' ? undefined : rawExpr;
          // Without Logic nothing can open another lxapp, a URL or a declared surface; a target
          // the build cannot see is still refused when pressed.
          if (!logic && key === 'to' && expression) {
            for (const target of literalTargets(expression)) {
              const named = target.properties.find(entry =>
                entry.type === 'Property' && !entry.computed && logicTargets.includes(propKeyName(entry.key)));
              if (named) {
                const kind = propKeyName(named.key);
                reportNode(named, `VIEW_LINK: to={{ ${kind} }} needs Logic, and lxapp.json sets "logic": false; link to one of this lxapp's pages ({ page }), tabs ({ tab }) or { back }, or turn Logic on and do it from Logic`);
              }
            }
          }
          if (tag === 'vector' && (key === 'paths' || key === 'gradients') && expression) vectorColors(expression);
          const style = key === 'style' ? unwrapExpression(expression) : undefined;
          if (style?.type === 'ObjectExpression') {
            for (const entry of style.properties) {
              if (entry.type !== 'Property' || entry.computed || entry.method || entry.kind !== 'init') continue;
              const name = propKeyName(entry.key);
              if (!name) continue;
              if (name === 'animation') reportNode(entry, 'VIEW_ANIMATION: inline animation is not supported; use animate-* utilities');
              else {
                const styleIssue = styleProblem(elementKind(node), name);
                if (styleIssue) reportNode(entry, styleIssue);
              }
              const valueExpr = entry.value;
              if (styleTable[name]?.lower === 'color') {
                for (const literal of stringLiterals(checker, valueExpr)) {
                  const colorIssue = colorProblem(literalText(literal), name, appColors);
                  if (colorIssue) reportNode(literal, colorIssue);
                }
              }
              if (name === 'boxShadow' || name === 'ring' || name === 'backgroundGradient') {
                nestedColors(valueExpr, name, name === 'backgroundGradient');
              }
              // A number is already px (or a weight, or a line-height multiplier).
              if (name === 'font' || fontLonghands.has(name)) {
                for (const literal of stringLiterals(checker, valueExpr)) {
                  if (isNumericLiteral(literal)) continue;
                  const fontIssue = fontProblem(name, literalText(literal));
                  if (fontIssue) reportNode(literal, fontIssue);
                }
              }
              for (const number of numericStyleLiterals(checker, valueExpr)) {
                const valueIssue = styleValueProblem(name, number);
                if (valueIssue) reportNode(entry, valueIssue);
              }
              for (const strNode of stringLiterals(checker, valueExpr)) {
                if (isNumericLiteral(strNode)) continue;
                const match = literalText(strNode).trim().match(/^(-?(?:\d+(?:\.\d+)?|\.\d+))%$/);
                if (match) {
                  const valueIssue = styleValueProblem(name, Number(match[1]));
                  if (valueIssue) reportNode(entry, valueIssue);
                }
              }
            }
          }
        }
      }
    }
    const hook = keyedHook(node);
    if (hook && inLoop(node)) {
      reportNode(node, `VIEW_HOOK: ${hook} runs in a loop, so its passes would share one state; render each item as a keyed component that calls it`);
    } else if (node.type === 'CallExpression' && !isOptionalCall(node)) {
      const target = localFunctionTarget(checker, node.callee);
      const indirect = target && hookByFn.get(target);
      if (inLoop(node)) {
        if (indirect) {
          reportNode(node, `VIEW_HOOK: ${nodeText(node.callee, file)} calls ${indirect} in a loop, so its passes would share one state; render each item as a keyed component that calls it`);
        }
      } else if (!hook && indirect) {
        const owner = findAncestor(node.parent, isFunctionLike);
        if (owner?.body) {
          let byTarget = hookHelperCalls.get(owner);
          if (!byTarget) hookHelperCalls.set(owner, byTarget = new Map());
          let seen = byTarget.get(target);
          if (!seen) byTarget.set(target, seen = []);
          const first = seen.find(prev => !mutuallyExclusiveCalls(owner.body, prev, node));
          if (first) {
            const calleeName = nodeText(node.callee, file);
            const suggested = `use${calleeName.replace(/^_+/, '').replace(/^./, c => c.toUpperCase()) || 'Hook'}`;
            reportNode(node, `VIEW_HOOK: ${calleeName} calls ${indirect} and runs again in the same render (first at ${position(file, first)}), so both calls share one hook site; rename it to ${suggested} so each call site gets its own key`);
          }
          seen.push(node);
        }
      }
      if (node.callee.type === 'MemberExpression' && !node.callee.computed && iterating.has(node.callee.property.name)) {
        for (const arg of node.arguments) {
          if (arg.type === 'SpreadElement') continue;
          const target = localFunctionTarget(checker, arg);
          const indirect = target && hookByFn.get(target);
          if (indirect) {
            reportNode(arg, `VIEW_HOOK: ${nodeText(arg, file)} calls ${indirect} in a loop, so its passes would share one state; render each item as a keyed component that calls it`);
          }
        }
      }
    }
    if (contextCall(node) && !moduleContext(node.parent)) {
      reportNode(node, 'VIEW_CONTEXT: createContext belongs at module top level, as a const');
    }
    // A global `lib.webworker` types that View lacks; a `typeof` feature test and a type are not uses.
    if (
      node.type === 'Identifier' &&
      !(node.parent?.type === 'UnaryExpression' && node.parent.operator === 'typeof') &&
      !typeOnly(node)
    ) {
      const problem = deniedGlobal(node.name);
      if (problem && !isNonReferenceIdentifier(node)) {
        const symbol = checker.getSymbolAtLocation(node);
        if (!symbol || symbol.declare || Boolean(symbol.file?.isDeclarationFile)) reportNode(node, problem);
      }
    }
    if (node.type === 'Identifier' && ['window', 'document', 'HTMLElement', 'localStorage'].includes(node.name)) {
      if (!isNonReferenceIdentifier(node) && !checker.getSymbolAtLocation(node)) {
        reportNode(node, `VIEW_DOM: ${node.name} is unavailable in GPU Views`);
      }
    }
    // `@lingxia/logic` (except its shared pure subpaths) and `@lingxia/native` belong to Logic; a View imports only types.
    if (node.type === 'ImportDeclaration' && isStringLiteral(node.source)) {
      const spec = node.source.value;
      const values = node.importKind !== 'type' && (node.specifiers.length === 0 || node.specifiers.some(s => s.importKind !== 'type'));
      if (values && isLogicOnlyModule(spec)) reportNode(node, logicOnlyMessage(spec));
    }
    if ((node.type === 'ExportNamedDeclaration' || node.type === 'ExportAllDeclaration') && node.source && isStringLiteral(node.source)) {
      const spec = node.source.value;
      const values = node.exportKind !== 'type' &&
        (node.type === 'ExportAllDeclaration' || node.specifiers.length === 0 || node.specifiers.some(s => s.exportKind !== 'type'));
      if (values && isLogicOnlyModule(spec)) reportNode(node, logicOnlyMessage(spec));
    }
    if (node.type === 'ImportExpression' && isStringLike(node.source)) {
      const spec = stringValue(node.source);
      if (isLogicOnlyModule(spec)) reportNode(node, logicOnlyMessage(spec));
    }
    // `lx` is Logic's; a View reaches it only through an action. A local binding named lx is fine.
    if (node.type === 'Identifier' && node.name === 'lx' && !isNonReferenceIdentifier(node)) {
      const symbol = checker.getSymbolAtLocation(node);
      const ambient = !symbol || symbol.declare || Boolean(symbol.file?.isDeclarationFile);
      if (ambient) reportNode(node, 'VIEW_LX: lx is Logic-only; do the call in a Logic action and call the action from the View');
    }
    forEachChild(node, visit);
  };
  visit(file);
  for (const { node, message } of reservedNames(file)) reportNode(node, message);
  return problems;
}

/** Whether `node` sits in a type, which the build erases: an annotation, a type query, an `implements`. */
function typeOnly(node) {
  for (let at = node.parent; at && at.type !== 'Program'; at = at.parent) {
    if (at.type === 'TSClassImplements') return true;
    if (isTypeNode(at)) return true;
  }
  return false;
}

// Web Audio the View mixer lacks, from the runtime's node table: a call names it at build, as it
// would be absent at run time.
const MIXED = AUDIO_NODES.filter(node => node.mixed).map(node => node.name);
const AUDIO_NODE_NAMES = `${MIXED.slice(0, -1).join(', ')} and ${MIXED.at(-1)}`;
const MISSING_MEMBERS = new Set([...AUDIO_NODES.filter(node => !node.mixed).map(node => node.factory), ...AUDIO_MISSING_MEMBERS]);
const MISSING_CLASSES = new Set([...AUDIO_NODES.filter(node => !node.mixed).map(node => node.constructor), ...AUDIO_MISSING_CONSTRUCTORS]);
const MISSING_TEXT = new RegExp(`\\b(${[...MISSING_MEMBERS, ...MISSING_CLASSES].join('|')})\\b`);

/**
 * The first Web Audio member or class `text` calls that the mixer lacks: `ctx.createConvolver()`,
 * `ctx.audioWorklet.addModule()`, `new ConvolverNode()`. Feature tests are not calls: `?.()`,
 * `if (ctx.createConvolver)`, `typeof ConvolverNode`, `'createConvolver' in ctx`; and a file
 * that reads the name without calling it counts as guarded.
 */
export function missingAudioCall(text) {
  if (!MISSING_TEXT.test(text)) return undefined;
  const source = parseSource('audio.tsx', text);
  const called = [], guarded = new Set(), used = new Set();
  const propName = node => node?.type === 'MemberExpression' && !node.computed && node.property.type === 'Identifier' ? node.property.name : undefined;
  const nameOf = node => propName(node) ?? (node?.type === 'Identifier' ? node.name : undefined);
  const visit = node => {
    if (node.type === 'CallExpression' && !node.optional && node.callee.type === 'MemberExpression' && !node.callee.optional) {
      const callee = node.callee;
      const member = propName(callee);
      if (member && MISSING_MEMBERS.has(member)) {
        called.push(member);
        used.add(callee);
      } else if (callee.object.type === 'MemberExpression' && !callee.object.optional) {
        const outer = propName(callee.object);
        if (outer && MISSING_MEMBERS.has(outer)) {
          // `ctx.audioWorklet.addModule()`.
          called.push(outer);
          used.add(callee.object);
        }
      }
    } else if (node.type === 'NewExpression' && MISSING_CLASSES.has(nameOf(node.callee))) {
      called.push(nameOf(node.callee));
      used.add(node.callee);
    } else if ((node.type === 'MemberExpression' || node.type === 'Identifier') && !used.has(node)) {
      const name = nameOf(node);
      const declared = node.type === 'Identifier' && node.parent?.type === 'MemberExpression' && !node.parent.computed && node.parent.property === node;
      if (!declared && name && (MISSING_MEMBERS.has(name) || MISSING_CLASSES.has(name))) guarded.add(name);
    } else if (node.type === 'BinaryExpression' && node.operator === 'in' && isStringLiteral(node.left)) {
      guarded.add(stringValue(node.left));
    }
    forEachChild(node, visit);
  };
  visit(source);
  return called.find(name => !guarded.has(name));
}
const AUDIO_LIBRARY = /[\\/]node_modules[\\/](@pixi[\\/]sound|howler)[\\/]/;
const THREE = /[\\/]node_modules[\\/]three[\\/]/;
const THREE_AUDIO_IMPORT = /import\s*\{[^}]*\bAudioContext\b[^}]*\}\s*from\s*['"]three['"]/;
const THREE_AUDIO_USE = /\b(AudioListener|PositionalAudio)\b/;
const THREE_SET_CONTEXT = /\bAudioContext\.setContext\s*\(/;
/**
 * The build problems of a page's Web Audio (`inputs` bundled, its own sources' text in
 * `sources`): a member the mixer lacks, a DOM audio library, and three's audio unbound.
 */
export function audioProblems(page, inputs, sources = []) {
  const problems = [];
  const library = inputs.map(path => `/${path}`).find(path => AUDIO_LIBRARY.test(path));
  if (library) {
    const name = library.includes('howler') ? 'howler' : '@pixi/sound';
    problems.push(`${page}: VIEW_MODULE: ${name} plays through DOM audio, which a View page lacks; play sound with AudioContext (decodeAudioData, a buffer source per play)`);
  }
  for (const text of sources) {
    const missing = missingAudioCall(text);
    if (missing) {
      problems.push(`${page}: VIEW_AUDIO: ${missing} is not in View audio, which mixes ${AUDIO_NODE_NAMES} nodes`);
      break;
    }
  }
  if (inputs.some(path => THREE.test(`/${path}`))) {
    if (sources.some(text => THREE_AUDIO_IMPORT.test(text))) {
      problems.push(`${page}: VIEW_AUDIO: three's AudioContext is a holder for the context, not one; make the page's AudioContext and pass it to THREE.AudioContext.setContext`);
    } else if (sources.some(text => THREE_AUDIO_USE.test(text)) && !sources.some(text => THREE_SET_CONTEXT.test(text))) {
      problems.push(`${page}: VIEW_AUDIO: three's audio keeps one AudioContext for the module's life and would make its own; call THREE.AudioContext.setContext(context) with the page's context on every open`);
    }
  }
  return problems;
}

const contextCall = node =>
  node.type === 'CallExpression' &&
  node.callee.type === 'Identifier' &&
  node.callee.name === 'createContext';
// `const X = createContext(…)` directly in a module: the only form with a stable identity to stamp.
const moduleContext = declaration =>
  declaration?.type === 'VariableDeclarator' &&
  declaration.id.type === 'Identifier' &&
  declaration.parent?.type === 'VariableDeclaration' &&
  declaration.parent.kind === 'const' &&
  (declaration.parent.parent?.type === 'Program' ||
    (declaration.parent.parent?.type === 'ExportNamedDeclaration' && declaration.parent.parent.parent?.type === 'Program'));

// In dev builds each JSX site carries its source position so runtime errors name the line that built the node.
export function annotate(source, filename, label, log) {
  const file = parseSource(filename, source);
  const inserts = [];
  const visit = node => {
    if (node.type === 'JSXOpeningElement') {
      const atOffset = (node.typeArguments ?? node.name).end;
      inserts.push([atOffset, ` __loc={${JSON.stringify(`${label}:${position(file, node)}`)}}`]);
    }
    forEachChild(node, visit);
  };
  visit(file);
  return spliceInserts(source, inserts.sort((a, b) => b[0] - a[0]), log);
}

// Hooks that hold nothing per call site take no key.
const keyless = new Set(['useContext', 'useView', 'useEnv', 'useNow']);
const hookName = callee =>
  callee.type === 'Identifier'
    ? callee.name
    : callee.type === 'MemberExpression' && !callee.computed && callee.object.type === 'Identifier'
      ? callee.property.name
      : undefined;
/** The name of the keyed hook `node` calls (`useX(…)`, `ns.useX(…)`), or undefined. */
export function keyedHook(node) {
  if (!node || node.type !== 'CallExpression' || isOptionalCall(node)) return undefined;
  const name = hookName(node.callee);
  return name && /^use[A-Z0-9]/.test(name) && !keyless.has(name) ? name : undefined;
}
const unwrapped = node => {
  while (
    node.parent && (
      node.parent.type === 'ParenthesizedExpression' ||
      node.parent.type === 'TSAsExpression' ||
      node.parent.type === 'TSSatisfiesExpression' ||
      node.parent.type === 'TSNonNullExpression' ||
      node.parent.type === 'ChainExpression'
    )
  ) {
    node = node.parent;
  }
  return node;
};
// A destructured result is named by what it takes, so `{ pending, run }` does not move with the calls before it.
const patternName = pattern => {
  if (!pattern) return undefined;
  if (pattern.type === 'Identifier') return pattern.name;
  if (pattern.type === 'AssignmentPattern') return patternName(pattern.left);
  if (pattern.type === 'ObjectPattern') {
    const parts = [];
    for (const prop of pattern.properties) {
      if (prop.type === 'RestElement') {
        const key = patternName(prop.argument);
        if (key === undefined) return undefined;
        parts.push(`...${key}`);
      } else if (prop.type === 'Property') {
        const key = !prop.shorthand
          ? (!prop.computed && prop.key.type === 'Identifier' ? prop.key.name : undefined)
          : patternName(prop.value);
        if (key === undefined) return undefined;
        parts.push(key);
      } else {
        return undefined;
      }
    }
    return `{${parts.sort().join(',')}}`;
  }
  if (pattern.type === 'ArrayPattern') {
    const parts = [];
    for (const element of pattern.elements) {
      if (!element) { parts.push(''); continue; }
      if (element.type === 'RestElement') {
        const key = patternName(element.argument);
        if (key === undefined) return undefined;
        parts.push(`...${key}`);
      } else {
        const key = patternName(element);
        if (key === undefined) return undefined;
        parts.push(key);
      }
    }
    return `[${parts.join(',')}]`;
  }
  return undefined;
};
const assignedName = call => {
  const outer = unwrapped(call);
  return outer.parent?.type === 'VariableDeclarator' && outer.parent.init === outer ? patternName(outer.parent.id) : undefined;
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
      const owner = findAncestor(node.parent, isFunctionLike);
      if (owner) {
        if (!owners.has(owner)) owners.set(owner, []);
        owners.get(owner).push(node);
      }
    }
    forEachChild(node, visit);
  };
  visit(file);
  const inserts = [];
  for (const calls of owners.values()) {
    const counts = new Map();
    for (const call of calls) { const name = assignedName(call); if (name) counts.set(name, (counts.get(name) ?? 0) + 1); }
    calls.forEach((call, ordinal) => {
      const name = assignedName(call);
      const key = name && counts.get(name) === 1 ? name : `#${ordinal}`;
      inserts.push([call.start, `(__lxIn(${JSON.stringify(key)}), __lxOut(`], [call.end, '))']);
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
  const member = (path, value) => { if (isFunctionValue(value)) functions.push([path, value]); };
  for (const rawStatement of file.body) {
    const statement = rawStatement.type === 'ExportNamedDeclaration' || rawStatement.type === 'ExportDefaultDeclaration'
      ? rawStatement.declaration
      : rawStatement;
    if (!statement) continue;
    if (statement.type === 'FunctionDeclaration' && statement.id && signed(statement.id.name) && statement.body) {
      functions.push([statement.id.name, statement]);
    }
    if (statement.type === 'VariableDeclaration' && statement.kind === 'const') {
      for (const declaration of statement.declarations) {
        if (declaration.id.type !== 'Identifier' || !declaration.init) continue;
        const name = declaration.id.name, value = declaration.init;
        if (signed(name) && isFunctionValue(value)) functions.push([name, value]);
        else if (capitalized(name) && value.type === 'ObjectExpression') {
          for (const property of value.properties) {
            if (property.type === 'Property' && !property.computed && property.key.type === 'Identifier' && capitalized(property.key.name)) {
              member(`${name}.${property.key.name}`, property.value);
            }
          }
        }
      }
    }
    if (rawStatement.type === 'ExpressionStatement' && rawStatement.expression.type === 'AssignmentExpression' &&
        rawStatement.expression.operator === '=') {
      const { left, right } = rawStatement.expression;
      if (left.type === 'MemberExpression' && !left.computed && left.object.type === 'Identifier' && capitalized(left.property.name)) {
        member(`${left.object.name}.${left.property.name}`, right);
      }
    }
  }
  const text = node => nodeText(node, file).replace(/\s+/g, ' ');
  const lines = [];
  for (const [path, fn] of functions) {
    const calls = [], hooks = new Set();
    const visit = node => {
      const name = keyedHook(node);
      if (name) {
        const assigned = assignedName(node);
        calls.push(`${name}${assigned === undefined ? '' : `{${assigned}}`}${name === 'useLocal' ? `(${node.arguments.map(text).join(', ')})` : ''}`);
        let root = node.callee;
        while (root.type === 'MemberExpression' && !root.computed) root = root.object;
        const declared = root.type === 'Identifier' ? moduleNames.get(root.name) : undefined;
        // The View's own hooks carry no signature.
        if (declared && !(declared.declaration.type === 'ImportDeclaration' && viewImport.test(declared.declaration.source.value))) {
          hooks.add(text(node.callee));
        }
      }
      forEachChild(node, visit);
    };
    forEachChild(fn, visit);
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
    if (
      (parent.type === 'ForStatement' && node !== parent.init) ||
      ((parent.type === 'ForOfStatement' || parent.type === 'ForInStatement') && node === parent.body) ||
      parent.type === 'WhileStatement' ||
      parent.type === 'DoWhileStatement'
    ) {
      return true;
    }
    if (isFunctionLike(node)) {
      const outer = unwrapped(node);
      const host = outer.parent;
      return Boolean(
        host?.type === 'CallExpression' &&
        host.arguments.includes(outer) &&
        host.callee.type === 'MemberExpression' &&
        !host.callee.computed &&
        iterating.has(host.callee.property.name),
      );
    }
  }
  return false;
}

const capitalized = name => /^[A-Z]/.test(name);
const isFunctionValue = node => Boolean(node && (node.type === 'ArrowFunctionExpression' || node.type === 'FunctionExpression'));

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
    if (isFunctionValue(value)) names.push(path);
  };
  for (const rawStatement of file.body) {
    const statement = rawStatement.type === 'ExportNamedDeclaration' || rawStatement.type === 'ExportDefaultDeclaration'
      ? rawStatement.declaration
      : rawStatement;
    if (!statement) continue;
    if (statement.type === 'FunctionDeclaration' && statement.id && capitalized(statement.id.name) && statement.body) {
      names.push(statement.id.name);
      if (volatileComponent(statement, moduleNames)) volatile.push(statement.id.name);
    }
    if (statement.type === 'VariableDeclaration' && statement.kind === 'const') {
      for (const declaration of statement.declarations) {
        if (declaration.id.type !== 'Identifier' || !declaration.init) continue;
        const name = declaration.id.name, value = declaration.init;
        if (capitalized(name) && isFunctionValue(value)) {
          names.push(name);
          if (volatileComponent(value, moduleNames)) volatile.push(name);
        } else if (contextCall(value) && moduleContext(declaration)) {
          names.push(name);
        } else if (capitalized(name) && value.type === 'CallExpression') {
          made.push(name);
        } else if (capitalized(name) && value.type === 'ObjectExpression') {
          for (const property of value.properties) {
            if (property.type === 'Property' && property.kind === 'init' && !property.computed && property.key.type === 'Identifier' && capitalized(property.key.name)) {
              member(`${name}.${property.key.name}`, property.value);
            }
          }
        }
      }
    }
    if (rawStatement.type === 'ExpressionStatement' && rawStatement.expression.type === 'AssignmentExpression' &&
        rawStatement.expression.operator === '=') {
      const { left, right } = rawStatement.expression;
      if (left.type === 'MemberExpression' && !left.computed && left.object.type === 'Identifier' && capitalized(left.property.name)) {
        member(`${left.object.name}.${left.property.name}`, right);
      }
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
  if (state === 'backdrop' && glassPresence(props)) problems.push(`VIEW_CLASS_ELEMENT: ${name}: ${glassBackdropProblem}`);
  else if ((state === 'starting' || state === 'exit') && glassPresence(props)) problems.push(`VIEW_CLASS_ELEMENT: ${name}: ${glassPresenceProblem}`);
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
/** The value imports from `@lingxia/view` in `file`: local name → imported name, and namespace names. */
function viewImports(file) {
  const named = new Map(), namespaces = new Set();
  for (const statement of file.body) {
    if (statement.type !== 'ImportDeclaration' || !isStringLiteral(statement.source) || statement.source.value !== '@lingxia/view' || statement.importKind === 'type') continue;
    for (const spec of statement.specifiers) {
      if (spec.importKind === 'type') continue;
      if (spec.type === 'ImportNamespaceSpecifier') namespaces.add(spec.local.name);
      else if (spec.type === 'ImportSpecifier') named.set(spec.local.name, spec.imported.type === 'Identifier' ? spec.imported.name : spec.imported.value);
    }
  }
  return { named, namespaces };
}

/** Whether a JSX tag is `<List>` from `@lingxia/view`, under any local or namespace name. */
function listTagOf(file) {
  const { named, namespaces } = viewImports(file);
  return tag => named.get(tag) === 'List' || (/^[^.]+\.List$/.test(tag) && namespaces.has(tag.split('.')[0]));
}

/** Whether a callee is `name` from `@lingxia/view` in `file`, under any local or namespace name. */
function viewCallee(file, name) {
  const imports = viewImports(file);
  const named = new Set([...imports.named].filter(([, imported]) => imported === name).map(([local]) => local));
  const namespaces = imports.namespaces;
  return callee =>
    callee.type === 'Identifier'
      ? named.has(callee.name)
      : callee.type === 'MemberExpression' && !callee.computed && callee.object.type === 'Identifier' &&
        namespaces.has(callee.object.name) && callee.property.name === name;
}

// Identifier and shorthand keys of `cx` maps are class names no string literal spells; a computed key is run-time.
function cxMapKeys(node, names) {
  node = unwrapExpression(node);
  if (!node) return;
  if (node.type === 'SpreadElement') cxMapKeys(node.argument, names);
  else if (node.type === 'ArrayExpression') for (const element of node.elements) cxMapKeys(element, names);
  else if (node.type === 'ConditionalExpression') { cxMapKeys(node.consequent, names); cxMapKeys(node.alternate, names); }
  else if (node.type === 'LogicalExpression' && ['&&', '||', '??'].includes(node.operator)) {
    cxMapKeys(node.left, names);
    cxMapKeys(node.right, names);
  } else if (node.type === 'ObjectExpression') {
    for (const property of node.properties) {
      if (property.type === 'Property' && !property.computed && !property.method && property.key.type === 'Identifier') {
        names.add(property.key.name);
      }
    }
  }
}

const pageConfig = node =>
  node.type === 'ExportNamedDeclaration' &&
  node.parent?.type === 'Program' &&
  node.declaration?.type === 'VariableDeclaration' &&
  node.declaration.declarations.some(declaration => declaration.id.type === 'Identifier' && declaration.id.name === 'config');

const analyses = new Map();
let analysisHits = 0, analysisMisses = 0;
// `label` names the file in source positions, `id` in component and closure ids.
// `dev` builds map the transformed text back to the author's for esbuild's source map.
function analyze(path, contents, label, id, loader, dev, appColors, logic = true) {
  // Closure ids carry source offsets: a CRLF checkout would build other ids than an LF one.
  if (contents.includes('\r')) contents = contents.replace(/\r\n/g, '\n');
  const key = `${dev}\0${logic}\0${[...appColors ?? []]}\0${label}\0${id}\0${path}`;
  const cached = analyses.get(key);
  if (cached?.contents === contents) {
    analysisHits++;
    analyses.delete(key);
    analyses.set(key, cached);
    return cached;
  }
  analysisMisses++;
  const file = parseSource(path, contents);
  const names = new Set();
  const cx = viewCallee(file, 'cx');
  const collect = node => {
    // The page's `config` is chrome the CLI reads, never class names.
    if (pageConfig(node) || isTypeNode(node)) return;
    if (isStringLiteral(node)) {
      for (const name of node.value.split(/\s+/)) if (name) names.add(name);
    } else if (node.type === 'TemplateElement') {
      for (const name of (node.value.cooked ?? node.value.raw).split(/\s+/)) if (name) names.add(name);
    }
    if (node.type === 'CallExpression' && cx(node.callee)) {
      for (const argument of node.arguments) cxMapKeys(argument, names);
    }
    forEachChild(node, collect);
  };
  collect(file);
  const stages = dev ? [] : undefined;
  const stamped = stampHooks(eraseTranslate(contents, path, file), path, stages);
  // Source positions serve only error text, so release pages go without them.
  const sited = dev ? annotate(stamped, path, id, stages) : stamped;
  const transformed = stabilizeClosures(sited, path, id, stages, !loader.endsWith('x'));
  const annotated = identify(transformed, path, id) + (dev ? signHooks(file) : '');
  const analyzed = {
    contents, file, names, problems: audit(contents, path, { appColors, logic, file }),
    annotated: dev ? annotated + insertionMapComment(contents, annotated, stages, basename(path)) : annotated,
  };
  analyses.delete(key);
  if (analyses.size >= 4096) analyses.delete(analyses.keys().next().value);
  analyses.set(key, analyzed);
  return analyzed;
}

// Problems name a file as runtime errors do: the lxapp's by path, another package's by its name.
function packageRelative(root, line) {
  const match = /^(.+?\.(?:[cm]?[jt]sx?|css)):(\d+)/.exec(line);
  return match && isAbsolute(match[1]) ? sourceLabel(root, match[1]) + line.slice(match[1].length) : line;
}

/**
 * The app's own colors, with `on-<name>` for each fill's label: their class names and their `@theme`.
 * `looks` is what the lxapp's theme makes of each color, own ones as `app.<name>`.
 */
function appColorNames(looks) {
  const list = Object.keys(Object.values(looks ?? {})[0] ?? {})
    .filter(name => name.startsWith('app.')).map(name => name.slice('app.'.length));
  return { list, names: new Set(list), theme: appColorTheme(list) };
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

const COMPILE_CACHE_SCHEMA = 3;
const TEXT_CACHE_FILE = /\.(?:[cm]?[jt]sx?|json|css|md|svg|txt)$/i;
let cachedCompilerFp = null;

function getCompilerFingerprint(version) {
  if (cachedCompilerFp) return cachedCompilerFp;
  const h = createHash('sha256').update(`v:${version}\0`);
  try {
    const manifestPath = packagePath('engine/manifest.json');
    let files = null;
    if (existsSync(manifestPath)) {
      const parsed = JSON.parse(readFileSync(manifestPath, 'utf8'));
      if (Array.isArray(parsed?.files)) files = parsed.files;
    }
    if (!files) {
      files = [
        ...readdirSync(packagePath('compiler')).filter(f => f.endsWith('.mjs')).sort().map(f => `compiler/${f}`),
        'src/generated/contract.js',
      ];
    }
    for (const rel of files) {
      const full = packagePath(rel);
      if (!existsSync(full)) continue;
      h.update(`${rel}\0`).update(readFileSync(full, 'utf8').replace(/\r\n/g, '\n')).update('\0');
    }
  } catch {}
  cachedCompilerFp = h.digest('hex');
  return cachedCompilerFp;
}

const normModeCache = raw => raw && typeof raw === 'object'
  ? { chunk: raw.chunk ?? null, pages: raw.pages && typeof raw.pages === 'object' ? raw.pages : {} }
  : { chunk: null, pages: {} };

async function readCompileCache(cachePath, compilerFp) {
  if (cachePath && existsSync(cachePath)) {
    try {
      const parsed = JSON.parse(await readFile(cachePath, 'utf8'));
      if (parsed && parsed.schema === COMPILE_CACHE_SCHEMA && parsed.compilerFp === compilerFp) {
        return {
          schema: COMPILE_CACHE_SCHEMA,
          compilerFp,
          tailwind: parsed.tailwind && typeof parsed.tailwind === 'object' ? parsed.tailwind : {},
          builds: {
            dev: normModeCache(parsed.builds?.dev),
            release: normModeCache(parsed.builds?.release),
          },
        };
      }
    } catch {}
    // Schema or compiler fingerprint moved: clear cached JS outputs so stale files never linger.
    await rm(join(dirname(cachePath), 'outputs'), { recursive: true, force: true }).catch(() => {});
  }
  return {
    schema: COMPILE_CACHE_SCHEMA,
    compilerFp,
    tailwind: {},
    builds: { dev: { chunk: null, pages: {} }, release: { chunk: null, pages: {} } },
  };
}

async function ensureOutputText(dest, content) {
  if (existsSync(dest)) {
    const cur = await readFile(dest, 'utf8').catch(() => null);
    if (cur === content) return;
  }
  await mkdir(dirname(dest), { recursive: true });
  await writeAtomic(dest, content);
}

// A cached output is its index entry's only while its hash matches: another build may have
// written either half last, or stopped between them.
async function cachedOutput(cacheSrc, expectedHash) {
  const content = await readFile(cacheSrc, 'utf8').catch(() => null);
  return content !== null && createHash('sha256').update(content).digest('hex') === expectedHash ? content : null;
}

async function ensureCachedCopy(cacheSrc, dest, expectedHash) {
  if (existsSync(dest)) {
    const cur = await readFile(dest, 'utf8').catch(() => null);
    if (cur !== null && createHash('sha256').update(cur).digest('hex') === expectedHash) return;
  }
  const content = await cachedOutput(cacheSrc, expectedHash);
  if (content === null) throw Error(`${cacheSrc}: another build replaced this cached output; build again`);
  await mkdir(dirname(dest), { recursive: true });
  await writeAtomic(dest, content);
}

const safeRelOutput = rel => typeof rel === 'string' && rel.length > 0 && !rel.includes('..') && !isAbsolute(rel);

function validatePageAndCatalog(root, page, catalogs) {
  const source = resolve(root, page);
  const rel = relative(root, source);
  const base = page.replace(/\.[jt]sx?$/, '');
  if (rel.startsWith('..') || isAbsolute(rel) || base === page) throw Error(`Invalid GPU page path: ${page}`);
  const catalog = catalogs[page] ?? { __names: [], __modes: {} };
  if (!Array.isArray(catalog.__names) || catalog.__names.some(name => typeof name !== 'string' || !['call', 'stream'].includes(catalog.__modes?.[name])))
    throw Error(`${page}: invalid GPU action metadata`);
  return { source, rel, base, catalog };
}

export async function buildPages(root, pages, output, catalogs = {}, { dev = false, messages: messagesPath, inputsRecord, chunks = true, sdkRuntime = false, looks, minify, languages = [] } = {}) {
  if (messagesPath === undefined || (messagesPath !== null && typeof messagesPath !== 'string')) throw TypeError('buildPages: `messages` is required: the compiled i18n index.js, or null');
  if (typeof inputsRecord !== 'string') throw TypeError('buildPages: `inputsRecord` is required: the file a dev build records its inputs in');
  const { version } = JSON.parse(await readFile(packagePath('package.json'), 'utf8'));
  root = await realpath(resolve(root)); output = resolve(output);
  const { strictClasses } = appSettings(root);
  // A `logic: false` lxapp: links only Logic could follow are build errors.
  const logic = appLogic(root);
  const analyzeFile = (path, contents, label, id, loader, dev, colors) => analyze(path, contents, label, id, loader, dev, colors, logic);
  // Every page's authoring problems are collected, so one build names all of them.
  const inputs = {}, warnings = [], failures = [];
  if (languages !== undefined && !Array.isArray(languages)) throw TypeError('buildPages: `languages` is the lxapp\'s declared languages');
  const appColors = appColorNames(looks);
  // A problem in a file several pages share is listed under the first of them; one that names no
  // file is its page's own.
  const told = new Set();
  const warnPatterns = sites => {
    for (const site of sites ?? []) {
      const line = packageRelative(root, `${site}: HarmonyOS cannot run this pattern with \\p{…} or \\P{…}. Write the pattern directly in the RegExp call.`);
      if (told.has(line)) continue;
      told.add(line);
      warnings.push(line);
      console.warn(`warning: ${line}`);
    }
  };
  const fail = (page, rel, problems) => {
    const all = problems.map(line => packageRelative(root, line));
    const lines = report(all.filter(line => !told.has(line)), rel);
    for (const line of all) if (!/^VIEW_\w+: /.test(line)) told.add(line);
    failures.push(lines.count ? `${page}: ${lines.count} authoring problem${lines.count === 1 ? '' : 's'}\n${lines.text}` : `${page}: see the problems above`);
  };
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
  for (const page of pages) validatePageAndCatalog(root, page, catalogs);

  // Persistent disk cache lives inside `.lingxia/` beside `inputsRecord` so project/output roots stay clean.
  const cachePath = recordPath.split(/[\\/]/).includes('.lingxia') ? join(dirname(recordPath), 'compile-cache.json') : null;
  const compilerFp = cachePath ? getCompilerFingerprint(version) : '';
  const diskCache = cachePath ? await readCompileCache(cachePath, compilerFp) : null;
  if (diskCache && Object.keys(diskCache.tailwind).length) hydrateTailwindCache(diskCache.tailwind);

  // The lxapp's one hand-written stylesheet; every page gets it, so no page imports it.
  const themeEntry = existsSync(join(root, 'theme', 'index.css')) ? join(root, 'theme', 'index.css') : null;
  const themeImport = themeEntry ? `import ${JSON.stringify(themeEntry)}; ` : '';
  const themeReal = themeEntry && realpathSync(themeEntry);
  // Every page depends on the theme and the catalogues, whether or not it bundles them.
  const appInputs = ['theme.json', ...(existsSync(join(root, 'i18n')) ? readdirSync(join(root, 'i18n')).map(name => `i18n/${name}`) : [])]
    .filter(path => existsSync(join(root, path)) && statSync(join(root, path)).isFile());

  const fileHashes = new Map();
  const hashFile = async abs => {
    const key = process.platform === 'win32' ? abs.toLowerCase() : abs;
    if (fileHashes.has(key)) return fileHashes.get(key);
    let fp = null;
    try {
      if (existsSync(abs)) {
        const info = statSync(abs);
        if (info.isFile()) {
          if (abs.split(/[\\/]/).includes('node_modules')) {
            fp = `nm:${info.size}:${Math.trunc(info.mtimeMs)}`;
          } else if (TEXT_CACHE_FILE.test(abs)) {
            fp = `txt:${createHash('sha256').update(await readFile(abs, 'utf8')).digest('hex')}`;
          } else {
            let head = '';
            if (info.size <= 65536) {
              const bytes = await readFile(abs);
              const len = Math.min(bytes.length, 64), arr = [];
              for (let i = 0; i < len; i++) arr.push(bytes[i]);
              head = arr.join(',');
            }
            fp = `bin:${info.size}:${Math.trunc(info.mtimeMs)}:${head}`;
          }
        }
      }
    } catch { fp = null; }
    fileHashes.set(key, fp);
    return fp;
  };
  const filesMatch = async recorded => {
    if (!recorded || typeof recorded !== 'object') return false;
    for (const [abs, expected] of Object.entries(recorded)) {
      if ((await hashFile(abs)) !== expected) return false;
    }
    return true;
  };
  const snapshotFiles = async paths => {
    const out = {};
    for (const abs of paths) out[abs] = await hashFile(abs);
    return out;
  };

  const globalConfigPaths = [
    join(root, 'lxapp.json'),
    join(root, 'package.json'),
    join(root, 'theme.json'),
    join(root, 'theme', 'index.css'),
    join(root, '.lingxia', 'tsconfig.view.json'),
    join(root, 'tsconfig.json'),
    ...(compiledMessages ? [compiledMessages] : []),
    ...appInputs.map(p => join(root, p)),
  ];
  // In incremental dev swaps, `pages` may be a subset; union with the recorded built GPU pages
  // so `_view/dev.js` keeps sibling pages' shared/Liuli modules and stable `chunkBuildId`.
  let scanPages = pages;
  if (chunks && dev) {
    const prior = await readRecord(recordPath);
    const known = Object.keys(prior).filter(p => p !== 'lx:view' && existsExactly(root, p));
    scanPages = [...new Set([...known, ...pages])];
    // A moved chunk rebuilds every page; one rebuilt without its catalog would lose its actions.
    const missing = known.filter(page => !pages.includes(page) && !catalogs[page]);
    if (missing.length) throw Error(`pass the action catalogs of every built page; missing ${missing.join(', ')}`);
  }

  const cacheMode = dev ? 'dev' : 'release';
  const cacheOutputsDir = cachePath ? join(dirname(cachePath), 'outputs', cacheMode) : null;
  const modeCache = diskCache?.builds[cacheMode] ?? null;
  const baseBuildKey = cachePath
    ? JSON.stringify({ dev: Boolean(dev), version, compilerFp, strictClasses, logic, looks: looks ?? null, languages, chunks: Boolean(chunks), appColors: appColors.list, tsconfig, compiledMessages, appInputs })
    : '';
  // A dev session follows the checkout's sources. Bare hosts serve no modules.
  const sdk = chunks && !dev && sdkRuntime;
  const chunkCacheKey = cachePath ? JSON.stringify({ baseBuildKey, scanPages, sdk }) : '';
  const pageCacheKey = (page, chunkId, chunkBuildId) => {
    const catalog = catalogs[page] ?? { __names: [], __modes: {} };
    const effectiveMinify = minify ?? (Boolean(chunkId) && !dev);
    return JSON.stringify({ baseBuildKey, page, catalog, effectiveMinify, chunkId, chunkBuildId: chunkBuildId ?? null });
  };
  const hasCachedPageFile = async (base, savedPage) => {
    const expectedRel = `${base.split('\\').join('/')}.js`;
    return Boolean(
      cacheOutputsDir &&
      savedPage?.outputRel === expectedRel &&
      typeof savedPage?.outputHash === 'string' &&
      (await cachedOutput(join(cacheOutputsDir, expectedRel), savedPage.outputHash)) !== null,
    );
  };
  const replayCachedPage = async (page, rel, base, savedPage) => {
    const expectedRel = `${base.split('\\').join('/')}.js`;
    await ensureCachedCopy(join(cacheOutputsDir, expectedRel), join(output, `${base}.js`), savedPage.outputHash);
    warnPatterns(savedPage.patterns);
    for (const group of savedPage.consoleWarnings ?? []) {
      warnings.push(...group.lines);
      console.warn(group.banner);
    }
    if (dev && savedPage.textWarnings?.length) {
      const fresh = savedPage.textWarnings.filter(line => !devTextReported.has(line));
      for (const line of fresh) devTextReported.add(line);
      if (fresh.length) {
        const lines = report(fresh.map(line => packageRelative(root, line)), rel);
        warnings.push(...lines.text.split('\n'));
        console.warn(`${page}: ${lines.count} text warning${lines.count === 1 ? '' : 's'}\n${lines.text}`);
      }
    }
    for (const [k, v] of savedPage.untraced ?? []) untracedClasses.set(k, v);
    for (const hint of savedPage.aliasHints ?? []) aliasHints.add(hint);
    inputs[page] = savedPage.recordedInputs ?? [];
  };
  const flushDevInputsRecord = async () => {
    if (dev && Object.keys(inputs).length) {
      const previous = Object.fromEntries(Object.entries(await readRecord(recordPath))
        .filter(([page, files]) => Array.isArray(files) && (page === 'lx:view' || existsSync(resolve(root, page)))));
      await mkdir(dirname(recordPath), { recursive: true });
      await writeAtomic(recordPath, JSON.stringify({ ...previous, ...inputs }, null, 1) + '\n');
    }
  };

  // Fast all-pages cache check (both debug `lingxia build` and `--release`): when chunk inputs
  // and every requested page's inputs match, skip chunk discovery/bundling and per-page bundling.
  if (modeCache && cacheOutputsDir && !failures.length && pages.length) {
    const savedChunk = modeCache.chunk;
    let chunkFilesPresent = !chunks || Boolean(
      savedChunk?.outputHashes &&
      typeof savedChunk.outputHashes === 'object' &&
      Object.keys(savedChunk.outputHashes).length > 0
    );
    if (chunks && chunkFilesPresent) {
      for (const [relOut, hash] of Object.entries(savedChunk.outputHashes)) {
        if (!safeRelOutput(relOut) || (await cachedOutput(join(cacheOutputsDir, relOut), hash)) === null) {
          chunkFilesPresent = false;
          break;
        }
      }
    }
    let chunkOk = !chunks || (savedChunk && chunkFilesPresent && savedChunk.key === chunkCacheKey && await filesMatch(savedChunk.files));
    if (chunkOk && chunks && dev) {
      const devRel = `_view/${savedChunk.chunkId}.js`;
      const devChunkPath = join(output, '_view', `${savedChunk.chunkId}.js`);
      if (existsSync(devChunkPath)) {
        const existing = await readFile(devChunkPath, 'utf8').catch(() => null);
        const existingHash = existing !== null ? createHash('sha256').update(existing).digest('hex') : '';
        if (existingHash !== savedChunk.outputHashes?.[devRel]) chunkOk = false;
      }
    }
    if (chunkOk) {
      const expectedChunkId = chunks ? savedChunk.chunkId : null;
      const expectedChunkBuildId = chunks ? (savedChunk.chunkBuildId ?? null) : null;
      let allPagesOk = true;
      for (const page of pages) {
        const base = page.replace(/\.[jt]sx?$/, '');
        const savedPage = modeCache.pages?.[page];
        if (!savedPage || !(await hasCachedPageFile(base, savedPage)) || savedPage.key !== pageCacheKey(page, expectedChunkId, expectedChunkBuildId) || !(await filesMatch(savedPage.files))) {
          allPagesOk = false;
          break;
        }
      }
      if (allPagesOk) {
        if (chunks && savedChunk) {
          for (const [relOut, hash] of Object.entries(savedChunk.outputHashes ?? {})) {
            await ensureCachedCopy(join(cacheOutputsDir, relOut), join(output, relOut), hash);
          }
          const jsxShim = join(dirname(recordPath), dev ? '_view-jsx-dev.js' : '_view-jsx-build.js');
          await ensureOutputText(jsxShim, `export { h, Fragment, __lxFn, __lxIn, __lxOut } from ${JSON.stringify(`lx:view/${savedChunk.chunkId}`)};\n`);
          warnPatterns(savedChunk.patterns);
          if (dev && savedChunk.chunkInputs?.length) inputs['lx:view'] = savedChunk.chunkInputs;
        }
        for (const page of pages) {
          const rel = relative(root, resolve(root, page));
          const base = page.replace(/\.[jt]sx?$/, '');
          await replayCachedPage(page, rel, base, modeCache.pages[page]);
        }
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
        await flushDevInputsRecord();
        return { warnings, warm: true, analyzed: 0, pages, inputs, untracedClasses: [...untracedClasses.values()] };
      }
    }
  }

  let chunk = null;
  let nextModeChunk = modeCache?.chunk ?? null;
  const nextModePages = { ...(modeCache?.pages ?? {}) };
  let buildCacheDirty = false;
  for (const cachedPage of Object.keys(nextModePages)) {
    if (!existsSync(resolve(root, cachedPage))) {
      const prev = nextModePages[cachedPage];
      if (cacheOutputsDir && safeRelOutput(prev?.outputRel)) {
        await rm(join(cacheOutputsDir, prev.outputRel), { force: true }).catch(() => {});
      }
      delete nextModePages[cachedPage];
      buildCacheDirty = true;
    }
  }
  if (chunks) {
    const scanFiles = modeCache ? new Set(globalConfigPaths) : null;
    const sharedPackages = await discoverSharedPackages(root, scanPages, {
      tsconfig, runtimeRoot, publicEntry, jsx, compiledMessages, scanFiles,
    });
    chunk = await buildSharedChunk(root, output, {
      version, dev, sdk, appColors: appColors.names, tsconfig, runtime, publicEntry, host, jsx, runtimeRoot,
      compiledMessages, sharedPackages, analyze: analyzeFile, writeAtomic, shimDir: dirname(recordPath),
    });
    warnPatterns(chunk.patterns);
    if (dev && chunk.chunkInputs.length) inputs['lx:view'] = chunk.chunkInputs;
    // Pages built against the chunk this one replaced would fail to load; build them too.
    if (chunk.replacedBuildId) {
      pages = scanPages;
      for (const page of pages) validatePageAndCatalog(root, page, catalogs);
    }
    if (modeCache && cacheOutputsDir && scanFiles) {
      for (const relIn of chunk.chunkInputs) scanFiles.add(resolve(root, relIn));
      await rm(join(cacheOutputsDir, '_view'), { recursive: true, force: true }).catch(() => {});
      const outputHashes = {};
      for (const [relOut, content] of Object.entries(chunk.writtenOutputs ?? {})) {
        outputHashes[relOut] = createHash('sha256').update(content).digest('hex');
        const cacheOut = join(cacheOutputsDir, relOut);
        await mkdir(dirname(cacheOut), { recursive: true });
        await copyAtomic(join(output, relOut), cacheOut);
      }
      nextModeChunk = {
        key: chunkCacheKey,
        chunkId: chunk.chunkId,
        chunkBuildId: chunk.chunkBuildId ?? null,
        chunkInputs: chunk.chunkInputs,
        patterns: chunk.patterns,
        files: await snapshotFiles(scanFiles),
        outputHashes,
      };
      buildCacheDirty = true;
    }
  }
  const messages = !chunk && compiledMessages
    ? `import * as messages from ${JSON.stringify(compiledMessages)}; import { registerCatalogues } from ${JSON.stringify(runtime)}; registerCatalogues(messages);`
    : '';
  for (const page of pages) {
    const { source, rel, base, catalog } = validatePageAndCatalog(root, page, catalogs);
    if (modeCache && cacheOutputsDir && !failures.length) {
      const savedPage = modeCache.pages?.[page];
      const expectedKey = pageCacheKey(page, chunk?.chunkId ?? null, chunk?.chunkBuildId ?? null);
      if (savedPage && (await hasCachedPageFile(base, savedPage)) && savedPage.key === expectedKey && await filesMatch(savedPage.files)) {
        await replayCachedPage(page, rel, base, savedPage);
        continue;
      }
    }
    const candidates = new Set(), themes = new Map(), themeInputs = new Set(), pageAssetFiles = new Set(), sourceFiles = [], problems = [], fonts = [], bundledPackages = new Map(), sharedModules = new Set();
    let bundled;
    // The host module first: its scope globals exist before page modules and their libraries run.
    const pageEntry = themeImport + (chunk
      ? `import { publishHost } from ${JSON.stringify(chunk.specifier)}; import { render } from ${JSON.stringify(source)}; publishHost(render, ${JSON.stringify(catalog)}, ${JSON.stringify(base.split('\\').join('/'))});`
      : `${messages}import { publishHost } from ${JSON.stringify(host)}; import { render } from ${JSON.stringify(source)}; export { configureClasses, configureFonts, configureI18n, configureRelease, configureSourceMap, enableHotSwap } from ${JSON.stringify(runtime)}; publishHost(render, ${JSON.stringify(catalog)}, ${JSON.stringify(base.split('\\').join('/'))});`);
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
        plugins: [boundedRuntime, { name: 'lingxia-view-language', setup(builder) {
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
              pageAssetFiles.add(file);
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
      if (!error?.errors?.length) throw error;
      // A page that does not bundle leaves its classes and its packages' tokens incomplete, so
      // only its error and the files' own problems are reported, not what follows from it.
      const cwd = dev ? root : process.cwd();
      for (const { text, location, notes } of error.errors) {
        // esbuild's notes say how to fix the import (the relative path, the exported path); its
        // advice to mark the path external is no fix for a page, which must bundle.
        const hints = (notes ?? []).map(note => (note.text ?? '').replace(/:$/, '')).filter(note => note && !/\bas external\b/.test(note));
        // A file esbuild quotes is named from where it ran; name it from the app instead.
        const named = text.replace(/"([^"]+\.[cm]?[jt]sx?)"/g, (quoted, file) => {
          const path = resolve(cwd, file);
          return existsSync(path) ? `"${relative(root, path).split('\\').join('/')}"` : quoted;
        });
        const message = `VIEW_MODULE: ${[named, ...hints].join(' ')}`;
        problems.push(location && location.file !== '<stdin>' ? `${resolve(cwd, location.file)}:${location.line}:${location.column + 1}: ${message}` : message);
      }
      fail(page, rel, problems);
      continue;
    }
    // The injected entry aside, a page keeps its one stylesheet of its own.
    if ([...themes.keys()].filter(path => !themeReal || realpathSync(path) !== themeReal).length > 1)
      problems.push(`${page}: VIEW_CSS: import one shared @theme stylesheet per page`);
    const tokenPackages = peerTokenPackages(root, bundledPackages, problems);
    // Packages' tokens sit below the app's own, so the app's stylesheet overrides any of them.
    const packageSheets = await packageTokens(root, tokenPackages, problems);
    const pageAliasHints = literalAliasHints(packageSheets, themes, path => sourceLabel(root, path));
    for (const hint of pageAliasHints) aliasHints.add(hint);
    const theme = [...packageSheets, ...themes.values(), appColors.theme].join('\n');
    warm &&= tailwindWarm(theme);
    const checker = moduleChecker(sourceFiles, checkerOptions(root));
    const { usages, untraced } = collectClassAnalysis(sourceFiles, checker);
    const pageUntraced = [];
    for (const place of untraced) {
      const location = packageRelative(root, place.location);
      const k = `${location}\0${place.reason}`, v = { ...place, location };
      untracedClasses.set(k, v);
      pageUntraced.push([k, v]);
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
    if (bundled) problems.push(...audioProblems(rel, Object.keys(bundled.metafile.inputs), sourceFiles.filter(ownFile).map(file => file.text)));
    const transformed = transformedHolderProblems(sourceFiles, checker, rulesByName, ownFile);
    problems.push(...transformed.errors);
    problems.push(...glassMergeConflicts(sourceFiles, checker, rulesByName, file => authored(root, file.fileName)));
    problems.push(...moduleJsxProblems(sourceFiles.filter(ownFile)));
    const componentProps = componentPropProblems(sourceFiles.filter(file => authored(root, file.fileName)), checker, acceptsProp);
    problems.push(...componentProps.problems);
    problems.push(...vectorPathProblems(sourceFiles.filter(ownFile)));
    // Only the lxapp's own files: a package's text is the package's to translate.
    const text = languages.length > 1
      ? hardcodedTextWarnings(sourceFiles.filter(file => ownFile(file) && resolve(file.fileName).startsWith(root + sep)), languages)
      : [];
    if (!dev) problems.push(...text);
    if (problems.length) {
      fail(page, rel, problems);
      continue;
    }
    const pageConsoleWarnings = [];
    const perf = await perfWarnings(root, sourceFiles, checker, rulesByName, pageAssetFiles);
    if (perf.length) {
      const lines = report(perf.map(line => packageRelative(root, line)), rel);
      const split = lines.text.split('\n');
      const banner = `${page}: ${lines.count} performance warning${lines.count === 1 ? '' : 's'}\n${lines.text}`;
      warnings.push(...split);
      console.warn(banner);
      pageConsoleWarnings.push({ lines: split, banner });
    }
    const own = sourceFiles.filter(ownFile);
    const inert = [...inertControlWarnings(own), ...transformed.warnings];
    if (inert.length) {
      const lines = report(inert.map(line => packageRelative(root, line)), rel);
      const split = lines.text.split('\n');
      const banner = `${page}: ${lines.count} control warning${lines.count === 1 ? '' : 's'}\n${lines.text}`;
      warnings.push(...split);
      console.warn(banner);
      pageConsoleWarnings.push({ lines: split, banner });
    }
    const statics = [...staticStyleWarnings(own), ...glassProblems(sourceFiles, checker, rulesByName, file => authored(root, file.fileName))];
    if (statics.length) {
      const lines = report(statics.map(line => packageRelative(root, line)), rel);
      const split = lines.text.split('\n');
      const banner = `${page}: ${lines.count} style warning${lines.count === 1 ? '' : 's'}\n${lines.text}`;
      warnings.push(...split);
      console.warn(banner);
      pageConsoleWarnings.push({ lines: split, banner });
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
    let sourceMap;
    if (map) {
      const { sources, mappings: built } = JSON.parse(map.text);
      const mappings = spliced.remap(built, PREFIX_LINES);
      // The lxapp's files and other packages' are named as in build problems; the View runtime stays anonymous.
      sourceMap = { ...namedSources(root, runtimeRoot, sources), mappings: built };
      module += `__lxView.configureSourceMap(${JSON.stringify({ ...sourceMap, mappings })});\n`;
      module += `__lxView.enableHotSwap();\n`;
    } else if (!dev) {
      module += `__lxView.configureI18n(false);\n__lxView.configureRelease();\n`;
    }
    const patterns = patternSites(spliced.remaining, sourceMap, sourceFiles, rel);
    warnPatterns(patterns);
    const manifest = moduleManifest(version, {
      checkpoints: spliced.count,
      ...(chunk ? {
        chunkBuildId: chunk.chunkBuildId, catalogueChunk: chunk.catalogueChunk,
        catalogueSource: chunk.catalogueSource, catalogueLanguages: chunk.catalogueLanguages,
      } : {}),
    });
    const wrappedCode = wrapScript(manifest, module);
    await writeAtomic(dest, wrappedCode);
    // Dev builds record each page's inputs so `lingxia dev` can rebuild only the pages an edit touches:
    // the lxapp's files, a linked package's sources and token file (`../kit/src/x.tsx`), and a linked
    // View runtime's. Installed packages, the View included, do not change under a session.
    {
      const tokenAbs = [...tokenPackages.values()].filter(owner => typeof owner.tokens === 'string').map(owner => resolve(owner.dir, owner.tokens));
      const themeAbs = [...new Set([...themes.keys(), ...themeInputs])];
      const shim = chunk && realpathSync(chunk.jsxShim), shimName = shim && basename(shim);
      // esbuild names inputs from its working directory: the root in dev, else the process's.
      const bundledAbs = Object.keys(bundled.metafile.inputs)
        .filter(path => path !== '<stdin>' && !path.startsWith('lx-pkg:'))
        .map(path => resolve(dev ? root : process.cwd(), path))
        // Written by this build for this output; the chunk it names is in the page's key.
        .filter(path => basename(path) !== shimName || realpathSync(path) !== shim);
      const tokenFiles = tokenAbs.map(path => relative(root, path));
      const themeFiles = themeAbs.map(path => relative(root, path));
      const bundledFiles = bundledAbs.map(path => relative(root, path));
      // A file of props types alone is in no bundle, and changes whether the page is right.
      const propFiles = componentProps.files.map(path => relative(root, path));
      inputs[page] = [...new Set([...bundledFiles, ...propFiles, ...themeFiles, ...tokenFiles, ...appInputs])]
        .filter(path => !path.split(/[\\/]/).includes('node_modules'))
        .map(path => path.split('\\').join('/'));
      if (modeCache && cacheOutputsDir) {
        const packageJsonAbs = [...bundledPackages.values(), ...tokenPackages.values()]
          .map(owner => owner?.dir ? join(owner.dir, 'package.json') : null)
          .filter(Boolean);
        const tracked = new Set([
          ...globalConfigPaths,
          source,
          ...bundledAbs,
          ...componentProps.files,
          ...sharedModules,
          ...themeAbs,
          ...tokenAbs,
          ...packageJsonAbs,
          ...pageAssetFiles,
        ]);
        const outputRel = `${base.split('\\').join('/')}.js`;
        const outputHash = createHash('sha256').update(wrappedCode).digest('hex');
        const cacheDest = join(cacheOutputsDir, outputRel);
        await mkdir(dirname(cacheDest), { recursive: true });
        await copyAtomic(dest, cacheDest);
        nextModePages[page] = {
          key: pageCacheKey(page, chunk?.chunkId ?? null, chunk?.chunkBuildId ?? null),
          files: await snapshotFiles(tracked),
          outputRel,
          outputHash,
          recordedInputs: inputs[page],
          patterns,
          consoleWarnings: pageConsoleWarnings,
          textWarnings: dev ? text : [],
          untraced: pageUntraced,
          aliasHints: pageAliasHints,
        };
        buildCacheDirty = true;
      }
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
  await flushDevInputsRecord();
  if (cachePath && diskCache) {
    const tw = snapshotTailwindCache();
    if (tw.dirty || buildCacheDirty) {
      const payload = {
        schema: COMPILE_CACHE_SCHEMA,
        compilerFp,
        tailwind: tw.dirty ? tw.data : diskCache.tailwind,
        builds: {
          ...diskCache.builds,
          [cacheMode]: { chunk: nextModeChunk, pages: nextModePages },
        },
      };
      await mkdir(dirname(cachePath), { recursive: true });
      await writeAtomic(cachePath, JSON.stringify(payload));
    }
  }
  return { warnings, warm, analyzed: analysisMisses, pages, inputs, untracedClasses: [...untracedClasses.values()] };
}
