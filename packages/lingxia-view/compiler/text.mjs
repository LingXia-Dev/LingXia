import {
  forEachChild,
  isStringLike,
  isStringLiteral,
  jsxAttrName,
  jsxTagNameText,
  parseSource,
  position,
  stringValue,
} from './source.mjs';
import { textProps } from '../src/generated/contract.js';

// A component may forward any of them to an element.
const anyTextProp = new Set(Object.values(textProps).flat());

// Natural language has a letter; `→`, `·`, `42` and `3/5` read the same in every language.
const words = text => /\p{L}/u.test(text);

const atOffset = (file, offset) => `${file.fileName}:${position(file, offset)}`;

const quote = text => {
  const flat = text.replace(/\s+/g, ' ').trim();
  return JSON.stringify(flat.length > 40 ? `${flat.slice(0, 39)}…` : flat);
};

// The string literals an expression can be: `'Close'`, `open ? 'Close' : 'Open'`, `` `Menu` ``.
const literals = node => {
  while (node && (node.type === 'ParenthesizedExpression' || node.type === 'TSAsExpression' || node.type === 'TSSatisfiesExpression')) {
    node = node.expression;
  }
  if (!node || node.type === 'JSXEmptyExpression') return [];
  if (isStringLike(node)) return [node];
  if (node.type === 'ConditionalExpression') return [...literals(node.consequent), ...literals(node.alternate)];
  if (node.type === 'LogicalExpression' && (node.operator === '||' || node.operator === '??')) {
    return [...literals(node.left), ...literals(node.right)];
  }
  return [];
};

/** Whether a JSX element is marked `translate="no"`: its subtree reads the same in every language. */
export const untranslated = node => {
  const attributes = node?.type === 'JSXElement' ? node.openingElement.attributes : node?.type === 'JSXOpeningElement' ? node.attributes : undefined;
  return Boolean(attributes?.some(prop => prop.type === 'JSXAttribute' && jsxAttrName(prop) === 'translate'));
};

/**
 * Text a reader sees or hears written in one language, in an lxapp that declares several, as
 * `file:line:col: VIEW_TEXT_LITERAL: …`: JSX text, and literals in the props `textProps` marks.
 * Symbols and numbers pass, and so does a `translate="no"` subtree.
 */
export function hardcodedTextWarnings(files, languages) {
  const warnings = [];
  const message = text => `VIEW_TEXT_LITERAL: ${quote(text)} is written in one language, but lxapp.json declares ${languages.join(', ')}; use t('…') with a catalogue key, or mark it translate="no"`;
  const flag = (file, literal) => {
    const text = stringValue(literal);
    if (text && words(text)) warnings.push(`${atOffset(file, literal.start)}: ${message(text)}`);
  };
  for (const file of files) {
    const visit = node => {
      if (node.type === 'JSXElement' && untranslated(node)) return;
      if (node.type === 'JSXText' && words(node.value)) {
        const raw = node.raw ?? file.text.slice(node.start, node.end);
        const lead = raw.length - raw.trimStart().length;
        warnings.push(`${atOffset(file, node.start + lead)}: ${message(node.value)}`);
      }
      if (node.type === 'JSXExpressionContainer' && node.expression.type !== 'JSXEmptyExpression' &&
          (node.parent?.type === 'JSXElement' || node.parent?.type === 'JSXFragment')) {
        for (const literal of literals(node.expression)) flag(file, literal);
      }
      if (node.type === 'JSXAttribute' && node.value) {
        const tag = jsxTagNameText(node.parent.name);
        const name = jsxAttrName(node);
        const owned = /^[a-z]/.test(tag) ? textProps[tag]?.includes(name) : anyTextProp.has(name);
        const value = node.value.type === 'JSXExpressionContainer' ? node.value.expression : node.value;
        if (owned && value && value.type !== 'JSXEmptyExpression') {
          for (const literal of literals(value)) flag(file, literal);
        }
      }
      forEachChild(node, visit);
    };
    visit(file);
  }
  return warnings;
}

/** `translate="no"` blanked to spaces, so the page never receives it and every column stays put. */
export function eraseTranslate(source, filename, parsedFile) {
  if (!source.includes('translate')) return source;
  const file = parsedFile ?? parseSource(filename, source);
  const spans = [];
  const visit = node => {
    if (node.type === 'JSXAttribute' && jsxAttrName(node) === 'translate' && isStringLiteral(node.value) && node.value.value === 'no') {
      spans.push([node.start, node.end]);
    }
    forEachChild(node, visit);
  };
  visit(file);
  let out = source;
  for (const [start, end] of spans.reverse()) out = out.slice(0, start) + ' '.repeat(end - start) + out.slice(end);
  return out;
}
