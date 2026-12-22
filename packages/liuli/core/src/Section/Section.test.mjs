import { test } from 'node:test';
import assert from 'node:assert/strict';
import { textOf } from '@lingxia/view/testing/wire';
import { renderExample } from '../testing/harness.mjs';

test('Recent: a level-2 heading with its line, the action centered on the title\'s first line, then the content', async () => {
  const screen = await renderExample('Section/Section', 'Recent');
  const [header, content] = screen.getByTestId('recent').children;
  const [heading, action] = header.children;
  assert.deepEqual([heading.children[0].props.role, heading.children[0].props.headingLevel, heading.children[0].text], ['heading', 2, 'Recent notes']);
  assert.equal(heading.children[1].text, 'Edited in the last week');
  assert.equal(textOf(action.children[1]), 'See all');
  assert.equal(action.props.shrink, 0, 'the action keeps its width; the heading gives way');
  // Level with the title's first line, not the description's last, at any text size: a strut in the title's style
  // makes the box one title line tall, and the controls, with no height of their own, center on it.
  const [strut, controls] = action.children;
  const title = heading.children[0];
  assert.deepEqual([strut.props.fontSize, strut.props.lineHeight, strut.props.width, strut.props.ariaHidden], [title.props.fontSize, title.props.lineHeight, 0, 1]);
  assert.deepEqual([header.props.align, action.props.align, controls.props.height, controls.props.align], ['start', 'center', 0, 'center']);
  assert.equal(content.props.role, 'list');
});

test('Nested: an inner section\'s heading is a level down and smaller', async () => {
  const screen = await renderExample('Section/Section', 'Nested');
  const title = id => screen.getByTestId(id).children[0].children[0].children[0];
  assert.deepEqual([title('outer').props.headingLevel, title('inner').props.headingLevel], [2, 3]);
  assert.ok(title('outer').props.fontSize > title('inner').props.fontSize);
});

test('Recent with a long action label: past two fifths of the row the action goes under the heading, and stays there once measured', async () => {
  const screen = await renderExample('Section/Section', 'Recent');
  const header = () => screen.getByTestId('recent').children[0];
  // Beside the heading the action's box follows the line's strut; under it, it is the action's own view.
  const actionBox = () => { const action = header().children[1]; return action.children[0]?.tag === 'text' ? action.children.at(-1) : action; };
  assert.equal(header().props.flexDirection, 'row');
  // A 40% longer label, as German or the en-XA pseudo-language runs, in a 343 pt section.
  screen.layout(header(), { width: 343, height: 40 });
  screen.layout(actionBox(), { width: 120, height: 0, minContentWidth: 60, maxContentWidth: 120 });
  assert.equal(header().props.flexDirection, 'row', '120 of 343: beside the heading');
  screen.layout(actionBox(), { width: 160, height: 0, minContentWidth: 80, maxContentWidth: 160 });
  assert.notEqual(header().props.flexDirection, 'row', '160 of 343 leaves the heading a word a line: under it');
  // Under the heading the action is measured again at the same one-line width; it does not flip back.
  screen.layout(actionBox(), { width: 343, height: 32, minContentWidth: 80, maxContentWidth: 160 });
  assert.notEqual(header().props.flexDirection, 'row');
  assert.equal(textOf(header().children[1]), 'See all');
});

test('Recent at large text: the action stands under the heading, a link\'s text flush with the title', async () => {
  for (const [textScale, isStacked] of [[1.4, false], [1.5, true], [2, true]]) {
    const screen = await renderExample('Section/Section', 'Recent', { env: { textScale } });
    const [header] = screen.getByTestId('recent').children;
    const [heading, action] = header.children;
    assert.equal(header.props.flexDirection === 'row', !isStacked, `the header at ${textScale}`);
    if (!isStacked) continue;
    assert.equal(heading.props.alignSelf, 'stretch');
    const link = action.children[0];
    assert.equal(textOf(link), 'See all');
    assert.equal(link.props.paddingInlineStart ?? link.props.paddingLeft, 0, 'no padding before the text');
  }
});
