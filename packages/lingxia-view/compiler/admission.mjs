import {
  isBooleanLiteral,
  isNullLiteral,
  isNumericLiteral,
  isStringLike,
  isStringLiteral,
  jsxAttrName,
  propKeyName,
  stringValue,
  unwrapParens,
} from './source.mjs';
import { authoringRules as rules, admission, elements, kindOf, commonProps } from '../src/generated/contract.js';
import { elementKind, enclosingTags } from './class-usage.mjs';

const has = (object, key) => Object.prototype.hasOwnProperty.call(object, key);

// The values an expression can take when the source says so: literals and the branches of `?:`
// and `&&`. `undefined` stands for "absent"; null means the source does not say.
function literals(expression) {
  if (!expression || expression.type === 'JSXEmptyExpression') return [true];
  expression = unwrapParens(expression);
  if (isStringLike(expression)) return [stringValue(expression)];
  if (isNumericLiteral(expression)) return [expression.value];
  if (isBooleanLiteral(expression)) return [expression.value];
  if (expression.type === 'Identifier' && expression.name === 'undefined') return [undefined];
  if (expression.type === 'ConditionalExpression') {
    const [yes, no] = [literals(expression.consequent), literals(expression.alternate)];
    return yes && no ? [...yes, ...no] : null;
  }
  if (expression.type === 'LogicalExpression' && expression.operator === '&&') {
    const right = literals(expression.right);
    return right ? [undefined, ...right] : null;
  }
  return null;
}

// Whether every branch of an attribute sets it; a value the source does not fix counts as set.
function alwaysSet(attribute) {
  let expression = attribute.value;
  if (expression?.type === 'JSXExpressionContainer') expression = expression.expression;
  const sets = node => {
    if (!node || node.type === 'JSXEmptyExpression') return true;
    node = unwrapParens(node);
    if (node.type === 'ConditionalExpression') return sets(node.consequent) && sets(node.alternate);
    if (node.type === 'LogicalExpression' && node.operator === '&&') return false;
    return !(node.type === 'Identifier' && node.name === 'undefined') &&
      !(isBooleanLiteral(node) && node.value === false) &&
      !isNullLiteral(node);
  };
  return sets(expression);
}

function attributeValues(attribute) {
  const value = attribute.value;
  if (!value) return [true];
  if (isStringLiteral(value)) return [value.value];
  if (value.type === 'JSXExpressionContainer') {
    return value.expression.type === 'JSXEmptyExpression' ? null : literals(value.expression);
  }
  return null;
}

/** The schema `rules` a literal JSX element always breaks, as `[node, message]`; a value the
 * source does not fix, or one branch that passes, lets the rule through. */
export function admissionProblems(node) {
  const attributes = node.attributes;
  const spread = attributes.some(attr => attr.type === 'JSXSpreadAttribute');
  const named = new Map(attributes.filter(attr => attr.type === 'JSXAttribute').map(attr => [jsxAttrName(attr), attr]));
  // The values a prop may take: [undefined] when absent, null when the source does not say.
  const values = name => named.has(name) ? attributeValues(named.get(name)) : spread ? null : [undefined];
  const present = name => {
    const list = values(name);
    return !list || list.some(value => value !== undefined && value !== false && !(typeof value === 'string' && !value.trim()));
  };
  const kind = elementKind(node);
  // A run outside <text>, when the nearest enclosing element is written here and is not a run holder.
  const [near] = enclosingTags(node);
  if (admission.tags[kindOf(kind).wire].parent !== undefined && near && has(elements, near) && near !== 'text' && elements[near].children !== 'runs')
    return [[node, kind === 'link' ? 'VIEW_PROP: a <link> is a run inside <text>; a block that navigates is <button to>' : `VIEW_TEXT: <${kind}> belongs inside <text>; wrap it in a <text>`]];
  const only = rules.elementRole[kind];
  const problems = [];
  const run = has(rules.run, kind) ? rules.run[kind] : undefined;
  if (run) for (const [name, attribute] of named)
    if (commonProps.includes(name) && !run.includes(name)) problems.push([attribute, `VIEW_PROP: <${kind}> is a run of its <text>; put ${name} on the <text>`]);
  const role = named.get('role');
  // null: the source does not fix the role, so no role-gated rule fails.
  const roles = (values('role') ?? [null]).map(value => value === undefined ? only?.implied : value);
  const breaks = (rule, value) => (rule.tags && !rule.tags.includes(kind))
    || (rule.role && value !== null && !rule.role.includes(value))
    || rule.with?.some(name => !present(name))
    || (rule.not && Object.keys(rule.not).some(name => { const list = values(name); return list && list.every(item => rule.not[name].includes(item)); }))
    || rule.any?.every(alternative => breaks(alternative, value))
    // Only a prop written here and set in every branch breaks a `without`.
    || rule.without?.some(name => named.has(name) && alwaysSet(named.get(name)));
  for (const value of (role && attributeValues(role)) ?? []) {
    if (typeof value !== 'string') continue;
    // A role's own rule names where it goes, which says more than the element's list.
    const broken = (has(rules.role, value) ? rules.role[value] : []).find(rule => breaks(rule, value));
    if (broken) problems.push([role, `VIEW_PROP: ${broken.error}`]);
    else if (only && !only.roles.includes(value)) problems.push([role, `VIEW_PROP: ${only.error}`]);
  }
  // A group whose orElse prop stands in when none of it is set: only a spread may hide one.
  if (!spread) for (const group of Object.values(rules.exclusive))
    if (group.orElse && group.on.includes(kind) && ![...group.props, group.orElse].some(name => named.has(name)))
      problems.push([node.name, `VIEW_PROP: ${group.missing}`]);
  for (const [name, list] of Object.entries(rules.prop)) {
    const attribute = named.get(name);
    const set = attribute && attributeValues(attribute);
    // A prop the element does not take is reported as such, not by its rules.
    if (!attribute || (set && set.every(value => value === undefined)) || !(commonProps.includes(name) || has(kindOf(kind).props, name))) continue;
    const broken = list.find(rule => (!rule.on || rule.on.includes(kind))
      && (!('value' in rule) || (set && set.includes(rule.value)))
      && roles.every(value => breaks(rule, value)));
    if (broken) problems.push([attribute, `${broken.code ?? 'VIEW_PROP'}: ${broken.error}`]);
  }
  const keys = named.get('keys')?.value?.expression;
  if (has(kindOf(kind).props, 'keys') && keys) for (const property of unwrapParens(keys).properties ?? []) {
    const key = propKeyName(property.key, property.computed);
    if (has(rules.key.keys, key)) problems.push([property, `VIEW_INPUT: ${rules.key.keys[key]}`]);
  }
  const held = named.get('heldKeys');
  if (held && has(kindOf(kind).props, 'heldKeys')) {
    const map = held.value?.expression && unwrapParens(held.value.expression);
    const { names, error } = rules.key.heldKeys;
    const bad = map?.properties?.find(property => {
      const key = propKeyName(property.key, property.computed);
      return key !== undefined && (!names.includes(key) || literals(property.value) || isNullLiteral(property.value));
    });
    if (bad || attributeValues(held)?.every(value => value !== undefined) || map && (isNullLiteral(map) || map.type === 'ArrayExpression'))
      problems.push([bad ?? held, `VIEW_INPUT: ${error}`]);
  }
  return problems;
}
