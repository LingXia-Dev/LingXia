import ts from 'typescript';
import { textProps } from '../src/generated/contract.js';

// A component may forward any of them to an element.
const anyTextProp = new Set(Object.values(textProps).flat());

// Natural language has a letter; `→`, `·`, `42` and `3/5` read the same in every language.
const words = text => /\p{L}/u.test(text);

const at = (file, offset) => {
  const { line, character } = file.getLineAndCharacterOfPosition(offset);
  return `${file.fileName}:${line + 1}:${character + 1}`;
};

const quote = text => {
  const flat = text.replace(/\s+/g, ' ').trim();
  return JSON.stringify(flat.length > 40 ? `${flat.slice(0, 39)}…` : flat);
};

// The string literals an expression can be: `'Close'`, `open ? 'Close' : 'Open'`, `` `Menu` ``.
const literals = node => {
  while (ts.isParenthesizedExpression(node) || ts.isAsExpression(node) || ts.isSatisfiesExpression(node)) node = node.expression;
  if (ts.isStringLiteral(node) || ts.isNoSubstitutionTemplateLiteral(node)) return [node];
  if (ts.isConditionalExpression(node)) return [...literals(node.whenTrue), ...literals(node.whenFalse)];
  if (ts.isBinaryExpression(node) && [ts.SyntaxKind.BarBarToken, ts.SyntaxKind.QuestionQuestionToken].includes(node.operatorToken.kind))
    return [...literals(node.left), ...literals(node.right)];
  return [];
};

/** Whether a JSX element is marked `translate="no"`: its subtree reads the same in every language. */
export const untranslated = (node, file) => {
  const attributes = ts.isJsxElement(node) ? node.openingElement.attributes : ts.isJsxSelfClosingElement(node) ? node.attributes : undefined;
  return Boolean(attributes?.properties.some(prop => ts.isJsxAttribute(prop) && prop.name.getText(file) === 'translate'));
};

/**
 * Text a reader sees or hears written in one language, in an lxapp that declares several, as
 * `file:line:col: VIEW_TEXT_LITERAL: …`: JSX text, and literals in the props `textProps` marks.
 * Symbols and numbers pass, and so does a `translate="no"` subtree.
 */
export function hardcodedTextWarnings(files, languages) {
  const warnings = [];
  const message = text => `VIEW_TEXT_LITERAL: ${quote(text)} is written in one language, but lxapp.json declares ${languages.join(', ')}; use t('…') with a catalogue key, or mark it translate="no"`;
  const flag = (file, literal) => { if (words(literal.text)) warnings.push(`${at(file, literal.getStart(file))}: ${message(literal.text)}`); };
  for (const file of files) {
    const visit = node => {
      if (untranslated(node, file)) return;
      if (ts.isJsxText(node) && words(node.text)) {
        const lead = node.text.length - node.text.trimStart().length;
        warnings.push(`${at(file, node.pos + lead)}: ${message(node.text)}`);
      }
      if (ts.isJsxExpression(node) && node.expression && (ts.isJsxElement(node.parent) || ts.isJsxFragment(node.parent)))
        for (const literal of literals(node.expression)) flag(file, literal);
      if (ts.isJsxAttribute(node) && node.initializer) {
        const tag = node.parent.parent.tagName.getText(file);
        const name = node.name.getText(file);
        const owned = /^[a-z]/.test(tag) ? textProps[tag]?.includes(name) : anyTextProp.has(name);
        const value = ts.isJsxExpression(node.initializer) ? node.initializer.expression : node.initializer;
        if (owned) for (const literal of value ? literals(value) : []) flag(file, literal);
      }
      ts.forEachChild(node, visit);
    };
    visit(file);
  }
  return warnings;
}

/** `translate="no"` blanked to spaces, so the page never receives it and every column stays put. */
export function eraseTranslate(source, filename) {
  if (!source.includes('translate')) return source;
  const file = ts.createSourceFile(filename, source, ts.ScriptTarget.Latest, true, filename.endsWith('x') ? ts.ScriptKind.TSX : ts.ScriptKind.TS);
  const spans = [];
  const visit = node => {
    if (ts.isJsxAttribute(node) && node.name.getText(file) === 'translate' && node.initializer && ts.isStringLiteral(node.initializer) && node.initializer.text === 'no')
      spans.push([node.getStart(file), node.getEnd()]);
    ts.forEachChild(node, visit);
  };
  visit(file);
  let out = source;
  for (const [start, end] of spans.reverse()) out = out.slice(0, start) + ' '.repeat(end - start) + out.slice(end);
  return out;
}
