// Whether a word longer than its line stays in its box, read from the rendered tree. The tree has
// no layout, so this follows the layout rules that let a word widen a box.
import { textOf } from '@lingxia/view/testing/wire';

/** A word no phone's line holds. */
export const longWord = 'x7k2m9q4s8'.repeat(20);

const inherited = (node, prop) => {
  for (let at = node; at; at = at.parent) if (at.props[prop] !== undefined) return at.props[prop];
};
const under = (node, test) => {
  for (let at = node; at; at = at.parent) if (test(at)) return true;
  return false;
};
const scrolls = node => node.tag === 'scroll' || node.tag === 'list';
const given = ({ props }, ...names) => names.some(name => props[name] !== undefined);

// Whether the box is no wider than its parent leaves it, however long the words in it are.
function isHeld(box) {
  const { props } = box;
  let { parent } = box;
  // A `contents` box lays its children out as its parent's.
  while (parent?.props.display === 'contents') parent = parent.parent;
  if (!parent || props.display === 'contents' || props.topLayer === 1 || props.position === 'absolute' || scrolls(box) || given(box, 'width', 'widthPercent', 'maxWidthPercent')) return true;
  // In a row its own minimum takes the place of its longest word.
  if (parent.props.flexDirection === 'row' || parent.props.display === 'grid') return props.overflow === 'hidden' || given(box, 'minWidth', 'minWidthCh', 'minWidthPercent');
  return ['stretch', undefined].includes(props.alignSelf ?? parent.props.align);
}

/** The texts under `root` that hold the long word, and for each the reason it would run past its box, or none. */
export function longWords(root) {
  const texts = [];
  const visit = node => {
    if (node.props.display === 'none') return;
    if (node.tag === 'text' && textOf(node).includes(longWord)) texts.push(node);
    else node.children.forEach(visit);
  };
  visit(root);
  return texts.map(text => {
    const space = inherited(text, 'whiteSpace');
    if (text.props.textLines === 1 || space === 'nowrap' || space === 'pre') {
      const isCut = text.props.textOverflow === 'ellipsis' || under(text, node => node.props.scrollAxis === 'horizontal' || node.props.overflow === 'hidden');
      return { text, fault: isCut ? undefined : 'one line that nothing cuts or scrolls' };
    }
    const wrap = inherited(text, 'overflowWrap');
    if (wrap === 'anywhere') return { text };
    if (wrap !== 'break-word') return { text, fault: 'the word is not broken' };
    // `break-word` leaves the word its whole length as the narrowest width, so every box around must be held.
    for (let box = text; box; box = box.parent) if (!isHeld(box)) return { text, fault: `the word widens the ${box.tag} in a ${box.parent.tag}` };
    return { text };
  });
}
