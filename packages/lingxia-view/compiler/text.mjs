import ts from 'typescript';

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

/**
 * Text a reader sees or hears written in one language, in an lxapp that declares several, as
 * `file:line:col: VIEW_TEXT_LITERAL: …`: JSX text and `aria-label` literals. Symbols and numbers pass.
 */
export function hardcodedTextWarnings(files, languages) {
  const warnings = [];
  const message = text => `VIEW_TEXT_LITERAL: ${quote(text)} is written in one language, but lxapp.json declares ${languages.join(', ')}; use t('…') with a catalogue key`;
  for (const file of files) {
    const visit = node => {
      if (ts.isJsxText(node) && words(node.text)) {
        const lead = node.text.length - node.text.trimStart().length;
        warnings.push(`${at(file, node.pos + lead)}: ${message(node.text)}`);
      }
      if (ts.isJsxExpression(node) && node.expression && (ts.isJsxElement(node.parent) || ts.isJsxFragment(node.parent)))
        for (const literal of literals(node.expression)) if (words(literal.text)) warnings.push(`${at(file, literal.getStart(file))}: ${message(literal.text)}`);
      if (ts.isJsxAttribute(node) && node.name.getText(file) === 'aria-label' && node.initializer) {
        const value = ts.isJsxExpression(node.initializer) ? node.initializer.expression : node.initializer;
        for (const literal of value ? literals(value) : []) if (words(literal.text)) warnings.push(`${at(file, literal.getStart(file))}: ${message(literal.text)}`);
      }
      ts.forEachChild(node, visit);
    };
    visit(file);
  }
  return warnings;
}
