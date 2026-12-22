import { at, forEachChild, isStringLike, propKeyName, stringValue } from './source.mjs';
import { pathSegments, pathSegmentsProblem } from '../src/runtime/vector-path.js';

/** A written-out path `d` (`{ d: '…' }` in an array) over the segment limit, which every render would refuse. */
export function vectorPathProblems(files) {
  const problems = [];
  for (const file of files) {
    const visit = node => {
      if (
        node.type === 'Property' &&
        !node.computed &&
        !node.method &&
        propKeyName(node.key) === 'd' &&
        isStringLike(node.value) &&
        node.parent?.type === 'ObjectExpression' &&
        node.parent.parent?.type === 'ArrayExpression'
      ) {
        const problem = pathSegmentsProblem(pathSegments(stringValue(node.value)));
        if (problem) problems.push(`${at(node.value)}: ${problem}`);
      }
      forEachChild(node, visit);
    };
    visit(file);
  }
  return problems;
}
