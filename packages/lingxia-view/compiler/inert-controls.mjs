import ts from 'typescript';

// What makes each control act; without one it is enabled and focusable but does nothing.
const acting = {
  button: ['onClick', 'to', 'popoverTarget', 'interestFor', 'drag'],
  checkbox: ['onChange', 'bind'],
  switch: ['onChange', 'bind'],
  select: ['onChange', 'bind'],
  slider: ['onChange', 'bind'],
};

const code = 'VIEW_INERT';

const at = node => {
  const file = node.getSourceFile();
  const { line, character } = file.getLineAndCharacterOfPosition(node.getStart(file));
  return `${file.fileName}:${line + 1}:${character + 1}`;
};

// Marks a control that does nothing on purpose.
const still = {
  button: ['disabled', 'aria-disabled'],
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
      if ((ts.isJsxOpeningElement(node) || ts.isJsxSelfClosingElement(node)) && ts.isIdentifier(node.tagName)) {
        const tag = node.tagName.text;
        const props = node.attributes.properties;
        // A spread may carry the handler.
        if (acting[tag] && !props.some(ts.isJsxSpreadAttribute)) {
          const names = new Set(props.map(prop => prop.name.getText(file)));
          // A menu item closes its menu.
          const menuItem = props.some(prop => prop.name.getText(file) === 'role' && prop.initializer && ts.isStringLiteral(prop.initializer) && prop.initializer.text === 'menuitem');
          if (!still[tag].some(name => names.has(name)) && !menuItem && !acting[tag].some(name => names.has(name))) {
            const add = tag === 'button' ? 'onClick' : 'onChange or bind';
            const mark = tag === 'button' ? 'disabled or aria-disabled' : tag === 'checkbox' || tag === 'switch' ? 'disabled or readOnly' : 'disabled';
            warnings.push(`${at(node)}: ${code}: this <${tag}> does nothing: add ${add}, or mark it ${mark}`);
          }
        }
      }
      ts.forEachChild(node, visit);
    };
    visit(file);
  }
  return warnings;
}
