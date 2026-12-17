import { at, forEachChild, isStringLiteral, jsxAttrName } from './source.mjs';

// What makes each control act; without one it is enabled and focusable but does nothing.
const acting = {
  button: ['onClick', 'to', 'popoverTarget', 'interestFor', 'drag'],
  input: ['onChange', 'bind'],
  textarea: ['onChange', 'bind'],
  checkbox: ['onChange', 'bind'],
  switch: ['onChange', 'bind'],
  select: ['onChange', 'bind'],
  slider: ['onChange', 'bind'],
};

const code = 'VIEW_INERT';

// Marks a control that does nothing on purpose.
const still = {
  button: ['disabled', 'aria-disabled'],
  input: ['disabled', 'readOnly'],
  textarea: ['disabled', 'readOnly'],
  checkbox: ['disabled', 'readOnly'],
  switch: ['disabled', 'readOnly'],
  select: ['disabled'],
  slider: ['disabled'],
};

/** Controls written with no handler, no `bind` and no `disabled` (nor `aria-disabled` or `readOnly` where they apply), as `file:line:col: VIEW_INERT: …`. */
export function inertControlWarnings(files) {
  const warnings = [];
  for (const file of files) {
    const visit = node => {
      if (node.type === 'JSXOpeningElement' && node.name.type === 'JSXIdentifier') {
        const tag = node.name.name;
        const props = node.attributes;
        // A spread may carry the handler.
        if (acting[tag] && !props.some(prop => prop.type === 'JSXSpreadAttribute')) {
          const names = new Set(props.map(jsxAttrName));
          // A menu item closes its menu.
          const menuItem = props.some(prop => jsxAttrName(prop) === 'role' && isStringLiteral(prop.value) && prop.value.value === 'menuitem');
          // An unbound control owns its state, including when it starts at defaultValue.
          const controlled = names.has('value') || (tag === 'slider' && names.has('values'));
          if ((tag === 'button' || controlled) && !still[tag].some(name => names.has(name)) && !menuItem && !acting[tag].some(name => names.has(name))) {
            const add = tag === 'button' ? 'onClick' : 'onChange or bind';
            const mark = still[tag].join(' or ');
            warnings.push(`${at(node)}: ${code}: this <${tag}> does nothing: add ${add}, or mark it ${mark}`);
          }
        }
      }
      forEachChild(node, visit);
    };
    visit(file);
  }
  return warnings;
}
