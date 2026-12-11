import { at, forEachChild, isFunctionLike, isTypeNode } from './source.mjs';

const code = 'VIEW_SCOPE';

// Class static initialisers and static blocks run when the module loads; instance fields and function bodies do not.
const deferred = node =>
  isFunctionLike(node) ||
  ((node.type === 'PropertyDefinition' || node.type === 'AccessorProperty') && !node.static) ||
  isTypeNode(node);

/** JSX evaluated when the module loads, which the runtime refuses at page open, as `file:line:col: VIEW_SCOPE: …`. */
export function moduleJsxProblems(files) {
  const problems = [];
  for (const file of files) {
    const visit = node => {
      if (deferred(node)) return;
      if (node.type === 'JSXElement' || node.type === 'JSXFragment') {
        problems.push(`${at(node)}: ${code}: JSX at module scope runs when the page loads, outside render; build it inside the component, or make it a function (\`const row = () => <…/>\`)`);
        return;
      }
      forEachChild(node, visit);
    };
    visit(file);
  }
  return problems;
}
