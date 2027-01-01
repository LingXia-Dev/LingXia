// Liuli's boundary rules that can be checked from source alone. Run: `node scripts/check.mjs`, or
// for another Liuli package `node ../core/scripts/check.mjs .` from its folder.
// Prints one line per problem as `file:line: rule: message` and exits non-zero when any is found.
import { existsSync, readFileSync, readdirSync, statSync } from 'node:fs';
import { basename, dirname, join, relative, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import ts from 'typescript';

const liuliCore = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const core = resolve(process.argv[2] ?? liuliCore);
const src = join(core, 'src');
const pkgName = (() => {
  try {
    return JSON.parse(readFileSync(join(core, 'package.json'), 'utf8')).name ?? '';
  } catch {
    return '';
  }
})();
const wordsNamespace = /\/(jinshu|huaping)$/.exec(pkgName)?.[1] ?? 'liuli';
const wordsHelper = `${wordsNamespace}Text`;
const problems = [];

const walk = dir => readdirSync(dir).flatMap(name => {
  const path = join(dir, name);
  return statSync(path).isDirectory() ? walk(path) : [path];
});
const rel = path => relative(core, path).replaceAll('\\', '/');
// The generated words module holds the catalogue formatter, not component code.
const files = walk(src).filter(path => /\.(tsx?|mjs)$/.test(path) && rel(path) !== 'src/i18n/words.ts');

const kind = path => {
  const name = basename(path);
  if (name.endsWith('.test.mjs') || rel(path).startsWith('src/testing/')) return 'test';
  // The examples' shared helper is example code: its classes are its own, and its presses answer too.
  if (name.endsWith('.examples.tsx') || rel(path) === 'src/example.tsx') return 'examples';
  if (name.endsWith('.recipe.ts')) return 'recipe';
  if (name.endsWith('.doc.ts')) return 'doc';
  // A package's document source runs in Logic, which owns the clock; render rules on time do not apply.
  if (rel(path).startsWith('src/source/')) return 'logic';
  return 'source';
};

const oldLayoutTags = new Set(['column', 'row', 'grid', 'stack', 'spacer']);
// `Intl` is standard on every engine a page runs on (QuickJS through rong, JavaScriptCore, V8).
const engineGlobals = new Set(['globalThis', 'window', 'document', 'navigator', 'setTimeout', 'setInterval', 'requestAnimationFrame']);
// Physical sides; Liuli uses logical ones so every recipe mirrors in RTL.
const physical = /^(?:[a-z-]+:)*-?(?:pl|pr|ml|mr|left|right|border-l|border-r|rounded-l|rounded-r|rounded-tl|rounded-tr|rounded-bl|rounded-br|text-left|text-right|scroll-ml|scroll-mr)(?:-|$)/;
// Raw steps of the pack's ramps and raw timings; a recipe uses Liuli's names, so a pack moves every component together.
const rawStep = /^(?:[a-z-]+:)*(?:text-(?:xs|sm|base|lg|xl|[2-9]xl)|rounded(?:-(?:s|e|t|b|ss|se|es|ee))?-(?:sm|md|lg|xl|[23]xl)|duration-\d+|ease-(?:in|out|in-out|linear))$/;
const translucentInk = /^(?:[a-z-]+:)*text-[a-z][a-z0-9-]*\/\d+$/;
// The neutral state washes: hover text/5 and pressed text/8 over nothing, or over a resting neutral fill of
// text/6 or text/8, that fill +4 and +8; keyboard focus washes as pressed. Any other strength is ad hoc.
const stateWash = /^(hover|active|focus-visible):bg-text\/(\d+)$/;
const washSteps = { hover: [5, 10, 12], active: [8, 14, 16], 'focus-visible': [8] };
// The names every icon set answers to; an icon asked for by another name would have nothing to draw.
const iconNames = new Set(Object.keys(JSON.parse(readFileSync(resolve(dirname(fileURLToPath(import.meta.url)), '../icons/icons.json'), 'utf8')).icons));
const iconProps = new Set(['startIcon', 'endIcon']);
const refTypes = new Set(['ElementHandle', 'Editor', 'ElementHandle | Editor']);
const replacedProps = new Set(['checked', 'onPress', 'onClose', 'onValueChange', 'style']);

// Colors are theme roles and fonts the theme's steps, so every part follows every pack; an app may use any CSS color, Liuli may not.
const namedColors = new Set(Object.keys((await import('../../../lingxia-view/src/style/css-color.js')).namedColors));
const colorToken = /#[0-9a-f]{3,8}\b|\b(?:rgba?|hsla?|hwb|lab|lch|oklab|oklch|color|light-dark)\(/i;
const hasColor = text => colorToken.test(text) || text.split(/[\s_,()/]+/).some(word => namedColors.has(word.toLowerCase()));
const paintKeys = /^(?:fill|stroke|colou?rs?|stopColor|[a-z]+Colou?r)$/;
// Props that pick between two named hues by convention, not paints: a rise is green or red by market.
const hueChoices = new Set(['risingColor']);
const canvasPaints = new Set(['fillStyle', 'strokeStyle', 'shadowColor']);
const genericFamilies = /^(?:serif|sans-serif|monospace|cursive|fantasy|system-ui|math|emoji|fangsong|ui-[a-z-]+)$/;
const nameOf = node => node && (ts.isIdentifier(node) || ts.isStringLiteral(node) || ts.isPrivateIdentifier(node)) ? node.text : node?.getText();

// A specimen that can be pressed answers visibly: no empty handler, and no button or link left
// without one. `Said`, `Held` and `unused` in src/example.tsx are the ways to answer.
const pressed = new Set(['Button', 'IconButton', 'Link']);
// `to` answers by going to its page.
const answering = new Set(['onClick', 'clickAction', 'to', 'disabled', 'loading']);
// An overlay's trigger answers a press by opening it.
const overlays = new Set(['Popover', 'Tooltip', 'Menu']);
const fixtureOf = node => {
  while (node && !ts.isSatisfiesExpression(node)) node = node.parent;
  return node ? /^Partial<(\w+)Props>$/.exec(node.type.getText())?.[1] : undefined;
};
// A Playground fixture hands the trigger over as the overlay's `children`.
const isTrigger = node =>
  (ts.isJsxElement(node.parent) && ts.isIdentifier(node.parent.openingElement.tagName) && overlays.has(node.parent.openingElement.tagName.text)) ||
  (ts.isPropertyAssignment(node.parent) && node.parent.name.getText() === 'children' && overlays.has(fixtureOf(node.parent)));
function answers(file, report) {
  const visit = node => {
    if (ts.isArrowFunction(node) && ts.isBlock(node.body) && node.body.statements.length === 0 && !ts.isVariableDeclaration(node.parent))
      report(node, 'answer', 'an empty handler: a press must answer visibly; use Said or Held from src/example.tsx, or `unused` on a control that cannot be used');
    if ((ts.isJsxSelfClosingElement(node) || ts.isJsxOpeningElement(node)) && ts.isIdentifier(node.tagName) && pressed.has(node.tagName.text)) {
      const attributes = node.attributes.properties;
      if (!isTrigger(node) && !attributes.some(each => ts.isJsxSpreadAttribute(each) || answering.has(each.name.getText(file))))
        report(node, 'answer', `<${node.tagName.text}> has no handler: a press must answer visibly; give it onClick, with Said from src/example.tsx where nothing else shows the press`);
    }
    ts.forEachChild(node, visit);
  };
  visit(file);
}
// The gallery's hand-written pages are specimens too; its generated ones repeat the examples.
const galleryDir = resolve(core, '../gallery');
if (basename(core) === 'core' && existsSync(galleryDir)) {
  for (const path of ['content', 'components'].flatMap(dir => walk(join(galleryDir, dir))).filter(path => path.endsWith('.tsx'))) {
    const text = readFileSync(path, 'utf8');
    if (text.startsWith('// Generated')) continue;
    const file = ts.createSourceFile(path, text, ts.ScriptTarget.Latest, true, ts.ScriptKind.TSX);
    const report = (node, rule, message) => {
      const { line } = file.getLineAndCharacterOfPosition(node.getStart(file));
      if (!(rule === 'color' && fixedColor(text, line))) problems.push(`${rel(path)}:${line + 1}: ${rule}: ${message}`);
    };
    answers(file, report);
    const visit = node => {
      checkPaint(node, report);
      if (ts.isJsxAttribute(node) && node.name.getText(file) === 'className')
        for (const each of classLiterals(node.initializer)) for (const word of each.text.split(/\s+/).filter(Boolean)) checkClassWord(word, each, report);
      ts.forEachChild(node, visit);
    };
    visit(file);
  }
}

// Props a person reads or hears: in a part's source they come from the catalogue or from the app, never a literal.
const wordProps = new Set(['aria-label', 'aria-description', 'aria-roledescription', 'aria-valuetext', 'label', 'title', 'placeholder', 'alt', 'description', 'disabledMessage', 'closeLabel']);

for (const path of files) {
  const text = readFileSync(path, 'utf8');
  const file = ts.createSourceFile(path, text, ts.ScriptTarget.Latest, true, path.endsWith('.tsx') ? ts.ScriptKind.TSX : path.endsWith('.mjs') ? ts.ScriptKind.JS : ts.ScriptKind.TS);
  const role = kind(path);
  const report = (node, rule, message) => {
    const { line } = file.getLineAndCharacterOfPosition(node.getStart(file));
    if (!(rule === 'color' && fixedColor(text, line))) problems.push(`${rel(path)}:${line + 1}: ${rule}: ${message}`);
  };

  if (role === 'examples') answers(file, report);

  const visit = node => {
    // Imports: the public `@lingxia/view` entry, its wire testing entry in tests, and files inside the package.
    if ((ts.isImportDeclaration(node) || ts.isExportDeclaration(node)) && node.moduleSpecifier && ts.isStringLiteral(node.moduleSpecifier)) {
      const spec = node.moduleSpecifier.text;
      if (spec.startsWith('@lingxia/view/') && !(role === 'test' && spec === '@lingxia/view/testing/wire'))
        report(node, 'import', `${spec} is not public to components; import from @lingxia/view`);
      // Unshipped files of another Liuli package may use core's doc, example and test helpers.
      const target = spec.startsWith('.') ? resolve(dirname(path), spec) : null;
      const devHelper = target && ['test', 'examples', 'doc'].includes(role) && !relative(liuliCore, target).startsWith('..');
      if (target && relative(core, target).startsWith('..') && !devHelper)
        report(node, 'import', `${spec} reaches outside the package`);
    }
    if (role !== 'test') {
      if (ts.isIdentifier(node) && engineGlobals.has(node.text) && !(ts.isPropertyAccessExpression(node.parent) && node.parent.name === node))
        report(node, 'engine', `${node.text} is not available on every engine; take formatted values as props`);
      if (role !== 'logic' && ts.isPropertyAccessExpression(node) && ts.isIdentifier(node.expression) && node.expression.text === 'Date' && node.name.text === 'now')
        report(node, 'engine', 'Date.now() in render; time arrives as a prop');
      if (role !== 'logic' && ts.isNewExpression(node) && ts.isIdentifier(node.expression) && node.expression.text === 'Date')
        report(node, 'engine', 'new Date() in render; time arrives as a prop');
      if (ts.isPropertyAccessExpression(node) && ['os', 'formFactor'].includes(node.name.text))
        report(node, 'same-on-every-os', `env.${node.name.text} must not change how a component looks or behaves`);
    }
    if (ts.isJsxOpeningElement(node) || ts.isJsxSelfClosingElement(node)) {
      const tag = node.tagName.getText(file);
      if (oldLayoutTags.has(tag)) report(node, 'layout', `<${tag}> no longer exists; use <view> with Tailwind`);
      for (const attribute of node.attributes.properties) {
        if (!ts.isJsxAttribute(attribute) || !attribute.initializer) continue;
        const prop = attribute.name.getText(file);
        const literal = ts.isStringLiteral(attribute.initializer) ? attribute.initializer : ts.isJsxExpression(attribute.initializer) && attribute.initializer.expression && ts.isStringLiteral(attribute.initializer.expression) ? attribute.initializer.expression : undefined;
        if (literal && (((tag === 'Icon' || tag === 'Glyph') && prop === 'name') || iconProps.has(prop)) && !iconNames.has(literal.text))
          report(attribute, 'icon', `${literal.text} is not an icon name; see icons/icons.json`);
        if (role === 'source' && literal && wordProps.has(prop) && /\p{L}/u.test(literal.text))
          report(attribute, 'words', `${prop}="${literal.text}" is fixed English; name a @${wordsNamespace}.* word with ${wordsHelper} so it follows the page's language`);
        if (prop !== 'className') continue;
        const value = ts.isJsxExpression(attribute.initializer) ? attribute.initializer.expression : attribute.initializer;
        checkClassName(value, role, report);
        if (role !== 'test') for (const each of classLiterals(attribute.initializer)) for (const word of each.text.split(/\s+/).filter(Boolean)) checkClassWord(word, each, report);
      }
    }
    if (role !== 'test') {
      checkPaint(node, report);
      if (ts.isPropertyAssignment(node) && nameOf(node.name) === 'fontFamily' && inStyle(node))
        report(node, 'font', 'an inline fontFamily; families come from the theme (font-sans, font-mono)');
    }
    if (role === 'source' && ts.isJsxText(node) && /\p{L}/u.test(node.text))
      report(node, 'words', `"${node.text.trim()}" is fixed English; name a @${wordsNamespace}.* word with ${wordsHelper} so it follows the page's language`);
    if (role === 'recipe') checkRecipeLeaf(node, report);
    if (role === 'source' && (ts.isInterfaceDeclaration(node) || ts.isTypeAliasDeclaration(node)) && /Props$/.test(node.name.text))
      checkProps(node, report);
    for (const token of classTokens(node, role)) {
      checkClassWord(token.text, token.node, report);
      if (/(^|:)dark:/.test(token.text) || token.text.startsWith('dark:')) report(token.node, 'class', `${token.text}: colors follow the theme; no dark: in Liuli`);
      if (role === 'recipe' && physical.test(token.text)) report(token.node, 'rtl', `${token.text} is a physical side; use the logical form (ps-, me-, start-, text-start)`);
      if (role === 'recipe' && rawStep.test(token.text)) report(token.node, 'token', `${token.text} is a raw step; use Liuli's name (text-body, rounded-control, duration-fast, ease-standard)`);
      const wash = role === 'recipe' && stateWash.exec(token.text);
      if (wash && !washSteps[wash[1]].includes(Number(wash[2])))
        report(token.node, 'token', `${token.text}: a state wash is ${wash[1]}:bg-text/${washSteps[wash[1]][0]}, or over a text/6 or text/8 fill ${washSteps[wash[1]].slice(1).join(' or ') || 'the same'}`);
      // An ink with alpha lays each path of an icon on its own, so its crossings draw darker; a disabled ink is an opaque role.
      if (role === 'recipe' && translucentInk.test(token.text) && (/(^|:)disabled:/.test(token.text) || token.node.parent.name?.getText() === 'disabled'))
        report(token.node, 'disabled-ink', `${token.text}: a disabled text color has no alpha; use text-faint or text-muted`);
    }
    ts.forEachChild(node, visit);
  };
  visit(file);
}

// A color that must not follow the theme (a QR code a camera reads) says why on the line above.
function fixedColor(text, line) { return /\/\/ fixed color: \S/.test(text.split('\n')[line - 1] ?? ''); }

/** Where a string ends up once conditions, unions and arrays are stepped over: a paint, a style value or a canvas font. */
function placeOf(node) {
  let at = node;
  while (ts.isParenthesizedExpression(at.parent) || ts.isConditionalExpression(at.parent) || ts.isArrayLiteralExpression(at.parent) ||
    ts.isAsExpression(at.parent) || ts.isSatisfiesExpression(at.parent) || ts.isLiteralTypeNode(at.parent) || ts.isUnionTypeNode(at.parent) ||
    ts.isTemplateSpan(at.parent) || ts.isTemplateExpression(at.parent) || ts.isJsxExpression(at.parent) ||
    (ts.isBinaryExpression(at.parent) && at.parent.left !== at && at.parent.operatorToken.kind !== ts.SyntaxKind.EqualsToken)) at = at.parent;
  const parent = at.parent;
  if ((ts.isPropertyAssignment(parent) || ts.isPropertySignature(parent) || ts.isJsxAttribute(parent)) && paintKeys.test(nameOf(parent.name)) && !hueChoices.has(nameOf(parent.name))) return 'paint';
  if (ts.isBinaryExpression(parent) && parent.operatorToken.kind === ts.SyntaxKind.EqualsToken && ts.isPropertyAccessExpression(parent.left)) {
    if (canvasPaints.has(parent.left.name.text)) return 'paint';
    if (parent.left.name.text === 'font') return 'canvas-font';
  }
  if (ts.isCallExpression(parent) && ts.isPropertyAccessExpression(parent.expression) && parent.expression.name.text === 'addColorStop') return 'paint';
  if (ts.isPropertyAssignment(parent) && inStyle(parent)) return `style:${nameOf(parent.name)}`;
  return undefined;
}
function inStyle(node) {
  for (let at = node.parent; at; at = at.parent) {
    if (ts.isJsxAttribute(at) || ts.isPropertyAssignment(at)) return nameOf(at.name) === 'style';
    if (ts.isBlock(at) || ts.isSourceFile(at)) return false;
  }
  return false;
}

/** Color literals in paints and style values, `light-dark()` anywhere, and fonts outside the theme's steps. */
function checkPaint(node, report) {
  if (ts.isNumericLiteral(node)) {
    if (placeOf(node) === 'style:fontSize') report(node, 'font', `fontSize ${node.text} is a raw size; use a type step class (text-footnote, text-body, text-title)`);
    return;
  }
  if (!ts.isStringLiteral(node) && !ts.isNoSubstitutionTemplateLiteral(node) && !ts.isTemplateExpression(node)) return;
  // A template's literal parts, with each substitution standing in as `0`.
  const text = ts.isTemplateExpression(node) ? node.head.text + node.templateSpans.map(span => `0${span.literal.text}`).join('') : node.text;
  if (/\blight-dark\(/i.test(text)) return report(node, 'color', 'light-dark() picks colors per appearance; a theme role already follows it');
  const place = placeOf(node);
  if (place === 'paint' || place?.startsWith('style:')) {
    if (hasColor(text)) report(node, 'color', `'${text}' is a color literal; use a theme role (text, surface, accent, line, chart-1, accent/12)`);
    if (place === 'style:fontSize') report(node, 'font', `fontSize '${text}' is a raw size; use a type step class (text-footnote, text-body, text-title)`);
  }
  if (place === 'canvas-font') {
    const tokens = text.trim().split(/\s+/);
    const at = tokens.findIndex(token => /^[\d.]+[a-z%]+(?:\/\S+)?$/i.test(token));
    if (at < 0) return;
    if (!/^[\d.]+em(?:\/|$)/i.test(tokens[at])) report(node, 'font', `canvas font '${text}': size it in em, so it follows the page's text size`);
    const families = tokens.slice(at + 1).join(' ').split(',').map(family => family.trim().replace(/^['"]|['"]$/g, ''));
    if (families.some(family => !genericFamilies.test(family))) report(node, 'font', `canvas font '${text}': name a generic family (sans-serif, serif, monospace, system-ui), which the theme maps`);
  }
}

/** Arbitrary colors, raw font sizes and arbitrary font families in one class word. */
function checkClassWord(word, node, report) {
  const bare = word.replace(/^(?:[a-z0-9@-]+:|\[[^\]]*\]:)*!?-?/, '');
  // A mask reads only each stop's alpha, so its colors never paint.
  if (/\blight-dark\(/i.test(bare) || bare.startsWith('mask-')) return;
  const arbitrary = /^([a-z][a-z0-9-]*?)-(\[(.+)\]|\((.+)\))(?:\/\S+)?$/.exec(bare);
  const property = /^\[([a-z-]+):(.+)\]$/.exec(bare);
  const value = (arbitrary?.[3] ?? arbitrary?.[4] ?? property?.[2] ?? '').replaceAll('_', ' ');
  if (value && (hasColor(value) || /^colou?r:/.test(value)))
    report(node, 'color', `${word} is an arbitrary color; use a role utility (bg-surface, text-muted, border-line, shadow-shadow/10)`);
  if (arbitrary && arbitrary[1] === 'text' && /^(?:length:)?[\d.]+(?:px|rem|em|pt)$/.test(value))
    report(node, 'font', `${word} is a raw font size; use a type step (text-footnote, text-body, text-title)`);
  if (arbitrary && arbitrary[1] === 'font')
    report(node, 'font', `${word} is an arbitrary font; families and weights come from the theme (font-mono, font-medium, font-semibold)`);
  if (property && /^font(?:-family|-size)?$/.test(property[1]))
    report(node, 'font', `${word} sets a font directly; use the theme's type steps and weights`);
}

/** The string literals a className expression can yield. */
function classLiterals(node) {
  const found = [];
  const visit = at => {
    if (ts.isStringLiteral(at) || ts.isNoSubstitutionTemplateLiteral(at)) found.push(at);
    ts.forEachChild(at, visit);
  };
  if (node) visit(node);
  return found;
}

/** Class words in recipe string literals. */
function classTokens(node, role) {
  if (role !== 'recipe' || !ts.isStringLiteral(node) || !ts.isPropertyAssignment(node.parent)) return [];
  return node.text.split(/\s+/).filter(Boolean).map(text => ({ text, node }));
}

/** A className is a recipe lookup, a `cx(...)` of lookups, a condition over them, or a passed-in prop; never assembled text. */
function checkClassName(node, role, report) {
  if (!node) return;
  if (ts.isTemplateExpression(node) || ts.isNoSubstitutionTemplateLiteral(node)) return report(node, 'class', 'a template literal assembles class names; pick complete names from a recipe');
  if (ts.isBinaryExpression(node) && node.operatorToken.kind === ts.SyntaxKind.PlusToken) return report(node, 'class', '+ assembles class names; use cx() over recipe leaves');
  if (ts.isStringLiteral(node)) {
    if (role === 'source') report(node, 'class', 'a class literal in a component; put it in the recipe');
    return;
  }
  if (ts.isParenthesizedExpression(node)) return checkClassName(node.expression, role, report);
  if (ts.isConditionalExpression(node)) { checkClassName(node.whenTrue, role, report); return checkClassName(node.whenFalse, role, report); }
  if (ts.isBinaryExpression(node)) {
    const operator = node.operatorToken.kind;
    // `cond && leaf` yields the leaf; only `||` and `??` can yield their left side.
    if (operator === ts.SyntaxKind.BarBarToken || operator === ts.SyntaxKind.QuestionQuestionToken) checkClassName(node.left, role, report);
    if (operator === ts.SyntaxKind.AmpersandAmpersandToken || operator === ts.SyntaxKind.BarBarToken || operator === ts.SyntaxKind.QuestionQuestionToken)
      checkClassName(node.right, role, report);
    return;
  }
  if (ts.isCallExpression(node)) {
    if (!ts.isIdentifier(node.expression) || node.expression.text !== 'cx') return report(node, 'class', 'only cx() from @lingxia/view may join classes');
    for (const argument of node.arguments) checkClassName(argument, role, report);
  }
}

/** Recipe leaves are single string literals. */
function checkRecipeLeaf(node, report) {
  if (!ts.isPropertyAssignment(node)) return;
  const value = node.initializer;
  if (ts.isTemplateExpression(value) || ts.isNoSubstitutionTemplateLiteral(value) || (ts.isBinaryExpression(value) && value.operatorToken.kind === ts.SyntaxKind.PlusToken) || ts.isCallExpression(value))
    report(value, 'recipe', 'a recipe leaf is one string literal');
}

/** Liuli's prop naming: no primitive or web names it replaces, and booleans named is or has. */
function checkProps(node, report) {
  const members = [];
  const collect = type => {
    if (!type) return;
    if (ts.isTypeLiteralNode(type)) members.push(...type.members);
    if (ts.isIntersectionTypeNode(type) || ts.isUnionTypeNode(type)) type.types.forEach(collect);
  };
  if (ts.isInterfaceDeclaration(node)) members.push(...node.members);
  else collect(node.type);
  for (const member of members) {
    if (!ts.isPropertySignature(member) || !member.name) continue;
    const name = member.name.getText().replace(/^['"]|['"]$/g, '');
    if (replacedProps.has(name)) report(member, 'props', `${name}: Liuli uses value and on*Change forms`);
    if (/^(left|right)[A-Z]/.test(name)) report(member, 'props', `${name}: use start/end`);
    // `ref` is the View's element or editor handle; a player or a session goes by its own name (`player`, `webView`).
    if (name === 'ref' && !refTypes.has(member.type?.getText())) report(member, 'props', 'ref is an ElementHandle from useElement() or an Editor from useEditor(); name another handle for what it is');
  }
}

// One path per paint in each icon: shapes in separate paths are each laid on their own, so with an ink that has alpha
// their crossings draw darker. Icons are written by scripts/icons.mjs, which joins them.
const iconDir = join(src, 'Icon', 'icons');
for (const path of existsSync(iconDir) ? walk(iconDir).filter(path => path.endsWith('.ts')) : []) {
  const text = readFileSync(path, 'utf8');
  const list = /paths: \[(.*)\]/.exec(text)?.[1] ?? '';
  const stroked = (list.match(/(?:^|, )'/g) ?? []).length;
  const filled = (list.match(/fill: /g) ?? []).length;
  if (stroked > 1 || filled > 1) problems.push(`${rel(path)}: icon: ${stroked} stroked and ${filled} filled paths; one path per paint, so an ink with alpha is laid once (node scripts/icons.mjs)`);
}

// Every component folder has its five files, a doc whose examples exist, and an export.
const manifest = JSON.parse(readFileSync(join(core, 'package.json'), 'utf8'));
for (const name of readdirSync(src)) {
  const dir = join(src, name);
  if (!/^[A-Z]/.test(name) || !statSync(dir).isDirectory()) continue;
  const parts = { component: `${name}.tsx`, recipe: `${name}.recipe.ts`, doc: `${name}.doc.ts`, examples: `${name}.examples.tsx`, test: `${name}.test.mjs` };
  for (const [part, file] of Object.entries(parts))
    if (!existsSync(join(dir, file))) problems.push(`src/${name}: files: no ${part} file (${file})`);
  if (manifest.exports[`./${name}`] !== `./src/${name}/${name}.tsx`) problems.push(`package.json: exports: no "./${name}" entry for src/${name}/${name}.tsx`);
  if (!existsSync(join(dir, parts.doc)) || !existsSync(join(dir, parts.examples))) continue;
  const doc = readFileSync(join(dir, parts.doc), 'utf8');
  const examples = readFileSync(join(dir, parts.examples), 'utf8');
  const exported = new Set([...examples.matchAll(/^export function (\w+)/gm)].map(match => match[1]));
  const listed = new Set([...doc.matchAll(/\{ name: '(\w+)', title:/g)].map(match => match[1]));
  // The gallery may show exports the reference does not list: the tile specimen and the page's hero.
  for (const match of doc.matchAll(/(?:specimen|hero): '(\w+)'/g)) listed.add(match[1]);
  // `playground()` is the playground's props, not an example.
  if (/fixture: true/.test(doc)) listed.add('playground');
  if (!new RegExp(`name: '${name}'`).test(doc)) problems.push(`src/${name}/${parts.doc}: doc: name is not '${name}'`);
  for (const example of listed) if (!exported.has(example)) problems.push(`src/${name}/${parts.doc}: doc: lists example ${example}, which ${parts.examples} does not export`);
  for (const example of exported) if (!listed.has(example)) problems.push(`src/${name}/${parts.examples}: doc: ${example} is not listed in the doc`);
}

for (const problem of problems) console.log(problem);
if (problems.length) { console.log(`\n${problems.length} problem${problems.length === 1 ? '' : 's'}`); process.exit(1); }
console.log('liuli check: clean');
