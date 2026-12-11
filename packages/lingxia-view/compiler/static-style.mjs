import { at, forEachChild, isNumericLiteral, isStringLike, jsxAttrName, propKeyName } from './source.mjs';

// Keys that no utility sets: they stay in `style` even with fixed values.
const styleOnly = new Set(['positionArea', 'animation', 'transition', 'maskImage']);

const literal = node => {
  while (node && (node.type === 'ParenthesizedExpression' || node.type === 'TSAsExpression' || node.type === 'TSSatisfiesExpression')) {
    node = node.expression;
  }
  if (node?.type === 'UnaryExpression' && node.operator === '-') node = node.argument;
  return isNumericLiteral(node) || isStringLike(node);
};

/**
 * `style={{…}}` objects whose every value is a literal with a utility equivalent, as
 * `file:line:col: VIEW_STYLE_STATIC: …`. Tailwind is the styling dialect; `style` carries computed values.
 */
export function staticStyleWarnings(files) {
  const warnings = [];
  for (const file of files) {
    const visit = node => {
      if (node.type === 'JSXAttribute' && jsxAttrName(node) === 'style' && node.value?.type === 'JSXExpressionContainer') {
        const object = node.value.expression;
        if (
          object?.type === 'ObjectExpression' &&
          object.properties.length &&
          object.properties.every(prop =>
            prop.type === 'Property' &&
            !prop.computed &&
            !prop.method &&
            !prop.shorthand &&
            !styleOnly.has(propKeyName(prop.key)) &&
            literal(prop.value))
        ) {
          warnings.push(`${at(node)}: VIEW_STYLE_STATIC: every value here is fixed; write it as Tailwind classes in className and keep style for computed values`);
        }
      }
      forEachChild(node, visit);
    };
    visit(file);
  }
  return warnings;
}
