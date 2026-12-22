import { at, forEachChild, jsxAttrName, lineOf } from './source.mjs';
import { classPieces } from './class-usage.mjs';

// The elements that cannot take a scale or rotation: their native parts (a platform editor, a
// scroll's offset, a slider's thumb under the finger, a web page) are placed in page points,
// unrotated.
const rigid = new Set(['input', 'textarea', 'scroll', 'slider', 'webview']);

const moment = { starting: ' as it enters', exit: ' as it leaves' };

/** What a rule does to a box's shape, or nothing for translation and the identity. */
function turns(rule) {
  // A slider's thumb scales inside the slider's own drawing.
  if (rule.when?.part) return undefined;
  const { transform, style } = rule;
  if (transform && [transform.scaleX, transform.scaleY].some(value => value !== undefined && value !== 1)) return 'scales';
  if (style?.rotate) return 'rotates';
  for (const track of style?.animation?.transforms ?? []) {
    if (track.kind === 'rotate' && track.angle.some(key => key.value !== 0)) return 'rotates';
    if (track.kind === 'scale' && [...track.x, ...track.y].some(key => key.value !== 1)) return 'scales';
  }
  return undefined;
}

const tagOf = node => (node.type === 'JSXElement' ? node.openingElement : node).name;

/** The first rigid element written in `node`'s JSX, itself included; components are opaque. */
function rigidIn(node) {
  let found;
  const visit = child => {
    if (found) return;
    if (child.type === 'JSXElement' && tagOf(child).type === 'JSXIdentifier' && rigid.has(tagOf(child).name)) {
      found = child;
      return;
    }
    forEachChild(child, visit);
  };
  visit(node);
  return found;
}

/**
 * A box that scales or rotates while it holds an editor, scroll or slider written inside it:
 * at rest, in a state, or by a keyframe animation the page fails when it lands (`errors`); on
 * entering or leaving only its translation moves (`warnings`, for the app's own files).
 */
export function transformedHolderProblems(files, checker, rulesByName, own = () => true) {
  const errors = [], warnings = [];
  for (const file of files) {
    const visit = node => {
      if (node.type === 'JSXElement') {
        const opening = node.openingElement;
        const className = opening.attributes.find(prop => prop.type === 'JSXAttribute' && jsxAttrName(prop) === 'className');
        const rawExpr = className?.value && (className.value.type === 'JSXExpressionContainer' ? className.value.expression : className.value);
        const expression = rawExpr?.type === 'JSXEmptyExpression' ? undefined : rawExpr;
        const names = expression ? classPieces(checker, expression).flatMap(({ text }) => text.split(/\s+/)).filter(Boolean) : [];
        for (const name of new Set(names)) {
          const rule = (rulesByName.get(name) ?? []).find(turns);
          if (!rule) continue;
          const held = rigidIn(node);
          if (!held) break;
          const how = turns(rule);
          const tag = tagOf(held).name;
          const element = `${tag === 'input' ? 'an' : 'a'} <${tag}>`;
          const holder = held === node ? element : `a box holding ${element} (line ${lineOf(held)})`;
          const moving = moment[rule.when?.state];
          const web = tag === 'webview';
          if (!moving) errors.push(`${at(className)}: VIEW_TRANSFORM: ${name} ${how} ${holder}; ${web ? 'a web view' : 'editors, scrolls and sliders'} cannot rotate or scale: transform a sibling, or translate`);
          else if (own(file)) warnings.push(web
            ? `${at(className)}: VIEW_TRANSFORM: ${name} ${how} ${holder}${moving}; the web page shows as a still picture while it does: fade it, or translate`
            : `${at(className)}: VIEW_TRANSFORM: ${name} ${how} ${holder}${moving}; only its translation moves: fade it, or translate`);
        }
      }
      forEachChild(node, visit);
    };
    visit(file);
  }
  return { errors, warnings };
}
